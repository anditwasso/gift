//! Multi-engine SMT solver portfolio (`SolverPortfolio`) closing `GAP-P0-1`.

use std::env;
use std::fs;
use std::io::{ErrorKind, Read, Write as _};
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
    #[must_use]
    pub const fn is_verified(&self) -> bool {
        matches!(self, Self::Verified { .. })
    }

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
    #[must_use]
    pub const fn new(config: PortfolioConfig) -> Self {
        Self {
            config,
            builtin: BuiltinDecisionEngine::new(),
        }
    }

    #[must_use]
    pub fn with_defaults() -> Self {
        Self::new(PortfolioConfig::default())
    }

    #[must_use]
    pub fn builtin_only(strict: bool) -> Self {
        Self::new(PortfolioConfig {
            strict,
            strategy: PortfolioStrategy::BuiltinOnly,
            ..PortfolioConfig::default()
        })
    }

    #[must_use]
    pub const fn config(&self) -> &PortfolioConfig {
        &self.config
    }

    pub fn verify_validity(
        &self,
        script: &SmtScript,
        conjecture: &Term,
        budget: &mut VerifyBudget,
    ) -> PortfolioVerdict {
        self.prove_unsat(&script.with_negated_conjecture(conjecture), budget)
    }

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
            Duration::from_millis(self.config.external_timeout_ms),
        );
        self.interpret_external_run(backend, script, run, budget)
    }

    fn run_cvc5(&self, script: &SmtScript, budget: &mut VerifyBudget) -> Option<PortfolioVerdict> {
        let mut smt_text = emit_smt2(script);
        smt_text.push_str("(get-proof)\n");
        let rlimit = format!("--rlimit={}", budget.remaining_rlimit().max(1));
        let seed = format!("--seed={}", self.config.random_seed);
        let args = [
            "--lang",
            "smt2",
            "--produce-proofs",
            "--proof-format-mode=alethe",
            rlimit.as_str(),
            seed.as_str(),
        ];
        self.run_external(
            SolverBackend::Cvc5Process,
            &self.config.cvc5_binary,
            &args,
            &smt_text,
            script,
            budget,
        )
    }

    fn run_z3(&self, script: &SmtScript, budget: &mut VerifyBudget) -> Option<PortfolioVerdict> {
        let mut smt_text = emit_smt2(script);
        if script.produce_models {
            smt_text.push_str("(get-model)\n");
        }
        let rlimit = format!("rlimit={}", budget.remaining_rlimit().max(1));
        let sat_seed = format!("sat.random_seed={}", self.config.random_seed);
        let smt_seed = format!("smt.random_seed={}", self.config.random_seed);
        let args = [
            "-in",
            "-smt2",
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

    fn verify_with_carcara(&self, script: &SmtScript, proof_text: &str) -> Result<(), String> {
        let (id, pid, base) = (
            TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed),
            std::process::id(),
            env::temp_dir(),
        );
        let problem_path = base.join(format!("gift_verify_{pid}_{id}.smt2"));
        let proof_path = base.join(format!("gift_verify_{pid}_{id}.alethe"));
        let _cleanup = TempFileGuard {
            paths: vec![problem_path.clone(), proof_path.clone()],
        };

        fs::write(&problem_path, emit_smt2(script))
            .map_err(|err| format!("failed to write carcara problem file: {err}"))?;
        fs::write(&proof_path, proof_text)
            .map_err(|err| format!("failed to write carcara proof file: {err}"))?;

        let (proof_str, problem_str) = (
            proof_path.to_string_lossy().into_owned(),
            problem_path.to_string_lossy().into_owned(),
        );
        match run_subprocess_with_timeout(
            &self.config.carcara_binary,
            &["check", proof_str.as_str(), problem_str.as_str()],
            "",
            Duration::from_millis(self.config.external_timeout_ms),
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

fn spawn_pipe_reader<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_string(&mut buf);
        }
        buf
    })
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

    let (stdout_handle, stderr_handle) = (
        spawn_pipe_reader(child.stdout.take()),
        spawn_pipe_reader(child.stderr.take()),
    );
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            Ok(None) => break Err(ExternalRunError::Timeout),
            Err(err) => break Err(ExternalRunError::IoError(err.to_string())),
        }
    };
    match status {
        Ok(status) => Ok(SubprocessOutput {
            exit_code: status.code(),
            stdout: stdout_handle.join().unwrap_or_default(),
            stderr: stderr_handle.join().unwrap_or_default(),
        }),
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_handle.join();
            let _ = stderr_handle.join();
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smtlib::{AdtConstructor, AdtDecl, AdtField, SmtLogic, Sort};

    fn lia_x() -> SmtScript {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        script.declare_const("x", Sort::Int);
        script
    }

    fn verify_builtin(script: &SmtScript, conj: &Term) -> PortfolioVerdict {
        SolverPortfolio::builtin_only(true).verify_validity(
            script,
            conj,
            &mut VerifyBudget::tier1_default(),
        )
    }

    #[test]
    fn valid_theorem_x_gt_0_implies_x_plus_1_gt_0_is_proved() {
        let script = lia_x();
        let conjecture = Term::implies(
            Term::gt(Term::var("x"), Term::int_val(0)),
            Term::gt(
                Term::add(vec![Term::var("x"), Term::int_val(1)]),
                Term::int_val(0),
            ),
        );
        let verdict = verify_builtin(&script, &conjecture);
        assert!(
            verdict.is_verified(),
            "expected valid theorem to be proved: {verdict:?}"
        );
        assert!(verdict.outcome().is_proved());
        assert_eq!(verdict.outcome().backend(), SolverBackend::Tier1InProc);
    }

    #[test]
    fn invalid_formula_x_gt_0_implies_x_gt_10_returns_sat_counterexample() {
        let script = lia_x();
        let conjecture = Term::implies(
            Term::gt(Term::var("x"), Term::int_val(0)),
            Term::gt(Term::var("x"), Term::int_val(10)),
        );
        let verdict = verify_builtin(&script, &conjecture);
        assert!(
            !verdict.is_verified(),
            "invalid formula must NEVER be verified"
        );
        assert!(
            verdict.is_refuted(),
            "expected Sat counterexample: {verdict:?}"
        );
        assert!(verdict.outcome().is_refuted());

        match BuiltinDecisionEngine::new().check_valid(
            &script,
            &conjecture,
            &mut VerifyBudget::tier1_default(),
        ) {
            CheckSatResult::Sat(model) => {
                let x_val = *model.ints.get("x").expect("counterexample must assign x");
                assert!(
                    x_val > 0 && x_val <= 10,
                    "counterexample x={x_val} out of range"
                );
            }
            other => panic!("expected Sat(Model) counterexample, got {other:?}"),
        }
    }

    #[test]
    fn congruence_closure_proves_array_select_equality() {
        let mut script = SmtScript::new(SmtLogic::QfAuflia);
        script.declare_const("m", Sort::Array(Box::new(Sort::Int), Box::new(Sort::Int)));
        for v in ["a", "b"] {
            script.declare_const(v, Sort::Int);
        }
        let conjecture = Term::implies(
            Term::and(vec![
                Term::eq(Term::var("a"), Term::var("b")),
                Term::eq(
                    Term::select(Term::var("m"), Term::var("a")),
                    Term::int_val(7),
                ),
            ]),
            Term::eq(
                Term::select(Term::var("m"), Term::var("b")),
                Term::int_val(7),
            ),
        );
        let verdict = verify_builtin(&script, &conjecture);
        assert!(
            verdict.is_verified(),
            "congruence theorem should be proved: {verdict:?}"
        );
    }

    #[test]
    fn propositional_chain_and_budget_exhaustion_under_strict_mode() {
        let mut script = SmtScript::new(SmtLogic::QfLia);
        for v in ["p", "q", "r"] {
            script.declare_const(v, Sort::Bool);
        }
        let conjecture = Term::implies(
            Term::and(vec![
                Term::var("p"),
                Term::implies(Term::var("p"), Term::var("q")),
                Term::implies(Term::var("q"), Term::var("r")),
            ]),
            Term::var("r"),
        );
        let portfolio = SolverPortfolio::builtin_only(true);
        assert!(
            portfolio
                .verify_validity(&script, &conjecture, &mut VerifyBudget::tier1_default())
                .is_verified()
        );
        let exhausted =
            portfolio.verify_validity(&script, &conjecture, &mut VerifyBudget::new(1, 1));
        assert!(!exhausted.is_verified());
        assert!(exhausted.outcome().is_unknown());
    }

    #[test]
    fn missing_external_binaries_fall_back_to_builtin_engine() {
        let script = lia_x();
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
        let verdict =
            portfolio.verify_validity(&script, &conjecture, &mut VerifyBudget::tier1_default());
        assert!(
            verdict.is_verified(),
            "expected clean fallback to builtin engine: {verdict:?}"
        );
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
        assert_eq!(emitted, script.emit_smt2());
        for needle in [
            "(set-option :produce-proofs true)",
            "(set-logic QF_AUFLIA)",
            "(declare-datatype OptInt ((None) (Some (val Int))))",
            "(declare-const arr (Array Int Int))",
            "(declare-const bv (_ BitVec 32))",
            "(declare-const x Int)",
            "(assert (= (select (store arr x (- 42)) x) (- 42)))",
        ] {
            assert!(emitted.contains(needle));
        }
        assert!(emitted.ends_with("(check-sat)\n"));
        assert!(emit_smt2(&SmtScript::new(SmtLogic::QfLia)).contains("(set-logic QF_LIA)"));
        assert!(emit_smt2(&SmtScript::new(SmtLogic::QfBv)).contains("(set-logic QF_BV)"));
    }
}
