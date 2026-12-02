// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `gift-effect::persisted_cps`.

use super::*;

fn sample_v1_schema() -> StateMachineSchema {
    let s0 = StateSchema::new(
        0,
        "AwaitPayment",
        vec![
            FieldSchema::required(1, "order_id", "U64"),
            FieldSchema::required(2, "amount_cents", "U64"),
        ],
    )
    .with_tombstone(99);
    let s1 = StateSchema::new(
        1,
        "Settled",
        vec![FieldSchema::required(1, "receipt_id", "Bytes")],
    );
    StateMachineSchema::new("PaymentFlow", 1, vec![s0, s1]).with_tombstoned_state(9)
}

#[test]
fn epoch_compat_classifier_all_three_classes() {
    let v1 = sample_v1_schema();
    let mut v2_eq = v1.clone();
    v2_eq.epoch_id = 2;
    let c_eq = EpochCompatClassifier::classify(&v1, &v2_eq);
    assert_eq!(
        (&c_eq, EpochCompatClassifier::select_strategy(&c_eq, false)),
        (
            &EpochCompatClass::LayoutEquivalent,
            UpgradeStrategy::DirectNative
        )
    );

    let mut v2_add = v1.clone();
    v2_add.epoch_id = 2;
    v2_add.states.get_mut(&0).expect("s0").fields.insert(
        3,
        FieldSchema::with_default(3, "currency", "Str", b"USD".to_vec()),
    );
    v2_add
        .states
        .insert(2, StateSchema::new(2, "Refunded", vec![]));
    let c_add = EpochCompatClassifier::classify(&v1, &v2_add);
    assert_eq!(
        (
            &c_add,
            EpochCompatClassifier::select_strategy(&c_add, false)
        ),
        (
            &EpochCompatClass::AdditiveDefault,
            UpgradeStrategy::AdditiveDefaultLoad
        )
    );

    let mut v2_brk = v1.clone();
    let s0 = v2_brk.states.get_mut(&0).expect("s0");
    s0.fields.get_mut(&2).expect("f2").type_fingerprint = "Decimal<2>".to_owned();
    s0.fields
        .insert(4, FieldSchema::required(4, "risk_score", "U32"));
    s0.fields
        .insert(99, FieldSchema::with_default(99, "reused", "U8", vec![0]));
    let c_brk = EpochCompatClassifier::classify(&v1, &v2_brk);
    match &c_brk {
        EpochCompatClass::RequiresEpochLens { reasons } => {
            assert!(reasons.contains(&EpochIncompatReason::FieldTypeChanged {
                state_tag: 0,
                field_tag: 2,
                v1_type: "U64".to_owned(),
                v2_type: "Decimal<2>".to_owned()
            }));
            assert!(
                reasons.contains(&EpochIncompatReason::AddedFieldMissingDefault {
                    state_tag: 0,
                    field_tag: 4
                })
            );
            assert!(
                reasons.contains(&EpochIncompatReason::TombstonedFieldTagReused {
                    state_tag: 0,
                    field_tag: 99
                })
            );
        }
        other => panic!("expected RequiresEpochLens, got {other:?}"),
    }
    assert_eq!(
        EpochCompatClassifier::select_strategy(&c_brk, true),
        UpgradeStrategy::VerifiedEpochLens
    );
    assert_eq!(
        EpochCompatClassifier::select_strategy(&c_brk, false),
        UpgradeStrategy::WasmDetBlueGreenDrain
    );

    let mut v2_rm = v1.clone();
    v2_rm.states.remove(&1);
    v2_rm
        .states
        .insert(9, StateSchema::new(9, "Resurrected", vec![]));
    match EpochCompatClassifier::classify(&v1, &v2_rm) {
        EpochCompatClass::RequiresEpochLens { reasons } => {
            assert!(reasons.contains(&EpochIncompatReason::StateRemoved { state_tag: 1 }));
            assert!(reasons.contains(&EpochIncompatReason::TombstonedStateReused { state_tag: 9 }));
        }
        other => panic!("expected RequiresEpochLens, got {other:?}"),
    }
}

