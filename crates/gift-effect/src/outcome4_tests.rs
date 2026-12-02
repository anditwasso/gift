// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-effect::outcome4`.

use super::*;

fn acquire_lease_adj(tracker: &mut LinearUnwindTracker) -> u64 {
    let id = tracker.acquire("io_buf", LinearResourceKind::BufLease, UnwindTier::Adj);
    tracker
        .register_cleanup(
            id,
            CleanupHandler::compensating(101, "BufLease::orphan_cancel"),
        )
        .expect("register BufLease cleanup");
    id
}

#[test]
fn outcome4_all_four_tags_match_gfabi1_and_combinators() {
    let ok: Outcome4<u32, &str> = Outcome4::Ok(21);
    let fail: Outcome4<u32, &str> = Outcome4::Fail("bad_input");
    let cancel: Outcome4<u32, &str> = Outcome4::Cancel(CancelReason::DeadlineExceeded);
    let halt: Outcome4<u32, &str> =
        Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::DivByZero));

    for (out, tag, is_halt) in [
        (&ok, WireOutcome4::TAG_OK, false),
        (&fail, WireOutcome4::TAG_FAIL, false),
        (&cancel, WireOutcome4::TAG_CANCEL, false),
        (&halt, WireOutcome4::TAG_HALT, true),
    ] {
        assert_eq!((out.abi_tag(), out.is_terminal_halt()), (tag, is_halt));
    }
    assert!(ok.is_ok() && fail.is_fail() && cancel.is_cancel());

    assert_eq!(ok.clone().map(|x| x * 2), Outcome4::Ok(42));
    assert_eq!(ok.and_then(|x| Outcome4::Ok(x + 1)), Outcome4::Ok(22));
    for non_ok in [&fail, &cancel, &halt] {
        assert_eq!(non_ok.clone().map(|x| x * 2), *non_ok);
        assert_eq!(non_ok.clone().and_then(|x| Outcome4::Ok(x + 1)), *non_ok);
    }
    assert_eq!(
        fail.or_else(|_| Outcome4::<u32, &str>::Ok(99)),
        Outcome4::Ok(99)
    );
    for unrec in [&cancel, &halt] {
        assert_eq!(
            unrec.clone().or_else(|_| Outcome4::<u32, &str>::Ok(99)),
            *unrec
        );
    }
    let wire_halt = halt.to_wire(0, 0);
    assert_eq!(
        (wire_halt.tag, wire_halt.code_or_meta, wire_halt.pad0),
        (3, 0x0011, [0u8; 7])
    );
}

#[test]
fn outcome4_question_mark_propagation() {
    let pipeline = |s1: Outcome4<u32, &'static str>, s2: Outcome4<u32, &'static str>| {
        Outcome4::from_result((|| Ok(s1.into_result()? + s2.into_result()?))())
    };
    let halt = Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::Overflow));
    for (a, b, expected) in [
        (Outcome4::Ok(10), Outcome4::Ok(32), Outcome4::Ok(42)),
        (
            Outcome4::Fail("step1_err"),
            Outcome4::Ok(32),
            Outcome4::Fail("step1_err"),
        ),
        (
            Outcome4::Ok(10),
            Outcome4::Cancel(CancelReason::ParentScope),
            Outcome4::Cancel(CancelReason::ParentScope),
        ),
        (halt.clone(), Outcome4::Fail("unreachable"), halt),
    ] {
        assert_eq!(pipeline(a, b), expected);
    }
}

