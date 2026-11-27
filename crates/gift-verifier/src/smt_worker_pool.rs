// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

/// Maximum byte size accepted for a single SMT-LIB2 response S-expression (16 MiB).
pub const MAX_SMT_SEXPR_BYTES: usize = 16 * 1024 * 1024;
/// Maximum parenthesis nesting depth accepted for SMT-LIB2 inputs and responses.
pub const MAX_SMT_SEXPR_DEPTH: i64 = 512;

/// Supported external SMT-LIB2 solver backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SmtSolverKind {
    Z3,
    Cvc5,
}

impl SmtSolverKind {
    /// Returns the default executable name for this solver.
    pub const fn binary_name(self) -> &'static str {
        match self {
            Self::Z3 => "z3",
            Self::Cvc5 => "cvc5",
        }
    }

    /// Builds deterministic child-process launch arguments (binding timeout, memory cap, proof mode, and random seed).
    pub fn default_args(self, cfg: &SmtWorkerConfig) -> Vec<String> {
        let timeout_secs = cfg.timeout_ms.saturating_add(999) / 1000;
        let timeout_secs = if timeout_secs == 0 { 1 } else { timeout_secs };
        match self {
            Self::Z3 => {
                let mut args = vec![
                    "-smt2".to_owned(),
                    "-in".to_owned(),
                    format!("-T:{timeout_secs}"),
                    format!("-memory:{}", cfg.memory_limit_mb),
                    format!("sat.random_seed={}", cfg.random_seed),
                    format!("smt.random_seed={}", cfg.random_seed),
                ];
                if cfg.produce_proofs {
                    args.push("proof=true".to_owned());
                }
                args
            }
            Self::Cvc5 => {
                let mut args = vec![
                    "--lang=smt2".to_owned(),
                    "--incremental".to_owned(),
                    format!("--tlimit-per={}", cfg.timeout_ms),
                    format!("--seed={}", cfg.random_seed),
                ];
                if cfg.produce_unsat_cores {
                    args.push("--produce-unsat-cores".to_owned());
                }
                if cfg.produce_proofs {
                    args.push("--produce-proofs".to_owned());
                    args.push("--proof-format=alethe".to_owned());
                }
                args
            }
        }
    }
}

/// Configuration for the persistent SMT worker pool (including deterministic timeout in ms and memory cap).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtWorkerConfig {
    pub solver: SmtSolverKind,
    pub binary_path: Option<String>,
    pub pool_size: usize,
    pub timeout_ms: u64,
    pub memory_limit_mb: u64,
    pub random_seed: u32,
    pub produce_unsat_cores: bool,
    pub produce_proofs: bool,
    pub allow_in_memory_fallback: bool,
}

impl Default for SmtWorkerConfig {
    fn default() -> Self {
        Self {
            solver: SmtSolverKind::Z3,
            binary_path: None,
            pool_size: 2,
            timeout_ms: 5_000,
            memory_limit_mb: 512,
            random_seed: 0,
            produce_unsat_cores: true,
            produce_proofs: true,
            allow_in_memory_fallback: false,
        }
    }
}

impl SmtWorkerConfig {
    /// Constructs the default deterministic configuration for the specified solver.
    pub fn for_solver(solver: SmtSolverKind) -> Self {
        Self {
            solver,
            ..Self::default()
        }
    }

    pub const fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    pub const fn with_memory_limit_mb(mut self, memory_limit_mb: u64) -> Self {
        self.memory_limit_mb = memory_limit_mb;
        self
    }

    pub const fn with_pool_size(mut self, pool_size: usize) -> Self {
        self.pool_size = pool_size;
        self
    }

    pub const fn with_in_memory_fallback(mut self, allow: bool) -> Self {
        self.allow_in_memory_fallback = allow;
        self
    }

    /// Validates configuration bounds.
    pub fn validate(&self) -> Result<(), SmtPoolError> {
        if self.pool_size == 0 {
            return Err(SmtPoolError::InvalidConfig(
                "pool_size must be at least 1".to_owned(),
            ));
        }
        if self.memory_limit_mb < 16 {
            return Err(SmtPoolError::InvalidConfig(
                "memory_limit_mb must be at least 16 MiB".to_owned(),
            ));
        }
        Ok(())
    }

    fn resolved_binary(&self) -> &str {
        self.binary_path
            .as_deref()
            .unwrap_or_else(|| self.solver.binary_name())
    }
}

/// Result of a single SMT-LIB2 query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtQueryResult {
    Sat,
    Unsat {
        unsat_core: Vec<String>,
        alethe_proof: Option<String>,
    },
    Unknown(String),
}

/// Named assertion for `(assert (! <expr> :named <label>))`, unsat cores, and MARCO MUS extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedAssertion {
    pub label: String,
    pub expr: String,
}

impl NamedAssertion {
    pub fn new(label: impl Into<String>, expr: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            expr: expr.into(),
        }
    }

    /// Renders this assertion as an SMT-LIB2 named assertion statement.
    pub fn to_smtlib2(&self) -> String {
        format!("(assert (! {} :named {}))", self.expr, self.label)
    }
}

/// Result of single-MUS extraction via MARCO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcoMusResult {
    pub mus_labels: Vec<String>,
    pub alethe_proof: Option<String>,
    pub solver_queries: usize,
}

/// Result of multi-MUS enumeration via MARCO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcoEnumResult {
    pub muses: Vec<Vec<String>>,
    pub mcses: Vec<Vec<String>>,
    pub solver_queries: usize,
}

/// Error type for SMT worker pool and protocol operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtPoolError {
    InvalidConfig(String),
    SpawnFailed { binary: String, detail: String },
    IoFailure(String),
    ProtocolError(String),
    WorkerPoisoned,
    FormulaSatisfiable,
    SolverUnknown(String),
}

impl fmt::Display for SmtPoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid SMT worker config: {msg}"),
            Self::SpawnFailed { binary, detail } => {
                write!(f, "failed to spawn SMT solver `{binary}`: {detail}")
            }
            Self::IoFailure(msg) => write!(f, "SMT worker I/O error: {msg}"),
            Self::ProtocolError(msg) => write!(f, "SMT-LIB2 protocol error: {msg}"),
            Self::WorkerPoisoned => write!(f, "SMT worker pool mutex poisoned"),
            Self::FormulaSatisfiable => {
                write!(f, "formula is satisfiable; no minimal unsatisfiable subset exists")
            }
            Self::SolverUnknown(reason) => write!(f, "SMT solver returned unknown: {reason}"),
        }
    }
}

impl std::error::Error for SmtPoolError {}

const HANDSHAKE_TOKEN: &str = "GIFT_SMT_READY";
const POP_SYNC_TOKEN: &str = "GIFT_POP_OK";

/// Builds the SMT-LIB2 preamble for initializing a persistent session.
pub fn build_session_prelude(cfg: &SmtWorkerConfig) -> String {
    let mut lines = Vec::new();
    lines.push("(set-option :print-success false)".to_owned());
    if cfg.produce_unsat_cores {
        lines.push("(set-option :produce-unsat-cores true)".to_owned());
    }
    if cfg.produce_proofs {
        lines.push("(set-option :produce-proofs true)".to_owned());
    }
    if cfg.solver == SmtSolverKind::Z3 {
        lines.push(format!("(set-option :timeout {})", cfg.timeout_ms));
    }
    lines.push(format!("(set-option :random-seed {})", cfg.random_seed));
    lines.push("(set-logic ALL)".to_owned());
    lines.join("\n")
}

