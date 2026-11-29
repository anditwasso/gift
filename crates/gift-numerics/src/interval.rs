//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! IEEE 1788-2015 sound closed interval arithmetic for deterministic Gift numerics.
//!
//! Provides:
//! - [`Interval`]: exact closed integer interval `[lo, hi]` over `i128` (`lo <= hi`).
//! - [`F64Interval`]: exact scaled fixed-point closed interval (`lo`, `hi` in `i128`
//!   at `scale <= MAX_SCALE`) with directed outward rounding on multiplication so
//!   inclusion monotonicity holds deterministically across all target platforms.

use std::fmt;

use crate::{MAX_SCALE, pow10_u128};

/// Errors returned by checked interval construction and arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntervalError {
    /// Lower bound strictly exceeded upper bound (`lo > hi`).
    InvalidBounds { lo: i128, hi: i128 },
    /// Checked interval arithmetic overflowed `i128` bounds.
    Overflow,
    /// Fixed-point scales did not match or exceeded `MAX_SCALE`.
    ScaleMismatch { lhs_scale: u8, rhs_scale: u8 },
}

impl fmt::Display for IntervalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBounds { lo, hi } => {
                write!(f, "invalid interval bounds: lower {lo} > upper {hi}")
            }
            Self::Overflow => write!(f, "interval arithmetic overflow"),
            Self::ScaleMismatch {
                lhs_scale,
                rhs_scale,
            } => write!(
                f,
                "interval scale mismatch or out of range: lhs={lhs_scale}, rhs={rhs_scale}"
            ),
        }
    }
}

impl std::error::Error for IntervalError {}

#[inline]
const fn min_i128(a: i128, b: i128) -> i128 {
    if a < b { a } else { b }
}

#[inline]
const fn max_i128(a: i128, b: i128) -> i128 {
    if a > b { a } else { b }
}

/// Directed rounding towards $-\infty$: `floor(num / den)` for `den > 0`.
#[inline]
const fn div_floor_pos(num: i128, den: i128) -> Result<i128, IntervalError> {
    if den <= 0 {
        return Err(IntervalError::Overflow);
    }
    let Some(q) = num.checked_div(den) else {
        return Err(IntervalError::Overflow);
    };
    let Some(r) = num.checked_rem(den) else {
        return Err(IntervalError::Overflow);
    };
    if r < 0 {
        match q.checked_sub(1) {
            Some(v) => Ok(v),
            None => Err(IntervalError::Overflow),
        }
    } else {
        Ok(q)
    }
}

/// Directed rounding towards $+\infty$: `ceil(num / den)` for `den > 0`.
#[inline]
const fn div_ceil_pos(num: i128, den: i128) -> Result<i128, IntervalError> {
    if den <= 0 {
        return Err(IntervalError::Overflow);
    }
    let Some(q) = num.checked_div(den) else {
        return Err(IntervalError::Overflow);
    };
    let Some(r) = num.checked_rem(den) else {
        return Err(IntervalError::Overflow);
    };
    if r > 0 {
        match q.checked_add(1) {
            Some(v) => Ok(v),
            None => Err(IntervalError::Overflow),
        }
    } else {
        Ok(q)
    }
}

/// IEEE 1788-2015 sound closed interval `[lo, hi]` over exact `i128` integers.
///
/// Invariant: `self.lo <= self.hi` always holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Interval {
    lo: i128,
    hi: i128,
}

impl Interval {
    /// Constructs a closed interval `[lo, hi]`, rejecting inverted bounds (`lo > hi`).
    #[inline]
    pub const fn new(lo: i128, hi: i128) -> Result<Self, IntervalError> {
        if lo > hi {
            return Err(IntervalError::InvalidBounds { lo, hi });
        }
        Ok(Self { lo, hi })
    }

    /// Constructs a degenerate singleton interval `[v, v]`.
    #[inline]
    #[must_use]
    pub const fn singleton(v: i128) -> Self {
        Self { lo: v, hi: v }
    }

