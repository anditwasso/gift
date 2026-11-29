// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
//! @spec(SPEC-M4)

//! `gift-numerics`: Pure `std` deterministic numerics aligned 1:1 with
//! Vol. 5 and Lean 4 `Gift08_TotalF64OrderAndDecimalDim.lean`.
//!
//! Provides:
//! - [`Decimal<const SCALE: u8>`]: exact `i128` fixed-point decimal arithmetic
//!   with checked `add`/`sub`/`neg`/`mul`/`div`, [`MAX_SCALE`] (`38`) enforcement,
//!   and double-entry conservation [`transfer_double_entry`].
//! - [`TotalF64Bits`]: pure bit-level IEEE-754 `u64` canonical representation
//!   with coherent `Eq`, `Ord`, and `Hash` via the monotone IEEE-754 totalOrder
//!   bit-flip key (zero `f64` arithmetic).
//! - [`DimVec`] & [`Qty`]: $\mathbb{Z}^7$ SI dimensional algebra with checked
//!   `i8` exponent arithmetic and dimension-safe [`Qty::try_cmp`].
//! - [`interval`], [`money`], and [`rational`]: deterministic interval arithmetic,
//!   currency-safe monetary values, and exact rational arithmetic submodules.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

pub mod bigint;
pub mod interval;
pub mod money;
pub mod rational;
#[cfg(feature = "sota-wheels")]
pub mod rust_decimal_bridge;
pub mod ucum;

/// Maximum supported base-10 fractional scale for [`Decimal<SCALE>`]
/// (`10^38 <= i128::MAX < 10^39`).
pub const MAX_SCALE: u8 = 38;

/// Errors returned by checked numeric and dimensional operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NumericError {
    /// Integer or dimensional exponent arithmetic overflowed its bounds.
    Overflow,
    /// Attempted division by zero.
    DivisionByZero,
    /// Attempted to add or subtract quantities with incompatible SI dimensions.
    DimensionMismatch,
    /// Decimal compile-time scale exceeded [`MAX_SCALE`].
    ScaleOutOfBounds { scale: u8, max_scale: u8 },
}

impl fmt::Display for NumericError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NumericError::Overflow => write!(f, "numeric overflow"),
            NumericError::DivisionByZero => write!(f, "division by zero"),
            NumericError::DimensionMismatch => write!(f, "SI dimension mismatch"),
            NumericError::ScaleOutOfBounds { scale, max_scale } => {
                write!(f, "decimal scale {scale} exceeds MAX_SCALE {max_scale}")
            }
        }
    }
}

impl std::error::Error for NumericError {}

// ============================================================================
// 1. Exact Fixed-Point Decimal<const SCALE: u8>
// ============================================================================

/// Computes `10^scale` as `u128`, rejecting scales greater than [`MAX_SCALE`].
#[inline]
pub const fn pow10_u128(scale: u8) -> Result<u128, NumericError> {
    if scale > MAX_SCALE {
        return Err(NumericError::ScaleOutOfBounds {
            scale,
            max_scale: MAX_SCALE,
        });
    }
    match 10u128.checked_pow(scale as u32) {
        Some(v) => Ok(v),
        None => Err(NumericError::Overflow),
    }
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

#[inline]
const fn div_u256_by_u128(hi: u128, lo: u128, d: u128) -> Option<u128> {
    if d == 0 || hi >= d {
        return None;
    }
    if hi == 0 {
        return Some(lo / d);
    }
    let mut rem = hi;
    let mut quot: u128 = 0;
    let mut i: u32 = 128;
    while i > 0 {
        i -= 1;
        let bit = (lo >> i) & 1;
        let top = rem >> 127;
        rem = (rem << 1) | bit;
        if top != 0 || rem >= d {
            rem = rem.wrapping_sub(d);
            quot |= 1_u128 << i;
        }
    }
    Some(quot)
}

#[inline]
const fn signed_from_mag(neg: bool, mag: u128) -> Result<i128, NumericError> {
    if neg {
        let max_neg: u128 = (i128::MAX as u128) + 1;
        if mag > max_neg {
            Err(NumericError::Overflow)
        } else if mag == max_neg {
            Ok(i128::MIN)
        } else {
            Ok(-(mag as i128))
        }
    } else if mag > (i128::MAX as u128) {
        Err(NumericError::Overflow)
    } else {
        Ok(mag as i128)
    }
}

/// Exact fixed-point decimal with an `i128` mantissa representing
/// `mantissa * 10^(-SCALE)` for `SCALE <= MAX_SCALE` (`38`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Decimal<const SCALE: u8> {
    mantissa: i128,
}

impl<const SCALE: u8> Decimal<SCALE> {
    /// Constructs a `Decimal<SCALE>` from a raw scaled `i128` mantissa.
    #[inline]
    pub const fn from_mantissa(mantissa: i128) -> Self {
        Self { mantissa }
    }

