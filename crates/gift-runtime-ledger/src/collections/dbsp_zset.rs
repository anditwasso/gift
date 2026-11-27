// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
//! DBSP ℤ-Set Incremental View Maintenance Engine.
//!
//! 1:1 aligned with Lean 4 formal specification `Gift25_DbspIncrementalViewZSet.lean`
//! (Budiu, Chajed, McSherry, Ryzhyk, Tannen, VLDB 2023).
//!
//! Canonical representation invariant:
//! - Strictly backed by `BTreeMap<K, i128>` (deterministic ordering, zero floats, no hash maps).
//! - Zero-weight entries are always pruned, so structural equality (`==`) on `ZSet<K>`
//!   coincides with extensional equality (`∀ k, a.weight(&k) == b.weight(&k)`).

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde::{Deserialize, Serialize};

/// A finite-support ℤ-set mapping keys `K` to non-zero integer multiplicities (`i128`).
///
/// Corresponds to `Gift25.Dbsp.ZSet K := K → Int` with finite support.
/// Every mutating or constructing operation prunes zero weights so canonical equality holds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ZSet<K: Ord> {
    weights: BTreeMap<K, i128>,
}

impl<K: Ord> Default for ZSet<K> {
    fn default() -> Self {
        Self {
            weights: BTreeMap::new(),
        }
    }
}

impl<K: Ord + Clone> ZSet<K> {
    /// Returns the empty ℤ-set (additive identity `zZero`).
    pub fn zero() -> Self {
        Self {
            weights: BTreeMap::new(),
        }
    }

    /// Constructs a ℤ-set with a single `(key, weight)` entry (pruned if `weight == 0`).
    pub fn singleton(key: K, weight: i128) -> Self {
        let mut out = Self::zero();
        out.insert_weight(key, weight);
        out
    }

    /// Constructs a canonical ℤ-set by accumulating an iterator of `(key, weight)` pairs.
    pub fn from_entries<I>(entries: I) -> Self
    where
        I: IntoIterator<Item = (K, i128)>,
    {
        let mut out = Self::zero();
        for (key, weight) in entries {
            out.insert_weight(key, weight);
        }
        out
    }

    /// Fallible checked constructor accumulating `(key, weight)` pairs without overflow.
    pub fn try_from_entries<I>(entries: I) -> Result<Self, &'static str>
    where
        I: IntoIterator<Item = (K, i128)>,
    {
        let mut out = Self::zero();
        for (key, weight) in entries {
            out.try_insert_weight(key, weight)?;
        }
        Ok(out)
    }

    /// Returns `true` iff this ℤ-set has no non-zero weights (equals `ZSet::zero()`).
    pub fn is_zero(&self) -> bool {
        self.weights.is_empty()
    }

    /// Returns the number of keys with non-zero multiplicity.
    pub fn support_len(&self) -> usize {
        self.weights.len()
    }

    /// Returns the integer multiplicity of `key` (`0` if absent).
    pub fn weight(&self, key: &K) -> i128 {
        self.weights.get(key).copied().unwrap_or(0)
    }

    /// Exposes the canonical `BTreeMap<K, i128>` of non-zero entries.
    pub fn entries(&self) -> &BTreeMap<K, i128> {
        &self.weights
    }

