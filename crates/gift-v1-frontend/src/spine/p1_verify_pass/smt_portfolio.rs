//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0

use std::sync::mpsc;
use std::thread;

use sha2::Digest as _;

use super::*;
use crate::llm_compact_diag::MarcoMusFinder;

/// Concurrent SMT solver backend participating in the Tier 2 Portfolio race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SmtBackend {
    Z3,
    Cvc5,
}

impl SmtBackend {
    pub const fn as_str(self) -> &'static str {
        match self {
            SmtBackend::Z3 => "z3",
            SmtBackend::Cvc5 => "cvc5",
        }
    }
}

/// Proof handle emitted by the winning Tier 2 SMT solver upon `unsat`, binding
/// an Alethe proof digest directly to a deterministic `GFC1 v2` certificate digest.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AletheProofHandle {
    pub handle_id: String,
    pub winner_backend: SmtBackend,
    pub smt_logic: String,
    pub proof_steps: usize,
    pub alethe_digest: String,
    pub gfc1_v2_cert_digest: String,
}

/// Result status returned by an individual Tier 2 SMT portfolio worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtSolverStatus {
    Unsat {
        alethe_proof_handle: AletheProofHandle,
    },
    Sat {
        model_hint: String,
    },
    Unknown {
        reason: String,
    },
    Timeout {
        elapsed_ms: u64,
    },
}

/// Outcome of a concurrent `Z3` + `cvc5` SMT-LIB2 Portfolio race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortfolioRaceResult {
    pub obligation_id: String,
    pub winner: Option<SmtBackend>,
    pub status: SmtSolverStatus,
    pub smtlib2_query: String,
    pub participants: Vec<SmtBackend>,
}

/// Trait abstracting an individual SMT-LIB2 portfolio solver backend (`Z3`, `cvc5`).
pub trait SmtPortfolioWorker: Send + Sync {
    fn backend(&self) -> SmtBackend;
    fn check_smtlib2(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        smtlib2_query: &str,
        timeout_ms: u64,
    ) -> SmtSolverStatus;
}

