//! @spec(SPEC-M2)
//! Symbol & reference extraction helpers for Stage 1 -> 2 lowering.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::cross_module_linker::{ExportedSymbol, SymbolKind, Visibility};
use crate::unified_lexer::{Token as UnifiedToken, TokenKind as UnifiedTokenKind};
use crate::{
    Block, DesignDecl, EnumDecl, Expr, FnDecl, Keyword, Program, RecordDecl, Span, Stmt, TokenKind,
    Type, lex,
};

use super::{ResolvedUnit, SourceFile};

// ============================================================================
// Pure-Intent Inferred Type & Zone C `port` Contract Helpers
// ============================================================================

/// Canonical Stage 1 placeholder for omitted/inferred internal parameter, return,
/// and record field types (Pure-Intent `lex-min(V1=0, J2)`).
pub(super) const INFERRED_TYPE_PLACEHOLDER: &str = "_";

/// Canonical FE-04 diagnostic code for missing or inferred types on Zone C `port` boundaries.
pub(super) const ERR_PORT_BOUNDARY_SIGNATURE_REQUIRED: &str = "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED";

/// Structured violation emitted when a Zone C `port` boundary omits an explicit
/// contract type or uses an inferred placeholder (`"_"` / `Inferred`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PortContractViolation {
    pub port_name: String,
    pub member_name: Option<String>,
    pub subject: String,
    pub line: usize,
    pub col: usize,
    pub detail: String,
}

/// Returns `true` if a raw type identifier denotes an omitted/inferred type
/// (`""`, `"_"`, or `"Inferred"`).
pub(super) fn is_inferred_type_name(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty() || trimmed == INFERRED_TYPE_PLACEHOLDER || trimmed == "Inferred"
}

/// Returns `true` if a `Type` is or contains any omitted/inferred type placeholder
/// (`"_"` or `Inferred`), including inside generic type arguments.
pub(super) fn contains_inferred_type(ty: &Type) -> bool {
    match ty {
        Type::Int | Type::Bool => false,
        Type::Named(name) => is_inferred_type_name(name),
        Type::Generic { name, args } => {
            is_inferred_type_name(name) || args.iter().any(contains_inferred_type)
        }
        Type::Fn { params, ret } => {
            params.iter().any(contains_inferred_type) || contains_inferred_type(ret)
        }
    }
}

fn normalize_inferred_type_in_place(ty: &mut Type) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            if is_inferred_type_name(name) {
                *name = INFERRED_TYPE_PLACEHOLDER.to_string();
            }
        }
        Type::Generic { name, args } => {
            if is_inferred_type_name(name) {
                *name = INFERRED_TYPE_PLACEHOLDER.to_string();
            }
            for arg in args {
                normalize_inferred_type_in_place(arg);
            }
        }
        Type::Fn { params, ret } => {
            for param in params {
                normalize_inferred_type_in_place(param);
            }
            normalize_inferred_type_in_place(ret);
        }
    }
}

/// Normalizes omitted/inferred parameter, return, and field types (`"_"`, `"Inferred"`, `""`)
/// on internal `fn` and `type` declarations to canonical `Type::Named("_")`, while leaving
/// `program.effects` (`port` Zone C boundaries) untouched for strict boundary validation.
pub(super) fn normalize_internal_inferred_types(program: &mut Program) {
    for rec in &mut program.records {
        for field in &mut rec.fields {
            normalize_inferred_type_in_place(&mut field.ty);
        }
    }
    for func in &mut program.functions {
        for param in &mut func.params {
            normalize_inferred_type_in_place(&mut param.ty);
        }
        normalize_inferred_type_in_place(&mut func.ret_ty);
    }
}

/// Formats a `Type` for Stage 1 symbol-table signatures, normalizing any omitted/inferred
/// placeholder (`"_"` or `Inferred`) to canonical `"_"`.
pub(super) fn format_type_for_signature(ty: &Type) -> String {
    match ty {
        Type::Int => "Int".to_string(),
        Type::Bool => "Bool".to_string(),
        Type::Named(name) => {
            if is_inferred_type_name(name) {
                INFERRED_TYPE_PLACEHOLDER.to_string()
            } else {
                name.clone()
            }
        }
        Type::Generic { name, args } => {
            let base = if is_inferred_type_name(name) {
                INFERRED_TYPE_PLACEHOLDER
            } else {
                name.as_str()
            };
            let inner: Vec<String> = args.iter().map(format_type_for_signature).collect();
            format!("{base}<{}>", inner.join(", "))
        }
        Type::Fn { params, ret } => {
            let rendered: Vec<String> = params.iter().map(format_type_for_signature).collect();
            format!(
                "fn({}) -> {}",
                rendered.join(", "),
                format_type_for_signature(ret)
            )
        }
    }
}

