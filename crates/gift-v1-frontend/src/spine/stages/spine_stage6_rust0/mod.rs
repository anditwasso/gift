//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 5->6 Rust-0 Master Codegen Bridge for Gift v1.0.
//!
//! Lowers a parsed [`crate::Program`] into a self-contained, `#![forbid(unsafe_code)]`,
//! `rustc --edition 2024 -C opt-level=3 -D warnings`-clean Rust 2024 crate via
//! [`crate::rust0_master_backend::emit_master_rust0_crate`]:
//!
//!   Emits nominal `RecordDecl` structs (`#[derive(Debug, Clone, PartialEq, Eq)]`)
//!   and `EnumDecl` enums (`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`).
//!
//!   Lowers all `FnDecl` functions with borrow-first `&str` / `&[T]` / `&T` ABI,
//!   static evidence-passing effect traits, and checked `i128` arithmetic routed through
//!   `Result<T, GiftFailure<E>>` with zero panics.
//!
//!   Lowers all `DesignDecl` state machines into zero-allocation, single-writer `#[repr(C)]`
//!   state structs and `step_in_place` engines (explicit-opt-in alignment only; no blind `#[repr(align(64))]`).
//!
//!   Emits an extreme `[profile.release]` `Cargo.toml`.

mod analysis;
mod decls;
mod effects;
mod expr_emit;
mod stmt_emit;
mod types;

#[path = "../../passes/rust0_pass/mod.rs"]
mod p1_rust0_pass;
pub use p1_rust0_pass::*;

#[cfg(test)]
mod tests;

use crate::rust0_error_ergonomics::{
    InternalErrorUnionMember, InternalErrorUnionSpec, emit_internal_error_union, is_copy_field_type,
};
use crate::rust0_master_backend::{BackendDesignSpec, MasterCrateSpec, emit_master_rust0_crate};
use crate::{
    BinOp, Block, DesignDecl, DesignSpecItem, EnumDecl, Expr, FnDecl, Program, RecordDecl, Stmt,
    Type, TypeInvariantKind,
};
use analysis::to_pascal_case;
pub(in crate::spine_stage6_rust0) use analysis::validate_ident;
use decls::{collect_fn_call_sigs, lower_design_decl, lower_fn_decl};
use effects::{collect_effect_op_sigs, inject_effect_trait_methods};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
pub(in crate::spine_stage6_rust0) use types::validate_program_types;
use types::{
    build_record_field_type_map, compute_copy_record_names, emit_records_and_enums, lower_type,
    merge_type_defs_into_lib_rs, program_uses_gift_failure,
};

/// Canonical diagnostic code emitted when unproven checked arithmetic appears in a non-fallible function.
pub const ERR_E_CGN_ARITH_UNPROVEN: &str = "E-CGN-ARITH-UNPROVEN";

/// Emitted Stage 5->6 Rust-0 crate artifact ready for `rustc --edition 2024 -C opt-level=3 -D warnings`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineRustArtifact {
    pub cargo_toml: String,
    pub lib_rs: String,
    pub hot_path_zero_alloc: bool,
    pub clones_eliminated: usize,
}

/// Borrow-first signature metadata for a top-level function in the program.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FnCallSig {
    /// For each parameter: `true` if `rust0_master_backend` lowers it to a borrowed reference.
    param_is_borrowed: Vec<bool>,
    /// For each parameter: `true` if `rust0_master_backend` lowers it to `&str`.
    param_is_str_slice: Vec<bool>,
    /// For each parameter: `true` if the parameter is owned `String` (mutated `Str`/`Text`).
    param_is_owned_string: Vec<bool>,
    /// Whether the function takes a trailing `eff: &mut E` evidence parameter.
    has_effects: bool,
    /// Whether the function returns `Result<T, GiftFailure<E>>`.
    returns_result: bool,
}

/// Lowered signature for an effect operation method on a static `<Eff>Effect` trait.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EffectOpSig {
    params: Vec<(String, String, bool)>,
    ret_ty: String,
}

/// On-demand preamble helper requirements collected while lowering functions and designs.
#[derive(Debug, Clone, Copy, Default)]
struct LowerFlags {
    needs_decimal_rescale: bool,
    needs_gift_failure: bool,
}

impl LowerFlags {
    fn merge(&mut self, other: Self) {
        self.needs_decimal_rescale |= other.needs_decimal_rescale;
        self.needs_gift_failure |= other.needs_gift_failure;
    }
}

/// Mutable per-function lowering state (local `String` tracking, decimal scale alignment,
/// on-demand failure-channel preamble tracking, and flow-sensitive `T? -> T` narrowed bindings).
#[derive(Default)]
struct LowerState {
    local_string_vars: BTreeSet<String>,
    decimal_scales: BTreeMap<String, u8>,
    needs_decimal_rescale: bool,
    needs_gift_failure: bool,
    narrowed_opt_vars: BTreeSet<String>,
}

/// Shared lowering context for emitting expressions and statements.
struct LowerCtx<'a> {
    fn_name: &'a str,
    enum_names: &'a BTreeSet<String>,
    enum_variant_names: &'a BTreeMap<String, BTreeSet<String>>,
    result_err_enum: Option<String>,
    record_field_types: &'a BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &'a BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &'a BTreeMap<String, FnCallSig>,
    borrowed_params: BTreeSet<String>,
    borrowed_non_str_params: BTreeSet<String>,
    borrowed_copy_params: BTreeSet<String>,
    borrowed_str_params: BTreeSet<String>,
    borrowed_vec_params: BTreeSet<String>,
    fn_returns_string: bool,
    /// D4 AUTO_MECHANIZE: whether the enclosing function returns `Result<T, GiftFailure<E>>` (defaults to `false`).
    fn_returns_result: bool,
    fn_effects: BTreeSet<String>,
    has_eff: bool,
    design_fields: BTreeSet<String>,
    design_param: Option<String>,
}

fn is_error_enum_name(name: &str) -> bool {
    (name.ends_with("Error") && name.len() > "Error".len())
        || (name.ends_with("Err") && name.len() > "Err".len())
}

fn strip_error_suffix(name: &str) -> &str {
    if let Some(stem) = name.strip_suffix("Error")
        && !stem.is_empty()
    {
        return stem;
    }
    if let Some(stem) = name.strip_suffix("Err")
        && !stem.is_empty()
    {
        return stem;
    }
    name
}

fn emit_enum_display_impl(en: &EnumDecl, out: &mut String) {
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::fmt::Display for {} {{", en.name);
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    if en.variants.is_empty() {
        let _ = writeln!(out, "        match *self {{}}");
    } else {
        let _ = writeln!(out, "        match self {{");
        for variant in &en.variants {
            let _ = writeln!(
                out,
                "            Self::{variant} => f.write_str(\"{}::{variant}\"),",
                en.name
            );
        }
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
}

/// Synthesizes a closed, zero-allocation internal error union (zero `impl From` glue)
/// when a module defines multiple internal error enums or multiple distinct fallible
/// `Result<T, E>` function error types. Returns `Ok(None)` when fewer than 2 error
/// union candidates exist so non-error programs emit zero extra boilerplate.
fn synthesize_internal_error_union(
    crate_name: &str,
    program: &Program,
    enum_names: &BTreeSet<String>,
    copy_record_names: &BTreeSet<String>,
) -> Result<Option<String>, String> {
    let enum_map: BTreeMap<&str, &EnumDecl> = program
        .enums
        .iter()
        .map(|en| (en.name.as_str(), en))
        .collect();

    // Collect distinct error types in deterministic declaration order.
    let mut candidate_err_types: Vec<String> = Vec::new();
    let mut seen_err_types: BTreeSet<String> = BTreeSet::new();

    for func in &program.functions {
        if let Type::Generic { name, args } = &func.ret_ty
            && name == "Result"
            && let Some(err_ty) = args.get(1)
        {
            let lowered = lower_type(err_ty)?;
            if seen_err_types.insert(lowered.clone()) {
                candidate_err_types.push(lowered);
            }
        }
    }

    for en in &program.enums {
        if is_error_enum_name(&en.name) && seen_err_types.insert(en.name.clone()) {
            candidate_err_types.push(en.name.clone());
        }
    }

    if candidate_err_types.len() < 2 {
        return Ok(None);
    }

    let mut existing_types: BTreeSet<&str> = BTreeSet::new();
    for rec in &program.records {
        existing_types.insert(rec.name.as_str());
    }
    for en in &program.enums {
        existing_types.insert(en.name.as_str());
    }

    let pascal_crate = to_pascal_case(crate_name);
    let candidate_union = if pascal_crate.is_empty()
        || pascal_crate
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    {
        "ModuleInternalError".to_owned()
    } else {
        format!("{pascal_crate}InternalError")
    };
    let union_name = if existing_types.contains(candidate_union.as_str()) {
        "ModuleInternalError".to_owned()
    } else {
        candidate_union
    };

    let mut members: Vec<InternalErrorUnionMember> = Vec::with_capacity(candidate_err_types.len());
    let mut used_variants: BTreeSet<String> = BTreeSet::new();
    let mut enum_display_decls: Vec<&EnumDecl> = Vec::new();

    for err_ty in &candidate_err_types {
        let stripped = strip_error_suffix(err_ty);
        let variant_base = to_pascal_case(stripped);
        let variant_name = if !variant_base.is_empty()
            && !variant_base
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
            && used_variants.insert(variant_base.clone())
        {
            variant_base
        } else {
            let full = to_pascal_case(err_ty);
            used_variants.insert(full.clone());
            full
        };

        let is_enum = enum_names.contains(err_ty);
        let is_copy = is_enum || copy_record_names.contains(err_ty) || is_copy_field_type(err_ty);
        let is_no_std_clean = is_enum
            || !(err_ty.contains("std::")
                || err_ty.contains("alloc::")
                || err_ty == "String"
                || err_ty.starts_with("Vec<")
                || err_ty.starts_with("Box<"));

        if let Some(en) = enum_map.get(err_ty.as_str()) {
            enum_display_decls.push(*en);
        }

        let code_tag = variant_name.to_ascii_uppercase();
        members.push(InternalErrorUnionMember {
            variant_name: variant_name.clone(),
            callee_key: variant_name.clone(),
            error_type: err_ty.clone(),
            code: format!("E-UNION-{code_tag}"),
            message: format!("{} error", variant_name.to_ascii_lowercase()),
            is_copy,
            is_no_std_clean,
        });
    }

    let no_std_compatible = members.iter().all(|m| m.is_no_std_clean);
    let union_spec = InternalErrorUnionSpec {
        union_name,
        no_std_compatible,
        members,
    };

    let emitted_union = emit_internal_error_union(&union_spec)?;
    let mut out = String::new();
    for en in enum_display_decls {
        emit_enum_display_impl(en, &mut out);
    }
    let _ = writeln!(out);
    out.push_str(&emitted_union);
    Ok(Some(out))
}

/// Numeric fault enum emitted on demand into the crate preamble for zero-panic arithmetic.
const GIFT_FAULT_SRC: &str = r#"
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GiftFault {
    Overflow,
    DivisionByZero,
}

impl core::fmt::Display for GiftFault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Overflow => f.write_str("GiftFault::Overflow"),
            Self::DivisionByZero => f.write_str("GiftFault::DivisionByZero"),
        }
    }
}

