//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

use super::*;

mod eb2_zone_routing_tests {
    use super::{Eb2ExecutionZone, classify_eb2_zone};

    #[test]
    fn eb2_routes_pure_core_to_zone_a() {
        let zone = classify_eb2_zone(false, false);
        assert_eq!(zone, Eb2ExecutionZone::ZoneACoreM0);
        assert!(!zone.is_zone_c_isolated());
        assert!(zone.can_depend_on(Eb2ExecutionZone::ZoneACoreM0));
        assert!(!zone.can_depend_on(Eb2ExecutionZone::ZoneBDistM2));
        assert!(!zone.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
    }

    #[test]
    fn eb2_routes_dynamic_heap_and_orchestration_to_zone_b() {
        let zone = classify_eb2_zone(true, false);
        assert_eq!(zone, Eb2ExecutionZone::ZoneBDistM2);
        assert!(!zone.is_zone_c_isolated());
        assert!(zone.can_depend_on(Eb2ExecutionZone::ZoneACoreM0));
        assert!(zone.can_depend_on(Eb2ExecutionZone::ZoneBDistM2));
        assert!(!zone.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
    }

    #[test]
    fn eb2_routes_host_ffi_to_isolated_zone_c() {
        let ffi_no_heap = classify_eb2_zone(false, true);
        let ffi_with_heap = classify_eb2_zone(true, true);
        assert_eq!(ffi_no_heap, Eb2ExecutionZone::ZoneCAppHost);
        assert_eq!(ffi_with_heap, Eb2ExecutionZone::ZoneCAppHost);
        assert!(ffi_no_heap.is_zone_c_isolated());
        assert!(ffi_with_heap.is_zone_c_isolated());

        // Zone C may depend inward on Zone B / Zone A; Zone A / Zone B must never depend on Zone C
        assert!(Eb2ExecutionZone::ZoneCAppHost.can_depend_on(Eb2ExecutionZone::ZoneACoreM0));
        assert!(Eb2ExecutionZone::ZoneCAppHost.can_depend_on(Eb2ExecutionZone::ZoneBDistM2));
        assert!(Eb2ExecutionZone::ZoneCAppHost.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
        assert!(!Eb2ExecutionZone::ZoneACoreM0.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
        assert!(!Eb2ExecutionZone::ZoneBDistM2.can_depend_on(Eb2ExecutionZone::ZoneCAppHost));
    }
}

mod p1_direct_lower_tests {
    use super::{
        HirItem, HirType, emit_rust0, lower_p1_source_direct, lower_program, parse_core_type_str,
        parse_hir_type_str,
    };

    #[test]
    fn p1_direct_lowers_record_enum_and_effectful_fn() {
        let src = "\
type Account { balance: Int, active: Bool }
type Status = Pending | Settled | Failed
fn transfer(from: Int, to: Int) -> Int ! Ledger, Audit {
    bind total = from + to
    total
}
";
        let program = lower_p1_source_direct(src).expect("P-1 source should lower cleanly");
        assert_eq!(program.records.len(), 1);
        assert_eq!(program.records[0].name, "Account");
        assert_eq!(program.records[0].fields.len(), 2);
        assert_eq!(program.records[0].fields[0].name, "balance");
        assert_eq!(program.records[0].fields[0].ty, crate::Type::Int);
        assert_eq!(program.records[0].fields[1].name, "active");
        assert_eq!(program.records[0].fields[1].ty, crate::Type::Bool);

        assert_eq!(program.enums.len(), 1);
        assert_eq!(program.enums[0].name, "Status");
        assert_eq!(
            program.enums[0].variants,
            vec![
                "Pending".to_string(),
                "Settled".to_string(),
                "Failed".to_string(),
            ]
        );

        assert_eq!(program.functions.len(), 1);
        let f = &program.functions[0];
        assert_eq!(f.name, "transfer");
        assert_eq!(f.params.len(), 2);
        assert_eq!(f.params[0].name, "from");
        assert_eq!(f.params[0].ty, crate::Type::Int);
        assert_eq!(f.params[1].name, "to");
        assert_eq!(f.params[1].ty, crate::Type::Int);
        assert_eq!(f.ret_ty, crate::Type::Int);
        assert!(f.effects.contains("Ledger"));
        assert!(f.effects.contains("Audit"));
        assert_eq!(f.body.stmts.len(), 1);
        assert!(f.body.tail.is_some());
    }

    #[test]
    fn p1_hir_and_rust0_emit_handle_type_and_fn_items() {
        let src = "\
type Order { amount: Int }
type Phase = Open | Closed
fn compute(x: Int) -> Int { x + 1 }
";
        let lex_out = crate::unified_lexer::lex(src);
        assert!(lex_out.diagnostics.is_empty());
        let cst = crate::unified_cst::parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty());
        let hir = lower_program(&cst);
        assert!(
            hir.diagnostics.is_empty(),
            "unexpected HIR diagnostics: {:?}",
            hir.diagnostics
        );
        assert!(
            hir.items
                .iter()
                .any(|it| matches!(it, HirItem::Type(t) if t.name == "Order"))
        );
        assert!(
            hir.items
                .iter()
                .any(|it| matches!(it, HirItem::Type(t) if t.name == "Phase"))
        );
        assert!(
            hir.items
                .iter()
                .any(|it| matches!(it, HirItem::Fn(f) if f.name == "compute"))
        );

        let rust0 = emit_rust0(&hir);
        assert!(rust0.contains("pub struct Order"));
        assert!(rust0.contains("pub enum Phase"));
        assert!(rust0.contains("pub fn compute(x: i64) -> i64"));
    }

    #[test]
    fn p1_direct_lowers_unit_port_decide_and_invariant() {
        let src = "\
unit Ledger { total: Int }
port audit_log(msg: Str) -> Unit
decide add_one(x: Int) -> Int { x + 1 }
always non_negative { 1 >= 0 }
";
        let program = lower_p1_source_direct(src).expect("unified items should lower cleanly");
        assert_eq!(program.records.len(), 1);
        assert_eq!(program.records[0].name, "Ledger");
        assert_eq!(program.effects.len(), 1);
        assert_eq!(program.effects[0].name, "audit_log");
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].name, "add_one");
        assert_eq!(program.designs.len(), 1);
        assert_eq!(program.designs[0].name, "non_negative");
    }

    #[test]
    fn type_string_parsers_handle_primitives_and_generics() {
        assert_eq!(parse_core_type_str("Int"), crate::Type::Int);
        assert_eq!(parse_core_type_str("Bool"), crate::Type::Bool);
        assert_eq!(
            parse_core_type_str("List<Int>"),
            crate::Type::Generic {
                name: "List".to_string(),
                args: vec![crate::Type::Int],
            }
        );
        assert_eq!(
            parse_core_type_str("[Str: Int]"),
            crate::Type::Generic {
                name: "BTreeMap".to_string(),
                args: vec![crate::Type::Named("Str".to_string()), crate::Type::Int],
            }
        );

        assert_eq!(parse_hir_type_str("Int"), HirType::Int);
        assert_eq!(
            parse_hir_type_str("List<Str>"),
            HirType::List(Box::new(HirType::Str))
        );
        assert_eq!(
            parse_hir_type_str("Map<Str, Int>"),
            HirType::Map(Box::new(HirType::Str), Box::new(HirType::Int))
        );
        assert_eq!(
            parse_hir_type_str("[Int]"),
            HirType::List(Box::new(HirType::Int))
        );
    }

    #[test]
    fn zone_c_ports_emit_deterministic_host_contract_without_stubs() {
        let src = "\
unit RuleVerdict(passed: Bool, penalty: Int, reason: Str)
port audit_log(msg: Str) -> Unit
port fetch_risk_score(account_id: Str) -> Int within 250ms
port halt_pipeline(reason: Str) -> Never
port read_verdict(id: Str) -> RuleVerdict
";
        let lex_out = crate::unified_lexer::lex(src);
        assert!(lex_out.diagnostics.is_empty());
        let cst = crate::unified_cst::parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty());
        let mut hir = lower_program(&cst);
        assert!(
            hir.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            hir.diagnostics
        );
        // Also cover an explicit `Result<Int, Str>` Zone C port, verifying direct `Err(...)` return
        hir.items.push(HirItem::Port(super::HirPort {
            name: "query_balance".to_string(),
            visibility: crate::unified_lexer::Visibility::Public,
            params: vec![("acct".to_string(), HirType::Str)],
            ret_ty: HirType::Named("Result".to_string(), vec![HirType::Int, HirType::Str]),
            within: None,
        }));

        let rust0 = emit_rust0(&hir);
        assert!(
            !rust0.contains(concat!("unimplemented", "!(")),
            "Zone C port must not emit unimplemented! macro:\n{rust0}"
        );
        assert!(
            !rust0.contains(concat!("todo", "!(")),
            "Zone C port must not emit todo! macro:\n{rust0}"
        );
        assert!(rust0.contains("/// within: 250u64 /* 250ms */"));
        assert!(rust0.contains("Err(\"zone_c_host_port_unbound\")"));
        assert!(rust0.contains("Err(String::from(\"zone_c_host_port_unbound\"))"));
        assert!(rust0.contains("0i64"));
        assert!(rust0.contains(
            "RuleVerdict { passed: false, penalty: 0i64, reason: String::from(\"zone_c_host_port_unbound\") }"
        ));
        assert!(
            rust0.contains("[zone_c_host_port_unbound] Zone C port `halt_pipeline` is unbound")
        );
    }