    /// Constructs a `Decimal<SCALE>` while validating `SCALE <= MAX_SCALE`.
    #[inline]
    pub const fn try_from_mantissa(mantissa: i128) -> Result<Self, NumericError> {
        if SCALE > MAX_SCALE {
            return Err(NumericError::ScaleOutOfBounds {
                scale: SCALE,
                max_scale: MAX_SCALE,
            });
        }
        Ok(Self { mantissa })
    }

    /// Returns the raw scaled `i128` mantissa.
    #[inline]
    pub const fn mantissa(self) -> i128 {
        self.mantissa
    }

    /// Returns the compile-time base-10 fractional scale.
    #[inline]
    pub const fn scale(self) -> u8 {
        SCALE
    }

    /// Returns the additive identity `0`.
    #[inline]
    pub const fn zero() -> Self {
        Self { mantissa: 0 }
    }

    /// Checked addition returning `Err(NumericError::ScaleOutOfBounds)` if
    /// `SCALE > MAX_SCALE` or `Err(NumericError::Overflow)` on `i128` overflow.
    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Result<Self, NumericError> {
        if SCALE > MAX_SCALE {
            return Err(NumericError::ScaleOutOfBounds {
                scale: SCALE,
                max_scale: MAX_SCALE,
            });
        }
        match self.mantissa.checked_add(rhs.mantissa) {
            Some(m) => Ok(Self { mantissa: m }),
            None => Err(NumericError::Overflow),
        }
    }

    /// Checked subtraction returning `Err(NumericError::ScaleOutOfBounds)` if
    /// `SCALE > MAX_SCALE` or `Err(NumericError::Overflow)` on `i128` overflow.
    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Result<Self, NumericError> {
        if SCALE > MAX_SCALE {
            return Err(NumericError::ScaleOutOfBounds {
                scale: SCALE,
                max_scale: MAX_SCALE,
            });
        }
        match self.mantissa.checked_sub(rhs.mantissa) {
            Some(m) => Ok(Self { mantissa: m }),
            None => Err(NumericError::Overflow),
        }
    }

    /// Checked negation returning `Err(NumericError::ScaleOutOfBounds)` if
    /// `SCALE > MAX_SCALE` or `Err(NumericError::Overflow)` on `i128::MIN`.
    #[inline]
    pub const fn checked_neg(self) -> Result<Self, NumericError> {
        if SCALE > MAX_SCALE {
            return Err(NumericError::ScaleOutOfBounds {
                scale: SCALE,
                max_scale: MAX_SCALE,
            });
        }
        match self.mantissa.checked_neg() {
            Some(m) => Ok(Self { mantissa: m }),
            None => Err(NumericError::Overflow),
        }
    }

    /// Checked fixed-point multiplication `(self * rhs) / 10^SCALE` (truncating
    /// toward zero) using exact 256-bit intermediate arithmetic.
    #[inline]
    pub const fn checked_mul(self, rhs: Self) -> Result<Self, NumericError> {
        let scale_factor = match pow10_u128(SCALE) {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        if self.mantissa == 0 || rhs.mantissa == 0 {
            return Ok(Self { mantissa: 0 });
        }
        let neg = (self.mantissa < 0) ^ (rhs.mantissa < 0);
        let (hi, lo) = mul_u128_wide(self.mantissa.unsigned_abs(), rhs.mantissa.unsigned_abs());
        let Some(mag) = div_u256_by_u128(hi, lo, scale_factor) else {
            return Err(NumericError::Overflow);
        };
        match signed_from_mag(neg && mag != 0, mag) {
            Ok(mantissa) => Ok(Self { mantissa }),
            Err(e) => Err(e),
        }
    }

    /// Checked fixed-point division `(self * 10^SCALE) / rhs` (truncating
    /// toward zero) using exact 256-bit intermediate arithmetic.
    #[inline]
    pub const fn checked_div(self, rhs: Self) -> Result<Self, NumericError> {
        let scale_factor = match pow10_u128(SCALE) {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        if rhs.mantissa == 0 {
            return Err(NumericError::DivisionByZero);
        }
        if self.mantissa == 0 {
            return Ok(Self { mantissa: 0 });
        }
        let neg = (self.mantissa < 0) ^ (rhs.mantissa < 0);
        let (hi, lo) = mul_u128_wide(self.mantissa.unsigned_abs(), scale_factor);
        let Some(mag) = div_u256_by_u128(hi, lo, rhs.mantissa.unsigned_abs()) else {
            return Err(NumericError::Overflow);
        };
        match signed_from_mag(neg && mag != 0, mag) {
            Ok(mantissa) => Ok(Self { mantissa }),
            Err(e) => Err(e),
        }
    }

    /// Double-entry transfer conserving exact `from + to` sum.
    #[inline]
    pub const fn transfer_double_entry(
        from: Self,
        to: Self,
        amt: Self,
    ) -> Result<(Self, Self), NumericError> {
        transfer_double_entry(from, to, amt)
    }
}

/// Transfers `amt` from `from` to `to`, preserving exact `from + to`
/// double-entry conservation whenever both endpoints remain in `i128` range.
#[inline]
pub const fn transfer_double_entry<const S: u8>(
    from: Decimal<S>,
    to: Decimal<S>,
    amt: Decimal<S>,
) -> Result<(Decimal<S>, Decimal<S>), NumericError> {
    let new_from = match from.checked_sub(amt) {
        Ok(v) => v,
        Err(e) => return Err(e),
    };
    let new_to = match to.checked_add(amt) {
        Ok(v) => v,
        Err(e) => return Err(e),
    };
    Ok((new_from, new_to))
}

impl<const SCALE: u8> fmt::Display for Decimal<SCALE> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const ZEROS: &str = "0000000000000000000000000000000000000000";
        if SCALE == 0 {
            return write!(f, "{}", self.mantissa);
        }
        let neg = self.mantissa < 0;
        let abs = self.mantissa.unsigned_abs();
        let scale_usize = usize::from(SCALE);
        let mut buf = [b'0'; 39];
        let mut pos = buf.len();
        let mut n = abs;
        if n == 0 {
            pos = pos.checked_sub(1).ok_or(fmt::Error)?;
            let slot = buf.get_mut(pos).ok_or(fmt::Error)?;
            *slot = b'0';
        } else {
            while n > 0 {
                pos = pos.checked_sub(1).ok_or(fmt::Error)?;
                let slot = buf.get_mut(pos).ok_or(fmt::Error)?;
                *slot = b'0' + (n % 10) as u8;
                n /= 10;
            }
        }
        let digit_bytes = buf.get(pos..).ok_or(fmt::Error)?;
        let Ok(digits) = std::str::from_utf8(digit_bytes) else {
            return Err(fmt::Error);
        };
        if neg {
            f.write_str("-")?;
        }
        if digits.len() <= scale_usize {
            f.write_str("0.")?;
            let mut remaining = scale_usize.saturating_sub(digits.len());
            while remaining > 0 {
                let chunk = remaining.min(ZEROS.len());
                let zeros_slice = ZEROS.get(..chunk).ok_or(fmt::Error)?;
                f.write_str(zeros_slice)?;
                remaining = remaining.saturating_sub(chunk);
            }
            f.write_str(digits)
        } else {
            let split = digits.len().saturating_sub(scale_usize);
            let int_part = digits.get(..split).ok_or(fmt::Error)?;
            let frac_part = digits.get(split..).ok_or(fmt::Error)?;
            f.write_str(int_part)?;
            f.write_str(".")?;
            f.write_str(frac_part)
        }
    }
}