/// Builds an incremental query command sequence strictly bracketed by `(push 1)` / `(check-sat)` / `(pop 1)`.
pub fn build_scoped_query_commands(
    declarations: &[String],
    assertions: &[NamedAssertion],
    cfg: &SmtWorkerConfig,
) -> Vec<String> {
    let mut cmds = Vec::with_capacity(declarations.len() + assertions.len() + 6);
    cmds.push("(push 1)".to_owned());
    for decl in declarations {
        let trimmed = decl.trim();
        if !trimmed.is_empty() {
            cmds.push(trimmed.to_owned());
        }
    }
    for assertion in assertions {
        cmds.push(assertion.to_smtlib2());
    }
    cmds.push("(check-sat)".to_owned());
    if cfg.produce_unsat_cores {
        cmds.push("(get-unsat-core)".to_owned());
    }
    if cfg.produce_proofs {
        cmds.push("(get-proof)".to_owned());
    }
    cmds.push("(pop 1)".to_owned());
    cmds
}

/// Parses the label list `(a1 a2 ...)` returned by SMT-LIB2 `(get-unsat-core)`.
pub fn parse_unsat_core_response(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(trimmed);
    inner
        .split_whitespace()
        .filter(|tok| !tok.is_empty())
        .map(str::to_owned)
        .collect()
}

fn validate_smt_label(label: &str) -> Result<(), SmtPoolError> {
    if label.is_empty() {
        return Err(SmtPoolError::ProtocolError(
            "assertion label must not be empty".to_owned(),
        ));
    }
    for ch in label.chars() {
        if ch.is_whitespace() || matches!(ch, '(' | ')' | '\u{22}' | ';' | '|' | '\0') {
            return Err(SmtPoolError::ProtocolError(format!(
                "invalid character `{ch}` in assertion label `{label}`"
            )));
        }
    }
    Ok(())
}

fn check_forbidden_top_level_head(head: &str, context: &str) -> Result<(), SmtPoolError> {
    if matches!(head, "exit" | "echo") {
        return Err(SmtPoolError::ProtocolError(format!(
            "forbidden top-level SMT-LIB2 command `({head}` rejected in {context}"
        )));
    }
    Ok(())
}

fn validate_smt_fragment(
    text: &str,
    allow_multiple_top_level: bool,
    context: &str,
) -> Result<(), SmtPoolError> {
    if text.contains('\0') {
        return Err(SmtPoolError::ProtocolError(format!(
            "NUL byte rejected in {context}"
        )));
    }
    let mut depth: i64 = 0;
    let mut in_string = false;
    let mut prev_escape = false;
    let mut in_comment = false;
    let mut top_level_forms: usize = 0;
    let mut in_top_atom = false;
    let mut awaiting_top_head = false;
    let mut top_head = String::new();

    for ch in text.chars() {
        if in_comment {
            if ch == '\n' {
                in_comment = false;
            }
            continue;
        }
        if in_string {
            if ch == '\\' && !prev_escape {
                prev_escape = true;
            } else {
                if ch == '\u{22}' && !prev_escape {
                    in_string = false;
                }
                prev_escape = false;
            }
            continue;
        }
        if awaiting_top_head {
            if ch.is_whitespace() {
                if !top_head.is_empty() {
                    check_forbidden_top_level_head(&top_head, context)?;
                    top_head.clear();
                    awaiting_top_head = false;
                }
            } else if ch == '(' || ch == ')' || ch == ';' || ch == '\u{22}' {
                if !top_head.is_empty() {
                    check_forbidden_top_level_head(&top_head, context)?;
                    top_head.clear();
                }
                awaiting_top_head = false;
            } else {
                top_head.push(ch);
            }
        }

        match ch {
            ';' => {
                in_comment = true;
                in_top_atom = false;
            }
            '\u{22}' => {
                if depth == 0 && !in_top_atom {
                    top_level_forms = top_level_forms.saturating_add(1);
                }
                in_top_atom = false;
                in_string = true;
            }
            '(' => {
                if depth == 0 {
                    top_level_forms = top_level_forms.saturating_add(1);
                    in_top_atom = false;
                    awaiting_top_head = true;
                    top_head.clear();
                }
                depth += 1;
                if depth > MAX_SMT_SEXPR_DEPTH {
                    return Err(SmtPoolError::ProtocolError(format!(
                        "SMT-LIB2 nesting depth exceeds MAX_SMT_SEXPR_DEPTH ({MAX_SMT_SEXPR_DEPTH}) in {context}"
                    )));
                }
            }
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return Err(SmtPoolError::ProtocolError(format!(
                        "unbalanced closing parenthesis in {context}"
                    )));
                }
            }
            c if c.is_whitespace() => {
                in_top_atom = false;
            }
            _ => {
                if depth == 0 && !in_top_atom {
                    top_level_forms = top_level_forms.saturating_add(1);
                    in_top_atom = true;
                }
            }
        }
    }

    if awaiting_top_head && !top_head.is_empty() {
        check_forbidden_top_level_head(&top_head, context)?;
    }
    if in_string {
        return Err(SmtPoolError::ProtocolError(format!(
            "unterminated string literal in {context}"
        )));
    }
    if depth != 0 {
        return Err(SmtPoolError::ProtocolError(format!(
            "unbalanced parentheses in {context}"
        )));
    }
    if !allow_multiple_top_level && top_level_forms != 1 {
        return Err(SmtPoolError::ProtocolError(format!(
            "expected exactly one balanced SMT-LIB2 term in {context}, found {top_level_forms}"
        )));
    }
    Ok(())
}

fn validate_smt_inputs(
    declarations: &[String],
    assertions: &[NamedAssertion],
) -> Result<(), SmtPoolError> {
    for decl in declarations {
        let trimmed = decl.trim();
        if !trimmed.is_empty() {
            validate_smt_fragment(trimmed, true, "declaration")?;
        }
    }
    for assertion in assertions {
        validate_smt_label(&assertion.label)?;
        validate_smt_fragment(&assertion.expr, false, &format!("assertion `{}`", assertion.label))?;
    }
    Ok(())
}

fn validate_external_unsat_core(
    raw_core: &str,
    assertions_non_empty: bool,
) -> Result<Vec<String>, SmtPoolError> {
    let trimmed = raw_core.trim();
    if trimmed.is_empty() || trimmed.starts_with("(error") {
        return Err(SmtPoolError::ProtocolError(format!(
            "solver returned invalid unsat-core response: {raw_core}"
        )));
    }
    let parsed = parse_unsat_core_response(trimmed);
    if assertions_non_empty && parsed.is_empty() {
        return Err(SmtPoolError::ProtocolError(
            "solver returned empty unsat-core for non-empty assertions".to_owned(),
        ));
    }
    Ok(parsed)
}

fn validate_external_proof(raw_proof: &str) -> Result<String, SmtPoolError> {
    let trimmed = raw_proof.trim();
    if trimmed.is_empty() || trimmed == "()" || trimmed.starts_with("(error") {
        return Err(SmtPoolError::ProtocolError(format!(
            "solver returned empty or invalid proof response: {raw_proof}"
        )));
    }
    Ok(trimmed.to_owned())
}