fn find_matching_unified_delim(
    tokens: &[UnifiedToken],
    open_idx: usize,
    open_kind: UnifiedTokenKind,
    close_kind: UnifiedTokenKind,
) -> Option<usize> {
    let mut depth: usize = 0;
    let mut idx = open_idx;
    while let Some(tok) = tokens.get(idx) {
        if tok.kind == open_kind {
            depth = depth.saturating_add(1);
        } else if tok.kind == close_kind {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(idx);
            }
        } else if tok.kind == UnifiedTokenKind::Eof {
            break;
        }
        idx += 1;
    }
    None
}

fn token_slice_contains_inferred(tokens: &[UnifiedToken], start: usize, end: usize) -> bool {
    for idx in start..end {
        let Some(tok) = tokens.get(idx) else {
            break;
        };
        if tok.kind == UnifiedTokenKind::Underscore
            || (tok.kind == UnifiedTokenKind::Ident && is_inferred_type_name(&tok.lexeme))
        {
            return true;
        }
    }
    false
}

fn format_port_target(port_name: &str, member_name: Option<&str>) -> String {
    match member_name {
        Some(member) => format!("port `{port_name}::{member}`"),
        None => format!("port `{port_name}`"),
    }
}

fn validate_port_param_slice(
    tokens: &[UnifiedToken],
    start: usize,
    end: usize,
    port_name: &str,
    member_name: Option<&str>,
    violations: &mut Vec<PortContractViolation>,
) {
    let mut seg_start = start;
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut segments: Vec<(usize, usize)> = Vec::new();

    for idx in start..end {
        let Some(tok) = tokens.get(idx) else {
            break;
        };
        match tok.kind {
            UnifiedTokenKind::LParen => paren_depth = paren_depth.saturating_add(1),
            UnifiedTokenKind::RParen => paren_depth = paren_depth.saturating_sub(1),
            UnifiedTokenKind::LBracket => bracket_depth = bracket_depth.saturating_add(1),
            UnifiedTokenKind::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
            UnifiedTokenKind::LBrace => brace_depth = brace_depth.saturating_add(1),
            UnifiedTokenKind::RBrace => brace_depth = brace_depth.saturating_sub(1),
            UnifiedTokenKind::Lt => angle_depth = angle_depth.saturating_add(1),
            UnifiedTokenKind::Gt => angle_depth = angle_depth.saturating_sub(1),
            UnifiedTokenKind::Comma
                if paren_depth == 0
                    && bracket_depth == 0
                    && brace_depth == 0
                    && angle_depth == 0 =>
            {
                segments.push((seg_start, idx));
                seg_start = idx + 1;
            }
            _ => {}
        }
    }
    if seg_start < end {
        segments.push((seg_start, end));
    }

    let target_label = format_port_target(port_name, member_name);
    for (p_start, p_end) in segments {
        if p_start >= p_end {
            continue;
        }
        let Some(first) = tokens.get(p_start) else {
            continue;
        };
        if p_end.saturating_sub(p_start) == 1
            && first.kind == UnifiedTokenKind::Ident
            && first.lexeme == "self"
        {
            continue;
        }

        let param_name = first.lexeme.as_str();
        let line = (first.span.line as usize).max(1);
        let col = (first.span.col as usize).max(1);

        let mut colon_idx: Option<usize> = None;
        let mut eq_idx: Option<usize> = None;
        let mut p_d: usize = 0;
        let mut b_d: usize = 0;
        let mut br_d: usize = 0;
        let mut a_d: usize = 0;
        for idx in p_start..p_end {
            let Some(tok) = tokens.get(idx) else {
                break;
            };
            match tok.kind {
                UnifiedTokenKind::LParen => p_d = p_d.saturating_add(1),
                UnifiedTokenKind::RParen => p_d = p_d.saturating_sub(1),
                UnifiedTokenKind::LBracket => b_d = b_d.saturating_add(1),
                UnifiedTokenKind::RBracket => b_d = b_d.saturating_sub(1),
                UnifiedTokenKind::LBrace => br_d = br_d.saturating_add(1),
                UnifiedTokenKind::RBrace => br_d = br_d.saturating_sub(1),
                UnifiedTokenKind::Lt => a_d = a_d.saturating_add(1),
                UnifiedTokenKind::Gt => a_d = a_d.saturating_sub(1),
                UnifiedTokenKind::Colon
                    if p_d == 0 && b_d == 0 && br_d == 0 && a_d == 0 && colon_idx.is_none() =>
                {
                    colon_idx = Some(idx);
                }
                UnifiedTokenKind::Eq
                    if p_d == 0 && b_d == 0 && br_d == 0 && a_d == 0 && eq_idx.is_none() =>
                {
                    eq_idx = Some(idx);
                }
                _ => {}
            }
        }

        let explicit_ty_bounds = match (colon_idx, eq_idx) {
            (Some(c), Some(eq)) if c < eq => Some((c + 1, eq)),
            (Some(c), None) => Some((c + 1, p_end)),
            _ => None,
        };

        match explicit_ty_bounds {
            None => {
                violations.push(PortContractViolation {
                    port_name: port_name.to_string(),
                    member_name: member_name.map(str::to_string),
                    subject: format!("param:{param_name}"),
                    line,
                    col,
                    detail: format!(
                        "Zone C {target_label} parameter `{param_name}` requires an explicit contract type annotation (FE-04)"
                    ),
                });
            }
            Some((ty_start, ty_end))
                if ty_start >= ty_end
                    || token_slice_contains_inferred(tokens, ty_start, ty_end) =>
            {
                violations.push(PortContractViolation {
                    port_name: port_name.to_string(),
                    member_name: member_name.map(str::to_string),
                    subject: format!("param:{param_name}"),
                    line,
                    col,
                    detail: format!(
                        "Zone C {target_label} parameter `{param_name}` cannot use omitted/inferred type `_` or `Inferred` (FE-04)"
                    ),
                });
            }
            Some(_) => {}
        }
    }
}

