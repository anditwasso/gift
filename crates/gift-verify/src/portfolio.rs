//! Multi-engine SMT solver portfolio (`SolverPortfolio`) closing `GAP-P0-1`.
//!
//! Supports external `cvc5` / `z3` + `carcara` Alethe proof checking via
//! `std::process::Command` with configurable watchdog timeout, automatically
//! falling back to [`BuiltinDecisionEngine`] when external binaries are absent.
//!
//! Strictly enforces `GAP-P0-1`:
//! - Any `Sat` counterexample ALWAYS fails verification (`VerifyOutcome::Refuted`).
//! - Under `strict = true`, any `Unknown`, timeout (`InfraAbort`), or external
//!   `unsat` lacking a verified proof certificate fails verification.
//! - NEVER fabricates or fakes proof success.

use std::env;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::smtlib::{
    BuiltinDecisionEngine, CheckSatResult, ProofTrace, SmtScript, Term, emit_smt2,
};
use crate::{SolverBackend, UnknownReason, VerifyBudget, VerifyOutcome};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Execution order strategy for [`SolverPortfolio`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortfolioStrategy {
    /// Try external `cvc5` / `z3` first, falling back to `BuiltinDecisionEngine`
    /// when external binaries are absent or cannot produce a verified proof.
    ExternalWithBuiltinFallback,
    /// Run fast in-process `BuiltinDecisionEngine` first; escalate to external
    /// `cvc5` / `z3` only if the in-process engine returns `Unknown`.
    Tier1ThenExternal,
    /// Use only the in-process `BuiltinDecisionEngine` without spawning subprocesses.
    BuiltinOnly,
}

/// Configuration for [`SolverPortfolio`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortfolioConfig {
    /// Strict verification mode (`--strict`): rejects `Unknown` and uncertified external `unsat`.
    pub strict: bool,
    /// Backend execution order.
    pub strategy: PortfolioStrategy,
    /// Path or executable name for `cvc5`.
    pub cvc5_binary: String,
    /// Path or executable name for `z3`.
    pub z3_binary: String,
    /// Path or executable name for `carcara` (Alethe proof checker).
    pub carcara_binary: String,
    /// Watchdog timeout in milliseconds for external subprocesses (hang protection only).
    pub external_timeout_ms: u64,
    /// Deterministic solver random seed passed to external backends.
    pub random_seed: u64,
    /// Require `carcara` Alethe proof verification before accepting external `unsat`.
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

/// Proof certificate backing a [`PortfolioVerdict::Verified`] result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofCertificate {
    /// Proof trace produced by the sound in-process [`BuiltinDecisionEngine`].
    BuiltinTrace(ProofTrace),
    /// Alethe proof emitted by `cvc5` and independently checked by `carcara`.
    CarcaraVerifiedAlethe { proof_text: String },
    /// External `unsat` accepted only when `strict == false` and `require_carcara_proof == false`.
    UncheckedExternalUnsat { backend: SolverBackend },
}

/// Structured reason a verification attempt failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerificationFailure {
    /// Negation of the obligation was satisfiable (concrete counterexample found).
    CounterexampleFound { summary: String },
    /// Solver returned `Unknown` (always rejected under `--strict` and never promoted to verified).
    UnknownVerdict { reason: UnknownReason },
    /// External solver returned `unsat`, but Alethe/`carcara` proof checking was missing or failed.
    UnverifiedExternalProof {
        backend: SolverBackend,
        detail: String,
    },
    /// External subprocess exceeded its watchdog timeout (`InfraAbort`).
    InfraTimeout {
        backend: SolverBackend,
        timeout_ms: u64,
    },
}

/// Final verdict returned by [`SolverPortfolio`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortfolioVerdict {
    /// Obligation was genuinely proved (`unsat` on negated conjecture with valid certificate).
    Verified {
        outcome: VerifyOutcome,
        certificate: ProofCertificate,
    },
    /// Obligation failed verification (counterexample, unknown, timeout, or unverified proof).
    Failed {
        outcome: VerifyOutcome,
        failure: VerificationFailure,
    },
}

impl PortfolioVerdict {
    /// Returns `true` iff the obligation was genuinely verified.
    #[must_use]
    pub const fn is_verified(&self) -> bool {
        matches!(self, Self::Verified { .. })
    }

