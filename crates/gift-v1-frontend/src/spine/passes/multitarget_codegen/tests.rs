//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::nostd_backend::{NostdDivMode, lower_expr_nostd};
use super::*;
use crate::proof_erasure_layout::build_p1_proof_erasure_and_layout;
use crate::spine_stage5_verify::P1VerificationCertificate;
use crate::{
    BinOp, Block, DesignDecl, DesignOnDecl, DesignSpecItem, DesignStateDecl, EffectDecl, EffectOp,
    EnumDecl, Expr, FnDecl, Param, RecordDecl, RecordField, Span, Type,
};
use std::collections::BTreeMap;

const ERR_WASM_SCHEMA_DRIFT: &str = "E-WASM-SCHEMA-DRIFT";

fn sample_verified_cert() -> P1VerificationCertificate {
    P1VerificationCertificate {
        always_obligations: 2,
        keep_obligations: 1,
        never_obligations: 1,
        check_obligations: 2,
        by_evidence_links: 2,
        wall2_gfc1_tag: "GFC1-V2-P1:verified-multitarget".to_owned(),
        verified: true,
    }
}

fn sample_program() -> Program {
    Program {
        module: None,
        uses: Vec::new(),
        enums: vec![EnumDecl {
            name: "TxKind".to_owned(),
            variants: vec!["Transfer".to_owned(), "Fee".to_owned(), "Refund".to_owned()],
            variant_payloads: Vec::new(),
            span: Span::zero(),
        }],
        records: vec![RecordDecl {
            name: "LedgerEntry".to_owned(),
            fields: vec![
                RecordField {
                    name: "active".to_owned(),
                    ty: Type::Bool,
                    default: None,
                    span: Span::zero(),
                },
                RecordField {
                    name: "amount".to_owned(),
                    ty: Type::Int,
                    default: None,
                    span: Span::zero(),
                },
                RecordField {
                    name: "kind".to_owned(),
                    ty: Type::Named("TxKind".to_owned()),
                    default: None,
                    span: Span::zero(),
                },
                RecordField {
                    name: "memo".to_owned(),
                    ty: Type::Named("String".to_owned()),
                    default: None,
                    span: Span::zero(),
                },
            ],
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: Span::zero(),
        }],
        specs: Vec::new(),
        effects: vec![EffectDecl {
            name: "LedgerStore".to_owned(),
            ops: vec![
                EffectOp {
                    name: "append_entry".to_owned(),
                    params: vec![Param {
                        name: "entry".to_owned(),
                        ty: Type::Named("LedgerEntry".to_owned()),
                        span: Span::zero(),
                    }],
                    ret_ty: Type::Bool,
                    span: Span::zero(),
                },
                EffectOp {
                    name: "load_balance".to_owned(),
                    params: vec![Param {
                        name: "account_id".to_owned(),
                        ty: Type::Named("String".to_owned()),
                        span: Span::zero(),
                    }],
                    ret_ty: Type::Int,
                    span: Span::zero(),
                },
            ],
            span: Span::zero(),
        }],
        designs: vec![DesignDecl {
            name: "Vault".to_owned(),
            states: vec![
                DesignStateDecl {
                    name: "locked".to_owned(),
                    ty: Type::Bool,
                    init: 0,
                    span: Span::zero(),
                },
                DesignStateDecl {
                    name: "balance".to_owned(),
                    ty: Type::Int,
                    init: 100,
                    span: Span::zero(),
                },
            ],
            transitions: vec![DesignOnDecl {
                cmd_name: "Deposit".to_owned(),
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
                span: Span::zero(),
            }],
            specs: vec![DesignSpecItem::Must(Expr::BinOp {
                op: BinOp::Ge,
                lhs: Box::new(Expr::Var("balance".to_owned())),
                rhs: Box::new(Expr::IntLit(0)),
            })],
            span: Span::zero(),
        }],
        functions: vec![FnDecl {
            name: "add_fee".to_owned(),
            type_params: Vec::new(),
            params: vec![
                Param {
                    name: "base".to_owned(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
                Param {
                    name: "fee".to_owned(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
            ],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedAdd,
                    lhs: Box::new(Expr::Var("base".to_owned())),
                    rhs: Box::new(Expr::Var("fee".to_owned())),
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        }],
    }
}

#[test]
fn test_nostd_embedded_emits_budget_assertions_double_buf_and_step_in_place() {
    let program = sample_program();
    let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());
    let artifact = emit_p1_nostd_embedded("ledger_core", &program, &plan);

    assert_eq!(artifact.module_name, "ledger_core");
    assert_eq!(artifact.stack_budget_bytes, P1_NOSTD_STACK_BUDGET_BYTES);
    assert!(artifact.fits_stack_budget);
    assert!(artifact.estimated_stack_bytes <= P1_NOSTD_STACK_BUDGET_BYTES);
    assert!(artifact.wall2_verified);

    let src = &artifact.rust_source;
    assert!(src.contains("#![no_std]"));
    assert!(src.contains("#![forbid(unsafe_code)]"));
    assert!(src.contains("const _: () = assert!(ESTIMATED_STACK_BYTES <= MAX_STACK_BYTES);"));
    assert!(src.contains("pub struct StaticDoubleBuf<T: Copy>"));
    assert!(src.contains("pub fn step_in_place("));
    assert!(src.contains("pub struct VaultState"));
    assert!(src.contains("pub enum VaultEvent"));
    assert!(src.contains("pub fn add_fee("));
    assert!(src.contains("#[repr(transparent)]"));
    assert!(src.contains("pub struct LogicalNanos(pub u64);"));
    assert!(src.contains("pub struct DurationMillis(pub i64);"));
    assert!(src.contains("pub struct FixedDecimal(pub i64);"));
    assert!(src.contains("#[must_use]"));
    assert!(!src.contains("#[allow("));
}

#[test]
fn test_nostd_embedded_respects_zero_padding_layout_order() {
    let program = sample_program();
    let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());
    let artifact = emit_p1_nostd_embedded("ledger_core", &program, &plan);

    // In VaultState, `balance` (align 8) must precede `locked` (align 1) after layout opt.
    let vault_pos = artifact
        .rust_source
        .find("pub struct VaultState")
        .expect("VaultState struct must be emitted");
    let vault_slice = &artifact.rust_source[vault_pos..];
    let bal_pos = vault_slice
        .find("pub balance: i64")
        .expect("balance field must exist");
    let lock_pos = vault_slice
        .find("pub locked: bool")
        .expect("locked field must exist");
    assert!(
        bal_pos < lock_pos,
        "alignment-descending layout must place 8-byte `balance` before 1-byte `locked`"
    );
}

#[test]
fn test_nostd_embedded_empty_program_fallback_is_complete() {
    let empty = Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    };
    let plan = build_p1_proof_erasure_and_layout(&empty, &sample_verified_cert());
    let artifact = emit_p1_nostd_embedded("   ", &empty, &plan);

    assert_eq!(artifact.module_name, "gift_module");
    assert!(artifact.fits_stack_budget);
    assert!(artifact.rust_source.contains("pub struct GiftModuleState"));
    assert!(artifact.rust_source.contains("pub enum GiftModuleEvent"));
    assert!(artifact.rust_source.contains("Tick,"));
    assert!(artifact.rust_source.contains("pub fn step_in_place("));
}

#[test]
fn test_wasm_wit_component_emits_standard_wit_and_wasip2_host_glue() {
    let program = sample_program();
    let artifact = emit_p1_wasm_wit_component("ledger_core", &program);

    assert_eq!(artifact.wit_package, "gift:ledger-core@1.0.0");
    assert_eq!(artifact.wit_world, "ledger-core-component");
    assert_eq!(
        artifact.exported_interfaces,
        vec!["types".to_owned(), "service".to_owned()]
    );
    assert_eq!(
        artifact.imported_ports,
        vec!["port-ledger-store".to_owned()]
    );

    assert!(
        artifact
            .wit_source
            .contains("package gift:ledger-core@1.0.0;")
    );
    assert!(artifact.wit_source.contains("interface types {"));
    assert!(artifact.wit_source.contains("enum tx-kind {"));
    assert!(artifact.wit_source.contains("record ledger-entry {"));
    assert!(
        artifact
            .wit_source
            .contains("interface port-ledger-store {")
    );
    assert!(artifact.wit_source.contains("append-entry: func("));
    assert!(artifact.wit_source.contains("interface service {"));
    assert!(
        artifact
            .wit_source
            .contains("world ledger-core-component {")
    );
    assert!(artifact.wit_source.contains("import port-ledger-store;"));
    assert!(artifact.wit_source.contains("export service;"));

    assert!(artifact.rust_host_glue.contains("#![forbid(unsafe_code)]"));
    assert!(
        artifact
            .rust_host_glue
            .contains("pub trait LedgerStoreHostPort")
    );
    assert!(
        artifact
            .rust_host_glue
            .contains("pub struct LedgerCoreWasmHostBridge")
    );
    assert!(artifact.rust_host_glue.contains(ERR_WASM_SCHEMA_DRIFT));
}

#[test]
fn test_polyglot_sdks_emit_zero_drift_ts_py_go_with_shared_fingerprint() {
    let program = sample_program();
    let bundle = emit_p1_polyglot_sdks("ledger_core", &program);

    let fp_hex = format!("0x{:016x}", bundle.schema_fingerprint);
    assert_eq!(bundle.port_count, 1);
    assert_eq!(bundle.type_count, 4); // 1 record + 1 enum + 2 design types

    // TypeScript
    assert!(bundle.typescript_ts.contains(&fp_hex));
    assert!(bundle.typescript_ts.contains("export type TxKind ="));
    assert!(
        bundle
            .typescript_ts
            .contains("export function validateTxKind(")
    );
    assert!(
        bundle
            .typescript_ts
            .contains("export interface LedgerEntry {")
    );
    assert!(
        bundle
            .typescript_ts
            .contains("export function validateLedgerEntry(")
    );
    assert!(
        bundle
            .typescript_ts
            .contains("export interface LedgerStorePort {")
    );

    // Python
    assert!(bundle.python_py.contains(&fp_hex));
    assert!(bundle.python_py.contains("class TxKind(str, Enum):"));
    assert!(bundle.python_py.contains("def guard_tx_kind("));
    assert!(bundle.python_py.contains("@dataclass(frozen=True)"));
    assert!(bundle.python_py.contains("class LedgerEntry:"));
    assert!(bundle.python_py.contains("def guard_ledger_entry("));
    assert!(
        bundle
            .python_py
            .contains("class LedgerStorePort(Protocol):")
    );

    // Go
    assert!(bundle.go_go.contains(&fp_hex));
    assert!(bundle.go_go.contains("package ledgercore"));
    assert!(bundle.go_go.contains("type TxKind string"));
    assert!(bundle.go_go.contains("func (v TxKind) Validate() error"));
    assert!(bundle.go_go.contains("type LedgerEntry struct {"));
    assert!(
        bundle
            .go_go
            .contains("func (v LedgerEntry) Validate() error")
    );
    assert!(bundle.go_go.contains("type LedgerStorePort interface {"));
}

#[test]
fn test_all_backends_are_byte_for_byte_deterministic_and_share_fingerprint() {
    let program = sample_program();
    let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());

    let nostd_a = emit_p1_nostd_embedded("ledger_core", &program, &plan);
    let nostd_b = emit_p1_nostd_embedded("ledger_core", &program, &plan);
    assert_eq!(nostd_a, nostd_b);

    let wit_a = emit_p1_wasm_wit_component("ledger_core", &program);
    let wit_b = emit_p1_wasm_wit_component("ledger_core", &program);
    assert_eq!(wit_a, wit_b);

    let sdk_a = emit_p1_polyglot_sdks("ledger_core", &program);
    let sdk_b = emit_p1_polyglot_sdks("ledger_core", &program);
    assert_eq!(sdk_a, sdk_b);

    // Zero-drift fingerprint parity across all three targets.
    assert_eq!(nostd_a.schema_fingerprint, wit_a.schema_fingerprint);
    assert_eq!(wit_a.schema_fingerprint, sdk_a.schema_fingerprint);
}

