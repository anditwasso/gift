// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::*;
use crate::{BinOp, Block, Expr, FnDecl, Param, RecordDecl, RecordField, Span, Stmt, Type};

fn empty_program(functions: Vec<FnDecl>) -> Program {
    Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions,
    }
}

fn make_fn(name: &str, params: Vec<Param>, ret_ty: Type, block: Block) -> FnDecl {
    FnDecl {
        name: name.to_string(),
        type_params: Vec::new(),
        params,
        ret_ty,
        effects: BTreeSet::new(),
        body: block,
        span: Span::zero(),
    }
}

fn param(name: &str, ty: Type) -> Param {
    Param {
        name: name.to_string(),
        ty,
        span: Span::zero(),
    }
}

fn call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call {
        name: name.to_string(),
        args,
    }
}

#[test]
fn fuses_filter_map_take_fold_chain_with_zero_intermediate_vecs() {
    // fold(take(map(filter(xs, closure(x, x > threshold)), closure(x, x * factor)), 16), 0, closure(acc, x, acc + x))
    let filter_call = call(
        "iter.filter",
        vec![
            Expr::Var("xs".to_string()),
            call(
                "closure",
                vec![
                    Expr::Var("x".to_string()),
                    Expr::BinOp {
                        op: BinOp::Gt,
                        lhs: Box::new(Expr::Var("x".to_string())),
                        rhs: Box::new(Expr::Var("threshold".to_string())),
                    },
                ],
            ),
        ],
    );
    let map_call = call(
        "iter.map",
        vec![
            filter_call,
            call(
                "closure",
                vec![
                    Expr::Var("x".to_string()),
                    Expr::BinOp {
                        op: BinOp::Mul,
                        lhs: Box::new(Expr::Var("x".to_string())),
                        rhs: Box::new(Expr::Var("factor".to_string())),
                    },
                ],
            ),
        ],
    );
    let take_call = call("iter.take", vec![map_call, Expr::IntLit(16)]);
    let fold_call = call(
        "iter.fold",
        vec![
            take_call,
            Expr::IntLit(0),
            call(
                "closure",
                vec![
                    Expr::Var("acc".to_string()),
                    Expr::Var("x".to_string()),
                    Expr::BinOp {
                        op: BinOp::Add,
                        lhs: Box::new(Expr::Var("acc".to_string())),
                        rhs: Box::new(Expr::Var("x".to_string())),
                    },
                ],
            ),
        ],
    );

    let func = make_fn(
        "sum_scaled_top16",
        vec![
            param(
                "xs",
                Type::Generic {
                    name: "Vec".to_string(),
                    args: vec![Type::Int],
                },
            ),
            param("threshold", Type::Int),
            param("factor", Type::Int),
        ],
        Type::Int,
        Block {
            stmts: Vec::new(),
            tail: Some(Box::new(fold_call)),
            span: Span::zero(),
        },
    );

    let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
    assert_eq!(report.fused_iter_pipelines, 1);
    assert_eq!(report.eliminated_intermediate_vecs, 3);
    assert!(report.zero_alloc_and_zero_dyn_dispatch);
    assert!(report.all_pipelines_zero_heap());

    let pipe = &report.pipelines[0];
    assert_eq!(pipe.stages.len(), 4);
    assert_eq!(pipe.stages[0].kind, IterStageKind::Filter);
    assert_eq!(pipe.stages[1].kind, IterStageKind::Map);
    assert_eq!(pipe.stages[2].kind, IterStageKind::Take);
    assert_eq!(pipe.stages[3].kind, IterStageKind::Fold);
    assert_eq!(pipe.terminal, IterTerminalKind::Fold);
    assert_eq!(pipe.bound, LoopBoundSpec::StaticCap(16));
    assert!(
        pipe.fused_loop_plan_rust
            .contains("if __taken >= (16) { break; }")
    );

    // Closures: filter captures `threshold` ByCopy, map captures `factor` ByCopy, fold captures nothing (ZeroSizedFnItem).
    assert_eq!(report.analyzed_closures, 3);
    assert_eq!(report.capture_mode_count(CaptureMode::ByCopy), 2);
    assert_eq!(report.trait_kind_count(ClosureTraitKind::Fn), 3);
    assert_eq!(
        report.closures[2].dispatch_kind,
        ClosureDispatchKind::ZeroSizedFnItem
    );
}

