// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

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

use crate::rust0_master_backend::{
    BackendDesignSpec, BackendFnSpec, MasterCrateSpec, emit_master_rust0_crate,
};
use crate::{
    BinOp, Block, DesignDecl, DesignOnDecl, EnumDecl, Expr, FnDecl, Program, RecordDecl, Stmt, Type,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Rust 2024 strict and reserved keywords (including `gen`).
const RUST_2024_KEYWORDS: [&str; 53] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield", "_",
];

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

/// Mutable per-function lowering state (local `String` tracking & decimal scale alignment).
#[derive(Default)]
struct LowerState {
    local_string_vars: BTreeSet<String>,
    decimal_scales: BTreeMap<String, u8>,
    needs_decimal_rescale: bool,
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

/// Validates all record and enum identifiers against Rust 2024 keyword rules.
fn validate_program_types(program: &Program) -> Result<(), String> {
    let mut type_names: BTreeSet<&str> = BTreeSet::new();

    for rec in &program.records {
        validate_ident(&rec.name, "record")?;
        if !type_names.insert(rec.name.as_str()) {
            return Err(format!("duplicate type name `{}`", rec.name));
        }
        let mut field_names: BTreeSet<&str> = BTreeSet::new();
        for field in &rec.fields {
            validate_ident(&field.name, "record field")?;
            if !field_names.insert(field.name.as_str()) {
                return Err(format!(
                    "duplicate field `{}` in record `{}`",
                    field.name, rec.name
                ));
            }
        }
    }

    for en in &program.enums {
        validate_ident(&en.name, "enum")?;
        if !type_names.insert(en.name.as_str()) {
            return Err(format!("duplicate type name `{}`", en.name));
        }
        let mut variant_names: BTreeSet<&str> = BTreeSet::new();
        for variant in &en.variants {
            validate_ident(variant, "enum variant")?;
            if !variant_names.insert(variant.as_str()) {
                return Err(format!(
                    "duplicate variant `{variant}` in enum `{}`",
                    en.name
                ));
            }
        }
    }

    Ok(())
}

/// Recursively determines whether a Gift [`Type`] can safely implement `Copy` in Rust 2024,
/// treating `"Str"`, `"String"`, `"Text"`, `"Bytes"`, and heap collections as non-`Copy`
/// and checking nested nominal records transitively with cycle protection.
fn is_type_copy_rust0(
    ty: &Type,
    record_map: &BTreeMap<&str, &RecordDecl>,
    enum_names: &BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
) -> bool {
    match ty {
        Type::Int | Type::Bool => true,
        Type::Named(name) => match name.as_str() {
            "Int" | "I128" | "i128" | "I64" | "i64" | "I32" | "i32" | "I16" | "i16" | "I8"
            | "i8" | "U128" | "u128" | "U64" | "u64" | "U32" | "u32" | "U16" | "u16" | "U8"
            | "u8" | "Usize" | "usize" | "Isize" | "isize" | "Bool" | "bool" | "Decimal"
            | "Duration" | "Timestamp" | "Unit" | "()" => true,
            "Str" | "String" | "Text" | "Bytes" => false,
            other => {
                if enum_names.contains(other) {
                    return true;
                }
                if let Some(rec) = record_map.get(other) {
                    if !visiting.insert(other.to_owned()) {
                        return false;
                    }
                    let all_copy = rec
                        .fields
                        .iter()
                        .all(|f| is_type_copy_rust0(&f.ty, record_map, enum_names, visiting));
                    visiting.remove(other);
                    all_copy
                } else {
                    false
                }
            }
        },
        Type::Generic { name, args } => match name.as_str() {
            "Decimal" => true,
            "Option" | "Result" => args
                .iter()
                .all(|arg| is_type_copy_rust0(arg, record_map, enum_names, visiting)),
            "Vec" | "BTreeMap" | "BTreeSet" | "Box" | "Rc" | "Arc" | "LinkedList" | "VecDeque" => {
                false
            }
            _ => false,
        },
    }
}

fn compute_copy_record_names(
    records: &[RecordDecl],
    enum_names: &BTreeSet<String>,
) -> BTreeSet<String> {
    let record_map: BTreeMap<&str, &RecordDecl> =
        records.iter().map(|r| (r.name.as_str(), r)).collect();
    let mut copy_records = BTreeSet::new();
    for rec in records {
        let mut visiting = BTreeSet::new();
        if is_type_copy_rust0(
            &Type::Named(rec.name.clone()),
            &record_map,
            enum_names,
            &mut visiting,
        ) {
            copy_records.insert(rec.name.clone());
        }
    }
    copy_records
}

fn build_record_field_type_map(records: &[RecordDecl]) -> BTreeMap<String, BTreeMap<String, Type>> {
    let mut map = BTreeMap::new();
    for rec in records {
        let mut fields = BTreeMap::new();
        for f in &rec.fields {
            fields.insert(f.name.clone(), f.ty.clone());
        }
        map.insert(rec.name.clone(), fields);
    }
    map
}

fn collect_effect_op_sigs(
    program: &Program,
) -> Result<BTreeMap<(String, String), EffectOpSig>, String> {
    let mut ops = BTreeMap::new();
    for eff in &program.effects {
        validate_ident(&eff.name, "effect")?;
        for op in &eff.ops {
            validate_ident(&op.name, "effect operation")?;
            let mut params = Vec::with_capacity(op.params.len());
            for p in &op.params {
                validate_ident(&p.name, "effect operation parameter")?;
                let raw_ty = lower_type(&p.ty)?;
                let is_str = raw_ty == "String" || raw_ty == "std::string::String";
                let lowered_param_ty = if is_str { "&str".to_owned() } else { raw_ty };
                params.push((p.name.clone(), lowered_param_ty, is_str));
            }
            let ret_ty = lower_type(&op.ret_ty)?;
            ops.insert(
                (eff.name.clone(), op.name.clone()),
                EffectOpSig { params, ret_ty },
            );
        }
    }
    for func in &program.functions {
        collect_perform_ops_block(&func.body, &mut ops)?;
    }
    Ok(ops)
}

fn collect_perform_ops_block(
    block: &Block,
    ops: &mut BTreeMap<(String, String), EffectOpSig>,
) -> Result<(), String> {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => collect_perform_ops_expr(value, ops)?,
            Stmt::For {
                start, end, body, ..
            } => {
                collect_perform_ops_expr(start, ops)?;
                collect_perform_ops_expr(end, ops)?;
                collect_perform_ops_block(body, ops)?;
            }
            Stmt::Expr { expr, .. } => collect_perform_ops_expr(expr, ops)?,
        }
    }
    if let Some(tail) = &block.tail {
        collect_perform_ops_expr(tail, ops)?;
    }
    Ok(())
}

fn collect_perform_ops_expr(
    expr: &Expr,
    ops: &mut BTreeMap<(String, String), EffectOpSig>,
) -> Result<(), String> {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => Ok(()),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            collect_perform_ops_expr(inner, ops)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_perform_ops_expr(lhs, ops)?;
            collect_perform_ops_expr(rhs, ops)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_perform_ops_expr(cond, ops)?;
            collect_perform_ops_expr(then_expr, ops)?;
            collect_perform_ops_expr(else_expr, ops)
        }
        Expr::Call { args, .. } => {
            for arg in args {
                collect_perform_ops_expr(arg, ops)?;
            }
            Ok(())
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            for arg in args {
                collect_perform_ops_expr(arg, ops)?;
            }
            let key = (effect_name.clone(), op.clone());
            if let std::collections::btree_map::Entry::Vacant(e) = ops.entry(key) {
                validate_ident(effect_name, "effect")?;
                validate_ident(op, "effect operation")?;
                let params = args
                    .iter()
                    .enumerate()
                    .map(|(idx, arg)| {
                        let is_str = matches!(arg, Expr::StrLit(_));
                        let ty = if is_str {
                            "&str".to_owned()
                        } else {
                            "i128".to_owned()
                        };
                        (format!("arg_{idx}"), ty, is_str)
                    })
                    .collect();
                e.insert(EffectOpSig {
                    params,
                    ret_ty: "i128".to_owned(),
                });
            }
            Ok(())
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_perform_ops_expr(fexpr, ops)?;
            }
            Ok(())
        }
        Expr::Match { scrutinee, arms } => {
            collect_perform_ops_expr(scrutinee, ops)?;
            for arm in arms {
                collect_perform_ops_expr(&arm.body, ops)?;
            }
            Ok(())
        }
        Expr::Block(block) => collect_perform_ops_block(block, ops),
    }
}

