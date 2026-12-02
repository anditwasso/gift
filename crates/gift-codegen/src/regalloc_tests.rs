// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `regalloc`.

use super::*;
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

fn meta(grade: MultGrade) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        grade,
        OperandEnc::Inline3,
    )
}

fn const_i64(val: u64, flags: NodeFlags) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        flags,
        val,
        0,
    )
}

fn add_node(lhs: NodeId, rhs: NodeId) -> UpqNode {
    let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    UpqNode::new(
        OpCode::IAdd,
        meta(MultGrade::Unrestricted),
        pure,
        lhs.raw(),
        rhs.raw(),
        0,
    )
}

fn assert_no_register_conflicts(intervals: &[LiveInterval], plan: &RegAllocPlan) {
    for (i, a) in intervals.iter().enumerate() {
        let Some(Location::Reg(reg_a)) = plan.locations[a.node_id as usize] else {
            continue;
        };
        assert!(ALLOCATABLE_REGS.contains(&reg_a));
        for b in &intervals[(i + 1)..] {
            if let Some(Location::Reg(reg_b)) = plan.locations[b.node_id as usize]
                && reg_a == reg_b
            {
                assert!(
                    a.end < b.start || b.end < a.start,
                    "conflict on {reg_a}: {a:?} vs {b:?}"
                );
            }
        }
    }
}

#[test]
fn empty_and_dead_nodes_handled_cleanly() {
    let empty = UpqFunctionArena::new(1, 1);
    assert!(compute_live_intervals(&empty).is_empty());
    assert_eq!(allocate_registers(&empty).register_hit_rate_pct(), 100);

    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    let nop = cfg.emit(
        UpqNode::new(
            OpCode::Nop,
            meta(MultGrade::Unrestricted),
            NodeFlags::EMPTY,
            0,
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    let dead = cfg.emit(
        const_i64(42, NodeFlags::EMPTY.with(NodeFlags::IS_DEAD_OR_ERASED)),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let live = cfg.emit(
        const_i64(5, NodeFlags::EMPTY.with(NodeFlags::IS_PURE)),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let ret = cfg.emit(
        UpqNode::new(
            OpCode::Return,
            meta(MultGrade::Zero),
            term,
            live.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    let plan = allocate_registers(&cfg.finish(2, 1));
    assert_eq!((plan.total_values, plan.register_assigned), (1, 1));
    assert_eq!(
        (
            plan.locations[nop.index()],
            plan.locations[dead.index()],
            plan.locations[ret.index()]
        ),
        (None, None, None)
    );
    assert!(matches!(
        plan.locations[live.index()],
        Some(Location::Reg(_))
    ));
}

#[test]
fn high_pressure_spills_and_loop_back_edge_intervals_match_irc() {
    let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    let vals: Vec<NodeId> = (1u64..=12)
        .map(|i| cfg.emit(const_i64(i, pure), TY_I64, DebugSpan::DUMMY))
        .collect();
    let mut acc = vals[0];
    for &v in &vals[1..] {
        acc = cfg.emit(add_node(acc, v), TY_I64, DebugSpan::DUMMY);
    }
    cfg.emit(
        UpqNode::new(OpCode::Return, meta(MultGrade::Zero), term, acc.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    let arena = cfg.finish(3, 1);
    let intervals = compute_live_intervals(&arena);
    let plan = allocate_registers(&arena);
    assert_eq!(plan.total_values, 23);
    assert!(plan.spill_slots >= 3);
    assert_eq!(
        plan.register_assigned + (plan.spill_slots as usize),
        plan.total_values
    );
    assert_eq!(plan.used_callee_saved, CALLEE_SAVED_REGS);
    assert_no_register_conflicts(&intervals, &plan);

    let mut loop_cfg = CfgBuilder::new();
    let (lb0, lb1, lb2) = (
        loop_cfg.new_block(),
        loop_cfg.new_block(),
        loop_cfg.new_block(),
    );
    loop_cfg.switch_to_block(lb0);
    let inv = loop_cfg.emit(const_i64(7, pure), TY_I64, DebugSpan::DUMMY);
    let cond = loop_cfg.emit(const_i64(1, pure), TY_I64, DebugSpan::DUMMY);
    loop_cfg.emit(
        UpqNode::new(OpCode::Jump, meta(MultGrade::Zero), term, lb1.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    loop_cfg.switch_to_block(lb1);
    let body = loop_cfg.emit(add_node(inv, inv), TY_I64, DebugSpan::DUMMY);
    let br = loop_cfg.emit(
        UpqNode::new(
            OpCode::Branch,
            meta(MultGrade::Zero),
            term,
            cond.raw(),
            lb1.raw(),
            lb2.raw(),
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    loop_cfg.switch_to_block(lb2);
    loop_cfg.emit(
        UpqNode::new(
            OpCode::Return,
            meta(MultGrade::Zero),
            term,
            body.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    let loop_arena = loop_cfg.finish(4, 1);
    let loop_ivs = compute_live_intervals(&loop_arena);
    assert!(
        loop_ivs
            .iter()
            .find(|iv| iv.node_id == inv.raw())
            .expect("inv interval")
            .end
            >= br.raw()
    );
    let loop_plan = allocate_registers(&loop_arena);
    assert_eq!(loop_plan.spill_slots, 0);
    assert_no_register_conflicts(&loop_ivs, &loop_plan);
}
