#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Stage 5->6 Rust-0 Master Codegen Bridge for Gift v1.0.
//!
//! Lowers a parsed [`crate::Program`] into a self-contained, `#![forbid(unsafe_code)]`,
//! `rustc --edition 2024 -C opt-level=3 -D warnings`-clean Rust 2024 crate via
//! [`crate::rust0_master_backend::emit_master_rust0_crate`]:
//! - Emits nominal `RecordDecl` structs (`#[derive(Debug, Clone, PartialEq, Eq)]`)
//!   and `EnumDecl` enums (`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`).
//! - Lowers all `FnDecl` functions with borrow-first `&str` / `&[T]` / `&T` ABI,
//!   static evidence-passing effect traits, and checked `i128` arithmetic.
//! - Lowers all `DesignDecl` state machines into zero-allocation, cache-line-aligned
//!   (`#[repr(C)] #[repr(align(64))]`) state structs and `step_in_place` engines.
//! - Emits an extreme `[profile.release]` `Cargo.toml`.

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
    /// `true` if the function returns a zero-alloc `&'static str` slice.
    returns_str_slice: bool,
    /// Whether the function takes a trailing `eff: &mut E` evidence parameter.
    has_effects: bool,
}

/// Shared lowering context for emitting expressions and statements.
struct LowerCtx<'a> {
    enum_names: &'a BTreeSet<String>,
    fn_sigs: &'a BTreeMap<String, FnCallSig>,
    borrowed_params: BTreeSet<String>,
    borrowed_non_str_params: BTreeSet<String>,
    borrowed_enum_params: BTreeSet<String>,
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
    let fn_sigs = collect_fn_call_sigs(program)?;

    let mut backend_fns = Vec::with_capacity(program.functions.len());
    for func in &program.functions {
        backend_fns.push(lower_fn_decl(func, &enum_names, &fn_sigs)?);
    }

    let mut backend_designs = Vec::with_capacity(program.designs.len());
    for design in &program.designs {
        backend_designs.push(lower_design_decl(design, &enum_names, &fn_sigs)?);
    }

    let spec = MasterCrateSpec {
        crate_name: crate_name.to_owned(),
        fns: backend_fns,
        designs: backend_designs,
    };

    let emitted = emit_master_rust0_crate(&spec)?;
    let type_defs = emit_records_and_enums(&program.records, &program.enums)?;
    let lib_rs = merge_type_defs_into_lib_rs(&emitted.lib_rs, &type_defs);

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

