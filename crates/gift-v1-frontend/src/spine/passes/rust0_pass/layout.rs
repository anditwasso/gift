//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Optimal physical representation refinement, alignment-descending layout
//! planning, Copy/borrow/inline analysis, and Wall 2 proof-erasure budgets
//! for P-1 Rust-0 codegen.

use super::surface_emit::split_result_type;
use super::surface_parse::{lower_p1_type_str, split_top_level};
use super::*;
use crate::proof_erasure_layout::{ErasedCheckKind, P1ErasureAndLayoutPlan, StructLayoutPlan};
use crate::{BinOp, Block, Expr, Stmt, Type};
use std::fmt::Write as _;

pub(super) fn parse_const_usize_arg(raw: &str) -> Option<usize> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut cleaned = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch == '_' {
            continue;
        }
        if !ch.is_ascii_digit() {
            return None;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<usize>().ok()
}

fn parse_i128_literal(raw: &str) -> Option<i128> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (neg, digits) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest.trim())
    } else {
        (false, trimmed)
    };
    let mut cleaned = String::with_capacity(digits.len() + usize::from(neg));
    if neg {
        cleaned.push('-');
    }
    for ch in digits.chars() {
        if ch == '_' {
            continue;
        }
        if !ch.is_ascii_digit() {
            return None;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() || cleaned == "-" {
        return None;
    }
    cleaned.parse::<i128>().ok()
}

pub(super) fn is_static_string_literal(raw: &str) -> bool {
    let bytes = raw.trim().as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' || bytes[bytes.len() - 1] != b'"' {
        return false;
    }
    let mut i = 1;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\' {
            if i + 2 >= bytes.len() {
                return false;
            }
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return false;
        }
        i += 1;
    }
    true
}

pub(super) fn parse_bounded_str_cap(ty: &str) -> Option<usize> {
    let inner = ty
        .trim()
        .strip_prefix("BoundedStr<")
        .and_then(|s| s.strip_suffix('>'))?;
    parse_const_usize_arg(inner)
}

pub(super) fn parse_small_linear_map_parts(ty: &str) -> Option<(&str, &str, usize)> {
    let inner = ty
        .trim()
        .strip_prefix("SmallLinearMap<")
        .and_then(|s| s.strip_suffix('>'))?;
    let parts = split_top_level(inner, b',');
    if parts.len() != 3 {
        return None;
    }
    let cap = parse_const_usize_arg(parts[2])?;
    Some((parts[0].trim(), parts[1].trim(), cap))
}

fn strip_outer_parens(raw: &str) -> &str {
    let mut s = raw.trim();
    while s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
        let mut depth: usize = 0;
        let mut wraps_all = true;
        for (idx, b) in s.bytes().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && idx + 1 < s.len() {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all && depth == 0 {
            s = s[1..s.len() - 1].trim();
        } else {
            break;
        }
    }
    s
}

fn extract_contract_len_upper_bounds(contracts: &P1Contracts) -> BTreeMap<String, usize> {
    let mut bounds: BTreeMap<String, usize> = BTreeMap::new();
    for clause in &contracts.always {
        for conjunct in clause.split("&&") {
            let expr = strip_outer_parens(conjunct);
            let (lhs, rhs, strict) = if let Some((l, r)) = expr.split_once("<=") {
                (l.trim(), r.trim(), false)
            } else if let Some((l, r)) = expr.split_once('<') {
                (l.trim(), r.trim(), true)
            } else {
                continue;
            };
            let Some(raw_n) = parse_const_usize_arg(rhs) else {
                continue;
            };
            let max_len = if strict {
                match raw_n.checked_sub(1) {
                    Some(v) if v >= 1 => v,
                    _ => continue,
                }
            } else {
                raw_n
            };
            if max_len == 0 {
                continue;
            }
            let field_name = if let Some(fname) = lhs.strip_suffix(".len()") {
                Some(fname.trim())
            } else {
                lhs.strip_prefix("len(")
                    .and_then(|s| s.strip_suffix(')'))
                    .map(str::trim)
            };
            if let Some(fname) = field_name
                && !fname.is_empty()
                && fname
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                bounds
                    .entry(fname.to_owned())
                    .and_modify(|cur| *cur = (*cur).min(max_len))
                    .or_insert(max_len);
            }
        }
    }
    bounds
}

fn extract_contract_narrow_decimal_fields(
    contracts: &P1Contracts,
    fields: &[P1Field],
) -> BTreeSet<String> {
    let decimal_names: BTreeSet<&str> = fields
        .iter()
        .filter(|f| f.is_decimal)
        .map(|f| f.name.as_str())
        .collect();
    if decimal_names.is_empty() {
        return BTreeSet::new();
    }

    let mut min_bounds: BTreeMap<String, i128> = BTreeMap::new();
    let mut max_bounds: BTreeMap<String, i128> = BTreeMap::new();

    for clause in &contracts.always {
        for conjunct in clause.split("&&") {
            let expr = strip_outer_parens(conjunct);
            if let Some((l, r)) = expr.split_once(">=") {
                let lhs = l.trim();
                if decimal_names.contains(lhs)
                    && let Some(val) = parse_i128_literal(r)
                {
                    min_bounds
                        .entry(lhs.to_owned())
                        .and_modify(|cur| *cur = (*cur).max(val))
                        .or_insert(val);
                }
            } else if let Some((l, r)) = expr.split_once("<=") {
                let lhs = l.trim();
                if decimal_names.contains(lhs)
                    && let Some(val) = parse_i128_literal(r)
                {
                    max_bounds
                        .entry(lhs.to_owned())
                        .and_modify(|cur| *cur = (*cur).min(val))
                        .or_insert(val);
                }
            } else if let Some((l, r)) = expr.split_once('>') {
                let lhs = l.trim();
                if decimal_names.contains(lhs)
                    && let Some(val) = parse_i128_literal(r).and_then(|v| v.checked_add(1))
                {
                    min_bounds
                        .entry(lhs.to_owned())
                        .and_modify(|cur| *cur = (*cur).max(val))
                        .or_insert(val);
                }
            } else if let Some((l, r)) = expr.split_once('<') {
                let lhs = l.trim();
                if decimal_names.contains(lhs)
                    && let Some(val) = parse_i128_literal(r).and_then(|v| v.checked_sub(1))
                {
                    max_bounds
                        .entry(lhs.to_owned())
                        .and_modify(|cur| *cur = (*cur).min(val))
                        .or_insert(val);
                }
            }
        }
    }

    let mut narrow = BTreeSet::new();
    for name in decimal_names {
        if let (Some(&lo), Some(&hi)) = (min_bounds.get(name), max_bounds.get(name))
            && lo <= hi
            && lo >= i64::MIN as i128
            && hi <= i64::MAX as i128
        {
            narrow.insert(name.to_owned());
        }
    }
    narrow
}