/// Injects typed operation methods with default evidence-tag fallbacks into each emitted
/// `pub trait <Name>Effect` block so `Expr::Perform` dispatches real trait methods with
/// real arguments while remaining compatible with minimal `evidence_tag`-only impls.
fn inject_effect_trait_methods(
    base_lib_rs: &str,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
) -> String {
    if effect_ops.is_empty() {
        return base_lib_rs.to_owned();
    }

    let mut ops_by_trait: BTreeMap<String, Vec<(&str, &EffectOpSig)>> = BTreeMap::new();
    for ((eff_name, op_name), sig) in effect_ops {
        ops_by_trait
            .entry(effect_trait_name(eff_name))
            .or_default()
            .push((op_name.as_str(), sig));
    }

    let mut out = String::with_capacity(base_lib_rs.len() + effect_ops.len() * 128);
    let mut active_trait: Option<String> = None;

    for line in base_lib_rs.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub trait ")
            && let Some(trait_name) = rest.strip_suffix(" {")
            && ops_by_trait.contains_key(trait_name)
        {
            active_trait = Some(trait_name.to_owned());
        }
        if trimmed == "}"
            && let Some(trait_name) = active_trait.take()
            && let Some(methods) = ops_by_trait.get(&trait_name)
        {
            for (op_name, sig) in methods {
                let _ = writeln!(out);
                let mut param_list = vec!["&mut self".to_owned()];
                for (pname, pty, _) in &sig.params {
                    param_list.push(format!("{pname}: {pty}"));
                }
                let default_body = match sig.ret_ty.as_str() {
                    "i128" => Some("self.evidence_tag() as i128"),
                    "i64" => Some("self.evidence_tag() as i64"),
                    "u64" => Some("self.evidence_tag()"),
                    "bool" => Some("self.evidence_tag() != 0"),
                    "()" => Some("let _ = self.evidence_tag();"),
                    _ => None,
                };
                if let Some(body_expr) = default_body {
                    let _ = writeln!(out, "    #[inline]");
                    if sig.ret_ty == "()" {
                        let _ = writeln!(out, "    fn {op_name}({}) {{", param_list.join(", "));
                    } else {
                        let _ = writeln!(
                            out,
                            "    fn {op_name}({}) -> {} {{",
                            param_list.join(", "),
                            sig.ret_ty
                        );
                    }
                    for (pname, _, _) in &sig.params {
                        let _ = writeln!(out, "        let _ = &{pname};");
                    }
                    let _ = writeln!(out, "        {body_expr}");
                    let _ = writeln!(out, "    }}");
                } else if sig.ret_ty == "()" {
                    let _ = writeln!(out, "    fn {op_name}({});", param_list.join(", "));
                } else {
                    let _ = writeln!(
                        out,
                        "    fn {op_name}({}) -> {};",
                        param_list.join(", "),
                        sig.ret_ty
                    );
                }
            }
        }
        out.push_str(line);
    }

    out
}

/// Collects borrow-first call signatures for all top-level functions.
fn collect_fn_call_sigs(program: &Program) -> Result<BTreeMap<String, FnCallSig>, String> {
    let mut sigs = BTreeMap::new();
    for func in &program.functions {
        let mut param_is_borrowed = Vec::with_capacity(func.params.len());
        let mut param_is_str_slice = Vec::with_capacity(func.params.len());
        let mut param_is_owned_string = Vec::with_capacity(func.params.len());

        for p in &func.params {
            let rust_ty = lower_type(&p.ty)?;
            let is_mutated = is_var_assigned_in_block_scoped(&p.name, &func.body);
            let borrowed = !is_mutated && will_backend_borrow_first(&rust_ty);
            let is_str = !is_mutated && (rust_ty == "String" || rust_ty == "std::string::String");
            let is_owned_str =
                is_mutated && (rust_ty == "String" || rust_ty == "std::string::String");
            param_is_borrowed.push(borrowed);
            param_is_str_slice.push(is_str);
            param_is_owned_string.push(is_owned_str);
        }

        sigs.insert(
            func.name.clone(),
            FnCallSig {
                param_is_borrowed,
                param_is_str_slice,
                param_is_owned_string,
                has_effects: !func.effects.is_empty(),
            },
        );
    }
    Ok(sigs)
}

