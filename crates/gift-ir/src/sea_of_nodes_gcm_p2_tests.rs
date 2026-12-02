// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sea_of_nodes_gcm` (part 2: sinking, pinning, nested loops, soundness).

use super::p1_tests::{B0, B1, B2, B3, TY_BOOL, TY_I64, TestBuilder, build_loop_fn, verified_plan};
use super::*;

pub(super) fn build_diamond_sink_fn(
    fn_id: u32,
    op: OpCode,
) -> (UpqFunctionArena, NodeId, NodeId, NodeId) {
    let mut b = TestBuilder::new(fn_id);
    let (p0, expr) = b.block(&[B1, B2], &[], |b| {
        let (p0, p1, c) = (b.param(0, TY_I64), b.param(1, TY_I64), b.param(2, TY_BOOL));
        let expr = b.bin(op, p0, p1);
        b.term(OpCode::Branch, c.raw(), B1.raw(), B2.raw());
        (p0, expr)
    });
    let st = b.block(&[B3], &[B0], |b| {
        let st = b.store(p0, expr);
        b.term(OpCode::Jump, B3.raw(), 0, 0);
        st
    });
    b.block(&[B3], &[B0], |b| {
        b.term(OpCode::Jump, B3.raw(), 0, 0);
    });
    b.block(&[], &[B1, B2], |b| {
        b.term(OpCode::Return, p0.raw(), 0, 0);
    });
    (b.arena, p0, expr, st)
}

pub(super) fn build_phi_diamond_fn(fn_id: u32) -> (UpqFunctionArena, NodeId, NodeId, NodeId) {
    let mut b = TestBuilder::new(fn_id);
    let (p0, only_b1, both_preds) = b.block(&[B1, B2], &[], |b| {
        let (p0, p1, c) = (b.param(0, TY_I64), b.param(1, TY_I64), b.param(2, TY_BOOL));
        let (only_b1, both_preds) = (b.bin(OpCode::IAdd, p0, p1), b.bin(OpCode::IMul, p0, p1));
        b.term(OpCode::Branch, c.raw(), B1.raw(), B2.raw());
        (p0, only_b1, both_preds)
    });
    b.block(&[B3], &[B0], |b| {
        b.term(OpCode::Jump, B3.raw(), 0, 0);
    });
    b.block(&[B3], &[B0], |b| {
        b.term(OpCode::Jump, B3.raw(), 0, 0);
    });
    let sum = b.block(&[], &[B1, B2], |b| {
        let phi1 = b.phi(&[(B1, only_b1), (B2, p0)], TY_I64);
        let phi2 = b.phi(&[(B1, both_preds), (B2, both_preds)], TY_I64);
        let sum = b.bin(OpCode::IAdd, phi1, phi2);
        b.term(OpCode::Return, sum.raw(), 0, 0);
        sum
    });
    (b.arena, only_b1, both_preds, sum)
}

#[test]
fn gcm_sinks_pure_expression_into_colder_branch() {
    let (arena, _, cold_expr, st) = build_diamond_sink_fn(2, OpCode::IMul);
    let plan = verified_plan(&arena);
    assert_eq!(
        (
            plan.placement[cold_expr.index()],
            plan.placement[st.index()]
        ),
        (B1.raw(), B1.raw())
    );
    assert_eq!((plan.hoisted_out_of_loops, plan.sunk_into_branches), (0, 1));
}

#[test]
fn gcm_phi_predecessor_lca_sinks_single_pred_and_keeps_multi_pred_at_lca() {
    let (arena, only_b1, both_preds, sum) = build_phi_diamond_fn(3);
    let plan = verified_plan(&arena);
    assert_eq!(
        (
            plan.placement[only_b1.index()],
            plan.placement[both_preds.index()],
            plan.placement[sum.index()]
        ),
        (B1.raw(), B0.raw(), B3.raw())
    );
    assert_eq!((plan.sunk_into_branches, plan.hoisted_out_of_loops), (1, 0));
}

