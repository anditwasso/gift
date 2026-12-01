//! Exact fixed-scale decimal arithmetic (`Decimal`) and SI 7-dimensional unit
//! algebra (`Dimension`, `UnitExpr`) for `gift-typeck`.
//!
//! Conforms to `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §4.5 and
//! `spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md` §2:
//! - Fixed-scale `Decimal` backed by `i128` with `0 <= scale <= 18` (no `NaN`, `Inf`, or `-0`).
//! - Exact 256-bit unsigned intermediates with single Euclidean division (no double rounding)
//!   and overflow-free midpoint comparison `cmp(r, d - r)`.
//! - SI 7-dimensional exponent vector `[i8; 7]` with checked algebra.

use std::cmp::Ordering;
use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Maximum permitted decimal fractional scale (`0..=18`).
pub const MAX_DECIMAL_SCALE: u8 = 18;

/// Precomputed powers of 10 (`10^0..=10^38`) fitting in `u128`.
const POW10: [u128; 39] = {
    let mut table = [1u128; 39];
    let mut i = 1;
    while i < 39 {
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
};

/// Deterministic rounding policy for `Decimal` rescale, multiplication, and division.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundingMode {
    HalfEven,
    HalfUp,
    Floor,
    Ceil,
    Trunc,
}

/// Errors produced by `Decimal` construction, parsing, and arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecimalError {
    ScaleOutOfRange { scale: u8, max: u8 },
    Overflow,
    DivisionByZero,
    InvalidFormat,
}

impl fmt::Display for DecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ScaleOutOfRange { scale, max } => {
                write!(
                    f,
                    "decimal scale {scale} exceeds maximum allowed scale {max}"
                )
            }
            Self::Overflow => f.write_str("decimal arithmetic overflow"),
            Self::DivisionByZero => f.write_str("decimal division by zero"),
            Self::InvalidFormat => f.write_str("invalid decimal string format"),
        }
    }
}

impl Error for DecimalError {}

const fn check_scale(scale: u8) -> Result<(), DecimalError> {
    if scale > MAX_DECIMAL_SCALE {
        Err(DecimalError::ScaleOutOfRange {
            scale,
            max: MAX_DECIMAL_SCALE,
        })
    } else {
        Ok(())
    }
}

const fn pow10_u128(exp: u8) -> u128 {
    POW10[exp as usize]
}
const fn pow10_i128(exp: u8) -> i128 {
    POW10[exp as usize] as i128
}

/// Exact fixed-scale decimal number backed by `i128` (`value = mantissa * 10^-scale`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Decimal {
    mantissa: i128,
    scale: u8,
}

impl Decimal {
    /// Constructs a `Decimal` with the given `mantissa` and `scale` (`0..=18`).
    pub const fn new(mantissa: i128, scale: u8) -> Result<Self, DecimalError> {
        match check_scale(scale) {
            Ok(()) => Ok(Self { mantissa, scale }),
            Err(e) => Err(e),
        }
    }