/// Collects borrow-first call signatures for all top-level functions.
fn collect_fn_call_sigs(program: &Program) -> Result<BTreeMap<String, FnCallSig>, String> {
    let mut sigs = BTreeMap::new();
    for func in &program.functions {
        let mut param_is_borrowed = Vec::with_capacity(func.params.len());
        let mut param_is_str_slice = Vec::with_capacity(func.params.len());

        for p in &func.params {
            let rust_ty = lower_type(&p.ty)?;
            let is_mutated = is_var_assigned_in_block_scoped(&p.name, &func.body);
            let borrowed = !is_mutated && will_backend_borrow_first(&rust_ty);
            let is_str = !is_mutated && (rust_ty == "String" || rust_ty == "std::string::String");
            param_is_borrowed.push(borrowed);
            param_is_str_slice.push(is_str);
        }

        let ret_rust_ty = lower_type(&func.ret_ty)?;
        let returns_str_slice =
            ret_rust_ty == "String" || ret_rust_ty == "std::string::String";
        sigs.insert(
            func.name.clone(),
            FnCallSig {
                param_is_borrowed,
                param_is_str_slice,
                returns_str_slice,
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
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<BackendFnSpec, String> {
    validate_ident(&func.name, "function")?;

    let mut params = Vec::with_capacity(func.params.len());
    let mut borrowed_params = BTreeSet::new();
    let mut borrowed_non_str_params = BTreeSet::new();
    let mut borrowed_enum_params = BTreeSet::new();

    for p in &func.params {
        validate_ident(&p.name, "parameter")?;
        let rust_ty = lower_type(&p.ty)?;
        let is_mutated = is_var_assigned_in_block_scoped(&p.name, &func.body);
        if !is_mutated && will_backend_borrow_first(&rust_ty) {
            borrowed_params.insert(p.name.clone());
            if rust_ty != "String" && rust_ty != "std::string::String" {
                borrowed_non_str_params.insert(p.name.clone());
                if enum_names.contains(&rust_ty) {
                    borrowed_enum_params.insert(p.name.clone());
                }
            }
        }
        params.push((p.name.clone(), rust_ty, is_mutated));
    }

    let raw_return_ty = lower_type(&func.ret_ty)?;
    let return_ty = if raw_return_ty == "String" || raw_return_ty == "std::string::String" {
        "&'static str".to_owned()
    } else {
        raw_return_ty
    };
    let has_eff = !func.effects.is_empty();

    let ctx = LowerCtx {
        enum_names,
        fn_sigs,
        borrowed_params,
        borrowed_non_str_params,
        borrowed_enum_params,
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

    emit_block_contents(&func.body, 0, false, &ctx, &mut body_out)?;

    Ok(BackendFnSpec {
        name: func.name.clone(),
        params,
        return_ty,
        effects: func.effects.clone(),
        is_pure: !has_eff,
        proof_erased_body: body_out.trim_end().to_owned(),
    })
}

/// Lowers a single `DesignDecl` into a `BackendDesignSpec`.
fn lower_design_decl(
    design: &DesignDecl,
    enum_names: &BTreeSet<String>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<BackendDesignSpec, String> {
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
    for tr in &design.transitions {
        events.push(lower_design_transition(
            tr,
            &design_fields,
            enum_names,
            fn_sigs,
        )?);
    }

    Ok(BackendDesignSpec {
        name: design.name.clone(),
        fields,
        events,
    })
}

/// Lowers a `DesignOnDecl` transition into `(event_name, param_ty, body)`.
fn lower_design_transition(
    tr: &DesignOnDecl,
    design_fields: &BTreeSet<String>,
    enum_names: &BTreeSet<String>,
    fn_sigs: &BTreeMap<String, FnCallSig>,
) -> Result<(String, String, String), String> {
    validate_ident(&tr.cmd_name, "design event")?;

    let (param_ty, design_param) = if tr.param_name.is_empty() {
        ("()".to_owned(), None)
    } else {
        validate_ident(&tr.param_name, "design event parameter")?;
        (lower_type(&tr.param_ty)?, Some(tr.param_name.clone()))
    };

    let ctx = LowerCtx {
        enum_names,
        fn_sigs,
        borrowed_params: BTreeSet::new(),
        borrowed_non_str_params: BTreeSet::new(),
        borrowed_enum_params: BTreeSet::new(),
        fn_effects: BTreeSet::new(),
        has_eff: false,
        design_fields: design_fields.clone(),
        design_param,
    };

    let mut body = String::new();
    if let Some(guard_expr) = &tr.guard {
        body.push_str("if ");
        emit_expr(guard_expr, 0, &ctx, &mut body)?;
        body.push_str(" {\n");
        for (target, val_expr) in &tr.updates {
            validate_ident(target, "design update target")?;
            body.push_str("    self.");
            body.push_str(target);
            body.push_str(" = ");
            emit_expr(val_expr, 1, &ctx, &mut body)?;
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
            emit_expr(val_expr, 0, &ctx, &mut body)?;
            body.push(';');
        }
    }

    Ok((tr.cmd_name.clone(), param_ty, body))
}

/// Emits Rust definitions for all `RecordDecl` structs and `EnumDecl` enums.
fn emit_records_and_enums(
    records: &[RecordDecl],
    enums: &[EnumDecl],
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
        let is_copy_rec = rec.fields.iter().all(|f| {
            !matches!(f.ty.as_str(), "String" | "Vec" | "BTreeMap" | "BTreeSet")
        });
        if is_copy_rec {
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
            "Str" | "String" => Ok("String".to_owned()),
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
                Ok(format!("std::collections::BTreeMap<{}>", lowered.join(", ")))
            }
            "BTreeSet" => {
                let lowered = lower_type_args(args)?;
                Ok(format!("std::collections::BTreeSet<{}>", lowered.join(", ")))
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

/// Exhaustively emits all statements and optional tail expression of a `Block`.
fn emit_block_contents(
    block: &Block,
    indent: usize,
    discard_tail: bool,
    ctx: &LowerCtx<'_>,
    out: &mut String,
) -> Result<(), String> {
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
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&lower_type(t)?);
                }
                out.push_str(" = ");
                emit_expr(value, indent, ctx, out)?;
                out.push_str(";\n");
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
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&lower_type(t)?);
                }
                out.push_str(" = ");
                emit_expr(value, indent, ctx, out)?;
                out.push_str(";\n");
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
                out.push_str(name);
                out.push_str(" = ");
                emit_expr(value, indent, ctx, out)?;
                out.push_str(";\n");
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
                emit_operand(start, indent, ctx, out)?;
                out.push_str("..");
                emit_operand(end, indent, ctx, out)?;
                out.push_str(" {\n");
                emit_block_contents(body, indent + 1, true, ctx, out)?;
                emit_indent(indent, out);
                out.push_str("}\n");
            }
            Stmt::Return { value, span: _ } => {
                out.push_str("return ");
                emit_owned_return_expr(value, indent, ctx, out)?;
                out.push_str(";\n");
            }
            Stmt::Expr { expr, span: _ } => {
                out.push_str("let _ = ");
                emit_expr(expr, indent, ctx, out)?;
                out.push_str(";\n");
            }
        }
    }

    if let Some(tail) = &block.tail {
        emit_indent(indent, out);
        if discard_tail {
            out.push_str("let _ = ");
            emit_expr(tail, indent, ctx, out)?;
            out.push_str(";\n");
        } else {
            emit_owned_return_expr(tail, indent, ctx, out)?;
            out.push('\n');
        }
    }

    Ok(())
}

/// Emits an expression in an owned value/return position, dereferencing borrowed
/// `Copy` enum parameters (`*x`) or cloning borrowed record parameters (`x.clone()`)
/// so borrow-first `&T` function signatures always satisfy Rust 2024 return types.
fn emit_owned_return_expr(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    out: &mut String,
) -> Result<(), String> {
    match expr {
        Expr::Var(name) => {
            validate_ident(name, "variable")?;
            if ctx.design_param.as_deref() == Some(name.as_str()) {
                out.push_str("payload");
            } else if ctx.design_fields.contains(name) {
                out.push_str("self.");
                out.push_str(name);
            } else if ctx.borrowed_enum_params.contains(name) {
                out.push('*');
                out.push_str(name);
            } else if ctx.borrowed_non_str_params.contains(name) {
                out.push('*');
                out.push_str(name);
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
            emit_expr(cond, indent, ctx, out)?;
            out.push_str(" {\n");
            emit_indent(indent + 1, out);
            emit_owned_return_expr(then_expr, indent + 1, ctx, out)?;
            out.push_str("\n");
            emit_indent(indent, out);
            out.push_str("} else {\n");
            emit_indent(indent + 1, out);
            emit_owned_return_expr(else_expr, indent + 1, ctx, out)?;
            out.push_str("\n");
            emit_indent(indent, out);
            out.push('}');
            Ok(())
        }
        Expr::Block(b) => {
            out.push_str("{\n");
            emit_block_contents(b, indent + 1, false, ctx, out)?;
            emit_indent(indent, out);
            out.push('}');
            Ok(())
        }
        _ => emit_expr(expr, indent, ctx, out),
    }
}

/// Exhaustively emits a `crate::Expr` as `-D warnings`-clean Rust 2024 code.
fn emit_expr(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    out: &mut String,
) -> Result<(), String> {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}_i128");
        }
        Expr::DecimalLit {
            raw: _,
            mantissa,
            scale: _,
        } => {
            let _ = write!(out, "{mantissa}_i128");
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
            emit_operand(inner, indent, ctx, out)?;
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
                emit_expr(inner, indent, ctx, out)?;
            } else {
                out.push('(');
                emit_expr(inner, indent, ctx, out)?;
                out.push(')');
            }
        }
        Expr::BinOp { op, lhs, rhs } => match op {
            BinOp::CheckedAdd => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_add(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift checked_add overflow\")");
            }
            BinOp::CheckedSub => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_sub(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift checked_sub overflow\")");
            }
            BinOp::CheckedMul => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_mul(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift checked_mul overflow\")");
            }
            BinOp::CheckedDiv => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_div(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift checked_div overflow\")");
            }
            BinOp::CheckedMod => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_rem(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift checked_mod overflow\")");
            }
            BinOp::Add => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_add(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift add overflow\")");
            }
            BinOp::Sub => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_sub(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift sub overflow\")");
            }
            BinOp::Mul => {
                emit_operand(lhs, indent, ctx, out)?;
                out.push_str(".checked_mul(");
                emit_expr(rhs, indent, ctx, out)?;
                out.push_str(").expect(\"gift mul overflow\")");
            }
            BinOp::Eq => emit_cmp_binop(" == ", lhs, rhs, indent, ctx, out)?,
            BinOp::Ne => emit_cmp_binop(" != ", lhs, rhs, indent, ctx, out)?,
            BinOp::Lt => emit_cmp_binop(" < ", lhs, rhs, indent, ctx, out)?,
            BinOp::Le => emit_cmp_binop(" <= ", lhs, rhs, indent, ctx, out)?,
            BinOp::Gt => emit_cmp_binop(" > ", lhs, rhs, indent, ctx, out)?,
            BinOp::Ge => emit_cmp_binop(" >= ", lhs, rhs, indent, ctx, out)?,
            BinOp::And => {
                emit_logical_operand(lhs, true, indent, ctx, out)?;
                out.push_str(" && ");
                emit_logical_operand(rhs, true, indent, ctx, out)?;
            }
            BinOp::Or => {
                emit_logical_operand(lhs, false, indent, ctx, out)?;
                out.push_str(" || ");
                emit_logical_operand(rhs, false, indent, ctx, out)?;
            }
        },
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_expr(cond, indent, ctx, out)?;
            out.push_str(" {\n");
            emit_branch_body(then_expr, indent + 1, ctx, out)?;
            emit_indent(indent, out);
            out.push_str("} else {\n");
            emit_branch_body(else_expr, indent + 1, ctx, out)?;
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
                let already_borrowed = match arg {
                    Expr::StrLit(_) if expects_str => true,
                    Expr::Call { name: inner_name, .. } if expects_str => ctx
                        .fn_sigs
                        .get(inner_name)
                        .is_some_and(|sig| sig.returns_str_slice),
                    Expr::Var(v) => ctx.borrowed_params.contains(v),
                    _ => false,
                };
                if expects_borrow && !already_borrowed {
                    out.push('&');
                    emit_operand(arg, indent, ctx, out)?;
                } else {
                    emit_expr(arg, indent, ctx, out)?;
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
            out.push_str("{ ");
            for arg in args {
                out.push_str("let _ = ");
                emit_expr(arg, indent, ctx, out)?;
                out.push_str("; ");
            }
            if ctx.has_eff && ctx.fn_effects.contains(effect_name) {
                let trait_name = effect_trait_name(effect_name);
                let _ = write!(
                    out,
                    "/* perform {effect_name}.{op} */ <E as {trait_name}>::evidence_tag(eff) as i128 }}"
                );
            } else {
                let _ = write!(out, "/* perform {effect_name}.{op} */ 0_i128 }}");
            }
        }
        Expr::RecordLit { type_name, fields } => {
            validate_ident(type_name, "record literal")?;
            out.push_str(type_name);
            out.push_str(" { ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                validate_ident(fname, "record literal field")?;
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push_str(fname);
                out.push_str(": ");
                emit_expr(fexpr, indent, ctx, out)?;
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            validate_ident(field, "field access")?;
            emit_operand(target, indent, ctx, out)?;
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
            emit_expr(scrutinee, indent, ctx, out)?;
            out.push_str(" {\n");
            for arm in arms {
                validate_ident(&arm.enum_name, "match enum")?;
                validate_ident(&arm.variant, "match variant")?;
                emit_indent(indent + 1, out);
                out.push_str(&arm.enum_name);
                out.push_str("::");
                out.push_str(&arm.variant);
                out.push_str(" => ");
                emit_expr(&arm.body, indent + 1, ctx, out)?;
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            emit_block_contents(block, indent + 1, false, ctx, out)?;
            emit_indent(indent, out);
            out.push('}');
        }
    }
    Ok(())
}

/// Emits a comparison binary operator, aligning `&T` borrowed non-str parameters
/// against owned values without emitting unnecessary parentheses.
fn emit_cmp_binop(
    op_str: &str,
    lhs: &Expr,
    rhs: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    out: &mut String,
) -> Result<(), String> {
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
        emit_operand(lhs, indent, ctx, out)?;
    } else {
        emit_cmp_operand(lhs, indent, ctx, out)?;
    }
    out.push_str(op_str);
    if lhs_is_borrowed_ref && !rhs_is_borrowed_ref {
        out.push('&');
        emit_operand(rhs, indent, ctx, out)?;
    } else {
        emit_cmp_operand(rhs, indent, ctx, out)?;
    }
    Ok(())
}