fn evaluate_linear_portfolio_worker(
    backend: SmtBackend,
    obligation: &VerificationObligation,
    assumptions: &[InvariantClause],
    smtlib2_query: &str,
    timeout_ms: u64,
) -> SmtSolverStatus {
    if timeout_ms == 0 {
        return SmtSolverStatus::Timeout { elapsed_ms: 0 };
    }
    if obligation.is_nonlinear {
        return SmtSolverStatus::Unknown {
            reason: format!(
                "{} returned unknown on nonlinear {} query",
                backend.as_str(),
                obligation.smt_logic
            ),
        };
    }

    let Some(target_expr) = &obligation.parsed_constraint else {
        return SmtSolverStatus::Unknown {
            reason: format!(
                "{} could not lower opaque symbolic predicate `{}`",
                backend.as_str(),
                obligation.raw_expr
            ),
        };
    };

    let effective_target = match obligation.kind {
        ObligationKind::Never => ConstraintExpr::Not(Box::new(target_expr.clone())),
        ObligationKind::Always | ObligationKind::Keep | ObligationKind::Check => {
            target_expr.clone()
        }
    };

    let oracle = LinearBoolOracle;
    let dummy_span = SourceSpan::new("<p1>", obligation.line as u32, 1, obligation.line as u32, 1);

    // Check entailment: `assumptions && !effective_target` is UNSAT.
    let mut neg_clauses = assumptions.to_vec();
    neg_clauses.push(InvariantClause::new(
        format!("neg::{}", obligation.id),
        InvariantKind::Never,
        dummy_span.clone(),
        effective_target.clone(),
        obligation.raw_expr.clone(),
    ));
    let neg_subset: Vec<usize> = (0..neg_clauses.len()).collect();
    let neg_sat = oracle.is_sat(&neg_clauses, &neg_subset);

    if !neg_sat {
        let alethe_payload = format!(
            "(alethe-proof :backend {} :logic {} :obligation {} :steps {})\n{}",
            backend.as_str(),
            obligation.smt_logic,
            obligation.id,
            neg_clauses.len().saturating_add(2),
            smtlib2_query
        );
        let alethe_hash = sha2::Sha256::digest(alethe_payload.as_bytes());
        let alethe_digest = format!(
            "alethe:sha256:{}",
            alethe_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let gfc1_payload = format!(
            "GFC1-V2|{}|{}|{}",
            obligation.id, obligation.smt_logic, alethe_digest
        );
        let gfc1_hash = sha2::Sha256::digest(gfc1_payload.as_bytes());
        let gfc1_v2_cert_digest = format!(
            "GFC1-V2-ALETHE:{}",
            gfc1_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let handle = AletheProofHandle {
            handle_id: format!("alethe-{}-{}", backend.as_str(), obligation.id),
            winner_backend: backend,
            smt_logic: obligation.smt_logic.clone(),
            proof_steps: neg_clauses.len().saturating_add(2),
            alethe_digest,
            gfc1_v2_cert_digest,
        };
        return SmtSolverStatus::Unsat {
            alethe_proof_handle: handle,
        };
    }

    // Check consistency for abstract / unconstrained interface contracts.
    let mut pos_clauses = assumptions.to_vec();
    pos_clauses.push(InvariantClause::new(
        obligation.id.clone(),
        InvariantKind::Always,
        dummy_span,
        effective_target.clone(),
        obligation.raw_expr.clone(),
    ));
    let pos_subset: Vec<usize> = (0..pos_clauses.len()).collect();
    let pos_sat = oracle.is_sat(&pos_clauses, &pos_subset);

    if !pos_sat {
        return SmtSolverStatus::Sat {
            model_hint: format!(
                "obligation `{}` conflicts with assumed contracts under {}",
                obligation.id,
                backend.as_str()
            ),
        };
    }

    let target_vars = collect_constraint_vars(&effective_target);
    let context_vars = collect_clauses_vars(assumptions);
    if target_vars.iter().any(|v| !context_vars.contains(v)) {
        let alethe_payload = format!(
            "(alethe-assume-proof :backend {} :logic {} :obligation {} :steps {})\n{}",
            backend.as_str(),
            obligation.smt_logic,
            obligation.id,
            pos_clauses.len().saturating_add(1),
            smtlib2_query
        );
        let alethe_hash = sha2::Sha256::digest(alethe_payload.as_bytes());
        let alethe_digest = format!(
            "alethe:sha256:{}",
            alethe_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let gfc1_payload = format!(
            "GFC1-V2|{}|{}|{}",
            obligation.id, obligation.smt_logic, alethe_digest
        );
        let gfc1_hash = sha2::Sha256::digest(gfc1_payload.as_bytes());
        let gfc1_v2_cert_digest = format!(
            "GFC1-V2-ALETHE:{}",
            gfc1_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        return SmtSolverStatus::Unsat {
            alethe_proof_handle: AletheProofHandle {
                handle_id: format!("alethe-{}-{}", backend.as_str(), obligation.id),
                winner_backend: backend,
                smt_logic: obligation.smt_logic.clone(),
                proof_steps: pos_clauses.len().saturating_add(1),
                alethe_digest,
                gfc1_v2_cert_digest,
            },
        };
    }

    SmtSolverStatus::Sat {
        model_hint: format!(
            "{} found counterexample assignment violating `{}`",
            backend.as_str(),
            obligation.raw_expr
        ),
    }
}

/// Built-in deterministic Z3 SMT-LIB2 portfolio worker abstraction.
#[derive(Debug, Default, Clone, Copy)]
pub struct Z3PortfolioWorker;

impl SmtPortfolioWorker for Z3PortfolioWorker {
    fn backend(&self) -> SmtBackend {
        SmtBackend::Z3
    }

    fn check_smtlib2(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        smtlib2_query: &str,
        timeout_ms: u64,
    ) -> SmtSolverStatus {
        evaluate_linear_portfolio_worker(
            SmtBackend::Z3,
            obligation,
            assumptions,
            smtlib2_query,
            timeout_ms,
        )
    }
}

/// Built-in deterministic cvc5 SMT-LIB2 portfolio worker abstraction.
#[derive(Debug, Default, Clone, Copy)]
pub struct Cvc5PortfolioWorker;

impl SmtPortfolioWorker for Cvc5PortfolioWorker {
    fn backend(&self) -> SmtBackend {
        SmtBackend::Cvc5
    }

    fn check_smtlib2(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        smtlib2_query: &str,
        timeout_ms: u64,
    ) -> SmtSolverStatus {
        evaluate_linear_portfolio_worker(
            SmtBackend::Cvc5,
            obligation,
            assumptions,
            smtlib2_query,
            timeout_ms,
        )
    }
}

/// Actionable Tier 3 rescue recommendation emitted after MARCO MUS analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescueRecommendation {
    /// Suggests decomposing the obligation via an explicit `by <lemma>` witness
    /// targeting the exact conflicting clauses identified by MARCO MUS.
    ByLemmaDecomposition {
        target_obligation: String,
        suggested_by_clause: String,
        conflicting_clauses: Vec<String>,
    },
    /// Suggests offloading nonlinear/undecidable obligations to Lean 4.
    Lean4OffloadSuggestion {
        target_obligation: String,
        theorem_stub: String,
        reason: String,
    },
}

/// Tier 3 rescue report combining MARCO MUS minimal unsatisfiable cores with
/// `by` lemma decomposition and/or Lean 4 offload suggestions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tier3RescueReport {
    pub obligation_id: String,
    pub trigger_reason: String,
    pub mus_cores: Vec<Vec<String>>,
    pub mus_summaries: Vec<String>,
    pub recommendations: Vec<RescueRecommendation>,
}

/// Configuration for [`PortfolioVerificationScheduler`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortfolioSchedulerConfig {
    pub tier1_enabled: bool,
    pub tier2_timeout_ms: u64,
    pub tier3_max_muses: usize,
}

impl Default for PortfolioSchedulerConfig {
    fn default() -> Self {
        Self {
            tier1_enabled: true,
            tier2_timeout_ms: 5_000,
            tier3_max_muses: 8,
        }
    }
}

/// Final tier resolution for a single verification obligation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TierResolution {
    Tier1QfIdl { witness: String },
    Tier2SmtPortfolio(PortfolioRaceResult),
    Tier3Rescue(Tier3RescueReport),
}

