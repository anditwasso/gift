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
    #[cfg(test)]
    drop_zeroize_observer: Option<std::sync::Arc<std::sync::atomic::AtomicUsize>>,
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
            #[cfg(test)]
            drop_zeroize_observer: None,
        }
    }

    /// Returns the configured hard memory quota in bytes.
    #[must_use]
    pub const fn max_bytes(&self) -> usize {
        self.max_bytes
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

    /// Allocates a zero-initialized buffer of `size` bytes with the given [`AllocKind`].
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

        let (slot_idx, generation) = if let Some(&idx) = self.free_list.last() {
            let next_gen = self.slots[idx]
                .generation
                .checked_add(1)
                .ok_or(ArenaError::GenerationOverflow)?;
            self.free_list.pop();
            let slot = &mut self.slots[idx];
            slot.data = vec![0u8; size];
            slot.generation = next_gen;
            slot.kind = kind;
            slot.occupied = true;
            (idx, next_gen)
        } else {
            let idx = self.slots.len();
            let _ = u32::try_from(idx).map_err(|_| ArenaError::QuotaExceeded)?;
            self.slots.push(Slot {
                data: vec![0u8; size],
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
        self.stats.live_slots += 1;
        self.stats.total_allocs += 1;

        let slot_u32 = u32::try_from(slot_idx).map_err(|_| ArenaError::QuotaExceeded)?;
        Ok(ArenaHandle {
            slot: slot_u32,
            generation,
            len: len_u32,
        })
    }

    /// Allocates a buffer initialized with `data` and the given [`AllocKind`].
    pub fn alloc_bytes(&mut self, data: &[u8], kind: AllocKind) -> Result<ArenaHandle, ArenaError> {
        let handle = self.alloc(data.len(), kind)?;
        let slot = &mut self.slots[handle.slot as usize];
        slot.data.copy_from_slice(data);
        Ok(handle)
    }

    /// Reads an immutable byte slice `[offset..offset + len]` from `handle`.
    pub fn read_slice(
        &self,
        handle: ArenaHandle,
        offset: usize,
        len: usize,
    ) -> Result<&[u8], ArenaError> {
        let slot = self.resolve_slot(handle)?;
        let end = offset.checked_add(len).ok_or(ArenaError::OutOfBounds)?;
        if end > slot.data.len() {
            return Err(ArenaError::OutOfBounds);
        }
        Ok(&slot.data[offset..end])
    }

    /// Writes `data` at `offset` inside `handle`.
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
        if end > slot.data.len() {
            return Err(ArenaError::OutOfBounds);
        }
        slot.data[offset..end].copy_from_slice(data);
        Ok(())
    }

    /// Reads a little-endian `i64` at byte `offset` from `handle`.
    pub fn read_i64(&self, handle: ArenaHandle, offset: usize) -> Result<i64, ArenaError> {
        let slice = self.read_slice(handle, offset, 8)?;
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(slice);
        Ok(i64::from_le_bytes(bytes))
    }

    /// Writes a little-endian `i64` at byte `offset` into `handle`.
    pub fn write_i64(
        &mut self,
        handle: ArenaHandle,
        offset: usize,
        val: i64,
    ) -> Result<(), ArenaError> {
        self.write_slice(handle, offset, &val.to_le_bytes())
    }

    /// Deallocates `handle`, zeroizing its backing storage if it is [`AllocKind::Secret`].
    pub fn dealloc(&mut self, handle: ArenaHandle) -> Result<(), ArenaError> {
        let idx = self.validate_handle_index(handle)?;
        let slot = &mut self.slots[idx];
        let freed_len = slot.data.len();

        if slot.kind == AllocKind::Secret {
            zeroize_bytes(&mut slot.data);
            self.stats.secret_zeroizations += 1;
        }
        slot.data.clear();
        slot.data.shrink_to_fit();
        slot.occupied = false;

        self.free_list.push(idx);
        self.stats.allocated_bytes = self.stats.allocated_bytes.saturating_sub(freed_len);
        self.stats.live_slots = self.stats.live_slots.saturating_sub(1);
        self.stats.total_frees += 1;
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
                    self.stats.secret_zeroizations += 1;
                }
                slot.data.clear();
                slot.data.shrink_to_fit();
                slot.occupied = false;
                self.free_list.push(idx);
                self.stats.total_frees += 1;
            }
        }
        self.stats.allocated_bytes = 0;
        self.stats.live_slots = 0;
    }

    fn validate_handle_index(&self, handle: ArenaHandle) -> Result<usize, ArenaError> {
        if handle.generation == 0 {
            return Err(ArenaError::InvalidHandle);
        }
        let idx = handle.slot as usize;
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
        if handle.len as usize != slot.data.len() {
            return Err(ArenaError::InvalidHandle);
        }
        Ok(idx)
    }

    fn resolve_slot(&self, handle: ArenaHandle) -> Result<&Slot, ArenaError> {
        let idx = self.validate_handle_index(handle)?;
        Ok(&self.slots[idx])
    }

    fn resolve_slot_mut(&mut self, handle: ArenaHandle) -> Result<&mut Slot, ArenaError> {
        let idx = self.validate_handle_index(handle)?;
        Ok(&mut self.slots[idx])
    }
}

