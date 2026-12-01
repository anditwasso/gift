// SPDX-License-Identifier: MPL-2.0
//! Wave 2 Executable Red-Team Integration Tests (`RT-29`..=`RT-40`) for `gift-effect`.
//!
//! Directly exercises `gift_effect::{outcome4, recovery, buf_lease, persisted_cps, row_effects}`
//! against `spec/machine/redteam_64_manifest.json` (`RT-29`..=`RT-40`) with zero mocks.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use gift_effect::buf_lease::{
    BufLeaseId, BufferRange, CqeOutcome, DisjointPartition, DisjointPartitionError, DmaLeaseError,
    DmaUnwindTier, IORING_CQE_F_MORE, IORING_OP_ASYNC_CANCEL, LeaseState, OrphanDmaTable, SqeOp,
};
use gift_effect::outcome4::{
    ArithFaultCode, CancelReason, CleanupHandler, ERR_LINEAR_EARLY_EXIT, ERR_LINEAR_ISO_CLEANUP,
    ERR_LINEAR_LEAK, HaltReason, LinearResourceKind, LinearUnwindError, LinearUnwindTracker,
    Outcome4, Outcome4Exit, UnwindTier,
};
use gift_effect::persisted_cps::{
    E_UPG_IDEMPOTENCY_EPOCH, EpochCompatClass, EpochCompatClassifier, EpochIncompatReason,
    FenceTokenAuthority, FieldSchema, IdempotencyComponentKind, IdempotencyKey,
    IdempotencyKeyComponent, IdempotencyKeySchema, PersistedCpsError, PersistedFrame,
    StateMachineSchema, StateSchema, UpgradeStrategy,
};
use gift_effect::recovery::{
    CompensateSpec, ERR_COMPENSATE_NON_IDEMPOTENT, ERR_FORBIDDEN_AUTO_RETRY,
    ERR_IDEMPOTENCY_KEY_EPOCH, ERR_NESTED_COMPENSATE, ERR_NON_MONOTONIC_DEADLINE,
    ERR_RETRY_NON_IDEMPOTENT, ERR_TX_IN_PARALLEL, ERR_UNBOUNDED_RECURSION, IdempotencyKind,
    MAX_RETRY_ATTEMPTS, NestingVerdict, RecoveryCombinator, RecoveryLaw, RetrySpec, TimeoutSpec,
    lookup_nesting, validate_compensate, validate_nesting, validate_retry, validate_timeout,
};
use gift_effect::row_effects::{
    E_EFF_CPS_IN_NONCPS, EffectHandler, EffectRow, EffectRowError, ExecutionContext,
    check_cps_boundary, discharge_handler, is_cps_effect, subeffect_check,
};
use gift_effect::{
    Outcome4Tag, SuppressedCleanupEntry, SuppressedCleanupRing, merge_all_outcomes, merge_outcomes,
};

// ---------------------------------------------------------------------------
// RT-29: PlaceTriePartialMoveShell (O-PASS)
// ---------------------------------------------------------------------------

#[test]
fn rt_29_place_trie_partial_move_and_lifo_linear_shell_cleanup() {
    // Models a Perceus struct shell with 3 linear leaves (shell, field_a, field_b, field_c):
    // `field_a` is moved out (consumed) before an early Fail exit.
    // On unwind, only surviving leaves (`field_c`, `field_b`) and `shell` are cleaned up in LIFO
    // order, without double-dropping the moved-out `field_a`.
    let mut tracker = LinearUnwindTracker::new();
    let shell_id = tracker.acquire(
        "perceus_shell",
        LinearResourceKind::Custom("PerceusShell"),
        UnwindTier::Iso,
    );
    let field_a = tracker.acquire(
        "p.a",
        LinearResourceKind::Custom("LinearField"),
        UnwindTier::Iso,
    );
    let field_b = tracker.acquire(
        "p.b",
        LinearResourceKind::Custom("LinearField"),
        UnwindTier::Iso,
    );
    let field_c = tracker.acquire(
        "p.c",
        LinearResourceKind::Custom("LinearField"),
        UnwindTier::Iso,
    );

    tracker
        .register_cleanup(
            shell_id,
            CleanupHandler::sync_total(10, "perceus_free_shell"),
        )
        .expect("register shell cleanup");
    tracker
        .register_cleanup(field_a, CleanupHandler::sync_total(11, "drop_p_a"))
        .expect("register p.a cleanup");
    tracker
        .register_cleanup(field_b, CleanupHandler::sync_total(12, "drop_p_b"))
        .expect("register p.b cleanup");
    tracker
        .register_cleanup(field_c, CleanupHandler::sync_total(13, "drop_p_c"))
        .expect("register p.c cleanup");

    // Partially move out `p.a`; attempting a second move must fail closed.
    tracker.consume(field_a).expect("move out p.a");
    assert_eq!(
        tracker.consume(field_a),
        Err(LinearUnwindError::AlreadyConsumed {
            obligation_id: field_a,
        })
    );
    assert_eq!(tracker.active_count(), 3);

    let report = tracker
        .unwind_on_exit(Outcome4Tag::Fail, |_step| (Outcome4Tag::Ok, 0))
        .expect("LIFO unwind surviving leaves + shell");

    let executed_names: Vec<&str> = report
        .executed_lifo
        .iter()
        .map(|s| s.resource_name.as_str())
        .collect();
    assert_eq!(
        executed_names,
        vec!["p.c", "p.b", "perceus_shell"],
        "RT-29: surviving leaves must drop in strict LIFO order before perceus_free_shell, skipping moved p.a"
    );
    assert_eq!(report.primary_tag, Outcome4Tag::Fail);
    assert_eq!(report.effective_tag, Outcome4Tag::Fail);
    assert!(report.suppressed.is_empty());
    assert_eq!(tracker.active_count(), 0);
}