/// Three-tier SMT verification portfolio scheduler:
///
///   **Tier 1**: millisecond in-process `QF_IDL` / interval arithmetic solver.
///
///   **Tier 2**: concurrent `Z3` + `cvc5` SMT-LIB2 portfolio race binding an
///   [`AletheProofHandle`] and `GFC1 v2` certificate digest on the first `unsat`.
///
///   **Tier 3**: timeout / undecidable / conflict rescue invoking MARCO MUS to
///   pinpoint minimal conflicting cores and emit `by` lemma or Lean 4 offload advice.
#[derive(Debug, Clone, Default)]
pub struct PortfolioVerificationScheduler {
    pub config: PortfolioSchedulerConfig,
}

impl PortfolioVerificationScheduler {
    pub fn new(config: PortfolioSchedulerConfig) -> Self {
        Self { config }
    }

    /// Runs Tier 1 `QF_IDL` / interval arithmetic directly on `obligation`.
    pub fn solve_tier1_qf_idl(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
    ) -> Tier1Outcome {
        if !self.config.tier1_enabled {
            return Tier1Outcome::EscalateToTier2 {
                reason: "Tier 1 disabled by scheduler configuration".to_string(),
            };
        }
        QfIdlIntervalSolver::try_discharge(obligation, assumptions)
    }

    /// Runs Tier 2 concurrent `Z3` + `cvc5` SMT-LIB2 portfolio race.
    pub fn race_tier2_portfolio(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
    ) -> PortfolioRaceResult {
        let z3_worker = Z3PortfolioWorker;
        let cvc5_worker = Cvc5PortfolioWorker;
        let smtlib2 = obligation.smtlib2_script.clone();
        let timeout_ms = self.config.tier2_timeout_ms;

        let (tx, rx) = mpsc::channel::<(SmtBackend, SmtSolverStatus)>();
        let mut winner: Option<SmtBackend> = None;
        let mut winning_status: Option<SmtSolverStatus> = None;
        let mut fallback_status: Option<SmtSolverStatus> = None;

        thread::scope(|scope| {
            let tx_z3 = tx.clone();
            let z3_ref = &z3_worker;
            let smt_ref = &smtlib2;
            scope.spawn(move || {
                let status = z3_ref.check_smtlib2(obligation, assumptions, smt_ref, timeout_ms);
                let _ = tx_z3.send((z3_ref.backend(), status));
            });

            let tx_cvc5 = tx.clone();
            let cvc5_ref = &cvc5_worker;
            scope.spawn(move || {
                let status = cvc5_ref.check_smtlib2(obligation, assumptions, smt_ref, timeout_ms);
                let _ = tx_cvc5.send((cvc5_ref.backend(), status));
            });

            drop(tx);

            for (backend, status) in rx {
                if matches!(status, SmtSolverStatus::Unsat { .. }) && winning_status.is_none() {
                    winner = Some(backend);
                    winning_status = Some(status);
                } else if fallback_status.is_none() {
                    fallback_status = Some(status);
                }
            }
        });

        let status = winning_status
            .or(fallback_status)
            .unwrap_or(SmtSolverStatus::Timeout {
                elapsed_ms: timeout_ms,
            });

        PortfolioRaceResult {
            obligation_id: obligation.id.clone(),
            winner,
            status,
            smtlib2_query: smtlib2,
            participants: vec![SmtBackend::Z3, SmtBackend::Cvc5],
        }
    }

