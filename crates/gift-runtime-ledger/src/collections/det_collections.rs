// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! `no_std` / `core_m0` zero-allocation deterministic collections and double-buffered `step()` ABI.
//!
//! Properties:
//! - 100% `core`-compatible (no `alloc`, no `std`, no `unsafe`, no `HashMap` hash randomization)
//! - Cache-friendly Structure-of-Arrays (SoA) layout without requiring `K`/`V`/`T: Copy + Default`
//! - Deterministic insertion-order iteration and tombstone-free open addressing (amortized O(1), worst-case bounded N steps)
//! - Sparse in-place `Clone::clone_from` and `&State` / `&mut StepScratch` double-buffered ABI

#![forbid(unsafe_code)]

use core::fmt;
use core::mem;

/// Empty-slot sentinel for the index table.
const EMPTY_SLOT: u32 = u32::MAX;

/// Fixed-capacity overflow error (`core_m0` zero-panic contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapacityError {
    pub capacity: usize,
}

impl fmt::Display for CapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "bounded collection capacity exceeded (cap={})",
            self.capacity
        )
    }
}

/// Deterministic non-randomized hashing contract (replaces `std::collections::hash_map::RandomState`).
///
/// Uses a fixed 64-bit FNV-1a basis with SplitMix64 finalization for 100% cross-platform determinism.
pub trait DetKeyHash {
    fn det_hash(&self) -> u64;
}

#[inline]
const fn fnv1a_bytes(mut bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    while let Some((&b, rest)) = bytes.split_first() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        bytes = rest;
    }
    splitmix64(hash)
}

#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

macro_rules! impl_det_hash_int {
    ($($ty:ty),* $(,)?) => {
        $(
            impl DetKeyHash for $ty {
                #[inline]
                fn det_hash(&self) -> u64 {
                    fnv1a_bytes(&self.to_le_bytes())
                }
            }
        )*
    };
}

impl_det_hash_int!(
    u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);

impl DetKeyHash for &str {
    #[inline]
    fn det_hash(&self) -> u64 {
        fnv1a_bytes(self.as_bytes())
    }
}

impl<const M: usize> DetKeyHash for [u8; M] {
    #[inline]
    fn det_hash(&self) -> u64 {
        fnv1a_bytes(self)
    }
}

// ============================================================================
// 1. DetIndexMap<K, V, const N: usize> (SoA + deterministic insertion order + bounded open addressing)
// ============================================================================

/// Zero-allocation, SoA-layout, fixed-capacity index map with deterministic insertion order.
#[derive(Debug)]
pub struct DetIndexMap<K, V, const N: usize> {
    keys: [Option<K>; N],
    values: [Option<V>; N],
    hashes: [u64; N],
    index_slots: [u32; N],
    len: usize,
}

impl<K, V, const N: usize> Default for DetIndexMap<K, V, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V, const N: usize> DetIndexMap<K, V, N> {
    /// Constructs an empty map at zero cost without requiring `K`/`V: Copy + Default`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            keys: [const { None }; N],
            values: [const { None }; N],
            hashes: [0; N],
            index_slots: [EMPTY_SLOT; N],
            len: 0,
        }
    }

    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len == N
    }

    /// Sparsely clears only active slots in `0..self.len`.
    pub fn clear(&mut self) {
        for key in self.keys.iter_mut().take(self.len) {
            *key = None;
        }
        for val in self.values.iter_mut().take(self.len) {
            *val = None;
        }
        for h in self.hashes.iter_mut().take(self.len) {
            *h = 0;
        }
        self.index_slots.fill(EMPTY_SLOT);
        self.len = 0;
    }

    /// Read-only iterator in deterministic insertion order.
    #[inline]
    pub fn iter(&self) -> DetIndexMapIter<'_, K, V, N> {
        DetIndexMapIter {
            map: self,
            cursor: 0,
        }
    }

    /// Mutable value iterator in deterministic insertion order.
    #[inline]
    pub fn iter_mut(&mut self) -> DetIndexMapIterMut<'_, K, V> {
        let len = self.len;
        DetIndexMapIterMut {
            keys: self.keys.get(..len).unwrap_or(&[]).iter(),
            values: self.values.get_mut(..len).unwrap_or(&mut []).iter_mut(),
        }
    }
}

