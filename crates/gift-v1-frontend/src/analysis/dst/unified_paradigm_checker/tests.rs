//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0

use std::collections::BTreeSet;

use crate::diagnostic_catalog_ssot::{
    ERR_E_PAR_IMMUTABLE_REBIND, ERR_E_PAR_INDUCTION_VAR_MUTATED, ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP,
    ERR_E_PAR_MUT_RECEIVER, ERR_E_PAR_PURE_CALL_DISCARD, ERR_E_PAR_SLOT_CAPTURE,
    ERR_E_PAR_SLOT_OUT_OF_SCOPE, ERR_E_PAR_SLOT_OUTSIDE_FOR, ERR_E_TYP_AMBIGUOUS_DOT_VARIANT,
    ERR_E_TYP_ARG_ARITY, ERR_E_TYP_ARG_MISMATCH, ERR_E_TYP_COND_NOT_BOOL,
    ERR_E_TYP_GUARD_MUST_BE_NEVER, ERR_E_TYP_GUARD_NOT_BOOL, ERR_E_TYP_LET_MISMATCH,
    ERR_E_TYP_MATCH_ARM_MISMATCH, ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT, ERR_E_TYP_NON_EXHAUSTIVE,
    ERR_E_TYP_OR_PAT_BINDING_MISMATCH, ERR_E_TYP_REDUNDANT_ARM, ERR_E_TYP_SLOT_ASSIGN_MISMATCH,
    ERR_E_TYP_SLOT_INIT_MISMATCH, ERR_E_TYP_SLOT_NON_NUMERIC, ERR_E_TYP_SLOT_OP_MISMATCH,
    ERR_E_TYP_UNKNOWN_METHOD, ERR_E_TYP_WHEN_BRANCH_MISMATCH, ERR_E_TYP_WHEN_MISSING_ELSE,
    ERR_E_VER_LOOP_NON_TERMINATING, ERR_E_VER_UNBOUNDED_FOR,
};
use crate::llm_compact_diag::SourceSpan;

use super::*;

fn sp(line: u32) -> SourceSpan {
    SourceSpan::point("src/test.gift", line, 1)
}

fn sample_env() -> TypeEnv {
    let mut env = TypeEnv::new();
    env.register_enum(
        "OptionBool",
        vec![
            CtorSig {
                name: "None".into(),
                field_types: vec![],
            },
            CtorSig {
                name: "Some".into(),
                field_types: vec![TypeSig::Bool],
            },
        ],
    );
    env.register_method(MethodSig {
        owner: TypeSig::Struct("Ledger".into()),
        name: "credit".into(),
        receiver: ReceiverKind::ByValue,
        params: vec![TypeSig::Int],
        ret: TypeSig::Struct("Ledger".into()),
        span: sp(1),
    });
    env
}

#[test]
fn rejects_mutable_receiver_and_warns_discarded_pure_call() {
    let mut env = sample_env();
    env.register_method(MethodSig {
        owner: TypeSig::Struct("Ledger".into()),
        name: "bad_mutate".into(),
        receiver: ReceiverKind::MutSelf,
        params: vec![TypeSig::Int],
        ret: TypeSig::Unit,
        span: sp(2),
    });

    let f = FnItem {
        name: "run".into(),
        receiver: ReceiverKind::None,
        owner: None,
        params: vec![("l".into(), TypeSig::Struct("Ledger".into()))],
        ret: TypeSig::Unit,
        body: Expr::Block {
            stmts: vec![Stmt::Expr(Expr::MethodCall {
                receiver: Box::new(Expr::Var {
                    name: "l".into(),
                    span: sp(10),
                }),
                method: "credit".into(),
                args: vec![Expr::LitInt(5)],
                span: sp(10),
            })],
            tail: Some(Box::new(Expr::LitUnit)),
            span: sp(9),
        },
        span: sp(8),
    };

    let diags = FinalParadigmChecker::check_functions(&env, &[f]);
    let codes: Vec<String> = diags.iter().map(|d| d.code.full_code()).collect();
    assert!(codes.contains(&ERR_E_PAR_MUT_RECEIVER.to_string()));
    assert!(codes.contains(&ERR_E_PAR_PURE_CALL_DISCARD.to_string()));
}

