//! @spec(SPEC-M2)
//! Stage 1 -> 2 Lowering Pipeline for `spine_stage1_cst_hir`.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::cross_module_linker::{ExportedSymbol, ModuleUnit, link_modules};
use crate::error_recovering_cst::parse_lossless_cst;
use crate::{Program, Span, parse};

use super::diagnostics::{
    Stage1DiagKind, cst_error_to_diagnostic, fix_hint_for_kind, format_cycle_files,
    frontend_diag_to_spine, link_error_to_diagnostic, module_header_span,
};
use super::symbols::{
    collect_pub_following_offsets, detect_empty_module_cycle, extract_exported_symbols,
    extract_package_name, extract_references, resolve_module_name,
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

fn lower_sources_internal(
    files: &[SourceFile],
    strict_visibility_audit: bool,
) -> Result<ResolvedWorkspace, Vec<SpineDiagnostic>> {
    let mut diagnostics: Vec<SpineDiagnostic> = Vec::new();
    let mut units: BTreeMap<String, ResolvedUnit> = BTreeMap::new();
    let mut pub_offsets_by_module: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();

    // Phase 1: Pre-normalize and parse every source file with both lossless CST
    // and strict Pratt parser.
    for file in files {
        let normalized_content = pre_normalize_source(&file.content);
        let normalized_file = SourceFile {
            path: file.path.clone(),
            content: normalized_content,
        };

        let (effective_content, cst_result, parse_result) = match parse(&normalized_file.content) {
            Ok(program) => {
                let cst_res = parse_lossless_cst(&normalized_file.content);
                (normalized_file.content.clone(), cst_res, Ok(program))
            }
            Err(parse_diag) => {
                let mut recovered: Option<(
                    String,
                    crate::error_recovering_cst::CstParseResult,
                    Program,
                )> = None;
                if let Ok(desugared) =
                    crate::surface_desugarer::desugar_surface_gift(&normalized_file.content)
                    && desugared.canonical_source != normalized_file.content
                    && let Ok(program) = parse(&desugared.canonical_source)
                {
                    let cst_res = parse_lossless_cst(&desugared.canonical_source);
                    recovered = Some((desugared.canonical_source, cst_res, program));
                }
                match recovered {
                    Some((canon, cst_res, program)) => (canon, cst_res, Ok(program)),
                    None => {
                        let cst_res = parse_lossless_cst(&normalized_file.content);
                        (normalized_file.content.clone(), cst_res, Err(parse_diag))
                    }
                }
            }
        };

        match parse_result {
            Ok(program) => {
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
                        cst_error_count: cst_result.errors.len(),
                    },
                );
            }
            Err(parse_diag) => {
                let mut emitted_keys: BTreeSet<(String, usize, usize)> = BTreeSet::new();

                for cst_err in &cst_result.errors {
                    let spine_diag = cst_error_to_diagnostic(
                        &normalized_file,
                        cst_err,
                        &cst_result.recovered_symbols,
                    );
                    emitted_keys.insert((spine_diag.code.clone(), spine_diag.line, spine_diag.col));
                    diagnostics.push(spine_diag);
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
                let sym_name = use_decl.path[use_decl.path.len() - 1].clone();

                if units.contains_key(&prefix) {
                    let pair = (prefix, sym_name);
                    if seen_imports.insert(pair.clone()) {
                        imports.push(pair);
                    }
                } else if use_decl.path[0] == "std" {
                    // Built-in stdlib prelude import (`use std.collections;`, `use std.db;`).
                    continue;
                } else {
                    let pair = (prefix, sym_name);
                    if seen_imports.insert(pair.clone()) {
                        imports.push(pair);
                    }
                }
            } else if use_decl.path[0] == "std" {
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

