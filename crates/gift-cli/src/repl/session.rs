//! @spec(SPEC-M7)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Incremental `ReplSession` engine with atomic checkpoint rollback, shared
//! `IncrementalDb` (`GFI1` early-cutoff), unified [`CliDiagnosticEntry`] /
//! [`DiagnosticSpan`] reporting, `GFTSPAN2` source-map queries, declaration
//! redefinition shadowing, Stage 6B VM cell evaluation, and built-in
//! meta-commands (`:type`, `:effects`, `:verify`, `:ast`, `:ir`, `:rust0`,
//! `:spans`, `:fuel`, `:seed`, `:load`, `:save`, `:reset`, `:help`, `:quit`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use gift_cli::cli_envelope::{CliDiagnosticEntry, DiagnosticSpan};
use gift_v1_frontend::Span as FrontendSpan;
use gift_v1_frontend::salsa_incremental_engine::{IncrementalDb, IncrementalStats};
use gift_v1_frontend::spine_driver::{
    SpineP1CheckedProgram, SpinePipelineConfig, spine_p1_build_source,
};
use gift_v1_frontend::spine_stage6_vm::{
    compile_program_to_vm_with_effects, run_program_on_vm_with_effects,
};
use gift_v1_frontend::unified_cst;
use gift_v1_frontend::unified_lexer::lex_strict_p1;
use gift_v1_frontend::vm_full_compiler::{EffectHandlerTable, VmVal};
use gift_v1_frontend::wire_contracts::{
    GftSpanTable, SpanWireDiagnostic, SpanWireFormat, WireError, decode_gftspan,
};

/// Default deterministic VM fuel budget per cell.
pub const DEFAULT_REPL_FUEL: u64 = 100_000;

/// Default deterministic PRNG seed for REPL sessions.
pub const DEFAULT_REPL_SEED: u64 = 0x5EED_0001;

const REPL_VIRTUAL_FILE: &str = "<repl>";
const MAX_REPL_SPANS_BYTES: u64 = 16 * 1024 * 1024;

const ERR_E_REPL_META_SYNTAX: &str = "E-REPL-META-SYNTAX";
const ERR_E_REPL_UNKNOWN_CMD: &str = "E-REPL-UNKNOWN-CMD";
const ERR_E_REPL_INVALID_ARG: &str = "E-REPL-INVALID-ARG";
const ERR_E_REPL_IO: &str = "E-REPL-IO";
const ERR_E_REPL_UNIT_NOT_FOUND: &str = "E-REPL-UNIT-NOT-FOUND";
const ERR_E_REPL_VM: &str = "E-REPL-VM";
const ERR_E_REPL_SPAN_NOT_FOUND: &str = "E-REPL-SPAN-NOT-FOUND";

const REPL_HELP_TEXT: &str = "\
Gift Interactive REPL Meta-Commands:
  :type <expr>       Inspect inferred type or declared signature of an expression
  :effects <expr>    Inspect required effect row of an expression
  :verify <unit>     Verify a declared unit/type/fn with Wall 2 SMT portfolio
  :ast <expr>        Print parsed P-1 CST subtree for an expression or declaration
  :ir <expr>         Print Stage 4 MIR/M0-ANF summary and lowered VM bytecode ops
  :rust0 <expr>      Emit polished #![forbid(unsafe_code)] Rust-0 for an expression
  :spans <symbol>    Query loaded GFTSPAN2 source map for a symbol definition span
  :fuel <N>          Set VM execution fuel budget (positive integer)
  :seed <S>          Set deterministic PRNG seed (decimal or 0x hex)
  :load <file.gift>  Atomically load and check a .gift file into the session
  :save <file.gift>  Save committed session imports, declarations, and bindings
  :reset             Clear all session imports, declarations, and bindings
  :help              Show this command reference
  :quit              Exit the REPL session";

/// Canonical top-level declaration kind for deterministic redefinition shadowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeclKind {
    Type,
    Unit,
    Fn,
    Port,
    Decide,
    Invariant,
}

/// Unique key identifying a top-level declaration in a [`ReplSession`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclKey {
    pub kind: DeclKind,
    pub name: String,
}

/// Structured output returned by [`ReplSession::eval_input`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplOutput {
    /// Evaluated cell or committed declaration/binding result.
    Value(String),
    /// Informational output from a meta-command (`:help`, `:type`, `:ir`, etc.).
    Info(String),
    /// One or more diagnostics; session state was atomically rolled back.
    Diagnostics(Vec<String>),
    /// User requested `:quit`.
    Exit,
}

/// Atomic state snapshot used to roll back failed cells without partial mutation.
#[derive(Debug, Clone)]
struct SessionCheckpoint {
    imports: BTreeSet<String>,
    decls: Vec<(DeclKey, String)>,
    decl_index: BTreeMap<DeclKey, usize>,
    bindings: Vec<(String, String)>,
    cell_seq: u64,
    incremental_db: IncrementalDb,
    last_incremental_stats: IncrementalStats,
}

/// Incremental Gift P-1 REPL session with atomic checkpoint rollback,
/// shared [`IncrementalDb`] (`GFI1` early-cutoff), structured [`DiagnosticSpan`]
/// diagnostics, and `GFTSPAN2` source-map queries.
#[derive(Debug, Clone)]
pub struct ReplSession {
    imports: BTreeSet<String>,
    decls: Vec<(DeclKey, String)>,
    decl_index: BTreeMap<DeclKey, usize>,
    bindings: Vec<(String, String)>,
    cell_seq: u64,
    fuel_budget: u64,
    rng_seed: u64,
    incremental_db: IncrementalDb,
    last_incremental_stats: IncrementalStats,
    last_diagnostics: Vec<CliDiagnosticEntry>,
    span_table: Option<GftSpanTable>,
    span_wire_format: Option<SpanWireFormat>,
    span_wire_diagnostics: Vec<SpanWireDiagnostic>,
}

impl Default for ReplSession {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplSession {
    /// Creates an empty REPL session with default fuel budget and deterministic seed.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(DEFAULT_REPL_FUEL, DEFAULT_REPL_SEED)
    }

    /// Creates an empty REPL session with explicit `fuel_budget` and `rng_seed`.
    #[must_use]
    pub fn with_config(fuel_budget: u64, rng_seed: u64) -> Self {
        Self {
            imports: BTreeSet::new(),
            decls: Vec::new(),
            decl_index: BTreeMap::new(),
            bindings: Vec::new(),
            cell_seq: 0,
            fuel_budget: fuel_budget.max(1),
            rng_seed,
            incremental_db: IncrementalDb::new(),
            last_incremental_stats: IncrementalStats::default(),
            last_diagnostics: Vec::new(),
            span_table: None,
            span_wire_format: None,
            span_wire_diagnostics: Vec::new(),
        }
    }

    /// Returns the number of committed cells evaluated so far.
    #[must_use]
    pub const fn cell_seq(&self) -> u64 {
        self.cell_seq
    }

    /// Returns the current VM fuel budget.
    #[must_use]
    pub const fn fuel_budget(&self) -> u64 {
        self.fuel_budget
    }

    /// Returns the current deterministic PRNG seed.
    #[must_use]
    pub const fn rng_seed(&self) -> u64 {
        self.rng_seed
    }