#[test]
fn mvs2a_allows_local_for_slots_and_rejects_illegal_updates_or_captures() {
    let env = sample_env();
    // Valid: local `for` slot `sum += i` and `last <- i`
    let valid_fn = FnItem {
        name: "sum_ten".into(),
        receiver: ReceiverKind::None,
        owner: None,
        params: vec![],
        ret: TypeSig::Unit,
        body: Expr::Block {
            stmts: vec![Stmt::For {
                induction_var: "i".into(),
                bound: ForBound::Range {
                    start: 0,
                    end: 10,
                    inclusive: false,
                    step: 1,
                },
                slots: vec![LoopSlotDecl {
                    name: "acc".into(),
                    ty: TypeSig::Int,
                    init: Expr::LitInt(0),
                    span: sp(20),
                }],
                body: vec![
                    Stmt::SlotUpdate {
                        target: "acc".into(),
                        op: SlotUpdateOp::AddAssign,
                        value: Expr::Var {
                            name: "i".into(),
                            span: sp(21),
                        },
                        span: sp(21),
                    },
                    Stmt::SlotUpdate {
                        target: "acc".into(),
                        op: SlotUpdateOp::Assign,
                        value: Expr::LitInt(42),
                        span: sp(22),
                    },
                ],
                span: sp(19),
            }],
            tail: Some(Box::new(Expr::LitUnit)),
            span: sp(18),
        },
        span: sp(17),
    };
    assert!(FinalParadigmChecker::check_functions(&env, &[valid_fn]).is_empty());

    // Invalid: mutating immutable `let`, mutating induction var, and capturing slot in closure
    let invalid_fn = FnItem {
        name: "bad_slots".into(),
        receiver: ReceiverKind::None,
        owner: None,
        params: vec![("x".into(), TypeSig::Int)],
        ret: TypeSig::Unit,
        body: Expr::Block {
            stmts: vec![
                Stmt::SlotUpdate {
                    target: "x".into(),
                    op: SlotUpdateOp::AddAssign,
                    value: Expr::LitInt(1),
                    span: sp(30),
                },
                Stmt::For {
                    induction_var: "i".into(),
                    bound: ForBound::Range {
                        start: 0,
                        end: 5,
                        inclusive: false,
                        step: 1,
                    },
                    slots: vec![LoopSlotDecl {
                        name: "acc".into(),
                        ty: TypeSig::Int,
                        init: Expr::LitInt(0),
                        span: sp(31),
                    }],
                    body: vec![
                        Stmt::SlotUpdate {
                            target: "i".into(),
                            op: SlotUpdateOp::Assign,
                            value: Expr::LitInt(2),
                            span: sp(32),
                        },
                        Stmt::Expr(Expr::Closure {
                            params: vec![],
                            body: Box::new(Expr::Var {
                                name: "acc".into(),
                                span: sp(33),
                            }),
                            span: sp(33),
                        }),
                    ],
                    span: sp(31),
                },
            ],
            tail: Some(Box::new(Expr::LitUnit)),
            span: sp(29),
        },
        span: sp(28),
    };

    let diags = FinalParadigmChecker::check_functions(&env, &[invalid_fn]);
    let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
    assert!(codes.contains(ERR_E_PAR_IMMUTABLE_REBIND));
    assert!(codes.contains(ERR_E_PAR_INDUCTION_VAR_MUTATED));
    assert!(codes.contains(ERR_E_PAR_SLOT_CAPTURE));
}

#[test]
fn maranget_detects_missing_nested_witness_and_redundant_arms() {
    let env = sample_env();
    // Missing `Some(false)` because `Some(true)` is covered and guarded `Some(_)` doesn't guarantee coverage.
    let arms = vec![
        MatchArm {
            pattern: Pattern::Ctor {
                name: "None".into(),
                args: vec![],
            },
            guard: None,
            body: Expr::LitInt(0),
            span: sp(40),
        },
        MatchArm {
            pattern: Pattern::Ctor {
                name: "Some".into(),
                args: vec![Pattern::BoolLit(true)],
            },
            guard: None,
            body: Expr::LitInt(1),
            span: sp(41),
        },
        MatchArm {
            pattern: Pattern::Ctor {
                name: "Some".into(),
                args: vec![Pattern::BoolLit(true)],
            },
            guard: None,
            body: Expr::LitInt(2),
            span: sp(42),
        },
        MatchArm {
            pattern: Pattern::Ctor {
                name: "Some".into(),
                args: vec![Pattern::Wildcard],
            },
            guard: Some(Expr::LitBool(true)),
            body: Expr::LitInt(3),
            span: sp(43),
        },
    ];

    let report = check_match_exhaustiveness(&env, &TypeSig::Enum("OptionBool".into()), &arms);
    assert_eq!(report.redundant_arms, vec![2]);
    assert_eq!(
        report.missing_witness.map(|p| p.to_string()),
        Some("Some(false)".to_string())
    );
}