    pub const fn zero(scale: u8) -> Result<Self, DecimalError> {
        Self::new(0, scale)
    }
    #[must_use]
    pub const fn from_i128(value: i128) -> Self {
        Self {
            mantissa: value,
            scale: 0,
        }
    }
    #[must_use]
    pub const fn mantissa(self) -> i128 {
        self.mantissa
    }
    #[must_use]
    pub const fn scale(self) -> u8 {
        self.scale
    }
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.mantissa == 0
    }
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.mantissa < 0
    }

    const fn with_mantissa(self, v: Option<i128>) -> Result<Self, DecimalError> {
        match v {
            Some(mantissa) => Ok(Self {
                mantissa,
                scale: self.scale,
            }),
            None => Err(DecimalError::Overflow),
        }
    }

    pub const fn checked_neg(self) -> Result<Self, DecimalError> {
        self.with_mantissa(self.mantissa.checked_neg())
    }

    pub const fn checked_abs(self) -> Result<Self, DecimalError> {
        self.with_mantissa(self.mantissa.checked_abs())
    }

    /// Rescales `self` to `new_scale` (`0..=18`) using `mode` when reducing precision.
    pub fn rescale(self, new_scale: u8, mode: RoundingMode) -> Result<Self, DecimalError> {
        check_scale(new_scale)?;
        let mantissa = match new_scale.cmp(&self.scale) {
            Ordering::Equal => return Ok(self),
            Ordering::Greater => self
                .mantissa
                .checked_mul(pow10_i128(new_scale - self.scale))
                .ok_or(DecimalError::Overflow)?,
            Ordering::Less => div_round_u256(
                U256::from_u128(self.mantissa.unsigned_abs()),
                U256::from_u128(pow10_u128(self.scale - new_scale)),
                self.mantissa < 0,
                mode,
            )?,
        };
        Ok(Self {
            mantissa,
            scale: new_scale,
        })
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, DecimalError> {
        self.align_binary(rhs, i128::checked_add)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, DecimalError> {
        self.align_binary(rhs, i128::checked_sub)
    }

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
        check_scale(target_scale)?;
        if self.mantissa == 0 || rhs.mantissa == 0 {
            return Ok(Self {
                mantissa: 0,
                scale: target_scale,
            });
        }
        let neg = (self.mantissa < 0) ^ (rhs.mantissa < 0);
        let raw_prod = U256::mul_u128(self.mantissa.unsigned_abs(), rhs.mantissa.unsigned_abs());
        let combined = self.scale + rhs.scale; // <= 36
        let mantissa = if combined >= target_scale {
            div_round_u256(
                raw_prod,
                U256::from_u128(pow10_u128(combined - target_scale)),
                neg,
                mode,
            )?
        } else {
            let scaled = raw_prod
                .checked_mul_u128(pow10_u128(target_scale - combined))
                .ok_or(DecimalError::Overflow)?;
            u256_to_signed_i128(scaled, neg)?
        };
        Ok(Self {
            mantissa,
            scale: target_scale,
        })
    }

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
        check_scale(target_scale)?;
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
        let (a_abs, b_abs) = (self.mantissa.unsigned_abs(), rhs.mantissa.unsigned_abs());
        // Exact value at target_scale: (a * 10^(st + sb - sa)) / b
        let num_exp = i16::from(target_scale) + i16::from(rhs.scale) - i16::from(self.scale);
        let factor = pow10_u128(num_exp.unsigned_abs() as u8);
        let (num, den) = if num_exp >= 0 {
            (U256::mul_u128(a_abs, factor), U256::from_u128(b_abs))
        } else {
            (U256::from_u128(a_abs), U256::mul_u128(b_abs, factor))
        };
        Ok(Self {
            mantissa: div_round_u256(num, den, neg, mode)?,
            scale: target_scale,
        })
    }

    /// Compares the exact numerical value of two `Decimal`s across arbitrary valid scales.
    #[must_use]
    pub fn cmp_value(&self, other: &Self) -> Ordering {
        match self.mantissa.signum().cmp(&other.mantissa.signum()) {
            Ordering::Equal if self.mantissa == 0 => return Ordering::Equal,
            Ordering::Equal => {}
            ord => return ord,
        }
        let (a_abs, b_abs) = (self.mantissa.unsigned_abs(), other.mantissa.unsigned_abs());
        let (lhs, rhs) = match self.scale.cmp(&other.scale) {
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
        let mag_ord = lhs.cmp(&rhs);
        if self.mantissa < 0 {
            mag_ord.reverse()
        } else {
            mag_ord
        }
    }

    /// Parses a decimal literal string (e.g. `"-123.45"`, `"0.00"`, `"+42"`).
    pub fn parse(input: &str) -> Result<Self, DecimalError> {
        let bytes = input.as_bytes();
        let (neg, rest) = match bytes.first() {
            Some(b'-') => (true, &bytes[1..]),
            Some(b'+') => (false, &bytes[1..]),
            Some(_) => (false, bytes),
            None => return Err(DecimalError::InvalidFormat),
        };
        let (mut seen_dot, mut digits, mut frac, mut acc) = (false, 0usize, 0usize, 0u128);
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
            digits += 1;
            if seen_dot {
                frac += 1;
                if frac > usize::from(MAX_DECIMAL_SCALE) {
                    let scale = u8::try_from(frac).unwrap_or(u8::MAX);
                    return Err(DecimalError::ScaleOutOfRange {
                        scale,
                        max: MAX_DECIMAL_SCALE,
                    });
                }
            }
            acc = acc
                .checked_mul(10)
                .and_then(|v| v.checked_add(u128::from(b - b'0')))
                .ok_or(DecimalError::Overflow)?;
        }
        if digits == 0 {
            return Err(DecimalError::InvalidFormat);
        }
        Ok(Self {
            mantissa: u128_to_signed_i128(acc, neg)?,
            scale: frac as u8,
        })
    }

    fn align_binary(
        self,
        rhs: Self,
        op: fn(i128, i128) -> Option<i128>,
    ) -> Result<Self, DecimalError> {
        let scale = self.scale.max(rhs.scale);
        let a = self.rescale_exact_up(scale)?;
        let b = rhs.rescale_exact_up(scale)?;
        Ok(Self {
            mantissa: op(a, b).ok_or(DecimalError::Overflow)?,
            scale,
        })
    }

    fn rescale_exact_up(self, target_scale: u8) -> Result<i128, DecimalError> {
        debug_assert!(target_scale >= self.scale);
        let diff = target_scale - self.scale;
        if diff == 0 {
            Ok(self.mantissa)
        } else {
            self.mantissa
                .checked_mul(pow10_i128(diff))
                .ok_or(DecimalError::Overflow)
        }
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
        let int_part = abs.checked_div(factor).unwrap_or(0);
        let frac_part = abs.checked_rem(factor).unwrap_or(0);
        let width = usize::from(self.scale);
        write!(f, "{int_part}.{frac_part:0>width$}")
    }
}