    /// Returns the number of committed top-level declarations.
    #[must_use]
    pub fn decl_count(&self) -> usize {
        self.decls.len()
    }

    /// Returns the number of committed `bind` imports.
    #[must_use]
    pub fn import_count(&self) -> usize {
        self.imports.len()
    }

    /// Returns the number of committed session value bindings.
    #[must_use]
    pub fn binding_count(&self) -> usize {
        self.bindings.len()
    }

    /// Returns the shared incremental compilation database backing this REPL session.
    #[must_use]
    pub fn incremental_db(&self) -> &IncrementalDb {
        &self.incremental_db
    }

    /// Returns the `GFI1` incremental statistics from the most recent committed cell.
    #[must_use]
    pub const fn last_incremental_stats(&self) -> IncrementalStats {
        self.last_incremental_stats
    }

    /// Returns the structured [`CliDiagnosticEntry`] items (with [`DiagnosticSpan`])
    /// produced by the most recent evaluation (empty when the last evaluation succeeded).
    #[must_use]
    pub fn last_diagnostics(&self) -> &[CliDiagnosticEntry] {
        &self.last_diagnostics
    }

    /// Loads a `GFTSPAN2` (primary) or legacy `GFTSPAN1` (compatibility) binary span table
    /// into this REPL session for source-map queries.
    pub fn load_gftspan_bytes(&mut self, bytes: &[u8]) -> Result<SpanWireFormat, WireError> {
        let decoded = decode_gftspan(bytes)?;
        self.span_wire_format = Some(decoded.format);
        self.span_wire_diagnostics = decoded.diagnostics;
        self.span_table = decoded.gftspan2;
        Ok(decoded.format)
    }

    /// Loads `target/gift_spans.bin` from an explicit filesystem path into this REPL session.
    pub fn load_spans_bin(&mut self, path: &Path) -> Result<SpanWireFormat, String> {
        let meta = fs::metadata(path).map_err(|err| {
            format!(
                "failed to stat GFTSPAN2 source map '{}': {err}",
                path.display()
            )
        })?;
        if meta.len() > MAX_REPL_SPANS_BYTES {
            return Err(format!(
                "GFTSPAN2 source map '{}' exceeds {MAX_REPL_SPANS_BYTES}-byte limit",
                path.display()
            ));
        }
        let bytes = fs::read(path).map_err(|err| {
            format!(
                "failed to read GFTSPAN2 source map '{}': {err}",
                path.display()
            )
        })?;
        self.load_gftspan_bytes(&bytes).map_err(|err| {
            format!(
                "failed to decode GFTSPAN2 source map '{}': {err}",
                path.display()
            )
        })
    }

    /// Prefers `workspace_root/target/gift_spans.bin` (`GFTSPAN2`) when present on disk,
    /// safely degrading (returning `false`) when the artifact is absent or corrupted.
    pub fn try_load_workspace_spans(&mut self, workspace_root: &Path) -> bool {
        let candidate = workspace_root.join("target").join("gift_spans.bin");
        candidate.is_file() && self.load_spans_bin(&candidate).is_ok()
    }

    /// Returns the loaded canonical `GFTSPAN2` span table, if available.
    #[must_use]
    pub fn span_table(&self) -> Option<&GftSpanTable> {
        self.span_table.as_ref()
    }

    /// Returns the wire format decoded from the active `gift_spans.bin` contract, if loaded.
    #[must_use]
    pub const fn span_wire_format(&self) -> Option<SpanWireFormat> {
        self.span_wire_format
    }

    /// Returns any observable deprecation diagnostics emitted when decoding a legacy `GFTSPAN1` contract.
    #[must_use]
    pub fn span_wire_diagnostics(&self) -> &[SpanWireDiagnostic] {
        &self.span_wire_diagnostics
    }

    /// Looks up a symbol definition in the loaded canonical `GFTSPAN2` table,
    /// returning a unified [`DiagnosticSpan`].
    #[must_use]
    pub fn lookup_gftspan2_symbol(&self, symbol: &str) -> Option<DiagnosticSpan> {
        let table = self.span_table.as_ref()?;
        let suffix = format!("::{symbol}");
        let sym_id = table
            .def_syms
            .iter()
            .position(|s| s == symbol || s.ends_with(&suffix))
            .and_then(|idx| u32::try_from(idx).ok())?;

        let entry = table
            .entries
            .iter()
            .find(|e| e.kind == 1 && e.def_sym_id == sym_id)
            .or_else(|| table.entries.iter().find(|e| e.def_sym_id == sym_id))?;

        let file = table
            .files
            .binary_search_by_key(&entry.file_id, |f| f.file_id)
            .ok()
            .and_then(|idx| table.files.get(idx))
            .or_else(|| table.files.iter().find(|f| f.file_id == entry.file_id))?;

        let byte_start = usize::try_from(entry.byte_start).unwrap_or(0);
        let byte_end = usize::try_from(entry.byte_end).unwrap_or(byte_start);
        let line = usize::try_from(entry.sugar_origin.max(1)).unwrap_or(1);
        let col = if entry.kind == 0 {
            usize::try_from(entry.pass_origin.max(1)).unwrap_or(1)
        } else {
            1
        };

        Some(DiagnosticSpan::new(
            file.path.clone(),
            byte_start,
            byte_end,
            line,
            col,
        ))
    }