impl<K: Eq + DetKeyHash, V, const N: usize> DetIndexMap<K, V, N> {
    /// Returns `(index_slot_pos, dense_entry_idx)`.
    fn probe_existing(&self, key: &K, hash: u64) -> Option<(usize, usize)> {
        if N == 0 || self.len == 0 {
            return None;
        }
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            let entry = *self.index_slots.get(slot)?;
            if entry == EMPTY_SLOT {
                return None;
            }
            let idx = entry as usize;
            if self.hashes.get(idx).copied() == Some(hash)
                && self.keys.get(idx).and_then(Option::as_ref) == Some(key)
            {
                return Some((slot, idx));
            }
        }
        None
    }

    /// Amortized O(1) lookup with worst-case N-step bound.
    #[inline]
    #[must_use]
    pub fn get(&self, key: &K) -> Option<&V> {
        let hash = key.det_hash();
        let (_, idx) = self.probe_existing(key, hash)?;
        self.values.get(idx)?.as_ref()
    }

    /// Mutable lookup by key.
    #[inline]
    #[must_use]
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let hash = key.det_hash();
        let (_, idx) = self.probe_existing(key, hash)?;
        self.values.get_mut(idx)?.as_mut()
    }

    #[inline]
    #[must_use]
    pub fn contains_key(&self, key: &K) -> bool {
        let hash = key.det_hash();
        self.probe_existing(key, hash).is_some()
    }

    /// Panic-free insert or overwrite; returns `Err(CapacityError)` when full.
    pub fn try_insert(&mut self, key: K, value: V) -> Result<Option<V>, CapacityError> {
        if N == 0 {
            return Err(CapacityError { capacity: 0 });
        }
        let hash = key.det_hash();
        if let Some((_, idx)) = self.probe_existing(&key, hash) {
            let val_slot = self
                .values
                .get_mut(idx)
                .ok_or(CapacityError { capacity: N })?;
            return Ok(val_slot.replace(value));
        }
        if self.len >= N {
            return Err(CapacityError { capacity: N });
        }

        let new_idx = self.len;
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            if let Some(index_slot) = self.index_slots.get_mut(slot)
                && *index_slot == EMPTY_SLOT
            {
                if let (Some(k_slot), Some(v_slot), Some(h_slot)) = (
                    self.keys.get_mut(new_idx),
                    self.values.get_mut(new_idx),
                    self.hashes.get_mut(new_idx),
                ) {
                    *k_slot = Some(key);
                    *v_slot = Some(value);
                    *h_slot = hash;
                    *index_slot = new_idx as u32;
                    self.len += 1;
                    return Ok(None);
                }
                return Err(CapacityError { capacity: N });
            }
        }
        Err(CapacityError { capacity: N })
    }

    /// Insertion-order-preserving removal (O(len) shift + index rebuild, zero tombstones).
    pub fn shift_remove(&mut self, key: &K) -> Option<V> {
        let hash = key.det_hash();
        let (_, pos) = self.probe_existing(key, hash)?;
        let removed_val = self.values.get_mut(pos)?.take();
        if let Some(k_slot) = self.keys.get_mut(pos) {
            *k_slot = None;
        }

        let last = self.len.saturating_sub(1);
        for i in pos..last {
            let next_k = self.keys.get_mut(i + 1).and_then(Option::take);
            if let Some(k_slot) = self.keys.get_mut(i) {
                *k_slot = next_k;
            }
            let next_v = self.values.get_mut(i + 1).and_then(Option::take);
            if let Some(v_slot) = self.values.get_mut(i) {
                *v_slot = next_v;
            }
            if let Some(&next_h) = self.hashes.get(i + 1)
                && let Some(h_slot) = self.hashes.get_mut(i)
            {
                *h_slot = next_h;
            }
        }
        if let Some(h_slot) = self.hashes.get_mut(last) {
            *h_slot = 0;
        }
        self.len = last;
        self.rebuild_index();
        removed_val
    }

    /// O(1) deterministic swap-remove (tombstone-free backward shift; does not preserve tail order).
    pub fn swap_remove(&mut self, key: &K) -> Option<V> {
        let hash = key.det_hash();
        let (slot, pos) = self.probe_existing(key, hash)?;
        let removed_val = self.values.get_mut(pos)?.take();
        if let Some(k_slot) = self.keys.get_mut(pos) {
            *k_slot = None;
        }
        self.remove_index_slot_backward_shift(slot);

        let last = self.len.saturating_sub(1);
        self.len = last;
        if pos < last {
            let last_k = self.keys.get_mut(last).and_then(Option::take);
            if let Some(k_slot) = self.keys.get_mut(pos) {
                *k_slot = last_k;
            }
            let last_v = self.values.get_mut(last).and_then(Option::take);
            if let Some(v_slot) = self.values.get_mut(pos) {
                *v_slot = last_v;
            }
            let moved_hash = self.hashes.get(last).copied().unwrap_or(0);
            if let Some(h_slot) = self.hashes.get_mut(pos) {
                *h_slot = moved_hash;
            }
            if let Some(h_slot) = self.hashes.get_mut(last) {
                *h_slot = 0;
            }
            self.repoint_index_entry(moved_hash, last as u32, pos as u32);
        } else if let Some(h_slot) = self.hashes.get_mut(pos) {
            *h_slot = 0;
        }
        removed_val
    }

    /// Tombstone-free backward-shift deletion preserving probe chains (terminates in at most N steps).
    fn remove_index_slot_backward_shift(&mut self, mut hole: usize) {
        if let Some(hole_slot) = self.index_slots.get_mut(hole) {
            *hole_slot = EMPTY_SLOT;
        }
        if N <= 1 {
            return;
        }
        let mut curr = (hole + 1) % N;
        for _ in 0..N {
            let Some(&entry) = self.index_slots.get(curr) else {
                break;
            };
            if entry == EMPTY_SLOT {
                break;
            }
            let Some(&entry_hash) = self.hashes.get(entry as usize) else {
                break;
            };
            let ideal = (entry_hash as usize) % N;
            let dist_hole = (hole + N - ideal) % N;
            let dist_curr = (curr + N - ideal) % N;
            if dist_hole < dist_curr {
                if let Some(hole_slot) = self.index_slots.get_mut(hole) {
                    *hole_slot = entry;
                }
                if let Some(curr_slot) = self.index_slots.get_mut(curr) {
                    *curr_slot = EMPTY_SLOT;
                }
                hole = curr;
            }
            curr = (curr + 1) % N;
        }
    }

    fn repoint_index_entry(&mut self, hash: u64, old_entry: u32, new_entry: u32) {
        if N == 0 {
            return;
        }
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            let Some(index_slot) = self.index_slots.get_mut(slot) else {
                return;
            };
            if *index_slot == old_entry {
                *index_slot = new_entry;
                return;
            }
            if *index_slot == EMPTY_SLOT {
                return;
            }
        }
    }

    fn rebuild_index(&mut self) {
        self.index_slots.fill(EMPTY_SLOT);
        if N == 0 {
            return;
        }
        for (idx, &hash) in self.hashes.iter().enumerate().take(self.len) {
            let start = (hash as usize) % N;
            for step in 0..N {
                let slot = (start + step) % N;
                if let Some(index_slot) = self.index_slots.get_mut(slot)
                    && *index_slot == EMPTY_SLOT
                {
                    *index_slot = idx as u32;
                    break;
                }
            }
        }
    }
}

