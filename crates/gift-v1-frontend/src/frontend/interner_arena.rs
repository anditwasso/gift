// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
#![forbid(unsafe_code)]

//! Deterministic O(1) String Interner, Flat Typed Arena, and Flat Symbol Table.
//!
//! Core memory and symbol primitives for the Gift v1 frontend and compiler spine:
//!
//!   [`SymbolId`]: compact 32-bit deterministic identifier for interned strings.
//!
//!   [`StringInterner`]: contiguous UTF-8 byte buffer with O(1) `resolve` and
//!   deterministic O(log N) `lookup` backed by `BTreeMap` (zero nondeterminism).
//!
//!   [`Idx<T>`] / [`IdxRange<T>`] / [`TypedArena<T>`]: flat, contiguous,
//!   type-safe memory pool with O(1) `alloc`/`get`/`get_mut`, zero pointer
//!   chasing, and Structure-of-Arrays (SoA) friendly dense indices.
//!
//!   [`SymbolTable<V>`]: O(1) flat symbol table backed by `Vec<Option<V>>`,
//!   eliminating linear scans while preserving deterministic `SymbolId` order.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};

// ============================================================================
// SymbolId & Deterministic StringInterner
// ============================================================================

/// Compact, deterministic 32-bit identifier for an interned string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SymbolId(pub u32);

impl SymbolId {
    /// Sentinel value representing an invalid or unassigned symbol.
    pub const INVALID: Self = Self(u32::MAX);

    /// Construct a `SymbolId` from a raw `u32`.
    #[inline]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// Return the underlying raw `u32` value.
    #[inline]
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// Return the underlying index as `usize`.
    #[inline]
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    /// Returns `true` if this symbol is the [`Self::INVALID`] sentinel.
    #[inline]
    pub const fn is_invalid(self) -> bool {
        self.0 == u32::MAX
    }
}

impl fmt::Display for SymbolId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sym#{}", self.0)
    }
}

/// Deterministic string interner backed by a single flat UTF-8 buffer, a dense
/// span table for O(1) resolution, and a `BTreeMap` for O(log N) deduplication
/// and lookup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringInterner {
    buffer: String,
    spans: Vec<(u32, u32)>,
    index: BTreeMap<String, SymbolId>,
}

impl StringInterner {
    /// Create an empty `StringInterner`.
    pub const fn new() -> Self {
        Self {
            buffer: String::new(),
            spans: Vec::new(),
            index: BTreeMap::new(),
        }
    }

    /// Create an empty `StringInterner` with pre-allocated symbol and byte
    /// buffer capacities.
    pub fn with_capacity(symbol_capacity: usize, byte_capacity: usize) -> Self {
        Self {
            buffer: String::with_capacity(byte_capacity),
            spans: Vec::with_capacity(symbol_capacity),
            index: BTreeMap::new(),
        }
    }

    /// Intern `s`, returning its existing [`SymbolId`] if already present or
    /// assigning the next sequential [`SymbolId`] deterministically.
    ///
    /// Complexity: O(log N) lookup + O(|s|) append on miss.
    /// Fallibly intern `s`, returning `Err` if symbol or byte capacity exceeds `u32::MAX`.
    pub fn try_intern(&mut self, s: &str) -> Result<SymbolId, &'static str> {
        if let Some(&id) = self.index.get(s) {
            return Ok(id);
        }
        let raw = u32::try_from(self.spans.len())
            .map_err(|_| "StringInterner symbol count exceeded u32::MAX")?;
        if raw == u32::MAX {
            return Err("StringInterner exhausted SymbolId space before sentinel");
        }
        let start = u32::try_from(self.buffer.len())
            .map_err(|_| "StringInterner byte buffer exceeded u32::MAX bytes")?;
        let end_usize = self
            .buffer
            .len()
            .checked_add(s.len())
            .ok_or("StringInterner byte buffer exceeded usize::MAX bytes")?;
        let end = u32::try_from(end_usize)
            .map_err(|_| "StringInterner byte buffer exceeded u32::MAX bytes")?;
        self.buffer.push_str(s);

