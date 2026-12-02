// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Production-grade generational heap arena (`GenerationalArena`).
//!
//! Provides safe, quota-bounded heap allocations addressed by generational
//! [`ArenaHandle`] values that prevent use-after-free (UAF) and ABA bugs.
//! Allocations marked [`AllocKind::Secret`] are explicitly zeroized byte-by-byte
//! with a compiler barrier and `SeqCst` compiler fence on `dealloc`, `reset`,
//! and `Drop` (implemented in 100% safe Rust to honor `#![forbid(unsafe_code)]`).

use core::fmt;
use core::hint::black_box;
use std::sync::atomic::{Ordering, compiler_fence};

/// Generational handle identifying a live allocation in a [`GenerationalArena`].
///
/// Combining the slot index, monotonically increasing generation counter, and
/// byte length prevents use-after-free (UAF), ABA reuse bugs, and handle-length
/// forgery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArenaHandle {
    pub slot: u32,
    pub generation: u32,
    pub len: u32,
}

/// Classification of an arena allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AllocKind {
    /// Standard heap allocation.
    Normal,
    /// Sensitive allocation zeroized byte-by-byte on `dealloc`, `reset`, and `Drop`.
    Secret,
}

/// Errors returned by [`GenerationalArena`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaError {
    /// Allocation would exceed the arena's configured `max_bytes` quota.
    QuotaExceeded,
    /// Handle refers to a nonexistent slot, mismatched length, or invalid generation.
    InvalidHandle,
    /// Handle refers to a freed or superseded (ABA) allocation.
    UseAfterFree,
    /// Read or write range exceeds the allocation's bounds or overflows `usize`.
    OutOfBounds,
    /// Attempted to allocate zero bytes.
    ZeroSizeAllocation,
    /// Slot generation counter reached `u32::MAX` and cannot be safely incremented.
    GenerationOverflow,
}

impl fmt::Display for ArenaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QuotaExceeded => write!(f, "arena memory quota exceeded"),
            Self::InvalidHandle => write!(f, "invalid arena handle"),
            Self::UseAfterFree => write!(f, "use-after-free or stale generational handle"),
            Self::OutOfBounds => write!(f, "arena read/write out of bounds"),
            Self::ZeroSizeAllocation => write!(f, "zero-size allocation is not permitted"),
            Self::GenerationOverflow => write!(f, "slot generation counter overflowed u32::MAX"),
        }
    }
}

impl std::error::Error for ArenaError {}

/// Live and cumulative accounting statistics for a [`GenerationalArena`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ArenaStats {
    pub allocated_bytes: usize,
    pub peak_bytes: usize,
    pub live_slots: usize,
    pub total_allocs: u64,
    pub total_frees: u64,
    pub secret_zeroizations: u64,
}

#[derive(Debug)]
struct Slot {
    data: Vec<u8>,
    generation: u32,
    kind: AllocKind,
    occupied: bool,
}

/// Quota-bounded generational heap arena with explicit secret zeroization.
#[derive(Debug)]
pub struct GenerationalArena {
    max_bytes: usize,
    slots: Vec<Slot>,
    free_list: Vec<usize>,
    stats: ArenaStats,
}