fn validate_port_return_after(
    tokens: &[UnifiedToken],
    after_rparen: usize,
    limit: usize,
    port_name: &str,
    member_name: Option<&str>,
    anchor_line: usize,
    anchor_col: usize,
    violations: &mut Vec<PortContractViolation>,
) {
    let target_label = format_port_target(port_name, member_name);
    let Some(arrow_tok) = tokens.get(after_rparen) else {
        violations.push(PortContractViolation {
            port_name: port_name.to_string(),
            member_name: member_name.map(str::to_string),
            subject: "return".to_string(),
            line: anchor_line,
            col: anchor_col,
            detail: format!(
                "Zone C {target_label} requires an explicit return contract `-> Type` (FE-04)"
            ),
        });
        return;
    };
    if after_rparen >= limit || arrow_tok.kind != UnifiedTokenKind::Arrow {
        violations.push(PortContractViolation {
            port_name: port_name.to_string(),
            member_name: member_name.map(str::to_string),
            subject: "return".to_string(),
            line: anchor_line,
            col: anchor_col,
            detail: format!(
                "Zone C {target_label} requires an explicit return contract `-> Type` (FE-04)"
            ),
        });
        return;
    }

    let arrow_line = arrow_tok.span.line;
    let ty_start = after_rparen + 1;
    let mut ty_end = ty_start;
    let mut p_d: usize = 0;
    let mut b_d: usize = 0;
    let mut a_d: usize = 0;
    while ty_end < limit {
        let Some(tok) = tokens.get(ty_end) else {
            break;
        };
        if p_d == 0 && b_d == 0 && a_d == 0 {
            let is_boundary_stop = matches!(
                tok.kind,
                UnifiedTokenKind::LBrace
                    | UnifiedTokenKind::RBrace
                    | UnifiedTokenKind::Semicolon
                    | UnifiedTokenKind::Bang
                    | UnifiedTokenKind::KwFn
                    | UnifiedTokenKind::KwType
                    | UnifiedTokenKind::KwPort
                    | UnifiedTokenKind::KwUnit
                    | UnifiedTokenKind::KwDecide
                    | UnifiedTokenKind::KwAlways
                    | UnifiedTokenKind::KwKeep
                    | UnifiedTokenKind::KwNever
                    | UnifiedTokenKind::Eof
            ) || (tok.kind == UnifiedTokenKind::Ident
                && matches!(tok.lexeme.as_str(), "within" | "round" | "with"));
            if is_boundary_stop || (ty_end > ty_start && tok.span.line > arrow_line) {
                break;
            }
        }
        match tok.kind {
            UnifiedTokenKind::LParen => p_d = p_d.saturating_add(1),
            UnifiedTokenKind::RParen => p_d = p_d.saturating_sub(1),
            UnifiedTokenKind::LBracket => b_d = b_d.saturating_add(1),
            UnifiedTokenKind::RBracket => b_d = b_d.saturating_sub(1),
            UnifiedTokenKind::Lt => a_d = a_d.saturating_add(1),
            UnifiedTokenKind::Gt => a_d = a_d.saturating_sub(1),
            _ => {}
        }
        ty_end += 1;
    }

    if ty_end <= ty_start || token_slice_contains_inferred(tokens, ty_start, ty_end) {
        violations.push(PortContractViolation {
            port_name: port_name.to_string(),
            member_name: member_name.map(str::to_string),
            subject: "return".to_string(),
            line: (arrow_tok.span.line as usize).max(1),
            col: (arrow_tok.span.col as usize).max(1),
            detail: format!(
                "Zone C {target_label} return contract cannot be omitted or inferred (`_` / `Inferred`) (FE-04)"
            ),
        });
    }
}