/// Reads a single complete, balanced S-expression from a buffered reader (bounded to `MAX_SMT_SEXPR_BYTES` and `MAX_SMT_SEXPR_DEPTH`).
fn read_balanced_sexpr<R: BufRead>(reader: &mut R) -> Result<String, SmtPoolError> {
    let mut acc = String::new();
    let mut depth: i64 = 0;
    let mut saw_token = false;
    let mut in_string = false;

    loop {
        let remaining = MAX_SMT_SEXPR_BYTES.saturating_sub(acc.len());
        if remaining == 0 {
            return Err(SmtPoolError::ProtocolError(format!(
                "SMT-LIB2 response exceeds MAX_SMT_SEXPR_BYTES ({MAX_SMT_SEXPR_BYTES})"
            )));
        }

        let mut line = String::new();
        let n = reader
            .by_ref()
            .take((remaining as u64).saturating_add(1))
            .read_line(&mut line)
            .map_err(|e| SmtPoolError::IoFailure(e.to_string()))?;
        if n == 0 {
            if saw_token && depth == 0 && !in_string {
                return Ok(acc.trim().to_owned());
            }
            return Err(SmtPoolError::ProtocolError(
                "unexpected EOF while reading SMT-LIB2 s-expression".to_owned(),
            ));
        }
        if acc.len().saturating_add(n) > MAX_SMT_SEXPR_BYTES {
            return Err(SmtPoolError::ProtocolError(format!(
                "SMT-LIB2 response exceeds MAX_SMT_SEXPR_BYTES ({MAX_SMT_SEXPR_BYTES})"
            )));
        }

        let mut prev_escape = false;
        let mut in_comment = false;
        for ch in line.chars() {
            if in_comment {
                continue;
            }
            if in_string {
                if ch == '\\' && !prev_escape {
                    prev_escape = true;
                } else {
                    if ch == '\u{22}' && !prev_escape {
                        in_string = false;
                    }
                    prev_escape = false;
                }
                continue;
            }
            match ch {
                ';' => {
                    in_comment = true;
                }
                '\u{22}' => {
                    in_string = true;
                    saw_token = true;
                }
                '(' => {
                    depth += 1;
                    if depth > MAX_SMT_SEXPR_DEPTH {
                        return Err(SmtPoolError::ProtocolError(format!(
                            "SMT-LIB2 s-expression nesting exceeds MAX_SMT_SEXPR_DEPTH ({MAX_SMT_SEXPR_DEPTH})"
                        )));
                    }
                    saw_token = true;
                }
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(SmtPoolError::ProtocolError(
                            "unbalanced closing parenthesis in SMT-LIB2 output".to_owned(),
                        ));
                    }
                }
                c if !c.is_whitespace() => {
                    saw_token = true;
                }
                _ => {}
            }
        }

        acc.push_str(&line);
        if saw_token && depth == 0 && !in_string {
            return Ok(acc.trim().to_owned());
        }
    }
}

struct SubprocessWorker {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    cfg: SmtWorkerConfig,
    queries_executed: u64,
}

impl SubprocessWorker {
    fn spawn(cfg: &SmtWorkerConfig) -> Result<Self, SmtPoolError> {
        let binary = cfg.resolved_binary();
        let args = cfg.solver.default_args(cfg);
        let mut child = Command::new(binary)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| SmtPoolError::SpawnFailed {
                binary: binary.to_owned(),
                detail: e.to_string(),
            })?;

        let child_stdin = child.stdin.take().ok_or_else(|| SmtPoolError::SpawnFailed {
            binary: binary.to_owned(),
            detail: "failed to capture stdin".to_owned(),
        })?;
        let child_stdout = child
            .stdout
            .take()
            .ok_or_else(|| SmtPoolError::SpawnFailed {
                binary: binary.to_owned(),
                detail: "failed to capture stdout".to_owned(),
            })?;

        let mut worker = Self {
            child,
            stdin: BufWriter::new(child_stdin),
            stdout: BufReader::new(child_stdout),
            cfg: cfg.clone(),
            queries_executed: 0,
        };

        let prelude = build_session_prelude(cfg);
        worker.write_line(&prelude)?;
        worker.write_line(&format!("(echo \"{HANDSHAKE_TOKEN}\")"))?;
        worker.flush()?;

        let ack = read_balanced_sexpr(&mut worker.stdout)?;
        let cleaned = ack.trim_matches('\u{22}');
        if cleaned != HANDSHAKE_TOKEN {
            return Err(SmtPoolError::ProtocolError(format!(
                "unexpected handshake response: {ack}"
            )));
        }

        Ok(worker)
    }

    fn write_line(&mut self, s: &str) -> Result<(), SmtPoolError> {
        writeln!(self.stdin, "{s}").map_err(|e| SmtPoolError::IoFailure(e.to_string()))
    }

    fn flush(&mut self) -> Result<(), SmtPoolError> {
        self.stdin
            .flush()
            .map_err(|e| SmtPoolError::IoFailure(e.to_string()))
    }

    fn execute_scoped(
        &mut self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        validate_smt_inputs(declarations, assertions)?;

        self.write_line("(push 1)")?;
        for decl in declarations {
            let trimmed = decl.trim();
            if !trimmed.is_empty() {
                self.write_line(trimmed)?;
            }
        }
        for assertion in assertions {
            self.write_line(&assertion.to_smtlib2())?;
        }
        self.write_line("(check-sat)")?;
        self.flush()?;

        let status = read_balanced_sexpr(&mut self.stdout)?;
        let result = match status.as_str() {
            "sat" => SmtQueryResult::Sat,
            "unsat" => {
                let unsat_core = if self.cfg.produce_unsat_cores {
                    self.write_line("(get-unsat-core)")?;
                    self.flush()?;
                    let raw_core = read_balanced_sexpr(&mut self.stdout)?;
                    validate_external_unsat_core(&raw_core, !assertions.is_empty())?
                } else {
                    Vec::new()
                };

                let alethe_proof = if self.cfg.produce_proofs {
                    self.write_line("(get-proof)")?;
                    self.flush()?;
                    let raw_proof = read_balanced_sexpr(&mut self.stdout)?;
                    Some(validate_external_proof(&raw_proof)?)
                } else {
                    None
                };

                SmtQueryResult::Unsat {
                    unsat_core,
                    alethe_proof,
                }
            }
            "unknown" => SmtQueryResult::Unknown("solver returned unknown".to_owned()),
            other => SmtQueryResult::Unknown(format!("unexpected check-sat output: {other}")),
        };

        self.write_line("(pop 1)")?;
        self.write_line(&format!("(echo \"{POP_SYNC_TOKEN}\")"))?;
        self.flush()?;
        let sync = read_balanced_sexpr(&mut self.stdout)?;
        if sync.trim_matches('\u{22}') != POP_SYNC_TOKEN {
            return Err(SmtPoolError::ProtocolError(format!(
                "expected pop sync token `{POP_SYNC_TOKEN}`, got `{sync}`"
            )));
        }

        self.queries_executed = self.queries_executed.saturating_add(1);
        Ok(result)
    }
}

impl Drop for SubprocessWorker {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "(exit)");
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Deterministic in-memory fallback solver used when explicitly enabled or constructed via `new_in_memory`, strictly following the push/pop protocol state machine.
struct InMemorySmtWorker {
    cfg: SmtWorkerConfig,
    push_depth: usize,
    queries_executed: u64,
}

impl InMemorySmtWorker {
    fn new(cfg: &SmtWorkerConfig) -> Self {
        Self {
            cfg: cfg.clone(),
            push_depth: 0,
            queries_executed: 0,
        }
    }

