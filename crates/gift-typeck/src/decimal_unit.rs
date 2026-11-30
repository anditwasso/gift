//! Exact fixed-scale decimal arithmetic (`Decimal`) and SI 7-dimensional unit
//! algebra (`Dimension`, `UnitExpr`) for `gift-typeck`.
//!
//! Conforms to `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §4.5 and
//! `spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md` §2:
//! - Fixed-scale `Decimal` backed by `i128` with `0 <= scale <= 18`.
//! - No `NaN`, `Inf`, or `-0`.
//! - Multiplication and division use exact 256-bit unsigned intermediates with a
//!   single Euclidean division to prevent double rounding, plus overflow-free
//!   midpoint comparison `cmp(r, d - r)`.
//! - SI 7-dimensional exponent vector `[i8; 7]` (`Length`, `Mass`, `Time`,
//!   `Current`, `Temperature`, `Amount`, `Luminosity`) with checked algebra.

use std::cmp::Ordering;
use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Maximum permitted decimal fractional scale (`0..=18`).
pub const MAX_DECIMAL_SCALE: u8 = 18;

/// Deterministic rounding policy for `Decimal` rescale, multiplication, and division.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundingMode {
    /// Round to nearest; ties round to even digit (banker's rounding).
    HalfEven,
    /// Round to nearest; ties round away from zero.
    HalfUp,
    /// Round toward negative infinity (`-inf`).
    Floor,
    /// Round toward positive infinity (`+inf`).
    Ceil,
    /// Round toward zero (truncation).
    Trunc,
}

/// Errors produced by `Decimal` construction, parsing, and arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecimalError {
    /// Requested scale exceeds `MAX_DECIMAL_SCALE` (18).
    ScaleOutOfRange { scale: u8, max: u8 },
    /// Result cannot be represented in `i128` at the target scale.
    Overflow,
    /// Division by a zero `Decimal`.
    DivisionByZero,
    /// Input string is not a valid decimal literal.
    InvalidFormat,
}

impl fmt::Display for DecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ScaleOutOfRange { scale, max } => {
                write!(f, "decimal scale {scale} exceeds maximum allowed scale {max}")
            }
            Self::Overflow => write!(f, "decimal arithmetic overflow"),
            Self::DivisionByZero => write!(f, "decimal division by zero"),
            Self::InvalidFormat => write!(f, "invalid decimal string format"),
        }
    }
}

impl Error for DecimalError {}

/// Exact fixed-scale decimal number backed by `i128` (`value = mantissa * 10^-scale`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Decimal {
    mantissa: i128,
    scale: u8,
}

impl Decimal {
    /// Constructs a `Decimal` with the given `mantissa` and `scale` (`0..=18`).
    pub const fn new(mantissa: i128, scale: u8) -> Result<Self, DecimalError> {
        if scale > MAX_DECIMAL_SCALE {
            return Err(DecimalError::ScaleOutOfRange {
                scale,
                max: MAX_DECIMAL_SCALE,
            });
        }
        Ok(Self { mantissa, scale })
    }

    /// Constructs a zero `Decimal` at the requested `scale` (`0..=18`).
    pub const fn zero(scale: u8) -> Result<Self, DecimalError> {
        Self::new(0, scale)
    }

    /// Constructs an integer `Decimal` with `scale = 0`.
    #[must_use]
    pub const fn from_i128(value: i128) -> Self {
        Self {
            mantissa: value,
            scale: 0,
        }
    }

    /// Returns the unscaled signed mantissa.
    #[must_use]
    pub const fn mantissa(self) -> i128 {
        self.mantissa
    }

    /// Returns the fixed decimal scale (`0..=18`).
    #[must_use]
    pub const fn scale(self) -> u8 {
        self.scale
    }

