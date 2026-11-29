//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::{BinOp, Block, Expr, Stmt, Type};

const ERR_E_SYN_P1_FORBIDDEN_SEMICOLON: &str = "E-SYN-P1-FORBIDDEN-SEMICOLON";
const ERR_E_SYN_P1_FORBIDDEN_LEGACY_DECL: &str = "E-SYN-P1-FORBIDDEN-LEGACY-DECL";

#[test]
fn emits_forbid_unsafe_and_maps_p1_types_fns_units_ports_and_contracts() {
    let src = r#"
// Gift P-1 end-to-end sample covering type, unit, port, fn, and always/keep/never.
bind std.decimal.HalfEven

type AuditError =
  | PortUnavailable(detail: Text)
  | LimitExceeded

type TransferResult(
  from_balance: Int,
  to_balance: Int,
  net_total: Int,
) {
  always from_balance >= 0 && to_balance >= 0
  always net_total == from_balance + to_balance
}

unit USD, EUR

unit Vault {
  balance: Int = 0
  always balance >= 0
  keep balance >= old(balance)
  never balance < 0

  fn deposit(amt: Int) -> Outcome<(), AuditError> {
    check amt > 0 else {
      Err(.LimitExceeded)?
    }
    balance += amt
    Ok(())
  }
}

port AuditLog {
  fn write(x: Int) -> Outcome<Int, AuditError> within 100ms
}

fn max_fee(amount: Int, limit: Int) -> Int {
  when amount > limit {
    limit * 2
  } else {
    amount + 10
  }
}

fn audit_then_increment(x: Int) -> Outcome<Int, AuditError> ! AuditLog {
  bind written = within 100ms {
    AuditLog.write(x)
  }?
  Ok(written + 1)
}
"#;

    let out = emit_p1_source_to_rust0("vault_settlement", src)
        .expect("P-1 Rust-0 codegen should succeed");

    assert!(out.forbid_unsafe);
    assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
    assert!(!out.rust_source.contains("unsafe {"));
    assert_eq!(out.emitted_types, 2);
    assert_eq!(out.emitted_units, 3);
    assert_eq!(out.emitted_fns, 3);

    // Sum type & product record with verify_invariants
    assert!(out.rust_source.contains("pub enum AuditError {"));
    assert!(
        out.rust_source
            .contains("PortUnavailable { detail: String },")
    );
    assert!(out.rust_source.contains("LimitExceeded,"));
    assert!(out.rust_source.contains("pub struct TransferResult {"));
    assert!(out.rust_source.contains("pub from_balance: i128,"));
    assert!(
        out.rust_source
            .contains("pub fn verify_invariants(&self) -> bool {")
    );
    assert!(
        out.rust_source
            .contains("(self.from_balance >= 0 && self.to_balance >= 0)")
    );
    assert!(
        out.rust_source
            .contains("(self.net_total == self.from_balance + self.to_balance)")
    );

    // Units & contracts (transparent i128 newtypes, zero #[allow(...)])
    assert!(out.rust_source.contains("#[repr(transparent)]"));
    assert!(
        out.rust_source.contains(
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]"
        )
    );
    assert!(out.rust_source.contains("pub struct USD(pub i128);"));
    assert!(out.rust_source.contains("pub struct EUR(pub i128);"));
    assert!(!out.rust_source.contains("#[allow("));
    assert!(out.rust_source.contains("pub struct Vault {"));
    assert!(out.rust_source.contains("pub balance: i128,"));
    assert!(
        out.rust_source
            .contains("(self.balance >= 0) && !(self.balance < 0)")
    );
    assert!(
        out.rust_source
            .contains("pub fn verify_keep_invariants(&self, prev: &Self) -> bool {")
    );
    assert!(out.rust_source.contains("(self.balance >= prev.balance)"));
    assert!(out.rust_source.contains("pub enum GiftFault {"));
    assert!(out.rust_source.contains("pub enum GiftFailure<E> {"));
    assert!(
        out.rust_source
            .contains("pub fn deposit(&mut self, amt: i128) -> Result<(), GiftFailure<AuditError>> {")
    );

    // Port trait & effectful function
    assert!(out.rust_source.contains("pub trait AuditLog {"));
    assert!(out.rust_source.contains("/// Budget: within 100ms"));
    assert!(
        out.rust_source
            .contains("fn write(&mut self, x: i128) -> Result<i128, GiftFailure<AuditError>>;")
    );
    assert!(
        out.rust_source.contains(
            "pub fn audit_then_increment<E: AuditLog>(x: i128, _eff: &mut E) -> Result<i128, GiftFailure<AuditError>> {"
        )
    );

    // Pure function implementation body
    assert!(
        out.rust_source
            .contains("pub fn max_fee(amount: i128, limit: i128) -> i128 {")
    );
    assert!(out.rust_source.contains("if amount > limit {"));
    assert!(out.rust_source.contains("limit * 2"));
    assert!(out.rust_source.contains("amount + 10"));

    // Real deterministic lowering for P-1 methods & effectful functions (no todo!/unimplemented!)
    assert!(!out.rust_source.contains("todo!("));
    assert!(!out.rust_source.contains("unimplemented!("));
    assert!(out.rust_source.contains("if !(amt > 0) {"));
    assert!(
        out.rust_source
            .contains("return Err(GiftFailure::Domain(AuditError::LimitExceeded));")
    );
    assert!(out.rust_source.contains("self.balance += amt;"));
    assert!(out.rust_source.contains("let written = _eff.write(x)?;"));
    assert!(out.rust_source.contains("Ok(written + 1)"));
}

#[test]
fn maps_paren_unit_with_contracts_and_rejects_p1_surface_violations() {
    let valid = r#"
unit Point(x: Int, y: Int) {
  always x >= 0 && y >= 0
  never x < 0
}

fn sum_coords(p: Point) -> Int {
  p.x + p.y
}
"#;
    let out =
        emit_p1_source_to_rust0("geometry_p1", valid).expect("valid P-1 paren unit should emit");
    assert!(out.forbid_unsafe);
    assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
    assert_eq!(out.emitted_units, 1);
    assert_eq!(out.emitted_fns, 1);
    assert!(out.rust_source.contains("pub struct Point {"));
    assert!(out.rust_source.contains("pub x: i128,"));
    assert!(out.rust_source.contains("pub y: i128,"));
    assert!(
        out.rust_source
            .contains("(self.x >= 0 && self.y >= 0) && !(self.x < 0)")
    );
    assert!(
        out.rust_source
            .contains("pub fn sum_coords(p: Point) -> i128 {")
    );
    assert!(out.rust_source.contains("p.x + p.y"));

    let invalid = "pub fn legacy() -> Int { 1; }\n";
    let errs = emit_p1_source_to_rust0("bad_p1", invalid)
        .expect_err("legacy P-1 surface violations must be rejected");
    assert!(
        errs.iter()
            .any(|e| e.contains(ERR_E_SYN_P1_FORBIDDEN_SEMICOLON))
    );
    assert!(
        errs.iter()
            .any(|e| e.contains(ERR_E_SYN_P1_FORBIDDEN_LEGACY_DECL))
    );
}

