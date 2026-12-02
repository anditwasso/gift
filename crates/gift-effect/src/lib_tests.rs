// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-effect`.

use super::*;

#[test]
fn outcome4_strict_precedence_order() {
    assert!(Outcome4Tag::Halt > Outcome4Tag::Cancel);
    assert!(Outcome4Tag::Cancel > Outcome4Tag::Fail);
    assert!(Outcome4Tag::Fail > Outcome4Tag::Ok);

    let all = [
        Outcome4Tag::Ok,
        Outcome4Tag::Fail,
        Outcome4Tag::Cancel,
        Outcome4Tag::Halt,
    ];
    for &a in &all {
        assert_eq!(merge_outcomes(a, a), a);
        assert_eq!(merge_outcomes(a, Outcome4Tag::Ok), a);
        assert_eq!(merge_outcomes(a, Outcome4Tag::Halt), Outcome4Tag::Halt);
        for &b in &all {
            assert_eq!(merge_outcomes(a, b), merge_outcomes(b, a));
        }
    }

    assert_eq!(
        merge_all_outcomes(&[Outcome4Tag::Ok, Outcome4Tag::Fail, Outcome4Tag::Cancel]),
        Outcome4Tag::Cancel
    );
    assert_eq!(merge_all_outcomes(&[]), Outcome4Tag::Ok);
}

#[test]
fn suppressed_cleanup_ring_4_wraparound_preserves_highest() {
    let mut ring: SuppressedCleanupRing<4> = SuppressedCleanupRing::new();
    assert_eq!(ring.capacity(), 4);
    assert!(ring.is_empty());

    ring.push(SuppressedCleanupEntry {
        tag: Outcome4Tag::Halt,
        cleanup_id: 1,
        code: 100,
    });
    for id in 2..=6 {
        ring.push(SuppressedCleanupEntry {
            tag: Outcome4Tag::Fail,
            cleanup_id: id,
            code: id * 10,
        });
    }

    assert_eq!(ring.len(), 4);
    assert_eq!(ring.total_recorded(), 6);
    assert_eq!(ring.overflow_count(), 2);
    // Even though entry #1 (Halt) was evicted from the 4-slot ring, highest_suppressed keeps Halt.
    assert_eq!(ring.highest_suppressed(), Outcome4Tag::Halt);

    let ids: Vec<u32> = ring
        .entries_oldest_first()
        .into_iter()
        .map(|e| e.cleanup_id)
        .collect();
    assert_eq!(ids, vec![3, 4, 5, 6]);
}

#[test]
fn buf_lease_state_machine() {
    let s0 = BufLeaseState::Owned;
    assert!(s0.is_accessible());

    let s1 = s0.submit(42).expect("Owned -> InFlight");
    assert_eq!(s1, BufLeaseState::InFlight { op_id: 42 });
    assert!(!s1.is_accessible());
    assert!(s1.submit(43).is_err());

    assert_eq!(
        s1.complete(99),
        Err(BufLeaseError::OpIdMismatch {
            expected: 42,
            got: 99,
        })
    );

    let s2 = s1.complete(42).expect("InFlight -> Returned");
    assert_eq!(s2, BufLeaseState::Returned);
    assert!(s2.is_accessible());

    let s3 = s2.reclaim().expect("Returned -> Owned");
    assert_eq!(s3, BufLeaseState::Owned);

    let poisoned = s1.poison();
    assert!(!poisoned.is_accessible());
    assert!(poisoned.reclaim().is_err());
    assert!(poisoned.submit(7).is_err());
}
