//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::*;
use crate::{
    Block, EnumDecl, Expr, FnDecl, MatchArm, Param, Program, RecordDecl, RecordField, Span, Stmt,
    Type,
};

fn empty_program() -> Program {
    Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    }
}

#[test]
fn maranget_column_heuristic_prefers_needed_minimal_branching_factor() {
    let mut reg = TypeRegistry::with_builtins();
    reg.register_type(
        "Quad",
        vec![
            CtorSig::unit("Q1"),
            CtorSig::unit("Q2"),
            CtorSig::unit("Q3"),
            CtorSig::unit("Q4"),
        ],
    );

    // Col 0 has branching factor 4 (Q1..Q4); Col 1 is Bool (branching factor 2) and needed by row 0.
    let matrix = PatternMatrix::new(
        vec![
            PatternRow::new(vec![Pattern::unit("Q1"), Pattern::unit("true")], 0),
            PatternRow::new(vec![Pattern::unit("Q2"), Pattern::unit("true")], 1),
            PatternRow::new(vec![Pattern::unit("Q3"), Pattern::unit("false")], 2),
            PatternRow::new(vec![Pattern::unit("Q4"), Pattern::unit("false")], 3),
            PatternRow::new(vec![Pattern::wildcard(), Pattern::wildcard()], 4),
        ],
        vec![Some("Quad".to_string()), Some("Bool".to_string())],
    );

    let selected = matrix.select_column(&reg);
    assert_eq!(
        selected, 1,
        "should select Bool column with branching factor 2 over Quad column with branching factor 4"
    );

    let tree = compile_decision_tree(&matrix, &reg);
    assert!(tree.is_exhaustive());
    assert_eq!(tree.max_depth(), 2);
    match tree {
        DecisionTree::Switch {
            scrutinee_col,
            cases,
            default,
        } => {
            assert_eq!(scrutinee_col, 1);
            assert_eq!(cases.len(), 2);
            assert!(default.is_none(), "Bool signature is complete");
        }
        other => panic!("expected Switch on col 1, got {other:?}"),
    }
}

#[test]
fn maranget_column_heuristic_prefers_needed_over_wildcard_first_row() {
    let reg = TypeRegistry::with_builtins();
    // Row 0 has Wildcard in col 0 (not needed) and `true` in col 1 (needed).
    let matrix = PatternMatrix::new(
        vec![
            PatternRow::new(vec![Pattern::wildcard(), Pattern::unit("true")], 0),
            PatternRow::new(vec![Pattern::unit("true"), Pattern::unit("false")], 1),
            PatternRow::new(vec![Pattern::unit("false"), Pattern::unit("false")], 2),
        ],
        vec![Some("Bool".to_string()), Some("Bool".to_string())],
    );

    assert_eq!(matrix.select_column(&reg), 1);
    let tree = matrix.compile(&reg);
    assert!(tree.is_exhaustive());
    assert!(tree.unreachable_arms(3).is_empty());
    assert_eq!(tree.max_depth(), 2);
}

#[test]
fn maranget_specialize_and_default_matrix_nested_constructors() {
    let mut reg = TypeRegistry::with_builtins();
    reg.register_type(
        "OptBool",
        vec![
            CtorSig::unit("None"),
            CtorSig::with_fields("Some", vec![Some("Bool".to_string())]),
        ],
    );

    let matrix = PatternMatrix::new(
        vec![
            PatternRow::new(vec![Pattern::ctor("Some", vec![Pattern::unit("true")])], 0),
            PatternRow::new(vec![Pattern::ctor("Some", vec![Pattern::unit("false")])], 1),
            PatternRow::new(vec![Pattern::wildcard()], 2),
        ],
        vec![Some("OptBool".to_string())],
    );

    let spec_some = matrix.specialize(0, "Some", 1, &[Some("Bool".to_string())]);
    assert_eq!(spec_some.rows.len(), 3);
    assert_eq!(spec_some.rows[0].patterns, vec![Pattern::unit("true")]);
    assert_eq!(spec_some.rows[1].patterns, vec![Pattern::unit("false")]);
    assert_eq!(spec_some.rows[2].patterns, vec![Pattern::wildcard()]);

    let def_mat = matrix.default_matrix(0);
    assert_eq!(def_mat.rows.len(), 1);
    assert_eq!(def_mat.rows[0].arm_idx, 2);

    let tree = matrix.compile(&reg);
    assert!(tree.is_exhaustive());
    assert!(tree.unreachable_arms(3).is_empty());
    assert_eq!(tree.max_depth(), 2);
}

