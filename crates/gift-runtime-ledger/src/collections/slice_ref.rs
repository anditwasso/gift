// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! `SliceRef<T>` zero-copy read-only window and lifetime-free index/arena view.
//!
//! Design goals:
//! - Expose no `'a` lifetime parameters in Gift's top-level type system (`SliceRef<T>` is `'static` + `Copy`)
//! - Pure `core` / `no_std` with zero heap allocation and zero `unsafe`
//! - Cross-arena misuse protection (`arena_id`), O(1) reset dangling protection (`generation`), and overflow-safe subslice bounds checks

#![forbid(unsafe_code)]

use core::fmt;
use core::marker::PhantomData;
use core::str;

/// Slice access and bounds validation error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceError {
    ArenaMismatch {
        expected_arena: u32,
        actual_arena: u32,
    },
    StaleGeneration {
        expected_generation: u32,
        actual_generation: u32,
    },
    OutOfBounds {
        offset: usize,
        len: usize,
        limit: usize,
    },
    SubsliceOutOfBounds {
        start: usize,
        end: usize,
        window_len: usize,
    },
    CapacityExceeded {
        requested: usize,
        available: usize,
    },
    InvalidUtf8,
}

impl fmt::Display for SliceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArenaMismatch {
                expected_arena,
                actual_arena,
            } => write!(
                f,
                "slice arena mismatch: expected {expected_arena}, got {actual_arena}"
            ),
            Self::StaleGeneration {
                expected_generation,
                actual_generation,
            } => write!(
                f,
                "stale slice handle: arena generation {expected_generation}, handle generation {actual_generation}"
            ),
            Self::OutOfBounds { offset, len, limit } => {
                write!(f, "slice out of bounds: [{offset}..+{len}] exceeds {limit}")
            }
            Self::SubsliceOutOfBounds {
                start,
                end,
                window_len,
            } => write!(
                f,
                "subslice [{start}..{end}] out of window bounds (len={window_len})"
            ),
            Self::CapacityExceeded {
                requested,
                available,
            } => write!(
                f,
                "arena capacity exceeded: requested {requested}, available {available}"
            ),
            Self::InvalidUtf8 => write!(f, "slice payload is not valid UTF-8"),
        }
    }
}

/// Lifetime-free read-only slice handle (16 bytes, `Copy` without requiring `T: Copy`).
pub struct SliceRef<T> {
    arena_id: u32,
    generation: u32,
    offset: u32,
    len: u32,
    _marker: PhantomData<fn() -> T>,
}

/// Byte-window alias for network frames, ledger payloads, and UTF-8 text views.
pub type ByteSliceRef = SliceRef<u8>;

impl<T> Copy for SliceRef<T> {}

impl<T> Clone for SliceRef<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> PartialEq for SliceRef<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.arena_id == other.arena_id
            && self.generation == other.generation
            && self.offset == other.offset
            && self.len == other.len
    }
}

impl<T> Eq for SliceRef<T> {}

impl<T> fmt::Debug for SliceRef<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SliceRef")
            .field("arena_id", &self.arena_id)
            .field("generation", &self.generation)
            .field("offset", &self.offset)
            .field("len", &self.len)
            .finish()
    }
}

impl<T> SliceRef<T> {
    #[inline]
    #[must_use]
    pub(crate) const fn new(arena_id: u32, generation: u32, offset: u32, len: u32) -> Self {
        Self {
            arena_id,
            generation,
            offset,
            len,
            _marker: PhantomData,
        }
    }

    #[inline]
    #[must_use]
    pub const fn arena_id(self) -> u32 {
        self.arena_id
    }

    #[inline]
    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }

    #[inline]
    #[must_use]
    pub const fn offset(self) -> usize {
        self.offset as usize
    }

    #[inline]
    #[must_use]
    pub const fn len(self) -> usize {
        self.len as usize
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    /// O(1) zero-copy subslice window with strict `start <= end <= self.len()` and overflow checks.
    pub fn subslice(self, start: usize, end: usize) -> Result<Self, SliceError> {
        let window_len = self.len as usize;
        if start > end || end > window_len {
            return Err(SliceError::SubsliceOutOfBounds {
                start,
                end,
                window_len,
            });
        }
        let new_offset = (self.offset as usize)
            .checked_add(start)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(SliceError::SubsliceOutOfBounds {
                start,
                end,
                window_len,
            })?;
        let new_len = u32::try_from(end - start).map_err(|_| SliceError::SubsliceOutOfBounds {
            start,
            end,
            window_len,
        })?;
        Ok(Self::new(
            self.arena_id,
            self.generation,
            new_offset,
            new_len,
        ))
    }

    /// O(1) zero-copy split at index.
    pub fn split_at(self, mid: usize) -> Result<(Self, Self), SliceError> {
        let left = self.subslice(0, mid)?;
        let right = self.subslice(mid, self.len())?;
        Ok((left, right))
    }
}