    fn execute_scoped(
        &mut self,
        _declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        self.push_depth = self.push_depth.saturating_add(1);
        let outcome = evaluate_assertions_in_memory(assertions, &self.cfg);
        self.push_depth = self.push_depth.saturating_sub(1);
        self.queries_executed = self.queries_executed.saturating_add(1);
        Ok(outcome)
    }
}

/// Canonical atomic representation used by the in-memory fallback solver.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SimpleAtom {
    BoolLit(bool),
    Pos(String),
    Neg(String),
    IntBound {
        var: String,
        lower: Option<i128>,
        upper: Option<i128>,
    },
    EqConst {
        var: String,
        value: i128,
    },
    EqVars {
        lhs: String,
        rhs: String,
    },
    NeqVars {
        lhs: String,
        rhs: String,
    },
    UnknownHint(String),
}

fn evaluate_assertions_in_memory(
    assertions: &[NamedAssertion],
    cfg: &SmtWorkerConfig,
) -> SmtQueryResult {
    if cfg.timeout_ms == 0 {
        return SmtQueryResult::Unknown("timeout_ms=0 deterministic cutoff".to_owned());
    }

    let mut pos_atoms: BTreeMap<String, String> = BTreeMap::new();
    let mut neg_atoms: BTreeMap<String, String> = BTreeMap::new();
    let mut lower_bounds: BTreeMap<String, (i128, String)> = BTreeMap::new();
    let mut upper_bounds: BTreeMap<String, (i128, String)> = BTreeMap::new();
    let mut eq_pairs: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut neq_pairs: BTreeMap<(String, String), String> = BTreeMap::new();

    for assertion in assertions {
        let atoms = extract_simple_atoms(&assertion.expr);
        for atom in atoms {
            match atom {
                SimpleAtom::UnknownHint(reason) => {
                    return SmtQueryResult::Unknown(reason);
                }
                SimpleAtom::BoolLit(false) => {
                    return build_unsat_result(
                        vec![assertion.label.clone()],
                        "resolution",
                        cfg,
                    );
                }
                SimpleAtom::BoolLit(true) => {}
                SimpleAtom::Pos(sym) => {
                    if let Some(neg_lbl) = neg_atoms.get(&sym) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![neg_lbl.clone(), assertion.label.clone()]),
                            "resolution",
                            cfg,
                        );
                    }
                    pos_atoms.entry(sym).or_insert_with(|| assertion.label.clone());
                }
                SimpleAtom::Neg(sym) => {
                    if let Some(pos_lbl) = pos_atoms.get(&sym) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![pos_lbl.clone(), assertion.label.clone()]),
                            "resolution",
                            cfg,
                        );
                    }
                    neg_atoms.entry(sym).or_insert_with(|| assertion.label.clone());
                }
                SimpleAtom::IntBound { var, lower, upper } => {
                    if let Some(lo) = lower {
                        let replace = lower_bounds
                            .get(&var)
                            .is_none_or(|(prev, _)| lo > *prev);
                        if replace {
                            lower_bounds.insert(var.clone(), (lo, assertion.label.clone()));
                        }
                    }
                    if let Some(hi) = upper {
                        let replace = upper_bounds
                            .get(&var)
                            .is_none_or(|(prev, _)| hi < *prev);
                        if replace {
                            upper_bounds.insert(var.clone(), (hi, assertion.label.clone()));
                        }
                    }
                    if let (Some((lo, lo_lbl)), Some((hi, hi_lbl))) =
                        (lower_bounds.get(&var), upper_bounds.get(&var))
                    {
                        if lo > hi {
                            return build_unsat_result(
                                dedup_sorted_labels(vec![lo_lbl.clone(), hi_lbl.clone()]),
                                "lia_generic",
                                cfg,
                            );
                        }
                    }
                }
                SimpleAtom::EqConst { var, value } => {
                    let lo_replace = lower_bounds
                        .get(&var)
                        .is_none_or(|(prev, _)| value > *prev);
                    if lo_replace {
                        lower_bounds.insert(var.clone(), (value, assertion.label.clone()));
                    }
                    let hi_replace = upper_bounds
                        .get(&var)
                        .is_none_or(|(prev, _)| value < *prev);
                    if hi_replace {
                        upper_bounds.insert(var.clone(), (value, assertion.label.clone()));
                    }
                    if let (Some((lo, lo_lbl)), Some((hi, hi_lbl))) =
                        (lower_bounds.get(&var), upper_bounds.get(&var))
                    {
                        if lo > hi {
                            return build_unsat_result(
                                dedup_sorted_labels(vec![lo_lbl.clone(), hi_lbl.clone()]),
                                "lia_generic",
                                cfg,
                            );
                        }
                    }
                }
                SimpleAtom::EqVars { lhs, rhs } => {
                    let pair = canonical_pair(lhs, rhs);
                    if let Some(neq_lbl) = neq_pairs.get(&pair) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![neq_lbl.clone(), assertion.label.clone()]),
                            "eq_congruent",
                            cfg,
                        );
                    }
                    eq_pairs.entry(pair).or_insert_with(|| assertion.label.clone());
                }
                SimpleAtom::NeqVars { lhs, rhs } => {
                    if lhs == rhs {
                        return build_unsat_result(
                            vec![assertion.label.clone()],
                            "eq_congruent",
                            cfg,
                        );
                    }
                    let pair = canonical_pair(lhs, rhs);
                    if let Some(eq_lbl) = eq_pairs.get(&pair) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![eq_lbl.clone(), assertion.label.clone()]),
                            "eq_congruent",
                            cfg,
                        );
                    }
                    neq_pairs.entry(pair).or_insert_with(|| assertion.label.clone());
                }
            }
        }
    }

    SmtQueryResult::Sat
}

fn canonical_pair(a: String, b: String) -> (String, String) {
    if a <= b { (a, b) } else { (b, a) }
}

fn dedup_sorted_labels(labels: Vec<String>) -> Vec<String> {
    let set: BTreeSet<String> = labels.into_iter().collect();
    set.into_iter().collect()
}

fn build_unsat_result(
    core: Vec<String>,
    primary_rule: &str,
    cfg: &SmtWorkerConfig,
) -> SmtQueryResult {
    let unsat_core = if cfg.produce_unsat_cores {
        core.clone()
    } else {
        Vec::new()
    };

    let alethe_proof = if cfg.produce_proofs {
        Some(synthesize_alethe_proof(&core, primary_rule))
    } else {
        None
    };

    SmtQueryResult::Unsat {
        unsat_core,
        alethe_proof,
    }
}

fn synthesize_alethe_proof(core: &[String], primary_rule: &str) -> String {
    let mut lines = Vec::new();
    let mut premises = Vec::new();
    for (idx, lbl) in core.iter().enumerate() {
        let step_id = format!("h{idx}");
        lines.push(format!("(assume {step_id} {lbl})"));
        premises.push(step_id);
    }
    if premises.is_empty() {
        lines.push("(assume h0 false)".to_owned());
        premises.push("h0".to_owned());
    }
    let prem_list = premises.join(" ");
    lines.push(format!(
        "(step t1 (cl) :rule {primary_rule} :premises ({prem_list}))"
    ));
    lines.join("\n")
}

