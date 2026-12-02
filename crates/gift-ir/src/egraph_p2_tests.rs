// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `egraph` (part 2: UPQ arena roundtrips & algebraic reassociation).

use super::tests_p1::{add, build_single_block, emit_binop, emit_const_int, emit_param};
use super::*;

#[test]
fn upq_function_arena_roundtrip_simplifies_sound_identities() {
    let mut arena = build_single_block(42, |b| {
        let (a, c0, c1) = (emit_param(b, 0), emit_const_int(b, 0), emit_const_int(b, 1));
        let add0 = emit_binop(b, OpCode::IAdd, a, c0);
        let mul1 = emit_binop(b, OpCode::IMul, add0, c1);
        emit_binop(b, OpCode::IDivS, mul1, c1)
    });
    assert!(arena.validate());
    let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
    assert!(arena.validate());
    assert!(!stats.fuel_exhausted);
    assert!(stats.nodes_rewritten > 0);
    assert_eq!(arena.spine_epoch, 2);
    let ret = arena.nodes.last().expect("return node");
    assert_eq!(ret.opcode(), Some(OpCode::Return));
    assert_eq!(arena.nodes[ret.a as usize].opcode(), Some(OpCode::Param));
}

#[test]
fn upq_function_arena_preserves_overflow_traps_and_rejects_unsound_div_cancel() {
    let mut arena = build_single_block(43, |b| {
        let (a, c4) = (emit_param(b, 0), emit_const_int(b, 4));
        let m = emit_binop(b, OpCode::IMul, a, c4);
        emit_binop(b, OpCode::IDivS, m, c4)
    });
    let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
    assert!(arena.validate());
    assert_eq!(stats.nodes_rewritten, 0);
    assert!(arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::IMul)));
    assert!(
        arena
            .nodes
            .iter()
            .any(|n| n.opcode() == Some(OpCode::IDivS))
    );
    assert!(!arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::Shl)));
}

#[test]
fn upq_module_egraph_optimizes_all_functions() {
    let arena = build_single_block(1, |b| {
        let x = emit_param(b, 0);
        emit_binop(b, OpCode::ISub, x, x)
    });
    let mut module = UpqModule::new("egraph_test");
    module.intern_default_types();
    module.functions.push(arena);
    let stats = optimize_module_egraph(&mut module, EGraphConfig::default());
    assert!(!stats.fuel_exhausted);
    assert!(stats.nodes_rewritten > 0);
    let func = &module.functions[0];
    assert!(func.validate());
    let ret = func.nodes.last().expect("return node");
    assert_eq!(ret.opcode(), Some(OpCode::Return));
    assert_eq!(const_int_value(&func.nodes[ret.a as usize]), Some(0));
}

#[test]
fn algebraic_annihilation_rules_extract_identities() {
    let mut eg = EGraph::new(EGraphConfig::default());
    let x = add(&mut eg, ENode::Var(3));
    let sub_self = add(&mut eg, ENode::Sub(x, x));
    let xor_self = add(&mut eg, ENode::Xor(x, x));
    let and_self = add(&mut eg, ENode::And(x, x));
    let or_self = add(&mut eg, ENode::Or(x, x));

    assert!(!eg.saturate().fuel_exhausted);
    let best = eg.extract(&CostModel::default());

    assert_eq!(best[&eg.canonicalize(sub_self)], (1, ENode::ConstInt(0)));
    assert_eq!(best[&eg.canonicalize(xor_self)], (1, ENode::ConstInt(0)));
    assert_eq!(best[&eg.canonicalize(and_self)], (1, ENode::Var(3)));
    assert_eq!(best[&eg.canonicalize(or_self)], (1, ENode::Var(3)));
}

