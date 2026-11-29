// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M4)
//!
//! Unified Code for Units of Measure (UCUM) parser, canonical $\mathbb{Z}^7$ SI
//! dimensional exponent mapping ([`DimVec`]), and exact rational / fixed-point
//! decimal unit conversion.
//!
//! Supports all SI base and derived units (`m`, `km`, `cm`, `mm`, `s`, `ms`, `us`,
//! `kg`, `g`, `A`, `K`, `mol`, `cd`, `N`, `J`, `W`, `V`, `Hz`, `Pa`), metric SI
//! prefixes (`G`, `M`, `k`, `h`, `d`, `c`, `m`, `u`, `n`, `p`), compound products
//! (`.`), quotients (`/`), parentheses, and integer exponents (`m2`, `s-2`, `s^-2`).

use std::fmt;

use crate::rational::{Rational, RationalError, RoundingMode};
use crate::{Decimal, DimVec, NumericError, pow10_u128};

/// Canonical diagnostic code for empty or malformed UCUM expressions.
pub const ERR_UCUM_SYNTAX: &str = "E-NUM-UCUM-SYNTAX";
/// Canonical diagnostic code for unknown UCUM unit symbols.
pub const ERR_UCUM_UNKNOWN_UNIT: &str = "E-NUM-UCUM-UNKNOWN-UNIT";
/// Canonical diagnostic code for dimensionally incompatible UCUM conversions.
pub const ERR_UCUM_DIM_MISMATCH: &str = "E-NUM-UCUM-DIM-MISMATCH";
/// Canonical diagnostic code for numeric/exponent overflow in UCUM conversions.
pub const ERR_UCUM_OVERFLOW: &str = "E-NUM-UCUM-OVERFLOW";

const MAX_PAREN_DEPTH: usize = 32;

/// Errors returned by UCUM parsing and dimensional unit conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UcumError {
    /// UCUM expression is empty or syntactically invalid.
    Syntax { reason: &'static str, pos: usize },
    /// Unrecognized UCUM unit atom.
    UnknownUnit { symbol: String },
    /// Source and target UCUM units have incompatible SI dimensions.
    DimensionMismatch { from: DimVec, to: DimVec },
    /// Numeric, rational, or dimensional exponent arithmetic overflowed.
    Overflow,
    /// Decimal scale exceeded [`crate::MAX_SCALE`].
    ScaleOutOfBounds { scale: u8, max_scale: u8 },
}

impl UcumError {
    /// Returns the canonical diagnostic code for this UCUM error.
    #[must_use]
    pub const fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::Syntax { .. } => ERR_UCUM_SYNTAX,
            Self::UnknownUnit { .. } => ERR_UCUM_UNKNOWN_UNIT,
            Self::DimensionMismatch { .. } => ERR_UCUM_DIM_MISMATCH,
            Self::Overflow | Self::ScaleOutOfBounds { .. } => ERR_UCUM_OVERFLOW,
        }
    }
}

impl fmt::Display for UcumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { reason, pos } => {
                write!(f, "[{ERR_UCUM_SYNTAX}] {reason} at byte {pos}")
            }
            Self::UnknownUnit { symbol } => {
                write!(f, "[{ERR_UCUM_UNKNOWN_UNIT}] unknown UCUM unit '{symbol}'")
            }
            Self::DimensionMismatch { from, to } => write!(
                f,
                "[{ERR_UCUM_DIM_MISMATCH}] incompatible SI dimensions: {from:?} vs {to:?}"
            ),
            Self::Overflow => write!(f, "[{ERR_UCUM_OVERFLOW}] UCUM arithmetic overflow"),
            Self::ScaleOutOfBounds { scale, max_scale } => write!(
                f,
                "[{ERR_UCUM_OVERFLOW}] decimal scale {scale} exceeds MAX_SCALE {max_scale}"
            ),
        }
    }
}

impl std::error::Error for UcumError {}

impl From<NumericError> for UcumError {
    fn from(err: NumericError) -> Self {
        match err {
            NumericError::Overflow | NumericError::DivisionByZero => Self::Overflow,
            NumericError::DimensionMismatch => Self::DimensionMismatch {
                from: DimVec::DIMENSIONLESS,
                to: DimVec::DIMENSIONLESS,
            },
            NumericError::ScaleOutOfBounds { scale, max_scale } => {
                Self::ScaleOutOfBounds { scale, max_scale }
            }
        }
    }
}

