// SPDX-License-Identifier: MPL-2.0
//! Ejectable Rust-0 code generation, compiler-derived range analysis,
//! and 16-rule (`R01`–`R16`) `10,000 bps` Static Quality Auditor.
//!
//! Strictly adheres to `docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`:
//! - `#![forbid(unsafe_code)]` across all generated crates and this module.
//! - Zero external crate dependencies (`std` + `gift_ir` only).
//! - Deterministic `BTreeMap` / `BTreeSet` symbol & file ordering (zero `HashMap`).
//! - Zero `#[allow(...)]` or `#![allow(...)]` suppression attributes.
//! - Checked `i128` interval arithmetic for overflow-check erasure.

/// 16-rule (`R01`–`R16`) + Zone A/B/C static quality auditor and panic/DAG verifiers.
pub mod audit;
/// Expression emission, checked `i128` overflow-erasure helpers, and SSA use/inline analysis.
pub mod emit_expr;
/// Function body lowering, structured CFG emission, and `main()` entry-point synthesis.
pub mod emit_fn;
/// Zero-heap domain type synthesis, layout classification, and scalar type mapping.
pub mod types;
/// Three-zone (`core_domain` / `app_workflow` / `host_runtime`) workspace and Zone C emitter.
pub mod workspace;

pub use audit::{
    AuditViolation, MasterpieceAuditReport, audit_rust0_for_zone, audit_rust0_masterpiece,
    check_panic_isolation_contract, verify_panic_isolation_mode, verify_three_zone_acyclic_deps,
    verify_three_zone_acyclic_deps_with_host_allowlist,
};
pub use emit_expr::{ArithOp, VerifiedRangeCert, can_erase_overflow, emit_arith_expr};
pub use workspace::{
    DEFAULT_AUDITED_HOST_CRATES, PanicIsolationMode, RustZoneProfile, ZoneCSafetyClass,
    emit_zone_c_builtin_stmt, emit_zone_c_header,
};

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::{BuiltinIntrinsic, IrFnSig, UpqModule};
use gift_ir::upq::{OpCode, UpqFunctionArena};

use emit_fn::{emit_lowered_function, emit_main_entry};
use types::{map_rust_type_named, pass5_zero_heap_types, pass7_error_ergonomics};
use workspace::{
    emit_zone_b_app_workflow, emit_zone_c_host_runtime, module_uses_slice_or_array_sum,
    pass9_crate_emitter,
};

pub(crate) const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

pub(crate) const I64_MIN_128: i128 = i64::MIN as i128;

pub(crate) const I64_MAX_128: i128 = i64::MAX as i128;

pub(super) const MUST_USE_ATTR: &str = "#[must_use = \"domain result must be handled\"]";

pub(super) const DERIVE_COPY_EQ: &str = "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]";

/// Maximum deterministic quality score in basis points (`100.00%`).
pub const MASTERPIECE_MAX_BPS: u32 = 10_000;

/// Total number of hard Clippy Pedantic & Rust-0 contract rules (`R01`–`R16`).
pub const MASTERPIECE_RULE_COUNT: u32 = 16;

/// Deterministic 3-Zone Acyclic Rust 2024 Workspace produced by [`emit_masterpiece_rust0`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EjectedWorkspace {
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct BorrowElidedSig {
    pub(super) fn_def_id: u64,
    pub(super) rust_name: String,
    pub(super) params: Vec<(String, String)>,
    pub(super) ret_ty: String,
    pub(super) is_entry: bool,
    pub(super) is_const_candidate: bool,
}

/// Executes the full 9-pass Rust-0 codegen pipeline and emits a complete,
/// compilable 3-Zone Acyclic Rust 2024 Workspace.
#[must_use]
pub fn emit_masterpiece_rust0(module: &UpqModule, certs: &[VerifiedRangeCert]) -> EjectedWorkspace {
    let (core_lib, primary_design) = emit_single_crate_with_design_name(module, certs, true);
    let app_lib = emit_zone_b_app_workflow(module, &primary_design);
    let host_main = emit_zone_c_host_runtime(module);
    debug_assert!(audit_rust0_for_zone(&core_lib, RustZoneProfile::ZoneA).is_masterpiece());
    debug_assert!(audit_rust0_for_zone(&app_lib, RustZoneProfile::ZoneB).is_masterpiece());
    debug_assert!(audit_rust0_for_zone(&host_main, RustZoneProfile::ZoneC).is_masterpiece());
    pass9_crate_emitter(core_lib, app_lib, host_main)
}

