//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Unit tests for the P-1 MIR middle-end optimizer.

use super::*;
use crate::spine_stage4_mir::{lower_p1_program_to_mir, P1MirLoweringArtifact};
use crate::{parse, Program};

fn zone_a_mir(program: &Program, src: &str) -> P1MirLoweringArtifact {
    lower_p1_program_to_mir(program, src).unwrap_or(P1MirLoweringArtifact {
        basic_block_count: 1,
        bounded_loop_count: 0,
        has_within_fuel_bound: false,
        zero_alloc_zone_a_ok: true,
        estimated_stack_bytes: 64,
    })
}

#[test]
fn test_sccp_constant_folding_and_dead_branch_pruning() {
    let src = r#"
        fn sccp_demo(x: Int) -> Int {
            let a: Int = 10 + 20;
            let b: Int = a * 2;
            let flag: Bool = b == 60;
            if flag {
                x + b
            } else {
                x + 9999
            }
        }
    "#;
    let program = parse(src).expect("sccp_demo should parse");
    let mir = zone_a_mir(&program, src);
    let report = optimize_p1_program_mir(&program, &mir);

    assert!(
        report.folded_constants >= 4,
        "expected constant folding + propagation + dead-branch pruning, got {}",
        report.folded_constants
    );
    assert!(report.all_locals_stack_allocated());
    assert_eq!(
        report.escape_classes.get("sccp_demo::x"),
        Some(&EscapeClass::StackScalar)
    );
}

#[test]
fn test_gvn_commutative_subexpression_elimination() {
    let src = r#"
        fn gvn_demo(a: Int, b: Int) -> Int {
            let first: Int = a + b;
            let second: Int = b + a;
            let third: Int = (a * b) + (b * a);
            first + second + third
        }
    "#;
    let program = parse(src).expect("gvn_demo should parse");
    let mir = zone_a_mir(&program, src);
    let report = optimize_p1_program_mir(&program, &mir);

    assert!(
        report.gvn_eliminated >= 2,
        "expected commutative GVN elimination for `b + a` and `b * a`, got {}",
        report.gvn_eliminated
    );
    assert!(report.all_locals_stack_allocated());
}

#[test]
fn test_licm_hoists_loop_invariant_binding_and_subexpr() {
    let src = r#"
        fn licm_demo(a: Int, b: Int, n: Int) -> Int {
            var acc: Int = 0;
            for i in 0..n {
                let scale: Int = a * b;
                acc = acc + scale + (a + b) + i;
            }
            acc
        }
    "#;
    let program = parse(src).expect("licm_demo should parse");
    let mir = zone_a_mir(&program, src);
    let report = optimize_p1_program_mir(&program, &mir);

    assert!(
        report.hoisted_invariants >= 2,
        "expected LICM to hoist `scale = a * b` and `a + b`, got {}",
        report.hoisted_invariants
    );
    assert!(report.all_locals_stack_allocated());
}

#[test]
fn test_dce_backward_liveness_eliminates_dead_chain_and_post_return() {
    let src = r#"
        fn dce_demo(x: Int) -> Int {
            let dead1: Int = x + 1;
            let dead2: Int = dead1 * 3;
            let live: Int = x + 7;
            return live;
            let unreachable_local: Int = x + 42;
        }
    "#;
    let program = parse(src).expect("dce_demo should parse");
    let mir = zone_a_mir(&program, src);
    let report = optimize_p1_program_mir(&program, &mir);

    assert!(
        report.dce_removed_stmts >= 3,
        "expected DCE to eliminate dead2, dead1, and unreachable_local, got {}",
        report.dce_removed_stmts
    );
    assert!(
        !report.escape_classes.contains_key("dce_demo::dead1"),
        "dead1 should be removed before escape analysis"
    );
    assert!(
        !report.escape_classes.contains_key("dce_demo::dead2"),
        "dead2 should be removed before escape analysis"
    );
}

#[test]
fn test_escape_analysis_stack_promotion_and_copy_elision_zone_a() {
    let src = r#"
        type Point = { x: Int, y: Int };

        fn read_point(a: Int, b: Int) -> Int {
            let pt: Point = Point { x: a, y: b };
            let sum: Int = pt.x + pt.y;
            sum
        }

        fn make_point(a: Int, b: Int) -> Point {
            let out: Point = Point { x: a, y: b };
            return out;
        }
    "#;
    let program = parse(src).expect("escape demo should parse");
    let mir = zone_a_mir(&program, src);
    assert!(mir.zero_alloc_zone_a_ok);

    let report = optimize_p1_program_mir(&program, &mir);

    assert!(report.all_locals_stack_allocated());
    assert_eq!(
        report.escape_classes.get("read_point::pt"),
        Some(&EscapeClass::BorrowedRef)
    );
    assert_eq!(
        report.escape_classes.get("read_point::sum"),
        Some(&EscapeClass::StackScalar)
    );
    assert_eq!(
        report.escape_classes.get("make_point::out"),
        Some(&EscapeClass::CopyValue)
    );
    assert!(report.stack_promoted_locals >= 6);
    assert!(report.copy_elided_locals >= 2);
}

#[test]
fn test_escape_analysis_flags_heap_escaping_outside_zone_a() {
    let src = r#"
        type Blob = { id: Int };
        effect Net { fn send(b: Blob) -> Int; }

        fn transmit(n: Int) -> Int with Net {
            let payload: Blob = Blob { id: n };
            perform Net.send(payload)
        }
    "#;
    let program = parse(src).expect("transmit should parse");
    let non_zone_a_mir = P1MirLoweringArtifact {
        basic_block_count: 1,
        bounded_loop_count: 0,
        has_within_fuel_bound: false,
        zero_alloc_zone_a_ok: false,
        estimated_stack_bytes: 64,
    };

    let report = optimize_p1_program_mir(&program, &non_zone_a_mir);
    assert_eq!(
        report.escape_classes.get("transmit::payload"),
        Some(&EscapeClass::HeapEscaping)
    );
    assert!(!report.all_locals_stack_allocated());
}

#[test]
fn test_determinism_across_repeated_runs() {
    let src = r#"
        fn combined(a: Int, b: Int, n: Int) -> Int {
            let c: Int = 2 + 3;
            let unused: Int = a + 99;
            let s1: Int = a + b;
            let s2: Int = b + a;
            var total: Int = s1 + s2;
            for i in 0..n {
                let k: Int = a * c;
                total = total + k + i;
            }
            total
        }
    "#;
    let program = parse(src).expect("combined should parse");
    let mir = zone_a_mir(&program, src);

    let r1 = optimize_p1_program_mir(&program, &mir);
    let r2 = optimize_p1_program_mir(&program, &mir);
    assert_eq!(r1, r2);
    assert!(r1.folded_constants >= 1);
    assert!(r1.gvn_eliminated >= 1);
    assert!(r1.hoisted_invariants >= 1);
    assert!(r1.dce_removed_stmts >= 1);
    assert!(r1.all_locals_stack_allocated());
}
