// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `gift-effect::driver`.

use gift_ir::module::TY_UNIT;
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeMeta, OperandEnc, UnwindTier, UpqNode};

use super::*;
use gift_ir::module::TY_I64;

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

fn make_sig(name: &str, zone: ZoneTag, declared_effects: Vec<u32>) -> IrFnSig {
    make_sig_with_id(1, name, zone, declared_effects)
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

/// Updated from the old order-insensitive test: `EffHandle` must be installed *before*
/// `EffPerform` in straight-line code to discharge that effect.
#[test]
fn locally_handled_effect_is_discharged() {
    let mut arena = UpqFunctionArena::new(4, 1);
    let eff_names = vec!["Db".to_owned()];
    push_op(
        &mut arena,
        OpCode::EffHandle,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (0, 10),
    );
    push_op(
        &mut arena,
        OpCode::EffPerform,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (11, 20),
    );

    let report = check_upq_function_effects(
        &arena,
        &make_sig("handled_db", ZoneTag::ZoneB, Vec::new()),
        &eff_names,
    );
    assert!(report.is_ok() && report.inferred_effects.is_empty() && report.diagnostics.is_empty());
}

#[test]
fn eff_handle_after_perform_does_not_retroactively_discharge() {
    let mut arena = UpqFunctionArena::new(6, 1);
    let eff_names = vec!["Db".to_owned()];
    push_op(
        &mut arena,
        OpCode::EffPerform,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (0, 10),
    );
    push_op(
        &mut arena,
        OpCode::EffHandle,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (11, 20),
    );

    let report = check_upq_function_effects(
        &arena,
        &make_sig("late_handler", ZoneTag::ZoneB, Vec::new()),
        &eff_names,
    );
    assert!(
        !report.is_ok(),
        "late EffHandle must not retroactively discharge earlier EffPerform"
    );
    assert_eq!(report.inferred_effects, vec!["Db".to_owned()]);
    assert!(report.diagnostics.iter().any(|d| d.message.contains("Db")));
}

#[test]
fn zone_bridge_in_zone_a_is_rejected() {
    let mut arena = UpqFunctionArena::new(5, 1);
    push_op(
        &mut arena,
        OpCode::ZoneBridge,
        ZoneTag::ZoneA,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (4, 18),
    );

    let report = check_upq_function_effects(
        &arena,
        &make_sig("zone_a_bridge", ZoneTag::ZoneA, Vec::new()),
        &[],
    );
    assert!(!report.is_ok());
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code, DiagCode::EZoneBoundary);
    assert!(report.diagnostics[0].message.contains("ZoneBridge"));
}