/// Sparse in-place `clone_from`: avoids large stack temporaries and O(N) dead-slot cloning.
impl<K: Clone, V: Clone, const N: usize> Clone for DetIndexMap<K, V, N> {
    fn clone(&self) -> Self {
        let mut out = Self::new();
        out.clone_from(self);
        out
    }

    fn clone_from(&mut self, source: &Self) {
        let old_len = self.len;
        let new_len = source.len;
        for (dst_k, src_k) in self.keys.iter_mut().zip(source.keys.iter()).take(new_len) {
            match (dst_k, src_k) {
                (Some(dst), Some(src)) => dst.clone_from(src),
                (dst, src) => *dst = src.clone(),
            }
        }
        for (dst_v, src_v) in self
            .values
            .iter_mut()
            .zip(source.values.iter())
            .take(new_len)
        {
            match (dst_v, src_v) {
                (Some(dst), Some(src)) => dst.clone_from(src),
                (dst, src) => *dst = src.clone(),
            }
        }
        for (dst_h, &src_h) in self
            .hashes
            .iter_mut()
            .zip(source.hashes.iter())
            .take(new_len)
        {
            *dst_h = src_h;
        }
        if old_len > new_len {
            if let Some(tail) = self.keys.get_mut(new_len..old_len) {
                for slot in tail {
                    *slot = None;
                }
            }
            if let Some(tail) = self.values.get_mut(new_len..old_len) {
                for slot in tail {
                    *slot = None;
                }
            }
            if let Some(tail) = self.hashes.get_mut(new_len..old_len) {
                tail.fill(0);
            }
        }
        self.index_slots = source.index_slots;
        self.len = new_len;
    }
}