    /// Checked addition of `delta` to the multiplicity of `key`, pruning `key` if the resulting weight is `0`.
    pub fn try_insert_weight(&mut self, key: K, delta: i128) -> Result<(), &'static str> {
        if delta == 0 {
            return Ok(());
        }
        match self.weights.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(delta);
            }
            Entry::Occupied(mut slot) => {
                let next = slot
                    .get()
                    .checked_add(delta)
                    .ok_or("ZSet weight overflow in insert_weight")?;
                if next == 0 {
                    slot.remove();
                } else {
                    *slot.get_mut() = next;
                }
            }
        }
        Ok(())
    }

    /// Adds `delta` to the multiplicity of `key` using saturating arithmetic, pruning `key` if the resulting weight is `0`.
    pub fn insert_weight(&mut self, key: K, delta: i128) {
        if delta == 0 {
            return;
        }
        match self.weights.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(delta);
            }
            Entry::Occupied(mut slot) => {
                let next = slot.get().saturating_add(delta);
                if next == 0 {
                    slot.remove();
                } else {
                    *slot.get_mut() = next;
                }
            }
        }
    }

    /// Checked pointwise addition of ℤ-sets (`zAdd`), pruning cancelled zero weights.
    pub fn try_add(&self, other: &Self) -> Result<Self, &'static str> {
        let mut out = self.clone();
        for (k, &w) in &other.weights {
            out.try_insert_weight(k.clone(), w)?;
        }
        Ok(out)
    }

    /// Pointwise addition of ℤ-sets (`zAdd`) using saturating arithmetic, pruning cancelled zero weights.
    pub fn add(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for (k, &w) in &other.weights {
            out.insert_weight(k.clone(), w);
        }
        out
    }

    /// Checked pointwise additive inverse (`zNeg`).
    pub fn try_neg(&self) -> Result<Self, &'static str> {
        let mut weights = BTreeMap::new();
        for (k, &w) in &self.weights {
            let negated = w.checked_neg().ok_or("ZSet weight overflow in neg")?;
            if negated != 0 {
                weights.insert(k.clone(), negated);
            }
        }
        Ok(Self { weights })
    }

    /// Pointwise additive inverse (`zNeg`) using saturating negation.
    pub fn neg(&self) -> Self {
        let mut weights = BTreeMap::new();
        for (k, &w) in &self.weights {
            let negated = w.saturating_neg();
            if negated != 0 {
                weights.insert(k.clone(), negated);
            }
        }
        Self { weights }
    }

    /// Checked pointwise subtraction of ℤ-sets (`zSub`), pruning cancelled zero weights.
    pub fn try_sub(&self, other: &Self) -> Result<Self, &'static str> {
        let mut out = self.clone();
        for (k, &w) in &other.weights {
            let neg_w = w.checked_neg().ok_or("ZSet weight overflow in sub")?;
            out.try_insert_weight(k.clone(), neg_w)?;
        }
        Ok(out)
    }

    /// Pointwise subtraction of ℤ-sets (`zSub`) using saturating arithmetic, pruning cancelled zero weights.
    pub fn sub(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for (k, &w) in &other.weights {
            let neg_w = w.saturating_neg();
            out.insert_weight(k.clone(), neg_w);
        }
        out
    }

    /// Checked scalar multiplication by an integer weight (`zScale`).
    pub fn try_scale(&self, factor: i128) -> Result<Self, &'static str> {
        if factor == 0 {
            return Ok(Self::zero());
        }
        let mut weights = BTreeMap::new();
        for (k, &w) in &self.weights {
            let scaled = w
                .checked_mul(factor)
                .ok_or("ZSet weight overflow in scale")?;
            if scaled != 0 {
                weights.insert(k.clone(), scaled);
            }
        }
        Ok(Self { weights })
    }

    /// Scalar multiplication by an integer weight (`zScale`) using saturating arithmetic.
    pub fn scale(&self, factor: i128) -> Self {
        if factor == 0 {
            return Self::zero();
        }
        let mut weights = BTreeMap::new();
        for (k, &w) in &self.weights {
            let scaled = w.saturating_mul(factor);
            if scaled != 0 {
                weights.insert(k.clone(), scaled);
            }
        }
        Self { weights }
    }

    /// Linear relational selection (`zFilter` / σ_p): retains keys satisfying `predicate`.
    pub fn filter<P>(&self, predicate: P) -> Self
    where
        P: Fn(&K) -> bool,
    {
        let mut weights = BTreeMap::new();
        for (k, &w) in &self.weights {
            if w != 0 && predicate(k) {
                weights.insert(k.clone(), w);
            }
        }
        Self { weights }
    }

    /// Checked linear relational projection / map (`zMap` / π_f).
    pub fn try_map<V, F>(&self, f: F) -> Result<ZSet<V>, &'static str>
    where
        V: Ord + Clone,
        F: Fn(&K) -> V,
    {
        let mut out = ZSet::zero();
        for (k, &w) in &self.weights {
            out.try_insert_weight(f(k), w)?;
        }
        Ok(out)
    }

    /// Linear relational projection / map (`zMap` / π_f): sums multiplicities of keys
    /// mapping to the same output value, pruning any cancelled zero weights.
    pub fn map<V, F>(&self, f: F) -> ZSet<V>
    where
        V: Ord + Clone,
        F: Fn(&K) -> V,
    {
        let mut out = ZSet::zero();
        for (k, &w) in &self.weights {
            out.insert_weight(f(k), w);
        }
        out
    }
}