#[test]
fn fuses_explicit_pipe_operator_and_single_use_let_bindings() {
    // let s1 = xs |> filter(closure(x, x > 0));
    // let s2 = s1 |> map(closure(x, x + 1));
    // s2 |> take(8) |> sum
    let s1_expr = call(
        "|>",
        vec![
            Expr::Var("xs".to_string()),
            call(
                "filter",
                vec![call(
                    "closure",
                    vec![
                        Expr::Var("x".to_string()),
                        Expr::BinOp {
                            op: BinOp::Gt,
                            lhs: Box::new(Expr::Var("x".to_string())),
                            rhs: Box::new(Expr::IntLit(0)),
                        },
                    ],
                )],
            ),
        ],
    );
    let s2_expr = call(
        "|>",
        vec![
            Expr::Var("s1".to_string()),
            call(
                "map",
                vec![call(
                    "closure",
                    vec![
                        Expr::Var("x".to_string()),
                        Expr::BinOp {
                            op: BinOp::Add,
                            lhs: Box::new(Expr::Var("x".to_string())),
                            rhs: Box::new(Expr::IntLit(1)),
                        },
                    ],
                )],
            ),
        ],
    );
    let tail_expr = call(
        "|>",
        vec![
            call(
                "|>",
                vec![
                    Expr::Var("s2".to_string()),
                    call("take", vec![Expr::IntLit(8)]),
                ],
            ),
            Expr::Var("sum".to_string()),
        ],
    );

    let func = make_fn(
        "pipe_let_deforestation",
        vec![param(
            "xs",
            Type::Generic {
                name: "Vec".to_string(),
                args: vec![Type::Int],
            },
        )],
        Type::Int,
        Block {
            stmts: vec![
                Stmt::Let {
                    name: "s1".to_string(),
                    ty: None,
                    value: s1_expr,
                    span: Span::zero(),
                },
                Stmt::Let {
                    name: "s2".to_string(),
                    ty: None,
                    value: s2_expr,
                    span: Span::zero(),
                },
            ],
            tail: Some(Box::new(tail_expr)),
            span: Span::zero(),
        },
    );

    let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
    assert_eq!(report.fused_iter_pipelines, 1);
    assert_eq!(report.eliminated_intermediate_vecs, 3);
    assert_eq!(report.pipelines[0].source_expr, "xs");
    assert_eq!(report.pipelines[0].terminal, IterTerminalKind::Sum);
    assert_eq!(report.pipelines[0].bound, LoopBoundSpec::StaticCap(8));
}

