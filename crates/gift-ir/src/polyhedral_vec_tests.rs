// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `polyhedral_vec`.

use super::*;
use crate::span::DebugSpan;
use crate::upq::{BlockSpan, MultGrade, NodeMeta};

fn push_pure(arena: &mut UpqFunctionArena, op: OpCode, a: u32, b: u32) -> NodeId {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let node = UpqNode::new(
        op,
        meta,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        a,
        b,
        NodeId::NONE.raw(),
    );
    arena.push_node(node, TypeId(1), DebugSpan::default())
}

fn push_params(arena: &mut UpqFunctionArena, range: std::ops::Range<u32>) -> Vec<NodeId> {
    range
        .map(|idx| push_pure(arena, OpCode::Param, idx, NodeId::NONE.raw()))
        .collect()
}

fn seal_block(arena: &mut UpqFunctionArena) -> BlockId {
    arena.push_block(BlockSpan::new(
        0,
        u32::try_from(arena.node_count()).expect("fits in u32"),
    ))
}

fn build_four_wide_arith_arena(
    func_id: u32,
) -> (UpqFunctionArena, BlockId, Vec<NodeId>, Vec<NodeId>) {
    let mut arena = UpqFunctionArena::new(u64::from(func_id), 1);
    let (a, b) = (push_params(&mut arena, 0..4), push_params(&mut arena, 4..8));
    let sums: Vec<_> = (0..4)
        .map(|k| push_pure(&mut arena, OpCode::IAdd, a[k].raw(), b[k].raw()))
        .collect();
    let prods: Vec<_> = (0..4)
        .map(|k| push_pure(&mut arena, OpCode::IMul, sums[k].raw(), a[k].raw()))
        .collect();
    let block_id = seal_block(&mut arena);
    (arena, block_id, sums, prods)
}

fn build_dep_chain_arena(func_id: u32, depth: usize) -> UpqFunctionArena {
    let mut arena = UpqFunctionArena::new(u64::from(func_id), 1);
    let p = push_params(&mut arena, 0..2);
    let mut prev = p[0];
    for _ in 0..depth {
        prev = push_pure(&mut arena, OpCode::IAdd, prev.raw(), p[1].raw());
    }
    seal_block(&mut arena);
    arena
}

fn build_two_wide_imul_arena(func_id: u32, include_add: bool) -> (UpqFunctionArena, Vec<NodeId>) {
    let mut arena = UpqFunctionArena::new(u64::from(func_id), 1);
    let p = push_params(&mut arena, 0..4);
    if include_add {
        push_pure(&mut arena, OpCode::IAdd, p[0].raw(), p[2].raw());
        push_pure(&mut arena, OpCode::IAdd, p[1].raw(), p[3].raw());
    }
    let muls = vec![
        push_pure(&mut arena, OpCode::IMul, p[0].raw(), p[2].raw()),
        push_pure(&mut arena, OpCode::IMul, p[1].raw(), p[3].raw()),
    ];
    seal_block(&mut arena);
    (arena, muls)
}

#[test]
fn test_gcd_independence_even_vs_odd() {
    let (a, b) = (
        AffineExpr::new(0, vec![2], 0),
        AffineExpr::new(0, vec![2], 1),
    );
    assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
}

#[test]
fn test_gcd_independence_multidimensional() {
    let (a, b) = (
        AffineExpr::new(7, vec![4, 6], 0),
        AffineExpr::new(7, vec![4, 6], 1),
    );
    assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
}

#[test]
fn test_gcd_disjoint_base_symbols() {
    let (a, b) = (
        AffineExpr::new(1, vec![1], 0),
        AffineExpr::new(2, vec![1], 0),
    );
    assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
}

#[test]
fn test_banerjee_disjoint_interval_independence() {
    let (a, b) = (
        AffineExpr::new(0, vec![1], 0),
        AffineExpr::new(0, vec![1], 100),
    );
    let bounds = [LoopBound::new(0, 49)];
    assert_eq!(banerjee_bounds(&a, &b, &bounds), Some((-49, 49)));
    assert_eq!(
        banerjee_dependence_test(&a, &b, &bounds),
        DependenceVerdict::Independent
    );
    assert_eq!(
        affine_dependence_test(&a, &b, &bounds),
        DependenceVerdict::Independent
    );
}

