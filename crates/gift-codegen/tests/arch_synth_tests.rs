// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift_codegen::arch_synth`.

use gift_codegen::arch_synth::{
    ArchLayer, SymbolVisibility, emit_dispatch_synth, emit_macro_skeletons,
    emit_parse_dont_validate, emit_semver_evolution_guard, emit_typestate_machine,
    plan_module_topology,
};
use gift_ir::module::{IrFnSig, TY_I64, TY_UNIT, UpqModule};
use gift_ir::upq::{UnwindTier, ZoneTag};

const FORBIDDEN: &[&str] = &[
    "#[allow(",
    "#![allow(",
    "unsafe {",
    "unsafe fn",
    "unsafe impl",
    "unsafe trait",
];

fn assert_rust0_hygiene(src: &str, forbid_dyn: bool) {
    assert!(
        src.starts_with("#![forbid(unsafe_code)]"),
        "missing forbid header:\n{src}"
    );
    for bad in FORBIDDEN {
        assert!(!src.contains(bad), "forbidden `{bad}` in:\n{src}");
    }
    if forbid_dyn {
        assert!(!src.contains("dyn "), "unexpected `dyn ` in:\n{src}");
    }
    let mut stack: Vec<char> = Vec::new();
    for line in src.lines() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let (mut in_str, mut esc, mut chars) = (false, false, line.chars().peekable());
        while let Some(ch) = chars.next() {
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
                continue;
            }
            if ch == '/' && chars.peek() == Some(&'/') {
                break;
            }
            match ch {
                '"' => in_str = true,
                '(' | '[' | '{' => stack.push(ch),
                ')' | ']' | '}' => {
                    let open = match ch {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    };
                    assert_eq!(stack.pop(), Some(open), "unmatched `{ch}` in:\n{src}");
                }
                _ => {}
            }
        }
        assert!(!in_str, "unterminated string literal in:\n{src}");
    }
    assert!(stack.is_empty(), "unclosed delimiters {stack:?} in:\n{src}");
}

fn assert_snippets(src: &str, forbid_dyn: bool, must_have: &[&str], must_omit: &[&str]) {
    assert_rust0_hygiene(src, forbid_dyn);
    for n in must_have {
        assert!(src.contains(n), "missing `{n}` in:\n{src}");
    }
    for n in must_omit {
        assert!(!src.contains(n), "unexpected `{n}` in:\n{src}");
    }
}