#[test]
fn constant_reassociation_extracts_same_sign_sum_and_guards_overflow() {
    let mut eg = EGraph::new(EGraphConfig::default());
    let x = add(&mut eg, ENode::Var(0));
    let c10 = add(&mut eg, ENode::ConstInt(10));
    let c25 = add(&mut eg, ENode::ConstInt(25));
    let c7 = add(&mut eg, ENode::ConstInt(7));
    let cm7 = add(&mut eg, ENode::ConstInt(-7));

    let inner = add(&mut eg, ENode::Add(x, c10));
    let outer = add(&mut eg, ENode::Add(inner, c25));
    // Opposite-sign `(7 + x) + (-7)` must NOT cancel to `x` because `7 + i64::MAX` traps.
    let cancel_inner = add(&mut eg, ENode::Add(c7, x));
    let cancel_outer = add(&mut eg, ENode::Add(cm7, cancel_inner));

    let _ = eg.saturate();
    let best = eg.extract(&CostModel::default());

    let (outer_cost, outer_node) = best[&eg.canonicalize(outer)];
    assert_eq!(outer_cost, 4);
    assert!(matches!(
        outer_node,
        ENode::Add(lhs, rhs)
            if (best[&eg.find_const(lhs)].1 == ENode::Var(0)
                && best[&eg.find_const(rhs)].1 == ENode::ConstInt(35))
                || (best[&eg.find_const(lhs)].1 == ENode::ConstInt(35)
                    && best[&eg.find_const(rhs)].1 == ENode::Var(0))
    ));
    assert!(!eg.equiv(cancel_outer, x));

    // Overflowing constant pair (i64::MAX + 1) must not reassociate and wrap to i64::MIN.
    let mut eg_ovf = EGraph::new(EGraphConfig::default());
    let y = add(&mut eg_ovf, ENode::Var(1));
    let cmax = add(&mut eg_ovf, ENode::ConstInt(i64::MAX));
    let c1 = add(&mut eg_ovf, ENode::ConstInt(1));
    let ovf_inner = add(&mut eg_ovf, ENode::Add(y, cmax));
    let ovf_outer = add(&mut eg_ovf, ENode::Add(ovf_inner, c1));

    assert!(!eg_ovf.saturate().fuel_exhausted);
    let best_ovf = eg_ovf.extract(&CostModel::default());
    assert_eq!(best_ovf[&eg_ovf.canonicalize(ovf_outer)].0, 7);
    assert!(
        !best_ovf
            .values()
            .any(|&(_, n)| n == ENode::ConstInt(i64::MIN))
    );
}

#[test]
fn upq_function_arena_reassociates_same_sign_constants_without_unsound_shift() {
    let mut arena = build_single_block(77, |b| {
        let x = emit_param(b, 0);
        let c10 = emit_const_int(b, 10);
        let c25 = emit_const_int(b, 25);
        let c8 = emit_const_int(b, 8);
        let add1 = emit_binop(b, OpCode::IAdd, x, c10);
        let add2 = emit_binop(b, OpCode::IAdd, add1, c25);
        emit_binop(b, OpCode::IMul, add2, c8)
    });
    assert!(arena.validate());
    let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
    assert!(arena.validate());
    assert!(!stats.fuel_exhausted);
    assert!(stats.nodes_rewritten > 0);
    // Trapping IMul by 8 must remain IMul (not unsoundly rewritten to Shl).
    assert!(arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::IMul)));
    assert!(!arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::Shl)));

    let ret = arena.nodes.last().expect("return node");
    assert_eq!(ret.opcode(), Some(OpCode::Return));
    let mul = arena.nodes[ret.a as usize];
    assert_eq!(mul.opcode(), Some(OpCode::IMul));
    let (a_node, b_node) = (arena.nodes[mul.a as usize], arena.nodes[mul.b as usize]);
    let sum = if a_node.opcode() == Some(OpCode::IAdd) {
        a_node
    } else {
        b_node
    };
    assert_eq!(sum.opcode(), Some(OpCode::IAdd));
    let (lhs, rhs) = (&arena.nodes[sum.a as usize], &arena.nodes[sum.b as usize]);
    let folded_ok = (lhs.opcode() == Some(OpCode::Param) && const_int_value(rhs) == Some(35))
        || (rhs.opcode() == Some(OpCode::Param) && const_int_value(lhs) == Some(35));
    assert!(folded_ok);
}