#[test]
fn checks_bounded_for_check_else_never_and_unit_when_without_else() {
    let env = sample_env();
    let bad_fn = FnItem {
        name: "control_flow_errors".into(),
        receiver: ReceiverKind::None,
        owner: None,
        params: vec![("ok".into(), TypeSig::Bool)],
        ret: TypeSig::Unit,
        body: Expr::Block {
            stmts: vec![
                // 1. Unbounded for
                Stmt::For {
                    induction_var: "i".into(),
                    bound: ForBound::Unbounded,
                    slots: vec![],
                    body: vec![],
                    span: sp(50),
                },
                // 2. Step == 0 non-terminating for
                Stmt::For {
                    induction_var: "j".into(),
                    bound: ForBound::Range {
                        start: 0,
                        end: 10,
                        inclusive: false,
                        step: 0,
                    },
                    slots: vec![],
                    body: vec![],
                    span: sp(51),
                },
                // 3. check cond else { 123 } (non-Never!)
                Stmt::CheckElse {
                    cond: Expr::Var {
                        name: "ok".into(),
                        span: sp(52),
                    },
                    else_body: Expr::LitInt(123),
                    span: sp(52),
                },
                // 4. when without else returning Int (non-Unit!)
                Stmt::Expr(Expr::When {
                    cond: Box::new(Expr::Var {
                        name: "ok".into(),
                        span: sp(53),
                    }),
                    then_branch: Box::new(Expr::LitInt(99)),
                    else_branch: None,
                    span: sp(53),
                }),
            ],
            tail: Some(Box::new(Expr::LitUnit)),
            span: sp(49),
        },
        span: sp(48),
    };

    let diags = FinalParadigmChecker::check_functions(&env, &[bad_fn]);
    let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
    assert!(codes.contains(ERR_E_VER_UNBOUNDED_FOR));
    assert!(codes.contains(ERR_E_VER_LOOP_NON_TERMINATING));
    assert!(codes.contains(ERR_E_TYP_GUARD_MUST_BE_NEVER));
    assert!(codes.contains(ERR_E_TYP_WHEN_MISSING_ELSE));

    // Valid `check ... else { diverge }` + valid unit `when` without `else`
    let ok_fn = FnItem {
        name: "control_flow_ok".into(),
        receiver: ReceiverKind::None,
        owner: None,
        params: vec![("ok".into(), TypeSig::Bool)],
        ret: TypeSig::Unit,
        body: Expr::Block {
            stmts: vec![
                Stmt::CheckElse {
                    cond: Expr::Var {
                        name: "ok".into(),
                        span: sp(60),
                    },
                    else_body: Expr::Diverge {
                        kind: "return".into(),
                        span: sp(60),
                    },
                    span: sp(60),
                },
                Stmt::Expr(Expr::When {
                    cond: Box::new(Expr::Var {
                        name: "ok".into(),
                        span: sp(61),
                    }),
                    then_branch: Box::new(Expr::LitUnit),
                    else_branch: None,
                    span: sp(61),
                }),
            ],
            tail: Some(Box::new(Expr::LitUnit)),
            span: sp(59),
        },
        span: sp(58),
    };
    assert!(FinalParadigmChecker::check_functions(&env, &[ok_fn]).is_empty());
}

