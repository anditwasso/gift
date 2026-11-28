//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::diagnostic_catalog_ssot::{
    ERR_E_MUT_EXTERNAL_PARAM_FORBIDDEN,
    ERR_E_SCOPE_FIELD_SHADOW,
    ERR_E_SYN_NO_AT_ATTR,
    ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED,
    ERR_E_TYP_AMBIGUOUS_DOT_VARIANT,
    ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
    ERR_E_TYP_ZONE_A_FLOAT,
};
const ERR_E_TYP_NO_FLOAT: &str = "E-TYP-NO-FLOAT";

use std::collections::{BTreeMap, BTreeSet};

use crate::zone_c_ffi_gate::ExecutionZone;
use crate::{Block, Expr, Program, Stmt};

use super::collector::FindingCollector;
use super::masking::{find_ident_occurrences, is_ident_continue, is_ident_start};
use super::safety_passes::infer_execution_zone;

// ============================================================================
// Pass 1: Syntax & Zero-`@`
// ============================================================================

pub(super) fn scan_zero_at_attributes(masked: &str, collector: &mut FindingCollector) {
    for (line_idx, line_text) in masked.lines().enumerate() {
        for (col_idx, ch) in line_text.chars().enumerate() {
            if ch == '@' {
                collector.push(
                    ERR_E_SYN_NO_AT_ATTR,
                    line_idx + 1,
                    col_idx + 1,
                    "`@` attribute syntax is forbidden in Gift v1.0",
                );
            }
        }
    }
}

// ============================================================================
// Pass 2 Supplement: Forbidden Floating-Point Types
// ============================================================================