#[test]
fn gcm_respects_pinned_nodes_and_security_or_unwind_flags() {
    let (arena, (pinned_ids, floating)) = build_loop_fn(4, |b, p0, p1, _| {
        let ld = b.load(p0);
        let [ct, uw, cp] = [
            NodeFlags::IS_CT_SECRET,
            NodeFlags::HAS_UNWIND_EDGE,
            NodeFlags::IS_CFG_PINNED,
        ]
        .map(|f| b.bin_flags(OpCode::IAdd, p0, p1, NodeFlags::IS_PURE | f));
        let fl = b.bin(OpCode::IAdd, p0, p1);
        for n in [ld, ct, uw, cp, fl] {
            b.store(p0, n);
        }
        ([ld, ct, uw, cp], fl)
    });
    assert!(
        pinned_ids
            .iter()
            .all(|&id| is_pinned(&arena.nodes[id.index()]))
    );
    assert!(!is_pinned(&arena.nodes[floating.index()]));
    let plan = verified_plan(&arena);
    assert!(
        pinned_ids
            .iter()
            .all(|&id| plan.placement[id.index()] == B2.raw())
    );
    assert_eq!(
        (plan.placement[floating.index()], plan.hoisted_out_of_loops),
        (B0.raw(), 1)
    );
}

#[test]
fn gcm_nested_loops_hoist_to_exact_outermost_valid_depth() {
    let mut b = TestBuilder::new(5);
    let (p0, p1, cond, c1) = b.block(&[B1], &[], |b| {
        let (p0, p1, c, c1) = (
            b.param(0, TY_I64),
            b.param(1, TY_I64),
            b.param(2, TY_BOOL),
            b.const_i64(1),
        );
        b.term(OpCode::Jump, B1.raw(), 0, 0);
        (p0, p1, c, c1)
    });
    let outer_ld = b.block(&[B2, B3], &[B0, B2], |b| {
        let ld = b.load(p0);
        b.term(OpCode::Branch, cond.raw(), B2.raw(), B3.raw());
        ld
    });
    let (outer_inv, inner_inv) = b.block(&[B2, B1], &[B1, B2], |b| {
        let (outer_inv, inner_inv) = (
            b.bin(OpCode::IAdd, p0, c1),
            b.bin(OpCode::IMul, outer_ld, p1),
        );
        b.store(p0, outer_inv);
        b.store(p1, inner_inv);
        b.term(OpCode::Branch, cond.raw(), B2.raw(), B1.raw());
        (outer_inv, inner_inv)
    });
    b.block(&[], &[B1], |b| {
        b.term(OpCode::Return, p0.raw(), 0, 0);
    });
    let arena = b.arena;

    let cfg = build_cfg_from_arena(&arena);
    assert_eq!(
        compute_natural_loop_depths(&cfg, &DomTree::compute(&cfg)),
        vec![0, 1, 2, 0]
    );
    let plan = verified_plan(&arena);
    assert_eq!(
        (
            plan.placement[outer_inv.index()],
            plan.placement[inner_inv.index()],
            plan.hoisted_out_of_loops
        ),
        (B0.raw(), B1.raw(), 2)
    );
}

#[test]
fn verify_gcm_dominance_soundness_detects_invalid_placements() {
    let (arena, p0, expr, _) = build_diamond_sink_fn(6, OpCode::IAdd);
    let valid_plan = verified_plan(&arena);
    for (idx, blk) in [(expr.index(), B2.raw()), (p0.index(), B1.raw())] {
        let mut bad = valid_plan.clone();
        bad.placement[idx] = blk;
        assert!(!verify_gcm_dominance_soundness(&arena, &bad));
    }
    let mut bad_len = valid_plan;
    bad_len.placement.pop();
    assert!(!verify_gcm_dominance_soundness(&arena, &bad_len));
}
