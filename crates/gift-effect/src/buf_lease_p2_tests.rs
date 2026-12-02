// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `gift-effect::buf_lease`.

use super::*;

fn assert_user_ops_rejected(
    table: &OrphanDmaTable,
    lease_id: BufLeaseId,
    expected: impl Fn(&'static str) -> DmaLeaseError,
) {
    assert_eq!(table.check_user_read(lease_id), Err(expected("read")));
    assert_eq!(table.check_user_write(lease_id), Err(expected("write")));
    assert_eq!(table.check_user_free(lease_id), Err(expected("free")));
}

#[test]
fn uaf_and_double_free_rejected_while_in_flight_orphaned_or_pooled() {
    let mut table = OrphanDmaTable::new();
    let lease = table.allocate_lease(64).expect("allocate");
    let lease_id = lease.id();

    let strict_lease = table.allocate_lease(64).expect("allocate strict");
    let strict_id = strict_lease.id();
    assert_eq!(
        table.submit_lease_in_tier(strict_lease, DmaUnwindTier::Strict),
        Err(DmaLeaseError::DmaTierViolation {
            lease_id: strict_id,
            tier: DmaUnwindTier::Strict
        })
    );

    let sub = table.submit_lease(lease).expect("submit");
    assert_user_ops_rejected(&table, lease_id, |attempted_op| {
        DmaLeaseError::UseAfterSubmit {
            lease_id,
            sqe_id: sub.sqe_id,
            attempted_op,
        }
    });

    let cancel = table.cancel_in_flight(sub.sqe_id).expect("cancel");
    assert_user_ops_rejected(&table, lease_id, |attempted_op| {
        DmaLeaseError::OrphanedInFlight {
            lease_id,
            sqe_id: sub.sqe_id,
            cancel_sqe_id: cancel.cancel_sqe_id,
            attempted_op,
        }
    });

    table.complete_cqe(sub.sqe_id, 16).expect("reclaim orphan");
    assert_eq!(
        table.check_user_free(lease_id),
        Err(DmaLeaseError::AlreadyReturnedToPool {
            lease_id,
            attempted_op: "free"
        })
    );
    assert_eq!(
        table.check_user_read(lease_id),
        Err(DmaLeaseError::AlreadyReturnedToPool {
            lease_id,
            attempted_op: "read"
        })
    );
}

#[test]
fn disjoint_partition_accepts_non_overlapping_and_splits_mutably() {
    let ranges = [
        BufferRange::new(128, 192),
        BufferRange::new(0, 64),
        BufferRange::new(64, 128),
    ];
    let part = DisjointPartition::verify(256, &ranges).expect("valid disjoint partition");
    assert_eq!(part.buffer_len(), 256);
    assert!(part.false_sharing_warnings().is_empty());

    let mut buf = vec![0u8; 256];
    {
        let mut slices = part.split_mut(&mut buf).expect("safe split_mut");
        assert_eq!(slices.len(), 3);
        for (slice, fill) in slices.iter_mut().zip([0xAA, 0xBB, 0xCC]) {
            slice.fill(fill);
        }
    }
    for (range, expected) in [
        (0..64, 0xBB),
        (64..128, 0xCC),
        (128..192, 0xAA),
        (192..256, 0x00),
    ] {
        assert!(buf[range].iter().all(|&b| b == expected));
    }

    let shared = [BufferRange::new(0, 16), BufferRange::new(16, 32)];
    let warn_part = DisjointPartition::verify(64, &shared).expect("disjoint");
    assert_eq!(
        warn_part.false_sharing_warnings(),
        &[FalseSharingWarning {
            left_branch: 0,
            right_branch: 1,
            cache_line: 0
        }]
    );
}

#[test]
fn disjoint_partition_rejects_overlaps_bounds_and_inversions() {
    for (a, b) in [((0, 50), (40, 80)), ((10, 90), (20, 30))] {
        let (left, right) = (BufferRange::new(a.0, a.1), BufferRange::new(b.0, b.1));
        assert_eq!(
            DisjointPartition::verify(100, &[left, right]),
            Err(DisjointPartitionError::OverlappingRanges {
                left_branch: 0,
                left,
                right_branch: 1,
                right
            })
        );
    }
    assert_eq!(
        DisjointPartition::verify(64, &[BufferRange::new(32, 65)]),
        Err(DisjointPartitionError::OutOfBounds {
            branch_index: 0,
            range: BufferRange::new(32, 65),
            buffer_len: 64,
        })
    );
    assert_eq!(
        DisjointPartition::verify(64, &[BufferRange::new(20, 10)]),
        Err(DisjointPartitionError::InvertedRange {
            branch_index: 0,
            start: 20,
            end: 10
        })
    );
}