        let id = SymbolId(raw);
        self.spans.push((start, end));
        self.index.insert(s.to_owned(), id);
        Ok(id)
    }

    pub fn intern(&mut self, s: &str) -> SymbolId {
        self.try_intern(s).unwrap_or(SymbolId::INVALID)
    }

    /// Resolve a [`SymbolId`] back to its interned `&str` in O(1) time.
    ///
    /// # Panics
    /// Panics if `id` is out of bounds for this interner.
    #[inline]
    pub fn resolve(&self, id: SymbolId) -> &str {
        let (start, end) = self.spans[id.as_usize()];
        &self.buffer[start as usize..end as usize]
    }

    /// Fallible O(1) resolution of a [`SymbolId`].
    #[inline]
    pub fn try_resolve(&self, id: SymbolId) -> Option<&str> {
        if id.is_invalid() {
            return None;
        }
        let &(start, end) = self.spans.get(id.as_usize())?;
        Some(&self.buffer[start as usize..end as usize])
    }

    /// Look up an already-interned string in O(log N) time without mutating
    /// the interner.
    #[inline]
    pub fn lookup(&self, s: &str) -> Option<SymbolId> {
        self.index.get(s).copied()
    }

    /// Returns `true` if `s` has already been interned (O(log N)).
    #[inline]
    pub fn contains(&self, s: &str) -> bool {
        self.index.contains_key(s)
    }

    /// Number of distinct interned strings.
    #[inline]
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    /// Returns `true` if no strings have been interned.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Total UTF-8 byte length stored in the flat string buffer.
    #[inline]
    pub fn buffer_bytes(&self) -> usize {
        self.buffer.len()
    }

    /// Iterate over all `(SymbolId, &str)` pairs in deterministic assignment order.
    pub fn iter(&self) -> impl Iterator<Item = (SymbolId, &str)> {
        self.spans.iter().enumerate().map(|(i, &(start, end))| {
            (
                SymbolId(i as u32),
                &self.buffer[start as usize..end as usize],
            )
        })
    }

    /// Clear all interned strings while retaining allocated buffer capacity.
    pub fn clear(&mut self) {
        self.buffer.clear();
        self.spans.clear();
        self.index.clear();
    }
}

// ============================================================================
// Type-Safe Idx<T>, IdxRange<T>, and Flat TypedArena<T>
// ============================================================================

/// Type-safe 32-bit index into a [`TypedArena<T>`].
///
/// Uses `PhantomData<fn() -> T>` so `Idx<T>` is unconditionally `Copy`, `Eq`,
/// `Ord`, `Hash`, `Send`, and `Sync` regardless of trait bounds on `T`.
pub struct Idx<T> {
    raw: u32,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Idx<T> {
    /// Construct a typed index from a raw `u32`.
    #[inline]
    pub const fn from_raw(raw: u32) -> Self {
        Self {
            raw,
            _marker: PhantomData,
        }
    }

    /// Return the underlying raw `u32` index.
    #[inline]
    pub const fn as_u32(self) -> u32 {
        self.raw
    }

    /// Return the underlying index as `usize` for SoA parallel array indexing.
    #[inline]
    pub const fn as_usize(self) -> usize {
        self.raw as usize
    }
}

impl<T> Clone for Idx<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Idx<T> {}

impl<T> PartialEq for Idx<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for Idx<T> {}

impl<T> PartialOrd for Idx<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Idx<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> Hash for Idx<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T> fmt::Debug for Idx<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Idx").field(&self.raw).finish()
    }
}

impl<T> fmt::Display for Idx<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.raw)
    }
}

/// Contiguous half-open range `[start, end)` of [`Idx<T>`] handles inside a
/// [`TypedArena<T>`], enabling zero-indirection flat child lists and SoA slices.
pub struct IdxRange<T> {
    start: u32,
    end: u32,
    _marker: PhantomData<fn() -> T>,
}

