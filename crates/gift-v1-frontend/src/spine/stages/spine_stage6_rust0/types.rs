//! @spec(SPEC-M4)
//! Type validation, Copy classification, and nominal record/enum Rust-0 lowering.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::LowerState;
use super::analysis::validate_ident;
use crate::{BinOp, Block, EnumDecl, Expr, Program, RecordDecl, Stmt, Type};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Validates all record and enum identifiers against Rust 2024 keyword rules.
pub(super) fn validate_program_types(program: &Program) -> Result<(), String> {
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

/// Returns `true` if `name` is a Gift primitive/scalar type name that lowers to a `Copy` Rust type.
fn is_named_copy_primitive(name: &str) -> bool {
    matches!(
        name,
        "Int"
            | "I128"
            | "i128"
            | "I64"
            | "i64"
            | "I32"
            | "i32"
            | "I16"
            | "i16"
            | "I8"
            | "i8"
            | "U128"
            | "u128"
            | "U64"
            | "u64"
            | "U32"
            | "u32"
            | "U16"
            | "u16"
            | "U8"
            | "u8"
            | "Usize"
            | "usize"
            | "Isize"
            | "isize"
            | "Bool"
            | "bool"
            | "Char"
            | "char"
            | "Decimal"
            | "Duration"
            | "Timestamp"
            | "Unit"
            | "()"
    )
}

/// Recursively determines whether a Gift [`Type`] can safely implement `Copy` in Rust 2024,
/// treating `"Str"`, `"String"`, `"Text"`, `"Bytes"`, and heap collections as non-`Copy`
/// and checking nested nominal records transitively with cycle protection.
fn is_type_copy_rust0<'a>(
    ty: &Type,
    record_map: &BTreeMap<&'a str, &'a RecordDecl>,
    enum_names: &BTreeSet<String>,
    visiting: &mut BTreeSet<&'a str>,
) -> bool {
    match ty {
        Type::Int | Type::Bool => true,
        Type::Named(name) => match name.as_str() {
            n if is_named_copy_primitive(n) => true,
            "Str" | "String" | "Text" | "Bytes" => false,
            other => {
                if enum_names.contains(other) {
                    return true;
                }
                if let Some((&rec_name, rec)) = record_map.get_key_value(other) {
                    if !visiting.insert(rec_name) {
                        return false;
                    }
                    let all_copy = rec
                        .fields
                        .iter()
                        .all(|f| is_type_copy_rust0(&f.ty, record_map, enum_names, visiting));
                    visiting.remove(rec_name);
                    all_copy
                } else {
                    false
                }
            }
        },
        Type::Generic { name, args } => match name.as_str() {
            "Decimal" => true,
            "Option" | "Outcome" | "Result" => {
                !args.is_empty()
                    && args
                        .iter()
                        .all(|arg| is_type_copy_rust0(arg, record_map, enum_names, visiting))
            }
            "Vec" | "BTreeMap" | "BTreeSet" | "Box" | "Rc" | "Arc" | "LinkedList" | "VecDeque" => {
                false
            }
            _ => false,
        },
        Type::Fn { .. } => true,
    }
}

/// Determines whether a Gift [`Type`] is `Copy` in Rust 2024 using precomputed Copy record
/// and enum sets, allowing borrowed `Copy` generic parameters (`Option<Int>`, `Result<T, E>`,
/// etc.) to dereference (`*x`) instead of emitting redundant `Clone::clone(x)`.
pub(super) fn is_type_copy_resolved(
    ty: &Type,
    copy_record_names: &BTreeSet<String>,
    enum_names: &BTreeSet<String>,
) -> bool {
    match ty {
        Type::Int | Type::Bool => true,
        Type::Named(name) => {
            is_named_copy_primitive(name)
                || enum_names.contains(name)
                || copy_record_names.contains(name)
        }
        Type::Generic { name, args } => match name.as_str() {
            "Decimal" => true,
            "Option" | "Outcome" | "Result" => {
                !args.is_empty()
                    && args
                        .iter()
                        .all(|arg| is_type_copy_resolved(arg, copy_record_names, enum_names))
            }
            _ => false,
        },
        Type::Fn { .. } => true,
    }
}

