//! @spec(SPEC-M7)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Incremental `ReplSession` engine with atomic checkpoint rollback, declaration
//! redefinition shadowing, Stage 6B VM cell evaluation, and all 13 built-in
//! meta-commands (`:type`, `:effects`, `:verify`, `:ast`, `:ir`, `:rust0`,
//! `:fuel`, `:seed`, `:load`, `:save`, `:reset`, `:help`, `:quit`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use gift_v1_frontend::spine_driver::{spine_p1_build_source, spine_p1_check_source};
use gift_v1_frontend::spine_stage6_vm::{compile_p1_source_to_vm, run_p1_vm_program};
use gift_v1_frontend::unified_cst;
use gift_v1_frontend::unified_lexer::lex_strict_p1;

/// Default deterministic VM fuel budget per REPL cell.
pub const DEFAULT_REPL_FUEL: u64 = 100_000;

/// Default deterministic PRNG seed for REPL sessions.
pub const DEFAULT_REPL_SEED: u64 = 0x5EED_0001;

const ERR_E_REPL_META_SYNTAX: &str = "E-REPL-META-SYNTAX";
const ERR_E_REPL_UNKNOWN_CMD: &str = "E-REPL-UNKNOWN-CMD";
const ERR_E_REPL_INVALID_ARG: &str = "E-REPL-INVALID-ARG";
const ERR_E_REPL_IO: &str = "E-REPL-IO";
const ERR_E_REPL_UNIT_NOT_FOUND: &str = "E-REPL-UNIT-NOT-FOUND";
const ERR_E_REPL_VM: &str = "E-REPL-VM";

const REPL_HELP_TEXT: &str = "\
Gift Interactive REPL Meta-Commands:
  :type <expr>       Inspect inferred type of an expression
  :effects <expr>    Inspect required effect row of an expression
  :verify <unit>     Verify a declared unit/type/fn with Wall 2 SMT portfolio
  :ast <expr>        Print parsed P-1 CST subtree for an expression or declaration
  :ir <expr>         Print Stage 4 MIR/M0-ANF optimization and stack summary
  :rust0 <expr>      Emit polished #![forbid(unsafe_code)] Rust-0 for an expression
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
#[derive(Debug, Clone, PartialEq, Eq)]
struct SessionCheckpoint {
    imports: BTreeSet<String>,
    decls: Vec<(DeclKey, String)>,
    decl_index: BTreeMap<DeclKey, usize>,
    bindings: Vec<(String, String)>,
    cell_seq: u64,
}