/// Lowers a single `FnDecl` into a `BackendFnSpec`.
fn lower_fn_decl(
    func: &FnDecl,
    enum_names: &BTreeSet<String>,
    copy_record_names: &BTreeSet<String>,
    record_field_types: &BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<(BackendFnSpec, bool), String> {
    validate_ident(&func.name, "function")?;

    let mut params = Vec::with_capacity(func.params.len());
    let mut borrowed_params = BTreeSet::new();
    let mut borrowed_non_str_params = BTreeSet::new();
    let mut borrowed_copy_params = BTreeSet::new();
    let mut borrowed_str_params = BTreeSet::new();
    let mut borrowed_vec_params = BTreeSet::new();
    let mut state = LowerState::default();

    for p in &func.params {
        validate_ident(&p.name, "parameter")?;
        let rust_ty = lower_type(&p.ty)?;
        let is_mutated = is_var_assigned_in_block_scoped(&p.name, &func.body);
        let is_str_ty = rust_ty == "String" || rust_ty == "std::string::String";
        if is_mutated && is_str_ty {
            state.local_string_vars.insert(p.name.clone());
        }
        if !is_mutated && will_backend_borrow_first(&rust_ty) {
            borrowed_params.insert(p.name.clone());
            if is_str_ty {
                borrowed_str_params.insert(p.name.clone());
            } else {
                borrowed_non_str_params.insert(p.name.clone());
                if rust_ty.starts_with("Vec<") {
                    borrowed_vec_params.insert(p.name.clone());
                } else if enum_names.contains(&rust_ty) || copy_record_names.contains(&rust_ty) {
                    borrowed_copy_params.insert(p.name.clone());
                }
            }
        }
        params.push((p.name.clone(), rust_ty, is_mutated));
    }

    let return_ty = lower_type(&func.ret_ty)?;
    let fn_returns_string = return_ty == "String" || return_ty == "std::string::String";
    let has_eff = !func.effects.is_empty();

    let ctx = LowerCtx {
        fn_name: &func.name,
        enum_names,
        record_field_types,
        effect_ops,
        fn_sigs,
        borrowed_params,
        borrowed_non_str_params,
        borrowed_copy_params,
        borrowed_str_params,
        borrowed_vec_params,
        fn_returns_string,
        fn_effects: func.effects.clone(),
        has_eff,
        design_fields: BTreeSet::new(),
        design_param: None,
    };

    let mut body_out = String::new();

    // Suppress unused-variable/unused-mut/unused-assignment warnings on parameters
    // before any local shadowing can occur.
    if has_eff && !block_uses_eff(&func.body, &ctx) {
        let _ = writeln!(body_out, "let _ = &eff;");
    }
    for (p_name, _, is_mutated) in &params {
        if *is_mutated {
            let _ = writeln!(body_out, "let _ = &mut {p_name};");
        } else if !p_name.starts_with('_') && !is_var_used_in_block_scoped(p_name, &func.body) {
            let _ = writeln!(body_out, "let _ = &{p_name};");
        }
    }

    emit_block_contents(
        &func.body,
        0,
        false,
        fn_returns_string,
        &ctx,
        &mut state,
        &mut body_out,
    )?;

    Ok((
        BackendFnSpec {
            name: func.name.clone(),
            params,
            return_ty,
            effects: func.effects.clone(),
            is_pure: !has_eff,
            proof_erased_body: body_out.trim_end().to_owned(),
        },
        state.needs_decimal_rescale,
    ))
}

/// Lowers a single `DesignDecl` into a `BackendDesignSpec`.
fn lower_design_decl(
    design: &DesignDecl,
    enum_names: &BTreeSet<String>,
    record_field_types: &BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<(BackendDesignSpec, bool), String> {
    validate_ident(&design.name, "design")?;

    let mut fields = Vec::with_capacity(design.states.len());
    let mut design_fields = BTreeSet::new();
    for st in &design.states {
        validate_ident(&st.name, "design state field")?;
        let rust_ty = lower_type(&st.ty)?;
        design_fields.insert(st.name.clone());
        fields.push((st.name.clone(), rust_ty));
    }

    let mut events = Vec::with_capacity(design.transitions.len());
    let mut needs_rescale = false;
    for tr in &design.transitions {
        let (ev, tr_rescale) = lower_design_transition(
            tr,
            &design_fields,
            enum_names,
            record_field_types,
            effect_ops,
            fn_sigs,
        )?;
        needs_rescale |= tr_rescale;
        events.push(ev);
    }

    Ok((
        BackendDesignSpec {
            name: design.name.clone(),
            fields,
            events,
        },
        needs_rescale,
    ))
}

/// Lowers a `DesignOnDecl` transition into `(event_name, param_ty, body)`.
fn lower_design_transition(
    tr: &DesignOnDecl,
    design_fields: &BTreeSet<String>,
    enum_names: &BTreeSet<String>,
    record_field_types: &BTreeMap<String, BTreeMap<String, Type>>,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<((String, String, String), bool), String> {
    validate_ident(&tr.cmd_name, "design event")?;

    let (param_ty, design_param) = if tr.param_name.is_empty() {
        ("()".to_owned(), None)
    } else {
        validate_ident(&tr.param_name, "design event parameter")?;
        (lower_type(&tr.param_ty)?, Some(tr.param_name.clone()))
    };

    let ctx = LowerCtx {
        fn_name: &tr.cmd_name,
        enum_names,
        record_field_types,
        effect_ops,
        fn_sigs,
        borrowed_params: BTreeSet::new(),
        borrowed_non_str_params: BTreeSet::new(),
        borrowed_copy_params: BTreeSet::new(),
        borrowed_str_params: BTreeSet::new(),
        borrowed_vec_params: BTreeSet::new(),
        fn_returns_string: false,
        fn_effects: BTreeSet::new(),
        has_eff: false,
        design_fields: design_fields.clone(),
        design_param,
    };
    let mut state = LowerState::default();

    let mut body = String::new();
    if let Some(guard_expr) = &tr.guard {
        body.push_str("if ");
        emit_expr(guard_expr, 0, &ctx, &mut state, &mut body)?;
        body.push_str(" {\n");
        for (target, val_expr) in &tr.updates {
            validate_ident(target, "design update target")?;
            body.push_str("    self.");
            body.push_str(target);
            body.push_str(" = ");
            emit_expr(val_expr, 1, &ctx, &mut state, &mut body)?;
            body.push_str(";\n");
        }
        body.push('}');
    } else {
        for (idx, (target, val_expr)) in tr.updates.iter().enumerate() {
            validate_ident(target, "design update target")?;
            if idx > 0 {
                body.push('\n');
            }
            body.push_str("self.");
            body.push_str(target);
            body.push_str(" = ");
            emit_expr(val_expr, 0, &ctx, &mut state, &mut body)?;
            body.push(';');
        }
    }

    Ok((
        (tr.cmd_name.clone(), param_ty, body),
        state.needs_decimal_rescale,
    ))
}

/// Emits Rust definitions for all `RecordDecl` structs and `EnumDecl` enums.
fn emit_records_and_enums(
    records: &[RecordDecl],
    enums: &[EnumDecl],
    copy_record_names: &BTreeSet<String>,
) -> Result<String, String> {
    if records.is_empty() && enums.is_empty() {
        return Ok(String::new());
    }

    let mut out = String::new();
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "// ============================================================================"
    );
    let _ = writeln!(out, "// Nominal Record Structs & Enum Types");
    let _ = writeln!(
        out,
        "// ============================================================================"
    );

    for rec in records {
        let _ = writeln!(out);
        if copy_record_names.contains(&rec.name) {
            let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        } else {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        }
        let _ = writeln!(out, "pub struct {} {{", rec.name);
        for field in &rec.fields {
            let rust_ty = lower_type(&field.ty)?;
            let _ = writeln!(out, "    pub {}: {rust_ty},", field.name);
        }
        let _ = writeln!(out, "}}");
    }

    for en in enums {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        let _ = writeln!(out, "pub enum {} {{", en.name);
        for variant in &en.variants {
            let _ = writeln!(out, "    {variant},");
        }
        let _ = writeln!(out, "}}");
    }

    Ok(out)
}

/// Inserts record and enum definitions immediately after the crate-level `#![...]` / `//!` header.
fn merge_type_defs_into_lib_rs(base_lib_rs: &str, type_defs: &str) -> String {
    if type_defs.is_empty() {
        return base_lib_rs.to_owned();
    }

    let mut header_end: usize = 0;
    let mut offset: usize = 0;
    for line in base_lib_rs.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("#![") || trimmed.starts_with("//!") {
            offset += line.len();
            header_end = offset;
        } else {
            break;
        }
    }

    let mut merged = String::with_capacity(base_lib_rs.len() + type_defs.len() + 2);
    merged.push_str(base_lib_rs[..header_end].trim_end());
    merged.push('\n');
    merged.push_str(type_defs);
    let remainder = &base_lib_rs[header_end..];
    if !remainder.is_empty() {
        merged.push('\n');
        merged.push_str(remainder.trim_start_matches('\n'));
    }
    merged
}

/// Exhaustively lowers a `crate::Type` to a Rust 2024 type string.
fn lower_type(ty: &Type) -> Result<String, String> {
    match ty {
        Type::Int => Ok("i128".to_owned()),
        Type::Bool => Ok("bool".to_owned()),
        Type::Named(name) => match name.as_str() {
            "Int" | "I128" | "i128" | "Decimal" | "Duration" => Ok("i128".to_owned()),
            "Bool" | "bool" => Ok("bool".to_owned()),
            "Str" | "String" | "Text" => Ok("String".to_owned()),
            "Unit" => Ok("()".to_owned()),
            "I64" | "i64" => Ok("i64".to_owned()),
            "U64" | "u64" => Ok("u64".to_owned()),
            "Usize" | "usize" => Ok("usize".to_owned()),
            "HashMap" | "HashSet" => Err(format!(
                "non-deterministic collection type `{name}` is forbidden in Gift Rust-0"
            )),
            other => {
                validate_ident(other, "type")?;
                Ok(other.to_owned())
            }
        },
        Type::Generic { name, args } => match name.as_str() {
            "Decimal" => Ok("i128".to_owned()),
            "HashMap" | "HashSet" => Err(format!(
                "non-deterministic collection type `{name}` is forbidden in Gift Rust-0"
            )),
            "Option" => {
                let lowered = lower_type_args(args)?;
                Ok(format!("Option<{}>", lowered.join(", ")))
            }
            "Vec" => {
                let lowered = lower_type_args(args)?;
                Ok(format!("Vec<{}>", lowered.join(", ")))
            }
            "BTreeMap" => {
                let lowered = lower_type_args(args)?;
                Ok(format!(
                    "std::collections::BTreeMap<{}>",
                    lowered.join(", ")
                ))
            }
            "BTreeSet" => {
                let lowered = lower_type_args(args)?;
                Ok(format!(
                    "std::collections::BTreeSet<{}>",
                    lowered.join(", ")
                ))
            }
            "Result" => {
                let lowered = lower_type_args(args)?;
                Ok(format!("Result<{}>", lowered.join(", ")))
            }
            other => {
                validate_ident(other, "generic type")?;
                let lowered = lower_type_args(args)?;
                Ok(format!("{other}<{}>", lowered.join(", ")))
            }
        },
    }
}

fn lower_type_args(args: &[Type]) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        out.push(lower_type(arg)?);
    }
    Ok(out)
}

fn infer_expr_decimal_scale(expr: &Expr, state: &LowerState) -> Option<u8> {
    match expr {
        Expr::DecimalLit { scale, .. } => Some(*scale),
        Expr::Var(name) => state.decimal_scales.get(name).copied(),
        Expr::UnaryNeg(inner) => infer_expr_decimal_scale(inner, state),
        Expr::BinOp {
            op: BinOp::Add | BinOp::Sub | BinOp::CheckedAdd | BinOp::CheckedSub,
            lhs,
            rhs,
        } => match (
            infer_expr_decimal_scale(lhs, state),
            infer_expr_decimal_scale(rhs, state),
        ) {
            (Some(sl), Some(sr)) => Some(sl.max(sr)),
            _ => None,
        },
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => match (
            infer_expr_decimal_scale(then_expr, state),
            infer_expr_decimal_scale(else_expr, state),
        ) {
            (Some(a), Some(b)) if a == b => Some(a),
            _ => None,
        },
        _ => None,
    }
}