impl From<RationalError> for UcumError {
    fn from(err: RationalError) -> Self {
        match err {
            RationalError::ScaleOutOfBounds { scale, max_scale } => {
                Self::ScaleOutOfBounds { scale, max_scale }
            }
            RationalError::ZeroDenominator
            | RationalError::DivisionByZero
            | RationalError::Overflow => Self::Overflow,
        }
    }
}

/// Parsed UCUM unit consisting of its canonical $\mathbb{Z}^7$ SI dimension vector
/// and exact rational scaling factor relative to coherent SI base units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UcumUnit {
    /// Canonical SI base-dimension exponent vector `(m, kg, s, A, K, mol, cd)`.
    pub dim: DimVec,
    /// Exact scaling factor relative to the coherent SI unit (`1 / 1` for coherent SI units).
    pub si_factor: Rational,
}

impl UcumUnit {
    /// Dimensionless unity (`"1"`).
    pub const ONE: Self = Self {
        dim: DimVec::DIMENSIONLESS,
        si_factor: Rational::ONE,
    };

    /// Multiplies two UCUM units (`self * rhs`), adding dimensions and multiplying factors.
    pub fn checked_mul(self, rhs: Self) -> Result<Self, UcumError> {
        let dim = match self.dim.checked_dim_mul(rhs.dim) {
            Ok(d) => d,
            Err(_) => return Err(UcumError::Overflow),
        };
        let si_factor = match self.si_factor.checked_mul(rhs.si_factor) {
            Ok(f) => f,
            Err(_) => return Err(UcumError::Overflow),
        };
        Ok(Self { dim, si_factor })
    }

    /// Divides two UCUM units (`self / rhs`), subtracting dimensions and dividing factors.
    pub fn checked_div(self, rhs: Self) -> Result<Self, UcumError> {
        let dim = match self.dim.checked_dim_div(rhs.dim) {
            Ok(d) => d,
            Err(_) => return Err(UcumError::Overflow),
        };
        let si_factor = match self.si_factor.checked_div(rhs.si_factor) {
            Ok(f) => f,
            Err(_) => return Err(UcumError::Overflow),
        };
        Ok(Self { dim, si_factor })
    }

    /// Raises this UCUM unit to an integer power `exp`.
    pub fn checked_pow(self, exp: i8) -> Result<Self, UcumError> {
        let dim = match dim_pow(self.dim, exp) {
            Ok(d) => d,
            Err(e) => return Err(e),
        };
        let si_factor = match rational_pow(self.si_factor, exp) {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        Ok(Self { dim, si_factor })
    }
}

/// Parses a case-sensitive UCUM unit expression into its canonical [`UcumUnit`].
pub fn parse_ucum(input: &str) -> Result<UcumUnit, UcumError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(UcumError::Syntax {
            reason: "UCUM unit expression cannot be empty",
            pos: 0,
        });
    }
    let mut parser = UcumParser {
        bytes: trimmed.as_bytes(),
        pos: 0,
    };
    let unit = parser.parse_expr(0)?;
    if parser.pos != parser.bytes.len() {
        return Err(UcumError::Syntax {
            reason: "unexpected trailing tokens in UCUM expression",
            pos: parser.pos,
        });
    }
    Ok(unit)
}

/// Returns the exact rational conversion factor `from / to` when `from` and `to`
/// share identical SI dimensions.
pub fn conversion_factor(from: &UcumUnit, to: &UcumUnit) -> Result<Rational, UcumError> {
    if !from.dim.const_eq(to.dim) {
        return Err(UcumError::DimensionMismatch {
            from: from.dim,
            to: to.dim,
        });
    }
    match from.si_factor.checked_div(to.si_factor) {
        Ok(r) => Ok(r),
        Err(_) => Err(UcumError::Overflow),
    }
}