    /// Returns `true` if the numeric value is zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    /// Returns `true` if the numeric value is strictly negative.
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.mantissa < 0
    }

    /// Checked negation (`-self`).
    pub const fn checked_neg(self) -> Result<Self, DecimalError> {
        match self.mantissa.checked_neg() {
            Some(m) => Ok(Self {
                mantissa: m,
                scale: self.scale,
            }),
            None => Err(DecimalError::Overflow),
        }
    }

    /// Checked absolute value (`|self|`).
    pub const fn checked_abs(self) -> Result<Self, DecimalError> {
        match self.mantissa.checked_abs() {
            Some(m) => Ok(Self {
                mantissa: m,
                scale: self.scale,
            }),
            None => Err(DecimalError::Overflow),
        }
    }

    /// Rescales `self` to `new_scale` (`0..=18`) using `mode` when reducing precision.
    pub fn rescale(self, new_scale: u8, mode: RoundingMode) -> Result<Self, DecimalError> {
        if new_scale > MAX_DECIMAL_SCALE {
            return Err(DecimalError::ScaleOutOfRange {
                scale: new_scale,
                max: MAX_DECIMAL_SCALE,
            });
        }
        if new_scale == self.scale {
            return Ok(self);
        }
        if new_scale > self.scale {
            let factor = pow10_i128(new_scale - self.scale);
            let mantissa = self
                .mantissa
                .checked_mul(factor)
                .ok_or(DecimalError::Overflow)?;
            Ok(Self {
                mantissa,
                scale: new_scale,
            })
        } else {
            let divisor = U256::from_u128(pow10_u128(self.scale - new_scale));
            let neg = self.mantissa < 0;
            let num = U256::from_u128(self.mantissa.unsigned_abs());
            let mantissa = div_round_u256(num, divisor, neg, mode)?;
            Ok(Self {
                mantissa,
                scale: new_scale,
            })
        }
    }

    /// Checked addition, aligning both operands losslessly to `max(self.scale, rhs.scale)`.
    pub fn checked_add(self, rhs: Self) -> Result<Self, DecimalError> {
        let target_scale = self.scale.max(rhs.scale);
        let a = self.rescale_exact_up(target_scale)?;
        let b = rhs.rescale_exact_up(target_scale)?;
        let mantissa = a.checked_add(b).ok_or(DecimalError::Overflow)?;
        Ok(Self {
            mantissa,
            scale: target_scale,
        })
    }

    /// Checked subtraction, aligning both operands losslessly to `max(self.scale, rhs.scale)`.
    pub fn checked_sub(self, rhs: Self) -> Result<Self, DecimalError> {
        let target_scale = self.scale.max(rhs.scale);
        let a = self.rescale_exact_up(target_scale)?;
        let b = rhs.rescale_exact_up(target_scale)?;
        let mantissa = a.checked_sub(b).ok_or(DecimalError::Overflow)?;
        Ok(Self {
            mantissa,
            scale: target_scale,
        })
    }

    /// Checked multiplication at `target_scale = max(self.scale, rhs.scale)` using a
    /// single 256-bit Euclidean division with `mode` (no double rounding).
    pub fn checked_mul(self, rhs: Self, mode: RoundingMode) -> Result<Self, DecimalError> {
        self.checked_mul_to_scale(rhs, self.scale.max(rhs.scale), mode)
    }

    /// Checked multiplication rounded directly to an explicit `target_scale` (`0..=18`).
    pub fn checked_mul_to_scale(
        self,
        rhs: Self,
        target_scale: u8,
        mode: RoundingMode,
    ) -> Result<Self, DecimalError> {
        if target_scale > MAX_DECIMAL_SCALE {
            return Err(DecimalError::ScaleOutOfRange {
                scale: target_scale,
                max: MAX_DECIMAL_SCALE,
            });
        }
        if self.mantissa == 0 || rhs.mantissa == 0 {
            return Ok(Self {
                mantissa: 0,
                scale: target_scale,
            });
        }

        let neg = (self.mantissa < 0) ^ (rhs.mantissa < 0);
        let raw_prod = U256::mul_u128(self.mantissa.unsigned_abs(), rhs.mantissa.unsigned_abs());
        let combined_scale = self.scale + rhs.scale; // <= 36

        let mantissa = if combined_scale >= target_scale {
            let shift = combined_scale - target_scale; // <= 36
            let divisor = U256::from_u128(pow10_u128(shift));
            div_round_u256(raw_prod, divisor, neg, mode)?
        } else {
            let shift = target_scale - combined_scale; // <= 18
            let scaled = raw_prod
                .checked_mul_u128(pow10_u128(shift))
                .ok_or(DecimalError::Overflow)?;
            u256_to_signed_i128(scaled, neg)?
        };

        Ok(Self {
            mantissa,
            scale: target_scale,
        })
    }

    /// Checked division at `target_scale = max(self.scale, rhs.scale)` using a
    /// single 256-bit Euclidean division with `mode` (no double rounding).
    pub fn checked_div(self, rhs: Self, mode: RoundingMode) -> Result<Self, DecimalError> {
        self.checked_div_to_scale(rhs, self.scale.max(rhs.scale), mode)
    }

    /// Checked division rounded directly to an explicit `target_scale` (`0..=18`).
    pub fn checked_div_to_scale(
        self,
        rhs: Self,
        target_scale: u8,
        mode: RoundingMode,
    ) -> Result<Self, DecimalError> {
        if target_scale > MAX_DECIMAL_SCALE {
            return Err(DecimalError::ScaleOutOfRange {
                scale: target_scale,
                max: MAX_DECIMAL_SCALE,
            });
        }
        if rhs.mantissa == 0 {
            return Err(DecimalError::DivisionByZero);
        }
        if self.mantissa == 0 {
            return Ok(Self {
                mantissa: 0,
                scale: target_scale,
            });
        }

        let neg = (self.mantissa < 0) ^ (rhs.mantissa < 0);
        let a_abs = self.mantissa.unsigned_abs();
        let b_abs = rhs.mantissa.unsigned_abs();

        // Exact value at target_scale is:
        //   (a / 10^sa) / (b / 10^sb) * 10^st = (a * 10^(st + sb - sa)) / b
        let num_exp = i16::from(target_scale) + i16::from(rhs.scale) - i16::from(self.scale);
        let (numerator, denominator) = if num_exp >= 0 {
            let factor = pow10_u128(num_exp as u8); // num_exp <= 36, fits in u128
            (U256::mul_u128(a_abs, factor), U256::from_u128(b_abs))
        } else {
            let factor = pow10_u128((-num_exp) as u8); // <= 18, fits in u128
            (U256::from_u128(a_abs), U256::mul_u128(b_abs, factor))
        };

        let mantissa = div_round_u256(numerator, denominator, neg, mode)?;
        Ok(Self {
            mantissa,
            scale: target_scale,
        })
    }

    /// Compares the exact numerical value of two `Decimal`s across arbitrary valid scales.
    #[must_use]
    pub fn cmp_value(&self, other: &Self) -> Ordering {
        match (self.mantissa.cmp(&0), other.mantissa.cmp(&0)) {
            (Ordering::Less, Ordering::Equal | Ordering::Greater) => return Ordering::Less,
            (Ordering::Equal, Ordering::Greater) => return Ordering::Less,
            (Ordering::Greater, Ordering::Equal | Ordering::Less) => return Ordering::Greater,
            (Ordering::Equal, Ordering::Less) => return Ordering::Greater,
            (Ordering::Equal, Ordering::Equal) => return Ordering::Equal,
            _ => {}
        }

        let neg = self.mantissa < 0;
        let a_abs = self.mantissa.unsigned_abs();
        let b_abs = other.mantissa.unsigned_abs();

        let (lhs_scaled, rhs_scaled) = match self.scale.cmp(&other.scale) {
            Ordering::Equal => (U256::from_u128(a_abs), U256::from_u128(b_abs)),
            Ordering::Less => (
                U256::mul_u128(a_abs, pow10_u128(other.scale - self.scale)),
                U256::from_u128(b_abs),
            ),
            Ordering::Greater => (
                U256::from_u128(a_abs),
                U256::mul_u128(b_abs, pow10_u128(self.scale - other.scale)),
            ),
        };

        let mag_ord = lhs_scaled.cmp(&rhs_scaled);
        if neg {
            mag_ord.reverse()
        } else {
            mag_ord
        }
    }

    /// Parses a decimal literal string (e.g. `"-123.45"`, `"0.00"`, `"+42"`).
    ///
    /// Rejects strings with more than `MAX_DECIMAL_SCALE` (18) fractional digits,
    /// invalid characters, multiple decimal points, or `i128` overflow.
    pub fn parse(input: &str) -> Result<Self, DecimalError> {
        if input.is_empty() {
            return Err(DecimalError::InvalidFormat);
        }

        let bytes = input.as_bytes();
        let (neg, rest) = match bytes[0] {
            b'-' => (true, &bytes[1..]),
            b'+' => (false, &bytes[1..]),
            _ => (false, bytes),
        };

        if rest.is_empty() {
            return Err(DecimalError::InvalidFormat);
        }

        let mut seen_dot = false;
        let mut digit_count: usize = 0;
        let mut frac_digits: usize = 0;
        let mut acc: u128 = 0;

        for &b in rest {
            if b == b'.' {
                if seen_dot {
                    return Err(DecimalError::InvalidFormat);
                }
                seen_dot = true;
                continue;
            }
            if !b.is_ascii_digit() {
                return Err(DecimalError::InvalidFormat);
            }
            digit_count += 1;
            if seen_dot {
                frac_digits += 1;
                if frac_digits > usize::from(MAX_DECIMAL_SCALE) {
                    let reported = u8::try_from(frac_digits).unwrap_or(u8::MAX);
                    return Err(DecimalError::ScaleOutOfRange {
                        scale: reported,
                        max: MAX_DECIMAL_SCALE,
                    });
                }
            }
            let digit = u128::from(b - b'0');
            acc = acc
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit))
                .ok_or(DecimalError::Overflow)?;
        }

        if digit_count == 0 {
            return Err(DecimalError::InvalidFormat);
        }

        let scale = frac_digits as u8;
        let mantissa = u128_to_signed_i128(acc, neg)?;
        Ok(Self { mantissa, scale })
    }

    fn rescale_exact_up(self, target_scale: u8) -> Result<i128, DecimalError> {
        debug_assert!(target_scale >= self.scale);
        let diff = target_scale - self.scale;
        if diff == 0 {
            return Ok(self.mantissa);
        }
        self.mantissa
            .checked_mul(pow10_i128(diff))
            .ok_or(DecimalError::Overflow)
    }
}