// ============================================================================
// 1. ContiguousArena<T: Copy, const CAP: usize> (contiguous zero-copy `&[T]`)
// ============================================================================

/// Contiguous arena for `Copy` elements (such as `u8`/`u32`/`u64`) yielding zero-copy `&[T]`.
#[derive(Debug)]
pub struct ContiguousArena<T: Copy, const CAP: usize> {
    arena_id: u32,
    generation: u32,
    buf: [T; CAP],
    len: usize,
}

/// Zero-copy byte arena alias.
pub type ByteArena<const CAP: usize> = ContiguousArena<u8, CAP>;

impl<T: Copy, const CAP: usize> ContiguousArena<T, CAP> {
    #[must_use]
    pub const fn new_filled(arena_id: u32, fill: T) -> Self {
        Self {
            arena_id,
            generation: 1,
            buf: [fill; CAP],
            len: 0,
        }
    }

    #[inline]
    #[must_use]
    pub const fn arena_id(&self) -> u32 {
        self.arena_id
    }

    #[inline]
    #[must_use]
    pub const fn generation(&self) -> u32 {
        self.generation
    }

    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    #[must_use]
    pub const fn remaining(&self) -> usize {
        CAP - self.len
    }

    /// Resets in O(1) and increments generation, immediately invalidating all prior `SliceRef<T>` handles.
    #[inline]
    pub fn reset(&mut self) {
        self.len = 0;
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.generation = 1;
        }
    }

    /// Writes read-only data and returns a lifetime-free `SliceRef<T>` handle.
    pub fn alloc_slice(&mut self, data: &[T]) -> Result<SliceRef<T>, SliceError> {
        let available = CAP.saturating_sub(self.len);
        if data.len() > available {
            return Err(SliceError::CapacityExceeded {
                requested: data.len(),
                available,
            });
        }
        let start = self.len;
        let end = start
            .checked_add(data.len())
            .ok_or(SliceError::CapacityExceeded {
                requested: data.len(),
                available,
            })?;
        let dst = self
            .buf
            .get_mut(start..end)
            .ok_or(SliceError::CapacityExceeded {
                requested: data.len(),
                available,
            })?;
        for (slot, &val) in dst.iter_mut().zip(data.iter()) {
            *slot = val;
        }
        self.len = end;

        let offset_u32 = u32::try_from(start).map_err(|_| SliceError::CapacityExceeded {
            requested: data.len(),
            available,
        })?;
        let len_u32 = u32::try_from(data.len()).map_err(|_| SliceError::CapacityExceeded {
            requested: data.len(),
            available,
        })?;
        Ok(SliceRef::new(
            self.arena_id,
            self.generation,
            offset_u32,
            len_u32,
        ))
    }

    /// Resolves a handle into a contiguous `&[T]` slice (zero-copy; checks arena_id, generation, and bounds).
    #[inline]
    pub fn resolve(&self, handle: SliceRef<T>) -> Result<&[T], SliceError> {
        if handle.arena_id != self.arena_id {
            return Err(SliceError::ArenaMismatch {
                expected_arena: self.arena_id,
                actual_arena: handle.arena_id,
            });
        }
        if handle.generation != self.generation {
            return Err(SliceError::StaleGeneration {
                expected_generation: self.generation,
                actual_generation: handle.generation,
            });
        }
        let start = handle.offset as usize;
        let len = handle.len as usize;
        let end = start.checked_add(len).ok_or(SliceError::OutOfBounds {
            offset: start,
            len,
            limit: self.len,
        })?;
        if end > self.len {
            return Err(SliceError::OutOfBounds {
                offset: start,
                len,
                limit: self.len,
            });
        }
        self.buf.get(start..end).ok_or(SliceError::OutOfBounds {
            offset: start,
            len,
            limit: self.len,
        })
    }
}

