//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Exact normalized rational arithmetic (`Rational`) with overflow-checked
//! operations, coherent total `Ord`/`Eq`/`Hash`, and exact decimal rounding.
//!
//! Representation invariant:
//! - `den > 0`
//! - `gcd(|num|, den) == 1`
//! - Zero is uniquely represented as `0 / 1`.

use std::cmp::Ordering;
use std::fmt;

/// Canonical diagnostic code for constructing a rational with denominator zero.
pub const ERR_NUM_RATIONAL_ZERO_DEN: &str = "E-NUM-RATIONAL-ZERO-DEN";
/// Canonical diagnostic code for dividing by a zero rational.
pub const ERR_NUM_RATIONAL_DIV_ZERO: &str = "E-NUM-RATIONAL-DIV-ZERO";
/// Canonical diagnostic code for `i128` overflow in rational arithmetic.
pub const ERR_NUM_RATIONAL_OVERFLOW: &str = "E-NUM-RATIONAL-OVERFLOW";
/// Canonical diagnostic code for out-of-range decimal scale conversion.
pub const ERR_NUM_RATIONAL_SCALE: &str = "E-NUM-RATIONAL-SCALE";

/// Maximum decimal scale supported by [`Rational::to_scaled_decimal`].
pub const MAX_RATIONAL_DECIMAL_SCALE: u8 = 38;

/// Deterministic rounding mode for [`Rational::to_scaled_decimal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoundingMode {
    /// Round ties to the nearest even integer (banker's rounding).
    HalfEven,
    /// Round ties away from zero.
    HalfUp,
    /// Truncate toward zero.
    Truncate,
    /// Round toward negative infinity.
    Floor,
    /// Round toward positive infinity.
    Ceil,
}

/// Errors produced by checked [`Rational`] construction and arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RationalError {
    /// Attempted to construct a rational with denominator `0`.
    ZeroDenominator,
    /// Attempted to divide by `0 / 1`.
    DivisionByZero,
    /// Intermediate or final `i128` value overflowed.
    Overflow,
    /// Requested decimal scale exceeded [`MAX_RATIONAL_DECIMAL_SCALE`].
    ScaleOutOfBounds { scale: u8, max_scale: u8 },
}

impl RationalError {
    /// Returns the canonical diagnostic code for this error.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ZeroDenominator => ERR_NUM_RATIONAL_ZERO_DEN,
            Self::DivisionByZero => ERR_NUM_RATIONAL_DIV_ZERO,
            Self::Overflow => ERR_NUM_RATIONAL_OVERFLOW,
            Self::ScaleOutOfBounds { .. } => ERR_NUM_RATIONAL_SCALE,
        }
    }
}

impl fmt::Display for RationalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroDenominator => {
                write!(f, "{}: rational denominator cannot be zero", self.code())
            }
            Self::DivisionByZero => {
                write!(f, "{}: rational division by zero", self.code())
            }
            Self::Overflow => {
                write!(f, "{}: rational i128 arithmetic overflow", self.code())
            }
            Self::ScaleOutOfBounds { scale, max_scale } => {
                write!(
                    f,
                    "{}: decimal scale {scale} exceeds maximum {max_scale}",
                    self.code()
                )
            }
        }
    }
}

impl std::error::Error for RationalError {}

/// Exact normalized rational number `num / den` with `den > 0` and `gcd(|num|, den) == 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rational {
    num: i128,
    den: i128,
}

impl Rational {
    /// Additive identity `0 / 1`.
    pub const ZERO: Self = Self { num: 0, den: 1 };

    /// Multiplicative identity `1 / 1`.
    pub const ONE: Self = Self { num: 1, den: 1 };

