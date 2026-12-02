// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Pooled `SecretArena` with active-CT-reader quiesce barrier and DSE-hardened
//! compiler-fence zeroization.

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering, compiler_fence};
use std::sync::{Arc, Mutex, MutexGuard};

/// Opaque handle to a secret slot inside `SecretArena`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SecretSlotId(pub usize);

/// Errors returned by `SecretArena`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretArenaError {
    ShuttingDown,
    PoolExhausted,
    InvalidSlot(SecretSlotId),
    ActiveCtReaders(usize),
    SecretTooLarge { len: usize, max: usize },
}

struct ArenaInner {
    slots: Vec<Vec<u8>>,
    in_use: Vec<bool>,
    slot_size: usize,
}

impl ArenaInner {
    fn zeroize_all_slots(&mut self) -> usize {
        let mut zeroed_bytes = 0usize;
        for buf in &mut self.slots {
            zeroed_bytes += buf.len();
            scrub_bytes(buf);
        }
        self.in_use.fill(false);
        compiler_fence(Ordering::SeqCst);
        zeroed_bytes
    }
}

impl Drop for ArenaInner {
    fn drop(&mut self) {
        let _ = self.zeroize_all_slots();
    }
}

/// Pooled secret memory arena preventing concurrent zeroization during active CT loops.
#[derive(Clone)]
pub struct SecretArena {
    inner: Arc<Mutex<ArenaInner>>,
    active_ct_readers: Arc<AtomicUsize>,
    shutting_down: Arc<AtomicBool>,
}

impl Drop for SecretArena {
    fn drop(&mut self) {
        if Arc::strong_count(&self.shutting_down) == 1 || Arc::strong_count(&self.inner) == 1 {
            self.shutting_down.store(true, Ordering::Release);
            if self.quiesce_and_zeroize_all().is_err() {
                // Force-scrub on final Drop even if a reader counter was never released
                // during unwinding or the mutex was previously poisoned.
                let mut guard = self.lock();
                let _ = guard.zeroize_all_slots();
            }
        }
    }
}

/// RAII read guard proving a constant-time loop is actively reading a secret slot.
pub struct CtReadGuard<'a> {
    arena: &'a SecretArena,
    slot: SecretSlotId,
}

impl CtReadGuard<'_> {
    /// Returns the [`SecretSlotId`] guarded by this read handle.
    pub fn slot(&self) -> SecretSlotId {
        self.slot
    }

    /// Copies up to `out.len()` bytes from the guarded secret slot into `out` and returns the byte count copied.
    ///
    /// # Errors
    /// Returns [`SecretArenaError::InvalidSlot`] if the guarded slot index is out of bounds.
    pub fn read_copy(&self, out: &mut [u8]) -> Result<usize, SecretArenaError> {
        let guard = self.arena.lock();
        let buf = guard
            .slots
            .get(self.slot.0)
            .ok_or(SecretArenaError::InvalidSlot(self.slot))?;
        let n = out.len().min(buf.len());
        if let (Some(dst), Some(src)) = (out.get_mut(..n), buf.get(..n)) {
            dst.copy_from_slice(src);
        }
        Ok(n)
    }
}

impl Drop for CtReadGuard<'_> {
    fn drop(&mut self) {
        self.arena.active_ct_readers.fetch_sub(1, Ordering::AcqRel);
    }
}

