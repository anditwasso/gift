//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Pure deterministic arbitrary-precision signed integer (`BigInt`) for `gift-numerics`.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]` with zero panics and zero slice/vector indexing in production code
//! - Canonical normalized representation: little-endian base-$2^{32}$ limbs with no trailing zero
//!   limbs and unique zero (`neg == false && limbs.is_empty()`), ensuring coherent `Eq`, `Ord`,
//!   and `Hash`
//! - Exact base-10 `parse_decimal` and `Display` formatting with zero floating-point operations

use std::cmp::Ordering;
use std::fmt;

/// Error returned when parsing a decimal string into a [`BigInt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BigIntError {
    /// Input string was empty or contained only a sign without digits.
    EmptyInput,
    /// Input string contained a non-ASCII-decimal character.
    InvalidDigit,
}

impl fmt::Display for BigIntError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => f.write_str("bigint decimal input is empty"),
            Self::InvalidDigit => f.write_str("bigint decimal input contains an invalid digit"),
        }
    }
}

impl std::error::Error for BigIntError {}

/// Arbitrary-precision signed integer using canonical little-endian base-$2^{32}$ limbs.
///
/// Representation invariants:
/// - `limbs.last() != Some(&0)` (no leading zero limbs)
/// - `limbs.is_empty() => !neg` (unique canonical zero; `-0` cannot exist)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BigInt {
    neg: bool,
    limbs: Vec<u32>,
}

impl Default for BigInt {
    fn default() -> Self {
        Self::zero()
    }
}

impl BigInt {
    /// Returns the canonical zero `BigInt`.
    #[inline]
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            neg: false,
            limbs: Vec::new(),
        }
    }

    /// Constructs a `BigInt` from any signed 128-bit integer (including `i128::MIN`).
    #[must_use]
    pub fn from_i128(value: i128) -> Self {
        if value == 0 {
            return Self::zero();
        }
        let neg = value < 0;
        let mut mag = value.unsigned_abs();
        let mut limbs = Vec::with_capacity(4);
        while mag != 0 {
            limbs.push((mag & 0xFFFF_FFFF) as u32);
            mag >>= 32;
        }
        let mut out = Self { neg, limbs };
        out.normalize();
        out
    }

    /// Returns `true` iff `self == 0`.
    #[inline]
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// Returns `true` iff `self < 0`.
    #[inline]
    #[must_use]
    pub fn is_negative(&self) -> bool {
        self.neg && !self.limbs.is_empty()
    }

    /// Returns `-self`, preserving canonical zero.
    #[must_use]
    pub fn neg(&self) -> Self {
        if self.is_zero() {
            Self::zero()
        } else {
            Self {
                neg: !self.neg,
                limbs: self.limbs.clone(),
            }
        }
    }

    /// Returns `|self|`.
    #[must_use]
    pub fn abs(&self) -> Self {
        Self {
            neg: false,
            limbs: self.limbs.clone(),
        }
    }

    /// Exact arbitrary-precision addition `self + rhs`.
    #[must_use]
    pub fn add(&self, rhs: &Self) -> Self {
        if self.is_zero() {
            return rhs.clone();
        }
        if rhs.is_zero() {
            return self.clone();
        }
        if self.neg == rhs.neg {
            let mut out = Self {
                neg: self.neg,
                limbs: add_mag(&self.limbs, &rhs.limbs),
            };
            out.normalize();
            return out;
        }
        match cmp_mag(&self.limbs, &rhs.limbs) {
            Ordering::Equal => Self::zero(),
            Ordering::Greater => {
                let mut out = Self {
                    neg: self.neg,
                    limbs: sub_mag(&self.limbs, &rhs.limbs),
                };
                out.normalize();
                out
            }
            Ordering::Less => {
                let mut out = Self {
                    neg: rhs.neg,
                    limbs: sub_mag(&rhs.limbs, &self.limbs),
                };
                out.normalize();
                out
            }
        }
    }

    /// Exact arbitrary-precision subtraction `self - rhs`.
    #[must_use]
    pub fn sub(&self, rhs: &Self) -> Self {
        self.add(&rhs.neg())
    }

    /// Exact arbitrary-precision multiplication `self * rhs`.
    #[must_use]
    pub fn mul(&self, rhs: &Self) -> Self {
        if self.is_zero() || rhs.is_zero() {
            return Self::zero();
        }
        let mut out = Self {
            neg: self.neg != rhs.neg,
            limbs: mul_mag(&self.limbs, &rhs.limbs),
        };
        out.normalize();
        out
    }

    /// Parses a base-10 signed integer string (`[+-]?[0-9]+`).
    ///
    /// Leading zeros are accepted and `-0` is normalized to canonical zero.
    pub fn parse_decimal(input: &str) -> Result<Self, BigIntError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(BigIntError::EmptyInput);
        }
        let (neg, digits) = if let Some(rest) = trimmed.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = trimmed.strip_prefix('+') {
            (false, rest)
        } else {
            (false, trimmed)
        };
        if digits.is_empty() {
            return Err(BigIntError::EmptyInput);
        }

        let mut limbs: Vec<u32> = Vec::new();
        for b in digits.bytes() {
            if !b.is_ascii_digit() {
                return Err(BigIntError::InvalidDigit);
            }
            let d = u64::from(b - b'0');
            mul_add_small_in_place(&mut limbs, 10, d);
        }

        let mut out = Self { neg, limbs };
        out.normalize();
        Ok(out)
    }

    fn normalize(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        if self.limbs.is_empty() {
            self.neg = false;
        }
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BigInt {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.is_negative(), other.is_negative()) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => cmp_mag(&self.limbs, &other.limbs),
            (true, true) => cmp_mag(&other.limbs, &self.limbs),
        }
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            return f.write_str("0");
        }
        if self.neg {
            f.write_str("-")?;
        }
        const CHUNK_BASE: u64 = 1_000_000_000;
        let mut work = self.limbs.clone();
        let mut chunks: Vec<u32> = Vec::new();
        while !work.is_empty() {
            let rem = div_rem_small_in_place(&mut work, CHUNK_BASE);
            chunks.push(rem as u32);
        }
        let mut iter = chunks.iter().rev();
        if let Some(first) = iter.next() {
            write!(f, "{first}")?;
        }
        for chunk in iter {
            write!(f, "{chunk:09}")?;
        }
        Ok(())
    }
}

fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
    match a.len().cmp(&b.len()) {
        Ordering::Equal => {
            for (&x, &y) in a.iter().rev().zip(b.iter().rev()) {
                match x.cmp(&y) {
                    Ordering::Equal => continue,
                    non_eq => return non_eq,
                }
            }
            Ordering::Equal
        }
        non_eq => non_eq,
    }
}

fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let max_len = a.len().max(b.len());
    let mut out = Vec::with_capacity(max_len.saturating_add(1));
    let mut carry: u64 = 0;
    for i in 0..max_len {
        let av = u64::from(a.get(i).copied().unwrap_or(0));
        let bv = u64::from(b.get(i).copied().unwrap_or(0));
        let sum = av + bv + carry;
        out.push((sum & 0xFFFF_FFFF) as u32);
        carry = sum >> 32;
    }
    if carry != 0 {
        out.push(carry as u32);
    }
    out
}

/// Computes `a - b` assuming `cmp_mag(a, b) != Ordering::Less`.
fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow: i64 = 0;
    for i in 0..a.len() {
        let av = i64::from(a.get(i).copied().unwrap_or(0));
        let bv = i64::from(b.get(i).copied().unwrap_or(0));
        let mut diff = av - bv - borrow;
        if diff < 0 {
            diff += 1_i64 << 32;
            borrow = 1;
        } else {
            borrow = 0;
        }
        out.push(diff as u32);
    }
    while out.last() == Some(&0) {
        out.pop();
    }
    out
}