/// Converts an exact [`Rational`] value from unit `from` to dimensionally compatible unit `to`.
pub fn convert_rational(
    value: Rational,
    from: &UcumUnit,
    to: &UcumUnit,
) -> Result<Rational, UcumError> {
    let factor = match conversion_factor(from, to) {
        Ok(f) => f,
        Err(e) => return Err(e),
    };
    match value.checked_mul(factor) {
        Ok(r) => Ok(r),
        Err(_) => Err(UcumError::Overflow),
    }
}

/// Converts a fixed-point [`Decimal<SCALE>`] value from unit `from` to unit `to`
/// using exact rational arithmetic and the specified [`RoundingMode`].
pub fn convert_decimal<const SCALE: u8>(
    value: Decimal<SCALE>,
    from: &UcumUnit,
    to: &UcumUnit,
    mode: RoundingMode,
) -> Result<Decimal<SCALE>, UcumError> {
    if !from.dim.const_eq(to.dim) {
        return Err(UcumError::DimensionMismatch {
            from: from.dim,
            to: to.dim,
        });
    }
    let scale_pow = match pow10_u128(SCALE) {
        Ok(v) => v,
        Err(NumericError::ScaleOutOfBounds { scale, max_scale }) => {
            return Err(UcumError::ScaleOutOfBounds { scale, max_scale });
        }
        Err(_) => return Err(UcumError::Overflow),
    };
    if scale_pow > i128::MAX as u128 {
        return Err(UcumError::Overflow);
    }
    let val_rat = match Rational::new(value.mantissa(), scale_pow as i128) {
        Ok(r) => r,
        Err(_) => return Err(UcumError::Overflow),
    };
    let converted = match convert_rational(val_rat, from, to) {
        Ok(r) => r,
        Err(e) => return Err(e),
    };
    let scaled_mantissa = match converted.to_scaled_decimal(SCALE, mode) {
        Ok(m) => m,
        Err(RationalError::ScaleOutOfBounds { scale, max_scale }) => {
            return Err(UcumError::ScaleOutOfBounds { scale, max_scale });
        }
        Err(_) => return Err(UcumError::Overflow),
    };
    Ok(Decimal::from_mantissa(scaled_mantissa))
}

/// Convenience helper parsing `from_expr` and `to_expr` and converting `value` exactly.
pub fn convert_ucum_rational(
    value: Rational,
    from_expr: &str,
    to_expr: &str,
) -> Result<Rational, UcumError> {
    let from = parse_ucum(from_expr)?;
    let to = parse_ucum(to_expr)?;
    convert_rational(value, &from, &to)
}

/// Convenience helper parsing `from_expr` and `to_expr` and converting `Decimal<SCALE>`.
pub fn convert_ucum_decimal<const SCALE: u8>(
    value: Decimal<SCALE>,
    from_expr: &str,
    to_expr: &str,
    mode: RoundingMode,
) -> Result<Decimal<SCALE>, UcumError> {
    let from = parse_ucum(from_expr)?;
    let to = parse_ucum(to_expr)?;
    convert_decimal(value, &from, &to, mode)
}

struct UcumParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> UcumParser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self, depth: usize) -> Result<UcumUnit, UcumError> {
        if depth > MAX_PAREN_DEPTH {
            return Err(UcumError::Syntax {
                reason: "maximum UCUM parenthesization depth exceeded",
                pos: self.pos,
            });
        }
        let mut acc = if self.peek() == Some(b'/') {
            self.pos += 1;
            let denom = self.parse_term(depth)?;
            UcumUnit::ONE.checked_div(denom)?
        } else {
            self.parse_term(depth)?
        };

