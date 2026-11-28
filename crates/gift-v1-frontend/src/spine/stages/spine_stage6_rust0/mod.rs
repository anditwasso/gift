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
//!   Lowers all `DesignDecl` state machines into zero-allocation, cache-line-aligned
//!   (`#[repr(C)] #[repr(align(64))]`) state structs and `step_in_place` engines.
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

use crate::rust0_master_backend::{MasterCrateSpec, emit_master_rust0_crate};
use crate::{Program, Type};
use decls::{collect_fn_call_sigs, lower_design_decl, lower_fn_decl};
use effects::{collect_effect_op_sigs, inject_effect_trait_methods};
use std::collections::{BTreeMap, BTreeSet};
use types::{
    build_record_field_type_map, compute_copy_record_names, emit_records_and_enums,
    merge_type_defs_into_lib_rs, validate_program_types,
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