fn mul_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = vec![0_u32; a.len().saturating_add(b.len())];
    for (i, &av) in a.iter().enumerate() {
        let mut carry: u64 = 0;
        let av64 = u64::from(av);
        for (j, &bv) in b.iter().enumerate() {
            let idx = i.saturating_add(j);
            let existing = u64::from(out.get(idx).copied().unwrap_or(0));
            let prod = av64 * u64::from(bv) + existing + carry;
            if let Some(slot) = out.get_mut(idx) {
                *slot = (prod & 0xFFFF_FFFF) as u32;
            }
            carry = prod >> 32;
        }
        let mut k = i.saturating_add(b.len());
        while carry != 0 {
            if let Some(slot) = out.get_mut(k) {
                let sum = u64::from(*slot) + carry;
                *slot = (sum & 0xFFFF_FFFF) as u32;
                carry = sum >> 32;
            } else {
                out.push((carry & 0xFFFF_FFFF) as u32);
                carry >>= 32;
            }
            k = k.saturating_add(1);
        }
    }
    while out.last() == Some(&0) {
        out.pop();
    }
    out
}

fn mul_add_small_in_place(limbs: &mut Vec<u32>, mul: u64, add: u64) {
    let mut carry = add;
    for limb in limbs.iter_mut() {
        let cur = u64::from(*limb) * mul + carry;
        *limb = (cur & 0xFFFF_FFFF) as u32;
        carry = cur >> 32;
    }
    while carry != 0 {
        limbs.push((carry & 0xFFFF_FFFF) as u32);
        carry >>= 32;
    }
}

fn div_rem_small_in_place(limbs: &mut Vec<u32>, divisor: u64) -> u64 {
    let mut rem: u64 = 0;
    for limb in limbs.iter_mut().rev() {
        let cur = (rem << 32) | u64::from(*limb);
        *limb = (cur / divisor) as u32;
        rem = cur % divisor;
    }
    while limbs.last() == Some(&0) {
        limbs.pop();
    }
    rem
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bigint_zero_and_i128_extremes_roundtrip() {
        let z = BigInt::zero();
        assert!(z.is_zero());
        assert!(!z.is_negative());
        assert_eq!(z.to_string(), "0");
        assert_eq!(BigInt::parse_decimal("-0"), Ok(BigInt::zero()));
        assert_eq!(BigInt::parse_decimal("+0000"), Ok(BigInt::zero()));

        for v in [0_i128, 1, -1, 42, -9_999_999_999, i128::MAX, i128::MIN] {
            let b = BigInt::from_i128(v);
            assert_eq!(b.is_zero(), v == 0);
            assert_eq!(b.is_negative(), v < 0);
            let s = b.to_string();
            assert_eq!(s, v.to_string());
            assert_eq!(BigInt::parse_decimal(&s), Ok(b));
        }
    }

    #[test]
    fn bigint_arbitrary_precision_add_sub_mul_and_ord() {
        let a = BigInt::parse_decimal("10000000000000000000000000000000000000000")
            .expect("10^40 must parse");
        let prod = a.mul(&a);
        assert_eq!(
            prod.to_string(),
            "100000000000000000000000000000000000000000000000000000000000000000000000000000000"
        );

        let neg_a = a.neg();
        assert!(neg_a < BigInt::zero());
        assert!(BigInt::zero() < a);
        assert!(a < prod);
        assert_eq!(a.add(&neg_a), BigInt::zero());
        assert_eq!(a.sub(&a), BigInt::zero());

        let x = BigInt::from_i128(i128::MAX);
        let y = BigInt::from_i128(i128::MAX);
        let sum = x.add(&y);
        assert!(sum > x);
        assert_eq!(sum.sub(&y), x);

        let neg_prod = neg_a.mul(&BigInt::from_i128(3));
        assert!(neg_prod.is_negative());
        assert_eq!(
            neg_prod.to_string(),
            "-30000000000000000000000000000000000000000"
        );
    }

    #[test]
    fn bigint_parse_decimal_rejects_invalid_inputs() {
        assert_eq!(BigInt::parse_decimal(""), Err(BigIntError::EmptyInput));
        assert_eq!(BigInt::parse_decimal("   "), Err(BigIntError::EmptyInput));
        assert_eq!(BigInt::parse_decimal("-"), Err(BigIntError::EmptyInput));
        assert_eq!(BigInt::parse_decimal("+"), Err(BigIntError::EmptyInput));
        assert_eq!(
            BigInt::parse_decimal("123a45"),
            Err(BigIntError::InvalidDigit)
        );
        assert_eq!(
            BigInt::parse_decimal("12.34"),
            Err(BigIntError::InvalidDigit)
        );
    }
}