impl<K: PartialEq, V: PartialEq, const N: usize> PartialEq for DetIndexMap<K, V, N> {
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        self.keys.get(..self.len) == other.keys.get(..other.len)
            && self.values.get(..self.len) == other.values.get(..other.len)
    }
}

impl<K: Eq, V: Eq, const N: usize> Eq for DetIndexMap<K, V, N> {}

pub struct DetIndexMapIter<'a, K, V, const N: usize> {
    map: &'a DetIndexMap<K, V, N>,
    cursor: usize,
}

impl<'a, K, V, const N: usize> Iterator for DetIndexMapIter<'a, K, V, N> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.map.len {
            return None;
        }
        let idx = self.cursor;
        self.cursor += 1;
        let k = self.map.keys.get(idx)?.as_ref()?;
        let v = self.map.values.get(idx)?.as_ref()?;
        Some((k, v))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.map.len.saturating_sub(self.cursor);
        (rem, Some(rem))
    }
}

impl<K, V, const N: usize> ExactSizeIterator for DetIndexMapIter<'_, K, V, N> {}

pub struct DetIndexMapIterMut<'a, K, V> {
    keys: core::slice::Iter<'a, Option<K>>,
    values: core::slice::IterMut<'a, Option<V>>,
}

impl<'a, K, V> Iterator for DetIndexMapIterMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);

    fn next(&mut self) -> Option<Self::Item> {
        let k = self.keys.next()?.as_ref()?;
        let v = self.values.next()?.as_mut()?;
        Some((k, v))
    }
}

// ============================================================================
// 2. BoundedSet<T, const N: usize> (zero-allocation SoA deterministic set)
// ============================================================================

/// Zero-allocation bounded set with deterministic insertion order and bounded-step lookup.
#[derive(Debug, PartialEq, Eq)]
pub struct BoundedSet<T, const N: usize> {
    items: [Option<T>; N],
    hashes: [u64; N],
    index_slots: [u32; N],
    len: usize,
}

impl<T, const N: usize> Default for BoundedSet<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> BoundedSet<T, N> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: [const { None }; N],
            hashes: [0; N],
            index_slots: [EMPTY_SLOT; N],
            len: 0,
        }
    }

    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        for item in self.items.iter_mut().take(self.len) {
            *item = None;
        }
        for h in self.hashes.iter_mut().take(self.len) {
            *h = 0;
        }
        self.index_slots.fill(EMPTY_SLOT);
        self.len = 0;
    }

    #[inline]
    pub fn iter(&self) -> BoundedSetIter<'_, T, N> {
        BoundedSetIter {
            set: self,
            cursor: 0,
        }
    }
}

