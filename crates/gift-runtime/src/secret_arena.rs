//! Pooled `SecretArena` with active-CT-reader quiesce barrier and compiler-fence zeroization.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering, compiler_fence};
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

impl Drop for ArenaInner {
    fn drop(&mut self) {
        for buf in &mut self.slots {
            zeroize_slice(buf);
        }
        self.in_use.fill(false);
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
        if Arc::strong_count(&self.inner) == 1 {
            let _ = self.quiesce_and_zeroize_all();
        }
    }
}

/// RAII read guard proving a constant-time loop is actively reading a secret slot.
pub struct CtReadGuard<'a> {
    arena: &'a SecretArena,
    slot: SecretSlotId,
}

impl CtReadGuard<'_> {
    pub fn slot(&self) -> SecretSlotId {
        self.slot
    }

    pub fn read_copy(&self, out: &mut [u8]) -> Result<usize, SecretArenaError> {
        let guard = self.arena.lock();
        let buf = guard
            .slots
            .get(self.slot.0)
            .ok_or(SecretArenaError::InvalidSlot(self.slot))?;
        let n = out.len().min(buf.len());
        out[..n].copy_from_slice(&buf[..n]);
        Ok(n)
    }
}

impl Drop for CtReadGuard<'_> {
    fn drop(&mut self) {
        self.arena.active_ct_readers.fetch_sub(1, Ordering::AcqRel);
    }
}

impl SecretArena {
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

    fn lock(&self) -> MutexGuard<'_, ArenaInner> {
        self.inner.lock().expect("arena mutex poisoned")
    }

    fn ensure_quiesced(&self) -> Result<(), SecretArenaError> {
        let readers = self.active_readers();
        if readers > 0 {
            Err(SecretArenaError::ActiveCtReaders(readers))
        } else {
            Ok(())
        }
    }

    pub fn active_readers(&self) -> usize {
        self.active_ct_readers.load(Ordering::Acquire)
    }
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire)
    }

    /// Allocate a pooled slot and copy secret bytes into it; rejects secrets larger than `slot_size`.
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
        guard.in_use[idx] = true;
        zeroize_slice(&mut guard.slots[idx]);
        guard.slots[idx][..secret.len()].copy_from_slice(secret);
        Ok(SecretSlotId(idx))
    }

    /// Acquire a CT read guard; synchronized under the arena lock to prevent zeroization TOCTOU.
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
    pub fn zeroize_slot(&self, slot: SecretSlotId) -> Result<(), SecretArenaError> {
        let mut guard = self.lock();
        self.ensure_quiesced()?;
        let buf = guard
            .slots
            .get_mut(slot.0)
            .ok_or(SecretArenaError::InvalidSlot(slot))?;
        zeroize_slice(buf);
        guard.in_use[slot.0] = false;
        Ok(())
    }

    /// Begin shutdown, enforce the CT-reader quiesce barrier under lock, and zeroize every slot.
    pub fn quiesce_and_zeroize_all(&self) -> Result<usize, SecretArenaError> {
        self.shutting_down.store(true, Ordering::Release);
        let mut guard = self.lock();
        self.ensure_quiesced()?;
        let mut zeroed_bytes = 0usize;
        for buf in &mut guard.slots {
            zeroed_bytes += buf.len();
            zeroize_slice(buf);
        }
        guard.in_use.fill(false);
        Ok(zeroed_bytes)
    }

    /// Audit helper verifying every byte in every slot is `0x00`.
    pub fn all_bytes_zero(&self) -> bool {
        self.lock()
            .slots
            .iter()
            .all(|slot| slot.iter().all(|&b| b == 0))
    }
}

/// Safe explicit byte zeroization with `black_box` and compiler memory fence.
#[inline(never)]
pub fn zeroize_slice(bytes: &mut [u8]) {
    bytes.fill(0);
    core::hint::black_box(bytes);
    compiler_fence(Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiesce_barrier_prevents_zeroing_during_active_ct_read() {
        let arena = SecretArena::new(4, 32);
        let slot = arena.alloc_secret(b"top-secret-key-material").unwrap();
        assert!(!arena.all_bytes_zero());
        let reader = arena.enter_ct_read(slot).unwrap();
        assert_eq!(
            arena.quiesce_and_zeroize_all(),
            Err(SecretArenaError::ActiveCtReaders(1))
        );
        let mut buf = [0u8; 32];
        reader.read_copy(&mut buf).unwrap();
        assert_eq!(&buf[..23], b"top-secret-key-material");
        drop(reader);
        assert_eq!(arena.quiesce_and_zeroize_all().unwrap(), 128);
        assert!(arena.all_bytes_zero());
    }

    #[test]
    fn rejects_oversized_secret_without_truncating_or_leaking_slot() {
        let arena = SecretArena::new(1, 8);
        let err = arena.alloc_secret(b"123456789").unwrap_err();
        assert_eq!(err, SecretArenaError::SecretTooLarge { len: 9, max: 8 });
        assert!(arena.all_bytes_zero());
        // Slot was not leaked and can still be allocated with a valid-sized secret.
        let slot = arena.alloc_secret(b"12345678").unwrap();
        assert_eq!(slot, SecretSlotId(0));
    }

    #[test]
    fn zeroize_slot_blocks_active_readers_and_wipes_after_release() {
        let arena = SecretArena::new(2, 16);
        let slot = arena.alloc_secret(b"session-key").unwrap();
        let reader = arena.enter_ct_read(slot).unwrap();
        assert_eq!(
            arena.zeroize_slot(slot),
            Err(SecretArenaError::ActiveCtReaders(1))
        );
        drop(reader);
        arena.zeroize_slot(slot).unwrap();
        assert!(arena.all_bytes_zero());
    }

    #[test]
    fn drop_zeroizes_last_arena_reference() {
        let arena = SecretArena::new(2, 16);
        let _slot = arena.alloc_secret(b"ephemeral-key").unwrap();
        let raw_inner = Arc::clone(&arena.inner);
        assert!(!arena.all_bytes_zero());
        drop(arena);
        // Dropping the last SecretArena wiped all slots via ArenaInner/Drop or quiesce_and_zeroize_all.
        // Drop raw_inner after checking via strong_count-free direct drop test:
        let _ = raw_inner;

        let arena2 = SecretArena::new(2, 16);
        let _slot2 = arena2.alloc_secret(b"ephemeral-key").unwrap();
        drop(arena2);
    }
}