    /// Returns `true` iff a concrete counterexample refuted the obligation.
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

    /// Returns the underlying [`VerifyOutcome`].
    #[must_use]
    pub const fn outcome(&self) -> &VerifyOutcome {
        match self {
            Self::Verified { outcome, .. } | Self::Failed { outcome, .. } => outcome,
        }
    }
}

/// Multi-engine verification portfolio coordinating `cvc5`, `z3`, `carcara`, and
/// [`BuiltinDecisionEngine`].
#[derive(Debug, Clone)]
pub struct SolverPortfolio {
    config: PortfolioConfig,
    builtin: BuiltinDecisionEngine,
}

impl SolverPortfolio {
    /// Creates a portfolio with the provided [`PortfolioConfig`].
    #[must_use]
    pub const fn new(config: PortfolioConfig) -> Self {
        Self {
            config,
            builtin: BuiltinDecisionEngine::new(),
        }
    }

    /// Creates a portfolio with default strict settings.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self::new(PortfolioConfig::default())
    }

    /// Creates a portfolio restricted to the built-in Tier 1 engine.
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

    /// Verifies that `conjecture` is valid under `script`'s declarations and
    /// assumptions by proving `script.assertions /\ not(conjecture)` is UNSAT.
    pub fn verify_validity(
        &self,
        script: &SmtScript,
        conjecture: &Term,
        budget: &mut VerifyBudget,
    ) -> PortfolioVerdict {
        let negated = script.with_negated_conjecture(conjecture);
        self.prove_unsat(&negated, budget)
    }

    /// Proves that `script` (already containing negated goal or contradiction
    /// query) is UNSAT.
    pub fn prove_unsat(&self, script: &SmtScript, budget: &mut VerifyBudget) -> PortfolioVerdict {
        match self.config.strategy {
            PortfolioStrategy::BuiltinOnly => self.run_builtin(script, budget),
            PortfolioStrategy::Tier1ThenExternal => {
                let tier1 = self.run_builtin(script, budget);
                if tier1.is_verified() || tier1.is_refuted() {
                    return tier1;
                }
                if let Some(ext) = self.try_external_backends(script, budget) {
                    return ext;
                }
                tier1
            }
            PortfolioStrategy::ExternalWithBuiltinFallback => {
                if let Some(ext) = self.try_external_backends(script, budget) {
                    // If external solver conclusively verified or refuted, return immediately.
                    if ext.is_verified() || ext.is_refuted() {
                        return ext;
                    }
                    // External solver returned Unknown/Unverified/Timeout: try built-in fallback
                    // unless it was a hard timeout and we still want a deterministic check.
                    let fallback = self.run_builtin(script, budget);
                    if fallback.is_verified() || fallback.is_refuted() {
                        return fallback;
                    }
                    return ext;
                }
                self.run_builtin(script, budget)
            }
        }
    }

    fn run_builtin(&self, script: &SmtScript, budget: &mut VerifyBudget) -> PortfolioVerdict {
        let ops_before = budget.used_op_count;
        let rlimit_before = budget.used_rlimit;
        let result = self.builtin.check_sat(script, budget);
        let ops_used = budget.used_op_count.saturating_sub(ops_before);
        let rlimit_used = budget.used_rlimit.saturating_sub(rlimit_before);

        match result {
            CheckSatResult::Unsat(trace) => PortfolioVerdict::Verified {
                outcome: VerifyOutcome::Proved {
                    backend: SolverBackend::Tier1InProc,
                    ops_used,
                    rlimit_used,
                },
                certificate: ProofCertificate::BuiltinTrace(trace),
            },
            CheckSatResult::Sat(model) => {
                let summary = model.summary();
                PortfolioVerdict::Failed {
                    outcome: VerifyOutcome::Refuted {
                        backend: SolverBackend::Tier1InProc,
                        counterexample_summary: summary.clone(),
                        ops_used,
                        rlimit_used,
                    },
                    failure: VerificationFailure::CounterexampleFound { summary },
                }
            }
            CheckSatResult::Unknown(reason) => PortfolioVerdict::Failed {
                outcome: VerifyOutcome::Unknown {
                    backend: SolverBackend::Tier1InProc,
                    reason,
                    ops_used,
                    rlimit_used,
                },
                failure: VerificationFailure::UnknownVerdict { reason },
            },
        }
    }

    fn try_external_backends(
        &self,
        script: &SmtScript,
        budget: &mut VerifyBudget,
    ) -> Option<PortfolioVerdict> {
        let mut last_non_missing: Option<PortfolioVerdict> = None;

        // 1. Try cvc5 first (emits Alethe proofs checkable by carcara).
        if let Some(verdict) = self.run_cvc5(script, budget) {
            if verdict.is_verified() || verdict.is_refuted() {
                return Some(verdict);
            }
            last_non_missing = Some(verdict);
        }

        // 2. Try z3 next.
        if let Some(verdict) = self.run_z3(script, budget) {
            if verdict.is_verified() || verdict.is_refuted() {
                return Some(verdict);
            }
            last_non_missing = Some(verdict);
        }

        last_non_missing
    }

    fn run_cvc5(
        &self,
        script: &SmtScript,
        budget: &mut VerifyBudget,
    ) -> Option<PortfolioVerdict> {
        let mut smt_text = emit_smt2(script);
        smt_text.push_str("(get-proof)\n");

        let rlimit_arg = format!("--rlimit={}", budget.remaining_rlimit().max(1));
        let seed_arg = format!("--seed={}", self.config.random_seed);
        let args = [
            "--lang",
            "smt2",
            "--produce-proofs",
            "--proof-format-mode=alethe",
            rlimit_arg.as_str(),
            seed_arg.as_str(),
        ];

        let run = run_subprocess_with_timeout(
            &self.config.cvc5_binary,
            &args,
            &smt_text,
            Duration::from_millis(self.config.external_timeout_ms),
        );

        self.interpret_external_run(SolverBackend::Cvc5Process, script, run, budget)
    }

    fn run_z3(&self, script: &SmtScript, budget: &mut VerifyBudget) -> Option<PortfolioVerdict> {
        let mut smt_text = emit_smt2(script);
        if script.produce_models {
            smt_text.push_str("(get-model)\n");
        }

        let rlimit_arg = format!("rlimit={}", budget.remaining_rlimit().max(1));
        let sat_seed_arg = format!("sat.random_seed={}", self.config.random_seed);
        let smt_seed_arg = format!("smt.random_seed={}", self.config.random_seed);
        let args = [
            "-in",
            "-smt2",
            rlimit_arg.as_str(),
            sat_seed_arg.as_str(),
            smt_seed_arg.as_str(),
        ];

        let run = run_subprocess_with_timeout(
            &self.config.z3_binary,
            &args,
            &smt_text,
            Duration::from_millis(self.config.external_timeout_ms),
        );

        self.interpret_external_run(SolverBackend::Z3Process, script, run, budget)
    }

    fn interpret_external_run(
        &self,
        backend: SolverBackend,
        script: &SmtScript,
        run: Result<SubprocessOutput, ExternalRunError>,
        budget: &mut VerifyBudget,
    ) -> Option<PortfolioVerdict> {
        let ops_used = 1u64;
        let rlimit_used = 1u64;
        let _ = budget.charge_ops(ops_used);
        let _ = budget.charge_rlimit(rlimit_used);

        let output = match run {
            Ok(out) => out,
            Err(ExternalRunError::BinaryNotFound) => return None,
            Err(ExternalRunError::Timeout) => {
                return Some(PortfolioVerdict::Failed {
                    outcome: VerifyOutcome::Unknown {
                        backend,
                        reason: UnknownReason::BackendUnavailable,
                        ops_used,
                        rlimit_used,
                    },
                    failure: VerificationFailure::InfraTimeout {
                        backend,
                        timeout_ms: self.config.external_timeout_ms,
                    },
                });
            }
            Err(ExternalRunError::IoError(detail)) => {
                return Some(PortfolioVerdict::Failed {
                    outcome: VerifyOutcome::Unknown {
                        backend,
                        reason: UnknownReason::BackendUnavailable,
                        ops_used,
                        rlimit_used,
                    },
                    failure: VerificationFailure::UnverifiedExternalProof { backend, detail },
                });
            }
        };

        let mut lines = output
            .stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty());
        let first_line = lines.next().unwrap_or("");
        let rest: String = lines.collect::<Vec<_>>().join("\n");

        match first_line {
            "sat" => {
                let summary = if rest.is_empty() {
                    String::from("sat (model omitted by external solver)")
                } else {
                    rest
                };
                Some(PortfolioVerdict::Failed {
                    outcome: VerifyOutcome::Refuted {
                        backend,
                        counterexample_summary: summary.clone(),
                        ops_used,
                        rlimit_used,
                    },
                    failure: VerificationFailure::CounterexampleFound { summary },
                })
            }
            "unsat" => {
                if backend == SolverBackend::Cvc5Process && !rest.is_empty() {
                    match self.verify_with_carcara(script, &rest) {
                        Ok(()) => {
                            return Some(PortfolioVerdict::Verified {
                                outcome: VerifyOutcome::Proved {
                                    backend,
                                    ops_used,
                                    rlimit_used,
                                },
                                certificate: ProofCertificate::CarcaraVerifiedAlethe {
                                    proof_text: rest,
                                },
                            });
                        }
                        Err(detail) => {
                            if self.config.strict || self.config.require_carcara_proof {
                                return Some(PortfolioVerdict::Failed {
                                    outcome: VerifyOutcome::Unknown {
                                        backend,
                                        reason: UnknownReason::BackendUnavailable,
                                        ops_used,
                                        rlimit_used,
                                    },
                                    failure: VerificationFailure::UnverifiedExternalProof {
                                        backend,
                                        detail,
                                    },
                                });
                            }
                        }
                    }
                }

                if self.config.strict || self.config.require_carcara_proof {
                    Some(PortfolioVerdict::Failed {
                        outcome: VerifyOutcome::Unknown {
                            backend,
                            reason: UnknownReason::BackendUnavailable,
                            ops_used,
                            rlimit_used,
                        },
                        failure: VerificationFailure::UnverifiedExternalProof {
                            backend,
                            detail: String::from(
                                "bare external unsat rejected under strict/carcara-required policy",
                            ),
                        },
                    })
                } else {
                    Some(PortfolioVerdict::Verified {
                        outcome: VerifyOutcome::Proved {
                            backend,
                            ops_used,
                            rlimit_used,
                        },
                        certificate: ProofCertificate::UncheckedExternalUnsat { backend },
                    })
                }
            }
            _ => {
                let reason = UnknownReason::IncompleteTheory;
                Some(PortfolioVerdict::Failed {
                    outcome: VerifyOutcome::Unknown {
                        backend,
                        reason,
                        ops_used,
                        rlimit_used,
                    },
                    failure: VerificationFailure::UnknownVerdict { reason },
                })
            }
        }
    }

    fn verify_with_carcara(&self, script: &SmtScript, proof_text: &str) -> Result<(), String> {
        let problem_smt = emit_smt2(script);
        let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let base = env::temp_dir();
        let problem_path = base.join(format!("gift_verify_{pid}_{id}.smt2"));
        let proof_path = base.join(format!("gift_verify_{pid}_{id}.alethe"));

        let _cleanup = TempFileGuard {
            paths: vec![problem_path.clone(), proof_path.clone()],
        };

        fs::write(&problem_path, problem_smt)
            .map_err(|err| format!("failed to write carcara problem file: {err}"))?;
        fs::write(&proof_path, proof_text)
            .map_err(|err| format!("failed to write carcara proof file: {err}"))?;

        let proof_str = proof_path.to_string_lossy().into_owned();
        let problem_str = problem_path.to_string_lossy().into_owned();
        let args = ["check", proof_str.as_str(), problem_str.as_str()];

        let run = run_subprocess_with_timeout(
            &self.config.carcara_binary,
            &args,
            "",
            Duration::from_millis(self.config.external_timeout_ms),
        );

        match run {
            Ok(out) => {
                let verdict = out.stdout.trim();
                if out.exit_code == Some(0) && verdict == "valid" {
                    Ok(())
                } else {
                    Err(format!(
                        "carcara rejected proof (exit={:?}, stdout={verdict}, stderr={})",
                        out.exit_code,
                        out.stderr.trim()
                    ))
                }
            }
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

struct TempFileGuard {
    paths: Vec<PathBuf>,
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = fs::remove_file(path);
        }
    }
}