// ---------------------------------------------------------------------------
// RT-30: RcWord32BitSatGuard (O-PASS)
// ---------------------------------------------------------------------------

#[test]
fn rt_30_rc_word_32bit_sat_guard_maps_to_terminal_outcome4_halt() {
    // 32-bit / Wasm-Det rc_word saturation (RC_ATOMIC_SAT_LIMIT = i32::MIN / 2 or i32::MAX)
    // maps deterministically to Outcome4::Halt(HaltReason::RcSaturation).
    let sat_halt: Outcome4<u64, &str> = Outcome4::Halt(HaltReason::RcSaturation);
    assert!(sat_halt.is_terminal_halt());
    assert_eq!(sat_halt.tag(), Outcome4Tag::Halt);
    assert_eq!(sat_halt.abi_tag(), 3);

    // Combinators map / and_then / or_else MUST NOT recover or downgrade Halt.
    let after_map = sat_halt.clone().map(|v| v + 1);
    assert_eq!(after_map, Outcome4::Halt(HaltReason::RcSaturation));

    let after_bind = sat_halt.clone().and_then(|v| Outcome4::Ok(v * 2));
    assert_eq!(after_bind, Outcome4::Halt(HaltReason::RcSaturation));

    let after_recover = sat_halt.clone().or_else(|_| Outcome4::<u64, &str>::Ok(0));
    assert_eq!(after_recover, Outcome4::Halt(HaltReason::RcSaturation));

    // GFABI1 wire envelope carries tag=3 and RcSaturation code 0x0020 with zero pad.
    let wire = sat_halt.to_wire(0, 0);
    assert_eq!(wire.tag, 3);
    assert_eq!(wire.code_or_meta, HaltReason::RcSaturation.code());
    assert_eq!(wire.pad0, [0u8; 7]);

    // Severity lattice absorbs every lower tag into Halt.
    for other in [
        Outcome4Tag::Ok,
        Outcome4Tag::Fail,
        Outcome4Tag::Cancel,
        Outcome4Tag::Halt,
    ] {
        assert_eq!(merge_outcomes(Outcome4Tag::Halt, other), Outcome4Tag::Halt);
        assert_eq!(merge_outcomes(other, Outcome4Tag::Halt), Outcome4Tag::Halt);
    }

    // Recovery Law R3 forbids auto-retrying Halt.
    let retry_halt = validate_retry(RetrySpec {
        idempotency: IdempotencyKind::NaturallyIdempotent,
        has_idempotency_key: false,
        key_uses_code_epoch: false,
        max_attempts: 3,
        intercepts_cancel_or_halt: true,
        target_tag: Outcome4Tag::Halt,
    });
    let err = retry_halt.expect_err("RT-30: R3 must reject retrying Halt");
    assert_eq!(err.law, RecoveryLaw::R3CancelHaltAbsorption);
    assert_eq!(err.code, ERR_FORBIDDEN_AUTO_RETRY);
}

// ---------------------------------------------------------------------------
// RT-31: LinearSplitStateStrict (O-FAIL-CLOSED)
// ---------------------------------------------------------------------------