impl<T: Eq + DetKeyHash, const N: usize> BoundedSet<T, N> {
    fn probe_existing(&self, item: &T, hash: u64) -> Option<(usize, usize)> {
        if N == 0 || self.len == 0 {
            return None;
        }
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            let entry = *self.index_slots.get(slot)?;
            if entry == EMPTY_SLOT {
                return None;
            }
            let idx = entry as usize;
            if self.hashes.get(idx).copied() == Some(hash)
                && self.items.get(idx).and_then(Option::as_ref) == Some(item)
            {
                return Some((slot, idx));
            }
        }
        None
    }

    #[inline]
    #[must_use]
    pub fn contains(&self, item: &T) -> bool {
        let hash = item.det_hash();
        self.probe_existing(item, hash).is_some()
    }

    /// Panic-free insert: returns `Ok(true)` if newly inserted, `Ok(false)` if already present.
    pub fn try_insert(&mut self, item: T) -> Result<bool, CapacityError> {
        if N == 0 {
            return Err(CapacityError { capacity: 0 });
        }
        let hash = item.det_hash();
        if self.probe_existing(&item, hash).is_some() {
            return Ok(false);
        }
        if self.len >= N {
            return Err(CapacityError { capacity: N });
        }

        let new_idx = self.len;
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            if let Some(index_slot) = self.index_slots.get_mut(slot)
                && *index_slot == EMPTY_SLOT
            {
                if let (Some(i_slot), Some(h_slot)) =
                    (self.items.get_mut(new_idx), self.hashes.get_mut(new_idx))
                {
                    *i_slot = Some(item);
                    *h_slot = hash;
                    *index_slot = new_idx as u32;
                    self.len += 1;
                    return Ok(true);
                }
                return Err(CapacityError { capacity: N });
            }
        }
        Err(CapacityError { capacity: N })
    }

    /// Insertion-order-preserving removal.
    pub fn shift_remove(&mut self, item: &T) -> bool {
        let hash = item.det_hash();
        let Some((_, pos)) = self.probe_existing(item, hash) else {
            return false;
        };
        if let Some(slot) = self.items.get_mut(pos) {
            *slot = None;
        }
        let last = self.len.saturating_sub(1);
        for i in pos..last {
            let next_item = self.items.get_mut(i + 1).and_then(Option::take);
            if let Some(slot) = self.items.get_mut(i) {
                *slot = next_item;
            }
            if let Some(&next_h) = self.hashes.get(i + 1)
                && let Some(h_slot) = self.hashes.get_mut(i)
            {
                *h_slot = next_h;
            }
        }
        if let Some(h_slot) = self.hashes.get_mut(last) {
            *h_slot = 0;
        }
        self.len = last;
        self.rebuild_index();
        true
    }

    fn rebuild_index(&mut self) {
        self.index_slots.fill(EMPTY_SLOT);
        if N == 0 {
            return;
        }
        for (idx, &hash) in self.hashes.iter().enumerate().take(self.len) {
            let start = (hash as usize) % N;
            for step in 0..N {
                let slot = (start + step) % N;
                if let Some(index_slot) = self.index_slots.get_mut(slot)
                    && *index_slot == EMPTY_SLOT
                {
                    *index_slot = idx as u32;
                    break;
                }
            }
        }
    }
}

impl<T: Clone, const N: usize> Clone for BoundedSet<T, N> {
    fn clone(&self) -> Self {
        let mut out = Self::new();
        out.clone_from(self);
        out
    }