pub(super) fn scan_forbidden_float_types(
    src: &str,
    masked: &str,
    collector: &mut FindingCollector,
) {
    let zone = infer_execution_zone(src);
    for float_ty in ["f32", "f64"] {
        for (line, col) in find_ident_occurrences(masked, float_ty) {
            collector.push(
                ERR_E_TYP_NO_FLOAT,
                line,
                col,
                format!("floating-point type `{float_ty}` is forbidden in Gift v1.0"),
            );
            if zone == ExecutionZone::ZoneACoreM0 {
                collector.push(
                    ERR_E_TYP_ZONE_A_FLOAT,
                    line,
                    col,
                    format!(
                        "raw IEEE-754 float `{float_ty}` is forbidden in Zone A; use exact `Decimal` or `std.float.TotalF64` in Zone C"
                    ),
                );
            }
        }
    }

    if zone == ExecutionZone::ZoneACoreM0 {
        for (line_idx, line_text) in masked.lines().enumerate() {
            let chars: Vec<char> = line_text.chars().collect();
            let len = chars.len();
            let mut i = 0usize;
            while i < len {
                if chars[i].is_ascii_digit() {
                    let prev_is_ident_or_dot =
                        i > 0 && (is_ident_continue(chars[i - 1]) || chars[i - 1] == '.');
                    let start = i;
                    while i < len && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                    if !prev_is_ident_or_dot
                        && i + 1 < len
                        && chars[i] == '.'
                        && chars[i + 1].is_ascii_digit()
                    {
                        i += 1;
                        while i < len && chars[i].is_ascii_digit() {
                            i += 1;
                        }
                        let has_decimal_or_ident_suffix =
                            i < len && (chars[i] == 'd' || is_ident_continue(chars[i]));
                        let followed_by_dot = i < len && chars[i] == '.';
                        if !has_decimal_or_ident_suffix && !followed_by_dot {
                            let raw: String = chars[start..i].iter().collect();
                            collector.push(
                                ERR_E_TYP_ZONE_A_FLOAT,
                                line_idx + 1,
                                start + 1,
                                format!(
                                    "raw IEEE-754 float literal `{raw}` is forbidden in Zone A; use fixed-scale decimal `{raw}d`"
                                ),
                            );
                        }
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
}

enum SurfaceTokKind {
    Ident(String),
    Arrow,
    Punct(char),
}

struct SurfaceTok {
    kind: SurfaceTokKind,
    line: usize,
    col: usize,
}

fn tokenize_surface_for_boundaries(masked: &str) -> Vec<SurfaceTok> {
    let mut toks = Vec::new();
    for (line_idx, line_text) in masked.lines().enumerate() {
        let line = line_idx + 1;
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            let ch = chars[i];
            if ch.is_ascii_whitespace() {
                i += 1;
            } else if is_ident_start(ch) {
                let start = i;
                while i < len && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect();
                toks.push(SurfaceTok {
                    kind: SurfaceTokKind::Ident(ident),
                    line,
                    col: start + 1,
                });
            } else if ch == '-' && i + 1 < len && chars[i + 1] == '>' {
                toks.push(SurfaceTok {
                    kind: SurfaceTokKind::Arrow,
                    line,
                    col: i + 1,
                });
                i += 2;
            } else {
                toks.push(SurfaceTok {
                    kind: SurfaceTokKind::Punct(ch),
                    line,
                    col: i + 1,
                });
                i += 1;
            }
        }
    }
    toks
}

/// FE-04: Enforce explicit parameter types and return types on `port` members
/// and non-private boundary `fn`/`decide` declarations.
pub(super) fn scan_boundary_signature_required(masked: &str, collector: &mut FindingCollector) {
    let toks = tokenize_surface_for_boundaries(masked);
    let len = toks.len();
    let mut brace_depth = 0usize;
    let mut pending_boundary_block = false;
    let mut boundary_block_depths: Vec<usize> = Vec::new();

    for idx in 0..len {
        match &toks[idx].kind {
            SurfaceTokKind::Punct('{') => {
                brace_depth += 1;
                if pending_boundary_block {
                    boundary_block_depths.push(brace_depth);
                    pending_boundary_block = false;
                }
            }
            SurfaceTokKind::Punct('}') => {
                if boundary_block_depths.last() == Some(&brace_depth) {
                    boundary_block_depths.pop();
                }
                brace_depth = brace_depth.saturating_sub(1);
            }
            SurfaceTokKind::Punct(';') => {
                pending_boundary_block = false;
            }
            SurfaceTokKind::Ident(kw) if kw == "entity" => {
                if brace_depth == 0 {
                    pending_boundary_block = true;
                }
            }
            SurfaceTokKind::Ident(kw) if matches!(kw.as_str(), "fn" | "port" | "decide") => {
                let in_boundary_block = !boundary_block_depths.is_empty();
                let at_top_level = brace_depth == 0;
                let prev_is_export = idx > 0
                    && matches!(
                        &toks[idx - 1].kind,
                        SurfaceTokKind::Ident(prev) if prev == "pub" || prev == "export"
                    );
                if !(at_top_level || in_boundary_block || prev_is_export) {
                    continue;
                }

                let Some(SurfaceTokKind::Ident(decl_name)) = toks.get(idx + 1).map(|t| &t.kind)
                else {
                    continue;
                };

                let mut cursor = idx + 2;
                // Skip optional generic parameter list `<T, U>`
                if matches!(
                    toks.get(cursor).map(|t| &t.kind),
                    Some(SurfaceTokKind::Punct('<'))
                ) {
                    let mut angle_depth = 0usize;
                    while cursor < len {
                        match toks[cursor].kind {
                            SurfaceTokKind::Punct('<') => angle_depth += 1,
                            SurfaceTokKind::Punct('>') => {
                                angle_depth = angle_depth.saturating_sub(1);
                                if angle_depth == 0 {
                                    cursor += 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        cursor += 1;
                    }
                }

                // `port Name { ... }` is a port block header, not a function signature.
                if kw == "port"
                    && matches!(
                        toks.get(cursor).map(|t| &t.kind),
                        Some(SurfaceTokKind::Punct('{'))
                    )
                {
                    pending_boundary_block = true;
                    continue;
                }

                if !matches!(
                    toks.get(cursor).map(|t| &t.kind),
                    Some(SurfaceTokKind::Punct('('))
                ) {
                    continue;
                }

                // Private top-level helpers starting with `_` are internal.
                if kw != "port"
                    && !in_boundary_block
                    && !prev_is_export
                    && decl_name.starts_with('_')
                {
                    continue;
                }

                let param_start = cursor + 1;
                let mut paren_depth = 1usize;
                let mut angle_depth = 0usize;
                let mut scan = param_start;
                let mut param_slices: Vec<(usize, usize)> = Vec::new();
                let mut seg_start = param_start;

                while scan < len && paren_depth > 0 {
                    match toks[scan].kind {
                        SurfaceTokKind::Punct('(') => paren_depth += 1,
                        SurfaceTokKind::Punct(')') => {
                            paren_depth -= 1;
                            if paren_depth == 0 {
                                param_slices.push((seg_start, scan));
                                break;
                            }
                        }
                        SurfaceTokKind::Punct('<') if paren_depth == 1 => angle_depth += 1,
                        SurfaceTokKind::Punct('>') if paren_depth == 1 => {
                            angle_depth = angle_depth.saturating_sub(1);
                        }
                        SurfaceTokKind::Punct(',') if paren_depth == 1 && angle_depth == 0 => {
                            param_slices.push((seg_start, scan));
                            seg_start = scan + 1;
                        }
                        _ => {}
                    }
                    scan += 1;
                }

                if paren_depth != 0 {
                    continue;
                }

                for (p_start, p_end) in param_slices {
                    if p_start >= p_end {
                        continue;
                    }
                    if p_end - p_start == 1
                        && matches!(&toks[p_start].kind, SurfaceTokKind::Ident(s) if s == "self")
                    {
                        continue;
                    }
                    let colon_pos = (p_start..p_end)
                        .find(|&k| matches!(toks[k].kind, SurfaceTokKind::Punct(':')));
                    let has_explicit_type = matches!(colon_pos, Some(c) if c + 1 < p_end);
                    if !has_explicit_type {
                        let param_label = match &toks[p_start].kind {
                            SurfaceTokKind::Ident(s) => s.as_str(),
                            _ => "_",
                        };
                        collector.push(
                            ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED,
                            toks[idx].line,
                            toks[idx].col,
                            format!(
                                "boundary declaration `{decl_name}` parameter `{param_label}` requires an explicit type annotation (FE-04)"
                            ),
                        );
                    }
                }

                let after_rparen = scan + 1;
                let has_explicit_return = matches!(
                    toks.get(after_rparen).map(|t| &t.kind),
                    Some(SurfaceTokKind::Arrow)
                ) && matches!(
                    toks.get(after_rparen + 1).map(|t| &t.kind),
                    Some(SurfaceTokKind::Ident(_))
                );
                if !has_explicit_return {
                    collector.push(
                        ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED,
                        toks[idx].line,
                        toks[idx].col,
                        format!(
                            "boundary declaration `{decl_name}` requires an explicit return type signature `-> Type` (FE-04)"
                        ),
                    );
                }
            }
            _ => {}
        }
    }
}

/// SPEC-M3 / SH-1: Reject mutating external function parameters while allowing
/// local `var` slots inside pure functions.
pub(super) fn check_external_param_mutation(prog: &Program, collector: &mut FindingCollector) {
    for func in &prog.functions {
        let param_names: BTreeSet<&str> = func.params.iter().map(|p| p.name.as_str()).collect();
        if param_names.is_empty() {
            continue;
        }
        let shadowed_locals: BTreeSet<String> = BTreeSet::new();
        check_block_external_param_mutation(
            &func.body,
            &func.name,
            &param_names,
            &shadowed_locals,
            collector,
        );
    }
}

fn check_block_external_param_mutation(
    block: &Block,
    fn_name: &str,
    param_names: &BTreeSet<&str>,
    shadowed_locals: &BTreeSet<String>,
    collector: &mut FindingCollector,
) {
    let mut local_scope = shadowed_locals.clone();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                check_expr_external_param_mutation(
                    value,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                local_scope.insert(name.clone());
            }
            Stmt::Assign { name, value, span } => {
                check_expr_external_param_mutation(
                    value,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                if param_names.contains(name.as_str()) && !local_scope.contains(name) {
                    collector.push(
                        ERR_E_MUT_EXTERNAL_PARAM_FORBIDDEN,
                        span.line.max(1),
                        span.col.max(1),
                        format!(
                            "mutating external parameter `{name}` in `{fn_name}` is forbidden; use a local `var` slot or return a new value"
                        ),
                    );
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                check_expr_external_param_mutation(
                    start,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                check_expr_external_param_mutation(
                    end,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                let mut loop_scope = local_scope.clone();
                loop_scope.insert(var.clone());
                check_block_external_param_mutation(
                    body,
                    fn_name,
                    param_names,
                    &loop_scope,
                    collector,
                );
            }
            Stmt::Return { value, .. } => {
                check_expr_external_param_mutation(
                    value,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
            }
            Stmt::Expr { expr, .. } => {
                check_expr_external_param_mutation(
                    expr,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
            }
        }
    }
    if let Some(ref tail) = block.tail {
        check_expr_external_param_mutation(tail, fn_name, param_names, &local_scope, collector);
    }
}

fn check_expr_external_param_mutation(
    expr: &Expr,
    fn_name: &str,
    param_names: &BTreeSet<&str>,
    shadowed_locals: &BTreeSet<String>,
    collector: &mut FindingCollector,
) {
    match expr {
        Expr::Block(block) => {
            check_block_external_param_mutation(
                block,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            check_expr_external_param_mutation(
                inner,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            check_expr_external_param_mutation(
                lhs,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
            check_expr_external_param_mutation(
                rhs,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            check_expr_external_param_mutation(
                cond,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
            check_expr_external_param_mutation(
                then_expr,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
            check_expr_external_param_mutation(
                else_expr,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                check_expr_external_param_mutation(
                    arg,
                    fn_name,
                    param_names,
                    shadowed_locals,
                    collector,
                );
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                check_expr_external_param_mutation(
                    val,
                    fn_name,
                    param_names,
                    shadowed_locals,
                    collector,
                );
            }
        }
        Expr::FieldAccess { target, .. } => {
            check_expr_external_param_mutation(
                target,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
        }
        Expr::Match { scrutinee, arms } => {
            check_expr_external_param_mutation(
                scrutinee,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
            for arm in arms {
                check_expr_external_param_mutation(
                    &arm.body,
                    fn_name,
                    param_names,
                    shadowed_locals,
                    collector,
                );
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

/// FE-03: Reject transition parameters or local bindings inside a `design`
/// entity that shadow any of the owning entity's state fields.
pub(super) fn check_entity_field_shadowing(prog: &Program, collector: &mut FindingCollector) {
    for design in &prog.designs {
        let state_names: BTreeSet<&str> = design.states.iter().map(|s| s.name.as_str()).collect();
        if state_names.is_empty() {
            continue;
        }
        for tr in &design.transitions {
            if state_names.contains(tr.param_name.as_str()) {
                collector.push(
                    ERR_E_SCOPE_FIELD_SHADOW,
                    tr.span.line.max(1),
                    tr.span.col.max(1),
                    format!(
                        "transition `{}` parameter `{}` shadows state field `{}` of `{}` (FE-03)",
                        tr.cmd_name, tr.param_name, tr.param_name, design.name
                    ),
                );
            }
            if let Some(ref guard) = tr.guard {
                check_expr_field_shadow(guard, &design.name, &state_names, collector);
            }
            for (_, rhs) in &tr.updates {
                check_expr_field_shadow(rhs, &design.name, &state_names, collector);
            }
        }
    }
}

fn check_block_field_shadow(
    block: &Block,
    design_name: &str,
    state_names: &BTreeSet<&str>,
    collector: &mut FindingCollector,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, value, span, ..
            }
            | Stmt::Var {
                name, value, span, ..
            } => {
                if state_names.contains(name.as_str()) {
                    collector.push(
                        ERR_E_SCOPE_FIELD_SHADOW,
                        span.line.max(1),
                        span.col.max(1),
                        format!(
                            "local binding `{name}` shadows state field `{name}` of `{design_name}` (FE-03)"
                        ),
                    );
                }
                check_expr_field_shadow(value, design_name, state_names, collector);
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                check_expr_field_shadow(value, design_name, state_names, collector);
            }
            Stmt::Expr { expr, .. } => {
                check_expr_field_shadow(expr, design_name, state_names, collector);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => {
                if state_names.contains(var.as_str()) {
                    collector.push(
                        ERR_E_SCOPE_FIELD_SHADOW,
                        span.line.max(1),
                        span.col.max(1),
                        format!(
                            "loop binding `{var}` shadows state field `{var}` of `{design_name}` (FE-03)"
                        ),
                    );
                }
                check_expr_field_shadow(start, design_name, state_names, collector);
                check_expr_field_shadow(end, design_name, state_names, collector);
                check_block_field_shadow(body, design_name, state_names, collector);
            }
        }
    }
    if let Some(ref tail) = block.tail {
        check_expr_field_shadow(tail, design_name, state_names, collector);
    }
}

fn check_expr_field_shadow(
    expr: &Expr,
    design_name: &str,
    state_names: &BTreeSet<&str>,
    collector: &mut FindingCollector,
) {
    match expr {
        Expr::Block(block) => check_block_field_shadow(block, design_name, state_names, collector),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            check_expr_field_shadow(inner, design_name, state_names, collector);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            check_expr_field_shadow(lhs, design_name, state_names, collector);
            check_expr_field_shadow(rhs, design_name, state_names, collector);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            check_expr_field_shadow(cond, design_name, state_names, collector);
            check_expr_field_shadow(then_expr, design_name, state_names, collector);
            check_expr_field_shadow(else_expr, design_name, state_names, collector);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                check_expr_field_shadow(arg, design_name, state_names, collector);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                check_expr_field_shadow(val, design_name, state_names, collector);
            }
        }
        Expr::FieldAccess { target, .. } => {
            check_expr_field_shadow(target, design_name, state_names, collector);
        }
        Expr::Match { scrutinee, arms } => {
            check_expr_field_shadow(scrutinee, design_name, state_names, collector);
            for arm in arms {
                check_expr_field_shadow(&arm.body, design_name, state_names, collector);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

pub(super) fn scan_runtime_type_inspect(masked: &str, collector: &mut FindingCollector) {
    for op in ["typeof", "instanceof"] {
        for (line, col) in find_ident_occurrences(masked, op) {
            collector.push(
                ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
                line,
                col,
                format!("runtime type inspection `{op}` is forbidden in Gift v1.0"),
            );
        }
    }
}

pub(super) fn scan_ambiguous_dot_variants(
    masked: &str,
    prog: &Program,
    collector: &mut FindingCollector,
) {
    let mut variant_owners: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for en in &prog.enums {
        for v in &en.variants {
            variant_owners
                .entry(v.as_str())
                .or_default()
                .push(en.name.as_str());
        }
    }
    let ambiguous: BTreeMap<&str, Vec<&str>> = variant_owners
        .into_iter()
        .filter(|(_, owners)| owners.len() > 1)
        .collect();
    if ambiguous.is_empty() {
        return;
    }

    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            if chars[i] == '.' && i + 1 < len && is_ident_start(chars[i + 1]) {
                let prev_non_ws = (0..i)
                    .rev()
                    .find(|&idx| !chars[idx].is_ascii_whitespace())
                    .map(|idx| chars[idx]);
                let is_shorthand = !matches!(
                    prev_non_ws,
                    Some(c) if is_ident_continue(c) || matches!(c, ')' | ']' | '}')
                );
                let ident_start = i + 1;
                let mut j = ident_start;
                while j < len && is_ident_continue(chars[j]) {
                    j += 1;
                }
                if is_shorthand {
                    let ident: String = chars[ident_start..j].iter().collect();
                    if let Some(owners) = ambiguous.get(ident.as_str()) {
                        collector.push(
                            ERR_E_TYP_AMBIGUOUS_DOT_VARIANT,
                            line_idx + 1,
                            i + 1,
                            format!(
                                "shorthand variant `.{ident}` is ambiguous across enums: {}",
                                owners.join(", ")
                            ),
                        );
                    }
                }
                i = j;
            } else {
                i += 1;
            }
        }
    }
}

pub(super) fn run_final_paradigm_bridge(
    file: &str,
    prog: &Program,
    collector: &mut FindingCollector,
) {
    for diag in crate::unified_paradigm_checker::check_hir_with_final_paradigm(file, prog) {
        let code = diag.code.full_code();
        collector.push(
            &code,
            (diag.span.line as usize).max(1),
            (diag.span.col as usize).max(1),
            diag.message,
        );
    }
}
