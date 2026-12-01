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
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: array::from_fn(|_| None),
            len: 0,
        }
    }
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len == N
    }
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

    pub fn push(&mut self, value: T) -> Result<(), CapacityError> {
        self.ensure_room()?;
        self.slots[self.len] = Some(value);
        self.len += 1;
        Ok(())
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        self.slots[self.len].take()
    }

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

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&T> {
        if index < self.len {
            self.slots[index].as_ref()
        } else {
            None
        }
    }
    #[must_use]
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index < self.len {
            self.slots[index].as_mut()
        } else {
            None
        }
    }
    #[must_use]
    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.len.checked_sub(1).and_then(|i| self.get(i))
    }
    pub fn clear(&mut self) {
        self.truncate(0);
    }

    pub fn truncate(&mut self, new_len: usize) {
        if new_len < self.len {
            for slot in &mut self.slots[new_len..self.len] {
                *slot = None;
            }
            self.len = new_len;
        }
    }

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

    pub fn try_extend<I: IntoIterator<Item = T>>(&mut self, iter: I) -> Result<(), CapacityError> {
        for item in iter {
            self.push(item)?;
        }
        Ok(())
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.slots[..self.len].iter().filter_map(Option::as_ref)
    }
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> {
        self.slots[..self.len].iter_mut().filter_map(Option::as_mut)
    }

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
        #[must_use]
        pub const fn capacity(&self) -> usize {
            N
        }
        #[must_use]
        pub const fn len(&self) -> usize {
            self.$field.len()
        }
        #[must_use]
        pub const fn is_empty(&self) -> bool {
            self.$field.is_empty()
        }
        #[must_use]
        pub const fn is_full(&self) -> bool {
            self.$field.is_full()
        }
        #[must_use]
        pub const fn remaining(&self) -> usize {
            self.$field.remaining()
        }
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
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BoundedVec::new(),
        }
    }
    delegate_bounded_meta!(entries);

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&K, &mut V)> {
        self.entries.iter_mut().map(|(k, v)| (&*k, v))
    }
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> {
        self.entries.iter().map(|(k, _)| k)
    }
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }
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

    #[must_use]
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.entries.get(self.find_idx(key).ok()?).map(|(_, v)| v)
    }
    #[must_use]
    pub fn get_mut<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let idx = self.find_idx(key).ok()?;
        self.entries.get_mut(idx).map(|(_, v)| v)
    }
    #[must_use]
    pub fn contains_key<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.find_idx(key).is_ok()
    }
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        self.remove_entry(key).map(|(_, v)| v)
    }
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
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: BoundedMap::new(),
        }
    }
    delegate_bounded_meta!(inner);
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.inner.keys()
    }
}

impl<T: Ord, const N: usize> BoundedSet<T, N> {
    pub fn insert(&mut self, value: T) -> Result<bool, CapacityError> {
        Ok(self.inner.insert(value, ())?.is_none())
    }
    #[must_use]
    pub fn contains<Q: Ord + ?Sized>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.inner.contains_key(value)
    }
    #[must_use]
    pub fn get<Q: Ord + ?Sized>(&self, value: &Q) -> Option<&T>
    where
        T: Borrow<Q>,
    {
        let idx = self.inner.find_idx(value).ok()?;
        self.inner.entries.get(idx).map(|(k, _)| k)
    }
    pub fn remove<Q: Ord + ?Sized>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.inner.remove(value).is_some()
    }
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
mod tests {
    use super::*;
    use core::cell::Cell;

    fn collect_arr<T: Copy + Default, const N: usize>(iter: impl Iterator<Item = T>) -> [T; N] {
        let mut out = [T::default(); N];
        for (i, x) in iter.enumerate() {
            out[i] = x;
        }
        out
    }