impl FromStr for Decimal {
    type Err = DecimalError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scale == 0 {
            return write!(f, "{}", self.mantissa);
        }
        if self.mantissa < 0 {
            f.write_str("-")?;
        }
        let abs = self.mantissa.unsigned_abs();
        let factor = pow10_u128(self.scale);
        let int_part = abs / factor;
        let frac_part = abs % factor;
        let width = usize::from(self.scale);
        write!(f, "{int_part}.{frac_part:0>width$}")
    }
}

const fn pow10_u128(exp: u8) -> u128 {
    let mut acc: u128 = 1;
    let mut i: u8 = 0;
    while i < exp {
        acc *= 10;
        i += 1;
    }
    acc
}

const fn pow10_i128(exp: u8) -> i128 {
    pow10_u128(exp) as i128
}

const fn u128_to_signed_i128(abs: u128, neg: bool) -> Result<i128, DecimalError> {
    if !neg {
        if abs > i128::MAX as u128 {
            return Err(DecimalError::Overflow);
        }
        Ok(abs as i128)
    } else if abs == 0 {
        // Normalize -0 to 0.
        Ok(0)
    } else {
        let min_abs = i128::MIN.unsigned_abs();
        if abs > min_abs {
            return Err(DecimalError::Overflow);
        }
        if abs == min_abs {
            Ok(i128::MIN)
        } else {
            Ok(-(abs as i128))
        }
    }
}

