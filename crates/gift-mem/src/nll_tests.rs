// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-mem::nll`.

use super::*;

fn borrow(holder: u32, place: Place, kind: BorrowKind) -> Stmt {
    Stmt::Borrow {
        holder,
        place,
        kind,
    }
}

fn single_block_cfg(locals: &[(u32, Option<u32>)], stmts: Vec<Stmt>) -> BorrowCfg {
    let mut cfg = BorrowCfg::new(0);
    for &(id, fields) in locals {
        match fields {
            Some(n) => cfg.declare_local_with_fields(id, n),
            None => cfg.declare_local(id),
        }
    }
    cfg.add_block(BasicBlock::new(0, stmts, vec![]));
    cfg
}

#[test]
fn disjoint_field_mut_borrows_are_allowed() {
    let (a, ax, ay) = (
        Place::local(0),
        Place::local(0).field(0),
        Place::local(0).field(1),
    );
    assert!(!places_conflict(&ax, &ay));
    assert!(places_conflict(&a, &ax));
    assert!(places_conflict(&a.index(), &a.index()));

    let cfg = single_block_cfg(
        &[(0, Some(2)), (1, None), (2, None)],
        vec![
            Stmt::Assign { place: a },
            borrow(1, ax, BorrowKind::Mut),
            borrow(2, ay, BorrowKind::Mut),
            Stmt::UseHolder { holder: 1 },
            Stmt::UseHolder { holder: 2 },
        ],
    );
    let analysis = BorrowChecker::check(&cfg);
    assert!(analysis.is_ok(), "unexpected errors: {analysis:?}");
}

#[test]
fn conflicting_mut_borrows_and_read_while_mut_borrowed_fail() {
    let (a, ax) = (Place::local(0), Place::local(0).field(0));
    let cfg = single_block_cfg(
        &[(0, Some(2)), (1, None), (2, None)],
        vec![
            Stmt::Assign { place: a.clone() },
            borrow(1, a, BorrowKind::Mut),
            borrow(2, ax.clone(), BorrowKind::Mut),
            Stmt::Read { place: ax.clone() },
            Stmt::UseHolder { holder: 1 },
            Stmt::UseHolder { holder: 2 },
        ],
    );
    let errors = BorrowChecker::check(&cfg).expect_err("expected borrow conflicts");
    assert!(errors.contains(&BorrowError::MutWhileBorrowed {
        point: Point::new(0, 2),
        place: ax.clone(),
        conflicting_loan: LoanId(0),
    }));
    assert!(errors.contains(&BorrowError::ReadWhileMutBorrowed {
        point: Point::new(0, 3),
        place: ax,
        conflicting_loan: LoanId(0),
    }));
}

#[test]
fn non_lexical_early_release_allows_mutation_after_last_use() {
    let a = Place::local(0);
    let cfg = single_block_cfg(
        &[(0, None), (1, None)],
        vec![
            Stmt::Assign { place: a.clone() },
            borrow(1, a.clone(), BorrowKind::Shared),
            Stmt::UseHolder { holder: 1 },
            Stmt::Assign { place: a },
        ],
    );
    let analysis = BorrowChecker::check(&cfg).expect("NLL early release must succeed");
    assert!(analysis.live_loans_at(Point::new(0, 2)).contains(LoanId(0)));
    assert!(analysis.live_loans_at(Point::new(0, 3)).is_empty());
}

#[test]
fn loop_back_edge_detects_cross_iteration_borrow_conflict() {
    let a = Place::local(0);
    let mut cfg = BorrowCfg::new(0);
    cfg.declare_local(0);
    cfg.declare_local(1);
    cfg.add_block(BasicBlock::new(
        0,
        vec![
            Stmt::Assign { place: a.clone() },
            borrow(1, a.clone(), BorrowKind::Shared),
        ],
        vec![1],
    ));
    cfg.add_block(BasicBlock::new(
        1,
        vec![
            Stmt::Assign { place: a.clone() },
            Stmt::UseHolder { holder: 1 },
        ],
        vec![1, 2],
    ));
    cfg.add_block(BasicBlock::new(2, vec![], vec![]));

    let errors = BorrowChecker::check(&cfg).expect_err("expected loop borrow conflict");
    assert!(errors.contains(&BorrowError::MutWhileBorrowed {
        point: Point::new(1, 0),
        place: a,
        conflicting_loan: LoanId(0),
    }));
}

#[test]
fn use_after_move_is_detected() {
    let a = Place::local(0);
    let cfg = single_block_cfg(
        &[(0, None)],
        vec![
            Stmt::Assign { place: a.clone() },
            Stmt::Move { place: a.clone() },
            Stmt::Read { place: a.clone() },
        ],
    );
    let errors = BorrowChecker::check(&cfg).expect_err("expected use-after-move");
    assert_eq!(
        errors,
        vec![BorrowError::UseAfterMove {
            point: Point::new(0, 2),
            place: a
        }]
    );
}

#[test]
fn exceeding_64_loan_budget_returns_budget_error() {
    let a = Place::local(0);
    let mut cfg = BorrowCfg::new(0);
    cfg.declare_local(0);
    let mut stmts = vec![Stmt::Assign { place: a.clone() }];
    for i in 1..=65u32 {
        cfg.declare_local(i);
        stmts.push(borrow(i, a.clone(), BorrowKind::Shared));
    }
    cfg.add_block(BasicBlock::new(0, stmts, vec![]));

    let errors = BorrowChecker::check(&cfg).expect_err("expected loan budget error");
    assert_eq!(
        errors,
        vec![BorrowError::LoanBudgetExceeded {
            attempted: 65,
            limit: MAX_LOANS
        }]
    );
}