const fn u128_to_signed_i128(abs: u128, neg: bool) -> Result<i128, DecimalError> {
    if !neg {
        if abs > i128::MAX as u128 {
            Err(DecimalError::Overflow)
        } else {
            Ok(abs as i128)
        }
    } else if abs == 0 {
        Ok(0) // Normalize -0 to 0.
    } else {
        let min_abs = i128::MIN.unsigned_abs();
        if abs > min_abs {
            Err(DecimalError::Overflow)
        } else if abs == min_abs {
            Ok(i128::MIN)
        } else {
            Ok(-(abs as i128))
        }
    }
}

fn u256_to_signed_i128(abs: U256, neg: bool) -> Result<i128, DecimalError> {
    u128_to_signed_i128(abs.to_u128().ok_or(DecimalError::Overflow)?, neg)
}

/// Exact single-pass Euclidean division of `num / denom` with signed rounding (`cmp(r, d - r)`).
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
            RoundingMode::HalfUp => r.cmp(&denom.sub(r)) != Ordering::Less,
            RoundingMode::HalfEven => match r.cmp(&denom.sub(r)) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => q.is_odd(),
            },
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
    const ZERO: Self = Self([0; 4]);
    const fn from_u128(v: u128) -> Self {
        Self([v as u64, (v >> 64) as u64, 0, 0])
    }
    const fn is_zero(self) -> bool {
        matches!(self.0, [0, 0, 0, 0])
    }
    const fn is_odd(self) -> bool {
        (self.0[0] & 1) == 1
    }

    const fn to_u128(self) -> Option<u128> {
        if self.0[2] != 0 || self.0[3] != 0 {
            None
        } else {
            Some((self.0[0] as u128) | ((self.0[1] as u128) << 64))
        }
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
        let (mut out, mut borrow) = ([0u64; 4], 0u64);
        for ((slot, &a), &b) in out.iter_mut().zip(&self.0).zip(&rhs.0) {
            let (d1, b1) = a.overflowing_sub(b);
            let (d2, b2) = d1.overflowing_sub(borrow);
            *slot = d2;
            borrow = u64::from(b1 || b2);
        }
        Self(out)
    }

    fn mul_u128(a: u128, b: u128) -> Self {
        let (a0, a1) = (a as u64 as u128, (a >> 64) as u64 as u128);
        let (b0, b1) = (b as u64 as u128, (b >> 64) as u64 as u128);
        let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
        let mid = (p00 >> 64) + (p01 as u64 as u128) + (p10 as u64 as u128);
        let hi = (mid >> 64) + (p01 >> 64) + (p10 >> 64) + (p11 as u64 as u128);
        Self([
            p00 as u64,
            mid as u64,
            hi as u64,
            ((hi >> 64) + (p11 >> 64)) as u64,
        ])
    }

    fn checked_mul_u128(self, rhs: u128) -> Option<Self> {
        const MASK: u128 = u64::MAX as u128;
        let b = [rhs as u64, (rhs >> 64) as u64];
        let mut out = [0u128; 6];
        for (i, &ai) in self.0.iter().enumerate() {
            for (j, &bj) in b.iter().enumerate() {
                let prod = u128::from(ai) * u128::from(bj);
                let s0 = out[i + j] + (prod & MASK);
                out[i + j] = s0 & MASK;
                let mut carry = (s0 >> 64) + (prod >> 64);
                let mut k = i + j + 1;
                while carry > 0 && k < out.len() {
                    let s = out[k] + carry;
                    out[k] = s & MASK;
                    carry = s >> 64;
                    k += 1;
                }
                if carry > 0 {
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

    fn shl1_with_bit(self, lsb: bool) -> Self {
        Self([
            (self.0[0] << 1) | u64::from(lsb),
            (self.0[1] << 1) | (self.0[0] >> 63),
            (self.0[2] << 1) | (self.0[1] >> 63),
            (self.0[3] << 1) | (self.0[2] >> 63),
        ])
    }

    fn div_rem(self, divisor: Self) -> (Self, Self) {
        debug_assert!(!divisor.is_zero());
        if self < divisor {
            return (Self::ZERO, self);
        }
        let (mut q, mut r) = (Self::ZERO, Self::ZERO);
        for bit_idx in (0..256).rev() {
            let bit = ((self.0[bit_idx >> 6] >> (bit_idx & 63)) & 1) != 0;
            r = r.shl1_with_bit(bit);
            if r >= divisor {
                r = r.sub(divisor);
                q.0[bit_idx >> 6] |= 1u64 << (bit_idx & 63);
            }
        }
        (q, r)
    }
}

impl Ord for U256 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.iter().rev().cmp(other.0.iter().rev())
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

const SI_SYMBOLS: [&str; 7] = ["m", "kg", "s", "A", "K", "mol", "cd"];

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

    #[must_use]
    pub const fn symbol(self) -> &'static str {
        SI_SYMBOLS[self as usize]
    }
}

/// Errors produced by `Dimension` and `UnitExpr` algebraic operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnitError {
    DimensionMismatch {
        op: &'static str,
        lhs: Dimension,
        rhs: Dimension,
    },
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
                write!(
                    f,
                    "dimension mismatch in `{op}`: cannot combine `{lhs}` and `{rhs}`"
                )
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

#[derive(Clone, Copy)]
enum DimOp {
    Mul,
    Div,
    Pow,
}

impl DimOp {
    const fn name(self) -> &'static str {
        match self {
            Self::Mul => "mul",
            Self::Div => "div",
            Self::Pow => "pow",
        }
    }
    const fn eval(self, a: i8, b: i8) -> Option<i8> {
        match self {
            Self::Mul => a.checked_add(b),
            Self::Div => a.checked_sub(b),
            Self::Pow => a.checked_mul(b),
        }
    }
}

