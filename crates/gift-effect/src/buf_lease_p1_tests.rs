// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `gift-effect::buf_lease`.

use super::*;

#[test]
fn normal_submit_and_cqe_returns_linear_ownership() {
    let mut table = OrphanDmaTable::new();
    let mut lease = table.allocate_lease(128).expect("allocate lease");
    let lease_id = lease.id();
    assert_eq!(
        (lease.state(), table.lease_state(lease_id)),
        (LeaseState::UserOwned, Some(LeaseState::UserOwned))
    );

    lease.write_at(0, b"gift-io").expect("user-owned write");
    assert_eq!(
        &lease.read_bytes().expect("user-owned read")[..7],
        b"gift-io"
    );

    let sub = table.submit_lease(lease).expect("submit to kernel");
    assert_eq!(
        (
            sub.lease_id,
            sub.sqe_id,
            table.in_flight_count(),
            table.orphan_count()
        ),
        (lease_id, 1, 1, 0)
    );
    assert_eq!(
        table.lease_state(lease_id),
        Some(LeaseState::SubmittedToKernel { sqe_id: 1 })
    );

    let partial = table
        .complete_cqe_with_flags(sub.sqe_id, 32, IORING_CQE_F_MORE)
        .expect("partial CQE");
    assert_eq!(
        partial,
        CqeOutcome::PartialProgress {
            lease_id,
            sqe_id: 1,
            bytes_transferred: 32
        }
    );
    assert_eq!(table.in_flight_count(), 1);

    let CqeOutcome::ReturnedToUser {
        lease: returned,
        sqe_id,
        bytes_transferred,
    } = table.complete_cqe(sub.sqe_id, 64).expect("terminal CQE")
    else {
        panic!("expected ReturnedToUser");
    };
    assert_eq!(
        (
            sqe_id,
            bytes_transferred,
            returned.id(),
            returned.state(),
            returned.last_transferred()
        ),
        (1, 64, lease_id, LeaseState::UserOwned, 64)
    );
    assert_eq!(
        &returned.read_bytes().expect("readable after CQE")[..7],
        b"gift-io"
    );
    assert_eq!((table.in_flight_count(), table.pool_len()), (0, 0));
    assert_eq!(
        table.complete_cqe(sub.sqe_id, 64),
        Err(DmaLeaseError::DuplicateCqe { sqe_id: 1 })
    );
}

#[test]
fn cancel_before_cqe_parks_orphan_and_reclaims_on_terminal_cqe() {
    let mut table = OrphanDmaTable::new();
    let lease = table.allocate_lease(256).expect("allocate lease");
    let lease_id = lease.id();
    let sub = table.submit_lease(lease).expect("submit");
    assert_eq!(table.in_flight_count(), 1);

    let cancel = table
        .cancel_in_flight(sub.sqe_id)
        .expect("cancel in-flight");
    assert_eq!(
        (cancel.lease_id, cancel.target_sqe_id, cancel.opcode),
        (lease_id, sub.sqe_id, IORING_OP_ASYNC_CANCEL)
    );
    assert_ne!(cancel.cancel_sqe_id, sub.sqe_id);
    assert_eq!(
        (
            table.in_flight_count(),
            table.orphan_count(),
            table.pool_len()
        ),
        (0, 1, 0)
    );
    assert_eq!(
        table.lease_state(lease_id),
        Some(LeaseState::OrphanedPendingCqe {
            sqe_id: sub.sqe_id,
            cancel_sqe_id: cancel.cancel_sqe_id
        })
    );
    assert_eq!(
        table.sqe_log().last(),
        Some(&SqeRecord {
            sqe_id: cancel.cancel_sqe_id,
            op: SqeOp::AsyncCancel {
                opcode: IORING_OP_ASYNC_CANCEL,
                target_sqe_id: sub.sqe_id,
                lease_id
            },
        })
    );
    assert_eq!(
        table.cancel_in_flight(sub.sqe_id),
        Err(DmaLeaseError::AlreadyOrphaned {
            sqe_id: sub.sqe_id,
            cancel_sqe_id: cancel.cancel_sqe_id
        })
    );

    let outcome = table.complete_cqe(sub.sqe_id, 0).expect("orphan CQE");
    assert_eq!(
        outcome,
        CqeOutcome::ReclaimedOrphanToPool {
            lease_id,
            sqe_id: sub.sqe_id,
            cancel_sqe_id: cancel.cancel_sqe_id,
            bytes_transferred: 0,
        }
    );
    assert_eq!(
        (
            table.orphan_count(),
            table.pool_len(),
            table.lease_state(lease_id)
        ),
        (0, 1, Some(LeaseState::ReturnedToPool))
    );

    let reused = table.acquire_from_pool().expect("buffer in pool");
    assert_eq!(
        (reused.id(), reused.state(), table.pool_len()),
        (lease_id, LeaseState::UserOwned, 0)
    );
}
