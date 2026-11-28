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
//!   static evidence-passing effect traits, and checked `i128` arithmetic.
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
use crate::rust0_master_backend::{MasterCrateSpec, emit_master_rust0_crate};
use crate::{EnumDecl, Program, Type};
use analysis::to_pascal_case;
pub(in crate::spine_stage6_rust0) use analysis::validate_ident;
use decls::{collect_fn_call_sigs, lower_design_decl, lower_fn_decl};
use effects::{collect_effect_op_sigs, inject_effect_trait_methods};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
pub(in crate::spine_stage6_rust0) use types::validate_program_types;
use types::{
    build_record_field_type_map, compute_copy_record_names, emit_records_and_enums, lower_type,
    merge_type_defs_into_lib_rs,
};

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
}

/// Lowered signature for an effect operation method on a static `<Eff>Effect` trait.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EffectOpSig {
    params: Vec<(String, String, bool)>,
    ret_ty: String,
}

/// Mutable per-function lowering state (local `String` tracking, decimal scale alignment,
/// and flow-sensitive `T? -> T` narrowed `Option` bindings).
#[derive(Default)]
struct LowerState {
    local_string_vars: BTreeSet<String>,
    decimal_scales: BTreeMap<String, u8>,
    needs_decimal_rescale: bool,
    narrowed_opt_vars: BTreeSet<String>,
}

/// Shared lowering context for emitting expressions and statements.
struct LowerCtx<'a> {
    fn_name: &'a str,
    enum_names: &'a BTreeSet<String>,
    record_field_types: &'a BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &'a BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &'a BTreeMap<String, FnCallSig>,
    borrowed_params: BTreeSet<String>,
    borrowed_non_str_params: BTreeSet<String>,
    borrowed_copy_params: BTreeSet<String>,
    borrowed_str_params: BTreeSet<String>,
    borrowed_vec_params: BTreeSet<String>,
    fn_returns_string: bool,
    /// D4 AUTO_MECHANIZE: whether the enclosing function returns `Result<T, E>` (defaults to `false`).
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

/// Lowers a parsed [`crate::Program`] into a complete Rust 2024 crate artifact via
/// [`crate::rust0_master_backend::emit_master_rust0_crate`].
pub fn emit_program_rust0(
    crate_name: &str,
    program: &Program,
) -> Result<SpineRustArtifact, String> {
    validate_program_types(program)?;

    let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
    let copy_record_names = compute_copy_record_names(&program.records, &enum_names);
    let record_field_types = build_record_field_type_map(&program.records);
    let effect_ops = collect_effect_op_sigs(program)?;
    let fn_sigs = collect_fn_call_sigs(program)?;
    let mut needs_decimal_rescale = false;

    let mut backend_fns = Vec::with_capacity(program.functions.len());
    for func in &program.functions {
        let (spec_fn, fn_needs_rescale) = lower_fn_decl(
            func,
            &enum_names,
            &copy_record_names,
            &record_field_types,
            &effect_ops,
            &fn_sigs,
        )?;
        needs_decimal_rescale |= fn_needs_rescale;
        backend_fns.push(spec_fn);
    }

    let mut backend_designs = Vec::with_capacity(program.designs.len());
    for design in &program.designs {
        let (spec_design, design_needs_rescale) = lower_design_decl(
            design,
            &enum_names,
            &record_field_types,
            &effect_ops,
            &fn_sigs,
        )?;
        needs_decimal_rescale |= design_needs_rescale;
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
    if let Some(error_union_src) =
        synthesize_internal_error_union(crate_name, program, &enum_names, &copy_record_names)?
    {
        type_defs.push_str(&error_union_src);
    }
    if needs_decimal_rescale {
        type_defs.push_str(
            r#"
#[inline(always)]
fn gift_decimal_rescale(mantissa: i128, from_scale: u8, to_scale: u8) -> i128 {
    let diff = u32::from(to_scale.saturating_sub(from_scale));
    let factor = 10_i128
        .checked_pow(diff)
        .expect("gift decimal scale factor overflow");
    mantissa
        .checked_mul(factor)
        .expect("gift decimal rescale overflow")
}
"#,
        );
    }
    let with_effect_methods = inject_effect_trait_methods(&emitted.lib_rs, &effect_ops);
    let lib_rs = merge_type_defs_into_lib_rs(&with_effect_methods, &type_defs);

    Ok(SpineRustArtifact {
        cargo_toml: emitted.cargo_toml,
        lib_rs,
        hot_path_zero_alloc: emitted.hot_path_zero_alloc,
        clones_eliminated: emitted.clones_eliminated,
    })
}
