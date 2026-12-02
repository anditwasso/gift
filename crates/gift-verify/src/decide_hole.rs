// SPDX-License-Identifier: MPL-2.0
//! First-class `decide` hole solver and MARCO MUS/MCS explanation engine
//! (`spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md` §4.3).
//!
//! Orchestrates [`BuiltinDecisionEngine`], closed-interval narrowing, and
//! [`MarcoEnumerator`] under a deterministic [`VerifyBudget`] to classify every
//! `decide` hole into:
//! - [`DecideHoleOutcome::UniqueSolution`]
//! - [`DecideHoleOutcome::MultipleSolutions`]
//! - [`DecideHoleOutcome::Unsatisfiable`] with source-mapped MARCO MUS/MCS sets.

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::module::{TY_BOOL, TY_I64, TY_U64};
use gift_ir::span::DebugSpan;
use gift_ir::unified_kernel::ClosedInterval;
use gift_ir::upq::TypeId;

use crate::marco_mus::{ConstraintId, ConstraintOracle, MarcoConfig, MarcoEnumerator, MarcoStatus};
use crate::smtlib::{
    BuiltinDecisionEngine, CheckSatResult, EvalValue, Model, SmtLogic, SmtScript, Sort, Term,
};
use crate::{BudgetExhausted, UnknownReason, VerifyBudget};

/// A single local or path constraint attached to a `decide` hole, carrying its
/// `GFTSPAN1` [`DebugSpan`] provenance for MARCO MUS reporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideHoleConstraint {
    pub constraint_id: ConstraintId,
    pub span: DebugSpan,
    pub polarity: bool,
    pub source_excerpt: String,
    pub term: Term,
}

/// A lexical binding visible at the `decide` hole site, with optional verified interval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideHoleBinding {
    pub name: String,
    pub expected_type: TypeId,
    pub interval: Option<(i64, i64)>,
}

/// Complete metadata describing a `decide` hole submitted for deterministic solving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideHoleMetadata {
    pub hole_id: u32,
    pub hole_var: String,
    pub expected_type: TypeId,
    pub span: DebugSpan,
    pub strict: bool,
    pub hint: Option<String>,
    pub local_bindings: Vec<DecideHoleBinding>,
    pub constraints: Vec<DecideHoleConstraint>,
}

impl DecideHoleMetadata {
    /// Creates metadata for a `decide` hole with canonical unknown symbol `?h_<hole_id>`.
    #[must_use]
    pub fn new(hole_id: u32, expected_type: TypeId, span: DebugSpan, strict: bool) -> Self {
        Self {
            hole_id,
            hole_var: format!("?h_{hole_id}"),
            expected_type,
            span,
            strict,
            hint: None,
            local_bindings: Vec::new(),
            constraints: Vec::new(),
        }
    }
}

/// Source-mapped MARCO MUS/MCS explanation returned when a `decide` hole is unsatisfiable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideMusExplanation {
    pub muses: Vec<Vec<ConstraintId>>,
    pub mcses: Vec<Vec<ConstraintId>>,
    pub mus_spans: Vec<Vec<(ConstraintId, DebugSpan, String)>>,
    pub marco_status: MarcoStatus,
    pub oracle_queries: u64,
}

/// Three-state verdict produced by [`solve_decide_hole`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecideHoleOutcome {
    UniqueSolution(String),
    MultipleSolutions(Vec<String>),
    Unsatisfiable(DecideMusExplanation),
}

impl DecideHoleOutcome {
    /// Returns `true` if the `decide` hole resolved to a unique solution.
    #[must_use]
    pub const fn is_unique(&self) -> bool {
        matches!(self, Self::UniqueSolution(_))
    }

    /// Returns `true` if multiple distinct satisfying solutions were found.
    #[must_use]
    pub const fn is_multiple(&self) -> bool {
        matches!(self, Self::MultipleSolutions(_))
    }

    /// Returns `true` if the hole constraints are unsatisfiable.
    #[must_use]
    pub const fn is_unsatisfiable(&self) -> bool {
        matches!(self, Self::Unsatisfiable(_))
    }

    /// Returns the synthesized expression string if the outcome is [`Self::UniqueSolution`].
    #[must_use]
    pub fn unique_expr(&self) -> Option<&str> {
        match self {
            Self::UniqueSolution(expr) => Some(expr.as_str()),
            _ => None,
        }
    }
}

/// Deterministic failure while solving a `decide` hole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecideSolveError {
    BudgetExhausted(BudgetExhausted),
    UnsupportedType(TypeId),
    Unknown(UnknownReason),
}