/// Exhaustively emits all statements and optional tail expression of a `Block`.
fn emit_block_contents(
    block: &Block,
    indent: usize,
    discard_tail: bool,
    expect_string_tail: bool,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    let saved_str_vars = state.local_string_vars.clone();
    let saved_dec_scales = state.decimal_scales.clone();

    for (idx, stmt) in block.stmts.iter().enumerate() {
        let rest_stmts = &block.stmts[idx + 1..];
        emit_indent(indent, out);
        match stmt {
            Stmt::Let {
                name,
                ty,
                value,
                span: _,
            } => {
                validate_ident(name, "local variable")?;
                out.push_str("let ");
                out.push_str(name);
                let mut expects_owned_str = false;
                if let Some(t) = ty {
                    let lowered_ty = lower_type(t)?;
                    expects_owned_str =
                        lowered_ty == "String" || lowered_ty == "std::string::String";
                    out.push_str(": ");
                    out.push_str(&lowered_ty);
                }
                out.push_str(" = ");
                let dec_comment = if let Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                } = value
                {
                    let _ = write!(out, "{mantissa}_i128");
                    Some(format!(" // decimal {raw} (scale={scale})"))
                } else {
                    emit_owned_return_expr(value, indent, expects_owned_str, ctx, state, out)?;
                    None
                };
                out.push(';');
                if let Some(comment) = dec_comment {
                    out.push_str(&comment);
                }
                out.push('\n');
                if expects_owned_str {
                    state.local_string_vars.insert(name.clone());
                } else {
                    state.local_string_vars.remove(name);
                }
                if let Some(scale) = infer_expr_decimal_scale(value, state) {
                    state.decimal_scales.insert(name.clone(), scale);
                } else {
                    state.decimal_scales.remove(name);
                }
                if !name.starts_with('_')
                    && !is_var_used_in_slice_scoped(name, rest_stmts, block.tail.as_deref())
                {
                    emit_indent(indent, out);
                    let _ = writeln!(out, "let _ = &{name};");
                }
            }
            Stmt::Var {
                name,
                ty,
                value,
                span: _,
            } => {
                validate_ident(name, "mutable variable")?;
                out.push_str("let mut ");
                out.push_str(name);
                let mut expects_owned_str = false;
                if let Some(t) = ty {
                    let lowered_ty = lower_type(t)?;
                    expects_owned_str =
                        lowered_ty == "String" || lowered_ty == "std::string::String";
                    out.push_str(": ");
                    out.push_str(&lowered_ty);
                }
                out.push_str(" = ");
                let dec_comment = if let Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                } = value
                {
                    let _ = write!(out, "{mantissa}_i128");
                    Some(format!(" // decimal {raw} (scale={scale})"))
                } else {
                    emit_owned_return_expr(value, indent, expects_owned_str, ctx, state, out)?;
                    None
                };
                out.push(';');
                if let Some(comment) = dec_comment {
                    out.push_str(&comment);
                }
                out.push('\n');
                if expects_owned_str {
                    state.local_string_vars.insert(name.clone());
                } else {
                    state.local_string_vars.remove(name);
                }
                if let Some(scale) = infer_expr_decimal_scale(value, state) {
                    state.decimal_scales.insert(name.clone(), scale);
                } else {
                    state.decimal_scales.remove(name);
                }
                // Always witness a mutable borrow at zero runtime cost so `var` bindings
                // that are never mutated, overwritten before first read, or unused never
                // trigger `unused_mut`, `unused_assignments`, or `unused_variables`.
                emit_indent(indent, out);
                let _ = writeln!(out, "let _ = &mut {name};");
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                validate_ident(name, "assignment target")?;
                let expects_owned_str = state.local_string_vars.contains(name);
                out.push_str(name);
                out.push_str(" = ");
                emit_owned_return_expr(value, indent, expects_owned_str, ctx, state, out)?;
                out.push_str(";\n");
                if let Some(scale) = infer_expr_decimal_scale(value, state) {
                    state.decimal_scales.insert(name.clone(), scale);
                }
                if !is_var_used_in_slice_scoped(name, rest_stmts, block.tail.as_deref()) {
                    emit_indent(indent, out);
                    let _ = writeln!(out, "let _ = &{name};");
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span: _,
            } => {
                validate_ident(var, "loop variable")?;
                let loop_binding = if is_var_used_in_block_scoped(var, body) {
                    var.as_str()
                } else {
                    "_"
                };
                out.push_str("for ");
                out.push_str(loop_binding);
                out.push_str(" in ");
                emit_operand(start, indent, ctx, state, out)?;
                out.push_str("..");
                emit_operand(end, indent, ctx, state, out)?;
                out.push_str(" {\n");
                emit_block_contents(body, indent + 1, true, false, ctx, state, out)?;
                emit_indent(indent, out);
                out.push_str("}\n");
            }
            Stmt::Return { value, span: _ } => {
                out.push_str("return ");
                emit_owned_return_expr(value, indent, ctx.fn_returns_string, ctx, state, out)?;
                out.push_str(";\n");
            }
            Stmt::Expr { expr, span: _ } => {
                out.push_str("let _ = ");
                emit_expr(expr, indent, ctx, state, out)?;
                out.push_str(";\n");
            }
        }
    }

    if let Some(tail) = &block.tail {
        emit_indent(indent, out);
        if discard_tail {
            out.push_str("let _ = ");
            emit_expr(tail, indent, ctx, state, out)?;
            out.push_str(";\n");
        } else {
            emit_owned_return_expr(tail, indent, expect_string_tail, ctx, state, out)?;
            out.push('\n');
        }
    }

    state.local_string_vars = saved_str_vars;
    state.decimal_scales = saved_dec_scales;
    Ok(())
}