        while let Some(op) = self.peek() {
            match op {
                b'.' => {
                    self.pos += 1;
                    let rhs = self.parse_term(depth)?;
                    acc = acc.checked_mul(rhs)?;
                }
                b'/' => {
                    self.pos += 1;
                    let rhs = self.parse_term(depth)?;
                    acc = acc.checked_div(rhs)?;
                }
                b')' if depth > 0 => break,
                _ => {
                    return Err(UcumError::Syntax {
                        reason: "expected '.', '/', or end of UCUM unit expression",
                        pos: self.pos,
                    });
                }
            }
        }
        Ok(acc)
    }

    fn parse_term(&mut self, depth: usize) -> Result<UcumUnit, UcumError> {
        let base = match self.peek() {
            Some(b'(') => {
                self.pos += 1;
                let inner = self.parse_expr(depth + 1)?;
                if self.peek() != Some(b')') {
                    return Err(UcumError::Syntax {
                        reason: "missing closing ')' in UCUM expression",
                        pos: self.pos,
                    });
                }
                self.pos += 1;
                inner
            }
            Some(b'1') => {
                self.pos += 1;
                UcumUnit::ONE
            }
            Some(b) if b.is_ascii_alphabetic() => self.parse_atom()?,
            _ => {
                return Err(UcumError::Syntax {
                    reason: "expected UCUM unit atom or '('",
                    pos: self.pos,
                });
            }
        };

        if let Some(exp) = self.parse_optional_exponent()? {
            base.checked_pow(exp)
        } else {
            Ok(base)
        }
    }

    fn parse_atom(&mut self) -> Result<UcumUnit, UcumError> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphabetic() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let slice = self.bytes.get(start..self.pos).ok_or(UcumError::Syntax {
            reason: "invalid UCUM atom slice",
            pos: start,
        })?;
        let sym = std::str::from_utf8(slice).map_err(|_| UcumError::Syntax {
            reason: "non-UTF-8 UCUM unit symbol",
            pos: start,
        })?;
        lookup_ucum_atom(sym)
    }

    fn parse_optional_exponent(&mut self) -> Result<Option<i8>, UcumError> {
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_signed_i8()?;
            return Ok(Some(exp));
        }
        if matches!(self.peek(), Some(b'+' | b'-' | b'0'..=b'9')) {
            let exp = self.parse_signed_i8()?;
            return Ok(Some(exp));
        }
        Ok(None)
    }

    fn parse_signed_i8(&mut self) -> Result<i8, UcumError> {
        let start = self.pos;
        let neg = match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                true
            }
            Some(b'+') => {
                self.pos += 1;
                false
            }
            _ => false,
        };
        let digit_start = self.pos;
        let mut mag: i16 = 0;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                let d = i16::from(b - b'0');
                mag = mag
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(d))
                    .ok_or(UcumError::Overflow)?;
                if mag > 200 {
                    return Err(UcumError::Overflow);
                }
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == digit_start {
            return Err(UcumError::Syntax {
                reason: "expected integer exponent digits",
                pos: start,
            });
        }
        let signed = if neg { -mag } else { mag };
        i8::try_from(signed).map_err(|_| UcumError::Overflow)
    }
}

fn lookup_ucum_atom(sym: &str) -> Result<UcumUnit, UcumError> {
    if let Some(base) = lookup_base_unit(sym) {
        return Ok(base);
    }
    // Check 1-byte metric prefix + base unit atom (e.g., km, cm, mm, ms, us, kg).
    let mut chars = sym.char_indices();
    if let Some((_, first_ch)) = chars.next()
        && let Some((rest_idx, _)) = chars.next()
        && let Some(prefix_factor) = lookup_si_prefix(first_ch)
        && let Some(rest) = sym.get(rest_idx..)
        && let Some(base) = lookup_base_unit(rest)
    {
        let si_factor = base
            .si_factor
            .checked_mul(prefix_factor)
            .map_err(|_| UcumError::Overflow)?;
        return Ok(UcumUnit {
            dim: base.dim,
            si_factor,
        });
    }
    Err(UcumError::UnknownUnit {
        symbol: sym.to_owned(),
    })
}