#[test]
fn test_banerjee_empty_loop_nest_is_independent() {
    let (a, b) = (
        AffineExpr::new(0, vec![1], 0),
        AffineExpr::new(0, vec![1], 0),
    );
    let bounds = [LoopBound::new(10, 5)];
    assert!(bounds[0].is_empty());
    assert_eq!(bounds[0].trip_count(), 0);
    assert_eq!(
        banerjee_dependence_test(&a, &b, &bounds),
        DependenceVerdict::Independent
    );
}

#[test]
fn test_true_raw_dependence_detection() {
    let (a, b) = (
        AffineExpr::new(0, vec![1], 0),
        AffineExpr::new(0, vec![1], 1),
    );
    let bounds = [LoopBound::new(0, 49)];
    let dep = DependenceVerdict::PossibleDependence { min_distance: 1 };
    assert_eq!(gcd_dependence_test(&a, &b), dep);
    assert_eq!(banerjee_dependence_test(&a, &b, &bounds), dep);
    assert_eq!(affine_dependence_test(&a, &b, &bounds), dep);
}

#[test]
fn test_combined_affine_test_gcd_refines_banerjee() {
    let (a, b) = (
        AffineExpr::new(0, vec![2], 0),
        AffineExpr::new(0, vec![2], 1),
    );
    let bounds = [LoopBound::new(0, 49)];
    assert!(matches!(
        banerjee_dependence_test(&a, &b, &bounds),
        DependenceVerdict::PossibleDependence { .. }
    ));
    assert_eq!(
        affine_dependence_test(&a, &b, &bounds),
        DependenceVerdict::Independent
    );
}

#[test]
fn test_slp_four_wide_isomorphic_arith_pack_discovery() {
    let (arena, block_id, sums, prods) = build_four_wide_arith_arena(1);
    let packs = plan_slp_vectorization(&arena);
    assert_eq!(packs.len(), 2);

    assert_eq!(packs[0].block, block_id);
    assert_eq!(packs[0].scalar_op, OpCode::IAdd);
    assert_eq!(packs[0].width, SlpWidth::W4);
    assert_eq!(packs[0].lanes, sums);
    assert!(packs[0].cost.is_profitable());
    assert_eq!(packs[0].cost.net_savings(), 2);

    assert_eq!(packs[1].block, block_id);
    assert_eq!(packs[1].scalar_op, OpCode::IMul);
    assert_eq!(packs[1].width, SlpWidth::W4);
    assert_eq!(packs[1].lanes, prods);
    assert_eq!(packs[1].cost.pack_overhead, 3);
    assert!(packs[1].cost.is_profitable());
    assert_eq!(packs[1].cost.net_savings(), 11);

    assert_eq!(packs, plan_slp_vectorization(&arena));
}

#[test]
fn test_slp_rejects_intra_pack_data_dependence() {
    assert!(plan_slp_vectorization(&build_dep_chain_arena(2, 4)).is_empty());
}

#[test]
fn test_slp_profitability_gate_for_width_two() {
    let (arena, muls) = build_two_wide_imul_arena(3, true);
    let packs = plan_slp_vectorization(&arena);
    assert_eq!(packs.len(), 1);
    assert_eq!(packs[0].scalar_op, OpCode::IMul);
    assert_eq!(packs[0].width, SlpWidth::W2);
    assert_eq!(packs[0].lanes, muls);
    assert!(packs[0].cost.is_profitable());
    assert_eq!(packs[0].cost.net_savings(), 2);
}

#[test]
fn test_analyze_module_slp_aggregates_across_functions() {
    let empty = UpqModule::new("empty_slp");
    assert_eq!(analyze_module_slp(&empty), ModuleSlpSummary::default());

    let (f1, _, _, _) = build_four_wide_arith_arena(10);
    let (f2, _) = build_two_wide_imul_arena(11, false);
    let f3 = build_dep_chain_arena(12, 2);

    let mut module = UpqModule::new("slp_module_test");
    module.functions.extend([f1, f2, f3]);

    let summary = analyze_module_slp(&module);
    assert_eq!(summary.total_packs, 3);
    assert_eq!(summary.total_vectorized_lanes, 10);
    assert_eq!(summary.estimated_speedup_bps, 4_054);
    assert_eq!(summary, analyze_module_slp(&module));
}