fn refine_p1_fields_with_contracts(fields: &mut [P1Field], contracts: &P1Contracts) {
    if !contracts.has_any() {
        return;
    }
    let len_bounds = extract_contract_len_upper_bounds(contracts);
    let narrow_decimals = extract_contract_narrow_decimal_fields(contracts, fields);

    for field in fields.iter_mut() {
        if field.ty == "String"
            && let Some(&cap) = len_bounds.get(&field.name)
            && (1..=BOUNDED_STR_MAX_INLINE_BYTES).contains(&cap)
        {
            field.ty = format!("BoundedStr<{cap}>");
            continue;
        }
        if field.is_decimal && field.ty == "i128" && narrow_decimals.contains(&field.name) {
            field.ty = "ScaledI64".to_owned();
            continue;
        }
        if let Some(&cap) = len_bounds.get(&field.name)
            && (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap)
        {
            if let Some(inner) = field
                .ty
                .strip_prefix("std::collections::BTreeMap<")
                .and_then(|s| s.strip_suffix('>'))
            {
                let kv = split_top_level(inner, b',');
                if kv.len() == 2 {
                    field.ty = format!("SmallLinearMap<{}, {}, {cap}>", kv[0].trim(), kv[1].trim());
                    continue;
                }
            }
            if let Some(inner) = field
                .ty
                .strip_prefix("std::collections::BTreeSet<")
                .and_then(|s| s.strip_suffix('>'))
            {
                let elem = inner.trim();
                if !elem.is_empty() {
                    field.ty = format!("SmallLinearMap<{elem}, (), {cap}>");
                }
            }
        }
    }
}

pub(super) fn refine_p1_module_optimal_reprs(module: &mut P1Module) {
    for decl in &mut module.types {
        if let P1TypeKind::Record {
            fields, contracts, ..
        } = &mut decl.kind
        {
            refine_p1_fields_with_contracts(fields, contracts);
        }
    }
    for unit in &mut module.units {
        refine_p1_fields_with_contracts(&mut unit.fields, &unit.contracts);
    }
}

