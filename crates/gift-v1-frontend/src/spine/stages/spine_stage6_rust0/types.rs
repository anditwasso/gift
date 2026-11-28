//! @spec(SPEC-M4)
//! Type validation, Copy classification, and nominal record/enum Rust-0 lowering.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::LowerState;
use super::analysis::validate_ident;
use crate::{BinOp, EnumDecl, Expr, Program, RecordDecl, Type};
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

pub(super) fn compute_copy_record_names(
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

pub(super) fn build_record_field_type_map(records: &[RecordDecl]) -> BTreeMap<String, BTreeMap<String, Type>> {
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

/// Emits Rust definitions for all `RecordDecl` structs and `EnumDecl` enums.
pub(super) fn emit_records_and_enums(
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
pub(super) fn lower_type(ty: &Type) -> Result<String, String> {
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
