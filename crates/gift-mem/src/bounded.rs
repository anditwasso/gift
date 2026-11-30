//! Zero-heap-allocation, fixed-capacity deterministic collections for Zone A (`GAP-P0-2` fix).
//!
//! Provides:
//! - [`CapacityError`]: returned whenever an insertion exceeds fixed capacity `N`.
//! - [`BoundedVec<T, const N: usize>`]: stack-backed vector using `[Option<T>; N]`.
//! - [`BoundedMap<K, V, const N: usize>`]: sorted-key fixed-capacity map with deterministic
//!   canonical iteration order and `O(log N)` lookup (zero `HashMap` nondeterminism).
//! - [`BoundedSet<T, const N: usize>`]: sorted-key fixed-capacity set backed by [`BoundedMap`].
//!
//! All types are implemented in 100% safe Rust (`#![forbid(unsafe_code)]`), never allocate on the
//! heap, and never panic on capacity overflow.

use core::array;
use core::borrow::Borrow;
use core::cmp::Ordering;
use core::fmt;

/// Error returned when a bounded collection cannot accept an additional element because it has
/// reached its compile-time capacity `N`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapacityError {
    /// Fixed compile-time capacity `N`.
    pub capacity: usize,
    /// Current number of elements stored in the collection.
    pub len: usize,
}

impl CapacityError {
    /// Creates a new [`CapacityError`] for a collection of capacity `capacity` and length `len`.
    #[must_use]
    pub const fn new(capacity: usize, len: usize) -> Self {
        Self { capacity, len }
    }
}

impl fmt::Display for CapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "bounded collection capacity exceeded (len={}, capacity={})",
            self.len, self.capacity
        )
    }
}

impl core::error::Error for CapacityError {}

/// Zero-heap-allocation fixed-capacity vector storing up to `N` elements inline.
///
/// Invariant: `slots[0..len]` are `Some(_)` and `slots[len..N]` are `None`.
pub struct BoundedVec<T, const N: usize> {
    slots: [Option<T>; N],
    len: usize,
}

