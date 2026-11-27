// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! Stage 1 -> Stage 2 of the Gift v1.0 6-Stage Single-Spine Compiler.
//!
//! Bridges raw multi-file `.gift` source texts through:
//! 1. Lightweight deterministic source pre-normalization (UTF-8 BOM stripping and
//!    LF line-ending normalization) so spans and witnesses are platform-independent.
//! 2. Lossless error-recovering CST parsing (`crate::error_recovering_cst::parse_lossless_cst`)
//!    to capture multi-error syntax diagnostics and recovered IDE symbols.
//! 3. Strict Pratt AST parsing (`crate::parse`) to produce typed `crate::Program` units.
//! 4. Cross-module symbol extraction (`ModuleUnit`) and workspace linking
//!    (`crate::cross_module_linker::link_modules`) to verify the 3-tier visibility
//!    lattice (`Private < PubPkg < Pub`) and acyclic topological build order,
//!    emitting proof-level derivation chains, counterexample witnesses, and
//!    exhaustive per-code fix hints with zero catch-all fallbacks.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing `gift-v1-frontend` modules only
//! - Strictly deterministic `BTreeMap` / `BTreeSet` collections (zero `HashMap` / `HashSet`)
//! - Rust 2024 edition compliant

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::cross_module_linker::{
    ExportedSymbol, LinkError, LinkedWorkspace, ModuleUnit, SymbolKind, Visibility, link_modules,
};
use crate::error_recovering_cst::{CstError, parse_lossless_cst};
use crate::{
    Block, DesignDecl, EnumDecl, Expr, FnDecl, FrontendDiag, Keyword, Program, RecordDecl, Span,
    Stmt, TokenKind, lex, parse,
};


/// Verifies lossless byte-exact CST roundtrip for Stage 1 single-spine convergence,
/// wired directly to canonical `v27_unified_cst` alongside `error_recovering_cst`.
pub fn verify_stage1_rowan_cst_lossless(source: &str) -> bool {
    let lex_out = crate::v27_unified_lexer::lex(source);
    let _cst = crate::v27_unified_cst::parse(&lex_out.tokens);
    let parsed = parse_lossless_cst(source);
    crate::error_recovering_cst::reconstruct_source(&parsed.root) == source
}

// ============================================================================
// Public Stage 1 -> 2 Spine Types
// ============================================================================

/// A single raw `.gift` source file entering Stage 1 of the compiler spine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: String,
    pub content: String,
}

/// Structured, causal diagnostic emitted by any stage of the 6-stage compiler spine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineDiagnostic {
    pub code: String,
    pub stage: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub derivation: Vec<String>,
    pub witness: Option<String>,
    pub fix_hint: String,
}

impl fmt::Display for SpineDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] ({}) {}:{}:{}: {}",
            self.code, self.stage, self.file, self.line, self.col, self.message
        )
    }
}

impl std::error::Error for SpineDiagnostic {}

/// A parsed and resolved single-file compilation unit within a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedUnit {
    pub file: String,
    pub module_name: String,
    pub program: Program,
    pub cst_error_count: usize,
}

/// Unified Stage 1 -> 2 output: topologically ordered, visibility-checked workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWorkspace {
    pub topo_order: Vec<String>,
    pub units: BTreeMap<String, ResolvedUnit>,
    pub linked: LinkedWorkspace,
}