#[test]
fn test_zero_todo_unimplemented_or_unsafe_in_all_generated_outputs() {
    let program = sample_program();
    let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());

    let nostd = emit_p1_nostd_embedded("ledger_core", &program, &plan);
    let wit = emit_p1_wasm_wit_component("ledger_core", &program);
    let sdks = emit_p1_polyglot_sdks("ledger_core", &program);

    let all_outputs = [
        nostd.rust_source.as_str(),
        wit.wit_source.as_str(),
        wit.rust_host_glue.as_str(),
        sdks.typescript_ts.as_str(),
        sdks.python_py.as_str(),
        sdks.go_go.as_str(),
    ];

    let forbidden_hash_map = concat!("Hash", "Map");
    let forbidden_hash_set = concat!("Hash", "Set");
    for output in all_outputs {
        assert!(
            !output.contains("todo!("),
            "emitted output must never contain todo!()"
        );
        assert!(
            !output.contains("unimplemented!("),
            "emitted output must never contain unimplemented!()"
        );
        assert!(
            !output.contains("#[allow("),
            "emitted output must never contain #[allow(...)]"
        );
        assert!(
            !output.contains(forbidden_hash_map),
            "emitted output must never contain unordered hash map"
        );
        assert!(
            !output.contains(forbidden_hash_set),
            "emitted output must never contain unordered hash set"
        );
    }

    // Only `#![forbid(unsafe_code)]` is permitted to mention `unsafe` in Rust outputs.
    let stripped_nostd = nostd.rust_source.replace("#![forbid(unsafe_code)]", "");
    let stripped_glue = wit.rust_host_glue.replace("#![forbid(unsafe_code)]", "");
    assert!(!stripped_nostd.contains("unsafe"));
    assert!(!stripped_glue.contains("unsafe"));
}