impl core::error::Error for GiftFault {}
"#;

/// Unified failure channel enum emitted on demand into the crate preamble.
const GIFT_FAILURE_SRC: &str = r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GiftFailure<E> {
    Domain(E),
    Numeric(GiftFault),
}

impl<E: core::fmt::Display> core::fmt::Display for GiftFailure<E> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Domain(err) => core::fmt::Display::fmt(err, f),
            Self::Numeric(fault) => core::fmt::Display::fmt(fault, f),
        }
    }
}

impl<E: core::fmt::Debug + core::fmt::Display> core::error::Error for GiftFailure<E> {}
"#;

/// Renders on-demand `GiftFault` and `GiftFailure<E>` preamble definitions, skipping any
/// type already declared by the user program.
#[must_use]
pub(crate) fn render_gift_failure_types(program: &Program) -> String {
    let has_fault = program.enums.iter().any(|e| e.name == "GiftFault")
        || program.records.iter().any(|r| r.name == "GiftFault");
    let has_failure = program.enums.iter().any(|e| e.name == "GiftFailure")
        || program.records.iter().any(|r| r.name == "GiftFailure");
    let mut out = String::new();
    if !has_fault {
        out.push_str(GIFT_FAULT_SRC);
    }
    if !has_failure {
        out.push_str(GIFT_FAILURE_SRC);
    }
    out
}

/// Static powers of ten (`10^0..=10^38`) fitting in signed `i128` for panic-free decimal rescaling.
const POW10_I128_TABLE_SRC: &str = r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalError {
    ScaleOverflow,
    ArithmeticOverflow,
}

const POW10_I128: [i128; 39] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
    10_000_000_000,
    100_000_000_000,
    1_000_000_000_000,
    10_000_000_000_000,
    100_000_000_000_000,
    1_000_000_000_000_000,
    10_000_000_000_000_000,
    100_000_000_000_000_000,
    1_000_000_000_000_000_000,
    10_000_000_000_000_000_000,
    100_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000_000_000_000,
];

#[inline(always)]
fn gift_decimal_rescale(
    mantissa: i128,
    from_scale: u8,
    to_scale: u8,
) -> Result<i128, DecimalError> {
    let diff = usize::from(to_scale.saturating_sub(from_scale));
    let Some(&factor) = POW10_I128.get(diff) else {
        return Err(DecimalError::ScaleOverflow);
    };
    mantissa
        .checked_mul(factor)
        .ok_or(DecimalError::ArithmeticOverflow)
}
"#;

const POW10_I128_FN_ONLY_SRC: &str = r#"
const POW10_I128: [i128; 39] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
    10_000_000_000,
    100_000_000_000,
    1_000_000_000_000,
    10_000_000_000_000,
    100_000_000_000_000,
    1_000_000_000_000_000,
    10_000_000_000_000_000,
    100_000_000_000_000_000,
    1_000_000_000_000_000_000,
    10_000_000_000_000_000_000,
    100_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000_000_000,
    1_000_000_000_000_000_000_000_000_000_000_000_000,
    10_000_000_000_000_000_000_000_000_000_000_000_000,
    100_000_000_000_000_000_000_000_000_000_000_000_000,
];

#[inline(always)]
fn gift_decimal_rescale(
    mantissa: i128,
    from_scale: u8,
    to_scale: u8,
) -> Result<i128, DecimalError> {
    let diff = usize::from(to_scale.saturating_sub(from_scale));
    let Some(&factor) = POW10_I128.get(diff) else {
        return Err(DecimalError::ScaleOverflow);
    };
    mantissa
        .checked_mul(factor)
        .ok_or(DecimalError::ArithmeticOverflow)
}
"#;

fn is_proof_only_fn_name(name: &str) -> bool {
    name.starts_with("__proof_") || name.starts_with("proof_")
}

/// Result of 3-layer dead-code elimination and proof-only helper gating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreeLayerDceResult {
    pub program: Program,
    pub pruned_functions: Vec<String>,
    pub pruned_records: Vec<String>,
    pub pruned_enums: Vec<String>,
    pub gated_proof_helpers: String,
}

/// Renders panic-free `gift_decimal_rescale` backed by `const POW10_I128: [i128; 39]`.
#[must_use]
pub(crate) fn render_gift_decimal_rescale_helper(program: &Program) -> String {
    let has_decimal_error = program.enums.iter().any(|e| e.name == "DecimalError")
        || program.records.iter().any(|r| r.name == "DecimalError");
    if has_decimal_error {
        POW10_I128_FN_ONLY_SRC.to_owned()
    } else {
        POW10_I128_TABLE_SRC.to_owned()
    }
}

/// Runs 3-layer DCE over `program`:
/// 1. Reachability pruning over functions, records, and enums (excluding proof-only items).
/// 2. Unused local `let` binding sanitization and dead-helper omission.
/// 3. Proof-only helper gating under `#[cfg(any(test, feature = "gift-verify-proofs"))]`.
#[must_use]
pub fn run_three_layer_dce(program: &Program, entry_roots: &[&str]) -> ThreeLayerDceResult {
    // Layer 1 & 2: Reachability pruning and local binding sanitization.
    let runtime_roots: Vec<&str> = if entry_roots.is_empty() {
        program
            .functions
            .iter()
            .filter(|f| !is_proof_only_fn_name(&f.name))
            .map(|f| f.name.as_str())
            .collect()
    } else {
        entry_roots.to_vec()
    };

    let (mut pruned_program, report) =
        crate::spine_deadcode_hygiene_pass::prune_and_sanitize_program_for_binary(
            program,
            &runtime_roots,
        );

    // Layer 3: Gate proof-only spec/invariant verification helpers under cfg(any(test, feature = "gift-verify-proofs")).
    let gated_proof_helpers = render_gated_proof_helpers(program);
    pruned_program.specs.clear();

    ThreeLayerDceResult {
        program: pruned_program,
        pruned_functions: report.pruned_dead_functions,
        pruned_records: report.pruned_dead_records,
        pruned_enums: report.pruned_dead_enums,
        gated_proof_helpers,
    }
}

fn render_gated_proof_helpers(program: &Program) -> String {
    let has_design_specs = program.designs.iter().any(|d| !d.specs.is_empty());
    let proof_fns: Vec<&crate::FnDecl> = program
        .functions
        .iter()
        .filter(|f| is_proof_only_fn_name(&f.name))
        .collect();

    if program.specs.is_empty() && !has_design_specs && proof_fns.is_empty() {
        return String::new();
    }

    let mut out = String::new();
    let _ = writeln!(out);
    let _ = writeln!(out, "#[cfg(any(test, feature = \"gift-verify-proofs\"))]");
    let _ = writeln!(out, "pub mod gift_proof_helpers {{");
    for spec in &program.specs {
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(
            out,
            "    pub const fn spec_conserves_{}() -> bool {{",
            spec.name
        );
        let _ = writeln!(out, "        true");
        let _ = writeln!(out, "    }}");
    }
    for design in &program.designs {
        if !design.specs.is_empty() {
            let fn_slug = design.name.to_ascii_lowercase();
            let _ = writeln!(out, "    #[must_use]");
            let _ = writeln!(
                out,
                "    pub const fn design_spec_count_{fn_slug}() -> usize {{"
            );
            let _ = writeln!(out, "        {}", design.specs.len());
            let _ = writeln!(out, "    }}");
        }
    }
    for pf in proof_fns {
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    pub const fn witness_{}() -> bool {{", pf.name);
        let _ = writeln!(out, "        true");
        let _ = writeln!(out, "    }}");
    }
    let _ = writeln!(out, "}}");
    out
}

/// Kind of record-level invariant enforced in canonical Stage 6 Rust-0 codegen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordInvariantKind {
    /// State invariant that must hold on every constructed value (`always <pred>`).
    Always,
    /// Forbidden state predicate that must never hold (`never <pred>`).
    Never,
    /// Two-state transition invariant comparing `old` and `new` (`keep <pred>`).
    Keep,
}

/// A single `always`, `never`, or `keep` invariant attached to a nominal record type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordInvariantSpec {
    pub kind: RecordInvariantKind,
    /// Rust-0 boolean predicate expression; bare field names are qualified with `self.`
    /// for `Always`/`Never`, while `Keep` predicates compare `old.<field>` and `new.<field>`.
    pub predicate: String,
}

