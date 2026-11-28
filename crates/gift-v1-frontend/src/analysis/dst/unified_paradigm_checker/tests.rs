//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0

use std::collections::BTreeSet;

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
    assert!(codes.contains(&"E-PAR-MUT-RECEIVER".to_string()));
    assert!(codes.contains(&"E-PAR-PURE-CALL-DISCARD".to_string()));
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
    assert!(codes.contains("E-PAR-IMMUTABLE-REBIND"));
    assert!(codes.contains("E-PAR-INDUCTION-VAR-MUTATED"));
    assert!(codes.contains("E-PAR-SLOT-CAPTURE"));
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
    assert!(codes.contains("E-VER-UNBOUNDED-FOR"));
    assert!(codes.contains("E-VER-LOOP-NON-TERMINATING"));
    assert!(codes.contains("E-TYP-GUARD-MUST-BE-NEVER"));
    assert!(codes.contains("E-TYP-WHEN-MISSING-ELSE"));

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
    assert!(codes.contains("E-TYP-LET-MISMATCH"), "got: {codes:?}");
    assert!(codes.contains("E-TYP-COND-NOT-BOOL"), "got: {codes:?}");
    assert!(
        codes.contains("E-TYP-WHEN-BRANCH-MISMATCH"),
        "got: {codes:?}"
    );
    assert!(
        codes.contains("E-TYP-NO-RUNTIME-TYPE-INSPECT"),
        "got: {codes:?}"
    );
    assert!(codes.contains("E-TYP-REDUNDANT-ARM"), "got: {codes:?}");
    assert!(codes.contains("E-TYP-NON-EXHAUSTIVE"), "got: {codes:?}");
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
        "E-TYP-AMBIGUOUS-DOT-VARIANT",
        "E-TYP-ARG-ARITY",
        "E-TYP-ARG-MISMATCH",
        "E-TYP-COND-NOT-BOOL",
        "E-TYP-GUARD-NOT-BOOL",
        "E-TYP-LET-MISMATCH",
        "E-TYP-MATCH-ARM-MISMATCH",
        "E-TYP-NO-RUNTIME-TYPE-INSPECT",
        "E-TYP-NON-EXHAUSTIVE",
        "E-TYP-OR-PAT-BINDING-MISMATCH",
        "E-TYP-REDUNDANT-ARM",
        "E-TYP-SLOT-ASSIGN-MISMATCH",
        "E-TYP-SLOT-INIT-MISMATCH",
        "E-TYP-SLOT-NON-NUMERIC",
        "E-TYP-SLOT-OP-MISMATCH",
        "E-TYP-UNKNOWN-METHOD",
        "E-TYP-WHEN-BRANCH-MISMATCH",
        "E-PAR-LOOP-CTRL-OUTSIDE-LOOP",
        "E-PAR-SLOT-OUT-OF-SCOPE",
        "E-PAR-SLOT-OUTSIDE-FOR",
    ] {
        assert!(
            codes.contains(required),
            "missing required code {required}; emitted: {codes:?}"
        );
    }
}