/// Incremental Gift P-1 REPL session with atomic checkpoint rollback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplSession {
    imports: BTreeSet<String>,
    decls: Vec<(DeclKey, String)>,
    decl_index: BTreeMap<DeclKey, usize>,
    bindings: Vec<(String, String)>,
    cell_seq: u64,
    fuel_budget: u64,
    rng_seed: u64,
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

    /// Renders the committed session imports and top-level declarations as P-1 Gift source.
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
            let _ = writeln!(out, "fn repl_session_bindings() -> Int {{");
            for (_, stmt) in &self.bindings {
                let _ = writeln!(out, "  {}", stmt.trim());
            }
            let _ = writeln!(out, "  0");
            let _ = writeln!(out, "}}");
        }
        out
    }

    /// Evaluates a single complete REPL input (meta-command, import, declaration,
    /// local binding, or expression), rolling back atomically on any error.
    pub fn eval_input(&mut self, raw: &str) -> ReplOutput {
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
        }
        outcome
    }

    fn checkpoint(&self) -> SessionCheckpoint {
        SessionCheckpoint {
            imports: self.imports.clone(),
            decls: self.decls.clone(),
            decl_index: self.decl_index.clone(),
            bindings: self.bindings.clone(),
            cell_seq: self.cell_seq,
        }
    }

    fn restore(&mut self, cp: SessionCheckpoint) {
        self.imports = cp.imports;
        self.decls = cp.decls;
        self.decl_index = cp.decl_index;
        self.bindings = cp.bindings;
        self.cell_seq = cp.cell_seq;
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

    fn assemble_with_eval_expr(&self, expr_or_stmt: &str, is_binding: bool) -> String {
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
        let _ = writeln!(out, "fn repl_eval() -> Int {{");
        for (_, stmt) in &self.bindings {
            let _ = writeln!(out, "  {}", stmt.trim());
        }
        if is_binding {
            let _ = writeln!(out, "  {}", expr_or_stmt.trim());
            let _ = writeln!(out, "  0");
        } else {
            let _ = writeln!(out, "  {}", expr_or_stmt.trim());
        }
        let _ = writeln!(out, "}}");
        out
    }

    fn eval_gift_cell(&mut self, trimmed: &str) -> ReplOutput {
        // 1. Module import: `bind std.decimal.Decimal` (no `=` sign).
        if is_import_line(trimmed) {
            self.imports.insert(trimmed.to_owned());
            let assembled = self.render_session_source();
            if let Err(errs) = spine_p1_check_source("repl_import", &assembled) {
                return ReplOutput::Diagnostics(errs);
            }
            self.cell_seq = self.cell_seq.saturating_add(1);
            return ReplOutput::Value(format!("imported `{trimmed}`"));
        }

        // 2. Top-level declaration (`type`, `unit`, `fn`, `port`, `decide`, `always`/`keep`/`never`).
        if let Some(key) = classify_top_level_decl(trimmed) {
            let label = format!("{:?} `{}`", key.kind, key.name);
            self.upsert_decl(key, trimmed.to_owned());
            let assembled = self.render_session_source();
            if let Err(errs) = spine_p1_check_source("repl_decl", &assembled) {
                return ReplOutput::Diagnostics(errs);
            }
            self.cell_seq = self.cell_seq.saturating_add(1);
            return ReplOutput::Value(format!("defined {label}"));
        }

        // 3. Session binding (`bind name = expr`) or standalone expression.
        let binding_name = extract_local_binding_name(trimmed);
        let assembled = self.assemble_with_eval_expr(trimmed, binding_name.is_some());

        let report = match spine_p1_check_source("repl_cell", &assembled) {
            Ok(rep) => rep,
            Err(errs) => return ReplOutput::Diagnostics(errs),
        };

        let mut vm_prog = match compile_p1_source_to_vm(&assembled) {
            Ok(prog) => prog,
            Err(errs) => return ReplOutput::Diagnostics(errs),
        };
        vm_prog.fuel_budget = self.fuel_budget;

        let vm_res = match run_p1_vm_program(&vm_prog) {
            Ok(res) => res,
            Err(err) => {
                return ReplOutput::Diagnostics(vec![format!("{ERR_E_REPL_VM}: {err}")]);
            }
        };
        if !vm_res.halted_cleanly {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_VM}: REPL cell did not halt cleanly"
            )]);
        }

        if let Some(name) = binding_name {
            self.bindings.push((name.clone(), trimmed.to_owned()));
            self.cell_seq = self.cell_seq.saturating_add(1);
            return ReplOutput::Value(format!(
                "bound `{name}` (cell #{}, steps={}, fuel_budget={}, stack={}B)",
                self.cell_seq, vm_res.steps_executed, self.fuel_budget, report.mir_stack_bytes
            ));
        }

        self.cell_seq = self.cell_seq.saturating_add(1);
        let mut msg = format!(
            "cell #{} ok (steps={}, fuel_budget={}, stack={}B, wall2={})",
            self.cell_seq,
            vm_res.steps_executed,
            self.fuel_budget,
            report.mir_stack_bytes,
            report.wall2_tag
        );
        if !vm_res.stdout_lines.is_empty() {
            let _ = write!(msg, "\n{}", vm_res.stdout_lines.join("\n"));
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
            "load" => self.cmd_load_file(arg),
            "save" => self.cmd_save_file(arg),
            "" => ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_META_SYNTAX}: empty meta-command (try `:help`)"
            )]),
            other => ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_UNKNOWN_CMD}: unknown meta-command `:{other}` (try `:help`)"
            )]),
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
            _ => ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_INVALID_ARG}: `:fuel` requires a positive integer, got `{arg}`"
            )]),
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
            Err(_) => ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_INVALID_ARG}: `:seed` requires a u64 (decimal or 0x hex), got `{arg}`"
            )]),
        }
    }

    fn cmd_inspect_type(&self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_META_SYNTAX}: usage `:type <expr>`"
            )]);
        }
        let assembled = self.assemble_with_eval_expr(expr, false);
        match spine_p1_check_source("repl_type", &assembled) {
            Ok(report) => ReplOutput::Info(format!(
                "type-check ok for `{expr}` (hir_types={}, hir_fns={}, nll_clean={}, maranget_exhaustive={})",
                report.hir_types,
                report.hir_fns,
                report.nll_borrow_clean,
                report.maranget_exhaustive
            )),
            Err(errs) => ReplOutput::Diagnostics(errs),
        }
    }

    fn cmd_inspect_effects(&self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_META_SYNTAX}: usage `:effects <expr>`"
            )]);
        }
        let assembled = self.assemble_with_eval_expr(expr, false);
        match spine_p1_check_source("repl_effects", &assembled) {
            Ok(report) => {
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
            Err(errs) => ReplOutput::Diagnostics(errs),
        }
    }

    fn cmd_verify_unit(&self, target: &str) -> ReplOutput {
        if target.is_empty() {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_META_SYNTAX}: usage `:verify <unit>`"
            )]);
        }
        let exists = self.decls.iter().any(|(k, _)| k.name == target);
        if !exists {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_UNIT_NOT_FOUND}: no committed declaration named `{target}` in session"
            )]);
        }
        let assembled = self.render_session_source();
        match spine_p1_check_source("repl_verify", &assembled) {
            Ok(report) => ReplOutput::Info(format!(
                "verified `{target}`: wall2={}, erased_checks={}, stack={}B, nll_clean={}, maranget_exhaustive={}",
                report.wall2_tag,
                report.proof_erased_checks,
                report.mir_stack_bytes,
                report.nll_borrow_clean,
                report.maranget_exhaustive
            )),
            Err(errs) => ReplOutput::Diagnostics(errs),
        }
    }

    fn cmd_inspect_ast(&self, snippet: &str) -> ReplOutput {
        if snippet.is_empty() {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_META_SYNTAX}: usage `:ast <expr>`"
            )]);
        }
        let source = if classify_top_level_decl(snippet).is_some() || is_import_line(snippet) {
            snippet.to_owned()
        } else {
            format!("fn repl_ast() -> Int {{\n  {snippet}\n}}\n")
        };
        let lexed = lex_strict_p1(&source);
        if !lexed.diagnostics.is_empty() {
            let errs = lexed
                .diagnostics
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return ReplOutput::Diagnostics(errs);
        }
        let cst = unified_cst::parse(&lexed.tokens);
        if !cst.diagnostics.is_empty() {
            let errs = cst
                .diagnostics
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return ReplOutput::Diagnostics(errs);
        }
        ReplOutput::Info(format!("{:#?}", cst.items))
    }

    fn cmd_inspect_ir(&self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_META_SYNTAX}: usage `:ir <expr>`"
            )]);
        }
        let assembled = self.assemble_with_eval_expr(expr, false);
        match spine_p1_check_source("repl_ir", &assembled) {
            Ok(report) => ReplOutput::Info(format!(
                "MIR/M0-ANF summary for `{expr}`: stack={}B, sccp_folded={}, gvn_elim={}, licm_hoisted={}, dce_removed={}, fused_iters={}",
                report.mir_stack_bytes,
                report.mir_opt_folded_constants,
                report.mir_opt_gvn_eliminated,
                report.mir_opt_hoisted_invariants,
                report.mir_opt_dce_removed,
                report.fused_iter_pipelines
            )),
            Err(errs) => ReplOutput::Diagnostics(errs),
        }
    }

    fn cmd_emit_rust0(&self, expr: &str) -> ReplOutput {
        if expr.is_empty() {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_META_SYNTAX}: usage `:rust0 <expr>`"
            )]);
        }
        let assembled = self.assemble_with_eval_expr(expr, false);
        match spine_p1_build_source("repl_rust0", &assembled) {
            Ok((_report, rust0_src)) => ReplOutput::Info(rust0_src),
            Err(errs) => ReplOutput::Diagnostics(errs),
        }
    }

    fn cmd_load_file(&mut self, raw_path: &str) -> ReplOutput {
        if let Err(err) = validate_io_path(raw_path) {
            return ReplOutput::Diagnostics(vec![err]);
        }
        let content = match std::fs::read_to_string(Path::new(raw_path)) {
            Ok(s) => s,
            Err(e) => {
                return ReplOutput::Diagnostics(vec![format!(
                    "{ERR_E_REPL_IO}: failed to read `{raw_path}`: {e}"
                )]);
            }
        };

        let checkpoint = self.checkpoint();
        let items = split_top_level_items(&content);
        if items.is_empty() {
            return ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_IO}: `{raw_path}` contains no top-level Gift items"
            )]);
        }

        for item in &items {
            if is_import_line(item) {
                self.imports.insert(item.clone());
            } else if let Some(key) = classify_top_level_decl(item) {
                self.upsert_decl(key, item.clone());
            } else {
                self.restore(checkpoint);
                return ReplOutput::Diagnostics(vec![format!(
                    "{ERR_E_REPL_IO}: unsupported top-level item in `{raw_path}`"
                )]);
            }
        }

        let assembled = self.render_session_source();
        if let Err(errs) = spine_p1_check_source("repl_load", &assembled) {
            self.restore(checkpoint);
            return ReplOutput::Diagnostics(errs);
        }

        self.cell_seq = self.cell_seq.saturating_add(1);
        ReplOutput::Info(format!("loaded {} item(s) from `{raw_path}`", items.len()))
    }

    fn cmd_save_file(&self, raw_path: &str) -> ReplOutput {
        if let Err(err) = validate_io_path(raw_path) {
            return ReplOutput::Diagnostics(vec![err]);
        }
        let source = self.render_session_source();
        match std::fs::write(Path::new(raw_path), source.as_bytes()) {
            Ok(()) => ReplOutput::Info(format!("saved {} byte(s) to `{raw_path}`", source.len())),
            Err(e) => ReplOutput::Diagnostics(vec![format!(
                "{ERR_E_REPL_IO}: failed to write `{raw_path}`: {e}"
            )]),
        }
    }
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
        rest.starts_with(char::is_whitespace) && !rest.contains('=')
    } else {
        false
    }
}

fn extract_local_binding_name(trimmed: &str) -> Option<String> {
    let rest = trimmed.strip_prefix("bind")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let (lhs, _rhs) = rest.split_once('=')?;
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

fn split_top_level_items(source: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;

    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if depth == 0 && (trimmed.is_empty() || trimmed.starts_with("//")) {
            if !current.trim().is_empty() {
                items.push(current.trim().to_owned());
                current.clear();
            }
            continue;
        }
        if depth == 0
            && !current.trim().is_empty()
            && (classify_top_level_decl(trimmed).is_some() || is_import_line(trimmed))
        {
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
        if depth == 0 && is_import_line(trimmed) {
            items.push(current.trim().to_owned());
            current.clear();
        }
    }
    if !current.trim().is_empty() {
        items.push(current.trim().to_owned());
    }
    items
}