#[test]
fn emits_rust0_directly_from_strongly_typed_program_ir() {
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: vec![crate::RecordDecl {
            name: "Order".to_owned(),
            fields: vec![
                crate::RecordField {
                    name: "id".to_owned(),
                    ty: Type::Int,
                    default: None,
                    span: crate::Span::zero(),
                },
                crate::RecordField {
                    name: "amount".to_owned(),
                    ty: Type::Int,
                    default: None,
                    span: crate::Span::zero(),
                },
            ],
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: crate::Span::zero(),
        }],
        enums: vec![crate::EnumDecl {
            name: "Side".to_owned(),
            variants: vec!["Buy".to_owned(), "Sell".to_owned()],
            variant_payloads: Vec::new(),
            span: crate::Span::zero(),
        }],
        specs: Vec::new(),
        spec_decls: Vec::new(),
        effects: Vec::new(),
        designs: vec![crate::DesignDecl {
            name: "Vault".to_owned(),
            states: vec![crate::DesignStateDecl {
                name: "balance".to_owned(),
                ty: Type::Int,
                init: 0,
                span: crate::Span::zero(),
            }],
            transitions: Vec::new(),
            specs: vec![crate::DesignSpecItem::Must(Expr::BinOp {
                op: BinOp::Ge,
                lhs: Box::new(Expr::Var("balance".to_owned())),
                rhs: Box::new(Expr::IntLit(0)),
            })],
            span: crate::Span::zero(),
        }],
        functions: vec![crate::FnDecl {
            name: "net_amount".to_owned(),
            type_params: Vec::new(),
            params: vec![crate::Param {
                name: "o".to_owned(),
                ty: Type::Named("Order".to_owned()),
                span: crate::Span::zero(),
            }],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![Stmt::Let {
                    name: "fee".to_owned(),
                    ty: Some(Type::Int),
                    value: Expr::IntLit(5),
                    span: crate::Span::zero(),
                }],
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::Sub,
                    lhs: Box::new(Expr::FieldAccess {
                        target: Box::new(Expr::Var("o".to_owned())),
                        field: "amount".to_owned(),
                    }),
                    rhs: Box::new(Expr::Var("fee".to_owned())),
                })),
                span: crate::Span::zero(),
            },
            span: crate::Span::zero(),
        }],
    };

    let out = emit_p1_program_to_rust0("ir_vault_mod", &ir_program, "")
        .expect("IR-based P-1 Rust-0 codegen should succeed without source re-parse");
    assert!(out.forbid_unsafe);
    assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
    assert_eq!(out.emitted_types, 2);
    assert_eq!(out.emitted_units, 1);
    assert_eq!(out.emitted_fns, 1);
    assert!(out.rust_source.contains("pub enum Side {"));
    assert!(out.rust_source.contains("pub struct Order {"));
    assert!(out.rust_source.contains("pub struct Vault {"));
    assert!(
        out.rust_source.contains("(self.balance >= 0)"),
        "fixture drift; emitted Rust-0 was:\n{}",
        out.rust_source
    );
    assert!(
        out.rust_source
            .contains("pub fn net_amount(o: Order) -> i128 {")
    );
    assert!(out.rust_source.contains("let fee: i128 = 5;"));
    assert!(!out.rust_source.contains("todo!("));
    assert!(!out.rust_source.contains("unimplemented!("));
}

#[test]
fn never_emits_todo_or_unimplemented_across_p1_methods_and_empty_contracts() {
    let src = r#"
type ContractErr =
  | Rejected(reason: Text)
  | Missing

type LedgerSnap(
  total: Int,
  ok: Bool,
)

unit EmptyContractUnit {
  count: Int = 0
  always count >= 0

  fn reset(delta: Int) -> () {
  }

  fn try_step(v: Int) -> Outcome<Int, ContractErr> {
  }

  fn read_count() -> Int {
    count
  }
}

fn empty_text_result(id: Int) -> Outcome<Int, Text> {
}

fn empty_record(x: Int) -> LedgerSnap {
}

fn empty_option(k: Int) -> Option<Int> {
}

fn empty_vec(n: Int) -> List<Int> {
}

fn empty_generic<T>(x: T) -> T {
}
"#;

    let out = emit_p1_source_to_rust0("zero_todo_p1", src)
        .expect("P-1 Rust-0 codegen should emit panic-free bodies without placeholders");

    assert!(out.forbid_unsafe);
    assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
    assert!(!out.rust_source.contains("todo!("));
    assert!(!out.rust_source.contains("unimplemented!("));
    assert!(!out.rust_source.contains("panic!("));

    // Explicit method body lowering
    assert!(
        out.rust_source
            .contains("pub fn read_count(&mut self) -> i128 {\n        self.count\n    }")
    );

    // Deterministic panic-free fallbacks by return type
    assert!(
        out.rust_source
            .contains("Result::Err(GiftFailure::Domain(ContractErr::Missing))")
    );
    assert!(
        out.rust_source.contains(
            "Result::Err(GiftFailure::Domain(String::from(\"unimplemented_p1_contract\")))"
        )
    );
    assert!(
        out.rust_source
            .contains("LedgerSnap { total: 0_i128, ok: false }")
    );
    assert!(
        out.rust_source.contains(
            "pub fn empty_option(k: i128) -> Option<i128> {\n    let _ = &k;\n    None\n}"
        )
    );
    assert!(
        out.rust_source.contains(
            "pub fn empty_vec(n: i128) -> Vec<i128> {\n    let _ = &n;\n    Vec::new()\n}"
        )
    );
    assert!(
        out.rust_source
            .contains("pub fn empty_generic<T>(x: T) -> T {\n    x\n}")
    );
}

