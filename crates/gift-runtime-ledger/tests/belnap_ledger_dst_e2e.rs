// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use gift_runtime_ledger::{
    BelnapVoucherState, DstConfig, DstRunner, EffectTier, FaultPoint, LedgerError, ProbeResult,
    VoucherLedger, dst_run,
};

#[test]
fn gate32_unknown_blocks_auto_void_and_ctd_compensation() {
    let mut ledger = VoucherLedger::new(10_000).expect("valid initial budget");

    // Reserve across all three EffectTiers and transition each to UnknownDisconnect (⊥).
    let tiers = [
        (101_u128, EffectTier::IdempotentKeyed, 2_000_i128),
        (102_u128, EffectTier::VerifiableAtMostOnce, 3_000_i128),
        (103_u128, EffectTier::OpaqueIrreversible, 1_500_i128),
    ];

    for (voucher_id, tier, amount) in tiers {
        ledger
            .reserve(voucher_id, tier, amount)
            .expect("reserve should succeed");
        ledger
            .mark_disconnect_unknown(voucher_id)
            .expect("disconnect transition should succeed");

        assert_eq!(
            ledger.state(voucher_id),
            Some(&BelnapVoucherState::UnknownDisconnect {
                locked_budget: amount
            })
        );

        // Both auto-void and CTD compensation MUST be rejected while in UnknownDisconnect (⊥).
        assert_eq!(
            ledger.attempt_auto_void(voucher_id),
            Err(LedgerError::ForbiddenAutoVoidOnUnknown)
        );
        assert_eq!(
            ledger.attempt_ctd_compensation(voucher_id),
            Err(LedgerError::ForbiddenCtdOnUnknown)
        );

        // Voucher must remain in UnknownDisconnect with its budget still locked.
        assert_eq!(
            ledger.state(voucher_id),
            Some(&BelnapVoucherState::UnknownDisconnect {
                locked_budget: amount
            })
        );
    }

    assert_eq!(ledger.available_budget(), 3_500);
    assert_eq!(ledger.locked_budget(), 6_500);
    assert_eq!(ledger.committed_budget(), 0);
    assert!(ledger.verify_budget_conservation());
}

#[test]
fn gate32_readonly_probe_converges_and_escalates_conflict_arbitration() {
    let mut ledger = VoucherLedger::new(5_000).expect("valid initial budget");
    let voucher_id = 42_u128;

    ledger
        .reserve(voucher_id, EffectTier::VerifiableAtMostOnce, 1_250)
        .expect("reserve should succeed");
    // Duplicate ID must be rejected atomically without altering budget.
    assert_eq!(
        ledger.reserve(voucher_id, EffectTier::VerifiableAtMostOnce, 1_250),
        Err(LedgerError::DuplicateVoucherId(voucher_id))
    );

    ledger
        .mark_disconnect_unknown(voucher_id)
        .expect("mark_disconnect_unknown should succeed");

    // Indeterminate probe keeps the voucher in UnknownDisconnect (⊥) with budget locked.
    let still_unknown = ledger
        .apply_readonly_probe(voucher_id, ProbeResult::StillIndeterminate)
        .expect("indeterminate probe should succeed");
    assert_eq!(
        still_unknown,
        BelnapVoucherState::UnknownDisconnect {
            locked_budget: 1_250
        }
    );
    assert_eq!(ledger.locked_budget(), 1_250);
    assert_eq!(ledger.committed_budget(), 0);

    // Authoritative read-only probe converges Unknown (⊥) -> Committed (T).
    let converged = ledger
        .apply_readonly_probe(
            voucher_id,
            ProbeResult::ConfirmedCommitted {
                receipt_hash: "sha256:aaaa1111".to_string(),
            },
        )
        .expect("convergence probe should succeed");
    assert_eq!(
        converged,
        BelnapVoucherState::Committed {
            receipt_hash: "sha256:aaaa1111".to_string(),
        }
    );
    assert_eq!(ledger.available_budget(), 3_750);
    assert_eq!(ledger.locked_budget(), 0);
    assert_eq!(ledger.committed_budget(), 1_250);
    assert!(ledger.verify_budget_conservation());

    // Idempotent duplicate confirmation with the same hash stays Committed.
    let same = ledger
        .apply_readonly_probe(
            voucher_id,
            ProbeResult::ConfirmedCommitted {
                receipt_hash: "sha256:aaaa1111".to_string(),
            },
        )
        .expect("idempotent probe should succeed");
    assert_eq!(
        same,
        BelnapVoucherState::Committed {
            receipt_hash: "sha256:aaaa1111".to_string(),
        }
    );

    // Conflicting receipt hash from a second probe immediately escalates to ConflictArbitration (⊤).
    let conflict = ledger
        .apply_readonly_probe(
            voucher_id,
            ProbeResult::ConfirmedCommitted {
                receipt_hash: "sha256:bbbb2222".to_string(),
            },
        )
        .expect("conflicting probe should escalate to ConflictArbitration");
    assert_eq!(
        conflict,
        BelnapVoucherState::ConflictArbitration {
            hash_a: "sha256:aaaa1111".to_string(),
            hash_b: "sha256:bbbb2222".to_string(),
        }
    );
    assert!(ledger.verify_budget_conservation());
}

#[test]
fn gate33_dst_1000_seeds_zero_violations_and_bit_exact_determinism() {
    let run_a = dst_run(1_000);
    let run_b = dst_run(1_000);

    // Zero violations across all 1,000 seeds.
    assert_eq!(run_a.seeds_executed, 1_000);
    assert_eq!(run_a.conservation_violations, 0);
    assert_eq!(run_a.double_spends, 0);
    assert_eq!(run_a.premature_ctd_on_unknown, 0);
    assert_eq!(run_a.premature_auto_void_on_unknown, 0);

    // Exact aggregate budget conservation across all 1,000 seeds.
    let expected_total_budget = DstConfig::default().initial_budget * 1_000;
    assert_eq!(
        run_a.final_available_sum + run_a.final_locked_sum + run_a.final_committed_sum,
        expected_total_budget
    );

    // Verify all 4 fault points were actively exercised.
    for fault in [
        FaultPoint::PreWrite,
        FaultPoint::PreSend,
        FaultPoint::PreRecv,
        FaultPoint::PreCommit,
    ] {
        assert!(
            run_a.fault_counts.get(&fault).copied().unwrap_or(0) > 0,
            "expected fault point {fault:?} to be exercised"
        );
    }

    // Bit-exact determinism across two independent runs with the same seed.
    assert_eq!(run_a, run_b);
    assert_eq!(run_a.trace_digest, run_b.trace_digest);

    let json_a = serde_json::to_string(&run_a).expect("serialize run_a");
    let json_b = serde_json::to_string(&run_b).expect("serialize run_b");
    assert_eq!(json_a, json_b);

    // Verify distinct base seed produces a distinct trace digest while preserving all invariants.
    let run_alt = DstRunner::with_base_seed(0xDEAD_BEEF_CAFE_BABE).run_seeds(64);
    assert_eq!(run_alt.conservation_violations, 0);
    assert_eq!(run_alt.double_spends, 0);
    assert_ne!(run_alt.trace_digest, run_a.trace_digest);
}
