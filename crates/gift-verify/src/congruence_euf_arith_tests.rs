// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `congruence_euf_arith`.

use super::*;

fn ineq(terms: &[(u32, i128)], rhs: i128) -> LinearInequality {
    LinearInequality::new(terms.iter().copied().collect(), rhs)
}

#[test]
fn euf_basic_congruence_unsat() {
    let mut euf = EufSolver::new();
    let (a, b) = (euf.new_term(), euf.new_term());
    let (fa, fb) = (euf.add_app(100, vec![a]), euf.add_app(100, vec![b]));
    euf.assert_eq(a, b);
    euf.assert_neq(fa, fb);
    assert_eq!(
        euf.check_sat(),
        EufResult::Unsat {
            violated_disequality: (fa, fb)
        }
    );
}

#[test]
fn euf_nested_congruence_fixed_point() {
    let mut euf = EufSolver::new();
    let (a, b) = (euf.new_term(), euf.new_term());
    let f3a = (0..3).fold(a, |acc, _| euf.add_app(1, vec![acc]));
    let f3b = (0..3).fold(b, |acc, _| euf.add_app(1, vec![acc]));
    euf.assert_neq(f3a, f3b);
    assert_eq!(euf.check_sat(), EufResult::Sat);
    euf.assert_eq(a, b);
    assert_eq!(
        euf.check_sat(),
        EufResult::Unsat {
            violated_disequality: (f3a, f3b)
        }
    );
    assert!(euf.are_equal(f3a, f3b));
}

#[test]
fn euf_distinct_functions_remain_sat() {
    let mut euf = EufSolver::new();
    let (a, b) = (euf.new_term(), euf.new_term());
    let (fa, gb) = (euf.add_app(1, vec![a]), euf.add_app(2, vec![b]));
    euf.assert_eq(a, b);
    euf.assert_neq(fa, gb);
    assert_eq!(euf.check_sat(), EufResult::Sat);
    assert!(!euf.are_equal(fa, gb));
    assert_eq!(euf.signature_table().len(), 2);
}

#[test]
fn euf_multi_arity_congruence() {
    let mut euf = EufSolver::new();
    let (x1, y1, x2, y2) = (
        euf.new_term(),
        euf.new_term(),
        euf.new_term(),
        euf.new_term(),
    );
    let (hx, hy) = (euf.add_app(7, vec![x1, x2]), euf.add_app(7, vec![y1, y2]));
    euf.assert_eq(x1, y1);
    euf.assert_neq(hx, hy);
    assert_eq!(euf.check_sat(), EufResult::Sat);
    euf.assert_eq(x2, y2);
    assert_eq!(
        euf.check_sat(),
        EufResult::Unsat {
            violated_disequality: (hx, hy)
        }
    );
}

#[test]
fn idl_negative_cycle_unsat_core() {
    let mut idl = IdlSolver::new();
    let (c0, c1, c2) = (
        idl.add_constraint(0, 1, 1),
        idl.add_constraint(1, 2, 1),
        idl.add_constraint(2, 0, -3),
    );
    let _unrelated = idl.add_constraint(10, 11, 5);
    let IdlResult::Unsat(core) = idl.check_sat() else {
        panic!("expected UNSAT");
    };
    assert_eq!(core.len(), 3);
    assert_eq!(
        core.iter().copied().collect::<BTreeSet<_>>(),
        BTreeSet::from([c0, c1, c2])
    );
    assert!(
        core.iter()
            .map(|&i| idl.constraints()[i].bound)
            .sum::<i128>()
            < 0
    );
}

#[test]
fn idl_sat_model_verifies_all_constraints() {
    let mut idl = IdlSolver::new();
    for (x, y, b) in [(0, 1, 3), (1, 2, -2), (2, 0, 0), (3, 0, 10)] {
        idl.add_constraint(x, y, b);
    }
    let IdlResult::Sat(model) = idl.check_sat() else {
        panic!("expected SAT");
    };
    for c in idl.constraints() {
        assert!(model[&c.x] - model[&c.y] <= c.bound);
    }
}

#[test]
fn idl_self_loop_negative_unsat() {
    let mut idl = IdlSolver::new();
    let c0 = idl.add_constraint(5, 5, -1);
    assert_eq!(idl.check_sat(), IdlResult::Unsat(vec![c0]));
}