#[test]
fn hir_bridge_accepts_valid_program_and_catches_real_violations() {
    let valid_src = r#"
        type Status = Open | Closed;

        fn score(s: Status, n: Int) -> Int {
            var acc = 0;
            for i in 0..n {
                acc = acc + i;
            }
            match s {
                Status.Open => acc,
                Status.Closed => 0,
            }
        }
    "#;
    let valid_prog = crate::parse(valid_src).expect("valid program must parse");
    let valid_diags = check_hir_with_final_paradigm("valid.gift", &valid_prog);
    assert!(
        valid_diags.is_empty(),
        "expected zero diagnostics on valid HIR program, got: {valid_diags:?}"
    );

    let invalid_src = r#"
        type Status = Open | Closed | Pending;

        fn bad(s: Status, x: Int) -> Int {
            let flag: Bool = 42;
            let r = if x { 1 } else { true };
            let t = typeof(x);
            match s {
                Status.Open => 1,
                Status.Open => 2,
            }
        }
    "#;
    let invalid_prog = crate::parse(invalid_src).expect("invalid program must parse");
    let diags = FinalParadigmChecker::check_hir_program("bad.gift", &invalid_prog);
    let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
    assert!(codes.contains(ERR_E_TYP_LET_MISMATCH), "got: {codes:?}");
    assert!(codes.contains(ERR_E_TYP_COND_NOT_BOOL), "got: {codes:?}");
    assert!(
        codes.contains(ERR_E_TYP_WHEN_BRANCH_MISMATCH),
        "got: {codes:?}"
    );
    assert!(
        codes.contains(ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT),
        "got: {codes:?}"
    );
    assert!(codes.contains(ERR_E_TYP_REDUNDANT_ARM), "got: {codes:?}");
    assert!(codes.contains(ERR_E_TYP_NON_EXHAUSTIVE), "got: {codes:?}");
}