/// SI 7-dimensional exponent vector `[Length, Mass, Time, Current, Temperature, Amount, Luminosity]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Dimension(pub [i8; 7]);

impl Dimension {
    pub const DIMENSIONLESS: Self = Self([0; 7]);
    pub const LENGTH: Self = Self::unit_vec(SiBase::Length);
    pub const MASS: Self = Self::unit_vec(SiBase::Mass);
    pub const TIME: Self = Self::unit_vec(SiBase::Time);
    pub const CURRENT: Self = Self::unit_vec(SiBase::Current);
    pub const TEMPERATURE: Self = Self::unit_vec(SiBase::Temperature);
    pub const AMOUNT: Self = Self::unit_vec(SiBase::Amount);
    pub const LUMINOSITY: Self = Self::unit_vec(SiBase::Luminosity);

    const fn unit_vec(base: SiBase) -> Self {
        let mut v = [0i8; 7];
        v[base as usize] = 1;
        Self(v)
    }

    #[must_use]
    pub const fn new(exponents: [i8; 7]) -> Self {
        Self(exponents)
    }
    #[must_use]
    pub const fn exponents(self) -> [i8; 7] {
        self.0
    }
    #[must_use]
    pub const fn get(self, base: SiBase) -> i8 {
        self.0[base as usize]
    }
    #[must_use]
    pub const fn is_dimensionless(self) -> bool {
        self.eq_dim(Self::DIMENSIONLESS)
    }

    /// Constant-time dimensional equality check usable in `const fn` contexts.
    #[must_use]
    pub const fn eq_dim(self, rhs: Self) -> bool {
        let mut i = 0;
        while i < 7 {
            if self.0[i] != rhs.0[i] {
                return false;
            }
            i += 1;
        }
        true
    }