pub(super) fn compute_copy_record_names(
    records: &[RecordDecl],
    enum_names: &BTreeSet<String>,
) -> BTreeSet<String> {
    let record_map: BTreeMap<&str, &RecordDecl> =
        records.iter().map(|r| (r.name.as_str(), r)).collect();
    let mut copy_records = BTreeSet::new();
    let mut visiting: BTreeSet<&str> = BTreeSet::new();
    for rec in records {
        visiting.clear();
        visiting.insert(rec.name.as_str());
        let all_copy = rec
            .fields
            .iter()
            .all(|f| is_type_copy_rust0(&f.ty, &record_map, enum_names, &mut visiting));
        if all_copy {
            copy_records.insert(rec.name.clone());
        }
    }
    copy_records
}

pub(super) fn build_record_field_type_map(
    records: &[RecordDecl],
) -> BTreeMap<String, BTreeMap<String, Type>> {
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

/// Emits Rust definitions for all `RecordDecl` structs and `EnumDecl` enums,
/// delegating to [`emit_records_and_enums_with_invariants`] under default architecture limits.
pub(super) fn emit_records_and_enums(
    records: &[RecordDecl],
    enums: &[EnumDecl],
    copy_record_names: &BTreeSet<String>,
) -> Result<String, String> {
    let empty_invariants: BTreeMap<String, Vec<String>> = BTreeMap::new();
    emit_records_and_enums_with_invariants(
        records,
        enums,
        copy_record_names,
        &empty_invariants,
        &crate::workspace_manifest::Rust0ArchitectureLimits::default(),
    )
}

/// Emits Rust definitions for all `RecordDecl` structs and `EnumDecl` enums, wiring
/// [`crate::rust0_arch_synth::parse_dont_validate::emit_parse_dont_validate_struct`]
/// for any public record carrying `always` invariants.
pub(super) fn emit_records_and_enums_with_invariants(
    records: &[RecordDecl],
    enums: &[EnumDecl],
    copy_record_names: &BTreeSet<String>,
    record_invariants: &BTreeMap<String, Vec<String>>,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> Result<String, String> {
    if records.is_empty() && enums.is_empty() {
        return Ok(String::new());
    }

    let enum_names: BTreeSet<String> = enums.iter().map(|e| e.name.clone()).collect();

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
        if let Some(invariants) = record_invariants.get(&rec.name)
            && !invariants.is_empty()
        {
            let mut fields = Vec::with_capacity(rec.fields.len());
            for field in &rec.fields {
                let rust_ty = lower_type(&field.ty)?;
                let is_copy = is_type_copy_resolved(&field.ty, copy_record_names, &enum_names);
                fields.push(
                    crate::rust0_arch_synth::parse_dont_validate::InvariantFieldSpec {
                        name: field.name.clone(),
                        rust_ty,
                        is_copy,
                    },
                );
            }
            let spec = crate::rust0_arch_synth::parse_dont_validate::InvariantStructSpec {
                name: rec.name.clone(),
                is_public: true,
                error_ty: "&'static str".to_owned(),
                fields,
                always_predicates: invariants.clone(),
            };
            let emitted =
                crate::rust0_arch_synth::parse_dont_validate::emit_parse_dont_validate_struct(
                    &spec, limits,
                );
            out.push_str(&emitted);
        } else {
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
pub(super) fn merge_type_defs_into_lib_rs(base_lib_rs: &str, type_defs: &str) -> String {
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

    let header = base_lib_rs.get(..header_end).unwrap_or("");
    let remainder = base_lib_rs.get(header_end..).unwrap_or("");

    let mut merged = String::with_capacity(base_lib_rs.len() + type_defs.len() + 2);
    if !header.is_empty() {
        merged.push_str(header.trim_end());
        merged.push('\n');
    }
    merged.push_str(type_defs);
    if !remainder.is_empty() {
        merged.push('\n');
        merged.push_str(remainder.trim_start_matches('\n'));
    }
    merged
}

/// Exhaustively lowers a `crate::Type` to a Rust 2024 type string.
pub(super) fn lower_type(ty: &Type) -> Result<String, String> {
    match ty {
        Type::Int => Ok("i128".to_owned()),
        Type::Bool => Ok("bool".to_owned()),
        Type::Named(name) => match name.as_str() {
            "Int" | "I128" | "i128" | "Decimal" | "Duration" | "Timestamp" => Ok("i128".to_owned()),
            "I64" | "i64" => Ok("i64".to_owned()),
            "I32" | "i32" => Ok("i32".to_owned()),
            "I16" | "i16" => Ok("i16".to_owned()),
            "I8" | "i8" => Ok("i8".to_owned()),
            "U128" | "u128" => Ok("u128".to_owned()),
            "U64" | "u64" => Ok("u64".to_owned()),
            "U32" | "u32" => Ok("u32".to_owned()),
            "U16" | "u16" => Ok("u16".to_owned()),
            "U8" | "u8" => Ok("u8".to_owned()),
            "Usize" | "usize" => Ok("usize".to_owned()),
            "Isize" | "isize" => Ok("isize".to_owned()),
            "Bool" | "bool" => Ok("bool".to_owned()),
            "Char" | "char" => Ok("char".to_owned()),
            "Str" | "String" | "Text" => Ok("String".to_owned()),
            "Bytes" => Ok("Vec<u8>".to_owned()),
            "Unit" | "()" => Ok("()".to_owned()),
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
                if args.is_empty() {
                    return Err("generic type `Option` requires a type argument".to_owned());
                }
                let lowered = lower_type_args(args)?;
                Ok(format!("Option<{}>", lowered.join(", ")))
            }
            "Vec" => {
                if args.is_empty() {
                    return Err("generic type `Vec` requires a type argument".to_owned());
                }
                let lowered = lower_type_args(args)?;
                Ok(format!("Vec<{}>", lowered.join(", ")))
            }
            "BTreeMap" => {
                if args.is_empty() {
                    return Err("generic type `BTreeMap` requires type arguments".to_owned());
                }
                let lowered = lower_type_args(args)?;
                Ok(format!(
                    "std::collections::BTreeMap<{}>",
                    lowered.join(", ")
                ))
            }
            "BTreeSet" => {
                if args.is_empty() {
                    return Err("generic type `BTreeSet` requires a type argument".to_owned());
                }
                let lowered = lower_type_args(args)?;
                Ok(format!(
                    "std::collections::BTreeSet<{}>",
                    lowered.join(", ")
                ))
            }
            "Outcome" | "Result" => {
                if args.len() != 2 {
                    return Err(format!(
                        "generic type `{name}` requires 2 type arguments, got {}",
                        args.len()
                    ));
                }
                let ok_ty = lower_type(&args[0])?;
                let err_ty = lower_type(&args[1])?;
                if err_ty.starts_with("GiftFailure<") && err_ty.ends_with('>') {
                    Ok(format!("Result<{ok_ty}, {err_ty}>"))
                } else {
                    Ok(format!("Result<{ok_ty}, GiftFailure<{err_ty}>>"))
                }
            }
            other => {
                validate_ident(other, "generic type")?;
                if args.is_empty() {
                    return Ok(other.to_owned());
                }
                let lowered = lower_type_args(args)?;
                Ok(format!("{other}<{}>", lowered.join(", ")))
            }
        },
        Type::Fn { params, ret } => {
            let lowered_params = lower_type_args(params)?;
            let lowered_ret = lower_type(ret)?;
            Ok(format!("fn({}) -> {lowered_ret}", lowered_params.join(", ")))
        }
    }
}

fn lower_type_args(args: &[Type]) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        out.push(lower_type(arg)?);
    }
    Ok(out)
}

/// Returns `true` if `ty` references `Outcome<T, E>` or `Result<T, E>`, which lower to
/// `Result<T, GiftFailure<E>>` and therefore require `GiftFault` / `GiftFailure<E>` in scope.
pub(super) fn type_uses_gift_failure(ty: &Type) -> bool {
    match ty {
        Type::Int | Type::Bool => false,
        Type::Named(name) => name == "GiftFailure" || name == "GiftFault",
        Type::Generic { name, args } => {
            matches!(name.as_str(), "Outcome" | "Result" | "GiftFailure")
                || args.iter().any(type_uses_gift_failure)
        }
        Type::Fn { params, ret } => {
            params.iter().any(type_uses_gift_failure) || type_uses_gift_failure(ret)
        }
    }
}

fn block_types_use_gift_failure(block: &Block) -> bool {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { ty, value, .. } | Stmt::Var { ty, value, .. } => {
                if ty.as_ref().is_some_and(type_uses_gift_failure)
                    || expr_types_use_gift_failure(value)
                {
                    return true;
                }
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                if expr_types_use_gift_failure(value) {
                    return true;
                }
            }
            Stmt::For {
                start, end, body, ..
            } => {
                if expr_types_use_gift_failure(start)
                    || expr_types_use_gift_failure(end)
                    || block_types_use_gift_failure(body)
                {
                    return true;
                }
            }
            Stmt::Expr { expr, .. } => {
                if expr_types_use_gift_failure(expr) {
                    return true;
                }
            }
        }
    }
    block
        .tail
        .as_deref()
        .is_some_and(expr_types_use_gift_failure)
}