#[test]
fn emits_all_20_canonical_typ_and_par_codes_on_real_violations() {
    let mut env = sample_env();
    env.register_enum(
        "Alpha",
        vec![
            CtorSig {
                name: "Shared".into(),
                field_types: vec![],
            },
            CtorSig {
                name: "OnlyA".into(),
                field_types: vec![],
            },
        ],
    );
    env.register_enum(
        "Beta",
        vec![
            CtorSig {
                name: "Shared".into(),
                field_types: vec![],
            },
            CtorSig {
                name: "OnlyB".into(),
                field_types: vec![],
            },
        ],
    );

    let f = FnItem {
        name: "trigger_all".into(),
        receiver: ReceiverKind::None,
        owner: None,
        params: vec![
            ("l".into(), TypeSig::Struct("Ledger".into())),
            ("ob".into(), TypeSig::Enum("OptionBool".into())),
        ],
        ret: TypeSig::Unit,
        body: Expr::Block {
            stmts: vec![
                // E-TYP-LET-MISMATCH
                Stmt::Let {
                    name: "bad_let".into(),
                    ty: TypeSig::Bool,
                    value: Expr::LitInt(1),
                    span: sp(100),
                },
                // E-PAR-SLOT-OUTSIDE-FOR + E-TYP-SLOT-INIT-MISMATCH
                Stmt::DeclLoopSlot(LoopSlotDecl {
                    name: "outer_slot".into(),
                    ty: TypeSig::Bool,
                    init: Expr::LitInt(9),
                    span: sp(101),
                }),
                // E-PAR-SLOT-OUT-OF-SCOPE + E-TYP-SLOT-ASSIGN-MISMATCH
                Stmt::SlotUpdate {
                    target: "outer_slot".into(),
                    op: SlotUpdateOp::Assign,
                    value: Expr::LitInt(7),
                    span: sp(102),
                },
                // E-TYP-SLOT-NON-NUMERIC
                Stmt::SlotUpdate {
                    target: "outer_slot".into(),
                    op: SlotUpdateOp::AddAssign,
                    value: Expr::LitBool(true),
                    span: sp(103),
                },
                // E-TYP-SLOT-OP-MISMATCH inside bounded for
                Stmt::For {
                    induction_var: "i".into(),
                    bound: ForBound::Range {
                        start: 0,
                        end: 3,
                        inclusive: false,
                        step: 1,
                    },
                    slots: vec![LoopSlotDecl {
                        name: "num_slot".into(),
                        ty: TypeSig::Int,
                        init: Expr::LitInt(0),
                        span: sp(104),
                    }],
                    body: vec![Stmt::SlotUpdate {
                        target: "num_slot".into(),
                        op: SlotUpdateOp::AddAssign,
                        value: Expr::LitBool(true),
                        span: sp(105),
                    }],
                    span: sp(104),
                },
                // E-TYP-UNKNOWN-METHOD
                Stmt::Expr(Expr::MethodCall {
                    receiver: Box::new(Expr::Var {
                        name: "l".into(),
                        span: sp(106),
                    }),
                    method: "missing_method".into(),
                    args: vec![],
                    span: sp(106),
                }),
                // E-TYP-ARG-ARITY
                Stmt::Expr(Expr::MethodCall {
                    receiver: Box::new(Expr::Var {
                        name: "l".into(),
                        span: sp(107),
                    }),
                    method: "credit".into(),
                    args: vec![],
                    span: sp(107),
                }),
                // E-TYP-ARG-MISMATCH
                Stmt::Expr(Expr::MethodCall {
                    receiver: Box::new(Expr::Var {
                        name: "l".into(),
                        span: sp(108),
                    }),
                    method: "credit".into(),
                    args: vec![Expr::LitBool(false)],
                    span: sp(108),
                }),
                // E-TYP-COND-NOT-BOOL + E-TYP-WHEN-BRANCH-MISMATCH
                Stmt::Expr(Expr::When {
                    cond: Box::new(Expr::LitInt(5)),
                    then_branch: Box::new(Expr::LitInt(1)),
                    else_branch: Some(Box::new(Expr::LitBool(true))),
                    span: sp(109),
                }),
                // E-TYP-AMBIGUOUS-DOT-VARIANT
                Stmt::Expr(Expr::DotVariant {
                    variant: "Shared".into(),
                    expected_enum: None,
                    span: sp(110),
                }),
                // E-TYP-NO-RUNTIME-TYPE-INSPECT
                Stmt::Expr(Expr::RuntimeTypeInspect {
                    op: "typeof".into(),
                    arg: Box::new(Expr::LitInt(1)),
                    span: sp(111),
                }),
                // E-PAR-LOOP-CTRL-OUTSIDE-LOOP
                Stmt::Expr(Expr::Diverge {
                    kind: "break".into(),
                    span: sp(112),
                }),
                // E-TYP-NON-EXHAUSTIVE + E-TYP-REDUNDANT-ARM + E-TYP-GUARD-NOT-BOOL
                // + E-TYP-MATCH-ARM-MISMATCH + E-TYP-OR-PAT-BINDING-MISMATCH
                Stmt::Expr(Expr::Match {
                    scrutinee: Box::new(Expr::Var {
                        name: "ob".into(),
                        span: sp(113),
                    }),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::Or(vec![
                                Pattern::Ctor {
                                    name: "Some".into(),
                                    args: vec![Pattern::Var("b".into())],
                                },
                                Pattern::Ctor {
                                    name: "None".into(),
                                    args: vec![],
                                },
                            ]),
                            guard: Some(Expr::LitInt(1)),
                            body: Expr::LitInt(10),
                            span: sp(114),
                        },
                        MatchArm {
                            pattern: Pattern::Ctor {
                                name: "None".into(),
                                args: vec![],
                            },
                            guard: None,
                            body: Expr::LitBool(false),
                            span: sp(115),
                        },
                        MatchArm {
                            pattern: Pattern::Ctor {
                                name: "None".into(),
                                args: vec![],
                            },
                            guard: None,
                            body: Expr::LitInt(20),
                            span: sp(116),
                        },
                    ],
                    span: sp(113),
                }),
            ],
            tail: Some(Box::new(Expr::LitUnit)),
            span: sp(99),
        },
        span: sp(98),
    };

    let diags = FinalParadigmChecker::check_functions(&env, &[f]);
    let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
    for required in [
        ERR_E_TYP_AMBIGUOUS_DOT_VARIANT,
        ERR_E_TYP_ARG_ARITY,
        ERR_E_TYP_ARG_MISMATCH,
        ERR_E_TYP_COND_NOT_BOOL,
        ERR_E_TYP_GUARD_NOT_BOOL,
        ERR_E_TYP_LET_MISMATCH,
        ERR_E_TYP_MATCH_ARM_MISMATCH,
        ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
        ERR_E_TYP_NON_EXHAUSTIVE,
        ERR_E_TYP_OR_PAT_BINDING_MISMATCH,
        ERR_E_TYP_REDUNDANT_ARM,
        ERR_E_TYP_SLOT_ASSIGN_MISMATCH,
        ERR_E_TYP_SLOT_INIT_MISMATCH,
        ERR_E_TYP_SLOT_NON_NUMERIC,
        ERR_E_TYP_SLOT_OP_MISMATCH,
        ERR_E_TYP_UNKNOWN_METHOD,
        ERR_E_TYP_WHEN_BRANCH_MISMATCH,
        ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP,
        ERR_E_PAR_SLOT_OUT_OF_SCOPE,
        ERR_E_PAR_SLOT_OUTSIDE_FOR,
    ] {
        assert!(
            codes.contains(required),
            "missing required code {required}; emitted: {codes:?}"
        );
    }
}

