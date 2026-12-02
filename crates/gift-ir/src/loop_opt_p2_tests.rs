// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `loop_opt` (part 2: SCEV/LSR, bounded unroll & TCO).

use super::tests_p1::{TestIr, build_counted_loop, build_counted_loop_ex};
use super::*;
use crate::module::{TY_BOOL, TY_I64, TY_UNIT};

#[test]
fn scev_infers_addrec_and_lsr_reduces_loop_mul_to_incremental_add() {
    let (arena, header, iv_node, mul_node) = build_counted_loop(2, 3, 32, CmpPred::LtS, 8);
    let report = analyze_scev_and_lsr(&arena);
    assert_eq!(
        report.exprs.get(&iv_node),
        Some(&ScevExpr::AddRec {
            start: 2,
            step: 3,
            loop_header: header.raw()
        })
    );
    assert_eq!(
        report.exprs.get(&mul_node),
        Some(&ScevExpr::AddRec {
            start: 16,
            step: 24,
            loop_header: header.raw()
        })
    );
    assert_eq!(report.basic_ivs.get(&header), Some(&vec![iv_node]));
    assert_eq!(
        report.lsr_candidates,
        vec![LsrCandidate {
            mul_node,
            loop_header: header,
            base_iv_node: iv_node,
            scale_factor: 8,
            reduced_start: 16,
            reduced_step: 24,
        }]
    );
    let m = report.exprs[&mul_node];
    assert_eq!(
        (m.evaluate_at(0), m.evaluate_at(1), m.evaluate_at(5)),
        (Some(16), Some(40), Some(136))
    );
}

#[test]
fn scev_handles_countdown_isub_iv_and_overflow_fails_closed() {
    let (arena, b1, iv, mul) =
        build_counted_loop_ex(101, 10, 2, 0, CmpPred::GtS, 4, OpCode::ISub, true);
    let report = analyze_scev_and_lsr(&arena);
    assert_eq!(
        report.exprs.get(&iv),
        Some(&ScevExpr::AddRec {
            start: 10,
            step: -2,
            loop_header: b1.raw()
        })
    );
    assert_eq!(report.lsr_candidates.len(), 1);
    let c = report.lsr_candidates[0];
    assert_eq!((c.mul_node, c.reduced_start, c.reduced_step), (mul, 40, -8));
    let huge = ScevExpr::AddRec {
        start: i64::MAX,
        step: 1,
        loop_header: 1,
    };
    assert_eq!(
        (huge.scale(2), huge.add(ScevExpr::Constant(1))),
        (ScevExpr::Unknown, ScevExpr::Unknown)
    );
}

#[test]
fn bounded_unroll_plans_full_unroll_for_small_constant_trip_count() {
    let (arena, header, _, _) = build_counted_loop(0, 1, 6, CmpPred::LtS, 4);
    assert_eq!(
        plan_bounded_unroll(
            &arena,
            UnrollConfig {
                max_full_unroll: 8,
                max_node_budget: 64
            }
        ),
        vec![UnrollPlan {
            loop_header: header,
            kind: UnrollKind::Full,
            factor: 6,
            trip_count: Some(6),
            original_nodes: 6,
            estimated_nodes: 36,
            needs_epilogue: false,
        }]
    );
}

#[test]
fn bounded_unroll_plans_partial_factor_4_or_2_and_enforces_node_budget() {
    let (arena, header, _, _) = build_counted_loop(0, 1, 100, CmpPred::LtS, 4);
    let cfg = |budget| UnrollConfig {
        max_full_unroll: 8,
        max_node_budget: budget,
    };
    for (budget, factor, est) in [(30, 4, 24), (15, 2, 12)] {
        let plans = plan_bounded_unroll(&arena, cfg(budget));
        assert_eq!(plans.len(), 1);
        assert_eq!(
            (
                plans[0].loop_header,
                plans[0].kind,
                plans[0].factor,
                plans[0].estimated_nodes,
                plans[0].needs_epilogue
            ),
            (header, UnrollKind::Partial, factor, est, false)
        );
    }
    assert!(plan_bounded_unroll(&arena, cfg(10)).is_empty());
    let (arena_odd, _, _, _) = build_counted_loop(0, 1, 101, CmpPred::LtS, 4);
    let plans_odd = plan_bounded_unroll(&arena_odd, cfg(64));
    assert_eq!(
        (
            plans_odd.len(),
            plans_odd[0].factor,
            plans_odd[0].needs_epilogue
        ),
        (1, 4, true)
    );
}

#[test]
fn tco_detects_explicit_tailcall_and_call_return_and_rejects_non_tco() {
    let (self_fn_id, other_fn_id): (u64, u64) = (42, 99);
    let mut ir = TestIr::new();
    let [
        entry,
        b_explicit,
        b_call_ret,
        b_non_tail,
        b_other_callee,
        b_unwind,
    ] = ir.blocks();
    ir.sw(entry);
    let (arg, one, cond) = (ir.param(0, TY_I64), ir.const_i64(1), ir.param(1, TY_BOOL));
    ir.br(entry, cond, b_explicit, b_call_ret);
    let call = |ir: &mut TestIr, op, flags, callee: u64| {
        ir.op(
            op,
            flags,
            callee as u32,
            arg.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        )
    };
    ir.sw(b_explicit);
    let explicit_tc = call(&mut ir, OpCode::TailCall, TestIr::term(), self_fn_id);
    ir.sw(b_call_ret);
    let call_ret_node = call(&mut ir, OpCode::Call, NodeFlags::EMPTY, self_fn_id);
    ir.op(OpCode::Nop, TestIr::pure(), 0, 0, 0, TY_UNIT);
    let ret_node = ir.ret(call_ret_node);
    ir.sw(b_non_tail);
    let non_tail = call(&mut ir, OpCode::Call, NodeFlags::EMPTY, self_fn_id);
    let plus_one = ir.0.bin(OpCode::IAdd, non_tail, one);
    ir.ret(plus_one);
    ir.sw(b_other_callee);
    let other = call(&mut ir, OpCode::Call, NodeFlags::EMPTY, other_fn_id);
    ir.ret(other);
    ir.sw(b_unwind);
    let unwind = call(
        &mut ir,
        OpCode::Call,
        NodeFlags::EMPTY.with(NodeFlags::HAS_UNWIND_EDGE),
        self_fn_id,
    );
    ir.ret(unwind);
    assert_eq!(
        detect_tco_candidates(&ir.finish(self_fn_id)),
        vec![
            TcoCandidate {
                block: b_explicit,
                call_node: explicit_tc,
                return_node: None,
                callee_fn_def_id: self_fn_id,
                kind: TcoKind::ExplicitTailCall
            },
            TcoCandidate {
                block: b_call_ret,
                call_node: call_ret_node,
                return_node: Some(ret_node),
                callee_fn_def_id: self_fn_id,
                kind: TcoKind::CallFollowedByReturn
            },
        ]
    );
}
