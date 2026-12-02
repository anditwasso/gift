// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `egraph` (part 1: core EGraph & fuel exhaustion).

use super::*;
use crate::module::{CfgBuilder, TY_UNIT};

pub(super) fn add(eg: &mut EGraph, n: ENode) -> EClassId {
    eg.add(n).expect("add enode")
}

pub(super) fn emit_param(b: &mut CfgBuilder, index: u32) -> NodeId {
    b.emit(
        make_inline_op(OpCode::Param, ZoneTag::ZoneA, false, true, index, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_const_int(b: &mut CfgBuilder, val: i64) -> NodeId {
    b.emit(
        make_const_int(ZoneTag::ZoneA, false, val),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_binop(b: &mut CfgBuilder, op: OpCode, a: NodeId, rhs: NodeId) -> NodeId {
    b.emit(
        make_inline_op(
            op,
            ZoneTag::ZoneA,
            false,
            op.is_pure(),
            a.raw(),
            rhs.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn build_single_block(
    fn_id: u32,
    build_ret: impl FnOnce(&mut CfgBuilder) -> NodeId,
) -> UpqFunctionArena {
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    let ret_val = build_ret(&mut b);
    b.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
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
    b.finish(u64::from(fn_id), 1)
}

#[test]
fn congruence_closure_merges_parent_enodes() {
    let mut eg = EGraph::new(EGraphConfig::default());
    let (a, b, c) = (
        add(&mut eg, ENode::Var(0)),
        add(&mut eg, ENode::Var(1)),
        add(&mut eg, ENode::Var(2)),
    );
    let (add_ac, add_bc) = (
        add(&mut eg, ENode::Add(a, c)),
        add(&mut eg, ENode::Add(b, c)),
    );
    assert!(!eg.equiv(add_ac, add_bc));
    eg.union(a, b);
    eg.rebuild();
    assert!(eg.equiv(a, b));
    assert!(eg.equiv(add_ac, add_bc));
}

#[test]
fn unsound_div_cancel_and_trapping_shift_strength_reduction_are_rejected() {
    let mut eg = EGraph::new(EGraphConfig::default());
    let (a, four, one) = (
        add(&mut eg, ENode::Var(0)),
        add(&mut eg, ENode::ConstInt(4)),
        add(&mut eg, ENode::ConstInt(1)),
    );
    let mul4 = add(&mut eg, ENode::Mul(a, four));
    let div4 = add(&mut eg, ENode::SDiv(mul4, four));
    let dbl = add(&mut eg, ENode::Add(a, a));
    let div1 = add(&mut eg, ENode::SDiv(a, one));

    let _ = eg.saturate();
    // (a * 4) / 4 must NOT cancel to `a` (unsound on overflow).
    assert!(!eg.equiv(div4, a));
    // Trapping `a * 4` and `a + a` must NOT rewrite to `Shl`.
    let best = eg.extract(&CostModel::default());
    assert!(!matches!(best[&eg.canonicalize(mul4)].1, ENode::Shl(_, _)));
    assert!(!matches!(best[&eg.canonicalize(dbl)].1, ENode::Shl(_, _)));
    // Sound `a / 1 -> a` MUST still hold.
    assert!(eg.equiv(div1, a));
    assert_eq!(best[&eg.canonicalize(div1)], (1, ENode::Var(0)));
}

#[test]
fn identity_x_sub_x_equals_zero() {
    let mut eg = EGraph::new(EGraphConfig::default());
    let x = add(&mut eg, ENode::Var(7));
    let sub = add(&mut eg, ENode::Sub(x, x));
    assert!(!eg.saturate().fuel_exhausted);
    let best = eg.extract(&CostModel::default());
    assert_eq!(best[&eg.canonicalize(sub)], (1, ENode::ConstInt(0)));
}

#[test]
fn overflow_constant_folding_skips_wrapping_for_trapping_ops() {
    let mut eg = EGraph::new(EGraphConfig::default());
    let cmax = add(&mut eg, ENode::ConstInt(i64::MAX));
    let cmin = add(&mut eg, ENode::ConstInt(i64::MIN));
    let c1 = add(&mut eg, ENode::ConstInt(1));
    let c2 = add(&mut eg, ENode::ConstInt(2));
    let ovf_add = add(&mut eg, ENode::Add(cmax, c1));
    let ovf_sub = add(&mut eg, ENode::Sub(cmin, c1));
    let ovf_mul = add(&mut eg, ENode::Mul(cmax, c2));
    let ovf_neg = add(&mut eg, ENode::Neg(cmin));
    let safe_add = add(&mut eg, ENode::Add(c1, c2));

    assert!(!eg.saturate().fuel_exhausted);
    let best = eg.extract(&CostModel::default());
    assert!(!matches!(
        best[&eg.canonicalize(ovf_add)].1,
        ENode::ConstInt(_)
    ));
    assert!(!matches!(
        best[&eg.canonicalize(ovf_sub)].1,
        ENode::ConstInt(_)
    ));
    assert!(!matches!(
        best[&eg.canonicalize(ovf_mul)].1,
        ENode::ConstInt(_)
    ));
    assert!(!matches!(
        best[&eg.canonicalize(ovf_neg)].1,
        ENode::ConstInt(_)
    ));
    assert_eq!(best[&eg.canonicalize(safe_add)], (1, ENode::ConstInt(3)));
}

#[test]
fn fuel_exhaustion_is_fail_closed() {
    let mut arena = build_single_block(10, |b| {
        let (a, c2) = (emit_param(b, 0), emit_const_int(b, 2));
        let (m1, m2) = (
            emit_binop(b, OpCode::IMul, a, c2),
            emit_binop(b, OpCode::IMul, a, c2),
        );
        emit_binop(b, OpCode::IAdd, m1, m2)
    });
    let snapshot = arena.clone();
    let stats = optimize_function_egraph(
        &mut arena,
        EGraphConfig {
            max_enodes: 2,
            max_iters: 4,
        },
    );
    assert!(stats.fuel_exhausted);
    assert_eq!(stats.nodes_rewritten, 0);
    assert_eq!(arena, snapshot);
    assert!(arena.validate());
}