    #[test]
    fn bounded_vec_capacity_insert_remove_and_order() {
        let mut v: BoundedVec<u32, 3> = BoundedVec::new();
        assert!(v.is_empty());
        assert_eq!((v.capacity(), v.remaining()), (3, 3));
        assert_eq!(
            (v.push(10), v.push(30), v.insert(1, 20)),
            (Ok(()), Ok(()), Ok(()))
        );
        assert!(v.is_full());
        assert_eq!(v.push(40), Err(CapacityError::new(3, 3)));
        assert_eq!(v.insert(0, 5), Err(CapacityError::new(3, 3)));
        assert_eq!(
            [
                *v.get(0).expect("idx 0"),
                *v.get(1).expect("idx 1"),
                *v.get(2).expect("idx 2")
            ],
            [10, 20, 30]
        );
        assert_eq!(v.get(3), None);
        assert_eq!((v.remove(1), v.len(), v.remove(99)), (Some(20), 2, None));
        assert_eq!((v.pop(), v.pop(), v.pop()), (Some(30), Some(10), None));
    }

    #[test]
    fn bounded_map_deterministic_sorted_iteration_and_bounds() {
        let mut a: BoundedMap<&str, i32, 4> = BoundedMap::new();
        let mut b: BoundedMap<&str, i32, 4> = BoundedMap::new();
        for (k, v) in [("delta", 4), ("alpha", 1), ("gamma", 3), ("beta", 2)] {
            assert_eq!(a.insert(k, v), Ok(None));
        }
        for (k, v) in [("beta", 2), ("gamma", 3), ("alpha", 1), ("delta", 4)] {
            assert_eq!(b.insert(k, v), Ok(None));
        }
        let a_keys: [&str; 4] = collect_arr(a.keys().copied());
        let b_keys: [&str; 4] = collect_arr(b.keys().copied());
        assert_eq!(a_keys, ["alpha", "beta", "delta", "gamma"]);
        assert_eq!(a_keys, b_keys);
        assert_eq!(a, b);
        assert_eq!(a.insert("epsilon", 5), Err(CapacityError::new(4, 4)));
        assert_eq!(a.insert("beta", 20), Ok(Some(2)));
        assert_eq!(a.get("beta"), Some(&20));
        assert_eq!(a.remove("gamma"), Some(3));
        assert!(!a.contains_key("gamma"));
        assert_eq!(a.insert("epsilon", 5), Ok(None));
        assert_eq!(a.get("epsilon"), Some(&5));
    }

    #[test]
    fn bounded_set_deterministic_order_and_capacity() {
        let mut set: BoundedSet<u16, 3> = BoundedSet::new();
        for x in [30, 10, 20] {
            assert_eq!(set.insert(x), Ok(true));
        }
        assert_eq!(set.insert(20), Ok(false));
        assert_eq!(set.insert(40), Err(CapacityError::new(3, 3)));
        assert_eq!(collect_arr::<u16, 3>(set.iter().copied()), [10, 20, 30]);
        assert!(set.contains(&20));
        assert_eq!(set.take(&20), Some(20));
        assert!(!set.contains(&20));
        assert_eq!(set.insert(5), Ok(true));
        assert_eq!(collect_arr::<u16, 3>(set.iter().copied()), [5, 10, 30]);
    }

    #[test]
    fn zero_capacity_never_panics_and_stack_only_drops_cleanly() {
        let mut empty_vec: BoundedVec<u8, 0> = BoundedVec::new();
        assert!(empty_vec.is_full());
        assert_eq!(empty_vec.push(1), Err(CapacityError::new(0, 0)));
        assert_eq!(empty_vec.pop(), None);

        struct Tracked<'a>(&'a Cell<usize>);
        impl Drop for Tracked<'_> {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let drops = Cell::new(0usize);
        {
            let mut v: BoundedVec<Tracked<'_>, 4> = BoundedVec::new();
            for _ in 0..3 {
                v.push(Tracked(&drops)).expect("push");
            }
            assert_eq!(drops.get(), 0);
            let _ = v.remove(1);
            assert_eq!(drops.get(), 1);
            v.clear();
            assert_eq!(drops.get(), 3);
        }
        assert_eq!(drops.get(), 3);
        assert_eq!(
            core::mem::size_of::<BoundedVec<u64, 4>>(),
            core::mem::size_of::<[Option<u64>; 4]>() + core::mem::size_of::<usize>()
        );
    }
}