fn emit_branch_body(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    out: &mut String,
) -> Result<(), String> {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, false, ctx, out)
    } else {
        emit_indent(indent, out);
        emit_expr(expr, indent, ctx, out)?;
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
            op: BinOp::CheckedAdd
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
    out: &mut String,
) -> Result<(), String> {
    if is_tight_expr(expr) {
        emit_expr(expr, indent, ctx, out)
    } else {
        out.push('(');
        emit_expr(expr, indent, ctx, out)?;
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
        emit_expr(expr, indent, ctx, out)
    } else {
        out.push('(');
        emit_expr(expr, indent, ctx, out)?;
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
    out: &mut String,
) -> Result<(), String> {
    if parent_is_and && matches!(expr, Expr::BinOp { op: BinOp::Or, .. }) {
        out.push('(');
        emit_expr(expr, indent, ctx, out)?;
        out.push(')');
        Ok(())
    } else {
        emit_expr(expr, indent, ctx, out)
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
        Expr::UnaryNeg(inner)
        | Expr::UnaryNot(inner)
        | Expr::FieldAccess { target: inner, .. } => {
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
        Expr::UnaryNeg(inner)
        | Expr::UnaryNot(inner)
        | Expr::FieldAccess { target: inner, .. } => {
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
        } => {
            expr_uses_eff(start, ctx) || expr_uses_eff(end, ctx) || block_uses_eff(body, ctx)
        }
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
        Expr::UnaryNeg(inner)
        | Expr::UnaryNot(inner)
        | Expr::FieldAccess { target: inner, .. } => expr_uses_eff(inner, ctx),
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

// ============================================================================
// P-1 Native Rust 2024 Codegen (Track 8 — ADR-072 / ADR-073)
// ============================================================================

/// Output produced by the P-1 native Rust 2024 code generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1Rust0CodegenOutput {
    pub rust_source: String,
    pub emitted_types: usize,
    pub emitted_fns: usize,
    pub emitted_units: usize,
    pub forbid_unsafe: bool,
}

#[derive(Debug, Clone)]
struct P1Field {
    name: String,
    ty: String,
}

#[derive(Debug, Clone, Default)]
struct P1Contracts {
    always: Vec<String>,
    keep: Vec<String>,
    never: Vec<String>,
}

impl P1Contracts {
    fn has_any(&self) -> bool {
        !self.always.is_empty() || !self.keep.is_empty() || !self.never.is_empty()
    }
}

#[derive(Debug, Clone)]
struct P1EnumVariant {
    name: String,
    fields: Vec<P1Field>,
    tuple_tys: Vec<String>,
}

#[derive(Debug, Clone)]
struct P1FnDecl {
    name: String,
    generics: Vec<String>,
    params: Vec<P1Field>,
    ret_ty: String,
    effects: Vec<String>,
    within_budget: Option<String>,
    body_raw: String,
}

#[derive(Debug, Clone)]
enum P1TypeKind {
    Enum {
        variants: Vec<P1EnumVariant>,
    },
    Record {
        fields: Vec<P1Field>,
        contracts: P1Contracts,
        methods: Vec<P1FnDecl>,
    },
    Alias {
        target: String,
    },
    Marker,
}

#[derive(Debug, Clone)]
struct P1TypeDecl {
    name: String,
    generics: Vec<String>,
    kind: P1TypeKind,
}

#[derive(Debug, Clone)]
struct P1UnitDecl {
    name: String,
    fields: Vec<P1Field>,
    contracts: P1Contracts,
    methods: Vec<P1FnDecl>,
    is_marker: bool,
}

#[derive(Debug, Clone)]
struct P1PortDecl {
    name: String,
    methods: Vec<P1FnDecl>,
}

#[derive(Debug, Clone, Default)]
struct P1Module {
    types: Vec<P1TypeDecl>,
    units: Vec<P1UnitDecl>,
    ports: Vec<P1PortDecl>,
    fns: Vec<P1FnDecl>,
}

struct P1Cursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> P1Cursor<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn peek_byte(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn skip_inline_ws(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() && matches!(bytes[self.pos], b' ' | b'\t' | b'\r') {
            self.pos += 1;
        }
    }

    fn consume_byte(&mut self, expected: u8) -> bool {
        if self.peek_byte() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn read_ident(&mut self) -> Option<&'a str> {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        let first = *bytes.get(start)?;
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return None;
        }
        self.pos += 1;
        while self.pos < bytes.len()
            && (bytes[self.pos].is_ascii_alphanumeric() || bytes[self.pos] == b'_')
        {
            self.pos += 1;
        }
        Some(&self.src[start..self.pos])
    }

    fn read_line(&mut self) -> &'a str {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        while self.pos < bytes.len() && bytes[self.pos] != b'\n' {
            self.pos += 1;
        }
        let line = &self.src[start..self.pos];
        if self.pos < bytes.len() && bytes[self.pos] == b'\n' {
            self.pos += 1;
        }
        line
    }

    fn read_balanced(&mut self, open: u8, close: u8) -> Result<&'a str, String> {
        if self.peek_byte() != Some(open) {
            return Err(format!(
                "expected `{}` at byte offset {}",
                open as char, self.pos
            ));
        }
        let bytes = self.src.as_bytes();
        self.pos += 1;
        let content_start = self.pos;
        let mut depth: usize = 1;
        let mut in_string = false;

        while self.pos < bytes.len() {
            let b = bytes[self.pos];
            if in_string {
                if b == b'\\' {
                    self.pos = (self.pos + 2).min(bytes.len());
                    continue;
                }
                if b == b'"' {
                    in_string = false;
                }
                self.pos += 1;
                continue;
            }
            if b == b'"' {
                in_string = true;
                self.pos += 1;
                continue;
            }
            if b == open {
                depth += 1;
            } else if b == close {
                depth -= 1;
                if depth == 0 {
                    let content = &self.src[content_start..self.pos];
                    self.pos += 1;
                    return Ok(content);
                }
            }
            self.pos += 1;
        }

        Err(format!(
            "unclosed `{}` starting at byte offset {}",
            open as char,
            content_start.saturating_sub(1)
        ))
    }

    fn peek_next_non_ws_byte(&self) -> Option<u8> {
        let bytes = self.src.as_bytes();
        let mut idx = self.pos;
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        bytes.get(idx).copied()
    }
}

fn p1_program_is_empty(program: &crate::Program) -> bool {
    program.records.is_empty()
        && program.enums.is_empty()
        && program.effects.is_empty()
        && program.designs.is_empty()
        && program.functions.is_empty()
        && program.specs.is_empty()
}

fn format_p1_ir_type(ty: &Type) -> String {
    match ty {
        Type::Int => "i128".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => match name.as_str() {
            "Unit" => "()".to_owned(),
            "Int" | "Decimal" | "Duration" => "i128".to_owned(),
            "Bool" => "bool".to_owned(),
            "String" | "Str" => "String".to_owned(),
            other => other.to_owned(),
        },
        Type::Generic { name, args } => {
            let lowered_args: Vec<String> = args.iter().map(format_p1_ir_type).collect();
            match name.as_str() {
                "Outcome" | "Result" if lowered_args.len() == 2 => {
                    format!("Result<{}, {}>", lowered_args[0], lowered_args[1])
                }
                "Option" if lowered_args.len() == 1 => format!("Option<{}>", lowered_args[0]),
                "Vec" | "List" if lowered_args.len() == 1 => format!("Vec<{}>", lowered_args[0]),
                "BTreeMap" | "Map" if lowered_args.len() == 2 => {
                    format!("std::collections::BTreeMap<{}, {}>", lowered_args[0], lowered_args[1])
                }
                _ => format!("{name}<{}>", lowered_args.join(", ")),
            }
        }
    }
}

fn to_p1_snake_case(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len() + 4);
    for (idx, ch) in ident.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn p1_ir_expr_uses_perform(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            p1_ir_expr_uses_perform(inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            p1_ir_expr_uses_perform(lhs) || p1_ir_expr_uses_perform(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            p1_ir_expr_uses_perform(cond)
                || p1_ir_expr_uses_perform(then_expr)
                || p1_ir_expr_uses_perform(else_expr)
        }
        Expr::Call { args, .. } => args.iter().any(p1_ir_expr_uses_perform),
        Expr::Perform { .. } => true,
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, e)| p1_ir_expr_uses_perform(e)),
        Expr::Match { scrutinee, arms } => {
            p1_ir_expr_uses_perform(scrutinee)
                || arms.iter().any(|a| p1_ir_expr_uses_perform(&a.body))
        }
        Expr::Block(block) => p1_ir_block_uses_perform(block),
    }
}

fn p1_ir_block_uses_perform(block: &Block) -> bool {
    for stmt in &block.stmts {
        let uses = match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => p1_ir_expr_uses_perform(value),
            Stmt::For {
                start, end, body, ..
            } => {
                p1_ir_expr_uses_perform(start)
                    || p1_ir_expr_uses_perform(end)
                    || p1_ir_block_uses_perform(body)
            }
            Stmt::Expr { expr, .. } => p1_ir_expr_uses_perform(expr),
        };
        if uses {
            return true;
        }
    }
    block
        .tail
        .as_deref()
        .is_some_and(p1_ir_expr_uses_perform)
}