    /// Constructs a normalized [`Rational`] with `den > 0` and `gcd(|num|, den) == 1`.
    ///
    /// # Errors
    /// Returns [`RationalError::ZeroDenominator`] if `den == 0`, or
    /// [`RationalError::Overflow`] if sign normalization overflows `i128`.
    pub const fn new(num: i128, den: i128) -> Result<Self, RationalError> {
        if den == 0 {
            return Err(RationalError::ZeroDenominator);
        }
        if num == 0 {
            return Ok(Self::ZERO);
        }

        let is_negative = (num < 0) ^ (den < 0);
        let n_abs = num.unsigned_abs();
        let d_abs = den.unsigned_abs();
        let g = gcd_u128(n_abs, d_abs);
        let n_red = n_abs / g;
        let d_red = d_abs / g;

        let max_pos = i128::MAX as u128;
        if d_red > max_pos {
            return Err(RationalError::Overflow);
        }
        let den_out = d_red as i128;

        let num_out = if is_negative {
            let min_mag = max_pos + 1;
            if n_red > min_mag {
                return Err(RationalError::Overflow);
            }
            if n_red == min_mag {
                i128::MIN
            } else {
                -(n_red as i128)
            }
        } else {
            if n_red > max_pos {
                return Err(RationalError::Overflow);
            }
            n_red as i128
        };

        Ok(Self {
            num: num_out,
            den: den_out,
        })
    }

    /// Constructs an exact integer rational `value / 1`.
    #[must_use]
    pub const fn from_int(value: i128) -> Self {
        Self { num: value, den: 1 }
    }

    /// Returns the normalized numerator.
    #[must_use]
    pub const fn num(self) -> i128 {
        self.num
    }

    /// Returns the strictly positive normalized denominator.
    #[must_use]
    pub const fn den(self) -> i128 {
        self.den
    }