#[test]
fn test_keyword_sanitization_handles_rust2024_gen_and_polyglot_keywords() {
    let program = Program {
        module: None,
        uses: Vec::new(),
        enums: Vec::new(),
        records: vec![RecordDecl {
            name: "Payload".to_owned(),
            fields: vec![
                RecordField {
                    name: "gen".to_owned(),
                    ty: Type::Int,
                    default: None,
                    span: Span::zero(),
                },
                RecordField {
                    name: "class".to_owned(),
                    ty: Type::Bool,
                    default: None,
                    span: Span::zero(),
                },
                RecordField {
                    name: "type".to_owned(),
                    ty: Type::Generic {
                        name: "Option".to_owned(),
                        args: vec![Type::Named("String".to_owned())],
                    },
                    default: None,
                    span: Span::zero(),
                },
            ],
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: Span::zero(),
        }],
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    };
    let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());

    let nostd = emit_p1_nostd_embedded("gen", &program, &plan);
    assert!(nostd.rust_source.contains("pub gen_val: i64"));
    assert!(nostd.rust_source.contains("pub type_val: Option<[u8; 64]>"));

    let sdks = emit_p1_polyglot_sdks("type", &program);
    assert!(sdks.typescript_ts.contains("readonly class_val: boolean;"));
    assert!(
        sdks.typescript_ts
            .contains("readonly type_val: string | null;")
    );
    assert!(sdks.python_py.contains("class_val: bool"));
    assert!(sdks.go_go.contains("package typesdk"));
}