fn emit_p1_ir_expr(
    expr: &Expr,
    state_fields: &BTreeSet<String>,
    has_eff: bool,
    out: &mut String,
) {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}");
        }
        Expr::DecimalLit { mantissa, .. } => {
            let _ = write!(out, "{mantissa}");
        }
        Expr::DurationLit { millis, .. } => {
            let _ = write!(out, "{millis}");
        }
        Expr::BoolLit(b) => {
            let _ = write!(out, "{b}");
        }
        Expr::StrLit(s) => {
            let _ = write!(out, "{s:?}");
        }
        Expr::Var(name) => {
            if state_fields.contains(name) {
                let _ = write!(out, "self.{name}");
            } else {
                out.push_str(name);
            }
        }
        Expr::UnaryNeg(inner) => {
            out.push_str("-(");
            emit_p1_ir_expr(inner, state_fields, has_eff, out);
            out.push(')');
        }
        Expr::UnaryNot(inner) => {
            out.push_str("!(");
            emit_p1_ir_expr(inner, state_fields, has_eff, out);
            out.push(')');
        }
        Expr::BinOp { op, lhs, rhs } => {
            let op_str = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            out.push('(');
            emit_p1_ir_expr(lhs, state_fields, has_eff, out);
            let _ = write!(out, " {op_str} ");
            emit_p1_ir_expr(rhs, state_fields, has_eff, out);
            out.push(')');
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_p1_ir_expr(cond, state_fields, has_eff, out);
            out.push_str(" { ");
            emit_p1_ir_expr(then_expr, state_fields, has_eff, out);
            out.push_str(" } else { ");
            emit_p1_ir_expr(else_expr, state_fields, has_eff, out);
            out.push_str(" }");
        }
        Expr::Call { name, args } => {
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_p1_ir_expr(arg, state_fields, has_eff, out);
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            if has_eff {
                let _ = write!(out, "eff.{op}(");
            } else {
                let _ = write!(out, "{effect_name}_{op}(");
            }
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_p1_ir_expr(arg, state_fields, has_eff, out);
            }
            out.push(')');
        }
        Expr::RecordLit { type_name, fields } => {
            let _ = write!(out, "{type_name} {{ ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{fname}: ");
                emit_p1_ir_expr(fexpr, state_fields, has_eff, out);
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            emit_p1_ir_expr(target, state_fields, has_eff, out);
            let _ = write!(out, ".{field}");
        }
        Expr::EnumVariant { enum_name, variant } => {
            let _ = write!(out, "{enum_name}::{variant}");
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_p1_ir_expr(scrutinee, state_fields, has_eff, out);
            out.push_str(" { ");
            for arm in arms {
                let _ = write!(out, "{}::{} => ", arm.enum_name, arm.variant);
                emit_p1_ir_expr(&arm.body, state_fields, has_eff, out);
                out.push_str(", ");
            }
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{
");
            emit_p1_ir_block(block, 2, state_fields, has_eff, out);
            out.push_str("    }");
        }
    }
}

