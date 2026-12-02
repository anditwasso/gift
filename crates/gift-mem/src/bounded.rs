// SPDX-License-Identifier: MPL-2.0
//! Zero-heap-allocation, fixed-capacity deterministic collections for Zone A (`GAP-P0-2` fix).
//!
//! Provides [`CapacityError`], [`BoundedVec`], [`BoundedMap`], and [`BoundedSet`] in 100% safe
//! Rust (`#![forbid(unsafe_code)]`) with zero heap allocation and no panics on capacity overflow.

use core::array;
use core::borrow::Borrow;
use core::cmp::Ordering;
use core::fmt;

/// Error returned when a bounded collection reaches its compile-time capacity `N`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapacityError {
    pub capacity: usize,
    pub len: usize,
}

impl CapacityError {
    /// Creates a [`CapacityError`] recording the fixed `capacity` and current `len`.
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
pub struct BoundedVec<T, const N: usize> {
    slots: [Option<T>; N],
    len: usize,
}

impl<T, const N: usize> BoundedVec<T, N> {
    /// Creates an empty [`BoundedVec`] with inline capacity `N`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: array::from_fn(|_| None),
            len: 0,
        }
    }

    /// Returns the compile-time capacity `N` of the vector.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the number of elements currently stored in the vector.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the vector contains no elements.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns `true` if the vector has reached its capacity `N`.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len == N
    }

    /// Returns the number of additional elements that can be pushed without failing.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        N - self.len
    }

    const fn ensure_room(&self) -> Result<(), CapacityError> {
        if self.len >= N {
            Err(CapacityError::new(N, self.len))
        } else {
            Ok(())
        }
    }

    /// Appends `value` to the end of the vector.
    ///
    /// # Errors
    /// Returns [`CapacityError`] if the vector is already at capacity `N`.
    pub fn push(&mut self, value: T) -> Result<(), CapacityError> {
        self.ensure_room()?;
        self.slots[self.len] = Some(value);
        self.len += 1;
        Ok(())
    }

    /// Removes and returns the last element, or `None` if the vector is empty.
    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        self.slots[self.len].take()
    }

    /// Inserts `value` at `index` (clamped to `len`), shifting trailing elements right.
    ///
    /// # Errors
    /// Returns [`CapacityError`] if the vector is already at capacity `N`.
    pub fn insert(&mut self, index: usize, value: T) -> Result<(), CapacityError> {
        self.ensure_room()?;
        let pos = index.min(self.len);
        for i in (pos..self.len).rev() {
            self.slots[i + 1] = self.slots[i].take();
        }
        self.slots[pos] = Some(value);
        self.len += 1;
        Ok(())
    }

    /// Removes and returns the element at `index`, shifting trailing elements left, or `None`.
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

    /// Removes and returns the element at `index` in O(1) time by swapping with the last item.
    pub fn swap_remove(&mut self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        self.len -= 1;
        if index == self.len {
            self.slots[self.len].take()
        } else {
            let last = self.slots[self.len].take();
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

    /// Returns a shared reference to the first element, or `None` if empty.
    #[must_use]
    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }

    /// Returns a shared reference to the last element, or `None` if empty.
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.len.checked_sub(1).and_then(|i| self.get(i))
    }

    /// Drops all elements from the vector, resetting its length to zero.
    pub fn clear(&mut self) {
        self.truncate(0);
    }

    /// Shortens the vector to `new_len` elements, dropping any excess elements.
    pub fn truncate(&mut self, new_len: usize) {
        if new_len < self.len {
            for slot in &mut self.slots[new_len..self.len] {
                *slot = None;
            }
            self.len = new_len;
        }
    }

    /// Retains only the elements for which `predicate` returns `true`.
    pub fn retain<F: FnMut(&T) -> bool>(&mut self, mut predicate: F) {
        let mut write = 0;
        for read in 0..self.len {
            if self.slots[read].as_ref().is_some_and(&mut predicate) {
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

    /// Appends all items from `iter` into the vector in order.
    ///
    /// # Errors
    /// Returns [`CapacityError`] if `iter` yields more elements than remaining capacity.
    pub fn try_extend<I: IntoIterator<Item = T>>(&mut self, iter: I) -> Result<(), CapacityError> {
        for item in iter {
            self.push(item)?;
        }
        Ok(())
    }

    /// Returns a double-ended iterator over shared references to the stored elements.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.slots[..self.len].iter().filter_map(Option::as_ref)
    }

    /// Returns a double-ended iterator over mutable references to the stored elements.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> {
        self.slots[..self.len].iter_mut().filter_map(Option::as_mut)
    }

    /// Binary-searches the vector using comparator `f`, returning the matching or insertion index.
    ///
    /// # Errors
    /// Returns `Err(index)` with the sorted insertion index if no element matches `Ordering::Equal`.
    pub fn binary_search_by<F: FnMut(&T) -> Ordering>(&self, mut f: F) -> Result<usize, usize> {
        let (mut low, mut high) = (0, self.len);
        while low < high {
            let mid = low + (high - low) / 2;
            match self.slots[mid].as_ref().map(&mut f) {
                Some(Ordering::Less) => low = mid + 1,
                Some(Ordering::Equal) => return Ok(mid),
                Some(Ordering::Greater) | None => high = mid,
            }
        }
        Err(low)
    }
}