    /// Renders the committed session imports, top-level declarations, and canonical
    /// top-level `bind <name> = <expr>` bindings as P-1 Gift source.
    #[must_use]
    pub fn render_session_source(&self) -> String {
        let mut out = String::new();
        for imp in &self.imports {
            let _ = writeln!(out, "{imp}");
        }
        if !self.imports.is_empty() && !self.decls.is_empty() {
            out.push('\n');
        }
        for (idx, (_, src)) in self.decls.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            out.push_str(src.trim());
            out.push('\n');
        }
        if !self.bindings.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            let _ = writeln!(out, "// repl:bindings");
            for (_, stmt) in &self.bindings {
                let _ = writeln!(out, "{}", stmt.trim());
            }
        }
        out
    }

    /// Evaluates a single complete REPL input (meta-command, import, declaration,
    /// local binding, or expression), rolling back atomically on any error.
    pub fn eval_input(&mut self, raw: &str) -> ReplOutput {
        self.last_diagnostics.clear();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return ReplOutput::Info(String::new());
        }
        if let Some(cmd_body) = trimmed.strip_prefix(':') {
            return self.eval_meta_command(cmd_body.trim());
        }

        let checkpoint = self.checkpoint();
        let outcome = self.eval_gift_cell(trimmed);
        if matches!(outcome, ReplOutput::Diagnostics(_)) {
            self.restore(checkpoint);
        } else {
            self.last_diagnostics.clear();
        }
        outcome
    }

    fn record_structured_diagnostics(&mut self, entries: Vec<CliDiagnosticEntry>) -> ReplOutput {
        let rendered: Vec<String> = entries
            .iter()
            .map(|entry| match &entry.span {
                Some(span) => format!(
                    "[{}] {} ({}:{}:{})",
                    entry.code, entry.message, span.file_id, span.line, span.col
                ),
                None => format!("[{}] {}", entry.code, entry.message),
            })
            .collect();
        self.last_diagnostics = entries;
        ReplOutput::Diagnostics(rendered)
    }

    fn record_single_diagnostic(
        &mut self,
        code: &str,
        message: String,
        file_label: &str,
        source: &str,
    ) -> ReplOutput {
        let span = DiagnosticSpan::from_byte_range(file_label, source, 0, source.len());
        let entry = CliDiagnosticEntry::new(code, "error", message.clone()).with_span(span);
        self.last_diagnostics = vec![entry];
        ReplOutput::Diagnostics(vec![format!("{code}: {message}")])
    }

    fn checkpoint(&self) -> SessionCheckpoint {
        SessionCheckpoint {
            imports: self.imports.clone(),
            decls: self.decls.clone(),
            decl_index: self.decl_index.clone(),
            bindings: self.bindings.clone(),
            cell_seq: self.cell_seq,
            incremental_db: self.incremental_db.clone(),
            last_incremental_stats: self.last_incremental_stats,
        }
    }

    fn restore(&mut self, cp: SessionCheckpoint) {
        self.imports = cp.imports;
        self.decls = cp.decls;
        self.decl_index = cp.decl_index;
        self.bindings = cp.bindings;
        self.cell_seq = cp.cell_seq;
        self.incremental_db = cp.incremental_db;
        self.last_incremental_stats = cp.last_incremental_stats;
    }

    fn sync_incremental_db(&mut self, file_key: &str, source: &str) {
        self.last_incremental_stats = self.incremental_db.set_file(file_key, source);
    }

    fn upsert_decl(&mut self, key: DeclKey, src: String) {
        if let Some(&idx) = self.decl_index.get(&key)
            && let Some(slot) = self.decls.get_mut(idx)
        {
            *slot = (key, src);
            return;
        }
        let idx = self.decls.len();
        self.decl_index.insert(key.clone(), idx);
        self.decls.push((key, src));
    }

    fn render_checkable_session(&self) -> String {
        if self.bindings.is_empty() {
            self.render_session_source()
        } else {
            self.assemble_with_eval_expr("0", None, "Int")
        }
    }

    fn assemble_with_eval_expr(
        &self,
        expr_or_stmt: &str,
        binding_name: Option<&str>,
        ret_ty: &str,
    ) -> String {
        let mut out = String::new();
        for imp in &self.imports {
            let _ = writeln!(out, "{imp}");
        }
        if !self.imports.is_empty() {
            out.push('\n');
        }
        for (_, src) in &self.decls {
            out.push_str(src.trim());
            out.push_str("\n\n");
        }
        let _ = writeln!(out, "fn repl_eval() -> {ret_ty} {{");
        for (_, stmt) in &self.bindings {
            let _ = writeln!(out, "  {}", stmt.trim());
        }
        if let Some(name) = binding_name {
            let _ = writeln!(out, "  {}", expr_or_stmt.trim());
            let _ = writeln!(out, "  {name}");
        } else {
            let _ = writeln!(out, "  {}", expr_or_stmt.trim());
        }
        let _ = writeln!(out, "}}");
        out
    }

    fn lookup_fn_signature(&self, fn_name: &str) -> Option<String> {
        let key = DeclKey {
            kind: DeclKind::Fn,
            name: fn_name.to_owned(),
        };
        let &idx = self.decl_index.get(&key)?;
        let (_, src) = self.decls.get(idx)?;
        extract_fn_signature(src)
    }

    fn lookup_fn_return_type(&self, fn_name: &str) -> Option<String> {
        let sig = self.lookup_fn_signature(fn_name)?;
        extract_return_type_from_sig(&sig)
    }

    fn infer_expr_return_type(&self, expr: &str, depth: usize) -> String {
        let trimmed = expr.trim();
        if depth > 8 || trimmed.is_empty() {
            return "Int".to_owned();
        }
        if trimmed == "true" || trimmed == "false" || trimmed.starts_with('!') {
            return "Bool".to_owned();
        }
        if is_quoted_string_literal(trimmed) {
            return "Text".to_owned();
        }
        if trimmed.starts_with("Ok(")
            || trimmed.starts_with("Outcome::Ok(")
            || trimmed.starts_with("Fail(")
            || trimmed.starts_with("Outcome::Fail(")
        {
            return "Outcome<Int, Text>".to_owned();
        }
        if has_top_level_bool_op(trimmed) {
            return "Bool".to_owned();
        }
        if let Some(callee) = extract_call_callee(trimmed)
            && let Some(ret_ty) = self.lookup_fn_return_type(callee)
        {
            return ret_ty;
        }
        if is_valid_ident(trimmed) {
            for (bname, bstmt) in self.bindings.iter().rev() {
                if bname == trimmed
                    && let Some(rhs) = extract_binding_rhs(bstmt)
                {
                    return self.infer_expr_return_type(rhs, depth.saturating_add(1));
                }
            }
        }
        "Int".to_owned()
    }

    fn resolve_expr_and_check(
        &self,
        module_name: &str,
        expr_or_stmt: &str,
        binding_name: Option<&str>,
        expected_type: Option<&str>,
    ) -> Result<(String, String, SpineP1CheckedProgram), Vec<CliDiagnosticEntry>> {
        let cfg = SpinePipelineConfig::default();
        if let Some(expected_type) = expected_type {
            let assembled = self.assemble_with_eval_expr(expr_or_stmt, binding_name, expected_type);
            let checked =
                SpineP1CheckedProgram::compile_source_structured(module_name, &assembled, &cfg)
                    .map_err(|diags| convert_frontend_diags(REPL_VIRTUAL_FILE, &assembled, diags))?;
            gift_v1_frontend::spine_stage3_thir::check_program_to_thir(checked.program()).map_err(
                |diags| {
                    diags
                        .into_iter()
                        .map(|diag| {
                            CliDiagnosticEntry::new("E-THIR-TYPE", "error", diag.to_string())
                                .with_span(DiagnosticSpan::from_byte_range(
                                    REPL_VIRTUAL_FILE,
                                    &assembled,
                                    0,
                                    0,
                                ))
                        })
                        .collect::<Vec<_>>()
                },
            )?;
            return Ok((expected_type.to_owned(), assembled, checked));
        }

        let type_probe = binding_name
            .and_then(|_| extract_binding_rhs(expr_or_stmt))
            .unwrap_or(expr_or_stmt);
        let inferred = self.infer_expr_return_type(type_probe, 0);

        let mut candidates: Vec<String> = Vec::with_capacity(5);
        candidates.push(inferred);
        for fallback in ["Int", "Bool", "Text", "Outcome<Int, Text>"] {
            if !candidates.iter().any(|c| c == fallback) {
                candidates.push(fallback.to_owned());
            }
        }

        let mut first_err: Option<Vec<CliDiagnosticEntry>> = None;
        for ret_ty in candidates {
            let assembled = self.assemble_with_eval_expr(expr_or_stmt, binding_name, &ret_ty);
            match SpineP1CheckedProgram::compile_source_structured(module_name, &assembled, &cfg) {
                Ok(checked) => return Ok((ret_ty, assembled, checked)),
                Err(errs) => {
                    if first_err.is_none() {
                        first_err =
                            Some(convert_frontend_diags(REPL_VIRTUAL_FILE, &assembled, errs));
                    }
                }
            }
        }

        Err(first_err.unwrap_or_else(|| {
            vec![
                CliDiagnosticEntry::new(
                    ERR_E_REPL_VM,
                    "error",
                    "failed to type-check expression",
                )
                .with_span(DiagnosticSpan::from_byte_range(
                    REPL_VIRTUAL_FILE,
                    expr_or_stmt,
                    0,
                    expr_or_stmt.len(),
                )),
            ]
        }))
    }

    fn eval_gift_cell(&mut self, trimmed: &str) -> ReplOutput {
        // 1. Module import: `bind std.decimal.Decimal` (no top-level `=` sign).
        if is_import_line(trimmed) {
            self.imports.insert(trimmed.to_owned());
            let assembled = self.render_checkable_session();
            if let Err(errs) =
                SpineP1CheckedProgram::check_source_structured("repl_import", &assembled)
            {
                let structured = convert_frontend_diags(REPL_VIRTUAL_FILE, &assembled, errs);
                return self.record_structured_diagnostics(structured);
            }
            self.sync_incremental_db(REPL_VIRTUAL_FILE, &assembled);
            self.cell_seq = self.cell_seq.saturating_add(1);
            return ReplOutput::Value(format!("imported `{trimmed}`"));
        }

        // 2. Top-level declaration (`type`, `unit`, `fn`, `port`, `decide`, `always`/`keep`/`never`).
        if let Some(key) = classify_top_level_decl(trimmed) {
            let label = format!("{:?} `{}`", key.kind, key.name);
            self.upsert_decl(key, trimmed.to_owned());
            let assembled = self.render_checkable_session();
            if let Err(errs) =
                SpineP1CheckedProgram::check_source_structured("repl_decl", &assembled)
            {
                let structured = convert_frontend_diags(REPL_VIRTUAL_FILE, &assembled, errs);
                return self.record_structured_diagnostics(structured);
            }
            self.sync_incremental_db(REPL_VIRTUAL_FILE, &assembled);
            self.cell_seq = self.cell_seq.saturating_add(1);
            return ReplOutput::Value(format!("defined {label}"));
        }

        // 3. Session binding (`bind name [: Type] = expr`) or standalone expression.
        let normalized_binding = normalize_local_binding(trimmed);
        let expected_type = annotated_local_binding(trimmed).map(|(_, ty, _)| ty);
        let binding_name = extract_local_binding_name(&normalized_binding);
        let cell_src = if binding_name.is_some() {
            normalized_binding.as_str()
        } else {
            trimmed
        };

        let (_, _, checked) = match self.resolve_expr_and_check(
            "repl_cell",
            cell_src,
            binding_name.as_deref(),
            expected_type,
        ) {
            Ok(res) => res,
            Err(errs) => return self.record_structured_diagnostics(errs),
        };

        let report = checked.report();
        let mut handlers = EffectHandlerTable::default();
        let vm_run = match run_program_on_vm_with_effects(
            checked.program(),
            "repl_eval",
            Some(self.fuel_budget),
            &mut handlers,
        ) {
            Ok(run) => run,
            Err(err) => {
                return self.record_single_diagnostic(
                    ERR_E_REPL_VM,
                    err.to_string(),
                    REPL_VIRTUAL_FILE,
                    trimmed,
                );
            }
        };

        let val_display = format_vm_value(&vm_run.value);
        let fuel_used = vm_run.fuel_used;

        if let Some(name) = binding_name {
            self.bindings.push((name.clone(), normalized_binding));
            let assembled = self.render_checkable_session();
            self.sync_incremental_db(REPL_VIRTUAL_FILE, &assembled);
            self.cell_seq = self.cell_seq.saturating_add(1);
            return ReplOutput::Value(format!(
                "bound `{name}` = {val_display} (cell #{}, fuel_used={fuel_used}, fuel_budget={}, stack={}B)",
                self.cell_seq, self.fuel_budget, report.mir_stack_bytes
            ));
        }

        self.cell_seq = self.cell_seq.saturating_add(1);
        let mut msg = format!(
            "=> {val_display} (cell #{}, fuel_used={fuel_used}, fuel_budget={}, stack={}B, wall2={})",
            self.cell_seq, self.fuel_budget, report.mir_stack_bytes, report.wall2_tag
        );
        if !vm_run.stdout_lines.is_empty() {
            let _ = write!(msg, "\n{}", vm_run.stdout_lines.join("\n"));
        }
        ReplOutput::Value(msg)
    }

    fn eval_meta_command(&mut self, cmd_body: &str) -> ReplOutput {
        let (cmd, arg) = match cmd_body.split_once(char::is_whitespace) {
            Some((c, rest)) => (c.trim(), rest.trim()),
            None => (cmd_body.trim(), ""),
        };

        match cmd {
            "help" | "h" => ReplOutput::Info(REPL_HELP_TEXT.to_owned()),
            "quit" | "q" | "exit" => ReplOutput::Exit,
            "reset" => {
                self.imports.clear();
                self.decls.clear();
                self.decl_index.clear();
                self.bindings.clear();
                self.cell_seq = 0;
                self.incremental_db = IncrementalDb::new();
                self.last_incremental_stats = IncrementalStats::default();
                self.last_diagnostics.clear();
                ReplOutput::Info("session state reset (fuel and seed preserved)".to_owned())
            }
            "fuel" => self.cmd_set_fuel(arg),
            "seed" => self.cmd_set_seed(arg),
            "type" => self.cmd_inspect_type(arg),
            "effects" => self.cmd_inspect_effects(arg),
            "verify" => self.cmd_verify_unit(arg),
            "ast" => self.cmd_inspect_ast(arg),
            "ir" => self.cmd_inspect_ir(arg),
            "rust0" => self.cmd_emit_rust0(arg),
            "spans" => self.cmd_query_spans(arg),
            "load" => self.cmd_load_file(arg),
            "save" => self.cmd_save_file(arg),
            "" => self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "empty meta-command (try `:help`)".to_owned(),
                REPL_VIRTUAL_FILE,
                ":",
            ),
            other => self.record_single_diagnostic(
                ERR_E_REPL_UNKNOWN_CMD,
                format!("unknown meta-command `:{other}` (try `:help`)"),
                REPL_VIRTUAL_FILE,
                cmd_body,
            ),
        }
    }

    fn cmd_set_fuel(&mut self, arg: &str) -> ReplOutput {
        if arg.is_empty() {
            return ReplOutput::Info(format!("fuel = {}", self.fuel_budget));
        }
        match arg.parse::<u64>() {
            Ok(n) if n >= 1 => {
                self.fuel_budget = n;
                ReplOutput::Info(format!("fuel budget set to {n}"))
            }
            _ => self.record_single_diagnostic(
                ERR_E_REPL_INVALID_ARG,
                format!("`:fuel` requires a positive integer, got `{arg}`"),
                REPL_VIRTUAL_FILE,
                arg,
            ),
        }
    }

    fn cmd_set_seed(&mut self, arg: &str) -> ReplOutput {
        if arg.is_empty() {
            return ReplOutput::Info(format!(
                "seed = 0x{:016x} ({})",
                self.rng_seed, self.rng_seed
            ));
        }
        let parsed = if let Some(hex) = arg.strip_prefix("0x").or_else(|| arg.strip_prefix("0X")) {
            u64::from_str_radix(hex, 16)
        } else {
            arg.parse::<u64>()
        };
        match parsed {
            Ok(s) => {
                self.rng_seed = s;
                ReplOutput::Info(format!("seed set to 0x{s:016x} ({s})"))
            }
            Err(_) => self.record_single_diagnostic(
                ERR_E_REPL_INVALID_ARG,
                format!("`:seed` requires a u64 (decimal or 0x hex), got `{arg}`"),
                REPL_VIRTUAL_FILE,
                arg,
            ),
        }
    }

    fn cmd_inspect_type(&mut self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "usage `:type <expr>`".to_owned(),
                REPL_VIRTUAL_FILE,
                ":type",
            );
        }
        if is_valid_ident(expr)
            && let Some(sig) = self.lookup_fn_signature(expr)
        {
            return ReplOutput::Info(format!("{expr} : {sig}"));
        }
        match self.resolve_expr_and_check("repl_type", expr, None, None) {
            Ok((resolved_ty, _, checked)) => {
                let report = checked.report();
                ReplOutput::Info(format!(
                    "{expr} : {resolved_ty} (hir_types={}, hir_fns={}, nll_clean={}, maranget_exhaustive={})",
                    report.hir_types,
                    report.hir_fns,
                    report.nll_borrow_clean,
                    report.maranget_exhaustive
                ))
            }
            Err(errs) => self.record_structured_diagnostics(errs),
        }
    }

    fn cmd_inspect_effects(&mut self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "usage `:effects <expr>`".to_owned(),
                REPL_VIRTUAL_FILE,
                ":effects",
            );
        }
        match self.resolve_expr_and_check("repl_effects", expr, None, None) {
            Ok((_, _, checked)) => {
                let report = checked.report();
                let zone_label = if report.system_spec_summary.zone_a_pure_core {
                    "Pure (Zone A)"
                } else {
                    "Effectful (Zone B/C)"
                };
                ReplOutput::Info(format!(
                    "effects for `{expr}`: {zone_label} (ports={}, wall2={})",
                    report.system_spec_summary.zone_b_port_count, report.wall2_tag
                ))
            }
            Err(errs) => self.record_structured_diagnostics(errs),
        }
    }

    fn cmd_verify_unit(&mut self, target: &str) -> ReplOutput {
        if target.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "usage `:verify <unit>`".to_owned(),
                REPL_VIRTUAL_FILE,
                ":verify",
            );
        }
        let exists = self.decls.iter().any(|(k, _)| k.name == target);
        if !exists {
            return self.record_single_diagnostic(
                ERR_E_REPL_UNIT_NOT_FOUND,
                format!("no committed declaration named `{target}` in session"),
                REPL_VIRTUAL_FILE,
                target,
            );
        }
        let assembled = self.render_checkable_session();
        match SpineP1CheckedProgram::check_source_structured("repl_verify", &assembled) {
            Ok(report) => ReplOutput::Info(format!(
                "verified `{target}`: wall2={}, erased_checks={}, stack={}B, nll_clean={}, maranget_exhaustive={}",
                report.wall2_tag,
                report.proof_erased_checks,
                report.mir_stack_bytes,
                report.nll_borrow_clean,
                report.maranget_exhaustive
            )),
            Err(errs) => {
                let structured = convert_frontend_diags(REPL_VIRTUAL_FILE, &assembled, errs);
                self.record_structured_diagnostics(structured)
            }
        }
    }

    fn cmd_inspect_ast(&mut self, snippet: &str) -> ReplOutput {
        if snippet.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "usage `:ast <expr>`".to_owned(),
                REPL_VIRTUAL_FILE,
                ":ast",
            );
        }
        let normalized_binding = normalize_local_binding(snippet);
        let source = if classify_top_level_decl(snippet).is_some() || is_import_line(snippet) {
            snippet.to_owned()
        } else if extract_local_binding_name(&normalized_binding).is_some() {
            normalized_binding
        } else {
            let ret_ty = self.infer_expr_return_type(snippet, 0);
            format!("fn repl_ast() -> {ret_ty} {{\n  {snippet}\n}}\n")
        };
        let lexed = lex_strict_p1(&source);
        if !lexed.diagnostics.is_empty() {
            let structured: Vec<CliDiagnosticEntry> = lexed
                .diagnostics
                .iter()
                .map(|d| {
                    let start = usize::try_from(d.span.start).unwrap_or(0);
                    let end = usize::try_from(d.span.end).unwrap_or(start);
                    CliDiagnosticEntry::new(d.code, "error", d.message.clone()).with_span(
                        DiagnosticSpan::from_byte_range(REPL_VIRTUAL_FILE, &source, start, end),
                    )
                })
                .collect();
            return self.record_structured_diagnostics(structured);
        }
        let cst = unified_cst::parse(&lexed.tokens);
        if !cst.diagnostics.is_empty() {
            let structured: Vec<CliDiagnosticEntry> = cst
                .diagnostics
                .iter()
                .map(|d| {
                    let start = usize::try_from(d.span.start).unwrap_or(0);
                    let end = usize::try_from(d.span.end).unwrap_or(start);
                    CliDiagnosticEntry::new(d.code, "error", d.message.clone()).with_span(
                        DiagnosticSpan::from_byte_range(REPL_VIRTUAL_FILE, &source, start, end),
                    )
                })
                .collect();
            return self.record_structured_diagnostics(structured);
        }
        ReplOutput::Info(format!("{:#?}", cst.items))
    }

    fn cmd_inspect_ir(&mut self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "usage `:ir <expr>`".to_owned(),
                REPL_VIRTUAL_FILE,
                ":ir",
            );
        }
        let (resolved_ty, _, checked) =
            match self.resolve_expr_and_check("repl_ir", expr, None, None) {
                Ok(res) => res,
                Err(errs) => return self.record_structured_diagnostics(errs),
            };
        let report = checked.report();

        let mut out = format!(
            "MIR/M0-ANF summary for `{expr}` : {resolved_ty} (stack={}B, sccp_folded={}, gvn_elim={}, licm_hoisted={}, dce_removed={}, fused_iters={})",
            report.mir_stack_bytes,
            report.mir_opt_folded_constants,
            report.mir_opt_gvn_eliminated,
            report.mir_opt_hoisted_invariants,
            report.mir_opt_dce_removed,
            report.fused_iter_pipelines
        );

        let vm_prog = match compile_program_to_vm_with_effects(checked.program(), "repl_eval") {
            Ok(program) => program,
            Err(err) => {
                return self.record_single_diagnostic(
                    ERR_E_REPL_VM,
                    err.to_string(),
                    REPL_VIRTUAL_FILE,
                    expr,
                );
            }
        };
        let _ = write!(
            out,
            "\nStage 6B P-1 VM bytecode (ops={}, locals={}, wcf_upper={}):",
            vm_prog.ops.len(),
            vm_prog.num_locals,
            vm_prog.wcf_upper
        );
        for (idx, op) in vm_prog.ops.iter().enumerate() {
            let _ = write!(out, "\n  {idx:04}: {op:?}");
        }

        ReplOutput::Info(out)
    }

    fn cmd_emit_rust0(&mut self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "usage `:rust0 <expr>`".to_owned(),
                REPL_VIRTUAL_FILE,
                ":rust0",
            );
        }
        let (_, assembled, _) = match self.resolve_expr_and_check("repl_rust0", expr, None, None) {
            Ok(res) => res,
            Err(errs) => return self.record_structured_diagnostics(errs),
        };
        match spine_p1_build_source("repl_rust0", &assembled) {
            Ok((_report, rust0_src)) => ReplOutput::Info(rust0_src),
            Err(errs) => {
                let structured: Vec<CliDiagnosticEntry> = errs
                    .into_iter()
                    .map(|msg| {
                        CliDiagnosticEntry::new(ERR_E_REPL_VM, "error", msg).with_span(
                            DiagnosticSpan::from_byte_range(REPL_VIRTUAL_FILE, &assembled, 0, 0),
                        )
                    })
                    .collect();
                self.record_structured_diagnostics(structured)
            }
        }
    }

    fn cmd_query_spans(&mut self, symbol: &str) -> ReplOutput {
        if symbol.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_META_SYNTAX,
                "usage `:spans <symbol>`".to_owned(),
                REPL_VIRTUAL_FILE,
                ":spans",
            );
        }
        if let Some(span) = self.lookup_gftspan2_symbol(symbol) {
            return ReplOutput::Info(format!(
                "{symbol} -> {}:{}:{} [{}..{}] (GFTSPAN2)",
                span.file_id, span.line, span.col, span.byte_start, span.byte_end
            ));
        }
        self.record_single_diagnostic(
            ERR_E_REPL_SPAN_NOT_FOUND,
            format!("no GFTSPAN2 definition found for `{symbol}`"),
            REPL_VIRTUAL_FILE,
            symbol,
        )
    }

    fn cmd_load_file(&mut self, raw_path: &str) -> ReplOutput {
        if let Err(err) = validate_io_path(raw_path) {
            return self.record_single_diagnostic(ERR_E_REPL_IO, err, raw_path, "");
        }
        let content = match fs::read_to_string(Path::new(raw_path)) {
            Ok(s) => s,
            Err(e) => {
                return self.record_single_diagnostic(
                    ERR_E_REPL_IO,
                    format!("failed to read `{raw_path}`: {e}"),
                    raw_path,
                    "",
                );
            }
        };

        let checkpoint = self.checkpoint();
        let items = split_top_level_items(&content);
        if items.is_empty() {
            return self.record_single_diagnostic(
                ERR_E_REPL_IO,
                format!("`{raw_path}` contains no top-level Gift items"),
                raw_path,
                &content,
            );
        }

        let mut bindings_to_load = Vec::new();
        for item in &items {
            if is_import_line(item) {
                self.imports.insert(item.clone());
            } else {
                let normalized_binding = normalize_local_binding(item);
                if let Some(name) = extract_local_binding_name(&normalized_binding) {
                    let expected_type = annotated_local_binding(item).map(|(_, ty, _)| ty);
                    bindings_to_load.push((name, normalized_binding, expected_type));
                } else if let Some(key) = classify_top_level_decl(item) {
                    self.upsert_decl(key, item.clone());
                } else {
                    self.restore(checkpoint);
                    return self.record_single_diagnostic(
                        ERR_E_REPL_IO,
                        format!("unsupported top-level item in `{raw_path}`"),
                        raw_path,
                        item,
                    );
                }
            }
        }

        for (name, binding, expected_type) in bindings_to_load {
            if expected_type.is_some()
                && let Err(errs) =
                    self.resolve_expr_and_check("repl_load", &binding, Some(&name), expected_type)
            {
                self.restore(checkpoint);
                return self.record_structured_diagnostics(errs);
            }
            self.bindings.push((name, binding));
        }

        let assembled = self.render_checkable_session();
        if let Err(errs) = SpineP1CheckedProgram::check_source_structured("repl_load", &assembled) {
            self.restore(checkpoint);
            let structured = convert_frontend_diags(raw_path, &assembled, errs);
            return self.record_structured_diagnostics(structured);
        }

        self.sync_incremental_db(raw_path, &content);
        self.sync_incremental_db(REPL_VIRTUAL_FILE, &assembled);
        self.cell_seq = self.cell_seq.saturating_add(1);
        ReplOutput::Info(format!("loaded {} item(s) from `{raw_path}`", items.len()))
    }

    fn cmd_save_file(&mut self, raw_path: &str) -> ReplOutput {
        if let Err(err) = validate_io_path(raw_path) {
            return self.record_single_diagnostic(ERR_E_REPL_IO, err, raw_path, "");
        }
        let source = self.render_session_source();
        match fs::write(Path::new(raw_path), source.as_bytes()) {
            Ok(()) => ReplOutput::Info(format!("saved {} byte(s) to `{raw_path}`", source.len())),
            Err(e) => self.record_single_diagnostic(
                ERR_E_REPL_IO,
                format!("failed to write `{raw_path}`: {e}"),
                raw_path,
                "",
            ),
        }
    }
}