impl<T, const N: usize> BoundedVec<T, N> {
    /// Creates an empty `BoundedVec` with zero heap allocations.
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: array::from_fn(|_| None),
            len: 0,
        }
    }

    /// Returns the compile-time fixed capacity `N`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the current number of stored elements.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` iff no elements are stored.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns `true` iff `len() == N`.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len == N
    }

    /// Returns the number of remaining free slots (`N - len()`).
    #[must_use]
    pub const fn remaining(&self) -> usize {
        N - self.len
    }

    /// Appends `value` to the back of the vector, returning `Err(CapacityError)` if full.
    pub fn push(&mut self, value: T) -> Result<(), CapacityError> {
        if self.len >= N {
            return Err(CapacityError::new(N, self.len));
        }
        self.slots[self.len] = Some(value);
        self.len += 1;
        Ok(())
    }

    /// Removes and returns the last element, or `None` if empty.
    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        self.slots[self.len].take()
    }

    /// Inserts `value` at `index`, shifting elements right.
    ///
    /// If `index > self.len`, appends at `self.len` (never panics).
    /// Returns `Err(CapacityError)` if the vector is already full.
    pub fn insert(&mut self, index: usize, value: T) -> Result<(), CapacityError> {
        if self.len >= N {
            return Err(CapacityError::new(N, self.len));
        }
        let pos = index.min(self.len);
        for i in (pos..self.len).rev() {
            self.slots[i + 1] = self.slots[i].take();
        }
        self.slots[pos] = Some(value);
        self.len += 1;
        Ok(())
    }

    /// Removes and returns the element at `index`, shifting subsequent elements left.
    /// Returns `None` if `index >= self.len` (never panics).
    pub fn remove(&mut self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        let removed = self.slots[index].take();
        for i in (index + 1)..self.len {
            self.slots[i - 1] = self.slots[i].take();
        }
        self.len -= 1;
        removed
    }

    /// Removes and returns the element at `index` by swapping in the last element in `O(1)`.
    /// Returns `None` if `index >= self.len` (never panics).
    pub fn swap_remove(&mut self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        let last_idx = self.len - 1;
        self.len = last_idx;
        if index == last_idx {
            self.slots[last_idx].take()
        } else {
            let last = self.slots[last_idx].take();
            core::mem::replace(&mut self.slots[index], last)
        }
    }

    /// Returns a shared reference to the element at `index`, or `None` if out of bounds.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&T> {
        if index < self.len {
            self.slots[index].as_ref()
        } else {
            None
        }
    }

    /// Returns a mutable reference to the element at `index`, or `None` if out of bounds.
    #[must_use]
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index < self.len {
            self.slots[index].as_mut()
        } else {
            None
        }
    }

    /// Returns a reference to the first element, or `None` if empty.
    #[must_use]
    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }

    /// Returns a reference to the last element, or `None` if empty.
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        if self.len == 0 {
            None
        } else {
            self.get(self.len - 1)
        }
    }

    /// Drops all stored elements and resets length to `0`.
    pub fn clear(&mut self) {
        for slot in &mut self.slots[..self.len] {
            *slot = None;
        }
        self.len = 0;
    }

    /// Shortens the vector, keeping the first `new_len` elements and dropping the rest.
    pub fn truncate(&mut self, new_len: usize) {
        if new_len < self.len {
            for slot in &mut self.slots[new_len..self.len] {
                *slot = None;
            }
            self.len = new_len;
        }
    }

    /// Retains only elements for which `predicate` returns `true`, preserving order.
    pub fn retain<F>(&mut self, mut predicate: F)
    where
        F: FnMut(&T) -> bool,
    {
        let mut write = 0usize;
        for read in 0..self.len {
            let keep = self.slots[read].as_ref().is_some_and(&mut predicate);
            if keep {
                if write != read {
                    self.slots[write] = self.slots[read].take();
                }
                write += 1;
            } else {
                self.slots[read] = None;
            }
        }
        self.len = write;
    }

    /// Attempts to extend this vector from an iterator, returning `Err(CapacityError)` on overflow.
    pub fn try_extend<I>(&mut self, iter: I) -> Result<(), CapacityError>
    where
        I: IntoIterator<Item = T>,
    {
        for item in iter {
            self.push(item)?;
        }
        Ok(())
    }

    /// Returns a deterministic iterator over `&T` in index order `0..len()`.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.slots[..self.len].iter().filter_map(Option::as_ref)
    }

    /// Returns a deterministic iterator over `&mut T` in index order `0..len()`.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> {
        self.slots[..self.len].iter_mut().filter_map(Option::as_mut)
    }

    /// Binary searches this sorted vector with a comparator function.
    pub fn binary_search_by<F>(&self, mut f: F) -> Result<usize, usize>
    where
        F: FnMut(&T) -> Ordering,
    {
        let mut low = 0usize;
        let mut high = self.len;
        while low < high {
            let mid = low + (high - low) / 2;
            match self.slots[mid].as_ref().map(&mut f) {
                Some(Ordering::Less) => low = mid + 1,
                Some(Ordering::Greater) => high = mid,
                Some(Ordering::Equal) => return Ok(mid),
                None => high = mid,
            }
        }
        Err(low)
    }
}

impl<T: Clone, const N: usize> BoundedVec<T, N> {
    /// Constructs a `BoundedVec` by cloning elements from `slice`, failing with [`CapacityError`]
    /// if `slice.len() > N`.
    pub fn try_from_slice(slice: &[T]) -> Result<Self, CapacityError> {
        if slice.len() > N {
            return Err(CapacityError::new(N, slice.len()));
        }
        let mut out = Self::new();
        for item in slice {
            out.push(item.clone())?;
        }
        Ok(out)
    }
}

impl<T, const N: usize> Default for BoundedVec<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone, const N: usize> Clone for BoundedVec<T, N> {
    fn clone(&self) -> Self {
        Self {
            slots: array::from_fn(|i| {
                if i < self.len {
                    self.slots[i].clone()
                } else {
                    None
                }
            }),
            len: self.len,
        }
    }
}

impl<T: fmt::Debug, const N: usize> fmt::Debug for BoundedVec<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: PartialEq, const N: usize> PartialEq for BoundedVec<T, N> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}

impl<T: Eq, const N: usize> Eq for BoundedVec<T, N> {}

/// Owning iterator over a [`BoundedVec`].
pub struct BoundedVecIntoIter<T, const N: usize> {
    inner: BoundedVec<T, N>,
    front: usize,
    back: usize,
}

impl<T, const N: usize> Iterator for BoundedVecIntoIter<T, N> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        let item = self.inner.slots[self.front].take();
        self.front += 1;
        item
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.back.saturating_sub(self.front);
        (rem, Some(rem))
    }
}

impl<T, const N: usize> DoubleEndedIterator for BoundedVecIntoIter<T, N> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        self.back -= 1;
        self.inner.slots[self.back].take()
    }
}

impl<T, const N: usize> ExactSizeIterator for BoundedVecIntoIter<T, N> {}

impl<T, const N: usize> IntoIterator for BoundedVec<T, N> {
    type Item = T;
    type IntoIter = BoundedVecIntoIter<T, N>;