fn u256_to_signed_i128(abs: U256, neg: bool) -> Result<i128, DecimalError> {
    let lo = abs.to_u128().ok_or(DecimalError::Overflow)?;
    u128_to_signed_i128(lo, neg)
}

/// Exact single-pass Euclidean division of `num / denom` with signed rounding.
/// Uses overflow-free midpoint test `cmp(r, d - r)`.
fn div_round_u256(
    num: U256,
    denom: U256,
    neg: bool,
    mode: RoundingMode,
) -> Result<i128, DecimalError> {
    let (mut q, r) = num.div_rem(denom);
    if !r.is_zero() {
        let round_away = match mode {
            RoundingMode::Trunc => false,
            RoundingMode::Floor => neg,
            RoundingMode::Ceil => !neg,
            RoundingMode::HalfUp => {
                let d_minus_r = denom.sub(r);
                matches!(r.cmp(&d_minus_r), Ordering::Equal | Ordering::Greater)
            }
            RoundingMode::HalfEven => {
                let d_minus_r = denom.sub(r);
                match r.cmp(&d_minus_r) {
                    Ordering::Greater => true,
                    Ordering::Less => false,
                    Ordering::Equal => q.is_odd(),
                }
            }
        };
        if round_away {
            q = q.checked_add_one().ok_or(DecimalError::Overflow)?;
        }
    }
    u256_to_signed_i128(q, neg)
}

/// Pure-Rust little-endian 256-bit unsigned integer for exact intermediate decimal math.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct U256([u64; 4]);

impl U256 {
    const ZERO: Self = Self([0, 0, 0, 0]);

    const fn from_u128(v: u128) -> Self {
        Self([v as u64, (v >> 64) as u64, 0, 0])
    }

    const fn to_u128(self) -> Option<u128> {
        if self.0[2] != 0 || self.0[3] != 0 {
            None
        } else {
            Some((self.0[0] as u128) | ((self.0[1] as u128) << 64))
        }
    }

    const fn is_zero(self) -> bool {
        self.0[0] == 0 && self.0[1] == 0 && self.0[2] == 0 && self.0[3] == 0
    }

    const fn is_odd(self) -> bool {
        (self.0[0] & 1) == 1
    }

    const fn checked_add_one(self) -> Option<Self> {
        let (l0, c0) = self.0[0].overflowing_add(1);
        let (l1, c1) = self.0[1].overflowing_add(c0 as u64);
        let (l2, c2) = self.0[2].overflowing_add(c1 as u64);
        let (l3, c3) = self.0[3].overflowing_add(c2 as u64);
        if c3 {
            None
        } else {
            Some(Self([l0, l1, l2, l3]))
        }
    }

    fn sub(self, rhs: Self) -> Self {
        let mut out = [0u64; 4];
        let mut borrow: u64 = 0;
        for i in 0..4 {
            let (d1, b1) = self.0[i].overflowing_sub(rhs.0[i]);
            let (d2, b2) = d1.overflowing_sub(borrow);
            out[i] = d2;
            borrow = u64::from(b1 || b2);
        }
        Self(out)
    }

    fn mul_u128(a: u128, b: u128) -> Self {
        let a0 = a as u64 as u128;
        let a1 = (a >> 64) as u64 as u128;
        let b0 = b as u64 as u128;
        let b1 = (b >> 64) as u64 as u128;

        let p00 = a0 * b0;
        let p01 = a0 * b1;
        let p10 = a1 * b0;
        let p11 = a1 * b1;

        let l0 = p00 as u64;

        let mid = (p00 >> 64) + (p01 as u64 as u128) + (p10 as u64 as u128);
        let l1 = mid as u64;

        let hi = (mid >> 64) + (p01 >> 64) + (p10 >> 64) + (p11 as u64 as u128);
        let l2 = hi as u64;

        let top = (hi >> 64) + (p11 >> 64);
        let l3 = top as u64;

        Self([l0, l1, l2, l3])
    }

    fn checked_mul_u128(self, rhs: u128) -> Option<Self> {
        let b = [rhs as u64, (rhs >> 64) as u64];
        let mut out = [0u128; 6];
        for (i, &ai) in self.0.iter().enumerate() {
            for (j, &bj) in b.iter().enumerate() {
                let prod = u128::from(ai) * u128::from(bj);
                let mut sum = out[i + j] + (prod & u128::from(u64::MAX));
                out[i + j] = sum & u128::from(u64::MAX);
                sum = (sum >> 64) + (prod >> 64);
                let mut k = i + j + 1;
                while sum > 0 && k < out.len() {
                    let s = out[k] + sum;
                    out[k] = s & u128::from(u64::MAX);
                    sum = s >> 64;
                    k += 1;
                }
                if sum > 0 {
                    return None;
                }
            }
        }
        if out[4] != 0 || out[5] != 0 {
            return None;
        }
        Some(Self([
            out[0] as u64,
            out[1] as u64,
            out[2] as u64,
            out[3] as u64,
        ]))
    }

