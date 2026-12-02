// SPDX-License-Identifier: MPL-2.0
//! Integration tests for D05 Recovery Algebra (`R1`–`R8`), `IdempotencyKey` epoch hygiene,
//! and deterministic CLI/LSP observability projection in `gift-effect`.

use gift_effect::persisted_cps::{
    IdempotencyComponentKind, IdempotencyKeyComponent, IdempotencyKeySchema,
};
use gift_effect::recovery::{
    CompensateSpec, ERR_COMPENSATE_NON_IDEMPOTENT, ERR_INVALID_NESTING, ERR_NESTED_COMPENSATE,
    ERR_RETRY_NON_IDEMPOTENT, ERR_UNBOUNDED_RECURSION, IdempotencyKind, RecoveryCombinator,
    RetrySpec,
};
use gift_effect::{
    Outcome4Tag, RecoveryPolicySpec, check_recovery_and_idempotency, check_upq_module_effects,
};
use gift_ir::diag::{DiagCode, DiagSeverity};
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

fn make_effectful_module(reverse_order: bool) -> UpqModule {
    let mut module = UpqModule::new("recovery_demo");
    module.intern_default_types();
    module.effect_names.push(String::from("Db"));
    module.effect_names.push(String::from("Audit"));

    let build_fn = |fn_def_id: u64, eff_idx: u32| {
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let _ = cfg.emit(
            UpqNode::new(
                OpCode::EffPerform,
                NodeMeta::pack(
                    ZoneTag::ZoneB,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
                eff_idx,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let ret_val = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneB,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _ = cfg.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneB,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                ret_val.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        cfg.finish(fn_def_id, 1)
    };

    let sig_a = IrFnSig {
        fn_def_id: 1,
        name: String::from("charge_card"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneB,
        forbid_cow_clone: false,
        declared_effects: vec![0],
        unwind_tier: UnwindTier::NoUnwind,
    };
    let sig_b = IrFnSig {
        fn_def_id: 2,
        name: String::from("write_audit"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneB,
        forbid_cow_clone: false,
        declared_effects: vec![1],
        unwind_tier: UnwindTier::NoUnwind,
    };
    let arena_a = build_fn(1, 0);
    let arena_b = build_fn(2, 1);

    if reverse_order {
        module.fn_sigs.push(sig_b);
        module.fn_sigs.push(sig_a);
        module.functions.push(arena_b);
        module.functions.push(arena_a);
    } else {
        module.fn_sigs.push(sig_a);
        module.fn_sigs.push(sig_b);
        module.functions.push(arena_a);
        module.functions.push(arena_b);
    }
    module
}

#[test]
fn retry_non_idempotent_rejected_and_compensator_idempotency_enforced() {
    let module = make_effectful_module(false);
    let policies = vec![
        RecoveryPolicySpec {
            fn_name: String::from("charge_card"),
            retry: Some(RetrySpec {
                idempotency: IdempotencyKind::NonIdempotent,
                has_idempotency_key: false,
                key_uses_code_epoch: false,
                max_attempts: 3,
                intercepts_cancel_or_halt: false,
                target_tag: Outcome4Tag::Fail,
            }),
            compensate: Some(CompensateSpec {
                forward_idempotency: IdempotencyKind::Compensatable,
                compensator_idempotency: IdempotencyKind::NonIdempotent,
                compensator_has_key: false,
                key_uses_code_epoch: false,
                inside_parallel_fanout: false,
            }),
            ..RecoveryPolicySpec::default()
        },
        RecoveryPolicySpec {
            fn_name: String::from("write_audit"),
            retry: Some(RetrySpec {
                idempotency: IdempotencyKind::KeyedIdempotent,
                has_idempotency_key: true,
                key_uses_code_epoch: false,
                max_attempts: 3,
                intercepts_cancel_or_halt: false,
                target_tag: Outcome4Tag::Fail,
            }),
            ..RecoveryPolicySpec::default()
        },
    ];

    let diags = check_recovery_and_idempotency(&module, &policies);
    assert_eq!(diags.len(), 2, "expected R1 + R2 errors, got: {diags:?}");
    assert!(diags.iter().all(|d| d.severity == DiagSeverity::Error));
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains(ERR_RETRY_NON_IDEMPOTENT)),
        "expected {ERR_RETRY_NON_IDEMPOTENT} in {diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains(ERR_COMPENSATE_NON_IDEMPOTENT)),
        "expected {ERR_COMPENSATE_NON_IDEMPOTENT} in {diags:?}"
    );
}

#[test]
fn nesting_matrix_rejects_forbidden_compositions_and_allows_valid_ones() {
    let module = make_effectful_module(false);
    let policies = vec![RecoveryPolicySpec {
        fn_name: String::from("charge_card"),
        nestings: vec![
            (RecoveryCombinator::Retry, RecoveryCombinator::Retry),
            (
                RecoveryCombinator::Compensate,
                RecoveryCombinator::Compensate,
            ),
            (
                RecoveryCombinator::CircuitBreaker,
                RecoveryCombinator::Retry,
            ),
            (
                RecoveryCombinator::Retry,
                RecoveryCombinator::CircuitBreaker,
            ),
            (RecoveryCombinator::Timeout, RecoveryCombinator::Retry),
        ],
        ..RecoveryPolicySpec::default()
    }];

    let diags = check_recovery_and_idempotency(&module, &policies);
    assert_eq!(
        diags.len(),
        3,
        "expected 3 forbidden nestings, got: {diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains(ERR_UNBOUNDED_RECURSION)),
        "expected Retry(Retry) rejection in {diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains(ERR_NESTED_COMPENSATE)),
        "expected Compensate(Compensate) rejection in {diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains(ERR_INVALID_NESTING)),
        "expected CircuitBreaker(Retry) rejection in {diags:?}"
    );
}

#[test]
fn idempotency_key_embedding_code_epoch_emits_eupg_idempotency_epoch() {
    let module = make_effectful_module(false);
    let bad_schema = IdempotencyKeySchema::new(vec![
        IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
        IdempotencyKeyComponent::new("code_epoch", IdempotencyComponentKind::CodeEpoch),
    ]);
    let good_schema = IdempotencyKeySchema::new(vec![
        IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
        IdempotencyKeyComponent::new("op", IdempotencyComponentKind::OperationName),
    ]);

    let policies = vec![
        RecoveryPolicySpec {
            fn_name: String::from("charge_card"),
            idempotency_key: Some(bad_schema),
            ..RecoveryPolicySpec::default()
        },
        RecoveryPolicySpec {
            fn_name: String::from("write_audit"),
            idempotency_key: Some(good_schema),
            ..RecoveryPolicySpec::default()
        },
    ];

    let diags = check_recovery_and_idempotency(&module, &policies);
    assert_eq!(
        diags.len(),
        1,
        "expected 1 epoch-hygiene error, got: {diags:?}"
    );
    assert_eq!(diags[0].code, DiagCode::EUpgIdempotencyEpoch);
}

#[test]
fn observability_json_and_lsp_hover_are_byte_identical_across_runs() {
    let mod_forward = make_effectful_module(false);
    let mod_reverse = make_effectful_module(true);

    let report_a1 = check_upq_module_effects(&mod_forward);
    let report_a2 = check_upq_module_effects(&mod_forward);
    let report_b = check_upq_module_effects(&mod_reverse);

    assert!(report_a1.is_ok());
    assert!(report_b.is_ok());

    let json_a1 = report_a1.to_observability_json();
    let json_a2 = report_a2.to_observability_json();
    let json_b = report_b.to_observability_json();

    assert_eq!(json_a1, json_a2);
    assert_eq!(
        json_a1, json_b,
        "to_observability_json must be invariant to module function insertion order"
    );
    assert!(json_a1.contains("\"charge_card\""));
    assert!(json_a1.contains("\"write_audit\""));

    for (s1, s2) in report_a1
        .function_summaries
        .iter()
        .zip(report_a2.function_summaries.iter())
    {
        assert_eq!(s1.to_lsp_hover(), s2.to_lsp_hover());
    }
}