impl fmt::Display for DecideSolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BudgetExhausted(b) => write!(f, "decide solver budget exhausted: {b:?}"),
            Self::UnsupportedType(ty) => {
                write!(
                    f,
                    "unsupported decide hole target type: TypeId({})",
                    ty.raw()
                )
            }
            Self::Unknown(r) => write!(f, "decide solver returned unknown: {r:?}"),
        }
    }
}

fn sort_for_type(ty: TypeId) -> Result<Sort, DecideSolveError> {
    if ty == TY_BOOL {
        Ok(Sort::Bool)
    } else if ty == TY_I64 || ty == TY_U64 {
        Ok(Sort::Int)
    } else {
        Err(DecideSolveError::UnsupportedType(ty))
    }
}

fn build_base_script(
    meta: &DecideHoleMetadata,
    hole_sort: &Sort,
) -> Result<(SmtScript, Vec<Term>), DecideSolveError> {
    let mut script = SmtScript::new(SmtLogic::QfLia);
    script.declare_const(meta.hole_var.clone(), hole_sort.clone());

    let mut base_assertions = Vec::new();
    if meta.expected_type == TY_U64 {
        let nonneg = Term::ge(Term::var(&meta.hole_var), Term::int_val(0));
        script.assert(nonneg.clone());
        base_assertions.push(nonneg);
    }

    for binding in &meta.local_bindings {
        let bsort = sort_for_type(binding.expected_type)?;
        script.declare_const(binding.name.clone(), bsort);
        if binding.expected_type == TY_U64 {
            let nonneg = Term::ge(Term::var(&binding.name), Term::int_val(0));
            script.assert(nonneg.clone());
            base_assertions.push(nonneg);
        }
        if let Some((lo, hi)) = binding.interval {
            let lo_t = Term::ge(Term::var(&binding.name), Term::int_val(lo));
            let hi_t = Term::le(Term::var(&binding.name), Term::int_val(hi));
            script.assert(lo_t.clone());
            script.assert(hi_t.clone());
            base_assertions.push(lo_t);
            base_assertions.push(hi_t);
        }
    }

    Ok((script, base_assertions))
}

fn extract_direct_interval(meta: &DecideHoleMetadata) -> ClosedInterval {
    let mut iv = if meta.expected_type == TY_U64 {
        ClosedInterval::range(0, i64::MAX as i128)
    } else {
        ClosedInterval::range(i64::MIN as i128, i64::MAX as i128)
    };
    for c in &meta.constraints {
        if let Some(local) = interval_from_term(&c.term, &meta.hole_var, true) {
            iv = interval_meet(iv, local);
        }
    }
    iv
}

fn interval_from_term(term: &Term, var: &str, positive: bool) -> Option<ClosedInterval> {
    match term {
        Term::Not(inner) => interval_from_term(inner, var, !positive),
        Term::And(items) if positive => {
            let mut acc = ClosedInterval::range(i64::MIN as i128, i64::MAX as i128);
            let mut any = false;
            for item in items {
                if let Some(sub) = interval_from_term(item, var, true) {
                    acc = interval_meet(acc, sub);
                    any = true;
                }
            }
            any.then_some(acc)
        }
        Term::Eq(lhs, rhs) if positive => match (lhs.as_ref(), rhs.as_ref()) {
            (Term::Var(n), Term::ConstInt(k)) | (Term::ConstInt(k), Term::Var(n)) if n == var => {
                Some(ClosedInterval::singleton(*k as i128))
            }
            _ => None,
        },
        Term::Le(lhs, rhs) => match (lhs.as_ref(), rhs.as_ref()) {
            (Term::Var(n), Term::ConstInt(k)) if n == var => {
                let k128 = *k as i128;
                Some(if positive {
                    ClosedInterval::range(i64::MIN as i128, k128)
                } else {
                    ClosedInterval::range(k128.saturating_add(1), i64::MAX as i128)
                })
            }
            (Term::ConstInt(k), Term::Var(n)) if n == var => {
                let k128 = *k as i128;
                Some(if positive {
                    ClosedInterval::range(k128, i64::MAX as i128)
                } else {
                    ClosedInterval::range(i64::MIN as i128, k128.saturating_sub(1))
                })
            }
            _ => None,
        },
        Term::Lt(lhs, rhs) => match (lhs.as_ref(), rhs.as_ref()) {
            (Term::Var(n), Term::ConstInt(k)) if n == var => {
                let k128 = *k as i128;
                Some(if positive {
                    ClosedInterval::range(i64::MIN as i128, k128.saturating_sub(1))
                } else {
                    ClosedInterval::range(k128, i64::MAX as i128)
                })
            }
            (Term::ConstInt(k), Term::Var(n)) if n == var => {
                let k128 = *k as i128;
                Some(if positive {
                    ClosedInterval::range(k128.saturating_add(1), i64::MAX as i128)
                } else {
                    ClosedInterval::range(i64::MIN as i128, k128)
                })
            }
            _ => None,
        },
        _ => None,
    }
}