impl<T: Clone, const N: usize> BoundedVec<T, N> {
    /// Clones elements from `slice` into a new [`BoundedVec`].
    ///
    /// # Errors
    /// Returns [`CapacityError`] if `slice.len() > N`.
    pub fn try_from_slice(slice: &[T]) -> Result<Self, CapacityError> {
        if slice.len() > N {
            return Err(CapacityError::new(N, slice.len()));
        }
        let mut out = Self::new();
        out.try_extend(slice.iter().cloned())?;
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

macro_rules! delegate_bounded_meta {
    ($field:ident) => {
        /// Returns the compile-time capacity `N`.
        #[must_use]
        pub const fn capacity(&self) -> usize {
            N
        }
        /// Returns the number of entries currently stored.
        #[must_use]
        pub const fn len(&self) -> usize {
            self.$field.len()
        }
        /// Returns `true` if the collection contains no entries.
        #[must_use]
        pub const fn is_empty(&self) -> bool {
            self.$field.is_empty()
        }
        /// Returns `true` if the collection has reached its capacity `N`.
        #[must_use]
        pub const fn is_full(&self) -> bool {
            self.$field.is_full()
        }
        /// Returns the remaining free slots before capacity `N` is reached.
        #[must_use]
        pub const fn remaining(&self) -> usize {
            self.$field.remaining()
        }
        /// Removes all entries from the collection.
        pub fn clear(&mut self) {
            self.$field.clear();
        }
    };
}

/// Zero-heap-allocation fixed-capacity ordered map storing up to `N` key-value pairs inline.
#[derive(Clone, PartialEq, Eq)]
pub struct BoundedMap<K, V, const N: usize> {
    entries: BoundedVec<(K, V), N>,
}

impl<K, V, const N: usize> BoundedMap<K, V, N> {
    /// Creates an empty [`BoundedMap`] with inline capacity `N`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BoundedVec::new(),
        }
    }
    delegate_bounded_meta!(entries);

    /// Returns a double-ended iterator over `(&K, &V)` pairs in ascending key order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    /// Returns a double-ended iterator over `(&K, &mut V)` pairs in ascending key order.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&K, &mut V)> {
        self.entries.iter_mut().map(|(k, v)| (&*k, v))
    }

    /// Returns a double-ended iterator over keys in ascending order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> {
        self.entries.iter().map(|(k, _)| k)
    }

    /// Returns a double-ended iterator over values in ascending key order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }

    /// Returns a double-ended iterator over mutable values in ascending key order.
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut V> {
        self.entries.iter_mut().map(|(_, v)| v)
    }
}

impl<K: Ord, V, const N: usize> BoundedMap<K, V, N> {
    fn find_idx<Q: Ord + ?Sized>(&self, key: &Q) -> Result<usize, usize>
    where
        K: Borrow<Q>,
    {
        self.entries.binary_search_by(|(k, _)| k.borrow().cmp(key))
    }