#[test]
fn p1_normalization_unifies_outcome_units_generics_and_loop_bind_accumulators() {
    let sp = crate::Span::new(0, 0, 1, 1);

    // 1. Ok(x) / Err(x) unified with Outcome<T, E>
    let outcome_fn = crate::FnDecl {
        name: "parse_positive".to_string(),
        type_params: Vec::new(),
        params: vec![crate::Param {
            name: "x".to_string(),
            ty: crate::Type::Int,
            span: sp,
        }],
        ret_ty: crate::Type::Generic {
            name: "Outcome".to_string(),
            args: vec![crate::Type::Int, crate::Type::Named("Str".to_string())],
        },
        effects: BTreeSet::new(),
        body: crate::Block {
            stmts: Vec::new(),
            tail: Some(Box::new(crate::Expr::If {
                cond: Box::new(crate::Expr::BinOp {
                    op: crate::BinOp::Gt,
                    lhs: Box::new(crate::Expr::Var("x".to_string())),
                    rhs: Box::new(crate::Expr::IntLit(0)),
                }),
                then_expr: Box::new(crate::Expr::Call {
                    name: "Ok".to_string(),
                    args: vec![crate::Expr::Var("x".to_string())],
                }),
                else_expr: Box::new(crate::Expr::Call {
                    name: "Err".to_string(),
                    args: vec![crate::Expr::StrLit("non-positive".to_string())],
                }),
            })),
            span: sp,
        },
        span: sp,
    };

    // 2. Nominal unit USD / Bps compared via i128 erased view
    let usd_unit = crate::RecordDecl {
        name: "USD".to_string(),
        fields: Vec::new(),
        methods: Vec::new(),
        invariants: Vec::new(),
        is_unit: true,
        span: sp,
    };
    let bps_unit = crate::RecordDecl {
        name: "Bps".to_string(),
        fields: Vec::new(),
        methods: Vec::new(),
        invariants: Vec::new(),
        is_unit: true,
        span: sp,
    };
    let unit_fn = crate::FnDecl {
        name: "apply_fee".to_string(),
        type_params: Vec::new(),
        params: vec![
            crate::Param {
                name: "principal".to_string(),
                ty: crate::Type::Named("USD".to_string()),
                span: sp,
            },
            crate::Param {
                name: "rate".to_string(),
                ty: crate::Type::Named("Bps".to_string()),
                span: sp,
            },
        ],
        ret_ty: crate::Type::Named("USD".to_string()),
        effects: BTreeSet::new(),
        body: crate::Block {
            stmts: vec![crate::Stmt::Let {
                name: "fee".to_string(),
                ty: Some(crate::Type::Named("USD".to_string())),
                value: crate::Expr::BinOp {
                    op: crate::BinOp::CheckedAdd,
                    lhs: Box::new(crate::Expr::Var("principal".to_string())),
                    rhs: Box::new(crate::Expr::Var("rate".to_string())),
                },
                span: sp,
            }],
            tail: Some(Box::new(crate::Expr::Var("fee".to_string()))),
            span: sp,
        },
        span: sp,
    };

    // 3. Generic type params A / B / T unified cleanly
    let generic_fn = crate::FnDecl {
        name: "pick_first".to_string(),
        type_params: vec!["A".to_string(), "B".to_string()],
        params: vec![
            crate::Param {
                name: "flag".to_string(),
                ty: crate::Type::Bool,
                span: sp,
            },
            crate::Param {
                name: "a".to_string(),
                ty: crate::Type::Named("A".to_string()),
                span: sp,
            },
            crate::Param {
                name: "b".to_string(),
                ty: crate::Type::Named("B".to_string()),
                span: sp,
            },
        ],
        ret_ty: crate::Type::Named("A".to_string()),
        effects: BTreeSet::new(),
        body: crate::Block {
            stmts: Vec::new(),
            tail: Some(Box::new(crate::Expr::If {
                cond: Box::new(crate::Expr::Var("flag".to_string())),
                then_expr: Box::new(crate::Expr::Var("a".to_string())),
                else_expr: Box::new(crate::Expr::Var("b".to_string())),
            })),
            span: sp,
        },
        span: sp,
    };

    // 4. Outer `bind` accumulated (`+=` and `<-`) inside bounded `for` loop
    let accum_fn = crate::FnDecl {
        name: "sum_bounded".to_string(),
        type_params: Vec::new(),
        params: vec![crate::Param {
            name: "n".to_string(),
            ty: crate::Type::Int,
            span: sp,
        }],
        ret_ty: crate::Type::Int,
        effects: BTreeSet::new(),
        body: crate::Block {
            stmts: vec![
                crate::Stmt::Let {
                    name: "acc".to_string(),
                    ty: Some(crate::Type::Int),
                    value: crate::Expr::IntLit(0),
                    span: sp,
                },
                crate::Stmt::Let {
                    name: "last".to_string(),
                    ty: Some(crate::Type::Int),
                    value: crate::Expr::IntLit(0),
                    span: sp,
                },
                crate::Stmt::For {
                    var: "i".to_string(),
                    start: crate::Expr::IntLit(0),
                    end: crate::Expr::Var("n".to_string()),
                    body: crate::Block {
                        stmts: vec![
                            crate::Stmt::Assign {
                                name: "acc".to_string(),
                                value: crate::Expr::BinOp {
                                    op: crate::BinOp::CheckedAdd,
                                    lhs: Box::new(crate::Expr::Var("acc".to_string())),
                                    rhs: Box::new(crate::Expr::Var("i".to_string())),
                                },
                                span: sp,
                            },
                            crate::Stmt::Assign {
                                name: "last".to_string(),
                                value: crate::Expr::Var("i".to_string()),
                                span: sp,
                            },
                        ],
                        tail: None,
                        span: sp,
                    },
                    span: sp,
                },
            ],
            tail: Some(Box::new(crate::Expr::BinOp {
                op: crate::BinOp::CheckedAdd,
                lhs: Box::new(crate::Expr::Var("acc".to_string())),
                rhs: Box::new(crate::Expr::Var("last".to_string())),
            })),
            span: sp,
        },
        span: sp,
    };

    let prog = crate::Program {
        module: None,
        uses: Vec::new(),
        records: vec![usd_unit, bps_unit],
        enums: Vec::new(),
        specs: Vec::new(),
        spec_decls: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: vec![outcome_fn, unit_fn, generic_fn, accum_fn],
    };

    let diags = check_hir_with_final_paradigm("p1_norm.gift", &prog);
    assert!(
        diags.is_empty(),
        "expected zero false positives across all 4 P-1 normalizations, got: {diags:?}"
    );
}