fn diagnostic_span_from_frontend(
    file_label: &str,
    src: &str,
    span: FrontendSpan,
) -> DiagnosticSpan {
    if span.end > span.start {
        return DiagnosticSpan::from_byte_range(file_label, src, span.start, span.end);
    }
    if span.line > 0 && span.col > 0 {
        let mut line_start_byte: usize = 0;
        for (idx, raw_line) in src.split_inclusive('\n').enumerate() {
            if idx.saturating_add(1) == span.line {
                let trimmed = raw_line.trim_end_matches(['\r', '\n']);
                let mut rel_start = trimmed.len();
                let mut seen_chars: usize = 0;
                for (byte_pos, _) in trimmed.char_indices() {
                    seen_chars = seen_chars.saturating_add(1);
                    if seen_chars == span.col {
                        rel_start = byte_pos;
                        break;
                    }
                }
                let rel_end = trimmed.trim_end().len().max(rel_start);
                return DiagnosticSpan::new(
                    file_label,
                    line_start_byte.saturating_add(rel_start),
                    line_start_byte.saturating_add(rel_end),
                    span.line,
                    span.col,
                );
            }
            line_start_byte = line_start_byte.saturating_add(raw_line.len());
        }
        return DiagnosticSpan::new(file_label, 0, 0, span.line, span.col);
    }
    DiagnosticSpan::from_byte_range(file_label, src, 0, 0)
}

