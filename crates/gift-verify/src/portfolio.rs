// SPDX-License-Identifier: MPL-2.0
//! Multi-engine SMT solver portfolio (`SolverPortfolio`) closing `GAP-P0-1`.

#[cfg(not(target_arch = "wasm32"))]
use std::env;
#[cfg(not(target_arch = "wasm32"))]
use std::ffi::OsStr;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{self, ErrorKind, Read, Write as _};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

#[cfg(all(target_arch = "wasm32", test))]
use crate::smtlib::emit_smt2;
use crate::smtlib::{BuiltinDecisionEngine, CheckSatResult, ProofTrace, SmtScript, Term};
#[cfg(not(target_arch = "wasm32"))]
use crate::smtlib::{EvalValue, Model, emit_smt2};
use crate::{SolverBackend, UnknownReason, VerifyBudget, VerifyOutcome};

#[cfg(not(target_arch = "wasm32"))]
static CARCARA_SCRATCH_COUNTER: AtomicU64 = AtomicU64::new(0);
#[cfg(not(target_arch = "wasm32"))]
const MIN_EXTERNAL_TIMEOUT_MS: u64 = 1;
#[cfg(not(target_arch = "wasm32"))]
const MAX_EXTERNAL_TIMEOUT_MS: u64 = 300_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortfolioStrategy {
    ExternalWithBuiltinFallback,
    Tier1ThenExternal,
    BuiltinOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortfolioConfig {
    pub strict: bool,
    pub strategy: PortfolioStrategy,
    pub cvc5_binary: String,
    pub z3_binary: String,
    pub carcara_binary: String,
    pub external_timeout_ms: u64,
    pub random_seed: u64,
    pub require_carcara_proof: bool,
}

impl Default for PortfolioConfig {
    fn default() -> Self {
        Self {
            strict: true,
            strategy: PortfolioStrategy::ExternalWithBuiltinFallback,
            cvc5_binary: String::from("cvc5"),
            z3_binary: String::from("z3"),
            carcara_binary: String::from("carcara"),
            external_timeout_ms: 5_000,
            random_seed: 0,
            require_carcara_proof: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofCertificate {
    BuiltinTrace(ProofTrace),
    CarcaraVerifiedAlethe { proof_text: String },
    UncheckedExternalUnsat { backend: SolverBackend },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerificationFailure {
    CounterexampleFound {
        summary: String,
    },
    UnknownVerdict {
        reason: UnknownReason,
    },
    UnverifiedExternalProof {
        backend: SolverBackend,
        detail: String,
    },
    InfraTimeout {
        backend: SolverBackend,
        timeout_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortfolioVerdict {
    Verified {
        outcome: VerifyOutcome,
        certificate: ProofCertificate,
    },
    Failed {
        outcome: VerifyOutcome,
        failure: VerificationFailure,
    },
}

impl PortfolioVerdict {
    /// Returns `true` if the obligation was conclusively verified.
    #[must_use]
    pub const fn is_verified(&self) -> bool {
        matches!(self, Self::Verified { .. })
    }

    /// Returns `true` if a counterexample refuted the obligation.
    #[must_use]
    pub const fn is_refuted(&self) -> bool {
        matches!(
            self,
            Self::Failed {
                failure: VerificationFailure::CounterexampleFound { .. },
                ..
            }
        )
    }

    /// Returns the underlying solver [`VerifyOutcome`] for this verdict.
    #[must_use]
    pub const fn outcome(&self) -> &VerifyOutcome {
        match self {
            Self::Verified { outcome, .. } | Self::Failed { outcome, .. } => outcome,
        }
    }

    const fn is_conclusive(&self) -> bool {
        self.is_verified() || self.is_refuted()
    }

    fn proved(
        backend: SolverBackend,
        ops_used: u64,
        rlimit_used: u64,
        certificate: ProofCertificate,
    ) -> Self {
        Self::Verified {
            outcome: VerifyOutcome::Proved {
                backend,
                ops_used,
                rlimit_used,
            },
            certificate,
        }
    }

    fn refuted(backend: SolverBackend, ops_used: u64, rlimit_used: u64, summary: String) -> Self {
        Self::Failed {
            outcome: VerifyOutcome::Refuted {
                backend,
                counterexample_summary: summary.clone(),
                ops_used,
                rlimit_used,
            },
            failure: VerificationFailure::CounterexampleFound { summary },
        }
    }

    fn unknown(
        backend: SolverBackend,
        reason: UnknownReason,
        ops_used: u64,
        rlimit_used: u64,
        failure: VerificationFailure,
    ) -> Self {
        Self::Failed {
            outcome: VerifyOutcome::Unknown {
                backend,
                reason,
                ops_used,
                rlimit_used,
            },
            failure,
        }
    }
}

/// Multi-engine verification portfolio coordinating `cvc5`, `z3`, `carcara`, and [`BuiltinDecisionEngine`].
#[derive(Debug, Clone)]
pub struct SolverPortfolio {
    config: PortfolioConfig,
    builtin: BuiltinDecisionEngine,
}

impl SolverPortfolio {
    /// Creates a new [`SolverPortfolio`] with the supplied configuration.
    #[must_use]
    pub const fn new(config: PortfolioConfig) -> Self {
        Self {
            config,
            builtin: BuiltinDecisionEngine::new(),
        }
    }

    /// Creates a [`SolverPortfolio`] using [`PortfolioConfig::default`].
    #[must_use]
    pub fn with_defaults() -> Self {
        Self::new(PortfolioConfig::default())
    }

    /// Creates a [`SolverPortfolio`] restricted solely to the in-process Tier-1 engine.
    #[must_use]
    pub fn builtin_only(strict: bool) -> Self {
        Self::new(PortfolioConfig {
            strict,
            strategy: PortfolioStrategy::BuiltinOnly,
            ..PortfolioConfig::default()
        })
    }

    /// Returns the active [`PortfolioConfig`].
    #[must_use]
    pub const fn config(&self) -> &PortfolioConfig {
        &self.config
    }

    /// Checks validity of `conjecture` under `script` by proving its negation unsatisfiable.
    pub fn verify_validity(
        &self,
        script: &SmtScript,
        conjecture: &Term,
        budget: &mut VerifyBudget,
    ) -> PortfolioVerdict {
        self.prove_unsat(&script.with_negated_conjecture(conjecture), budget)
    }

    /// Attempts to prove `script` unsatisfiable according to the configured [`PortfolioStrategy`].
    pub fn prove_unsat(&self, script: &SmtScript, budget: &mut VerifyBudget) -> PortfolioVerdict {
        match self.config.strategy {
            PortfolioStrategy::BuiltinOnly => self.run_builtin(script, budget),
            PortfolioStrategy::Tier1ThenExternal => {
                let tier1 = self.run_builtin(script, budget);
                if tier1.is_conclusive() {
                    return tier1;
                }
                self.try_external_backends(script, budget).unwrap_or(tier1)
            }
            PortfolioStrategy::ExternalWithBuiltinFallback => {
                if let Some(ext) = self.try_external_backends(script, budget) {
                    if ext.is_conclusive() {
                        return ext;
                    }
                    let fallback = self.run_builtin(script, budget);
                    return if fallback.is_conclusive() {
                        fallback
                    } else {
                        ext
                    };
                }
                self.run_builtin(script, budget)
            }
        }
    }

    fn run_builtin(&self, script: &SmtScript, budget: &mut VerifyBudget) -> PortfolioVerdict {
        let (ops_before, rlim_before) = (budget.used_op_count, budget.used_rlimit);
        let result = self.builtin.check_sat(script, budget);
        let (ops, rlim) = (
            budget.used_op_count.saturating_sub(ops_before),
            budget.used_rlimit.saturating_sub(rlim_before),
        );
        match result {
            CheckSatResult::Unsat(trace) => PortfolioVerdict::proved(
                SolverBackend::Tier1InProc,
                ops,
                rlim,
                ProofCertificate::BuiltinTrace(trace),
            ),
            CheckSatResult::Sat(model) => {
                PortfolioVerdict::refuted(SolverBackend::Tier1InProc, ops, rlim, model.summary())
            }
            CheckSatResult::Unknown(reason) => PortfolioVerdict::unknown(
                SolverBackend::Tier1InProc,
                reason,
                ops,
                rlim,
                VerificationFailure::UnknownVerdict { reason },
            ),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn try_external_backends(
        &self,
        _script: &SmtScript,
        _budget: &mut VerifyBudget,
    ) -> Option<PortfolioVerdict> {
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn try_external_backends(
        &self,
        script: &SmtScript,
        budget: &mut VerifyBudget,
    ) -> Option<PortfolioVerdict> {
        let mut last = None;
        for verdict in [self.run_cvc5(script, budget), self.run_z3(script, budget)]
            .into_iter()
            .flatten()
        {
            if verdict.is_conclusive() {
                return Some(verdict);
            }
            last = Some(verdict);
        }
        last
    }

    #[cfg(not(target_arch = "wasm32"))]
    const fn bounded_timeout_ms(&self) -> u64 {
        let ms = self.config.external_timeout_ms;
        if ms < MIN_EXTERNAL_TIMEOUT_MS {
            MIN_EXTERNAL_TIMEOUT_MS
        } else if ms > MAX_EXTERNAL_TIMEOUT_MS {
            MAX_EXTERNAL_TIMEOUT_MS
        } else {
            ms
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run_external(
        &self,
        backend: SolverBackend,
        binary: &str,
        args: &[&str],
        smt_text: &str,
        script: &SmtScript,
        budget: &mut VerifyBudget,
    ) -> Option<PortfolioVerdict> {
        let run = run_subprocess_with_timeout(
            binary,
            args,
            smt_text,
            Duration::from_millis(self.bounded_timeout_ms()),
        );
        self.interpret_external_run(backend, script, run, budget)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run_cvc5(&self, script: &SmtScript, budget: &mut VerifyBudget) -> Option<PortfolioVerdict> {
        let mut smt_text = emit_smt2(script);
        let emit_alethe_proof = self.config.strict || self.config.require_carcara_proof;
        let rlimit = format!("--rlimit={}", budget.remaining_rlimit().max(1));
        let seed = format!("--seed={}", self.config.random_seed);
        let tlimit = format!("--tlimit={}", self.bounded_timeout_ms());
        let mut args = vec![
            "--lang=smt2",
            rlimit.as_str(),
            seed.as_str(),
            tlimit.as_str(),
        ];
        if emit_alethe_proof {
            smt_text.push_str("(get-proof)\n");
            args.push("--produce-proofs");
            args.push("--proof-format-mode=alethe");
        }
        self.run_external(
            SolverBackend::Cvc5Process,
            &self.config.cvc5_binary,
            &args,
            &smt_text,
            script,
            budget,
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run_z3(&self, script: &SmtScript, budget: &mut VerifyBudget) -> Option<PortfolioVerdict> {
        let mut smt_text = emit_smt2(script);
        if script.produce_models {
            smt_text.push_str("(get-model)\n");
        }
        let rlimit = format!("rlimit={}", budget.remaining_rlimit().max(1));
        let sat_seed = format!("sat.random_seed={}", self.config.random_seed);
        let smt_seed = format!("smt.random_seed={}", self.config.random_seed);
        let timeout_secs = self.bounded_timeout_ms().div_ceil(1000).max(1);
        let tlimit = format!("-T:{timeout_secs}");
        let args = [
            "-in",
            "-smt2",
            tlimit.as_str(),
            rlimit.as_str(),
            sat_seed.as_str(),
            smt_seed.as_str(),
        ];
        self.run_external(
            SolverBackend::Z3Process,
            &self.config.z3_binary,
            &args,
            &smt_text,
            script,
            budget,
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn interpret_external_run(
        &self,
        backend: SolverBackend,
        script: &SmtScript,
        run: Result<SubprocessOutput, ExternalRunError>,
        budget: &mut VerifyBudget,
    ) -> Option<PortfolioVerdict> {
        let _ = budget.charge_ops(1);
        let _ = budget.charge_rlimit(1);
        let fail =
            |reason, failure| Some(PortfolioVerdict::unknown(backend, reason, 1, 1, failure));

        let output = match run {
            Ok(out) => out,
            Err(ExternalRunError::BinaryNotFound) => return None,
            Err(ExternalRunError::Timeout) => {
                return fail(
                    UnknownReason::BackendUnavailable,
                    VerificationFailure::InfraTimeout {
                        backend,
                        timeout_ms: self.config.external_timeout_ms,
                    },
                );
            }
            Err(ExternalRunError::IoError(detail)) => {
                return fail(
                    UnknownReason::BackendUnavailable,
                    VerificationFailure::UnverifiedExternalProof { backend, detail },
                );
            }
        };

        let mut lines = output
            .stdout
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty());
        let first_line = lines.next().unwrap_or("");
        let rest = lines.collect::<Vec<_>>().join("\n");
        let must_verify = self.config.strict || self.config.require_carcara_proof;

        match first_line {
            "sat" => {
                if let Some(model) = parse_smt2_model(&rest) {
                    let fully_evaluable = script.assertions.iter().all(term_is_model_evaluable);
                    let falsified = script
                        .assertions
                        .iter()
                        .any(|t| model.eval_term(t) == Some(EvalValue::Bool(false)));
                    if falsified || (fully_evaluable && !model.verifies_all(&script.assertions)) {
                        return fail(
                            UnknownReason::BackendUnavailable,
                            VerificationFailure::UnverifiedExternalProof {
                                backend,
                                detail: format!(
                                    "external solver claimed sat, but parsed model failed Model::verifies_all: {}",
                                    model.summary()
                                ),
                            },
                        );
                    }
                    return Some(PortfolioVerdict::refuted(backend, 1, 1, model.summary()));
                }
                if must_verify {
                    let detail = if rest.is_empty() {
                        String::from(
                            "external solver claimed sat without a model under strict verification",
                        )
                    } else {
                        format!(
                            "external solver claimed sat, but model could not be parsed for independent verification: {rest}"
                        )
                    };
                    return fail(
                        UnknownReason::BackendUnavailable,
                        VerificationFailure::UnverifiedExternalProof { backend, detail },
                    );
                }
                let summary = if rest.is_empty() {
                    String::from("sat (model omitted by external solver)")
                } else {
                    rest
                };
                Some(PortfolioVerdict::refuted(backend, 1, 1, summary))
            }
            "unsat" => {
                if backend == SolverBackend::Cvc5Process && !rest.is_empty() {
                    match self.verify_with_carcara(script, &rest) {
                        Ok(()) => {
                            return Some(PortfolioVerdict::proved(
                                backend,
                                1,
                                1,
                                ProofCertificate::CarcaraVerifiedAlethe { proof_text: rest },
                            ));
                        }
                        Err(detail) if must_verify => {
                            return fail(
                                UnknownReason::BackendUnavailable,
                                VerificationFailure::UnverifiedExternalProof { backend, detail },
                            );
                        }
                        Err(_) => {}
                    }
                }
                if must_verify {
                    fail(
                        UnknownReason::BackendUnavailable,
                        VerificationFailure::UnverifiedExternalProof {
                            backend,
                            detail: String::from(
                                "bare external unsat rejected under strict/carcara-required policy",
                            ),
                        },
                    )
                } else {
                    Some(PortfolioVerdict::proved(
                        backend,
                        1,
                        1,
                        ProofCertificate::UncheckedExternalUnsat { backend },
                    ))
                }
            }
            _ => fail(
                UnknownReason::IncompleteTheory,
                VerificationFailure::UnknownVerdict {
                    reason: UnknownReason::IncompleteTheory,
                },
            ),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn verify_with_carcara(&self, script: &SmtScript, proof_text: &str) -> Result<(), String> {
        let mut scratch = CarcaraScratch::create()
            .map_err(|err| format!("failed to create carcara scratch directory: {err}"))?;
        let problem_path = scratch
            .write_input("problem.smt2", emit_smt2(script).as_bytes())
            .map_err(|err| format!("failed to write carcara problem file: {err}"))?;
        let proof_path = scratch
            .write_input("proof.alethe", proof_text.as_bytes())
            .map_err(|err| format!("failed to write carcara proof file: {err}"))?;

        match run_subprocess_with_timeout(
            &self.config.carcara_binary,
            &[
                OsStr::new("check"),
                proof_path.as_os_str(),
                problem_path.as_os_str(),
            ],
            "",
            Duration::from_millis(self.bounded_timeout_ms()),
        ) {
            Ok(out) if out.exit_code == Some(0) && out.stdout.trim() == "valid" => Ok(()),
            Ok(out) => Err(format!(
                "carcara rejected proof (exit={:?}, stdout={}, stderr={})",
                out.exit_code,
                out.stdout.trim(),
                out.stderr.trim()
            )),
            Err(ExternalRunError::BinaryNotFound) => {
                Err(String::from("carcara binary not found in PATH"))
            }
            Err(ExternalRunError::Timeout) => Err(format!(
                "carcara timed out after {} ms",
                self.config.external_timeout_ms
            )),
            Err(ExternalRunError::IoError(err)) => Err(format!("carcara I/O failure: {err}")),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct CarcaraScratch {
    directory: PathBuf,
    inputs: Vec<PathBuf>,
}

#[cfg(not(target_arch = "wasm32"))]
impl CarcaraScratch {
    fn create() -> io::Result<Self> {
        let base = fs::canonicalize(env::temp_dir())?;
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt as _;

            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        let pid = std::process::id();
        // Existing names may belong to another process or an abandoned invocation.
        // Acquire the directory atomically and never open or remove a collision.
        for _ in 0..128 {
            let id = CARCARA_SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
            let directory = base.join(format!("gift_verify_{pid}_{id}"));
            match builder.create(&directory) {
                Ok(()) => {
                    return Ok(Self {
                        directory,
                        inputs: Vec::new(),
                    });
                }
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "no free carcara scratch directory name",
        ))
    }

    fn write_input(&mut self, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let path = self.directory.join(name);
        let mut file = fs::File::create_new(&path)?;
        self.inputs.push(path.clone());
        file.write_all(bytes)?;
        Ok(path)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for CarcaraScratch {
    fn drop(&mut self) {
        for path in &self.inputs {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.directory);
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct SubprocessOutput {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

#[cfg(not(target_arch = "wasm32"))]
enum ExternalRunError {
    BinaryNotFound,
    Timeout,
    IoError(String),
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_pipe_reader<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_string(&mut buf);
        }
        buf
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn run_subprocess_with_timeout(
    binary: &str,
    args: &[impl AsRef<OsStr>],
    stdin_payload: &str,
    timeout: Duration,
) -> Result<SubprocessOutput, ExternalRunError> {
    let mut child = Command::new(binary)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                ExternalRunError::BinaryNotFound
            } else {
                ExternalRunError::IoError(err.to_string())
            }
        })?;

    let stdin_handle = child.stdin.take().map(|mut stdin| {
        let payload = stdin_payload.as_bytes().to_vec();
        thread::spawn(move || {
            if !payload.is_empty() {
                let _ = stdin.write_all(&payload);
            }
            drop(stdin);
        })
    });

    let (stdout_handle, stderr_handle) = (
        spawn_pipe_reader(child.stdout.take()),
        spawn_pipe_reader(child.stderr.take()),
    );
    let clamped = timeout.clamp(
        Duration::from_millis(MIN_EXTERNAL_TIMEOUT_MS),
        Duration::from_millis(MAX_EXTERNAL_TIMEOUT_MS),
    );
    let deadline = Instant::now()
        .checked_add(clamped)
        .unwrap_or_else(Instant::now);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            Ok(None) => break Err(ExternalRunError::Timeout),
            Err(err) => break Err(ExternalRunError::IoError(err.to_string())),
        }
    };
    match status {
        Ok(status) => {
            if let Some(h) = stdin_handle {
                let _ = h.join();
            }
            Ok(SubprocessOutput {
                exit_code: status.code(),
                stdout: stdout_handle.join().unwrap_or_default(),
                stderr: stderr_handle.join().unwrap_or_default(),
            })
        }
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(err)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn term_is_model_evaluable(term: &Term) -> bool {
    match term {
        Term::ConstBool(_) | Term::ConstInt(_) | Term::Var(_) => true,
        Term::Not(a) => term_is_model_evaluable(a),
        Term::And(xs) | Term::Or(xs) | Term::Add(xs) => xs.iter().all(term_is_model_evaluable),
        Term::Implies(a, b)
        | Term::Eq(a, b)
        | Term::Lt(a, b)
        | Term::Le(a, b)
        | Term::Sub(a, b)
        | Term::Mul(a, b) => term_is_model_evaluable(a) && term_is_model_evaluable(b),
        Term::Ite(c, t, e) => {
            term_is_model_evaluable(c) && term_is_model_evaluable(t) && term_is_model_evaluable(e)
        }
        Term::Select(_, _) | Term::Store(_, _, _) => false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn tokenize_smt2_model(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
        } else if b == b';' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if b == b'(' || b == b')' {
            tokens.push((b as char).to_string());
            i += 1;
        } else if b == b'|' {
            let start = i + 1;
            i += 1;
            while i < bytes.len() && bytes[i] != b'|' {
                i += 1;
            }
            tokens.push(text[start..i.min(bytes.len())].to_string());
            if i < bytes.len() {
                i += 1;
            }
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'('
                && bytes[i] != b')'
            {
                i += 1;
            }
            tokens.push(text[start..i].to_string());
        }
    }
    tokens
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_smt2_model(text: &str) -> Option<Model> {
    let tokens = tokenize_smt2_model(text);
    let mut model = Model::default();
    let mut i = 0;
    while i + 6 < tokens.len() {
        if tokens[i] == "("
            && tokens[i + 1] == "define-fun"
            && tokens[i + 3] == "("
            && tokens[i + 4] == ")"
        {
            let name = &tokens[i + 2];
            let sort = &tokens[i + 5];
            if sort == "Bool" {
                match tokens[i + 6].as_str() {
                    "true" => {
                        model.bools.insert(name.clone(), true);
                        i += 7;
                        continue;
                    }
                    "false" => {
                        model.bools.insert(name.clone(), false);
                        i += 7;
                        continue;
                    }
                    _ => {}
                }
            } else if sort == "Int" {
                if tokens[i + 6] == "("
                    && i + 9 < tokens.len()
                    && tokens[i + 7] == "-"
                    && tokens[i + 9] == ")"
                    && let Ok(mag) = tokens[i + 8].parse::<i128>()
                    && let Ok(val) = i64::try_from(-mag)
                {
                    model.ints.insert(name.clone(), val);
                    i += 10;
                    continue;
                } else if let Ok(val) = tokens[i + 6].parse::<i64>() {
                    model.ints.insert(name.clone(), val);
                    i += 7;
                    continue;
                }
            }
        }
        i += 1;
    }
    if model.bools.is_empty() && model.ints.is_empty() {
        None
    } else {
        Some(model)
    }
}

#[cfg(test)]
#[path = "portfolio_tests.rs"]
mod tests;