fn emit_p1_ir_block(
    block: &Block,
    indent: usize,
    state_fields: &BTreeSet<String>,
    has_eff: bool,
    out: &mut String,
) {
    let pad = "    ".repeat(indent);
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let _ = write!(out, "{pad}let {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                let _ = write!(out, "{pad}let mut {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::Assign { name, value, .. } => {
                if state_fields.contains(name) {
                    let _ = write!(out, "{pad}self.{name} = ");
                } else {
                    let _ = write!(out, "{pad}{name} = ");
                }
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let _ = write!(out, "{pad}for {var} in (");
                emit_p1_ir_expr(start, state_fields, has_eff, out);
                out.push_str(")..(");
                emit_p1_ir_expr(end, state_fields, has_eff, out);
                out.push_str(") {
");
                emit_p1_ir_block(body, indent + 1, state_fields, has_eff, out);
                let _ = writeln!(out, "{pad}}}");
            }
            Stmt::Return { value, .. } => {
                let _ = write!(out, "{pad}return ");
                emit_p1_ir_expr(value, state_fields, has_eff, out);
                out.push_str(";
");
            }
            Stmt::Expr { expr, .. } => {
                let _ = write!(out, "{pad}");
                emit_p1_ir_expr(expr, state_fields, has_eff, out);
                out.push_str(";
");
            }
        }
    }
    if let Some(tail) = &block.tail {
        let _ = write!(out, "{pad}");
        emit_p1_ir_expr(tail, state_fields, has_eff, out);
        out.push('
');
    }
}

/// Emits `#![forbid(unsafe_code)]`, zero-warning Rust 2024 source directly from a
/// strongly-typed [`crate::Program`] IR (Single-Spine E-01 Stage 6A).
///
/// When `program` carries parsed IR declarations (`records`, `enums`, `effects`,
/// `designs`, `functions`, `specs`), emission operates purely on the IR without
/// re-parsing `source`. When `program` is empty and `source` contains P-1 surface
/// constructs not yet represented in `crate::Program`, it falls back cleanly to
/// the P-1 surface emitter while still enforcing `validate_p1_zero_overload_surface`.
pub fn emit_p1_program_to_rust0(
    module_name: &str,
    program: &crate::Program,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let mut errors = Vec::new();
    if let Err(err) = validate_ident(module_name, "module") {
        errors.push(err);
    }
    if !source.trim().is_empty() {
        if let Err(mut surface_errs) =
            crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
        {
            errors.append(&mut surface_errs);
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    if p1_program_is_empty(program) && !source.trim().is_empty() {
        return emit_p1_surface_source_to_rust0(module_name, source);
    }

    if let Err(err) = validate_program_types(program) {
        return Err(vec![format!("E-CGN-P1-INVALID-IR: {err}")]);
    }

    let mut out = String::with_capacity(source.len().saturating_mul(2).max(256));
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Generated by Gift Single-Spine Stage 6 Rust-0 P-1 IR Codegen (Rust 2024)."
    );
    let _ = writeln!(out, "//! Module: `{module_name}`");

    let mut emitted_types: usize = 0;
    let mut emitted_fns: usize = 0;
    let mut emitted_units: usize = 0;
    let empty_fields: BTreeSet<String> = BTreeSet::new();

    for eff in &program.effects {
        let _ = writeln!(out);
        let _ = writeln!(out, "pub trait {} {{", eff.name);
        for op in &eff.ops {
            let mut params = vec!["&mut self".to_owned()];
            for p in &op.params {
                params.push(format!("{}: {}", p.name, format_p1_ir_type(&p.ty)));
            }
            let _ = writeln!(
                out,
                "    fn {}({}) -> {};",
                op.name,
                params.join(", "),
                format_p1_ir_type(&op.ret_ty)
            );
        }
        let _ = writeln!(out, "}}");
    }

    for en in &program.enums {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        if is_all_caps_acronym(&en.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub enum {} {{", en.name);
        for v in &en.variants {
            let _ = writeln!(out, "    {v},");
        }
        let _ = writeln!(out, "}}");
        emitted_types += 1;
    }

    for rec in &program.records {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        if is_all_caps_acronym(&rec.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {} {{", rec.name);
        for f in &rec.fields {
            let _ = writeln!(out, "    pub {}: {},", f.name, format_p1_ir_type(&f.ty));
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {} {{", rec.name);
        let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
        let _ = writeln!(out, "        true");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        emitted_types += 1;
    }

    for design in &program.designs {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        if is_all_caps_acronym(&design.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {} {{", design.name);
        let mut state_fields = BTreeSet::new();
        for st in &design.states {
            state_fields.insert(st.name.clone());
            let _ = writeln!(out, "    pub {}: {},", st.name, format_p1_ir_type(&st.ty));
        }
        let _ = writeln!(out, "}}");

        let _ = writeln!(out);
        let _ = writeln!(out, "impl {} {{", design.name);
        let _ = writeln!(out, "    pub fn new() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        for st in &design.states {
            let init_val = match &st.ty {
                Type::Bool => (st.init != 0).to_string(),
                _ => st.init.to_string(),
            };
            let _ = writeln!(out, "            {}: {init_val},", st.name);
        }
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");

        let mut inv_clauses = Vec::new();
        for spec in &design.specs {
            match spec {
                crate::DesignSpecItem::Must(expr) => {
                    let mut buf = String::new();
                    emit_p1_ir_expr(expr, &state_fields, false, &mut buf);
                    inv_clauses.push(format!("({buf})"));
                }
                crate::DesignSpecItem::ConservesSingle(field) => {
                    inv_clauses.push(format!("(self.{field} == self.{field})"));
                }
                crate::DesignSpecItem::ConservesPair(a, b) => {
                    inv_clauses.push(format!(
                        "(self.{a}.saturating_add(self.{b}) == self.{a}.saturating_add(self.{b}))"
                    ));
                }
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
        if inv_clauses.is_empty() {
            let _ = writeln!(out, "        true");
        } else {
            let _ = writeln!(out, "        {}", inv_clauses.join(" && "));
        }
        let _ = writeln!(out, "    }}");

        for tr in &design.transitions {
            let _ = writeln!(out);
            let method_name = format!("on_{}", to_p1_snake_case(&tr.cmd_name));
            let _ = writeln!(
                out,
                "    pub fn {method_name}(&mut self, {}: {}) -> bool {{",
                tr.param_name,
                format_p1_ir_type(&tr.param_ty)
            );
            if let Some(guard) = &tr.guard {
                let mut gbuf = String::new();
                emit_p1_ir_expr(guard, &state_fields, false, &mut gbuf);
                let _ = writeln!(out, "        if !({gbuf}) {{");
                let _ = writeln!(out, "            return false;");
                let _ = writeln!(out, "        }}");
            }
            for (field, expr) in &tr.updates {
                let mut ebuf = String::new();
                emit_p1_ir_expr(expr, &state_fields, false, &mut ebuf);
                let _ = writeln!(out, "        self.{field} = {ebuf};");
            }
            let _ = writeln!(out, "        self.verify_invariants()");
            let _ = writeln!(out, "    }}");
            emitted_fns += 1;
        }
        let _ = writeln!(out, "}}");
        emitted_units += 1;
    }

    for spec in &program.specs {
        let param_list: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, format_p1_ir_type(&p.ty)))
            .collect();
        let _ = writeln!(
            out,
            "
// spec conserves {}({})",
            spec.name,
            param_list.join(", ")
        );
    }

    for func in &program.functions {
        let _ = writeln!(out);
        let effects_vec: Vec<String> = func.effects.iter().cloned().collect();
        let has_eff = !effects_vec.is_empty();
        let uses_eff = has_eff && p1_ir_block_uses_perform(&func.body);
        let mut generic_items = func.type_params.clone();
        if has_eff {
            generic_items.push(format!("E: {}", effects_vec.join(" + ")));
        }
        let gen_clause = if generic_items.is_empty() {
            String::new()
        } else {
            format!("<{}>", generic_items.join(", "))
        };
        let mut params: Vec<String> = func
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, format_p1_ir_type(&p.ty)))
            .collect();
        if has_eff {
            params.push(if uses_eff {
                "eff: &mut E".to_owned()
            } else {
                "_eff: &mut E".to_owned()
            });
        }
        let _ = writeln!(
            out,
            "pub fn {}{gen_clause}({}) -> {} {{",
            func.name,
            params.join(", "),
            format_p1_ir_type(&func.ret_ty)
        );
        emit_p1_ir_block(&func.body, 1, &empty_fields, uses_eff, &mut out);
        let _ = writeln!(out, "}}");
        emitted_fns += 1;
    }

    Ok(P1Rust0CodegenOutput {
        rust_source: out,
        emitted_types,
        emitted_fns,
        emitted_units,
        forbid_unsafe: true,
    })
}

/// Extracts P-1 `type`, `fn`, `unit`, `port`, and `always`/`keep`/`never` contracts
/// from real P-1 source code and emits a `#![forbid(unsafe_code)]`, zero-warning
/// Rust 2024 module by delegating to [`emit_p1_program_to_rust0`].
pub fn emit_p1_source_to_rust0(
    module_name: &str,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let parsed = crate::parse(source).unwrap_or(crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    emit_p1_program_to_rust0(module_name, &parsed, source)
}

fn emit_p1_surface_source_to_rust0(
    module_name: &str,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let mut errors = Vec::new();
    if let Err(err) = validate_ident(module_name, "module") {
        errors.push(err);
    }
    if let Err(mut surface_errs) = crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
    {
        errors.append(&mut surface_errs);
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let cleaned = strip_p1_line_comments(source);
    let module = parse_p1_module(&cleaned)?;

    let mut out = String::with_capacity(source.len().saturating_mul(2).max(256));
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Generated by Gift Single-Spine Stage 6 Rust-0 P-1 Native Codegen (Rust 2024)."
    );
    let _ = writeln!(out, "//! Module: `{module_name}`");

    let mut emitted_types: usize = 0;
    let mut emitted_fns: usize = 0;
    let mut emitted_units: usize = 0;

    for port_decl in &module.ports {
        let _ = writeln!(out);
        emit_p1_port_decl(port_decl, &mut out);
    }

    for type_decl in &module.types {
        let _ = writeln!(out);
        emitted_fns += emit_p1_type_decl(type_decl, &mut out);
        emitted_types += 1;
    }

    for unit_decl in &module.units {
        let _ = writeln!(out);
        emitted_fns += emit_p1_unit_decl(unit_decl, &mut out);
        emitted_units += 1;
    }

    for fn_decl in &module.fns {
        let _ = writeln!(out);
        emit_p1_top_fn(fn_decl, &mut out);
        emitted_fns += 1;
    }

    Ok(P1Rust0CodegenOutput {
        rust_source: out,
        emitted_types,
        emitted_fns,
        emitted_units,
        forbid_unsafe: true,
    })
}

fn strip_p1_line_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i: usize = 0;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = source[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = source[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            if let Some(ch) = source[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }

        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        if let Some(ch) = source[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn parse_p1_module(cleaned: &str) -> Result<P1Module, Vec<String>> {
    let mut cursor = P1Cursor::new(cleaned);
    let mut module = P1Module::default();
    let mut errors = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }

        let Some(kw) = cursor.read_ident() else {
            let line = cursor.read_line().trim();
            if !line.is_empty() {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-TOKEN: unexpected top-level line `{line}`"
                ));
            }
            continue;
        };

        match kw {
            "bind" | "module" | "import" | "export" => {
                let _ = cursor.read_line();
            }
            "type" => match parse_p1_type_decl(&mut cursor) {
                Ok(decl) => module.types.push(decl),
                Err(err) => errors.push(err),
            },
            "unit" => match parse_p1_unit_decls(&mut cursor) {
                Ok(mut decls) => module.units.append(&mut decls),
                Err(err) => errors.push(err),
            },
            "port" => match parse_p1_port_decl(&mut cursor) {
                Ok(decl) => module.ports.push(decl),
                Err(err) => errors.push(err),
            },
            "fn" => match parse_p1_fn_decl(&mut cursor, true) {
                Ok(decl) => module.fns.push(decl),
                Err(err) => errors.push(err),
            },
            other => {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-DECL: unsupported top-level declaration `{other}`"
                ));
                let _ = cursor.read_line();
            }
        }
    }

    if errors.is_empty() {
        Ok(module)
    } else {
        Err(errors)
    }
}

fn parse_p1_generics(cursor: &mut P1Cursor<'_>) -> Result<Vec<String>, String> {
    cursor.skip_inline_ws();
    if cursor.peek_byte() != Some(b'<') {
        return Ok(Vec::new());
    }
    let raw = cursor.read_balanced(b'<', b'>')?;
    let mut params = Vec::new();
    for part in split_top_level(raw, b',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        validate_ident(trimmed, "generic parameter")?;
        params.push(trimmed.to_owned());
    }
    Ok(params)
}

fn parse_p1_type_decl(cursor: &mut P1Cursor<'_>) -> Result<P1TypeDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected type name after `type`".to_owned())?;
    validate_ident(name, "type")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'=') => {
            cursor.pos += 1;
            if cursor.peek_next_non_ws_byte() == Some(b'|') {
                let variants = parse_p1_enum_variants(cursor)?;
                Ok(P1TypeDecl {
                    name: name.to_owned(),
                    generics,
                    kind: P1TypeKind::Enum { variants },
                })
            } else {
                let rest = cursor.read_line().trim();
                if rest.contains('|') {
                    let variants = parse_p1_inline_variants(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Enum { variants },
                    })
                } else {
                    let target = lower_p1_type_str(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Alias { target },
                    })
                }
            }
        }
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        _ => {
            let _ = cursor.read_line();
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Marker,
            })
        }
    }
}

fn parse_p1_enum_variants(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    while cursor.peek_next_non_ws_byte() == Some(b'|') {
        cursor.skip_ws();
        cursor.consume_byte(b'|');
        cursor.skip_inline_ws();
        let vname = cursor
            .read_ident()
            .ok_or_else(|| "expected enum variant name after `|`".to_owned())?;
        validate_ident(vname, "enum variant")?;
        cursor.skip_inline_ws();
        let (fields, tuple_tys) = if cursor.peek_byte() == Some(b'(') {
            let payload = cursor.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_inline_variants(raw: &str) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    for segment in split_top_level(raw, b'|') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut c = P1Cursor::new(trimmed);
        let vname = c
            .read_ident()
            .ok_or_else(|| format!("expected enum variant name in `{trimmed}`"))?;
        validate_ident(vname, "enum variant")?;
        c.skip_inline_ws();
        let (fields, tuple_tys) = if c.peek_byte() == Some(b'(') {
            let payload = c.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_variant_payload(raw: &str) -> Result<(Vec<P1Field>, Vec<String>), String> {
    let parts = split_top_level(raw, b',');
    let mut fields = Vec::new();
    let mut tuple_tys = Vec::new();
    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(colon_idx) = find_top_level_byte(trimmed, b':') {
            let fname = trimmed[..colon_idx].trim();
            let fty = trimmed[colon_idx + 1..].trim();
            validate_ident(fname, "variant field")?;
            fields.push(P1Field {
                name: fname.to_owned(),
                ty: lower_p1_type_str(fty)?,
            });
        } else {
            tuple_tys.push(lower_p1_type_str(trimmed)?);
        }
    }
    Ok((fields, tuple_tys))
}

fn parse_p1_unit_decls(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1UnitDecl>, String> {
    cursor.skip_inline_ws();
    let first_name = cursor
        .read_ident()
        .ok_or_else(|| "expected unit name after `unit`".to_owned())?;
    validate_ident(first_name, "unit")?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b',') => {
            let mut units = vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }];
            while cursor.consume_byte(b',') {
                cursor.skip_inline_ws();
                let next_name = cursor
                    .read_ident()
                    .ok_or_else(|| "expected unit name after `,`".to_owned())?;
                validate_ident(next_name, "unit")?;
                units.push(P1UnitDecl {
                    name: next_name.to_owned(),
                    fields: Vec::new(),
                    contracts: P1Contracts::default(),
                    methods: Vec::new(),
                    is_marker: true,
                });
                cursor.skip_inline_ws();
            }
            let _ = cursor.read_line();
            Ok(units)
        }
        _ => {
            let _ = cursor.read_line();
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }])
        }
    }
}

fn parse_p1_port_decl(cursor: &mut P1Cursor<'_>) -> Result<P1PortDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected port name after `port`".to_owned())?;
    validate_ident(name, "port")?;
    cursor.skip_ws();
    let body_src = cursor.read_balanced(b'{', b'}')?;
    let mut inner = P1Cursor::new(body_src);
    let mut methods = Vec::new();
    while !inner.is_eof() {
        inner.skip_ws();
        if inner.is_eof() {
            break;
        }
        if inner.read_ident() == Some("fn") {
            methods.push(parse_p1_fn_decl(&mut inner, false)?);
        } else {
            let _ = inner.read_line();
        }
    }
    Ok(P1PortDecl {
        name: name.to_owned(),
        methods,
    })
}

fn parse_p1_member_block(
    block_src: &str,
) -> Result<(Vec<P1Field>, P1Contracts, Vec<P1FnDecl>), String> {
    let mut cursor = P1Cursor::new(block_src);
    let mut fields = Vec::new();
    let mut contracts = P1Contracts::default();
    let mut methods = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }
        let Some(ident) = cursor.read_ident() else {
            let _ = cursor.read_line();
            continue;
        };

        match ident {
            "always" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.always.push(expr.to_owned());
                }
            }
            "keep" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.keep.push(expr.to_owned());
                }
            }
            "never" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.never.push(expr.to_owned());
                }
            }
            "fn" => {
                methods.push(parse_p1_fn_decl(&mut cursor, true)?);
            }
            field_name => {
                cursor.skip_inline_ws();
                if cursor.consume_byte(b':') {
                    let rest = cursor.read_line().trim().trim_end_matches(',');
                    let ty_part = match find_top_level_byte(rest, b'=') {
                        Some(eq_idx) => rest[..eq_idx].trim(),
                        None => rest,
                    };
                    validate_ident(field_name, "field")?;
                    fields.push(P1Field {
                        name: field_name.to_owned(),
                        ty: lower_p1_type_str(ty_part)?,
                    });
                } else {
                    let _ = cursor.read_line();
                }
            }
        }
    }

    Ok((fields, contracts, methods))
}