    fn bit(self, idx: usize) -> bool {
        ((self.0[idx / 64] >> (idx % 64)) & 1) != 0
    }

    fn set_bit(&mut self, idx: usize) {
        self.0[idx / 64] |= 1u64 << (idx % 64);
    }

    fn shl1_with_bit(self, lsb: bool) -> Self {
        let c0 = self.0[0] >> 63;
        let c1 = self.0[1] >> 63;
        let c2 = self.0[2] >> 63;
        Self([
            (self.0[0] << 1) | u64::from(lsb),
            (self.0[1] << 1) | c0,
            (self.0[2] << 1) | c1,
            (self.0[3] << 1) | c2,
        ])
    }

    fn div_rem(self, divisor: Self) -> (Self, Self) {
        debug_assert!(!divisor.is_zero());
        if self < divisor {
            return (Self::ZERO, self);
        }
        let mut q = Self::ZERO;
        let mut r = Self::ZERO;
        for bit_idx in (0..256).rev() {
            r = r.shl1_with_bit(self.bit(bit_idx));
            if r >= divisor {
                r = r.sub(divisor);
                q.set_bit(bit_idx);
            }
        }
        (q, r)
    }
}

impl Ord for U256 {
    fn cmp(&self, other: &Self) -> Ordering {
        for i in (0..4).rev() {
            match self.0[i].cmp(&other.0[i]) {
                Ordering::Equal => {}
                ord => return ord,
            }
        }
        Ordering::Equal
    }
}

impl PartialOrd for U256 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------------------
// SI 7-Dimensional Physical Unit Algebra
// ---------------------------------------------------------------------------

/// The 7 SI base physical dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(usize)]
pub enum SiBase {
    Length = 0,
    Mass = 1,
    Time = 2,
    Current = 3,
    Temperature = 4,
    Amount = 5,
    Luminosity = 6,
}

impl SiBase {
    /// All 7 SI base dimensions in canonical index order.
    pub const ALL: [Self; 7] = [
        Self::Length,
        Self::Mass,
        Self::Time,
        Self::Current,
        Self::Temperature,
        Self::Amount,
        Self::Luminosity,
    ];

    /// Canonical SI unit symbol for this base dimension.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Length => "m",
            Self::Mass => "kg",
            Self::Time => "s",
            Self::Current => "A",
            Self::Temperature => "K",
            Self::Amount => "mol",
            Self::Luminosity => "cd",
        }
    }
}

/// Errors produced by `Dimension` and `UnitExpr` algebraic operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnitError {
    /// Addition or subtraction attempted on incompatible physical dimensions.
    DimensionMismatch {
        op: &'static str,
        lhs: Dimension,
        rhs: Dimension,
    },
    /// Dimension exponent overflowed `i8` during multiplication, division, or exponentiation.
    ExponentOverflow {
        base: SiBase,
        lhs: i8,
        rhs: i8,
        op: &'static str,
    },
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DimensionMismatch { op, lhs, rhs } => {
                write!(f, "dimension mismatch in `{op}`: cannot combine `{lhs}` and `{rhs}`")
            }
            Self::ExponentOverflow { base, lhs, rhs, op } => {
                write!(
                    f,
                    "dimension exponent overflow for `{}` in `{op}` ({lhs}, {rhs})",
                    base.symbol()
                )
            }
        }
    }
}

impl Error for UnitError {}

/// SI 7-dimensional exponent vector `[Length, Mass, Time, Current, Temperature, Amount, Luminosity]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Dimension(pub [i8; 7]);

impl Dimension {
    /// Dimensionless identity (`[0; 7]`).
    pub const DIMENSIONLESS: Self = Self([0, 0, 0, 0, 0, 0, 0]);
    /// Length (`m`).
    pub const LENGTH: Self = Self([1, 0, 0, 0, 0, 0, 0]);
    /// Mass (`kg`).
    pub const MASS: Self = Self([0, 1, 0, 0, 0, 0, 0]);
    /// Time (`s`).
    pub const TIME: Self = Self([0, 0, 1, 0, 0, 0, 0]);
    /// Electric current (`A`).
    pub const CURRENT: Self = Self([0, 0, 0, 1, 0, 0, 0]);
    /// Thermodynamic temperature (`K`).
    pub const TEMPERATURE: Self = Self([0, 0, 0, 0, 1, 0, 0]);
    /// Amount of substance (`mol`).
    pub const AMOUNT: Self = Self([0, 0, 0, 0, 0, 1, 0]);
    /// Luminous intensity (`cd`).
    pub const LUMINOSITY: Self = Self([0, 0, 0, 0, 0, 0, 1]);

    /// Constructs a `Dimension` from raw `[i8; 7]` SI exponents.
    #[must_use]
    pub const fn new(exponents: [i8; 7]) -> Self {
        Self(exponents)
    }

    /// Returns the raw `[i8; 7]` exponent array.
    #[must_use]
    pub const fn exponents(self) -> [i8; 7] {
        self.0
    }

    /// Returns the exponent for a specific SI base dimension.
    #[must_use]
    pub const fn get(self, base: SiBase) -> i8 {
        self.0[base as usize]
    }

