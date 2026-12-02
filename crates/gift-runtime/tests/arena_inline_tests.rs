// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Integration unit tests for `gift_runtime::arena`.

use gift_runtime::arena::*;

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
}

#[test]
fn arena_error_display_messages_are_non_empty() {
    let errors = [
        ArenaError::QuotaExceeded,
        ArenaError::InvalidHandle,
        ArenaError::UseAfterFree,
        ArenaError::OutOfBounds,
        ArenaError::ZeroSizeAllocation,
        ArenaError::GenerationOverflow,
    ];
    for err in errors {
        assert!(!err.to_string().is_empty());
    }
}
