// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M6)
//! Zero-allocation input and invariant validator sharing exact semantics with the backend (`#![no_std]`).

/// Canonical SPEC-M6 diagnostic code emitted when client/server schema fingerprints diverge.
pub const ERR_M6_SCHEMA_DRIFT: &str = "E-M6-SCHEMA-DRIFT";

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
    SchemaDrift = 1009,
}

impl ValidationErrorCode {
    /// Returns the canonical SPEC-M6 diagnostic code for schema-level validation errors.
    #[inline]
    pub const fn canonical_diagnostic_code(self) -> Option<&'static str> {
        match self {
            Self::SchemaDrift => Some(ERR_M6_SCHEMA_DRIFT),
            _ => None,
        }
    }
}

/// Structured `#![no_std]` diagnostic emitted when client and server schema fingerprints diverge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaDriftDiagnostic {
    pub code: &'static str,
    pub expected_schema_fp: u64,
    pub observed_schema_fp: u64,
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
        if let Some(slot) = self.errors.get_mut(self.len) {
            *slot = Some(FieldError { field_tag, code });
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
            self.errors.get(idx).copied().flatten()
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
            if bytes.iter().any(|b| !b.is_ascii_alphanumeric()) {
                report.push(field_tag, ValidationErrorCode::InvalidAsciiAlnum);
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

/// Parses an exact 16-character hexadecimal `X-Gift-Schema-FP` fingerprint without heap allocation.
const fn parse_schema_fp_hex(hex: &str) -> Option<u64> {
    let mut rest = hex.as_bytes();
    if rest.len() != 16 {
        return None;
    }
    let mut acc: u64 = 0;
    while let [b, tail @ ..] = rest {
        let nibble = match *b {
            b'0'..=b'9' => (*b - b'0') as u64,
            b'a'..=b'f' => (*b - b'a' + 10) as u64,
            b'A'..=b'F' => (*b - b'A' + 10) as u64,
            _ => return None,
        };
        acc = (acc << 4) | nibble;
        rest = tail;
    }
    Some(acc)
}

/// Validates a 64-bit client/server schema fingerprint (`X-Gift-Schema-FP` / `CausalEpoch.schema_fp`),
/// emitting `E-M6-SCHEMA-DRIFT` on mismatch.
pub const fn validate_schema_fingerprint(
    expected_schema_fp: u64,
    observed_schema_fp: u64,
) -> Result<(), SchemaDriftDiagnostic> {
    if expected_schema_fp != observed_schema_fp {
        return Err(SchemaDriftDiagnostic {
            code: ERR_M6_SCHEMA_DRIFT,
            expected_schema_fp,
            observed_schema_fp,
        });
    }
    Ok(())
}

/// Validates a 32-byte client/server schema digest in constant time,
/// emitting `E-M6-SCHEMA-DRIFT` on any byte mismatch.
pub const fn validate_schema_hash_bytes(
    expected_hash: &[u8; 32],
    observed_hash: &[u8; 32],
) -> Result<(), SchemaDriftDiagnostic> {
    let mut diff = 0u8;
    let mut exp_rest: &[u8] = expected_hash;
    let mut obs_rest: &[u8] = observed_hash;
    while let ([e, e_tail @ ..], [o, o_tail @ ..]) = (exp_rest, obs_rest) {
        diff |= *e ^ *o;
        exp_rest = e_tail;
        obs_rest = o_tail;
    }
    if diff != 0 {
        let [e0, e1, e2, e3, e4, e5, e6, e7, ..] = *expected_hash;
        let [o0, o1, o2, o3, o4, o5, o6, o7, ..] = *observed_hash;
        let expected_schema_fp = u64::from_be_bytes([e0, e1, e2, e3, e4, e5, e6, e7]);
        let observed_schema_fp = u64::from_be_bytes([o0, o1, o2, o3, o4, o5, o6, o7]);
        return Err(SchemaDriftDiagnostic {
            code: ERR_M6_SCHEMA_DRIFT,
            expected_schema_fp,
            observed_schema_fp,
        });
    }
    Ok(())
}

/// Validates an `X-Gift-Schema-FP: <16-hex>` header value against the expected 64-bit fingerprint,
/// emitting `E-M6-SCHEMA-DRIFT` if malformed or mismatched.
pub const fn validate_schema_fp_header(
    expected_schema_fp: u64,
    header_hex: &str,
) -> Result<(), SchemaDriftDiagnostic> {
    match parse_schema_fp_hex(header_hex) {
        Some(observed) if observed == expected_schema_fp => Ok(()),
        Some(observed) => Err(SchemaDriftDiagnostic {
            code: ERR_M6_SCHEMA_DRIFT,
            expected_schema_fp,
            observed_schema_fp: observed,
        }),
        None => Err(SchemaDriftDiagnostic {
            code: ERR_M6_SCHEMA_DRIFT,
            expected_schema_fp,
            observed_schema_fp: 0,
        }),
    }
}

/// Records a schema fingerprint mismatch into a fixed-capacity `ValidationReport`
/// and returns `Err(ERR_M6_SCHEMA_DRIFT)` on drift.
pub fn validate_schema_fp_into_report<const MAX_ERRS: usize>(
    field_tag: u32,
    expected_schema_fp: u64,
    observed_schema_fp: u64,
    report: &mut ValidationReport<MAX_ERRS>,
) -> Result<(), &'static str> {
    if expected_schema_fp != observed_schema_fp {
        report.push(field_tag, ValidationErrorCode::SchemaDrift);
        return Err(ERR_M6_SCHEMA_DRIFT);
    }
    Ok(())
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

    #[test]
    fn schema_drift_checks_emit_canonical_diagnostic_code() {
        let expected_fp = 0x0123_4567_89ab_cdef;
        assert_eq!(
            validate_schema_fingerprint(expected_fp, expected_fp),
            Ok(())
        );
        assert_eq!(
            validate_schema_fingerprint(expected_fp, 0xfedc_ba98_7654_3210),
            Err(SchemaDriftDiagnostic {
                code: ERR_M6_SCHEMA_DRIFT,
                expected_schema_fp: expected_fp,
                observed_schema_fp: 0xfedc_ba98_7654_3210,
            })
        );

        assert_eq!(
            validate_schema_fp_header(expected_fp, "0123456789abcdef"),
            Ok(())
        );
        let bad_header = validate_schema_fp_header(expected_fp, "0123456789abcde0").unwrap_err();
        assert_eq!(bad_header.code, ERR_M6_SCHEMA_DRIFT);
        assert_eq!(bad_header.observed_schema_fp, 0x0123_4567_89ab_cde0);

        let malformed = validate_schema_fp_header(expected_fp, "not-a-hex-fp").unwrap_err();
        assert_eq!(malformed.code, ERR_M6_SCHEMA_DRIFT);

        let expected_hash = [0x11u8; 32];
        let mut drifted_hash = [0x11u8; 32];
        drifted_hash[31] = 0x12;
        assert_eq!(
            validate_schema_hash_bytes(&expected_hash, &expected_hash),
            Ok(())
        );
        let hash_err = validate_schema_hash_bytes(&expected_hash, &drifted_hash).unwrap_err();
        assert_eq!(hash_err.code, ERR_M6_SCHEMA_DRIFT);

        let mut report = ValidationReport::<4>::new();
        assert_eq!(
            validate_schema_fp_into_report(99, expected_fp, 0xdead_beef, &mut report),
            Err(ERR_M6_SCHEMA_DRIFT)
        );
        assert_eq!(
            report.get(0),
            Some(FieldError {
                field_tag: 99,
                code: ValidationErrorCode::SchemaDrift,
            })
        );
        assert_eq!(
            ValidationErrorCode::SchemaDrift.canonical_diagnostic_code(),
            Some(ERR_M6_SCHEMA_DRIFT)
        );
    }
}