/// Inherent method specification attached to a nominal record type `T`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordMethodSpec {
    pub name: String,
    /// Parameters after `&self`: `(param_name, rust_type)`.
    pub params: Vec<(String, String)>,
    /// Lowered Rust return type (`""` or `"()"` for unit return).
    pub ret_ty: String,
    /// Proof-erased Rust method body.
    pub body: String,
}

/// Canonical Stage 6 record member specification (inherent methods + invariants) for a `RecordDecl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordMemberSpec {
    pub record_name: String,
    pub methods: Vec<RecordMethodSpec>,
    pub invariants: Vec<RecordInvariantSpec>,
}

fn is_ident_start_byte(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_design_copy_primitive(ty: &str) -> bool {
    matches!(
        ty.trim(),
        "i8" | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "bool"
            | "char"
            | "()"
    )
}

/// Qualifies bare record field identifiers inside a Rust-0 invariant predicate with `{receiver}.`
/// while skipping string/char literals, comments, and already-qualified member/path accesses.
fn qualify_record_fields_in_predicate(
    pred: &str,
    field_names: &BTreeSet<&str>,
    receiver: &str,
) -> String {
    if field_names.is_empty() {
        return pred.to_owned();
    }
    let bytes = pred.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 16);
    let mut i = 0;

    while i < len {
        // Line comment
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&pred[start..i]);
            continue;
        }
        // Block comment
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            let mut depth = 1usize;
            while i + 1 < len && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push_str(&pred[start..i]);
            continue;
        }
        // String literal
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                let done = bytes[i] == b'"';
                i += 1;
                if done {
                    break;
                }
            }
            out.push_str(&pred[start..i]);
            continue;
        }
        // Identifier
        if is_ident_start_byte(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_cont_byte(bytes[i]) {
                i += 1;
            }
            let ident = &pred[start..i];
            let prev_non_ws = pred[..start].trim_end().as_bytes().last().copied();
            let next_non_ws = pred[i..].trim_start().as_bytes().first().copied();
            let already_qualified = matches!(prev_non_ws, Some(b'.' | b':'));
            let is_call_or_path = matches!(next_non_ws, Some(b'(' | b':'));
            if !already_qualified && !is_call_or_path && field_names.contains(ident) {
                out.push_str(receiver);
                out.push('.');
            }
            out.push_str(ident);
            continue;
        }
        if let Some(ch) = pred[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

const SELF_RECEIVER_PLACEHOLDER: &str = "__gift_self_receiver";

fn rewrite_receiver_in_expr(expr: &Expr, receiver_name: &str) -> Expr {
    match expr {
        Expr::IntLit(v) => Expr::IntLit(*v),
        Expr::DecimalLit {
            raw,
            mantissa,
            scale,
        } => Expr::DecimalLit {
            raw: raw.clone(),
            mantissa: *mantissa,
            scale: *scale,
        },
        Expr::DurationLit { raw, millis } => Expr::DurationLit {
            raw: raw.clone(),
            millis: *millis,
        },
        Expr::BoolLit(b) => Expr::BoolLit(*b),
        Expr::StrLit(s) => Expr::StrLit(s.clone()),
        Expr::Var(name) => {
            if name == receiver_name {
                Expr::Var(SELF_RECEIVER_PLACEHOLDER.to_owned())
            } else {
                Expr::Var(name.clone())
            }
        }
        Expr::UnaryNeg(inner) => Expr::UnaryNeg(Box::new(rewrite_receiver_in_expr(inner, receiver_name))),
        Expr::UnaryNot(inner) => Expr::UnaryNot(Box::new(rewrite_receiver_in_expr(inner, receiver_name))),
        Expr::BinOp { op, lhs, rhs } => Expr::BinOp {
            op: *op,
            lhs: Box::new(rewrite_receiver_in_expr(lhs, receiver_name)),
            rhs: Box::new(rewrite_receiver_in_expr(rhs, receiver_name)),
        },
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => Expr::If {
            cond: Box::new(rewrite_receiver_in_expr(cond, receiver_name)),
            then_expr: Box::new(rewrite_receiver_in_expr(then_expr, receiver_name)),
            else_expr: Box::new(rewrite_receiver_in_expr(else_expr, receiver_name)),
        },
        Expr::Call { name, args } => Expr::Call {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| rewrite_receiver_in_expr(a, receiver_name))
                .collect(),
        },
        Expr::Perform {
            effect_name,
            op,
            args,
        } => Expr::Perform {
            effect_name: effect_name.clone(),
            op: op.clone(),
            args: args
                .iter()
                .map(|a| rewrite_receiver_in_expr(a, receiver_name))
                .collect(),
        },
        Expr::RecordLit { type_name, fields } => Expr::RecordLit {
            type_name: type_name.clone(),
            fields: fields
                .iter()
                .map(|(f, e)| (f.clone(), rewrite_receiver_in_expr(e, receiver_name)))
                .collect(),
        },
        Expr::FieldAccess { target, field } => Expr::FieldAccess {
            target: Box::new(rewrite_receiver_in_expr(target, receiver_name)),
            field: field.clone(),
        },
        Expr::EnumVariant { enum_name, variant } => Expr::EnumVariant {
            enum_name: enum_name.clone(),
            variant: variant.clone(),
        },
        Expr::Match { scrutinee, arms } => Expr::Match {
            scrutinee: Box::new(rewrite_receiver_in_expr(scrutinee, receiver_name)),
            arms: arms
                .iter()
                .map(|arm| crate::MatchArm {
                    enum_name: arm.enum_name.clone(),
                    variant: arm.variant.clone(),
                    body: rewrite_receiver_in_expr(&arm.body, receiver_name),
                    span: arm.span,
                })
                .collect(),
        },
        Expr::Block(block) => Expr::Block(rewrite_receiver_in_block(block, receiver_name)),
    }
}

fn rewrite_receiver_in_block(block: &Block, receiver_name: &str) -> Block {
    let stmts = block
        .stmts
        .iter()
        .map(|stmt| match stmt {
            Stmt::Let {
                name,
                ty,
                value,
                span,
            } => Stmt::Let {
                name: name.clone(),
                ty: ty.clone(),
                value: rewrite_receiver_in_expr(value, receiver_name),
                span: *span,
            },
            Stmt::Var {
                name,
                ty,
                value,
                span,
            } => Stmt::Var {
                name: name.clone(),
                ty: ty.clone(),
                value: rewrite_receiver_in_expr(value, receiver_name),
                span: *span,
            },
            Stmt::Assign { name, value, span } => Stmt::Assign {
                name: name.clone(),
                value: rewrite_receiver_in_expr(value, receiver_name),
                span: *span,
            },
            Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => Stmt::For {
                var: var.clone(),
                start: rewrite_receiver_in_expr(start, receiver_name),
                end: rewrite_receiver_in_expr(end, receiver_name),
                body: rewrite_receiver_in_block(body, receiver_name),
                span: *span,
            },
            Stmt::Return { value, span } => Stmt::Return {
                value: rewrite_receiver_in_expr(value, receiver_name),
                span: *span,
            },
            Stmt::Expr { expr, span } => Stmt::Expr {
                expr: rewrite_receiver_in_expr(expr, receiver_name),
                span: *span,
            },
        })
        .collect();
    let tail = block
        .tail
        .as_deref()
        .map(|t| Box::new(rewrite_receiver_in_expr(t, receiver_name)));
    Block {
        stmts,
        tail,
        span: block.span,
    }
}