    #[test]
    fn p1_fn_body_emits_real_lowered_statements_and_typed_defaults() {
        let src = "\
type Order { amount: Int }
type Phase = Open | Closed
fn transfer(from: Int, to: Int) -> Int ! Ledger, Audit {
    bind total = from + to
    total
}
fn compute(x: Int) -> Int { x + 1 }
";
        let lex_out = crate::unified_lexer::lex(src);
        assert!(lex_out.diagnostics.is_empty());
        let cst = crate::unified_cst::parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty());
        let mut hir = lower_program(&cst);
        assert!(
            hir.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            hir.diagnostics
        );
        // Cover empty function body fallback: must emit deterministic type-matched defaults, never `unimplemented!()`
        hir.items.push(HirItem::Fn(super::HirFnDecl {
            name: "empty_order".to_string(),
            visibility: crate::unified_lexer::Visibility::Public,
            params: vec![("seed".to_string(), HirType::Int)],
            ret_ty: HirType::Named("Order".to_string(), Vec::new()),
            effects: Vec::new(),
            body_src: String::new(),
        }));
        hir.items.push(HirItem::Fn(super::HirFnDecl {
            name: "empty_phase".to_string(),
            visibility: crate::unified_lexer::Visibility::Public,
            params: Vec::new(),
            ret_ty: HirType::Named("Phase".to_string(), Vec::new()),
            effects: Vec::new(),
            body_src: String::new(),
        }));