#[test]
fn maranget_detects_non_exhaustive_and_unreachable_arms() {
    let mut reg = TypeRegistry::with_builtins();
    reg.register_type(
        "TxKind",
        vec![
            CtorSig::unit("Transfer"),
            CtorSig::unit("Fee"),
            CtorSig::unit("Refund"),
        ],
    );

    // Missing Refund, duplicate Transfer at arm 1.
    let matrix = PatternMatrix::new(
        vec![
            PatternRow::new(vec![Pattern::unit("Transfer")], 0),
            PatternRow::new(vec![Pattern::unit("Transfer")], 1),
            PatternRow::new(vec![Pattern::unit("Fee")], 2),
        ],
        vec![Some("TxKind".to_string())],
    );

    let tree = matrix.compile(&reg);
    assert!(!tree.is_exhaustive());
    assert_eq!(tree.unreachable_arms(3), vec![1]);
}

#[test]
fn maranget_or_pattern_exhaustiveness() {
    let mut reg = TypeRegistry::with_builtins();
    reg.register_type(
        "Color",
        vec![
            CtorSig::unit("Red"),
            CtorSig::unit("Green"),
            CtorSig::unit("Blue"),
        ],
    );

    let matrix = PatternMatrix::new(
        vec![
            PatternRow::new(
                vec![Pattern::or(vec![
                    Pattern::unit("Red"),
                    Pattern::unit("Green"),
                ])],
                0,
            ),
            PatternRow::new(vec![Pattern::unit("Blue")], 1),
        ],
        vec![Some("Color".to_string())],
    );

    let tree = matrix.compile(&reg);
    assert!(tree.is_exhaustive());
    assert!(tree.unreachable_arms(2).is_empty());
    assert_eq!(tree.max_depth(), 1);
}

#[test]
fn nll_allows_sequential_non_lexical_borrows_and_final_move() {
    let mut cfg = NllCfg::new("nll_sequential_ok");
    cfg.push_op(
        0,
        NllOp::Declare {
            var: "buf".to_string(),
            is_copy: false,
        },
    );
    // Shared borrow used immediately -> released by NLL before MutBorrow.
    cfg.push_op(
        0,
        NllOp::SharedBorrow {
            target: "buf".to_string(),
            loan_id: "L_shr".to_string(),
        },
    );
    cfg.push_op(
        0,
        NllOp::UseLoan {
            loan_id: "L_shr".to_string(),
        },
    );
    // Exclusive mutable borrow used immediately -> released by NLL before Move.
    cfg.push_op(
        0,
        NllOp::MutBorrow {
            target: "buf".to_string(),
            loan_id: "L_mut".to_string(),
        },
    );
    cfg.push_op(
        0,
        NllOp::UseLoan {
            loan_id: "L_mut".to_string(),
        },
    );
    // Final move of owned value.
    cfg.push_op(
        0,
        NllOp::Move {
            var: "buf".to_string(),
        },
    );

    let report = NllAnalyzer::analyze(&cfg);
    assert!(
        report.clean,
        "expected NLL clean, got {:?}",
        report.diagnostics
    );
    assert_eq!(report.exit_states.get("buf"), Some(&OwnershipState::Moved));
}