/// Emits an expression in an owned value/return position, dereferencing borrowed
/// `Copy` parameters (`*x`), converting borrowed `&str`/`&[T]` slices (`.to_string()` / `.to_vec()`),
/// and cloning borrowed non-`Copy` parameters (`Clone::clone(x)`) so borrow-first `&T`
/// signatures always satisfy Rust 2024 owned return and field types without E0507/E0308.
fn emit_owned_return_expr(
    expr: &Expr,
    indent: usize,
    expect_string: bool,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    match expr {
        Expr::StrLit(s) => {
            if expect_string {
                let _ = write!(out, "{s:?}.to_string()");
            } else {
                let _ = write!(out, "{s:?}");
            }
            Ok(())
        }
        Expr::Var(name) => {
            validate_ident(name, "variable")?;
            if ctx.design_param.as_deref() == Some(name.as_str()) {
                out.push_str("payload");
            } else if ctx.design_fields.contains(name) {
                out.push_str("self.");
                out.push_str(name);
            } else if ctx.borrowed_copy_params.contains(name) {
                out.push('*');
                out.push_str(name);
            } else if ctx.borrowed_str_params.contains(name) {
                out.push_str(name);
                if expect_string {
                    out.push_str(".to_string()");
                }
            } else if ctx.borrowed_vec_params.contains(name) {
                out.push_str(name);
                out.push_str(".to_vec()");
            } else if ctx.borrowed_non_str_params.contains(name) {
                out.push_str("Clone::clone(");
                out.push_str(name);
                out.push(')');
            } else {
                out.push_str(name);
            }
            Ok(())
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_expr(cond, indent, ctx, state, out)?;
            out.push_str(" {\n");
            emit_branch_body_owned(then_expr, indent + 1, expect_string, ctx, state, out)?;
            emit_indent(indent, out);
            out.push_str("} else {\n");
            emit_branch_body_owned(else_expr, indent + 1, expect_string, ctx, state, out)?;
            emit_indent(indent, out);
            out.push('}');
            Ok(())
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_expr(scrutinee, indent, ctx, state, out)?;
            out.push_str(" {\n");
            for arm in arms {
                validate_ident(&arm.enum_name, "match enum")?;
                validate_ident(&arm.variant, "match variant")?;
                emit_indent(indent + 1, out);
                out.push_str(&arm.enum_name);
                out.push_str("::");
                out.push_str(&arm.variant);
                out.push_str(" => ");
                emit_owned_return_expr(&arm.body, indent + 1, expect_string, ctx, state, out)?;
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
            Ok(())
        }
        Expr::Block(b) => {
            out.push_str("{\n");
            emit_block_contents(b, indent + 1, false, expect_string, ctx, state, out)?;
            emit_indent(indent, out);
            out.push('}');
            Ok(())
        }
        _ => emit_expr(expr, indent, ctx, state, out),
    }
}

/// Emits a binary arithmetic operand, applying `gift_decimal_rescale` if its decimal scale
/// is smaller than `target_scale`.
fn emit_scaled_operand(
    expr: &Expr,
    expr_scale: Option<u8>,
    target_scale: Option<u8>,
    as_receiver: bool,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if let (Some(from_s), Some(to_s)) = (expr_scale, target_scale)
        && from_s < to_s
    {
        state.needs_decimal_rescale = true;
        out.push_str("gift_decimal_rescale(");
        emit_expr(expr, indent, ctx, state, out)?;
        let _ = write!(out, ", {from_s}_u8, {to_s}_u8)");
        return Ok(());
    }
    if as_receiver {
        emit_operand(expr, indent, ctx, state, out)
    } else {
        emit_expr(expr, indent, ctx, state, out)
    }
}

/// Exhaustively emits a `crate::Expr` as `-D warnings`-clean Rust 2024 code.
fn emit_expr(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}_i128");
        }
        Expr::DecimalLit {
            raw,
            mantissa,
            scale,
        } => {
            let _ = write!(out, "{mantissa}_i128 /* decimal {raw} (scale={scale}) */");
        }
        Expr::DurationLit { raw: _, millis } => {
            let _ = write!(out, "{millis}_i128");
        }
        Expr::BoolLit(b) => {
            out.push_str(if *b { "true" } else { "false" });
        }
        Expr::StrLit(s) => {
            let _ = write!(out, "{s:?}");
        }
        Expr::Var(name) => {
            validate_ident(name, "variable")?;
            if ctx.design_param.as_deref() == Some(name.as_str()) {
                out.push_str("payload");
            } else if ctx.design_fields.contains(name) {
                out.push_str("self.");
                out.push_str(name);
            } else {
                out.push_str(name);
            }
        }
        Expr::UnaryNeg(inner) => {
            emit_operand(inner, indent, ctx, state, out)?;
            out.push_str(".checked_neg().expect(\"gift checked_neg overflow\")");
        }
        Expr::UnaryNot(inner) => {
            out.push('!');
            if is_tight_expr(inner)
                || matches!(
                    inner.as_ref(),
                    Expr::UnaryNot(_)
                        | Expr::Block(_)
                        | Expr::If { .. }
                        | Expr::Match { .. }
                        | Expr::Perform { .. }
                )
            {
                emit_expr(inner, indent, ctx, state, out)?;
            } else {
                out.push('(');
                emit_expr(inner, indent, ctx, state, out)?;
                out.push(')');
            }
        }
        Expr::BinOp { op, lhs, rhs } => {
            let lhs_scale = infer_expr_decimal_scale(lhs, state);
            let rhs_scale = infer_expr_decimal_scale(rhs, state);
            let aligned_scale = match (lhs_scale, rhs_scale) {
                (Some(sl), Some(sr)) if sl != sr => Some(sl.max(sr)),
                _ => None,
            };
            match op {
                BinOp::CheckedAdd => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_add(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(").expect(\"gift checked_add overflow\")");
                }
                BinOp::CheckedSub => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_sub(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(").expect(\"gift checked_sub overflow\")");
                }
                BinOp::CheckedMul => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_mul(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push_str(").expect(\"gift checked_mul overflow\")");
                }
                BinOp::CheckedDiv => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_div(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push_str(").expect(\"gift checked_div overflow\")");
                }
                BinOp::CheckedMod => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_rem(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push_str(").expect(\"gift checked_mod overflow\")");
                }
                BinOp::Add => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_add(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(").expect(\"gift add overflow\")");
                }
                BinOp::Sub => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_sub(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(").expect(\"gift sub overflow\")");
                }
                BinOp::Mul => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_mul(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push_str(").expect(\"gift mul overflow\")");
                }
                BinOp::Eq => emit_cmp_binop(
                    " == ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Ne => emit_cmp_binop(
                    " != ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Lt => emit_cmp_binop(
                    " < ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Le => emit_cmp_binop(
                    " <= ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Gt => emit_cmp_binop(
                    " > ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Ge => emit_cmp_binop(
                    " >= ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::And => {
                    emit_logical_operand(lhs, true, indent, ctx, state, out)?;
                    out.push_str(" && ");
                    emit_logical_operand(rhs, true, indent, ctx, state, out)?;
                }
                BinOp::Or => {
                    emit_logical_operand(lhs, false, indent, ctx, state, out)?;
                    out.push_str(" || ");
                    emit_logical_operand(rhs, false, indent, ctx, state, out)?;
                }
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_expr(cond, indent, ctx, state, out)?;
            out.push_str(" {\n");
            emit_branch_body(then_expr, indent + 1, ctx, state, out)?;
            emit_indent(indent, out);
            out.push_str("} else {\n");
            emit_branch_body(else_expr, indent + 1, ctx, state, out)?;
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Call { name, args } => {
            validate_ident(name, "callee")?;
            let callee_sig = ctx.fn_sigs.get(name);
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let expects_borrow = callee_sig
                    .and_then(|sig| sig.param_is_borrowed.get(idx))
                    .copied()
                    .unwrap_or(false);
                let expects_str = callee_sig
                    .and_then(|sig| sig.param_is_str_slice.get(idx))
                    .copied()
                    .unwrap_or(false);
                let expects_owned_str = callee_sig
                    .and_then(|sig| sig.param_is_owned_string.get(idx))
                    .copied()
                    .unwrap_or(false);
                let already_borrowed = match arg {
                    Expr::StrLit(_) if expects_str => true,
                    Expr::Var(v) => ctx.borrowed_params.contains(v),
                    _ => false,
                };
                if expects_borrow && !already_borrowed {
                    out.push('&');
                    emit_operand(arg, indent, ctx, state, out)?;
                } else if expects_owned_str {
                    emit_owned_return_expr(arg, indent, true, ctx, state, out)?;
                } else {
                    emit_expr(arg, indent, ctx, state, out)?;
                }
            }
            if callee_sig.is_some_and(|sig| sig.has_effects) && ctx.has_eff {
                if !args.is_empty() {
                    out.push_str(", ");
                }
                out.push_str("eff");
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            validate_ident(effect_name, "effect")?;
            validate_ident(op, "effect operation")?;
            if !ctx.has_eff || !ctx.fn_effects.contains(effect_name) {
                return Err(format!(
                    "E-EFF-UNDECLARED: effect `{effect_name}` (operation `{op}`) is not declared in `with` clause of function `{}`",
                    ctx.fn_name
                ));
            }
            let trait_name = effect_trait_name(effect_name);
            let op_sig = ctx.effect_ops.get(&(effect_name.clone(), op.clone()));
            let _ = write!(out, "<E as {trait_name}>::{op}(eff");
            for (idx, arg) in args.iter().enumerate() {
                out.push_str(", ");
                let expects_str = op_sig
                    .and_then(|sig| sig.params.get(idx))
                    .is_some_and(|(_, _, is_str)| *is_str);
                if expects_str {
                    match arg {
                        Expr::StrLit(_) => emit_expr(arg, indent, ctx, state, out)?,
                        Expr::Var(v) if ctx.borrowed_str_params.contains(v) => {
                            emit_expr(arg, indent, ctx, state, out)?;
                        }
                        _ => {
                            out.push('&');
                            emit_operand(arg, indent, ctx, state, out)?;
                        }
                    }
                } else {
                    emit_owned_return_expr(arg, indent, false, ctx, state, out)?;
                }
            }
            out.push(')');
        }
        Expr::RecordLit { type_name, fields } => {
            validate_ident(type_name, "record literal")?;
            let field_tys = ctx.record_field_types.get(type_name);
            out.push_str(type_name);
            out.push_str(" { ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                validate_ident(fname, "record literal field")?;
                if idx > 0 {
                    out.push_str(", ");
                }
                let expects_string = field_tys
                    .and_then(|m| m.get(fname))
                    .and_then(|ty| lower_type(ty).ok())
                    .is_some_and(|rty| rty == "String" || rty == "std::string::String");
                out.push_str(fname);
                out.push_str(": ");
                emit_owned_return_expr(fexpr, indent, expects_string, ctx, state, out)?;
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            validate_ident(field, "field access")?;
            emit_operand(target, indent, ctx, state, out)?;
            out.push('.');
            out.push_str(field);
        }
        Expr::EnumVariant { enum_name, variant } => {
            validate_ident(enum_name, "enum")?;
            validate_ident(variant, "enum variant")?;
            if ctx.enum_names.contains(enum_name) {
                out.push_str(enum_name);
                out.push_str("::");
            } else if ctx.design_param.as_deref() == Some(enum_name.as_str()) {
                out.push_str("payload.");
            } else if ctx.design_fields.contains(enum_name) {
                out.push_str("self.");
                out.push_str(enum_name);
                out.push('.');
            } else {
                out.push_str(enum_name);
                out.push('.');
            }
            out.push_str(variant);
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_expr(scrutinee, indent, ctx, state, out)?;
            out.push_str(" {\n");
            for arm in arms {
                validate_ident(&arm.enum_name, "match enum")?;
                validate_ident(&arm.variant, "match variant")?;
                emit_indent(indent + 1, out);
                out.push_str(&arm.enum_name);
                out.push_str("::");
                out.push_str(&arm.variant);
                out.push_str(" => ");
                emit_owned_return_expr(&arm.body, indent + 1, false, ctx, state, out)?;
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            emit_block_contents(block, indent + 1, false, false, ctx, state, out)?;
            emit_indent(indent, out);
            out.push('}');
        }
    }
    Ok(())
}

/// Emits a comparison binary operator, aligning `&T` borrowed non-str parameters
/// and mixed-scale decimals without emitting unnecessary parentheses.
fn emit_cmp_binop(
    op_str: &str,
    lhs: &Expr,
    rhs: &Expr,
    lhs_scale: Option<u8>,
    rhs_scale: Option<u8>,
    aligned_scale: Option<u8>,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if aligned_scale.is_some() {
        emit_scaled_operand(
            lhs,
            lhs_scale,
            aligned_scale,
            false,
            indent,
            ctx,
            state,
            out,
        )?;
        out.push_str(op_str);
        emit_scaled_operand(
            rhs,
            rhs_scale,
            aligned_scale,
            false,
            indent,
            ctx,
            state,
            out,
        )?;
        return Ok(());
    }

    let lhs_is_borrowed_ref = matches!(
        lhs,
        Expr::Var(v) if ctx.borrowed_non_str_params.contains(v)
    );
    let rhs_is_borrowed_ref = matches!(
        rhs,
        Expr::Var(v) if ctx.borrowed_non_str_params.contains(v)
    );

    if rhs_is_borrowed_ref && !lhs_is_borrowed_ref {
        out.push('&');
        emit_operand(lhs, indent, ctx, state, out)?;
    } else {
        emit_cmp_operand(lhs, indent, ctx, state, out)?;
    }
    out.push_str(op_str);
    if lhs_is_borrowed_ref && !rhs_is_borrowed_ref {
        out.push('&');
        emit_operand(rhs, indent, ctx, state, out)?;
    } else {
        emit_cmp_operand(rhs, indent, ctx, state, out)?;
    }
    Ok(())
}

fn emit_branch_body(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, false, false, ctx, state, out)
    } else {
        emit_indent(indent, out);
        emit_expr(expr, indent, ctx, state, out)?;
        out.push('\n');
        Ok(())
    }
}