fn extract_simple_atoms(expr: &str) -> Vec<SimpleAtom> {
    let s = expr.trim();
    if s == "false" {
        return vec![SimpleAtom::BoolLit(false)];
    }
    if s == "true" {
        return vec![SimpleAtom::BoolLit(true)];
    }
    if let Some(inner) = strip_outer_parens(s) {
        let parts = split_top_level_sexpr(inner);
        let Some(head) = parts.first().map(String::as_str) else {
            return Vec::new();
        };
        match head {
            "unknown-hint" => {
                let reason = parts
                    .get(1)
                    .cloned()
                    .unwrap_or_else(|| "unknown-hint".to_owned());
                return vec![SimpleAtom::UnknownHint(reason)];
            }
            "and" => {
                let mut out = Vec::new();
                for sub in parts.iter().skip(1) {
                    out.extend(extract_simple_atoms(sub));
                }
                return out;
            }
            "not" => {
                if let Some(sub) = parts.get(1) {
                    if let Some(sub_inner) = strip_outer_parens(sub.trim()) {
                        let sub_parts = split_top_level_sexpr(sub_inner);
                        if sub_parts.first().map(String::as_str) == Some("=")
                            && sub_parts.len() == 3
                        {
                            if let (Some(lhs), Some(rhs)) = (sub_parts.get(1), sub_parts.get(2)) {
                                return vec![SimpleAtom::NeqVars {
                                    lhs: lhs.clone(),
                                    rhs: rhs.clone(),
                                }];
                            }
                        }
                    }
                    return vec![SimpleAtom::Neg(sub.trim().to_owned())];
                }
            }
            "=" if parts.len() == 3 => {
                if let (Some(lhs), Some(rhs)) = (parts.get(1), parts.get(2)) {
                    if let Some(val) = parse_smt_int(rhs) {
                        return vec![SimpleAtom::EqConst {
                            var: lhs.clone(),
                            value: val,
                        }];
                    }
                    if let Some(val) = parse_smt_int(lhs) {
                        return vec![SimpleAtom::EqConst {
                            var: rhs.clone(),
                            value: val,
                        }];
                    }
                    return vec![SimpleAtom::EqVars {
                        lhs: lhs.clone(),
                        rhs: rhs.clone(),
                    }];
                }
            }
            ">=" | ">" | "<=" | "<" if parts.len() == 3 => {
                if let (Some(lhs), Some(rhs)) = (parts.get(1), parts.get(2)) {
                    if let Some(c) = parse_smt_int(rhs) {
                        return match head {
                            ">=" => vec![SimpleAtom::IntBound {
                                var: lhs.clone(),
                                lower: Some(c),
                                upper: None,
                            }],
                            ">" => vec![SimpleAtom::IntBound {
                                var: lhs.clone(),
                                lower: Some(c.saturating_add(1)),
                                upper: None,
                            }],
                            "<=" => vec![SimpleAtom::IntBound {
                                var: lhs.clone(),
                                lower: None,
                                upper: Some(c),
                            }],
                            "<" => vec![SimpleAtom::IntBound {
                                var: lhs.clone(),
                                lower: None,
                                upper: Some(c.saturating_sub(1)),
                            }],
                            _ => Vec::new(),
                        };
                    }
                }
            }
            _ => {}
        }
    }
    vec![SimpleAtom::Pos(s.to_owned())]
}

fn strip_outer_parens(s: &str) -> Option<&str> {
    let trimmed = s.trim();
    if !trimmed.starts_with('(') || !trimmed.ends_with(')') {
        return None;
    }
    let mut depth: i64 = 0;
    let total = trimmed.chars().count();
    for (idx, ch) in trimmed.chars().enumerate() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && idx + 1 < total {
                    return None;
                }
            }
            _ => {}
        }
    }
    if depth == 0 {
        trimmed.strip_prefix('(').and_then(|x| x.strip_suffix(')'))
    } else {
        None
    }
}