// ============================================================================
// 2. Canonical Bit-Level TotalF64Bits
// ============================================================================

/// IEEE-754 `+0.0` bit pattern.
pub const POS_ZERO_BITS: u64 = 0x0000_0000_0000_0000;
/// IEEE-754 `-0.0` bit pattern.
pub const NEG_ZERO_BITS: u64 = 0x8000_0000_0000_0000;
/// IEEE-754 binary64 exponent mask (bits 62..52).
pub const EXP_MASK: u64 = 0x7ff0_0000_0000_0000;
/// IEEE-754 binary64 significand/fraction mask (bits 51..0).
pub const FRAC_MASK: u64 = 0x000f_ffff_ffff_ffff;
/// Single canonical quiet NaN bit pattern (`+qNaN`).
pub const CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;
/// IEEE-754 binary64 sign-bit mask (bit 63).
const SIGN_MASK: u64 = 0x8000_0000_0000_0000;

/// Canonicalizes raw IEEE-754 binary64 bits:
/// - `-0.0` (`0x8000_0000_0000_0000`) -> `+0.0` (`0`)
/// - All NaNs (`(bits & EXP_MASK) == EXP_MASK && (bits & FRAC_MASK) != 0`)
///   -> single canonical quiet NaN (`0x7ff8_0000_0000_0000`)
/// - All other bit patterns remain unchanged.
#[inline]
pub const fn canonicalize_f64_bits(bits: u64) -> u64 {
    if bits == NEG_ZERO_BITS {
        POS_ZERO_BITS
    } else if (bits & EXP_MASK) == EXP_MASK && (bits & FRAC_MASK) != 0 {
        CANONICAL_NAN_BITS
    } else {
        bits
    }
}

/// Pure bit-level IEEE-754 `u64` canonical representation with 100% coherent
/// `PartialEq`, `Eq`, `PartialOrd`, `Ord`, and `Hash` via the monotone
/// IEEE-754 totalOrder bit-flip key (zero `f64` arithmetic).
#[derive(Debug, Clone, Copy, Default)]
pub struct TotalF64Bits(u64);

impl TotalF64Bits {
    /// Constructs a canonical `TotalF64Bits` directly from raw IEEE-754 `u64` bits.
    #[inline]
    pub const fn from_bits(bits: u64) -> Self {
        Self(canonicalize_f64_bits(bits))
    }

    /// Constructs a canonical `TotalF64Bits` from an `f64` via `to_bits()`.
    #[inline]
    pub const fn from_f64(value: f64) -> Self {
        Self::from_bits(value.to_bits())
    }

    /// Returns the canonical IEEE-754 `u64` bit pattern.
    #[inline]
    pub const fn to_bits(self) -> u64 {
        self.0
    }