impl<const CAP: usize> ByteArena<CAP> {
    #[must_use]
    pub const fn new(arena_id: u32) -> Self {
        Self::new_filled(arena_id, 0u8)
    }

    pub fn alloc_str(&mut self, text: &str) -> Result<ByteSliceRef, SliceError> {
        self.alloc_slice(text.as_bytes())
    }

    /// Zero-copy UTF-8 string view resolution.
    pub fn resolve_str(&self, handle: ByteSliceRef) -> Result<&str, SliceError> {
        let bytes = self.resolve(handle)?;
        str::from_utf8(bytes).map_err(|_| SliceError::InvalidUtf8)
    }
}

// ============================================================================
// 2. RecordArena<T, const CAP: usize> (zero-copy view for non-`Copy` records)
// ============================================================================

/// Zero-allocation arena for arbitrary non-`Copy` struct records.
#[derive(Debug)]
pub struct RecordArena<T, const CAP: usize> {
    arena_id: u32,
    generation: u32,
    slots: [Option<T>; CAP],
    len: usize,
}

impl<T, const CAP: usize> RecordArena<T, CAP> {
    #[must_use]
    pub const fn new(arena_id: u32) -> Self {
        Self {
            arena_id,
            generation: 1,
            slots: [const { None }; CAP],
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
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Drops active slots and increments generation, immediately invalidating prior `SliceRef<T>` handles.
    pub fn reset(&mut self) {
        for slot in self.slots.iter_mut().take(self.len) {
            *slot = None;
        }
        self.len = 0;
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.generation = 1;
        }
    }

    /// Appends a batch of records and issues a read-only window handle.
    pub fn alloc_from_iter<I>(&mut self, iter: I) -> Result<SliceRef<T>, SliceError>
    where
        I: IntoIterator<Item = T>,
    {
        let start = self.len;
        let mut count = 0usize;
        for item in iter {
            let Some(slot) = self.slots.get_mut(self.len) else {
                // Roll back partially written records to preserve atomicity.
                if let Some(written) = self.slots.get_mut(start..self.len) {
                    for s in written {
                        *s = None;
                    }
                }
                self.len = start;
                return Err(SliceError::CapacityExceeded {
                    requested: count + 1,
                    available: CAP.saturating_sub(start),
                });
            };
            *slot = Some(item);
            self.len += 1;
            count += 1;
        }
        let offset_u32 = u32::try_from(start).map_err(|_| SliceError::CapacityExceeded {
            requested: count,
            available: CAP - start,
        })?;
        let len_u32 = u32::try_from(count).map_err(|_| SliceError::CapacityExceeded {
            requested: count,
            available: CAP - start,
        })?;
        Ok(SliceRef::new(
            self.arena_id,
            self.generation,
            offset_u32,
            len_u32,
        ))
    }

    fn validate_bounds(&self, handle: SliceRef<T>) -> Result<(usize, usize), SliceError> {
        if handle.arena_id != self.arena_id {
            return Err(SliceError::ArenaMismatch {
                expected_arena: self.arena_id,
                actual_arena: handle.arena_id,
            });
        }
        if handle.generation != self.generation {
            return Err(SliceError::StaleGeneration {
                expected_generation: self.generation,
                actual_generation: handle.generation,
            });
        }
        let start = handle.offset as usize;
        let len = handle.len as usize;
        let end = start.checked_add(len).ok_or(SliceError::OutOfBounds {
            offset: start,
            len,
            limit: self.len,
        })?;
        if end > self.len {
            return Err(SliceError::OutOfBounds {
                offset: start,
                len,
                limit: self.len,
            });
        }
        Ok((start, end))
    }

    /// Zero-copy access to the record at `index` within the window.
    pub fn get(&self, handle: SliceRef<T>, index: usize) -> Result<&T, SliceError> {
        let (start, end) = self.validate_bounds(handle)?;
        let abs_idx = start.checked_add(index).ok_or(SliceError::OutOfBounds {
            offset: start,
            len: index,
            limit: end,
        })?;
        if abs_idx >= end {
            return Err(SliceError::OutOfBounds {
                offset: start,
                len: index + 1,
                limit: end,
            });
        }
        self.slots
            .get(abs_idx)
            .and_then(Option::as_ref)
            .ok_or(SliceError::OutOfBounds {
                offset: abs_idx,
                len: 1,
                limit: self.len,
            })
    }

    /// Zero-copy read-only window iterator (borrow lifetime stays local and never leaks into `SliceRef<T>`).
    pub fn iter(&self, handle: SliceRef<T>) -> Result<RecordSliceIter<'_, T>, SliceError> {
        let (start, end) = self.validate_bounds(handle)?;
        let slice = self.slots.get(start..end).ok_or(SliceError::OutOfBounds {
            offset: start,
            len: end.saturating_sub(start),
            limit: self.len,
        })?;
        Ok(RecordSliceIter {
            inner: slice.iter(),
        })
    }
}