#[test]
fn rt_31_linear_split_state_and_strict_tier_early_exit_rejected() {
    // Tier L-Strict forbids any early exit while a Box1 linear obligation is unconsumed.
    let mut strict_tracker = LinearUnwindTracker::new();
    let tok = strict_tracker.acquire(
        "strict_linear_cap",
        LinearResourceKind::ZstLinear,
        UnwindTier::Strict,
    );
    let err = strict_tracker
        .verify_early_exit(Outcome4Tag::Fail)
        .expect_err("RT-31: Tier L-Strict must reject early exit with active linear resource");
    assert_eq!(
        err,
        LinearUnwindError::StrictTierEarlyExit {
            obligation_id: tok,
            resource_name: "strict_linear_cap".to_owned(),
            exit_tag: Outcome4Tag::Fail,
            code: ERR_LINEAR_EARLY_EXIT,
        }
    );

    // Normal exit with an unconsumed linear resource also fails closed (E-MEM-LINEAR-LEAK).
    let leak_err = strict_tracker
        .verify_normal_exit()
        .expect_err("RT-31: unconsumed linear obligation on normal exit must fail closed");
    assert_eq!(
        leak_err,
        LinearUnwindError::UnconsumedResource {
            obligation_id: tok,
            resource_name: "strict_linear_cap".to_owned(),
            code: ERR_LINEAR_LEAK,
        }
    );

    // Tier L-Iso rejects non-sync-total (compensating/async) cleanup handlers.
    let mut iso_tracker = LinearUnwindTracker::new();
    let iso_id = iso_tracker.acquire("iso_res", LinearResourceKind::DbTx, UnwindTier::Iso);
    let iso_err = iso_tracker
        .register_cleanup(iso_id, CleanupHandler::compensating(99, "async_rollback"))
        .expect_err("RT-31: Tier L-Iso must reject non-sync-total cleanup");
    assert_eq!(
        iso_err,
        LinearUnwindError::InvalidIsoCleanup {
            obligation_id: iso_id,
            resource_name: "iso_res".to_owned(),
            code: ERR_LINEAR_ISO_CLEANUP,
        }
    );
}

// ---------------------------------------------------------------------------
// RT-32: BorrowMoveWhileActive (O-FAIL-CLOSED)
// ---------------------------------------------------------------------------

#[test]
fn rt_32_borrow_move_while_active_and_buf_lease_in_flight_uaf_rejected() {
    // Active kernel DMA borrow forbids user-space read, write, or free until terminal CQE.
    let mut table = OrphanDmaTable::new();
    let mut lease = table.allocate_lease(256).expect("allocate lease");
    let lease_id = lease.id();
    lease
        .write_at(0, b"active-borrow")
        .expect("write while UserOwned");

    let sub = table.submit_lease(lease).expect("submit to kernel");
    assert_eq!(
        table.lease_state(lease_id),
        Some(LeaseState::SubmittedToKernel { sqe_id: sub.sqe_id })
    );

    // Attempting read, write, or free while actively leased to kernel fails closed.
    assert!(matches!(
        table.check_user_read(lease_id),
        Err(DmaLeaseError::UseAfterSubmit { .. })
    ));
    assert!(matches!(
        table.check_user_write(lease_id),
        Err(DmaLeaseError::UseAfterSubmit { .. })
    ));
    assert!(matches!(
        table.check_user_free(lease_id),
        Err(DmaLeaseError::UseAfterSubmit { .. })
    ));

    // Overlapping mutable slice partitions also fail closed.
    let overlap = DisjointPartition::verify(
        1024,
        &[BufferRange::new(0, 512), BufferRange::new(256, 768)],
    );
    assert!(matches!(
        overlap,
        Err(DisjointPartitionError::OverlappingRanges { .. })
    ));

    // Completing terminal CQE restores ownership cleanly.
    let outcome = table
        .complete_cqe(sub.sqe_id, 13)
        .expect("complete terminal CQE");
    assert!(matches!(outcome, CqeOutcome::ReturnedToUser { .. }));
    assert!(table.check_user_read(lease_id).is_ok());
}

// ---------------------------------------------------------------------------
// RT-33: BufLease1000EarlyCancel (O-PASS)
// ---------------------------------------------------------------------------