/// Emits a standalone, `#![no_std]` + `#![forbid(unsafe_code)]` Rust 2024 Zone A
/// library crate source passing all 16 rules (`10,000 bps`) of [`audit_rust0_masterpiece`].
#[must_use]
pub fn emit_single_crate_rust0(module: &UpqModule, certs: &[VerifiedRangeCert]) -> String {
    emit_single_crate_with_design_name(module, certs, false).0
}

#[must_use]
pub(super) fn module_display_name(module: &UpqModule) -> &str {
    match module.name.trim() {
        "" => "gift_domain",
        t => t,
    }
}

#[must_use]
pub(super) fn alloc_unique_name(
    used: &mut BTreeSet<String>,
    base: String,
    mut alt: impl FnMut(&str, usize) -> String,
) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    for n in 0usize.. {
        let cand = alt(&base, n);
        if used.insert(cand.clone()) {
            return cand;
        }
    }
    unreachable!()
}

#[must_use]
fn emit_single_crate_with_design_name(
    module: &UpqModule,
    certs: &[VerifiedRangeCert],
    for_workspace: bool,
) -> (String, String) {
    let mut out = String::with_capacity(8192);
    let (mod_display, emit_fused_sum) = (
        module_display_name(module),
        module_uses_slice_or_array_sum(module),
    );
    let cert_index: BTreeMap<u32, &VerifiedRangeCert> =
        certs.iter().map(|c| (c.node_id, c)).collect();

    let _ = writeln!(
        out,
        "// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception\n#![no_std]\n#![forbid(unsafe_code)]\n//! Zone A Idiomatic Rust-0 domain core generated for `{mod_display}`.\n"
    );
    pass7_error_ergonomics(&mut out);
    let (primary_design_opt, type_names) = pass5_zero_heap_types(&mut out, module, for_workspace);
    let lowered_sigs = pass1_borrow_elision(module, &type_names, emit_fused_sum);
    let fn_map: BTreeMap<u64, &BorrowElidedSig> =
        lowered_sigs.iter().map(|s| (s.fn_def_id, s)).collect();
    let mut entry_sig = None;
    for sig in &lowered_sigs {
        if sig.is_entry {
            entry_sig = Some(sig);
        }
        emit_lowered_function(
            &mut out,
            module,
            &type_names,
            sig,
            module.find_fn_by_id(sig.fn_def_id),
            &cert_index,
            &fn_map,
        );
    }
    if emit_fused_sum {
        let _ = writeln!(
            out,
            "/// Single-pass zero-allocation streaming accumulator over a borrowed slice.\n#[inline]\n{MUST_USE_ATTR}\npub fn fused_checked_sum(values: &[i64]) -> Result<i64, DomainError> {{\n    values.iter().copied().try_fold(0i64, |acc, item| {{\n        acc.checked_add(item).ok_or(DomainError::ArithmeticOverflow)\n    }})\n}}\n"
        );
    }
    let primary_design = primary_design_opt.unwrap_or_else(|| String::from("DomainDesignState"));
    if for_workspace
        || entry_sig.is_some_and(|s| s.params.is_empty() && (s.ret_ty == "i64" || s.ret_ty == "()"))
    {
        emit_main_entry(&mut out, entry_sig, &primary_design);
    }
    (normalize_whitespace(&out), primary_design)
}

fn pass1_borrow_elision(
    module: &UpqModule,
    type_names: &BTreeMap<u32, String>,
    emit_fused_sum: bool,
) -> Vec<BorrowElidedSig> {
    let mut used_names = BTreeSet::from([String::from("main_entry")]);
    if emit_fused_sum {
        used_names.insert(String::from("fused_checked_sum"));
    }
    let mut result = Vec::with_capacity(module.fn_sigs.len());
    for sig in &module.fn_sigs {
        if BuiltinIntrinsic::from_name(&sig.name).is_some() {
            continue;
        }
        let rust_name = alloc_unique_name(&mut used_names, sanitize_fn_ident(&sig.name), |b, n| {
            if n == 0 {
                format!("{b}_{}", sig.fn_def_id)
            } else {
                format!("{b}_{}_{n}", sig.fn_def_id)
            }
        });
        let mut used_params = BTreeSet::from([rust_name.clone()]);
        let params = sig
            .param_types
            .iter()
            .enumerate()
            .map(|(idx, &ty_id)| {
                let base = module
                    .param_name(sig.fn_def_id, idx)
                    .map_or_else(|| format!("p{idx}"), |r| sanitize_param_ident(r, idx));
                let pname = alloc_unique_name(&mut used_params, base, |b, n| {
                    if n == 0 {
                        format!("{b}_{idx}")
                    } else {
                        format!("{b}_{idx}_{n}")
                    }
                });
                (pname, map_rust_type_named(type_names, ty_id, false))
            })
            .collect();
        result.push(BorrowElidedSig {
            fn_def_id: sig.fn_def_id,
            rust_name,
            params,
            ret_ty: map_rust_type_named(type_names, sig.ret_type, true),
            is_entry: module.entry_fn_id == Some(sig.fn_def_id) || sig.name == "main",
            is_const_candidate: pass6_is_const_fn_candidate(
                sig,
                module.find_fn_by_id(sig.fn_def_id),
            ),
        });
    }
    result
}

