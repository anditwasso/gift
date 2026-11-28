// SPDX-License-Identifier: MPL-2.0
// @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
#![forbid(unsafe_code)]

//! External Industrial SMT-LIB2 Solver Pool & Counterexample Source-Back Translator
//! (`p1_smtlib2_solver_bridge`).
//!
//! Bridges the Gift verification spine to external SMT-LIB2 solvers (Z3, cvc5,
//! Alt-Ergo) with deterministic script emission, stack-based S-expression model
//! parsing, `.gift` source-location back-translation, and persistent worker-pool
//! process command construction.
//!
//! Design invariants:
//!
//!   Strictly deterministic collection ordering (`BTreeMap` / `BTreeSet` only).
//!
//!   Zero external dependencies beyond `std` and `serde::{Serialize, Deserialize}`.
//!
//!   Iterative (stack-based) S-expression parser immune to stack overflow on deep
//!   solver models.
//!
//!   Panic-free handling of truncated, malformed, or `unknown`/`unsat` solver
//!   stdout streams.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::process::Command;

use serde::{Deserialize, Serialize};

// ============================================================================
// Locked Public API Types
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmtLogic {
    QfLia,
    QfNia,
    QfBv,
    QfUf,
    QfAufbv,
}

impl SmtLogic {
    /// Returns the canonical SMT-LIB2 logic identifier.
    pub fn as_smtlib2_str(self) -> &'static str {
        match self {
            Self::QfLia => "QF_LIA",
            Self::QfNia => "QF_NIA",
            Self::QfBv => "QF_BV",
            Self::QfUf => "QF_UF",
            Self::QfAufbv => "QF_AUFBV",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SolverBackend {
    Z3,
    Cvc5,
    AltErgo,
}

impl SolverBackend {
    /// Returns the canonical lowercase backend identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Z3 => "z3",
            Self::Cvc5 => "cvc5",
            Self::AltErgo => "alt-ergo",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceVarBinding {
    pub smt_name: String,
    pub gift_var: String,
    pub source_file: String,
    pub source_line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtQuerySpec {
    pub query_id: String,
    pub logic: SmtLogic,
    pub rlimit: u64,
    pub timeout_ms: u64,
    pub declarations: Vec<(String, String)>, // (smt_name, smt_sort)
    pub assertions: Vec<String>,             // SMT-LIB2 boolean terms
    pub source_bindings: Vec<SourceVarBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslatedCounterexample {
    pub query_id: String,
    pub verdict: String, // "unsat" | "sat" | "unknown"
    pub gift_assignments: BTreeMap<String, String>,
    pub source_locations: Vec<String>,
    pub human_summary: String,
}

// ============================================================================
// Persistent Worker-Pool Configuration & Command Builder
// ============================================================================

/// Configuration for a persistent SMT-LIB2 subprocess worker pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtWorkerPoolConfig {
    pub backend: SolverBackend,
    pub binary_path: String,
    pub worker_count: usize,
    pub max_queries_per_worker: u64,
    pub default_rlimit: u64,
    pub default_timeout_ms: u64,
    pub extra_args: Vec<String>,
}

/// Deterministic command-line invocation specification for a solver worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolverCommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

impl SolverCommandSpec {
    /// Builds a `std::process::Command` configured with this program and arguments.
    pub fn to_std_command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);
        cmd
    }
}

impl SmtWorkerPoolConfig {
    /// Constructs a deterministic default worker-pool configuration for the given backend.
    pub fn for_backend(backend: SolverBackend) -> Self {
        match backend {
            SolverBackend::Z3 => Self {
                backend,
                binary_path: String::from("z3"),
                worker_count: 4,
                max_queries_per_worker: 256,
                default_rlimit: 1_000_000,
                default_timeout_ms: 5_000,
                extra_args: Vec::new(),
            },
            SolverBackend::Cvc5 => Self {
                backend,
                binary_path: String::from("cvc5"),
                worker_count: 4,
                max_queries_per_worker: 256,
                default_rlimit: 1_000_000,
                default_timeout_ms: 5_000,
                extra_args: Vec::new(),
            },
            SolverBackend::AltErgo => Self {
                backend,
                binary_path: String::from("alt-ergo"),
                worker_count: 2,
                max_queries_per_worker: 128,
                default_rlimit: 1_000_000,
                default_timeout_ms: 5_000,
                extra_args: Vec::new(),
            },
        }
    }

    /// Validates pool bounds before spawning worker processes.
    pub fn validate(&self) -> Result<(), String> {
        if self.binary_path.trim().is_empty() {
            return Err(String::from("solver binary_path must not be empty"));
        }
        if self.worker_count == 0 {
            return Err(String::from("worker_count must be at least 1"));
        }
        if self.max_queries_per_worker == 0 {
            return Err(String::from("max_queries_per_worker must be at least 1"));
        }
        Ok(())
    }

    /// Builds the solver worker command-line invocation for this configuration.
    pub fn build_command(&self) -> SolverCommandSpec {
        build_solver_command(self)
    }
}

/// Builds a deterministic CLI invocation for a persistent incremental SMT-LIB2 worker.
pub fn build_solver_command(config: &SmtWorkerPoolConfig) -> SolverCommandSpec {
    let mut args: Vec<String> = match config.backend {
        SolverBackend::Z3 => vec![String::from("-in"), String::from("-smt2")],
        SolverBackend::Cvc5 => vec![
            String::from("--incremental"),
            String::from("--lang"),
            String::from("smt2"),
        ],
        SolverBackend::AltErgo => {
            let mut base = vec![
                String::from("--input"),
                String::from("smtlib2"),
                String::from("--produce-models"),
            ];
            if config.default_rlimit > 0 {
                base.push(String::from("--steps-bound"));
                base.push(config.default_rlimit.to_string());
            }
            if config.default_timeout_ms > 0 {
                let secs = config.default_timeout_ms.div_ceil(1_000);
                base.push(String::from("--timelimit"));
                base.push(secs.to_string());
            }
            base
        }
    };
    args.extend(config.extra_args.iter().cloned());
    SolverCommandSpec {
        program: config.binary_path.clone(),
        args,
    }
}

// ============================================================================
// SMT-LIB2 Script Emitter
// ============================================================================

/// Emits a deterministic, valid SMT-LIB2 script for `spec` targeting `backend`.
pub fn emit_smtlib2_script(spec: &SmtQuerySpec, backend: SolverBackend) -> String {
    let mut out = String::with_capacity(512);
    let _ = writeln!(
        out,
        "; gift-smtlib2-query: {}",
        sanitize_comment(&spec.query_id)
    );
    let _ = writeln!(out, "; backend: {}", backend.as_str());
    let _ = writeln!(out, "(set-option :produce-models true)");

    match backend {
        SolverBackend::Z3 => {
            let _ = writeln!(out, "(set-option :smt.random_seed 0)");
            if spec.rlimit > 0 {
                let _ = writeln!(out, "(set-option :rlimit {})", spec.rlimit);
            }
            if spec.timeout_ms > 0 {
                let _ = writeln!(out, "(set-option :timeout {})", spec.timeout_ms);
            }
        }
        SolverBackend::Cvc5 => {
            let _ = writeln!(out, "(set-option :seed 0)");
            if spec.rlimit > 0 {
                let _ = writeln!(out, "(set-option :rlimit {})", spec.rlimit);
            }
            if spec.timeout_ms > 0 {
                let _ = writeln!(out, "(set-option :tlimit {})", spec.timeout_ms);
            }
        }
        SolverBackend::AltErgo => {
            if spec.rlimit > 0 {
                let _ = writeln!(out, "(set-option :rlimit {})", spec.rlimit);
            }
            if spec.timeout_ms > 0 {
                let _ = writeln!(out, "(set-option :tlimit {})", spec.timeout_ms);
            }
        }
    }

    let _ = writeln!(out, "(set-logic {})", spec.logic.as_smtlib2_str());
    let _ = writeln!(out, "(push 1)");

    // Sort declarations deterministically by SMT symbol name.
    let mut sorted_decls: BTreeMap<&str, &str> = BTreeMap::new();
    for (smt_name, smt_sort) in &spec.declarations {
        sorted_decls.insert(smt_name.as_str(), smt_sort.as_str());
    }
    for (smt_name, smt_sort) in sorted_decls {
        let sym = format_smt_symbol(smt_name);
        let _ = writeln!(out, "(declare-const {} {})", sym, smt_sort.trim());
    }

    for assertion in &spec.assertions {
        let trimmed = assertion.trim();
        if !trimmed.is_empty() {
            let _ = writeln!(out, "(assert {})", trimmed);
        }
    }

    let _ = writeln!(out, "(check-sat)");
    let _ = writeln!(out, "(get-model)");
    let _ = writeln!(out, "(pop 1)");
    out
}

fn sanitize_comment(text: &str) -> String {
    text.chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect()
}

fn is_simple_smt_symbol(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first.is_ascii_digit() {
        return false;
    }
    std::iter::once(first).chain(chars).all(|ch| {
        ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                '~' | '!'
                    | '@'
                    | '$'
                    | '%'
                    | '^'
                    | '&'
                    | '*'
                    | '_'
                    | '-'
                    | '+'
                    | '='
                    | '<'
                    | '>'
                    | '.'
                    | '?'
                    | '/'
            )
    })
}

fn format_smt_symbol(name: &str) -> String {
    if is_simple_smt_symbol(name) {
        name.to_owned()
    } else {
        let mut quoted = String::with_capacity(name.len() + 2);
        quoted.push('|');
        for ch in name.chars() {
            if ch != '|' && ch != '\\' {
                quoted.push(ch);
            } else {
                quoted.push('_');
            }
        }
        quoted.push('|');
        quoted
    }
}

// ============================================================================
// Stack-Based S-Expression Parser (Zero Regex, Zero Recursion)
// ============================================================================

/// A parsed SMT-LIB2 S-expression node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SExpr {
    Atom(String),
    List(Vec<SExpr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    LParen,
    RParen,
    Atom(String),
}

fn tokenize_smtlib2(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        match b {
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
            }
            b';' => {
                // Skip line comment until newline.
                i += 1;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            b'"' => {
                // SMT-LIB2 string literal: "" escapes a literal double-quote.
                i += 1;
                let mut buf = String::new();
                buf.push('"');
                while i < len {
                    if bytes[i] == b'"' {
                        if i + 1 < len && bytes[i + 1] == b'"' {
                            buf.push('"');
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    } else {
                        let rest = &input[i..];
                        if let Some(ch) = rest.chars().next() {
                            buf.push(ch);
                            i += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                }
                buf.push('"');
                tokens.push(Token::Atom(buf));
            }
            b'|' => {
                // SMT-LIB2 quoted symbol: |...|
                i += 1;
                let start = i;
                while i < len && bytes[i] != b'|' {
                    i += 1;
                }
                let sym = input[start..i].to_owned();
                if i < len && bytes[i] == b'|' {
                    i += 1;
                }
                tokens.push(Token::Atom(sym));
            }
            _ => {
                let start = i;
                while i < len {
                    let cur = bytes[i];
                    if matches!(
                        cur,
                        b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b';' | b'"' | b'|'
                    ) {
                        break;
                    }
                    i += 1;
                }
                tokens.push(Token::Atom(input[start..i].to_owned()));
            }
        }
    }

    tokens
}

/// Parses all complete top-level S-expressions from SMT-LIB2 solver stdout using
/// an explicit heap stack (no recursion). Incomplete trailing lists are safely
/// discarded so truncated solver output never panics.
pub fn parse_sexprs(input: &str) -> Vec<SExpr> {
    let tokens = tokenize_smtlib2(input);
    let mut root: Vec<SExpr> = Vec::new();
    let mut stack: Vec<Vec<SExpr>> = Vec::new();

    for tok in tokens {
        match tok {
            Token::LParen => {
                stack.push(Vec::new());
            }
            Token::RParen => {
                if let Some(completed) = stack.pop() {
                    let node = SExpr::List(completed);
                    if let Some(parent) = stack.last_mut() {
                        parent.push(node);
                    } else {
                        root.push(node);
                    }
                }
            }
            Token::Atom(text) => {
                let node = SExpr::Atom(text);
                if let Some(parent) = stack.last_mut() {
                    parent.push(node);
                } else {
                    root.push(node);
                }
            }
        }
    }

    root
}

// ============================================================================
// Model Extraction & Value Formatting
// ============================================================================

/// Renders an S-expression value from a solver model into a clean human-readable string.
fn format_smt_value(expr: &SExpr) -> String {
    match expr {
        SExpr::Atom(atom) => format_atom_value(atom),
        SExpr::List(items) => format_list_value(items),
    }
}

fn format_atom_value(atom: &str) -> String {
    if atom == "true" || atom == "false" {
        return atom.to_owned();
    }
    if let Some(hex_digits) = atom.strip_prefix("#x").or_else(|| atom.strip_prefix("#X")) {
        if !hex_digits.is_empty()
            && hex_digits.len() <= 32
            && let Ok(val) = u128::from_str_radix(hex_digits, 16)
        {
            return format!("#x{} ({})", hex_digits, val);
        }
        return atom.to_owned();
    }
    if let Some(bin_digits) = atom.strip_prefix("#b").or_else(|| atom.strip_prefix("#B")) {
        if !bin_digits.is_empty()
            && bin_digits.len() <= 128
            && let Ok(val) = u128::from_str_radix(bin_digits, 2)
        {
            return format!("#b{} ({})", bin_digits, val);
        }
        return atom.to_owned();
    }
    atom.to_owned()
}

fn format_list_value(items: &[SExpr]) -> String {
    if items.is_empty() {
        return String::from("()");
    }
    // Unary negation: (- 5) or (- (/ 3 2))
    if items.len() == 2
        && let SExpr::Atom(op) = &items[0]
        && op == "-"
    {
        let inner = format_smt_value(&items[1]);
        if let Some(stripped) = inner.strip_prefix('-') {
            return stripped.to_owned();
        }
        return format!("-{}", inner);
    }
    // Rational division: (/ num den)
    if items.len() == 3
        && let SExpr::Atom(op) = &items[0]
        && op == "/"
    {
        let num = format_smt_value(&items[1]);
        let den = format_smt_value(&items[2]);
        return format!("{}/{}", num, den);
    }
    // Indexed bitvector literal: (_ bv<N> <width>)
    if items.len() == 3
        && let (SExpr::Atom(us), SExpr::Atom(bv), SExpr::Atom(width)) =
            (&items[0], &items[1], &items[2])
        && us == "_"
        && let Some(num) = bv.strip_prefix("bv")
    {
        return format!("{} (bv{})", num, width);
    }
    render_raw_sexpr(&SExpr::List(items.to_vec()))
}

/// Iteratively renders an arbitrary S-expression back into canonical Lisp syntax.
fn render_raw_sexpr(root: &SExpr) -> String {
    enum Frame<'a> {
        Node(&'a SExpr),
        CloseParen,
        Space,
    }
    let mut out = String::new();
    let mut stack: Vec<Frame<'_>> = vec![Frame::Node(root)];

    while let Some(frame) = stack.pop() {
        match frame {
            Frame::CloseParen => out.push(')'),
            Frame::Space => out.push(' '),
            Frame::Node(SExpr::Atom(a)) => out.push_str(a),
            Frame::Node(SExpr::List(items)) => {
                out.push('(');
                stack.push(Frame::CloseParen);
                for (idx, item) in items.iter().enumerate().rev() {
                    stack.push(Frame::Node(item));
                    if idx > 0 {
                        stack.push(Frame::Space);
                    }
                }
            }
        }
    }

    out
}

/// Extracts `(define-fun name (params) sort body)` bindings from parsed solver output.
fn extract_model_assignments(exprs: &[SExpr]) -> BTreeMap<String, String> {
    let mut assignments = BTreeMap::new();
    let mut worklist: Vec<&SExpr> = Vec::new();
    for expr in exprs.iter().rev() {
        worklist.push(expr);
    }

    while let Some(node) = worklist.pop() {
        if let SExpr::List(items) = node {
            if items.is_empty() {
                continue;
            }
            if let SExpr::Atom(head) = &items[0] {
                if head == "define-fun" && items.len() >= 5 {
                    if let SExpr::Atom(name) = &items[1] {
                        let params_empty =
                            matches!(&items[2], SExpr::List(params) if params.is_empty());
                        let formatted = if params_empty {
                            format_smt_value(&items[4])
                        } else {
                            format!(
                                "fn{} -> {} = {}",
                                render_raw_sexpr(&items[2]),
                                render_raw_sexpr(&items[3]),
                                format_smt_value(&items[4])
                            )
                        };
                        assignments.insert(name.clone(), formatted);
                    }
                    continue;
                }
                if head == "model" {
                    for child in items[1..].iter().rev() {
                        worklist.push(child);
                    }
                    continue;
                }
                if head == "error" {
                    continue;
                }
            }
            // Standard SMT-LIB2 2.6 `(get-model)` returns a list of `(define-fun ...)`
            // without a leading `model` atom.
            if matches!(&items[0], SExpr::List(_)) {
                for child in items.iter().rev() {
                    worklist.push(child);
                }
            }
        }
    }

    assignments
}

fn extract_verdict(exprs: &[SExpr]) -> &'static str {
    for expr in exprs {
        if let SExpr::Atom(atom) = expr {
            match atom.to_ascii_lowercase().as_str() {
                "unsat" => return "unsat",
                "sat" => return "sat",
                "unknown" => return "unknown",
                _ => {}
            }
        }
    }
    "unknown"
}

fn extract_unknown_reason(exprs: &[SExpr]) -> Option<String> {
    for expr in exprs {
        if let SExpr::List(items) = expr
            && items.len() >= 2
            && let SExpr::Atom(head) = &items[0]
            && (head == ":reason-unknown" || head == "error")
        {
            return Some(render_raw_sexpr(&items[1]).trim_matches('"').to_owned());
        }
    }
    None
}

// ============================================================================
// Counterexample Source-Back Translator
// ============================================================================

/// Parses raw SMT-LIB2 solver stdout and translates any counterexample model
/// back to human `.gift` variable names and `file:line` source spans.
pub fn translate_smt_response(
    spec: &SmtQuerySpec,
    raw_solver_stdout: &str,
) -> TranslatedCounterexample {
    let exprs = parse_sexprs(raw_solver_stdout);
    let verdict = extract_verdict(&exprs);

    if verdict != "sat" {
        let human_summary = if verdict == "unsat" {
            format!(
                "Query '{}' verified (unsat): no counterexample exists under the asserted constraints.",
                spec.query_id
            )
        } else {
            match extract_unknown_reason(&exprs) {
                Some(reason) if !reason.is_empty() => format!(
                    "Query '{}' inconclusive (unknown): solver reported '{}'.",
                    spec.query_id, reason
                ),
                _ => format!(
                    "Query '{}' inconclusive (unknown): solver reached resource/time limit or could not decide satisfiability.",
                    spec.query_id
                ),
            }
        };

        return TranslatedCounterexample {
            query_id: spec.query_id.clone(),
            verdict: String::from(verdict),
            gift_assignments: BTreeMap::new(),
            source_locations: Vec::new(),
            human_summary,
        };
    }

    let raw_model = extract_model_assignments(&exprs);

    // Build deterministic lookup tables for source bindings and declared SMT variables.
    let mut binding_by_smt: BTreeMap<&str, &SourceVarBinding> = BTreeMap::new();
    for binding in &spec.source_bindings {
        binding_by_smt.insert(binding.smt_name.as_str(), binding);
    }

    let mut declared_names: BTreeSet<&str> = BTreeSet::new();
    for (decl_name, _sort) in &spec.declarations {
        declared_names.insert(decl_name.as_str());
    }

    let mut gift_assignments: BTreeMap<String, String> = BTreeMap::new();
    let mut location_set: BTreeSet<(String, usize)> = BTreeSet::new();

    for (smt_name, value) in &raw_model {
        if let Some(binding) = binding_by_smt.get(smt_name.as_str()) {
            gift_assignments.insert(binding.gift_var.clone(), value.clone());
            location_set.insert((binding.source_file.clone(), binding.source_line));
        } else if declared_names.contains(smt_name.as_str()) {
            gift_assignments.insert(smt_name.clone(), value.clone());
        }
    }

    let source_locations: Vec<String> = location_set
        .into_iter()
        .map(|(file, line)| format!("{}:{}", file, line))
        .collect();

    let human_summary = build_sat_summary(&spec.query_id, &gift_assignments, &source_locations);

    TranslatedCounterexample {
        query_id: spec.query_id.clone(),
        verdict: String::from("sat"),
        gift_assignments,
        source_locations,
        human_summary,
    }
}

fn build_sat_summary(
    query_id: &str,
    assignments: &BTreeMap<String, String>,
    locations: &[String],
) -> String {
    let mut summary = String::new();
    let _ = write!(
        summary,
        "Query '{}' falsified (sat): counterexample with {} binding(s)",
        query_id,
        assignments.len()
    );

    if !assignments.is_empty() {
        summary.push_str(" [");
        for (idx, (var, val)) in assignments.iter().enumerate() {
            if idx > 0 {
                summary.push_str(", ");
            }
            let _ = write!(summary, "{} = {}", var, val);
        }
        summary.push(']');
    }

    if !locations.is_empty() {
        summary.push_str(" at ");
        for (idx, loc) in locations.iter().enumerate() {
            if idx > 0 {
                summary.push_str(", ");
            }
            summary.push_str(loc);
        }
    }

    summary.push('.');
    summary
}

// ============================================================================
// Unit Tests (Non-Financial Invariants)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_raft_quorum_intersection_unsat() {
        let spec = SmtQuerySpec {
            query_id: String::from("raft_quorum_intersection_n5"),
            logic: SmtLogic::QfLia,
            rlimit: 500_000,
            timeout_ms: 3_000,
            declarations: vec![
                (String::from("__smt_q2"), String::from("Int")),
                (String::from("__smt_q1"), String::from("Int")),
            ],
            assertions: vec![
                String::from("(>= __smt_q1 3)"),
                String::from("(<= __smt_q1 5)"),
                String::from("(>= __smt_q2 3)"),
                String::from("(<= __smt_q2 5)"),
                // Negated safety property: intersection size < 1
                String::from("(< (- (+ __smt_q1 __smt_q2) 5) 1)"),
            ],
            source_bindings: vec![
                SourceVarBinding {
                    smt_name: String::from("__smt_q1"),
                    gift_var: String::from("raft.quorum_a_size"),
                    source_file: String::from("consensus/raft_quorum.gift"),
                    source_line: 42,
                },
                SourceVarBinding {
                    smt_name: String::from("__smt_q2"),
                    gift_var: String::from("raft.quorum_b_size"),
                    source_file: String::from("consensus/raft_quorum.gift"),
                    source_line: 43,
                },
            ],
        };

        let script = emit_smtlib2_script(&spec, SolverBackend::Z3);
        assert!(script.contains("(set-logic QF_LIA)"));
        assert!(script.contains("(set-option :rlimit 500000)"));
        assert!(script.contains("(set-option :timeout 3000)"));
        assert!(script.contains("(push 1)"));
        assert!(script.contains("(declare-const __smt_q1 Int)"));
        assert!(script.contains("(declare-const __smt_q2 Int)"));
        assert!(script.contains("(assert (< (- (+ __smt_q1 __smt_q2) 5) 1))"));
        assert!(script.contains("(check-sat)"));
        assert!(script.contains("(get-model)"));
        assert!(script.contains("(pop 1)"));

        // Z3 returns unsat followed by a model-unavailable error for `(get-model)`.
        let raw_stdout = "unsat\n(error \"line 14 column 10: model is not available\")\n";
        let translated = translate_smt_response(&spec, raw_stdout);
        assert_eq!(translated.query_id, "raft_quorum_intersection_n5");
        assert_eq!(translated.verdict, "unsat");
        assert!(translated.gift_assignments.is_empty());
        assert!(translated.source_locations.is_empty());
        assert!(translated.human_summary.contains("verified (unsat)"));
    }