    /// Converts back to `f64` via `f64::from_bits`.
    #[inline]
    pub const fn to_f64(self) -> f64 {
        f64::from_bits(self.0)
    }

    /// Returns `true` iff this value is the canonical NaN.
    #[inline]
    pub const fn is_nan(self) -> bool {
        self.0 == CANONICAL_NAN_BITS
    }

    /// Monotone IEEE-754 totalOrder bit-flip key:
    /// - Negative numbers (sign bit 1): invert all 64 bits (`!b`), mapping
    ///   `-inf < ... < -subnormal` monotonically into `[0x000f_..., 0x7fff_...]`.
    /// - Non-negative numbers and canonical `+qNaN` (sign bit 0): flip the
    ///   sign bit (`b ^ SIGN_MASK`), mapping `+0.0 < ... < +inf < NaN`
    ///   monotonically into `[0x8000_..., 0xfff8_...]`.
    #[inline]
    pub const fn order_key(self) -> u64 {
        let mask = ((self.0 as i64) >> 63) as u64;
        self.0 ^ (mask | SIGN_MASK)
    }
}

impl PartialEq for TotalF64Bits {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for TotalF64Bits {}

impl Ord for TotalF64Bits {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.order_key().cmp(&other.order_key())
    }
}

impl PartialOrd for TotalF64Bits {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Hash for TotalF64Bits {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.order_key().hash(state);
    }
}

impl From<f64> for TotalF64Bits {
    #[inline]
    fn from(value: f64) -> Self {
        Self::from_f64(value)
    }
}

// ============================================================================
// 3. Z^7 SI Dimensional Algebra (DimVec) & Physical Quantities (Qty)
// ============================================================================

/// $\mathbb{Z}^7$ SI base-dimension exponent vector:
/// `(m, kg, s, A, K, mol, cd)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DimVec {
    pub m: i8,
    pub kg: i8,
    pub s: i8,
    pub a: i8,
    pub k: i8,
    pub mol: i8,
    pub cd: i8,
}

impl DimVec {
    /// Dimensionless identity (`0, 0, 0, 0, 0, 0, 0`).
    pub const DIMENSIONLESS: Self = Self::dim_one();
    /// Length in meters (`m`).
    pub const METER: Self = Self {
        m: 1,
        ..Self::dim_one()
    };
    /// Mass in kilograms (`kg`).
    pub const KILOGRAM: Self = Self {
        kg: 1,
        ..Self::dim_one()
    };
    /// Time in seconds (`s`).
    pub const SECOND: Self = Self {
        s: 1,
        ..Self::dim_one()
    };
    /// Electric current in amperes (`A`).
    pub const AMPERE: Self = Self {
        a: 1,
        ..Self::dim_one()
    };
    /// Thermodynamic temperature in kelvin (`K`).
    pub const KELVIN: Self = Self {
        k: 1,
        ..Self::dim_one()
    };
    /// Amount of substance in moles (`mol`).
    pub const MOLE: Self = Self {
        mol: 1,
        ..Self::dim_one()
    };
    /// Luminous intensity in candelas (`cd`).
    pub const CANDELA: Self = Self {
        cd: 1,
        ..Self::dim_one()
    };

    /// Returns the dimensionless identity vector `1` (all exponents zero).
    #[inline]
    pub const fn dim_one() -> Self {
        Self {
            m: 0,
            kg: 0,
            s: 0,
            a: 0,
            k: 0,
            mol: 0,
            cd: 0,
        }
    }

    /// Const-compatible structural equality check.
    #[inline]
    pub const fn const_eq(self, other: Self) -> bool {
        self.m == other.m
            && self.kg == other.kg
            && self.s == other.s
            && self.a == other.a
            && self.k == other.k
            && self.mol == other.mol
            && self.cd == other.cd
    }

    /// Multiplies two dimensions (checked component-wise exponent addition,
    /// returning `Err(NumericError::Overflow)` on `i8` overflow).
    #[inline]
    pub const fn dim_mul(self, rhs: Self) -> Result<Self, NumericError> {
        self.checked_dim_mul(rhs)
    }

    /// Divides two dimensions (checked component-wise exponent subtraction,
    /// returning `Err(NumericError::Overflow)` on `i8` overflow).
    #[inline]
    pub const fn dim_div(self, rhs: Self) -> Result<Self, NumericError> {
        self.checked_dim_div(rhs)
    }

    /// Inverts a dimension (checked component-wise exponent negation,
    /// returning `Err(NumericError::Overflow)` on `i8::MIN`).
    #[inline]
    pub const fn dim_inv(self) -> Result<Self, NumericError> {
        self.checked_dim_inv()
    }

