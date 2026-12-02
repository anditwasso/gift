// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `ipo_inliner` (part 2: recursion SCCs, L1i budget, DFE & edge cases).

use super::tests_p1::{
    add_chain_fn, add_fn, add_pair_fn, call_inline, const_i64, count_calls, emit, meta, new_module,
    pure_node,
};
use super::*;
use crate::module::{TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::upq::{MultGrade, NodeFlags};

#[test]
fn recursive_fib_and_mutual_recursion_detected_in_cyclic_scc_and_not_inlined() {
    let mut module = new_module("ipo_recursive");
    add_fn(&mut module, 10, "fib", 1, |b| {
        let (n, c1) = (
            emit(b, pure_node(OpCode::Param, 0, 0)),
            emit(b, const_i64(1)),
        );
        let n_minus_1 = emit(b, pure_node(OpCode::ISub, n.raw(), c1.raw()));
        emit(b, call_inline(10, n_minus_1, NodeId::NONE))
    });
    add_fn(&mut module, 20, "is_even", 1, |b| {
        let n = emit(b, pure_node(OpCode::Param, 0, 0));
        emit(b, call_inline(21, n, NodeId::NONE))
    });
    add_fn(&mut module, 21, "is_odd", 1, |b| {
        let n = emit(b, pure_node(OpCode::Param, 0, 0));
        emit(b, call_inline(20, n, NodeId::NONE))
    });
    add_fn(&mut module, 1, "main", 0, |b| {
        let (c5, c4) = (emit(b, const_i64(5)), emit(b, const_i64(4)));
        let r1 = emit(b, call_inline(10, c5, NodeId::NONE));
        let r2 = emit(b, call_inline(20, c4, NodeId::NONE));
        emit(b, pure_node(OpCode::IAdd, r1.raw(), r2.raw()))
    });

    let sccs = CallGraph::build(&module).compute_call_sccs();
    assert!(sccs.iter().any(|s| s.is_cyclic && s.members == [10]));
    assert!(sccs.iter().any(|s| s.is_cyclic && s.members == [20, 21]));
    assert!(sccs.iter().any(|s| !s.is_cyclic && s.members == [1]));

    let stats = inline_small_callees(&mut module, IpoConfig::default());
    assert_eq!(
        (
            stats.inlined_calls,
            stats.skipped_recursive_calls,
            stats.dead_fns_removed
        ),
        (0, 5, 0)
    );
    assert_eq!(count_calls(module.find_fn_by_id(1).expect("main")), 2);
    assert_eq!(count_calls(module.find_fn_by_id(10).expect("fib")), 1);
}

#[test]
fn l1i_32kib_budget_cap_stops_inlining_cleanly() {
    let mut module = new_module("ipo_l1i_budget");
    add_chain_fn(&mut module, 2, "mix10", 10);
    add_fn(&mut module, 1, "main", 0, |b| {
        let mut cur = emit(b, const_i64(1));
        for _ in 0..400 {
            cur = emit(b, call_inline(2, cur, NodeId::NONE));
        }
        cur
    });

    let stats = inline_small_callees(
        &mut module,
        IpoConfig {
            max_callee_nodes: 16,
            l1i_budget_bytes: L1I_BUDGET_BYTES,
            eliminate_dead_fns: false,
        },
    );
    assert!(stats.inlined_calls > 0 && stats.skipped_budget_calls > 0);
    assert_eq!(stats.inlined_calls + stats.skipped_budget_calls, 400);
    assert!(stats.final_estimated_bytes <= L1I_BUDGET_BYTES);
    let main_fn = module.find_fn_by_id(1).expect("main");
    assert!(main_fn.validate());
    assert_eq!(count_calls(main_fn), stats.skipped_budget_calls);
}

#[test]
fn dfe_removes_unreachable_private_helpers_and_keeps_exported_roots() {
    let mut module = new_module("ipo_dfe");
    add_pair_fn(&mut module, 2, "add_pair");
    add_chain_fn(&mut module, 3, "live_big_helper", 10);
    add_fn(&mut module, 4, "dead_private_a", 1, |b| {
        let p0 = emit(b, pure_node(OpCode::Param, 0, 0));
        emit(b, call_inline(5, p0, p0))
    });
    add_pair_fn(&mut module, 5, "dead_private_b");
    add_fn(&mut module, 6, "pub_exported_api", 1, |b| {
        let p0 = emit(b, pure_node(OpCode::Param, 0, 0));
        emit(b, call_inline(7, p0, NodeId::NONE))
    });
    add_chain_fn(&mut module, 7, "export_dep", 10);
    add_fn(&mut module, 1, "main", 0, |b| {
        let (c2, c3) = (emit(b, const_i64(2)), emit(b, const_i64(3)));
        let sum = emit(b, call_inline(2, c2, c3));
        emit(b, call_inline(3, sum, NodeId::NONE))
    });

    let stats = inline_small_callees(
        &mut module,
        IpoConfig {
            max_callee_nodes: 6,
            l1i_budget_bytes: L1I_BUDGET_BYTES,
            eliminate_dead_fns: true,
        },
    );
    assert_eq!((stats.inlined_calls, stats.dead_fns_removed), (2, 3));
    for live in [1, 3, 6, 7] {
        assert!(module.find_fn_by_id(live).is_some());
    }
    for dead in [2, 4, 5] {
        assert!(module.find_fn_by_id(dead).is_none());
    }
    assert_eq!((module.functions.len(), module.fn_sigs.len()), (4, 4));
}

#[test]
fn clone_callee_body_is_atomic_on_partial_failure() {
    let mut dst = UpqFunctionArena::new(1, 0);
    let c0 = dst.push_node(const_i64(42), TY_I64, DebugSpan::DUMMY);
    let mut needs_remap = vec![true];

    // Malformed callee: valid node 0 followed by out-of-bounds Return(NodeId(99)).
    let mut bad_callee = UpqFunctionArena::new(2, 0);
    let _ = bad_callee.push_node(const_i64(7), TY_I64, DebugSpan::DUMMY);
    let _ = bad_callee.push_node(
        UpqNode::new(
            OpCode::Return,
            meta(MultGrade::Zero, OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            99,
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    let before_nodes = dst.nodes.clone();
    let before_ext = dst.ext_operands.clone();
    let res = clone_callee_body(&mut dst, &mut needs_remap, &bad_callee, &[c0]);
    assert!(res.is_none());
    assert_eq!(dst.nodes, before_nodes);
    assert_eq!(dst.ext_operands, before_ext);
    assert_eq!(needs_remap, vec![true]);
}

#[test]
fn void_callee_return_remaps_to_node_id_none_not_stale_id() {
    let mut module = new_module("ipo_void_callee");
    // Void callee (id 2): does a pure op and returns NodeId::NONE.
    add_fn(&mut module, 2, "void_noop", 0, |b| {
        let _ = emit(b, const_i64(1));
        NodeId::NONE
    });
    // Caller (id 1): calls void_noop and returns the call's NodeId.
    add_fn(&mut module, 1, "main", 0, |b| {
        emit(b, call_inline(2, NodeId::NONE, NodeId::NONE))
    });

    let stats = inline_small_callees(
        &mut module,
        IpoConfig {
            max_callee_nodes: 16,
            l1i_budget_bytes: L1I_BUDGET_BYTES,
            eliminate_dead_fns: false,
        },
    );
    assert_eq!(stats.inlined_calls, 1);
    let main_fn = module.find_fn_by_id(1).expect("main");
    assert!(main_fn.validate());
    let ret = main_fn.nodes.last().expect("return");
    assert_eq!(ret.opcode(), Some(OpCode::Return));
    assert_eq!(
        ret.a,
        NodeId::NONE.raw(),
        "void callee return must remap to NodeId::NONE"
    );
}

#[test]
fn dfe_preserves_all_functions_when_entry_fn_id_is_none() {
    let mut module = UpqModule::new("ipo_lib_no_entry");
    module.intern_default_types();
    module.entry_fn_id = None;
    add_pair_fn(&mut module, 1, "pub_api");
    add_pair_fn(&mut module, 2, "internal_helper");

    let removed = eliminate_dead_functions(&mut module, &BTreeSet::new());
    assert_eq!(removed, 0);
    assert_eq!(module.functions.len(), 2);
    assert_eq!(module.fn_sigs.len(), 2);
}