        let rust0 = emit_rust0(&hir);
        assert!(
            !rust0.contains(concat!("unimplemented", "!(")),
            "P-1 fn must not emit unimplemented! macro:\n{rust0}"
        );
        assert!(
            !rust0.contains(concat!("todo", "!(")),
            "P-1 fn must not emit todo! macro:\n{rust0}"
        );
        assert!(rust0.contains("pub fn transfer(from: i64, to: i64) -> i64"));
        assert!(rust0.contains("let mut total: i64 = (from + to);"));
        assert!(rust0.contains("pub fn compute(x: i64) -> i64"));
        assert!(rust0.contains("(x + 1)"));
        assert!(rust0.contains("Order { amount: 0i64 }"));
        assert!(rust0.contains("Phase::Open"));
    }
    #[test]
    fn adr074_check_else_variant_desugars_to_when_not_return_outcome_fail() {
        let src = "\
fn withdraw(balance: Int, amount: Int) -> Int {
    check amount > 0 else .InvalidAmount(amount)
    check balance >= amount else .InsufficientFunds
    balance - amount
}
";
        let program =
            lower_p1_source_direct(src).expect("ADR-074 check else .Variant should lower cleanly");
        assert_eq!(program.functions.len(), 1);
        let body = &program.functions[0].body;
        assert_eq!(body.stmts.len(), 2);

        // First: `check amount > 0 else .InvalidAmount(amount)`
        match &body.stmts[0] {
            crate::Stmt::Expr {
                expr:
                    crate::Expr::If {
                        cond,
                        then_expr,
                        else_expr,
                    },
                ..
            } => {
                assert!(
                    matches!(cond.as_ref(), crate::Expr::UnaryNot(_)),
                    "check cond must desugar to !cond, got: {cond:?}"
                );
                let crate::Expr::Block(then_blk) = then_expr.as_ref() else {
                    panic!("then branch must be a Block");
                };
                assert_eq!(then_blk.stmts.len(), 1);
                match &then_blk.stmts[0] {
                    crate::Stmt::Return {
                        value: crate::Expr::Call { name, args },
                        ..
                    } => {
                        assert_eq!(name, "Outcome::Fail");
                        assert_eq!(args.len(), 1);
                        assert_eq!(
                            args[0],
                            crate::Expr::Call {
                                name: ".InvalidAmount".to_string(),
                                args: vec![crate::Expr::Var("amount".to_string())],
                            }
                        );
                    }
                    other => {
                        panic!(
                            "expected Return Outcome::Fail(.InvalidAmount(amount)), got: {other:?}"
                        )
                    }
                }
                assert!(matches!(
                    else_expr.as_ref(),
                    crate::Expr::Block(b) if b.stmts.is_empty() && b.tail.is_none()
                ));
            }
            other => panic!("expected desugaring to If, got: {other:?}"),
        }

        // Second: `check balance >= amount else .InsufficientFunds` (unit variant without arguments)
        match &body.stmts[1] {
            crate::Stmt::Expr {
                expr: crate::Expr::If {
                    cond, then_expr, ..
                },
                ..
            } => {
                assert!(matches!(cond.as_ref(), crate::Expr::UnaryNot(_)));
                let crate::Expr::Block(then_blk) = then_expr.as_ref() else {
                    panic!("then branch must be a Block");
                };
                match &then_blk.stmts[0] {
                    crate::Stmt::Return {
                        value: crate::Expr::Call { name, args },
                        ..
                    } => {
                        assert_eq!(name, "Outcome::Fail");
                        assert_eq!(
                            args,
                            &vec![crate::Expr::EnumVariant {
                                enum_name: "_".to_string(),
                                variant: "InsufficientFunds".to_string(),
                            }]
                        );
                    }
                    other => {
                        panic!("expected Return Outcome::Fail(.InsufficientFunds), got: {other:?}")
                    }
                }
            }
            other => panic!("expected desugaring to If, got: {other:?}"),
        }
    }

    #[test]
    fn adr074_pattern_trailing_rest_passes_through_in_match_and_bind() {
        let src = "\
type Order { id: Int, amount: Int, tag: Str }
fn inspect_order(o: Order) -> Int {
    bind Order(amount, ..) = o
    match o {
        Order(id: oid, ..) => oid + amount
        Order(..) => 0
        _ => 0
    }
}
";
        let program = lower_p1_source_direct(src)
            .expect("ADR-074 trailing `..` pattern should lower cleanly");
        assert_eq!(program.functions.len(), 1);
        let body = &program.functions[0].body;
        // `bind Order(amount, ..) = o` destructures into a temp binding + field extraction, skipping `..`
        assert_eq!(body.stmts.len(), 2);
        assert!(matches!(
            &body.stmts[1],
            crate::Stmt::Let {
                name,
                value: crate::Expr::FieldAccess { field, .. },
                ..
            } if name == "amount" && field == "amount"
        ));
        match body.tail.as_deref() {
            Some(crate::Expr::Match { arms, .. }) => {
                assert_eq!(arms.len(), 3);
                assert_eq!(arms[0].variant, "Order");
                assert_eq!(arms[1].variant, "Order");
                assert_eq!(arms[2].variant, "_");
            }
            other => panic!("expected trailing Match expression, got: {other:?}"),
        }
    }

    #[test]
    fn adr074_multidim_index_lowers_to_nested_deterministic_index() {
        let src = "\
fn read_cell(m: [[Int]], i: Int, j: Int) -> Int {
    m[i, j]
}
fn read_cube(c: [[[Int]]], x: Int, y: Int, z: Int) -> Int {
    c[x, y + 1, z]
}
";
        let program =
            lower_p1_source_direct(src).expect("ADR-074 multi-dim index should lower cleanly");
        assert_eq!(program.functions.len(), 2);

        // m[i, j] -> __index(__index(m, i), j)
        let expected_2d = crate::Expr::Call {
            name: "__index".to_string(),
            args: vec![
                crate::Expr::Call {
                    name: "__index".to_string(),
                    args: vec![
                        crate::Expr::Var("m".to_string()),
                        crate::Expr::Var("i".to_string()),
                    ],
                },
                crate::Expr::Var("j".to_string()),
            ],
        };
        assert_eq!(
            program.functions[0].body.tail.as_deref(),
            Some(&expected_2d)
        );

        // c[x, y + 1, z] -> __index(__index(__index(c, x), y + 1), z)
        let expected_3d = crate::Expr::Call {
            name: "__index".to_string(),
            args: vec![
                crate::Expr::Call {
                    name: "__index".to_string(),
                    args: vec![
                        crate::Expr::Call {
                            name: "__index".to_string(),
                            args: vec![
                                crate::Expr::Var("c".to_string()),
                                crate::Expr::Var("x".to_string()),
                            ],
                        },
                        crate::Expr::BinOp {
                            op: crate::BinOp::Add,
                            lhs: Box::new(crate::Expr::Var("y".to_string())),
                            rhs: Box::new(crate::Expr::IntLit(1)),
                        },
                    ],
                },
                crate::Expr::Var("z".to_string()),
            ],
        };
        assert_eq!(
            program.functions[1].body.tail.as_deref(),
            Some(&expected_3d)
        );
    }

    #[test]
    fn adr074_invariant_by_proof_evidence_preserved_in_program_metadata() {
        let src = "\
always non_negative { 1 >= 0 } by LedgerProof.NonNegative
keep conservation { 2 + 3 == 5 } by Proof.Conservation
never negative_bal by Safety.NoUnderflow { 0 < 0 }
always plain_inv { true }
";
        let program =
            lower_p1_source_direct(src).expect("ADR-074 invariant `by Path` should lower cleanly");
        assert_eq!(program.designs.len(), 4);
        assert_eq!(program.designs[0].name, "non_negative");
        assert_eq!(program.designs[0].specs.len(), 2);
        assert_eq!(program.designs[1].name, "conservation");
        assert_eq!(program.designs[1].specs.len(), 2);
        assert_eq!(program.designs[2].name, "negative_bal");
        assert_eq!(program.designs[2].specs.len(), 2);
        assert_eq!(program.designs[3].name, "plain_inv");
        assert_eq!(program.designs[3].specs.len(), 1);

        let evidence = super::extract_invariant_evidence(&program);
        assert_eq!(
            evidence.get("non_negative").map(String::as_str),
            Some("LedgerProof.NonNegative")
        );
        assert_eq!(
            evidence.get("conservation").map(String::as_str),
            Some("Proof.Conservation")
        );
        assert_eq!(
            evidence.get("negative_bal").map(String::as_str),
            Some("Safety.NoUnderflow")
        );
        assert!(!evidence.contains_key("plain_inv"));
    }
}