    /// Inserts `(key, value)` into the map, returning the previous value if `key` existed.
    ///
    /// # Errors
    /// Returns [`CapacityError`] if `key` is new and the map is already at capacity `N`.
    pub fn insert(&mut self, key: K, value: V) -> Result<Option<V>, CapacityError> {
        match self.entries.binary_search_by(|(k, _)| k.cmp(&key)) {
            Ok(idx) => {
                if let Some((_, existing)) = self.entries.get_mut(idx) {
                    Ok(Some(core::mem::replace(existing, value)))
                } else {
                    Err(CapacityError::new(N, self.entries.len()))
                }
            }
            Err(idx) => {
                self.entries.insert(idx, (key, value))?;
                Ok(None)
            }
        }
    }

    /// Returns a shared reference to the value associated with `key`, if present.
    #[must_use]
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.entries.get(self.find_idx(key).ok()?).map(|(_, v)| v)
    }

    /// Returns a mutable reference to the value associated with `key`, if present.
    #[must_use]
    pub fn get_mut<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let idx = self.find_idx(key).ok()?;
        self.entries.get_mut(idx).map(|(_, v)| v)
    }

    /// Returns `true` if `key` is present in the map.
    #[must_use]
    pub fn contains_key<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.find_idx(key).is_ok()
    }

    /// Removes `key` from the map and returns its value, if present.
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        self.remove_entry(key).map(|(_, v)| v)
    }

    /// Removes `key` from the map and returns its `(K, V)` entry, if present.
    pub fn remove_entry<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<(K, V)>
    where
        K: Borrow<Q>,
    {
        let idx = self.find_idx(key).ok()?;
        self.entries.remove(idx)
    }
}

impl<K, V, const N: usize> Default for BoundedMap<K, V, N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<K: fmt::Debug, V: fmt::Debug, const N: usize> fmt::Debug for BoundedMap<K, V, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}
impl<K, V, const N: usize> IntoIterator for BoundedMap<K, V, N> {
    type Item = (K, V);
    type IntoIter = BoundedVecIntoIter<(K, V), N>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

/// Zero-heap-allocation fixed-capacity ordered set storing up to `N` elements inline.
#[derive(Clone, PartialEq, Eq)]
pub struct BoundedSet<T, const N: usize> {
    inner: BoundedMap<T, (), N>,
}

impl<T, const N: usize> BoundedSet<T, N> {
    /// Creates an empty [`BoundedSet`] with inline capacity `N`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: BoundedMap::new(),
        }
    }
    delegate_bounded_meta!(inner);

    /// Returns a double-ended iterator over elements in ascending order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.inner.keys()
    }
}

impl<T: Ord, const N: usize> BoundedSet<T, N> {
    /// Inserts `value` into the set, returning `true` if it was not already present.
    ///
    /// # Errors
    /// Returns [`CapacityError`] if `value` is new and the set is already at capacity `N`.
    pub fn insert(&mut self, value: T) -> Result<bool, CapacityError> {
        Ok(self.inner.insert(value, ())?.is_none())
    }

    /// Returns `true` if `value` is present in the set.
    #[must_use]
    pub fn contains<Q: Ord + ?Sized>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.inner.contains_key(value)
    }

    /// Returns a shared reference to the stored element matching `value`, if present.
    #[must_use]
    pub fn get<Q: Ord + ?Sized>(&self, value: &Q) -> Option<&T>
    where
        T: Borrow<Q>,
    {
        let idx = self.inner.find_idx(value).ok()?;
        self.inner.entries.get(idx).map(|(k, _)| k)
    }

    /// Removes `value` from the set and returns `true` if it was present.
    pub fn remove<Q: Ord + ?Sized>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.inner.remove(value).is_some()
    }

    /// Removes and returns the stored element matching `value`, if present.
    pub fn take<Q: Ord + ?Sized>(&mut self, value: &Q) -> Option<T>
    where
        T: Borrow<Q>,
    {
        self.inner.remove_entry(value).map(|(k, _)| k)
    }
}

impl<T, const N: usize> Default for BoundedSet<T, N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: fmt::Debug, const N: usize> fmt::Debug for BoundedSet<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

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
#[path = "bounded_tests.rs"]
mod tests;