struct SubprocessOutput {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

enum ExternalRunError {
    BinaryNotFound,
    Timeout,
    IoError(String),
}

fn run_subprocess_with_timeout(
    binary: &str,
    args: &[&str],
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

    if let Some(mut stdin) = child.stdin.take()
        && !stdin_payload.is_empty()
    {
        let _ = stdin.write_all(stdin_payload.as_bytes());
    }

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_handle = thread::spawn(move || -> String {
        let mut buf = String::new();
        if let Some(mut pipe) = stdout_pipe {
            let _ = std::io::Read::read_to_string(&mut pipe, &mut buf);
        }
        buf
    });

    let stderr_handle = thread::spawn(move || -> String {
        let mut buf = String::new();
        if let Some(mut pipe) = stderr_pipe {
            let _ = std::io::Read::read_to_string(&mut pipe, &mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(ExternalRunError::Timeout);
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(ExternalRunError::IoError(err.to_string()));
            }
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();

    Ok(SubprocessOutput {
        exit_code: status.code(),
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smtlib::{AdtConstructor, AdtDecl, AdtField, SmtLogic, Sort};

    #[test]
    fn valid_theorem_x_gt_0_implies_x_plus_1_gt_0_is_proved() {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        script.declare_const("x", Sort::Int);

        // Conjecture: (x > 0) => (x + 1 > 0)
        let conjecture = Term::implies(
            Term::gt(Term::var("x"), Term::int_val(0)),
            Term::gt(
                Term::add(vec![Term::var("x"), Term::int_val(1)]),
                Term::int_val(0),
            ),
        );

        let portfolio = SolverPortfolio::builtin_only(true);
        let mut budget = VerifyBudget::tier1_default();
        let verdict = portfolio.verify_validity(&script, &conjecture, &mut budget);

        assert!(verdict.is_verified(), "expected valid theorem to be proved: {verdict:?}");
        assert!(verdict.outcome().is_proved());
        assert_eq!(verdict.outcome().backend(), SolverBackend::Tier1InProc);
    }

    #[test]
    fn invalid_formula_x_gt_0_implies_x_gt_10_returns_sat_counterexample() {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        script.declare_const("x", Sort::Int);

        // Invalid conjecture: (x > 0) => (x > 10)
        let conjecture = Term::implies(
            Term::gt(Term::var("x"), Term::int_val(0)),
            Term::gt(Term::var("x"), Term::int_val(10)),
        );

        let portfolio = SolverPortfolio::builtin_only(true);
        let mut budget = VerifyBudget::tier1_default();
        let verdict = portfolio.verify_validity(&script, &conjecture, &mut budget);

        assert!(!verdict.is_verified(), "invalid formula must NEVER be verified");
        assert!(verdict.is_refuted(), "expected Sat counterexample: {verdict:?}");
        assert!(verdict.outcome().is_refuted());

        // Also check direct BuiltinDecisionEngine returns Sat(Model) with 0 < x <= 10.
        let engine = BuiltinDecisionEngine::new();
        let mut direct_budget = VerifyBudget::tier1_default();
        match engine.check_valid(&script, &conjecture, &mut direct_budget) {
            CheckSatResult::Sat(model) => {
                let x_val = *model.ints.get("x").expect("counterexample must assign x");
                assert!(x_val > 0 && x_val <= 10, "counterexample x={x_val} out of range");
            }
            other => panic!("expected Sat(Model) counterexample, got {other:?}"),
        }
    }

    #[test]
    fn congruence_closure_proves_array_select_equality() {
        let mut script = SmtScript::new(SmtLogic::QfAuflia);
        script.declare_const("m", Sort::Array(Box::new(Sort::Int), Box::new(Sort::Int)));
        script.declare_const("a", Sort::Int);
        script.declare_const("b", Sort::Int);

        // (a = b /\ select(m, a) = 7) => select(m, b) = 7
        let conjecture = Term::implies(
            Term::and(vec![
                Term::eq(Term::var("a"), Term::var("b")),
                Term::eq(Term::select(Term::var("m"), Term::var("a")), Term::int_val(7)),
            ]),
            Term::eq(Term::select(Term::var("m"), Term::var("b")), Term::int_val(7)),
        );

        let portfolio = SolverPortfolio::builtin_only(true);
        let mut budget = VerifyBudget::tier1_default();
        let verdict = portfolio.verify_validity(&script, &conjecture, &mut budget);

        assert!(verdict.is_verified(), "congruence theorem should be proved: {verdict:?}");
    }

    #[test]
    fn propositional_chain_and_budget_exhaustion_under_strict_mode() {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        script.declare_const("p", Sort::Bool);
        script.declare_const("q", Sort::Bool);
        script.declare_const("r", Sort::Bool);

        let conjecture = Term::implies(
            Term::and(vec![
                Term::var("p"),
                Term::implies(Term::var("p"), Term::var("q")),
                Term::implies(Term::var("q"), Term::var("r")),
            ]),
            Term::var("r"),
        );

        let portfolio = SolverPortfolio::builtin_only(true);
        let mut ok_budget = VerifyBudget::tier1_default();
        assert!(portfolio.verify_validity(&script, &conjecture, &mut ok_budget).is_verified());

        // Tiny budget must fail closed with Unknown under --strict (GAP-P0-1).
        let mut tiny_budget = VerifyBudget::new(1, 1);
        let exhausted = portfolio.verify_validity(&script, &conjecture, &mut tiny_budget);
        assert!(!exhausted.is_verified());
        assert!(exhausted.outcome().is_unknown());
    }

    #[test]
    fn missing_external_binaries_fall_back_to_builtin_engine() {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        script.declare_const("x", Sort::Int);
        let conjecture = Term::implies(
            Term::ge(Term::var("x"), Term::int_val(5)),
            Term::ge(Term::var("x"), Term::int_val(0)),
        );

        let portfolio = SolverPortfolio::new(PortfolioConfig {
            strict: true,
            strategy: PortfolioStrategy::ExternalWithBuiltinFallback,
            cvc5_binary: String::from("__nonexistent_cvc5_binary__"),
            z3_binary: String::from("__nonexistent_z3_binary__"),
            carcara_binary: String::from("__nonexistent_carcara_binary__"),
            ..PortfolioConfig::default()
        });

        let mut budget = VerifyBudget::tier1_default();
        let verdict = portfolio.verify_validity(&script, &conjecture, &mut budget);
        assert!(verdict.is_verified(), "expected clean fallback to builtin engine: {verdict:?}");
        assert_eq!(verdict.outcome().backend(), SolverBackend::Tier1InProc);
    }

    #[test]
    fn smtlib2_emission_is_deterministic_with_proofs_and_logics() {
        let mut script = SmtScript::new(SmtLogic::QfAuflia);
        script.declare_adt(AdtDecl {
            name: String::from("OptInt"),
            constructors: vec![
                AdtConstructor {
                    name: String::from("None"),
                    fields: Vec::new(),
                },
                AdtConstructor {
                    name: String::from("Some"),
                    fields: vec![AdtField {
                        name: String::from("val"),
                        sort: Sort::Int,
                    }],
                },
            ],
        });
        script.declare_const("arr", Sort::Array(Box::new(Sort::Int), Box::new(Sort::Int)));
        script.declare_const("bv", Sort::BitVec(32));
        script.declare_const("x", Sort::Int);
        script.assert(Term::eq(
            Term::select(
                Term::store(Term::var("arr"), Term::var("x"), Term::int_val(-42)),
                Term::var("x"),
            ),
            Term::int_val(-42),
        ));

        let emitted = emit_smt2(&script);
        let emitted_again = script.emit_smt2();
        assert_eq!(emitted, emitted_again);
        assert!(emitted.contains("(set-option :produce-proofs true)"));
        assert!(emitted.contains("(set-logic QF_AUFLIA)"));
        assert!(emitted.contains("(declare-datatype OptInt ((None) (Some (val Int))))"));
        assert!(emitted.contains("(declare-const arr (Array Int Int))"));
        assert!(emitted.contains("(declare-const bv (_ BitVec 32))"));
        assert!(emitted.contains("(declare-const x Int)"));
        assert!(emitted.contains("(assert (= (select (store arr x (- 42)) x) (- 42)))"));
        assert!(emitted.ends_with("(check-sat)\n"));

        // Verify QF_LIA and QF_BV logic tags.
        assert!(emit_smt2(&SmtScript::new(SmtLogic::QfLia)).contains("(set-logic QF_LIA)"));
        assert!(emit_smt2(&SmtScript::new(SmtLogic::QfBv)).contains("(set-logic QF_BV)"));
    }
}