fn convert_frontend_diags(
    file_label: &str,
    source: &str,
    diags: Vec<gift_v1_frontend::FrontendDiag>,
) -> Vec<CliDiagnosticEntry> {
    diags
        .into_iter()
        .map(|d| {
            let span = diagnostic_span_from_frontend(file_label, source, d.span);
            CliDiagnosticEntry::new(d.code, "error", d.message).with_span(span)
        })
        .collect()
}
fn format_vm_value(val: &VmVal) -> String {
    match val {
        VmVal::Str(s) => format!("\"{s}\""),
        other => other.to_string(),
    }
}

/// Scans a balanced `<...>` generic type argument list starting at `lt_idx` in `src`.
///
/// Returns `Some(end_exclusive)` (the byte offset immediately after the matching `>`)
/// when `<...>` forms a valid generic argument list (such as `Outcome<Int, Text>` or
/// `BTreeMap<Text, Outcome<Int, Bool>>`), and `None` when `<` is a comparison
/// operator (such as `1 < 2`, `a < b`, or `x < 10 && y > 0`).
#[must_use]
pub fn scan_balanced_generic_args(src: &str, lt_idx: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    if bytes.get(lt_idx).copied() != Some(b'<') {
        return None;
    }

    // Generic arguments must be directly attached to an identifier (no whitespace before `<`).
    let prev_byte = lt_idx.checked_sub(1).and_then(|i| bytes.get(i)).copied()?;
    if !(prev_byte.is_ascii_alphanumeric() || prev_byte == b'_') {
        return None;
    }

    let next_after_lt = bytes.get(lt_idx.saturating_add(1)).copied();
    if matches!(next_after_lt, Some(b'=' | b'-' | b'<')) {
        return None;
    }

    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut has_non_ws = false;

    let mut idx = lt_idx;
    while let Some(&b) = bytes.get(idx) {
        match b {
            b'<' => {
                if bytes.get(idx + 1).copied() == Some(b'=') {
                    return None;
                }
                angle_depth = angle_depth.saturating_add(1);
            }
            b'>' => {
                if bytes.get(idx + 1).copied() == Some(b'=') {
                    return None;
                }
                angle_depth = angle_depth.saturating_sub(1);
                if angle_depth == 0 {
                    if !has_non_ws || paren_depth != 0 || bracket_depth != 0 {
                        return None;
                    }
                    return Some(idx.saturating_add(1));
                }
            }
            b'-' => {
                if bytes.get(idx + 1).copied() == Some(b'>') {
                    has_non_ws = true;
                    idx = idx.saturating_add(2);
                    continue;
                }
                return None;
            }
            b'(' => {
                has_non_ws = true;
                paren_depth = paren_depth.saturating_add(1);
            }
            b')' => {
                has_non_ws = true;
                if paren_depth == 0 {
                    return None;
                }
                paren_depth = paren_depth.saturating_sub(1);
            }
            b'[' => {
                has_non_ws = true;
                bracket_depth = bracket_depth.saturating_add(1);
            }
            b']' => {
                has_non_ws = true;
                if bracket_depth == 0 {
                    return None;
                }
                bracket_depth = bracket_depth.saturating_sub(1);
            }
            b' ' | b'\t' => {}
            c if c.is_ascii_alphanumeric() || matches!(c, b'_' | b',' | b'.' | b':') => {
                has_non_ws = true;
            }
            _ => return None,
        }
        idx = idx.saturating_add(1);
    }

    None
}

