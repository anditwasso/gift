// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `polyglot_bindgen`.

use gift_codegen::polyglot_bindgen::*;
use gift_ir::module::{
    ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64, TY_UNIT, UpqModule,
};
use gift_ir::upq::{TypeId, UnwindTier, ZoneTag};

fn mk_ty(id: u32, name: &str, flags: (bool, bool, bool), layout: (u32, u32, u32)) -> IrTypeInfo {
    IrTypeInfo {
        id: TypeId(id),
        name: String::from(name),
        is_copy: flags.0,
        is_linear: flags.1,
        is_secret: flags.2,
        field_count: layout.0,
        size_bytes: layout.1,
        align_bytes: layout.2,
    }
}

fn mk_fn(
    fn_def_id: u64,
    name: &str,
    params: &[TypeId],
    ret_type: TypeId,
    effects: &[u32],
    meta: (ZoneTag, bool, UnwindTier),
) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count: u32::try_from(params.len()).unwrap_or(0),
        param_types: params.to_vec(),
        ret_type,
        zone: meta.0,
        forbid_cow_clone: meta.1,
        declared_effects: effects.to_vec(),
        unwind_tier: meta.2,
    }
}

fn assert_contains_all(haystack: &str, needles: &[&str]) {
    for &needle in needles {
        assert!(
            haystack.contains(needle),
            "missing expected fragment: {needle}"
        );
    }
}

fn assert_contains_none(haystack: &str, forbidden: &[(&str, &str)]) {
    for &(needle, msg) in forbidden {
        assert!(!haystack.contains(needle), "{msg}");
    }
}

fn assert_sample_target(
    out: &str,
    comment: &str,
    expected: &[&str],
    secret_start: &str,
    secret_end: &str,
    forbidden_raw: &str,
) {
    assert!(has_balanced_delimiters(out, comment));
    assert_contains_all(out, expected);
    assert!(!out.contains("__gift_print_i64"));
    let secret_block = out
        .split(secret_start)
        .nth(1)
        .unwrap()
        .split(secret_end)
        .next()
        .unwrap();
    assert!(
        !secret_block.contains(forbidden_raw),
        "SecretToken leaked {forbidden_raw}"
    );
}