    /// Constant-time dimensional equality check usable in `const fn` contexts.
    #[must_use]
    pub const fn eq_dim(self, rhs: Self) -> bool {
        self.0[0] == rhs.0[0]
            && self.0[1] == rhs.0[1]
            && self.0[2] == rhs.0[2]
            && self.0[3] == rhs.0[3]
            && self.0[4] == rhs.0[4]
            && self.0[5] == rhs.0[5]
            && self.0[6] == rhs.0[6]
    }

    /// Returns `true` if all 7 exponents are zero.
    #[must_use]
    pub const fn is_dimensionless(self) -> bool {
        self.0[0] == 0
            && self.0[1] == 0
            && self.0[2] == 0
            && self.0[3] == 0
            && self.0[4] == 0
            && self.0[5] == 0
            && self.0[6] == 0
    }

    /// Multiplies two dimensions by adding their exponents with overflow checking.
    pub const fn checked_mul(self, rhs: Self) -> Result<Self, UnitError> {
        let mut out = [0i8; 7];
        let mut i = 0;
        while i < 7 {
            match self.0[i].checked_add(rhs.0[i]) {
                Some(v) => out[i] = v,
                None => {
                    return Err(UnitError::ExponentOverflow {
                        base: SiBase::ALL[i],
                        lhs: self.0[i],
                        rhs: rhs.0[i],
                        op: "mul",
                    });
                }
            }
            i += 1;
        }
        Ok(Self(out))
    }

    /// Divides two dimensions by subtracting their exponents with overflow checking.
    pub const fn checked_div(self, rhs: Self) -> Result<Self, UnitError> {
        let mut out = [0i8; 7];
        let mut i = 0;
        while i < 7 {
            match self.0[i].checked_sub(rhs.0[i]) {
                Some(v) => out[i] = v,
                None => {
                    return Err(UnitError::ExponentOverflow {
                        base: SiBase::ALL[i],
                        lhs: self.0[i],
                        rhs: rhs.0[i],
                        op: "div",
                    });
                }
            }
            i += 1;
        }
        Ok(Self(out))
    }

    /// Raises a dimension to an integer power by scaling all 7 exponents with overflow checking.
    pub const fn checked_pow(self, exp: i8) -> Result<Self, UnitError> {
        let mut out = [0i8; 7];
        let mut i = 0;
        while i < 7 {
            match self.0[i].checked_mul(exp) {
                Some(v) => out[i] = v,
                None => {
                    return Err(UnitError::ExponentOverflow {
                        base: SiBase::ALL[i],
                        lhs: self.0[i],
                        rhs: exp,
                        op: "pow",
                    });
                }
            }
            i += 1;
        }
        Ok(Self(out))
    }
}

impl fmt::Display for Dimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_dimensionless() {
            return f.write_str("1");
        }
        let mut first = true;
        for base in SiBase::ALL {
            let exp = self.get(base);
            if exp == 0 {
                continue;
            }
            if !first {
                f.write_str("*")?;
            }
            first = false;
            if exp == 1 {
                write!(f, "{}", base.symbol())?;
            } else {
                write!(f, "{}^{exp}", base.symbol())?;
            }
        }
        Ok(())
    }
}

/// Compile-time dimensional algebra over SI `Dimension`s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct UnitExpr {
    dim: Dimension,
}

impl UnitExpr {
    /// Creates a `UnitExpr` from a `Dimension`.
    #[must_use]
    pub const fn new(dim: Dimension) -> Self {
        Self { dim }
    }

    /// Dimensionless unit expression (`1`).
    #[must_use]
    pub const fn dimensionless() -> Self {
        Self {
            dim: Dimension::DIMENSIONLESS,
        }
    }

    /// Length (`m`).
    #[must_use]
    pub const fn meter() -> Self {
        Self {
            dim: Dimension::LENGTH,
        }
    }

    /// Mass (`kg`).
    #[must_use]
    pub const fn kilogram() -> Self {
        Self {
            dim: Dimension::MASS,
        }
    }

    /// Time (`s`).
    #[must_use]
    pub const fn second() -> Self {
        Self {
            dim: Dimension::TIME,
        }
    }

    /// Electric current (`A`).
    #[must_use]
    pub const fn ampere() -> Self {
        Self {
            dim: Dimension::CURRENT,
        }
    }

    /// Temperature (`K`).
    #[must_use]
    pub const fn kelvin() -> Self {
        Self {
            dim: Dimension::TEMPERATURE,
        }
    }

    /// Amount of substance (`mol`).
    #[must_use]
    pub const fn mole() -> Self {
        Self {
            dim: Dimension::AMOUNT,
        }
    }

    /// Luminous intensity (`cd`).
    #[must_use]
    pub const fn candela() -> Self {
        Self {
            dim: Dimension::LUMINOSITY,
        }
    }

    /// Returns the underlying `Dimension`.
    #[must_use]
    pub const fn dimension(self) -> Dimension {
        self.dim
    }

    /// Dimensional addition: succeeds iff `self.dim == rhs.dim`.
    pub const fn add(self, rhs: Self) -> Result<Self, UnitError> {
        if self.dim.eq_dim(rhs.dim) {
            Ok(self)
        } else {
            Err(UnitError::DimensionMismatch {
                op: "add",
                lhs: self.dim,
                rhs: rhs.dim,
            })
        }
    }