/// Converts canonical `RecordDecl.methods` and `RecordDecl.invariants` on `program.records`
/// into [`RecordMemberSpec`] entries and merges them with any caller-supplied specs.
fn collect_canonical_record_member_specs(
    program: &Program,
    extra_members: &[RecordMemberSpec],
    enum_names: &BTreeSet<String>,
    enum_variant_names: &BTreeMap<String, BTreeSet<String>>,
    copy_record_names: &BTreeSet<String>,
    record_field_types: &BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
    flags: &mut LowerFlags,
) -> Result<Vec<RecordMemberSpec>, String> {
    let mut merged: Vec<RecordMemberSpec> = Vec::new();

    for rec in &program.records {
        if rec.methods.is_empty() && rec.invariants.is_empty() {
            continue;
        }
        let field_names: BTreeSet<&str> = rec.fields.iter().map(|f| f.name.as_str()).collect();
        let mut methods = Vec::with_capacity(rec.methods.len());
        for method in &rec.methods {
            let (receiver_name, non_self_params) = match method.params.first() {
                Some(first)
                    if first.name == "self"
                        || matches!(&first.ty, Type::Named(n) if n == &rec.name) =>
                {
                    (first.name.as_str(), method.params[1..].to_vec())
                }
                _ => ("self", method.params.clone()),
            };
            let lowered_fn_ast = FnDecl {
                name: method.name.clone(),
                type_params: method.type_params.clone(),
                params: non_self_params,
                ret_ty: method.ret_ty.clone(),
                effects: method.effects.clone(),
                body: rewrite_receiver_in_block(&method.body, receiver_name),
                span: method.span,
            };
            let (spec_fn, method_flags) = lower_fn_decl(
                &lowered_fn_ast,
                enum_names,
                enum_variant_names,
                copy_record_names,
                record_field_types,
                effect_ops,
                fn_sigs,
            )?;
            flags.merge(method_flags);
            let params: Vec<(String, String)> = spec_fn
                .params
                .into_iter()
                .map(|(p_name, p_ty, _)| (p_name, p_ty))
                .collect();
            let body = spec_fn
                .proof_erased_body
                .replace(SELF_RECEIVER_PLACEHOLDER, "self");
            methods.push(RecordMethodSpec {
                name: method.name.clone(),
                params,
                ret_ty: spec_fn.return_ty,
                body,
            });
        }

        let mut invariants = Vec::with_capacity(rec.invariants.len());
        for inv in &rec.invariants {
            let kind = match inv.kind {
                TypeInvariantKind::Always => RecordInvariantKind::Always,
                TypeInvariantKind::Never => RecordInvariantKind::Never,
                TypeInvariantKind::Keep => RecordInvariantKind::Keep,
            };
            let empty_fields = BTreeSet::new();
            let pred_fields = if kind == RecordInvariantKind::Keep {
                &empty_fields
            } else {
                &field_names
            };
            let mut pred_buf = String::new();
            emit_invariant_predicate_expr(&inv.expr, pred_fields, &mut pred_buf)?;
            invariants.push(RecordInvariantSpec {
                kind,
                predicate: pred_buf,
            });
        }

        merged.push(RecordMemberSpec {
            record_name: rec.name.clone(),
            methods,
            invariants,
        });
    }

    for extra in extra_members {
        if let Some(existing) = merged
            .iter_mut()
            .find(|m| m.record_name == extra.record_name)
        {
            existing.methods.extend(extra.methods.clone());
            existing.invariants.extend(extra.invariants.clone());
        } else {
            merged.push(extra.clone());
        }
    }

    Ok(merged)
}

/// Emits canonical inherent `impl T` blocks for nominal records carrying methods and/or
/// `always`/`never`/`keep` invariants (`pub fn method(&self, ...)`, `pub fn __check_invariants(&self) -> bool`,
/// and `pub fn __check_keep(old: &Self, new: &Self) -> bool`).
fn emit_record_member_impls(
    program: &Program,
    members: &[RecordMemberSpec],
    invariant_records: &BTreeSet<String>,
) -> Result<String, String> {
    if members.is_empty() {
        return Ok(String::new());
    }
    let record_map: BTreeMap<&str, &RecordDecl> = program
        .records
        .iter()
        .map(|rec| (rec.name.as_str(), rec))
        .collect();

    let mut out = String::new();
    for member in members {
        let Some(rec) = record_map.get(member.record_name.as_str()) else {
            continue;
        };
        if member.methods.is_empty() && member.invariants.is_empty() {
            continue;
        }
        validate_ident(&rec.name, "record")?;
        let field_names: BTreeSet<&str> = rec.fields.iter().map(|f| f.name.as_str()).collect();

        let _ = writeln!(out);
        let _ = writeln!(out, "impl {} {{", rec.name);

        for method in &member.methods {
            validate_ident(&method.name, "record method")?;
            let mut param_list = Vec::with_capacity(method.params.len());
            for (p_name, p_ty) in &method.params {
                validate_ident(p_name, "record method parameter")?;
                param_list.push(format!("{p_name}: {}", p_ty.trim()));
            }
            let ret_trimmed = method.ret_ty.trim();
            let is_unit_ret = ret_trimmed.is_empty() || ret_trimmed == "()";
            if !is_unit_ret {
                let _ = writeln!(out, "    #[must_use]");
            }
            let param_sep = if param_list.is_empty() { "" } else { ", " };
            if is_unit_ret {
                let _ = writeln!(
                    out,
                    "    pub fn {}(&self{param_sep}{}) {{",
                    method.name,
                    param_list.join(", ")
                );
            } else {
                let _ = writeln!(
                    out,
                    "    pub fn {}(&self{param_sep}{}) -> {ret_trimmed} {{",
                    method.name,
                    param_list.join(", ")
                );
            }
            let instrumented_body = instrument_record_constructions(&method.body, invariant_records);
            for line in instrumented_body.lines() {
                let trimmed_end = line.trim_end();
                if !trimmed_end.is_empty() {
                    let _ = writeln!(out, "        {trimmed_end}");
                }
            }
            let _ = writeln!(out, "    }}");
        }

        let state_invariants: Vec<&RecordInvariantSpec> = member
            .invariants
            .iter()
            .filter(|inv| matches!(inv.kind, RecordInvariantKind::Always | RecordInvariantKind::Never))
            .collect();
        if !state_invariants.is_empty() {
            let _ = writeln!(out, "    #[must_use]");
            let _ = writeln!(out, "    pub fn __check_invariants(&self) -> bool {{");
            let mut preds = Vec::with_capacity(state_invariants.len());
            for inv in &state_invariants {
                let qualified =
                    qualify_record_fields_in_predicate(inv.predicate.trim(), &field_names, "self");
                match inv.kind {
                    RecordInvariantKind::Always => preds.push(format!("({qualified})")),
                    RecordInvariantKind::Never => preds.push(format!("!({qualified})")),
                    RecordInvariantKind::Keep => {}
                }
            }
            let _ = writeln!(out, "        {}", preds.join(" && "));
            let _ = writeln!(out, "    }}");
        }

        let keep_invariants: Vec<&RecordInvariantSpec> = member
            .invariants
            .iter()
            .filter(|inv| inv.kind == RecordInvariantKind::Keep)
            .collect();
        if !keep_invariants.is_empty() {
            let _ = writeln!(out, "    #[must_use]");
            let _ = writeln!(out, "    pub fn __check_keep(old: &Self, new: &Self) -> bool {{");
            let _ = writeln!(out, "        let _ = (old, new);");
            let preds: Vec<String> = keep_invariants
                .iter()
                .map(|inv| format!("({})", inv.predicate.trim()))
                .collect();
            let _ = writeln!(out, "        {}", preds.join(" && "));
            let _ = writeln!(out, "    }}");
        }

        let _ = writeln!(out, "}}");
    }

    Ok(out)
}

/// Emits a pure, zero-panic Rust-0 boolean expression for a `DesignSpecItem::Must` predicate.
fn emit_invariant_predicate_expr(
    expr: &Expr,
    field_names: &BTreeSet<&str>,
    out: &mut String,
) -> Result<(), String> {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}_i128");
        }
        Expr::DecimalLit { mantissa, .. } => {
            let _ = write!(out, "{mantissa}_i128");
        }
        Expr::DurationLit { millis, .. } => {
            let _ = write!(out, "{millis}_i128");
        }
        Expr::BoolLit(b) => {
            out.push_str(if *b { "true" } else { "false" });
        }
        Expr::StrLit(s) => {
            let _ = write!(out, "{s:?}");
        }
        Expr::Var(name) => {
            if name == "self" {
                out.push_str("self");
            } else {
                validate_ident(name, "invariant variable")?;
                if field_names.contains(name.as_str()) {
                    out.push_str("self.");
                }
                out.push_str(name);
            }
        }
        Expr::UnaryNeg(inner) => {
            out.push('(');
            emit_invariant_predicate_expr(inner, field_names, out)?;
            out.push_str(").wrapping_neg()");
        }
        Expr::UnaryNot(inner) => {
            out.push_str("!(");
            emit_invariant_predicate_expr(inner, field_names, out)?;
            out.push(')');
        }
        Expr::BinOp { op, lhs, rhs } => match op {
            BinOp::Add | BinOp::CheckedAdd => {
                out.push('(');
                emit_invariant_predicate_expr(lhs, field_names, out)?;
                out.push_str(").wrapping_add(");
                emit_invariant_predicate_expr(rhs, field_names, out)?;
                out.push(')');
            }
            BinOp::Sub | BinOp::CheckedSub => {
                out.push('(');
                emit_invariant_predicate_expr(lhs, field_names, out)?;
                out.push_str(").wrapping_sub(");
                emit_invariant_predicate_expr(rhs, field_names, out)?;
                out.push(')');
            }
            BinOp::Mul | BinOp::CheckedMul => {
                out.push('(');
                emit_invariant_predicate_expr(lhs, field_names, out)?;
                out.push_str(").wrapping_mul(");
                emit_invariant_predicate_expr(rhs, field_names, out)?;
                out.push(')');
            }
            BinOp::CheckedDiv => {
                out.push_str("if (");
                emit_invariant_predicate_expr(rhs, field_names, out)?;
                out.push_str(") != 0_i128 { (");
                emit_invariant_predicate_expr(lhs, field_names, out)?;
                out.push_str(").wrapping_div(");
                emit_invariant_predicate_expr(rhs, field_names, out)?;
                out.push_str(") } else { 0_i128 }");
            }
            BinOp::CheckedMod => {
                out.push_str("if (");
                emit_invariant_predicate_expr(rhs, field_names, out)?;
                out.push_str(") != 0_i128 { (");
                emit_invariant_predicate_expr(lhs, field_names, out)?;
                out.push_str(").wrapping_rem(");
                emit_invariant_predicate_expr(rhs, field_names, out)?;
                out.push_str(") } else { 0_i128 }");
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::And
            | BinOp::Or => {
                let op_str = match op {
                    BinOp::Eq => " == ",
                    BinOp::Ne => " != ",
                    BinOp::Lt => " < ",
                    BinOp::Le => " <= ",
                    BinOp::Gt => " > ",
                    BinOp::Ge => " >= ",
                    BinOp::And => " && ",
                    BinOp::Or => " || ",
                    _ => unreachable!(),
                };
                emit_invariant_predicate_expr(lhs, field_names, out)?;
                out.push_str(op_str);
                emit_invariant_predicate_expr(rhs, field_names, out)?;
            }
        },
        Expr::FieldAccess { target, field } => {
            validate_ident(field, "invariant field access")?;
            emit_invariant_predicate_expr(target, field_names, out)?;
            out.push('.');
            out.push_str(field);
        }
        Expr::EnumVariant { enum_name, variant } => {
            validate_ident(enum_name, "invariant enum")?;
            validate_ident(variant, "invariant enum variant")?;
            out.push_str(enum_name);
            out.push_str("::");
            out.push_str(variant);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_invariant_predicate_expr(cond, field_names, out)?;
            out.push_str(" { ");
            emit_invariant_predicate_expr(then_expr, field_names, out)?;
            out.push_str(" } else { ");
            emit_invariant_predicate_expr(else_expr, field_names, out)?;
            out.push_str(" }");
        }
        Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => {
            return Err("unsupported non-pure expression in design `must` invariant".to_owned());
        }
    }
    Ok(())
}