    /// Checked dimension multiplication returning `Err(NumericError::Overflow)`
    /// if any `i8` exponent overflows.
    #[inline]
    pub const fn checked_dim_mul(self, rhs: Self) -> Result<Self, NumericError> {
        let (Some(m), Some(kg), Some(s), Some(a), Some(k), Some(mol), Some(cd)) = (
            self.m.checked_add(rhs.m),
            self.kg.checked_add(rhs.kg),
            self.s.checked_add(rhs.s),
            self.a.checked_add(rhs.a),
            self.k.checked_add(rhs.k),
            self.mol.checked_add(rhs.mol),
            self.cd.checked_add(rhs.cd),
        ) else {
            return Err(NumericError::Overflow);
        };
        Ok(Self {
            m,
            kg,
            s,
            a,
            k,
            mol,
            cd,
        })
    }

    /// Checked dimension division returning `Err(NumericError::Overflow)`
    /// if any `i8` exponent overflows.
    #[inline]
    pub const fn checked_dim_div(self, rhs: Self) -> Result<Self, NumericError> {
        let (Some(m), Some(kg), Some(s), Some(a), Some(k), Some(mol), Some(cd)) = (
            self.m.checked_sub(rhs.m),
            self.kg.checked_sub(rhs.kg),
            self.s.checked_sub(rhs.s),
            self.a.checked_sub(rhs.a),
            self.k.checked_sub(rhs.k),
            self.mol.checked_sub(rhs.mol),
            self.cd.checked_sub(rhs.cd),
        ) else {
            return Err(NumericError::Overflow);
        };
        Ok(Self {
            m,
            kg,
            s,
            a,
            k,
            mol,
            cd,
        })
    }

    /// Checked dimension inversion returning `Err(NumericError::Overflow)`
    /// if any `i8` exponent is `i8::MIN`.
    #[inline]
    pub const fn checked_dim_inv(self) -> Result<Self, NumericError> {
        let (Some(m), Some(kg), Some(s), Some(a), Some(k), Some(mol), Some(cd)) = (
            self.m.checked_neg(),
            self.kg.checked_neg(),
            self.s.checked_neg(),
            self.a.checked_neg(),
            self.k.checked_neg(),
            self.mol.checked_neg(),
            self.cd.checked_neg(),
        ) else {
            return Err(NumericError::Overflow);
        };
        Ok(Self {
            m,
            kg,
            s,
            a,
            k,
            mol,
            cd,
        })
    }
}

/// Free-function alias for [`DimVec::dim_one`].
#[inline]
pub const fn dim_one() -> DimVec {
    DimVec::dim_one()
}

/// Free-function alias for [`DimVec::dim_mul`].
#[inline]
pub const fn dim_mul(lhs: DimVec, rhs: DimVec) -> Result<DimVec, NumericError> {
    lhs.dim_mul(rhs)
}

/// Free-function alias for [`DimVec::dim_div`].
#[inline]
pub const fn dim_div(lhs: DimVec, rhs: DimVec) -> Result<DimVec, NumericError> {
    lhs.dim_div(rhs)
}

/// Free-function alias for [`DimVec::dim_inv`].
#[inline]
pub const fn dim_inv(d: DimVec) -> Result<DimVec, NumericError> {
    d.dim_inv()
}

/// Exact integer physical quantity tagged with its SI [`DimVec`].
///
/// Deliberately does NOT implement `PartialOrd`/`Ord` because comparing values
/// with different physical dimensions is physically meaningless; use
/// [`Qty::try_cmp`] instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Qty {
    pub value: i128,
    pub dim: DimVec,
}

impl Qty {
    /// Creates a new `Qty` with the given `value` and SI `dim`.
    #[inline]
    pub const fn new(value: i128, dim: DimVec) -> Self {
        Self { value, dim }
    }

    /// Dimension-safe comparison returning `Some(Ordering)` iff `self.dim == other.dim`,
    /// or `None` when comparing quantities of incompatible dimensions.
    #[inline]
    pub const fn try_cmp(&self, other: &Self) -> Option<Ordering> {
        if !self.dim.const_eq(other.dim) {
            return None;
        }
        if self.value < other.value {
            Some(Ordering::Less)
        } else if self.value > other.value {
            Some(Ordering::Greater)
        } else {
            Some(Ordering::Equal)
        }
    }

    /// Checked addition requiring identical dimensions.
    /// Returns `Err(NumericError::DimensionMismatch)` if `self.dim != rhs.dim`.
    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Result<Self, NumericError> {
        if !self.dim.const_eq(rhs.dim) {
            return Err(NumericError::DimensionMismatch);
        }
        match self.value.checked_add(rhs.value) {
            Some(value) => Ok(Self {
                value,
                dim: self.dim,
            }),
            None => Err(NumericError::Overflow),
        }
    }

    /// Checked subtraction requiring identical dimensions.
    /// Returns `Err(NumericError::DimensionMismatch)` if `self.dim != rhs.dim`.
    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Result<Self, NumericError> {
        if !self.dim.const_eq(rhs.dim) {
            return Err(NumericError::DimensionMismatch);
        }
        match self.value.checked_sub(rhs.value) {
            Some(value) => Ok(Self {
                value,
                dim: self.dim,
            }),
            None => Err(NumericError::Overflow),
        }
    }