    /// Dimensional subtraction: succeeds iff `self.dim == rhs.dim`.
    pub const fn sub(self, rhs: Self) -> Result<Self, UnitError> {
        if self.dim.eq_dim(rhs.dim) {
            Ok(self)
        } else {
            Err(UnitError::DimensionMismatch {
                op: "sub",
                lhs: self.dim,
                rhs: rhs.dim,
            })
        }
    }

    /// Dimensional multiplication: adds SI exponents with overflow checking.
    pub const fn mul(self, rhs: Self) -> Result<Self, UnitError> {
        match self.dim.checked_mul(rhs.dim) {
            Ok(dim) => Ok(Self { dim }),
            Err(e) => Err(e),
        }
    }

    /// Dimensional division: subtracts SI exponents with overflow checking.
    pub const fn div(self, rhs: Self) -> Result<Self, UnitError> {
        match self.dim.checked_div(rhs.dim) {
            Ok(dim) => Ok(Self { dim }),
            Err(e) => Err(e),
        }
    }

    /// Dimensional exponentiation: scales SI exponents by `exp` with overflow checking.
    pub const fn pow(self, exp: i8) -> Result<Self, UnitError> {
        match self.dim.checked_pow(exp) {
            Ok(dim) => Ok(Self { dim }),
            Err(e) => Err(e),
        }
    }
}