/// Validates that every top-level Zone C `port` declaration in raw source retains
/// explicit, non-inferred parameter and return contract types (FE-04).
pub(super) fn collect_port_zone_c_source_violations(src: &str) -> Vec<PortContractViolation> {
    if !src.contains("port") {
        return Vec::new();
    }
    let lex_out = crate::unified_lexer::lex(src);
    let tokens = &lex_out.tokens;
    let mut violations = Vec::new();
    let mut brace_depth: usize = 0;
    let mut i: usize = 0;

    while let Some(tok) = tokens.get(i) {
        match tok.kind {
            UnifiedTokenKind::LBrace => {
                brace_depth = brace_depth.saturating_add(1);
                i += 1;
                continue;
            }
            UnifiedTokenKind::RBrace => {
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
                continue;
            }
            UnifiedTokenKind::KwPort if brace_depth == 0 => {
                let Some(name_tok) = tokens.get(i + 1) else {
                    i += 1;
                    continue;
                };
                if name_tok.kind != UnifiedTokenKind::Ident {
                    i += 1;
                    continue;
                }
                let port_name = name_tok.lexeme.as_str();
                let port_line = (name_tok.span.line as usize).max(1);
                let port_col = (name_tok.span.col as usize).max(1);

                match tokens.get(i + 2).map(|t| t.kind) {
                    Some(UnifiedTokenKind::LBrace) => {
                        if let Some(close_idx) = find_matching_unified_delim(
                            tokens,
                            i + 2,
                            UnifiedTokenKind::LBrace,
                            UnifiedTokenKind::RBrace,
                        ) {
                            let mut inner_depth: usize = 0;
                            let mut j = i + 3;
                            while j < close_idx {
                                let Some(inner_tok) = tokens.get(j) else {
                                    break;
                                };
                                match inner_tok.kind {
                                    UnifiedTokenKind::LBrace => {
                                        inner_depth = inner_depth.saturating_add(1);
                                        j += 1;
                                    }
                                    UnifiedTokenKind::RBrace => {
                                        inner_depth = inner_depth.saturating_sub(1);
                                        j += 1;
                                    }
                                    UnifiedTokenKind::KwFn if inner_depth == 0 => {
                                        if let Some(op_tok) = tokens.get(j + 1)
                                            && op_tok.kind == UnifiedTokenKind::Ident
                                            && tokens.get(j + 2).map(|t| t.kind)
                                                == Some(UnifiedTokenKind::LParen)
                                            && let Some(rp_idx) = find_matching_unified_delim(
                                                tokens,
                                                j + 2,
                                                UnifiedTokenKind::LParen,
                                                UnifiedTokenKind::RParen,
                                            )
                                            && rp_idx < close_idx
                                        {
                                            let op_name = op_tok.lexeme.as_str();
                                            validate_port_param_slice(
                                                tokens,
                                                j + 3,
                                                rp_idx,
                                                port_name,
                                                Some(op_name),
                                                &mut violations,
                                            );
                                            validate_port_return_after(
                                                tokens,
                                                rp_idx + 1,
                                                close_idx,
                                                port_name,
                                                Some(op_name),
                                                (op_tok.span.line as usize).max(1),
                                                (op_tok.span.col as usize).max(1),
                                                &mut violations,
                                            );
                                            j = rp_idx + 1;
                                        } else {
                                            j += 1;
                                        }
                                    }
                                    _ => {
                                        j += 1;
                                    }
                                }
                            }
                            i = close_idx + 1;
                            continue;
                        }
                    }
                    Some(UnifiedTokenKind::LParen) => {
                        if let Some(rp_idx) = find_matching_unified_delim(
                            tokens,
                            i + 2,
                            UnifiedTokenKind::LParen,
                            UnifiedTokenKind::RParen,
                        ) {
                            validate_port_param_slice(
                                tokens,
                                i + 3,
                                rp_idx,
                                port_name,
                                None,
                                &mut violations,
                            );
                            validate_port_return_after(
                                tokens,
                                rp_idx + 1,
                                tokens.len(),
                                port_name,
                                None,
                                port_line,
                                port_col,
                                &mut violations,
                            );
                            i = rp_idx + 1;
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        i += 1;
    }

    violations
}

/// Validates lowered `Program.effects` (where Zone C `port` contracts reside in HIR)
/// to ensure no parameter or return contract uses an inferred placeholder (`"_"` / `Inferred`).
pub(super) fn collect_program_port_contract_violations(
    program: &Program,
) -> Vec<PortContractViolation> {
    let mut violations = Vec::new();
    for eff in &program.effects {
        for op in &eff.ops {
            let member = if op.name == eff.name {
                None
            } else {
                Some(op.name.as_str())
            };
            let target_label = format_port_target(&eff.name, member);
            for param in &op.params {
                if contains_inferred_type(&param.ty) {
                    violations.push(PortContractViolation {
                        port_name: eff.name.clone(),
                        member_name: member.map(str::to_string),
                        subject: format!("param:{}", param.name),
                        line: param.span.line.max(1),
                        col: param.span.col.max(1),
                        detail: format!(
                            "Zone C {target_label} parameter `{}` cannot use omitted/inferred type `{}` (FE-04)",
                            param.name,
                            param.ty.to_gift_string()
                        ),
                    });
                }
            }
            if contains_inferred_type(&op.ret_ty) {
                violations.push(PortContractViolation {
                    port_name: eff.name.clone(),
                    member_name: member.map(str::to_string),
                    subject: "return".to_string(),
                    line: op.span.line.max(1),
                    col: op.span.col.max(1),
                    detail: format!(
                        "Zone C {target_label} return contract cannot use omitted/inferred type `{}` (FE-04)",
                        op.ret_ty.to_gift_string()
                    ),
                });
            }
        }
    }
    violations
}

// ============================================================================
// Symbol & Reference Extraction Helpers
// ============================================================================

pub(super) fn resolve_module_name(file: &SourceFile, program: &Program) -> String {
    if let Some(ref mod_decl) = program.module
        && !mod_decl.path.is_empty()
    {
        return mod_decl.path.join(".");
    }
    let filename = file
        .path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(file.path.as_str());
    let stem = filename.strip_suffix(".gift").unwrap_or(filename).trim();
    if stem.is_empty() {
        "main".to_string()
    } else {
        stem.to_string()
    }
}

pub(super) fn extract_package_name(module_name: &str) -> String {
    module_name
        .split('.')
        .next()
        .filter(|seg| !seg.is_empty())
        .unwrap_or("default")
        .to_string()
}

/// Records the starting byte offset of every token immediately preceded by `pub`.
pub(super) fn collect_pub_following_offsets(src: &str) -> BTreeSet<usize> {
    let mut offsets = BTreeSet::new();
    let Ok(tokens) = lex(src) else {
        return offsets;
    };
    let mut prev_was_pub = false;
    for tok in &tokens {
        if prev_was_pub {
            offsets.insert(tok.span.start);
        }
        prev_was_pub = matches!(tok.kind, TokenKind::Keyword(Keyword::Pub));
    }
    offsets
}

pub(super) fn extract_exported_symbols(
    module_name: &str,
    program: &Program,
    pub_offsets: &BTreeSet<usize>,
    strict_visibility_audit: bool,
) -> Vec<ExportedSymbol> {
    // Under strict visibility audit, every declaration without an explicit `pub`
    // modifier is `Visibility::Private`. In standard mode, if a module explicitly
    // annotates any declaration with `pub`, enforce strict `Pub` vs `Private`
    // visibility; otherwise export top-level declarations as `Pub` so simple
    // Gift v1.0 modules without explicit `pub` modifiers link cleanly.
    let uses_explicit_pub = strict_visibility_audit
        || program
            .functions
            .iter()
            .any(|f| pub_offsets.contains(&f.span.start))
        || program
            .records
            .iter()
            .any(|r| pub_offsets.contains(&r.span.start))
        || program
            .enums
            .iter()
            .any(|e| pub_offsets.contains(&e.span.start))
        || program
            .designs
            .iter()
            .any(|d| pub_offsets.contains(&d.span.start));

    let resolve_vis = |span: Span| -> Visibility {
        if !uses_explicit_pub || pub_offsets.contains(&span.start) {
            Visibility::Pub
        } else {
            Visibility::Private
        }
    };

    let mut symbols = Vec::new();

    for rec in &program.records {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: rec.name.clone(),
            kind: SymbolKind::Struct,
            visibility: resolve_vis(rec.span),
            signature: format_record_signature(rec),
        });
    }

    for en in &program.enums {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: en.name.clone(),
            kind: SymbolKind::Enum,
            visibility: resolve_vis(en.span),
            signature: format_enum_signature(en),
        });
    }

    for design in &program.designs {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: design.name.clone(),
            kind: SymbolKind::Design,
            visibility: resolve_vis(design.span),
            signature: format_design_signature(design),
        });
    }

    for func in &program.functions {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: func.name.clone(),
            kind: SymbolKind::Function,
            visibility: resolve_vis(func.span),
            signature: format_fn_signature(func),
        });
    }

    symbols
}

