// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! @spec(ARCHITECTURE_STANDARD.md)
//!
//! Canonical deterministic 64-bit `SplitMix64` PRNG and shared fault-schedule
//! domain-separation salt for `gift-v1-frontend`.
//!
//! Single Source of Truth (SSOT) replacing duplicated `SplitMix64` definitions
//! across fuzzers and deterministic simulation testing (DST) harnesses.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Bit-exact across all target architectures (strictly wrapping integer arithmetic)
//!
//!   Zero wall-clock or OS entropy
//!
//!   Zero floating-point types or operations

use serde::{Deserialize, Serialize};

/// Domain separation salt for deriving fault schedules from a simulation seed
/// without colliding with the primary workload `SplitMix64` stream.
pub const FAULT_SCHEDULE_SALT: u64 = 0xD6E8_FEB8_6659_FD93;

/// Deterministic 64-bit `SplitMix64` pseudo-random number generator.
///
/// Bit-exact across all target architectures; uses strictly wrapping integer arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a new deterministic `SplitMix64` initialized with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the internal state word for diagnostics or checkpointing.
    #[must_use]
    pub const fn state(&self) -> u64 {
        self.state
    }

    /// Advances the PRNG state and returns the next uniformly distributed `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic integer in `[0, upper_exclusive)`.
    ///
    /// Returns `0` when `upper_exclusive <= 1`.
    pub fn next_u64_below(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            return 0;
        }
        self.next_u64() % upper_exclusive
    }

    /// Returns a deterministic `i64` in the inclusive range `[low, high]`.
    ///
    /// If `low >= high`, returns `low`.
    pub fn next_range(&mut self, low: i64, high: i64) -> i64 {
        if low >= high {
            return low;
        }
        let span: u128 = (i128::from(high) - i128::from(low) + 1) as u128;
        let sample = u128::from(self.next_u64());
        let offset = if span == (1u128 << 64) {
            sample
        } else {
            sample % span
        };
        (i128::from(low) + (offset as i128)) as i64
    }

    /// Returns a deterministic `i64` in the inclusive range `[low, high]`.
    ///
    /// Alias of [`Self::next_range`].
    pub fn next_i64_inclusive(&mut self, low: i64, high: i64) -> i64 {
        self.next_range(low, high)
    }

    /// Returns a deterministic `i128` in the inclusive range `[lo, hi]`.
    pub fn range_i128(&mut self, lo: i128, hi: i128) -> i128 {
        debug_assert!(lo <= hi);
        if lo >= hi {
            return lo;
        }
        let span = (hi - lo) as u128 + 1;
        let offset = (self.next_u64() as u128) % span;
        lo + (offset as i128)
    }

    /// Returns a deterministic index in `0..upper`.
    pub fn next_usize(&mut self, upper: usize) -> usize {
        debug_assert!(upper > 0);
        if upper == 0 {
            let _ = self.next_u64();
            return 0;
        }
        (self.next_u64() as usize) % upper
    }

    /// Picks a deterministic element from a non-empty slice.
    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let idx = self.next_usize(items.len());
        &items[idx]
    }

    /// Returns `true` with exact integer probability `bps / 10_000`.
    pub fn next_bool_bps(&mut self, bps: u16) -> bool {
        if bps == 0 {
            return false;
        }
        if bps >= 10_000 {
            return true;
        }
        (self.next_u64() % 10_000) < u64::from(bps)
    }

    /// Returns `true` with exact integer probability `bps / 10_000`.
    ///
    /// Alias of [`Self::next_bool_bps`].
    pub fn chance_bps(&mut self, bps: u16) -> bool {
        self.next_bool_bps(bps)
    }

    /// Derives a deterministic child stream mixed with `domain_tag`.
    #[must_use]
    pub fn fork(&self, domain_tag: u64) -> Self {
        let mut mixer = Self::new(self.state ^ domain_tag);
        let derived = mixer.next_u64();
        Self::new(derived)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_determinism_and_methods() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        let mut c = SplitMix64::new(43);

        assert_eq!(a.state(), 42);
        for _ in 0..64 {
            let va = a.next_u64();
            let vb = b.next_u64();
            let vc = c.next_u64();
            assert_eq!(va, vb);
            assert_ne!(va, vc);
        }

        let mut ranged = SplitMix64::new(9_001);
        for _ in 0..128 {
            let v64 = ranged.next_range(-100, 100);
            assert!((-100..=100).contains(&v64));
            let v128 = ranged.range_i128(5, 25);
            assert!((5..=25).contains(&v128));
            let u = ranged.next_u64_below(7);
            assert!(u < 7);
            let idx = ranged.next_usize(4);
            assert!(idx < 4);
        }

        assert_eq!(ranged.next_range(7, 7), 7);
        assert_eq!(ranged.next_range(10, 2), 10);
        assert_eq!(ranged.next_i64_inclusive(3, 3), 3);
        assert_eq!(ranged.next_u64_below(0), 0);
        assert_eq!(ranged.next_u64_below(1), 0);
        let _full = ranged.next_range(i64::MIN, i64::MAX);

        assert!(!ranged.next_bool_bps(0));
        assert!(ranged.next_bool_bps(10_000));
        assert!(!ranged.chance_bps(0));
        assert!(ranged.chance_bps(10_000));

        let items = [10u32, 20, 30];
        assert!(items.contains(ranged.choose(&items)));

        let f1 = a.fork(FAULT_SCHEDULE_SALT);
        let f2 = b.fork(FAULT_SCHEDULE_SALT);
        assert_eq!(f1, f2);
        assert_ne!(f1.state(), a.state());
    }
}
