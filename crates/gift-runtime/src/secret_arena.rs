//! Pooled `SecretArena` with active-CT-reader quiesce barrier and compiler-fence zeroization.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering, compiler_fence};
use std::sync::{Arc, Mutex};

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
}

struct ArenaInner {
    slots: Vec<Vec<u8>>,
    in_use: Vec<bool>,
    slot_size: usize,
}

/// Pooled secret memory arena preventing concurrent zeroization during active CT loops.
#[derive(Clone)]
pub struct SecretArena {
    inner: Arc<Mutex<ArenaInner>>,
    active_ct_readers: Arc<AtomicUsize>,
    shutting_down: Arc<AtomicBool>,
}

/// RAII read guard proving a constant-time loop is actively reading a secret slot.
pub struct CtReadGuard<'a> {
    arena: &'a SecretArena,
    slot: SecretSlotId,
}

impl<'a> CtReadGuard<'a> {
    pub fn slot(&self) -> SecretSlotId {
        self.slot
    }

    pub fn read_copy(&self, out: &mut [u8]) -> Result<usize, SecretArenaError> {
        let guard = self.arena.inner.lock().expect("arena mutex poisoned");
        let Some(buf) = guard.slots.get(self.slot.0) else {
            return Err(SecretArenaError::InvalidSlot(self.slot));
        };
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
        let slots = (0..capacity).map(|_| vec![0u8; slot_size]).collect();
        let in_use = vec![false; capacity];
        Self {
            inner: Arc::new(Mutex::new(ArenaInner {
                slots,
                in_use,
                slot_size,
            })),
            active_ct_readers: Arc::new(AtomicUsize::new(0)),
            shutting_down: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn active_readers(&self) -> usize {
        self.active_ct_readers.load(Ordering::Acquire)
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire)
    }

    /// Allocate a pooled slot and copy secret bytes into it.
    pub fn alloc_secret(&self, secret: &[u8]) -> Result<SecretSlotId, SecretArenaError> {
        if self.is_shutting_down() {
            return Err(SecretArenaError::ShuttingDown);
        }
        let mut guard = self.inner.lock().expect("arena mutex poisoned");
        let slot_size = guard.slot_size;
        let idx = guard
            .in_use
            .iter()
            .position(|used| !*used)
            .ok_or(SecretArenaError::PoolExhausted)?;
        guard.in_use[idx] = true;
        zeroize_slice(&mut guard.slots[idx]);
        let n = secret.len().min(slot_size);
        guard.slots[idx][..n].copy_from_slice(&secret[..n]);
        Ok(SecretSlotId(idx))
    }

    /// Acquire a CT read guard; blocks new readers once shutdown begins.
    pub fn enter_ct_read(&self, slot: SecretSlotId) -> Result<CtReadGuard<'_>, SecretArenaError> {
        if self.is_shutting_down() {
            return Err(SecretArenaError::ShuttingDown);
        }
        self.active_ct_readers.fetch_add(1, Ordering::AcqRel);
        if self.is_shutting_down() {
            self.active_ct_readers.fetch_sub(1, Ordering::AcqRel);
            return Err(SecretArenaError::ShuttingDown);
        }
        Ok(CtReadGuard { arena: self, slot })
    }

    /// Explicitly zeroize and release a single slot when no CT readers are active.
    pub fn zeroize_slot(&self, slot: SecretSlotId) -> Result<(), SecretArenaError> {
        let readers = self.active_readers();
        if readers > 0 {
            return Err(SecretArenaError::ActiveCtReaders(readers));
        }
        let mut guard = self.inner.lock().expect("arena mutex poisoned");
        let Some(buf) = guard.slots.get_mut(slot.0) else {
            return Err(SecretArenaError::InvalidSlot(slot));
        };
        zeroize_slice(buf);
        guard.in_use[slot.0] = false;
        Ok(())
    }

    /// Begin shutdown, enforce the CT-reader quiesce barrier, and zeroize every slot.
    pub fn quiesce_and_zeroize_all(&self) -> Result<usize, SecretArenaError> {
        self.shutting_down.store(true, Ordering::Release);
        let readers = self.active_readers();
        if readers > 0 {
            return Err(SecretArenaError::ActiveCtReaders(readers));
        }
        let mut guard = self.inner.lock().expect("arena mutex poisoned");
        let mut zeroed_bytes = 0usize;
        for buf in &mut guard.slots {
            zeroed_bytes += buf.len();
            zeroize_slice(buf);
        }
        for used in &mut guard.in_use {
            *used = false;
        }
        Ok(zeroed_bytes)
    }

    /// Audit helper verifying every byte in every slot is `0x00`.
    pub fn all_bytes_zero(&self) -> bool {
        let guard = self.inner.lock().expect("arena mutex poisoned");
        guard
            .slots
            .iter()
            .all(|slot| slot.iter().all(|&b| b == 0))
    }
}

/// Safe explicit byte zeroization with compiler memory fence.
#[inline(never)]
pub fn zeroize_slice(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        *b = 0;
    }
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
        // While CT reader is active, quiesce_and_zeroize_all MUST refuse to race-zero
        assert_eq!(
            arena.quiesce_and_zeroize_all(),
            Err(SecretArenaError::ActiveCtReaders(1))
        );
        let mut buf = [0u8; 32];
        reader.read_copy(&mut buf).unwrap();
        assert_eq!(&buf[..23], b"top-secret-key-material");
        drop(reader);

        // After CT reader exits, quiesce succeeds and all bytes are 0x00
        let cleared = arena.quiesce_and_zeroize_all().unwrap();
        assert_eq!(cleared, 128);
        assert!(arena.all_bytes_zero());
    }
}