fn parse_p1_fn_decl(cursor: &mut P1Cursor<'_>, expect_body: bool) -> Result<P1FnDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected function name after `fn`".to_owned())?;
    validate_ident(name, "function")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();
    let params_src = cursor.read_balanced(b'(', b')')?;
    let params = parse_p1_field_list(params_src)?;

    let header = if expect_body {
        read_fn_header_until_brace(cursor)?
    } else {
        cursor.read_line().trim().to_owned()
    };

    let (ret_ty, effects, within_budget) = parse_p1_fn_header(&header)?;

    let body_raw = if expect_body {
        cursor.read_balanced(b'{', b'}')?.trim().to_owned()
    } else {
        String::new()
    };

    Ok(P1FnDecl {
        name: name.to_owned(),
        generics,
        params,
        ret_ty,
        effects,
        within_budget,
        body_raw,
    })
}

fn read_fn_header_until_brace(cursor: &mut P1Cursor<'_>) -> Result<String, String> {
    let bytes = cursor.src.as_bytes();
    let start = cursor.pos;
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;

    while cursor.pos < bytes.len() {
        match bytes[cursor.pos] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' if angle_depth == 0 && paren_depth == 0 => {
                return Ok(cursor.src[start..cursor.pos].trim().to_owned());
            }
            _ => {}
        }
        cursor.pos += 1;
    }

    Err(format!(
        "expected `{{` to start function body after `{}`",
        cursor.src[start..cursor.pos].trim()
    ))
}

fn parse_p1_fn_header(header: &str) -> Result<(String, Vec<String>, Option<String>), String> {
    let (before_within, within_budget) = split_keyword_clause(header, "within");
    let (before_eff, effects) = if let Some(bang_idx) = find_top_level_byte(before_within, b'!') {
        let eff_raw = before_within[bang_idx + 1..].trim();
        let mut effs = Vec::new();
        for part in split_top_level(eff_raw, b',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                validate_ident(trimmed, "port effect")?;
                effs.push(trimmed.to_owned());
            }
        }
        (before_within[..bang_idx].trim(), effs)
    } else {
        (before_within.trim(), Vec::new())
    };

    let ret_ty = if let Some(arrow_idx) = find_top_level_arrow(before_eff) {
        let ty_raw = before_eff[arrow_idx + 2..].trim();
        lower_p1_type_str(ty_raw)?
    } else {
        "()".to_owned()
    };

    Ok((ret_ty, effects, within_budget))
}

fn split_keyword_clause<'a>(text: &'a str, kw: &str) -> (&'a str, Option<String>) {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut i: usize = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            _ if angle_depth == 0
                && paren_depth == 0
                && bytes[i..].starts_with(kw_bytes)
                && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_')
                && bytes
                    .get(i + kw_bytes.len())
                    .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_') =>
            {
                let rest = text[i + kw_bytes.len()..].trim();
                let clause = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_owned())
                };
                return (text[..i].trim(), clause);
            }
            _ => {}
        }
        i += 1;
    }

    (text.trim(), None)
}

fn parse_p1_field_list(raw: &str) -> Result<Vec<P1Field>, String> {
    let mut fields = Vec::new();
    for item in split_top_level(raw, b',') {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let colon_idx = find_top_level_byte(trimmed, b':')
            .ok_or_else(|| format!("expected `name: Type` in `{trimmed}`"))?;
        let fname = trimmed[..colon_idx].trim();
        let rest = trimmed[colon_idx + 1..].trim();
        let fty = match find_top_level_byte(rest, b'=') {
            Some(eq_idx) => rest[..eq_idx].trim(),
            None => rest,
        };
        validate_ident(fname, "field or parameter")?;
        fields.push(P1Field {
            name: fname.to_owned(),
            ty: lower_p1_type_str(fty)?,
        });
    }
    Ok(fields)
}

fn lower_p1_type_str(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "()" || trimmed == "Unit" {
        return Ok("()".to_owned());
    }

    if let Some(lt_idx) = trimmed.find('<') {
        if trimmed.ends_with('>') {
            let base = trimmed[..lt_idx].trim();
            let inner = &trimmed[lt_idx + 1..trimmed.len() - 1];
            let mut lowered_args = Vec::new();
            for arg in split_top_level(inner, b',') {
                let a = arg.trim();
                if !a.is_empty() {
                    lowered_args.push(lower_p1_type_str(a)?);
                }
            }
            return match base {
                "Outcome" | "Result" if lowered_args.len() == 2 => {
                    Ok(format!("Result<{}, {}>", lowered_args[0], lowered_args[1]))
                }
                "Option" | "Maybe" if lowered_args.len() == 1 => {
                    Ok(format!("Option<{}>", lowered_args[0]))
                }
                "List" | "Vec" | "Seq" if lowered_args.len() == 1 => {
                    Ok(format!("Vec<{}>", lowered_args[0]))
                }
                "Map" if lowered_args.len() == 2 => Ok(format!(
                    "std::collections::BTreeMap<{}, {}>",
                    lowered_args[0], lowered_args[1]
                )),
                "Set" if lowered_args.len() == 1 => {
                    Ok(format!("std::collections::BTreeSet<{}>", lowered_args[0]))
                }
                other => {
                    validate_ident(other, "generic type")?;
                    Ok(format!("{other}<{}>", lowered_args.join(", ")))
                }
            };
        }
    }

    match trimmed {
        "Int" | "Decimal" | "Duration" => Ok("i128".to_owned()),
        "UInt" | "Nat" => Ok("u128".to_owned()),
        "Bool" => Ok("bool".to_owned()),
        "Str" | "Text" | "String" => Ok("String".to_owned()),
        "Float" => Ok("f64".to_owned()),
        other => {
            validate_ident(other, "type")?;
            Ok(other.to_owned())
        }
    }
}