pub struct RecordSliceIter<'a, T> {
    inner: core::slice::Iter<'a, Option<T>>,
}

impl<'a, T> Iterator for RecordSliceIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()?.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Example top-level Gift struct: carries no `'a` lifetime parameters and is freely `Copy`/storable.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct GiftLedgerFrame {
        tx_id: u64,
        header: ByteSliceRef,
        payload: ByteSliceRef,
    }

    #[test]
    fn test_zero_lifetime_zero_copy_subslice_and_split() {
        let mut arena: ByteArena<128> = ByteArena::new(7);
        let raw_handle = arena
            .alloc_str("HDR:V1|PAY:TRANSFER_100")
            .expect("alloc ok");

        // O(1) zero-copy split: copies zero bytes.
        let (header, rest) = raw_handle.split_at(6).expect("split ok");
        let payload = rest.subslice(1, rest.len()).expect("subslice ok");

        let frame = GiftLedgerFrame {
            tx_id: 9001,
            header,
            payload,
        };

        let raw_slice = arena.resolve(raw_handle).expect("resolve raw");
        let hdr_str = arena.resolve_str(frame.header).expect("resolve hdr");
        let pay_str = arena.resolve_str(frame.payload).expect("resolve pay");

        assert_eq!(hdr_str, "HDR:V1");
        assert_eq!(pay_str, "PAY:TRANSFER_100");
        // Verify pointer offset matches exactly, confirming true zero-copy.
        assert_eq!(hdr_str.as_ptr(), raw_slice.as_ptr());
        assert_eq!(pay_str.as_ptr(), raw_slice[7..].as_ptr());
    }

    #[test]
    fn test_bounds_cross_arena_and_generation_safety() {
        let mut arena_a: ByteArena<32> = ByteArena::new(1);
        let arena_b: ByteArena<32> = ByteArena::new(2);

        let h = arena_a.alloc_str("gift-core-m0").expect("alloc");

        // 1. Out-of-bounds subslice rejected.
        assert_eq!(
            h.subslice(5, 99),
            Err(SliceError::SubsliceOutOfBounds {
                start: 5,
                end: 99,
                window_len: 12
            })
        );

        // 2. Cross-arena handle misuse rejected.
        assert_eq!(
            arena_b.resolve(h),
            Err(SliceError::ArenaMismatch {
                expected_arena: 2,
                actual_arena: 1
            })
        );

        // 3. O(1) reset invalidates prior generation to prevent dangling reads.
        arena_a.reset();
        assert_eq!(
            arena_a.resolve(h),
            Err(SliceError::StaleGeneration {
                expected_generation: 2,
                actual_generation: 1
            })
        );
    }

    #[test]
    fn test_record_arena_non_copy_struct_view() {
        #[derive(Debug, PartialEq, Eq)]
        struct Entry {
            id: u32,
            amount: i64,
        }

        let mut arena: RecordArena<Entry, 8> = RecordArena::new(42);
        let window = arena
            .alloc_from_iter([
                Entry { id: 1, amount: 10 },
                Entry { id: 2, amount: -5 },
                Entry { id: 3, amount: 25 },
            ])
            .expect("alloc entries");

        let sub = window.subslice(1, 3).expect("subslice");
        assert_eq!(arena.get(sub, 0), Ok(&Entry { id: 2, amount: -5 }));
        assert_eq!(arena.get(sub, 1), Ok(&Entry { id: 3, amount: 25 }));
        assert!(arena.get(sub, 2).is_err());

        let sum: i64 = arena.iter(sub).expect("iter").map(|e| e.amount).sum();
        assert_eq!(sum, 20);
    }
}
