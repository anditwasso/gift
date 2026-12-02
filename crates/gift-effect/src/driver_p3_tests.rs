// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 3) for `gift-effect::driver`.

use gift_ir::module::{TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeMeta, OperandEnc, UnwindTier, UpqNode};

use super::*;

fn make_sig_with_id(
    fn_def_id: u64,
    name: &str,
    zone: ZoneTag,
    declared_effects: Vec<u32>,
) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: name.to_owned(),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone,
        forbid_cow_clone: zone == ZoneTag::ZoneA,
        declared_effects,
        unwind_tier: UnwindTier::NoUnwind,
    }
}

fn push_op(
    arena: &mut UpqFunctionArena,
    op: OpCode,
    zone: ZoneTag,
    flags: NodeFlags,
    a: u32,
    b: u32,
    ty: gift_ir::upq::TypeId,
    span: (u32, u32),
) -> NodeId {
    let meta = NodeMeta::pack(
        zone,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    arena.push_node(
        UpqNode::new(op, meta, flags, a, b, 0),
        ty,
        DebugSpan::new(span.0, span.1).expect("span"),
    )
}

#[test]
fn module_effects_propagates_callee_effects_and_respects_handlers_and_zone_b_builtins() {
    let mut module = UpqModule::new("interproc_eff_mod");
    module.effect_names = vec!["Db".to_owned()];
    module
        .fn_sigs
        .push(make_sig_with_id(1, "db_write", ZoneTag::ZoneB, vec![0]));
    module.fn_sigs.push(make_sig_with_id(
        2,
        "bad_caller",
        ZoneTag::ZoneB,
        Vec::new(),
    ));
    module.fn_sigs.push(make_sig_with_id(
        3,
        "handled_caller",
        ZoneTag::ZoneB,
        Vec::new(),
    ));
    module
        .fn_sigs
        .push(make_sig_with_id(4, "print_i64", ZoneTag::ZoneB, Vec::new()));
    module.fn_sigs.push(make_sig_with_id(
        5,
        "zone_b_printer",
        ZoneTag::ZoneB,
        Vec::new(),
    ));

    let mut a1 = UpqFunctionArena::new(1, 1);
    push_op(
        &mut a1,
        OpCode::EffPerform,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (0, 5),
    );
    module.functions.push(a1);

    let mut a2 = UpqFunctionArena::new(2, 1);
    push_op(
        &mut a2,
        OpCode::Call,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        1,
        NodeId::NONE.raw(),
        TY_I64,
        (10, 20),
    );
    module.functions.push(a2);

    let mut a3 = UpqFunctionArena::new(3, 1);
    push_op(
        &mut a3,
        OpCode::EffHandle,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (0, 5),
    );
    push_op(
        &mut a3,
        OpCode::Call,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        1,
        NodeId::NONE.raw(),
        TY_I64,
        (6, 15),
    );
    module.functions.push(a3);

    let mut a5 = UpqFunctionArena::new(5, 1);
    push_op(
        &mut a5,
        OpCode::Call,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        4,
        NodeId::NONE.raw(),
        TY_UNIT,
        (0, 8),
    );
    module.functions.push(a5);

    let report = check_upq_module_effects(&module);
    assert!(!report.is_ok());
    assert_eq!(
        report.diagnostics.len(),
        1,
        "only bad_caller should fail, got {:?}",
        report.diagnostics
    );
    assert!(report.diagnostics[0].message.contains("bad_caller"));
    assert!(report.diagnostics[0].message.contains("Db"));
}

#[test]
fn function_effect_summaries_project_inferred_and_discharged_rows_symmetrically() {
    let mut module = UpqModule::new("eff_obs_mod");
    module.effect_names = vec!["Db".to_string(), "Audit".to_string()];

    let sig = make_sig_with_id(10, "settle_order", ZoneTag::ZoneB, vec![0]);
    module.fn_sigs.push(sig);

    let mut arena = UpqFunctionArena::new(10, 1);
    push_op(
        &mut arena,
        OpCode::EffHandle,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        1,
        NodeId::NONE.raw(),
        TY_UNIT,
        (0, 5),
    );
    push_op(
        &mut arena,
        OpCode::EffPerform,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        1,
        NodeId::NONE.raw(),
        TY_UNIT,
        (5, 10),
    );
    push_op(
        &mut arena,
        OpCode::EffPerform,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        NodeId::NONE.raw(),
        TY_UNIT,
        (10, 15),
    );
    module.functions.push(arena);

    let report = check_upq_module_effects(&module);
    assert!(
        report.is_ok(),
        "unexpected errors: {:?}",
        report.diagnostics
    );
    assert_eq!(report.function_summaries.len(), 1);
    let summary = &report.function_summaries[0];
    assert_eq!(summary.fn_name, "settle_order");
    assert_eq!(summary.inferred_effects, vec!["Db".to_string()]);
    assert_eq!(summary.discharged_effects, vec!["Audit".to_string()]);
    assert!(summary.to_lsp_hover().contains("! Db"));
    assert!(
        summary
            .to_json_summary()
            .contains("\"discharged_effects\":[\"Audit\"]")
    );
}
