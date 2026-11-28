//! @spec(SPEC-M2)
//! Stage 1 -> 2 Lowering Pipeline for `spine_stage1_cst_hir`.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::cross_module_linker::{ExportedSymbol, ModuleUnit, link_modules};
use crate::error_recovering_cst::parse_lossless_cst;
use crate::unified_lexer::{Token as UnifiedToken, TokenKind as UnifiedTokenKind};
use crate::{Program, Span, parse};

use super::diagnostics::{
    Stage1DiagKind, cst_error_to_diagnostic, fix_hint_for_kind, format_cycle_files,
    frontend_diag_to_spine, link_error_to_diagnostic, module_header_span,
};
use super::symbols::{
    ERR_PORT_BOUNDARY_SIGNATURE_REQUIRED, PortContractViolation, collect_port_zone_c_source_violations,
    collect_program_port_contract_violations, collect_pub_following_offsets,
    detect_empty_module_cycle, extract_exported_symbols, extract_package_name, extract_references,
    normalize_internal_inferred_types, resolve_module_name,
};
use super::{
    ResolvedUnit, ResolvedWorkspace, SourceFile, SpineDiagnostic, SymbolInspectionEntry,
};

// ============================================================================
// Stage 1 -> 2 Lowering Pipeline
// ============================================================================

/// Lowers raw multi-file `.gift` sources through deterministic pre-normalization,
/// lossless CST recovery, strict Pratt parsing, symbol extraction, and cross-module
/// topological linking into a [`ResolvedWorkspace`].
pub fn lower_sources_to_resolved(
    files: &[SourceFile],
) -> Result<ResolvedWorkspace, Vec<SpineDiagnostic>> {
    lower_sources_internal(files, false)
}

/// Lowers raw multi-file `.gift` sources while enforcing a strict default-private
/// visibility audit across every module in the workspace: any declaration not
/// explicitly marked `pub` is treated as `Visibility::Private` even in modules with
/// zero `pub` modifiers, emitting proof-level `E-PKG-PRIVATE-ACCESS` counterexamples
/// on any unauthorized cross-module import or reference.
pub fn lower_sources_with_visibility_audit(
    files: &[SourceFile],
) -> Result<ResolvedWorkspace, Vec<SpineDiagnostic>> {
    lower_sources_internal(files, true)
}

/// Returns a deterministic, module-grouped inspection snapshot of every resolved
/// symbol in the workspace, pairing each symbol with its defining source file,
/// visibility tier, kind, and canonical Gift signature.
pub fn inspect_workspace_symbol_table(
    ws: &ResolvedWorkspace,
) -> BTreeMap<String, Vec<SymbolInspectionEntry>> {
    let mut table: BTreeMap<String, Vec<SymbolInspectionEntry>> = BTreeMap::new();
    for ((module_name, _sym_name), sym) in &ws.linked.resolved_table {
        let file = ws
            .units
            .get(module_name)
            .map(|u| u.file.clone())
            .unwrap_or_else(|| "<workspace>".to_string());
        table
            .entry(module_name.clone())
            .or_default()
            .push(SymbolInspectionEntry {
                module: module_name.clone(),
                file,
                name: sym.name.clone(),
                kind: sym.kind,
                visibility: sym.visibility,
                signature: sym.signature.clone(),
            });
    }
    table
}