fn candidate_from_model(model: &Model, hole_var: &str, hole_sort: &Sort) -> Option<(String, Term)> {
    match hole_sort {
        Sort::Bool => {
            let b = model.bools.get(hole_var).copied().unwrap_or(false);
            let expr = if b { "true" } else { "false" };
            Some((String::from(expr), Term::bool_val(b)))
        }
        Sort::Int => {
            let v = model.ints.get(hole_var).copied().unwrap_or(0);
            Some((v.to_string(), Term::int_val(v)))
        }
        Sort::BitVec(_) | Sort::Array(_, _) | Sort::Adt(_) => None,
    }
}

struct HoleConstraintOracle<'a> {
    engine: &'a BuiltinDecisionEngine,
    base_script: &'a SmtScript,
    by_id: BTreeMap<ConstraintId, &'a DecideHoleConstraint>,
    unknown_reason: Option<UnknownReason>,
}

impl ConstraintOracle for HoleConstraintOracle<'_> {
    fn is_sat(
        &mut self,
        subset: &[ConstraintId],
        budget: &mut VerifyBudget,
    ) -> Result<bool, BudgetExhausted> {
        let mut script = self.base_script.clone();
        for cid in subset {
            if let Some(c) = self.by_id.get(cid) {
                script.assert(c.term.clone());
            }
        }
        match self.engine.check_sat(&script, budget) {
            CheckSatResult::Sat(_) => Ok(true),
            CheckSatResult::Unsat(_) => Ok(false),
            CheckSatResult::Unknown(UnknownReason::BudgetExhausted(b)) => Err(b),
            CheckSatResult::Unknown(reason) => {
                // Fail closed: never treat an inconclusive solver verdict as UNSAT,
                // otherwise MARCO could fabricate a bogus MUS over satisfiable subsets.
                self.unknown_reason = Some(reason);
                Err(BudgetExhausted::OpCountLimit {
                    used: budget.used_op_count,
                    max: budget.max_op_count,
                })
            }
        }
    }
}

fn run_marco_mus(
    meta: &DecideHoleMetadata,
    base_script: &SmtScript,
    engine: &BuiltinDecisionEngine,
    budget: &mut VerifyBudget,
) -> Result<DecideMusExplanation, DecideSolveError> {
    let mut by_id = BTreeMap::new();
    let mut ids = Vec::with_capacity(meta.constraints.len());
    for c in &meta.constraints {
        by_id.insert(c.constraint_id, c);
        ids.push(c.constraint_id);
    }
    ids.sort_unstable();
    ids.dedup();

    let mut oracle = HoleConstraintOracle {
        engine,
        base_script,
        by_id: by_id.clone(),
        unknown_reason: None,
    };
    let enumerator = MarcoEnumerator::new(MarcoConfig {
        max_mus: 3,
        max_mss: 64,
        prefer_maximal_seeds: true,
    });
    let res = enumerator.enumerate(&ids, &mut oracle, budget);
    if let Some(reason) = oracle.unknown_reason {
        return Err(DecideSolveError::Unknown(reason));
    }
    if let MarcoStatus::BudgetExhausted(b) = res.status {
        return Err(DecideSolveError::BudgetExhausted(b));
    }

    let mus_spans = res
        .muses
        .iter()
        .map(|mus| {
            mus.iter()
                .filter_map(|cid| {
                    by_id
                        .get(cid)
                        .map(|c| (*cid, c.span, c.source_excerpt.clone()))
                })
                .collect()
        })
        .collect();

    Ok(DecideMusExplanation {
        muses: res.muses,
        mcses: res.mcses,
        mus_spans,
        marco_status: res.status,
        oracle_queries: res.oracle_queries,
    })
}