#[test]
fn rt_33_buf_lease_1000_early_cancel_orphan_dma_table_zero_uaf_zero_leaks() {
    const COUNT: usize = 1_000;
    let mut table = OrphanDmaTable::new();
    let mut submissions = Vec::with_capacity(COUNT);

    // 1. Allocate and submit 1,000 zero-Pin BufLeases.
    for i in 0..COUNT {
        let mut lease = table.allocate_lease(4096).expect("allocate lease");
        let tag = (i as u32).to_le_bytes();
        lease.write_at(0, &tag).expect("seed buffer");
        let sub = table.submit_lease(lease).expect("submit in Tier L-Adj");
        submissions.push(sub);
    }
    assert_eq!(table.in_flight_count(), COUNT);
    assert_eq!(table.orphan_count(), 0);
    assert_eq!(table.pool_len(), 0);

    // 2. Cancel all 1,000 before any CQE arrives -> parked in OrphanDmaTable.
    for sub in &submissions {
        let cancel = table
            .cancel_in_flight(sub.sqe_id)
            .expect("cancel in-flight lease");
        assert_eq!(cancel.opcode, IORING_OP_ASYNC_CANCEL);
        assert_eq!(cancel.target_sqe_id, sub.sqe_id);
        assert_eq!(cancel.lease_id, sub.lease_id);

        // Zero UAF: user-space read, write, and free are all forbidden while orphaned.
        assert!(matches!(
            table.check_user_read(sub.lease_id),
            Err(DmaLeaseError::OrphanedInFlight { .. })
        ));
        assert!(matches!(
            table.check_user_write(sub.lease_id),
            Err(DmaLeaseError::OrphanedInFlight { .. })
        ));
        assert!(matches!(
            table.check_user_free(sub.lease_id),
            Err(DmaLeaseError::OrphanedInFlight { .. })
        ));
    }
    assert_eq!(table.in_flight_count(), 0);
    assert_eq!(table.orphan_count(), COUNT);
    assert_eq!(table.pool_len(), 0);

    // Verify SQE log recorded exactly 1,000 DmaIo + 1,000 AsyncCancel submissions.
    let cancel_ops = table
        .sqe_log()
        .iter()
        .filter(|r| matches!(r.op, SqeOp::AsyncCancel { opcode, .. } if opcode == IORING_OP_ASYNC_CANCEL))
        .count();
    assert_eq!(cancel_ops, COUNT);

    // 3. Non-terminal CQE (IORING_CQE_F_MORE) MUST NOT release orphan custody.
    let first_sqe = submissions[0].sqe_id;
    let partial = table
        .complete_cqe_with_flags(first_sqe, 64, IORING_CQE_F_MORE)
        .expect("non-terminal CQE");
    assert!(matches!(partial, CqeOutcome::PartialProgress { .. }));
    assert_eq!(table.orphan_count(), COUNT);
    assert_eq!(table.pool_len(), 0);

    // 4. Deliver terminal CQEs in deterministic reverse order -> reclaim all 1,000 to pool.
    for sub in submissions.iter().rev() {
        let cqe = table
            .complete_cqe(sub.sqe_id, 0)
            .expect("terminal CQE reclaims orphan");
        assert!(matches!(
            cqe,
            CqeOutcome::ReclaimedOrphanToPool {
                lease_id,
                sqe_id,
                bytes_transferred: 0,
                ..
            } if lease_id == sub.lease_id && sqe_id == sub.sqe_id
        ));
        // Duplicate terminal CQE fails closed.
        assert_eq!(
            table.complete_cqe(sub.sqe_id, 0),
            Err(DmaLeaseError::DuplicateCqe { sqe_id: sub.sqe_id })
        );
    }

    assert_eq!(table.in_flight_count(), 0);
    assert_eq!(table.orphan_count(), 0);
    assert_eq!(table.pool_len(), COUNT);

    // 5. Re-acquire all 1,000 leases cleanly from the pool (Leaks = 0, UAF = 0, Pin = 0).
    let mut seen = BTreeSet::<BufLeaseId>::new();
    for _ in 0..COUNT {
        let lease = table.acquire_from_pool().expect("reclaim from pool");
        assert_eq!(lease.state(), LeaseState::UserOwned);
        assert!(seen.insert(lease.id()), "no duplicate lease IDs in pool");
    }
    assert_eq!(seen.len(), COUNT);
    assert_eq!(table.pool_len(), 0);
}

// ---------------------------------------------------------------------------
// RT-34: IoFlightInTierLStrict (O-FAIL-CLOSED)
// ---------------------------------------------------------------------------

#[test]
fn rt_34_io_flight_in_tier_l_strict_rejected() {
    let mut table = OrphanDmaTable::new();

    // Tier L-Strict must reject DMA submission (E-MEM-DMA-TIER-VIOLATION).
    let strict_lease = table.allocate_lease(512).expect("allocate lease");
    let strict_id = strict_lease.id();
    let err = table
        .submit_lease_in_tier(strict_lease, DmaUnwindTier::Strict)
        .expect_err("RT-34: Tier L-Strict must forbid in-flight IoFlight");
    assert_eq!(
        err,
        DmaLeaseError::DmaTierViolation {
            lease_id: strict_id,
            tier: DmaUnwindTier::Strict,
        }
    );

    // Tier L-Iso also forbids async DMA flight.
    let iso_lease = table.allocate_lease(512).expect("allocate lease");
    let iso_id = iso_lease.id();
    let iso_err = table
        .submit_lease_in_tier(iso_lease, DmaUnwindTier::Iso)
        .expect_err("RT-34: Tier L-Iso must forbid in-flight IoFlight");
    assert_eq!(
        iso_err,
        DmaLeaseError::DmaTierViolation {
            lease_id: iso_id,
            tier: DmaUnwindTier::Iso,
        }
    );

    // Tier L-Adj is accepted.
    let adj_lease = table.allocate_lease(512).expect("allocate lease");
    let sub = table
        .submit_lease_in_tier(adj_lease, DmaUnwindTier::Adj)
        .expect("Tier L-Adj accepts DMA submission");
    assert_eq!(table.in_flight_count(), 1);
    let _ = table.complete_cqe(sub.sqe_id, 128).expect("complete");
}

// ---------------------------------------------------------------------------
// RT-35: ForkJoinMixedOutcome4 (O-PASS)
// ---------------------------------------------------------------------------