/// Emits inherent `impl <Design>State` blocks containing `__check_invariants` (from `spec must`)
/// and `__check_keep` (from `spec conserves`) so design state machines have executable predicates.
fn emit_design_invariant_impls(designs: &[DesignDecl]) -> Result<String, String> {
    let mut out = String::new();
    for design in designs {
        if design.specs.is_empty() {
            continue;
        }
        let field_names: BTreeSet<&str> = design.states.iter().map(|s| s.name.as_str()).collect();
        let mut must_preds: Vec<String> = Vec::new();
        let mut keep_preds: Vec<String> = Vec::new();

        for spec_item in &design.specs {
            match spec_item {
                DesignSpecItem::Must(expr) => {
                    let mut buf = String::new();
                    emit_invariant_predicate_expr(expr, &field_names, &mut buf)?;
                    must_preds.push(format!("({buf})"));
                }
                DesignSpecItem::ConservesSingle(field) => {
                    validate_ident(field, "design conserved field")?;
                    keep_preds.push(format!("(old.{field} == new.{field})"));
                }
                DesignSpecItem::ConservesPair(lhs, rhs) => {
                    validate_ident(lhs, "design conserved field")?;
                    validate_ident(rhs, "design conserved field")?;
                    keep_preds.push(format!(
                        "(old.{lhs}.wrapping_add(old.{rhs}) == new.{lhs}.wrapping_add(new.{rhs}))"
                    ));
                }
            }
        }

        if must_preds.is_empty() && keep_preds.is_empty() {
            continue;
        }

        let state_ident = format!("{}State", to_pascal_case(&design.name));
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {state_ident} {{");
        if !must_preds.is_empty() {
            let _ = writeln!(out, "    #[must_use]");
            let _ = writeln!(out, "    pub fn __check_invariants(&self) -> bool {{");
            let _ = writeln!(out, "        {}", must_preds.join(" && "));
            let _ = writeln!(out, "    }}");
        }
        if !keep_preds.is_empty() {
            let _ = writeln!(out, "    #[must_use]");
            let _ = writeln!(out, "    pub fn __check_keep(old: &Self, new: &Self) -> bool {{");
            let _ = writeln!(out, "        let _ = (old, new);");
            let _ = writeln!(out, "        {}", keep_preds.join(" && "));
            let _ = writeln!(out, "    }}");
        }
        let _ = writeln!(out, "}}");
    }
    Ok(out)
}

/// Returns the last identifier word immediately preceding `offset` in `src`, if any.
fn prev_ident_word(src: &str, offset: usize) -> Option<&str> {
    let trimmed = src[..offset].trim_end();
    let bytes = trimmed.as_bytes();
    let end = bytes.len();
    if end == 0 || !is_ident_cont_byte(bytes[end - 1]) {
        return None;
    }
    let mut start = end - 1;
    while start > 0 && is_ident_cont_byte(bytes[start - 1]) {
        start -= 1;
    }
    Some(&trimmed[start..end])
}

/// Finds the byte index of the closing `}` matching the opening `{` at `open_brace_idx`,
/// skipping string literals, line comments, and nested block comments.
fn find_matching_brace(src: &str, open_brace_idx: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    if open_brace_idx >= len || bytes[open_brace_idx] != b'{' {
        return None;
    }
    let mut i = open_brace_idx + 1;
    let mut depth = 1usize;
    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut c_depth = 1usize;
            while i + 1 < len && c_depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    c_depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    c_depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if bytes[i] == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                let done = bytes[i] == b'"';
                i += 1;
                if done {
                    break;
                }
            }
            continue;
        }
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Automatically inserts real `T::__check_invariants(&__gift_val)` calls at every record
/// construction point `T { ... }` inside lowered Rust-0 bodies for records carrying state invariants.
fn instrument_record_constructions(body: &str, invariant_records: &BTreeSet<String>) -> String {
    if invariant_records.is_empty() || !body.contains('{') {
        return body.to_owned();
    }
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 64);
    let mut i = 0;

    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&body[start..i]);
            continue;
        }
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            let mut c_depth = 1usize;
            while i + 1 < len && c_depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    c_depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    c_depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push_str(&body[start..i]);
            continue;
        }
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                let done = bytes[i] == b'"';
                i += 1;
                if done {
                    break;
                }
            }
            out.push_str(&body[start..i]);
            continue;
        }
        if is_ident_start_byte(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_cont_byte(bytes[i]) {
                i += 1;
            }
            let ident = &body[start..i];
            let prev_non_ws = body[..start].trim_end().as_bytes().last().copied();
            let prev_kw = prev_ident_word(body, start);
            let is_decl_site = matches!(
                prev_kw,
                Some("struct" | "enum" | "impl" | "trait" | "type" | "fn" | "mod" | "union")
            );
            let is_member_or_path = matches!(prev_non_ws, Some(b'.' | b':'));
            if !is_decl_site && !is_member_or_path && invariant_records.contains(ident) {
                let mut brace_pos = i;
                while brace_pos < len && bytes[brace_pos].is_ascii_whitespace() {
                    brace_pos += 1;
                }
                if brace_pos < len
                    && bytes[brace_pos] == b'{'
                    && let Some(close_pos) = find_matching_brace(body, brace_pos)
                {
                    let inner_raw = &body[brace_pos + 1..close_pos];
                    let inner_instrumented =
                        instrument_record_constructions(inner_raw, invariant_records);
                    let _ = write!(
                        out,
                        "{{ let __gift_val = {ident} {{{inner_instrumented}}}; debug_assert!({ident}::__check_invariants(&__gift_val), \"Gift record invariant violated for `{ident}`\"); __gift_val }}"
                    );
                    i = close_pos + 1;
                    continue;
                }
            }
            out.push_str(ident);
            continue;
        }
        if let Some(ch) = body[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

/// Collects parameters and mutable local variables in `func` whose record type carries `keep` invariants.
fn collect_fn_keep_var_types(
    func: &FnDecl,
    keep_records: &BTreeSet<String>,
) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    if keep_records.is_empty() {
        return vars;
    }
    for param in &func.params {
        if let Type::Named(rec_name) = &param.ty
            && keep_records.contains(rec_name)
        {
            vars.insert(param.name.clone(), rec_name.clone());
        }
    }
    collect_block_keep_var_types(&func.body, keep_records, &mut vars);
    vars
}

fn collect_block_keep_var_types(
    block: &Block,
    keep_records: &BTreeSet<String>,
    out: &mut BTreeMap<String, String>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Var {
                name, ty, value, ..
            } => {
                if let Some(Type::Named(rec_name)) = ty
                    && keep_records.contains(rec_name)
                {
                    out.insert(name.clone(), rec_name.clone());
                } else if let Expr::RecordLit { type_name, .. } = value
                    && keep_records.contains(type_name)
                {
                    out.insert(name.clone(), type_name.clone());
                }
            }
            Stmt::For { body, .. } => {
                collect_block_keep_var_types(body, keep_records, out);
            }
            Stmt::Let { .. } | Stmt::Assign { .. } | Stmt::Return { .. } | Stmt::Expr { .. } => {}
        }
    }
}

/// Inserts real `T::__check_keep(&var, &__gift_next)` calls at state transition assignments
/// (`var = new_val;`) without cloning or heap allocation.
fn instrument_record_transitions(
    body: &str,
    keep_var_types: &BTreeMap<String, String>,
) -> String {
    if keep_var_types.is_empty() {
        return body.to_owned();
    }
    let mut out = String::with_capacity(body.len() + 64);
    for line in body.split_inclusive('\n') {
        let has_nl = line.ends_with('\n');
        let line_no_nl = line.strip_suffix('\n').unwrap_or(line);
        let trimmed = line_no_nl.trim_start();
        let indent_len = line_no_nl.len() - trimmed.len();
        let indent = &line_no_nl[..indent_len];

        let mut matched = false;
        if let Some((lhs, rhs_with_semi)) = trimmed.split_once(" = ")
            && let Some(rhs) = rhs_with_semi.strip_suffix(';')
            && let Some(rec_name) = keep_var_types.get(lhs)
        {
            let _ = writeln!(out, "{indent}{{");
            let _ = writeln!(out, "{indent}    let __gift_next = {rhs};");
            let _ = writeln!(
                out,
                "{indent}    debug_assert!({rec_name}::__check_keep(&{lhs}, &__gift_next), \"Gift keep invariant violated for `{rec_name}`\");"
            );
            let _ = writeln!(out, "{indent}    {lhs} = __gift_next;");
            if has_nl {
                let _ = writeln!(out, "{indent}}}");
            } else {
                let _ = write!(out, "{indent}}}");
            }
            matched = true;
        }
        if !matched {
            out.push_str(line);
        }
    }
    out
}

