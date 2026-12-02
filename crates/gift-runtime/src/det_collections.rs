// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Deterministic collections (`DetMap`, `DetSet`) and seeded PRNG (`DetRng`),
//! eliminating `HashMap`/`RandomState` nondeterminism (`GAP-P0-2`).

use std::collections::{BTreeMap, BTreeSet};

/// Deterministic ordered map with zero `HashMap`/`RandomState` entropy.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DetMap<K: Ord, V> {
    inner: BTreeMap<K, V>,
}

impl<K: Ord, V> DetMap<K, V> {
    /// Creates an empty deterministic ordered map.
    pub fn new() -> Self {
        Self {
            inner: BTreeMap::new(),
        }
    }

    /// Inserts a key-value pair and returns the previous value if `k` was present.
    pub fn insert(&mut self, k: K, v: V) -> Option<V> {
        self.inner.insert(k, v)
    }

    /// Returns a shared reference to the value corresponding to `k`, if present.
    pub fn get(&self, k: &K) -> Option<&V> {
        self.inner.get(k)
    }

    /// Removes `k` from the map and returns its previous value, if present.
    pub fn remove(&mut self, k: &K) -> Option<V> {
        self.inner.remove(k)
    }

    /// Returns the number of entries in the map.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns `true` iff the map contains no entries.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Returns an iterator over entries in deterministic ascending key order.
    pub fn iter(&self) -> std::collections::btree_map::Iter<'_, K, V> {
        self.inner.iter()
    }
}

/// Deterministic ordered set with zero hash-seed nondeterminism.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DetSet<T: Ord> {
    inner: BTreeSet<T>,
}

impl<T: Ord> DetSet<T> {
    /// Creates an empty deterministic ordered set.
    pub fn new() -> Self {
        Self {
            inner: BTreeSet::new(),
        }
    }

    /// Inserts `v` into the set and returns `true` if it was not already present.
    pub fn insert(&mut self, v: T) -> bool {
        self.inner.insert(v)
    }

    /// Returns `true` iff `v` is present in the set.
    pub fn contains(&self, v: &T) -> bool {
        self.inner.contains(v)
    }

    /// Removes `v` from the set and returns `true` if it was present.
    pub fn remove(&mut self, v: &T) -> bool {
        self.inner.remove(v)
    }

    /// Returns the number of elements in the set.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns `true` iff the set contains no elements.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Returns an iterator over elements in deterministic ascending order.
    pub fn iter(&self) -> std::collections::btree_set::Iter<'_, T> {
        self.inner.iter()
    }
}

/// Explicitly seeded deterministic PRNG (`SplitMix64` -> `Xoshiro256StarStar`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetRng {
    s: [u64; 4],
}

impl DetRng {
    /// Initializes a deterministic `Xoshiro256StarStar` stream from an explicit 64-bit seed.
    pub fn from_seed(mut seed: u64) -> Self {
        Self {
            s: std::array::from_fn(|_| splitmix64(&mut seed)),
        }
    }

    /// Advances the generator state and returns the next deterministic `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// Returns a deterministic integer in `[0, upper_exclusive)`, or `0` if `upper_exclusive <= 1`.
    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            0
        } else {
            self.next_u64() % upper_exclusive
        }
    }

    /// Derives an independent deterministic child stream for `domain_tag`.
    pub fn fork(&self, domain_tag: u64) -> Self {
        Self::from_seed(
            self.s[0] ^ self.s[2].rotate_left(13) ^ domain_tag.wrapping_mul(0x9E37_79B9_7F4A_7C15),
        )
    }
}

#[inline]
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