    /// Returns `true` iff this rational equals `0 / 1`.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.num == 0
    }

    /// Returns `true` iff this rational is strictly negative.
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.num < 0
    }

    /// Checked negation (`-self`).
    ///
    /// # Errors
    /// Returns [`RationalError::Overflow`] if `self.num == i128::MIN`.
    pub const fn neg(self) -> Result<Self, RationalError> {
        match self.num.checked_neg() {
            Some(n) => Ok(Self {
                num: n,
                den: self.den,
            }),
            None => Err(RationalError::Overflow),
        }
    }

    /// Checked absolute value (`|self|`).
    ///
    /// # Errors
    /// Returns [`RationalError::Overflow`] if `self.num == i128::MIN`.
    pub const fn abs(self) -> Result<Self, RationalError> {
        match self.num.checked_abs() {
            Some(n) => Ok(Self {
                num: n,
                den: self.den,
            }),
            None => Err(RationalError::Overflow),
        }
    }

    /// Overflow-checked addition (`self + rhs`) with pre-reduction by `gcd(den1, den2)`.
    ///
    /// # Errors
    /// Returns [`RationalError::Overflow`] if the intermediate or final value overflows `i128`.
    pub const fn checked_add(self, rhs: Self) -> Result<Self, RationalError> {
        let g = gcd_u128(self.den.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let d1 = self.den / g;
        let d2 = rhs.den / g;

        let lhs_term = match self.num.checked_mul(d2) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let rhs_term = match rhs.num.checked_mul(d1) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let sum_num = match lhs_term.checked_add(rhs_term) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let common_den = match d1.checked_mul(rhs.den) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        Self::new(sum_num, common_den)
    }

    /// Overflow-checked subtraction (`self - rhs`) with pre-reduction by `gcd(den1, den2)`.
    ///
    /// # Errors
    /// Returns [`RationalError::Overflow`] if the intermediate or final value overflows `i128`.
    pub const fn checked_sub(self, rhs: Self) -> Result<Self, RationalError> {
        let g = gcd_u128(self.den.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let d1 = self.den / g;
        let d2 = rhs.den / g;

        let lhs_term = match self.num.checked_mul(d2) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let rhs_term = match rhs.num.checked_mul(d1) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let diff_num = match lhs_term.checked_sub(rhs_term) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let common_den = match d1.checked_mul(rhs.den) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        Self::new(diff_num, common_den)
    }

    /// Overflow-checked multiplication (`self * rhs`) with cross-cancellation.
    ///
    /// # Errors
    /// Returns [`RationalError::Overflow`] if the product overflows `i128`.
    pub const fn checked_mul(self, rhs: Self) -> Result<Self, RationalError> {
        if self.num == 0 || rhs.num == 0 {
            return Ok(Self::ZERO);
        }
        let g1 = gcd_u128(self.num.unsigned_abs(), rhs.den.unsigned_abs());
        let g2 = gcd_u128(rhs.num.unsigned_abs(), self.den.unsigned_abs());

        let is_negative = (self.num < 0) ^ (rhs.num < 0);
        let n1 = self.num.unsigned_abs() / g1;
        let n2 = rhs.num.unsigned_abs() / g2;
        let d1 = self.den.unsigned_abs() / g2;
        let d2 = rhs.den.unsigned_abs() / g1;

        let n_prod = match n1.checked_mul(n2) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let d_prod = match d1.checked_mul(d2) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };

        let max_pos = i128::MAX as u128;
        if d_prod > max_pos {
            return Err(RationalError::Overflow);
        }
        let den_out = d_prod as i128;

        let num_out = if is_negative {
            let min_mag = max_pos + 1;
            if n_prod > min_mag {
                return Err(RationalError::Overflow);
            }
            if n_prod == min_mag {
                i128::MIN
            } else {
                -(n_prod as i128)
            }
        } else {
            if n_prod > max_pos {
                return Err(RationalError::Overflow);
            }
            n_prod as i128
        };

        Ok(Self {
            num: num_out,
            den: den_out,
        })
    }

    /// Overflow-checked division (`self / rhs`).
    ///
    /// # Errors
    /// Returns [`RationalError::DivisionByZero`] if `rhs == 0`, or
    /// [`RationalError::Overflow`] if the quotient overflows `i128`.
    pub const fn checked_div(self, rhs: Self) -> Result<Self, RationalError> {
        if rhs.num == 0 {
            return Err(RationalError::DivisionByZero);
        }
        let recip = match Self::new(rhs.den, rhs.num) {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        self.checked_mul(recip)
    }

    /// Converts this rational into a scaled base-10 integer mantissa (`round(self * 10^scale)`)
    /// using the specified [`RoundingMode`].
    ///
    /// # Errors
    /// Returns [`RationalError::ScaleOutOfBounds`] if `scale > MAX_RATIONAL_DECIMAL_SCALE`,
    /// or [`RationalError::Overflow`] if the rounded mantissa exceeds `i128`.
    pub const fn to_scaled_decimal(
        self,
        scale: u8,
        mode: RoundingMode,
    ) -> Result<i128, RationalError> {
        if scale > MAX_RATIONAL_DECIMAL_SCALE {
            return Err(RationalError::ScaleOutOfBounds {
                scale,
                max_scale: MAX_RATIONAL_DECIMAL_SCALE,
            });
        }
        if self.num == 0 {
            return Ok(0);
        }

        let factor = match 10u128.checked_pow(scale as u32) {
            Some(v) => v,
            None => return Err(RationalError::Overflow),
        };
        let (hi, lo) = mul_u128_wide(self.num.unsigned_abs(), factor);
        let den = self.den.unsigned_abs();
        let (quot, rem) = match div_rem_u256_by_u128(hi, lo, den) {
            Some(pair) => pair,
            None => return Err(RationalError::Overflow),
        };

        let is_neg = self.num < 0;
        let round_up = if rem == 0 {
            false
        } else {
            match mode {
                RoundingMode::Truncate => false,
                RoundingMode::Floor => is_neg,
                RoundingMode::Ceil => !is_neg,
                RoundingMode::HalfUp => {
                    // rem * 2 >= den  <=>  rem >= den - rem
                    rem >= den - rem
                }
                RoundingMode::HalfEven => {
                    let other = den - rem;
                    if rem > other {
                        true
                    } else if rem < other {
                        false
                    } else {
                        (quot & 1) == 1
                    }
                }
            }
        };

        let rounded_mag = if round_up {
            match quot.checked_add(1) {
                Some(v) => v,
                None => return Err(RationalError::Overflow),
            }
        } else {
            quot
        };

        let max_pos = i128::MAX as u128;
        if is_neg {
            let min_mag = max_pos + 1;
            if rounded_mag > min_mag {
                return Err(RationalError::Overflow);
            }
            if rounded_mag == min_mag {
                Ok(i128::MIN)
            } else {
                Ok(-(rounded_mag as i128))
            }
        } else {
            if rounded_mag > max_pos {
                return Err(RationalError::Overflow);
            }
            Ok(rounded_mag as i128)
        }
    }

    /// Returns a best-effort IEEE-754 `f64` approximation (for display/telemetry only).
    #[must_use]
    pub const fn to_f64_approx(self) -> f64 {
        (self.num as f64) / (self.den as f64)
    }
}

impl Ord for Rational {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.num == other.num && self.den == other.den {
            return Ordering::Equal;
        }
        match (self.num.cmp(&0), other.num.cmp(&0)) {
            (Ordering::Less, Ordering::Equal | Ordering::Greater) => return Ordering::Less,
            (Ordering::Equal, Ordering::Greater) => return Ordering::Less,
            (Ordering::Greater, Ordering::Equal | Ordering::Less) => return Ordering::Greater,
            (Ordering::Equal, Ordering::Less) => return Ordering::Greater,
            (Ordering::Equal, Ordering::Equal) => return Ordering::Equal,
            _ => {}
        }

        let lhs = mul_u128_wide(self.num.unsigned_abs(), other.den.unsigned_abs());
        let rhs = mul_u128_wide(other.num.unsigned_abs(), self.den.unsigned_abs());
        let mag_ord = lhs.cmp(&rhs);
        if self.num < 0 {
            mag_ord.reverse()
        } else {
            mag_ord
        }
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

#[inline]
const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

#[inline]
const fn mul_u128_wide(a: u128, b: u128) -> (u128, u128) {
    let a_lo = a & 0xFFFF_FFFF_FFFF_FFFF;
    let a_hi = a >> 64;
    let b_lo = b & 0xFFFF_FFFF_FFFF_FFFF;
    let b_hi = b >> 64;

    let p0 = a_lo * b_lo;
    let p1 = a_lo * b_hi;
    let p2 = a_hi * b_lo;
    let p3 = a_hi * b_hi;

    let mid1 = (p0 >> 64) + (p1 & 0xFFFF_FFFF_FFFF_FFFF) + (p2 & 0xFFFF_FFFF_FFFF_FFFF);
    let lo = (p0 & 0xFFFF_FFFF_FFFF_FFFF) | ((mid1 & 0xFFFF_FFFF_FFFF_FFFF) << 64);
    let hi = p3 + (p1 >> 64) + (p2 >> 64) + (mid1 >> 64);
    (hi, lo)
}

/// Exact 256-bit by 128-bit unsigned division returning `(quotient, remainder)`.
/// Returns `None` if `den == 0` or the quotient overflows `u128` (`hi >= den`).
const fn div_rem_u256_by_u128(hi: u128, lo: u128, den: u128) -> Option<(u128, u128)> {
    if den == 0 || hi >= den {
        return None;
    }
    let mut rem = hi;
    let mut quot: u128 = 0;
    let mut bit: u32 = 128;
    while bit > 0 {
        bit -= 1;
        let next_bit = (lo >> bit) & 1;
        let overflow_bit = rem >> 127;
        rem = (rem << 1) | next_bit;
        if overflow_bit != 0 || rem >= den {
            rem = rem.wrapping_sub(den);
            quot |= 1u128 << bit;
        }
    }
    Some((quot, rem))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn rational_add_exact_one_third_plus_one_sixth_equals_one_half() {
        let one_third = Rational::new(1, 3).expect("1/3 is valid");
        let one_sixth = Rational::new(1, 6).expect("1/6 is valid");
        let one_half = Rational::new(1, 2).expect("1/2 is valid");

        let sum = one_third
            .checked_add(one_sixth)
            .expect("1/3 + 1/6 succeeds");
        assert_eq!(sum, one_half);
        assert_eq!(sum.num(), 1);
        assert_eq!(sum.den(), 2);
        assert_eq!(sum.to_string(), "1/2");
    }

    #[test]
    fn rational_normalization_and_zero_denominator_rejection() {
        assert_eq!(Rational::new(1, 0), Err(RationalError::ZeroDenominator));
        assert_eq!(Rational::new(0, 0), Err(RationalError::ZeroDenominator));

        let neg_norm = Rational::new(6, -9).expect("6/-9 normalizes");
        assert_eq!(neg_norm.num(), -2);
        assert_eq!(neg_norm.den(), 3);

        let zero_norm = Rational::new(0, -42).expect("0/-42 normalizes to 0/1");
        assert_eq!(zero_norm, Rational::ZERO);
        assert_eq!(zero_norm.den(), 1);
    }

    #[test]
    fn rational_mul_div_sub_neg_abs_and_overflow_safety() {
        let a = Rational::new(2, 3).expect("2/3");
        let b = Rational::new(9, 4).expect("9/4");
        assert_eq!(a.checked_mul(b), Rational::new(3, 2));
        assert_eq!(a.checked_div(b), Rational::new(8, 27));
        assert_eq!(
            a.checked_div(Rational::ZERO),
            Err(RationalError::DivisionByZero)
        );
        assert_eq!(a.checked_sub(b), Rational::new(-19, 12));
        assert_eq!(a.neg(), Rational::new(-2, 3));
        assert_eq!(
            Rational::new(-5, 7).expect("-5/7").abs(),
            Rational::new(5, 7)
        );

        let huge = Rational::from_int(i128::MAX);
        assert_eq!(
            huge.checked_add(Rational::ONE),
            Err(RationalError::Overflow)
        );
        assert_eq!(
            Rational::from_int(i128::MIN).neg(),
            Err(RationalError::Overflow)
        );
    }

    #[test]
    fn rational_total_order_and_decimal_rounding() {
        let mut set = BTreeSet::new();
        let vals = [
            Rational::new(1, 2).expect("1/2"),
            Rational::new(-1, 3).expect("-1/3"),
            Rational::new(2, 4).expect("2/4 == 1/2"),
            Rational::ZERO,
            Rational::new(-2, 3).expect("-2/3"),
            Rational::new(i128::MAX - 1, i128::MAX).expect("near 1"),
        ];
        for v in vals {
            set.insert(v);
        }
        let ordered: Vec<Rational> = set.into_iter().collect();
        assert_eq!(ordered.len(), 5);
        assert_eq!(ordered[0], Rational::new(-2, 3).expect("-2/3"));
        assert_eq!(ordered[1], Rational::new(-1, 3).expect("-1/3"));
        assert_eq!(ordered[2], Rational::ZERO);
        assert_eq!(ordered[3], Rational::new(1, 2).expect("1/2"));
        assert_eq!(
            ordered[4],
            Rational::new(i128::MAX - 1, i128::MAX).expect("near 1")
        );

        let half = Rational::new(5, 2).expect("2.5");
        assert_eq!(half.to_scaled_decimal(0, RoundingMode::HalfEven), Ok(2));
        assert_eq!(half.to_scaled_decimal(0, RoundingMode::HalfUp), Ok(3));
        assert_eq!(half.to_scaled_decimal(2, RoundingMode::HalfEven), Ok(250));
        assert!((half.to_f64_approx() - 2.5).abs() < 1e-12);
    }
}