    fn into_iter(self) -> Self::IntoIter {
        let back = self.len;
        BoundedVecIntoIter {
            inner: self,
            front: 0,
            back,
        }
    }
}

/// Zero-heap-allocation fixed-capacity ordered map storing up to `N` key-value pairs inline.
///
/// Entries are maintained in strictly ascending key order (`K: Ord`), guaranteeing 100%
/// deterministic iteration order independent of insertion sequence and `O(log N)` lookup.
pub struct BoundedMap<K, V, const N: usize> {
    entries: BoundedVec<(K, V), N>,
}

impl<K, V, const N: usize> BoundedMap<K, V, N> {
    /// Creates an empty `BoundedMap` with zero heap allocations.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BoundedVec::new(),
        }
    }

    /// Returns the compile-time fixed capacity `N`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the current number of entries.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` iff the map contains no entries.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns `true` iff `len() == N`.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.entries.is_full()
    }

    /// Returns the number of remaining free slots (`N - len()`).
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.entries.remaining()
    }

    /// Removes all entries from the map.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Iterates over `(&K, &V)` pairs in canonical ascending key order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    /// Iterates over `(&K, &mut V)` pairs in canonical ascending key order.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&K, &mut V)> {
        self.entries.iter_mut().map(|(k, v)| (&*k, v))
    }

    /// Iterates over `&K` in canonical ascending key order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> {
        self.entries.iter().map(|(k, _)| k)
    }

    /// Iterates over `&V` in canonical ascending key order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }

    /// Iterates over `&mut V` in canonical ascending key order.
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut V> {
        self.entries.iter_mut().map(|(_, v)| v)
    }
}

impl<K: Ord, V, const N: usize> BoundedMap<K, V, N> {
    /// Inserts `(key, value)` in sorted key order.
    ///
    /// - If `key` is already present, updates its value in place (succeeding even when full) and
    ///   returns `Ok(Some(previous_value))`.
    /// - If `key` is absent and the map is full, returns `Err(CapacityError)`.
    /// - Otherwise inserts the new entry and returns `Ok(None)`.
    pub fn insert(&mut self, key: K, value: V) -> Result<Option<V>, CapacityError> {
        match self.entries.binary_search_by(|(k, _)| k.cmp(&key)) {
            Ok(idx) => {
                if let Some((_, existing)) = self.entries.get_mut(idx) {
                    let prev = core::mem::replace(existing, value);
                    Ok(Some(prev))
                } else {
                    Err(CapacityError::new(N, self.entries.len()))
                }
            }
            Err(insert_idx) => {
                self.entries.insert(insert_idx, (key, value))?;
                Ok(None)
            }
        }
    }

    /// Returns a shared reference to the value associated with `key`, if present.
    #[must_use]
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let idx = self
            .entries
            .binary_search_by(|(k, _)| k.borrow().cmp(key))
            .ok()?;
        self.entries.get(idx).map(|(_, v)| v)
    }

    /// Returns a mutable reference to the value associated with `key`, if present.
    #[must_use]
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let idx = self
            .entries
            .binary_search_by(|(k, _)| k.borrow().cmp(key))
            .ok()?;
        self.entries.get_mut(idx).map(|(_, v)| v)
    }

    /// Returns `true` iff `key` is present in the map.
    #[must_use]
    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.entries
            .binary_search_by(|(k, _)| k.borrow().cmp(key))
            .is_ok()
    }

    /// Removes `key` from the map, returning its value if it was present.
    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.remove_entry(key).map(|(_, v)| v)
    }

    /// Removes `key` from the map, returning the `(K, V)` entry if it was present.
    pub fn remove_entry<Q>(&mut self, key: &Q) -> Option<(K, V)>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let idx = self
            .entries
            .binary_search_by(|(k, _)| k.borrow().cmp(key))
            .ok()?;
        self.entries.remove(idx)
    }
}

impl<K, V, const N: usize> Default for BoundedMap<K, V, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Clone, V: Clone, const N: usize> Clone for BoundedMap<K, V, N> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
        }
    }
}

impl<K: fmt::Debug, V: fmt::Debug, const N: usize> fmt::Debug for BoundedMap<K, V, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K: PartialEq, V: PartialEq, const N: usize> PartialEq for BoundedMap<K, V, N> {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl<K: Eq, V: Eq, const N: usize> Eq for BoundedMap<K, V, N> {}

impl<K, V, const N: usize> IntoIterator for BoundedMap<K, V, N> {
    type Item = (K, V);
    type IntoIter = BoundedVecIntoIter<(K, V), N>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

/// Zero-heap-allocation fixed-capacity ordered set storing up to `N` elements inline.
///
/// Elements are maintained in strictly ascending order (`T: Ord`), guaranteeing 100%
/// deterministic iteration order and `O(log N)` membership checks.
pub struct BoundedSet<T, const N: usize> {
    inner: BoundedMap<T, (), N>,
}

impl<T, const N: usize> BoundedSet<T, N> {
    /// Creates an empty `BoundedSet` with zero heap allocations.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: BoundedMap::new(),
        }
    }

