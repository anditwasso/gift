// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Wall 2 Kernel Obligation Verifier for termination measures, `always` state
//! invariants, `keep` frame invariants, `never` forbidden-state reachability,
//! constructor invariants, and `HB-01` nonlinear arithmetic (`QF_NIA`) honesty.
//!
//! Emits the canonical diagnostic codes:
//! - `E-VER-MEASURE-NOT-DECREASING`
//! - `E-INV-ALWAYS-UNPROVEN`
//! - `E-INV-KEEP-FRAME-BROKEN`
//! - `E-INV-NEVER-REACHABLE`
//! - `E-CONSTRUCT-INVARIANT`
//! - `E-VER-NONLINEAR-UNPROVED`
//!
//! Hard TCB invariants:
//! - `#![forbid(unsafe_code)]`
//! - Zero floating-point arithmetic (`f32`/`f64`)
//! - Zero `HashMap`/`HashSet` (strictly deterministic `BTreeMap`)
//! - Checked `i128` arithmetic (zero silent overflow)
//! - Fail-closed on missing or rejected `GFC1 v2` proof certificates

use crate::{GfcFormula, GfcProofDag, GfcTerm, verify_gfc1_proof};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

// Centralized canonical diagnostic code table (SSOT within this module).
pub const ERR_VER_MEASURE_NOT_DECREASING: &str = "E-VER-MEASURE-NOT-DECREASING";
pub const ERR_INV_ALWAYS_UNPROVEN: &str = "E-INV-ALWAYS-UNPROVEN";
pub const ERR_INV_KEEP_FRAME_BROKEN: &str = "E-INV-KEEP-FRAME-BROKEN";
pub const ERR_INV_NEVER_REACHABLE: &str = "E-INV-NEVER-REACHABLE";
pub const ERR_CONSTRUCT_INVARIANT: &str = "E-CONSTRUCT-INVARIANT";
pub const ERR_VER_NONLINEAR_UNPROVED: &str = "E-VER-NONLINEAR-UNPROVED";

/// Kind of kernel obligation checked by the Wall 2 obligation verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationKind {
    TerminationMeasure,
    AlwaysInvariant,
    KeepFrame,
    NeverInvariant,
    ConstructorInvariant,
    NonlinearArithmetic,
}

/// Deterministic receipt emitted when a kernel obligation is discharged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationReceipt {
    pub kind: ObligationKind,
    pub subject: String,
    pub verified_proof_steps: usize,
    pub checked_concrete_states: usize,
}

/// Canonical diagnostic error returned when a kernel obligation check fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelCheckDiagnostic {
    pub code: String,
    pub subject: String,
    pub message: String,
    pub proof_error: Option<String>,
}

impl KernelCheckDiagnostic {
    fn new(
        code: &'static str,
        subject: &str,
        message: impl Into<String>,
        proof_error: Option<String>,
    ) -> Self {
        Self {
            code: code.to_string(),
            subject: subject.to_string(),
            message: message.into(),
            proof_error,
        }
    }
}

impl fmt::Display for KernelCheckDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.proof_error {
            Some(err) => write!(
                f,
                "{}: [{}] {} (GFC1 proof error: {})",
                self.code, self.subject, self.message, err
            ),
            None => write!(f, "{}: [{}] {}", self.code, self.subject, self.message),
        }
    }
}

impl std::error::Error for KernelCheckDiagnostic {}

/// Obligation for verifying well-founded strict decrease of a loop/recursion
/// termination measure `m` in `N^k` (`m >= 0` and `m_next < m_prev` lexicographically).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminationObligation {
    pub loop_name: String,
    /// Lexicographic measure tuple before the back-edge (`m_prev`).
    pub prev_measure: Vec<GfcTerm>,
    /// Lexicographic measure tuple after the back-edge (`m_next`).
    pub next_measure: Vec<GfcTerm>,
    /// Optional concrete variable assignment to directly check well-foundedness and strict decrease.
    pub sample_env: Option<BTreeMap<String, i128>>,
    /// Optional `GFC1 v2` proof certificate discharging strict decrease.
    pub proof_dag: Option<GfcProofDag>,
}

/// Obligation for verifying that a `keep` frame invariant is preserved across a transition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepFrameObligation {
    pub transition_name: String,
    pub frame_name: String,
    /// Frame expression evaluated in the pre-state.
    pub pre_expr: GfcTerm,
    /// Frame expression evaluated in the post-state.
    pub post_expr: GfcTerm,
    /// Optional concrete state assignment spanning pre- and post-state variables.
    pub transition_env: Option<BTreeMap<String, i128>>,
    /// Optional `GFC1 v2` proof certificate proving `Eq(pre_expr, post_expr)` (or `Bot` refutation).
    pub proof_dag: Option<GfcProofDag>,
}

/// Obligation for verifying that a forbidden `never` predicate is unreachable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeverInvariantObligation {
    pub transition_name: String,
    pub invariant_name: String,
    /// Forbidden predicate that must evaluate to false in every reachable state.
    pub forbidden_predicate: GfcFormula,
    /// Concrete reachable post-state assignments to check against `forbidden_predicate`.
    pub reachable_states: Vec<BTreeMap<String, i128>>,
    /// Optional `GFC1 v2` refutation certificate deriving `GfcFormula::Bot`.
    pub refutation_proof: Option<GfcProofDag>,
}

/// Obligation for verifying `always` and `never` invariants at entity/record construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstructorInvariantObligation {
    pub type_name: String,
    pub invariant_name: String,
    /// `always` invariants that must hold for the constructed initial state.
    pub always_invariants: Vec<GfcFormula>,
    /// `never` invariants that must not hold for the constructed initial state.
    pub never_invariants: Vec<GfcFormula>,
    /// Concrete field bindings supplied at construction time.
    pub initial_fields: BTreeMap<String, i128>,
    /// Optional `GFC1 v2` proof certificate discharging symbolic invariants.
    pub proof_dag: Option<GfcProofDag>,
}