impl<T> IdxRange<T> {
    /// Construct an empty range at index `0`.
    #[inline]
    pub const fn empty() -> Self {
        Self {
            start: 0,
            end: 0,
            _marker: PhantomData,
        }
    }

    /// Construct a half-open range `[start, end)`.
    ///
    /// # Panics
    /// Panics if `start > end`.
    #[inline]
    pub const fn new(start: u32, end: u32) -> Self {
        assert!(start <= end, "IdxRange start must be <= end");
        Self {
            start,
            end,
            _marker: PhantomData,
        }
    }

    /// Starting raw index (inclusive).
    #[inline]
    pub const fn start(self) -> u32 {
        self.start
    }

    /// Ending raw index (exclusive).
    #[inline]
    pub const fn end(self) -> u32 {
        self.end
    }

    /// Number of elements in the range.
    #[inline]
    pub const fn len(self) -> usize {
        (self.end - self.start) as usize
    }

    /// Returns `true` if the range contains zero elements.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Iterate over every [`Idx<T>`] in `[start, end)`.
    #[inline]
    pub fn iter(self) -> impl ExactSizeIterator<Item = Idx<T>> {
        (self.start..self.end).map(Idx::from_raw)
    }
}

impl<T> Clone for IdxRange<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for IdxRange<T> {}

impl<T> PartialEq for IdxRange<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.start == other.start && self.end == other.end
    }
}

impl<T> Eq for IdxRange<T> {}

impl<T> Hash for IdxRange<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.start.hash(state);
        self.end.hash(state);
    }
}

impl<T> fmt::Debug for IdxRange<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IdxRange({}..{})", self.start, self.end)
    }
}

/// Contiguous, flat, cache-friendly memory pool for values of type `T`.
///
/// Provides O(1) amortized `alloc`, O(1) `get`/`get_mut`, zero pointer chasing,
/// and dense 32-bit [`Idx<T>`] handles compatible with Structure-of-Arrays (SoA)
/// side tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedArena<T> {
    data: Vec<T>,
}

impl<T> Default for TypedArena<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T> TypedArena<T> {
    /// Create an empty `TypedArena`.
    #[inline]
    pub const fn new() -> Self {
        Self { data: Vec::new() }
    }

