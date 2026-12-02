// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `egraph` (part 3: CT secret taint & egg bridge).

use super::tests_p1::{add, build_single_block};
use super::*;

#[test]
fn ct_secret_taint_is_ored_on_merge_and_never_algebraically_rewritten() {
    // 1. Built-in EGraph: OR is_secret across merged classes & skip rewriting secret classes.
    let mut eg = EGraph::new(EGraphConfig::default());
    let a = add(&mut eg, ENode::Var(0));
    let b = add(&mut eg, ENode::Var(1));
    eg.mark_secret(b);
    assert!(!eg.is_secret(a));
    assert!(eg.is_secret(b));
    let merged = eg.union(a, b);
    assert!(eg.is_secret(merged));
    assert!(eg.is_secret(a));

    let s_xor = add(&mut eg, ENode::Xor(a, a));
    eg.mark_secret(s_xor);
    let _ = eg.saturate();
    let best = eg.extract(&CostModel::default());
    assert!(matches!(best[&eg.canonicalize(s_xor)].1, ENode::Xor(_, _)));

    // 2. UPQ arena: IS_CT_SECRET node is never algebraically rewritten by optimize_function_egraph.
    let mut arena = build_single_block(88, |b| {
        let s = b.emit(
            make_inline_op(OpCode::Param, ZoneTag::ZoneA, true, true, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(
            make_inline_op(
                OpCode::BitXor,
                ZoneTag::ZoneA,
                true,
                true,
                s.raw(),
                s.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    });
    let snapshot = arena.clone();
    let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
    assert!(arena.validate());
    assert_eq!(stats.nodes_rewritten, 0);
    assert_eq!(arena, snapshot);
    assert!(arena.nodes.iter().any(
        |n| n.opcode() == Some(OpCode::BitXor) && (n.flags & NodeFlags::IS_CT_SECRET) != 0
    ));
}

#[cfg(feature = "industrial-wheels")]
#[test]
fn egg_bridge_simplifies_arithmetic_and_shift_identities() {
    assert_eq!(
        simplify_sexpr_with_egg("(* (+ x 0) 2)"),
        Ok("(<< x 1)".to_string())
    );
    assert_eq!(simplify_sexpr_with_egg("(- y y)"), Ok("0".to_string()));
    assert_eq!(
        simplify_sexpr_with_egg("(+ z z)"),
        Ok("(<< z 1)".to_string())
    );
    assert_eq!(
        simplify_sexpr_with_egg("(* (+ a 0) 1)"),
        Ok("a".to_string())
    );
    assert_eq!(simplify_sexpr_with_egg("(* x 0)"), Ok("0".to_string()));
}

#[cfg(not(feature = "industrial-wheels"))]
#[test]
fn egg_bridge_fallback_reports_missing_feature() {
    assert!(simplify_sexpr_with_egg("(* (+ x 0) 2)").is_err());
}