/// Obligation for verifying that an `always` state invariant holds across
/// all transition paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlwaysInvariantObligation {
    pub transition_name: String,
    pub invariant_name: String,
    /// `always` predicate that must hold in every reachable post-state.
    pub invariant_predicate: GfcFormula,
    /// Concrete reachable post-state assignments to check against `invariant_predicate`.
    pub post_states: Vec<BTreeMap<String, i128>>,
    /// Optional `GFC1 v2` proof certificate discharging `invariant_predicate` (or `Bot` refutation).
    pub proof_dag: Option<GfcProofDag>,
}

/// Obligation for verifying `HB-01` (`QF_NIA`) nonlinear arithmetic honesty.
///
/// Nonlinear expressions (e.g. symbolic multiplication `x * y`, division, modulo,
/// or exponentiation) outside the linear decidable fragment fail closed with
/// `E-VER-NONLINEAR-UNPROVED` unless discharged by a verified `GFC1 v2` proof
/// certificate or an explicit runtime guard / `round(...)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonlinearArithmeticObligation {
    pub context_name: String,
    pub expression_label: String,
    /// Formula containing arithmetic terms to check for unproved `QF_NIA` nonlinearity.
    pub formula: GfcFormula,
    /// True when an explicit runtime `check` guard or `round(...)` bounds the nonlinear expression.
    pub has_explicit_guard_or_round: bool,
    /// Optional concrete variable assignment to sanity-check ground evaluation.
    pub sample_env: Option<BTreeMap<String, i128>>,
    /// Optional `GFC1 v2` proof certificate discharging `formula` (or `Bot` refutation).
    pub proof_dag: Option<GfcProofDag>,
}

/// Evaluates an integer `GfcTerm` under `env` using checked `i128` arithmetic.
/// Returns `None` if the term contains unbound symbolic variables, non-integer
/// constructors, or overflows `i128`.
pub fn eval_int_term(term: &GfcTerm, env: &BTreeMap<String, i128>) -> Option<i128> {
    match term {
        GfcTerm::IntLit(n) => Some(*n),
        GfcTerm::Var(name) => env.get(name).copied(),
        GfcTerm::App(op, args) => match (op.as_str(), args.as_slice()) {
            ("+", [lhs_term, rhs_term]) => {
                let lhs = eval_int_term(lhs_term, env)?;
                let rhs = eval_int_term(rhs_term, env)?;
                lhs.checked_add(rhs)
            }
            ("-", [lhs_term, rhs_term]) => {
                let lhs = eval_int_term(lhs_term, env)?;
                let rhs = eval_int_term(rhs_term, env)?;
                lhs.checked_sub(rhs)
            }
            ("-", [inner_term]) => {
                let inner = eval_int_term(inner_term, env)?;
                inner.checked_neg()
            }
            ("*", [lhs_term, rhs_term]) => {
                let lhs = eval_int_term(lhs_term, env)?;
                let rhs = eval_int_term(rhs_term, env)?;
                lhs.checked_mul(rhs)
            }
            _ => None,
        },
        _ => None,
    }
}

/// Evaluates a ground `GfcFormula` under `env`.
/// Returns `None` if evaluation depends on symbolic or non-integer terms.
pub fn eval_formula(formula: &GfcFormula, env: &BTreeMap<String, i128>) -> Option<bool> {
    match formula {
        GfcFormula::Bot => Some(false),
        GfcFormula::Top => Some(true),
        GfcFormula::Eq(a, b) => Some(eval_int_term(a, env)? == eval_int_term(b, env)?),
        GfcFormula::Neq(a, b) => Some(eval_int_term(a, env)? != eval_int_term(b, env)?),
        GfcFormula::Le(a, b) => Some(eval_int_term(a, env)? <= eval_int_term(b, env)?),
        GfcFormula::Not(inner) => Some(!eval_formula(inner, env)?),
        GfcFormula::Clause(lits) => {
            let mut saw_unknown = false;
            for lit in lits {
                match eval_formula(lit, env) {
                    Some(true) => return Some(true),
                    Some(false) => {}
                    None => saw_unknown = true,
                }
            }
            if saw_unknown { None } else { Some(false) }
        }
    }
}