#[test]
fn p1_normalization_still_rejects_param_mutation_and_non_loop_bind_rebind() {
    let sp = crate::Span::new(0, 0, 1, 1);

    let bad_param_fn = crate::FnDecl {
        name: "mutate_param".to_string(),
        type_params: Vec::new(),
        params: vec![crate::Param {
            name: "p".to_string(),
            ty: crate::Type::Int,
            span: sp,
        }],
        ret_ty: crate::Type::Int,
        effects: BTreeSet::new(),
        body: crate::Block {
            stmts: vec![crate::Stmt::Assign {
                name: "p".to_string(),
                value: crate::Expr::IntLit(9),
                span: sp,
            }],
            tail: Some(Box::new(crate::Expr::Var("p".to_string()))),
            span: sp,
        },
        span: sp,
    };

    let bad_outer_rebind_fn = crate::FnDecl {
        name: "rebind_outside_loop".to_string(),
        type_params: Vec::new(),
        params: Vec::new(),
        ret_ty: crate::Type::Int,
        effects: BTreeSet::new(),
        body: crate::Block {
            stmts: vec![
                crate::Stmt::Let {
                    name: "x".to_string(),
                    ty: Some(crate::Type::Int),
                    value: crate::Expr::IntLit(1),
                    span: sp,
                },
                crate::Stmt::Assign {
                    name: "x".to_string(),
                    value: crate::Expr::IntLit(2),
                    span: sp,
                },
            ],
            tail: Some(Box::new(crate::Expr::Var("x".to_string()))),
            span: sp,
        },
        span: sp,
    };

    let prog = crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        spec_decls: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: vec![bad_param_fn, bad_outer_rebind_fn],
    };

    let diags = check_hir_with_final_paradigm("p1_bad_rebind.gift", &prog);
    let rebind_count = diags
        .iter()
        .filter(|d| d.code.full_code() == ERR_E_PAR_IMMUTABLE_REBIND)
        .count();
    assert_eq!(
        rebind_count, 2,
        "expected E-PAR-IMMUTABLE-REBIND for both read-only param mutation and outer non-loop bind rebind, got: {diags:?}"
    );
}