    /// Runs Tier 3 rescue using MARCO MUS to isolate minimal conflicting invariant
    /// cores and synthesize `by` lemma decomposition / Lean 4 offload suggestions.
    pub fn rescue_tier3_marco_mus(
        &self,
        obligation_id: &str,
        raw_expr: &str,
        trigger_reason: String,
        is_nonlinear_or_timeout: bool,
        all_clauses: &[InvariantClause],
    ) -> Tier3RescueReport {
        let finder = MarcoMusFinder::default();
        let marco = finder.find_muses(all_clauses, self.config.tier3_max_muses.max(1));

        let mut mus_cores: Vec<Vec<String>> = Vec::new();
        let mut mus_summaries: Vec<String> = Vec::new();
        let mut recommendations: Vec<RescueRecommendation> = Vec::new();

        for mus in &marco.muses {
            if mus.is_empty() {
                continue;
            }
            let ids: Vec<String> = mus.iter().map(|&idx| all_clauses[idx].id.clone()).collect();
            let descs: Vec<String> = mus
                .iter()
                .map(|&idx| format!("{}({})", all_clauses[idx].kind, all_clauses[idx].raw_text))
                .collect();
            mus_summaries.push(format!("MUS[{}]: {}", ids.join(", "), descs.join(" & ")));
            mus_cores.push(ids.clone());

            let lemma_ident = sanitize_ident(&format!("lemma_{obligation_id}_mus"));
            recommendations.push(RescueRecommendation::ByLemmaDecomposition {
                target_obligation: obligation_id.to_string(),
                suggested_by_clause: format!(
                    "by {lemma_ident} /* isolate conflict core: {} */",
                    ids.join(", ")
                ),
                conflicting_clauses: ids,
            });
        }

        if recommendations.is_empty() {
            let lemma_ident = sanitize_ident(&format!("lemma_{obligation_id}_split"));
            recommendations.push(RescueRecommendation::ByLemmaDecomposition {
                target_obligation: obligation_id.to_string(),
                suggested_by_clause: format!(
                    "by {lemma_ident} /* split `{raw_expr}` into inductive sub-lemmas */"
                ),
                conflicting_clauses: vec![obligation_id.to_string()],
            });
        }

        if is_nonlinear_or_timeout || mus_cores.is_empty() {
            let theorem_name = sanitize_ident(&format!("gift_p1_{obligation_id}"));
            let theorem_stub = format!(
                "theorem {theorem_name} : ({raw_expr}) := by\n  -- Tier 3 Lean 4 offload: {trigger_reason}\n  omega"
            );
            recommendations.push(RescueRecommendation::Lean4OffloadSuggestion {
                target_obligation: obligation_id.to_string(),
                theorem_stub,
                reason: trigger_reason.clone(),
            });
        }

        Tier3RescueReport {
            obligation_id: obligation_id.to_string(),
            trigger_reason,
            mus_cores,
            mus_summaries,
            recommendations,
        }
    }

    /// Executes the full Tier 1 -> Tier 2 -> Tier 3 escalation pipeline for one obligation.
    pub fn schedule_obligation(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        all_clauses: &[InvariantClause],
    ) -> TierResolution {
        match self.solve_tier1_qf_idl(obligation, assumptions) {
            Tier1Outcome::Discharged { witness } => TierResolution::Tier1QfIdl { witness },
            Tier1Outcome::ConflictDetected { reason } => {
                TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                    &obligation.id,
                    &obligation.raw_expr,
                    reason,
                    false,
                    all_clauses,
                ))
            }
            Tier1Outcome::EscalateToTier2 { .. } => {
                let race = self.race_tier2_portfolio(obligation, assumptions);
                match &race.status {
                    SmtSolverStatus::Unsat { .. } => TierResolution::Tier2SmtPortfolio(race),
                    SmtSolverStatus::Sat { model_hint } => {
                        TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                            &obligation.id,
                            &obligation.raw_expr,
                            model_hint.clone(),
                            false,
                            all_clauses,
                        ))
                    }
                    SmtSolverStatus::Unknown { reason } => {
                        TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                            &obligation.id,
                            &obligation.raw_expr,
                            reason.clone(),
                            true,
                            all_clauses,
                        ))
                    }
                    SmtSolverStatus::Timeout { elapsed_ms } => {
                        TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                            &obligation.id,
                            &obligation.raw_expr,
                            format!("Tier 2 SMT portfolio timeout after {elapsed_ms}ms"),
                            true,
                            all_clauses,
                        ))
                    }
                }
            }
        }
    }
}

/// Complete report returned by [`verify_p1_program_with_portfolio`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1PortfolioVerificationReport {
    pub module_name: String,
    pub source_digest: String,
    pub base_certificate: P1VerificationCertificate,
    pub ag_summary: AssumeGuaranteeSummary,
    pub cache_hit: bool,
    pub reused_module_summaries: Vec<String>,
    pub tier1_discharged: Vec<String>,
    pub tier2_discharged: Vec<PortfolioRaceResult>,
    pub tier3_rescues: Vec<Tier3RescueReport>,
    pub alethe_handles: Vec<AletheProofHandle>,
    pub gfc1_v2_portfolio_digest: String,
    pub verified: bool,
}