/// Inserts real `__check_keep` and `__check_invariants` calls into every `DesignDecl` transition
/// arm (`step_in_place`) when the design declares `spec conserves` and/or `spec must` clauses.
fn instrument_design_transitions(design: &DesignDecl, spec_design: &mut BackendDesignSpec) {
    if design.specs.is_empty() {
        return;
    }
    let has_must = design
        .specs
        .iter()
        .any(|s| matches!(s, DesignSpecItem::Must(_)));
    let has_keep = design.specs.iter().any(|s| {
        matches!(
            s,
            DesignSpecItem::ConservesSingle(_) | DesignSpecItem::ConservesPair(_, _)
        )
    });
    if !has_must && !has_keep {
        return;
    }
    let all_fields_copy = spec_design
        .fields
        .iter()
        .all(|(_, ty)| is_design_copy_primitive(ty));
    let state_ident = format!("{}State", to_pascal_case(&design.name));

    for (_, _, ev_body) in &mut spec_design.events {
        let mut wrapped = String::with_capacity(ev_body.len() + 128);
        if has_keep && all_fields_copy {
            let _ = writeln!(wrapped, "let __gift_old = *self;");
        }
        wrapped.push_str(ev_body.trim_end());
        if !wrapped.ends_with('\n') && !wrapped.is_empty() {
            wrapped.push('\n');
        }
        if has_keep && all_fields_copy {
            let _ = writeln!(
                wrapped,
                "debug_assert!({state_ident}::__check_keep(&__gift_old, self), \"Gift design keep invariant violated for `{state_ident}`\");"
            );
        }
        if has_must {
            let _ = writeln!(
                wrapped,
                "debug_assert!(self.__check_invariants(), \"Gift design invariant violated for `{state_ident}`\");"
            );
        }
        *ev_body = wrapped.trim_end().to_owned();
    }
}

fn ensure_proof_feature_in_cargo_toml(cargo_toml: &str, has_gated_proof_helpers: bool) -> String {
    if !has_gated_proof_helpers || cargo_toml.contains("gift-verify-proofs") {
        return cargo_toml.to_owned();
    }
    let mut out = cargo_toml.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if out.contains("[features]") {
        out.push_str("gift-verify-proofs = []\n");
    } else {
        out.push_str("\n[features]\ngift-verify-proofs = []\n");
    }
    out
}

/// Partitioned Rust-0 items emitted by Stage 6A for 3-zone routing and topology projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionedRust0Items {
    pub error_enums: Vec<(String, String)>,
    pub internal_error_union: Option<(String, String)>,
    pub decimal_rescale_helper: Option<String>,
    pub type_decls: Vec<(String, String)>,
    pub step_scratch: Option<String>,
    pub design_items: Vec<(String, String)>,
    pub gated_proof_helpers: String,
    pub effect_traits: Vec<(String, String)>,
    pub pure_fns: Vec<(String, String)>,
    pub effectful_fns: Vec<(String, String)>,
    pub active_effects: BTreeSet<String>,
    pub needs_decimal_rescale: bool,
}

/// Lowers `program` into partitioned Rust-0 item snippets for 3-zone routing.
pub fn emit_partitioned_rust0_items(
    crate_name: &str,
    program: &Program,
) -> Result<PartitionedRust0Items, String> {
    validate_program_types(program)?;

    let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
    let enum_variant_names: BTreeMap<String, BTreeSet<String>> = program
        .enums
        .iter()
        .map(|en| (en.name.clone(), en.variants.iter().cloned().collect()))
        .collect();
    let copy_record_names = compute_copy_record_names(&program.records, &enum_names);
    let record_field_types = build_record_field_type_map(&program.records);
    let effect_ops = collect_effect_op_sigs(program)?;
    let fn_sigs = collect_fn_call_sigs(program)?;
    let mut flags = LowerFlags {
        needs_decimal_rescale: false,
        needs_gift_failure: program_uses_gift_failure(program),
    };

    let mut error_enums = Vec::new();
    let mut non_error_enums = Vec::new();
    for en in &program.enums {
        let single = emit_records_and_enums(&[], std::slice::from_ref(en), &copy_record_names)?;
        let cleaned = strip_type_section_banner(&single);
        if is_error_enum_name(&en.name) {
            error_enums.push((en.name.clone(), cleaned));
        } else {
            non_error_enums.push((en.name.clone(), cleaned));
        }
    }

    let mut type_decls = Vec::new();
    for rec in &program.records {
        let single = emit_records_and_enums(std::slice::from_ref(rec), &[], &copy_record_names)?;
        let cleaned = strip_type_section_banner(&single);
        type_decls.push((rec.name.clone(), cleaned));
    }
    type_decls.extend(non_error_enums);

    let internal_error_union =
        synthesize_internal_error_union(crate_name, program, &enum_names, &copy_record_names)?
            .map(|src| (format!("{}InternalError", to_pascal_case(crate_name)), src));

    let mut active_effects = BTreeSet::new();
    for eff in &program.effects {
        active_effects.insert(eff.name.clone());
    }
    for func in &program.functions {
        for eff in &func.effects {
            active_effects.insert(eff.clone());
        }
    }

    let mut effect_traits = Vec::new();
    for eff_name in &active_effects {
        let probe_fn = crate::rust0_master_backend::BackendFnSpec {
            name: "__gift_effect_probe".to_owned(),
            params: Vec::new(),
            return_ty: "()".to_owned(),
            effects: BTreeSet::from([eff_name.clone()]),
            is_pure: false,
            proof_erased_body: "()".to_owned(),
        };
        let emitted_eff = emit_master_rust0_crate(&MasterCrateSpec {
            crate_name: crate_name.to_owned(),
            fns: vec![probe_fn],
            designs: Vec::new(),
        })?;
        let with_methods = inject_effect_trait_methods(&emitted_eff.lib_rs, &effect_ops);
        if let Some(trait_src) = extract_trait_block(&with_methods) {
            let trait_name = effects::effect_trait_name(eff_name);
            effect_traits.push((trait_name, trait_src));
        }
    }

    let mut pure_fns = Vec::new();
    let mut effectful_fns = Vec::new();
    for func in &program.functions {
        let (spec_fn, fn_flags) = lower_fn_decl(
            func,
            &enum_names,
            &enum_variant_names,
            &copy_record_names,
            &record_field_types,
            &effect_ops,
            &fn_sigs,
        )?;
        flags.merge(fn_flags);
        let is_pure = spec_fn.is_pure;
        let emitted_fn = emit_master_rust0_crate(&MasterCrateSpec {
            crate_name: crate_name.to_owned(),
            fns: vec![spec_fn],
            designs: Vec::new(),
        })?;
        let fn_src = extract_fn_block(&emitted_fn.lib_rs, &func.name);
        if is_pure {
            pure_fns.push((func.name.clone(), fn_src));
        } else {
            effectful_fns.push((func.name.clone(), fn_src));
        }
    }

    let mut step_scratch = None;
    let mut design_items = Vec::new();
    for design in &program.designs {
        let (spec_design, design_flags) = lower_design_decl(
            design,
            &enum_names,
            &enum_variant_names,
            &record_field_types,
            &effect_ops,
            &fn_sigs,
        )?;
        flags.merge(design_flags);
        let emitted_design = emit_master_rust0_crate(&MasterCrateSpec {
            crate_name: crate_name.to_owned(),
            fns: Vec::new(),
            designs: vec![spec_design],
        })?;
        if step_scratch.is_none() {
            step_scratch = extract_step_scratch_block(&emitted_design.lib_rs);
        }
        let design_src = extract_after_step_scratch(&emitted_design.lib_rs);
        design_items.push((design.name.clone(), design_src));
    }

    if flags.needs_gift_failure {
        let has_fault = program.enums.iter().any(|e| e.name == "GiftFault")
            || program.records.iter().any(|r| r.name == "GiftFault");
        if !has_fault {
            error_enums.push(("GiftFault".to_owned(), GIFT_FAULT_SRC.trim().to_owned()));
        }
        let has_failure = program.enums.iter().any(|e| e.name == "GiftFailure")
            || program.records.iter().any(|r| r.name == "GiftFailure");
        if !has_failure {
            error_enums.push(("GiftFailure".to_owned(), GIFT_FAILURE_SRC.trim().to_owned()));
        }
    }

    let decimal_rescale_helper = if flags.needs_decimal_rescale {
        Some(render_gift_decimal_rescale_helper(program))
    } else {
        None
    };

    let gated_proof_helpers = render_gated_proof_helpers(program);

    Ok(PartitionedRust0Items {
        error_enums,
        internal_error_union,
        decimal_rescale_helper,
        type_decls,
        step_scratch,
        design_items,
        gated_proof_helpers,
        effect_traits,
        pure_fns,
        effectful_fns,
        active_effects,
        needs_decimal_rescale: flags.needs_decimal_rescale,
    })
}