fn format_record_signature(rec: &RecordDecl) -> String {
    let fields: Vec<String> = rec
        .fields
        .iter()
        .map(|f| format!("{}: {}", f.name, format_type_for_signature(&f.ty)))
        .collect();
    format!("type {} = {{ {} }}", rec.name, fields.join(", "))
}

fn format_enum_signature(en: &EnumDecl) -> String {
    format!("type {} = {}", en.name, en.variants.join(" | "))
}

fn format_design_signature(design: &DesignDecl) -> String {
    format!("design {}", design.name)
}

fn format_fn_signature(func: &FnDecl) -> String {
    let params: Vec<String> = func
        .params
        .iter()
        .map(|p| format_type_for_signature(&p.ty))
        .collect();
    if func.effects.is_empty() {
        format!(
            "fn({}) -> {}",
            params.join(", "),
            format_type_for_signature(&func.ret_ty)
        )
    } else {
        let effs: Vec<&str> = func.effects.iter().map(String::as_str).collect();
        format!(
            "fn({}) -> {} with {}",
            params.join(", "),
            format_type_for_signature(&func.ret_ty),
            effs.join(" + ")
        )
    }
}

pub(super) fn extract_references(
    module_name: &str,
    program: &Program,
    known_modules: &BTreeMap<String, ResolvedUnit>,
    local_symbols: &[ExportedSymbol],
    imports: &[(String, String)],
) -> Vec<(String, String)> {
    let local_names: BTreeSet<&str> = local_symbols.iter().map(|s| s.name.as_str()).collect();
    let imported_names: BTreeSet<&str> = imports.iter().map(|(_, s)| s.as_str()).collect();
    let local_effects: BTreeSet<&str> = program.effects.iter().map(|e| e.name.as_str()).collect();

    let mut refs: BTreeSet<(String, String)> = BTreeSet::new();

    for func in &program.functions {
        collect_block_references(
            &func.body,
            module_name,
            known_modules,
            &local_names,
            &imported_names,
            &local_effects,
            &mut refs,
        );
    }

    for design in &program.designs {
        for transition in &design.transitions {
            if let Some(ref guard) = transition.guard {
                collect_expr_references(
                    guard,
                    module_name,
                    known_modules,
                    &local_names,
                    &imported_names,
                    &local_effects,
                    &mut refs,
                );
            }
            for (_, val_expr) in &transition.updates {
                collect_expr_references(
                    val_expr,
                    module_name,
                    known_modules,
                    &local_names,
                    &imported_names,
                    &local_effects,
                    &mut refs,
                );
            }
        }
    }

    refs.into_iter().collect()
}