    fn clone_from(&mut self, source: &Self) {
        let old_len = self.len;
        let new_len = source.len;
        for (dst_item, src_item) in self.items.iter_mut().zip(source.items.iter()).take(new_len) {
            match (dst_item, src_item) {
                (Some(dst), Some(src)) => dst.clone_from(src),
                (dst, src) => *dst = src.clone(),
            }
        }
        for (dst_h, &src_h) in self
            .hashes
            .iter_mut()
            .zip(source.hashes.iter())
            .take(new_len)
        {
            *dst_h = src_h;
        }
        if old_len > new_len {
            if let Some(tail) = self.items.get_mut(new_len..old_len) {
                for slot in tail {
                    *slot = None;
                }
            }
            if let Some(tail) = self.hashes.get_mut(new_len..old_len) {
                tail.fill(0);
            }
        }
        self.index_slots = source.index_slots;
        self.len = new_len;
    }
}

pub struct BoundedSetIter<'a, T, const N: usize> {
    set: &'a BoundedSet<T, N>,
    cursor: usize,
}

impl<'a, T, const N: usize> Iterator for BoundedSetIter<'a, T, N> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.set.len {
            return None;
        }
        let idx = self.cursor;
        self.cursor += 1;
        self.set.items.get(idx)?.as_ref()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.set.len.saturating_sub(self.cursor);
        (rem, Some(rem))
    }
}

impl<T, const N: usize> ExactSizeIterator for BoundedSetIter<'_, T, N> {}

// ============================================================================
// 3. Double-buffered `&State` / `&mut StepScratch` ABI primitives (`core_m0` zero-copy Reject)
// ============================================================================

/// Lightweight stack-returned state-machine decision (<= 32 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepDecision<Err> {
    Commit { outbox_len: usize },
    Park { wait_key: u64, outbox_len: usize },
    Reject { err: Err },
}

/// Write scratch buffer holding `next_state` and a fixed-capacity outbound event queue.
#[derive(Debug)]
pub struct StepScratch<S, E, const MAX_OUTBOX: usize> {
    pub next_state: S,
    outbox: [Option<E>; MAX_OUTBOX],
    outbox_len: usize,
}

impl<S, E, const MAX_OUTBOX: usize> StepScratch<S, E, MAX_OUTBOX> {
    #[must_use]
    pub const fn new(initial_next_state: S) -> Self {
        Self {
            next_state: initial_next_state,
            outbox: [const { None }; MAX_OUTBOX],
            outbox_len: 0,
        }
    }

    /// Called only after read-only pre-validation passes: performs sparse in-place `clone_from` so Reject paths copy zero state.
    #[inline]
    pub fn sync_from(&mut self, current_state: &S)
    where
        S: Clone,
    {
        self.next_state.clone_from(current_state);
        self.clear_outbox();
    }

    pub fn clear_outbox(&mut self) {
        for slot in self.outbox.iter_mut().take(self.outbox_len) {
            *slot = None;
        }
        self.outbox_len = 0;
    }

    pub fn try_emit(&mut self, event: E) -> Result<(), CapacityError> {
        let slot = self.outbox.get_mut(self.outbox_len).ok_or(CapacityError {
            capacity: MAX_OUTBOX,
        })?;
        *slot = Some(event);
        self.outbox_len += 1;
        Ok(())
    }

    #[inline]
    #[must_use]
    pub const fn outbox_len(&self) -> usize {
        self.outbox_len
    }

    #[inline]
    #[must_use]
    pub fn outbox_get(&self, idx: usize) -> Option<&E> {
        if idx >= self.outbox_len {
            return None;
        }
        self.outbox.get(idx)?.as_ref()
    }
}

/// Double-buffered runner holding `current: S` and `scratch: StepScratch`; O(1) swap on `Commit`/`Park`, zero rollback cost on `Reject`.
#[derive(Debug)]
pub struct DoubleBufferedRunner<S, E, const MAX_OUTBOX: usize> {
    current: S,
    scratch: StepScratch<S, E, MAX_OUTBOX>,
}