fn pass6_is_const_fn_candidate(sig: &IrFnSig, arena: Option<&UpqFunctionArena>) -> bool {
    sig.declared_effects.is_empty()
        && arena.is_some_and(|a| {
            a.block_spans.len() <= 1
                && a.nodes.iter().all(|n| {
                    matches!(
                        n.opcode(),
                        Some(
                            OpCode::Nop
                                | OpCode::Param
                                | OpCode::ConstInt
                                | OpCode::ConstBool
                                | OpCode::ConstUnit
                                | OpCode::Return
                        )
                    )
                })
        })
}

#[must_use]
pub(super) fn sanitize_comment_token(raw: &str) -> String {
    let out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        String::from("cert_unnamed")
    } else {
        out
    }
}

#[must_use]
pub(super) fn normalize_whitespace(src: &str) -> String {
    let (mut out, mut prev_blank) = (String::with_capacity(src.len()), false);
    for raw in src.lines() {
        let t = raw.trim_end_matches([' ', '\t']);
        if t.is_empty() && prev_blank {
            continue;
        }
        out.push_str(t);
        out.push('\n');
        prev_blank = t.is_empty();
    }
    out
}

#[must_use]
pub(super) fn sanitize_type_ident(raw: &str) -> String {
    let (mut res, mut cap) = (String::new(), true);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            res.push(if cap { ch.to_ascii_uppercase() } else { ch });
            cap = false;
        } else {
            cap = true;
        }
    }
    if res.is_empty() {
        return String::from("GiftType");
    }
    if res.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        res.insert_str(0, "Gift");
    }
    if RUST_2024_KEYWORDS.contains(&res.as_str()) {
        res.push_str("Ty");
    }
    res
}

#[must_use]
pub(super) fn to_snake_case_ascii(raw: &str) -> String {
    let (mut res, mut prev_sep, mut prev_ld) = (String::new(), true, false);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if !res.is_empty() && !prev_sep && prev_ld {
                    res.push('_');
                }
                res.push(ch.to_ascii_lowercase());
                prev_ld = false;
            } else {
                res.push(ch);
                prev_ld = true;
            }
            prev_sep = false;
        } else if !res.is_empty() && !prev_sep {
            res.push('_');
            prev_sep = true;
            prev_ld = false;
        }
    }
    while res.ends_with('_') {
        res.pop();
    }
    res
}

#[must_use]
fn sanitize_snake_ident(
    raw: &str,
    empty: String,
    digit_pre: &str,
    kw_suf: &str,
    check_local: bool,
) -> String {
    let mut res = to_snake_case_ascii(raw);
    if res.is_empty() {
        return empty;
    }
    if res.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        res.insert_str(0, digit_pre);
    }
    let local = check_local
        && res
            .strip_prefix('v')
            .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
    if RUST_2024_KEYWORDS.contains(&res.as_str()) || local {
        res.push_str(kw_suf);
    }
    res
}

#[must_use]
fn sanitize_fn_ident(raw: &str) -> String {
    sanitize_snake_ident(raw, String::from("gift_fn"), "fn_", "_fn", false)
}

#[must_use]
pub(crate) fn sanitize_param_ident(raw: &str, idx: usize) -> String {
    sanitize_snake_ident(raw, format!("p{idx}"), "p_", "_param", true)
}

#[must_use]
pub(super) fn sanitize_field_ident(raw: &str, idx: usize) -> String {
    sanitize_snake_ident(raw, format!("field_{idx}"), "f_", "_field", false)
}

#[must_use]
pub(super) fn sanitize_local_ident(raw: &str) -> String {
    sanitize_snake_ident(raw, String::from("val"), "v_", "_val", false)
}