fn collect_block_references(
    block: &Block,
    module_name: &str,
    known_modules: &BTreeMap<String, ResolvedUnit>,
    local_names: &BTreeSet<&str>,
    imported_names: &BTreeSet<&str>,
    local_effects: &BTreeSet<&str>,
    out: &mut BTreeSet<(String, String)>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                collect_expr_references(
                    value,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
            Stmt::For {
                start, end, body, ..
            } => {
                collect_expr_references(
                    start,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
                collect_expr_references(
                    end,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
                collect_block_references(
                    body,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
            Stmt::Expr { expr, .. } => {
                collect_expr_references(
                    expr,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
    }

    if let Some(ref tail) = block.tail {
        collect_expr_references(
            tail,
            module_name,
            known_modules,
            local_names,
            imported_names,
            local_effects,
            out,
        );
    }
}

fn collect_expr_references(
    expr: &Expr,
    module_name: &str,
    known_modules: &BTreeMap<String, ResolvedUnit>,
    local_names: &BTreeSet<&str>,
    imported_names: &BTreeSet<&str>,
    local_effects: &BTreeSet<&str>,
    out: &mut BTreeSet<(String, String)>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_) => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_expr_references(
                inner,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_references(
                lhs,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            collect_expr_references(
                rhs,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_references(
                cond,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            collect_expr_references(
                then_expr,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            collect_expr_references(
                else_expr,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::Call { name, args } => {
            if local_names.contains(name.as_str()) || imported_names.contains(name.as_str()) {
                out.insert((String::new(), name.clone()));
            }
            for arg in args {
                collect_expr_references(
                    arg,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            // Qualified module calls like `ledger.settled_credit(...)` parse as `Perform`.
            if !local_effects.contains(effect_name.as_str())
                && known_modules.contains_key(effect_name.as_str())
                && effect_name != module_name
            {
                out.insert((effect_name.clone(), op.clone()));
            }
            for arg in args {
                collect_expr_references(
                    arg,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::RecordLit { type_name, fields } => {
            if local_names.contains(type_name.as_str())
                || imported_names.contains(type_name.as_str())
            {
                out.insert((String::new(), type_name.clone()));
            }
            for (_, val) in fields {
                collect_expr_references(
                    val,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::FieldAccess { target, .. } => {
            collect_expr_references(
                target,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::EnumVariant { enum_name, .. } => {
            if local_names.contains(enum_name.as_str())
                || imported_names.contains(enum_name.as_str())
            {
                out.insert((String::new(), enum_name.clone()));
            }
        }
        Expr::Match { scrutinee, arms } => {
            collect_expr_references(
                scrutinee,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            for arm in arms {
                if local_names.contains(arm.enum_name.as_str())
                    || imported_names.contains(arm.enum_name.as_str())
                {
                    out.insert((String::new(), arm.enum_name.clone()));
                }
                collect_expr_references(
                    &arm.body,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::Block(block) => {
            collect_block_references(
                block,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
    }
}

pub(super) fn detect_empty_module_cycle(
    edges: &BTreeMap<String, BTreeSet<String>>,
) -> Option<Vec<String>> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        Visiting,
        Visited,
    }

    fn dfs(
        node: &str,
        edges: &BTreeMap<String, BTreeSet<String>>,
        state: &mut BTreeMap<String, State>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        state.insert(node.to_string(), State::Visiting);
        stack.push(node.to_string());

        if let Some(neighbors) = edges.get(node) {
            for next in neighbors {
                match state.get(next).copied() {
                    Some(State::Visiting) => {
                        if let Some(pos) = stack.iter().position(|item| item == next) {
                            let mut cycle = stack[pos..].to_vec();
                            cycle.push(next.clone());
                            return Some(cycle);
                        }
                    }
                    None => {
                        if let Some(cycle) = dfs(next, edges, state, stack) {
                            return Some(cycle);
                        }
                    }
                    Some(State::Visited) => {}
                }
            }
        }

        stack.pop();
        state.insert(node.to_string(), State::Visited);
        None
    }

    let mut state: BTreeMap<String, State> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    for start in edges.keys() {
        if !state.contains_key(start)
            && let Some(cycle) = dfs(start, edges, &mut state, &mut stack)
        {
            return Some(cycle);
        }
    }
    None
}