    /// Create an empty `TypedArena` with pre-allocated capacity.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            data: Vec::with_capacity(capacity),
        }
    }

    /// Allocate `value` in the arena in O(1) amortized time and return its
    /// type-safe [`Idx<T>`].
    /// Fallibly allocate `value` in the arena, returning `Err` if capacity exceeds `u32::MAX`.
    #[inline]
    pub fn try_alloc(&mut self, value: T) -> Result<Idx<T>, &'static str> {
        let raw = u32::try_from(self.data.len())
            .map_err(|_| "TypedArena capacity exceeded u32::MAX elements")?;
        self.data.push(value);
        Ok(Idx::from_raw(raw))
    }

    #[inline]
    pub fn alloc(&mut self, value: T) -> Idx<T> {
        self.try_alloc(value).unwrap_or(Idx::from_raw(u32::MAX))
    }

    /// Fallibly allocate a contiguous sequence of items, rolling back on `u32::MAX` overflow.
    pub fn try_alloc_extend<I: IntoIterator<Item = T>>(
        &mut self,
        iter: I,
    ) -> Result<IdxRange<T>, &'static str> {
        let start_len = self.data.len();
        let start = u32::try_from(start_len)
            .map_err(|_| "TypedArena capacity exceeded u32::MAX elements")?;
        self.data.extend(iter);
        match u32::try_from(self.data.len()) {
            Ok(end) => Ok(IdxRange::new(start, end)),
            Err(_) => {
                self.data.truncate(start_len);
                Err("TypedArena capacity exceeded u32::MAX elements")
            }
        }
    }

    /// Allocate a contiguous sequence of items and return their [`IdxRange<T>`].
    pub fn alloc_extend<I: IntoIterator<Item = T>>(&mut self, iter: I) -> IdxRange<T> {
        self.try_alloc_extend(iter).unwrap_or(IdxRange::empty())
    }

    /// Retrieve an immutable reference by [`Idx<T>`] in O(1) time.
    #[inline]
    pub fn get(&self, idx: Idx<T>) -> Option<&T> {
        self.data.get(idx.as_usize())
    }

    /// Retrieve a mutable reference by [`Idx<T>`] in O(1) time.
    #[inline]
    pub fn get_mut(&mut self, idx: Idx<T>) -> Option<&mut T> {
        self.data.get_mut(idx.as_usize())
    }

    /// Retrieve an immutable contiguous slice for `range` in O(1) time.
    #[inline]
    pub fn get_slice(&self, range: IdxRange<T>) -> Option<&[T]> {
        self.data.get(range.start() as usize..range.end() as usize)
    }

    /// Retrieve a mutable contiguous slice for `range` in O(1) time.
    #[inline]
    pub fn get_slice_mut(&mut self, range: IdxRange<T>) -> Option<&mut [T]> {
        self.data
            .get_mut(range.start() as usize..range.end() as usize)
    }

    /// Number of allocated elements in the arena.
    #[inline]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Returns `true` if the arena holds zero elements.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Current allocated capacity of the backing vector.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.data.capacity()
    }

    /// Borrow the underlying flat slice directly (SoA-friendly).
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        &self.data
    }

    /// Mutably borrow the underlying flat slice directly.
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.data
    }

    /// Iterate over `(Idx<T>, &T)` in deterministic allocation order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (Idx<T>, &T)> {
        self.data
            .iter()
            .enumerate()
            .map(|(i, item)| (Idx::from_raw(i as u32), item))
    }

    /// Iterate over `(Idx<T>, &mut T)` in deterministic allocation order.
    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = (Idx<T>, &mut T)> {
        self.data
            .iter_mut()
            .enumerate()
            .map(|(i, item)| (Idx::from_raw(i as u32), item))
    }

    /// Clear all elements from the arena while preserving backing capacity.
    #[inline]
    pub fn clear(&mut self) {
        self.data.clear();
    }
}

impl<T> Index<Idx<T>> for TypedArena<T> {
    type Output = T;

    #[inline]
    fn index(&self, idx: Idx<T>) -> &Self::Output {
        &self.data[idx.as_usize()]
    }
}

impl<T> IndexMut<Idx<T>> for TypedArena<T> {
    #[inline]
    fn index_mut(&mut self, idx: Idx<T>) -> &mut Self::Output {
        &mut self.data[idx.as_usize()]
    }
}

// ============================================================================
// O(1) Flat SymbolTable<V>
// ============================================================================

/// O(1) flat symbol table indexed directly by [`SymbolId`], backed by
/// `Vec<Option<V>>`.
///
/// Replaces O(N) linear scans with direct dense array access while maintaining
/// deterministic iteration order sorted by [`SymbolId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolTable<V> {
    slots: Vec<Option<V>>,
    len: usize,
}