#[test]
fn calm_3tier_rtt_synthesis_all_three_tiers() {
    let empty = synthesize_calm_rtt_tier(&[]);
    assert_eq!(
        (empty.tier, empty.min_rtt),
        (CalmRttTier::ZeroRttMonotone, 0)
    );

    let t0 = synthesize_calm_rtt_tier(&[
        DistributedOp::monotone("g_counter_inc"),
        DistributedOp::from_effect_label("or-set.add"),
        DistributedOp::from_effect_label("outbox_enqueue"),
    ]);
    assert_eq!(
        (t0.tier, t0.min_rtt, t0.monotone_ops.len()),
        (CalmRttTier::ZeroRttMonotone, 0, 3)
    );
    assert!(!t0.tier.requires_coordination() && !t0.tier.uses_escrow());

    let t1 = synthesize_calm_rtt_tier(&[
        DistributedOp::monotone("append_audit"),
        DistributedOp::escrow("inventory_reserve", 100, 25),
        DistributedOp::from_effect_label("rate_limit_debit"),
    ]);
    assert_eq!((t1.tier, t1.min_rtt), (CalmRttTier::ZeroRttEscrow, 0));
    assert!(t1.tier.uses_escrow() && !t1.tier.requires_coordination());
    assert_eq!(t1.escrow_ops, vec!["inventory_reserve", "rate_limit_debit"]);

    let t2_exhausted =
        synthesize_calm_rtt_tier(&[DistributedOp::escrow("inventory_reserve", 10, 25)]);
    assert_eq!(
        (t2_exhausted.tier, t2_exhausted.min_rtt),
        (CalmRttTier::CoordinationBarrier, 1)
    );
    assert!(t2_exhausted.tier.requires_coordination());

    let t2 = synthesize_calm_rtt_tier(&[
        DistributedOp::barrier("dist_mutex"),
        DistributedOp::from_effect_label("global_read"),
        DistributedOp::from_effect_label("..r"),
        DistributedOp::from_effect_label("unknown_opaque_effect"),
    ]);
    assert_eq!(
        (t2.tier, t2.min_rtt, t2.barrier_ops.len()),
        (CalmRttTier::CoordinationBarrier, 1, 4)
    );
}

#[test]
fn calm_3tier_composition_monotonicity_and_lattice_laws() {
    let tiers = [
        CalmRttTier::ZeroRttMonotone,
        CalmRttTier::ZeroRttEscrow,
        CalmRttTier::CoordinationBarrier,
    ];
    for &a in &tiers {
        assert_eq!(a.join(a), a);
        assert_eq!(a.join(CalmRttTier::ZeroRttMonotone), a);
        assert_eq!(
            a.join(CalmRttTier::CoordinationBarrier),
            CalmRttTier::CoordinationBarrier
        );
        for &b in &tiers {
            assert_eq!(a.join(b), b.join(a));
            assert!(a.join(b) >= a && a.join(b) >= b);
            for &c in &tiers {
                assert_eq!(a.join(b).join(c), a.join(b.join(c)));
            }
        }
    }
    let ops_a = vec![DistributedOp::monotone("crdt_put")];
    let ops_b = vec![DistributedOp::escrow("quota_debit", 50, 10)];
    let ops_c = vec![DistributedOp::barrier("linearizable_cas")];
    let (va, vb, vc) = (
        synthesize_calm_rtt_tier(&ops_a),
        synthesize_calm_rtt_tier(&ops_b),
        synthesize_calm_rtt_tier(&ops_c),
    );
    let v_ab = va.compose(&vb);
    assert_eq!(v_ab.tier, CalmRttTier::ZeroRttEscrow);
    assert!(v_ab.tier >= va.tier && v_ab.tier >= vb.tier);

    let v_abc = v_ab.compose(&vc);
    assert_eq!(
        (v_abc.tier, v_abc.min_rtt),
        (CalmRttTier::CoordinationBarrier, 1)
    );
    assert!(v_abc.tier >= v_ab.tier && v_abc.min_rtt >= v_ab.min_rtt);

    let concat = [ops_a, ops_b, ops_c].concat();
    assert_eq!(v_abc, synthesize_calm_rtt_tier(&concat));
}