#[test]
fn dual_linear_resources_buf_lease_and_db_tx_lifo_cleanup_on_fail_and_cancel() {
    for exit_tag in [Outcome4Tag::Fail, Outcome4Tag::Cancel] {
        let mut tracker = LinearUnwindTracker::new();
        let lease_id = acquire_lease_adj(&mut tracker);
        let tx_id = tracker.acquire("db_tx", LinearResourceKind::DbTx, UnwindTier::Adj);
        tracker
            .register_cleanup(tx_id, CleanupHandler::compensating(102, "Db.Tx::rollback"))
            .expect("register Db.Tx cleanup");
        assert_eq!(tracker.active_count(), 2);

        let mut order = Vec::new();
        let report = tracker
            .unwind_on_exit(exit_tag, |step| {
                order.push((step.obligation_id, step.kind, step.handler.label.clone()));
                if step.kind == LinearResourceKind::DbTx {
                    (Outcome4Tag::Fail, 500)
                } else {
                    (Outcome4Tag::Ok, 0)
                }
            })
            .expect("unwind succeeds");

        assert_eq!(
            order,
            vec![
                (
                    tx_id,
                    LinearResourceKind::DbTx,
                    "Db.Tx::rollback".to_string()
                ),
                (
                    lease_id,
                    LinearResourceKind::BufLease,
                    "BufLease::orphan_cancel".to_string()
                ),
            ]
        );
        assert_eq!(
            (report.primary_tag, report.effective_tag),
            (exit_tag, exit_tag)
        );
        assert_eq!(
            (
                report.suppressed.len(),
                report.suppressed.highest_suppressed()
            ),
            (1, Outcome4Tag::Fail)
        );
        assert_eq!(tracker.active_count(), 0);
        assert!(tracker.verify_normal_exit().is_ok());
    }
}

#[test]
fn rejects_leaked_linear_resource_without_cleanup_on_early_exit() {
    let mut tracker = LinearUnwindTracker::new();
    let _ = acquire_lease_adj(&mut tracker);
    let tx_id = tracker.acquire("db_tx", LinearResourceKind::DbTx, UnwindTier::Adj);

    let err = tracker
        .verify_early_exit(Outcome4Tag::Fail)
        .expect_err("reject leaked Db.Tx");
    assert_eq!(
        err,
        LinearUnwindError::MissingCleanupHandler {
            obligation_id: tx_id,
            resource_name: "db_tx".to_string(),
            exit_tag: Outcome4Tag::Fail,
            code: ERR_LINEAR_EARLY_EXIT,
        }
    );
    assert_eq!(err.diagnostic_code(), Some("E-MEM-LINEAR-EARLY-EXIT"));
    assert_eq!(
        tracker
            .verify_early_exit(Outcome4Tag::Cancel)
            .expect_err("reject Cancel")
            .diagnostic_code(),
        Some("E-MEM-LINEAR-EARLY-EXIT")
    );
    assert_eq!(
        tracker
            .verify_normal_exit()
            .expect_err("reject normal leak")
            .diagnostic_code(),
        Some("E-MEM-LINEAR-LEAK")
    );
}

#[test]
fn enforces_tier_strict_and_tier_iso_rules() {
    let mut strict = LinearUnwindTracker::new();
    let tok_id = strict.acquire(
        "lock_tok",
        LinearResourceKind::ZstLinear,
        UnwindTier::Strict,
    );
    strict
        .register_cleanup(tok_id, CleanupHandler::sync_total(1, "ZstLinear::release"))
        .expect("handler allowed");
    assert_eq!(
        strict
            .verify_early_exit(Outcome4Tag::Fail)
            .expect_err("Strict rejects")
            .diagnostic_code(),
        Some("E-MEM-LINEAR-EARLY-EXIT")
    );
    strict.consume(tok_id).expect("consume token");
    assert!(strict.verify_early_exit(Outcome4Tag::Fail).is_ok());

    let mut iso = LinearUnwindTracker::new();
    let buf_id = iso.acquire("iso_buf", LinearResourceKind::BufLease, UnwindTier::Iso);
    assert_eq!(
        iso.register_cleanup(buf_id, CleanupHandler::compensating(2, "async_cleanup"))
            .expect_err("Iso rejects")
            .diagnostic_code(),
        Some("E-MEM-LINEAR-ISO-CLEANUP")
    );
}