mod gap01_decimal_units_lowering_tests {
    use super::{HirType, emit_rust0, lower_program};
    use crate::unified_cst::parse;
    use crate::unified_lexer::lex;

    #[test]
    fn lowers_same_unit_scale_aligned_arithmetic_and_emits_checked_i128() {
        let src = "\
decide total() -> Decimal<USD, 2> {
  bind base = 100USD
  bind tax = 10.50USD
  base + tax
}
";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let hir = lower_program(&cst);
        assert!(
            hir.diagnostics.is_empty(),
            "same-unit scale-aligned add must lower cleanly, got {:?}",
            hir.diagnostics
        );
        let rust0 = emit_rust0(&hir);
        assert!(
            rust0.contains("i128"),
            "expected erased i128 in Rust-0 output:\n{rust0}"
        );
        assert!(
            rust0.contains("checked_mul(100i128)") && rust0.contains("checked_add"),
            "expected scale-aligned checked i128 arithmetic in Rust-0 output:\n{rust0}"
        );
    }

    #[test]
    fn rejects_mismatched_units_in_add_sub_and_cmp_with_e_num_unit_mismatch() {
        for (label, expr) in [
            ("add", "100USD + 100EUR"),
            ("sub", "100USD - 50bps"),
            ("lt", "100USD < 100EUR"),
            ("eq", "10.50USD == 10.50d"),
            ("mixed_int", "100USD + 5"),
        ] {
            let src = format!("decide check_{label}() -> Bool {{\n  bind r = {expr}\n  true\n}}");
            let lex_out = lex(&src);
            assert!(
                lex_out.diagnostics.is_empty(),
                "{label}: {:?}",
                lex_out.diagnostics
            );
            let cst = parse(&lex_out.tokens);
            assert!(cst.diagnostics.is_empty(), "{label}: {:?}", cst.diagnostics);
            let hir = lower_program(&cst);
            assert!(
                hir.diagnostics
                    .iter()
                    .any(|d| d.code == crate::diagnostic_catalog_ssot::ERR_E_NUM_UNIT_MISMATCH),
                "case `{label}` ({expr}) must emit E-NUM-UNIT-MISMATCH, got {:?}",
                hir.diagnostics
            );
        }
        assert_eq!(
            HirType::Decimal {
                unit: "USD".to_string(),
                scale: 2
            }
            .to_rust0(),
            "i128"
        );
    }
}