fn make_sig(id: u64, name: &str, zone: ZoneTag) -> IrFnSig {
    IrFnSig {
        fn_def_id: id,
        name: String::from(name),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: if name == "main" { TY_UNIT } else { TY_I64 },
        zone,
        forbid_cow_clone: zone == ZoneTag::ZoneA,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

#[test]
fn test_plan_module_topology_acyclic_zones_and_visibility() {
    let mut module = UpqModule::new("OrderLedger");
    module.entry_fn_id = Some(2);
    for (id, name, zone) in [
        (4, "ffi_export_order", ZoneTag::ZoneC),
        (2, "main", ZoneTag::ZoneB),
        (1, "compute_fee", ZoneTag::ZoneA),
        (3, "_helper_round", ZoneTag::ZoneA),
        (5, "shared_hash", ZoneTag::PolyZone),
    ] {
        module.fn_sigs.push(make_sig(id, name, zone));
    }
    let plan = plan_module_topology(&module);
    assert_eq!(plan.root_module, "order_ledger");
    assert!(plan.is_acyclic);
    assert_eq!(plan.submodules.len(), 4);

    let expected: [(ArchLayer, &[&str]); 4] = [
        (ArchLayer::PolyShared, &[]),
        (ArchLayer::ZoneACore, &["poly_shared"]),
        (
            ArchLayer::ZoneBOrchestration,
            &["poly_shared", "zone_a_core"],
        ),
        (
            ArchLayer::ZoneCFfiBoundary,
            &["poly_shared", "zone_a_core", "zone_b_orchestration"],
        ),
    ];
    for (sub, (layer, deps)) in plan.submodules.iter().zip(expected) {
        assert_eq!(sub.layer, layer);
        assert_eq!(sub.allowed_deps, deps);
    }
    for h in ["zone_a_core::_helper_round", "poly_shared::shared_hash"] {
        assert!(plan.internal_helpers.contains(&String::from(h)));
    }
    for e in [
        "pub use zone_a_core::compute_fee;",
        "pub use zone_b_orchestration::main;",
        "pub use zone_c_ffi_boundary::ffi_export_order;",
    ] {
        assert!(plan.public_exports.contains(&String::from(e)));
    }
    assert_snippets(
        &plan.facade_mod_rs,
        true,
        &["pub(crate) mod poly_shared;"],
        &["pub use zone_a_core::_helper_round;"],
    );
    let sym = plan.submodules[1]
        .symbols
        .iter()
        .find(|s| s.name == "_helper_round")
        .expect("helper");
    assert_eq!(sym.visibility, SymbolVisibility::PubCrate);
    assert_eq!(sym.visibility.as_rust_keyword(), "pub(crate)");
}

#[test]
fn test_emit_parse_dont_validate_bounded_and_unbounded() {
    let bounded = emit_parse_dont_validate("TcpPort", "u16", Some(1), Some(65_535));
    assert_snippets(
        &bounded,
        true,
        &[
            "#[repr(transparent)]",
            "pub struct TcpPort(u16);",
            "pub const fn try_new(raw: u16) -> Result<Self, DomainError>",
            "if raw < 1",
            "if raw > 65535",
            "pub const fn get(self) -> u16",
            "impl core::fmt::Display for DomainError",
            "impl core::error::Error for DomainError {}",
        ],
        &[],
    );
    let unbounded = emit_parse_dont_validate("OpaqueHandle", "u64", None, None);
    assert_snippets(
        &unbounded,
        true,
        &["pub struct OpaqueHandle(u64);"],
        &["if raw <", "if raw >"],
    );
}

#[test]
fn test_emit_typestate_machine_sealed_and_step_in_place() {
    let code = emit_typestate_machine(
        "PaymentFlow",
        &["Draft", "Authorized", "Captured"],
        &[
            ("Draft", "authorize", "Authorized"),
            ("Authorized", "capture", "Captured"),
        ],
    );
    assert_snippets(
        &code,
        true,
        &[
            "use core::marker::PhantomData;",
            "mod sealed {",
            "pub trait PaymentFlowState: sealed::Sealed {}",
            "pub struct Draft;",
            "pub struct Authorized;",
            "pub struct Captured;",
            "impl PaymentFlowTransition<Authorized> for Draft {}",
            "impl PaymentFlowTransition<Captured> for Authorized {}",
            "_state: PhantomData<S>,",
            "pub const fn step_in_place<Next>(self) -> PaymentFlow<Next>",
            "pub const fn authorize(self) -> PaymentFlow<Authorized>",
            "pub const fn capture(self) -> PaymentFlow<Captured>",
        ],
        &["impl PaymentFlowTransition<Captured> for Draft {}"],
    );

    let alt = emit_typestate_machine(
        "Lease",
        &["Open", "Closed"],
        &[("Open", "Closed", "close_lease")],
    );
    assert_snippets(
        &alt,
        true,
        &[
            "impl LeaseTransition<Closed> for Open {}",
            "pub const fn close_lease(self) -> Lease<Closed>",
        ],
        &[],
    );
}

#[test]
fn test_emit_dispatch_synth_closed_vs_open_port() {
    let closed = emit_dispatch_synth("CodecStrategy", &["Json", "Cbor", "Binary"], false);
    assert_snippets(
        &closed,
        true,
        &[
            "pub enum CodecStrategy {",
            "Self::Json => 0,",
            "Self::Cbor => 1,",
            "Self::Binary => 2,",
        ],
        &["CodecStrategyPort", "PortAdapter"],
    );
    let open = emit_dispatch_synth("CodecStrategy", &["Json", "Cbor"], true);
    assert_snippets(
        &open,
        false,
        &[
            "pub trait CodecStrategyPort {",
            "pub struct CodecStrategyPortAdapter<'a> {",
            "inner: &'a dyn CodecStrategyPort,",
            "impl CodecStrategyPort for CodecStrategy {",
        ],
        &[],
    );
}

#[test]
fn test_emit_semver_evolution_guard_non_exhaustive_and_tombstones() {
    let code = emit_semver_evolution_guard(
        "AccountSnapshot",
        &[("account_id", "u64", 1), ("balance_cents", "i64", 3)],
        &[2, 7],
    );
    assert_snippets(
        &code,
        true,
        &[
            "#[non_exhaustive]",
            "pub struct AccountSnapshot {",
            "pub const ACTIVE_FIELD_TAGS: &[u32] = &[1, 3];",
            "pub const TOMBSTONE_TAGS: &[u32] = &[2, 7];",
            "pub const fn new(account_id: u64, balance_cents: i64) -> Self",
            "pub const fn account_id(&self) -> &u64",
            "pub const fn balance_cents(&self) -> &i64",
            "pub const fn is_tombstone_tag(tag: u32) -> bool",
            "GFCBOR1 active tag collides with tombstone",
        ],
        &["pub account_id:"],
    );
}

#[test]
fn test_emit_macro_skeletons_display_and_error() {
    let code = emit_macro_skeletons(
        "LedgerError",
        &[
            ("InvalidAmount", "amount must be \"positive\""),
            ("DuplicateEntry", "duplicate ledger entry"),
        ],
    );
    assert_snippets(
        &code,
        true,
        &[
            "pub enum LedgerError {",
            "Self::InvalidAmount => \"amount must be \\\"positive\\\"\",",
            "Self::DuplicateEntry => \"duplicate ledger entry\",",
            "impl core::fmt::Display for LedgerError {",
            "impl core::error::Error for LedgerError {}",
        ],
        &["macro_rules!", "proc_macro"],
    );
    let empty = emit_macro_skeletons("NeverError", &[]);
    assert_snippets(
        &empty,
        true,
        &["impl core::error::Error for NeverError {}"],
        &[],
    );
}