#[test]
fn idl_entailed_equality_transitive_chain() {
    let mut idl = IdlSolver::new();
    for (x, y) in [(1, 2), (2, 3), (3, 1), (4, 1)] {
        idl.add_le(x, y);
    }
    let IdlResult::Sat(model) = idl.check_sat() else {
        panic!("expected SAT");
    };
    assert_eq!(idl.entailed_equality_classes(&model), vec![vec![1, 2, 3]]);
}

#[test]
fn fourier_motzkin_unsat_system() {
    let ineqs = [
        ineq(&[(0, 1), (1, 1)], 1),
        ineq(&[(0, -1), (1, 1)], 1),
        ineq(&[(1, -1)], -2),
    ];
    assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Unsat);
}

#[test]
fn fourier_motzkin_sat_system() {
    let ineqs = [
        ineq(&[(0, 2), (1, 3)], 12),
        ineq(&[(0, -1), (1, 1)], 1),
        ineq(&[(0, -1)], 0),
        ineq(&[(1, -1)], 0),
    ];
    assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Sat);
}

#[test]
fn fourier_motzkin_respects_budget_cap() {
    let ineqs: Vec<_> = (1_u32..=3)
        .flat_map(|i| {
            [
                ineq(&[(0, 1), (i, 1)], 10),
                ineq(&[(0, -1), (i + 10, 1)], 10),
            ]
        })
        .collect();
    assert_eq!(fourier_motzkin_sat(&ineqs, 4), FmResult::BudgetExceeded);
    assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Sat);
}

#[test]
fn nelson_oppen_idl_to_euf_unsat() {
    let mut no = NelsonOppenCombiner::new();
    let (x, y) = (no.new_term(), no.new_term());
    let (fx, fy) = (no.add_app(42, vec![x]), no.add_app(42, vec![y]));
    no.assert_le(x, y);
    no.assert_le(y, x);
    no.assert_neq(fx, fy);
    let NelsonOppenResult::UnsatEuf {
        violated_disequality,
        rounds,
    } = no.check_sat()
    else {
        panic!("expected UnsatEuf");
    };
    assert_eq!(violated_disequality, (fx, fy));
    assert!(rounds >= 2);
}

#[test]
fn nelson_oppen_euf_to_idl_unsat() {
    let mut no = NelsonOppenCombiner::new();
    let (a, b) = (no.new_term(), no.new_term());
    let (fa, fb) = (no.add_app(7, vec![a]), no.add_app(7, vec![b]));
    no.assert_eq(a, b);
    no.assert_lt(fa, fb);
    let NelsonOppenResult::UnsatIdl {
        negative_cycle,
        rounds,
    } = no.check_sat()
    else {
        panic!("expected UnsatIdl");
    };
    assert!(!negative_cycle.is_empty());
    assert_eq!(rounds, 1);
}

#[test]
fn nelson_oppen_multi_round_ping_pong_unsat() {
    let mut no = NelsonOppenCombiner::new();
    let (x, y, w) = (no.new_term(), no.new_term(), no.new_term());
    let (fx, fy) = (no.add_app(1, vec![x]), no.add_app(1, vec![y]));
    let (gfx, gw) = (no.add_app(2, vec![fx]), no.add_app(2, vec![w]));
    for (l, r) in [(x, y), (y, x), (fx, w), (w, fy)] {
        no.assert_le(l, r);
    }
    no.assert_neq(gfx, gw);
    let NelsonOppenResult::UnsatEuf {
        violated_disequality,
        rounds,
    } = no.check_sat()
    else {
        panic!("expected UnsatEuf");
    };
    assert_eq!(violated_disequality, (gfx, gw));
    assert!(rounds >= 3);
}

#[test]
fn nelson_oppen_combined_sat() {
    let mut no = NelsonOppenCombiner::new();
    let (x, y) = (no.new_term(), no.new_term());
    let (fx, fy) = (no.add_app(1, vec![x]), no.add_app(1, vec![y]));
    no.assert_le(x, y);
    no.assert_neq(fx, fy);
    let NelsonOppenResult::Sat { idl_model, rounds } = no.check_sat() else {
        panic!("expected Sat");
    };
    assert!(idl_model[&x] <= idl_model[&y]);
    assert_eq!(rounds, 1);
}