#[test]
fn nll_detects_move_after_move_and_use_after_move() {
    let mut cfg = NllCfg::new("nll_move_errors");
    cfg.push_op(
        0,
        NllOp::Declare {
            var: "res".to_string(),
            is_copy: false,
        },
    );
    cfg.push_op(
        0,
        NllOp::Move {
            var: "res".to_string(),
        },
    );
    cfg.push_op(
        0,
        NllOp::Move {
            var: "res".to_string(),
        },
    );
    cfg.push_op(
        0,
        NllOp::UseValue {
            var: "res".to_string(),
        },
    );

    let report = NllAnalyzer::analyze(&cfg);
    assert!(!report.clean);
    let kinds: BTreeSet<NllViolationKind> = report.diagnostics.iter().map(|d| d.kind).collect();
    assert!(kinds.contains(&NllViolationKind::MoveAfterMove));
    assert!(kinds.contains(&NllViolationKind::UseAfterMove));
}

#[test]
fn nll_detects_mut_borrow_overlap_across_live_points() {
    let mut cfg = NllCfg::new("nll_overlap");
    cfg.push_op(
        0,
        NllOp::Declare {
            var: "x".to_string(),
            is_copy: false,
        },
    );
    cfg.push_op(
        0,
        NllOp::SharedBorrow {
            target: "x".to_string(),
            loan_id: "L1".to_string(),
        },
    );
    // L1 is still live because it is used AFTER L2 is created!
    cfg.push_op(
        0,
        NllOp::MutBorrow {
            target: "x".to_string(),
            loan_id: "L2".to_string(),
        },
    );
    cfg.push_op(
        0,
        NllOp::UseLoan {
            loan_id: "L1".to_string(),
        },
    );
    cfg.push_op(
        0,
        NllOp::UseLoan {
            loan_id: "L2".to_string(),
        },
    );

    let report = NllAnalyzer::analyze(&cfg);
    assert!(!report.clean);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.kind == NllViolationKind::MutBorrowOverlap),
        "expected MutBorrowOverlap diagnostic, got {:?}",
        report.diagnostics
    );
}

#[test]
fn nll_branch_join_and_reinitialization_soundness() {
    // Branch 1 moves `doc`, branch 2 does not -> after join, `doc` is conservatively Moved.
    // Re-assigning `doc` restores `Owned`, so a use after Assign is valid.
    let mut cfg = NllCfg::new("nll_branch_reinit");
    let b_then = cfg.new_block();
    let b_else = cfg.new_block();
    let b_join = cfg.new_block();

    cfg.push_op(
        0,
        NllOp::Declare {
            var: "doc".to_string(),
            is_copy: false,
        },
    );
    cfg.add_edge(0, b_then);
    cfg.add_edge(0, b_else);

    cfg.push_op(
        b_then,
        NllOp::Move {
            var: "doc".to_string(),
        },
    );
    cfg.add_edge(b_then, b_join);
    cfg.add_edge(b_else, b_join);

    // Use before re-init must trigger UseAfterMove.
    cfg.push_op(
        b_join,
        NllOp::UseValue {
            var: "doc".to_string(),
        },
    );
    // Re-init restores Owned.
    cfg.push_op(
        b_join,
        NllOp::Assign {
            var: "doc".to_string(),
        },
    );
    cfg.push_op(
        b_join,
        NllOp::UseValue {
            var: "doc".to_string(),
        },
    );

    let report = NllAnalyzer::analyze(&cfg);
    assert!(!report.clean);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].kind, NllViolationKind::UseAfterMove);
    assert_eq!(report.exit_states.get("doc"), Some(&OwnershipState::Owned));
}