mod wave29_program_lower_regression_tests {
    use super::lower_cst_to_program;
    use crate::diagnostic_catalog_ssot::ERR_E_PAR_IMMUTABLE_REBIND;
    use crate::unified_cst::parse;
    use crate::unified_lexer::lex;
    use crate::unified_paradigm_checker::FinalParadigmChecker;

    #[test]
    fn non_loop_bind_rebind_stays_immutable_let_while_loop_accum_promotes_to_var() {
        let non_loop_src = "\
decide bad_rebind() -> Int {
  bind count = 1
  count <- 2
  count
}
";
        let lex_bad = lex(non_loop_src);
        assert!(lex_bad.diagnostics.is_empty(), "{:?}", lex_bad.diagnostics);
        let cst_bad = parse(&lex_bad.tokens);
        assert!(cst_bad.diagnostics.is_empty(), "{:?}", cst_bad.diagnostics);
        let prog_bad = lower_cst_to_program(&cst_bad)
            .expect("non-loop rebind should lower to Program for Stage 3 checking");
        let mut bad_fn = None;
        for f in &prog_bad.functions {
            if f.name == "bad_rebind" {
                bad_fn = Some(f);
                break;
            }
        }
        let bad_fn = bad_fn.expect("bad_rebind function must be lowered");
        assert!(
            bad_fn
                .body
                .stmts
                .iter()
                .any(|s| matches!(s, crate::Stmt::Let { name, .. } if name == "count")),
            "non-loop rebind target `count` must stay immutable Stmt::Let: {:?}",
            bad_fn.body.stmts
        );
        assert!(
            !bad_fn
                .body
                .stmts
                .iter()
                .any(|s| matches!(s, crate::Stmt::Var { name, .. } if name == "count")),
            "non-loop rebind target `count` must not promote to Stmt::Var: {:?}",
            bad_fn.body.stmts
        );