/// Finds the byte index of the first top-level single `=` (excluding `==`, `!=`, `<=`,
/// `>=`, `=>`) outside string literals, line comments, and balanced delimiters.
fn find_top_level_assign_eq(src: &str) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut idx = 0;

    while let Some(&b) = bytes.get(idx) {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            idx = idx.saturating_add(1);
            continue;
        }
        if b == b'/' && bytes.get(idx + 1).copied() == Some(b'/') {
            while let Some(&cb) = bytes.get(idx) {
                idx = idx.saturating_add(1);
                if cb == b'\n' {
                    break;
                }
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' | b'[' | b'{' => depth = depth.saturating_add(1),
            b')' | b']' | b'}' => depth = depth.saturating_sub(1).max(0),
            b'<' if depth == 0 => {
                if let Some(end) = scan_balanced_generic_args(src, idx) {
                    idx = end;
                    continue;
                }
            }
            b'=' => {
                let prev = idx.checked_sub(1).and_then(|p| bytes.get(p)).copied();
                let next = bytes.get(idx + 1).copied();
                let is_compound = matches!(prev, Some(b'!' | b'<' | b'>' | b'='))
                    || matches!(next, Some(b'=' | b'>'));
                if depth == 0 && !is_compound {
                    return Some(idx);
                }
            }
            _ => {}
        }
        idx = idx.saturating_add(1);
    }
    None
}

/// Finds the byte index of the first top-level `:` outside string literals, line
/// comments, and balanced `()`, `[]`, `{}`, `<...>` delimiters.
fn find_top_level_colon(src: &str) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut idx = 0;

    while let Some(&b) = bytes.get(idx) {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            idx = idx.saturating_add(1);
            continue;
        }
        if b == b'/' && bytes.get(idx + 1).copied() == Some(b'/') {
            while let Some(&cb) = bytes.get(idx) {
                idx = idx.saturating_add(1);
                if cb == b'\n' {
                    break;
                }
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' | b'[' | b'{' => depth = depth.saturating_add(1),
            b')' | b']' | b'}' => depth = depth.saturating_sub(1).max(0),
            b'<' if depth == 0 => {
                if let Some(end) = scan_balanced_generic_args(src, idx) {
                    idx = end;
                    continue;
                }
            }
            b':' if depth == 0 => return Some(idx),
            _ => {}
        }
        idx = idx.saturating_add(1);
    }
    None
}

/// Delimiter-aware local binding normalizer that strips local type annotations
/// (e.g. `bind x: Int = 5` or `bind res: Outcome<Int, Text> = Ok(5)`) into
/// canonical inferred `bind <name> = <expr>` form while keeping string literals
/// and nested expressions completely intact.
#[must_use]
pub fn normalize_local_binding(stmt: &str) -> String {
    if let Some((name, _, rhs)) = annotated_local_binding(stmt) {
        return format!("bind {name} = {rhs}");
    }
    stmt.to_owned()
}

fn annotated_local_binding(stmt: &str) -> Option<(&str, &str, &str)> {
    let rest = stmt.trim().strip_prefix("bind")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let eq_idx = find_top_level_assign_eq(rest)?;
    let lhs = rest.get(..eq_idx)?;
    let rhs = rest.get(eq_idx.saturating_add(1)..)?.trim();
    let colon_idx = find_top_level_colon(lhs)?;
    let name = lhs.get(..colon_idx)?.trim();
    let ty = lhs.get(colon_idx.saturating_add(1)..)?.trim();
    (is_valid_ident(name) && !ty.is_empty()).then_some((name, ty, rhs))
}

fn extract_fn_signature(src: &str) -> Option<String> {
    let trimmed = src.trim();
    let header = match trimmed.split_once('{') {
        Some((before, _)) => before.trim(),
        None => trimmed,
    };
    let rest = header.strip_prefix("fn")?.trim_start();
    let paren_pos = rest.find('(')?;
    let sig_tail = rest.get(paren_pos..)?.trim();
    Some(format!("fn{sig_tail}"))
}

fn extract_return_type_from_sig(sig: &str) -> Option<String> {
    let (_, after_arrow) = sig.split_once("->")?;
    let trimmed = after_arrow.trim();
    let bytes = trimmed.as_bytes();
    let mut idx = 0;
    while let Some(&b) = bytes.get(idx) {
        if b == b'<'
            && let Some(end) = scan_balanced_generic_args(trimmed, idx)
        {
            idx = end;
            continue;
        }
        if b == b'!' || b == b'{' || b.is_ascii_whitespace() {
            break;
        }
        idx = idx.saturating_add(1);
    }
    let ty = trimmed.get(..idx)?.trim();
    if ty.is_empty() {
        None
    } else {
        Some(ty.to_owned())
    }
}

fn is_quoted_string_literal(s: &str) -> bool {
    if s.len() < 2 || !s.starts_with('"') || !s.ends_with('"') {
        return false;
    }
    let mut escaped = false;
    let mut closed_before_end = false;
    let mut chars = s.chars();
    let _ = chars.next();
    let inner_len = s.chars().count().saturating_sub(2);
    for (idx, ch) in chars.enumerate() {
        if idx >= inner_len {
            break;
        }
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            closed_before_end = true;
            break;
        }
    }
    !escaped && !closed_before_end
}

fn has_top_level_bool_op(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut idx = 0;

    while let Some(&b) = bytes.get(idx) {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            idx = idx.saturating_add(1);
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' | b'[' | b'{' => depth = depth.saturating_add(1),
            b')' | b']' | b'}' => depth = depth.saturating_sub(1).max(0),
            b'=' if depth == 0 && bytes.get(idx + 1).copied() == Some(b'=') => return true,
            b'!' if depth == 0 && bytes.get(idx + 1).copied() == Some(b'=') => return true,
            b'&' if depth == 0 && bytes.get(idx + 1).copied() == Some(b'&') => return true,
            b'|' if depth == 0 && bytes.get(idx + 1).copied() == Some(b'|') => return true,
            b'-' | b'=' if depth == 0 && bytes.get(idx + 1).copied() == Some(b'>') => {
                idx = idx.saturating_add(2);
                continue;
            }
            b'<' if depth == 0 => {
                if bytes.get(idx + 1).copied() == Some(b'-') {
                    idx = idx.saturating_add(2);
                    continue;
                }
                if let Some(end) = scan_balanced_generic_args(s, idx) {
                    idx = end;
                    continue;
                }
                return true;
            }
            b'>' if depth == 0 => return true,
            _ => {}
        }
        idx = idx.saturating_add(1);
    }
    false
}

fn extract_call_callee(s: &str) -> Option<&str> {
    let paren = s.find('(')?;
    if !s.ends_with(')') {
        return None;
    }
    let callee = s.get(..paren)?.trim();
    if is_valid_ident(callee) {
        Some(callee)
    } else {
        None
    }
}

fn extract_binding_rhs(stmt: &str) -> Option<&str> {
    let rest = stmt.trim().strip_prefix("bind")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let eq_idx = find_top_level_assign_eq(rest)?;
    let rhs = rest.get(eq_idx.saturating_add(1)..)?.trim();
    if rhs.is_empty() { None } else { Some(rhs) }
}

fn validate_io_path(raw_path: &str) -> Result<(), String> {
    if raw_path.trim().is_empty() {
        return Err(format!("{ERR_E_REPL_META_SYNTAX}: missing file path"));
    }
    if raw_path.contains('\0') {
        return Err(format!("{ERR_E_REPL_IO}: NUL byte forbidden in path"));
    }
    if Path::new(raw_path)
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "{ERR_E_REPL_IO}: parent traversal (`..`) forbidden in `{raw_path}`"
        ));
    }
    Ok(())
}