    #[test]
    fn test_drone_pid_actuator_saturation_sat_negative_literals() {
        let spec = SmtQuerySpec {
            query_id: String::from("drone_pid_actuator_saturation"),
            logic: SmtLogic::QfLia,
            rlimit: 250_000,
            timeout_ms: 2_000,
            declarations: vec![
                (String::from("__smt_thrust_cmd"), String::from("Int")),
                (String::from("__smt_integral_err"), String::from("Int")),
                (String::from("__smt_armed"), String::from("Bool")),
            ],
            assertions: vec![
                String::from("(= __smt_armed true)"),
                String::from("(or (< __smt_thrust_cmd (- 100)) (> __smt_thrust_cmd 100))"),
            ],
            source_bindings: vec![
                SourceVarBinding {
                    smt_name: String::from("__smt_thrust_cmd"),
                    gift_var: String::from("pid.thrust_cmd"),
                    source_file: String::from("flight/drone_pid.gift"),
                    source_line: 84,
                },
                SourceVarBinding {
                    smt_name: String::from("__smt_integral_err"),
                    gift_var: String::from("pid.integral_err"),
                    source_file: String::from("flight/drone_pid.gift"),
                    source_line: 91,
                },
                SourceVarBinding {
                    smt_name: String::from("__smt_armed"),
                    gift_var: String::from("pid.armed"),
                    source_file: String::from("flight/drone_pid.gift"),
                    source_line: 77,
                },
            ],
        };

        let raw_stdout = r#"
sat
(model
  (define-fun __smt_thrust_cmd () Int (- 145))
  (define-fun __smt_integral_err () Int (- 32))
  (define-fun __smt_armed () Bool true)
)
"#;

        let translated = translate_smt_response(&spec, raw_stdout);
        assert_eq!(translated.verdict, "sat");
        assert_eq!(
            translated
                .gift_assignments
                .get("pid.thrust_cmd")
                .map(String::as_str),
            Some("-145")
        );
        assert_eq!(
            translated
                .gift_assignments
                .get("pid.integral_err")
                .map(String::as_str),
            Some("-32")
        );
        assert_eq!(
            translated
                .gift_assignments
                .get("pid.armed")
                .map(String::as_str),
            Some("true")
        );
        assert_eq!(
            translated.source_locations,
            vec![
                String::from("flight/drone_pid.gift:77"),
                String::from("flight/drone_pid.gift:84"),
                String::from("flight/drone_pid.gift:91"),
            ]
        );
        assert!(translated.human_summary.contains("pid.thrust_cmd = -145"));
        assert!(
            translated
                .human_summary
                .contains("flight/drone_pid.gift:84")
        );
    }

