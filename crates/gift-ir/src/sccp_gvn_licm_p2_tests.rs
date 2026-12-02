// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sccp_gvn_licm` (part 2: GVN, intervals, LICM, module passes).

use super::p1_tests::{IrB, op_of};
use super::*;
use crate::module::TY_I64;

#[test]
fn gvn_deduplicates_commutative_dominated_exprs_and_respects_dom_scope() {
    let mut b = IrB::new();
    let (b0, b1, b2) = (b.blk(), b.blk(), b.blk());
    b.switch(b0);
    let (x, y) = (b.param(0), b.param(1));
    let cond = b.icmp(CmpPred::LtS, x, y);
    let e1 = b.bin(OpCode::IAdd, x, y);
    b.br(cond, b1, b2);
    b.switch(b1);
    let e2 = b.bin(OpCode::IAdd, y, x);
    let e3 = b.bin(OpCode::IMul, x, y);
    let sum1 = b.bin(OpCode::IAdd, e2, e3);
    b.ret(sum1);
    b.switch(b2);
    let e4 = b.bin(OpCode::IMul, y, x);
    b.ret(e4);
    b.edges(&[(b0, b1), (b0, b2)]);

    let mut arena = b.finish(3, 1);
    let stats = run_gvn(&mut arena);
    assert!(arena.validate());
    assert_eq!(
        (
            stats.blocks_visited,
            stats.eliminated_expressions,
            stats.rewritten_uses
        ),
        (3, 1, 1)
    );
    assert_eq!(op_of(&arena, e2), Some(OpCode::Nop));
    assert_eq!(arena.node(sum1).map(|n| n.a), Some(e1.raw()));
    assert_eq!(op_of(&arena, e4), Some(OpCode::IMul));
}

#[test]
fn interval_widening_converges_and_licm_identifies_loop_invariant_nodes() {
    let mut b = IrB::new();
    let (entry, header, exit) = (b.blk(), b.blk(), b.blk());
    b.switch(entry);
    let (k, init, c7, c1, limit) = (b.param(0), b.ci(0), b.ci(7), b.ci(1), b.ci(10));
    b.jmp(header);
    b.switch(header);
    let expected_next = NodeId(8);
    let phi = b.phi(&[(entry, init), (header, expected_next)]);
    let inv = b.bin(OpCode::IAdd, k, c7);
    let next = b.bin(OpCode::IAdd, phi, c1);
    assert_eq!(next, expected_next);
    let cmp = b.icmp(CmpPred::LtS, next, limit);
    b.br(cmp, header, exit);
    b.switch(exit);
    let res = b.bin(OpCode::IAdd, phi, inv);
    b.ret(res);
    b.edges(&[(entry, header), (header, header), (header, exit)]);

    let arena = b.finish(4, 1);
    assert!(arena.validate());
    let report = analyze_intervals_and_licm(&arena);
    assert!(report.converged && report.widening_steps > 0);
    assert_eq!(report.loop_count, 1);
    assert_eq!(report.intervals.get(&init.raw()), Some(&(0, 0)));
    assert_eq!(report.intervals.get(&c7.raw()), Some(&(7, 7)));
    assert!(report.hoist_candidates.contains(&LicmCandidate {
        node: inv,
        block: header,
        loop_header: header
    }));
    assert!(!report.hoist_candidates.iter().any(|c| c.node == next));
}

#[test]
fn interval_arithmetic_handles_bounds_and_fail_closed_i128_overflow() {
    let (a, b) = (Interval::range(-3, 5), Interval::range(2, 4));
    assert_eq!(a.add(b), Interval::range(-1, 9));
    assert_eq!(a.sub(b), Interval::range(-7, 3));
    assert_eq!(a.mul(b), Interval::range(-12, 20));
    assert_eq!(a.neg(), Interval::range(-5, 3));
    assert!(a.fits_i64());

    let max_iv = Interval::singleton(i128::MAX);
    assert_eq!(max_iv.add(Interval::singleton(1)), Interval::Top);
    assert_eq!(max_iv.mul(Interval::singleton(2)), Interval::Top);
    assert_eq!(Interval::singleton(i128::MIN).neg(), Interval::Top);

    let w1 = Interval::singleton(0).widen(Interval::range(0, 1));
    assert_eq!(w1, Interval::range(0, i128::from(i64::MAX)));
    assert_eq!(
        w1.widen(Interval::range(0, i128::from(i64::MAX) + 1)),
        Interval::Top
    );
}