/// Unit delay stream operator `z⁻¹` initialized with `ZSet::zero()` at `t = 0` (`delay zZero`).
pub fn delay_stream<K: Ord + Clone>(stream: &[ZSet<K>]) -> Vec<ZSet<K>> {
    let mut out = Vec::with_capacity(stream.len());
    for t in 0..stream.len() {
        if t == 0 {
            out.push(ZSet::zero());
        } else {
            out.push(stream[t - 1].clone());
        }
    }
    out
}

/// Stream differentiation operator `D(s)[t] = s[t] - z⁻¹(s)[t]` (`diff`).
pub fn diff_stream<K: Ord + Clone>(stream: &[ZSet<K>]) -> Vec<ZSet<K>> {
    let mut out = Vec::with_capacity(stream.len());
    let mut prev = ZSet::zero();
    for current in stream {
        out.push(current.sub(&prev));
        prev = current.clone();
    }
    out
}

/// Stream integration operator `I(s)[0] = s[0]`, `I(s)[t+1] = I(s)[t] + s[t+1]` (`integ`).
pub fn integ_stream<K: Ord + Clone>(stream: &[ZSet<K>]) -> Vec<ZSet<K>> {
    let mut out = Vec::with_capacity(stream.len());
    let mut acc = ZSet::zero();
    for delta in stream {
        acc = acc.add(delta);
        out.push(acc.clone());
    }
    out
}

/// Lifts a point-in-time ℤ-set operator `Q` pointwise over a discrete-time stream (`↑Q`).
pub fn lift_stream<K, V, F>(stream: &[ZSet<K>], op: F) -> Vec<ZSet<V>>
where
    K: Ord + Clone,
    V: Ord + Clone,
    F: Fn(&ZSet<K>) -> ZSet<V>,
{
    stream.iter().map(op).collect()
}

/// Lifted linear selection `↑(zFilter p)` over a stream of ℤ-sets.
pub fn filter_stream<K, P>(stream: &[ZSet<K>], predicate: P) -> Vec<ZSet<K>>
where
    K: Ord + Clone,
    P: Fn(&K) -> bool,
{
    stream.iter().map(|z| z.filter(&predicate)).collect()
}

/// Lifted linear projection `↑(zMap f)` over a stream of ℤ-sets.
pub fn map_stream<K, V, F>(stream: &[ZSet<K>], f: F) -> Vec<ZSet<V>>
where
    K: Ord + Clone,
    V: Ord + Clone,
    F: Fn(&K) -> V,
{
    stream.iter().map(|z| z.map(&f)).collect()
}

/// Lifted scalar multiplication `↑(zScale c)` over a stream of ℤ-sets.
pub fn scale_stream<K: Ord + Clone>(stream: &[ZSet<K>], factor: i128) -> Vec<ZSet<K>> {
    stream.iter().map(|z| z.scale(factor)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_zset_ops_return_err_on_overflow_without_panicking() {
        let mut z = ZSet::singleton("k", i128::MAX);
        assert!(z.try_insert_weight("k", 1).is_err());

        let min_z = ZSet::singleton("k", i128::MIN);
        assert!(min_z.try_neg().is_err());
        assert!(ZSet::zero().try_sub(&min_z).is_err());
        assert!(z.try_scale(2).is_err());

        // Saturating compatibility methods remain panic-free.
        z.insert_weight("k", 1);
        assert_eq!(z.weight(&"k"), i128::MAX);
        assert_eq!(min_z.neg().weight(&"k"), i128::MAX);
        assert_eq!(z.scale(2).weight(&"k"), i128::MAX);
    }
}