#[test]
fn program_entry_point_clean_exhaustive_and_nll_clean() {
    let mut prog = empty_program();
    prog.enums.push(EnumDecl {
        name: "TxKind".to_string(),
        variants: vec!["Transfer".to_string(), "Fee".to_string()],
        variant_payloads: Vec::new(),
        span: Span::zero(),
    });
    prog.functions.push(FnDecl {
        name: "classify".to_string(),
        type_params: Vec::new(),
        params: vec![Param {
            name: "k".to_string(),
            ty: Type::Named("TxKind".to_string()),
            span: Span::zero(),
        }],
        ret_ty: Type::Int,
        effects: BTreeSet::new(),
        body: Block {
            stmts: Vec::new(),
            tail: Some(Box::new(Expr::Match {
                scrutinee: Box::new(Expr::Var("k".to_string())),
                arms: vec![
                    MatchArm {
                        enum_name: "TxKind".to_string(),
                        variant: "Transfer".to_string(),
                        body: Expr::IntLit(1),
                        span: Span::zero(),
                    },
                    MatchArm {
                        enum_name: "TxKind".to_string(),
                        variant: "Fee".to_string(),
                        body: Expr::IntLit(2),
                        span: Span::zero(),
                    },
                ],
            })),
            span: Span::zero(),
        },
        span: Span::zero(),
    });

    let report = analyze_p1_maranget_and_nll(&prog);
    assert!(report.maranget_exhaustive);
    assert_eq!(report.max_decision_depth, 1);
    assert_eq!(report.unreachable_arms, 0);
    assert!(report.nll_borrow_clean);
    assert!(report.diagnostics.is_empty());
}

#[test]
fn program_entry_point_detects_pattern_and_nll_violations() {
    let mut prog = empty_program();
    prog.enums.push(EnumDecl {
        name: "State".to_string(),
        variants: vec!["Open".to_string(), "Closed".to_string()],
        variant_payloads: Vec::new(),
        span: Span::zero(),
    });
    prog.records.push(RecordDecl {
        name: "Buffer".to_string(),
        fields: vec![RecordField {
            name: "items".to_string(),
            ty: Type::Generic {
                name: "Vec".to_string(),
                args: vec![Type::Int],
            },
            default: None,
            span: Span::zero(),
        }],
        methods: Vec::new(),
        invariants: Vec::new(),
        is_unit: false,
        span: Span::zero(),
    });
    prog.functions.push(FnDecl {
        name: "bad_fn".to_string(),
        type_params: Vec::new(),
        params: vec![
            Param {
                name: "st".to_string(),
                ty: Type::Named("State".to_string()),
                span: Span::zero(),
            },
            Param {
                name: "buf".to_string(),
                ty: Type::Named("Buffer".to_string()),
                span: Span::zero(),
            },
        ],
        ret_ty: Type::Int,
        effects: BTreeSet::new(),
        body: Block {
            stmts: vec![
                // Move buf once into b1, then move buf again into b2 -> MoveAfterMove.
                Stmt::Let {
                    name: "b1".to_string(),
                    ty: Some(Type::Named("Buffer".to_string())),
                    value: Expr::Var("buf".to_string()),
                    span: Span::zero(),
                },
                Stmt::Let {
                    name: "b2".to_string(),
                    ty: Some(Type::Named("Buffer".to_string())),
                    value: Expr::Var("buf".to_string()),
                    span: Span::zero(),
                },
            ],
            tail: Some(Box::new(Expr::Match {
                scrutinee: Box::new(Expr::Var("st".to_string())),
                arms: vec![
                    MatchArm {
                        enum_name: "State".to_string(),
                        variant: "Open".to_string(),
                        body: Expr::IntLit(1),
                        span: Span::zero(),
                    },
                    // Duplicate Open arm (unreachable) + missing Closed (non-exhaustive).
                    MatchArm {
                        enum_name: "State".to_string(),
                        variant: "Open".to_string(),
                        body: Expr::IntLit(2),
                        span: Span::zero(),
                    },
                ],
            })),
            span: Span::zero(),
        },
        span: Span::zero(),
    });

    let report = analyze_p1_maranget_and_nll(&prog);
    assert!(!report.maranget_exhaustive);
    assert_eq!(report.max_decision_depth, 1);
    assert_eq!(report.unreachable_arms, 1);
    assert!(!report.nll_borrow_clean);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.contains(ERR_PAT_NON_EXHAUSTIVE))
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.contains(WARN_PAT_REDUNDANT))
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.contains(ERR_NLL_MOVE_AFTER_MOVE))
    );
}