/// Lightweight built-in source pre-normalizer: strips a leading UTF-8 BOM and
/// normalizes CRLF/CR line endings to LF so byte offsets, line/column spans,
/// and syntax witness snippets are strictly deterministic across platforms.
pub(super) fn pre_normalize_source(raw: &str) -> String {
    let without_bom = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    if !without_bom.contains('\r') {
        return without_bom.to_string();
    }
    let mut out = String::with_capacity(without_bom.len());
    let mut chars = without_bom.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn find_matching_delim_idx(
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

fn collect_omitted_colon_insertions(
    tokens: &[UnifiedToken],
    start: usize,
    end: usize,
    skip_self: bool,
    inserts: &mut Vec<(usize, &'static str)>,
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

    for (s_start, s_end) in segments {
        if s_start >= s_end {
            continue;
        }
        let Some(first) = tokens.get(s_start) else {
            continue;
        };
        if first.kind != UnifiedTokenKind::Ident {
            continue;
        }
        if skip_self && first.lexeme == "self" {
            continue;
        }

        let mut has_colon = false;
        let mut p_d: usize = 0;
        let mut b_d: usize = 0;
        let mut br_d: usize = 0;
        let mut a_d: usize = 0;
        for idx in s_start..s_end {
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
                UnifiedTokenKind::Colon if p_d == 0 && b_d == 0 && br_d == 0 && a_d == 0 => {
                    has_colon = true;
                    break;
                }
                UnifiedTokenKind::Eq if p_d == 0 && b_d == 0 && br_d == 0 && a_d == 0 => {
                    break;
                }
                _ => {}
            }
        }

        if !has_colon {
            inserts.push((first.span.end as usize, ": _"));
        }
    }
}

/// Inserts canonical `": _"` and `" -> _"` placeholders on internal `fn` and `type`
/// declarations whose parameter, return, or record-field types were omitted, while
/// strictly skipping `port` and `effect` Zone C boundary declarations.
/// Preserves all comments, string literals, and line numbers.
fn normalize_omitted_internal_types(src: &str) -> String {
    let lex_out = crate::unified_lexer::lex(src);
    let tokens = &lex_out.tokens;
    let mut inserts: Vec<(usize, &'static str)> = Vec::new();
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
            // Never rewrite Zone C `port` boundary declarations.
            UnifiedTokenKind::KwPort if brace_depth == 0 => {
                if let Some(after_name) = tokens.get(i + 2) {
                    if after_name.kind == UnifiedTokenKind::LBrace
                        && let Some(close_idx) = find_matching_delim_idx(
                            tokens,
                            i + 2,
                            UnifiedTokenKind::LBrace,
                            UnifiedTokenKind::RBrace,
                        )
                    {
                        i = close_idx + 1;
                        continue;
                    }
                    if after_name.kind == UnifiedTokenKind::LParen
                        && let Some(close_idx) = find_matching_delim_idx(
                            tokens,
                            i + 2,
                            UnifiedTokenKind::LParen,
                            UnifiedTokenKind::RParen,
                        )
                    {
                        i = close_idx + 1;
                        continue;
                    }
                }
            }
            // Never rewrite `effect` boundary blocks.
            UnifiedTokenKind::Ident if brace_depth == 0 && tok.lexeme == "effect" => {
                if tokens.get(i + 2).map(|t| t.kind) == Some(UnifiedTokenKind::LBrace)
                    && let Some(close_idx) = find_matching_delim_idx(
                        tokens,
                        i + 2,
                        UnifiedTokenKind::LBrace,
                        UnifiedTokenKind::RBrace,
                    )
                {
                    i = close_idx + 1;
                    continue;
                }
            }
            UnifiedTokenKind::KwFn if brace_depth == 0 => {
                if tokens.get(i + 1).map(|t| t.kind) == Some(UnifiedTokenKind::Ident) {
                    let mut cur = i + 2;
                    if tokens.get(cur).map(|t| t.kind) == Some(UnifiedTokenKind::Lt)
                        && let Some(gt_idx) = find_matching_delim_idx(
                            tokens,
                            cur,
                            UnifiedTokenKind::Lt,
                            UnifiedTokenKind::Gt,
                        )
                    {
                        cur = gt_idx + 1;
                    }
                    if tokens.get(cur).map(|t| t.kind) == Some(UnifiedTokenKind::LParen)
                        && let Some(rp_idx) = find_matching_delim_idx(
                            tokens,
                            cur,
                            UnifiedTokenKind::LParen,
                            UnifiedTokenKind::RParen,
                        )
                    {
                        collect_omitted_colon_insertions(
                            tokens,
                            cur + 1,
                            rp_idx,
                            true,
                            &mut inserts,
                        );
                        if let Some(rp_tok) = tokens.get(rp_idx)
                            && let Some(after_tok) = tokens.get(rp_idx + 1)
                        {
                            let omitted_ret = matches!(
                                after_tok.kind,
                                UnifiedTokenKind::LBrace | UnifiedTokenKind::Bang
                            ) || (after_tok.kind == UnifiedTokenKind::Ident
                                && after_tok.lexeme == "with");
                            if omitted_ret {
                                inserts.push((rp_tok.span.end as usize, " -> _"));
                            }
                        }
                        i = rp_idx + 1;
                        continue;
                    }
                }
            }
            UnifiedTokenKind::KwType if brace_depth == 0 => {
                if tokens.get(i + 1).map(|t| t.kind) == Some(UnifiedTokenKind::Ident) {
                    let mut cur = i + 2;
                    if tokens.get(cur).map(|t| t.kind) == Some(UnifiedTokenKind::Lt)
                        && let Some(gt_idx) = find_matching_delim_idx(
                            tokens,
                            cur,
                            UnifiedTokenKind::Lt,
                            UnifiedTokenKind::Gt,
                        )
                    {
                        cur = gt_idx + 1;
                    }
                    if tokens.get(cur).map(|t| t.kind) == Some(UnifiedTokenKind::Eq)
                        && tokens.get(cur + 1).map(|t| t.kind) == Some(UnifiedTokenKind::LBrace)
                        && let Some(rb_idx) = find_matching_delim_idx(
                            tokens,
                            cur + 1,
                            UnifiedTokenKind::LBrace,
                            UnifiedTokenKind::RBrace,
                        )
                    {
                        collect_omitted_colon_insertions(
                            tokens,
                            cur + 2,
                            rb_idx,
                            false,
                            &mut inserts,
                        );
                        i = rb_idx + 1;
                        continue;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }

    if inserts.is_empty() {
        return src.to_string();
    }

    inserts.sort_by_key(|(offset, _)| *offset);
    let mut out = String::with_capacity(src.len().saturating_add(inserts.len().saturating_mul(5)));
    let mut cursor: usize = 0;
    for (offset, text) in inserts {
        if offset >= cursor && offset <= src.len() && src.is_char_boundary(offset) {
            if let Some(slice) = src.get(cursor..offset) {
                out.push_str(slice);
            }
            out.push_str(text);
            cursor = offset;
        }
    }
    if let Some(tail) = src.get(cursor..) {
        out.push_str(tail);
    }
    out
}

fn port_violation_to_diagnostic(file_path: &str, v: &PortContractViolation) -> SpineDiagnostic {
    let target = match &v.member_name {
        Some(member) => format!("{}::{member}", v.port_name),
        None => v.port_name.clone(),
    };
    SpineDiagnostic {
        code: ERR_PORT_BOUNDARY_SIGNATURE_REQUIRED.to_string(),
        stage: "stage1_contract".to_string(),
        file: file_path.to_string(),
        line: v.line,
        col: v.col,
        message: v.detail.clone(),
        derivation: vec![
            "Stage 1->2 FE-04 Zone C boundary contract check".to_string(),
            "internal `fn` and `type` declarations permit omitted/inferred types (`_`), but Zone C `port` boundaries require explicit domain contract types".to_string(),
            format!(
                "offending Zone C contract slot: `port {target}` ({}) at {file_path}:{}:{}",
                v.subject, v.line, v.col
            ),
        ],
        witness: Some(format!("port {target} ({})", v.subject)),
        fix_hint: format!(
            "Annotate `{target}` ({}) with an explicit concrete Gift domain type on the Zone C `port` boundary (for example `: Int`, `: Str`, or `-> Unit`).",
            v.subject
        ),
    }
}

fn lower_sources_internal(
    files: &[SourceFile],
    strict_visibility_audit: bool,
) -> Result<ResolvedWorkspace, Vec<SpineDiagnostic>> {
    let mut diagnostics: Vec<SpineDiagnostic> = Vec::new();
    let mut units: BTreeMap<String, ResolvedUnit> = BTreeMap::new();
    let mut pub_offsets_by_module: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();

    // Phase 1: Pre-normalize, enforce Zone C `port` explicit contract boundaries,
    // and parse every source file with lossless CST recovery, strict Pratt parsing,
    // Pure-Intent omitted-type normalization, and P-1 direct CST->HIR fallback.
    for file in files {
        let normalized_content = pre_normalize_source(&file.content);
        let normalized_file = SourceFile {
            path: file.path.clone(),
            content: normalized_content,
        };

        // Enforce explicit contract types on Zone C `port` boundaries before any
        // internal omitted-type normalization or fallback lowering.
        let source_port_violations =
            collect_port_zone_c_source_violations(&normalized_file.content);
        if !source_port_violations.is_empty() {
            for violation in &source_port_violations {
                diagnostics.push(port_violation_to_diagnostic(
                    &normalized_file.path,
                    violation,
                ));
            }
            continue;
        }

        let (effective_content, cst_error_count, cst_result_opt, parse_result) =
            match parse(&normalized_file.content) {
                Ok(program) => {
                    let cst_res = parse_lossless_cst(&normalized_file.content);
                    let err_count = cst_res.errors.len();
                    (
                        normalized_file.content.clone(),
                        err_count,
                        Some(cst_res),
                        Ok(program),
                    )
                }
                Err(parse_diag) => {
                    let mut recovered: Option<(String, usize, Program)> = None;

                    if let Ok(desugared) =
                        crate::surface_desugarer::desugar_surface_gift(&normalized_file.content)
                        && desugared.canonical_source != normalized_file.content
                        && let Ok(program) = parse(&desugared.canonical_source)
                    {
                        let cst_res = parse_lossless_cst(&desugared.canonical_source);
                        recovered = Some((
                            desugared.canonical_source,
                            cst_res.errors.len(),
                            program,
                        ));
                    }

                    if recovered.is_none() {
                        let inferred_norm =
                            normalize_omitted_internal_types(&normalized_file.content);
                        if inferred_norm != normalized_file.content {
                            if let Ok(program) = parse(&inferred_norm) {
                                let cst_res = parse_lossless_cst(&inferred_norm);
                                recovered =
                                    Some((inferred_norm, cst_res.errors.len(), program));
                            } else if let Ok(desugared) =
                                crate::surface_desugarer::desugar_surface_gift(&inferred_norm)
                                && desugared.canonical_source != inferred_norm
                                && let Ok(program) = parse(&desugared.canonical_source)
                            {
                                let cst_res = parse_lossless_cst(&desugared.canonical_source);
                                recovered = Some((
                                    desugared.canonical_source,
                                    cst_res.errors.len(),
                                    program,
                                ));
                            }
                        }
                    }

                    if recovered.is_none()
                        && crate::unified_cst::validate_p1_zero_overload_surface(
                            &normalized_file.content,
                        )
                        .is_ok()
                        && let Ok(program) = crate::unified_direct_lower::lower_p1_source_direct(
                            &normalized_file.content,
                        )
                    {
                        let lex_out = crate::unified_lexer::lex(&normalized_file.content);
                        let p1_cst = crate::unified_cst::parse(&lex_out.tokens);
                        recovered = Some((
                            normalized_file.content.clone(),
                            p1_cst.diagnostics.len(),
                            program,
                        ));
                    }

                    match recovered {
                        Some((canon, err_count, program)) => {
                            (canon, err_count, None, Ok(program))
                        }
                        None => {
                            let cst_res = parse_lossless_cst(&normalized_file.content);
                            let err_count = cst_res.errors.len();
                            (
                                normalized_file.content.clone(),
                                err_count,
                                Some(cst_res),
                                Err(parse_diag),
                            )
                        }
                    }
                }
            };

        match parse_result {
            Ok(mut program) => {
                // Reject any lowered `port` / `effect` Zone C boundary that retained
                // an omitted or inferred type (`"_"` / `Inferred`).
                let program_port_violations = collect_program_port_contract_violations(&program);
                if !program_port_violations.is_empty() {
                    for violation in &program_port_violations {
                        diagnostics.push(port_violation_to_diagnostic(
                            &normalized_file.path,
                            violation,
                        ));
                    }
                    continue;
                }

                // Normalize internal `fn` and `type` omitted/inferred types (`"_"` / `Inferred`)
                // to canonical `Type::Named("_")` in HIR.
                normalize_internal_inferred_types(&mut program);

                let module_name = resolve_module_name(&normalized_file, &program);
                if let Some(existing) = units.get(&module_name) {
                    let span = program
                        .module
                        .as_ref()
                        .map(|m| m.span)
                        .unwrap_or_else(Span::zero);
                    let existing_span = existing
                        .program
                        .module
                        .as_ref()
                        .map(|m| m.span)
                        .unwrap_or_else(Span::zero);
                    diagnostics.push(SpineDiagnostic {
                        code: "E-PKG-DUPLICATE-MODULE".to_string(),
                        stage: "stage1_resolve".to_string(),
                        file: normalized_file.path.clone(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "duplicate module `{module_name}` (already declared in `{}`)",
                            existing.file
                        ),
                        derivation: vec![
                            "Stage 1->2 module registry uniqueness invariant: every module path must bind to a single file".to_string(),
                            format!(
                                "first declaration: `module {module_name};` in `{}` ({}:{})",
                                existing.file,
                                existing_span.line.max(1),
                                existing_span.col.max(1)
                            ),
                            format!(
                                "conflicting declaration: `module {module_name};` in `{}` ({}:{})",
                                normalized_file.path,
                                span.line.max(1),
                                span.col.max(1)
                            ),
                        ],
                        witness: Some(format!(
                            "duplicate module `{module_name}`: `{}` vs `{}`",
                            existing.file, normalized_file.path
                        )),
                        fix_hint: fix_hint_for_kind(
                            Stage1DiagKind::PkgDuplicateModule,
                            &format!(
                                "module `{module_name}` declared in `{}` and `{}`",
                                existing.file, normalized_file.path
                            ),
                        ),
                    });
                    continue;
                }

                let pub_offsets = collect_pub_following_offsets(&effective_content);
                pub_offsets_by_module.insert(module_name.clone(), pub_offsets);
                units.insert(
                    module_name.clone(),
                    ResolvedUnit {
                        file: normalized_file.path,
                        module_name,
                        program,
                        cst_error_count,
                    },
                );
            }
            Err(parse_diag) => {
                let mut emitted_keys: BTreeSet<(String, usize, usize)> = BTreeSet::new();

                if let Some(cst_result) = cst_result_opt {
                    for cst_err in &cst_result.errors {
                        let spine_diag = cst_error_to_diagnostic(
                            &normalized_file,
                            cst_err,
                            &cst_result.recovered_symbols,
                        );
                        emitted_keys
                            .insert((spine_diag.code.clone(), spine_diag.line, spine_diag.col));
                        diagnostics.push(spine_diag);
                    }
                }

                let parse_spine = frontend_diag_to_spine(&normalized_file, &parse_diag);
                let parse_key = (parse_spine.code.clone(), parse_spine.line, parse_spine.col);
                if !emitted_keys.contains(&parse_key) {
                    diagnostics.push(parse_spine);
                }
            }
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    // Phase 2: Extract exported symbol tables for all modules before resolving imports
    // so whole-module `use mod_path;` imports can expand deterministically.
    let mut exported_by_module: BTreeMap<String, Vec<ExportedSymbol>> = BTreeMap::new();
    let mut pkg_by_module: BTreeMap<String, String> = BTreeMap::new();

    for (module_name, unit) in &units {
        let pkg = extract_package_name(module_name);
        let pub_offsets = pub_offsets_by_module
            .get(module_name)
            .cloned()
            .unwrap_or_default();
        let symbols = extract_exported_symbols(
            module_name,
            &unit.program,
            &pub_offsets,
            strict_visibility_audit,
        );
        pkg_by_module.insert(module_name.clone(), pkg);
        exported_by_module.insert(module_name.clone(), symbols);
    }

    // Phase 3: Build `ModuleUnit` entries (imports, symbols, references) for the linker.
    let mut module_units: Vec<ModuleUnit> = Vec::with_capacity(units.len());
    let mut empty_module_use_edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (module_name, unit) in &units {
        let pkg = pkg_by_module
            .get(module_name)
            .cloned()
            .unwrap_or_else(|| "default".to_string());
        let symbols = exported_by_module
            .get(module_name)
            .cloned()
            .unwrap_or_default();

        let mut imports: Vec<(String, String)> = Vec::new();
        let mut seen_imports: BTreeSet<(String, String)> = BTreeSet::new();

        for use_decl in &unit.program.uses {
            if use_decl.path.is_empty() {
                continue;
            }
            let full_path = use_decl.path.join(".");

            if units.contains_key(&full_path) {
                // Whole-module import: `use target.mod;`
                let target_pkg = pkg_by_module
                    .get(&full_path)
                    .map(String::as_str)
                    .unwrap_or("default");
                let mut imported_any = false;

                if let Some(target_syms) = exported_by_module.get(&full_path) {
                    for sym in target_syms {
                        if sym.visibility.is_accessible_from(
                            &full_path,
                            target_pkg,
                            module_name,
                            &pkg,
                        ) {
                            let pair = (full_path.clone(), sym.name.clone());
                            if seen_imports.insert(pair.clone()) {
                                imports.push(pair);
                            }
                            imported_any = true;
                        }
                    }
                }

                if !imported_any {
                    empty_module_use_edges
                        .entry(module_name.clone())
                        .or_default()
                        .insert(full_path);
                }
            } else if use_decl.path.len() >= 2 {
                // Qualified symbol import: `use target.mod.symbol;`
                let prefix = use_decl.path[..use_decl.path.len() - 1].join(".");
                let sym_name = use_decl
                    .path
                    .last()
                    .cloned()
                    .unwrap_or_default();

                if units.contains_key(&prefix) {
                    let pair = (prefix, sym_name);
                    if seen_imports.insert(pair.clone()) {
                        imports.push(pair);
                    }
                } else if use_decl.path.first().map(String::as_str) == Some("std") {
                    // Built-in stdlib prelude import (`use std.collections;`, `use std.db;`).
                    continue;
                } else {
                    let pair = (prefix, sym_name);
                    if seen_imports.insert(pair.clone()) {
                        imports.push(pair);
                    }
                }
            } else if use_decl.path.first().map(String::as_str) == Some("std") {
                continue;
            } else {
                // Single-segment import of an unknown module: forward to linker so it
                // produces canonical `E-PKG-UNRESOLVED-MODULE`.
                let pair = (full_path.clone(), full_path);
                if seen_imports.insert(pair.clone()) {
                    imports.push(pair);
                }
            }
        }

        let references = extract_references(module_name, &unit.program, &units, &symbols, &imports);

        module_units.push(ModuleUnit {
            name: module_name.clone(),
            pkg,
            imports,
            symbols,
            references,
        });
    }

    // Phase 4: Run cross-module linker to verify visibility lattice and acyclic DAG order.
    let linked = match link_modules(&module_units) {
        Ok(linked_ws) => linked_ws,
        Err(link_errors) => {
            let link_diags: Vec<SpineDiagnostic> = link_errors
                .iter()
                .map(|err| link_error_to_diagnostic(err, &units, &exported_by_module))
                .collect();
            return Err(link_diags);
        }
    };

    // Guard against degenerate cycles between empty modules that exported zero symbols.
    if !empty_module_use_edges.is_empty()
        && let Some(cycle) = detect_empty_module_cycle(&empty_module_use_edges)
    {
        let first_mod = cycle.first().cloned().unwrap_or_default();
        let (file_path, span) = module_header_span(&units, &first_mod);
        let cycle_path = cycle.join(" -> ");
        let cycle_files = format_cycle_files(&cycle, &units);
        return Err(vec![SpineDiagnostic {
            code: crate::cross_module_linker::ERR_PKG_CYCLE.to_string(),
            stage: "stage1_link".to_string(),
            file: file_path,
            line: span.line.max(1),
            col: span.col.max(1),
            message: format!("cyclic module dependency detected: {cycle_path}"),
            derivation: vec![
                "Stage 1->2 cross-module dependency DAG check failed".to_string(),
                format!(
                    "acyclic invariant violated: back-edge closes cycle of {} hop(s)",
                    cycle.len().saturating_sub(1)
                ),
                format!("exact cycle path: {cycle_path}"),
                format!("participating files: {cycle_files}"),
            ],
            witness: Some(cycle_path.clone()),
            fix_hint: fix_hint_for_kind(Stage1DiagKind::PkgCycle, &cycle_path),
        }]);
    }

    let topo_order = linked.topo_order.clone();
    Ok(ResolvedWorkspace {
        topo_order,
        units,
        linked,
    })
}