/// Solves a first-class `decide` hole into [`DecideHoleOutcome::UniqueSolution`],
/// [`DecideHoleOutcome::MultipleSolutions`], or [`DecideHoleOutcome::Unsatisfiable`]
/// with MARCO MUS/MCS provenance.
///
/// # Errors
///
/// Returns [`DecideSolveError`] if the hole or binding type is unsupported, the deterministic
/// `budget` is exhausted, or the underlying decision engine returns [`UnknownReason`].
pub fn solve_decide_hole(
    meta: &DecideHoleMetadata,
    budget: &mut VerifyBudget,
) -> Result<DecideHoleOutcome, DecideSolveError> {
    const MAX_CANDIDATES: usize = 4;

    let hole_sort = sort_for_type(meta.expected_type)?;
    let (base_script, _base_assertions) = build_base_script(meta, &hole_sort)?;
    let engine = BuiltinDecisionEngine::new();

    // Fast closed-interval unsatisfiability check for integer holes.
    if hole_sort == Sort::Int {
        let iv = extract_direct_interval(meta);
        if matches!(iv, ClosedInterval::Bottom) {
            let mus = run_marco_mus(meta, &base_script, &engine, budget)?;
            return Ok(DecideHoleOutcome::Unsatisfiable(mus));
        }
    }

    let mut full_script = base_script.clone();
    for c in &meta.constraints {
        full_script.assert(c.term.clone());
    }

    // Phase 1: Existence query.
    let first_model = match engine.check_sat(&full_script, budget) {
        CheckSatResult::Sat(m) => m,
        CheckSatResult::Unsat(_) => {
            let mus = run_marco_mus(meta, &base_script, &engine, budget)?;
            return Ok(DecideHoleOutcome::Unsatisfiable(mus));
        }
        CheckSatResult::Unknown(UnknownReason::BudgetExhausted(b)) => {
            return Err(DecideSolveError::BudgetExhausted(b));
        }
        CheckSatResult::Unknown(r) => return Err(DecideSolveError::Unknown(r)),
    };

    if full_script
        .assertions
        .iter()
        .any(|t| first_model.eval_term(t) == Some(EvalValue::Bool(false)))
    {
        return Err(DecideSolveError::Unknown(UnknownReason::IncompleteTheory));
    }

    let Some((first_expr, first_val_term)) =
        candidate_from_model(&first_model, &meta.hole_var, &hole_sort)
    else {
        return Err(DecideSolveError::UnsupportedType(meta.expected_type));
    };

    // Phase 2: Uniqueness query via blocking clause `?h != M1`.
    let mut blocked_script = full_script;
    blocked_script.assert(Term::neq(Term::var(&meta.hole_var), first_val_term));

    let mut candidates = vec![first_expr];
    while candidates.len() < MAX_CANDIDATES {
        match engine.check_sat(&blocked_script, budget) {
            CheckSatResult::Unsat(_) => {
                if candidates.len() == 1 {
                    return Ok(DecideHoleOutcome::UniqueSolution(candidates.remove(0)));
                }
                return Ok(DecideHoleOutcome::MultipleSolutions(candidates));
            }
            CheckSatResult::Sat(next_model) => {
                if blocked_script
                    .assertions
                    .iter()
                    .any(|t| next_model.eval_term(t) == Some(EvalValue::Bool(false)))
                {
                    return Err(DecideSolveError::Unknown(UnknownReason::IncompleteTheory));
                }
                let Some((next_expr, next_val_term)) =
                    candidate_from_model(&next_model, &meta.hole_var, &hole_sort)
                else {
                    return Err(DecideSolveError::UnsupportedType(meta.expected_type));
                };
                if candidates.contains(&next_expr) {
                    // Fail closed if the solver repeats an already-blocked candidate.
                    return Err(DecideSolveError::Unknown(UnknownReason::IncompleteTheory));
                }
                candidates.push(next_expr);
                blocked_script.assert(Term::neq(Term::var(&meta.hole_var), next_val_term));
            }
            CheckSatResult::Unknown(UnknownReason::BudgetExhausted(b)) => {
                return Err(DecideSolveError::BudgetExhausted(b));
            }
            CheckSatResult::Unknown(reason) => {
                // Fail closed: if uniqueness (`?h != M1`) is inconclusive, never certify UniqueSolution.
                if candidates.len() == 1 {
                    return Err(DecideSolveError::Unknown(reason));
                }
                break;
            }
        }
    }

    if candidates.len() == 1 {
        return Err(DecideSolveError::Unknown(UnknownReason::IncompleteTheory));
    }
    Ok(DecideHoleOutcome::MultipleSolutions(candidates))
}

#[cfg(test)]
#[path = "decide_hole_tests.rs"]
mod tests;

const fn interval_meet(a: ClosedInterval, b: ClosedInterval) -> ClosedInterval {
    match (a, b) {
        (ClosedInterval::Bottom, _) | (_, ClosedInterval::Bottom) => ClosedInterval::Bottom,
        (ClosedInterval::Top, x) | (x, ClosedInterval::Top) => x,
        (ClosedInterval::Range(a0, a1), ClosedInterval::Range(b0, b1)) => {
            let lo = if a0 > b0 { a0 } else { b0 };
            let hi = if a1 < b1 { a1 } else { b1 };
            ClosedInterval::range(lo, hi)
        }
    }
}
