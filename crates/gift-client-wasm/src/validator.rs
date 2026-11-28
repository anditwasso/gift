// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! Zero-allocation input and invariant validator sharing exact semantics with the backend (`#![no_std]`).

/// Deterministic validation error codes shared with the backend `gift-core`.
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationErrorCode {
    OutOfRange = 1001,
    StrTooShort = 1002,
    StrTooLong = 1003,
    EmptyAfterTrim = 1004,
    InvalidAsciiAlnum = 1005,
    ScaledBoundsViolation = 1006,
    CrossFieldOrderViolation = 1007,
    InvalidUtf8 = 1008,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldError {
    pub field_tag: u32,
    pub code: ValidationErrorCode,
}

/// Fixed-capacity validation report with zero heap allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport<const MAX_ERRS: usize> {
    errors: [Option<FieldError>; MAX_ERRS],
    len: usize,
    overflowed: bool,
}

impl<const MAX_ERRS: usize> ValidationReport<MAX_ERRS> {
    pub const fn new() -> Self {
        Self {
            errors: [None; MAX_ERRS],
            len: 0,
            overflowed: false,
        }
    }

    pub fn push(&mut self, field_tag: u32, code: ValidationErrorCode) {
        if self.len < MAX_ERRS {
            self.errors[self.len] = Some(FieldError { field_tag, code });
            self.len += 1;
        } else {
            self.overflowed = true;
        }
    }

    #[inline]
    pub const fn is_ok(&self) -> bool {
        self.len == 0 && !self.overflowed
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub const fn overflowed(&self) -> bool {
        self.overflowed
    }

    pub fn get(&self, idx: usize) -> Option<FieldError> {
        if idx < self.len {
            self.errors[idx]
        } else {
            None
        }
    }
}

impl<const MAX_ERRS: usize> Default for ValidationReport<MAX_ERRS> {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared per-field invariant rule (1:1 with `SchemaWireManifest` `@validate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldRule {
    IntRange { min: i64, max: i64 },
    StrByteLen { min: usize, max: usize },
    NonEmptyTrimmed,
    AsciiAlnum { min: usize, max: usize },
    ScaledI64Bounds { min_scaled: i64, max_scaled: i64 },
}

#[derive(Debug, Clone, Copy)]
pub enum FieldValue<'a> {
    I64(i64),
    ScaledI64(i64),
    Str(&'a str),
}

/// Validates a single field rule and records any violation in the report.
pub fn validate_field<const MAX_ERRS: usize>(
    field_tag: u32,
    value: FieldValue<'_>,
    rule: FieldRule,
    report: &mut ValidationReport<MAX_ERRS>,
) {
    match (value, rule) {
        (FieldValue::I64(v), FieldRule::IntRange { min, max }) => {
            if v < min || v > max {
                report.push(field_tag, ValidationErrorCode::OutOfRange);
            }
        }
        (
            FieldValue::ScaledI64(v),
            FieldRule::ScaledI64Bounds {
                min_scaled,
                max_scaled,
            },
        ) => {
            if v < min_scaled || v > max_scaled {
                report.push(field_tag, ValidationErrorCode::ScaledBoundsViolation);
            }
        }
        (FieldValue::Str(s), FieldRule::StrByteLen { min, max }) => {
            let n = s.len();
            if n < min {
                report.push(field_tag, ValidationErrorCode::StrTooShort);
            } else if n > max {
                report.push(field_tag, ValidationErrorCode::StrTooLong);
            }
        }
        (FieldValue::Str(s), FieldRule::NonEmptyTrimmed) => {
            if s.trim().is_empty() {
                report.push(field_tag, ValidationErrorCode::EmptyAfterTrim);
            }
        }
        (FieldValue::Str(s), FieldRule::AsciiAlnum { min, max }) => {
            let bytes = s.as_bytes();
            if bytes.len() < min {
                report.push(field_tag, ValidationErrorCode::StrTooShort);
                return;
            }
            if bytes.len() > max {
                report.push(field_tag, ValidationErrorCode::StrTooLong);
                return;
            }
            let mut i = 0;
            while i < bytes.len() {
                if !bytes[i].is_ascii_alphanumeric() {
                    report.push(field_tag, ValidationErrorCode::InvalidAsciiAlnum);
                    return;
                }
                i += 1;
            }
        }
        _ => {
            report.push(field_tag, ValidationErrorCode::OutOfRange);
        }
    }
}

/// Cross-field invariant check: `lhs <= rhs` (e.g., `min_price <= max_price` or `start_ts <= end_ts`).
pub fn validate_le_invariant<const MAX_ERRS: usize>(
    rhs_field_tag: u32,
    lhs: i64,
    rhs: i64,
    report: &mut ValidationReport<MAX_ERRS>,
) {
    if lhs > rhs {
        report.push(rhs_field_tag, ValidationErrorCode::CrossFieldOrderViolation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_validator_accepts_valid_inputs_and_invariants() {
        let mut report = ValidationReport::<8>::new();
        validate_field(
            1,
            FieldValue::Str("ORD2026"),
            FieldRule::AsciiAlnum { min: 3, max: 16 },
            &mut report,
        );
        validate_field(
            2,
            FieldValue::ScaledI64(15_000),
            FieldRule::ScaledI64Bounds {
                min_scaled: 1,
                max_scaled: 100_000_000,
            },
            &mut report,
        );
        validate_le_invariant(3, 10_000, 15_000, &mut report);
        assert!(report.is_ok());
    }

    #[test]
    fn shared_validator_reports_all_violations_deterministically() {
        let mut report = ValidationReport::<8>::new();
        validate_field(
            1,
            FieldValue::Str("   "),
            FieldRule::NonEmptyTrimmed,
            &mut report,
        );
        validate_field(
            2,
            FieldValue::I64(-5),
            FieldRule::IntRange { min: 0, max: 100 },
            &mut report,
        );
        validate_le_invariant(3, 500, 200, &mut report);

        assert!(!report.is_ok());
        assert_eq!(report.len(), 3);
        assert_eq!(
            report.get(0),
            Some(FieldError {
                field_tag: 1,
                code: ValidationErrorCode::EmptyAfterTrim
            })
        );
        assert_eq!(
            report.get(1),
            Some(FieldError {
                field_tag: 2,
                code: ValidationErrorCode::OutOfRange
            })
        );
        assert_eq!(
            report.get(2),
            Some(FieldError {
                field_tag: 3,
                code: ValidationErrorCode::CrossFieldOrderViolation
            })
        );
    }
}