#[test]
fn emits_alignment_reordered_structs_copy_derives_borrow_params_and_inline_cold_hints() {
    let src = r#"
type CompactTick(
  active: Bool,
  price: Int,
  flag: Bool,
)

type Invoice(
  settled: Bool,
  memo: Text,
  total: Int,
) {
  always total >= 0
}

fn tick_price(t: CompactTick) -> Int {
  t.price
}

fn invoice_total(inv: Invoice) -> Int {
  inv.total
}
"#;
    let out = emit_p1_source_to_rust0("zero_overhead_layout", src)
        .expect("zero-overhead P-1 surface codegen should succeed");

    assert!(out.forbid_unsafe);
    assert!(!out.rust_source.contains("todo!("));
    assert!(!out.rust_source.contains("unimplemented!("));

    // Alignment-descending field reordering eliminates padding: i128 (16) before bool (1).
    let tick_price_pos = out
        .rust_source
        .find("pub price: i128,")
        .expect("CompactTick::price should be emitted");
    let tick_active_pos = out
        .rust_source
        .find("pub active: bool,")
        .expect("CompactTick::active should be emitted");
    assert!(
        tick_price_pos < tick_active_pos,
        "higher-alignment i128 field must precede bool field"
    );

    // Invoice: total (i128, align 16) -> memo (String, align 8) -> settled (bool, align 1).
    let inv_total_pos = out
        .rust_source
        .find("pub total: i128,")
        .expect("Invoice::total should be emitted");
    let inv_memo_pos = out
        .rust_source
        .find("pub memo: String,")
        .expect("Invoice::memo should be emitted");
    let inv_settled_pos = out
        .rust_source
        .find("pub settled: bool,")
        .expect("Invoice::settled should be emitted");
    assert!(inv_total_pos < inv_memo_pos && inv_memo_pos < inv_settled_pos);

    // Small value record derives Copy; non-Copy record derives Clone only and is borrowed by &T.
    assert!(
        out.rust_source
            .contains("#[derive(Debug, Copy, Clone, PartialEq, Eq)]\npub struct CompactTick {")
    );
    assert!(
        out.rust_source
            .contains("#[derive(Debug, Clone, PartialEq, Eq)]\npub struct Invoice {")
    );
    assert!(
        out.rust_source
            .contains("pub fn tick_price(t: CompactTick) -> i128 {")
    );
    assert!(
        out.rust_source
            .contains("pub fn invoice_total(inv: &Invoice) -> i128 {")
    );

    // Zone A pure leaf functions emit #[inline(always)] and contract violation helper emits #[cold].
    assert!(out.rust_source.contains("#[inline(always)]"));
    assert!(out.rust_source.contains("#[cold]"));
}