impl<S, E, const MAX_OUTBOX: usize> DoubleBufferedRunner<S, E, MAX_OUTBOX> {
    #[must_use]
    pub const fn new(initial_current: S, initial_scratch: S) -> Self {
        Self {
            current: initial_current,
            scratch: StepScratch::new(initial_scratch),
        }
    }

    #[inline]
    #[must_use]
    pub const fn state(&self) -> &S {
        &self.current
    }

    #[inline]
    #[must_use]
    pub const fn scratch(&self) -> &StepScratch<S, E, MAX_OUTBOX> {
        &self.scratch
    }

    /// Executes one state transition step, exposing `&S` read-only and directing writes to `&mut StepScratch`.
    pub fn execute_step<Ev, Err, F>(&mut self, event: &Ev, step_fn: F) -> StepDecision<Err>
    where
        F: FnOnce(&S, &Ev, &mut StepScratch<S, E, MAX_OUTBOX>) -> StepDecision<Err>,
    {
        let decision = step_fn(&self.current, event, &mut self.scratch);
        match decision {
            StepDecision::Commit { .. } | StepDecision::Park { .. } => {
                mem::swap(&mut self.current, &mut self.scratch.next_state);
            }
            StepDecision::Reject { .. } => {
                // `self.current` remains untouched for zero-overhead atomic rollback.
            }
        }
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_det_index_map_insertion_order_and_removals() {
        let mut map: DetIndexMap<u64, i64, 4> = DetIndexMap::new();
        assert_eq!(map.try_insert(30, 300), Ok(None));
        assert_eq!(map.try_insert(10, 100), Ok(None));
        assert_eq!(map.try_insert(20, 200), Ok(None));
        assert_eq!(map.try_insert(40, 400), Ok(None));
        assert_eq!(map.try_insert(50, 500), Err(CapacityError { capacity: 4 }));

        // Strictly preserves insertion order: 30 -> 10 -> 20 -> 40.
        let mut iter = map.iter();
        assert_eq!(iter.next(), Some((&30, &300)));
        assert_eq!(iter.next(), Some((&10, &100)));
        assert_eq!(iter.next(), Some((&20, &200)));
        assert_eq!(iter.next(), Some((&40, &400)));
        assert_eq!(iter.next(), None);

        // Overwriting an existing key preserves insertion order and does not overflow capacity.
        assert_eq!(map.try_insert(10, 101), Ok(Some(100)));
        assert_eq!(map.get(&10), Some(&101));

        // `shift_remove` preserves insertion order of remaining keys.
        assert_eq!(map.shift_remove(&10), Some(101));
        let keys_after_shift: [u64; 3] = {
            let mut arr = [0u64; 3];
            for (i, (k, _)) in map.iter().enumerate() {
                arr[i] = *k;
            }
            arr
        };
        assert_eq!(keys_after_shift, [30, 20, 40]);

        // `swap_remove` preserves tombstone-free probe correctness.
        assert_eq!(map.swap_remove(&30), Some(300));
        assert_eq!(map.get(&30), None);
        assert_eq!(map.get(&20), Some(&200));
        assert_eq!(map.get(&40), Some(&400));
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn test_bounded_set_deterministic_and_sparse_clone_from() {
        let mut src: BoundedSet<u32, 8> = BoundedSet::new();
        assert_eq!(src.try_insert(9), Ok(true));
        assert_eq!(src.try_insert(3), Ok(true));
        assert_eq!(src.try_insert(9), Ok(false));
        assert_eq!(src.try_insert(7), Ok(true));

        let mut dst: BoundedSet<u32, 8> = BoundedSet::new();
        for x in 100..106 {
            assert_eq!(dst.try_insert(x), Ok(true));
        }
        assert_eq!(dst.len(), 6);

        // Sparse `clone_from`: copies only 3 active slots and clears stale slots 3..6.
        dst.clone_from(&src);
        assert_eq!(dst.len(), 3);
        assert!(dst.contains(&9));
        assert!(dst.contains(&3));
        assert!(dst.contains(&7));
        assert!(!dst.contains(&100));

        let mut it = dst.iter();
        assert_eq!(it.next(), Some(&9));
        assert_eq!(it.next(), Some(&3));
        assert_eq!(it.next(), Some(&7));
        assert_eq!(it.next(), None);
    }

    #[test]
    fn test_double_buffered_step_abi_zero_copy_on_reject() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct LedgerState {
            balances: DetIndexMap<u64, u64, 8>,
            seen_nonces: BoundedSet<u64, 8>,
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum LedgerErr {
            DuplicateNonce,
            InsufficientFunds,
            CapacityFull,
        }

        struct Transfer {
            from: u64,
            to: u64,
            amount: u64,
            nonce: u64,
        }

        fn make_init() -> LedgerState {
            let mut balances = DetIndexMap::new();
            let _ = balances.try_insert(1, 500);
            let _ = balances.try_insert(2, 100);
            LedgerState {
                balances,
                seen_nonces: BoundedSet::new(),
            }
        }

        let mut runner: DoubleBufferedRunner<LedgerState, u64, 4> =
            DoubleBufferedRunner::new(make_init(), make_init());

        let step_fn = |state: &LedgerState,
                       ev: &Transfer,
                       scratch: &mut StepScratch<LedgerState, u64, 4>|
         -> StepDecision<LedgerErr> {
            // Stages 1-5: read-only validation (0 bytes copied on Reject path).
            if state.seen_nonces.contains(&ev.nonce) {
                return StepDecision::Reject {
                    err: LedgerErr::DuplicateNonce,
                };
            }
            let from_bal = state.balances.get(&ev.from).copied().unwrap_or(0);
            if from_bal < ev.amount {
                return StepDecision::Reject {
                    err: LedgerErr::InsufficientFunds,
                };
            }

            // Stage 6: mutate `scratch.next_state` directly after sparse sync.
            scratch.sync_from(state);
            let to_bal = scratch
                .next_state
                .balances
                .get(&ev.to)
                .copied()
                .unwrap_or(0);
            if scratch
                .next_state
                .balances
                .try_insert(ev.from, from_bal - ev.amount)
                .is_err()
                || scratch
                    .next_state
                    .balances
                    .try_insert(ev.to, to_bal + ev.amount)
                    .is_err()
                || scratch.next_state.seen_nonces.try_insert(ev.nonce).is_err()
                || scratch.try_emit(ev.nonce).is_err()
            {
                return StepDecision::Reject {
                    err: LedgerErr::CapacityFull,
                };
            }

            StepDecision::Commit {
                outbox_len: scratch.outbox_len(),
            }
        };

        // 1. Insufficient balance -> Reject (zero copy, state unchanged).
        let d1 = runner.execute_step(
            &Transfer {
                from: 1,
                to: 2,
                amount: 999,
                nonce: 1,
            },
            step_fn,
        );
        assert_eq!(
            d1,
            StepDecision::Reject {
                err: LedgerErr::InsufficientFunds
            }
        );
        assert_eq!(runner.state().balances.get(&1), Some(&500));

        // 2. Valid transfer -> Commit + O(1) double-buffer swap.
        let d2 = runner.execute_step(
            &Transfer {
                from: 1,
                to: 2,
                amount: 200,
                nonce: 42,
            },
            step_fn,
        );
        assert_eq!(d2, StepDecision::Commit { outbox_len: 1 });
        assert_eq!(runner.state().balances.get(&1), Some(&300));
        assert_eq!(runner.state().balances.get(&2), Some(&300));
        assert_eq!(runner.scratch().outbox_get(0), Some(&42));

        // 3. Duplicate nonce -> Reject.
        let d3 = runner.execute_step(
            &Transfer {
                from: 1,
                to: 2,
                amount: 50,
                nonce: 42,
            },
            step_fn,
        );
        assert_eq!(
            d3,
            StepDecision::Reject {
                err: LedgerErr::DuplicateNonce
            }
        );
        assert_eq!(runner.state().balances.get(&1), Some(&300));
    }
}