        let diags = FinalParadigmChecker::check_hir_program("bad_rebind.gift", &prog_bad);
        assert!(
            diags
                .iter()
                .any(|d| d.code.full_code() == ERR_E_PAR_IMMUTABLE_REBIND),
            "Stage 3 paradigm checker must reject non-loop rebind with {}, got {:?}",
            ERR_E_PAR_IMMUTABLE_REBIND,
            diags
        );

        let loop_src = "\
decide loop_sum() -> Int {
  bind acc = 0
  for i in 0..4 {
    acc <- acc + i
  }
  acc
}
";
        let lex_loop = lex(loop_src);
        assert!(
            lex_loop.diagnostics.is_empty(),
            "{:?}",
            lex_loop.diagnostics
        );
        let cst_loop = parse(&lex_loop.tokens);
        assert!(
            cst_loop.diagnostics.is_empty(),
            "{:?}",
            cst_loop.diagnostics
        );
        let prog_loop =
            lower_cst_to_program(&cst_loop).expect("loop accumulator program should lower");
        let mut loop_fn = None;
        for f in &prog_loop.functions {
            if f.name == "loop_sum" {
                loop_fn = Some(f);
                break;
            }
        }
        let loop_fn = loop_fn.expect("loop_sum function must be lowered");
        assert!(
            loop_fn
                .body
                .stmts
                .iter()
                .any(|s| matches!(s, crate::Stmt::Var { name, .. } if name == "acc")),
            "loop accumulator `acc` must promote to Stmt::Var: {:?}",
            loop_fn.body.stmts
        );
    }

    #[test]
    fn multiple_top_level_bind_imports_do_not_emit_duplicate_const_fn() {
        let src = "\
bind std.path.PathError
bind std.json.JsonError
bind MAX = 42

decide answer() -> Int {
  MAX
}
";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let program = lower_cst_to_program(&cst)
            .expect("multiple top-level bind imports + constant must lower cleanly");

        let anon_const_count = program
            .functions
            .iter()
            .filter(|f| f.name == "__const__")
            .count();
        assert_eq!(
            anon_const_count,
            0,
            "top-level bind imports must emit 0 `__const__` functions: {:?}",
            program
                .functions
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );

        let max_const_count = program
            .functions
            .iter()
            .filter(|f| f.name == "__const_MAX")
            .count();
        assert_eq!(
            max_const_count, 1,
            "top-level constant `bind MAX = 42` must emit exactly one `__const_MAX` function"
        );
    }
}