impl GenerationalArena {
    /// Creates a new empty arena enforcing a hard `max_bytes` live-memory quota.
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            slots: Vec::new(),
            free_list: Vec::new(),
            stats: ArenaStats::default(),
        }
    }

    /// Returns the configured hard memory quota in bytes.
    #[must_use]
    pub const fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Returns the remaining allocatable byte budget under [`Self::max_bytes`].
    #[must_use]
    pub const fn remaining_bytes(&self) -> usize {
        self.max_bytes.saturating_sub(self.stats.allocated_bytes)
    }

    /// Returns a snapshot of the arena's current and cumulative statistics.
    #[must_use]
    pub const fn stats(&self) -> ArenaStats {
        self.stats
    }

    /// Returns `true` if `handle` currently points to a live allocation.
    #[must_use]
    pub fn is_live(&self, handle: ArenaHandle) -> bool {
        self.resolve_slot(handle).is_ok()
    }

    /// Returns `true` if `handle` currently points to a live [`AllocKind::Secret`] allocation.
    #[must_use]
    pub fn is_secret(&self, handle: ArenaHandle) -> bool {
        self.resolve_slot(handle)
            .is_ok_and(|slot| slot.kind == AllocKind::Secret)
    }

    /// Allocates a zero-initialized buffer of `size` bytes with the given [`AllocKind`].
    ///
    /// # Errors
    ///
    /// Returns [`ArenaError::ZeroSizeAllocation`] if `size == 0`,
    /// [`ArenaError::QuotaExceeded`] if `size` exceeds `u32::MAX`, the `max_bytes`
    /// quota, slot index limits, or host memory capacity,
    /// [`ArenaError::InvalidHandle`] if an internal free-list slot index is invalid, or
    /// [`ArenaError::GenerationOverflow`] if a reused slot's generation counter
    /// reaches `u32::MAX`.
    pub fn alloc(&mut self, size: usize, kind: AllocKind) -> Result<ArenaHandle, ArenaError> {
        if size == 0 {
            return Err(ArenaError::ZeroSizeAllocation);
        }
        let len_u32 = u32::try_from(size).map_err(|_| ArenaError::QuotaExceeded)?;
        let new_total = self
            .stats
            .allocated_bytes
            .checked_add(size)
            .ok_or(ArenaError::QuotaExceeded)?;
        if new_total > self.max_bytes {
            return Err(ArenaError::QuotaExceeded);
        }

        let mut buf = Vec::new();
        buf.try_reserve_exact(size)
            .map_err(|_| ArenaError::QuotaExceeded)?;
        buf.resize(size, 0u8);

        let (slot_idx, generation) = if let Some(&idx) = self.free_list.last() {
            let next_gen = self
                .slots
                .get(idx)
                .ok_or(ArenaError::InvalidHandle)?
                .generation
                .checked_add(1)
                .ok_or(ArenaError::GenerationOverflow)?;
            let slot = self.slots.get_mut(idx).ok_or(ArenaError::InvalidHandle)?;
            slot.data = buf;
            slot.generation = next_gen;
            slot.kind = kind;
            slot.occupied = true;
            self.free_list.pop();
            (idx, next_gen)
        } else {
            let idx = self.slots.len();
            let _ = u32::try_from(idx).map_err(|_| ArenaError::QuotaExceeded)?;
            self.slots.push(Slot {
                data: buf,
                generation: 1,
                kind,
                occupied: true,
            });
            (idx, 1)
        };

        self.stats.allocated_bytes = new_total;
        if new_total > self.stats.peak_bytes {
            self.stats.peak_bytes = new_total;
        }
        self.stats.live_slots = self.stats.live_slots.saturating_add(1);
        self.stats.total_allocs = self.stats.total_allocs.saturating_add(1);

        let slot_u32 = u32::try_from(slot_idx).map_err(|_| ArenaError::QuotaExceeded)?;
        Ok(ArenaHandle {
            slot: slot_u32,
            generation,
            len: len_u32,
        })
    }

    /// Allocates a buffer initialized with `data` and the given [`AllocKind`].
    ///
    /// # Errors
    ///
    /// Returns any [`ArenaError`] produced by [`Self::alloc`] (including
    /// [`ArenaError::ZeroSizeAllocation`] or [`ArenaError::QuotaExceeded`]), or
    /// [`ArenaError::OutOfBounds`] / [`ArenaError::InvalidHandle`] if the backing
    /// slot cannot be resolved with matching length.
    pub fn alloc_bytes(&mut self, data: &[u8], kind: AllocKind) -> Result<ArenaHandle, ArenaError> {
        let handle = self.alloc(data.len(), kind)?;
        let slot_idx = usize::try_from(handle.slot).map_err(|_| ArenaError::InvalidHandle)?;
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(ArenaError::InvalidHandle)?;
        let dst = slot
            .data
            .get_mut(..data.len())
            .ok_or(ArenaError::OutOfBounds)?;
        dst.copy_from_slice(data);
        Ok(handle)
    }

    /// Reads an immutable byte slice `[offset..offset + len]` from `handle`.
    ///
    /// # Errors
    ///
    /// Returns [`ArenaError::InvalidHandle`] or [`ArenaError::UseAfterFree`] if
    /// `handle` is malformed, stale, or freed, or [`ArenaError::OutOfBounds`] if
    /// `offset + len` overflows `usize` or exceeds the allocation length.
    pub fn read_slice(
        &self,
        handle: ArenaHandle,
        offset: usize,
        len: usize,
    ) -> Result<&[u8], ArenaError> {
        let slot = self.resolve_slot(handle)?;
        let end = offset.checked_add(len).ok_or(ArenaError::OutOfBounds)?;
        slot.data.get(offset..end).ok_or(ArenaError::OutOfBounds)
    }

    /// Writes `data` at `offset` inside `handle`.
    ///
    /// # Errors
    ///
    /// Returns [`ArenaError::InvalidHandle`] or [`ArenaError::UseAfterFree`] if
    /// `handle` is malformed, stale, or freed, or [`ArenaError::OutOfBounds`] if
    /// `offset + data.len()` overflows `usize` or exceeds the allocation length.
    pub fn write_slice(
        &mut self,
        handle: ArenaHandle,
        offset: usize,
        data: &[u8],
    ) -> Result<(), ArenaError> {
        let slot = self.resolve_slot_mut(handle)?;
        let end = offset
            .checked_add(data.len())
            .ok_or(ArenaError::OutOfBounds)?;
        let dst = slot
            .data
            .get_mut(offset..end)
            .ok_or(ArenaError::OutOfBounds)?;
        dst.copy_from_slice(data);
        Ok(())
    }

    /// Reads a little-endian `i64` at byte `offset` from `handle`.
    ///
    /// # Errors
    ///
    /// Returns [`ArenaError::InvalidHandle`] or [`ArenaError::UseAfterFree`] if
    /// `handle` is invalid or freed, or [`ArenaError::OutOfBounds`] if fewer
    /// than 8 bytes remain at `offset`.
    pub fn read_i64(&self, handle: ArenaHandle, offset: usize) -> Result<i64, ArenaError> {
        let slice = self.read_slice(handle, offset, 8)?;
        let bytes: [u8; 8] = slice.try_into().map_err(|_| ArenaError::OutOfBounds)?;
        Ok(i64::from_le_bytes(bytes))
    }

    /// Writes a little-endian `i64` at byte `offset` into `handle`.
    ///
    /// # Errors
    ///
    /// Returns [`ArenaError::InvalidHandle`] or [`ArenaError::UseAfterFree`] if
    /// `handle` is invalid or freed, or [`ArenaError::OutOfBounds`] if fewer
    /// than 8 bytes remain at `offset`.
    pub fn write_i64(
        &mut self,
        handle: ArenaHandle,
        offset: usize,
        val: i64,
    ) -> Result<(), ArenaError> {
        self.write_slice(handle, offset, &val.to_le_bytes())
    }

    /// Deallocates `handle`, zeroizing its backing storage if it is [`AllocKind::Secret`].
    ///
    /// # Errors
    ///
    /// Returns [`ArenaError::InvalidHandle`] if `handle` refers to an unknown or
    /// mismatched slot, or [`ArenaError::UseAfterFree`] if `handle` was already
    /// freed or superseded.
    pub fn dealloc(&mut self, handle: ArenaHandle) -> Result<(), ArenaError> {
        let idx = self.validate_handle_index(handle)?;
        let slot = self.slots.get_mut(idx).ok_or(ArenaError::InvalidHandle)?;
        let freed_len = slot.data.len();

        if slot.kind == AllocKind::Secret {
            zeroize_bytes(&mut slot.data);
            self.stats.secret_zeroizations = self.stats.secret_zeroizations.saturating_add(1);
        }
        slot.data.clear();
        slot.data.shrink_to_fit();
        slot.occupied = false;

        self.free_list.push(idx);
        self.stats.allocated_bytes = self.stats.allocated_bytes.saturating_sub(freed_len);
        self.stats.live_slots = self.stats.live_slots.saturating_sub(1);
        self.stats.total_frees = self.stats.total_frees.saturating_add(1);
        Ok(())
    }

    /// Releases all live allocations while preserving slot generations so all
    /// previously issued handles remain invalid (UAF/ABA protected).
    ///
    /// Every live [`AllocKind::Secret`] slot is zeroized before its buffer is freed.
    pub fn reset(&mut self) {
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if slot.occupied {
                if slot.kind == AllocKind::Secret {
                    zeroize_bytes(&mut slot.data);
                    self.stats.secret_zeroizations =
                        self.stats.secret_zeroizations.saturating_add(1);
                }
                slot.data.clear();
                slot.data.shrink_to_fit();
                slot.occupied = false;
                self.free_list.push(idx);
                self.stats.total_frees = self.stats.total_frees.saturating_add(1);
            }
        }
        self.stats.allocated_bytes = 0;
        self.stats.live_slots = 0;
    }

    fn validate_handle_index(&self, handle: ArenaHandle) -> Result<usize, ArenaError> {
        if handle.generation == 0 {
            return Err(ArenaError::InvalidHandle);
        }
        let idx = usize::try_from(handle.slot).map_err(|_| ArenaError::InvalidHandle)?;
        let slot = self.slots.get(idx).ok_or(ArenaError::InvalidHandle)?;

        if !slot.occupied {
            return if handle.generation <= slot.generation {
                Err(ArenaError::UseAfterFree)
            } else {
                Err(ArenaError::InvalidHandle)
            };
        }

        if handle.generation < slot.generation {
            return Err(ArenaError::UseAfterFree);
        }
        if handle.generation > slot.generation {
            return Err(ArenaError::InvalidHandle);
        }
        let expected_len = usize::try_from(handle.len).map_err(|_| ArenaError::InvalidHandle)?;
        if expected_len != slot.data.len() {
            return Err(ArenaError::InvalidHandle);
        }
        Ok(idx)
    }

    fn resolve_slot(&self, handle: ArenaHandle) -> Result<&Slot, ArenaError> {
        let idx = self.validate_handle_index(handle)?;
        self.slots.get(idx).ok_or(ArenaError::InvalidHandle)
    }

    fn resolve_slot_mut(&mut self, handle: ArenaHandle) -> Result<&mut Slot, ArenaError> {
        let idx = self.validate_handle_index(handle)?;
        self.slots.get_mut(idx).ok_or(ArenaError::InvalidHandle)
    }
}

impl Drop for GenerationalArena {
    fn drop(&mut self) {
        for slot in &mut self.slots {
            if slot.occupied && slot.kind == AllocKind::Secret {
                zeroize_bytes(&mut slot.data);
                self.stats.secret_zeroizations = self.stats.secret_zeroizations.saturating_add(1);
                debug_assert!(slot.data.iter().all(|&b| b == 0));
            }
        }
    }
}

/// Byte-by-byte zeroization with `black_box(&mut buf)` and a `SeqCst` compiler fence
/// to prevent dead-store elimination while complying with `#![forbid(unsafe_code)]`.
#[inline(never)]
fn zeroize_bytes(mut buf: &mut [u8]) {
    for byte in buf.iter_mut() {
        *byte = black_box(0u8);
    }
    black_box(&mut buf);
    compiler_fence(Ordering::SeqCst);
}
