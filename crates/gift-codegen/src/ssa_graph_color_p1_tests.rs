// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `ssa_graph_color` (part 1: helpers, IRC coloring, coalescing, and spills).

use super::*;
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

pub(super) fn meta(mult: MultGrade, enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, mult, enc)
}

pub(super) fn single_block_cfg() -> CfgBuilder {
    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    cfg
}

pub(super) fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
    let node = UpqNode::new(
        op,
        meta(MultGrade::Unrestricted, OperandEnc::Inline3),
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        a,
        b,
        c,
    );
    cfg.emit(node, TY_I64, DebugSpan::DUMMY)
}

pub(super) fn emit_const(cfg: &mut CfgBuilder, val: u64) -> NodeId {
    let node = UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val,
        0,
    );
    cfg.emit(node, TY_I64, DebugSpan::DUMMY)
}

pub(super) fn emit_term(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
    let node = UpqNode::new(
        op,
        meta(MultGrade::Zero, OperandEnc::Inline3),
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
        a,
        b,
        c,
    );
    cfg.emit(node, TY_UNIT, DebugSpan::DUMMY)
}

pub(super) fn emit_phi(cfg: &mut CfgBuilder, pairs: &[u32]) -> NodeId {
    let (off, len) = cfg.push_ext_operands(pairs);
    cfg.emit(
        UpqNode::new(
            OpCode::Phi,
            meta(MultGrade::Unrestricted, OperandEnc::ExtSlice),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            off,
            len,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn graph_from_edges(nodes: &[u32], edges: &[(u32, u32)]) -> InterferenceGraph {
    let mut g = InterferenceGraph::default();
    for &n in nodes {
        g.add_node(n);
    }
    for &(u, v) in edges {
        g.add_interference(u, v);
    }
    g
}

#[test]
fn empty_arena_returns_empty_verified_plan() {
    let arena = UpqFunctionArena::new(1, 1);
    let graph = build_interference_graph(&arena);
    assert_eq!((graph.node_count(), graph.edge_count()), (0, 0));
    let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
    assert!(plan.locations.is_empty());
    assert_eq!(
        (
            plan.total_values,
            plan.spill_slots,
            plan.moves_coalesced,
            plan.register_hit_rate_pct()
        ),
        (0, 0, 0, 100)
    );
    assert!(verify_irc_coloring(&graph, &plan));
}

#[test]
fn interference_free_k_coloring_on_low_pressure_function() {
    let mut cfg = single_block_cfg();
    let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0);
    let (c1, c2) = (emit_const(&mut cfg, 10), emit_const(&mut cfg, 32));
    let sum = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), c1.raw(), 0);
    let prod = emit_pure(&mut cfg, OpCode::IMul, sum.raw(), c2.raw(), 0);
    let ret = emit_term(&mut cfg, OpCode::Return, prod.raw(), 0, 0);
    let arena = cfg.finish(10, 1);
    let (graph, plan) = (
        build_interference_graph(&arena),
        allocate_registers_irc(&arena, ALLOCATABLE_REGS.len()),
    );
    assert_eq!(
        (
            plan.total_values,
            plan.register_assigned,
            plan.spill_slots,
            plan.actual_spills
        ),
        (5, 5, 0, 0)
    );
    assert_eq!(
        (plan.register_hit_rate_pct(), plan.locations[ret.index()]),
        (100, None)
    );
    assert!(verify_irc_coloring(&graph, &plan));
}

#[test]
fn briggs_george_coalesces_phi_and_cast_moves() {
    let mut cfg = CfgBuilder::new();
    let (b0, b1, b2, b3) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );
    for (src, dst) in [(b0, b1), (b0, b2), (b1, b3), (b2, b3)] {
        cfg.add_edge(src, dst);
    }
    cfg.switch_to_block(b0);
    let cond = emit_const(&mut cfg, 1);
    emit_term(&mut cfg, OpCode::Branch, cond.raw(), b1.raw(), b2.raw());
    cfg.switch_to_block(b1);
    let v_left = emit_const(&mut cfg, 100);
    emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);
    cfg.switch_to_block(b2);
    let v_right = emit_const(&mut cfg, 200);
    emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);
    cfg.switch_to_block(b3);
    let phi = emit_phi(&mut cfg, &[b1.raw(), v_left.raw(), b2.raw(), v_right.raw()]);
    let widened = emit_pure(&mut cfg, OpCode::SExt, phi.raw(), 0, 0);
    emit_term(&mut cfg, OpCode::Return, widened.raw(), 0, 0);
    let arena = cfg.finish(11, 1);
    let graph = build_interference_graph(&arena);
    assert!(graph.move_edges.len() >= 3);
    let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
    assert!(plan.moves_coalesced > 0 && plan.spill_slots == 0);
    assert_eq!(plan.locations[v_left.index()], plan.locations[phi.index()]);
    assert_eq!(plan.locations[phi.index()], plan.locations[widened.index()]);
    assert!(verify_irc_coloring(&graph, &plan));
}

#[test]
fn select_and_bitcast_moves_coalesce_without_conflicts() {
    let mut cfg = single_block_cfg();
    let (cond, a, b) = (
        emit_const(&mut cfg, 1),
        emit_const(&mut cfg, 7),
        emit_const(&mut cfg, 9),
    );
    let sel = emit_pure(&mut cfg, OpCode::Select, cond.raw(), a.raw(), b.raw());
    let cast = emit_pure(&mut cfg, OpCode::BitCast, sel.raw(), 0, 0);
    emit_term(&mut cfg, OpCode::Return, cast.raw(), 0, 0);
    let arena = cfg.finish(12, 1);
    let (graph, plan) = (
        build_interference_graph(&arena),
        allocate_registers_irc(&arena, ALLOCATABLE_REGS.len()),
    );
    assert!(plan.moves_coalesced > 0 && plan.spill_slots == 0);
    assert_eq!(plan.locations[sel.index()], plan.locations[cast.index()]);
    assert!(verify_irc_coloring(&graph, &plan));
}

#[test]
fn high_pressure_k12_clique_spills_deterministically_on_k9() {
    let mut cfg = single_block_cfg();
    let vals: Vec<NodeId> = (1u64..=12).map(|i| emit_const(&mut cfg, i)).collect();
    let mut acc = vals[0];
    for &v in &vals[1..] {
        acc = emit_pure(&mut cfg, OpCode::IAdd, acc.raw(), v.raw(), 0);
    }
    emit_term(&mut cfg, OpCode::Return, acc.raw(), 0, 0);
    let arena = cfg.finish(13, 1);
    let graph = build_interference_graph(&arena);
    for (i, &u) in vals.iter().enumerate() {
        for &v in &vals[(i + 1)..] {
            assert!(graph.interferes(u.raw(), v.raw()));
        }
    }
    let plan = allocate_registers_irc(&arena, 9);
    assert_eq!(plan, allocate_registers_irc(&arena, 9));
    assert!(plan.spill_slots >= 3 && plan.actual_spills >= 3 && plan.potential_spills >= 3);
    assert_eq!(
        plan.register_assigned + plan.actual_spills,
        plan.total_values
    );
    assert_eq!(plan.used_callee_saved, CALLEE_SAVED_REGS.to_vec());
    assert!(verify_irc_coloring(&graph, &plan));
}
