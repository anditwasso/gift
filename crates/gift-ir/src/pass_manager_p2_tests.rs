// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pass_manager` (part 2: full pipeline builder, determinism & idempotence).

use super::tests_p1::{
    branch_node, call_unary, fn_sig, jump_node, param_node, pure_binop, pure_const, pure_icmp,
    ret_node,
};
use super::*;
use crate::module::{CfgBuilder, CmpPred, TY_BOOL, TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::upq::ZoneTag;

/// Builds a multi-function module exercising IPO, SCCP, GVN, E-Graph, LoopOpt, GCM, and DCE.
pub(super) fn build_full_pipeline_module() -> UpqModule {
    let mut module = UpqModule::new("pass_manager_full_test");
    module.intern_default_types();

    // Function 2: tiny pure helper `inc(x) = x + 1` (eligible for IPO inlining).
    let mut b_callee = CfgBuilder::new();
    let entry_c = b_callee.new_block();
    b_callee.switch_to_block(entry_c);
    let cx = b_callee.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
    let c1 = b_callee.emit(pure_const(1), TY_I64, DebugSpan::DUMMY);
    let inc = b_callee.emit(pure_binop(OpCode::IAdd, cx, c1), TY_I64, DebugSpan::DUMMY);
    b_callee.emit(ret_node(inc), TY_UNIT, DebugSpan::DUMMY);
    let callee_arena = b_callee.finish(2, 0);
    assert!(callee_arena.validate());

    // Function 1 (entry):
    // - Calls `inc(p0)` -> IPO inlines it.
    // - Computes `10 + 32` -> SCCP folds it.
    // - Computes duplicate `p0 + p1` twice -> GVN eliminates one.
    // - Computes `p0 + 0` -> E-Graph simplifies identity.
    // - Has a natural loop with a loop-invariant `p0 + p1` -> LoopOpt detects loop, GCM hoists.
    // - Has unreachable pure arithmetic -> DCE eliminates it.
    let mut b_main = CfgBuilder::new();
    let b0 = b_main.new_block();
    let b1 = b_main.new_block();
    let b2 = b_main.new_block();

    b_main.switch_to_block(b0);
    let p0 = b_main.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
    let p1 = b_main.emit(param_node(1), TY_I64, DebugSpan::DUMMY);
    let called = b_main.emit(call_unary(2, p0), TY_I64, DebugSpan::DUMMY);
    let k10 = b_main.emit(pure_const(10), TY_I64, DebugSpan::DUMMY);
    let k32 = b_main.emit(pure_const(32), TY_I64, DebugSpan::DUMMY);
    let folded = b_main.emit(pure_binop(OpCode::IAdd, k10, k32), TY_I64, DebugSpan::DUMMY);
    let gvn_a = b_main.emit(pure_binop(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
    let gvn_b = b_main.emit(pure_binop(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
    let gvn_sum = b_main.emit(
        pure_binop(OpCode::IAdd, gvn_a, gvn_b),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let zero = b_main.emit(pure_const(0), TY_I64, DebugSpan::DUMMY);
    let _id_add0 = b_main.emit(pure_binop(OpCode::IAdd, p0, zero), TY_I64, DebugSpan::DUMMY);
    let not1 = b_main.emit(
        UpqNode::new(
            OpCode::BitNot,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            p0.raw(),
            0,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let id_add0 = b_main.emit(
        UpqNode::new(
            OpCode::BitNot,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            not1.raw(),
            0,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let dead_c1 = b_main.emit(pure_const(777), TY_I64, DebugSpan::DUMMY);
    let dead_c2 = b_main.emit(pure_const(888), TY_I64, DebugSpan::DUMMY);
    let _dead_mul = b_main.emit(
        pure_binop(OpCode::IMul, dead_c1, dead_c2),
        TY_I64,
        DebugSpan::DUMMY,
    );
    b_main.emit(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);

    b_main.switch_to_block(b1);
    let loop_inv = b_main.emit(pure_binop(OpCode::IMul, p0, p1), TY_I64, DebugSpan::DUMMY);
    let cond = b_main.emit(
        pure_icmp(CmpPred::LtS, p0, loop_inv),
        TY_BOOL,
        DebugSpan::DUMMY,
    );
    b_main.emit(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

    b_main.switch_to_block(b2);
    let t1 = b_main.emit(
        pure_binop(OpCode::IAdd, called, folded),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let t2 = b_main.emit(
        pure_binop(OpCode::IAdd, gvn_sum, id_add0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let t3 = b_main.emit(pure_binop(OpCode::IAdd, t1, t2), TY_I64, DebugSpan::DUMMY);
    let res = b_main.emit(
        pure_binop(OpCode::IAdd, t3, loop_inv),
        TY_I64,
        DebugSpan::DUMMY,
    );
    b_main.emit(ret_node(res), TY_UNIT, DebugSpan::DUMMY);

    b_main.add_edge(b0, b1);
    b_main.add_edge(b1, b1);
    b_main.add_edge(b1, b2);

    let main_arena = b_main.finish(1, 0);
    assert!(main_arena.validate());

    module.fn_sigs.push(fn_sig(1, "main", 2));
    module.fn_sigs.push(fn_sig(2, "inc", 1));
    module.functions.push(main_arena);
    module.functions.push(callee_arena);
    module.entry_fn_id = Some(1);
    module
}

#[test]
fn unified_pipeline_executes_all_stages_deterministically() {
    let mut m1 = build_full_pipeline_module();
    let mut m2 = m1.clone();

    let r1 = run_unified_pipeline(&mut m1, PassPipelineConfig::o3());
    let r2 = run_unified_pipeline(&mut m2, PassPipelineConfig::o3());

    assert_eq!(r1, r2, "pipeline report must be strictly deterministic");
    assert_eq!(m1, m2, "transformed IR must be bit-for-bit deterministic");
    assert!(r1.ipo_inlined >= 1, "expected IPO to inline small callee");
    assert!(
        r1.sccp_folded >= 1,
        "expected SCCP to fold constant expression"
    );
    assert!(
        r1.gvn_eliminated >= 1,
        "expected GVN to eliminate duplicate pure op"
    );
    assert!(
        r1.egraph_rewrites >= 1,
        "expected E-Graph to rewrite identity op"
    );
    assert!(
        r1.loops_detected >= 1,
        "expected LoopOpt to detect natural loop"
    );
    assert!(
        r1.gcm_hoisted >= 1,
        "expected GCM to hoist loop-invariant pure op"
    );
    assert!(r1.total_mutations() >= 6);
    assert!(m1.functions.iter().all(UpqFunctionArena::validate));
}

#[test]
fn unified_pipeline_is_idempotent_on_second_run() {
    let mut module = build_full_pipeline_module();
    let first = run_unified_pipeline(&mut module, PassPipelineConfig::o3());
    assert!(first.total_mutations() >= 1);

    let _ = run_unified_pipeline(&mut module, PassPipelineConfig::o3());
    let snapshot_after_fixpoint = module.clone();
    let third = run_unified_pipeline(&mut module, PassPipelineConfig::o3());

    assert_eq!(third.ipo_inlined, 0);
    assert_eq!(third.dce_eliminated, 0);
    assert_eq!(third.loops_detected, first.loops_detected);
    assert_eq!(module, snapshot_after_fixpoint);
    assert!(module.functions.iter().all(UpqFunctionArena::validate));
}