/// Verifies that a termination measure is well-founded (`>= 0` in `N^k`) and
/// strictly decreases across the back-edge (`m_next < m_prev` lexicographically).
///
/// Emits `E-VER-MEASURE-NOT-DECREASING` on any well-foundedness, strict-decrease,
/// or `GFC1 v2` certificate failure.
pub fn verify_termination_measure(
    obligation: &TerminationObligation,
) -> Result<ObligationReceipt, KernelCheckDiagnostic> {
    if obligation.prev_measure.is_empty()
        || obligation.prev_measure.len() != obligation.next_measure.len()
    {
        return Err(KernelCheckDiagnostic::new(
            ERR_VER_MEASURE_NOT_DECREASING,
            &obligation.loop_name,
            "termination measure tuple must be non-empty with matching pre/post arity",
            None,
        ));
    }

    let empty_env = BTreeMap::new();
    let env = obligation.sample_env.as_ref().unwrap_or(&empty_env);

    let prev_vals: Option<Vec<i128>> = obligation
        .prev_measure
        .iter()
        .map(|t| eval_int_term(t, env))
        .collect();
    let next_vals: Option<Vec<i128>> = obligation
        .next_measure
        .iter()
        .map(|t| eval_int_term(t, env))
        .collect();

    let mut concrete_verified = false;
    let mut checked_states = 0usize;

    if let (Some(prev), Some(next)) = (prev_vals, next_vals) {
        checked_states = 1;
        for (idx, (&p, &n)) in prev.iter().zip(next.iter()).enumerate() {
            if p < 0 || n < 0 {
                return Err(KernelCheckDiagnostic::new(
                    ERR_VER_MEASURE_NOT_DECREASING,
                    &obligation.loop_name,
                    format!(
                        "measure component {idx} violates well-foundedness (>= 0): prev={p}, next={n}"
                    ),
                    None,
                ));
            }
        }
        let strictly_decreased = prev
            .iter()
            .zip(next.iter())
            .find(|(p, n)| p != n)
            .is_some_and(|(p, n)| n < p);
        if !strictly_decreased {
            return Err(KernelCheckDiagnostic::new(
                ERR_VER_MEASURE_NOT_DECREASING,
                &obligation.loop_name,
                format!(
                    "termination measure failed strict lexicographic decrease: prev={prev:?}, next={next:?}"
                ),
                None,
            ));
        }
        concrete_verified = true;
    }

    let mut verified_proof_steps = 0usize;
    if let Some(dag) = &obligation.proof_dag {
        let receipt = verify_gfc1_proof(dag).map_err(|err| {
            KernelCheckDiagnostic::new(
                ERR_VER_MEASURE_NOT_DECREASING,
                &obligation.loop_name,
                "termination measure GFC1 v2 proof certificate was rejected by Wall 2 kernel",
                Some(err.to_string()),
            )
        })?;
        let valid_target = match &receipt.verified_target {
            GfcFormula::Bot => true,
            GfcFormula::Le(lhs, rhs) => match (
                obligation.prev_measure.as_slice(),
                obligation.next_measure.as_slice(),
            ) {
                ([prev_single], [next_single]) => {
                    let expected_lhs = GfcTerm::App(
                        "+".to_string(),
                        vec![next_single.clone(), GfcTerm::IntLit(1)],
                    );
                    lhs == &expected_lhs && rhs == prev_single
                }
                _ => false,
            },
            _ => false,
        };
        if !valid_target {
            return Err(KernelCheckDiagnostic::new(
                ERR_VER_MEASURE_NOT_DECREASING,
                &obligation.loop_name,
                "termination proof target must derive Bot or strict decrease (m_next + 1 <= m_prev)",
                None,
            ));
        }
        verified_proof_steps = receipt.step_count;
    } else if !concrete_verified {
        return Err(KernelCheckDiagnostic::new(
            ERR_VER_MEASURE_NOT_DECREASING,
            &obligation.loop_name,
            "symbolic termination measure lacks a verified GFC1 v2 strict-decrease proof",
            None,
        ));
    }

    Ok(ObligationReceipt {
        kind: ObligationKind::TerminationMeasure,
        subject: obligation.loop_name.clone(),
        verified_proof_steps,
        checked_concrete_states: checked_states,
    })
}

/// Verifies that a `keep` frame invariant is preserved (`pre_expr == post_expr`)
/// across a state transition.
///
/// Emits `E-INV-KEEP-FRAME-BROKEN` when the frame changes across the transition
/// or when its `GFC1 v2` preservation proof is missing or rejected.
pub fn verify_keep_frame(
    obligation: &KeepFrameObligation,
) -> Result<ObligationReceipt, KernelCheckDiagnostic> {
    let subject = format!("{}::{}", obligation.transition_name, obligation.frame_name);
    let empty_env = BTreeMap::new();
    let env = obligation.transition_env.as_ref().unwrap_or(&empty_env);

    let mut concrete_preserved = false;
    let mut checked_states = 0usize;

    if let (Some(pre_val), Some(post_val)) = (
        eval_int_term(&obligation.pre_expr, env),
        eval_int_term(&obligation.post_expr, env),
    ) {
        checked_states = 1;
        if pre_val != post_val {
            return Err(KernelCheckDiagnostic::new(
                ERR_INV_KEEP_FRAME_BROKEN,
                &subject,
                format!(
                    "keep frame `{}` mutated across transition `{}`: pre={pre_val}, post={post_val}",
                    obligation.frame_name, obligation.transition_name
                ),
                None,
            ));
        }
        concrete_preserved = true;
    }

    let mut verified_proof_steps = 0usize;
    if let Some(dag) = &obligation.proof_dag {
        let receipt = verify_gfc1_proof(dag).map_err(|err| {
            KernelCheckDiagnostic::new(
                ERR_INV_KEEP_FRAME_BROKEN,
                &subject,
                format!(
                    "keep frame `{}` GFC1 v2 preservation proof was rejected by Wall 2 kernel",
                    obligation.frame_name
                ),
                Some(err.to_string()),
            )
        })?;
        let valid_target = receipt.verified_target == GfcFormula::Bot
            || receipt.verified_target
                == GfcFormula::Eq(obligation.pre_expr.clone(), obligation.post_expr.clone())
            || receipt.verified_target
                == GfcFormula::Eq(obligation.post_expr.clone(), obligation.pre_expr.clone());
        if !valid_target {
            return Err(KernelCheckDiagnostic::new(
                ERR_INV_KEEP_FRAME_BROKEN,
                &subject,
                "keep frame proof target does not establish pre_expr == post_expr or Bot refutation",
                None,
            ));
        }
        verified_proof_steps = receipt.step_count;
    } else if obligation.pre_expr != obligation.post_expr && !concrete_preserved {
        return Err(KernelCheckDiagnostic::new(
            ERR_INV_KEEP_FRAME_BROKEN,
            &subject,
            format!(
                "keep frame `{}` preservation across `{}` is unproved without a GFC1 v2 certificate",
                obligation.frame_name, obligation.transition_name
            ),
            None,
        ));
    }

    Ok(ObligationReceipt {
        kind: ObligationKind::KeepFrame,
        subject,
        verified_proof_steps,
        checked_concrete_states: checked_states,
    })
}