fn is_import_line(trimmed: &str) -> bool {
    if let Some(rest) = trimmed.strip_prefix("bind") {
        rest.starts_with(char::is_whitespace) && find_top_level_assign_eq(rest).is_none()
    } else {
        false
    }
}

fn extract_local_binding_name(trimmed: &str) -> Option<String> {
    let rest = trimmed.strip_prefix("bind")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let eq_idx = find_top_level_assign_eq(rest)?;
    let lhs = rest.get(..eq_idx)?;
    let name = lhs.trim();
    if is_valid_ident(name) {
        Some(name.to_owned())
    } else {
        None
    }
}

fn classify_top_level_decl(trimmed: &str) -> Option<DeclKey> {
    let (kw, rest) = trimmed.split_once(char::is_whitespace)?;
    let kind = match kw {
        "type" => DeclKind::Type,
        "unit" => DeclKind::Unit,
        "fn" => DeclKind::Fn,
        "port" => DeclKind::Port,
        "decide" => DeclKind::Decide,
        "always" | "keep" | "never" => DeclKind::Invariant,
        _ => return None,
    };
    let name_raw = rest
        .trim_start()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .next()
        .unwrap_or("");
    let name = if name_raw.is_empty() {
        trimmed.to_owned()
    } else {
        name_raw.to_owned()
    };
    Some(DeclKey { kind, name })
}

fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn next_significant_trimmed_line<'a>(lines: &[&'a str], start_idx: usize) -> Option<&'a str> {
    for &line in lines.get(start_idx..)? {
        let t = line.trim();
        if !t.is_empty() && !t.starts_with("//") {
            return Some(t);
        }
    }
    None
}

fn line_has_trailing_continuation(trimmed: &str) -> bool {
    let code = match trimmed.split_once("//") {
        Some((before, _)) => before.trim_end(),
        None => trimmed.trim_end(),
    };
    code.ends_with('=')
        || code.ends_with('|')
        || code.ends_with("->")
        || code.ends_with("=>")
        || code.ends_with('+')
        || code.ends_with('-')
        || code.ends_with('*')
        || code.ends_with('/')
        || code.ends_with(',')
}

fn is_top_level_bind_start(trimmed: &str) -> bool {
    if let Some(rest) = trimmed.strip_prefix("bind") {
        rest.starts_with(char::is_whitespace)
    } else {
        false
    }
}

fn split_top_level_items(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut items = Vec::new();
    let mut current = String::new();
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;

    for (idx, &raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();
        if depth == 0 && !in_string && (trimmed.is_empty() || trimmed.starts_with("//")) {
            let next_sig = next_significant_trimmed_line(&lines, idx.saturating_add(1));
            let continues_multiline_decl = !current.trim().is_empty()
                && (line_has_trailing_continuation(current.trim())
                    || next_sig.is_some_and(|n| {
                        n.starts_with('|') || n.starts_with("else") || n.starts_with('{')
                    }));
            if continues_multiline_decl {
                continue;
            }
            if !current.trim().is_empty() {
                items.push(current.trim().to_owned());
                current.clear();
            }
            continue;
        }

        let is_new_decl_or_bind = depth == 0
            && !in_string
            && (classify_top_level_decl(trimmed).is_some() || is_top_level_bind_start(trimmed));
        if is_new_decl_or_bind && !current.trim().is_empty() {
            items.push(current.trim().to_owned());
            current.clear();
        }

        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(raw_line);

        let mut chars = raw_line.chars().peekable();
        while let Some(ch) = chars.next() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            if ch == '/' && chars.peek() == Some(&'/') {
                break;
            }
            match ch {
                '"' => in_string = true,
                '{' | '(' | '[' => depth = depth.saturating_add(1),
                '}' | ')' | ']' => depth = depth.saturating_sub(1).max(0),
                _ => {}
            }
        }

        if depth == 0 && !in_string && is_top_level_bind_start(current.trim()) {
            let cur_trimmed = current.trim();
            let normalized = normalize_local_binding(cur_trimmed);
            let is_complete_single_bind = (is_import_line(cur_trimmed)
                || extract_binding_rhs(&normalized).is_some())
                && !line_has_trailing_continuation(cur_trimmed);
            if is_complete_single_bind {
                items.push(cur_trimmed.to_owned());
                current.clear();
            }
        }
    }
    if !current.trim().is_empty() {
        items.push(current.trim().to_owned());
    }
    items
}