#[test]
fn test_nostd_explicit_checked_div_error_perform_dispatch_and_str_consistency() {
    let mut program = sample_program();
    program.functions.push(FnDecl {
        name: "safe_ratio".to_owned(),
        type_params: Vec::new(),
        params: vec![
            Param {
                name: "num".to_owned(),
                ty: Type::Int,
                span: Span::zero(),
            },
            Param {
                name: "den".to_owned(),
                ty: Type::Int,
                span: Span::zero(),
            },
        ],
        ret_ty: Type::Int,
        effects: BTreeSet::new(),
        body: Block {
            stmts: Vec::new(),
            tail: Some(Box::new(Expr::BinOp {
                op: BinOp::CheckedDiv,
                lhs: Box::new(Expr::Var("num".to_owned())),
                rhs: Box::new(Expr::Var("den".to_owned())),
            })),
            span: Span::zero(),
        },
        span: Span::zero(),
    });
    program.functions.push(FnDecl {
        name: "default_tag".to_owned(),
        type_params: Vec::new(),
        params: Vec::new(),
        ret_ty: Type::Named("Str".to_owned()),
        effects: BTreeSet::new(),
        body: Block {
            stmts: Vec::new(),
            tail: Some(Box::new(Expr::StrLit("vip".to_owned()))),
            span: Span::zero(),
        },
        span: Span::zero(),
    });

    let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());
    let nostd = emit_p1_nostd_embedded("ledger_core", &program, &plan);

    assert!(nostd.rust_source.contains("DivisionByZero,"));
    assert!(
        nostd
            .rust_source
            .contains("pub fn safe_ratio(num: i64, den: i64) -> Result<i64, StepError>")
    );
    assert!(
        nostd
            .rust_source
            .contains(".checked_div(den).ok_or(StepError::DivisionByZero)?")
    );
    assert!(!nostd.rust_source.contains("if _d == 0 { 0_i64 }"));
    assert!(
        nostd
            .rust_source
            .contains("pub fn default_tag() -> [u8; 64]")
    );
    assert!(nostd.rust_source.contains(r#"fixed_bytes_from_str("vip")"#));
    assert!(nostd.rust_source.contains("pub trait LedgerStorePort"));

    let perf_expr = Expr::Perform {
        effect_name: "LedgerStore".to_owned(),
        op: "load_balance".to_owned(),
        args: vec![Expr::StrLit("acct-1".to_owned())],
    };
    let lowered_perf = lower_expr_nostd(
        &perf_expr,
        "candidate",
        &BTreeMap::new(),
        false,
        NostdDivMode::StepDecision,
    );
    assert_eq!(
        lowered_perf,
        r#"<E as LedgerStorePort>::load_balance(eff, fixed_bytes_from_str("acct-1"))"#
    );
}