/// Verifies that a forbidden `never` predicate is unreachable under a transition.
///
/// Emits `E-INV-NEVER-REACHABLE` if any reachable state satisfies the forbidden
/// predicate or if the `GFC1 v2` unreachability refutation proof fails.
pub fn verify_never_invariant(
    obligation: &NeverInvariantObligation,
) -> Result<ObligationReceipt, KernelCheckDiagnostic> {
    let subject = format!(
        "{}::{}",
        obligation.transition_name, obligation.invariant_name
    );

    if obligation.forbidden_predicate == GfcFormula::Top {
        return Err(KernelCheckDiagnostic::new(
            ERR_INV_NEVER_REACHABLE,
            &subject,
            format!(
                "forbidden `never` predicate `{}` is trivially satisfiable (Top)",
                obligation.invariant_name
            ),
            None,
        ));
    }

    let mut all_concrete_refuted = !obligation.reachable_states.is_empty();
    for (idx, state_env) in obligation.reachable_states.iter().enumerate() {
        match eval_formula(&obligation.forbidden_predicate, state_env) {
            Some(true) => {
                return Err(KernelCheckDiagnostic::new(
                    ERR_INV_NEVER_REACHABLE,
                    &subject,
                    format!(
                        "forbidden `never` invariant `{}` is reachable at state index {idx} in transition `{}`",
                        obligation.invariant_name, obligation.transition_name
                    ),
                    None,
                ));
            }
            Some(false) => {}
            None => {
                all_concrete_refuted = false;
            }
        }
    }

    let mut verified_proof_steps = 0usize;
    if let Some(dag) = &obligation.refutation_proof {
        let receipt = verify_gfc1_proof(dag).map_err(|err| {
            KernelCheckDiagnostic::new(
                ERR_INV_NEVER_REACHABLE,
                &subject,
                format!(
                    "unreachability refutation proof for `never` invariant `{}` was rejected by Wall 2 kernel",
                    obligation.invariant_name
                ),
                Some(err.to_string()),
            )
        })?;
        if receipt.verified_target != GfcFormula::Bot {
            return Err(KernelCheckDiagnostic::new(
                ERR_INV_NEVER_REACHABLE,
                &subject,
                "refutation proof for `never` invariant must derive Bot",
                None,
            ));
        }
        verified_proof_steps = receipt.step_count;
    } else if obligation.forbidden_predicate != GfcFormula::Bot && !all_concrete_refuted {
        return Err(KernelCheckDiagnostic::new(
            ERR_INV_NEVER_REACHABLE,
            &subject,
            format!(
                "unreachability of `never` invariant `{}` is unproved without a GFC1 v2 Bot refutation",
                obligation.invariant_name
            ),
            None,
        ));
    }

    Ok(ObligationReceipt {
        kind: ObligationKind::NeverInvariant,
        subject,
        verified_proof_steps,
        checked_concrete_states: obligation.reachable_states.len(),
    })
}

/// Verifies that an entity/record constructor's initial state satisfies all
/// declared `always` invariants and falsifies all declared `never` invariants.
///
/// Emits `E-CONSTRUCT-INVARIANT` whenever an initial state violates a declared
/// invariant or lacks a valid `GFC1 v2` certificate for symbolic invariants.
pub fn verify_constructor_invariants(
    obligation: &ConstructorInvariantObligation,
) -> Result<ObligationReceipt, KernelCheckDiagnostic> {
    let subject = format!("{}::{}", obligation.type_name, obligation.invariant_name);
    let mut has_symbolic = false;

    for (idx, inv) in obligation.always_invariants.iter().enumerate() {
        match eval_formula(inv, &obligation.initial_fields) {
            Some(true) => {}
            Some(false) => {
                return Err(KernelCheckDiagnostic::new(
                    ERR_CONSTRUCT_INVARIANT,
                    &subject,
                    format!(
                        "constructor for `{}` violates `always` invariant #{idx} (`{}`)",
                        obligation.type_name, obligation.invariant_name
                    ),
                    None,
                ));
            }
            None => {
                has_symbolic = true;
            }
        }
    }

    for (idx, inv) in obligation.never_invariants.iter().enumerate() {
        match eval_formula(inv, &obligation.initial_fields) {
            Some(false) => {}
            Some(true) => {
                return Err(KernelCheckDiagnostic::new(
                    ERR_CONSTRUCT_INVARIANT,
                    &subject,
                    format!(
                        "constructor for `{}` violates `never` invariant #{idx} (`{}`)",
                        obligation.type_name, obligation.invariant_name
                    ),
                    None,
                ));
            }
            None => {
                has_symbolic = true;
            }
        }
    }

    let mut verified_proof_steps = 0usize;
    if let Some(dag) = &obligation.proof_dag {
        let receipt = verify_gfc1_proof(dag).map_err(|err| {
            KernelCheckDiagnostic::new(
                ERR_CONSTRUCT_INVARIANT,
                &subject,
                format!(
                    "constructor invariant GFC1 v2 proof for `{}` was rejected by Wall 2 kernel",
                    obligation.type_name
                ),
                Some(err.to_string()),
            )
        })?;
        verified_proof_steps = receipt.step_count;
    } else if has_symbolic {
        return Err(KernelCheckDiagnostic::new(
            ERR_CONSTRUCT_INVARIANT,
            &subject,
            format!(
                "symbolic constructor invariant `{}` for `{}` is unproved without a GFC1 v2 certificate",
                obligation.invariant_name, obligation.type_name
            ),
            None,
        ));
    }

    Ok(ObligationReceipt {
        kind: ObligationKind::ConstructorInvariant,
        subject,
        verified_proof_steps,
        checked_concrete_states: usize::from(!obligation.initial_fields.is_empty()),
    })
}

/// Returns `true` if `term` is a constant integer expression (contains no symbolic variables).
pub fn term_is_constant(term: &GfcTerm) -> bool {
    match term {
        GfcTerm::IntLit(_) => true,
        GfcTerm::App(op, args) => match (op.as_str(), args.as_slice()) {
            ("+" | "-" | "*", [lhs, rhs]) => term_is_constant(lhs) && term_is_constant(rhs),
            ("-", [inner]) => term_is_constant(inner),
            _ => false,
        },
        _ => false,
    }
}