mod wave38_type_member_lowering_tests {
    use super::{HirExprKind, HirItem, HirStmt, emit_rust0, lower_program};
    use crate::unified_cst::parse;
    use crate::unified_lexer::lex;

    #[test]
    fn field_defaults_fill_omitted_constructor_fields() {
        let src = "\
type Counter { value: Int = 7 }
decide make() -> Counter { Counter() }
";
        let lexed = lex(src);
        assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
        let cst = parse(&lexed.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let hir = lower_program(&cst);
        assert!(hir.diagnostics.is_empty(), "{:?}", hir.diagnostics);

        let Some(HirItem::Decide(make)) = hir.items.get(1) else {
            panic!("expected `make` decide item");
        };
        let Some(HirStmt::Expr(expr)) = make.body.stmts.last() else {
            panic!("expected constructor tail expression");
        };
        let HirExprKind::Construct { fields, .. } = &expr.kind else {
            panic!("expected lowered record constructor");
        };
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].0.as_deref(), Some("value"));

        let rust0 = emit_rust0(&hir);
        assert!(rust0.contains("Counter { value: 7 }"), "{rust0}");
    }

    #[test]
    fn canonical_program_lowering_preserves_type_members_payloads_and_fn_types() {
        let src = "\
type Result = Ok(Int) | Err(Text)
type Counter {
    value: Int = 7
    always value >= 0
    fn inc(self: Counter, by: Int) -> Int { self.value + by }
}
fn apply(f: Fn(Int) -> Int, x: Int) -> Int { f(x) }
decide make() -> Fn(Int) -> Int { |x: Int| x + 1 }
";
        let program = crate::unified_direct_lower::lower_p1_source_direct_structured(src)
            .expect("canonical Program lowering must preserve type members, payloads, and lambdas");

        assert_eq!(program.enums.len(), 1);
        assert_eq!(program.enums[0].name, "Result");
        assert_eq!(
            program.enums[0].variant_payloads,
            vec![
                ("Ok".to_string(), vec![crate::Type::Int]),
                ("Err".to_string(), vec![crate::Type::Named("Text".to_string())]),
            ]
        );

        assert_eq!(program.records.len(), 1);
        let counter = &program.records[0];
        assert_eq!(counter.name, "Counter");
        assert_eq!(counter.fields.len(), 1);
        assert_eq!(counter.fields[0].default, Some(crate::Expr::IntLit(7)));
        assert_eq!(counter.methods.len(), 1);
        assert_eq!(counter.methods[0].name, "inc");
        assert_eq!(counter.invariants.len(), 1);
        assert_eq!(counter.invariants[0].kind, crate::TypeInvariantKind::Always);

        let apply_fn = program
            .functions
            .iter()
            .find(|f| f.name == "apply")
            .expect("expected apply function");
        assert_eq!(
            apply_fn.params[0].ty,
            crate::Type::fn_type(vec![crate::Type::Int], crate::Type::Int)
        );

        let lifted_lambda = program
            .functions
            .iter()
            .find(|f| f.name.starts_with("__lambda_"))
            .expect("expected statically lifted __lambda_<hash4> pure function");
        assert_eq!(lifted_lambda.name.len(), "__lambda_".len() + 4);
        assert!(lifted_lambda.effects.is_empty());
        assert_eq!(lifted_lambda.params.len(), 1);
        assert_eq!(lifted_lambda.params[0].ty, crate::Type::Int);
        assert_eq!(lifted_lambda.ret_ty, crate::Type::Int);
    }

    #[test]
    fn canonical_program_lowering_rejects_capturing_lambda_with_full_span() {
        let capture_src = "\
decide make() -> Fn(Int) -> Int {
    bind offset = 1
    |x: Int| x + offset
}
";
        let diags = crate::unified_direct_lower::lower_p1_source_direct_structured(capture_src)
            .expect_err("capturing lambda must be rejected in Zone A canonical Program lowering");
        assert_eq!(diags.len(), 1, "unexpected diagnostics: {diags:?}");
        assert_eq!(
            diags[0].code,
            crate::diagnostic_catalog_ssot::ERR_E_OWN_CAPTURE_ZONE_A
        );
        assert_eq!(diags[0].span.line, 3);
        assert!(
            diags[0].span.end > diags[0].span.start,
            "expected non-empty byte span, got {:?}",
            diags[0].span
        );
    }

    #[test]
    fn user_type_methods_emit_inherent_impl_and_lower_with_receiver_scope() {
        let src = "\
type Counter { value: Int
    always value >= 0
    fn increment(self: Counter, by: Int) -> Int { self.value + by }
}
decide run() -> Int { Counter(value: 2).increment(3) }
";
        let lexed = lex(src);
        assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
        let cst = parse(&lexed.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let hir = lower_program(&cst);
        assert!(hir.diagnostics.is_empty(), "{:?}", hir.diagnostics);
        let rust0 = emit_rust0(&hir);
        assert!(rust0.contains("impl Counter {"), "{rust0}");
        assert!(
            rust0.contains("pub fn __check_invariants(&self) -> bool"),
            "{rust0}"
        );
        assert!(
            rust0.contains("fn increment(&self, by: i64) -> i64"),
            "{rust0}"
        );
        assert!(
            rust0.contains("(Counter { value: 2 }).increment(3)"),
            "{rust0}"
        );
    }

    #[test]
    fn lambda_lowers_as_non_capturing_fn_and_rejects_local_capture() {
        let valid_src = "\
fn apply(f: Fn(Int) -> Int, x: Int) -> Int { f(x) }
decide make() -> Fn(Int) -> Int { |x: Int| x + 1 }
";
        let valid_lexed = lex(valid_src);
        assert!(
            valid_lexed.diagnostics.is_empty(),
            "{:?}",
            valid_lexed.diagnostics
        );
        let valid_cst = parse(&valid_lexed.tokens);
        assert!(
            valid_cst.diagnostics.is_empty(),
            "{:?}",
            valid_cst.diagnostics
        );
        let valid_hir = lower_program(&valid_cst);
        assert!(
            valid_hir.diagnostics.is_empty(),
            "{:?}",
            valid_hir.diagnostics
        );
        let valid_rust0 = emit_rust0(&valid_hir);
        assert!(valid_rust0.contains("fn gift_lambda_"), "{valid_rust0}");
        assert!(valid_rust0.contains("(f)(x)"), "{valid_rust0}");

        let capture_src = "\
decide make() -> Fn(Int) -> Int {
    bind offset = 1
    |x: Int| x + offset
}
";
        let capture_lexed = lex(capture_src);
        assert!(
            capture_lexed.diagnostics.is_empty(),
            "{:?}",
            capture_lexed.diagnostics
        );
        let capture_cst = parse(&capture_lexed.tokens);
        assert!(
            capture_cst.diagnostics.is_empty(),
            "{:?}",
            capture_cst.diagnostics
        );
        let capture_hir = lower_program(&capture_cst);
        assert!(capture_hir.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == crate::diagnostic_catalog_ssot::ERR_E_OWN_CAPTURE_ZONE_A
        }));
    }
}