#[must_use]
const fn lookup_base_unit(sym: &str) -> Option<UcumUnit> {
    let bytes = sym.as_bytes();
    match bytes {
        b"m" => Some(UcumUnit {
            dim: DimVec::METER,
            si_factor: Rational::ONE,
        }),
        b"g" => Some(UcumUnit {
            dim: DimVec::KILOGRAM,
            si_factor: rational_one_over(1_000),
        }),
        b"s" => Some(UcumUnit {
            dim: DimVec::SECOND,
            si_factor: Rational::ONE,
        }),
        b"A" => Some(UcumUnit {
            dim: DimVec::AMPERE,
            si_factor: Rational::ONE,
        }),
        b"K" => Some(UcumUnit {
            dim: DimVec::KELVIN,
            si_factor: Rational::ONE,
        }),
        b"mol" => Some(UcumUnit {
            dim: DimVec::MOLE,
            si_factor: Rational::ONE,
        }),
        b"cd" => Some(UcumUnit {
            dim: DimVec::CANDELA,
            si_factor: Rational::ONE,
        }),
        // Coherent SI derived units
        b"Hz" => Some(UcumUnit {
            dim: DimVec {
                s: -1,
                ..DimVec::DIMENSIONLESS
            },
            si_factor: Rational::ONE,
        }),
        b"N" => Some(UcumUnit {
            dim: DimVec {
                m: 1,
                kg: 1,
                s: -2,
                ..DimVec::DIMENSIONLESS
            },
            si_factor: Rational::ONE,
        }),
        b"Pa" => Some(UcumUnit {
            dim: DimVec {
                m: -1,
                kg: 1,
                s: -2,
                ..DimVec::DIMENSIONLESS
            },
            si_factor: Rational::ONE,
        }),
        b"J" => Some(UcumUnit {
            dim: DimVec {
                m: 2,
                kg: 1,
                s: -2,
                ..DimVec::DIMENSIONLESS
            },
            si_factor: Rational::ONE,
        }),
        b"W" => Some(UcumUnit {
            dim: DimVec {
                m: 2,
                kg: 1,
                s: -3,
                ..DimVec::DIMENSIONLESS
            },
            si_factor: Rational::ONE,
        }),
        b"V" => Some(UcumUnit {
            dim: DimVec {
                m: 2,
                kg: 1,
                s: -3,
                a: -1,
                ..DimVec::DIMENSIONLESS
            },
            si_factor: Rational::ONE,
        }),
        _ => None,
    }
}

#[must_use]
const fn lookup_si_prefix(prefix: char) -> Option<Rational> {
    match prefix {
        'G' => Some(Rational::from_int(1_000_000_000)),
        'M' => Some(Rational::from_int(1_000_000)),
        'k' => Some(Rational::from_int(1_000)),
        'h' => Some(Rational::from_int(100)),
        'd' => Some(rational_one_over(10)),
        'c' => Some(rational_one_over(100)),
        'm' => Some(rational_one_over(1_000)),
        'u' => Some(rational_one_over(1_000_000)),
        'n' => Some(rational_one_over(1_000_000_000)),
        'p' => Some(rational_one_over(1_000_000_000_000)),
        _ => None,
    }
}

const fn rational_one_over(den: i128) -> Rational {
    match Rational::new(1, den) {
        Ok(r) => r,
        Err(_) => Rational::ZERO,
    }
}

fn dim_pow(dim: DimVec, exp: i8) -> Result<DimVec, UcumError> {
    let (Some(m), Some(kg), Some(s), Some(a), Some(k), Some(mol), Some(cd)) = (
        dim.m.checked_mul(exp),
        dim.kg.checked_mul(exp),
        dim.s.checked_mul(exp),
        dim.a.checked_mul(exp),
        dim.k.checked_mul(exp),
        dim.mol.checked_mul(exp),
        dim.cd.checked_mul(exp),
    ) else {
        return Err(UcumError::Overflow);
    };
    Ok(DimVec {
        m,
        kg,
        s,
        a,
        k,
        mol,
        cd,
    })
}

fn rational_pow(base: Rational, exp: i8) -> Result<Rational, UcumError> {
    if exp == 0 {
        return Ok(Rational::ONE);
    }
    let step = if exp < 0 {
        match Rational::ONE.checked_div(base) {
            Ok(r) => r,
            Err(_) => return Err(UcumError::Overflow),
        }
    } else {
        base
    };
    let mut count = exp.unsigned_abs();
    let mut acc = Rational::ONE;
    while count > 0 {
        acc = match acc.checked_mul(step) {
            Ok(v) => v,
            Err(_) => return Err(UcumError::Overflow),
        };
        count -= 1;
    }
    Ok(acc)
}

#[cfg(test)]
mod ucum_tests {
    use super::*;

