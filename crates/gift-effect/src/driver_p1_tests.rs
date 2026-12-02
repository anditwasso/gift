// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `gift-effect::driver`.

use gift_ir::module::{TY_I64, TY_UNIT};
use gift_ir::span::{DebugSpan, FileId};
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

fn push_const(arena: &mut UpqFunctionArena, val: i64, span: (u32, u32)) -> NodeId {
    arena.push_node(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        ),
        TY_I64,
        DebugSpan::new(span.0, span.1).expect("span"),
    )
}

#[test]
fn pure_zone_a_function_passes() {
    let mut arena = UpqFunctionArena::new(1, 1);
    let c1 = push_const(&mut arena, 10, (0, 2));
    let c2 = push_const(&mut arena, 32, (5, 7));
    let sum = push_op(
        &mut arena,
        OpCode::IAdd,
        ZoneTag::ZoneA,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        c1.raw(),
        c2.raw(),
        TY_I64,
        (0, 7),
    );
    push_op(
        &mut arena,
        OpCode::Return,
        ZoneTag::ZoneA,
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
        sum.raw(),
        0,
        TY_UNIT,
        (8, 14),
    );

    let report = check_upq_function_effects(
        &arena,
        &make_sig("pure_add", ZoneTag::ZoneA, Vec::new()),
        &[],
    );
    assert!(report.is_ok() && report.inferred_effects.is_empty() && report.diagnostics.is_empty());
}

#[test]
fn unhandled_effect_is_rejected_with_diagnostic() {
    let mut arena = UpqFunctionArena::new(2, 1);
    let eff_names = vec!["Log".to_owned(), "Db".to_owned()];
    push_op(
        &mut arena,
        OpCode::EffPerform,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (10, 20),
    );
    push_op(
        &mut arena,
        OpCode::EffPerform,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY,
        1,
        0,
        TY_UNIT,
        (25, 40),
    );
    push_op(
        &mut arena,
        OpCode::Return,
        ZoneTag::ZoneB,
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
        0,
        0,
        TY_UNIT,
        (41, 47),
    );

    let report = check_upq_function_effects(
        &arena,
        &make_sig("service_step", ZoneTag::ZoneB, vec![0]),
        &eff_names,
    );
    assert!(!report.is_ok());
    assert_eq!(
        report.inferred_effects,
        vec!["Db".to_owned(), "Log".to_owned()]
    );
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code, DiagCode::EEffUndeclared);
    assert_eq!(
        report.diagnostics[0].span,
        Span::new(FileId::DUMMY, 25, 40).expect("valid span")
    );
    assert!(report.diagnostics[0].message.contains("Db"));
}

#[test]
fn zone_a_cps_effect_is_rejected() {
    let mut arena = UpqFunctionArena::new(3, 1);
    let eff_names = vec!["Suspend".to_owned()];
    push_op(
        &mut arena,
        OpCode::EffPerform,
        ZoneTag::ZoneA,
        NodeFlags::EMPTY,
        0,
        0,
        TY_UNIT,
        (12, 28),
    );
    push_op(
        &mut arena,
        OpCode::Return,
        ZoneTag::ZoneA,
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
        0,
        0,
        TY_UNIT,
        (29, 35),
    );

    let report = check_upq_function_effects(
        &arena,
        &make_sig("zone_a_bad_cps", ZoneTag::ZoneA, vec![0]),
        &eff_names,
    );
    assert!(!report.is_ok());
    assert_eq!(report.inferred_effects, vec!["Suspend".to_owned()]);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code, DiagCode::EZoneBoundary);
    assert!(report.diagnostics[0].message.contains(E_EFF_CPS_IN_NONCPS));
    assert!(report.diagnostics[0].message.contains("Suspend"));
}