fn emit_branch_body_owned(
    expr: &Expr,
    indent: usize,
    expect_string: bool,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, false, expect_string, ctx, state, out)
    } else {
        emit_indent(indent, out);
        emit_owned_return_expr(expr, indent, expect_string, ctx, state, out)?;
        out.push('\n');
        Ok(())
    }
}

fn is_tight_expr(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(v) => *v >= 0,
        Expr::DecimalLit { mantissa, .. } => *mantissa >= 0,
        Expr::DurationLit { millis, .. } => *millis >= 0,
        Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::Call { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::UnaryNeg(_)
        | Expr::BinOp {
            op:
                BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul,
            ..
        } => true,
        _ => false,
    }
}

fn emit_operand(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if is_tight_expr(expr) {
        emit_expr(expr, indent, ctx, state, out)
    } else {
        out.push('(');
        emit_expr(expr, indent, ctx, state, out)?;
        out.push(')');
        Ok(())
    }
}

/// Emits an operand of a comparison operator (`==`, `!=`, `<`, `<=`, `>`, `>=`)
/// without wrapping negative literals in unnecessary parentheses.
fn emit_cmp_operand(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if is_tight_expr(expr)
        || matches!(
            expr,
            Expr::IntLit(_)
                | Expr::DecimalLit { .. }
                | Expr::DurationLit { .. }
                | Expr::UnaryNot(_)
        )
    {
        emit_expr(expr, indent, ctx, state, out)
    } else {
        out.push('(');
        emit_expr(expr, indent, ctx, state, out)?;
        out.push(')');
        Ok(())
    }
}

/// Emits an operand of a logical operator (`&&`, `||`) without unnecessary parentheses,
/// parenthesizing `||` only when nested directly inside `&&`.
fn emit_logical_operand(
    expr: &Expr,
    parent_is_and: bool,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if parent_is_and && matches!(expr, Expr::BinOp { op: BinOp::Or, .. }) {
        out.push('(');
        emit_expr(expr, indent, ctx, state, out)?;
        out.push(')');
        Ok(())
    } else {
        emit_expr(expr, indent, ctx, state, out)
    }
}

fn emit_indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

/// Mirrors `rust0_master_backend::infer_borrow_first_type` to predict borrow-first ABI.
fn will_backend_borrow_first(rust_ty: &str) -> bool {
    let ty = rust_ty.trim();
    !(ty.is_empty() || ty.starts_with('&') || is_copy_primitive(ty))
}

fn is_copy_primitive(ty: &str) -> bool {
    matches!(
        ty,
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

/// Validates a Rust 2024 identifier and rejects all keywords including `gen`.
fn validate_ident(name: &str, role: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!("{role} name must not be empty"));
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap_or('\0');
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(format!(
            "invalid {role} identifier `{name}`: must start with ASCII letter or `_`"
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!(
            "invalid {role} identifier `{name}`: must be ASCII alphanumeric or `_`"
        ));
    }
    if RUST_2024_KEYWORDS.contains(&name) {
        return Err(format!(
            "invalid {role} identifier `{name}`: collides with Rust 2024 keyword"
        ));
    }
    Ok(())
}

/// Converts a snake_case or mixed identifier into PascalCase.
fn to_pascal_case(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch == '_' || ch == '-' {
            cap_next = true;
        } else if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Produces the canonical static effect trait name matching `rust0_master_backend`.
fn effect_trait_name(effect: &str) -> String {
    let pascal = to_pascal_case(effect);
    if pascal.ends_with("Effect") {
        pascal
    } else {
        format!("{pascal}Effect")
    }
}

/// Returns `true` if `var_name` (respecting shadowing) is assigned within `block`.
fn is_var_assigned_in_block_scoped(var_name: &str, block: &Block) -> bool {
    is_var_assigned_in_slice_scoped(var_name, &block.stmts, block.tail.as_deref())
}

fn is_var_assigned_in_slice_scoped(var_name: &str, stmts: &[Stmt], tail: Option<&Expr>) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if is_var_assigned_in_expr_scoped(var_name, value) {
                    return true;
                }
                if name == var_name {
                    return false;
                }
            }
            Stmt::Assign { name, value, .. } => {
                if name == var_name || is_var_assigned_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                if is_var_assigned_in_expr_scoped(var_name, start)
                    || is_var_assigned_in_expr_scoped(var_name, end)
                    || (var != var_name && is_var_assigned_in_block_scoped(var_name, body))
                {
                    return true;
                }
            }
            Stmt::Return { value, .. } => {
                if is_var_assigned_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::Expr { expr, .. } => {
                if is_var_assigned_in_expr_scoped(var_name, expr) {
                    return true;
                }
            }
        }
    }
    tail.is_some_and(|e| is_var_assigned_in_expr_scoped(var_name, e))
}

fn is_var_assigned_in_expr_scoped(var_name: &str, expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            is_var_assigned_in_expr_scoped(var_name, inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            is_var_assigned_in_expr_scoped(var_name, lhs)
                || is_var_assigned_in_expr_scoped(var_name, rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_var_assigned_in_expr_scoped(var_name, cond)
                || is_var_assigned_in_expr_scoped(var_name, then_expr)
                || is_var_assigned_in_expr_scoped(var_name, else_expr)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => args
            .iter()
            .any(|a| is_var_assigned_in_expr_scoped(var_name, a)),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, fexpr)| is_var_assigned_in_expr_scoped(var_name, fexpr)),
        Expr::Match { scrutinee, arms } => {
            is_var_assigned_in_expr_scoped(var_name, scrutinee)
                || arms
                    .iter()
                    .any(|arm| is_var_assigned_in_expr_scoped(var_name, &arm.body))
        }
        Expr::Block(block) => is_var_assigned_in_block_scoped(var_name, block),
    }
}

/// Returns `true` if `var_name` (respecting shadowing) is referenced within `stmts` or `tail`.
fn is_var_used_in_slice_scoped(var_name: &str, stmts: &[Stmt], tail: Option<&Expr>) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if is_var_used_in_expr_scoped(var_name, value) {
                    return true;
                }
                if name == var_name {
                    return false;
                }
            }
            Stmt::Assign { name, value, .. } => {
                if name == var_name || is_var_used_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                if is_var_used_in_expr_scoped(var_name, start)
                    || is_var_used_in_expr_scoped(var_name, end)
                    || (var != var_name && is_var_used_in_block_scoped(var_name, body))
                {
                    return true;
                }
            }
            Stmt::Return { value, .. } => {
                if is_var_used_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::Expr { expr, .. } => {
                if is_var_used_in_expr_scoped(var_name, expr) {
                    return true;
                }
            }
        }
    }
    tail.is_some_and(|e| is_var_used_in_expr_scoped(var_name, e))
}

fn is_var_used_in_block_scoped(var_name: &str, block: &Block) -> bool {
    is_var_used_in_slice_scoped(var_name, &block.stmts, block.tail.as_deref())
}