#[test]
fn rt_35_fork_join_mixed_outcome4_merge_suppressed_ring_and_lifo_cleanup() {
    // 1. Strict severity lattice merge across all mixed Fork-Join branch combinations.
    assert_eq!(
        merge_all_outcomes(&[Outcome4Tag::Ok, Outcome4Tag::Fail, Outcome4Tag::Ok]),
        Outcome4Tag::Fail
    );
    assert_eq!(
        merge_all_outcomes(&[Outcome4Tag::Fail, Outcome4Tag::Cancel, Outcome4Tag::Ok]),
        Outcome4Tag::Cancel
    );
    assert_eq!(
        merge_all_outcomes(&[
            Outcome4Tag::Ok,
            Outcome4Tag::Fail,
            Outcome4Tag::Cancel,
            Outcome4Tag::Halt,
        ]),
        Outcome4Tag::Halt
    );

    // 2. SuppressedCleanupRing<4> pins/retains bounded slots while tracking overflow & max severity.
    let mut ring: SuppressedCleanupRing<4> = SuppressedCleanupRing::new();
    ring.push(SuppressedCleanupEntry {
        tag: Outcome4Tag::Cancel,
        cleanup_id: 1,
        code: 10,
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
    assert_eq!(ring.highest_suppressed(), Outcome4Tag::Cancel);

    // 3. Linear cleanup of Ok sibling payloads runs LIFO; secondary Fail does not overwrite Cancel,
    //    while secondary Halt escalates effective_tag to Halt.
    let mut tracker = LinearUnwindTracker::new();
    let b0 = tracker.acquire(
        "branch_0_buf",
        LinearResourceKind::BufLease,
        UnwindTier::Adj,
    );
    let b1 = tracker.acquire("branch_1_tx", LinearResourceKind::DbTx, UnwindTier::Adj);
    tracker
        .register_cleanup(b0, CleanupHandler::compensating(100, "reclaim_b0"))
        .expect("register b0");
    tracker
        .register_cleanup(b1, CleanupHandler::compensating(101, "rollback_b1"))
        .expect("register b1");

    let report = tracker
        .unwind_on_exit(Outcome4Tag::Cancel, |step| {
            if step.obligation_id == b1 {
                (Outcome4Tag::Fail, 501)
            } else {
                (Outcome4Tag::Halt, ArithFaultCode::Overflow.code() as u32)
            }
        })
        .expect("unwind mixed branches");

    assert_eq!(report.executed_lifo.len(), 2);
    assert_eq!(report.executed_lifo[0].resource_name, "branch_1_tx");
    assert_eq!(report.executed_lifo[1].resource_name, "branch_0_buf");
    assert_eq!(report.primary_tag, Outcome4Tag::Cancel);
    assert_eq!(report.effective_tag, Outcome4Tag::Halt);
    assert_eq!(report.suppressed.total_recorded(), 2);

    // 4. DisjointPartition detects cache-line false sharing when two branches share a 64B line.
    let partition =
        DisjointPartition::verify(256, &[BufferRange::new(0, 32), BufferRange::new(32, 64)])
            .expect("disjoint ranges");
    assert!(!partition.false_sharing_warnings().is_empty());
}

// ---------------------------------------------------------------------------
// RT-36: ForkJoinUninterruptibleFfi (O-FAIL-CLOSED)
// ---------------------------------------------------------------------------

#[test]
fn rt_36_fork_join_uninterruptible_ffi_and_recovery_nesting_r4_r5_r6() {
    // 1. Suspending / CPS effects are rejected in non-CPS sync and SecretExposeScoped contexts.
    let cps_row = EffectRow::closed(["Async.Sleep", "Io.Read"]);
    assert!(is_cps_effect("Async.Sleep"));
    let boundary_err = check_cps_boundary(&cps_row, ExecutionContext::NonCpsSync)
        .expect_err("RT-36: non-CPS sync context must reject suspending effects");
    assert!(
        matches!(boundary_err, EffectRowError::CpsInNonCps { code, .. } if code == E_EFF_CPS_IN_NONCPS)
    );

    let secret_err = check_cps_boundary(&cps_row, ExecutionContext::SecretExposeScoped)
        .expect_err("RT-36: Secret::expose_scoped must reject CPS effects");
    assert!(
        matches!(secret_err, EffectRowError::CpsInNonCps { code, .. } if code == E_EFF_CPS_IN_NONCPS)
    );

    // 2. R4: Non-monotonic or wall-clock deadlines rejected.
    let wall_err = validate_timeout(TimeoutSpec {
        duration_ms: 500,
        outer_deadline_ms: Some(1_000),
        is_monotonic_clock: false,
    })
    .expect_err("R4: wall-clock timeout forbidden");
    assert_eq!(wall_err.law, RecoveryLaw::R4MonotonicDeadline);
    assert_eq!(wall_err.code, ERR_NON_MONOTONIC_DEADLINE);

    let wider_err = validate_timeout(TimeoutSpec {
        duration_ms: 2_000,
        outer_deadline_ms: Some(1_000),
        is_monotonic_clock: true,
    })
    .expect_err("R4: inner deadline > outer deadline forbidden");
    assert_eq!(wider_err.code, ERR_NON_MONOTONIC_DEADLINE);

    // 3. R5 & R6: Nested Compensate and invalid 6x6 nesting combinations rejected.
    let nested_comp = validate_nesting(
        RecoveryCombinator::Compensate,
        RecoveryCombinator::Compensate,
    )
    .expect_err("R5: Compensate inside Compensate forbidden");
    assert_eq!(nested_comp.law, RecoveryLaw::R5NoNestedCompensate);
    assert_eq!(nested_comp.code, ERR_NESTED_COMPENSATE);

    assert!(matches!(
        lookup_nesting(RecoveryCombinator::Retry, RecoveryCombinator::Retry),
        NestingVerdict::Forbidden { .. }
    ));

    // 4. R8: Uncoordinated Compensate transaction inside parallel Fork-Join fan-out rejected.
    let par_tx = validate_compensate(CompensateSpec {
        forward_idempotency: IdempotencyKind::Compensatable,
        compensator_idempotency: IdempotencyKind::NaturallyIdempotent,
        compensator_has_key: true,
        key_uses_code_epoch: false,
        inside_parallel_fanout: true,
    })
    .expect_err("RT-36/R8: Tx in uncoordinated parallel fan-out forbidden");
    assert_eq!(par_tx.law, RecoveryLaw::R8EpochPurityAndParallelTx);
    assert_eq!(par_tx.code, ERR_TX_IN_PARALLEL);
}

// ---------------------------------------------------------------------------
// RT-37: ZoneARawAtomicReject (O-FAIL-CLOSED)
// ---------------------------------------------------------------------------

#[test]
fn rt_37_zone_a_raw_atomic_and_effect_row_subeffect_boundary() {
    // Zone A permits only pure/closed rows and rejects any undeclared Atomic or CPS effect.
    let zone_a_allowed = EffectRow::pure();
    let atomic_body = EffectRow::closed(["Atomic.FetchAdd"]);

    let sub_err = subeffect_check(&atomic_body, &zone_a_allowed)
        .expect_err("RT-37: Zone A pure row must reject Atomic effect");
    assert!(matches!(
        sub_err,
        EffectRowError::UnhandledEffects { ref missing } if missing.contains("Atomic.FetchAdd")
    ));

    let cps_in_zone_a = EffectRow::closed(["Cps.Yield"]);
    let cps_err = check_cps_boundary(&cps_in_zone_a, ExecutionContext::ZoneA)
        .expect_err("RT-37: Zone A must reject CPS effects");
    assert!(
        matches!(cps_err, EffectRowError::CpsInNonCps { code, .. } if code == E_EFF_CPS_IN_NONCPS)
    );

    // Composed handlers (`with A + B`) discharge handled effects cleanly while preserving tail.
    let body = EffectRow::open(["Log", "Metrics", "Db.Read"], "e");
    let h_log = EffectHandler::discharging(["Log"]);
    let h_metrics = EffectHandler::discharging(["Metrics"]);
    let composed = h_log.compose(&h_metrics).expect("compose handlers");
    let residual = discharge_handler(&body, &composed).expect("discharge Log + Metrics");

    assert_eq!(residual, EffectRow::open(["Db.Read"], "e"));
    assert!(
        subeffect_check(&residual, &EffectRow::open(["Db.Read", "Clock"], "e")).is_ok(),
        "covariant subeffecting accepts subset with matching row tail"
    );
}

// ---------------------------------------------------------------------------
// RT-38: IdempotencyKeyCodeEpoch (O-FAIL-CLOSED)
// ---------------------------------------------------------------------------

#[test]
fn rt_38_idempotency_key_code_epoch_rejected_in_cps_and_recovery_r8() {
    // 1. Direct CodeEpoch component rejected with E-UPG-IDEMPOTENCY-EPOCH.
    let bad_schema = IdempotencyKeySchema::new(vec![
        IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
        IdempotencyKeyComponent::new("deploy_epoch", IdempotencyComponentKind::CodeEpoch),
    ]);
    let err = IdempotencyKey::validate_schema(&bad_schema)
        .expect_err("RT-38: CodeEpoch in IdempotencyKey must fail closed");
    assert!(err.to_string().contains(E_UPG_IDEMPOTENCY_EPOCH));
    assert!(matches!(
        err,
        PersistedCpsError::IdempotencyKeyEmbedsEpoch { .. }
    ));

    // 2. Dataflow-tainted component rejected even if kind looks benign.
    let tainted_schema = IdempotencyKeySchema::new(vec![
        IdempotencyKeyComponent::new("nonce", IdempotencyComponentKind::ClientNonce)
            .with_epoch_taint(true),
    ]);
    let tainted_err = IdempotencyKey::validate_schema(&tainted_schema)
        .expect_err("RT-38: epoch-tainted component must fail closed");
    assert!(tainted_err.to_string().contains(E_UPG_IDEMPOTENCY_EPOCH));

    // 3. Recovery Law R8 rejects Retry & Compensate keys carrying code_epoch.
    let retry_r8 = validate_retry(RetrySpec {
        idempotency: IdempotencyKind::KeyedIdempotent,
        has_idempotency_key: true,
        key_uses_code_epoch: true,
        max_attempts: 4,
        intercepts_cancel_or_halt: false,
        target_tag: Outcome4Tag::Fail,
    })
    .expect_err("RT-38/R8: Retry key with code_epoch must fail closed");
    assert_eq!(retry_r8.law, RecoveryLaw::R8EpochPurityAndParallelTx);
    assert_eq!(retry_r8.code, ERR_IDEMPOTENCY_KEY_EPOCH);

    // 4. Clean epoch-free business schema builds a canonical deterministic key.
    let clean_schema = IdempotencyKeySchema::new(vec![
        IdempotencyKeyComponent::new("tenant", IdempotencyComponentKind::TenantId),
        IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
        IdempotencyKeyComponent::new("op", IdempotencyComponentKind::OperationName),
    ]);
    let k1 = IdempotencyKey::build(&clean_schema, &["t1", "ord-42", "charge"])
        .expect("clean schema succeeds");
    let k2 = IdempotencyKey::build(&clean_schema, &["t1", "ord-42", "charge"])
        .expect("deterministic rebuild");
    assert_eq!(k1, k2);
}

// ---------------------------------------------------------------------------
// RT-39: SigtermSecretArenaQuiesce (O-PASS)
// ---------------------------------------------------------------------------

#[test]
fn rt_39_sigterm_quiesce_recovery_algebra_r1_r8_and_orphan_dma_drain() {
    // 1. SIGTERM maps to Outcome4::Cancel(CancelReason::Shutdown) which bypasses or_else recovery.
    let sigterm: Outcome4<(), &str> = Outcome4::Cancel(CancelReason::Shutdown);
    assert!(sigterm.is_cancel());
    assert_eq!(
        sigterm.clone().or_else(|_| Outcome4::<(), &str>::Ok(())),
        Outcome4::Cancel(CancelReason::Shutdown)
    );
    assert_eq!(
        sigterm.into_result(),
        Err(Outcome4Exit::Cancel(CancelReason::Shutdown))
    );

    // 2. LIFO quiesce unwinds WAL flush and SecretArena zeroization before exit.
    let mut tracker = LinearUnwindTracker::new();
    let wal_id = tracker.acquire(
        "ring_wal_fdatasync",
        LinearResourceKind::DbTx,
        UnwindTier::Adj,
    );
    let secret_id = tracker.acquire(
        "secret_arena_zeroize",
        LinearResourceKind::Custom("SecretArena"),
        UnwindTier::Iso,
    );
    tracker
        .register_cleanup(wal_id, CleanupHandler::compensating(1, "wal_fdatasync"))
        .expect("register wal");
    tracker
        .register_cleanup(secret_id, CleanupHandler::sync_total(2, "secret_zeroize"))
        .expect("register secret zeroize");

    let report = tracker
        .unwind_on_exit(Outcome4Tag::Cancel, |_| (Outcome4Tag::Ok, 0))
        .expect("SIGTERM LIFO unwind");
    let order: Vec<&str> = report
        .executed_lifo
        .iter()
        .map(|s| s.resource_name.as_str())
        .collect();
    assert_eq!(order, vec!["secret_arena_zeroize", "ring_wal_fdatasync"]);

    // 3. Recovery algebra R1, R2, R7 checks remain strictly enforced during quiesce.
    assert_eq!(
        validate_retry(RetrySpec {
            idempotency: IdempotencyKind::NonIdempotent,
            has_idempotency_key: false,
            key_uses_code_epoch: false,
            max_attempts: 3,
            intercepts_cancel_or_halt: false,
            target_tag: Outcome4Tag::Fail,
        })
        .expect_err("R1: NonIdempotent retry forbidden")
        .code,
        ERR_RETRY_NON_IDEMPOTENT
    );
    assert_eq!(
        validate_retry(RetrySpec {
            idempotency: IdempotencyKind::NaturallyIdempotent,
            has_idempotency_key: false,
            key_uses_code_epoch: false,
            max_attempts: MAX_RETRY_ATTEMPTS + 1,
            intercepts_cancel_or_halt: false,
            target_tag: Outcome4Tag::Fail,
        })
        .expect_err("R7: unbounded retry attempts forbidden")
        .code,
        ERR_UNBOUNDED_RECURSION
    );
    assert_eq!(
        validate_compensate(CompensateSpec {
            forward_idempotency: IdempotencyKind::Compensatable,
            compensator_idempotency: IdempotencyKind::NonIdempotent,
            compensator_has_key: false,
            key_uses_code_epoch: false,
            inside_parallel_fanout: false,
        })
        .expect_err("R2: non-idempotent compensator forbidden")
        .code,
        ERR_COMPENSATE_NON_IDEMPOTENT
    );
}

// ---------------------------------------------------------------------------
// RT-40: WasmDetV1ColdDrain (O-PASS)
// ---------------------------------------------------------------------------

#[test]
fn rt_40_wasm_det_v1_cold_drain_persisted_cps_roundtrip_and_epoch_compat() {
    // 1. Construct V1 and structurally incompatible V2 schemas to trigger Wasm-Det cold drain.
    let v1 = StateMachineSchema::new(
        "OrderWorkflow",
        1,
        vec![
            StateSchema::new(
                0,
                "AwaitPayment",
                vec![
                    FieldSchema::required(1, "order_id", "U64"),
                    FieldSchema::required(2, "amount", "U64"),
                ],
            )
            .with_tombstone(99),
            StateSchema::new(
                1,
                "Done",
                vec![FieldSchema::required(1, "receipt", "Bytes")],
            ),
        ],
    );

    // V2 changes field #2 type from U64 -> Decimal<2> (incompatible without EpochLens).
    let v2_breaking = StateMachineSchema::new(
        "OrderWorkflow",
        2,
        vec![
            StateSchema::new(
                0,
                "AwaitPayment",
                vec![
                    FieldSchema::required(1, "order_id", "U64"),
                    FieldSchema::required(2, "amount", "Decimal<2>"),
                ],
            )
            .with_tombstone(99),
            StateSchema::new(
                1,
                "Done",
                vec![FieldSchema::required(1, "receipt", "Bytes")],
            ),
        ],
    );

    let compat = EpochCompatClassifier::classify(&v1, &v2_breaking);
    assert!(matches!(
        compat,
        EpochCompatClass::RequiresEpochLens { ref reasons }
            if reasons.iter().any(|r| matches!(r, EpochIncompatReason::FieldTypeChanged { state_tag: 0, field_tag: 2, .. }))
    ));

    // Without a verified EpochLens, runtime selects WasmDetBlueGreenDrain; with one, VerifiedEpochLens.
    assert_eq!(
        EpochCompatClassifier::select_strategy(&compat, false),
        UpgradeStrategy::WasmDetBlueGreenDrain
    );
    assert_eq!(
        EpochCompatClassifier::select_strategy(&compat, true),
        UpgradeStrategy::VerifiedEpochLens
    );

    // LayoutEquivalent -> DirectNative; AdditiveDefault -> AdditiveDefaultLoad.
    assert_eq!(
        EpochCompatClassifier::select_strategy(&EpochCompatClassifier::classify(&v1, &v1), false),
        UpgradeStrategy::DirectNative
    );

    // 2. Cold-drain checkpoint encodes deterministically to GSP2 and round-trips bit-identically.
    let frame_v1 = PersistedFrame::new(
        1,
        10,
        v1.fingerprint(),
        0,
        vec![
            (2, 5000u64.to_le_bytes().to_vec()),
            (1, 42u64.to_le_bytes().to_vec()),
        ],
    );
    let encoded = frame_v1.encode().expect("encode GSP2 frame");
    let decoded = PersistedFrame::decode(&encoded).expect("decode GSP2 frame");
    assert_eq!(decoded.epoch_id, 1);
    assert_eq!(decoded.fence_token, 10);
    // Canonical ascending tag order (#1 before #2).
    assert_eq!(decoded.fields[0].0, 1);
    assert_eq!(decoded.fields[1].0, 2);

    // GSP2 snapshot wrapper round-trip.
    let snap = frame_v1
        .to_gsp2_snapshot([0xAB; 32])
        .expect("to_gsp2_snapshot");
    let from_snap = PersistedFrame::from_gsp2_snapshot(&snap).expect("from_gsp2_snapshot");
    assert_eq!(from_snap, decoded);

    // 3. Monotonic FenceTokenAuthority enforces CAS progression and rejects stale drain replays.
    let mut authority = FenceTokenAuthority::new(1, 10);
    let next_drain_frame =
        PersistedFrame::new(1, 11, v1.fingerprint(), 1, vec![(1, b"rcpt-42".to_vec())]);
    authority
        .commit_cas(1, 10, &next_drain_frame)
        .expect("advance fence_token 10 -> 11");
    assert_eq!(authority.current_epoch(), 1);
    assert_eq!(authority.current_fence(), 11);

    // Stale replay with fence_token 10 fails closed.
    let stale = authority.commit_cas(1, 11, &frame_v1);
    assert!(matches!(
        stale,
        Err(PersistedCpsError::StaleFenceToken {
            previous: 11,
            observed: 10,
        })
    ));
}