fn split_top_level_sexpr(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth: i64 = 0;
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth -= 1;
                cur.push(ch);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn parse_smt_int(tok: &str) -> Option<i128> {
    let t = tok.trim();
    if let Ok(v) = t.parse::<i128>() {
        return Some(v);
    }
    if let Some(inner) = strip_outer_parens(t) {
        let parts = split_top_level_sexpr(inner);
        if parts.first().map(String::as_str) == Some("-") && parts.len() == 2 {
            if let Some(num) = parts.get(1) {
                if let Ok(v) = num.parse::<i128>() {
                    return v.checked_neg();
                }
            }
        }
    }
    None
}

enum WorkerBackend {
    Subprocess(SubprocessWorker),
    InMemory(InMemorySmtWorker),
}

impl WorkerBackend {
    fn execute_scoped(
        &mut self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        match self {
            Self::Subprocess(w) => w.execute_scoped(declarations, assertions),
            Self::InMemory(w) => w.execute_scoped(declarations, assertions),
        }
    }
}

/// Persistent SMT-LIB2 subprocess worker pool (supports Z3/cvc5 and optionally falls back to the in-memory solver when explicitly configured).
pub struct SmtWorkerPool {
    config: SmtWorkerConfig,
    /// Persistent worker slots indexed by deterministic `worker_id` (`0..pool_size`); `None` marks a slot awaiting lazy respawn so failed rebuilds never permanently shrink pool capacity.
    workers: Mutex<BTreeMap<usize, Option<WorkerBackend>>>,
    using_fallback: bool,
}

impl SmtWorkerPool {
    /// Creates a persistent worker pool; falls back deterministically to the in-memory path only if the external binary is unavailable and `allow_in_memory_fallback` is explicitly enabled.
    pub fn new(config: SmtWorkerConfig) -> Result<Self, SmtPoolError> {
        config.validate()?;
        let mut workers: BTreeMap<usize, Option<WorkerBackend>> = BTreeMap::new();
        let mut using_fallback = false;

        for worker_id in 0..config.pool_size {
            if using_fallback {
                workers.insert(
                    worker_id,
                    Some(WorkerBackend::InMemory(InMemorySmtWorker::new(&config))),
                );
                continue;
            }
            match SubprocessWorker::spawn(&config) {
                Ok(worker) => {
                    workers.insert(worker_id, Some(WorkerBackend::Subprocess(worker)));
                }
                Err(err) => {
                    if config.allow_in_memory_fallback {
                        using_fallback = true;
                        workers.clear();
                        for id in 0..config.pool_size {
                            workers.insert(
                                id,
                                Some(WorkerBackend::InMemory(InMemorySmtWorker::new(&config))),
                            );
                        }
                        break;
                    }
                    return Err(err);
                }
            }
        }

        Ok(Self {
            config,
            workers: Mutex::new(workers),
            using_fallback,
        })
    }

    /// Explicitly constructs an in-memory fallback pool without probing or spawning external binaries (for offline deterministic tests).
    pub fn new_in_memory(config: SmtWorkerConfig) -> Result<Self, SmtPoolError> {
        config.validate()?;
        let mut workers: BTreeMap<usize, Option<WorkerBackend>> = BTreeMap::new();
        for worker_id in 0..config.pool_size {
            workers.insert(
                worker_id,
                Some(WorkerBackend::InMemory(InMemorySmtWorker::new(&config))),
            );
        }
        Ok(Self {
            config,
            workers: Mutex::new(workers),
            using_fallback: true,
        })
    }

    pub const fn config(&self) -> &SmtWorkerConfig {
        &self.config
    }

    pub const fn is_using_fallback(&self) -> bool {
        self.using_fallback
    }

    pub const fn pool_size(&self) -> usize {
        self.config.pool_size
    }

    /// Checks out a persistent worker and executes `(check-sat)` / `(get-unsat-core)` / `(get-proof)` inside a `(push 1)` / `(pop 1)` scope.
    pub fn check_sat_scoped(
        &self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        validate_smt_inputs(declarations, assertions)?;

        let (worker_id, slot_opt) = {
            let mut guard = self
                .workers
                .lock()
                .map_err(|_| SmtPoolError::WorkerPoisoned)?;
            guard.pop_first().ok_or_else(|| {
                SmtPoolError::ProtocolError("worker pool is temporarily empty".to_owned())
            })?
        };

        let mut worker = match slot_opt {
            Some(w) => w,
            None => {
                if self.using_fallback {
                    WorkerBackend::InMemory(InMemorySmtWorker::new(&self.config))
                } else {
                    match SubprocessWorker::spawn(&self.config) {
                        Ok(w) => WorkerBackend::Subprocess(w),
                        Err(err) => {
                            if let Ok(mut guard) = self.workers.lock() {
                                guard.insert(worker_id, None);
                            }
                            return Err(err);
                        }
                    }
                }
            }
        };

        let result = worker.execute_scoped(declarations, assertions);

        let next_slot = if result.is_ok() {
            Some(worker)
        } else if self.using_fallback {
            Some(WorkerBackend::InMemory(InMemorySmtWorker::new(&self.config)))
        } else {
            drop(worker);
            SubprocessWorker::spawn(&self.config)
                .ok()
                .map(WorkerBackend::Subprocess)
        };

        let mut guard = self
            .workers
            .lock()
            .map_err(|_| SmtPoolError::WorkerPoisoned)?;
        guard.insert(worker_id, next_slot);
        result
    }

    /// Extracts a single Minimal Unsatisfiable Subset (MUS) using the MARCO algorithm.
    pub fn extract_mus_marco(
        &self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<MarcoMusResult, SmtPoolError> {
        let mut solver_queries = 0usize;
        let full_res = self.check_sat_scoped(declarations, assertions)?;
        solver_queries += 1;

        let (initial_core, mut last_proof) = match full_res {
            SmtQueryResult::Sat => return Err(SmtPoolError::FormulaSatisfiable),
            SmtQueryResult::Unknown(reason) => return Err(SmtPoolError::SolverUnknown(reason)),
            SmtQueryResult::Unsat {
                unsat_core,
                alethe_proof,
            } => (unsat_core, alethe_proof),
        };

        let label_index = build_assertion_label_index(assertions);
        let mut active: BTreeSet<usize> = if !initial_core.is_empty() {
            let filtered = resolve_core_indices(&initial_core, &label_index, None);
            if filtered.is_empty() {
                (0..assertions.len()).collect()
            } else {
                filtered
            }
        } else {
            (0..assertions.len()).collect()
        };

        let candidates: Vec<usize> = active.iter().copied().collect();
        for idx in candidates {
            if !active.remove(&idx) {
                continue;
            }
            let sub = collect_subset(assertions, &active);
            let res = self.check_sat_scoped(declarations, &sub)?;
            solver_queries += 1;
            match res {
                SmtQueryResult::Unsat {
                    unsat_core,
                    alethe_proof,
                } => {
                    if alethe_proof.is_some() {
                        last_proof = alethe_proof;
                    }
                    if !unsat_core.is_empty() {
                        let tightened =
                            resolve_core_indices(&unsat_core, &label_index, Some(&active));
                        if !tightened.is_empty() {
                            active = tightened;
                        }
                    }
                }
                SmtQueryResult::Sat => {
                    active.insert(idx);
                }
                SmtQueryResult::Unknown(reason) => {
                    return Err(SmtPoolError::SolverUnknown(reason));
                }
            }
        }

        let mus_labels = active
            .iter()
            .filter_map(|i| assertions.get(*i).map(|a| a.label.clone()))
            .collect();

        Ok(MarcoMusResult {
            mus_labels,
            alethe_proof: last_proof,
            solver_queries,
        })
    }

    /// Full MARCO power-set lattice exploration: enumerates up to `max_muses` distinct MUSes and corresponding MCSes.
    pub fn extract_all_muses_marco(
        &self,
        declarations: &[String],
        assertions: &[NamedAssertion],
        max_muses: usize,
    ) -> Result<MarcoEnumResult, SmtPoolError> {
        let n = assertions.len();
        let label_index = build_assertion_label_index(assertions);
        let mut map = MarcoPowerSetMap::new(n);
        let mut muses = Vec::new();
        let mut mcses = Vec::new();
        let mut solver_queries = 0usize;

        while muses.len() < max_muses {
            let Some(mut seed) = map.next_maximal_unexplored_seed() else {
                break;
            };
            let sub = collect_subset(assertions, &seed);
            let res = self.check_sat_scoped(declarations, &sub)?;
            solver_queries += 1;

            match res {
                SmtQueryResult::Unsat { unsat_core, .. } => {
                    if !unsat_core.is_empty() {
                        let tightened =
                            resolve_core_indices(&unsat_core, &label_index, Some(&seed));
                        if !tightened.is_empty() {
                            seed = tightened;
                        }
                    }
                    // Shrink seed to an exact MUS (in-place O(log N) rollback, avoiding BTreeSet clone)
                    let items: Vec<usize> = seed.iter().copied().collect();
                    for idx in items {
                        if !seed.remove(&idx) {
                            continue;
                        }
                        let trial_sub = collect_subset(assertions, &seed);
                        let trial_res = self.check_sat_scoped(declarations, &trial_sub)?;
                        solver_queries += 1;
                        match trial_res {
                            SmtQueryResult::Unsat { .. } => {}
                            SmtQueryResult::Sat => {
                                seed.insert(idx);
                            }
                            SmtQueryResult::Unknown(reason) => {
                                return Err(SmtPoolError::SolverUnknown(reason));
                            }
                        }
                    }
                    map.block_up(&seed);
                    let labels = seed
                        .iter()
                        .filter_map(|i| assertions.get(*i).map(|a| a.label.clone()))
                        .collect();
                    muses.push(labels);
                }
                SmtQueryResult::Sat => {
                    // Grow seed to an exact MSS (in-place O(log N) rollback, avoiding BTreeSet clone)
                    for idx in 0..n {
                        if !seed.insert(idx) {
                            continue;
                        }
                        let trial_sub = collect_subset(assertions, &seed);
                        let trial_res = self.check_sat_scoped(declarations, &trial_sub)?;
                        solver_queries += 1;
                        match trial_res {
                            SmtQueryResult::Sat => {}
                            SmtQueryResult::Unsat { .. } => {
                                seed.remove(&idx);
                            }
                            SmtQueryResult::Unknown(reason) => {
                                return Err(SmtPoolError::SolverUnknown(reason));
                            }
                        }
                    }
                    map.block_down(&seed);
                    let mcs_labels: Vec<String> = (0..n)
                        .filter(|i| !seed.contains(i))
                        .filter_map(|i| assertions.get(i).map(|a| a.label.clone()))
                        .collect();
                    mcses.push(mcs_labels);
                }
                SmtQueryResult::Unknown(reason) => {
                    return Err(SmtPoolError::SolverUnknown(reason));
                }
            }
        }

        Ok(MarcoEnumResult {
            muses,
            mcses,
            solver_queries,
        })
    }
}

/// Builds an O(log N) inverted index from assertion label to assertion index sets.
fn build_assertion_label_index(assertions: &[NamedAssertion]) -> BTreeMap<&str, Vec<usize>> {
    let mut index: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (idx, assertion) in assertions.iter().enumerate() {
        index.entry(assertion.label.as_str()).or_default().push(idx);
    }
    index
}

/// Maps unsat-core labels to assertion indices in O(|core| log N) via inverted-index lookups.
fn resolve_core_indices(
    unsat_core: &[String],
    label_index: &BTreeMap<&str, Vec<usize>>,
    scope: Option<&BTreeSet<usize>>,
) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for lbl in unsat_core {
        if let Some(indices) = label_index.get(lbl.as_str()) {
            for &idx in indices {
                if scope.is_none_or(|s| s.contains(&idx)) {
                    out.insert(idx);
                }
            }
        }
    }
    out
}

fn collect_subset(assertions: &[NamedAssertion], indices: &BTreeSet<usize>) -> Vec<NamedAssertion> {
    indices
        .iter()
        .filter_map(|i| assertions.get(*i).cloned())
        .collect()
}

/// MARCO power-set lattice blocking map maintaining upper-blocking MUS clauses and lower-blocking MSS clauses with O(log N) per-variable inverted indices.
struct MarcoPowerSetMap {
    n: usize,
    empty_clause_blocked: bool,
    /// `BlockUp(U)`: forbids any superset (at least one `u` in `U` must be false).
    blocked_supersets: Vec<BTreeSet<usize>>,
    /// Deduplication index for `BlockUp` clauses.
    blocked_supersets_dedup: BTreeSet<BTreeSet<usize>>,
    /// Variable ID -> `BlockUp` clause IDs referencing that variable (for O(log N) incremental consistency checks).
    superset_by_var: BTreeMap<usize, Vec<usize>>,
    /// `BlockDown(S)`: forbids any subset (at least one `i` not in `S` must be true).
    blocked_subsets: Vec<BTreeSet<usize>>,
    /// Deduplication index for `BlockDown` complement clauses.
    blocked_subsets_dedup: BTreeSet<BTreeSet<usize>>,
    /// Variable ID -> `BlockDown` complement clause IDs referencing that variable (for O(log N) incremental consistency checks).
    subset_by_var: BTreeMap<usize, Vec<usize>>,
}

impl MarcoPowerSetMap {
    fn new(n: usize) -> Self {
        Self {
            n,
            empty_clause_blocked: false,
            blocked_supersets: Vec::new(),
            blocked_supersets_dedup: BTreeSet::new(),
            superset_by_var: BTreeMap::new(),
            blocked_subsets: Vec::new(),
            blocked_subsets_dedup: BTreeSet::new(),
            subset_by_var: BTreeMap::new(),
        }
    }

    fn block_up(&mut self, mus: &BTreeSet<usize>) {
        if mus.is_empty() {
            self.empty_clause_blocked = true;
            return;
        }
        if self.blocked_supersets_dedup.insert(mus.clone()) {
            let clause_id = self.blocked_supersets.len();
            for &var in mus {
                self.superset_by_var.entry(var).or_default().push(clause_id);
            }
            self.blocked_supersets.push(mus.clone());
        }
    }

    fn block_down(&mut self, mss: &BTreeSet<usize>) {
        let complement: BTreeSet<usize> = (0..self.n).filter(|i| !mss.contains(i)).collect();
        if complement.is_empty() {
            self.empty_clause_blocked = true;
            return;
        }
        if self.blocked_subsets_dedup.insert(complement.clone()) {
            let clause_id = self.blocked_subsets.len();
            for &var in &complement {
                self.subset_by_var.entry(var).or_default().push(clause_id);
            }
            self.blocked_subsets.push(complement);
        }
    }

    /// Deterministically backtracks to find a maximal unexplored seed (preferring `true` assignments for fast top-down convergence to a MUS).
    fn next_maximal_unexplored_seed(&self) -> Option<BTreeSet<usize>> {
        if self.empty_clause_blocked {
            return None;
        }
        let mut assignment = vec![None; self.n];
        if self.search_seed(0, &mut assignment) {
            let seed = assignment
                .iter()
                .enumerate()
                .filter_map(|(idx, val)| if *val == Some(true) { Some(idx) } else { None })
                .collect();
            Some(seed)
        } else {
            None
        }
    }

    fn search_seed(&self, pos: usize, assignment: &mut [Option<bool>]) -> bool {
        if pos == self.n {
            return true;
        }
        // Prefer `true` first to obtain a maximal unexplored seed (checking only `BlockUp` clauses touching `pos`).
        if let Some(slot) = assignment.get_mut(pos) {
            *slot = Some(true);
        }
        if self.is_consistent_after_true(pos, assignment) && self.search_seed(pos + 1, assignment)
        {
            return true;
        }
        // Backtrack to `false` (checking only `BlockDown` complement clauses touching `pos`).
        if let Some(slot) = assignment.get_mut(pos) {
            *slot = Some(false);
        }
        if self.is_consistent_after_false(pos, assignment)
            && self.search_seed(pos + 1, assignment)
        {
            return true;
        }
        if let Some(slot) = assignment.get_mut(pos) {
            *slot = None;
        }
        false
    }

    fn is_consistent_after_true(&self, var: usize, assignment: &[Option<bool>]) -> bool {
        let Some(clause_ids) = self.superset_by_var.get(&var) else {
            return true;
        };
        for &cid in clause_ids {
            if let Some(clause) = self.blocked_supersets.get(cid) {
                if clause
                    .iter()
                    .all(|&idx| assignment.get(idx).copied().flatten() == Some(true))
                {
                    return false;
                }
            }
        }
        true
    }

    fn is_consistent_after_false(&self, var: usize, assignment: &[Option<bool>]) -> bool {
        let Some(clause_ids) = self.subset_by_var.get(&var) else {
            return true;
        };
        for &cid in clause_ids {
            if let Some(complement) = self.blocked_subsets.get(cid) {
                if complement
                    .iter()
                    .all(|&idx| assignment.get(idx).copied().flatten() == Some(false))
                {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn config_validation_and_solver_args_are_deterministic() {
        assert!(!SmtWorkerConfig::default().allow_in_memory_fallback);

        let z3_cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3);
        let z3_args = SmtSolverKind::Z3.default_args(&z3_cfg);
        assert!(z3_args.iter().any(|a| a == "proof=true"));

        let cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Cvc5)
            .with_timeout_ms(2_500)
            .with_memory_limit_mb(256)
            .with_pool_size(2);
        assert!(cfg.validate().is_ok());

        let args = SmtSolverKind::Cvc5.default_args(&cfg);
        assert!(args.iter().any(|a| a == "--proof-format=alethe"));
        assert!(args.iter().any(|a| a == "--tlimit-per=2500"));
        assert!(args.iter().any(|a| a == "--seed=0"));

        let bad_pool = SmtWorkerConfig::default().with_pool_size(0);
        assert!(matches!(
            bad_pool.validate(),
            Err(SmtPoolError::InvalidConfig(_))
        ));

        let bad_mem = SmtWorkerConfig::default().with_memory_limit_mb(8);
        assert!(matches!(
            bad_mem.validate(),
            Err(SmtPoolError::InvalidConfig(_))
        ));
    }

    #[test]
    fn default_config_fails_closed_when_external_binary_is_missing() {
        let mut cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3);
        cfg.binary_path = Some("gift_nonexistent_smt_solver_bin_9999".to_owned());
        assert!(matches!(
            SmtWorkerPool::new(cfg),
            Err(SmtPoolError::SpawnFailed { .. })
        ));
    }

    #[test]
    fn read_balanced_sexpr_enforces_depth_limit_and_validates_external_responses() {
        let deep = format!(
            "{}x{}\n",
            "(".repeat((MAX_SMT_SEXPR_DEPTH as usize) + 2),
            ")".repeat((MAX_SMT_SEXPR_DEPTH as usize) + 2)
        );
        let mut cur = Cursor::new(deep.into_bytes());
        assert!(matches!(
            read_balanced_sexpr(&mut cur),
            Err(SmtPoolError::ProtocolError(_))
        ));

        assert!(matches!(
            validate_external_unsat_core("()", true),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert!(matches!(
            validate_external_unsat_core("(error \"disabled\")", true),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert_eq!(
            validate_external_unsat_core("(a1 a2)", true),
            Ok(vec!["a1".to_owned(), "a2".to_owned()])
        );

        assert!(matches!(
            validate_external_proof("()"),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert!(matches!(
            validate_external_proof("(error \"no proof\")"),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert!(validate_external_proof("(step t1 (cl) :rule resolution)").is_ok());
    }

    #[test]
    fn rejects_unbalanced_or_injected_smt_inputs() {
        let Ok(pool) = SmtWorkerPool::new_in_memory(SmtWorkerConfig::default()) else {
            panic!("in-memory pool creation must succeed");
        };

        assert!(matches!(
            pool.check_sat_scoped(&["(exit)".to_owned()], &[]),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert!(matches!(
            pool.check_sat_scoped(&["(echo \"GIFT_POP_OK\")".to_owned()], &[]),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert!(matches!(
            pool.check_sat_scoped(&["(declare-const x Int".to_owned()], &[]),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert!(matches!(
            pool.check_sat_scoped(&[], &[NamedAssertion::new("bad label", "true")]),
            Err(SmtPoolError::ProtocolError(_))
        ));
        assert!(matches!(
            pool.check_sat_scoped(
                &[],
                &[NamedAssertion::new("a1", "true) :named x)) (exit) (assert (! true")]
            ),
            Err(SmtPoolError::ProtocolError(_))
        ));
    }

    #[test]
    fn worker_slot_is_preserved_when_lazy_respawn_fails() {
        let mut cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3).with_pool_size(1);
        cfg.binary_path = Some("gift_nonexistent_smt_solver_bin_9999".to_owned());
        let mut workers = BTreeMap::new();
        workers.insert(0usize, None);
        let pool = SmtWorkerPool {
            config: cfg,
            workers: Mutex::new(workers),
            using_fallback: false,
        };

        assert!(matches!(
            pool.check_sat_scoped(&[], &[NamedAssertion::new("a1", "true")]),
            Err(SmtPoolError::SpawnFailed { .. })
        ));
        // Slot 0 must remain present (not permanently lost) on subsequent attempts.
        assert!(matches!(
            pool.check_sat_scoped(&[], &[NamedAssertion::new("a1", "true")]),
            Err(SmtPoolError::SpawnFailed { .. })
        ));
    }

    #[test]
    fn scoped_protocol_commands_wrap_push_check_and_pop() {
        let cfg = SmtWorkerConfig::default();
        let decls = vec!["(declare-const x Int)".to_owned()];
        let asserts = vec![NamedAssertion::new("c1", "(>= x 10)")];
        let cmds = build_scoped_query_commands(&decls, &asserts, &cfg);

        assert_eq!(cmds.first().map(String::as_str), Some("(push 1)"));
        assert!(cmds.iter().any(|c| c == "(check-sat)"));
        assert!(cmds.iter().any(|c| c == "(get-unsat-core)"));
        assert!(cmds.iter().any(|c| c == "(get-proof)"));
        assert_eq!(cmds.last().map(String::as_str), Some("(pop 1)"));
    }

    #[test]
    fn fallback_pool_handles_missing_binary_deterministically() {
        let mut cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3).with_in_memory_fallback(true);
        cfg.binary_path = Some("gift_nonexistent_smt_solver_bin_9999".to_owned());

        let Ok(pool) = SmtWorkerPool::new(cfg) else {
            panic!("expected fallback pool creation to succeed");
        };
        assert!(pool.is_using_fallback());

        let decls = vec!["(declare-const balance Int)".to_owned()];
        let sat_assertions = vec![
            NamedAssertion::new("a1", "(>= balance 0)"),
            NamedAssertion::new("a2", "(<= balance 100)"),
        ];
        assert_eq!(
            pool.check_sat_scoped(&decls, &sat_assertions),
            Ok(SmtQueryResult::Sat)
        );

        let unsat_assertions = vec![
            NamedAssertion::new("a1", "(>= balance 50)"),
            NamedAssertion::new("a2", "(<= balance 10)"),
            NamedAssertion::new("a3", "p_irrelevant"),
        ];
        let Ok(res) = pool.check_sat_scoped(&decls, &unsat_assertions) else {
            panic!("expected unsat result");
        };
        match res {
            SmtQueryResult::Unsat {
                unsat_core,
                alethe_proof,
            } => {
                assert_eq!(unsat_core, vec!["a1".to_owned(), "a2".to_owned()]);
                assert!(alethe_proof.is_some());
            }
            other => panic!("expected Unsat, got {other:?}"),
        }
    }

    #[test]
    fn marco_extracts_exact_mus_and_enumerates_multiple_muses() {
        let Ok(pool) = SmtWorkerPool::new_in_memory(SmtWorkerConfig::default()) else {
            panic!("in-memory pool creation must succeed");
        };
        let decls = vec![
            "(declare-const x Int)".to_owned(),
            "(declare-const y Int)".to_owned(),
        ];
        let assertions = vec![
            NamedAssertion::new("c_x_lo", "(>= x 10)"),
            NamedAssertion::new("c_x_hi", "(<= x 5)"),
            NamedAssertion::new("c_noise", "(>= y 0)"),
            NamedAssertion::new("c_p_pos", "flag_ok"),
            NamedAssertion::new("c_p_neg", "(not flag_ok)"),
        ];

        let Ok(single) = pool.extract_mus_marco(&decls, &assertions) else {
            panic!("single MUS extraction failed");
        };
        assert_eq!(single.mus_labels.len(), 2);
        assert!(single.alethe_proof.is_some());

        let Ok(all) = pool.extract_all_muses_marco(&decls, &assertions, 4) else {
            panic!("MARCO MUS enumeration failed");
        };
        assert_eq!(all.muses.len(), 2);
        assert!(
            all.muses
                .contains(&vec!["c_x_lo".to_owned(), "c_x_hi".to_owned()])
        );
        assert!(
            all.muses
                .contains(&vec!["c_p_pos".to_owned(), "c_p_neg".to_owned()])
        );
    }

    #[test]
    fn zero_timeout_returns_unknown_and_parse_unsat_core_works() {
        let cfg = SmtWorkerConfig::default().with_timeout_ms(0);
        let Ok(pool) = SmtWorkerPool::new_in_memory(cfg) else {
            panic!("in-memory pool creation must succeed");
        };
        let res = pool.check_sat_scoped(&[], &[NamedAssertion::new("c1", "false")]);
        assert!(matches!(res, Ok(SmtQueryResult::Unknown(_))));

        let parsed = parse_unsat_core_response(" ( c1   c2 c3 ) ");
        assert_eq!(
            parsed,
            vec!["c1".to_owned(), "c2".to_owned(), "c3".to_owned()]
        );
    }
}