#[test]
fn classifies_all_four_capture_modes_and_eliminates_clones_and_dyn_boxes() {
    // Local non-Copy String `label`, Copy Int `bias`, mutable counter `hits`, and consumed Vec `payload`.
    // 1. Fn closure wrapped in Box::new: reads `bias.clone()` (ByCopy) & `label.clone()` (BySharedRef) -> eliminates 2 clones & 1 Box<dyn Fn>.
    // 2. FnMut closure: mutates `hits = hits + 1` (ByMutRef).
    // 3. FnOnce closure: consumes `payload` via `consume(payload)` (ByMove).
    let fn_closure = call(
        "Box::new",
        vec![call(
            "closure",
            vec![
                Expr::Var("item".to_string()),
                Expr::BinOp {
                    op: BinOp::Add,
                    lhs: Box::new(call("len", vec![call("label.clone", vec![])])),
                    rhs: Box::new(call("clone", vec![Expr::Var("bias".to_string())])),
                },
            ],
        )],
    );

    let fn_mut_closure = call(
        "closure",
        vec![
            Expr::Var("item".to_string()),
            Expr::Block(Block {
                stmts: vec![Stmt::Assign {
                    name: "hits".to_string(),
                    value: Expr::BinOp {
                        op: BinOp::Add,
                        lhs: Box::new(Expr::Var("hits".to_string())),
                        rhs: Box::new(Expr::IntLit(1)),
                    },
                    span: Span::zero(),
                }],
                tail: Some(Box::new(Expr::Var("item".to_string()))),
                span: Span::zero(),
            }),
        ],
    );

    let fn_once_closure = call(
        "box_dyn_fn",
        vec![call(
            "closure",
            vec![call("consume", vec![Expr::Var("payload".to_string())])],
        )],
    );

    let func = make_fn(
        "capture_lattice_demo",
        vec![
            param("bias", Type::Int),
            param("label", Type::Named("String".to_string())),
            param(
                "payload",
                Type::Generic {
                    name: "Vec".to_string(),
                    args: vec![Type::Int],
                },
            ),
        ],
        Type::Int,
        Block {
            stmts: vec![
                Stmt::Var {
                    name: "hits".to_string(),
                    ty: Some(Type::Int),
                    value: Expr::IntLit(0),
                    span: Span::zero(),
                },
                Stmt::Expr {
                    expr: fn_closure,
                    span: Span::zero(),
                },
                Stmt::Expr {
                    expr: fn_mut_closure,
                    span: Span::zero(),
                },
                Stmt::Expr {
                    expr: fn_once_closure,
                    span: Span::zero(),
                },
            ],
            tail: Some(Box::new(Expr::Var("hits".to_string()))),
            span: Span::zero(),
        },
    );

    let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
    assert_eq!(report.analyzed_closures, 3);
    assert_eq!(report.capture_mode_count(CaptureMode::ByCopy), 1);
    assert_eq!(report.capture_mode_count(CaptureMode::BySharedRef), 1);
    assert_eq!(report.capture_mode_count(CaptureMode::ByMutRef), 1);
    assert_eq!(report.capture_mode_count(CaptureMode::ByMove), 1);

    assert_eq!(report.trait_kind_count(ClosureTraitKind::Fn), 1);
    assert_eq!(report.trait_kind_count(ClosureTraitKind::FnMut), 1);
    assert_eq!(report.trait_kind_count(ClosureTraitKind::FnOnce), 1);

    assert_eq!(report.eliminated_clones, 2);
    assert_eq!(report.eliminated_dyn_fn_boxes, 2);
    assert!(report.zero_alloc_and_zero_dyn_dispatch);

    assert_eq!(
        report.closures[0].captures.get("bias"),
        Some(&CaptureMode::ByCopy)
    );
    assert_eq!(
        report.closures[0].captures.get("label"),
        Some(&CaptureMode::BySharedRef)
    );
    assert_eq!(
        report.closures[1].captures.get("hits"),
        Some(&CaptureMode::ByMutRef)
    );
    assert_eq!(
        report.closures[2].captures.get("payload"),
        Some(&CaptureMode::ByMove)
    );
}