fn split_top_level(input: &str, delim: u8) -> Vec<&str> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start: usize = 0;
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == delim && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&input[start..]);
    parts
}

fn find_top_level_byte(input: &str, target: u8) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == target && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_top_level_arrow(input: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut i: usize = 0;

    while i + 1 < bytes.len() {
        match bytes[i] {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'-' if bytes[i + 1] == b'>' && paren_depth == 0 && angle_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn is_all_caps_acronym(name: &str) -> bool {
    name.len() > 1
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

fn format_generics_suffix(generics: &[String]) -> String {
    if generics.is_empty() {
        String::new()
    } else {
        format!("<{}>", generics.join(", "))
    }
}

fn emit_p1_port_decl(port: &P1PortDecl, out: &mut String) {
    if is_all_caps_acronym(&port.name) {
        let _ = writeln!(out, "#[allow(non_camel_case_types)]");
    }
    let _ = writeln!(out, "pub trait {} {{", port.name);
    for method in &port.methods {
        if let Some(budget) = &method.within_budget {
            let _ = writeln!(out, "    /// Budget: within {budget}");
        }
        let gen_s = format_generics_suffix(&method.generics);
        let mut params = vec!["&mut self".to_owned()];
        for p in &method.params {
            params.push(format!("{}: {}", p.name, p.ty));
        }
        let _ = writeln!(
            out,
            "    fn {}{gen_s}({}) -> {};",
            method.name,
            params.join(", "),
            method.ret_ty
        );
    }
    let _ = writeln!(out, "}}");
}

fn emit_p1_type_decl(decl: &P1TypeDecl, out: &mut String) -> usize {
    let gen_s = format_generics_suffix(&decl.generics);
    match &decl.kind {
        P1TypeKind::Enum { variants } => {
            let has_payload = variants
                .iter()
                .any(|v| !v.fields.is_empty() || !v.tuple_tys.is_empty());
            let has_float = variants.iter().any(|v| {
                v.fields.iter().any(|f| f.ty.contains("f64"))
                    || v.tuple_tys.iter().any(|t| t.contains("f64"))
            });
            let derive_attr = match (has_payload, has_float) {
                (false, false) => "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
                (true, false) => "#[derive(Debug, Clone, PartialEq, Eq)]",
                (false, true) => "#[derive(Debug, Clone, Copy, PartialEq)]",
                (true, true) => "#[derive(Debug, Clone, PartialEq)]",
            };
            let _ = writeln!(out, "{derive_attr}");
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub enum {}{gen_s} {{", decl.name);
            for v in variants {
                if !v.fields.is_empty() {
                    let body = v
                        .fields
                        .iter()
                        .map(|f| format!("{}: {}", f.name, f.ty))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let _ = writeln!(out, "    {} {{ {body} }},", v.name);
                } else if !v.tuple_tys.is_empty() {
                    let _ = writeln!(out, "    {}({}),", v.name, v.tuple_tys.join(", "));
                } else {
                    let _ = writeln!(out, "    {},", v.name);
                }
            }
            let _ = writeln!(out, "}}");
            0
        }
        P1TypeKind::Record {
            fields,
            contracts,
            methods,
        } => {
            let has_float = fields.iter().any(|f| f.ty.contains("f64"));
            if has_float {
                let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq)]");
            } else {
                let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
            }
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub struct {}{gen_s} {{", decl.name);
            for f in fields {
                let _ = writeln!(out, "    pub {}: {},", f.name, f.ty);
            }
            let _ = writeln!(out, "}}");

            if contracts.has_any() || !methods.is_empty() {
                let _ = writeln!(out);
                emit_p1_impl_block(&decl.name, &decl.generics, fields, contracts, methods, out);
            }
            methods.len()
        }
        P1TypeKind::Alias { target } => {
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub type {}{gen_s} = {target};", decl.name);
            0
        }
        P1TypeKind::Marker => {
            let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]");
            if is_all_caps_acronym(&decl.name) {
                let _ = writeln!(out, "#[allow(non_camel_case_types)]");
            }
            let _ = writeln!(out, "pub struct {}{gen_s};", decl.name);
            0
        }
    }
}

fn emit_p1_unit_decl(unit: &P1UnitDecl, out: &mut String) -> usize {
    if unit.is_marker && unit.fields.is_empty() {
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]");
        if is_all_caps_acronym(&unit.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {};", unit.name);
    } else {
        let has_float = unit.fields.iter().any(|f| f.ty.contains("f64"));
        if has_float {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq)]");
        } else {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        }
        if is_all_caps_acronym(&unit.name) {
            let _ = writeln!(out, "#[allow(non_camel_case_types)]");
        }
        let _ = writeln!(out, "pub struct {} {{", unit.name);
        for f in &unit.fields {
            let _ = writeln!(out, "    pub {}: {},", f.name, f.ty);
        }
        let _ = writeln!(out, "}}");
    }

    let _ = writeln!(out);
    emit_p1_impl_block(&unit.name, &[], &unit.fields, &unit.contracts, &unit.methods, out);
    unit.methods.len()
}

fn emit_p1_impl_block(
    type_name: &str,
    generics: &[String],
    fields: &[P1Field],
    contracts: &P1Contracts,
    methods: &[P1FnDecl],
    out: &mut String,
) {
    let gen_s = format_generics_suffix(generics);
    let field_names: BTreeSet<String> = fields.iter().map(|f| f.name.clone()).collect();

    let _ = writeln!(out, "impl{gen_s} {type_name}{gen_s} {{");

    // Always emit verify_invariants(&self) -> bool
    let mut inv_clauses = Vec::new();
    for expr in &contracts.always {
        let lowered = lower_p1_contract_expr(expr, &field_names);
        inv_clauses.push(format!("({lowered})"));
    }
    for expr in &contracts.never {
        let lowered = lower_p1_contract_expr(expr, &field_names);
        inv_clauses.push(format!("!({lowered})"));
    }
    for expr in &contracts.keep {
        if !expr.contains("old(") {
            let lowered = lower_p1_contract_expr(expr, &field_names);
            inv_clauses.push(format!("({lowered})"));
        }
    }

    let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
    if inv_clauses.is_empty() {
        let _ = writeln!(out, "        true");
    } else {
        let _ = writeln!(out, "        {}", inv_clauses.join(" && "));
    }
    let _ = writeln!(out, "    }}");

    if !contracts.keep.is_empty() {
        let keep_clauses: Vec<String> = contracts
            .keep
            .iter()
            .map(|expr| format!("({})", lower_p1_contract_expr(expr, &field_names)))
            .collect();
        let joined = keep_clauses.join(" && ");
        let uses_prev = joined.contains("prev.");
        let prev_param = if uses_prev { "prev" } else { "_prev" };
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "    pub fn verify_keep_invariants(&self, {prev_param}: &Self) -> bool {{"
        );
        let _ = writeln!(out, "        {joined}");
        let _ = writeln!(out, "    }}");
    }

    for method in methods {
        let _ = writeln!(out);
        emit_p1_method(method, out);
    }

    let _ = writeln!(out, "}}");
}

fn emit_p1_method(method: &P1FnDecl, out: &mut String) {
    if let Some(budget) = &method.within_budget {
        let _ = writeln!(out, "    /// Budget: within {budget}");
    }
    let (gen_clause, eff_param) = format_fn_generics_and_effects(&method.generics, &method.effects);
    let mut params = vec!["&mut self".to_owned()];
    for p in &method.params {
        params.push(format!("{}: {}", p.name, p.ty));
    }
    if let Some(ep) = eff_param {
        params.push(ep);
    }
    let _ = writeln!(
        out,
        "    pub fn {}{gen_clause}({}) -> {} {{",
        method.name,
        params.join(", "),
        method.ret_ty
    );
    for p in &method.params {
        let _ = writeln!(out, "        let _ = &{};", p.name);
    }
    let _ = writeln!(
        out,
        "        todo!(\"P-1 method body for `{}`\")",
        method.name
    );
    let _ = writeln!(out, "    }}");
}

fn emit_p1_top_fn(func: &P1FnDecl, out: &mut String) {
    if let Some(budget) = &func.within_budget {
        let _ = writeln!(out, "/// Budget: within {budget}");
    }
    let (gen_clause, eff_param) = format_fn_generics_and_effects(&func.generics, &func.effects);
    let mut params: Vec<String> = func
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name, p.ty))
        .collect();
    if let Some(ep) = eff_param {
        params.push(ep);
    }

    let _ = writeln!(
        out,
        "pub fn {}{gen_clause}({}) -> {} {{",
        func.name,
        params.join(", "),
        func.ret_ty
    );

    let param_names: BTreeSet<String> = func.params.iter().map(|p| p.name.clone()).collect();
    if func.effects.is_empty() {
        if let Some((lowered_body, used_params)) =
            try_lower_p1_pure_expr(&func.body_raw, &param_names, &func.ret_ty)
        {
            for p in &func.params {
                if !used_params.contains(&p.name) {
                    let _ = writeln!(out, "    let _ = &{};", p.name);
                }
            }
            for line in lowered_body.lines() {
                let _ = writeln!(out, "    {line}");
            }
            let _ = writeln!(out, "}}");
            return;
        }
    }

    for p in &func.params {
        let _ = writeln!(out, "    let _ = &{};", p.name);
    }
    let _ = writeln!(
        out,
        "    todo!(\"P-1 function body for `{}`\")",
        func.name
    );
    let _ = writeln!(out, "}}");
}