/// Read-only inspection view of a resolved workspace symbol and its defining file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SymbolInspectionEntry {
    pub module: String,
    pub file: String,
    pub name: String,
    pub kind: SymbolKind,
    pub visibility: Visibility,
    pub signature: String,
}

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
fn pre_normalize_source(raw: &str) -> String {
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
        let cst_result = parse_lossless_cst(&normalized_file.content);

        match parse(&normalized_file.content) {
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

                let pub_offsets = collect_pub_following_offsets(&normalized_file.content);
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
                    emitted_keys.insert((
                        spine_diag.code.clone(),
                        spine_diag.line,
                        spine_diag.col,
                    ));
                    diagnostics.push(spine_diag);
                }

                let parse_spine = frontend_diag_to_spine(&normalized_file, &parse_diag);
                let parse_key = (
                    parse_spine.code.clone(),
                    parse_spine.line,
                    parse_spine.col,
                );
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
                        if sym
                            .visibility
                            .is_accessible_from(&full_path, target_pkg, module_name, &pkg)
                        {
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

        let references = extract_references(
            module_name,
            &unit.program,
            &units,
            &symbols,
            &imports,
        );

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
    if !empty_module_use_edges.is_empty() {
        if let Some(cycle) = detect_empty_module_cycle(&empty_module_use_edges) {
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
    }

    let topo_order = linked.topo_order.clone();
    Ok(ResolvedWorkspace {
        topo_order,
        units,
        linked,
    })
}

// ============================================================================
// Symbol & Reference Extraction Helpers
// ============================================================================

fn resolve_module_name(file: &SourceFile, program: &Program) -> String {
    if let Some(ref mod_decl) = program.module {
        if !mod_decl.path.is_empty() {
            return mod_decl.path.join(".");
        }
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

fn extract_package_name(module_name: &str) -> String {
    module_name
        .split('.')
        .next()
        .filter(|seg| !seg.is_empty())
        .unwrap_or("default")
        .to_string()
}

/// Records the starting byte offset of every token immediately preceded by `pub`.
fn collect_pub_following_offsets(src: &str) -> BTreeSet<usize> {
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

fn extract_exported_symbols(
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
        .map(|f| format!("{}: {}", f.name, f.ty.to_gift_string()))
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
        .map(|p| p.ty.to_gift_string())
        .collect();
    if func.effects.is_empty() {
        format!("fn({}) -> {}", params.join(", "), func.ret_ty.to_gift_string())
    } else {
        let effs: Vec<&str> = func.effects.iter().map(String::as_str).collect();
        format!(
            "fn({}) -> {} with {}",
            params.join(", "),
            func.ret_ty.to_gift_string(),
            effs.join(" + ")
        )
    }
}

fn extract_references(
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

fn detect_empty_module_cycle(edges: &BTreeMap<String, BTreeSet<String>>) -> Option<Vec<String>> {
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
        if !state.contains_key(start) {
            if let Some(cycle) = dfs(start, edges, &mut state, &mut stack) {
                return Some(cycle);
            }
        }
    }
    None
}

// ============================================================================
// Exhaustive Stage 1 -> 2 Diagnostic Classification & Fix Hints (Zero Catch-Alls)
// ============================================================================

/// Exhaustive taxonomy of every Stage 1-2 syntax and cross-module package error
/// handled by the spine, eliminating generic `_ =>` fix-hint fallbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage1DiagKind {
    SynNoAtAttr,
    SynUnexpectedToken,
    SynUnterminatedString,
    SynUnterminatedComment,
    SynInvalidEscape,
    SynUnexpectedChar,
    SynIntOverflow,
    SynUnexpectedEof,
    SynExpectedSemi,
    SynExpectedIdent,
    SynTopLevel,
    SynExpectedExpr,
    SynExpectedType,
    SynReservedKeyword,
    SynCstRecovery,
    PkgCycle,
    PkgUnresolvedModule,
    PkgUnresolvedSymbol,
    PkgPrivateAccess,
    PkgAmbiguousImport,
    PkgDuplicateModule,
}

impl Stage1DiagKind {
    const fn rule_description(self) -> &'static str {
        match self {
            Self::SynNoAtAttr => {
                "Gift v1.0 enforces zero-`@` declarative syntax; attributes and annotations must use keyword forms"
            }
            Self::SynUnexpectedToken => {
                "LL(1)/Pratt grammar requires a valid token in the current production"
            }
            Self::SynUnterminatedString => {
                "Every string or character literal must be closed with a matching quote before end of file"
            }
            Self::SynUnterminatedComment => {
                "Every nested `/* ... */` block comment must have balanced closing delimiters"
            }
            Self::SynInvalidEscape => {
                "String escapes must be valid Gift escape sequences (`\\n`, `\\r`, `\\t`, `\\\\`, `\\\"`)"
            }
            Self::SynUnexpectedChar => {
                "Source tokens may only contain legal Gift lexical characters"
            }
            Self::SynIntOverflow => {
                "Integer literals must fit within signed 64-bit (`i64`) bounds"
            }
            Self::SynUnexpectedEof => {
                "Every declaration, parameter list, and brace-delimited block must terminate before EOF"
            }
            Self::SynExpectedSemi => {
                "Module headers, `use` imports, type declarations, and statements require a trailing `;`"
            }
            Self::SynExpectedIdent => {
                "Declarations, module segments, and bindings require a valid identifier"
            }
            Self::SynTopLevel => {
                "Top-level items must begin with `module`, `use`, `pub`, `fn`, `type`, `effect`, or `design`"
            }
            Self::SynExpectedExpr => {
                "Expression position requires a literal, identifier, call, `if`, `match`, or block expression"
            }
            Self::SynExpectedType => {
                "Type annotation position requires a concrete Gift type (`Int`, `Bool`, `Str`, record, or enum)"
            }
            Self::SynReservedKeyword => {
                "Reserved Gift keywords cannot be used as user-defined identifiers"
            }
            Self::SynCstRecovery => {
                "Lossless CST parser synchronized past a malformed construct to recover remaining declarations"
            }
            Self::PkgCycle => {
                "Workspace module import graph must form a strictly acyclic DAG (Kahn topological invariant)"
            }
            Self::PkgUnresolvedModule => {
                "Every non-`std` imported module path must match a `module <path>;` declaration in the workspace"
            }
            Self::PkgUnresolvedSymbol => {
                "Every qualified import or reference must resolve to an existing symbol in the target module"
            }
            Self::PkgPrivateAccess => {
                "Cross-module access must satisfy the 3-tier visibility lattice (`Private < PubPkg < Pub`)"
            }
            Self::PkgAmbiguousImport => {
                "Every unqualified symbol in a module scope must bind to a unique declaration"
            }
            Self::PkgDuplicateModule => {
                "Each canonical module path must be declared by at most one `.gift` source file"
            }
        }
    }
}

/// Produces a specific, actionable fix hint for every `Stage1DiagKind` variant
/// via an exhaustive `match` (zero `_ =>` fallback).
fn fix_hint_for_kind(kind: Stage1DiagKind, context: &str) -> String {
    match kind {
        Stage1DiagKind::SynNoAtAttr => {
            format!(
                "Remove the forbidden `@` attribute syntax ({context}); Gift v1.0 enforces zero-`@` declarative syntax (use plain `fn`, `design`, `spec`, or `with <Effect>` clauses instead)."
            )
        }
        Stage1DiagKind::SynUnexpectedToken => {
            format!(
                "Replace or remove the unexpected token ({context}) so it matches the expected Gift v1.0 declaration or expression grammar."
            )
        }
        Stage1DiagKind::SynUnterminatedString => {
            format!(
                "Add the missing closing quote `\"` to terminate the string literal ({context}) on the same or intended line."
            )
        }
        Stage1DiagKind::SynUnterminatedComment => {
            format!(
                "Close every nested `/*` block comment with a matching `*/` delimiter ({context})."
            )
        }
        Stage1DiagKind::SynInvalidEscape => {
            format!(
                "Replace the invalid escape sequence ({context}) with a supported escape (`\\n`, `\\r`, `\\t`, `\\\\`, or `\\\"`)."
            )
        }
        Stage1DiagKind::SynUnexpectedChar => {
            format!(
                "Remove or replace the illegal lexical character ({context}) with valid Gift v1.0 syntax."
            )
        }
        Stage1DiagKind::SynIntOverflow => {
            format!(
                "Reduce the integer literal ({context}) so it fits within 64-bit signed integer (`i64`) bounds, or use a `Decimal` literal."
            )
        }
        Stage1DiagKind::SynUnexpectedEof => {
            format!(
                "Complete the truncated declaration and close any open `(`, `{{`, or `[` delimiters before end of file ({context})."
            )
        }
        Stage1DiagKind::SynExpectedSemi => {
            format!(
                "Insert a terminating `;` after the declaration or statement ({context})."
            )
        }
        Stage1DiagKind::SynExpectedIdent => {
            format!(
                "Provide a valid Gift identifier (starting with an ASCII letter or `_`) at {context}."
            )
        }
        Stage1DiagKind::SynTopLevel => {
            format!(
                "Start top-level items with `module`, `use`, `pub`, `fn`, `type`, `effect`, or `design` ({context})."
            )
        }
        Stage1DiagKind::SynExpectedExpr => {
            format!(
                "Supply a valid Gift expression (literal, variable, call, `if`, `match`, or block) at {context}."
            )
        }
        Stage1DiagKind::SynExpectedType => {
            format!(
                "Supply a valid Gift type annotation (such as `Int`, `Bool`, `Str`, or a declared `type`) at {context}."
            )
        }
        Stage1DiagKind::SynReservedKeyword => {
            format!(
                "Rename the identifier ({context}) so it does not collide with a reserved Gift v1.0 keyword."
            )
        }
        Stage1DiagKind::SynCstRecovery => {
            format!(
                "Repair the malformed declaration around {context} (check missing `;`, matching `{{ ... }}` braces, and parameter/return types)."
            )
        }
        Stage1DiagKind::PkgCycle => {
            format!(
                "Break the cyclic `use` dependency ({context}) by extracting shared types or functions into a lower-level leaf module so the workspace forms an acyclic DAG."
            )
        }
        Stage1DiagKind::PkgUnresolvedModule => {
            format!(
                "Add a `.gift` source file declaring `module {context};` to the workspace, or correct the `use` module path."
            )
        }
        Stage1DiagKind::PkgUnresolvedSymbol => {
            format!(
                "Declare and export the missing symbol ({context}) in the target module, or update the import/call to match an exported symbol."
            )
        }
        Stage1DiagKind::PkgPrivateAccess => {
            format!(
                "Promote the target declaration ({context}) to `pub` (or `pub(pkg)` within the same package) to satisfy the visibility lattice."
            )
        }
        Stage1DiagKind::PkgAmbiguousImport => {
            format!(
                "Disambiguate the conflicting bindings ({context}) by removing the duplicate import, using a qualified module call, or renaming one declaration."
            )
        }
        Stage1DiagKind::PkgDuplicateModule => {
            format!(
                "Rename one of the conflicting `module` declarations ({context}) so every `.gift` file maps to a unique module path."
            )
        }
    }
}

fn classify_frontend_code(code: &str, message: &str) -> (Stage1DiagKind, String) {
    match code {
        "E-SYN-NO-AT-ATTR" => (Stage1DiagKind::SynNoAtAttr, "E-SYN-NO-AT-ATTR".to_string()),
        "E-SYN-UNEXPECTED-TOKEN" => (
            Stage1DiagKind::SynUnexpectedToken,
            "E-SYN-UNEXPECTED-TOKEN".to_string(),
        ),
        "E-SYN-UNTERMINATED-STRING" | "E-LEX-UNTERMINATED-STRING" => (
            Stage1DiagKind::SynUnterminatedString,
            "E-SYN-UNTERMINATED-STRING".to_string(),
        ),
        "E-SYN-UNTERMINATED-COMMENT" | "E-LEX-UNTERMINATED-COMMENT" => (
            Stage1DiagKind::SynUnterminatedComment,
            "E-SYN-UNTERMINATED-COMMENT".to_string(),
        ),
        "E-SYN-INVALID-ESCAPE" | "E-LEX-INVALID-ESCAPE" => (
            Stage1DiagKind::SynInvalidEscape,
            "E-SYN-INVALID-ESCAPE".to_string(),
        ),
        "E-SYN-UNEXPECTED-CHAR" | "E-LEX-UNEXPECTED-CHAR" => (
            Stage1DiagKind::SynUnexpectedChar,
            "E-SYN-UNEXPECTED-CHAR".to_string(),
        ),
        "E-LEX-INT-OVERFLOW" => (
            Stage1DiagKind::SynIntOverflow,
            "E-LEX-INT-OVERFLOW".to_string(),
        ),
        "E-SYN-UNEXPECTED-EOF" => (
            Stage1DiagKind::SynUnexpectedEof,
            "E-SYN-UNEXPECTED-EOF".to_string(),
        ),
        "E-SYN-EXPECTED-SEMI" => (
            Stage1DiagKind::SynExpectedSemi,
            "E-SYN-EXPECTED-SEMI".to_string(),
        ),
        "E-SYN-EXPECTED-IDENT" => (
            Stage1DiagKind::SynExpectedIdent,
            "E-SYN-EXPECTED-IDENT".to_string(),
        ),
        "E-SYN-TOP-LEVEL" => (Stage1DiagKind::SynTopLevel, "E-SYN-TOP-LEVEL".to_string()),
        "E-SYN-EXPECTED-EXPR" => (
            Stage1DiagKind::SynExpectedExpr,
            "E-SYN-EXPECTED-EXPR".to_string(),
        ),
        "E-SYN-EXPECTED-TYPE" => (
            Stage1DiagKind::SynExpectedType,
            "E-SYN-EXPECTED-TYPE".to_string(),
        ),
        "E-SYN-RESERVED-KEYWORD" => (
            Stage1DiagKind::SynReservedKeyword,
            "E-SYN-RESERVED-KEYWORD".to_string(),
        ),
        "E-PKG-CYCLE" => (Stage1DiagKind::PkgCycle, "E-PKG-CYCLE".to_string()),
        "E-PKG-UNRESOLVED-MODULE" => (
            Stage1DiagKind::PkgUnresolvedModule,
            "E-PKG-UNRESOLVED-MODULE".to_string(),
        ),
        "E-PKG-UNRESOLVED-SYMBOL" => (
            Stage1DiagKind::PkgUnresolvedSymbol,
            "E-PKG-UNRESOLVED-SYMBOL".to_string(),
        ),
        "E-PKG-PRIVATE-ACCESS" => (
            Stage1DiagKind::PkgPrivateAccess,
            "E-PKG-PRIVATE-ACCESS".to_string(),
        ),
        "E-PKG-AMBIGUOUS-IMPORT" => (
            Stage1DiagKind::PkgAmbiguousImport,
            "E-PKG-AMBIGUOUS-IMPORT".to_string(),
        ),
        "E-PKG-DUPLICATE-MODULE" => (
            Stage1DiagKind::PkgDuplicateModule,
            "E-PKG-DUPLICATE-MODULE".to_string(),
        ),
        other => {
            let kind = if message.contains("'@'") || message.contains("attribute") {
                Stage1DiagKind::SynNoAtAttr
            } else if message.contains("unterminated string") {
                Stage1DiagKind::SynUnterminatedString
            } else if message.contains("unterminated") && message.contains("comment") {
                Stage1DiagKind::SynUnterminatedComment
            } else if message.contains("';'") {
                Stage1DiagKind::SynExpectedSemi
            } else if message.contains("EOF") || message.contains("end of file") {
                Stage1DiagKind::SynUnexpectedEof
            } else {
                Stage1DiagKind::SynUnexpectedToken
            };
            (kind, other.to_string())
        }
    }
}

fn classify_cst_error(err: &CstError) -> (Stage1DiagKind, &'static str) {
    let msg = err.message.as_str();
    if msg.starts_with("E-SYN-NO-AT-ATTR") || msg.contains("'@'") {
        (Stage1DiagKind::SynNoAtAttr, "E-SYN-NO-AT-ATTR")
    } else if msg.contains("unterminated string") || msg.contains("unterminated character") {
        (
            Stage1DiagKind::SynUnterminatedString,
            "E-SYN-UNTERMINATED-STRING",
        )
    } else if msg.contains("unterminated") && msg.contains("comment") {
        (
            Stage1DiagKind::SynUnterminatedComment,
            "E-SYN-UNTERMINATED-COMMENT",
        )
    } else if msg.contains("unexpected character") {
        (Stage1DiagKind::SynUnexpectedChar, "E-SYN-UNEXPECTED-CHAR")
    } else if msg.contains("';'") {
        (Stage1DiagKind::SynExpectedSemi, "E-SYN-EXPECTED-SEMI")
    } else if msg.contains("'}'") || msg.contains("EOF") || msg.contains("unclosed") {
        (Stage1DiagKind::SynUnexpectedEof, "E-SYN-UNEXPECTED-EOF")
    } else if msg.contains("unexpected token") {
        (Stage1DiagKind::SynUnexpectedToken, "E-SYN-UNEXPECTED-TOKEN")
    } else {
        (Stage1DiagKind::SynCstRecovery, "E-SYN-CST-RECOVERY")
    }
}

// ============================================================================
// Diagnostic Conversion & Proof-Level Witness Helpers
// ============================================================================

fn byte_offset_to_line_col(src: &str, byte_offset: usize) -> (usize, usize) {
    let clamped = byte_offset.min(src.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn source_line_snippet(src: &str, target_line: usize) -> Option<String> {
    if target_line == 0 {
        return None;
    }
    src.lines()
        .nth(target_line - 1)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn floor_char_boundary(src: &str, mut idx: usize) -> usize {
    idx = idx.min(src.len());
    while idx > 0 && !src.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(src: &str, mut idx: usize) -> usize {
    idx = idx.min(src.len());
    while idx < src.len() && !src.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

fn safe_source_slice(src: &str, start_byte: usize, end_byte: usize) -> Option<String> {
    let s = floor_char_boundary(src, start_byte);
    let e = ceil_char_boundary(src, end_byte.max(s));
    if s < e && e <= src.len() {
        let snippet = src[s..e].trim();
        if !snippet.is_empty() {
            return Some(snippet.to_string());
        }
    }
    None
}

fn extract_at_attribute_snippet(src: &str, start_byte: usize) -> Option<String> {
    let s = floor_char_boundary(src, start_byte);
    let rest = src.get(s..)?;
    if !rest.starts_with('@') {
        return None;
    }
    let mut end_rel = 1usize;
    let mut in_parens = false;
    for (rel, ch) in rest[1..].char_indices() {
        if ch == '\n' || ch == '\r' {
            break;
        }
        if ch == '(' {
            in_parens = true;
            end_rel = 1 + rel + ch.len_utf8();
        } else if ch == ')' && in_parens {
            end_rel = 1 + rel + ch.len_utf8();
            break;
        } else if in_parens || ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            end_rel = 1 + rel + ch.len_utf8();
        } else {
            break;
        }
    }
    Some(rest[..end_rel].to_string())
}

fn extract_syntax_witness(
    src: &str,
    start_byte: usize,
    end_byte: usize,
    line: usize,
    col: usize,
    kind: Stage1DiagKind,
) -> String {
    if kind == Stage1DiagKind::SynNoAtAttr {
        if let Some(attr) = extract_at_attribute_snippet(src, start_byte) {
            if let Some(line_snip) = source_line_snippet(src, line) {
                if line_snip != attr {
                    return format!(
                        "offending attribute `{attr}` at line {line}, col {col} in `{line_snip}`"
                    );
                }
            }
            return format!("offending attribute `{attr}` at line {line}, col {col}");
        }
    }

    if kind == Stage1DiagKind::SynUnterminatedString {
        let s = floor_char_boundary(src, start_byte);
        if let Some(rest) = src.get(s..) {
            let line_rest = rest.lines().next().unwrap_or(rest).trim();
            if !line_rest.is_empty() {
                return format!(
                    "unterminated string literal `{line_rest}` at line {line}, col {col}"
                );
            }
        }
    }

    if let Some(tok) = safe_source_slice(src, start_byte, end_byte) {
        if let Some(line_snip) = source_line_snippet(src, line) {
            if line_snip != tok {
                return format!("token `{tok}` at line {line}, col {col} in `{line_snip}`");
            }
        }
        return format!("token `{tok}` at line {line}, col {col}");
    }

    if let Some(line_snip) = source_line_snippet(src, line) {
        return format!("source `{line_snip}` at line {line}, col {col}");
    }

    format!("<EOF at line {line}, col {col}>")
}

fn cst_error_to_diagnostic(
    file: &SourceFile,
    err: &CstError,
    recovered_symbols: &[String],
) -> SpineDiagnostic {
    let (line, col) = byte_offset_to_line_col(&file.content, err.start_byte);
    let (kind, code) = classify_cst_error(err);
    let witness_text =
        extract_syntax_witness(&file.content, err.start_byte, err.end_byte, line, col, kind);

    let mut derivation = vec![
        format!(
            "Stage 1 lossless error-recovering CST analysis on `{}`",
            file.path
        ),
        format!(
            "classified as `{code}` at {}:{line}:{col} (bytes {}..{})",
            file.path, err.start_byte, err.end_byte
        ),
        format!("grammar rule: {}", kind.rule_description()),
    ];
    if !recovered_symbols.is_empty() {
        derivation.push(format!(
            "recovered symbols after sync-point recovery: {}",
            recovered_symbols.join(", ")
        ));
    }

    let fix_hint = fix_hint_for_kind(kind, &witness_text);

    SpineDiagnostic {
        code: code.to_string(),
        stage: "stage1_cst".to_string(),
        file: file.path.clone(),
        line,
        col,
        message: err.message.clone(),
        derivation,
        witness: Some(witness_text),
        fix_hint,
    }
}

fn frontend_diag_to_spine(file: &SourceFile, diag: &FrontendDiag) -> SpineDiagnostic {
    let line = diag.span.line.max(1);
    let col = diag.span.col.max(1);
    let (kind, canonical_code) = classify_frontend_code(&diag.code, &diag.message);
    let witness_text = extract_syntax_witness(
        &file.content,
        diag.span.start,
        diag.span.end,
        line,
        col,
        kind,
    );
    let fix_hint = fix_hint_for_kind(kind, &witness_text);

    let mut derivation = vec![
        format!("Stage 1 strict Pratt parser on `{}`", file.path),
        format!(
            "failed with `{canonical_code}` at {}:{line}:{col} (bytes {}..{})",
            file.path, diag.span.start, diag.span.end
        ),
        format!("grammar rule: {}", kind.rule_description()),
    ];
    if canonical_code != diag.code {
        derivation.push(format!("normalized from raw lexer diagnostic `{}`", diag.code));
    }

    SpineDiagnostic {
        code: canonical_code,
        stage: "stage1_parse".to_string(),
        file: file.path.clone(),
        line,
        col,
        message: diag.message.clone(),
        derivation,
        witness: Some(witness_text),
        fix_hint,
    }
}

fn format_cycle_files(cycle: &[String], units: &BTreeMap<String, ResolvedUnit>) -> String {
    let files: Vec<String> = cycle
        .iter()
        .map(|m| {
            let file = units
                .get(m)
                .map(|u| u.file.as_str())
                .unwrap_or("<workspace>");
            format!("{m} ({file})")
        })
        .collect();
    files.join(" -> ")
}

fn format_module_exports_summary(
    module_name: &str,
    exported_by_module: &BTreeMap<String, Vec<ExportedSymbol>>,
) -> String {
    match exported_by_module.get(module_name) {
        Some(syms) if !syms.is_empty() => syms
            .iter()
            .map(|s| format!("{} {} {}", s.visibility, s.kind, s.name))
            .collect::<Vec<_>>()
            .join(", "),
        _ => "<none>".to_string(),
    }
}

fn link_error_to_diagnostic(
    err: &LinkError,
    units: &BTreeMap<String, ResolvedUnit>,
    exported_by_module: &BTreeMap<String, Vec<ExportedSymbol>>,
) -> SpineDiagnostic {
    let available_modules = if units.is_empty() {
        "<none>".to_string()
    } else {
        units
            .iter()
            .map(|(m, u)| format!("{m} ({})", u.file))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let (file, span, derivation, witness, fix_hint) = match err {
        LinkError::UnresolvedModule {
            from_module,
            target_module,
        } => {
            let (f, s) = find_use_span(units, from_module, target_module);
            (
                f,
                s,
                vec![
                    format!(
                        "Stage 1->2 cross-module import resolution for `{from_module}`"
                    ),
                    format!("import directive targets module `{target_module}`"),
                    format!(
                        "workspace module registry check failed; available modules: [{available_modules}]"
                    ),
                ],
                Some(format!(
                    "unresolved import `use {target_module};` in `{from_module}` (available modules: {available_modules})"
                )),
                fix_hint_for_kind(Stage1DiagKind::PkgUnresolvedModule, target_module),
            )
        }
        LinkError::UnresolvedSymbol {
            from_module,
            target_module,
            symbol,
        } => {
            let (f, s) = find_use_span(units, from_module, target_module);
            let target_file = units
                .get(target_module)
                .map(|u| u.file.as_str())
                .unwrap_or("<workspace>");
            let target_exports = format_module_exports_summary(target_module, exported_by_module);
            (
                f,
                s,
                vec![
                    format!(
                        "Stage 1->2 cross-module symbol lookup from `{from_module}` into `{target_module}` ({target_file})"
                    ),
                    format!("symbol `{symbol}` has no binding in `{target_module}`"),
                    format!("declared symbols in `{target_module}`: [{target_exports}]"),
                ],
                Some(format!(
                    "missing symbol `{target_module}::{symbol}` (candidates in `{target_file}`: [{target_exports}])"
                )),
                fix_hint_for_kind(
                    Stage1DiagKind::PkgUnresolvedSymbol,
                    &format!("{target_module}::{symbol}"),
                ),
            )
        }
        LinkError::PrivateAccessViolation {
            from_module,
            from_pkg,
            target_module,
            target_pkg,
            symbol,
            visibility,
        } => {
            let (f, s) = find_use_span(units, from_module, target_module);
            let target_file = units
                .get(target_module)
                .map(|u| u.file.as_str())
                .unwrap_or("<workspace>");
            (
                f,
                s,
                vec![
                    "Stage 1->2 visibility lattice check (`Private < PubPkg < Pub`)".to_string(),
                    format!(
                        "caller `{from_module}` (pkg `{from_pkg}`) accessed `{target_module}::{symbol}`"
                    ),
                    format!(
                        "target `{target_module}::{symbol}` in `{target_file}` has visibility `{visibility}` (pkg `{target_pkg}`)"
                    ),
                    format!(
                        "lattice predicate `{visibility}.is_accessible_from({target_module}, {target_pkg}, {from_module}, {from_pkg})` = false"
                    ),
                ],
                Some(format!(
                    "visibility counterexample: `{from_module}` (pkg `{from_pkg}`) -> `{visibility} {target_module}::{symbol}` (defined in `{target_file}`, pkg `{target_pkg}`)"
                )),
                fix_hint_for_kind(
                    Stage1DiagKind::PkgPrivateAccess,
                    &format!("{target_module}::{symbol}"),
                ),
            )
        }
        LinkError::AmbiguousImport {
            module,
            symbol,
            candidates,
        } => {
            let (f, s) = module_header_span(units, module);
            let candidate_locations: Vec<String> = candidates
                .iter()
                .map(|cand| {
                    let cand_file = units
                        .get(cand)
                        .map(|u| u.file.as_str())
                        .unwrap_or("<workspace>");
                    format!("{cand}::{symbol} ({cand_file})")
                })
                .collect();
            let joined_locations = candidate_locations.join(" | ");
            (
                f,
                s,
                vec![
                    format!(
                        "Stage 1->2 unqualified symbol binding check in module `{module}`"
                    ),
                    format!(
                        "symbol `{symbol}` resolves to {} conflicting declarations",
                        candidates.len()
                    ),
                    format!("candidate symbol locations: {joined_locations}"),
                ],
                Some(format!(
                    "ambiguous symbol `{symbol}` in `{module}`: {joined_locations}"
                )),
                fix_hint_for_kind(
                    Stage1DiagKind::PkgAmbiguousImport,
                    &format!("`{symbol}` from {joined_locations}"),
                ),
            )
        }
        LinkError::CyclicDependency { cycle } => {
            let first_mod = cycle.first().map(String::as_str).unwrap_or("");
            let (f, s) = module_header_span(units, first_mod);
            let cycle_path = cycle.join(" -> ");
            let cycle_files = format_cycle_files(cycle, units);
            (
                f,
                s,
                vec![
                    "Stage 1->2 Kahn topological sort over workspace dependency DAG".to_string(),
                    format!(
                        "acyclic invariant violated: back-edge closes cycle of {} hop(s)",
                        cycle.len().saturating_sub(1)
                    ),
                    format!("exact cycle path: {cycle_path}"),
                    format!("participating files: {cycle_files}"),
                ],
                Some(cycle_path.clone()),
                fix_hint_for_kind(Stage1DiagKind::PkgCycle, &cycle_path),
            )
        }
    };

    SpineDiagnostic {
        code: err.code().to_string(),
        stage: "stage1_link".to_string(),
        file,
        line: span.line.max(1),
        col: span.col.max(1),
        message: err.to_string(),
        derivation,
        witness,
        fix_hint,
    }
}

fn module_header_span(units: &BTreeMap<String, ResolvedUnit>, module_name: &str) -> (String, Span) {
    if let Some(unit) = units.get(module_name) {
        let span = unit
            .program
            .module
            .as_ref()
            .map(|m| m.span)
            .unwrap_or_else(Span::zero);
        (unit.file.clone(), span)
    } else {
        ("<workspace>".to_string(), Span::zero())
    }
}

fn find_use_span(
    units: &BTreeMap<String, ResolvedUnit>,
    from_module: &str,
    target_module: &str,
) -> (String, Span) {
    if let Some(unit) = units.get(from_module) {
        for use_decl in &unit.program.uses {
            let full = use_decl.path.join(".");
            if full == target_module || full.starts_with(&format!("{target_module}.")) {
                return (unit.file.clone(), use_decl.span);
            }
        }
        let span = unit
            .program
            .module
            .as_ref()
            .map(|m| m.span)
            .unwrap_or_else(Span::zero);
        (unit.file.clone(), span)
    } else {
        ("<workspace>".to_string(), Span::zero())
    }
}

// ============================================================================
// P-1 Zero-Overload Stage 1 CST -> HIR Bridge (ADR-072 / ADR-073)
// ============================================================================

/// Stage 1 P-1 zero-overload surface-to-HIR lowering summary output (ADR-072 / ADR-073).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1Stage1HirOutput {
    pub module_name: String,
    pub type_count: usize,
    pub fn_count: usize,
    pub unit_count: usize,
    pub port_count: usize,
    pub decide_count: usize,
    pub keyword_audit_ok: bool,
    pub diagnostics: Vec<String>,
    pub lowered_program: Option<crate::Program>,
}

/// Lowers P-1 zero-overload source directly into strongly typed `crate::Program` IR via
/// surface validation, `v27_unified_lexer`, `v27_unified_cst`, and
/// `v27_unified_direct_lower::lower_p1_source_direct` for consumption by Stage 3 THIR and downstream spine stages.
pub fn lower_p1_source_to_program(source: &str) -> Result<crate::Program, Vec<String>> {
    let normalized = pre_normalize_source(source);
    let mut diagnostics: Vec<String> = Vec::new();

    if let Err(surface_errs) =
        crate::v27_unified_cst::validate_p1_zero_overload_surface(&normalized)
    {
        diagnostics.extend(surface_errs);
    }

    match crate::v27_unified_direct_lower::lower_p1_source_direct(&normalized) {
        Ok(program) => {
            if diagnostics.is_empty() {
                Ok(program)
            } else {
                Err(diagnostics)
            }
        }
        Err(lower_errs) => {
            diagnostics.extend(lower_errs);
            Err(diagnostics)
        }
    }
}

/// Verifies that the P-1 22-keyword zero-overload tables (16 global + 4 contextual + 2 loop-domain) strictly match the classifier.
fn verify_p1_keyword_table_audit() -> bool {
    use crate::v27_unified_lexer::{
        P1_CONTEXTUAL_KEYWORDS, P1_GLOBAL_KEYWORDS, P1_LOOP_DOMAIN_KEYWORDS, P1KeywordClass,
        classify_p1_keyword,
    };

    P1_GLOBAL_KEYWORDS.len() == 16
        && P1_CONTEXTUAL_KEYWORDS.len() == 4
        && P1_LOOP_DOMAIN_KEYWORDS.len() == 2
        && P1_GLOBAL_KEYWORDS
            .iter()
            .all(|kw| classify_p1_keyword(kw) == P1KeywordClass::Global)
        && P1_CONTEXTUAL_KEYWORDS
            .iter()
            .all(|kw| classify_p1_keyword(kw) == P1KeywordClass::Contextual)
        && P1_LOOP_DOMAIN_KEYWORDS
            .iter()
            .all(|kw| classify_p1_keyword(kw) == P1KeywordClass::LoopDomain)
}

/// Bridges and lowers P-1 zero-overload source into a Single-Spine Stage 1 HIR summary:
/// 1. Pre-normalizes source text (strips UTF-8 BOM and normalizes line endings to LF);
/// 2. Calls `crate::v27_unified_cst::validate_p1_zero_overload_surface` to verify no semicolons,
///    no `@` attributes, no `/*` block comments, no `?.` optional chaining, and no legacy bloated top-level keywords;
/// 3. Calls `crate::v27_unified_lexer::lex` to scan the full token stream, collect lexical diagnostics,
///    and count top-level `type` / `fn` / `unit` / `port` / `decide` declarations.
pub fn lower_p1_source_to_stage1_hir(
    module_name: &str,
    source: &str,
) -> Result<P1Stage1HirOutput, Vec<String>> {
    use crate::v27_unified_lexer::TokenKind as P1TokenKind;

    let normalized = pre_normalize_source(source);
    let mut diagnostics: Vec<String> = Vec::new();

    if let Err(surface_errs) =
        crate::v27_unified_cst::validate_p1_zero_overload_surface(&normalized)
    {
        diagnostics.extend(surface_errs);
    }

    let lex_output = crate::v27_unified_lexer::lex(&normalized);
    for diag in &lex_output.diagnostics {
        diagnostics.push(format!(
            "{}:{}:{}: {}",
            diag.code, diag.span.line, diag.span.col, diag.message
        ));
    }

    let mut brace_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    let mut type_count: usize = 0;
    let mut fn_count: usize = 0;
    let mut unit_count: usize = 0;
    let mut port_count: usize = 0;
    let mut decide_count: usize = 0;

    let has_surface_semicolon = diagnostics
        .iter()
        .any(|d| d.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:"));

    for tok in &lex_output.tokens {
        match tok.kind {
            P1TokenKind::LBrace => {
                brace_depth = brace_depth.saturating_add(1);
            }
            P1TokenKind::RBrace => {
                brace_depth = brace_depth.saturating_sub(1);
            }
            P1TokenKind::LParen => {
                paren_depth = paren_depth.saturating_add(1);
            }
            P1TokenKind::RParen => {
                paren_depth = paren_depth.saturating_sub(1);
            }
            P1TokenKind::LBracket => {
                bracket_depth = bracket_depth.saturating_add(1);
            }
            P1TokenKind::RBracket => {
                bracket_depth = bracket_depth.saturating_sub(1);
            }
            P1TokenKind::Semicolon => {
                if !has_surface_semicolon {
                    diagnostics.push(format!(
                        "E-SYN-P1-FORBIDDEN-SEMICOLON:{}:{}: P-1 词法流禁止分号 `;`",
                        tok.span.line, tok.span.col
                    ));
                }
            }
            P1TokenKind::KwType
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 =>
            {
                type_count += 1;
            }
            P1TokenKind::KwFn
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 =>
            {
                fn_count += 1;
            }
            P1TokenKind::KwUnit
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 =>
            {
                unit_count += 1;
            }
            P1TokenKind::KwPort
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 =>
            {
                port_count += 1;
            }
            P1TokenKind::KwDecide
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 =>
            {
                decide_count += 1;
            }
            P1TokenKind::Ident
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 =>
            {
                match tok.lexeme.as_str() {
                    "type" => type_count += 1,
                    "fn" => fn_count += 1,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    if brace_depth != 0 || paren_depth != 0 || bracket_depth != 0 {
        diagnostics.push(format!(
            "E-SYN-P1-UNBALANCED-DELIMITER:0:0: P-1 词法流存在未闭合分隔符 (brace={brace_depth}, paren={paren_depth}, bracket={bracket_depth})"
        ));
    }

    let keyword_audit_ok = verify_p1_keyword_table_audit() && diagnostics.is_empty();

    if !diagnostics.is_empty() || !keyword_audit_ok {
        return Err(diagnostics);
    }

    // Invoke v27_unified_cst + v27_unified_direct_lower::lower_p1_source_direct to produce strongly typed Program IR.
    // Never swallow lowering errors with `.ok()`; preserve all diagnostics and propagate them upstream.
    let cst = crate::v27_unified_cst::parse(&lex_output.tokens);
    let lowered_program = match crate::v27_unified_direct_lower::lower_p1_source_direct(&normalized)
    {
        Ok(program) => {
            type_count = 0;
            fn_count = 0;
            unit_count = 0;
            port_count = 0;
            decide_count = 0;
            for item in &cst.items {
                match item {
                    crate::v27_unified_cst::CstItem::Type(_) => type_count += 1,
                    crate::v27_unified_cst::CstItem::Fn(_) => fn_count += 1,
                    crate::v27_unified_cst::CstItem::Unit(_) => unit_count += 1,
                    crate::v27_unified_cst::CstItem::Port(_) => port_count += 1,
                    crate::v27_unified_cst::CstItem::Decide(_) => decide_count += 1,
                    crate::v27_unified_cst::CstItem::Invariant(_)
                    | crate::v27_unified_cst::CstItem::TopBind(_) => {}
                }
            }
            Some(program)
        }
        Err(lower_errs) => {
            diagnostics.extend(lower_errs);
            return Err(diagnostics);
        }
    };

    Ok(P1Stage1HirOutput {
        module_name: module_name.to_string(),
        type_count,
        fn_count,
        unit_count,
        port_count,
        decide_count,
        keyword_audit_ok,
        diagnostics,
        lowered_program,
    })
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cross_module_linker::{
        ERR_PKG_CYCLE, ERR_PKG_PRIVATE_ACCESS, ERR_PKG_UNRESOLVED_MODULE,
        ERR_PKG_UNRESOLVED_SYMBOL,
    };

    #[test]
    fn test_single_file_lowering_success() {
        let files = vec![SourceFile {
            path: "src/vault.gift".to_string(),
            content: r#"
module finance.vault;

use std.collections;

type Account = { balance: Int, limit: Int };
type TxKind = Deposit | Withdraw;

design Vault {
    state balance: Int = 100;
    on Deposit(amt: Int) when amt > 0 {
        balance = balance + amt;
    }
    spec must balance >= 0;
}

pub fn net_amount(gross: Int, fee: Int) -> Int {
    gross -? fee
}
"#
            .to_string(),
        }];

        let ws = lower_sources_to_resolved(&files)
            .expect("valid single-file Gift program should resolve cleanly");

        assert_eq!(ws.topo_order, vec!["finance.vault".to_string()]);
        assert_eq!(ws.units.len(), 1);

        let unit = ws
            .units
            .get("finance.vault")
            .expect("module finance.vault should be indexed");
        assert_eq!(unit.file, "src/vault.gift");
        assert_eq!(unit.program.records.len(), 1);
        assert_eq!(unit.program.enums.len(), 1);
        assert_eq!(unit.program.designs.len(), 1);
        assert_eq!(unit.program.functions.len(), 1);

        assert!(
            ws.linked
                .resolved_table
                .contains_key(&("finance.vault".to_string(), "net_amount".to_string()))
        );
        assert!(
            ws.linked
                .resolved_table
                .contains_key(&("finance.vault".to_string(), "Vault".to_string()))
        );
    }

    #[test]
    fn test_multi_file_topological_linking() {
        let files = vec![
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module app.main;

use core.math.add_checked;
use core.ledger;

pub fn run() -> Int {
    let sum = add_checked(40, 2);
    apply_fee(sum, 2)
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/ledger.gift".to_string(),
                content: r#"
module core.ledger;

use core.math.add_checked;

pub type Entry = { amount: Int };

pub fn apply_fee(amount: Int, fee: Int) -> Int {
    add_checked(amount, -fee)
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/math.gift".to_string(),
                content: r#"
module core.math;

pub fn add_checked(a: Int, b: Int) -> Int {
    a +? b
}
"#
                .to_string(),
            },
        ];

        let ws = lower_sources_to_resolved(&files)
            .expect("acyclic multi-file workspace should link in topological order");

        assert_eq!(
            ws.topo_order,
            vec![
                "core.math".to_string(),
                "core.ledger".to_string(),
                "app.main".to_string(),
            ]
        );
        assert_eq!(ws.units.len(), 3);
        assert!(
            ws.linked
                .call_edges
                .contains(&("core.ledger".to_string(), "core.math::add_checked".to_string()))
        );
        assert!(
            ws.linked
                .call_edges
                .contains(&("app.main".to_string(), "core.math::add_checked".to_string()))
        );
        assert!(
            ws.linked
                .call_edges
                .contains(&("app.main".to_string(), "core.ledger::apply_fee".to_string()))
        );
    }

    #[test]
    fn test_syntax_error_recovery_multi_diagnostics() {
        let files = vec![SourceFile {
            path: "src/broken.gift".to_string(),
            content: r#"
module broken.sample

@pure
fn missing_body(x: Int) -> Int
"#
            .to_string(),
        }];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("malformed file must fail with multi-error diagnostics");

        assert!(
            errs.len() >= 2,
            "expected multiple recovered syntax diagnostics, got {}: {errs:?}",
            errs.len()
        );
        assert!(
            errs.iter().any(|d| d.code == "E-SYN-NO-AT-ATTR"),
            "expected E-SYN-NO-AT-ATTR in diagnostics: {errs:?}"
        );
        assert!(
            errs.iter()
                .all(|d| d.file == "src/broken.gift" && !d.fix_hint.is_empty() && d.witness.is_some()),
            "every diagnostic must carry file path, witness, and actionable fix_hint"
        );
    }

    #[test]
    fn test_cyclic_import_rejection() {
        let files = vec![
            SourceFile {
                path: "src/alpha.gift".to_string(),
                content: r#"
module pkg.alpha;

use pkg.beta.from_beta;

pub fn from_alpha() -> Int {
    from_beta()
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/beta.gift".to_string(),
                content: r#"
module pkg.beta;

use pkg.alpha.from_alpha;

pub fn from_beta() -> Int {
    from_alpha()
}
"#
                .to_string(),
            },
        ];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("cyclic imports between modules must be rejected");

        assert!(
            errs.iter().any(|d| d.code == ERR_PKG_CYCLE),
            "expected {ERR_PKG_CYCLE} diagnostic, got: {errs:?}"
        );
        let cycle_diag = errs
            .iter()
            .find(|d| d.code == ERR_PKG_CYCLE)
            .expect("cycle diagnostic present");
        assert_eq!(cycle_diag.stage, "stage1_link");
        assert!(cycle_diag.witness.is_some());
    }

    #[test]
    fn test_private_visibility_rejection() {
        let files = vec![
            SourceFile {
                path: "src/secret.gift".to_string(),
                content: r#"
module bank.secret;

pub fn public_api(x: Int) -> Int {
    internal_key(x)
}

fn internal_key(x: Int) -> Int {
    x + 1
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/caller.gift".to_string(),
                content: r#"
module app.caller;

use bank.secret.internal_key;

pub fn exploit() -> Int {
    internal_key(10)
}
"#
                .to_string(),
            },
        ];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("importing a private function must fail visibility check");

        assert!(
            errs.iter().any(|d| d.code == ERR_PKG_PRIVATE_ACCESS),
            "expected {ERR_PKG_PRIVATE_ACCESS} diagnostic, got: {errs:?}"
        );
    }

    #[test]
    fn test_unresolved_module_rejection() {
        let files = vec![SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module app.entry;

use missing.dep.helper;

pub fn main() -> Int {
    1
}
"#
            .to_string(),
        }];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("importing an absent module must fail with E-PKG-UNRESOLVED-MODULE");

        assert!(
            errs.iter().any(|d| d.code == ERR_PKG_UNRESOLVED_MODULE),
            "expected {ERR_PKG_UNRESOLVED_MODULE}, got: {errs:?}"
        );
    }

    #[test]
    fn test_duplicate_module_declaration_rejected() {
        let files = vec![
            SourceFile {
                path: "src/first.gift".to_string(),
                content: "module dup.mod; pub fn a() -> Int { 1 }".to_string(),
            },
            SourceFile {
                path: "src/second.gift".to_string(),
                content: "module dup.mod; pub fn b() -> Int { 2 }".to_string(),
            },
        ];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("duplicate module declarations must be rejected");

        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code, "E-PKG-DUPLICATE-MODULE");
        assert_eq!(errs[0].file, "src/second.gift");
    }

    #[test]
    fn test_proof_witness_and_fix_hint_for_at_attribute() {
        let files = vec![SourceFile {
            path: "src/at_attr.gift".to_string(),
            content: "\u{FEFF}module demo.attr;\r\n@pure\r\npub fn calc(x: Int) -> Int { x +? 1 }\r\n"
                .to_string(),
        }];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("@ attribute must be rejected with proof-level witness and fix hint");

        let at_diag = errs
            .iter()
            .find(|d| d.code == "E-SYN-NO-AT-ATTR")
            .expect("E-SYN-NO-AT-ATTR diagnostic must be emitted");

        let witness = at_diag
            .witness
            .as_deref()
            .expect("E-SYN-NO-AT-ATTR must carry witness");
        assert!(
            witness.contains("@pure"),
            "witness should capture offending `@pure` snippet, got: {witness}"
        );
        assert!(
            at_diag.derivation.len() >= 3,
            "derivation chain must include proof-level steps, got: {:?}",
            at_diag.derivation
        );
        assert!(
            at_diag.fix_hint.contains("zero-`@`"),
            "fix_hint must be specific to E-SYN-NO-AT-ATTR, got: {}",
            at_diag.fix_hint
        );
    }

    #[test]
    fn test_proof_witness_and_fix_hint_for_cyclic_imports() {
        let files = vec![
            SourceFile {
                path: "src/a.gift".to_string(),
                content: "module ring.a; use ring.b.fb; pub fn fa() -> Int { fb() }".to_string(),
            },
            SourceFile {
                path: "src/b.gift".to_string(),
                content: "module ring.b; use ring.c.fc; pub fn fb() -> Int { fc() }".to_string(),
            },
            SourceFile {
                path: "src/c.gift".to_string(),
                content: "module ring.c; use ring.a.fa; pub fn fc() -> Int { fa() }".to_string(),
            },
        ];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("3-module cycle must fail with exact cycle counterexample");

        let cycle_diag = errs
            .iter()
            .find(|d| d.code == ERR_PKG_CYCLE)
            .expect("E-PKG-CYCLE diagnostic must be emitted");
        let witness = cycle_diag
            .witness
            .as_deref()
            .expect("E-PKG-CYCLE must carry exact cycle path witness");
        assert!(
            witness.contains(" -> ")
                && witness.contains("ring.a")
                && witness.contains("ring.b")
                && witness.contains("ring.c"),
            "cycle witness must list full cycle path, got: {witness}"
        );
        assert!(
            cycle_diag
                .derivation
                .iter()
                .any(|step| step.contains("participating files:")),
            "derivation must list participating files, got: {:?}",
            cycle_diag.derivation
        );
        assert!(
            cycle_diag.fix_hint.contains("acyclic DAG"),
            "fix_hint must give cycle-breaking guidance, got: {}",
            cycle_diag.fix_hint
        );
    }

    #[test]
    fn test_proof_witness_and_fix_hint_for_unresolved_imports() {
        let files = vec![
            SourceFile {
                path: "src/provider.gift".to_string(),
                content: "module core.provider; pub fn real_fn() -> Int { 7 }".to_string(),
            },
            SourceFile {
                path: "src/consumer.gift".to_string(),
                content: r#"
module app.consumer;
use ghost.mod.missing;
use core.provider.nonexistent_fn;
pub fn run() -> Int { 1 }
"#
                .to_string(),
            },
        ];

        let errs = lower_sources_to_resolved(&files)
            .expect_err("unresolved module and unresolved symbol must both emit witnesses");

        let mod_diag = errs
            .iter()
            .find(|d| d.code == ERR_PKG_UNRESOLVED_MODULE)
            .expect("E-PKG-UNRESOLVED-MODULE must be emitted");
        let mod_witness = mod_diag
            .witness
            .as_deref()
            .expect("E-PKG-UNRESOLVED-MODULE must carry witness");
        assert!(
            mod_witness.contains("ghost.mod") && mod_witness.contains("core.provider"),
            "unresolved module witness must name missing and available modules, got: {mod_witness}"
        );
        assert!(
            mod_diag.fix_hint.contains("module ghost.mod;"),
            "fix_hint must be specific to missing module, got: {}",
            mod_diag.fix_hint
        );

        let sym_diag = errs
            .iter()
            .find(|d| d.code == ERR_PKG_UNRESOLVED_SYMBOL)
            .expect("E-PKG-UNRESOLVED-SYMBOL must be emitted");
        let sym_witness = sym_diag
            .witness
            .as_deref()
            .expect("E-PKG-UNRESOLVED-SYMBOL must carry witness");
        assert!(
            sym_witness.contains("core.provider::nonexistent_fn")
                && sym_witness.contains("real_fn"),
            "unresolved symbol witness must include candidate exports, got: {sym_witness}"
        );
        assert!(
            sym_diag.fix_hint.contains("core.provider::nonexistent_fn"),
            "fix_hint must reference the missing qualified symbol, got: {}",
            sym_diag.fix_hint
        );
    }

    #[test]
    fn test_multi_file_topological_order_symbol_inspection_and_visibility_audit() {
        let clean_files = vec![
            SourceFile {
                path: "src/top.gift".to_string(),
                content: r#"
module app.top;
use mid.service.compute;
pub fn entry() -> Int { compute(5) }
"#
                .to_string(),
            },
            SourceFile {
                path: "src/mid.gift".to_string(),
                content: r#"
module mid.service;
use base.ops.double;
pub fn compute(x: Int) -> Int { double(x) +? 1 }
"#
                .to_string(),
            },
            SourceFile {
                path: "src/base.gift".to_string(),
                content: r#"
module base.ops;
pub fn double(x: Int) -> Int { x +? x }
"#
                .to_string(),
            },
        ];

        let ws = lower_sources_with_visibility_audit(&clean_files)
            .expect("properly `pub`-exported DAG must pass strict visibility audit");
        assert_eq!(
            ws.topo_order,
            vec![
                "base.ops".to_string(),
                "mid.service".to_string(),
                "app.top".to_string(),
            ]
        );

        let table = inspect_workspace_symbol_table(&ws);
        assert_eq!(table.len(), 3);
        assert_eq!(table["base.ops"][0].name, "double");
        assert_eq!(table["base.ops"][0].file, "src/base.gift");
        assert_eq!(table["base.ops"][0].visibility, Visibility::Pub);

        // Under strict visibility audit, a module with zero `pub` keywords keeps
        // its functions strictly `Private` and rejects cross-module imports.
        let unexported_files = vec![
            SourceFile {
                path: "src/internal.gift".to_string(),
                content: "module core.internal; fn secret_step(x: Int) -> Int { x +? 1 }".to_string(),
            },
            SourceFile {
                path: "src/client.gift".to_string(),
                content: "module app.client; use core.internal.secret_step; pub fn go() -> Int { secret_step(2) }"
                    .to_string(),
            },
        ];

        let audit_errs = lower_sources_with_visibility_audit(&unexported_files)
            .expect_err("strict visibility audit must reject unannotated cross-module access");
        let priv_diag = audit_errs
            .iter()
            .find(|d| d.code == ERR_PKG_PRIVATE_ACCESS)
            .expect("E-PKG-PRIVATE-ACCESS must be emitted under strict audit");
        let priv_witness = priv_diag
            .witness
            .as_deref()
            .expect("E-PKG-PRIVATE-ACCESS must carry visibility counterexample witness");
        assert!(
            priv_witness.contains("core.internal::secret_step")
                && priv_witness.contains("src/internal.gift"),
            "visibility witness must identify symbol and defining file, got: {priv_witness}"
        );
        assert!(
            priv_diag.fix_hint.contains("`pub`"),
            "fix_hint must explain how to promote visibility, got: {}",
            priv_diag.fix_hint
        );
    }

    #[test]
    fn test_p1_stage1_hir_lowering_valid_program() {
        let src = r#"
// ADR-072 / ADR-073 valid P-1 source
unit USD
type Order(id: Int, amount: Int)
type Receipt(ok: Bool)

port Ledger {
    fn record(x: Int) -> Bool
}

fn settle(o: Order) -> Int {
    bind next = o.amount + 1
    when next > 0 {
        next
    } else {
        decide("reject")
    }
}

decide RiskPolicy {
    when true {
        true
    } else {
        false
    }
}
"#;
        let out = lower_p1_source_to_stage1_hir("finance.p1_ledger", src)
            .expect("合法 P-1 程序应通过 Stage 1 CST->HIR 降级桥接");
        assert_eq!(out.module_name, "finance.p1_ledger");
        assert_eq!(out.type_count, 2);
        assert_eq!(out.fn_count, 1);
        assert_eq!(out.unit_count, 1);
        assert_eq!(out.port_count, 1);
        assert_eq!(out.decide_count, 1);
        assert!(out.keyword_audit_ok);
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn test_p1_stage1_hir_rejects_semicolon_and_at_attr() {
        let with_semicolon = "fn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        let semi_errs = lower_p1_source_to_stage1_hir("bad.semi", with_semicolon)
            .expect_err("P-1 Stage 1 必须拦截非法分号 `;`");
        assert!(
            semi_errs
                .iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:")),
            "应包含分号违规诊断: {semi_errs:?}"
        );

        let with_at = "@pure\nfn bad_attr() -> Int {\n    1\n}\n";
        let at_errs = lower_p1_source_to_stage1_hir("bad.attr", with_at)
            .expect_err("P-1 Stage 1 必须拦截非法 `@` 属性");
        assert!(
            at_errs
                .iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-ATTR:")),
            "应包含 P-1 `@` 表层违规诊断: {at_errs:?}"
        );
        assert!(
            at_errs
                .iter()
                .any(|e| e.starts_with("E-SYN-NO-AT-ATTR:")),
            "应包含词法层 `@` 拦截诊断: {at_errs:?}"
        );

        let with_legacy = "pub fn legacy() -> Int {\n    1\n}\n";
        let legacy_errs = lower_p1_source_to_stage1_hir("bad.legacy", with_legacy)
            .expect_err("P-1 Stage 1 必须拦截遗留顶层关键字");
        assert!(
            legacy_errs
                .iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-LEGACY-DECL:")),
            "应包含遗留顶层关键字违规诊断: {legacy_errs:?}"
        );
    }

    #[test]
    fn test_p1_stage1_hir_populates_real_lowered_program_and_direct_api() {
        let src = r#"
unit USD
type Order { id: Int, amount: Int }
type Status = Pending | Settled
port audit_log(msg: Str) -> Unit
fn settle(o: Order) -> Int ! audit_log {
    bind next = o.amount + 1
    next
}
decide add_one(x: Int) -> Int {
    x + 1
}
always non_negative {
    1 >= 0
}
"#;
        let out = lower_p1_source_to_stage1_hir("finance.p1_direct", src)
            .expect("标准 P-1 源码应通过 Stage 1 CST->Program 强类型降级");
        assert_eq!(out.type_count, 2);
        assert_eq!(out.fn_count, 1);
        assert_eq!(out.unit_count, 1);
        assert_eq!(out.port_count, 1);
        assert_eq!(out.decide_count, 1);
        let prog = out
            .lowered_program
            .as_ref()
            .expect("lowered_program 必须填充真实 Program IR");
        assert_eq!(prog.records.len(), 2);
        assert_eq!(prog.enums.len(), 1);
        assert_eq!(prog.effects.len(), 1);
        assert_eq!(prog.functions.len(), 2);
        assert_eq!(prog.designs.len(), 1);

        let direct = lower_p1_source_to_program(src)
            .expect("lower_p1_source_to_program 应返回强类型 Program");
        assert_eq!(&direct, prog);

        let err = lower_p1_source_to_program("fn bad() -> Int {
    bind x = 1;
    x
}
")
            .expect_err("lower_p1_source_to_program 必须拦截非法分号");
        assert!(
            err.iter().any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:")),
            "expected semicolon diagnostic, got: {err:?}"
        );
    }

    #[test]
    fn test_p1_stage1_hir_propagates_direct_lowering_errors() {
        let malformed = "fn broken( -> Int {
    1
}
";
        let errs = lower_p1_source_to_stage1_hir("bad.direct_lower", malformed)
            .expect_err("Stage 1 HIR must propagate lower_p1_source_direct errors instead of swallowing them");
        assert!(
            !errs.is_empty(),
            "expected non-empty diagnostics propagated from lower_p1_source_direct"
        );
    }
}