fn expr_types_use_gift_failure(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            expr_types_use_gift_failure(inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            expr_types_use_gift_failure(lhs) || expr_types_use_gift_failure(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_types_use_gift_failure(cond)
                || expr_types_use_gift_failure(then_expr)
                || expr_types_use_gift_failure(else_expr)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            args.iter().any(expr_types_use_gift_failure)
        }
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, fexpr)| expr_types_use_gift_failure(fexpr)),
        Expr::Match { scrutinee, arms } => {
            expr_types_use_gift_failure(scrutinee)
                || arms
                    .iter()
                    .any(|arm| expr_types_use_gift_failure(&arm.body))
        }
        Expr::Block(block) => block_types_use_gift_failure(block),
    }
}

/// Returns `true` if any declaration or annotation in `program` references `Outcome<T, E>` /
/// `Result<T, E>` so `GiftFault` and `GiftFailure<E>` are emitted on demand in the crate preamble.
pub(super) fn program_uses_gift_failure(program: &Program) -> bool {
    for rec in &program.records {
        if rec.fields.iter().any(|f| type_uses_gift_failure(&f.ty)) {
            return true;
        }
    }
    for eff in &program.effects {
        for op in &eff.ops {
            if type_uses_gift_failure(&op.ret_ty)
                || op.params.iter().any(|p| type_uses_gift_failure(&p.ty))
            {
                return true;
            }
        }
    }
    for func in &program.functions {
        if type_uses_gift_failure(&func.ret_ty)
            || func.params.iter().any(|p| type_uses_gift_failure(&p.ty))
            || block_types_use_gift_failure(&func.body)
        {
            return true;
        }
    }
    for design in &program.designs {
        if design.states.iter().any(|s| type_uses_gift_failure(&s.ty))
            || design
                .transitions
                .iter()
                .any(|t| !t.param_name.is_empty() && type_uses_gift_failure(&t.param_ty))
        {
            return true;
        }
    }
    false
}