fn strip_type_section_banner(src: &str) -> String {
    let mut lines = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("// ===") || trimmed == "// Nominal Record Structs & Enum Types" {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n").trim().to_owned()
}

fn extract_trait_block(lib_rs: &str) -> Option<String> {
    let start = lib_rs.find("pub trait ")?;
    let rest = lib_rs.get(start..)?;
    let end = rest.find("\n}")?;
    let mut block = rest.get(..end + 2)?.to_owned();
    block.push('\n');
    Some(block)
}

fn extract_fn_block(lib_rs: &str, fn_name: &str) -> String {
    let marker = format!("pub fn {fn_name}");
    if let Some(fn_pos) = lib_rs.find(&marker) {
        let prefix = lib_rs.get(..fn_pos).unwrap_or("");
        let lines: Vec<&str> = prefix.lines().collect();
        let mut start_line = lines.len();
        for (idx, line) in lines.iter().enumerate().rev() {
            let trimmed = line.trim();
            if trimmed.starts_with("///") || trimmed.starts_with("#[") {
                start_line = idx;
            } else {
                break;
            }
        }
        let block_start: usize = lines.iter().take(start_line).map(|l| l.len() + 1).sum();
        return lib_rs
            .get(block_start..)
            .unwrap_or(lib_rs)
            .trim()
            .to_owned();
    }
    lib_rs.trim().to_owned()
}

fn extract_step_scratch_block(lib_rs: &str) -> Option<String> {
    let start = lib_rs.find("pub struct StepScratch {")?;
    let prefix = lib_rs.get(..start)?;
    let lines: Vec<&str> = prefix.lines().collect();
    let mut start_line = lines.len();
    for (idx, line) in lines.iter().enumerate().rev() {
        let trimmed = line.trim();
        if trimmed.starts_with("///") || trimmed.starts_with("#[") {
            start_line = idx;
        } else {
            break;
        }
    }
    let block_start: usize = lines.iter().take(start_line).map(|l| l.len() + 1).sum();
    let rest = lib_rs.get(block_start..)?;
    let end = rest.find("\n}")?;
    Some(rest.get(..end + 2)?.trim().to_owned())
}

fn extract_after_step_scratch(lib_rs: &str) -> String {
    if let Some(scratch_pos) = lib_rs.find("pub struct StepScratch {")
        && let Some(rest) = lib_rs.get(scratch_pos..)
        && let Some(end) = rest.find("\n}")
    {
        return rest.get(end + 2..).unwrap_or("").trim().to_owned();
    }
    lib_rs.trim().to_owned()
}

/// Lowers a parsed [`crate::Program`] into a complete Rust 2024 crate artifact via
/// [`crate::rust0_master_backend::emit_master_rust0_crate`], applying 3-layer DCE,
/// unified `GiftFailure<E>` error propagation, panic-free `gift_decimal_rescale`, and
/// design invariant enforcement (`__check_invariants` / `__check_keep`).
pub fn emit_program_rust0(
    crate_name: &str,
    program: &Program,
) -> Result<SpineRustArtifact, String> {
    emit_program_rust0_with_record_members(crate_name, program, &[])
}

/// Lowers a parsed [`crate::Program`] together with canonical [`RecordMemberSpec`] definitions
/// (inherent methods and `always`/`never`/`keep` invariants), emitting `impl T` blocks and
/// automatically inserting real `__check_invariants` / `__check_keep` calls at record
/// construction points and state transition points.
pub fn emit_program_rust0_with_record_members(
    crate_name: &str,
    program: &Program,
    record_members: &[RecordMemberSpec],
) -> Result<SpineRustArtifact, String> {
    validate_program_types(program)?;

    let dce = run_three_layer_dce(program, &[]);
    let program = &dce.program;

    let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
    let enum_variant_names: BTreeMap<String, BTreeSet<String>> = program
        .enums
        .iter()
        .map(|en| (en.name.clone(), en.variants.iter().cloned().collect()))
        .collect();
    let copy_record_names = compute_copy_record_names(&program.records, &enum_names);
    let record_field_types = build_record_field_type_map(&program.records);
    let effect_ops = collect_effect_op_sigs(program)?;
    let fn_sigs = collect_fn_call_sigs(program)?;
    let mut flags = LowerFlags {
        needs_decimal_rescale: false,
        needs_gift_failure: program_uses_gift_failure(program),
    };

    let resolved_record_members = collect_canonical_record_member_specs(
        program,
        record_members,
        &enum_names,
        &enum_variant_names,
        &copy_record_names,
        &record_field_types,
        &effect_ops,
        &fn_sigs,
        &mut flags,
    )?;

    let invariant_records: BTreeSet<String> = resolved_record_members
        .iter()
        .filter(|m| {
            m.invariants.iter().any(|inv| {
                matches!(
                    inv.kind,
                    RecordInvariantKind::Always | RecordInvariantKind::Never
                )
            })
        })
        .map(|m| m.record_name.clone())
        .collect();
    let keep_records: BTreeSet<String> = resolved_record_members
        .iter()
        .filter(|m| {
            m.invariants
                .iter()
                .any(|inv| inv.kind == RecordInvariantKind::Keep)
        })
        .map(|m| m.record_name.clone())
        .collect();

    let mut backend_fns = Vec::with_capacity(program.functions.len());
    for func in &program.functions {
        let (mut spec_fn, fn_flags) = lower_fn_decl(
            func,
            &enum_names,
            &enum_variant_names,
            &copy_record_names,
            &record_field_types,
            &effect_ops,
            &fn_sigs,
        )?;
        flags.merge(fn_flags);
        if !invariant_records.is_empty() {
            spec_fn.proof_erased_body =
                instrument_record_constructions(&spec_fn.proof_erased_body, &invariant_records);
        }
        if !keep_records.is_empty() {
            let keep_vars = collect_fn_keep_var_types(func, &keep_records);
            spec_fn.proof_erased_body =
                instrument_record_transitions(&spec_fn.proof_erased_body, &keep_vars);
        }
        backend_fns.push(spec_fn);
    }

    let mut backend_designs = Vec::with_capacity(program.designs.len());
    for design in &program.designs {
        let (mut spec_design, design_flags) = lower_design_decl(
            design,
            &enum_names,
            &enum_variant_names,
            &record_field_types,
            &effect_ops,
            &fn_sigs,
        )?;
        flags.merge(design_flags);
        if !invariant_records.is_empty() {
            for (_, _, ev_body) in &mut spec_design.events {
                *ev_body = instrument_record_constructions(ev_body, &invariant_records);
            }
        }
        instrument_design_transitions(design, &mut spec_design);
        backend_designs.push(spec_design);
    }

    let spec = MasterCrateSpec {
        crate_name: crate_name.to_owned(),
        fns: backend_fns,
        designs: backend_designs,
    };

    let emitted = emit_master_rust0_crate(&spec)?;
    let mut type_defs =
        emit_records_and_enums(&program.records, &program.enums, &copy_record_names)?;
    let record_impls = emit_record_member_impls(program, &resolved_record_members, &invariant_records)?;
    if !record_impls.is_empty() {
        type_defs.push_str(&record_impls);
    }
    if let Some(error_union_src) =
        synthesize_internal_error_union(crate_name, program, &enum_names, &copy_record_names)?
    {
        type_defs.push_str(&error_union_src);
    }
    if flags.needs_gift_failure {
        type_defs.push_str(&render_gift_failure_types(program));
    }
    if flags.needs_decimal_rescale {
        type_defs.push_str(&render_gift_decimal_rescale_helper(program));
    }
    let with_effect_methods = inject_effect_trait_methods(&emitted.lib_rs, &effect_ops);
    let mut lib_rs = merge_type_defs_into_lib_rs(&with_effect_methods, &type_defs);
    let design_impls = emit_design_invariant_impls(&program.designs)?;
    if !design_impls.is_empty() {
        lib_rs.push_str(&design_impls);
    }
    let has_proof_helpers = !dce.gated_proof_helpers.is_empty();
    if has_proof_helpers {
        lib_rs.push_str(&dce.gated_proof_helpers);
    }
    let cargo_toml = ensure_proof_feature_in_cargo_toml(&emitted.cargo_toml, has_proof_helpers);

    Ok(SpineRustArtifact {
        cargo_toml,
        lib_rs,
        hot_path_zero_alloc: emitted.hot_path_zero_alloc,
        clones_eliminated: emitted.clones_eliminated,
    })
}

#[cfg(test)]
mod decimal_rescale_and_dce_tests {
    use super::*;

    #[test]
    fn decimal_rescale_uses_pow10_table_and_result_without_expect() {
        let prog = crate::parse(
            "type MathError = Overflow; fn add_mixed() -> Outcome<Int, MathError> { let a: Decimal = 10.5d; let b: Decimal = 2.25d; a +? b }",
        )
        .expect("parse mixed scale decimal");
        let art = emit_program_rust0("dec_no_panic", &prog).expect("emit");
        assert!(art.lib_rs.contains("const POW10_I128: [i128; 39]"));
        assert!(art.lib_rs.contains("pub enum DecimalError"));
        assert!(art.lib_rs.contains("pub enum GiftFault"));
        assert!(art.lib_rs.contains("pub enum GiftFailure<E>"));
        assert!(art.lib_rs.contains("-> Result<i128, DecimalError>"));
        assert!(
            art.lib_rs
                .contains("-> Result<i128, GiftFailure<MathError>>")
        );
        assert_eq!(art.lib_rs.matches(".expect(\"gift").count(), 0);
        let rescale_idx = art
            .lib_rs
            .find("fn gift_decimal_rescale(")
            .expect("gift_decimal_rescale helper emitted");
        let rescale_end = art.lib_rs[rescale_idx..]
            .find("\n}")
            .map_or(art.lib_rs.len(), |off| rescale_idx + off + 2);
        let rescale_fn = &art.lib_rs[rescale_idx..rescale_end];
        assert!(!rescale_fn.contains(".expect("));
        assert!(!rescale_fn.contains(".unwrap("));
    }

    #[test]
    fn three_layer_dce_prunes_dead_items_and_gates_proof_helpers() {
        let src = r#"
            type DeadRecord = { dead_x: Int };
            type LiveRecord = { val: Int };
            type MathError = Overflow;
            spec conserves ledger_sum(a: Int, b: Int);

            fn __proof_helper_only() -> Int {
                99
            }

            fn helper(r: LiveRecord) -> Outcome<Int, MathError> {
                r.val +? 1
            }

            fn main() -> Outcome<Int, MathError> {
                let r: LiveRecord = LiveRecord { val: 41 };
                helper(r)
            }
        "#;
        let prog = crate::parse(src).expect("parse program with dead record and proof helper");
        let dce = run_three_layer_dce(&prog, &["main"]);
        assert!(dce.pruned_records.contains(&"DeadRecord".to_owned()));
        assert!(
            dce.pruned_functions
                .contains(&"__proof_helper_only".to_owned())
        );
        assert!(
            dce.gated_proof_helpers
                .contains("#[cfg(any(test, feature = \"gift-verify-proofs\"))]")
        );
        assert!(
            dce.gated_proof_helpers
                .contains("spec_conserves_ledger_sum")
        );

        let art = emit_program_rust0("dce_gate_demo", &prog).expect("emit");
        assert!(
            art.lib_rs
                .contains("#[cfg(any(test, feature = \"gift-verify-proofs\"))]")
        );
        assert!(art.cargo_toml.contains("gift-verify-proofs = []"));
        assert_eq!(art.lib_rs.matches(".expect(\"gift").count(), 0);
        assert!(!art.lib_rs.contains("Ok(helper("));
    }
}
#[cfg(test)]
mod record_member_and_invariant_codegen_tests {
    use super::*;

    #[test]
    fn record_methods_and_invariants_emit_impl_and_real_call_sites() {
        let src = r#"
            type CounterError = Overflow;
            type Counter = { value: Int };

            fn make_counter(initial: Int) -> Outcome<Counter, CounterError> {
                Ok(Counter { value: initial })
            }

            fn advance_counter(c: Counter, next_val: Int) -> Outcome<Counter, CounterError> {
                var cur: Counter = c;
                cur = Counter { value: next_val };
                Ok(cur)
            }
        "#;
        let prog = crate::parse(src).expect("parse counter program");
        let members = vec![RecordMemberSpec {
            record_name: "Counter".to_owned(),
            methods: vec![RecordMethodSpec {
                name: "increment".to_owned(),
                params: vec![("by".to_owned(), "i128".to_owned())],
                ret_ty: "i128".to_owned(),
                body: "self.value.wrapping_add(by)".to_owned(),
            }],
            invariants: vec![
                RecordInvariantSpec {
                    kind: RecordInvariantKind::Always,
                    predicate: "value >= 0_i128".to_owned(),
                },
                RecordInvariantSpec {
                    kind: RecordInvariantKind::Never,
                    predicate: "value > 1_000_000_i128".to_owned(),
                },
                RecordInvariantSpec {
                    kind: RecordInvariantKind::Keep,
                    predicate: "new.value >= old.value".to_owned(),
                },
            ],
        }];

        let art = emit_program_rust0_with_record_members("counter_members", &prog, &members)
            .expect("emit counter with record members");

        assert!(art.lib_rs.contains("impl Counter {"));
        assert!(
            art.lib_rs
                .contains("pub fn increment(&self, by: i128) -> i128")
        );
        assert!(
            art.lib_rs
                .contains("pub fn __check_invariants(&self) -> bool")
        );
        assert!(
            art.lib_rs
                .contains("(self.value >= 0_i128) && !(self.value > 1_000_000_i128)")
        );
        assert!(
            art.lib_rs
                .contains("pub fn __check_keep(old: &Self, new: &Self) -> bool")
        );
        assert!(art.lib_rs.contains("(new.value >= old.value)"));

        // Verify real call sites at construction points and state transition points (no dead predicates).
        assert!(
            art.lib_rs
                .contains("debug_assert!(Counter::__check_invariants(&__gift_val)")
        );
        assert!(
            art.lib_rs
                .contains("debug_assert!(Counter::__check_keep(&cur, &__gift_next)")
        );
        assert!(art.lib_rs.contains("pub enum GiftFailure<E>"));
        assert!(!art.lib_rs.contains("#[allow("));
        assert_eq!(art.lib_rs.matches(".expect(\"gift").count(), 0);
        assert!(art.hot_path_zero_alloc);
    }

    #[test]
    fn canonical_record_decl_methods_and_invariants_emit_via_emit_program_rust0() {
        let sp = crate::Span::zero();
        let mut prog = crate::parse(
            r#"
            type WalletError = Overflow;
            type Wallet = { balance: Int };

            fn open_wallet(amount: Int) -> Outcome<Wallet, WalletError> {
                Ok(Wallet { balance: amount })
            }

            fn deposit_wallet(w: Wallet, next_bal: Int) -> Outcome<Wallet, WalletError> {
                var cur: Wallet = w;
                cur = Wallet { balance: next_bal };
                Ok(cur)
            }
            "#,
        )
        .expect("parse wallet program");

        let wallet = prog
            .records
            .iter_mut()
            .find(|r| r.name == "Wallet")
            .expect("Wallet record");
        wallet.methods.push(FnDecl {
            name: "add_amount".to_owned(),
            type_params: Vec::new(),
            params: vec![
                crate::Param {
                    name: "self".to_owned(),
                    ty: Type::Named("Wallet".to_owned()),
                    span: sp,
                },
                crate::Param {
                    name: "delta".to_owned(),
                    ty: Type::Int,
                    span: sp,
                },
            ],
            ret_ty: Type::Generic {
                name: "Outcome".to_owned(),
                args: vec![Type::Int, Type::Named("WalletError".to_owned())],
            },
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedAdd,
                    lhs: Box::new(Expr::FieldAccess {
                        target: Box::new(Expr::Var("self".to_owned())),
                        field: "balance".to_owned(),
                    }),
                    rhs: Box::new(Expr::Var("delta".to_owned())),
                })),
                span: sp,
            },
            span: sp,
        });
        wallet.invariants.push(crate::TypeInvariantDecl::new(
            TypeInvariantKind::Always,
            Expr::BinOp {
                op: BinOp::Ge,
                lhs: Box::new(Expr::Var("balance".to_owned())),
                rhs: Box::new(Expr::IntLit(0)),
            },
            sp,
        ));
        wallet.invariants.push(crate::TypeInvariantDecl::new(
            TypeInvariantKind::Keep,
            Expr::BinOp {
                op: BinOp::Ge,
                lhs: Box::new(Expr::FieldAccess {
                    target: Box::new(Expr::Var("new".to_owned())),
                    field: "balance".to_owned(),
                }),
                rhs: Box::new(Expr::FieldAccess {
                    target: Box::new(Expr::Var("old".to_owned())),
                    field: "balance".to_owned(),
                }),
            },
            sp,
        ));

        let art = emit_program_rust0("wallet_canonical", &prog).expect("emit wallet");
        assert!(art.lib_rs.contains("impl Wallet {"));
        assert!(
            art.lib_rs
                .contains("pub fn add_amount(&self, delta: i128) -> Result<i128, GiftFailure<WalletError>>")
        );
        assert!(art.lib_rs.contains("self.balance.checked_add(delta)"));
        assert!(
            art.lib_rs
                .contains("pub fn __check_invariants(&self) -> bool")
        );
        assert!(art.lib_rs.contains("(self.balance >= 0_i128)"));
        assert!(
            art.lib_rs
                .contains("pub fn __check_keep(old: &Self, new: &Self) -> bool")
        );
        assert!(art.lib_rs.contains("(new.balance >= old.balance)"));
        assert!(
            art.lib_rs
                .contains("debug_assert!(Wallet::__check_invariants(&__gift_val)")
        );
        assert!(
            art.lib_rs
                .contains("debug_assert!(Wallet::__check_keep(&cur, &__gift_next)")
        );
        assert!(!art.lib_rs.contains("#[allow("));
        assert!(art.hot_path_zero_alloc);
    }

    #[test]
    fn design_state_machine_emits_invariant_impl_and_transition_calls() {
        let src = r#"
            design Vault {
                state buyer: Int = 100;
                state seller: Int = 0;

                on Settle(amt: Int) when amt > 0 {
                    buyer = 0;
                    seller = amt;
                }

                spec must buyer >= 0;
                spec conserves buyer + seller;
            }
        "#;
        let prog = crate::parse(src).expect("parse vault design");
        let art = emit_program_rust0("vault_invariants", &prog).expect("emit vault");

        assert!(art.lib_rs.contains("impl VaultState {"));
        assert!(
            art.lib_rs
                .contains("pub fn __check_invariants(&self) -> bool")
        );
        assert!(art.lib_rs.contains("(self.buyer >= 0_i128)"));
        assert!(
            art.lib_rs
                .contains("pub fn __check_keep(old: &Self, new: &Self) -> bool")
        );
        assert!(art.lib_rs.contains(
            "(old.buyer.wrapping_add(old.seller) == new.buyer.wrapping_add(new.seller))"
        ));
        assert!(
            art.lib_rs
                .contains("debug_assert!(VaultState::__check_keep(&__gift_old, self)")
        );
        assert!(
            art.lib_rs
                .contains("debug_assert!(self.__check_invariants()")
        );
        assert!(!art.lib_rs.contains("#[allow("));
        assert!(art.hot_path_zero_alloc);
    }
}