fn is_var_used_in_expr_scoped(var_name: &str, expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => false,
        Expr::Var(name) => name == var_name,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            is_var_used_in_expr_scoped(var_name, inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            is_var_used_in_expr_scoped(var_name, lhs) || is_var_used_in_expr_scoped(var_name, rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_var_used_in_expr_scoped(var_name, cond)
                || is_var_used_in_expr_scoped(var_name, then_expr)
                || is_var_used_in_expr_scoped(var_name, else_expr)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            args.iter().any(|a| is_var_used_in_expr_scoped(var_name, a))
        }
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, fexpr)| is_var_used_in_expr_scoped(var_name, fexpr)),
        Expr::Match { scrutinee, arms } => {
            is_var_used_in_expr_scoped(var_name, scrutinee)
                || arms
                    .iter()
                    .any(|arm| is_var_used_in_expr_scoped(var_name, &arm.body))
        }
        Expr::Block(block) => is_var_used_in_block_scoped(var_name, block),
    }
}

/// Returns `true` if emitting `block` will emit a real reference to the `eff` evidence parameter.
fn block_uses_eff(block: &Block, ctx: &LowerCtx<'_>) -> bool {
    for stmt in &block.stmts {
        if stmt_uses_eff(stmt, ctx) {
            return true;
        }
    }
    block.tail.as_deref().is_some_and(|e| expr_uses_eff(e, ctx))
}

fn stmt_uses_eff(stmt: &Stmt, ctx: &LowerCtx<'_>) -> bool {
    match stmt {
        Stmt::Let { value, .. }
        | Stmt::Var { value, .. }
        | Stmt::Assign { value, .. }
        | Stmt::Return { value, .. } => expr_uses_eff(value, ctx),
        Stmt::For {
            start, end, body, ..
        } => expr_uses_eff(start, ctx) || expr_uses_eff(end, ctx) || block_uses_eff(body, ctx),
        Stmt::Expr { expr, .. } => expr_uses_eff(expr, ctx),
    }
}

fn expr_uses_eff(expr: &Expr, ctx: &LowerCtx<'_>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            expr_uses_eff(inner, ctx)
        }
        Expr::BinOp { lhs, rhs, .. } => expr_uses_eff(lhs, ctx) || expr_uses_eff(rhs, ctx),
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_uses_eff(cond, ctx)
                || expr_uses_eff(then_expr, ctx)
                || expr_uses_eff(else_expr, ctx)
        }
        Expr::Call { name, args } => {
            args.iter().any(|a| expr_uses_eff(a, ctx))
                || (ctx.has_eff && ctx.fn_sigs.get(name).is_some_and(|sig| sig.has_effects))
        }
        Expr::Perform {
            effect_name, args, ..
        } => {
            args.iter().any(|a| expr_uses_eff(a, ctx))
                || (ctx.has_eff && ctx.fn_effects.contains(effect_name))
        }
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, fexpr)| expr_uses_eff(fexpr, ctx)),
        Expr::Match { scrutinee, arms } => {
            expr_uses_eff(scrutinee, ctx) || arms.iter().any(|arm| expr_uses_eff(&arm.body, ctx))
        }
        Expr::Block(block) => block_uses_eff(block, ctx),
    }
}