impl SecretArena {
    /// Creates a new [`SecretArena`] pre-allocating `capacity` zeroized slots of `slot_size` bytes each.
    pub fn new(capacity: usize, slot_size: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ArenaInner {
                slots: vec![vec![0u8; slot_size]; capacity],
                in_use: vec![false; capacity],
                slot_size,
            })),
            active_ct_readers: Arc::new(AtomicUsize::new(0)),
            shutting_down: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Acquire the inner arena lock, recovering poisoned state so secret zeroization
    /// can never be blocked by a prior panic on another thread.
    fn lock(&self) -> MutexGuard<'_, ArenaInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn ensure_quiesced(&self) -> Result<(), SecretArenaError> {
        let readers = self.active_readers();
        if readers > 0 {
            Err(SecretArenaError::ActiveCtReaders(readers))
        } else {
            Ok(())
        }
    }

    /// Returns the current number of active constant-time read guards.
    pub fn active_readers(&self) -> usize {
        self.active_ct_readers.load(Ordering::Acquire)
    }

    /// Returns `true` once arena shutdown and zeroization have been initiated.
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire)
    }

    /// Allocate a pooled slot and copy secret bytes into it; rejects secrets larger than `slot_size`.
    ///
    /// # Errors
    /// Returns [`SecretArenaError::ShuttingDown`] if the arena is shutting down,
    /// [`SecretArenaError::SecretTooLarge`] if `secret.len()` exceeds `slot_size`, or
    /// [`SecretArenaError::PoolExhausted`] if no free slot is available.
    pub fn alloc_secret(&self, secret: &[u8]) -> Result<SecretSlotId, SecretArenaError> {
        if self.is_shutting_down() {
            return Err(SecretArenaError::ShuttingDown);
        }
        let mut guard = self.lock();
        let slot_size = guard.slot_size;
        if secret.len() > slot_size {
            return Err(SecretArenaError::SecretTooLarge {
                len: secret.len(),
                max: slot_size,
            });
        }
        let idx = guard
            .in_use
            .iter()
            .position(|used| !*used)
            .ok_or(SecretArenaError::PoolExhausted)?;
        let slot_buf = guard
            .slots
            .get_mut(idx)
            .ok_or(SecretArenaError::InvalidSlot(SecretSlotId(idx)))?;
        scrub_bytes(slot_buf);
        let dst = slot_buf
            .get_mut(..secret.len())
            .ok_or(SecretArenaError::SecretTooLarge {
                len: secret.len(),
                max: slot_size,
            })?;
        dst.copy_from_slice(secret);
        if let Some(flag) = guard.in_use.get_mut(idx) {
            *flag = true;
        }
        Ok(SecretSlotId(idx))
    }

    /// Acquire a CT read guard; synchronized under the arena lock to prevent zeroization TOCTOU.
    ///
    /// # Errors
    /// Returns [`SecretArenaError::ShuttingDown`] if the arena is shutting down or
    /// [`SecretArenaError::InvalidSlot`] if `slot` is out of bounds.
    pub fn enter_ct_read(&self, slot: SecretSlotId) -> Result<CtReadGuard<'_>, SecretArenaError> {
        let guard = self.lock();
        if self.is_shutting_down() {
            return Err(SecretArenaError::ShuttingDown);
        }
        if slot.0 >= guard.slots.len() {
            return Err(SecretArenaError::InvalidSlot(slot));
        }
        self.active_ct_readers.fetch_add(1, Ordering::AcqRel);
        drop(guard);
        Ok(CtReadGuard { arena: self, slot })
    }

    /// Explicitly zeroize and release a single slot when no CT readers are active (TOCTOU-free).
    ///
    /// # Errors
    /// Returns [`SecretArenaError::ActiveCtReaders`] if any CT read guard is active or
    /// [`SecretArenaError::InvalidSlot`] if `slot` is out of bounds.
    pub fn zeroize_slot(&self, slot: SecretSlotId) -> Result<(), SecretArenaError> {
        let mut guard = self.lock();
        self.ensure_quiesced()?;
        let buf = guard
            .slots
            .get_mut(slot.0)
            .ok_or(SecretArenaError::InvalidSlot(slot))?;
        scrub_bytes(buf);
        if let Some(flag) = guard.in_use.get_mut(slot.0) {
            *flag = false;
        }
        Ok(())
    }

    /// Begin shutdown, enforce the CT-reader quiesce barrier under lock, and zeroize every slot.
    ///
    /// # Errors
    /// Returns [`SecretArenaError::ActiveCtReaders`] if any CT read guard is still active.
    pub fn quiesce_and_zeroize_all(&self) -> Result<usize, SecretArenaError> {
        self.shutting_down.store(true, Ordering::Release);
        let mut guard = self.lock();
        self.ensure_quiesced()?;
        Ok(guard.zeroize_all_slots())
    }

    /// Audit helper verifying every byte in every slot is `0x00`.
    pub fn all_bytes_zero(&self) -> bool {
        self.lock()
            .slots
            .iter()
            .all(|slot| slot.iter().all(|&b| b == 0))
    }
}

/// Scrubs every byte in `buf` with `0x00` using `core::hint::black_box` and a
/// `SeqCst` compiler fence to prevent Dead Store Elimination (DSE) under
/// `#![forbid(unsafe_code)]`.
#[inline(never)]
pub fn scrub_bytes(buf: &mut [u8]) {
    for byte in buf.iter_mut() {
        *byte = core::hint::black_box(0u8);
    }
    core::hint::black_box(buf);
    compiler_fence(Ordering::SeqCst);
}

/// Safe explicit byte-by-byte zeroization delegating to [`scrub_bytes`].
#[inline(never)]
pub fn zeroize_slice(slice: &mut [u8]) {
    scrub_bytes(slice);
}

#[cfg(test)]
#[path = "secret_arena_tests.rs"]
mod tests;
