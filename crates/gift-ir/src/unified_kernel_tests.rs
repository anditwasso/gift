// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `unified_kernel`.

use super::*;
use crate::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

#[test]
fn union_find_deterministic_smallest_root_and_compression() {
    let mut uf = UnionFind::new(5);
    assert_eq!(uf.len(), 5);
    assert!(!uf.is_empty());
    assert_eq!(uf.push(), 5);

    assert_eq!(uf.union(5, 3), 3);
    assert_eq!(uf.union(3, 1), 1);
    assert_eq!(uf.union(4, 2), 2);
    assert_eq!(uf.union(4, 5), 1);
    assert!(uf.same_set(5, 2));
    assert!(!uf.same_set(0, 1));
    assert_eq!(uf.find(5), 1);
    assert_eq!(uf.find_const(5), 1);
    assert_eq!(uf.find(99), 99);
}

#[test]
fn closed_interval_arithmetic_lattice_and_repr_narrowing() {
    let a = ClosedInterval::range(-4, 10);
    let b = ClosedInterval::range(2, 5);
    assert_eq!(a.add(b), ClosedInterval::Range(-2, 15));
    assert_eq!(a.sub(b), ClosedInterval::Range(-9, 8));
    assert_eq!(a.mul(b), ClosedInterval::Range(-20, 50));
    assert_eq!(ClosedInterval::range(5, 2), ClosedInterval::Bottom);
    assert_eq!(
        ClosedInterval::singleton(i128::MAX).add(ClosedInterval::singleton(1)),
        ClosedInterval::Top
    );

    assert_eq!(
        ClosedInterval::range(0, 255).narrow_to_int_repr(),
        IntRepr::U8
    );
    assert_eq!(
        ClosedInterval::range(-128, 127).narrow_to_int_repr(),
        IntRepr::I8
    );
    assert_eq!(
        ClosedInterval::range(0, 70_000).narrow_to_int_repr(),
        IntRepr::U32
    );
    assert_eq!(ClosedInterval::Top.narrow_to_int_repr(), IntRepr::I128);
    assert_eq!(ClosedInterval::Bottom.narrow_to_int_repr(), IntRepr::U8);
}

#[test]
fn fixed_point_solver_converges_precisely_with_widening_and_fuel_cap() {
    let acyclic = solve_monotone_fixed_point::<ClosedInterval, _>(3, 16, |idx, state| match idx {
        0 => ClosedInterval::range(0, 10),
        1 => state[0].add(ClosedInterval::singleton(5)),
        2 => state[0].join(&state[1]),
        _ => ClosedInterval::Bottom,
    });
    assert!(acyclic.converged);
    assert_eq!(acyclic.values[0], ClosedInterval::Range(0, 10));
    assert_eq!(acyclic.values[1], ClosedInterval::Range(5, 15));
    assert_eq!(acyclic.values[2], ClosedInterval::Range(0, 15));

    let cyclic = solve_monotone_fixed_point::<ClosedInterval, _>(2, 16, |idx, state| match idx {
        0 => ClosedInterval::singleton(0).join(&state[1]),
        1 => state[0].add(ClosedInterval::singleton(1)),
        _ => ClosedInterval::Bottom,
    });
    assert!(cyclic.converged);
    assert!(cyclic.iterations <= 16);
    assert_eq!(cyclic.values[0], ClosedInterval::Top);
    assert_eq!(cyclic.values[1], ClosedInterval::Top);

    let capped =
        solve_monotone_fixed_point::<ClosedInterval, _>(1, 0, |_, _| ClosedInterval::singleton(1));
    assert!(!capped.converged);
    assert_eq!(capped.iterations, 0);
}

#[test]
fn node_operand_ids_extracts_inline_and_ext_slice_operands() {
    let mut arena = UpqFunctionArena::new(1, 0);
    let inline_meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let ext_meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::ExtSlice,
    );

    let add = UpqNode::new(OpCode::IAdd, inline_meta, NodeFlags::EMPTY, 1, 2, 0);
    let mut out = vec![99];
    node_operand_ids(&arena, &add, &mut out);
    assert_eq!(out, vec![1, 2]);

    let (off, len) = arena.push_ext_operands(&[0, 10, 1, 20, 2, NodeId::NONE.raw()]);
    let phi = UpqNode::new(OpCode::Phi, ext_meta, NodeFlags::EMPTY, off, len, 0);
    node_operand_ids(&arena, &phi, &mut out);
    assert_eq!(out, vec![10, 20]);
}