    #[test]
    fn parses_all_required_si_base_and_derived_units() {
        let m = parse_ucum("m").expect("m");
        assert_eq!(m.dim, DimVec::METER);
        assert_eq!(m.si_factor, Rational::ONE);

        let km = parse_ucum("km").expect("km");
        assert_eq!(km.dim, DimVec::METER);
        assert_eq!(km.si_factor, Rational::from_int(1_000));

        let cm = parse_ucum("cm").expect("cm");
        assert_eq!(cm.dim, DimVec::METER);
        assert_eq!(cm.si_factor, Rational::new(1, 100).unwrap());

        let mm = parse_ucum("mm").expect("mm");
        assert_eq!(mm.dim, DimVec::METER);
        assert_eq!(mm.si_factor, Rational::new(1, 1_000).unwrap());

        let s = parse_ucum("s").expect("s");
        assert_eq!(s.dim, DimVec::SECOND);

        let ms = parse_ucum("ms").expect("ms");
        assert_eq!(ms.si_factor, Rational::new(1, 1_000).unwrap());

        let us = parse_ucum("us").expect("us");
        assert_eq!(us.si_factor, Rational::new(1, 1_000_000).unwrap());

        let kg = parse_ucum("kg").expect("kg");
        assert_eq!(kg.dim, DimVec::KILOGRAM);
        assert_eq!(kg.si_factor, Rational::ONE);

        let g = parse_ucum("g").expect("g");
        assert_eq!(g.dim, DimVec::KILOGRAM);
        assert_eq!(g.si_factor, Rational::new(1, 1_000).unwrap());

        assert_eq!(parse_ucum("A").unwrap().dim, DimVec::AMPERE);
        assert_eq!(parse_ucum("K").unwrap().dim, DimVec::KELVIN);
        assert_eq!(parse_ucum("mol").unwrap().dim, DimVec::MOLE);
        assert_eq!(parse_ucum("cd").unwrap().dim, DimVec::CANDELA);

        assert_eq!(
            parse_ucum("N").unwrap().dim,
            parse_ucum("kg.m/s2").unwrap().dim
        );
        assert_eq!(parse_ucum("J").unwrap().dim, parse_ucum("N.m").unwrap().dim);
        assert_eq!(parse_ucum("W").unwrap().dim, parse_ucum("J/s").unwrap().dim);
        assert_eq!(parse_ucum("V").unwrap().dim, parse_ucum("W/A").unwrap().dim);
        assert_eq!(parse_ucum("Hz").unwrap().dim, parse_ucum("/s").unwrap().dim);
        assert_eq!(
            parse_ucum("Pa").unwrap().dim,
            parse_ucum("N/m2").unwrap().dim
        );
    }

    #[test]
    fn exact_rational_and_decimal_unit_conversions() {
        // 2.5 km == 250000 cm
        let km_val = Rational::new(5, 2).unwrap();
        let cm_val = convert_ucum_rational(km_val, "km", "cm").unwrap();
        assert_eq!(cm_val, Rational::from_int(250_000));

        // 1500 ms == 1.5 s (Decimal<2>)
        let ms_dec = Decimal::<2>::from_mantissa(150_000); // 1500.00 ms
        let s_dec = convert_ucum_decimal(ms_dec, "ms", "s", RoundingMode::HalfEven).unwrap();
        assert_eq!(s_dec.mantissa(), 150); // 1.50 s

        // 500 g == 0.5 kg
        let g_dec = Decimal::<3>::from_mantissa(500_000); // 500.000 g
        let kg_dec = convert_ucum_decimal(g_dec, "g", "kg", RoundingMode::HalfEven).unwrap();
        assert_eq!(kg_dec.mantissa(), 500); // 0.500 kg

        // 1 kW.h-free check: 1000 mW == 1 W, 1 kN == 1000 kg.m/s2
        assert_eq!(
            convert_ucum_rational(Rational::from_int(1_000), "mW", "W").unwrap(),
            Rational::ONE
        );
        assert_eq!(
            convert_ucum_rational(Rational::from_int(2), "kN", "kg.m.s-2").unwrap(),
            Rational::from_int(2_000)
        );

        // Incompatible dimensions rejected
        let err = convert_ucum_rational(Rational::ONE, "m", "s").unwrap_err();
        assert_eq!(err.diagnostic_code(), ERR_UCUM_DIM_MISMATCH);
    }
}