fn sample_module() -> UpqModule {
    let mut module = UpqModule::new("order_book-v2");
    module.intern_default_types();
    module
        .effect_names
        .extend([String::from("net.http"), String::from("clock.mono")]);
    module.types.extend([
        mk_ty(10, "OrderEntry", (true, false, false), (3, 24, 8)),
        mk_ty(11, "SecretToken", (false, true, true), (1, 32, 8)),
        mk_ty(12, "ZeroMarker", (true, false, false), (0, 0, 1)),
    ]);
    module.fn_sigs.extend([
        mk_fn(
            1,
            "submit_order",
            &[TypeId(10), TY_STR],
            TY_U64,
            &[0, 1],
            (ZoneTag::ZoneB, true, UnwindTier::TypedErr),
        ),
        mk_fn(
            2,
            "computeSpread",
            &[TY_F64, TY_F64],
            TY_F64,
            &[],
            (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
        ),
        mk_fn(
            3,
            "reset_book",
            &[],
            TY_UNIT,
            &[0],
            (ZoneTag::ZoneC, false, UnwindTier::HostPanic),
        ),
        mk_fn(
            99,
            "__gift_print_i64",
            &[TY_I64],
            TY_UNIT,
            &[],
            (ZoneTag::ZoneB, false, UnwindTier::NoUnwind),
        ),
    ]);
    module.contracts.extend([
        ContractDef {
            kind: String::from("invariant"),
            name: None,
            expr_src: String::from("bids.len() <= MAX_DEPTH"),
        },
        ContractDef {
            kind: String::from("requires"),
            name: Some(String::from("submit_order")),
            expr_src: String::from("arg0.byte_length == 24"),
        },
    ]);
    module
}

fn rich_schema_module() -> UpqModule {
    let mut m = UpqModule::new("payments_sdk");
    m.intern_default_types();
    m.effect_names
        .extend([String::from("ledger.write"), String::from("vault.sign")]);
    const TY_DECIMAL: TypeId = TypeId(20);
    const TY_API_SECRET: TypeId = TypeId(21);
    const TY_SIDE: TypeId = TypeId(22);
    const TY_EVENT: TypeId = TypeId(23);
    const TY_ACCOUNT: TypeId = TypeId(24);
    const TY_ALL_SECRET: TypeId = TypeId(25);
    m.types.extend([
        mk_ty(20, "Decimal", (true, false, false), (2, 16, 8)),
        mk_ty(21, "ApiSecret", (false, true, true), (1, 32, 8)),
        mk_ty(22, "OrderSide", (true, false, false), (2, 4, 4)),
        mk_ty(23, "PaymentEvent", (false, false, false), (4, 24, 8)),
        mk_ty(24, "MerchantAccount", (false, false, false), (4, 48, 8)),
        mk_ty(25, "VaultEnvelope", (false, false, false), (1, 32, 8)),
    ]);
    let field_defs: &[(TypeId, &[(&str, TypeId)])] = &[
        (
            TY_SIDE,
            &[("variant:Buy", TY_UNIT), ("variant:Sell", TY_UNIT)],
        ),
        (
            TY_EVENT,
            &[
                ("variant:Pending", TY_UNIT),
                ("variant:Settled", TY_DECIMAL),
                ("variant:Rejected", TY_STR),
                ("variant:RotatedKey", TY_API_SECRET),
            ],
        ),
        (
            TY_ACCOUNT,
            &[
                ("account_id", TY_U64),
                ("display_name", TY_STR),
                ("balance", TY_DECIMAL),
                ("signing_key", TY_API_SECRET),
            ],
        ),
        (TY_ALL_SECRET, &[("master_seed", TY_API_SECRET)]),
    ];
    for &(ty, entries) in field_defs {
        m.type_fields.insert(
            ty.raw(),
            entries.iter().map(|&(n, t)| (String::from(n), t)).collect(),
        );
    }
    m.fn_sigs.extend([
        mk_fn(
            10,
            "settle_payment",
            &[TY_ACCOUNT, TY_SIDE, TY_DECIMAL],
            TY_EVENT,
            &[0],
            (ZoneTag::ZoneB, true, UnwindTier::TypedErr),
        ),
        mk_fn(
            11,
            "quote_fee",
            &[TY_DECIMAL],
            TY_DECIMAL,
            &[],
            (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
        ),
    ]);
    m
}

#[test]
fn deterministic_output_across_all_three_targets() {
    let emitters: [fn(&UpqModule) -> String; 3] =
        [emit_typescript_dts, emit_python_typing, emit_wit_interface];
    for module in [sample_module(), rich_schema_module()] {
        for emit in emitters {
            assert_eq!(emit(&module), emit(&module));
        }
    }
}

#[test]
fn typescript_dts_contains_outcome4_records_adapter_and_exports() {
    assert_sample_target(
        &emit_typescript_dts(&sample_module()),
        "//",
        &[
            "export type Outcome4Tag = \"ok\" | \"fail\" | \"cancel\" | \"halt\";",
            "export type Outcome4<T, E = Outcome4Error> =",
            "declare const GIFT_SECRET_REDACTED: unique symbol;",
            "export interface OrderEntry {",
            "readonly rawBytes: Readonly<Uint8Array>;",
            "export interface SecretToken {",
            "readonly [GIFT_SECRET_REDACTED]: true;",
            "readonly redacted: \"<REDACTED:SECRET>\";",
            "toJSON(): never;",
            "export interface ZeroMarker {",
            "readonly zstSentinel: 0;",
            "export interface OrderBookV2HostAdapter {",
            "submitOrder(arg0: OrderEntry, arg1: string): Outcome4<bigint>;",
            "computeSpread(arg0: number, arg1: number): number;",
            "resetBook(): Outcome4<void>;",
            "export declare function submitOrder(",
            "export declare function computeSpread(",
        ],
        "export interface SecretToken {",
        "}",
        "rawBytes",
    );
}

#[test]
fn python_typing_contains_outcome4_dataclasses_protocol_and_stubs() {
    assert_sample_target(
        &emit_python_typing(&sample_module()),
        "#",
        &[
            "from __future__ import annotations",
            "Outcome4Tag = Literal[\"ok\", \"fail\", \"cancel\", \"halt\"]",
            "class Outcome4Error(TypedDict):",
            "@dataclass(frozen=True)",
            "Outcome4 = OutcomeOk[T] | OutcomeFail[E] | OutcomeCancel | OutcomeHalt",
            "class OrderEntry:",
            "@dataclass(frozen=True, repr=False, eq=False)",
            "class SecretToken:",
            "def to_public_dict(self) -> NoReturn:",
            "raise PermissionError(",
            "class ZeroMarker:",
            "zst_sentinel: int = 0",
            "class OrderBookV2HostAdapter(Protocol):",
            "def submit_order(self, arg0: OrderEntry, arg1: str) -> Outcome4[int, Outcome4Error]:",
            "def compute_spread(self, arg0: float, arg1: float) -> float:",
            "def reset_book() -> Outcome4[None, Outcome4Error]:",
        ],
        "class SecretToken:",
        "class ZeroMarker:",
        "raw_bytes",
    );
}

#[test]
fn wit_interface_contains_package_types_outcome4_records_and_world() {
    assert_sample_target(
        &emit_wit_interface(&sample_module()),
        "//",
        &[
            "package gift:order-book-v2@0.2.0;",
            "interface types {",
            "record outcome4-error {",
            "variant outcome4 {",
            "record order-entry {",
            "record secret-token {",
            "redacted-handle: u64,",
            "record zero-marker {",
            "zst-sentinel: u8,",
            "world order-book-v2-world {",
            "use types.{outcome4, order-entry, secret-token, zero-marker};",
            "export submit-order: func(arg0: order-entry, arg1: string) -> result<u64, outcome4>;",
            "export compute-spread: func(arg0: f64, arg1: f64) -> f64;",
            "export reset-book: func() -> result<_, outcome4>;",
        ],
        "record secret-token {",
        "}",
        "raw-bytes",
    );
}

#[test]
fn multi_type_schema_maps_structs_enums_decimal_and_redacts_secrets_across_ts_py_wit() {
    let m = rich_schema_module();
    type CheckedFn = fn(&UpqModule) -> Result<String, Vec<SecretRedactionViolation>>;
    let cases: &[(CheckedFn, &str, &[&str], &[(&str, &str)])] = &[
        (
            emit_typescript_dts_checked,
            "//",
            &[
                "export interface Decimal {",
                "readonly value: string;",
                "readonly scale: number;",
                "export type OrderSide = \"Buy\" | \"Sell\";",
                "export type PaymentEvent =",
                "| { readonly tag: \"Pending\" }",
                "| { readonly tag: \"Settled\"; readonly value: Decimal }",
                "| { readonly tag: \"Rejected\"; readonly value: string }",
                "| { readonly tag: \"RotatedKey\"; readonly redacted: \"<REDACTED:SECRET>\" }",
                "export interface MerchantAccount {",
                "readonly accountId: bigint;",
                "readonly displayName: string;",
                "readonly balance: Decimal;",
                "REDACTED: Secret field `signing_key` omitted from public TS/JSON DTO (fail-closed).",
                "export interface VaultEnvelope {",
                "settlePayment(arg0: MerchantAccount, arg1: OrderSide, arg2: Decimal): Outcome4<PaymentEvent>;",
                "quoteFee(arg0: Decimal): Decimal;",
            ],
            &[
                (
                    "readonly signingKey:",
                    "Secret field leaked into TS interface",
                ),
                (
                    "readonly masterSeed:",
                    "All-secret struct leaked field in TS",
                ),
                (
                    "readonly value: ApiSecret",
                    "Secret variant payload leaked in TS",
                ),
            ],
        ),
        (
            emit_python_typing_checked,
            "#",
            &[
                "from decimal import Decimal as PyDecimal",
                "from enum import Enum",
                "class DecimalDto(TypedDict):",
                "def to_decimal(self) -> PyDecimal:",
                "class OrderSide(str, Enum):",
                "BUY = \"Buy\"",
                "SELL = \"Sell\"",
                "class PaymentEventPending:",
                "class PaymentEventSettled:",
                "value: Decimal",
                "class PaymentEventRotatedKey:",
                "PaymentEvent = PaymentEventPending | PaymentEventSettled | PaymentEventRejected | PaymentEventRotatedKey",
                "class MerchantAccountDto(TypedDict):",
                "account_id: int",
                "display_name: str",
                "balance: Decimal",
                "REDACTED: Secret field `signing_key` omitted from public Python/JSON DTO (fail-closed).",
                "def to_public_dict(self) -> MerchantAccountDto:",
                "def settle_payment(self, arg0: MerchantAccount, arg1: OrderSide, arg2: Decimal) -> Outcome4[PaymentEvent, Outcome4Error]:",
                "def quote_fee(arg0: Decimal) -> Decimal:",
            ],
            &[
                (
                    "signing_key: ApiSecret",
                    "Secret field leaked into Python DTO",
                ),
                (
                    "master_seed: ApiSecret",
                    "All-secret struct leaked into Python DTO",
                ),
                (
                    "value: ApiSecret",
                    "Secret variant payload leaked in Python",
                ),
            ],
        ),
        (
            emit_wit_interface_checked,
            "//",
            &[
                "record decimal {",
                "value: string,",
                "scale: u8,",
                "enum order-side {",
                "buy,",
                "sell,",
                "variant payment-event {",
                "pending,",
                "settled(decimal),",
                "rejected(string),",
                "rotated-key(u64),",
                "record merchant-account {",
                "account-id: u64,",
                "display-name: string,",
                "balance: decimal,",
                "REDACTED: Secret field `signing_key` omitted from WIT FFI boundary (fail-closed).",
                "record vault-envelope {",
                "export settle-payment: func(arg0: merchant-account, arg1: order-side, arg2: decimal) -> result<payment-event, outcome4>;",
                "export quote-fee: func(arg0: decimal) -> decimal;",
            ],
            &[
                (
                    "signing-key: api-secret",
                    "Secret field leaked into WIT record",
                ),
                (
                    "master-seed: api-secret",
                    "All-secret struct leaked into WIT record",
                ),
                (
                    "rotated-key(api-secret)",
                    "Secret variant payload leaked into WIT",
                ),
            ],
        ),
    ];
    for &(emit, comment, expected, forbidden) in cases {
        let out = emit(&m).expect("no secret return");
        assert!(has_balanced_delimiters(&out, comment));
        assert_contains_all(&out, expected);
        assert_contains_none(&out, forbidden);
    }
}

#[test]
fn fail_closed_checked_emitters_reject_secret_returning_exports() {
    let mut m = rich_schema_module();
    m.fn_sigs.push(mk_fn(
        99,
        "export_raw_secret",
        &[],
        TypeId(21),
        &[1],
        (ZoneTag::ZoneC, false, UnwindTier::TypedErr),
    ));
    let audit = audit_polyglot_secret_boundary(&m);
    for (kind, owner) in [
        ("secret_return", "export_raw_secret"),
        ("secret_field_redacted", "MerchantAccount"),
        ("secret_variant_redacted", "PaymentEvent"),
    ] {
        assert!(audit.iter().any(|v| v.kind == kind && v.owner == owner));
    }
    assert!(emit_typescript_dts_checked(&m).is_err());
    assert!(emit_python_typing_checked(&m).is_err());
    assert!(emit_wit_interface_checked(&m).is_err());
}

#[test]
fn identifier_sanitization_handles_casing_digits_and_keywords() {
    let cases: &[(fn(&str) -> String, &[(&str, &str)])] = &[
        (
            sanitize_ts_type_ident,
            &[
                ("HTTPServer", "HttpServer"),
                ("123_order", "Gift123Order"),
                ("interface", "Interface"),
                ("", "GiftType"),
            ],
        ),
        (
            sanitize_ts_camel_ident,
            &[
                ("HTTPServer", "httpServer"),
                ("submit_order", "submitOrder"),
                ("class", "classFn"),
                ("42_run", "fn42Run"),
            ],
        ),
        (
            sanitize_py_type_ident,
            &[("order-entry", "OrderEntry"), ("None", "NoneType")],
        ),
        (
            sanitize_py_snake_ident,
            &[
                ("computeSpread", "compute_spread"),
                ("async", "async_fn"),
                ("9_lives", "fn_9_lives"),
            ],
        ),
        (
            sanitize_wit_kebab_ident,
            &[
                ("HTTPServer", "http-server"),
                ("order_2_book", "order2-book"),
                ("123_start", "g123-start"),
                ("record", "record-item"),
                ("!!!", "gift-item"),
            ],
        ),
    ];
    for &(f, pairs) in cases {
        for &(raw, expected) in pairs {
            assert_eq!(f(raw), expected);
        }
    }
}

#[test]
fn deduplicates_colliding_names_and_handles_empty_module() {
    let mut module = UpqModule::new("");
    module.intern_default_types();
    module.types.extend([
        mk_ty(20, "user_data", (true, false, false), (1, 8, 8)),
        mk_ty(21, "user-data", (true, false, false), (2, 16, 8)),
    ]);
    module.fn_sigs.extend([
        mk_fn(
            10,
            "run_step",
            &[],
            TY_BOOL,
            &[],
            (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
        ),
        mk_fn(
            11,
            "runStep",
            &[],
            TY_BOOL,
            &[],
            (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
        ),
    ]);
    let checks: &[(fn(&UpqModule) -> String, &str, &[&str])] = &[
        (
            emit_typescript_dts,
            "//",
            &[
                "export interface GiftModuleHostAdapter {",
                "export interface UserData {",
                "export interface UserDataT21 {",
                "runStep(): boolean;",
                "runStepFn11(): boolean;",
            ],
        ),
        (
            emit_python_typing,
            "#",
            &[
                "class GiftModuleHostAdapter(Protocol):",
                "class UserData:",
                "class UserDataT21:",
                "def run_step() -> bool:",
                "def run_step_11() -> bool:",
            ],
        ),
        (
            emit_wit_interface,
            "//",
            &[
                "package gift:gift-module@0.2.0;",
                "record user-data {",
                "record user-data-t21 {",
                "export run-step: func() -> bool;",
                "export run-step-f11: func() -> bool;",
            ],
        ),
    ];
    for &(emit, comment, expected) in checks {
        let out = emit(&module);
        assert!(has_balanced_delimiters(&out, comment));
        assert_contains_all(&out, expected);
    }
}

#[test]
fn delimiter_balance_checker_detects_mismatches() {
    assert!(has_balanced_delimiters(
        "export interface Foo { a: (number[]); }",
        "//"
    ));
    assert!(!has_balanced_delimiters(
        "export interface Foo { a: (number[]; }",
        "//"
    ));
    assert!(has_balanced_delimiters(
        "def f(x: int) -> None:\n    \"\"\"unclosed { ok\"\"\"\n    pass\n",
        "#"
    ));
    assert!(!has_balanced_delimiters(
        "def f(x: int -> None:\n    pass\n",
        "#"
    ));
}