    /// Lower endpoint of the closed interval.
    #[inline]
    #[must_use]
    pub const fn lo(self) -> i128 {
        self.lo
    }

    /// Upper endpoint of the closed interval.
    #[inline]
    #[must_use]
    pub const fn hi(self) -> i128 {
        self.hi
    }

    /// Checked interval addition: `[a.lo + b.lo, a.hi + b.hi]`.
    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Result<Self, IntervalError> {
        let Some(lo) = self.lo.checked_add(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        let Some(hi) = self.hi.checked_add(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        Ok(Self { lo, hi })
    }

    /// Checked interval subtraction: `[a.lo - b.hi, a.hi - b.lo]`.
    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Result<Self, IntervalError> {
        let Some(lo) = self.lo.checked_sub(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        let Some(hi) = self.hi.checked_sub(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        Ok(Self { lo, hi })
    }

    /// Checked interval multiplication over all four endpoint products.
    #[inline]
    pub const fn checked_mul(self, rhs: Self) -> Result<Self, IntervalError> {
        let Some(p0) = self.lo.checked_mul(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        let Some(p1) = self.lo.checked_mul(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        let Some(p2) = self.hi.checked_mul(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        let Some(p3) = self.hi.checked_mul(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        let lo = min_i128(min_i128(p0, p1), min_i128(p2, p3));
        let hi = max_i128(max_i128(p0, p1), max_i128(p2, p3));
        Ok(Self { lo, hi })
    }

    /// Returns `true` iff `v` lies in `[self.lo, self.hi]`.
    #[inline]
    #[must_use]
    pub const fn contains(self, v: i128) -> bool {
        v >= self.lo && v <= self.hi
    }

    /// Returns the intersection `[max(a.lo, b.lo), min(a.hi, b.hi)]`, or `None` if disjoint.
    #[inline]
    #[must_use]
    pub const fn intersect(self, rhs: Self) -> Option<Self> {
        let lo = max_i128(self.lo, rhs.lo);
        let hi = min_i128(self.hi, rhs.hi);
        if lo <= hi {
            Some(Self { lo, hi })
        } else {
            None
        }
    }

    /// Returns the tightest interval hull `[min(a.lo, b.lo), max(a.hi, b.hi)]`.
    #[inline]
    #[must_use]
    pub const fn hull(self, rhs: Self) -> Self {
        Self {
            lo: min_i128(self.lo, rhs.lo),
            hi: max_i128(self.hi, rhs.hi),
        }
    }

    /// Exact unsigned width `hi - lo` (overflow-free across the entire `i128` range).
    #[inline]
    #[must_use]
    pub const fn width(self) -> u128 {
        self.hi.abs_diff(self.lo)
    }

    /// Overflow-free midpoint guaranteed to lie inside `[self.lo, self.hi]`.
    #[inline]
    #[must_use]
    pub const fn midpoint(self) -> i128 {
        let half = (self.hi.abs_diff(self.lo) / 2) as i128;
        self.lo.wrapping_add(half)
    }
}

/// Deterministic IEEE 1788-2015 closed interval over exact scaled fixed-point `i128` bounds.
///
/// Represents `[lo / 10^scale, hi / 10^scale]` with `lo <= hi` and `scale <= MAX_SCALE`.
/// Using exact `i128` scaled bounds with directed outward rounding (`floor` for lower,
/// `ceil` for upper) guarantees 100% platform-independent inclusion monotonicity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct F64Interval {
    lo: i128,
    hi: i128,
    scale: u8,
}

impl F64Interval {
    /// Constructs a scaled closed interval `[lo, hi]` at decimal `scale`.
    #[inline]
    pub const fn new(lo: i128, hi: i128, scale: u8) -> Result<Self, IntervalError> {
        if scale > MAX_SCALE {
            return Err(IntervalError::ScaleMismatch {
                lhs_scale: scale,
                rhs_scale: MAX_SCALE,
            });
        }
        if lo > hi {
            return Err(IntervalError::InvalidBounds { lo, hi });
        }
        Ok(Self { lo, hi, scale })
    }

    /// Constructs a degenerate singleton scaled interval `[v, v]` at `scale`.
    #[inline]
    pub const fn singleton(v: i128, scale: u8) -> Result<Self, IntervalError> {
        Self::new(v, v, scale)
    }

    /// Lower scaled endpoint.
    #[inline]
    #[must_use]
    pub const fn lo(self) -> i128 {
        self.lo
    }

    /// Upper scaled endpoint.
    #[inline]
    #[must_use]
    pub const fn hi(self) -> i128 {
        self.hi
    }

    /// Base-10 fractional scale.
    #[inline]
    #[must_use]
    pub const fn scale(self) -> u8 {
        self.scale
    }

    /// Checked scaled interval addition (requires matching scales).
    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Result<Self, IntervalError> {
        if self.scale != rhs.scale {
            return Err(IntervalError::ScaleMismatch {
                lhs_scale: self.scale,
                rhs_scale: rhs.scale,
            });
        }
        let Some(lo) = self.lo.checked_add(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        let Some(hi) = self.hi.checked_add(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        Ok(Self {
            lo,
            hi,
            scale: self.scale,
        })
    }

    /// Checked scaled interval subtraction (requires matching scales).
    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Result<Self, IntervalError> {
        if self.scale != rhs.scale {
            return Err(IntervalError::ScaleMismatch {
                lhs_scale: self.scale,
                rhs_scale: rhs.scale,
            });
        }
        let Some(lo) = self.lo.checked_sub(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        let Some(hi) = self.hi.checked_sub(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        Ok(Self {
            lo,
            hi,
            scale: self.scale,
        })
    }

    /// Checked scaled interval multiplication with outward rounding (`floor` lower, `ceil` upper)
    /// preserving IEEE 1788-2015 inclusion monotonicity.
    #[inline]
    pub const fn checked_mul(self, rhs: Self) -> Result<Self, IntervalError> {
        if self.scale != rhs.scale {
            return Err(IntervalError::ScaleMismatch {
                lhs_scale: self.scale,
                rhs_scale: rhs.scale,
            });
        }
        let Ok(factor_u128) = pow10_u128(self.scale) else {
            return Err(IntervalError::Overflow);
        };
        if factor_u128 > i128::MAX as u128 {
            return Err(IntervalError::Overflow);
        }
        let factor = factor_u128 as i128;

        let Some(p0) = self.lo.checked_mul(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        let Some(p1) = self.lo.checked_mul(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        let Some(p2) = self.hi.checked_mul(rhs.lo) else {
            return Err(IntervalError::Overflow);
        };
        let Some(p3) = self.hi.checked_mul(rhs.hi) else {
            return Err(IntervalError::Overflow);
        };
        let raw_lo = min_i128(min_i128(p0, p1), min_i128(p2, p3));
        let raw_hi = max_i128(max_i128(p0, p1), max_i128(p2, p3));

        let lo = match div_floor_pos(raw_lo, factor) {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        let hi = match div_ceil_pos(raw_hi, factor) {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        Ok(Self {
            lo,
            hi,
            scale: self.scale,
        })
    }

    /// Returns `true` iff scaled value `v` lies in `[self.lo, self.hi]`.
    #[inline]
    #[must_use]
    pub const fn contains(self, v: i128) -> bool {
        v >= self.lo && v <= self.hi
    }

    /// Returns the intersection of two same-scale intervals, or `Ok(None)` if disjoint.
    #[inline]
    pub const fn intersect(self, rhs: Self) -> Result<Option<Self>, IntervalError> {
        if self.scale != rhs.scale {
            return Err(IntervalError::ScaleMismatch {
                lhs_scale: self.scale,
                rhs_scale: rhs.scale,
            });
        }
        let lo = max_i128(self.lo, rhs.lo);
        let hi = min_i128(self.hi, rhs.hi);
        if lo <= hi {
            Ok(Some(Self {
                lo,
                hi,
                scale: self.scale,
            }))
        } else {
            Ok(None)
        }
    }

    /// Returns the tightest interval hull of two same-scale intervals.
    #[inline]
    pub const fn hull(self, rhs: Self) -> Result<Self, IntervalError> {
        if self.scale != rhs.scale {
            return Err(IntervalError::ScaleMismatch {
                lhs_scale: self.scale,
                rhs_scale: rhs.scale,
            });
        }
        Ok(Self {
            lo: min_i128(self.lo, rhs.lo),
            hi: max_i128(self.hi, rhs.hi),
            scale: self.scale,
        })
    }

    /// Exact unsigned scaled width `hi - lo`.
    #[inline]
    #[must_use]
    pub const fn width(self) -> u128 {
        self.hi.abs_diff(self.lo)
    }

    /// Overflow-free scaled midpoint guaranteed to lie inside `[self.lo, self.hi]`.
    #[inline]
    #[must_use]
    pub const fn midpoint(self) -> i128 {
        let half = (self.hi.abs_diff(self.lo) / 2) as i128;
        self.lo.wrapping_add(half)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_rejects_inverted_bounds_and_handles_singleton_hull_intersect() {
        assert_eq!(
            Interval::new(10, 5),
            Err(IntervalError::InvalidBounds { lo: 10, hi: 5 })
        );
        let s = Interval::singleton(7);
        assert_eq!(s.lo(), 7);
        assert_eq!(s.hi(), 7);
        assert_eq!(s.width(), 0);
        assert_eq!(s.midpoint(), 7);
        assert!(s.contains(7));
        assert!(!s.contains(8));

        let a = Interval::new(-4, 6).expect("valid interval a");
        let b = Interval::new(2, 10).expect("valid interval b");
        assert_eq!(a.intersect(b), Some(Interval::new(2, 6).expect("overlap")));
        assert_eq!(a.hull(b), Interval::new(-4, 10).expect("hull"));

        let c = Interval::new(11, 20).expect("disjoint interval");
        assert_eq!(a.intersect(c), None);

        let full = Interval::new(i128::MIN, i128::MAX).expect("full i128 range");
        assert_eq!(full.width(), u128::MAX);
        assert!(full.contains(full.midpoint()));
    }

    #[test]
    fn interval_inclusion_monotonicity_add_sub_mul() {
        let intervals = [
            Interval::new(-5, -1).expect("neg"),
            Interval::new(-3, 4).expect("crossing zero"),
            Interval::new(0, 0).expect("zero"),
            Interval::new(2, 6).expect("pos"),
        ];

        for i in intervals {
            for j in intervals {
                let sum = i.checked_add(j).expect("add");
                let diff = i.checked_sub(j).expect("sub");
                let prod = i.checked_mul(j).expect("mul");
                for a in i.lo()..=i.hi() {
                    for b in j.lo()..=j.hi() {
                        assert!(sum.contains(a + b), "a+b must be in I+J");
                        assert!(diff.contains(a - b), "a-b must be in I-J");
                        assert!(prod.contains(a * b), "a*b must be in I*J");
                    }
                }
            }
        }
    }

    #[test]
    fn f64_interval_outward_rounding_inclusion_monotonicity() {
        // Scale 2 => 1 unit = 0.01
        let i = F64Interval::new(-150, 225, 2).expect("valid scaled interval i");
        let j = F64Interval::new(-120, 175, 2).expect("valid scaled interval j");
        let sum = i.checked_add(j).expect("scaled add");
        let prod = i.checked_mul(j).expect("scaled mul");

        // Sample exact points inside i and j; exact real product (a*b)/100 must be enclosed
        // between prod.lo()*100 and prod.hi()*100.
        for a in [-150_i128, -37, 0, 111, 225] {
            for b in [-120_i128, -55, 0, 83, 175] {
                assert!(sum.contains(a + b));
                let exact_scaled_x100 = a * b;
                assert!(prod.lo() * 100 <= exact_scaled_x100);
                assert!(exact_scaled_x100 <= prod.hi() * 100);
            }
        }
    }
}
