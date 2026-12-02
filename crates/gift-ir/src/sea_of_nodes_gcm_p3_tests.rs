// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sea_of_nodes_gcm` (part 3: apply_gcm module/function and fallback).

use super::p1_tests::{B0, B1, B2, TY_BOOL, TY_I64, TestBuilder, build_hoist_loop_fn};
use super::p2_tests::{build_diamond_sink_fn, build_phi_diamond_fn};
use super::*;
use crate::upq::MultGrade;

#[test]
fn apply_gcm_to_module_hoists_sinks_and_preserves_validity() {
    let mut module = UpqModule::new("gcm_module_test");
    module.functions.push(build_hoist_loop_fn(10).0);
    module
        .functions
        .push(build_diamond_sink_fn(11, OpCode::IMul).0);

    assert_eq!(
        apply_gcm_to_module(&mut module),
        GcmStats {
            functions_scheduled: 2,
            hoisted_out_of_loops: 2,
            sunk_into_branches: 1,
            soundness_verified: true
        }
    );
    assert!(module.functions[0].validate() && module.functions[1].validate());

    assert_eq!(
        (
            module.functions[0].block_spans[0].node_len,
            module.functions[0].block_spans[2].node_len
        ),
        (6, 2)
    );
    let b0_nodes = module.functions[0].block_nodes(B0).expect("B0 exists");
    assert_eq!(
        (
            b0_nodes[3].opcode(),
            b0_nodes[4].opcode(),
            b0_nodes[5].opcode()
        ),
        (Some(OpCode::IAdd), Some(OpCode::IMul), Some(OpCode::Jump))
    );
    assert_ne!(b0_nodes[3].flags & NodeFlags::IS_LOOP_INVARIANT, 0);
    assert_ne!(b0_nodes[4].flags & NodeFlags::IS_LOOP_INVARIANT, 0);

    assert_eq!(
        (
            module.functions[1].block_spans[0].node_len,
            module.functions[1].block_spans[1].node_len
        ),
        (4, 3)
    );
    let s1_nodes = module.functions[1].block_nodes(B1).expect("B1 exists");
    assert_eq!(
        (
            s1_nodes[0].opcode(),
            s1_nodes[1].opcode(),
            s1_nodes[2].opcode()
        ),
        (Some(OpCode::IMul), Some(OpCode::Store), Some(OpCode::Jump))
    );

    assert_eq!(
        apply_gcm_to_module(&mut module),
        GcmStats {
            functions_scheduled: 2,
            soundness_verified: true,
            ..GcmStats::default()
        }
    );
    assert!(module.functions[0].validate() && module.functions[1].validate());
}

#[test]
fn apply_gcm_to_function_remaps_phi_ext_slice_and_stays_valid() {
    let (mut arena, _, _, _) = build_phi_diamond_fn(12);
    assert_eq!(
        apply_gcm_to_function(&mut arena),
        GcmStats::single(0, 1, true)
    );
    assert!(arena.validate());

    let b1_nodes = arena.block_nodes(B1).expect("B1 exists");
    assert_eq!(b1_nodes.len(), 2);
    assert_eq!(
        (b1_nodes[0].opcode(), b1_nodes[1].opcode()),
        (Some(OpCode::IAdd), Some(OpCode::Jump))
    );

    let recheck = schedule_gcm(&arena);
    assert!(verify_gcm_dominance_soundness(&arena, &recheck));
    assert_eq!(
        (recheck.hoisted_out_of_loops, recheck.sunk_into_branches),
        (0, 0)
    );
}

#[test]
fn apply_gcm_metadata_fallback_reports_zero_hoisted_and_sunk() {
    let mut b = TestBuilder::new(99);
    let (p0, cond) = b.block(&[B1], &[], |b| {
        let (p0, cond) = (b.param(0, TY_I64), b.param(1, TY_BOOL));
        // VecDesc node forces try_apply_gcm_reorder to fall back to metadata-only.
        b.push_op(
            OpCode::VecSplat,
            MultGrade::Unrestricted,
            OperandEnc::VecDesc,
            NodeFlags::IS_PURE,
            p0.raw(),
            0,
            0,
            TY_I64,
        );
        b.term(OpCode::Jump, B1.raw(), 0, 0);
        (p0, cond)
    });
    let inv = b.block(&[B1, B2], &[B0, B1], |b| {
        let inv = b.bin(OpCode::IAdd, p0, p0);
        b.term(OpCode::Branch, cond.raw(), B1.raw(), B2.raw());
        inv
    });
    b.block(&[], &[B1], |b| {
        b.term(OpCode::Return, inv.raw(), 0, 0);
    });

    let mut arena = b.arena;
    assert!(arena.validate());
    assert!(
        run_gcm(&arena).hoisted_out_of_loops > 0,
        "plan should identify hoistable node"
    );
    assert_eq!(
        apply_gcm_to_function(&mut arena),
        GcmStats::single(0, 0, true)
    );
}