#[test]
fn emits_proof_erased_wrapping_and_checked_fallback_with_erasure_plan() {
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: vec![
            crate::RecordDecl {
                name: "SmallPoint".to_owned(),
                fields: vec![
                    crate::RecordField {
                        name: "flag".to_owned(),
                        ty: Type::Bool,
                        default: None,
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "x".to_owned(),
                        ty: Type::Int,
                        default: None,
                        span: crate::Span::zero(),
                    },
                ],
                methods: Vec::new(),
                invariants: Vec::new(),
                is_unit: false,
                span: crate::Span::zero(),
            },
            crate::RecordDecl {
                name: "AuditNote".to_owned(),
                fields: vec![
                    crate::RecordField {
                        name: "ok".to_owned(),
                        ty: Type::Bool,
                        default: None,
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "label".to_owned(),
                        ty: Type::Named("String".to_owned()),
                        default: None,
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "amount".to_owned(),
                        ty: Type::Int,
                        default: None,
                        span: crate::Span::zero(),
                    },
                ],
                methods: Vec::new(),
                invariants: Vec::new(),
                is_unit: false,
                span: crate::Span::zero(),
            },
        ],
        enums: Vec::new(),
        specs: Vec::new(),
        spec_decls: Vec::new(),
        effects: Vec::new(),
        designs: vec![crate::DesignDecl {
            name: "Ledger".to_owned(),
            states: vec![
                crate::DesignStateDecl {
                    name: "active".to_owned(),
                    ty: Type::Bool,
                    init: 1,
                    span: crate::Span::zero(),
                },
                crate::DesignStateDecl {
                    name: "balance".to_owned(),
                    ty: Type::Int,
                    init: 0,
                    span: crate::Span::zero(),
                },
            ],
            transitions: vec![crate::DesignOnDecl {
                cmd_name: "Credit".to_owned(),
                param_name: "amt".to_owned(),
                param_ty: Type::Int,
                guard: Some(Expr::BinOp {
                    op: BinOp::Gt,
                    lhs: Box::new(Expr::Var("amt".to_owned())),
                    rhs: Box::new(Expr::IntLit(0)),
                }),
                updates: vec![(
                    "balance".to_owned(),
                    Expr::BinOp {
                        op: BinOp::CheckedAdd,
                        lhs: Box::new(Expr::Var("balance".to_owned())),
                        rhs: Box::new(Expr::Var("amt".to_owned())),
                    },
                )],
                span: crate::Span::zero(),
            }],
            specs: vec![crate::DesignSpecItem::Must(Expr::BinOp {
                op: BinOp::Ge,
                lhs: Box::new(Expr::Var("balance".to_owned())),
                rhs: Box::new(Expr::IntLit(0)),
            })],
            span: crate::Span::zero(),
        }],
        functions: vec![
            crate::FnDecl {
                name: "proven_sum".to_owned(),
                type_params: Vec::new(),
                params: vec![
                    crate::Param {
                        name: "a".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::Param {
                        name: "b".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                ret_ty: Type::Int,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(Expr::BinOp {
                        op: BinOp::CheckedAdd,
                        lhs: Box::new(Expr::Var("a".to_owned())),
                        rhs: Box::new(Expr::Var("b".to_owned())),
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            },
            crate::FnDecl {
                name: "unproven_mul".to_owned(),
                type_params: Vec::new(),
                params: vec![
                    crate::Param {
                        name: "u".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::Param {
                        name: "v".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                ret_ty: Type::Generic {
                    name: "Outcome".to_owned(),
                    args: vec![Type::Int, Type::Named("Text".to_owned())],
                },
                effects: BTreeSet::new(),
                body: Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(Expr::Call {
                        name: "Outcome::Ok".to_owned(),
                        args: vec![Expr::BinOp {
                            op: BinOp::CheckedMul,
                            lhs: Box::new(Expr::Var("u".to_owned())),
                            rhs: Box::new(Expr::Var("v".to_owned())),
                        }],
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            },
            crate::FnDecl {
                name: "read_note_amount".to_owned(),
                type_params: Vec::new(),
                params: vec![crate::Param {
                    name: "note".to_owned(),
                    ty: Type::Named("AuditNote".to_owned()),
                    span: crate::Span::zero(),
                }],
                ret_ty: Type::Int,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(Expr::FieldAccess {
                        target: Box::new(Expr::Var("note".to_owned())),
                        field: "amount".to_owned(),
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            },
        ],
    };

    let mut verified_ranges = BTreeMap::new();
    verified_ranges.insert(
        "a".to_owned(),
        VerifiedRange {
            var: "a".to_owned(),
            min: 0,
            max: 1_000_000,
            proof_cert_id: "wall2-a".to_owned(),
        },
    );
    verified_ranges.insert(
        "b".to_owned(),
        VerifiedRange {
            var: "b".to_owned(),
            min: 0,
            max: 1_000_000,
            proof_cert_id: "wall2-b".to_owned(),
        },
    );
    verified_ranges.insert(
        "balance".to_owned(),
        VerifiedRange {
            var: "balance".to_owned(),
            min: 0,
            max: 1_000_000_000,
            proof_cert_id: "wall2-bal".to_owned(),
        },
    );
    verified_ranges.insert(
        "amt".to_owned(),
        VerifiedRange {
            var: "amt".to_owned(),
            min: 1,
            max: 100_000,
            proof_cert_id: "wall2-amt".to_owned(),
        },
    );

    let plan = P1ProofErasurePlan::with_verified_ranges(verified_ranges);
    let out = emit_p1_program_to_rust0_with_ranges("proof_erased_mod", &ir_program, "", &plan)
        .expect("optimized IR Rust-0 emission should succeed");

    assert!(out.forbid_unsafe);
    assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
    assert!(!out.rust_source.contains("todo!("));
    assert!(!out.rust_source.contains("unimplemented!("));
    assert!(!out.rust_source.contains("panic!("));

    // Alignment reordering on SmallPoint, AuditNote, and Ledger.
    let sp_x = out.rust_source.find("pub x: i128,").expect("SmallPoint::x");
    let sp_flag = out
        .rust_source
        .find("pub flag: bool,")
        .expect("SmallPoint::flag");
    assert!(sp_x < sp_flag);

    let led_bal = out
        .rust_source
        .find("pub balance: i128,")
        .expect("Ledger::balance");
    let led_act = out
        .rust_source
        .find("pub active: bool,")
        .expect("Ledger::active");
    assert!(led_bal < led_act);

    // Auto-Copy on SmallPoint, non-Copy &T borrow on AuditNote.
    assert!(
        out.rust_source
            .contains("#[derive(Debug, Copy, Clone, PartialEq, Eq)]\npub struct SmallPoint {")
    );
    assert!(
        out.rust_source
            .contains("#[derive(Debug, Clone, PartialEq, Eq)]\npub struct AuditNote {")
    );
    assert!(
        out.rust_source
            .contains("pub fn read_note_amount(note: &AuditNote) -> i128 {")
    );

    // Inline and cold hints.
    assert!(out.rust_source.contains("#[inline]"));
    assert!(out.rust_source.contains("#[inline(always)]"));
    assert!(out.rust_source.contains("#[cold]"));
    assert!(
        out.rust_source
            .contains("fn contract_guard_violation() -> bool")
    );

    // Proof-erased wrapping_add with Wall 2 comment vs retained checked_mul routed via GiftFailure.
    assert!(out.rust_source.contains(".wrapping_add("));
    assert!(out.rust_source.contains("// proof-erased by Wall 2"));
    assert!(out.rust_source.contains(".checked_mul("));
    assert!(
        out.rust_source
            .contains(".ok_or(GiftFailure::Numeric(GiftFault::Overflow))?")
    );
    assert!(out.rust_source.contains("pub enum GiftFault {"));
    assert!(out.rust_source.contains("pub enum GiftFailure<E> {"));
    assert!(!out.rust_source.contains("__gift_cold_arith_overflow"));
    assert!(!out.rust_source.contains(".unwrap_or_else("));
    assert!(!out.rust_source.contains(".expect("));
}

#[test]
fn emits_world_class_rust0_transparent_units_must_use_plan_erasure_and_zero_allow() {
    // 1. P-1 surface: transparent unit newtypes, Zone A #[must_use] + #[inline],
    //    deterministic BTreeMap/BTreeSet, and zero #[allow( / todo!( / unimplemented!(.
    let surface_src = r#"
unit USD, EUR
unit Meter

type PricePoint(
  active: Bool,
  amount: Int,
  tag: Bool,
)

fn double_amount(p: PricePoint) -> Int {
  p.amount * 2
}

fn noop_unit(x: Int) -> () {
}
"#;
    let surface_out = emit_p1_source_to_rust0("wave_x_surface", surface_src)
        .expect("P-1 surface codegen should succeed");

    assert!(surface_out.forbid_unsafe);
    assert!(
        surface_out
            .rust_source
            .starts_with("#![forbid(unsafe_code)]")
    );
    assert!(surface_out.rust_source.contains(
        "#[repr(transparent)]\n#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]\npub struct USD(pub i128);"
    ));
    assert!(surface_out.rust_source.contains(
        "#[repr(transparent)]\n#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]\npub struct EUR(pub i128);"
    ));
    assert!(surface_out.rust_source.contains(
        "#[repr(transparent)]\n#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]\npub struct Meter(pub i128);"
    ));
    assert!(
        surface_out.rust_source.contains(
            "#[must_use]\n#[inline(always)]\npub fn double_amount(p: PricePoint) -> i128 {"
        )
    );
    assert!(
        !surface_out
            .rust_source
            .contains("#[must_use]\n#[inline(always)]\npub fn noop_unit")
    );
    assert!(
        !surface_out
            .rust_source
            .contains("#[must_use]\n#[inline]\npub fn noop_unit")
    );
    assert!(!surface_out.rust_source.contains("#[allow("));
    assert!(!surface_out.rust_source.contains("todo!("));
    assert!(!surface_out.rust_source.contains("unimplemented!("));
    assert!(!surface_out.rust_source.contains("HashMap"));
    assert!(!surface_out.rust_source.contains("HashSet"));
    assert!(!surface_out.rust_source.contains(".clone()"));

    // 2. Strongly-typed Program IR with Stage 5B P1ErasureAndLayoutPlan via
    //    emit_p1_program_to_rust0_optimized: alignment reordering + Wall 2 proof erasure.
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: vec![crate::RecordDecl {
            name: "AlignedQuote".to_owned(),
            fields: vec![
                crate::RecordField {
                    name: "is_bid".to_owned(),
                    ty: Type::Bool,
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "price".to_owned(),
                    ty: Type::Int,
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "active".to_owned(),
                    ty: Type::Bool,
                    span: crate::Span::zero(),
                    default: None,
                },
            ],
            is_unit: false,
            span: crate::Span::zero(),
            methods: Vec::new(),
            invariants: Vec::new(),
        }],
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: vec![crate::FnDecl {
            name: "bounded_add".to_owned(),
            type_params: Vec::new(),
            params: vec![
                crate::Param {
                    name: "x".to_owned(),
                    ty: Type::Int,
                    span: crate::Span::zero(),
                },
                crate::Param {
                    name: "y".to_owned(),
                    ty: Type::Int,
                    span: crate::Span::zero(),
                },
            ],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![Stmt::Expr {
                    expr: Expr::Call {
                        name: "check".to_owned(),
                        args: vec![Expr::BinOp {
                            op: BinOp::And,
                            lhs: Box::new(Expr::BinOp {
                                op: BinOp::And,
                                lhs: Box::new(Expr::BinOp {
                                    op: BinOp::Ge,
                                    lhs: Box::new(Expr::Var("x".to_owned())),
                                    rhs: Box::new(Expr::IntLit(0)),
                                }),
                                rhs: Box::new(Expr::BinOp {
                                    op: BinOp::Le,
                                    lhs: Box::new(Expr::Var("x".to_owned())),
                                    rhs: Box::new(Expr::IntLit(1_000)),
                                }),
                            }),
                            rhs: Box::new(Expr::BinOp {
                                op: BinOp::And,
                                lhs: Box::new(Expr::BinOp {
                                    op: BinOp::Ge,
                                    lhs: Box::new(Expr::Var("y".to_owned())),
                                    rhs: Box::new(Expr::IntLit(0)),
                                }),
                                rhs: Box::new(Expr::BinOp {
                                    op: BinOp::Le,
                                    lhs: Box::new(Expr::Var("y".to_owned())),
                                    rhs: Box::new(Expr::IntLit(1_000)),
                                }),
                            }),
                        }],
                    },
                    span: crate::Span::zero(),
                }],
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedAdd,
                    lhs: Box::new(Expr::Var("x".to_owned())),
                    rhs: Box::new(Expr::Var("y".to_owned())),
                })),
                span: crate::Span::zero(),
            },
            span: crate::Span::zero(),
        }],
    };

    let cert = crate::spine_stage5_verify::P1VerificationCertificate {
        always_obligations: 1,
        keep_obligations: 0,
        never_obligations: 0,
        check_obligations: 1,
        by_evidence_links: 1,
        wall2_gfc1_tag: "GFC1-V2-P1:always=1,check=1,by=1".to_owned(),
        verified: true,
    };
    let plan = crate::proof_erasure_layout::build_p1_proof_erasure_and_layout(&ir_program, &cert);
    assert!(plan.wall2_verified);
    assert!(plan.erasure_plan.erased_overflow_ops >= 1);

    let opt_out = emit_p1_program_to_rust0_optimized("wave_x_plan_mod", &ir_program, "", &plan)
        .expect("P1ErasureAndLayoutPlan Rust-0 emission should succeed");

    assert!(opt_out.forbid_unsafe);
    assert!(opt_out.rust_source.starts_with("#![forbid(unsafe_code)]"));
    assert!(opt_out.rust_source.contains("#[must_use]"));
    assert!(opt_out.rust_source.contains("#[inline"));
    assert!(opt_out.rust_source.contains(".wrapping_add("));
    assert!(opt_out.rust_source.contains("// proof-erased by Wall 2"));
    assert!(!opt_out.rust_source.contains("#[allow("));
    assert!(!opt_out.rust_source.contains("todo!("));
    assert!(!opt_out.rust_source.contains("unimplemented!("));
    assert!(!opt_out.rust_source.contains("HashMap"));
    assert!(!opt_out.rust_source.contains("HashSet"));
    assert!(!opt_out.rust_source.contains(".clone()"));

    // Verify alignment-descending reordering from P1ErasureAndLayoutPlan: price (i128) before bools.
    let price_pos = opt_out
        .rust_source
        .find("pub price: i128,")
        .expect("AlignedQuote::price should be emitted");
    let active_pos = opt_out
        .rust_source
        .find("pub active: bool,")
        .expect("AlignedQuote::active should be emitted");
    let is_bid_pos = opt_out
        .rust_source
        .find("pub is_bid: bool,")
        .expect("AlignedQuote::is_bid should be emitted");
    assert!(price_pos < active_pos && price_pos < is_bid_pos);
}
#[test]
fn emits_all_8_optimal_physical_reprs_bounded_str_static_str_scaled_i64_boxed_enum_and_small_linear_map()
 {
    let surface_src = r#"
unit USD

type LargeSnapshot(
  id: Int,
  payload_a: Text,
  payload_b: Text,
  payload_c: Text,
)

type LedgerEvent =
  | Ping
  | Snapshot(LargeSnapshot)
  | HeavyAudit(
      tx_id: Int,
      note_a: Text,
      note_b: Text,
      note_c: Text,
    )

type MarketQuote(
  currency_code: Text<8>,
  issuer: StaticText,
  tag: Text = "SPOT",
  long_memo: Text<48>,
  price: Decimal<2>,
  wide_precision: Decimal<12>,
  slots: Map<Int, Int, 8>,
  large_book: Map<Int, Int, 32>,
  flags: Set<Int, 12>,
)

type ContractDrivenHeader(
  active: Bool,
  code: Text,
  rate: Decimal,
  mini_map: Map<Int, Int>,
  mini_set: Set<Int>,
) {
  always code.len() <= 16
  always rate >= 0 && rate <= 1000000
  always mini_map.len() <= 8
  always mini_set.len() <= 4
}

fn api_banner() -> Text {
  "GIFT-V1-OPTIMAL"
}
"#;

    let out = emit_p1_source_to_rust0("wave_y_optimal_reprs", surface_src)
        .expect("all 8 optimal physical repr surface codegen should succeed");

    // Gate 6 hygiene invariants.
    assert!(out.forbid_unsafe);
    assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
    assert!(out.rust_source.contains("#[repr(transparent)]"));
    assert!(out.rust_source.contains("#[must_use]"));
    assert!(out.rust_source.contains("#[inline"));
    assert!(out.rust_source.contains("#[cold]"));
    assert!(!out.rust_source.contains("HashMap"));
    assert!(!out.rust_source.contains("HashSet"));
    assert!(!out.rust_source.contains("todo!("));
    assert!(!out.rust_source.contains("unimplemented!("));

    // 1. Short bounded Text (<= 24B) -> BoundedStr<N>; static const -> &'static str; > 24B -> String.
    assert!(
        out.rust_source
            .contains("pub currency_code: BoundedStr<8>,")
    );
    assert!(out.rust_source.contains("pub code: BoundedStr<16>,"));
    assert!(out.rust_source.contains("pub issuer: &'static str,"));
    assert!(out.rust_source.contains("pub tag: &'static str,"));
    assert!(out.rust_source.contains("pub long_memo: String,"));
    assert!(
        out.rust_source
            .contains("pub fn api_banner() -> &'static str {\n    \"GIFT-V1-OPTIMAL\"\n}")
    );
    assert!(
        out.rust_source
            .contains("pub struct BoundedStr<const N: usize> {")
    );

    // 2. Narrow-range Decimal -> ScaledI64 (8B integer arithmetic); wide Decimal -> i128.
    assert!(out.rust_source.contains("pub price: ScaledI64,"));
    assert!(out.rust_source.contains("pub rate: ScaledI64,"));
    assert!(out.rust_source.contains("pub wide_precision: i128,"));
    assert!(out.rust_source.contains("pub struct ScaledI64(pub i64);"));
    assert!(
        out.rust_source
            .contains("(self.rate.0 >= 0 && self.rate.0 <= 1000000)")
    );

    // 3. Zone B oversized enum variants (> 64B) automatically boxed with Box<...>;
    //    small unit variant remains unboxed.
    assert!(out.rust_source.contains("pub enum LedgerEvent {"));
    assert!(out.rust_source.contains("    Ping,"));
    assert!(
        out.rust_source
            .contains("    Snapshot(Box<LargeSnapshot>),")
    );
    assert!(
        out.rust_source
            .contains("pub struct LedgerEventHeavyAuditPayload {")
    );
    assert!(
        out.rust_source
            .contains("    HeavyAudit(Box<LedgerEventHeavyAuditPayload>),")
    );

    // 4. Proven-bounded small Map/Set (N <= 16) -> SmallLinearMap<K, V, N>;
    //    larger Map (N = 32) falls back to deterministic std::collections::BTreeMap.
    assert!(
        out.rust_source
            .contains("pub slots: SmallLinearMap<i128, i128, 8>,")
    );
    assert!(
        out.rust_source
            .contains("pub flags: SmallLinearMap<i128, (), 12>,")
    );
    assert!(
        out.rust_source
            .contains("pub mini_map: SmallLinearMap<i128, i128, 8>,")
    );
    assert!(
        out.rust_source
            .contains("pub mini_set: SmallLinearMap<i128, (), 4>,")
    );
    assert!(
        out.rust_source
            .contains("pub large_book: std::collections::BTreeMap<i128, i128>,")
    );
    assert!(
        out.rust_source
            .contains("pub struct SmallLinearMap<K, V, const N: usize> {")
    );

    // Verify all 8 OptimalPhysicalRepr classes classify accurately.
    assert_eq!(
        select_optimal_p1_type_repr("i128"),
        OptimalPhysicalRepr::PrimitiveOrUnit
    );
    assert_eq!(
        select_optimal_p1_type_repr("BoundedStr<16>"),
        OptimalPhysicalRepr::BoundedInlineText { max_bytes: 16 }
    );
    assert_eq!(
        select_optimal_p1_type_repr("&'static str"),
        OptimalPhysicalRepr::StaticConstText
    );
    assert_eq!(
        select_optimal_p1_type_repr("ScaledI64"),
        OptimalPhysicalRepr::NarrowDecimalScaledI64
    );
    assert_eq!(
        select_optimal_p1_type_repr("SmallLinearMap<i128, i128, 8>"),
        OptimalPhysicalRepr::SmallLinearCollection {
            cap: 8,
            is_set: false
        }
    );
    assert_eq!(
        select_optimal_p1_type_repr("SmallLinearMap<i128, (), 4>"),
        OptimalPhysicalRepr::SmallLinearCollection {
            cap: 4,
            is_set: true
        }
    );
    assert_eq!(
        select_optimal_p1_type_repr("std::collections::BTreeMap<i128, i128>"),
        OptimalPhysicalRepr::DeterministicHeapCollection
    );
    assert_eq!(
        select_optimal_p1_type_repr("MarketQuote"),
        OptimalPhysicalRepr::CompactValueRecord
    );
    assert_eq!(
        select_optimal_p1_type_repr("Box<LargeSnapshot>"),
        OptimalPhysicalRepr::BoxedZoneBEnumVariant
    );
}

#[test]
fn emits_optimal_physical_reprs_from_strongly_typed_program_ir_with_verified_ranges() {
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: vec![crate::RecordDecl {
            name: "OrderBookEntry".to_owned(),
            fields: vec![
                crate::RecordField {
                    name: "symbol".to_owned(),
                    ty: Type::Generic {
                        name: "Text".to_owned(),
                        args: vec![Type::Named("12".to_owned())],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "venue".to_owned(),
                    ty: Type::Named("StaticText".to_owned()),
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "price".to_owned(),
                    ty: Type::Named("Decimal".to_owned()),
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "levels".to_owned(),
                    ty: Type::Generic {
                        name: "Map".to_owned(),
                        args: vec![Type::Int, Type::Int, Type::Named("8".to_owned())],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "tags".to_owned(),
                    ty: Type::Generic {
                        name: "Set".to_owned(),
                        args: vec![Type::Int, Type::Named("4".to_owned())],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
            ],
            is_unit: false,
            span: crate::Span::zero(),
            methods: Vec::new(),
            invariants: Vec::new(),
        }],
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: vec![crate::FnDecl {
            name: "engine_name".to_owned(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Named("Text".to_owned()),
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::StrLit("gift-core-m0".to_owned()))),
                span: crate::Span::zero(),
            },
            span: crate::Span::zero(),
        }],
    };

    let mut verified_ranges = BTreeMap::new();
    verified_ranges.insert(
        "price".to_owned(),
        VerifiedRange {
            var: "price".to_owned(),
            min: 0,
            max: 500_000_000,
            proof_cert_id: "wall2-narrow-decimal".to_owned(),
        },
    );
    let plan = P1ProofErasurePlan::with_verified_ranges(verified_ranges);
    let out = emit_p1_program_to_rust0_with_ranges("wave_y_ir_reprs", &ir_program, "", &plan)
        .expect("IR optimal physical repr emission should succeed");

    assert!(out.forbid_unsafe);
    assert!(out.rust_source.contains("pub symbol: BoundedStr<12>,"));
    assert!(out.rust_source.contains("pub venue: &'static str,"));
    assert!(out.rust_source.contains("pub price: ScaledI64,"));
    assert!(
        out.rust_source
            .contains("pub levels: SmallLinearMap<i128, i128, 8>,")
    );
    assert!(
        out.rust_source
            .contains("pub tags: SmallLinearMap<i128, (), 4>,")
    );
    assert!(
        out.rust_source
            .contains("pub fn engine_name() -> &'static str {\n    \"gift-core-m0\"\n}")
    );
    assert!(!out.rust_source.contains("HashMap"));
    assert!(!out.rust_source.contains("HashSet"));
    assert!(!out.rust_source.contains("todo!("));
    assert!(!out.rust_source.contains("unimplemented!("));
}

#[test]
fn d3_gated_enum_map_boundary_1024b_vs_1025b_and_policy_locks() {
    let make_variants = |n: usize| -> Vec<String> { (0..n).map(|i| format!("V{i}")).collect() };

    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        enums: vec![
            crate::EnumDecl {
                name: "Enum1024".to_owned(),
                variants: make_variants(1024),
                span: crate::Span::zero(),
                variant_payloads: BTreeMap::new(),
            },
            crate::EnumDecl {
                name: "Enum1025".to_owned(),
                variants: make_variants(1025),
                span: crate::Span::zero(),
                variant_payloads: BTreeMap::new(),
            },
            crate::EnumDecl {
                name: "Enum64".to_owned(),
                variants: make_variants(64),
                span: crate::Span::zero(),
                variant_payloads: BTreeMap::new(),
            },
            crate::EnumDecl {
                name: "Enum65".to_owned(),
                variants: make_variants(65),
                span: crate::Span::zero(),
                variant_payloads: BTreeMap::new(),
            },
        ],
        records: vec![crate::RecordDecl {
            name: "EnumMapBoundary".to_owned(),
            fields: vec![
                crate::RecordField {
                    name: "exact_1024b_bool".to_owned(),
                    ty: Type::Generic {
                        name: "Map".to_owned(),
                        args: vec![Type::Named("Enum1024".to_owned()), Type::Bool],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "over_1025b_bool".to_owned(),
                    ty: Type::Generic {
                        name: "Map".to_owned(),
                        args: vec![Type::Named("Enum1025".to_owned()), Type::Bool],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "exact_1024b_i64".to_owned(),
                    ty: Type::Generic {
                        name: "Map".to_owned(),
                        args: vec![
                            Type::Named("Enum64".to_owned()),
                            Type::Named("ScaledI64".to_owned()),
                        ],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "over_1040b_i64".to_owned(),
                    ty: Type::Generic {
                        name: "Map".to_owned(),
                        args: vec![
                            Type::Named("Enum65".to_owned()),
                            Type::Named("ScaledI64".to_owned()),
                        ],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
            ],
            is_unit: false,
            span: crate::Span::zero(),
            methods: Vec::new(),
            invariants: Vec::new(),
        }],
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    };

    let plan = P1ProofErasurePlan::default_optimized();
    assert_eq!(plan.enum_map_max_inline_bytes, 1_024);
    assert_eq!(plan.bitset_max_bits, 256);
    assert_eq!(plan.inline_vec_max_bytes, 512);
    assert!(plan.forbid_silent_aos_to_soa);
    assert!(plan.forbid_silent_hot_cold_split);
    assert!(P1ProofErasurePlan::default().forbid_silent_aos_to_soa);
    assert!(P1ProofErasurePlan::default().forbid_silent_hot_cold_split);

    let out = emit_p1_program_to_rust0_with_ranges("d3_enum_map_bounds", &ir_program, "", &plan)
        .expect("D3 enum map boundary emission should succeed");

    // 1024 * size_of::<Option<bool>>(1B) == 1024B -> GATED_MECHANIZE
    assert!(
        out.rust_source
            .contains("pub exact_1024b_bool: [Option<bool>; 1024],")
    );
    // 1025 * 1B == 1025B > 1024B -> BTreeMap fallback
    assert!(
        out.rust_source
            .contains("pub over_1025b_bool: std::collections::BTreeMap<Enum1025, bool>,")
    );
    // 64 * size_of::<Option<ScaledI64>>(16B) == 1024B -> GATED_MECHANIZE
    assert!(
        out.rust_source
            .contains("pub exact_1024b_i64: [Option<ScaledI64>; 64],")
    );
    // 65 * 16B == 1040B > 1024B -> BTreeMap fallback
    assert!(
        out.rust_source
            .contains("pub over_1040b_i64: std::collections::BTreeMap<Enum65, ScaledI64>,")
    );
    assert_eq!(
        select_optimal_p1_type_repr("[Option<bool>; 1024]"),
        OptimalPhysicalRepr::EnumArrayMap { len: 1024 }
    );
}

#[test]
fn d3_gated_int_bitset_63_255_256_and_bounded_inline_vec_and_arena_idx() {
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        enums: Vec::new(),
        records: vec![crate::RecordDecl {
            name: "D3Node".to_owned(),
            fields: vec![
                crate::RecordField {
                    name: "bits_63".to_owned(),
                    ty: Type::Generic {
                        name: "Set".to_owned(),
                        args: vec![Type::Int],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "bits_255".to_owned(),
                    ty: Type::Generic {
                        name: "Set".to_owned(),
                        args: vec![Type::Int],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "bits_256_overflow".to_owned(),
                    ty: Type::Generic {
                        name: "Set".to_owned(),
                        args: vec![Type::Int],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "small_vec".to_owned(),
                    ty: Type::Generic {
                        name: "Vec".to_owned(),
                        args: vec![
                            Type::Named("ScaledI64".to_owned()),
                            Type::Named("16".to_owned()),
                        ],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "oversized_vec".to_owned(),
                    ty: Type::Generic {
                        name: "Vec".to_owned(),
                        args: vec![
                            Type::Named("ScaledI64".to_owned()),
                            Type::Named("32".to_owned()),
                        ],
                    },
                    span: crate::Span::zero(),
                    default: None,
                },
                crate::RecordField {
                    name: "next".to_owned(),
                    ty: Type::Named("D3Node".to_owned()),
                    span: crate::Span::zero(),
                    default: None,
                },
            ],
            is_unit: false,
            span: crate::Span::zero(),
            methods: Vec::new(),
            invariants: Vec::new(),
        }],
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    };

    let mut verified_ranges = BTreeMap::new();
    verified_ranges.insert(
        "bits_63".to_owned(),
        VerifiedRange {
            var: "bits_63".to_owned(),
            min: 0,
            max: 63,
            proof_cert_id: "wall2-bitset-64".to_owned(),
        },
    );
    verified_ranges.insert(
        "bits_255".to_owned(),
        VerifiedRange {
            var: "bits_255".to_owned(),
            min: 0,
            max: 255,
            proof_cert_id: "wall2-bitset-256".to_owned(),
        },
    );
    verified_ranges.insert(
        "bits_256_overflow".to_owned(),
        VerifiedRange {
            var: "bits_256_overflow".to_owned(),
            min: 0,
            max: 256,
            proof_cert_id: "wall2-bitset-overflow".to_owned(),
        },
    );

    let mut plan = P1ProofErasurePlan::with_verified_ranges(verified_ranges);
    plan.recursive_arena_fields
        .insert(("D3Node".to_owned(), "next".to_owned()));

    let out = emit_p1_program_to_rust0_with_ranges("d3_bitset_vec_arena", &ir_program, "", &plan)
        .expect("D3 bitset/vec/arena emission should succeed");

    assert!(out.rust_source.contains("pub bits_63: u64,"));
    assert!(out.rust_source.contains("pub bits_255: [u64; 4],"));
    assert!(
        out.rust_source
            .contains("pub bits_256_overflow: std::collections::BTreeSet<i128>,")
    );
    assert!(
        out.rust_source
            .contains("pub small_vec: BoundedInlineVec<ScaledI64, 16>,")
    );
    assert!(
        out.rust_source
            .contains("pub struct BoundedInlineVec<T, const N: usize> {")
    );
    assert!(
        out.rust_source
            .contains("pub oversized_vec: Vec<ScaledI64>,")
    );
    assert!(
        out.rust_source
            .contains("pub next: ArenaIdx<D3Node>, // Zone A arena cycle edge")
    );

    assert_eq!(
        select_optimal_p1_type_repr("BoundedInlineVec<ScaledI64, 16>"),
        OptimalPhysicalRepr::BoundedInlineVec { cap: 16 }
    );
    assert_eq!(
        select_optimal_p1_type_repr("[u64; 4]"),
        OptimalPhysicalRepr::InlineBitSet { bits: 256 }
    );
    assert_eq!(
        select_optimal_p1_type_repr("SmallBitSet64"),
        OptimalPhysicalRepr::InlineBitSet { bits: 64 }
    );
    assert_eq!(
        select_optimal_p1_type_repr("ArenaIdx<D3Node>"),
        OptimalPhysicalRepr::ArenaHandle {
            generational: false
        }
    );
    assert_eq!(
        select_optimal_p1_type_repr("GenArenaIdx<D3Node>"),
        OptimalPhysicalRepr::ArenaHandle { generational: true }
    );
}

#[test]
fn d3_no_blind_align_64_unless_explicitly_in_cache_aligned_designs() {
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        enums: Vec::new(),
        records: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: vec![crate::DesignDecl {
            name: "OrderRouter".to_owned(),
            states: vec![crate::DesignStateDecl {
                name: "seq".to_owned(),
                ty: Type::Int,
                init: 0,
                span: crate::Span::zero(),
            }],
            specs: Vec::new(),
            transitions: Vec::new(),
            span: crate::Span::zero(),
        }],
        functions: Vec::new(),
    };

    let default_plan = P1ProofErasurePlan::default_optimized();
    let default_out =
        emit_p1_program_to_rust0_with_ranges("d3_no_blind_align", &ir_program, "", &default_plan)
            .expect("default design emission should succeed");
    assert!(
        !default_out.rust_source.contains("#[repr(C, align(64))]"),
        "must not blindly emit #[repr(C, align(64))] when design is not in cache_aligned_designs"
    );

    let mut aligned_plan = P1ProofErasurePlan::default_optimized();
    aligned_plan
        .cache_aligned_designs
        .insert("OrderRouter".to_owned());
    let aligned_out =
        emit_p1_program_to_rust0_with_ranges("d3_explicit_align", &ir_program, "", &aligned_plan)
            .expect("explicitly cache-aligned design emission should succeed");
    assert!(
        aligned_out.rust_source.contains("#[repr(C, align(64))]"),
        "explicitly listed cache_aligned_designs entry must emit #[repr(C, align(64))]"
    );
}

#[test]
fn unproven_arith_with_outcome_routes_overflow_and_divzero_through_gift_failure_without_zero_or_panic()
{
    let outcome_ty = Type::Generic {
        name: "Outcome".to_owned(),
        args: vec![Type::Int, Type::Named("MathErr".to_owned())],
    };
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: vec![crate::EnumDecl {
            name: "MathErr".to_owned(),
            variants: vec!["InvalidInput".to_owned()],
            span: crate::Span::zero(),
            variant_payloads: BTreeMap::new(),
        }],
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: vec![
            crate::FnDecl {
                name: "checked_add_outcome".to_owned(),
                type_params: Vec::new(),
                params: vec![
                    crate::Param {
                        name: "a".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::Param {
                        name: "b".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                ret_ty: outcome_ty.clone(),
                effects: BTreeSet::new(),
                body: Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(Expr::If {
                        cond: Box::new(Expr::BinOp {
                            op: BinOp::Lt,
                            lhs: Box::new(Expr::Var("a".to_owned())),
                            rhs: Box::new(Expr::IntLit(0)),
                        }),
                        then_expr: Box::new(Expr::Call {
                            name: "Outcome::Fail".to_owned(),
                            args: vec![Expr::EnumVariant {
                                enum_name: "_".to_owned(),
                                variant: "InvalidInput".to_owned(),
                            }],
                        }),
                        else_expr: Box::new(Expr::Call {
                            name: "Outcome::Ok".to_owned(),
                            args: vec![Expr::BinOp {
                                op: BinOp::CheckedAdd,
                                lhs: Box::new(Expr::Var("a".to_owned())),
                                rhs: Box::new(Expr::Var("b".to_owned())),
                            }],
                        }),
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            },
            crate::FnDecl {
                name: "checked_div_and_propagate".to_owned(),
                type_params: Vec::new(),
                params: vec![
                    crate::Param {
                        name: "x".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::Param {
                        name: "y".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                ret_ty: outcome_ty,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: vec![Stmt::Let {
                        name: "sum".to_owned(),
                        ty: None,
                        value: Expr::Call {
                            name: "__try".to_owned(),
                            args: vec![Expr::Call {
                                name: "checked_add_outcome".to_owned(),
                                args: vec![
                                    Expr::Var("x".to_owned()),
                                    Expr::Var("y".to_owned()),
                                ],
                            }],
                        },
                        span: crate::Span::zero(),
                    }],
                    tail: Some(Box::new(Expr::Call {
                        name: "Outcome::Ok".to_owned(),
                        args: vec![Expr::BinOp {
                            op: BinOp::CheckedDiv,
                            lhs: Box::new(Expr::Var("sum".to_owned())),
                            rhs: Box::new(Expr::Var("y".to_owned())),
                        }],
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            },
        ],
    };

    let plan = P1ProofErasurePlan::with_verified_ranges(BTreeMap::new());
    let out = emit_p1_program_to_rust0_with_ranges("arith_failure_channel", &ir_program, "", &plan)
        .expect("unproven arithmetic inside Outcome<T, E> must emit GiftFailure channel");

    assert!(out.forbid_unsafe);
    assert!(out.rust_source.contains("pub enum GiftFault {"));
    assert!(out.rust_source.contains("Overflow,"));
    assert!(out.rust_source.contains("DivisionByZero,"));
    assert!(out.rust_source.contains("pub enum GiftFailure<E> {"));
    assert!(out.rust_source.contains("Domain(E),"));
    assert!(out.rust_source.contains("Numeric(GiftFault),"));
    assert!(
        out.rust_source
            .contains("-> Result<i128, GiftFailure<MathErr>> {")
    );
    assert!(
        out.rust_source
            .contains("Err(GiftFailure::Domain(MathErr::InvalidInput))")
    );
    assert!(
        out.rust_source
            .contains(".checked_add(b).ok_or(GiftFailure::Numeric(GiftFault::Overflow))?")
    );
    assert!(
        out.rust_source
            .contains(".checked_div(y).ok_or(GiftFailure::Numeric(GiftFault::DivisionByZero))?")
    );
    assert!(
        out.rust_source
            .contains("let sum = checked_add_outcome(x, y)?;")
    );
    // Must never return silent 0, panic, or emit From glue / #[allow(...)].
    assert!(!out.rust_source.contains("__gift_cold_arith_overflow"));
    assert!(!out.rust_source.contains("unwrap_or_else"));
    assert!(!out.rust_source.contains(".expect("));
    assert!(!out.rust_source.contains("panic!("));
    assert!(!out.rust_source.contains("impl From"));
    assert!(!out.rust_source.contains("#[allow("));
}

#[test]
fn unproven_arith_without_failure_channel_fails_closed_with_e_cgn_arith_unproven() {
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: vec![crate::FnDecl {
            name: "unproven_plain_add".to_owned(),
            type_params: Vec::new(),
            params: vec![
                crate::Param {
                    name: "a".to_owned(),
                    ty: Type::Int,
                    span: crate::Span::zero(),
                },
                crate::Param {
                    name: "b".to_owned(),
                    ty: Type::Int,
                    span: crate::Span::zero(),
                },
            ],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedAdd,
                    lhs: Box::new(Expr::Var("a".to_owned())),
                    rhs: Box::new(Expr::Var("b".to_owned())),
                })),
                span: crate::Span::zero(),
            },
            span: crate::Span::new(0, 24, 3, 1),
        }],
    };

    let plan = P1ProofErasurePlan::with_verified_ranges(BTreeMap::new());
    let errs = emit_p1_program_to_rust0_with_ranges("unproven_no_channel", &ir_program, "", &plan)
        .expect_err("unproven arithmetic without Outcome<T, E> must fail with E-CGN-ARITH-UNPROVEN");

    assert!(
        errs.iter()
            .any(|e| e.contains(ERR_E_CGN_ARITH_UNPROVEN) && e.contains("unproven_plain_add")),
        "expected E-CGN-ARITH-UNPROVEN diagnostic, got: {errs:?}"
    );
}