pub(super) fn emit_p1_optimal_repr_helpers(body: &str, out: &mut String) {
    if body.contains("BoundedStr<") && !body.contains("pub struct BoundedStr<") {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
        );
        let _ = writeln!(out, "pub struct BoundedStr<const N: usize> {{");
        let _ = writeln!(out, "    pub bytes: [u8; N],");
        let _ = writeln!(out, "    pub len: u8,");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl<const N: usize> BoundedStr<N> {{");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn len(&self) -> usize {{");
        let _ = writeln!(out, "        self.len as usize");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn is_empty(&self) -> bool {{");
        let _ = writeln!(out, "        self.len == 0");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl<const N: usize> Default for BoundedStr<N> {{");
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(out, "    fn default() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        let _ = writeln!(out, "            bytes: [0_u8; N],");
        let _ = writeln!(out, "            len: 0,");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
    }

    if body.contains("ScaledI64") && !body.contains("pub struct ScaledI64(") {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[repr(transparent)]");
        let _ = writeln!(
            out,
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]"
        );
        let _ = writeln!(out, "pub struct ScaledI64(pub i64);");
    }

    if body.contains("SmallLinearMap<") && !body.contains("pub struct SmallLinearMap<") {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        let _ = writeln!(out, "pub struct SmallLinearMap<K, V, const N: usize> {{");
        let _ = writeln!(out, "    pub entries: [Option<(K, V)>; N],");
        let _ = writeln!(out, "    pub len: usize,");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl<K, V, const N: usize> SmallLinearMap<K, V, N> {{");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn len(&self) -> usize {{");
        let _ = writeln!(out, "        self.len");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn is_empty(&self) -> bool {{");
        let _ = writeln!(out, "        self.len == 0");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "impl<K, V, const N: usize> Default for SmallLinearMap<K, V, N> {{"
        );
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(out, "    fn default() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        let _ = writeln!(out, "            entries: core::array::from_fn(|_| None),");
        let _ = writeln!(out, "            len: 0,");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
    }
}

pub(super) fn p1_program_is_empty(program: &crate::Program) -> bool {
    program.records.is_empty()
        && program.enums.is_empty()
        && program.effects.is_empty()
        && program.designs.is_empty()
        && program.functions.is_empty()
        && program.specs.is_empty()
}

pub(super) fn format_p1_ir_type(ty: &Type) -> String {
    match ty {
        Type::Int => "i128".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => match name.as_str() {
            "Unit" => "()".to_owned(),
            "Int" | "Decimal" | "Duration" => "i128".to_owned(),
            "ScaledI64" | "NarrowDecimal" | "SmallDecimal" | "Decimal64" => "ScaledI64".to_owned(),
            "Bool" => "bool".to_owned(),
            "StaticText" | "ConstText" | "StaticStr" | "LiteralText" | "&'static str" => {
                "&'static str".to_owned()
            }
            "String" | "Str" | "Text" => "String".to_owned(),
            other => {
                if other.contains('<') && other.ends_with('>') {
                    lower_p1_type_str(other).unwrap_or_else(|_| other.to_owned())
                } else {
                    other.to_owned()
                }
            }
        },
        Type::Generic { name, args } => {
            let lowered_args: Vec<String> = args
                .iter()
                .map(|a| match a {
                    Type::Named(s) if s == "static" || s == "'static" => "static".to_owned(),
                    Type::Named(s) if parse_const_usize_arg(s).is_some() => s.clone(),
                    _ => format_p1_ir_type(a),
                })
                .collect();
            match name.as_str() {
                "Text" | "Str" | "String" | "BoundedStr" if lowered_args.len() == 1 => {
                    if lowered_args[0] == "static" {
                        "&'static str".to_owned()
                    } else if let Some(cap) = parse_const_usize_arg(&lowered_args[0]) {
                        if (1..=BOUNDED_STR_MAX_INLINE_BYTES).contains(&cap) {
                            format!("BoundedStr<{cap}>")
                        } else {
                            "String".to_owned()
                        }
                    } else {
                        "String".to_owned()
                    }
                }
                "Decimal" if !lowered_args.is_empty() && lowered_args.len() <= 2 => {
                    if let Some(scale) = parse_const_usize_arg(&lowered_args[0])
                        && scale <= NARROW_DECIMAL_MAX_SCALE
                    {
                        return "ScaledI64".to_owned();
                    }
                    "i128".to_owned()
                }
                "Outcome" | "Result" if lowered_args.len() == 2 => {
                    format!("Result<{}, {}>", lowered_args[0], lowered_args[1])
                }
                "Option" if lowered_args.len() == 1 => format!("Option<{}>", lowered_args[0]),
                "Box" if lowered_args.len() == 1 => format!("Box<{}>", lowered_args[0]),
                "Vec" | "List" if lowered_args.len() == 1 => format!("Vec<{}>", lowered_args[0]),
                "BTreeMap" | "Map" | "BoundedMap" | "SmallLinearMap" | "DetIndexMap"
                    if lowered_args.len() == 3 =>
                {
                    if let Some(cap) = parse_const_usize_arg(&lowered_args[2])
                        && (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap)
                    {
                        return format!(
                            "SmallLinearMap<{}, {}, {cap}>",
                            lowered_args[0], lowered_args[1]
                        );
                    }
                    format!(
                        "std::collections::BTreeMap<{}, {}>",
                        lowered_args[0], lowered_args[1]
                    )
                }
                "BTreeMap" | "Map" | "HashMap" if lowered_args.len() == 2 => {
                    format!(
                        "std::collections::BTreeMap<{}, {}>",
                        lowered_args[0], lowered_args[1]
                    )
                }
                "BTreeSet" | "Set" | "BoundedSet" if lowered_args.len() == 2 => {
                    if let Some(cap) = parse_const_usize_arg(&lowered_args[1])
                        && (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap)
                    {
                        return format!("SmallLinearMap<{}, (), {cap}>", lowered_args[0]);
                    }
                    format!("std::collections::BTreeSet<{}>", lowered_args[0])
                }
                "BTreeSet" | "Set" | "HashSet" if lowered_args.len() == 1 => {
                    format!("std::collections::BTreeSet<{}>", lowered_args[0])
                }
                _ => format!("{name}<{}>", lowered_args.join(", ")),
            }
        }
    }
}

pub(super) fn format_p1_ir_type_with_range(
    ty: &Type,
    item_name: &str,
    ranges: &BTreeMap<String, VerifiedRange>,
) -> String {
    if let Type::Named(name) = ty
        && name == "Decimal"
        && let Some(vr) = ranges.get(item_name)
        && vr.min <= vr.max
        && vr.min >= i64::MIN as i128
        && vr.max <= i64::MAX as i128
    {
        return "ScaledI64".to_owned();
    }
    format_p1_ir_type(ty)
}

pub(super) fn to_p1_snake_case(ident: &str) -> String {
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

pub(super) fn p1_ir_block_uses_perform(block: &Block) -> bool {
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
    block.tail.as_deref().is_some_and(p1_ir_expr_uses_perform)
}

/// Pre-indexed `BTreeMap`/`BTreeSet` symbol, type, port, and layout tables for
/// `O(log N)` IR lowering with zero linear scans.
pub(super) struct ProgramIrIndex {
    pub(super) copy_types: BTreeSet<String>,
    pub(super) non_copy_records: BTreeSet<String>,
    pub(super) type_layouts: BTreeMap<String, (usize, usize)>,
}

impl ProgramIrIndex {
    pub(super) fn build(program: &crate::Program) -> Self {
        let mut copy_types = BTreeSet::new();
        let mut type_layouts: BTreeMap<String, (usize, usize)> = BTreeMap::new();

        for en in &program.enums {
            copy_types.insert(en.name.clone());
            type_layouts.insert(en.name.clone(), (1, 1));
        }

        // Fixed-point Copy and layout size computation for IR records.
        for _ in 0..=program.records.len().min(16) {
            let mut changed = false;
            for rec in &program.records {
                let mut all_copy = true;
                let mut max_align: usize = 1;
                let mut field_layouts: Vec<(usize, usize)> = Vec::with_capacity(rec.fields.len());
                for f in &rec.fields {
                    let fty = format_p1_ir_type(&f.ty);
                    if !is_copy_rust_type(&fty, &copy_types) {
                        all_copy = false;
                    }
                    let (a, s) = estimate_rust_type_align_size(&fty, &type_layouts);
                    if a > max_align {
                        max_align = a;
                    }
                    field_layouts.push((a, s));
                }
                field_layouts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                let mut offset: usize = 0;
                for (a, s) in field_layouts {
                    offset = align_up(offset, a).saturating_add(s);
                }
                let aligned_size = align_up(offset, max_align);
                let new_layout = (max_align, aligned_size);
                if type_layouts.insert(rec.name.clone(), new_layout) != Some(new_layout) {
                    changed = true;
                }
                if all_copy
                    && aligned_size <= SMALL_COPY_RECORD_MAX_BYTES
                    && copy_types.insert(rec.name.clone())
                {
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let mut non_copy_records = BTreeSet::new();
        for rec in &program.records {
            if !copy_types.contains(&rec.name) {
                non_copy_records.insert(rec.name.clone());
            }
        }

        Self {
            copy_types,
            non_copy_records,
            type_layouts,
        }
    }
}

/// Pre-indexed `BTreeMap`/`BTreeSet` symbol, type, unit, port, and layout tables
/// for `O(log N)` P-1 surface lowering with zero linear scans.
pub(super) struct P1ModuleIndex<'a> {
    pub(super) types_by_name: BTreeMap<&'a str, &'a P1TypeDecl>,
    pub(super) units_by_name: BTreeMap<&'a str, &'a P1UnitDecl>,
    pub(super) enum_unit_variants: BTreeMap<&'a str, &'a str>,
    pub(super) copy_types: BTreeSet<String>,
    pub(super) non_copy_records: BTreeSet<String>,
    pub(super) type_layouts: BTreeMap<String, (usize, usize)>,
}

impl<'a> P1ModuleIndex<'a> {
    pub(super) fn build(module: &'a P1Module) -> Self {
        let mut types_by_name = BTreeMap::new();
        let mut enum_unit_variants = BTreeMap::new();
        let mut copy_types = BTreeSet::new();
        let mut type_layouts: BTreeMap<String, (usize, usize)> = BTreeMap::new();

        for decl in &module.types {
            types_by_name.insert(decl.name.as_str(), decl);
            match &decl.kind {
                P1TypeKind::Marker => {
                    if decl.generics.is_empty() {
                        copy_types.insert(decl.name.clone());
                        type_layouts.insert(decl.name.clone(), (1, 0));
                    }
                }
                P1TypeKind::Enum { variants } => {
                    let mut has_payload = false;
                    for v in variants {
                        if v.fields.is_empty() && v.tuple_tys.is_empty() {
                            enum_unit_variants
                                .entry(decl.name.as_str())
                                .or_insert(v.name.as_str());
                        } else {
                            has_payload = true;
                        }
                    }
                    if !has_payload && decl.generics.is_empty() {
                        copy_types.insert(decl.name.clone());
                        type_layouts.insert(decl.name.clone(), (1, 1));
                    } else {
                        type_layouts.insert(decl.name.clone(), (8, 24));
                    }
                }
                P1TypeKind::Alias { .. } | P1TypeKind::Record { .. } => {}
            }
        }

        let mut units_by_name = BTreeMap::new();
        for unit in &module.units {
            units_by_name.insert(unit.name.as_str(), unit);
            if unit.is_marker && unit.fields.is_empty() {
                copy_types.insert(unit.name.clone());
                type_layouts.insert(unit.name.clone(), (16, 16));
            }
        }

        // Fixed-point Copy and layout estimation for records, aliases, and units.
        let max_iters = (module.types.len() + module.units.len()).min(16);
        for _ in 0..=max_iters {
            let mut changed = false;
            for decl in &module.types {
                match &decl.kind {
                    P1TypeKind::Alias { target } if decl.generics.is_empty() => {
                        let layout = estimate_rust_type_align_size(target, &type_layouts);
                        if type_layouts.insert(decl.name.clone(), layout) != Some(layout) {
                            changed = true;
                        }
                        if is_copy_rust_type(target, &copy_types)
                            && layout.1 <= SMALL_COPY_RECORD_MAX_BYTES
                            && copy_types.insert(decl.name.clone())
                        {
                            changed = true;
                        }
                    }
                    P1TypeKind::Record { fields, .. } if decl.generics.is_empty() => {
                        let (all_copy, max_align, aligned_size) =
                            compute_fields_copy_and_layout(fields, &copy_types, &type_layouts);
                        let new_layout = (max_align, aligned_size);
                        if type_layouts.insert(decl.name.clone(), new_layout) != Some(new_layout) {
                            changed = true;
                        }
                        if all_copy
                            && aligned_size <= SMALL_COPY_RECORD_MAX_BYTES
                            && copy_types.insert(decl.name.clone())
                        {
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
            for unit in &module.units {
                if unit.is_marker && unit.fields.is_empty() {
                    continue;
                }
                let (all_copy, max_align, aligned_size) =
                    compute_fields_copy_and_layout(&unit.fields, &copy_types, &type_layouts);
                let new_layout = (max_align, aligned_size);
                if type_layouts.insert(unit.name.clone(), new_layout) != Some(new_layout) {
                    changed = true;
                }
                if all_copy
                    && aligned_size <= SMALL_COPY_RECORD_MAX_BYTES
                    && copy_types.insert(unit.name.clone())
                {
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let mut non_copy_records = BTreeSet::new();
        for decl in &module.types {
            if matches!(decl.kind, P1TypeKind::Record { .. })
                && decl.generics.is_empty()
                && !copy_types.contains(&decl.name)
            {
                non_copy_records.insert(decl.name.clone());
            }
        }
        for unit in &module.units {
            if !(unit.is_marker && unit.fields.is_empty()) && !copy_types.contains(&unit.name) {
                non_copy_records.insert(unit.name.clone());
            }
        }

        Self {
            types_by_name,
            units_by_name,
            enum_unit_variants,
            copy_types,
            non_copy_records,
            type_layouts,
        }
    }
}

pub(super) const fn align_up(size: usize, align: usize) -> usize {
    if align <= 1 {
        return size;
    }
    let rem = size % align;
    if rem == 0 {
        size
    } else {
        size.saturating_add(align - rem)
    }
}

pub(super) fn compute_fields_copy_and_layout(
    fields: &[P1Field],
    copy_types: &BTreeSet<String>,
    type_layouts: &BTreeMap<String, (usize, usize)>,
) -> (bool, usize, usize) {
    let mut all_copy = true;
    let mut max_align: usize = 1;
    let mut field_layouts: Vec<(usize, usize)> = Vec::with_capacity(fields.len());
    for f in fields {
        if !is_copy_rust_type(&f.ty, copy_types) {
            all_copy = false;
        }
        let (a, s) = estimate_rust_type_align_size(&f.ty, type_layouts);
        if a > max_align {
            max_align = a;
        }
        field_layouts.push((a, s));
    }
    field_layouts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut offset: usize = 0;
    for (a, s) in field_layouts {
        offset = align_up(offset, a).saturating_add(s);
    }
    (all_copy, max_align, align_up(offset, max_align))
}

pub(super) fn is_copy_rust_type(ty: &str, copy_types: &BTreeSet<String>) -> bool {
    let trimmed = ty.trim();
    if matches!(
        trimmed,
        "()" | "bool"
            | "i8"
            | "u8"
            | "i16"
            | "u16"
            | "i32"
            | "u32"
            | "i64"
            | "u64"
            | "i128"
            | "u128"
            | "isize"
            | "usize"
            | "f32"
            | "f64"
            | "char"
            | "ScaledI64"
            | "&'static str"
    ) {
        return true;
    }
    if parse_bounded_str_cap(trimmed).is_some() {
        return true;
    }
    if copy_types.contains(trimmed) {
        return true;
    }
    if let Some(inner) = trimmed
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return is_copy_rust_type(inner, copy_types);
    }
    if let Some((ok_ty, err_ty)) = split_result_type(trimmed) {
        return is_copy_rust_type(ok_ty, copy_types) && is_copy_rust_type(err_ty, copy_types);
    }
    false
}

pub(super) fn estimate_rust_type_align_size(
    ty: &str,
    type_layouts: &BTreeMap<String, (usize, usize)>,
) -> (usize, usize) {
    let trimmed = ty.trim();
    match trimmed {
        "()" => return (1, 0),
        "bool" | "i8" | "u8" => return (1, 1),
        "i16" | "u16" => return (2, 2),
        "i32" | "u32" | "f32" | "char" => return (4, 4),
        "i64" | "u64" | "f64" | "isize" | "usize" | "ScaledI64" => return (8, 8),
        "&'static str" | "&str" => return (8, 16),
        "i128" | "u128" => return (16, 16),
        "String" => return (8, 24),
        _ => {}
    }
    if let Some(cap) = parse_bounded_str_cap(trimmed) {
        return (1, cap.saturating_add(1));
    }
    if trimmed.starts_with("Box<") && trimmed.ends_with('>') {
        return (8, 8);
    }
    if let Some((k_ty, v_ty, cap)) = parse_small_linear_map_parts(trimmed) {
        let (ak, sk) = estimate_rust_type_align_size(k_ty, type_layouts);
        let (av, sv) = estimate_rust_type_align_size(v_ty, type_layouts);
        let entry_align = ak.max(av).max(1);
        let entry_size = align_up(sk.saturating_add(sv).saturating_add(1), entry_align);
        let total_align = entry_align.max(8);
        let total_size = align_up(
            8_usize.saturating_add(entry_size.saturating_mul(cap)),
            total_align,
        );
        return (total_align, total_size);
    }
    if trimmed.starts_with("Vec<")
        || trimmed.starts_with("std::collections::BTreeMap<")
        || trimmed.starts_with("std::collections::BTreeSet<")
    {
        return (8, 24);
    }
    if let Some(inner) = trimmed
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
    {
        let (a, s) = estimate_rust_type_align_size(inner, type_layouts);
        return (a, s.saturating_add(a));
    }
    if let Some((ok_ty, err_ty)) = split_result_type(trimmed) {
        let (a1, s1) = estimate_rust_type_align_size(ok_ty, type_layouts);
        let (a2, s2) = estimate_rust_type_align_size(err_ty, type_layouts);
        let a = a1.max(a2);
        return (a, s1.max(s2).saturating_add(a));
    }
    if let Some(&layout) = type_layouts.get(trimmed) {
        return layout;
    }
    (8, 16)
}

/// Stably reorders fields in alignment-descending, size-descending order to
/// eliminate interior struct padding while preserving declaration order on ties.
pub(super) fn reorder_p1_fields_by_alignment<'a>(
    fields: &'a [P1Field],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
) -> Vec<&'a P1Field> {
    let mut ordered: Vec<&'a P1Field> = fields.iter().collect();
    if enable_layout_opt && ordered.len() > 1 {
        ordered.sort_by(|a, b| {
            let (align_a, size_a) = estimate_rust_type_align_size(&a.ty, type_layouts);
            let (align_b, size_b) = estimate_rust_type_align_size(&b.ty, type_layouts);
            align_b.cmp(&align_a).then_with(|| size_b.cmp(&size_a))
        });
    }
    ordered
}

fn effective_ir_record_field_align_size(
    rec_name: &str,
    field: &crate::RecordField,
    type_layouts: &BTreeMap<String, (usize, usize)>,
    verified_ranges: &BTreeMap<String, VerifiedRange>,
    recursive_boxed_fields: &BTreeSet<(String, String)>,
) -> (usize, usize) {
    let base_fty = format_p1_ir_type_with_range(&field.ty, &field.name, verified_ranges);
    let is_boxed_edge = !recursive_boxed_fields.is_empty()
        && recursive_boxed_fields
            .iter()
            .any(|(r, f)| r == rec_name && f == &field.name);
    if is_boxed_edge && !base_fty.starts_with("Box<") {
        (8, 8)
    } else {
        estimate_rust_type_align_size(&base_fty, type_layouts)
    }
}

fn reorder_ir_record_fields_by_alignment<'a>(
    rec_name: &str,
    fields: &'a [crate::RecordField],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    verified_ranges: &BTreeMap<String, VerifiedRange>,
    recursive_boxed_fields: &BTreeSet<(String, String)>,
    enable_layout_opt: bool,
) -> Vec<&'a crate::RecordField> {
    let mut ordered: Vec<&'a crate::RecordField> = fields.iter().collect();
    if enable_layout_opt && ordered.len() > 1 {
        ordered.sort_by(|a, b| {
            let (align_a, size_a) = effective_ir_record_field_align_size(
                rec_name,
                a,
                type_layouts,
                verified_ranges,
                recursive_boxed_fields,
            );
            let (align_b, size_b) = effective_ir_record_field_align_size(
                rec_name,
                b,
                type_layouts,
                verified_ranges,
                recursive_boxed_fields,
            );
            align_b.cmp(&align_a).then_with(|| size_b.cmp(&size_a))
        });
    }
    ordered
}

fn reorder_ir_design_states_by_alignment<'a>(
    states: &'a [crate::DesignStateDecl],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    verified_ranges: &BTreeMap<String, VerifiedRange>,
    enable_layout_opt: bool,
) -> Vec<&'a crate::DesignStateDecl> {
    let mut ordered: Vec<&'a crate::DesignStateDecl> = states.iter().collect();
    if enable_layout_opt && ordered.len() > 1 {
        ordered.sort_by(|a, b| {
            let (align_a, size_a) = estimate_rust_type_align_size(
                &format_p1_ir_type_with_range(&a.ty, &a.name, verified_ranges),
                type_layouts,
            );
            let (align_b, size_b) = estimate_rust_type_align_size(
                &format_p1_ir_type_with_range(&b.ty, &b.name, verified_ranges),
                type_layouts,
            );
            align_b.cmp(&align_a).then_with(|| size_b.cmp(&size_a))
        });
    }
    ordered
}

pub(super) fn reorder_p1_fields_with_plan<'a>(
    fields: &'a [P1Field],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
    struct_plan: Option<&StructLayoutPlan>,
) -> Vec<&'a P1Field> {
    if enable_layout_opt
        && let Some(plan) = struct_plan
    {
        let mut by_name: BTreeMap<&str, &'a P1Field> = BTreeMap::new();
        for f in fields {
            by_name.insert(f.name.as_str(), f);
        }
        let mut ordered = Vec::with_capacity(fields.len());
        for pf in &plan.optimized_fields {
            if let Some(f) = by_name.remove(pf.name.as_str()) {
                ordered.push(f);
            }
        }
        if by_name.is_empty() && ordered.len() == fields.len() {
            let aligns_descending = ordered.windows(2).all(|w| {
                let (align_a, _) = estimate_rust_type_align_size(&w[0].ty, type_layouts);
                let (align_b, _) = estimate_rust_type_align_size(&w[1].ty, type_layouts);
                align_a >= align_b
            });
            if aligns_descending {
                return ordered;
            }
        }
    }
    reorder_p1_fields_by_alignment(fields, type_layouts, enable_layout_opt)
}

pub(super) fn reorder_ir_record_fields_with_plan<'a>(
    rec_name: &str,
    fields: &'a [crate::RecordField],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    verified_ranges: &BTreeMap<String, VerifiedRange>,
    recursive_boxed_fields: &BTreeSet<(String, String)>,
    enable_layout_opt: bool,
    struct_plan: Option<&StructLayoutPlan>,
) -> Vec<&'a crate::RecordField> {
    if enable_layout_opt
        && let Some(plan) = struct_plan
    {
        let mut by_name: BTreeMap<&str, &'a crate::RecordField> = BTreeMap::new();
        for f in fields {
            by_name.insert(f.name.as_str(), f);
        }
        let mut ordered = Vec::with_capacity(fields.len());
        for pf in &plan.optimized_fields {
            if let Some(f) = by_name.remove(pf.name.as_str()) {
                ordered.push(f);
            }
        }
        if by_name.is_empty() && ordered.len() == fields.len() {
            let aligns_descending = ordered.windows(2).all(|w| {
                let (align_a, _) = effective_ir_record_field_align_size(
                    rec_name,
                    w[0],
                    type_layouts,
                    verified_ranges,
                    recursive_boxed_fields,
                );
                let (align_b, _) = effective_ir_record_field_align_size(
                    rec_name,
                    w[1],
                    type_layouts,
                    verified_ranges,
                    recursive_boxed_fields,
                );
                align_a >= align_b
            });
            if aligns_descending {
                return ordered;
            }
        }
    }
    reorder_ir_record_fields_by_alignment(
        rec_name,
        fields,
        type_layouts,
        verified_ranges,
        recursive_boxed_fields,
        enable_layout_opt,
    )
}

pub(super) fn reorder_ir_design_states_with_plan<'a>(
    states: &'a [crate::DesignStateDecl],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    verified_ranges: &BTreeMap<String, VerifiedRange>,
    enable_layout_opt: bool,
    struct_plan: Option<&StructLayoutPlan>,
) -> Vec<&'a crate::DesignStateDecl> {
    if enable_layout_opt
        && let Some(plan) = struct_plan
    {
        let mut by_name: BTreeMap<&str, &'a crate::DesignStateDecl> = BTreeMap::new();
        for st in states {
            by_name.insert(st.name.as_str(), st);
        }
        let mut ordered = Vec::with_capacity(states.len());
        for pf in &plan.optimized_fields {
            if let Some(st) = by_name.remove(pf.name.as_str()) {
                ordered.push(st);
            }
        }
        if by_name.is_empty() && ordered.len() == states.len() {
            let aligns_descending = ordered.windows(2).all(|w| {
                let (align_a, _) = estimate_rust_type_align_size(
                    &format_p1_ir_type_with_range(&w[0].ty, &w[0].name, verified_ranges),
                    type_layouts,
                );
                let (align_b, _) = estimate_rust_type_align_size(
                    &format_p1_ir_type_with_range(&w[1].ty, &w[1].name, verified_ranges),
                    type_layouts,
                );
                align_a >= align_b
            });
            if aligns_descending {
                return ordered;
            }
        }
    }
    reorder_ir_design_states_by_alignment(states, type_layouts, verified_ranges, enable_layout_opt)
}

#[derive(Debug, Default)]
pub(super) struct OwnerErasureBudget {
    pub(super) overflow_add: usize,
    pub(super) overflow_sub: usize,
    pub(super) overflow_mul: usize,
    pub(super) div_zero: usize,
    pub(super) bounds: usize,
}

pub(super) fn build_owner_erasure_budgets(
    plan: &P1ErasureAndLayoutPlan,
) -> BTreeMap<String, OwnerErasureBudget> {
    let mut budgets: BTreeMap<String, OwnerErasureBudget> = BTreeMap::new();
    if !(plan.wall2_verified && plan.erasure_plan.wall2_certified) {
        return budgets;
    }
    for site in &plan.erasure_plan.erased_sites {
        let entry = budgets.entry(site.owner.clone()).or_default();
        match site.kind {
            ErasedCheckKind::Overflow => match site.op_label.as_str() {
                "+" | "+?" => entry.overflow_add = entry.overflow_add.saturating_add(1),
                "-" | "-?" => entry.overflow_sub = entry.overflow_sub.saturating_add(1),
                "*" | "*?" => entry.overflow_mul = entry.overflow_mul.saturating_add(1),
                _ => {}
            },
            ErasedCheckKind::DivZero => {
                entry.div_zero = entry.div_zero.saturating_add(1);
            }
            ErasedCheckKind::Bounds => {
                entry.bounds = entry.bounds.saturating_add(1);
            }
        }
    }
    budgets
}

fn ir_expr_stats(expr: &Expr) -> (usize, bool) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => (1, false),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            let (n, c) = ir_expr_stats(inner);
            (n + 1, c)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            let (n1, c1) = ir_expr_stats(lhs);
            let (n2, c2) = ir_expr_stats(rhs);
            (1 + n1 + n2, c1 || c2)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let (n1, c1) = ir_expr_stats(cond);
            let (n2, c2) = ir_expr_stats(then_expr);
            let (n3, c3) = ir_expr_stats(else_expr);
            (1 + n1 + n2 + n3, c1 || c2 || c3)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            let mut total = 1;
            for a in args {
                total += ir_expr_stats(a).0;
            }
            (total, true)
        }
        Expr::RecordLit { fields, .. } => {
            let mut total = 1;
            let mut has_call = false;
            for (_, e) in fields {
                let (n, c) = ir_expr_stats(e);
                total += n;
                has_call |= c;
            }
            (total, has_call)
        }
        Expr::Match { scrutinee, arms } => {
            let (mut total, mut has_call) = ir_expr_stats(scrutinee);
            total += 1;
            for arm in arms {
                let (n, c) = ir_expr_stats(&arm.body);
                total += n;
                has_call |= c;
            }
            (total, has_call)
        }
        Expr::Block(block) => ir_block_stats(block),
    }
}

fn ir_block_stats(block: &Block) -> (usize, bool) {
    let mut nodes: usize = 0;
    let mut has_call_or_loop = false;
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                let (n, c) = ir_expr_stats(value);
                nodes += 1 + n;
                has_call_or_loop |= c;
            }
            Stmt::For {
                start, end, body, ..
            } => {
                let (n1, _) = ir_expr_stats(start);
                let (n2, _) = ir_expr_stats(end);
                let (n3, _) = ir_block_stats(body);
                nodes += 1 + n1 + n2 + n3;
                has_call_or_loop = true;
            }
            Stmt::Expr { expr, .. } => {
                let (n, c) = ir_expr_stats(expr);
                nodes += n;
                has_call_or_loop |= c;
            }
        }
    }
    if let Some(tail) = &block.tail {
        let (n, c) = ir_expr_stats(tail);
        nodes += n;
        has_call_or_loop |= c;
    }
    (nodes, has_call_or_loop)
}