#[test]
fn escaping_closure_upgrades_non_copy_local_to_by_move_and_preserves_small_copy_record() {
    let mut program = empty_program(vec![make_fn(
        "returning_closure",
        Vec::new(),
        Type::Int,
        Block {
            stmts: vec![
                Stmt::Let {
                    name: "point".to_string(),
                    ty: Some(Type::Named("Point2D".to_string())),
                    value: Expr::RecordLit {
                        type_name: "Point2D".to_string(),
                        fields: vec![
                            ("x".to_string(), Expr::IntLit(3)),
                            ("y".to_string(), Expr::IntLit(4)),
                        ],
                    },
                    span: Span::zero(),
                },
                Stmt::Let {
                    name: "msg".to_string(),
                    ty: Some(Type::Named("String".to_string())),
                    value: Expr::StrLit("hello".to_string()),
                    span: Span::zero(),
                },
            ],
            tail: Some(Box::new(call(
                "closure",
                vec![Expr::BinOp {
                    op: BinOp::Add,
                    lhs: Box::new(Expr::FieldAccess {
                        target: Box::new(Expr::Var("point".to_string())),
                        field: "x".to_string(),
                    }),
                    rhs: Box::new(call("len", vec![Expr::Var("msg".to_string())])),
                }],
            ))),
            span: Span::zero(),
        },
    )]);

    program.records.push(RecordDecl {
        name: "Point2D".to_string(),
        fields: vec![
            RecordField {
                name: "x".to_string(),
                ty: Type::Int,
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "y".to_string(),
                ty: Type::Int,
                default: None,
                span: Span::zero(),
            },
        ],
        methods: Vec::new(),
        invariants: Vec::new(),
        is_unit: false,
        span: Span::zero(),
    });

    let report = analyze_p1_closures_and_iter_fusion(&program);
    assert_eq!(report.analyzed_closures, 1);
    let cl = &report.closures[0];
    assert!(cl.escapes_defining_scope);
    // `Point2D` is 16 bytes all-Copy -> ByCopy even when escaping!
    assert_eq!(cl.captures.get("point"), Some(&CaptureMode::ByCopy));
    // `msg: String` is non-Copy local in escaping closure -> must upgrade to ByMove!
    assert_eq!(cl.captures.get("msg"), Some(&CaptureMode::ByMove));
    assert_eq!(cl.trait_kind, ClosureTraitKind::FnOnce);
}

#[test]
fn eliminates_pre_closure_clone_binding_for_read_only_capture() {
    // let cfg_copy = clone(cfg);
    // closure(x, len(cfg_copy) + x)
    let func = make_fn(
        "pre_closure_clone",
        vec![param("cfg", Type::Named("String".to_string()))],
        Type::Int,
        Block {
            stmts: vec![Stmt::Let {
                name: "cfg_copy".to_string(),
                ty: None,
                value: call("clone", vec![Expr::Var("cfg".to_string())]),
                span: Span::zero(),
            }],
            tail: Some(Box::new(call(
                "closure",
                vec![
                    Expr::Var("x".to_string()),
                    Expr::BinOp {
                        op: BinOp::Add,
                        lhs: Box::new(call("len", vec![Expr::Var("cfg_copy".to_string())])),
                        rhs: Box::new(Expr::Var("x".to_string())),
                    },
                ],
            ))),
            span: Span::zero(),
        },
    );

    let report = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func]));
    assert_eq!(report.analyzed_closures, 1);
    assert_eq!(
        report.closures[0].captures.get("cfg_copy"),
        Some(&CaptureMode::ByMove)
    );

    // When non-escaping (statement position), `cfg_copy` is BySharedRef and eliminates the pre-closure clone.
    let func_non_escaping = make_fn(
        "pre_closure_clone_non_escaping",
        vec![param("cfg", Type::Named("String".to_string()))],
        Type::Int,
        Block {
            stmts: vec![
                Stmt::Let {
                    name: "cfg_copy".to_string(),
                    ty: None,
                    value: call("clone", vec![Expr::Var("cfg".to_string())]),
                    span: Span::zero(),
                },
                Stmt::Expr {
                    expr: call(
                        "closure",
                        vec![
                            Expr::Var("x".to_string()),
                            Expr::BinOp {
                                op: BinOp::Add,
                                lhs: Box::new(call("len", vec![Expr::Var("cfg_copy".to_string())])),
                                rhs: Box::new(Expr::Var("x".to_string())),
                            },
                        ],
                    ),
                    span: Span::zero(),
                },
            ],
            tail: Some(Box::new(Expr::IntLit(0))),
            span: Span::zero(),
        },
    );
    let report2 = analyze_p1_closures_and_iter_fusion(&empty_program(vec![func_non_escaping]));
    assert_eq!(
        report2.closures[0].captures.get("cfg_copy"),
        Some(&CaptureMode::BySharedRef)
    );
    assert_eq!(report2.eliminated_clones, 1);
}