#[path = "p1_rust0_pass.rs"]
mod p1_rust0_pass;
pub use p1_rust0_pass::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowers_pure_function_with_borrow_first_str_and_checked_math() {
        let src = r#"
            fn price_with_tier(tier: Str, base: Int, fee: Int) -> Int {
                if tier == "vip" {
                    base +? fee
                } else {
                    base *? 2 +? fee
                }
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift program");
        let artifact = emit_program_rust0("gift_tier_pricing", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(!artifact.lib_rs.contains("unsafe {"));
        assert!(artifact.hot_path_zero_alloc);
        assert!(
            artifact
                .lib_rs
                .contains("pub fn price_with_tier(tier: &str, base: i128, fee: i128) -> i128")
        );
        assert!(artifact.lib_rs.contains(".checked_add("));
        assert!(artifact.lib_rs.contains(".checked_mul("));
        assert!(artifact.cargo_toml.contains("edition = \"2024\""));
        assert!(artifact.cargo_toml.contains("lto = \"fat\""));
        assert!(artifact.cargo_toml.contains("codegen-units = 1"));
    }

    #[test]
    fn lowers_var_and_for_loop_cleanly_without_unused_warnings() {
        let src = r#"
            fn accumulate_steps(n: Int) -> Int {
                var total: Int = 0;
                for i in 0..n {
                    total = total +? i;
                }
                for unused_idx in 0..3 {
                    total = total +? 1;
                }
                total
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift loop program");
        let artifact = emit_program_rust0("gift_loop_acc", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(artifact.lib_rs.contains("let mut total: i128 = 0_i128;"));
        assert!(artifact.lib_rs.contains("for i in 0_i128..n {"));
        assert!(artifact.lib_rs.contains("for _ in 0_i128..3_i128 {"));
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn lowers_records_enums_and_exhaustive_match_with_derives() {
        let src = r#"
            type Ledger = {
                from_bal: Int,
                to_bal: Int,
            };

            type TxKind = Transfer | Fee | Refund;

            fn apply_tx(ledger: Ledger, kind: TxKind, amt: Int) -> Ledger {
                let next_from: Int = match kind {
                    TxKind.Transfer => ledger.from_bal -? amt,
                    TxKind.Fee => ledger.from_bal -? amt,
                    TxKind.Refund => ledger.from_bal +? amt,
                };
                let next_to: Int = match kind {
                    TxKind.Transfer => ledger.to_bal +? amt,
                    TxKind.Fee => ledger.to_bal,
                    TxKind.Refund => ledger.to_bal -? amt,
                };
                Ledger { from_bal: next_from, to_bal: next_to }
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift record/enum program");
        let artifact = emit_program_rust0("gift_ledger_types", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(
            artifact
                .lib_rs
                .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Ledger")
        );
        assert!(
            artifact
                .lib_rs
                .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum TxKind")
        );
        assert!(
            artifact
                .lib_rs
                .contains("pub fn apply_tx(ledger: &Ledger, kind: &TxKind, amt: i128) -> Ledger")
        );
        assert!(artifact.lib_rs.contains("TxKind::Transfer =>"));
        assert!(artifact.lib_rs.contains("TxKind::Fee =>"));
        assert!(artifact.lib_rs.contains("TxKind::Refund =>"));
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn lowers_design_state_machine_with_align_64_and_guards() {
        let src = r#"
            design EscrowVault {
                state buyer: Int = 1000;
                state seller: Int = 0;

                on Release(amt: Int) when amt > 0 {
                    buyer = buyer -? amt;
                    seller = seller +? amt;
                }

                on Reset {
                    buyer = 1000;
                    seller = 0;
                }

                spec conserves buyer + seller;
                spec must buyer >= 0;
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift design program");
        let artifact = emit_program_rust0("gift_escrow_sm", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(artifact.lib_rs.contains("#[repr(C)]\n#[repr(align(64))]"));
        assert!(artifact.lib_rs.contains("pub struct StepScratch"));
        assert!(artifact.lib_rs.contains("pub struct EscrowVaultState"));
        assert!(artifact.lib_rs.contains("pub enum EscrowVaultEvent"));
        assert!(artifact.lib_rs.contains("Release(i128),"));
        assert!(artifact.lib_rs.contains("Reset,"));
        assert!(artifact.lib_rs.contains("if payload > 0_i128 {"));
        assert!(
            artifact
                .lib_rs
                .contains("self.buyer = self.buyer.checked_sub(payload)")
        );
        assert!(
            artifact
                .lib_rs
                .contains("self.seller = self.seller.checked_add(payload)")
        );
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn lowers_effectful_functions_with_static_evidence_traits_and_calls() {
        let src = r#"
            effect Clock {
                fn now() -> Int;
            }

            effect Audit {
                fn record(val: Int) -> Int;
            }

            fn tag_event(label: Str, amount: Int) -> Int with Clock + Audit {
                let ts: Int = Clock.now();
                let audit_id: Int = Audit.record(amount);
                if label == "urgent" {
                    ts +? audit_id +? amount
                } else {
                    ts +? amount
                }
            }

            fn dispatch_event(label: Str, amount: Int) -> Int with Clock + Audit {
                tag_event(label, amount)
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift effect program");
        let artifact = emit_program_rust0("gift_effect_bridge", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(artifact.lib_rs.contains("pub trait AuditEffect"));
        assert!(artifact.lib_rs.contains("pub trait ClockEffect"));
        assert!(artifact.lib_rs.contains(
            "pub fn tag_event<E: AuditEffect + ClockEffect>(label: &str, amount: i128, eff: &mut E) -> i128"
        ));
        assert!(artifact.lib_rs.contains("<E as ClockEffect>::now(eff)"));
        assert!(
            artifact
                .lib_rs
                .contains("<E as AuditEffect>::record(eff, amount)")
        );
        assert!(artifact.lib_rs.contains("fn now(&mut self) -> i128"));
        assert!(
            artifact
                .lib_rs
                .contains("fn record(&mut self, val: i128) -> i128")
        );
        assert!(artifact.lib_rs.contains("tag_event(label, amount, eff)"));
        assert!(!artifact.lib_rs.contains("dyn "));
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn rejects_rust_2024_gen_keyword_identifier() {
        let src = r#"
            fn gen(x: Int) -> Int {
                x +? 1
            }
        "#;

        let prog = crate::parse(src).expect("parser accepts Gift ident `gen`");
        let err = emit_program_rust0("gift_kw_reject", &prog)
            .expect_err("must reject Rust 2024 reserved keyword `gen`");
        assert!(err.contains("Rust 2024 keyword"));
    }

    #[test]
    fn lowers_function_with_unused_and_shadowed_parameters_cleanly() {
        let src = r#"
            effect Audit {
                fn log(v: Int) -> Int;
            }

            fn zero_params() -> Int {
                42
            }

            fn unused_and_shadowed(unused_a: Int, shadowed: Int, tag: Str) -> Int with Audit {
                let shadowed: Int = 7;
                let unused_local: Int = 99;
                shadowed +? zero_params()
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift unused/shadowed params program");
        let artifact = emit_program_rust0("gift_unused_params", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(artifact.lib_rs.contains("pub fn zero_params() -> i128"));
        assert!(artifact.lib_rs.contains("let _ = &eff;"));
        assert!(artifact.lib_rs.contains("let _ = &unused_a;"));
        assert!(artifact.lib_rs.contains("let _ = &shadowed;"));
        assert!(artifact.lib_rs.contains("let _ = &tag;"));
        assert!(artifact.lib_rs.contains("let _ = &unused_local;"));
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn lowers_unmutated_var_without_unused_mut_warning() {
        let src = r#"
            fn read_only_var(base: Int) -> Int {
                var snapshot: Int = base +? 10;
                snapshot
            }

            fn tail_mutated_var(flag: Bool, base: Int) -> Int {
                var acc: Int = base;
                if flag {
                    acc = acc +? 5;
                    acc
                } else {
                    acc
                }
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift var program");
        let artifact = emit_program_rust0("gift_var_mut", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(artifact.lib_rs.contains("let mut snapshot: i128 = "));
        assert!(artifact.lib_rs.contains("let _ = &mut snapshot;"));
        assert!(artifact.lib_rs.contains("let mut acc: i128 = base;"));
        assert!(artifact.lib_rs.contains("let _ = &mut acc;"));
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn lowers_nested_if_inside_for_inside_match_cleanly() {
        let src = r#"
            type Mode = Fast | Slow;

            fn step_bonus(i: Int) -> Int {
                i +? 1
            }

            fn nested_control(mode: Mode, limit: Int) -> Int {
                var acc: Int = 0;
                match mode {
                    Mode.Fast => {
                        for i in 0..limit {
                            if i > 1 {
                                acc = acc +? step_bonus(i);
                            } else {
                                acc = acc +? 1;
                            }
                        }
                        acc
                    },
                    Mode.Slow => {
                        for i in 0..limit {
                            if i == 0 {
                                acc = acc +? 2;
                            } else {
                                acc = acc +? i;
                            }
                        }
                        acc
                    }
                }
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift nested control-flow program");
        let artifact = emit_program_rust0("gift_nested_ctrl", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(artifact.lib_rs.contains("match mode {"));
        assert!(!artifact.lib_rs.contains("match (mode)"));
        assert!(artifact.lib_rs.contains("if i > 1_i128 {"));
        assert!(!artifact.lib_rs.contains("if (i > 1_i128)"));
        assert!(artifact.lib_rs.contains("Mode::Fast => {"));
        assert!(artifact.lib_rs.contains("Mode::Slow => {"));
        assert!(artifact.lib_rs.contains("for i in 0_i128..limit {"));
        assert!(artifact.lib_rs.contains("step_bonus(i)"));
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn lowers_decimal_and_duration_literals_with_module_and_use() {
        let src = r#"
            module finance.settlement;
            use std.time;

            fn compute_fee_window(multiplier: Int) -> Int {
                let price: Decimal = 10.50d;
                let rebate: Decimal = 2.25d;
                let timeout: Duration = 30s;
                let grace: Duration = 500ms;
                let net: Int = (price -? rebate) *? multiplier;
                if timeout > grace {
                    net +? timeout +? grace
                } else {
                    net
                }
            }
        "#;

        let prog = crate::parse(src).expect("valid Gift decimal/duration program");
        let artifact = emit_program_rust0("gift_dec_dur", &prog).expect("rust0 emit");

        assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
        assert!(artifact.lib_rs.contains("let price: i128 = 1050_i128;"));
        assert!(artifact.lib_rs.contains("let rebate: i128 = 225_i128;"));
        assert!(artifact.lib_rs.contains("let timeout: i128 = 30000_i128;"));
        assert!(artifact.lib_rs.contains("let grace: i128 = 500_i128;"));
        assert!(artifact.lib_rs.contains("if timeout > grace {"));
        assert!(!artifact.lib_rs.contains("if (timeout > grace)"));
        assert!(artifact.hot_path_zero_alloc);
    }

    #[test]
    fn omits_copy_derive_transitively_for_str_text_and_clones_non_copy_match_returns() {
        let src = r#"
            type Mode = Primary | Fallback;
            type Inner = { label: Str, code: Int };
            type Outer = { inner: Inner, tag: Text };

            fn select_outer(mode: Mode, a: Outer, b: Outer) -> Outer {
                match mode {
                    Mode.Primary => a,
                    Mode.Fallback => b,
                }
            }

            fn make_label(flag: Bool, fallback: Str) -> Str {
                let prefix: Str = "ok";
                let _rec: Inner = Inner { label: "lit", code: 1 };
                if flag {
                    prefix
                } else {
                    fallback
                }
            }
        "#;

        let prog = crate::parse(src).expect("valid non-Copy record/Str program");
        let artifact = emit_program_rust0("gift_non_copy_str", &prog).expect("rust0 emit");

        assert!(
            artifact
                .lib_rs
                .contains("#[derive(Debug, Clone, PartialEq, Eq)]\npub struct Inner")
        );
        assert!(
            artifact
                .lib_rs
                .contains("#[derive(Debug, Clone, PartialEq, Eq)]\npub struct Outer")
        );
        assert!(
            !artifact
                .lib_rs
                .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Inner")
        );
        assert!(
            !artifact
                .lib_rs
                .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Outer")
        );
        assert!(
            artifact
                .lib_rs
                .contains("Mode::Primary => Clone::clone(a),")
        );
        assert!(
            artifact
                .lib_rs
                .contains("Mode::Fallback => Clone::clone(b),")
        );
        assert!(
            artifact
                .lib_rs
                .contains("pub fn make_label(flag: bool, fallback: &str) -> String")
        );
        assert!(
            artifact
                .lib_rs
                .contains("let prefix: String = \"ok\".to_string();")
        );
        assert!(artifact.lib_rs.contains("label: \"lit\".to_string()"));
        assert!(artifact.lib_rs.contains("fallback.to_string()"));
    }

    #[test]
    fn aligns_mixed_scale_decimals_and_rejects_undeclared_effects() {
        let dec_src = r#"
            fn add_mixed_scale() -> Int {
                let a: Decimal = 10.5d;
                let b: Decimal = 2.25d;
                a +? b
            }
        "#;
        let dec_prog = crate::parse(dec_src).expect("mixed scale decimal program");
        let dec_art = emit_program_rust0("gift_mixed_dec", &dec_prog).expect("rust0 emit");
        assert!(dec_art.lib_rs.contains("fn gift_decimal_rescale("));
        assert!(
            dec_art
                .lib_rs
                .contains("gift_decimal_rescale(a, 1_u8, 2_u8).checked_add(b)")
        );

        let bad_eff_src = r#"
            effect Audit {
                fn record(val: Int) -> Int;
            }

            fn missing_effect(x: Int) -> Int {
                Audit.record(x)
            }
        "#;
        let bad_eff_prog = crate::parse(bad_eff_src).expect("undeclared effect program");
        let err = emit_program_rust0("gift_bad_eff", &bad_eff_prog)
            .expect_err("undeclared effect perform must fail compilation");
        assert!(err.contains("E-EFF-UNDECLARED"));
    }
}