    /// Returns the compile-time fixed capacity `N`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the current number of stored elements.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns `true` iff the set is empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Returns `true` iff `len() == N`.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.inner.is_full()
    }

    /// Returns the number of remaining free slots (`N - len()`).
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.inner.remaining()
    }

    /// Removes all elements from the set.
    pub fn clear(&mut self) {
        self.inner.clear();
    }

    /// Iterates over `&T` in canonical ascending order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.inner.keys()
    }
}

impl<T: Ord, const N: usize> BoundedSet<T, N> {
    /// Inserts `value` into the set.
    ///
    /// - Returns `Ok(true)` if `value` was newly inserted.
    /// - Returns `Ok(false)` if `value` was already present (succeeds even when full).
    /// - Returns `Err(CapacityError)` if `value` is absent and the set is full.
    pub fn insert(&mut self, value: T) -> Result<bool, CapacityError> {
        Ok(self.inner.insert(value, ())?.is_none())
    }

    /// Returns `true` iff `value` is in the set.
    #[must_use]
    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.inner.contains_key(value)
    }

    /// Returns a reference to the stored element equal to `value`, if present.
    #[must_use]
    pub fn get<Q>(&self, value: &Q) -> Option<&T>
    where
        T: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let idx = self
            .inner
            .entries
            .binary_search_by(|(k, _)| k.borrow().cmp(value))
            .ok()?;
        self.inner.entries.get(idx).map(|(k, _)| k)
    }

    /// Removes `value` from the set, returning `true` if it was present.
    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.inner.remove(value).is_some()
    }

    /// Removes and returns the stored element equal to `value`, if present.
    pub fn take<Q>(&mut self, value: &Q) -> Option<T>
    where
        T: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.inner.remove_entry(value).map(|(k, _)| k)
    }
}

impl<T, const N: usize> Default for BoundedSet<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone, const N: usize> Clone for BoundedSet<T, N> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T: fmt::Debug, const N: usize> fmt::Debug for BoundedSet<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<T: PartialEq, const N: usize> PartialEq for BoundedSet<T, N> {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl<T: Eq, const N: usize> Eq for BoundedSet<T, N> {}

/// Owning iterator over a [`BoundedSet`].
pub struct BoundedSetIntoIter<T, const N: usize> {
    inner: BoundedVecIntoIter<(T, ()), N>,
}

impl<T, const N: usize> Iterator for BoundedSetIntoIter<T, N> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(k, ())| k)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<T, const N: usize> DoubleEndedIterator for BoundedSetIntoIter<T, N> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|(k, ())| k)
    }
}

impl<T, const N: usize> ExactSizeIterator for BoundedSetIntoIter<T, N> {}

impl<T, const N: usize> IntoIterator for BoundedSet<T, N> {
    type Item = T;
    type IntoIter = BoundedSetIntoIter<T, N>;