impl fmt::Display for UnitExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.dim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_scale_greater_than_18() {
        assert_eq!(
            Decimal::new(1, 19),
            Err(DecimalError::ScaleOutOfRange { scale: 19, max: 18 })
        );
        assert_eq!(
            Decimal::zero(25),
            Err(DecimalError::ScaleOutOfRange { scale: 25, max: 18 })
        );
        let d = Decimal::new(100, 2).expect("scale 2 is valid");
        assert_eq!(
            d.rescale(19, RoundingMode::HalfEven),
            Err(DecimalError::ScaleOutOfRange { scale: 19, max: 18 })
        );
        // 19 fractional digits in string literal must also be rejected.
        assert_eq!(
            Decimal::parse("0.1234567890123456789"),
            Err(DecimalError::ScaleOutOfRange { scale: 19, max: 18 })
        );
        // 18 fractional digits is accepted.
        let max_scale = Decimal::parse("0.123456789012345678").expect("scale 18 is valid");
        assert_eq!(max_scale.scale(), 18);
        assert_eq!(max_scale.to_string(), "0.123456789012345678");
    }

    #[test]
    fn overflow_detection_across_operations() {
        let max = Decimal::new(i128::MAX, 0).expect("valid");
        let one = Decimal::new(1, 0).expect("valid");
        assert_eq!(max.checked_add(one), Err(DecimalError::Overflow));

        let min = Decimal::new(i128::MIN, 0).expect("valid");
        assert_eq!(min.checked_sub(one), Err(DecimalError::Overflow));
        assert_eq!(min.checked_neg(), Err(DecimalError::Overflow));

        let two = Decimal::new(2, 0).expect("valid");
        assert_eq!(
            max.checked_mul(two, RoundingMode::Trunc),
            Err(DecimalError::Overflow)
        );

        let tiny = Decimal::parse("0.01").expect("valid");
        assert_eq!(
            max.checked_div_to_scale(tiny, 0, RoundingMode::Trunc),
            Err(DecimalError::Overflow)
        );
        assert_eq!(
            max.rescale(1, RoundingMode::Trunc),
            Err(DecimalError::Overflow)
        );

        let zero = Decimal::zero(2).expect("valid");
        assert_eq!(
            one.checked_div(zero, RoundingMode::HalfEven),
            Err(DecimalError::DivisionByZero)
        );
    }

    #[test]
    fn bankers_rounding_and_all_rounding_modes() {
        // HalfEven (banker's rounding): ties go to nearest even digit.
        assert_eq!(
            Decimal::parse("2.5")
                .unwrap()
                .rescale(0, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            "2"
        );
        assert_eq!(
            Decimal::parse("3.5")
                .unwrap()
                .rescale(0, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            "4"
        );
        assert_eq!(
            Decimal::parse("-2.5")
                .unwrap()
                .rescale(0, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            "-2"
        );
        assert_eq!(
            Decimal::parse("-3.5")
                .unwrap()
                .rescale(0, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            "-4"
        );

        // HalfUp: ties round away from zero.
        assert_eq!(
            Decimal::parse("2.5")
                .unwrap()
                .rescale(0, RoundingMode::HalfUp)
                .unwrap()
                .to_string(),
            "3"
        );
        assert_eq!(
            Decimal::parse("-2.5")
                .unwrap()
                .rescale(0, RoundingMode::HalfUp)
                .unwrap()
                .to_string(),
            "-3"
        );

        // Floor, Ceil, Trunc on positive & negative values.
        assert_eq!(
            Decimal::parse("2.1")
                .unwrap()
                .rescale(0, RoundingMode::Floor)
                .unwrap()
                .to_string(),
            "2"
        );
        assert_eq!(
            Decimal::parse("-2.1")
                .unwrap()
                .rescale(0, RoundingMode::Floor)
                .unwrap()
                .to_string(),
            "-3"
        );
        assert_eq!(
            Decimal::parse("2.1")
                .unwrap()
                .rescale(0, RoundingMode::Ceil)
                .unwrap()
                .to_string(),
            "3"
        );
        assert_eq!(
            Decimal::parse("-2.1")
                .unwrap()
                .rescale(0, RoundingMode::Ceil)
                .unwrap()
                .to_string(),
            "-2"
        );
        assert_eq!(
            Decimal::parse("-2.9")
                .unwrap()
                .rescale(0, RoundingMode::Trunc)
                .unwrap()
                .to_string(),
            "-2"
        );
    }

    #[test]
    fn parse_format_and_arithmetic_exactness() {
        let a = Decimal::parse("12.34").unwrap();
        let b = Decimal::parse("5.6").unwrap();
        assert_eq!(a.checked_add(b).unwrap().to_string(), "17.94");
        assert_eq!(a.checked_sub(b).unwrap().to_string(), "6.74");

        // Exact 256-bit single-division mul: 1.005 * 1.00 -> 1.00 under HalfEven.
        let x = Decimal::parse("1.005").unwrap();
        let one = Decimal::parse("1.00").unwrap();
        assert_eq!(
            x.checked_mul_to_scale(one, 2, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            "1.00"
        );
        let y = Decimal::parse("1.015").unwrap();
        assert_eq!(
            y.checked_mul_to_scale(one, 2, RoundingMode::HalfEven)
                .unwrap()
                .to_string(),
            "1.02"
        );

        // Division with banker's rounding: 5 / 2 at scale 0 -> 2, 7 / 2 -> 4.
        let d5 = Decimal::from_i128(5);
        let d7 = Decimal::from_i128(7);
        let d2 = Decimal::from_i128(2);
        assert_eq!(
            d5.checked_div(d2, RoundingMode::HalfEven).unwrap().to_string(),
            "2"
        );
        assert_eq!(
            d7.checked_div(d2, RoundingMode::HalfEven).unwrap().to_string(),
            "4"
        );

        // Negative zero normalization & small negative formatting.
        let neg_zero = Decimal::parse("-0.00").unwrap();
        assert_eq!(neg_zero.mantissa(), 0);
        assert_eq!(neg_zero.to_string(), "0.00");
        assert_eq!(Decimal::parse("-0.05").unwrap().to_string(), "-0.05");

        // Invalid string formats rejected.
        assert_eq!(Decimal::parse(""), Err(DecimalError::InvalidFormat));
        assert_eq!(Decimal::parse("."), Err(DecimalError::InvalidFormat));
        assert_eq!(Decimal::parse("1.2.3"), Err(DecimalError::InvalidFormat));
        assert_eq!(Decimal::parse("12a"), Err(DecimalError::InvalidFormat));
    }

    #[test]
    fn dimensional_algebra_mismatch_and_overflow() {
        let m = UnitExpr::meter();
        let s = UnitExpr::second();
        let kg = UnitExpr::kilogram();

        // m + s and m - s must fail with DimensionMismatch.
        assert_eq!(
            m.add(s),
            Err(UnitError::DimensionMismatch {
                op: "add",
                lhs: Dimension::LENGTH,
                rhs: Dimension::TIME,
            })
        );
        assert_eq!(
            m.sub(s),
            Err(UnitError::DimensionMismatch {
                op: "sub",
                lhs: Dimension::LENGTH,
                rhs: Dimension::TIME,
            })
        );

        // m + m succeeds.
        assert_eq!(m.add(m), Ok(m));

        // m / s succeeds -> velocity [1, 0, -1, 0, 0, 0, 0].
        let velocity = m.div(s).expect("m / s must succeed");
        assert_eq!(velocity.dimension(), Dimension::new([1, 0, -1, 0, 0, 0, 0]));
        assert_eq!(velocity.to_string(), "m*s^-1");

        // Force = kg * m / s^2.
        let s2 = s.pow(2).expect("s^2");
        let force = kg.mul(m).unwrap().div(s2).expect("kg*m/s^2");
        assert_eq!(force.dimension(), Dimension::new([1, 1, -2, 0, 0, 0, 0]));

        // Exponent overflow detection in mul, div, pow.
        let huge = UnitExpr::new(Dimension::new([100, 0, 0, 0, 0, 0, 0]));
        assert_eq!(
            huge.mul(huge),
            Err(UnitError::ExponentOverflow {
                base: SiBase::Length,
                lhs: 100,
                rhs: 100,
                op: "mul",
            })
        );
        assert_eq!(
            huge.pow(2),
            Err(UnitError::ExponentOverflow {
                base: SiBase::Length,
                lhs: 100,
                rhs: 2,
                op: "pow",
            })
        );
        let neg_huge = UnitExpr::new(Dimension::new([-100, 0, 0, 0, 0, 0, 0]));
        assert_eq!(
            neg_huge.div(huge),
            Err(UnitError::ExponentOverflow {
                base: SiBase::Length,
                lhs: -100,
                rhs: 100,
                op: "div",
            })
        );
    }
}
