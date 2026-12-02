// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `secret_arena`.

use super::*;

#[test]
fn scrub_bytes_wipes_entire_buffer() {
    let mut empty = [];
    scrub_bytes(&mut empty);

    let mut key = [0xA5u8; 64];
    scrub_bytes(&mut key);
    assert!(key.iter().all(|&b| b == 0));

    let mut slice_buf = vec![0xFFu8; 19];
    zeroize_slice(&mut slice_buf);
    assert!(slice_buf.iter().all(|&b| b == 0));
}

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
fn explicit_zeroize_slot_scrubs_target_without_clobbering_live_sibling() {
    let arena = SecretArena::new(2, 16);
    let slot_a = arena.alloc_secret(b"secret-alpha").unwrap();
    let slot_b = arena.alloc_secret(b"secret-beta!").unwrap();

    arena.zeroize_slot(slot_a).unwrap();
    {
        let guard = arena.lock();
        assert!(guard.slots[slot_a.0].iter().all(|&b| b == 0));
        assert!(!guard.in_use[slot_a.0]);
        assert_eq!(&guard.slots[slot_b.0][..12], b"secret-beta!");
        assert!(guard.in_use[slot_b.0]);
    }

    arena.zeroize_slot(slot_b).unwrap();
    assert!(arena.all_bytes_zero());
}

#[test]
fn quiesce_and_zeroize_all_scrubs_all_slots_and_blocks_new_allocs() {
    let arena = SecretArena::new(3, 24);
    let _s0 = arena.alloc_secret(b"first-secret").unwrap();
    let _s1 = arena.alloc_secret(b"second-secret").unwrap();
    let _s2 = arena.alloc_secret(b"third-secret").unwrap();
    assert!(!arena.all_bytes_zero());

    assert_eq!(arena.quiesce_and_zeroize_all().unwrap(), 72);
    assert!(arena.is_shutting_down());
    assert!(arena.all_bytes_zero());
    assert_eq!(
        arena.alloc_secret(b"late-secret"),
        Err(SecretArenaError::ShuttingDown)
    );
}

#[test]
fn poisoned_mutex_never_blocks_zeroization() {
    let arena = SecretArena::new(2, 16);
    let _slot = arena.alloc_secret(b"poison-key").unwrap();
    let inner_clone = Arc::clone(&arena.inner);
    let handle = std::thread::spawn(move || {
        let _guard = inner_clone.lock().unwrap();
        panic!("intentional poison");
    });
    assert!(handle.join().is_err());
    assert!(arena.inner.is_poisoned());
    assert_eq!(arena.quiesce_and_zeroize_all().unwrap(), 32);
    assert!(arena.all_bytes_zero());
}

#[test]
fn drop_zeroizes_last_arena_reference() {
    let arena = SecretArena::new(2, 16);
    let _slot = arena.alloc_secret(b"ephemeral-key").unwrap();
    let raw_inner = Arc::clone(&arena.inner);
    assert!(!arena.all_bytes_zero());

    // Dropping a non-final clone must leave the live arena intact.
    let clone = arena.clone();
    drop(clone);
    assert!(!arena.all_bytes_zero());

    // Dropping the last SecretArena handle must scrub every backing slot.
    drop(arena);
    let guard = raw_inner.lock().unwrap();
    assert!(guard.slots.iter().all(|s| s.iter().all(|&b| b == 0)));
    assert!(guard.in_use.iter().all(|&used| !used));
}

#[test]
fn drop_force_scrubs_even_with_unreleased_reader_counter() {
    let arena = SecretArena::new(2, 16);
    let _slot = arena.alloc_secret(b"unwound-secret").unwrap();
    let raw_inner = Arc::clone(&arena.inner);
    // Simulate a leaked active CT reader count before final Drop.
    arena.active_ct_readers.store(1, Ordering::Release);

    drop(arena);
    let guard = raw_inner.lock().unwrap();
    assert!(guard.slots.iter().all(|s| s.iter().all(|&b| b == 0)));
    assert!(guard.in_use.iter().all(|&used| !used));
}