    #[test]
    fn test_http_buffer_length_bound_sat_bitvectors_cvc5() {
        let spec = SmtQuerySpec {
            query_id: String::from("http_buffer_len_bound"),
            logic: SmtLogic::QfBv,
            rlimit: 800_000,
            timeout_ms: 4_000,
            declarations: vec![
                (String::from("__smt_hdr_len"), String::from("(_ BitVec 16)")),
                (String::from("__smt_flags"), String::from("(_ BitVec 8)")),
                (String::from("__smt_overflow"), String::from("Bool")),
            ],
            assertions: vec![
                String::from("(bvugt __smt_hdr_len #x03ff)"),
                String::from("(= __smt_overflow true)"),
            ],
            source_bindings: vec![
                SourceVarBinding {
                    smt_name: String::from("__smt_hdr_len"),
                    gift_var: String::from("frame.header_len"),
                    source_file: String::from("net/http_parser.gift"),
                    source_line: 128,
                },
                SourceVarBinding {
                    smt_name: String::from("__smt_flags"),
                    gift_var: String::from("frame.flags"),
                    source_file: String::from("net/http_parser.gift"),
                    source_line: 130,
                },
                SourceVarBinding {
                    smt_name: String::from("__smt_overflow"),
                    gift_var: String::from("frame.buf_overflow"),
                    source_file: String::from("net/http_parser.gift"),
                    source_line: 145,
                },
            ],
        };

        let script = emit_smtlib2_script(&spec, SolverBackend::Cvc5);
        assert!(script.contains("(set-logic QF_BV)"));
        assert!(script.contains("(set-option :rlimit 800000)"));
        assert!(script.contains("(set-option :tlimit 4000)"));

        // cvc5 emits standard SMT-LIB2 2.6 model list without leading `model` atom.
        let raw_stdout = r#"
sat
(
  (define-fun __smt_hdr_len () (_ BitVec 16) #x0400)
  (define-fun __smt_flags () (_ BitVec 8) #b10110001)
  (define-fun __smt_overflow () Bool true)
)
"#;

        let translated = translate_smt_response(&spec, raw_stdout);
        assert_eq!(translated.verdict, "sat");
        assert_eq!(
            translated
                .gift_assignments
                .get("frame.header_len")
                .map(String::as_str),
            Some("#x0400 (1024)")
        );
        assert_eq!(
            translated
                .gift_assignments
                .get("frame.flags")
                .map(String::as_str),
            Some("#b10110001 (177)")
        );
        assert_eq!(
            translated
                .gift_assignments
                .get("frame.buf_overflow")
                .map(String::as_str),
            Some("true")
        );
        assert_eq!(
            translated.source_locations,
            vec![
                String::from("net/http_parser.gift:128"),
                String::from("net/http_parser.gift:130"),
                String::from("net/http_parser.gift:145"),
            ]
        );
    }

    #[test]
    fn test_lsm_page_slot_uniqueness_qf_aufbv_alt_ergo() {
        let spec = SmtQuerySpec {
            query_id: String::from("lsm_page_slot_uniqueness"),
            logic: SmtLogic::QfAufbv,
            rlimit: 600_000,
            timeout_ms: 5_000,
            declarations: vec![
                (String::from("__smt_slot_a"), String::from("(_ BitVec 16)")),
                (String::from("__smt_slot_b"), String::from("(_ BitVec 16)")),
                (
                    String::from("__smt_page_keys"),
                    String::from("(Array (_ BitVec 16) (_ BitVec 64))"),
                ),
            ],
            assertions: vec![
                String::from("(not (= __smt_slot_a __smt_slot_b))"),
                String::from(
                    "(= (select __smt_page_keys __smt_slot_a) (select __smt_page_keys __smt_slot_b))",
                ),
            ],
            source_bindings: vec![
                SourceVarBinding {
                    smt_name: String::from("__smt_slot_a"),
                    gift_var: String::from("page.slot_left"),
                    source_file: String::from("storage/lsm_page.gift"),
                    source_line: 214,
                },
                SourceVarBinding {
                    smt_name: String::from("__smt_slot_b"),
                    gift_var: String::from("page.slot_right"),
                    source_file: String::from("storage/lsm_page.gift"),
                    source_line: 219,
                },
            ],
        };

        let script = emit_smtlib2_script(&spec, SolverBackend::AltErgo);
        assert!(script.contains("(set-logic QF_AUFBV)"));
        assert!(script.contains("(set-option :rlimit 600000)"));
        assert!(script.contains("(set-option :tlimit 5000)"));

        let raw_stdout = r#"
sat
(model
  (define-fun __smt_slot_a () (_ BitVec 16) (_ bv7 16))
  (define-fun __smt_slot_b () (_ BitVec 16) (_ bv12 16))
)
"#;

        let translated = translate_smt_response(&spec, raw_stdout);
        assert_eq!(translated.verdict, "sat");
        assert_eq!(
            translated
                .gift_assignments
                .get("page.slot_left")
                .map(String::as_str),
            Some("7 (bv16)")
        );
        assert_eq!(
            translated
                .gift_assignments
                .get("page.slot_right")
                .map(String::as_str),
            Some("12 (bv16)")
        );
        assert_eq!(
            translated.source_locations,
            vec![
                String::from("storage/lsm_page.gift:214"),
                String::from("storage/lsm_page.gift:219"),
            ]
        );
    }

    #[test]
    fn test_unknown_verdict_and_reason_reporting() {
        let spec = SmtQuerySpec {
            query_id: String::from("orbital_kinematics_nonlinear"),
            logic: SmtLogic::QfNia,
            rlimit: 100_000,
            timeout_ms: 1_000,
            declarations: vec![(String::from("__smt_vel"), String::from("Int"))],
            assertions: vec![String::from("(> (* __smt_vel __smt_vel) 1000000)")],
            source_bindings: vec![],
        };

        let raw_stdout = "unknown\n(:reason-unknown \"timeout\")\n";
        let translated = translate_smt_response(&spec, raw_stdout);
        assert_eq!(translated.verdict, "unknown");
        assert!(translated.gift_assignments.is_empty());
        assert!(translated.human_summary.contains("inconclusive (unknown)"));
        assert!(translated.human_summary.contains("timeout"));
    }

    #[test]
    fn test_sexpr_parser_comments_quoted_symbols_and_truncation() {
        let input = r#"
; Leading solver diagnostic comment
sat
(model
  (define-fun |raft::term#1| () Int (- 9)) ; inline comment
  (define-fun ratio_val () Real (- (/ 7 2)))
  (define-fun note () String "escaped ""quote"" ok")
)
(truncated_list (nested_without_close
"#;
        let parsed = parse_sexprs(input);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0], SExpr::Atom(String::from("sat")));

        let model = extract_model_assignments(&parsed);
        assert_eq!(model.get("raft::term#1").map(String::as_str), Some("-9"));
        assert_eq!(model.get("ratio_val").map(String::as_str), Some("-7/2"));
        assert_eq!(
            model.get("note").map(String::as_str),
            Some("\"escaped \"quote\" ok\"")
        );
    }

    #[test]
    fn test_worker_pool_config_and_cli_builders() {
        let z3_cfg = SmtWorkerPoolConfig::for_backend(SolverBackend::Z3);
        assert!(z3_cfg.validate().is_ok());
        let z3_cmd = z3_cfg.build_command();
        assert_eq!(z3_cmd.program, "z3");
        assert_eq!(z3_cmd.args, vec!["-in", "-smt2"]);

        let cvc5_cfg = SmtWorkerPoolConfig::for_backend(SolverBackend::Cvc5);
        assert!(cvc5_cfg.validate().is_ok());
        let cvc5_cmd = cvc5_cfg.build_command();
        assert_eq!(cvc5_cmd.program, "cvc5");
        assert_eq!(cvc5_cmd.args, vec!["--incremental", "--lang", "smt2"]);

        let ae_cfg = SmtWorkerPoolConfig::for_backend(SolverBackend::AltErgo);
        assert!(ae_cfg.validate().is_ok());
        let ae_cmd = ae_cfg.build_command();
        assert_eq!(ae_cmd.program, "alt-ergo");
        assert_eq!(
            ae_cmd.args,
            vec![
                "--input",
                "smtlib2",
                "--produce-models",
                "--steps-bound",
                "1000000",
                "--timelimit",
                "5"
            ]
        );

        let mut invalid_cfg = z3_cfg;
        invalid_cfg.worker_count = 0;
        assert!(invalid_cfg.validate().is_err());
    }

    #[test]
    fn test_deterministic_script_emission_independent_of_declaration_order() {
        let spec_a = SmtQuerySpec {
            query_id: String::from("lsm_compaction_order"),
            logic: SmtLogic::QfUf,
            rlimit: 400_000,
            timeout_ms: 2_500,
            declarations: vec![
                (String::from("level_b"), String::from("Int")),
                (String::from("level_a"), String::from("Int")),
            ],
            assertions: vec![String::from("(< level_a level_b)")],
            source_bindings: vec![],
        };
        let spec_b = SmtQuerySpec {
            declarations: vec![
                (String::from("level_a"), String::from("Int")),
                (String::from("level_b"), String::from("Int")),
            ],
            ..spec_a.clone()
        };

        assert_eq!(
            emit_smtlib2_script(&spec_a, SolverBackend::Z3),
            emit_smtlib2_script(&spec_b, SolverBackend::Z3)
        );
        assert_eq!(
            emit_smtlib2_script(&spec_a, SolverBackend::Cvc5),
            emit_smtlib2_script(&spec_b, SolverBackend::Cvc5)
        );
    }
}