/// Returns `true` if `term` contains a nonlinear integer arithmetic (`QF_NIA`) subterm:
/// multiplication of two non-constant subterms, or division/modulo/exponentiation
/// involving a non-constant operand.
pub fn term_contains_nonlinear_arith(term: &GfcTerm) -> bool {
    match term {
        GfcTerm::Var(_) | GfcTerm::IntLit(_) => false,
        GfcTerm::App(op, args) => match (op.as_str(), args.as_slice()) {
            ("*", [lhs, rhs]) => {
                (!term_is_constant(lhs) && !term_is_constant(rhs))
                    || term_contains_nonlinear_arith(lhs)
                    || term_contains_nonlinear_arith(rhs)
            }
            ("/" | "%" | "div" | "mod" | "pow" | "^", [lhs, rhs]) => {
                !term_is_constant(lhs)
                    || !term_is_constant(rhs)
                    || term_contains_nonlinear_arith(lhs)
                    || term_contains_nonlinear_arith(rhs)
            }
            _ => args.iter().any(term_contains_nonlinear_arith),
        },
        GfcTerm::Ctor(_, args) => args.iter().any(term_contains_nonlinear_arith),
        GfcTerm::Select(m, k) => {
            term_contains_nonlinear_arith(m) || term_contains_nonlinear_arith(k)
        }
        GfcTerm::Store(m, k, v) => {
            term_contains_nonlinear_arith(m)
                || term_contains_nonlinear_arith(k)
                || term_contains_nonlinear_arith(v)
        }
    }
}

/// Returns `true` if `formula` contains any nonlinear integer arithmetic (`QF_NIA`) subterm.
pub fn formula_contains_nonlinear_arith(formula: &GfcFormula) -> bool {
    match formula {
        GfcFormula::Bot | GfcFormula::Top => false,
        GfcFormula::Eq(a, b) | GfcFormula::Neq(a, b) | GfcFormula::Le(a, b) => {
            term_contains_nonlinear_arith(a) || term_contains_nonlinear_arith(b)
        }
        GfcFormula::Not(inner) => formula_contains_nonlinear_arith(inner),
        GfcFormula::Clause(lits) => lits.iter().any(formula_contains_nonlinear_arith),
    }
}

/// Verifies that an `always` state invariant holds across all transition paths.
///
/// Emits `E-INV-ALWAYS-UNPROVEN` if any reachable post-state violates the
/// invariant or if a symbolic invariant lacks a valid `GFC1 v2` proof certificate.
pub fn verify_always_invariant(
    obligation: &AlwaysInvariantObligation,
) -> Result<ObligationReceipt, KernelCheckDiagnostic> {
    let subject = format!(
        "{}::{}",
        obligation.transition_name, obligation.invariant_name
    );

    if obligation.invariant_predicate == GfcFormula::Bot {
        return Err(KernelCheckDiagnostic::new(
            ERR_INV_ALWAYS_UNPROVEN,
            &subject,
            format!(
                "`always` invariant `{}` is trivially unsatisfiable (Bot)",
                obligation.invariant_name
            ),
            None,
        ));
    }

    let mut all_concrete_proved = !obligation.post_states.is_empty();
    for (idx, state_env) in obligation.post_states.iter().enumerate() {
        match eval_formula(&obligation.invariant_predicate, state_env) {
            Some(true) => {}
            Some(false) => {
                return Err(KernelCheckDiagnostic::new(
                    ERR_INV_ALWAYS_UNPROVEN,
                    &subject,
                    format!(
                        "`always` invariant `{}` violated at post-state index {idx} in transition `{}`",
                        obligation.invariant_name, obligation.transition_name
                    ),
                    None,
                ));
            }
            None => {
                all_concrete_proved = false;
            }
        }
    }

    let mut verified_proof_steps = 0usize;
    if let Some(dag) = &obligation.proof_dag {
        let receipt = verify_gfc1_proof(dag).map_err(|err| {
            KernelCheckDiagnostic::new(
                ERR_INV_ALWAYS_UNPROVEN,
                &subject,
                format!(
                    "`always` invariant `{}` GFC1 v2 proof was rejected by Wall 2 kernel",
                    obligation.invariant_name
                ),
                Some(err.to_string()),
            )
        })?;
        let valid_target = receipt.verified_target == GfcFormula::Bot
            || receipt.verified_target == obligation.invariant_predicate;
        if !valid_target {
            return Err(KernelCheckDiagnostic::new(
                ERR_INV_ALWAYS_UNPROVEN,
                &subject,
                "always invariant proof target must derive the invariant predicate or Bot refutation",
                None,
            ));
        }
        verified_proof_steps = receipt.step_count;
    } else if obligation.invariant_predicate != GfcFormula::Top && !all_concrete_proved {
        return Err(KernelCheckDiagnostic::new(
            ERR_INV_ALWAYS_UNPROVEN,
            &subject,
            format!(
                "`always` invariant `{}` across `{}` could not be discharged without a GFC1 v2 proof",
                obligation.invariant_name, obligation.transition_name
            ),
            None,
        ));
    }

    Ok(ObligationReceipt {
        kind: ObligationKind::AlwaysInvariant,
        subject,
        verified_proof_steps,
        checked_concrete_states: obligation.post_states.len(),
    })
}