impl<V> Default for SymbolTable<V> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<V> SymbolTable<V> {
    /// Create an empty `SymbolTable`.
    #[inline]
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            len: 0,
        }
    }

    /// Create an empty `SymbolTable` with pre-allocated slot capacity.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            len: 0,
        }
    }

    /// Insert or replace the value associated with `id` in O(1) amortized time.
    /// Returns the previous value if one existed.
    ///
    /// # Panics
    /// Panics if `id` is [`SymbolId::INVALID`].
    pub fn insert(&mut self, id: SymbolId, value: V) -> Option<V> {
        assert!(
            !id.is_invalid(),
            "cannot insert SymbolId::INVALID into SymbolTable"
        );
        let idx = id.as_usize();
        if idx >= self.slots.len() {
            self.slots.resize_with(idx + 1, || None);
        }
        let prev = self.slots[idx].replace(value);
        if prev.is_none() {
            self.len += 1;
        }
        prev
    }

    /// Look up an immutable reference by [`SymbolId`] in O(1) time.
    #[inline]
    pub fn get(&self, id: SymbolId) -> Option<&V> {
        if id.is_invalid() {
            return None;
        }
        self.slots.get(id.as_usize()).and_then(Option::as_ref)
    }

    /// Look up a mutable reference by [`SymbolId`] in O(1) time.
    #[inline]
    pub fn get_mut(&mut self, id: SymbolId) -> Option<&mut V> {
        if id.is_invalid() {
            return None;
        }
        self.slots.get_mut(id.as_usize()).and_then(Option::as_mut)
    }

    /// Remove and return the value associated with `id` in O(1) time.
    #[inline]
    pub fn remove(&mut self, id: SymbolId) -> Option<V> {
        if id.is_invalid() {
            return None;
        }
        let prev = self.slots.get_mut(id.as_usize()).and_then(Option::take);
        if prev.is_some() {
            self.len -= 1;
        }
        prev
    }

    /// Returns `true` if `id` currently has an entry in the table (O(1)).
    #[inline]
    pub fn contains_key(&self, id: SymbolId) -> bool {
        self.get(id).is_some()
    }

    /// Return a mutable reference to the value for `id`, inserting the result
    /// of `f` if the slot is empty.
    ///
    /// # Panics
    /// Panics if `id` is [`SymbolId::INVALID`].
    pub fn get_or_insert_with<F: FnOnce() -> V>(&mut self, id: SymbolId, f: F) -> &mut V {
        assert!(
            !id.is_invalid(),
            "cannot insert SymbolId::INVALID into SymbolTable"
        );
        let idx = id.as_usize();
        if idx >= self.slots.len() {
            self.slots.resize_with(idx + 1, || None);
        }
        let len_ref = &mut self.len;
        self.slots[idx].get_or_insert_with(|| {
            *len_ref += 1;
            f()
        })
    }

    /// Number of populated entries in the table (O(1)).
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the table has zero populated entries (O(1)).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Total backing slot count (including empty slots).
    #[inline]
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Clear all entries from the table while retaining backing capacity.
    #[inline]
    pub fn clear(&mut self) {
        self.slots.clear();
        self.len = 0;
    }

    /// Iterate over all populated `(SymbolId, &V)` pairs in ascending `SymbolId` order.
    pub fn iter(&self) -> impl Iterator<Item = (SymbolId, &V)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| slot.as_ref().map(|v| (SymbolId(i as u32), v)))
    }

    /// Iterate over all populated `(SymbolId, &mut V)` pairs in ascending `SymbolId` order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (SymbolId, &mut V)> {
        self.slots
            .iter_mut()
            .enumerate()
            .filter_map(|(i, slot)| slot.as_mut().map(|v| (SymbolId(i as u32), v)))
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interner_basic_dedup_resolve_and_lookup() {
        let mut interner = StringInterner::with_capacity(8, 64);
        assert!(interner.is_empty());
        assert_eq!(interner.len(), 0);
        assert_eq!(interner.lookup("alpha"), None);

        let a = interner.intern("alpha");
        let b = interner.intern("beta");
        let empty = interner.intern("");
        let utf8 = interner.intern("\u{8D26}\u{672C}_αβγ");
        let a_dup = interner.intern("alpha");

        assert_eq!(a, SymbolId(0));
        assert_eq!(b, SymbolId(1));
        assert_eq!(empty, SymbolId(2));
        assert_eq!(utf8, SymbolId(3));
        assert_eq!(a_dup, a);
        assert_eq!(interner.len(), 4);
        assert!(!interner.is_empty());

        assert_eq!(interner.resolve(a), "alpha");
        assert_eq!(interner.resolve(b), "beta");
        assert_eq!(interner.resolve(empty), "");
        assert_eq!(interner.resolve(utf8), "\u{8D26}\u{672C}_αβγ");

        assert_eq!(interner.try_resolve(a), Some("alpha"));
        assert_eq!(interner.try_resolve(SymbolId(99)), None);
        assert_eq!(interner.try_resolve(SymbolId::INVALID), None);

        assert_eq!(interner.lookup("beta"), Some(b));
        assert_eq!(interner.lookup("\u{8D26}\u{672C}_αβγ"), Some(utf8));
        assert_eq!(interner.lookup("gamma"), None);
        assert!(interner.contains("alpha"));
        assert!(!interner.contains("gamma"));
    }

    #[test]
    fn interner_determinism_and_clear() {
        let inputs = ["fn", "let", "decide", "state", "fn", "port", "state"];
        let mut first = StringInterner::new();
        let mut second = StringInterner::new();

        let ids_first: Vec<SymbolId> = inputs.iter().map(|s| first.intern(s)).collect();
        let ids_second: Vec<SymbolId> = inputs.iter().map(|s| second.intern(s)).collect();
        assert_eq!(ids_first, ids_second);

        let pairs: Vec<(SymbolId, &str)> = first.iter().collect();
        assert_eq!(
            pairs,
            vec![
                (SymbolId(0), "fn"),
                (SymbolId(1), "let"),
                (SymbolId(2), "decide"),
                (SymbolId(3), "state"),
                (SymbolId(4), "port"),
            ]
        );

        first.clear();
        assert!(first.is_empty());
        assert_eq!(first.buffer_bytes(), 0);
        assert_eq!(first.lookup("fn"), None);
        assert_eq!(first.intern("fresh"), SymbolId(0));
    }

    #[test]
    fn typed_arena_alloc_get_mut_and_non_clone_idx() {
        #[derive(Debug, PartialEq, Eq)]
        struct NonCloneNode {
            tag: u8,
            label: String,
        }

        let mut arena: TypedArena<NonCloneNode> = TypedArena::with_capacity(4);
        assert!(arena.is_empty());

        let i0 = arena.alloc(NonCloneNode {
            tag: 1,
            label: "root".to_owned(),
        });
        let i1 = arena.alloc(NonCloneNode {
            tag: 2,
            label: "leaf".to_owned(),
        });

        // Idx<T> is Copy, Ord, and Eq even though NonCloneNode is neither Copy nor Clone.
        let i0_copy = i0;
        assert_eq!(i0, i0_copy);
        assert!(i0 < i1);
        assert_eq!(i0.as_u32(), 0);
        assert_eq!(i1.as_usize(), 1);
        assert_eq!(arena.len(), 2);

        assert_eq!(arena.get(i0).map(|n| n.label.as_str()), Some("root"));
        assert_eq!(arena[i1].tag, 2);

        if let Some(node) = arena.get_mut(i1) {
            node.tag = 42;
        }
        arena[i0].label.push_str("_v2");

        assert_eq!(arena[i0].label, "root_v2");
        assert_eq!(arena[i1].tag, 42);
        assert_eq!(arena.get(Idx::from_raw(99)), None);
    }

    #[test]
    fn typed_arena_range_and_soa_side_table() {
        let mut expr_arena: TypedArena<i64> = TypedArena::new();
        let range = expr_arena.alloc_extend([10, 20, 30, 40]);

        assert_eq!(range.len(), 4);
        assert!(!range.is_empty());
        assert_eq!(expr_arena.get_slice(range), Some(&[10, 20, 30, 40][..]));

        if let Some(slice) = expr_arena.get_slice_mut(range) {
            slice[2] = 300;
        }
        assert_eq!(expr_arena.as_slice(), &[10, 20, 300, 40]);

        // SoA parallel side table indexed directly by Idx<T>::as_usize().
        let mut spans: Vec<(u32, u32)> = vec![(0, 0); expr_arena.len()];
        for (idx, _val) in expr_arena.iter() {
            let k = idx.as_u32();
            spans[idx.as_usize()] = (k * 4, k * 4 + 3);
        }

        let collected: Vec<(u32, i64, (u32, u32))> = range
            .iter()
            .map(|idx| (idx.as_u32(), expr_arena[idx], spans[idx.as_usize()]))
            .collect();
        assert_eq!(
            collected,
            vec![
                (0, 10, (0, 3)),
                (1, 20, (4, 7)),
                (2, 300, (8, 11)),
                (3, 40, (12, 15)),
            ]
        );
    }

    #[test]
    fn symbol_table_o1_operations_and_non_clone_values() {
        #[derive(Debug, PartialEq, Eq)]
        struct Binding {
            ty_id: u32,
            mutable: bool,
        }

        let mut table: SymbolTable<Binding> = SymbolTable::new();
        assert!(table.is_empty());
        assert_eq!(table.len(), 0);
        assert_eq!(table.get(SymbolId::INVALID), None);
        assert_eq!(table.remove(SymbolId::INVALID), None);

        // Sparse insertion grows backing Vec without requiring V: Clone.
        let prev = table.insert(
            SymbolId(5),
            Binding {
                ty_id: 100,
                mutable: false,
            },
        );
        assert_eq!(prev, None);
        assert_eq!(table.len(), 1);
        assert_eq!(table.slot_count(), 6);

        table.insert(
            SymbolId(1),
            Binding {
                ty_id: 10,
                mutable: true,
            },
        );
        assert_eq!(table.len(), 2);
        assert!(table.contains_key(SymbolId(1)));
        assert!(!table.contains_key(SymbolId(2)));

        // Overwriting existing key returns old value and keeps len unchanged.
        let replaced = table.insert(
            SymbolId(1),
            Binding {
                ty_id: 20,
                mutable: false,
            },
        );
        assert_eq!(
            replaced,
            Some(Binding {
                ty_id: 10,
                mutable: true
            })
        );
        assert_eq!(table.len(), 2);

        if let Some(entry) = table.get_mut(SymbolId(5)) {
            entry.mutable = true;
        }
        assert_eq!(
            table.get(SymbolId(5)),
            Some(&Binding {
                ty_id: 100,
                mutable: true
            })
        );

        let inserted = table.get_or_insert_with(SymbolId(3), || Binding {
            ty_id: 30,
            mutable: false,
        });
        assert_eq!(inserted.ty_id, 30);
        assert_eq!(table.len(), 3);

        // Deterministic ascending SymbolId iteration order.
        let keys: Vec<SymbolId> = table.iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec![SymbolId(1), SymbolId(3), SymbolId(5)]);

        let removed = table.remove(SymbolId(3));
        assert_eq!(
            removed,
            Some(Binding {
                ty_id: 30,
                mutable: false
            })
        );
        assert_eq!(table.len(), 2);
        assert_eq!(table.remove(SymbolId(3)), None);
        assert_eq!(table.len(), 2);

        table.clear();
        assert!(table.is_empty());
        assert_eq!(table.slot_count(), 0);
    }

    #[test]
    fn end_to_end_interner_arena_and_symbol_table_pipeline() {
        #[derive(Debug, PartialEq, Eq)]
        struct HirDecl {
            name: SymbolId,
            arity: u16,
        }

        let mut interner = StringInterner::new();
        let mut decls: TypedArena<HirDecl> = TypedArena::new();
        let mut symtab: SymbolTable<Idx<HirDecl>> = SymbolTable::new();

        for (name, arity) in [("transfer", 3), ("deposit", 2), ("balance", 1)] {
            let sym = interner.intern(name);
            let idx = decls.alloc(HirDecl { name: sym, arity });
            symtab.insert(sym, idx);
        }

        let sym_deposit = interner.lookup("deposit").expect("deposit interned");
        let idx_deposit = *symtab.get(sym_deposit).expect("deposit bound");
        let decl = &decls[idx_deposit];
        assert_eq!(interner.resolve(decl.name), "deposit");
        assert_eq!(decl.arity, 2);
    }
}