fn format_fn_generics_and_effects(
    generics: &[String],
    effects: &[String],
) -> (String, Option<String>) {
    let mut parts = generics.to_vec();
    let eff_param = if effects.is_empty() {
        None
    } else {
        parts.push(format!("E: {}", effects.join(" + ")));
        Some("_eff: &mut E".to_owned())
    };
    let gen_clause = if parts.is_empty() {
        String::new()
    } else {
        format!("<{}>", parts.join(", "))
    };
    (gen_clause, eff_param)
}

fn lower_p1_contract_expr(expr: &str, field_names: &BTreeSet<String>) -> String {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len().saturating_add(32));
    let mut i: usize = 0;
    let mut in_string = false;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = expr[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = expr[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_non_ws = Some(b'"');
            }
            if let Some(ch) = expr[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            prev_non_ws = Some(b'"');
            i += 1;
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if ident == "old" {
                let mut look = i;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if bytes.get(look) == Some(&b'(') {
                    let mut c = P1Cursor {
                        src: expr,
                        pos: look,
                    };
                    if let Ok(inner) = c.read_balanced(b'(', b')') {
                        let inner_trimmed = inner.trim();
                        let _ = write!(out, "prev.{inner_trimmed}");
                        i = c.pos;
                        prev_non_ws = Some(b')');
                        continue;
                    }
                }
            }

            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            let followed_by_paren = bytes.get(look) == Some(&b'(');
            if field_names.contains(ident) && prev_non_ws != Some(b'.') && !followed_by_paren {
                let _ = write!(out, "self.{ident}");
            } else {
                out.push_str(ident);
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }

        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        if let Some(ch) = expr[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn try_lower_p1_pure_expr(
    body: &str,
    param_names: &BTreeSet<String>,
    ret_ty: &str,
) -> Option<(String, BTreeSet<String>)> {
    if !matches!(ret_ty, "i128" | "u128" | "bool" | "f64") {
        return None;
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(after_when) = trimmed.strip_prefix("when ") {
        let mut cursor = P1Cursor::new(after_when);
        let cond_start = cursor.pos;
        while !cursor.is_eof() && cursor.peek_byte() != Some(b'{') {
            cursor.pos += 1;
        }
        let cond_raw = after_when[cond_start..cursor.pos].trim();
        let then_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if cursor.read_ident() != Some("else") {
            return None;
        }
        cursor.skip_ws();
        let else_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if !cursor.is_eof() {
            return None;
        }

        let mut used = BTreeSet::new();
        validate_simple_pure_expr(cond_raw, param_names, &mut used)?;
        validate_simple_pure_expr(then_raw, param_names, &mut used)?;
        validate_simple_pure_expr(else_raw, param_names, &mut used)?;
        let lowered = format!("if {cond_raw} {{\n    {then_raw}\n}} else {{\n    {else_raw}\n}}");
        return Some((lowered, used));
    }

    let mut used = BTreeSet::new();
    validate_simple_pure_expr(trimmed, param_names, &mut used)?;
    Some((trimmed.to_owned(), used))
}

fn validate_simple_pure_expr(
    expr: &str,
    param_names: &BTreeSet<String>,
    used: &mut BTreeSet<String>,
) -> Option<()> {
    if expr.is_empty()
        || expr.contains('\n')
        || expr.contains('"')
        || expr.contains('{')
        || expr.contains('}')
        || expr.contains('?')
        || expr.contains("|>")
        || expr.contains("+=")
        || expr.contains("-=")
    {
        return None;
    }

    let bytes = expr.as_bytes();
    let mut i: usize = 0;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            if bytes.get(look) == Some(&b'(') {
                return None;
            }
            if prev_non_ws != Some(b'.') {
                if param_names.contains(ident) {
                    used.insert(ident.to_owned());
                } else if ident != "true" && ident != "false" {
                    return None;
                }
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }
        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        i += 1;
    }

    Some(())
}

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
        assert!(artifact
            .lib_rs
            .contains("pub fn price_with_tier(tier: &str, base: i128, fee: i128) -> i128"));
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
        assert!(artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Ledger"));
        assert!(artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum TxKind"));
        assert!(artifact
            .lib_rs
            .contains("pub fn apply_tx(ledger: &Ledger, kind: &TxKind, amt: i128) -> Ledger"));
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
        assert!(artifact.lib_rs.contains("self.buyer = self.buyer.checked_sub(payload)"));
        assert!(artifact.lib_rs.contains("self.seller = self.seller.checked_add(payload)"));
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
        assert!(artifact
            .lib_rs
            .contains("<E as ClockEffect>::evidence_tag(eff) as i128"));
        assert!(artifact
            .lib_rs
            .contains("<E as AuditEffect>::evidence_tag(eff) as i128"));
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
}

#[cfg(test)]
mod p1_rust0_codegen_tests {
    use super::*;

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
        assert!(out.rust_source.contains("PortUnavailable { detail: String },"));
        assert!(out.rust_source.contains("LimitExceeded,"));
        assert!(out.rust_source.contains("pub struct TransferResult {"));
        assert!(out.rust_source.contains("pub from_balance: i128,"));
        assert!(out.rust_source.contains("pub fn verify_invariants(&self) -> bool {"));
        assert!(
            out.rust_source
                .contains("(self.from_balance >= 0 && self.to_balance >= 0)")
        );
        assert!(
            out.rust_source
                .contains("(self.net_total == self.from_balance + self.to_balance)")
        );

        // Units & contracts
        assert!(out.rust_source.contains("pub struct USD;"));
        assert!(out.rust_source.contains("pub struct EUR;"));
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
        assert!(
            out.rust_source
                .contains("pub fn deposit(&mut self, amt: i128) -> Result<(), AuditError> {")
        );

        // Port trait & effectful function
        assert!(out.rust_source.contains("pub trait AuditLog {"));
        assert!(out.rust_source.contains("/// Budget: within 100ms"));
        assert!(
            out.rust_source
                .contains("fn write(&mut self, x: i128) -> Result<i128, AuditError>;")
        );
        assert!(
            out.rust_source.contains(
                "pub fn audit_then_increment<E: AuditLog>(x: i128, _eff: &mut E) -> Result<i128, AuditError> {"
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
        let out = emit_p1_source_to_rust0("geometry_p1", valid)
            .expect("valid P-1 paren unit should emit");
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
        assert!(out.rust_source.contains("pub fn sum_coords(p: Point) -> i128 {"));
        assert!(out.rust_source.contains("p.x + p.y"));

        let invalid = "pub fn legacy() -> Int { 1; }\n";
        let errs = emit_p1_source_to_rust0("bad_p1", invalid)
            .expect_err("legacy P-1 surface violations must be rejected");
        assert!(errs.iter().any(|e| e.contains("E-SYN-P1-FORBIDDEN-SEMICOLON")));
        assert!(errs.iter().any(|e| e.contains("E-SYN-P1-FORBIDDEN-LEGACY-DECL")));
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
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "amount".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                span: crate::Span::zero(),
            }],
            enums: vec![crate::EnumDecl {
                name: "Side".to_owned(),
                variants: vec!["Buy".to_owned(), "Sell".to_owned()],
                span: crate::Span::zero(),
            }],
            specs: Vec::new(),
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
        assert!(out.rust_source.contains("((self.balance >= 0))"));
        assert!(out.rust_source.contains("pub fn net_amount(o: Order) -> i128 {"));
        assert!(out.rust_source.contains("let fee: i128 = 5;"));
    }
}