pub(super) fn infer_expr_decimal_scale(expr: &Expr, state: &LowerState) -> Option<u8> {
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

/// Returns `true` if `rust_ty` is a lowered Gift `Bytes` vector (`Vec<u8>`,
/// `std::vec::Vec<u8>`, or `alloc::vec::Vec<u8>`), eligible for zero-copy `&[u8]` lowering.
#[must_use]
pub(super) fn is_bytes_rust_ty(rust_ty: &str) -> bool {
    crate::rust0_borrow_elision::is_bytes_vec_type(rust_ty)
}

/// Returns the canonical gated D2 `Cow<'_, str>` return type string.
#[must_use]
pub(super) fn lower_cow_str_return_ty() -> &'static str {
    "std::borrow::Cow<'_, str>"
}

/// Mirrors `rust0_master_backend::infer_borrow_first_type` to predict borrow-first ABI.
pub(super) fn will_backend_borrow_first(rust_ty: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RecordField, Span};

    #[test]
    fn emits_parse_dont_validate_for_invariant_records_and_prunes_tautologies() {
        let sp = Span::new(0, 0, 1, 1);
        let records = vec![
            RecordDecl {
                name: "Vault".to_owned(),
                fields: vec![RecordField {
                    name: "balance".to_owned(),
                    ty: Type::Int,
                    default: None,
                    span: sp,
                }],
                methods: Vec::new(),
                invariants: Vec::new(),
                is_unit: false,
                span: sp,
            },
            RecordDecl {
                name: "Counter".to_owned(),
                fields: vec![RecordField {
                    name: "ticks".to_owned(),
                    ty: Type::Named("u64".to_owned()),
                    default: None,
                    span: sp,
                }],
                methods: Vec::new(),
                invariants: Vec::new(),
                is_unit: false,
                span: sp,
            },
        ];
        let copy_names = compute_copy_record_names(&records, &BTreeSet::new());
        let mut invariants = BTreeMap::new();
        invariants.insert("Vault".to_owned(), vec!["balance >= 0".to_owned()]);
        invariants.insert("Counter".to_owned(), vec!["ticks >= 0".to_owned()]);

        let code = emit_records_and_enums_with_invariants(
            &records,
            &[],
            &copy_names,
            &invariants,
            &crate::workspace_manifest::Rust0ArchitectureLimits::default(),
        )
        .expect("record emission must succeed");

        assert!(code.contains("pub struct Vault {"));
        assert!(code.contains("    balance: i128,"));
        assert!(code.contains("pub fn try_new(balance: i128) -> Result<Self, &'static str>"));
        assert!(code.contains("pub struct Counter {"));
        assert!(code.contains("    pub ticks: u64,"));
        assert!(!code.contains("ticks >= 0"));
    }
}