    const fn apply(self, rhs: [i8; 7], op: DimOp) -> Result<Self, UnitError> {
        let mut out = [0i8; 7];
        let mut i = 0;
        while i < 7 {
            match op.eval(self.0[i], rhs[i]) {
                Some(v) => out[i] = v,
                None => {
                    return Err(UnitError::ExponentOverflow {
                        base: SiBase::ALL[i],
                        lhs: self.0[i],
                        rhs: rhs[i],
                        op: op.name(),
                    });
                }
            }
            i += 1;
        }
        Ok(Self(out))
    }

    pub const fn checked_mul(self, rhs: Self) -> Result<Self, UnitError> {
        self.apply(rhs.0, DimOp::Mul)
    }
    pub const fn checked_div(self, rhs: Self) -> Result<Self, UnitError> {
        self.apply(rhs.0, DimOp::Div)
    }
    pub const fn checked_pow(self, exp: i8) -> Result<Self, UnitError> {
        self.apply([exp; 7], DimOp::Pow)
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
                f.write_str(base.symbol())?;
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

macro_rules! unit_ctors {
    ($($fn_name:ident => $dim:ident),* $(,)?) => {
        $(
            #[must_use]
            pub const fn $fn_name() -> Self { Self::new(Dimension::$dim) }
        )*
    };
}

impl UnitExpr {
    #[must_use]
    pub const fn new(dim: Dimension) -> Self {
        Self { dim }
    }
    #[must_use]
    pub const fn dimension(self) -> Dimension {
        self.dim
    }

    unit_ctors! {
        dimensionless => DIMENSIONLESS,
        meter => LENGTH,
        kilogram => MASS,
        second => TIME,
        ampere => CURRENT,
        kelvin => TEMPERATURE,
        mole => AMOUNT,
        candela => LUMINOSITY,
    }

    const fn check_same(self, rhs: Self, op: &'static str) -> Result<Self, UnitError> {
        if self.dim.eq_dim(rhs.dim) {
            Ok(self)
        } else {
            Err(UnitError::DimensionMismatch {
                op,
                lhs: self.dim,
                rhs: rhs.dim,
            })
        }
    }

    const fn map_dim(res: Result<Dimension, UnitError>) -> Result<Self, UnitError> {
        match res {
            Ok(dim) => Ok(Self { dim }),
            Err(e) => Err(e),
        }
    }

    pub const fn add(self, rhs: Self) -> Result<Self, UnitError> {
        self.check_same(rhs, "add")
    }
    pub const fn sub(self, rhs: Self) -> Result<Self, UnitError> {
        self.check_same(rhs, "sub")
    }
    pub const fn mul(self, rhs: Self) -> Result<Self, UnitError> {
        Self::map_dim(self.dim.checked_mul(rhs.dim))
    }
    pub const fn div(self, rhs: Self) -> Result<Self, UnitError> {
        Self::map_dim(self.dim.checked_div(rhs.dim))
    }
    pub const fn pow(self, exp: i8) -> Result<Self, UnitError> {
        Self::map_dim(self.dim.checked_pow(exp))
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
        let d = Decimal::new(100, 2).expect("scale 2 is valid");
        for (res, scale) in [
            (Decimal::new(1, 19), 19),
            (Decimal::zero(25), 25),
            (d.rescale(19, RoundingMode::HalfEven), 19),
            (Decimal::parse("0.1234567890123456789"), 19),
        ] {
            assert_eq!(res, Err(DecimalError::ScaleOutOfRange { scale, max: 18 }));
        }
        let max_scale = Decimal::parse("0.123456789012345678").expect("scale 18 is valid");
        assert_eq!(max_scale.scale(), 18);
        assert_eq!(max_scale.to_string(), "0.123456789012345678");
    }

    #[test]
    fn overflow_detection_across_operations() {
        let (max, min) = (
            Decimal::new(i128::MAX, 0).expect("valid"),
            Decimal::new(i128::MIN, 0).expect("valid"),
        );
        let (one, two) = (
            Decimal::new(1, 0).expect("valid"),
            Decimal::new(2, 0).expect("valid"),
        );
        let tiny = Decimal::parse("0.01").expect("valid");
        for res in [
            max.checked_add(one),
            min.checked_sub(one),
            min.checked_neg(),
            max.checked_mul(two, RoundingMode::Trunc),
            max.checked_div_to_scale(tiny, 0, RoundingMode::Trunc),
            max.rescale(1, RoundingMode::Trunc),
        ] {
            assert_eq!(res, Err(DecimalError::Overflow));
        }
        let zero = Decimal::zero(2).expect("valid");
        assert_eq!(
            one.checked_div(zero, RoundingMode::HalfEven),
            Err(DecimalError::DivisionByZero)
        );
    }

    #[test]
    fn bankers_rounding_and_all_rounding_modes() {
        const CASES: &[(&str, RoundingMode, &str)] = &[
            ("2.5", RoundingMode::HalfEven, "2"),
            ("3.5", RoundingMode::HalfEven, "4"),
            ("-2.5", RoundingMode::HalfEven, "-2"),
            ("-3.5", RoundingMode::HalfEven, "-4"),
            ("2.5", RoundingMode::HalfUp, "3"),
            ("-2.5", RoundingMode::HalfUp, "-3"),
            ("2.1", RoundingMode::Floor, "2"),
            ("-2.1", RoundingMode::Floor, "-3"),
            ("2.1", RoundingMode::Ceil, "3"),
            ("-2.1", RoundingMode::Ceil, "-2"),
            ("-2.9", RoundingMode::Trunc, "-2"),
        ];
        for &(input, mode, expected) in CASES {
            assert_eq!(
                Decimal::parse(input)
                    .unwrap()
                    .rescale(0, mode)
                    .unwrap()
                    .to_string(),
                expected
            );
        }
    }

    #[test]
    fn parse_format_and_arithmetic_exactness() {
        let (a, b) = (
            Decimal::parse("12.34").unwrap(),
            Decimal::parse("5.6").unwrap(),
        );
        assert_eq!(a.checked_add(b).unwrap().to_string(), "17.94");
        assert_eq!(a.checked_sub(b).unwrap().to_string(), "6.74");

        let one = Decimal::parse("1.00").unwrap();
        for (lhs, expected) in [("1.005", "1.00"), ("1.015", "1.02")] {
            assert_eq!(
                Decimal::parse(lhs)
                    .unwrap()
                    .checked_mul_to_scale(one, 2, RoundingMode::HalfEven)
                    .unwrap()
                    .to_string(),
                expected
            );
        }
        let d2 = Decimal::from_i128(2);
        for (num, expected) in [(5, "2"), (7, "4")] {
            assert_eq!(
                Decimal::from_i128(num)
                    .checked_div(d2, RoundingMode::HalfEven)
                    .unwrap()
                    .to_string(),
                expected
            );
        }
        let neg_zero = Decimal::parse("-0.00").unwrap();
        assert_eq!(neg_zero.mantissa(), 0);
        assert_eq!(neg_zero.to_string(), "0.00");
        assert_eq!(Decimal::parse("-0.05").unwrap().to_string(), "-0.05");
        for bad in ["", ".", "1.2.3", "12a"] {
            assert_eq!(Decimal::parse(bad), Err(DecimalError::InvalidFormat));
        }
    }

    #[test]
    fn dimensional_algebra_mismatch_and_overflow() {
        let (m, s, kg) = (UnitExpr::meter(), UnitExpr::second(), UnitExpr::kilogram());
        for (res, op) in [(m.add(s), "add"), (m.sub(s), "sub")] {
            assert_eq!(
                res,
                Err(UnitError::DimensionMismatch {
                    op,
                    lhs: Dimension::LENGTH,
                    rhs: Dimension::TIME
                })
            );
        }
        assert_eq!(m.add(m), Ok(m));

        let velocity = m.div(s).expect("m / s must succeed");
        assert_eq!(velocity.dimension(), Dimension::new([1, 0, -1, 0, 0, 0, 0]));
        assert_eq!(velocity.to_string(), "m*s^-1");

        let force = kg
            .mul(m)
            .unwrap()
            .div(s.pow(2).expect("s^2"))
            .expect("kg*m/s^2");
        assert_eq!(force.dimension(), Dimension::new([1, 1, -2, 0, 0, 0, 0]));

        let huge = UnitExpr::new(Dimension::new([100, 0, 0, 0, 0, 0, 0]));
        let neg_huge = UnitExpr::new(Dimension::new([-100, 0, 0, 0, 0, 0, 0]));
        for (res, lhs, rhs, op) in [
            (huge.mul(huge), 100, 100, "mul"),
            (huge.pow(2), 100, 2, "pow"),
            (neg_huge.div(huge), -100, 100, "div"),
        ] {
            assert_eq!(
                res,
                Err(UnitError::ExponentOverflow {
                    base: SiBase::Length,
                    lhs,
                    rhs,
                    op
                })
            );
        }
    }
}