#[test]
fn optimize_module_sccp_gvn_combines_both_passes() {
    let mut b = IrB::new();
    let b0 = b.blk();
    b.switch(b0);
    let (x, c3, c4) = (b.param(0), b.ci(3), b.ci(4));
    let k = b.bin(OpCode::IAdd, c3, c4);
    let a1 = b.bin(OpCode::IAdd, x, k);
    let a2 = b.bin(OpCode::IAdd, k, x);
    let sum = b.bin(OpCode::IAdd, a1, a2);
    b.ret(sum);

    let mut module = UpqModule::new("sccp_gvn_demo");
    module.intern_default_types();
    module.functions.push(b.finish(10, 1));
    let stats = optimize_module_sccp_gvn(&mut module);
    assert_eq!(
        (
            stats.sccp.folded_constants,
            stats.gvn.eliminated_expressions
        ),
        (1, 1)
    );
    assert!(module.functions[0].validate());
}

#[test]
fn gvn_canonicalizes_all_commutative_ops_and_icmp_predicates() {
    let mut b = IrB::new();
    let b0 = b.blk();
    b.switch(b0);
    let (x, y) = (b.param(0), b.param(1));
    let ops = [
        OpCode::IAdd,
        OpCode::IMul,
        OpCode::BitAnd,
        OpCode::BitOr,
        OpCode::BitXor,
    ];
    let [a1, m1, and1, or1, xor1] = ops.map(|op| b.bin(op, x, y));
    let [a2, m2, and2, or2, xor2] = ops.map(|op| b.bin(op, y, x));
    let [eq1, ne1, lt1] = [CmpPred::Eq, CmpPred::Ne, CmpPred::LtS].map(|p| b.icmp(p, x, y));
    let [eq2, ne2, gt2] = [CmpPred::Eq, CmpPred::Ne, CmpPred::GtS].map(|p| b.icmp(p, y, x));
    let u1 = b.bin(OpCode::IAdd, a2, m2);
    let u2 = b.bin(OpCode::BitOr, and2, or2);
    let u3 = b.bin(OpCode::IAdd, u1, xor2);
    let s1 = b.sel(eq2, u2, u3, TY_I64);
    let s2 = b.sel(ne2, s1, u3, TY_I64);
    let s3 = b.sel(gt2, s2, u1, TY_I64);
    b.ret(s3);

    let mut arena = b.finish(11, 2);
    let id_aliases: Vec<u32> = (0..arena.nodes.len() as u32).collect();
    let ka1 = GvnKey::from_node(arena.node(a1).expect("a1"), TY_I64, &id_aliases).expect("ka1");
    let ka2 = GvnKey::from_node(arena.node(a2).expect("a2"), TY_I64, &id_aliases).expect("ka2");
    assert_eq!(ka1, ka2);
    assert!(ka1.a <= ka1.b);
    assert_eq!(
        GvnKey::from_node(arena.node(eq1).expect("eq1"), TY_BOOL, &id_aliases),
        GvnKey::from_node(arena.node(eq2).expect("eq2"), TY_BOOL, &id_aliases),
    );

    let stats = run_gvn(&mut arena);
    assert!(arena.validate());
    assert_eq!((stats.eliminated_expressions, stats.rewritten_uses), (8, 8));
    for dup in [a2, m2, and2, or2, xor2, eq2, ne2, gt2] {
        assert_eq!(op_of(&arena, dup), Some(OpCode::Nop));
    }
    assert_eq!(
        arena.node(u1).map(|n| (n.a, n.b)),
        Some((a1.raw(), m1.raw()))
    );
    assert_eq!(
        arena.node(u2).map(|n| (n.a, n.b)),
        Some((and1.raw(), or1.raw()))
    );
    assert_eq!(arena.node(u3).map(|n| n.b), Some(xor1.raw()));
    for (sel, expected) in [(s1, eq1), (s2, ne1), (s3, lt1)] {
        assert_eq!(arena.node(sel).map(|n| n.a), Some(expected.raw()));
    }
}