    /// Checked multiplication combining values and adding SI dimension exponents.
    #[inline]
    pub const fn checked_mul(self, rhs: Self) -> Result<Self, NumericError> {
        let dim = match self.dim.checked_dim_mul(rhs.dim) {
            Ok(d) => d,
            Err(e) => return Err(e),
        };
        match self.value.checked_mul(rhs.value) {
            Some(value) => Ok(Self { value, dim }),
            None => Err(NumericError::Overflow),
        }
    }

    /// Checked division dividing values and subtracting SI dimension exponents.
    /// Returns `Err(NumericError::DivisionByZero)` if `rhs.value == 0`.
    #[inline]
    pub const fn checked_div(self, rhs: Self) -> Result<Self, NumericError> {
        if rhs.value == 0 {
            return Err(NumericError::DivisionByZero);
        }
        let dim = match self.dim.checked_dim_div(rhs.dim) {
            Ok(d) => d,
            Err(e) => return Err(e),
        };
        match self.value.checked_div(rhs.value) {
            Some(value) => Ok(Self { value, dim }),
            None => Err(NumericError::Overflow),
        }
    }
}

#[cfg(test)]
mod numerics_axiom_unit_tests {
    use super::*;

    /// Deterministic platform-independent 64-bit FNV-1a hasher (avoids unstable `DefaultHasher`).
    struct Fnv1aHasher(u64);

    impl Fnv1aHasher {
        const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01B3;

        const fn new() -> Self {
            Self(Self::OFFSET_BASIS)
        }
    }

    impl Hasher for Fnv1aHasher {
        fn finish(&self) -> u64 {
            self.0
        }