pub(super) fn ir_inline_attr_for_pure_fn(body: &Block) -> &'static str {
    let (nodes, has_call_or_loop) = ir_block_stats(body);
    if !has_call_or_loop && body.stmts.len() <= 2 && nodes <= 10 {
        "#[inline(always)]"
    } else {
        "#[inline]"
    }
}

pub(super) fn surface_inline_attr_for_pure_fn(body_raw: &str) -> &'static str {
    let trimmed = body_raw.trim();
    if trimmed.is_empty() {
        return "#[inline(always)]";
    }
    let line_count = trimmed.lines().count();
    let has_call = trimmed.contains('(') && !trimmed.starts_with("when ");
    if !has_call && line_count <= 3 && trimmed.len() <= 80 {
        "#[inline(always)]"
    } else {
        "#[inline]"
    }
}

fn ir_expr_only_reads_param_fields(expr: &Expr, param_name: &str) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => true,
        Expr::Var(name) => name != param_name,
        Expr::FieldAccess { target, .. } => match target.as_ref() {
            Expr::Var(name) if name == param_name => true,
            other => ir_expr_only_reads_param_fields(other, param_name),
        },
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            ir_expr_only_reads_param_fields(inner, param_name)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            ir_expr_only_reads_param_fields(lhs, param_name)
                && ir_expr_only_reads_param_fields(rhs, param_name)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            ir_expr_only_reads_param_fields(cond, param_name)
                && ir_expr_only_reads_param_fields(then_expr, param_name)
                && ir_expr_only_reads_param_fields(else_expr, param_name)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => args
            .iter()
            .all(|a| ir_expr_only_reads_param_fields(a, param_name)),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .all(|(_, e)| ir_expr_only_reads_param_fields(e, param_name)),
        Expr::Match { scrutinee, arms } => {
            ir_expr_only_reads_param_fields(scrutinee, param_name)
                && arms
                    .iter()
                    .all(|a| ir_expr_only_reads_param_fields(&a.body, param_name))
        }
        Expr::Block(block) => ir_block_only_reads_param_fields(block, param_name),
    }
}