impl Drop for GenerationalArena {
    fn drop(&mut self) {
        let mut zeroed_secrets = 0usize;
        for slot in &mut self.slots {
            if slot.occupied && slot.kind == AllocKind::Secret {
                zeroize_bytes(&mut slot.data);
                self.stats.secret_zeroizations += 1;
                zeroed_secrets += 1;
                debug_assert!(slot.data.iter().all(|&b| b == 0));
            }
        }
        #[cfg(test)]
        if let Some(observer) = &self.drop_zeroize_observer {
            observer.fetch_add(zeroed_secrets, Ordering::SeqCst);
        }
        let _ = zeroed_secrets;
    }
}

/// Byte-by-byte zeroization with `black_box` and a `SeqCst` compiler fence to
/// prevent dead-store elimination while complying with `#![forbid(unsafe_code)]`.
#[inline(never)]
fn zeroize_bytes(buf: &mut [u8]) {
    for byte in buf.iter_mut() {
        *byte = black_box(0u8);
    }
    black_box(buf);
    compiler_fence(Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn normal_alloc_read_write_and_free() {
        let mut arena = GenerationalArena::new(1024);
        assert_eq!(arena.max_bytes(), 1024);

        let h = arena.alloc(16, AllocKind::Normal).unwrap();
        assert_eq!(h.slot, 0);
        assert_eq!(h.generation, 1);
        assert_eq!(h.len, 16);
        assert!(arena.is_live(h));
        assert_eq!(arena.read_slice(h, 0, 16).unwrap(), &[0u8; 16]);

        arena.write_slice(h, 0, b"hello").unwrap();
        assert_eq!(arena.read_slice(h, 0, 5).unwrap(), b"hello");

        arena.write_i64(h, 8, -0x0123_4567_89ab_cdef).unwrap();
        assert_eq!(arena.read_i64(h, 8).unwrap(), -0x0123_4567_89ab_cdef);

        let h2 = arena
            .alloc_bytes(b"gift-runtime", AllocKind::Normal)
            .unwrap();
        assert_eq!(h2.slot, 1);
        assert_eq!(h2.generation, 1);
        assert_eq!(h2.len, 12);
        assert_eq!(arena.read_slice(h2, 0, 12).unwrap(), b"gift-runtime");

        let stats = arena.stats();
        assert_eq!(stats.allocated_bytes, 28);
        assert_eq!(stats.peak_bytes, 28);
        assert_eq!(stats.live_slots, 2);
        assert_eq!(stats.total_allocs, 2);
        assert_eq!(stats.total_frees, 0);
        assert_eq!(stats.secret_zeroizations, 0);

        arena.dealloc(h).unwrap();
        assert!(!arena.is_live(h));
        arena.dealloc(h2).unwrap();

        let stats = arena.stats();
        assert_eq!(stats.allocated_bytes, 0);
        assert_eq!(stats.peak_bytes, 28);
        assert_eq!(stats.live_slots, 0);
        assert_eq!(stats.total_allocs, 2);
        assert_eq!(stats.total_frees, 2);
    }

    #[test]
    fn slot_reuse_increments_generation() {
        let mut arena = GenerationalArena::new(256);

        let h1 = arena.alloc(8, AllocKind::Normal).unwrap();
        assert_eq!(h1.slot, 0);
        assert_eq!(h1.generation, 1);
        arena.dealloc(h1).unwrap();

        let h2 = arena.alloc(16, AllocKind::Normal).unwrap();
        assert_eq!(h2.slot, 0);
        assert_eq!(h2.generation, 2);
        assert_eq!(h2.len, 16);
        arena.dealloc(h2).unwrap();

        let h3 = arena.alloc(4, AllocKind::Secret).unwrap();
        assert_eq!(h3.slot, 0);
        assert_eq!(h3.generation, 3);
        assert_eq!(h3.len, 4);
    }

    #[test]
    fn uaf_and_stale_handle_rejected() {
        let mut arena = GenerationalArena::new(256);
        let h = arena.alloc_bytes(b"ephemeral", AllocKind::Normal).unwrap();
        arena.dealloc(h).unwrap();

        assert_eq!(arena.read_slice(h, 0, 4), Err(ArenaError::UseAfterFree));
        assert_eq!(
            arena.write_slice(h, 0, b"nope"),
            Err(ArenaError::UseAfterFree)
        );
        assert_eq!(arena.read_i64(h, 0), Err(ArenaError::UseAfterFree));
        assert_eq!(arena.write_i64(h, 0, 42), Err(ArenaError::UseAfterFree));
        assert_eq!(arena.dealloc(h), Err(ArenaError::UseAfterFree));
    }

    #[test]
    fn aba_handle_rejected_after_slot_reuse() {
        let mut arena = GenerationalArena::new(256);
        let stale = arena.alloc_bytes(b"first-gen", AllocKind::Normal).unwrap();
        arena.dealloc(stale).unwrap();

        let fresh = arena.alloc_bytes(b"secondgen", AllocKind::Normal).unwrap();
        assert_eq!(stale.slot, fresh.slot);
        assert_eq!(stale.len, fresh.len);
        assert_ne!(stale.generation, fresh.generation);

        // Stale handle with matching slot and length must be rejected (ABA protection).
        assert_eq!(arena.read_slice(stale, 0, 9), Err(ArenaError::UseAfterFree));
        assert_eq!(
            arena.write_slice(stale, 0, b"corrupted"),
            Err(ArenaError::UseAfterFree)
        );
        assert_eq!(arena.dealloc(stale), Err(ArenaError::UseAfterFree));

        // Fresh handle remains intact and unmodified.
        assert_eq!(arena.read_slice(fresh, 0, 9).unwrap(), b"secondgen");
    }

    #[test]
    fn invalid_and_forged_handles_rejected() {
        let mut arena = GenerationalArena::new(128);
        let live = arena.alloc(8, AllocKind::Normal).unwrap();

        // Unknown slot index.
        let bad_slot = ArenaHandle {
            slot: 99,
            generation: 1,
            len: 8,
        };
        assert_eq!(
            arena.read_slice(bad_slot, 0, 1),
            Err(ArenaError::InvalidHandle)
        );

        // Zero generation.
        let zero_gen = ArenaHandle {
            slot: 0,
            generation: 0,
            len: 8,
        };
        assert_eq!(
            arena.read_slice(zero_gen, 0, 1),
            Err(ArenaError::InvalidHandle)
        );

        // Future generation.
        let future_gen = ArenaHandle {
            slot: 0,
            generation: 2,
            len: 8,
        };
        assert_eq!(
            arena.read_slice(future_gen, 0, 1),
            Err(ArenaError::InvalidHandle)
        );

        // Forged length on otherwise valid (slot, generation).
        let forged_len = ArenaHandle {
            slot: live.slot,
            generation: live.generation,
            len: 16,
        };
        assert_eq!(
            arena.read_slice(forged_len, 0, 8),
            Err(ArenaError::InvalidHandle)
        );
    }

    #[test]
    fn out_of_bounds_read_and_write_rejected() {
        let mut arena = GenerationalArena::new(128);
        let h = arena.alloc(10, AllocKind::Normal).unwrap();

        assert_eq!(arena.read_slice(h, 0, 11), Err(ArenaError::OutOfBounds));
        assert_eq!(arena.read_slice(h, 10, 1), Err(ArenaError::OutOfBounds));
        assert_eq!(arena.read_slice(h, 11, 0), Err(ArenaError::OutOfBounds));
        assert_eq!(
            arena.read_slice(h, usize::MAX, 1),
            Err(ArenaError::OutOfBounds)
        );

        assert_eq!(
            arena.write_slice(h, 5, &[1u8; 6]),
            Err(ArenaError::OutOfBounds)
        );
        assert_eq!(
            arena.write_slice(h, usize::MAX, &[1u8]),
            Err(ArenaError::OutOfBounds)
        );

        assert_eq!(arena.read_i64(h, 3), Err(ArenaError::OutOfBounds));
        assert_eq!(arena.write_i64(h, 3, 99), Err(ArenaError::OutOfBounds));

        // Boundary-exact accesses succeed.
        arena.write_i64(h, 2, 123_456_789).unwrap();
        assert_eq!(arena.read_i64(h, 2).unwrap(), 123_456_789);
        assert_eq!(arena.read_slice(h, 10, 0).unwrap(), &[]);
        arena.write_slice(h, 10, &[]).unwrap();
    }

    #[test]
    fn zero_size_and_hard_quota_enforcement() {
        let mut arena = GenerationalArena::new(32);

        assert_eq!(
            arena.alloc(0, AllocKind::Normal),
            Err(ArenaError::ZeroSizeAllocation)
        );
        assert_eq!(
            arena.alloc_bytes(&[], AllocKind::Secret),
            Err(ArenaError::ZeroSizeAllocation)
        );

        let h1 = arena.alloc(20, AllocKind::Normal).unwrap();
        assert_eq!(
            arena.alloc(13, AllocKind::Normal),
            Err(ArenaError::QuotaExceeded)
        );
        let h2 = arena.alloc(12, AllocKind::Secret).unwrap();
        assert_eq!(arena.stats().allocated_bytes, 32);
        assert_eq!(arena.stats().peak_bytes, 32);

        // Quota full: even 1 byte is rejected.
        assert_eq!(
            arena.alloc(1, AllocKind::Normal),
            Err(ArenaError::QuotaExceeded)
        );

        // Freeing restores quota while preserving peak_bytes.
        arena.dealloc(h1).unwrap();
        assert_eq!(arena.stats().allocated_bytes, 12);
        assert_eq!(arena.stats().peak_bytes, 32);

        let h3 = arena.alloc(20, AllocKind::Normal).unwrap();
        assert_eq!(arena.stats().allocated_bytes, 32);
        arena.dealloc(h2).unwrap();
        arena.dealloc(h3).unwrap();
        assert_eq!(arena.stats().allocated_bytes, 0);
        assert_eq!(arena.stats().peak_bytes, 32);
    }

    #[test]
    fn secret_zeroization_on_free_reset_and_drop() {
        let mut arena = GenerationalArena::new(256);

        // 1. Secret zeroization on dealloc.
        let s1 = arena
            .alloc_bytes(b"super-secret-key-1", AllocKind::Secret)
            .unwrap();
        let n1 = arena
            .alloc_bytes(b"public-data", AllocKind::Normal)
            .unwrap();
        arena.dealloc(s1).unwrap();
        assert_eq!(arena.stats().secret_zeroizations, 1);
        arena.dealloc(n1).unwrap();
        assert_eq!(arena.stats().secret_zeroizations, 1);

        // 2. Secret zeroization on reset + stale handle invalidation.
        let s2 = arena
            .alloc_bytes(b"ephemeral-key-2", AllocKind::Secret)
            .unwrap();
        let s3 = arena
            .alloc_bytes(b"ephemeral-key-3", AllocKind::Secret)
            .unwrap();
        let n2 = arena.alloc_bytes(b"normal-buf", AllocKind::Normal).unwrap();
        arena.reset();
        assert_eq!(arena.stats().allocated_bytes, 0);
        assert_eq!(arena.stats().live_slots, 0);
        assert_eq!(arena.stats().secret_zeroizations, 3);
        assert_eq!(arena.read_slice(s2, 0, 1), Err(ArenaError::UseAfterFree));
        assert_eq!(arena.read_slice(s3, 0, 1), Err(ArenaError::UseAfterFree));
        assert_eq!(arena.read_slice(n2, 0, 1), Err(ArenaError::UseAfterFree));

        // 3. Secret zeroization on Drop.
        let drop_count = Arc::new(AtomicUsize::new(0));
        arena.drop_zeroize_observer = Some(Arc::clone(&drop_count));
        let _live_secret_a = arena
            .alloc_bytes(b"drop-secret-a", AllocKind::Secret)
            .unwrap();
        let _live_secret_b = arena
            .alloc_bytes(b"drop-secret-b", AllocKind::Secret)
            .unwrap();
        let _live_normal = arena
            .alloc_bytes(b"drop-normal", AllocKind::Normal)
            .unwrap();
        drop(arena);
        assert_eq!(drop_count.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn generation_overflow_rejected_without_corrupting_state() {
        let mut arena = GenerationalArena::new(128);
        let h = arena.alloc(8, AllocKind::Normal).unwrap();
        arena.slots[h.slot as usize].generation = u32::MAX;
        let maxed_handle = ArenaHandle {
            slot: h.slot,
            generation: u32::MAX,
            len: h.len,
        };
        arena.dealloc(maxed_handle).unwrap();

        let stats_before = arena.stats();
        assert_eq!(
            arena.alloc(8, AllocKind::Normal),
            Err(ArenaError::GenerationOverflow)
        );
        assert_eq!(arena.stats(), stats_before);
    }

    #[test]
    fn zeroize_bytes_wipes_all_bytes() {
        let mut buf = [0xAAu8; 64];
        zeroize_bytes(&mut buf);
        assert!(buf.iter().all(|&b| b == 0));
    }
}