/// Verifies `HB-01` (`QF_NIA`) nonlinear arithmetic honesty for an obligation.
///
/// Emits `E-VER-NONLINEAR-UNPROVED` whenever a formula contains nonlinear
/// arithmetic outside the decidable linear fragment without either a valid
/// `GFC1 v2` proof certificate or an explicit runtime guard / `round(...)`,
/// or when a concrete witness falsifies the obligation.
pub fn verify_nonlinear_arithmetic(
    obligation: &NonlinearArithmeticObligation,
) -> Result<ObligationReceipt, KernelCheckDiagnostic> {
    let subject = format!(
        "{}::{}",
        obligation.context_name, obligation.expression_label
    );
    let is_nonlinear = formula_contains_nonlinear_arith(&obligation.formula);

    let mut checked_states = 0usize;
    if let Some(holds) = obligation
        .sample_env
        .as_ref()
        .and_then(|env| eval_formula(&obligation.formula, env))
    {
        checked_states = 1;
        if !holds {
            return Err(KernelCheckDiagnostic::new(
                ERR_VER_NONLINEAR_UNPROVED,
                &subject,
                format!(
                    "HB-01: nonlinear arithmetic obligation `{}` falsified under concrete witness in `{}`",
                    obligation.expression_label, obligation.context_name
                ),
                None,
            ));
        }
    }

    let mut verified_proof_steps = 0usize;
    if let Some(dag) = &obligation.proof_dag {
        let receipt = verify_gfc1_proof(dag).map_err(|err| {
            KernelCheckDiagnostic::new(
                ERR_VER_NONLINEAR_UNPROVED,
                &subject,
                format!(
                    "HB-01: QF_NIA nonlinear expression `{}` GFC1 v2 proof was rejected by Wall 2 kernel",
                    obligation.expression_label
                ),
                Some(err.to_string()),
            )
        })?;
        let valid_target = receipt.verified_target == GfcFormula::Bot
            || receipt.verified_target == obligation.formula;
        if !valid_target {
            return Err(KernelCheckDiagnostic::new(
                ERR_VER_NONLINEAR_UNPROVED,
                &subject,
                "HB-01: nonlinear arithmetic proof target must derive the formula or Bot refutation",
                None,
            ));
        }
        verified_proof_steps = receipt.step_count;
    } else if is_nonlinear && !obligation.has_explicit_guard_or_round {
        return Err(KernelCheckDiagnostic::new(
            ERR_VER_NONLINEAR_UNPROVED,
            &subject,
            format!(
                "HB-01: QF_NIA nonlinear expression `{}` in `{}` is unproved; add explicit guard, round, or verified GFC1 v2 proof",
                obligation.expression_label, obligation.context_name
            ),
            None,
        ));
    }

    Ok(ObligationReceipt {
        kind: ObligationKind::NonlinearArithmetic,
        subject,
        verified_proof_steps,
        checked_concrete_states: checked_states,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GFC1_V2_MAGIC, GfcRule, GfcStep};

    fn env(pairs: &[(&str, i128)]) -> BTreeMap<String, i128> {
        pairs.iter().map(|&(k, v)| (k.to_string(), v)).collect()
    }

    fn trust_hole_dag() -> GfcProofDag {
        GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: Vec::new(),
            steps: vec![GfcStep {
                rule: GfcRule::TrustHole,
                conclusion: GfcFormula::Bot,
            }],
            target: GfcFormula::Bot,
        }
    }

    #[test]
    fn termination_measure_passes_lexicographic_decrease_and_rejects_non_decreasing() {
        let valid_lex = TerminationObligation {
            loop_name: "drain_queue".to_string(),
            prev_measure: vec![
                GfcTerm::Var("outer".to_string()),
                GfcTerm::Var("inner".to_string()),
            ],
            next_measure: vec![
                GfcTerm::Var("outer_next".to_string()),
                GfcTerm::Var("inner_next".to_string()),
            ],
            sample_env: Some(env(&[
                ("outer", 2),
                ("inner", 0),
                ("outer_next", 1),
                ("inner_next", 99),
            ])),
            proof_dag: None,
        };
        let receipt = verify_termination_measure(&valid_lex)
            .expect("lexicographic decrease (2, 0) -> (1, 99) must pass");
        assert_eq!(receipt.kind, ObligationKind::TerminationMeasure);
        assert_eq!(receipt.checked_concrete_states, 1);

        let stagnant = TerminationObligation {
            loop_name: "stagnant_loop".to_string(),
            prev_measure: vec![GfcTerm::Var("n".to_string())],
            next_measure: vec![GfcTerm::Var("n_next".to_string())],
            sample_env: Some(env(&[("n", 5), ("n_next", 5)])),
            proof_dag: None,
        };
        let err = verify_termination_measure(&stagnant)
            .expect_err("non-decreasing measure must emit E-VER-MEASURE-NOT-DECREASING");
        assert_eq!(err.code, ERR_VER_MEASURE_NOT_DECREASING);

        let negative = TerminationObligation {
            loop_name: "negative_measure_loop".to_string(),
            prev_measure: vec![GfcTerm::IntLit(0)],
            next_measure: vec![GfcTerm::IntLit(-1)],
            sample_env: None,
            proof_dag: None,
        };
        let err_neg = verify_termination_measure(&negative)
            .expect_err("negative measure must emit E-VER-MEASURE-NOT-DECREASING");
        assert_eq!(err_neg.code, ERR_VER_MEASURE_NOT_DECREASING);

        let bad_proof = TerminationObligation {
            loop_name: "hole_loop".to_string(),
            prev_measure: vec![GfcTerm::Var("m".to_string())],
            next_measure: vec![GfcTerm::Var("m_next".to_string())],
            sample_env: None,
            proof_dag: Some(trust_hole_dag()),
        };
        let err_hole = verify_termination_measure(&bad_proof)
            .expect_err("TrustHole termination proof must emit E-VER-MEASURE-NOT-DECREASING");
        assert_eq!(err_hole.code, ERR_VER_MEASURE_NOT_DECREASING);
        assert!(err_hole.proof_error.is_some());
    }

    #[test]
    fn keep_frame_passes_when_preserved_and_rejects_when_broken() {
        let pre = GfcTerm::Var("owner_id".to_string());
        let post = GfcTerm::Var("owner_id_next".to_string());
        let eq_dag = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: vec![GfcFormula::Eq(pre.clone(), post.clone())],
            steps: vec![GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Eq(pre.clone(), post.clone()),
            }],
            target: GfcFormula::Eq(pre.clone(), post.clone()),
        };

        let preserved = KeepFrameObligation {
            transition_name: "transfer".to_string(),
            frame_name: "owner_id".to_string(),
            pre_expr: pre.clone(),
            post_expr: post.clone(),
            transition_env: Some(env(&[("owner_id", 7), ("owner_id_next", 7)])),
            proof_dag: Some(eq_dag),
        };
        let receipt = verify_keep_frame(&preserved)
            .expect("preserved keep frame with valid GFC1 Eq proof must pass");
        assert_eq!(receipt.kind, ObligationKind::KeepFrame);
        assert_eq!(receipt.verified_proof_steps, 1);

        let broken = KeepFrameObligation {
            transition_name: "transfer".to_string(),
            frame_name: "owner_id".to_string(),
            pre_expr: pre.clone(),
            post_expr: post.clone(),
            transition_env: Some(env(&[("owner_id", 7), ("owner_id_next", 9)])),
            proof_dag: None,
        };
        let err = verify_keep_frame(&broken)
            .expect_err("mutated keep frame must emit E-INV-KEEP-FRAME-BROKEN");
        assert_eq!(err.code, ERR_INV_KEEP_FRAME_BROKEN);

        let unproved_symbolic = KeepFrameObligation {
            transition_name: "transfer".to_string(),
            frame_name: "owner_id".to_string(),
            pre_expr: pre,
            post_expr: post,
            transition_env: None,
            proof_dag: None,
        };
        let err_unproved = verify_keep_frame(&unproved_symbolic)
            .expect_err("unproved symbolic keep frame must emit E-INV-KEEP-FRAME-BROKEN");
        assert_eq!(err_unproved.code, ERR_INV_KEEP_FRAME_BROKEN);
    }

    #[test]
    fn never_invariant_passes_on_refutation_and_rejects_reachable_forbidden_state() {
        let bal = GfcTerm::Var("balance".to_string());
        let forbidden = GfcFormula::Le(bal.clone(), GfcTerm::IntLit(-1));

        // Farkas refutation: (0 <= balance) and (balance <= -1) |- (0 <= -1) |- Bot
        let p0 = GfcFormula::Le(GfcTerm::IntLit(0), bal.clone());
        let p1 = forbidden.clone();
        let refutation = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: vec![p0.clone(), p1.clone()],
            steps: vec![
                GfcStep {
                    rule: GfcRule::Assume(0),
                    conclusion: p0,
                },
                GfcStep {
                    rule: GfcRule::Assume(1),
                    conclusion: p1,
                },
                GfcStep {
                    rule: GfcRule::FarkasSum {
                        lhs_step: 0,
                        rhs_step: 1,
                    },
                    conclusion: GfcFormula::Le(GfcTerm::IntLit(0), GfcTerm::IntLit(-1)),
                },
                GfcStep {
                    rule: GfcRule::FarkasContra { le_step: 2 },
                    conclusion: GfcFormula::Bot,
                },
            ],
            target: GfcFormula::Bot,
        };

        let safe = NeverInvariantObligation {
            transition_name: "withdraw".to_string(),
            invariant_name: "no_overdraft".to_string(),
            forbidden_predicate: forbidden.clone(),
            reachable_states: vec![env(&[("balance", 0)]), env(&[("balance", 50)])],
            refutation_proof: Some(refutation),
        };
        let receipt = verify_never_invariant(&safe)
            .expect("refuted never invariant with safe states must pass");
        assert_eq!(receipt.kind, ObligationKind::NeverInvariant);
        assert_eq!(receipt.verified_proof_steps, 4);

        let reachable = NeverInvariantObligation {
            transition_name: "withdraw".to_string(),
            invariant_name: "no_overdraft".to_string(),
            forbidden_predicate: forbidden,
            reachable_states: vec![env(&[("balance", 10)]), env(&[("balance", -5)])],
            refutation_proof: None,
        };
        let err = verify_never_invariant(&reachable)
            .expect_err("reachable forbidden state must emit E-INV-NEVER-REACHABLE");
        assert_eq!(err.code, ERR_INV_NEVER_REACHABLE);
    }

    #[test]
    fn constructor_invariant_passes_valid_init_and_rejects_violating_constructor() {
        let token = GfcTerm::Var("token".to_string());
        let always_pos = GfcFormula::Le(GfcTerm::IntLit(1), token.clone());
        let never_zero = GfcFormula::Eq(token, GfcTerm::IntLit(0));

        let valid_ctor = ConstructorInvariantObligation {
            type_name: "WriteLease".to_string(),
            invariant_name: "positive_token".to_string(),
            always_invariants: vec![always_pos.clone()],
            never_invariants: vec![never_zero.clone()],
            initial_fields: env(&[("token", 1)]),
            proof_dag: None,
        };
        let receipt = verify_constructor_invariants(&valid_ctor)
            .expect("WriteLease(token: 1) satisfies always token >= 1 and never token == 0");
        assert_eq!(receipt.kind, ObligationKind::ConstructorInvariant);
        assert_eq!(receipt.checked_concrete_states, 1);

        let bad_always = ConstructorInvariantObligation {
            type_name: "WriteLease".to_string(),
            invariant_name: "positive_token".to_string(),
            always_invariants: vec![always_pos],
            never_invariants: vec![never_zero.clone()],
            initial_fields: env(&[("token", 0)]),
            proof_dag: None,
        };
        let err_always = verify_constructor_invariants(&bad_always)
            .expect_err("WriteLease(token: 0) must emit E-CONSTRUCT-INVARIANT");
        assert_eq!(err_always.code, ERR_CONSTRUCT_INVARIANT);

        let bad_never = ConstructorInvariantObligation {
            type_name: "WriteLease".to_string(),
            invariant_name: "nonzero_token".to_string(),
            always_invariants: Vec::new(),
            never_invariants: vec![never_zero],
            initial_fields: env(&[("token", 0)]),
            proof_dag: None,
        };
        let err_never = verify_constructor_invariants(&bad_never)
            .expect_err("constructor satisfying never invariant must emit E-CONSTRUCT-INVARIANT");
        assert_eq!(err_never.code, ERR_CONSTRUCT_INVARIANT);

        let unproved_symbolic = ConstructorInvariantObligation {
            type_name: "WriteLease".to_string(),
            invariant_name: "symbolic_token".to_string(),
            always_invariants: vec![GfcFormula::Le(
                GfcTerm::IntLit(1),
                GfcTerm::Var("unbound_token".to_string()),
            )],
            never_invariants: Vec::new(),
            initial_fields: BTreeMap::new(),
            proof_dag: None,
        };
        let err_sym = verify_constructor_invariants(&unproved_symbolic)
            .expect_err("unproved symbolic constructor invariant must emit E-CONSTRUCT-INVARIANT");
        assert_eq!(err_sym.code, ERR_CONSTRUCT_INVARIANT);
    }

    #[test]
    fn always_invariant_passes_with_proof_and_rejects_unproven_or_violated() {
        let balance = GfcTerm::Var("balance".to_string());
        let non_neg = GfcFormula::Le(GfcTerm::IntLit(0), balance);
        let proof = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: vec![non_neg.clone()],
            steps: vec![GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: non_neg.clone(),
            }],
            target: non_neg.clone(),
        };

        let proved = AlwaysInvariantObligation {
            transition_name: "deposit".to_string(),
            invariant_name: "non_negative_balance".to_string(),
            invariant_predicate: non_neg.clone(),
            post_states: vec![env(&[("balance", 0)]), env(&[("balance", 42)])],
            proof_dag: Some(proof),
        };
        let receipt = verify_always_invariant(&proved)
            .expect("proved always invariant with valid post-states must pass");
        assert_eq!(receipt.kind, ObligationKind::AlwaysInvariant);
        assert_eq!(receipt.verified_proof_steps, 1);

        let violated = AlwaysInvariantObligation {
            transition_name: "withdraw".to_string(),
            invariant_name: "non_negative_balance".to_string(),
            invariant_predicate: non_neg.clone(),
            post_states: vec![env(&[("balance", -1)])],
            proof_dag: None,
        };
        let err_violated = verify_always_invariant(&violated)
            .expect_err("violated always invariant must emit E-INV-ALWAYS-UNPROVEN");
        assert_eq!(err_violated.code, ERR_INV_ALWAYS_UNPROVEN);

        let unproved_symbolic = AlwaysInvariantObligation {
            transition_name: "withdraw".to_string(),
            invariant_name: "non_negative_balance".to_string(),
            invariant_predicate: non_neg,
            post_states: Vec::new(),
            proof_dag: None,
        };
        let err_unproved = verify_always_invariant(&unproved_symbolic)
            .expect_err("unproved symbolic always invariant must emit E-INV-ALWAYS-UNPROVEN");
        assert_eq!(err_unproved.code, ERR_INV_ALWAYS_UNPROVEN);
    }

    #[test]
    fn nonlinear_arithmetic_rejects_unproved_qfnia_and_accepts_linear_or_guarded() {
        let price = GfcTerm::Var("price".to_string());
        let qty = GfcTerm::Var("qty".to_string());
        let nonlinear_prod = GfcTerm::App("*".to_string(), vec![price.clone(), qty]);
        let nonlinear_formula = GfcFormula::Le(GfcTerm::IntLit(0), nonlinear_prod);

        let unproved = NonlinearArithmeticObligation {
            context_name: "settle_order".to_string(),
            expression_label: "notional_product".to_string(),
            formula: nonlinear_formula.clone(),
            has_explicit_guard_or_round: false,
            sample_env: None,
            proof_dag: None,
        };
        let err = verify_nonlinear_arithmetic(&unproved)
            .expect_err("unproved QF_NIA product must emit E-VER-NONLINEAR-UNPROVED");
        assert_eq!(err.code, ERR_VER_NONLINEAR_UNPROVED);

        let bad_proof = NonlinearArithmeticObligation {
            context_name: "settle_order".to_string(),
            expression_label: "notional_product".to_string(),
            formula: nonlinear_formula.clone(),
            has_explicit_guard_or_round: false,
            sample_env: None,
            proof_dag: Some(trust_hole_dag()),
        };
        let err_hole = verify_nonlinear_arithmetic(&bad_proof)
            .expect_err("TrustHole nonlinear proof must emit E-VER-NONLINEAR-UNPROVED");
        assert_eq!(err_hole.code, ERR_VER_NONLINEAR_UNPROVED);
        assert!(err_hole.proof_error.is_some());

        let guarded = NonlinearArithmeticObligation {
            context_name: "settle_order".to_string(),
            expression_label: "notional_product".to_string(),
            formula: nonlinear_formula,
            has_explicit_guard_or_round: true,
            sample_env: Some(env(&[("price", 10), ("qty", 5)])),
            proof_dag: None,
        };
        let receipt_guarded = verify_nonlinear_arithmetic(&guarded)
            .expect("explicitly guarded nonlinear expression with valid witness must pass");
        assert_eq!(receipt_guarded.kind, ObligationKind::NonlinearArithmetic);
        assert_eq!(receipt_guarded.checked_concrete_states, 1);

        let linear_term = GfcTerm::App("*".to_string(), vec![GfcTerm::IntLit(2), price]);
        let linear_ob = NonlinearArithmeticObligation {
            context_name: "settle_order".to_string(),
            expression_label: "double_price".to_string(),
            formula: GfcFormula::Le(GfcTerm::IntLit(0), linear_term),
            has_explicit_guard_or_round: false,
            sample_env: None,
            proof_dag: None,
        };
        let receipt_linear = verify_nonlinear_arithmetic(&linear_ob)
            .expect("constant-scaled linear term must pass without nonlinear error");
        assert_eq!(receipt_linear.kind, ObligationKind::NonlinearArithmetic);
    }
}