        fn write(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.0 ^= u64::from(b);
                self.0 = self.0.wrapping_mul(Self::PRIME);
            }
        }
    }

    fn hash_of<T: Hash>(value: &T) -> u64 {
        let mut hasher = Fnv1aHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn decimal_checked_add_overflow_and_underflow() {
        assert_eq!(
            Decimal::<2>::from_mantissa(i128::MAX).checked_add(Decimal::<2>::from_mantissa(1)),
            Err(NumericError::Overflow)
        );
        assert_eq!(
            Decimal::<2>::from_mantissa(i128::MIN).checked_add(Decimal::<2>::from_mantissa(-1)),
            Err(NumericError::Overflow)
        );
        assert_eq!(
            Decimal::<2>::from_mantissa(125).checked_add(Decimal::<2>::from_mantissa(75)),
            Ok(Decimal::<2>::from_mantissa(200))
        );
    }

    #[test]
    fn decimal_checked_sub_and_neg_overflow_and_underflow() {
        assert_eq!(
            Decimal::<2>::from_mantissa(i128::MIN).checked_sub(Decimal::<2>::from_mantissa(1)),
            Err(NumericError::Overflow)
        );
        assert_eq!(
            Decimal::<2>::from_mantissa(i128::MAX).checked_sub(Decimal::<2>::from_mantissa(-1)),
            Err(NumericError::Overflow)
        );
        assert_eq!(
            Decimal::<2>::from_mantissa(i128::MIN).checked_neg(),
            Err(NumericError::Overflow)
        );
        assert_eq!(
            Decimal::<2>::from_mantissa(-42).checked_neg(),
            Ok(Decimal::<2>::from_mantissa(42))
        );
    }

    #[test]
    fn decimal_checked_mul_div_and_max_scale_enforcement() {
        // 1.50 * 2.00 = 3.00
        assert_eq!(
            Decimal::<2>::from_mantissa(150).checked_mul(Decimal::<2>::from_mantissa(200)),
            Ok(Decimal::<2>::from_mantissa(300))
        );
        // -3.00 / 2.00 = -1.50
        assert_eq!(
            Decimal::<2>::from_mantissa(-300).checked_div(Decimal::<2>::from_mantissa(200)),
            Ok(Decimal::<2>::from_mantissa(-150))
        );
        // Division by zero
        assert_eq!(
            Decimal::<2>::from_mantissa(100).checked_div(Decimal::<2>::zero()),
            Err(NumericError::DivisionByZero)
        );
        // i128::MIN / -1 overflows
        assert_eq!(
            Decimal::<0>::from_mantissa(i128::MIN).checked_div(Decimal::<0>::from_mantissa(-1)),
            Err(NumericError::Overflow)
        );
        // MAX_SCALE = 38 allowed, 39 rejected
        assert!(Decimal::<38>::try_from_mantissa(1).is_ok());
        assert_eq!(
            Decimal::<39>::try_from_mantissa(1),
            Err(NumericError::ScaleOutOfBounds {
                scale: 39,
                max_scale: MAX_SCALE,
            })
        );
        assert_eq!(
            Decimal::<39>::from_mantissa(1).checked_mul(Decimal::<39>::from_mantissa(1)),
            Err(NumericError::ScaleOutOfBounds {
                scale: 39,
                max_scale: MAX_SCALE,
            })
        );
    }

    #[test]
    fn decimal_display_formatting_and_scale_invariants() {
        assert_eq!(Decimal::<2>::zero().to_string(), "0.00");
        assert_eq!(Decimal::<2>::from_mantissa(-5).to_string(), "-0.05");
        assert_eq!(Decimal::<2>::from_mantissa(12345).to_string(), "123.45");
        assert_eq!(Decimal::<2>::zero().scale(), 2);
        assert_eq!(Decimal::<0>::from_mantissa(-7).to_string(), "-7");
    }

    #[test]
    fn double_entry_conservation_across_boundary_amounts() {
        let cases: [(i128, i128, i128); 5] = [
            (0, 0, 0),
            (1, 0, 1),
            (i128::MAX, 0, i128::MAX),
            (i128::MAX, -1, 1),
            (0, i128::MAX, 0),
        ];

        for (from_m, to_m, amt_m) in cases {
            let from = Decimal::<2>::from_mantissa(from_m);
            let to = Decimal::<2>::from_mantissa(to_m);
            let amt = Decimal::<2>::from_mantissa(amt_m);

            let (new_from, new_to) =
                Decimal::<2>::transfer_double_entry(from, to, amt).expect("valid transfer");
            assert_eq!(transfer_double_entry(from, to, amt), Ok((new_from, new_to)));
            assert_eq!(new_from.mantissa(), from_m - amt_m);
            assert_eq!(new_to.mantissa(), to_m + amt_m);

            let before_sum = from.checked_add(to).expect("before sum in range");
            let after_sum = new_from.checked_add(new_to).expect("after sum in range");
            assert_eq!(before_sum, after_sum);
        }
    }

    #[test]
    fn double_entry_transfer_rejects_endpoint_overflow() {
        assert_eq!(
            transfer_double_entry(
                Decimal::<2>::from_mantissa(10),
                Decimal::<2>::from_mantissa(i128::MAX),
                Decimal::<2>::from_mantissa(1),
            ),
            Err(NumericError::Overflow)
        );
        assert_eq!(
            transfer_double_entry(
                Decimal::<2>::from_mantissa(i128::MIN),
                Decimal::<2>::from_mantissa(0),
                Decimal::<2>::from_mantissa(1),
            ),
            Err(NumericError::Overflow)
        );
    }

    #[test]
    fn total_f64_bits_zero_and_nan_canonicalization_and_hash_consistency() {
        let neg_zero = TotalF64Bits::from_f64(-0.0);
        let pos_zero = TotalF64Bits::from_f64(0.0);
        assert_eq!(neg_zero.to_bits(), POS_ZERO_BITS);
        assert_eq!(pos_zero.to_bits(), POS_ZERO_BITS);
        assert_eq!(neg_zero, pos_zero);
        assert_eq!(neg_zero.cmp(&pos_zero), Ordering::Equal);
        assert_eq!(hash_of(&neg_zero), hash_of(&pos_zero));

        let nans = [
            TotalF64Bits::from_f64(f64::NAN),
            TotalF64Bits::from_bits(0x7ff0_0000_0000_0001),
            TotalF64Bits::from_bits(0xfff8_0000_0000_0000),
            TotalF64Bits::from_bits(0x7ff8_dead_beef_cafe),
        ];
        for nan in nans {
            assert!(nan.is_nan());
            assert_eq!(nan.to_bits(), CANONICAL_NAN_BITS);
            assert_eq!(nan, nans[0]);
            assert_eq!(nan.cmp(&nans[0]), Ordering::Equal);
            assert_eq!(hash_of(&nan), hash_of(&nans[0]));
        }
    }

    #[test]
    fn total_f64_bits_order_axioms_reflexivity_antisymmetry_transitivity() {
        let canonical_ascending = [
            TotalF64Bits::from_f64(f64::NEG_INFINITY),
            TotalF64Bits::from_f64(-f64::MAX),
            TotalF64Bits::from_f64(-1.0),
            TotalF64Bits::from_f64(-f64::MIN_POSITIVE),
            TotalF64Bits::from_bits(0x8000_0000_0000_0001),
            TotalF64Bits::from_f64(0.0),
            TotalF64Bits::from_bits(0x0000_0000_0000_0001),
            TotalF64Bits::from_f64(f64::MIN_POSITIVE),
            TotalF64Bits::from_f64(1.0),
            TotalF64Bits::from_f64(f64::MAX),
            TotalF64Bits::from_f64(f64::INFINITY),
            TotalF64Bits::from_f64(f64::NAN),
        ];

        for window in canonical_ascending.windows(2) {
            assert_eq!(window[0].cmp(&window[1]), Ordering::Less);
        }

        let mut samples = canonical_ascending.to_vec();
        samples.push(TotalF64Bits::from_f64(-0.0));
        samples.push(TotalF64Bits::from_bits(0xfff8_0000_0000_0001));

        for &a in &samples {
            assert_eq!(a, a);
            assert_eq!(a.cmp(&a), Ordering::Equal);
            assert_eq!(a.partial_cmp(&a), Some(Ordering::Equal));

            for &b in &samples {
                assert_eq!(a.cmp(&b), b.cmp(&a).reverse());
                assert_eq!(a == b, a.cmp(&b) == Ordering::Equal);
                if a == b {
                    assert_eq!(hash_of(&a), hash_of(&b));
                }

                for &c in &samples {
                    if a <= b && b <= c {
                        assert!(a <= c);
                    }
                    if a < b && b < c {
                        assert!(a < c);
                    }
                }
            }
        }
    }

    #[test]
    fn dim_vec_abelian_group_and_si_derived_units() {
        let s2 = dim_mul(DimVec::SECOND, DimVec::SECOND).expect("s^2");
        let kg_m = dim_mul(DimVec::KILOGRAM, DimVec::METER).expect("kg*m");
        let force = dim_div(kg_m, s2).expect("N");
        assert_eq!(
            force,
            DimVec {
                m: 1,
                kg: 1,
                s: -2,
                a: 0,
                k: 0,
                mol: 0,
                cd: 0,
            }
        );
        let inv_force = dim_inv(force).expect("inv");
        assert_eq!(dim_mul(force, inv_force), Ok(DimVec::DIMENSIONLESS));
        assert_eq!(dim_mul(force, dim_one()), Ok(force));
        assert_eq!(dim_div(force, force), Ok(DimVec::DIMENSIONLESS));
    }

    #[test]
    fn dim_vec_checked_exponent_overflow_rejections() {
        let max_m = DimVec {
            m: i8::MAX,
            ..DimVec::dim_one()
        };
        assert_eq!(max_m.dim_mul(DimVec::METER), Err(NumericError::Overflow));
        assert_eq!(
            max_m.checked_dim_mul(DimVec::METER),
            Err(NumericError::Overflow)
        );

        let min_s = DimVec {
            s: i8::MIN,
            ..DimVec::dim_one()
        };
        assert_eq!(min_s.dim_div(DimVec::SECOND), Err(NumericError::Overflow));
        assert_eq!(min_s.dim_inv(), Err(NumericError::Overflow));
        assert_eq!(
            min_s.checked_dim_div(DimVec::SECOND),
            Err(NumericError::Overflow)
        );
        assert_eq!(min_s.checked_dim_inv(), Err(NumericError::Overflow));
    }

    #[test]
    fn qty_try_cmp_enforces_dimensional_safety() {
        let d1 = Qty::new(10, DimVec::METER);
        let d2 = Qty::new(20, DimVec::METER);
        let t1 = Qty::new(10, DimVec::SECOND);
        assert_eq!(d1.try_cmp(&d2), Some(Ordering::Less));
        assert_eq!(d2.try_cmp(&d1), Some(Ordering::Greater));
        assert_eq!(d1.try_cmp(&d1), Some(Ordering::Equal));
        assert_eq!(d1.try_cmp(&t1), None);
    }

    #[test]
    fn qty_checked_add_and_sub_reject_dimension_mismatch() {
        let dist = Qty::new(10, DimVec::METER);
        let time = Qty::new(5, DimVec::SECOND);
        assert_eq!(dist.checked_add(time), Err(NumericError::DimensionMismatch));
        assert_eq!(dist.checked_sub(time), Err(NumericError::DimensionMismatch));

        assert_eq!(
            dist.checked_add(Qty::new(2, DimVec::METER)),
            Ok(Qty::new(12, DimVec::METER))
        );
        assert_eq!(
            Qty::new(i128::MAX, DimVec::METER).checked_add(Qty::new(1, DimVec::METER)),
            Err(NumericError::Overflow)
        );
    }

    #[test]
    fn qty_checked_mul_overflow_and_dimension_composition() {
        let mass = Qty::new(5, DimVec::KILOGRAM);
        let dist = Qty::new(10, DimVec::METER);
        assert_eq!(
            mass.checked_mul(dist),
            Ok(Qty::new(
                50,
                DimVec {
                    m: 1,
                    kg: 1,
                    ..DimVec::dim_one()
                }
            ))
        );

        assert_eq!(
            Qty::new(i128::MAX, DimVec::METER).checked_mul(Qty::new(2, DimVec::DIMENSIONLESS)),
            Err(NumericError::Overflow)
        );

        let max_dim = Qty::new(
            1,
            DimVec {
                m: i8::MAX,
                ..DimVec::dim_one()
            },
        );
        assert_eq!(
            max_dim.checked_mul(Qty::new(1, DimVec::METER)),
            Err(NumericError::Overflow)
        );
    }

    #[test]
    fn qty_checked_div_by_zero_and_min_div_neg_one_overflow() {
        assert_eq!(
            Qty::new(100, DimVec::METER).checked_div(Qty::new(0, DimVec::SECOND)),
            Err(NumericError::DivisionByZero)
        );
        assert_eq!(
            Qty::new(i128::MIN, DimVec::METER).checked_div(Qty::new(-1, DimVec::SECOND)),
            Err(NumericError::Overflow)
        );
        assert_eq!(
            Qty::new(100, DimVec::METER).checked_div(Qty::new(4, DimVec::SECOND)),
            Ok(Qty::new(
                25,
                DimVec::METER.dim_div(DimVec::SECOND).expect("m/s")
            ))
        );
    }
}