pub(super) fn ir_block_only_reads_param_fields(block: &Block, param_name: &str) -> bool {
    for stmt in &block.stmts {
        let ok = match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                name != param_name && ir_expr_only_reads_param_fields(value, param_name)
            }
            Stmt::Assign { name, value, .. } => {
                name != param_name && ir_expr_only_reads_param_fields(value, param_name)
            }
            Stmt::Return { value, .. } => ir_expr_only_reads_param_fields(value, param_name),
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                var != param_name
                    && ir_expr_only_reads_param_fields(start, param_name)
                    && ir_expr_only_reads_param_fields(end, param_name)
                    && ir_block_only_reads_param_fields(body, param_name)
            }
            Stmt::Expr { expr, .. } => ir_expr_only_reads_param_fields(expr, param_name),
        };
        if !ok {
            return false;
        }
    }
    block
        .tail
        .as_deref()
        .is_none_or(|t| ir_expr_only_reads_param_fields(t, param_name))
}

pub(super) fn p1_body_only_borrows_param(body: &str, param_name: &str) -> bool {
    let bytes = body.as_bytes();
    let mut i: usize = 0;
    let mut in_string = false;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_non_ws = Some(b'"');
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            prev_non_ws = Some(b'"');
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &body[start..i];
            if ident == param_name && prev_non_ws != Some(b'.') {
                let mut look = i;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if bytes.get(look) != Some(&b'.') {
                    return false;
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
    true
}

/// Evaluates an exact inclusive `i128` interval `[min, max]` for `expr` under
/// Wall 2 `VerifiedRange` bounds. Returns `None` if any operand lacks a proven
/// bound or if exact `i128` arithmetic could overflow.
pub(super) fn eval_ir_expr_interval(
    expr: &Expr,
    ranges: &BTreeMap<String, VerifiedRange>,
) -> Option<(i128, i128)> {
    match expr {
        Expr::IntLit(v) => Some((*v, *v)),
        Expr::DecimalLit { mantissa, .. } => Some((*mantissa, *mantissa)),
        Expr::DurationLit { millis, .. } => Some((*millis, *millis)),
        Expr::Var(name) => ranges
            .get(name)
            .filter(|r| r.min <= r.max)
            .map(|r| (r.min, r.max)),
        Expr::FieldAccess { target, field } => {
            if let Expr::Var(base) = target.as_ref() {
                let qualified = format!("{base}.{field}");
                if let Some(r) = ranges.get(&qualified).filter(|r| r.min <= r.max) {
                    return Some((r.min, r.max));
                }
            }
            ranges
                .get(field)
                .filter(|r| r.min <= r.max)
                .map(|r| (r.min, r.max))
        }
        Expr::UnaryNeg(inner) => {
            let (lo, hi) = eval_ir_expr_interval(inner, ranges)?;
            Some((hi.checked_neg()?, lo.checked_neg()?))
        }
        Expr::BinOp { op, lhs, rhs } => {
            let (l_lo, l_hi) = eval_ir_expr_interval(lhs, ranges)?;
            let (r_lo, r_hi) = eval_ir_expr_interval(rhs, ranges)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => {
                    Some((l_lo.checked_add(r_lo)?, l_hi.checked_add(r_hi)?))
                }
                BinOp::Sub | BinOp::CheckedSub => {
                    Some((l_lo.checked_sub(r_hi)?, l_hi.checked_sub(r_lo)?))
                }
                BinOp::Mul | BinOp::CheckedMul => {
                    let p1 = l_lo.checked_mul(r_lo)?;
                    let p2 = l_lo.checked_mul(r_hi)?;
                    let p3 = l_hi.checked_mul(r_lo)?;
                    let p4 = l_hi.checked_mul(r_hi)?;
                    Some((p1.min(p2).min(p3).min(p4), p1.max(p2).max(p3).max(p4)))
                }
                _ => None,
            }
        }
        _ => None,
    }
}