    fn into_iter(self) -> Self::IntoIter {
        BoundedSetIntoIter {
            inner: self.inner.into_iter(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    #[test]
    fn bounded_vec_capacity_insert_remove_and_order() {
        let mut v: BoundedVec<u32, 3> = BoundedVec::new();
        assert!(v.is_empty());
        assert_eq!(v.capacity(), 3);
        assert_eq!(v.remaining(), 3);

        assert_eq!(v.push(10), Ok(()));
        assert_eq!(v.push(30), Ok(()));
        assert_eq!(v.insert(1, 20), Ok(()));
        assert!(v.is_full());

        // Full capacity returns Err(CapacityError) without panicking.
        assert_eq!(v.push(40), Err(CapacityError::new(3, 3)));
        assert_eq!(v.insert(0, 5), Err(CapacityError::new(3, 3)));

        // Deterministic index-order iteration.
        let collected: [u32; 3] = [
            *v.get(0).expect("idx 0"),
            *v.get(1).expect("idx 1"),
            *v.get(2).expect("idx 2"),
        ];
        assert_eq!(collected, [10, 20, 30]);
        assert_eq!(v.get(3), None);

        assert_eq!(v.remove(1), Some(20));
        assert_eq!(v.len(), 2);
        assert_eq!(v.remove(99), None);
        assert_eq!(v.pop(), Some(30));
        assert_eq!(v.pop(), Some(10));
        assert_eq!(v.pop(), None);
    }

    #[test]
    fn bounded_map_deterministic_sorted_iteration_and_bounds() {
        let mut a: BoundedMap<&str, i32, 4> = BoundedMap::new();
        let mut b: BoundedMap<&str, i32, 4> = BoundedMap::new();

        // Insert in completely opposite orders.
        assert_eq!(a.insert("delta", 4), Ok(None));
        assert_eq!(a.insert("alpha", 1), Ok(None));
        assert_eq!(a.insert("gamma", 3), Ok(None));
        assert_eq!(a.insert("beta", 2), Ok(None));

        assert_eq!(b.insert("beta", 2), Ok(None));
        assert_eq!(b.insert("gamma", 3), Ok(None));
        assert_eq!(b.insert("alpha", 1), Ok(None));
        assert_eq!(b.insert("delta", 4), Ok(None));

        // Canonical sorted iteration order is identical regardless of insertion order.
        let mut a_keys = [""; 4];
        for (i, &k) in a.keys().enumerate() {
            a_keys[i] = k;
        }
        let mut b_keys = [""; 4];
        for (i, &k) in b.keys().enumerate() {
            b_keys[i] = k;
        }
        assert_eq!(a_keys, ["alpha", "beta", "delta", "gamma"]);
        assert_eq!(a_keys, b_keys);
        assert_eq!(a, b);

        // New key at full capacity fails with CapacityError.
        assert_eq!(a.insert("epsilon", 5), Err(CapacityError::new(4, 4)));

        // Updating an existing key at full capacity succeeds in place.
        assert_eq!(a.insert("beta", 20), Ok(Some(2)));
        assert_eq!(a.get("beta"), Some(&20));

        // Remove and re-insert preserves determinism.
        assert_eq!(a.remove("gamma"), Some(3));
        assert!(!a.contains_key("gamma"));
        assert_eq!(a.insert("epsilon", 5), Ok(None));
        assert_eq!(a.get("epsilon"), Some(&5));
    }

    #[test]
    fn bounded_set_deterministic_order_and_capacity() {
        let mut set: BoundedSet<u16, 3> = BoundedSet::new();
        assert_eq!(set.insert(30), Ok(true));
        assert_eq!(set.insert(10), Ok(true));
        assert_eq!(set.insert(20), Ok(true));

        // Duplicate insert at full capacity returns Ok(false), not CapacityError.
        assert_eq!(set.insert(20), Ok(false));
        // Distinct insert at full capacity returns Err(CapacityError).
        assert_eq!(set.insert(40), Err(CapacityError::new(3, 3)));

        let mut ordered = [0u16; 3];
        for (i, &x) in set.iter().enumerate() {
            ordered[i] = x;
        }
        assert_eq!(ordered, [10, 20, 30]);

        assert!(set.contains(&20));
        assert_eq!(set.take(&20), Some(20));
        assert!(!set.contains(&20));
        assert_eq!(set.insert(5), Ok(true));

        let mut after = [0u16; 3];
        for (i, &x) in set.iter().enumerate() {
            after[i] = x;
        }
        assert_eq!(after, [5, 10, 30]);
    }

    #[test]
    fn zero_capacity_never_panics_and_stack_only_drops_cleanly() {
        // N = 0 edge case.
        let mut empty_vec: BoundedVec<u8, 0> = BoundedVec::new();
        assert!(empty_vec.is_full());
        assert_eq!(empty_vec.push(1), Err(CapacityError::new(0, 0)));
        assert_eq!(empty_vec.pop(), None);

        // Verify exact inline stack layout (no heap pointer indirection) and exact Drop count.
        struct Tracked<'a>(&'a Cell<usize>);
        impl Drop for Tracked<'_> {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }

        let drops = Cell::new(0usize);
        {
            let mut v: BoundedVec<Tracked<'_>, 4> = BoundedVec::new();
            v.push(Tracked(&drops)).expect("push 1");
            v.push(Tracked(&drops)).expect("push 2");
            v.push(Tracked(&drops)).expect("push 3");
            assert_eq!(drops.get(), 0);
            let _ = v.remove(1);
            assert_eq!(drops.get(), 1);
            v.clear();
            assert_eq!(drops.get(), 3);
        }
        assert_eq!(drops.get(), 3);

        // Size is purely inline: `[Option<u64>; 4]` + `usize`.
        assert_eq!(
            core::mem::size_of::<BoundedVec<u64, 4>>(),
            core::mem::size_of::<[Option<u64>; 4]>() + core::mem::size_of::<usize>()
        );
    }
}
