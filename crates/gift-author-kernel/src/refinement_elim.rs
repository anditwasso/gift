//! Gift v1.0 Refinement Type Elimination & Witness/Overflow VC Generator
//! (`src/refinement_elim.rs`).
//!
//! Strictly enforces Gift M0/M1 iron laws:
//! - `#![forbid(unsafe_code)]`
//! - Pure `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`) for bit-identical determinism
//! - Exact discrete integers (`i128` / `i64`) only (zero floating-point arithmetic)
//! - Zero `.unwrap()` calls
//! - Decidable hot-path fragment only (`BoundedInt`, `LinearConservation`, `GhostCardinality`);
//!   explicitly rejects undecidable/brittle constructs (`NonlinearMul`, `Quantifier`, `TrueSetAlgebra`)
//! - Dafny-style non-empty `witness` satisfiability verification via `smt_solver::solve_with_mus`
//! - Mandatory `i64` overflow verification condition (`[i64::MIN, i64::MAX]`)
//! - Pure M0 invariant clause lowering with zero changes to `surface.rs`

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::smt_solver::{
    ConstraintPriority, LinearAtom, RelOp, SmtBudget, SmtConstraint, SmtVerdict, solve_with_mus,
};

pub const REFINEMENT_ELIM_SCHEMA: &str = "gift.refinement-elim-report/1";

pub const I64_MIN_I128: i128 = i64::MIN as i128;
pub const I64_MAX_I128: i128 = i64::MAX as i128;

/// Underlying M0 base type carried after refinement erasure.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BaseRefinedKind {
    I64,
    BoundedSeq { len_var: String },
}

/// Refinement predicate AST covering the decidable hot-path fragment
/// plus explicit rejection variants for forbidden undecidable/brittle constructs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RefinementPred {
    /// Decidable unary integer bound: `var <op> bound`.
    BoundedInt {
        var: String,
        op: RelOp,
        bound: i128,
    },
    /// Decidable linear conservation / difference bound: `lhs_var - rhs_var <= max_diff`.
    LinearConservation {
        lhs_var: String,
        rhs_var: String,
        max_diff: i128,
    },
    /// Decidable ghost sequence cardinality bound: `len(seq_var) <op> bound` (with `len >= 0`).
    GhostCardinality {
        seq_var: String,
        op: RelOp,
        bound: i128,
    },
    /// FORBIDDEN: nonlinear multiplication (`QF_NIA`), rejected at elaboration.
    NonlinearMul {
        lhs_var: String,
        rhs_var: String,
    },
    /// FORBIDDEN: first-order / higher-order quantifier (`forall` / `exists`), rejected at elaboration.
    Quantifier {
        binder: String,
        body_summary: String,
    },
    /// FORBIDDEN: unconstrained true set algebra, rejected at elaboration.
    TrueSetAlgebra {
        expr_summary: String,
    },
}

/// Specification of a Gift v1.0 refinement type prior to M0 elimination.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefinedTypeSpec {
    pub name: String,
    pub base: BaseRefinedKind,
    pub predicates: Vec<RefinementPred>,
    pub witness_value: Option<i128>,
}

/// Pure M0 invariant clause kind produced after refinement elimination.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum M0InvariantKind {
    IntBound {
        var: String,
        op: RelOp,
        bound: i128,
    },
    LinearConservation {
        lhs_var: String,
        rhs_var: String,
        max_diff: i128,
    },
    GhostCardinality {
        len_var: String,
        op: RelOp,
        bound: i128,
    },
    I64OverflowGuard {
        var: String,
        min_inclusive: i128,
        max_inclusive: i128,
    },
    NonNegativeCardinality {
        len_var: String,
    },
}

/// A lowered pure M0 invariant clause (zero surface syntax extensions required).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct M0InvariantClause {
    pub clause_id: String,
    pub source_type: String,
    pub kind: M0InvariantKind,
    pub m0_expr: String,
}

/// Verification and lowering report returned by `eliminate_and_verify_refinement`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefinementElimReport {
    pub schema: String,
    pub type_name: String,
    pub erased_base_type: String,
    pub witness_model: BTreeMap<String, i128>,
    pub explicit_witness_verified: bool,
    pub overflow_vc_passed: bool,
    pub m0_clauses: Vec<M0InvariantClause>,
    pub smtlib2_vc: String,
}

/// Deterministic error taxonomy for refinement elimination and VC verification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error_kind", rename_all = "snake_case")]
pub enum RefinementError {
    InvalidSpec {
        type_name: String,
        reason: String,
    },
    ForbiddenFragment {
        type_name: String,
        construct: String,
        detail: String,
    },
    I64OverflowVcFailed {
        type_name: String,
        variable: String,
        bound: i128,
        reason: String,
    },
    VacuousRefinement {
        type_name: String,
        mus_ids: Vec<String>,
        reason: String,
    },
    WitnessRejected {
        type_name: String,
        witness_value: i128,
        mus_ids: Vec<String>,
        reason: String,
    },
    SolverBudgetExceeded {
        type_name: String,
        reason: String,
    },
}

impl fmt::Display for RefinementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpec { type_name, reason } => {
                write!(f, "invalid refinement spec `{type_name}`: {reason}")
            }
            Self::ForbiddenFragment {
                type_name,
                construct,
                detail,
            } => {
                write!(
                    f,
                    "forbidden refinement fragment `{construct}` in `{type_name}`: {detail}"
                )
            }
            Self::I64OverflowVcFailed {
                type_name,
                variable,
                bound,
                reason,
            } => {
                write!(
                    f,
                    "i64 overflow VC failed for `{type_name}` variable `{variable}` (bound {bound}): {reason}"
                )
            }
            Self::VacuousRefinement {
                type_name,
                mus_ids,
                reason,
            } => {
                write!(
                    f,
                    "vacuous/empty refinement type `{type_name}` (MUS {:?}): {reason}",
                    mus_ids
                )
            }
            Self::WitnessRejected {
                type_name,
                witness_value,
                mus_ids,
                reason,
            } => {
                write!(
                    f,
                    "witness value {witness_value} rejected for `{type_name}` (MUS {:?}): {reason}",
                    mus_ids
                )
            }
            Self::SolverBudgetExceeded { type_name, reason } => {
                write!(
                    f,
                    "SMT solver budget exceeded while verifying `{type_name}`: {reason}"
                )
            }
        }
    }
}

impl std::error::Error for RefinementError {}

fn relop_symbol(op: RelOp) -> &'static str {
    match op {
        RelOp::Eq => "==",
        RelOp::Ne => "!=",
        RelOp::Lt => "<",
        RelOp::Le => "<=",
        RelOp::Gt => ">",
        RelOp::Ge => ">=",
    }
}

fn check_i64_bound(
    type_name: &str,
    variable: &str,
    op: RelOp,
    bound: i128,
) -> Result<(), RefinementError> {
    if bound < I64_MIN_I128 || bound > I64_MAX_I128 {
        return Err(RefinementError::I64OverflowVcFailed {
            type_name: type_name.to_owned(),
            variable: variable.to_owned(),
            bound,
            reason: format!(
                "bound {bound} lies outside signed 64-bit integer range [{I64_MIN_I128}, {I64_MAX_I128}]"
            ),
        });
    }
    if op == RelOp::Gt && bound == I64_MAX_I128 {
        return Err(RefinementError::I64OverflowVcFailed {
            type_name: type_name.to_owned(),
            variable: variable.to_owned(),
            bound,
            reason: format!(
                "strict lower bound `{variable} > {bound}` requires value >= i64::MAX + 1, overflowing i64"
            ),
        });
    }
    if op == RelOp::Lt && bound == I64_MIN_I128 {
        return Err(RefinementError::I64OverflowVcFailed {
            type_name: type_name.to_owned(),
            variable: variable.to_owned(),
            bound,
            reason: format!(
                "strict upper bound `{variable} < {bound}` requires value <= i64::MIN - 1, underflowing i64"
            ),
        });
    }
    Ok(())
}

fn check_i64_scalar(type_name: &str, variable: &str, value: i128) -> Result<(), RefinementError> {
    if value < I64_MIN_I128 || value > I64_MAX_I128 {
        return Err(RefinementError::I64OverflowVcFailed {
            type_name: type_name.to_owned(),
            variable: variable.to_owned(),
            bound: value,
            reason: format!(
                "value {value} lies outside signed 64-bit integer range [{I64_MIN_I128}, {I64_MAX_I128}]"
            ),
        });
    }
    Ok(())
}

fn resolve_ghost_len_var(base: &BaseRefinedKind, seq_var: &str) -> String {
    if let BaseRefinedKind::BoundedSeq { len_var } = base {
        if seq_var == len_var {
            return len_var.clone();
        }
    }
    format!("{seq_var}_len")
}

/// Eliminates a Gift v1.0 refinement type specification into pure M0 invariant clauses
/// after enforcing:
/// 1. Decidable hot-path fragment restriction (rejecting `NonlinearMul`, `Quantifier`, `TrueSetAlgebra`)
/// 2. `i64` overflow VC bounds check (`[i64::MIN, i64::MAX]`)
/// 3. Dafny-style non-empty witness satisfiability check via `smt_solver::solve_with_mus`
///    (including explicit `witness_value` verification when supplied)
pub fn eliminate_and_verify_refinement(
    spec: &RefinedTypeSpec,
) -> Result<RefinementElimReport, RefinementError> {
    eliminate_and_verify_refinement_with_budget(spec, SmtBudget::default())
}

/// Same as `eliminate_and_verify_refinement` with an explicit R6 `SmtBudget`.
pub fn eliminate_and_verify_refinement_with_budget(
    spec: &RefinedTypeSpec,
    budget: SmtBudget,
) -> Result<RefinementElimReport, RefinementError> {
    if spec.name.trim().is_empty() {
        return Err(RefinementError::InvalidSpec {
            type_name: spec.name.clone(),
            reason: "refinement type name must not be empty".to_owned(),
        });
    }

    if let BaseRefinedKind::BoundedSeq { len_var } = &spec.base {
        if len_var.trim().is_empty() {
            return Err(RefinementError::InvalidSpec {
                type_name: spec.name.clone(),
                reason: "BoundedSeq length variable name must not be empty".to_owned(),
            });
        }
    }

    // 1. Check explicit witness value against i64 range upfront.
    if let Some(w) = spec.witness_value {
        check_i64_scalar(&spec.name, "witness_value", w)?;
    }

    // 2. Validate fragment purity & i64 overflow VCs, collecting SMT constraints and M0 clauses.
    let mut constraints: Vec<SmtConstraint> = Vec::new();
    let mut m0_clauses: Vec<M0InvariantClause> = Vec::new();
    let mut int_vars: BTreeSet<String> = BTreeSet::new();
    let mut non_neg_vars: BTreeSet<String> = BTreeSet::new();
    let mut primary_var: Option<String> = None;

    if let BaseRefinedKind::BoundedSeq { len_var } = &spec.base {
        int_vars.insert(len_var.clone());
        non_neg_vars.insert(len_var.clone());
        primary_var = Some(len_var.clone());
    }

    for (idx, pred) in spec.predicates.iter().enumerate() {
        match pred {
            RefinementPred::NonlinearMul { lhs_var, rhs_var } => {
                return Err(RefinementError::ForbiddenFragment {
                    type_name: spec.name.clone(),
                    construct: "NonlinearMul".to_owned(),
                    detail: format!(
                        "nonlinear multiplication `{lhs_var} * {rhs_var}` is outside the decidable QF_LIA/IDL hot-path fragment"
                    ),
                });
            }
            RefinementPred::Quantifier {
                binder,
                body_summary,
            } => {
                return Err(RefinementError::ForbiddenFragment {
                    type_name: spec.name.clone(),
                    construct: "Quantifier".to_owned(),
                    detail: format!(
                        "quantified predicate over `{binder}` ({body_summary}) is forbidden in Gift v1.0 refinement hot path"
                    ),
                });
            }
            RefinementPred::TrueSetAlgebra { expr_summary } => {
                return Err(RefinementError::ForbiddenFragment {
                    type_name: spec.name.clone(),
                    construct: "TrueSetAlgebra".to_owned(),
                    detail: format!(
                        "unconstrained set algebra `{expr_summary}` is forbidden in Gift v1.0 refinement hot path"
                    ),
                });
            }
            RefinementPred::BoundedInt { var, op, bound } => {
                if var.trim().is_empty() {
                    return Err(RefinementError::InvalidSpec {
                        type_name: spec.name.clone(),
                        reason: format!("predicate #{idx} has empty variable name"),
                    });
                }
                check_i64_bound(&spec.name, var, *op, *bound)?;
                int_vars.insert(var.clone());
                if primary_var.is_none() {
                    primary_var = Some(var.clone());
                }

                let clause_id = format!("pred_{idx:03}_bound_{var}");
                constraints.push(SmtConstraint {
                    id: clause_id.clone(),
                    label: format!("{var} {} {bound}", relop_symbol(*op)),
                    priority: ConstraintPriority::Hard,
                    atom: LinearAtom::Bound {
                        var: var.clone(),
                        op: *op,
                        value: *bound,
                    },
                });
                m0_clauses.push(M0InvariantClause {
                    clause_id,
                    source_type: spec.name.clone(),
                    kind: M0InvariantKind::IntBound {
                        var: var.clone(),
                        op: *op,
                        bound: *bound,
                    },
                    m0_expr: format!("invariant({var} {} {bound})", relop_symbol(*op)),
                });
            }
            RefinementPred::LinearConservation {
                lhs_var,
                rhs_var,
                max_diff,
            } => {
                if lhs_var.trim().is_empty() || rhs_var.trim().is_empty() {
                    return Err(RefinementError::InvalidSpec {
                        type_name: spec.name.clone(),
                        reason: format!("predicate #{idx} has empty conservation variable name"),
                    });
                }
                check_i64_scalar(
                    &spec.name,
                    &format!("{lhs_var}-{rhs_var}"),
                    *max_diff,
                )?;
                int_vars.insert(lhs_var.clone());
                int_vars.insert(rhs_var.clone());
                if primary_var.is_none() {
                    primary_var = Some(lhs_var.clone());
                }

                let clause_id = format!("pred_{idx:03}_conservation_{lhs_var}_{rhs_var}");
                constraints.push(SmtConstraint {
                    id: clause_id.clone(),
                    label: format!("{lhs_var} - {rhs_var} <= {max_diff}"),
                    priority: ConstraintPriority::Hard,
                    atom: LinearAtom::DiffLe {
                        lhs: lhs_var.clone(),
                        rhs: rhs_var.clone(),
                        rhs_const: *max_diff,
                    },
                });
                m0_clauses.push(M0InvariantClause {
                    clause_id,
                    source_type: spec.name.clone(),
                    kind: M0InvariantKind::LinearConservation {
                        lhs_var: lhs_var.clone(),
                        rhs_var: rhs_var.clone(),
                        max_diff: *max_diff,
                    },
                    m0_expr: format!("invariant(({lhs_var} - {rhs_var}) <= {max_diff})"),
                });
            }
            RefinementPred::GhostCardinality { seq_var, op, bound } => {
                if seq_var.trim().is_empty() {
                    return Err(RefinementError::InvalidSpec {
                        type_name: spec.name.clone(),
                        reason: format!("predicate #{idx} has empty sequence variable name"),
                    });
                }
                let len_var = resolve_ghost_len_var(&spec.base, seq_var);
                check_i64_bound(&spec.name, &len_var, *op, *bound)?;
                int_vars.insert(len_var.clone());
                non_neg_vars.insert(len_var.clone());
                if primary_var.is_none() {
                    primary_var = Some(len_var.clone());
                }

                let clause_id = format!("pred_{idx:03}_card_{len_var}");
                constraints.push(SmtConstraint {
                    id: clause_id.clone(),
                    label: format!("{len_var} {} {bound}", relop_symbol(*op)),
                    priority: ConstraintPriority::Hard,
                    atom: LinearAtom::Bound {
                        var: len_var.clone(),
                        op: *op,
                        value: *bound,
                    },
                });
                m0_clauses.push(M0InvariantClause {
                    clause_id,
                    source_type: spec.name.clone(),
                    kind: M0InvariantKind::GhostCardinality {
                        len_var: len_var.clone(),
                        op: *op,
                        bound: *bound,
                    },
                    m0_expr: format!("invariant({len_var} {} {bound})", relop_symbol(*op)),
                });
            }
        }
    }

    // Ensure at least one canonical variable exists for empty-predicate refinements.
    if int_vars.is_empty() {
        let fallback = "self_val".to_owned();
        int_vars.insert(fallback.clone());
        primary_var = Some(fallback);
    }

    // 3. Emit deterministic i64 overflow guards and cardinality non-negativity VCs.
    for var in &int_vars {
        let min_id = format!("vc_i64_min_{var}");
        let max_id = format!("vc_i64_max_{var}");
        constraints.push(SmtConstraint {
            id: min_id,
            label: format!("{var} >= {I64_MIN_I128}"),
            priority: ConstraintPriority::Hard,
            atom: LinearAtom::Bound {
                var: var.clone(),
                op: RelOp::Ge,
                value: I64_MIN_I128,
            },
        });
        constraints.push(SmtConstraint {
            id: max_id,
            label: format!("{var} <= {I64_MAX_I128}"),
            priority: ConstraintPriority::Hard,
            atom: LinearAtom::Bound {
                var: var.clone(),
                op: RelOp::Le,
                value: I64_MAX_I128,
            },
        });
        m0_clauses.push(M0InvariantClause {
            clause_id: format!("vc_i64_range_{var}"),
            source_type: spec.name.clone(),
            kind: M0InvariantKind::I64OverflowGuard {
                var: var.clone(),
                min_inclusive: I64_MIN_I128,
                max_inclusive: I64_MAX_I128,
            },
            m0_expr: format!(
                "invariant({I64_MIN_I128} <= {var} && {var} <= {I64_MAX_I128})"
            ),
        });
    }

    for len_var in &non_neg_vars {
        let non_neg_id = format!("vc_card_nonneg_{len_var}");
        constraints.push(SmtConstraint {
            id: non_neg_id.clone(),
            label: format!("{len_var} >= 0"),
            priority: ConstraintPriority::Hard,
            atom: LinearAtom::Bound {
                var: len_var.clone(),
                op: RelOp::Ge,
                value: 0,
            },
        });
        m0_clauses.push(M0InvariantClause {
            clause_id: non_neg_id,
            source_type: spec.name.clone(),
            kind: M0InvariantKind::NonNegativeCardinality {
                len_var: len_var.clone(),
            },
            m0_expr: format!("invariant({len_var} >= 0)"),
        });
    }

    // 4. Dafny-style non-empty witness check: prove satisfiability of the predicate system.
    let base_report = solve_with_mus(&constraints, budget);
    let mut witness_model = match base_report.verdict {
        SmtVerdict::Sat { int_model, .. } => int_model,
        SmtVerdict::Unsat {
            mus_ids, reason, ..
        } => {
            return Err(RefinementError::VacuousRefinement {
                type_name: spec.name.clone(),
                mus_ids,
                reason,
            });
        }
        SmtVerdict::BudgetExceeded { reason } => {
            return Err(RefinementError::SolverBudgetExceeded {
                type_name: spec.name.clone(),
                reason,
            });
        }
    };

    // 5. If an explicit witness_value is provided, verify it satisfies all bounds & VCs.
    let mut explicit_witness_verified = false;
    let mut final_smtlib2 = base_report.smtlib2;

    if let Some(w) = spec.witness_value {
        let target_var = match primary_var {
            Some(v) => v,
            None => match int_vars.iter().next() {
                Some(v) => v.clone(),
                None => "self_val".to_owned(),
            },
        };

        let mut witness_constraints = constraints;
        witness_constraints.push(SmtConstraint {
            id: format!("vc_explicit_witness_{target_var}"),
            label: format!("witness {target_var} == {w}"),
            priority: ConstraintPriority::Hard,
            atom: LinearAtom::Bound {
                var: target_var,
                op: RelOp::Eq,
                value: w,
            },
        });

        let witness_report = solve_with_mus(&witness_constraints, budget);
        match witness_report.verdict {
            SmtVerdict::Sat { int_model, .. } => {
                witness_model = int_model;
                explicit_witness_verified = true;
                final_smtlib2 = witness_report.smtlib2;
            }
            SmtVerdict::Unsat {
                mus_ids, reason, ..
            } => {
                return Err(RefinementError::WitnessRejected {
                    type_name: spec.name.clone(),
                    witness_value: w,
                    mus_ids,
                    reason,
                });
            }
            SmtVerdict::BudgetExceeded { reason } => {
                return Err(RefinementError::SolverBudgetExceeded {
                    type_name: spec.name.clone(),
                    reason,
                });
            }
        }
    }

    let erased_base_type = match &spec.base {
        BaseRefinedKind::I64 => "i64".to_owned(),
        BaseRefinedKind::BoundedSeq { .. } => "BoundedSeq".to_owned(),
    };

    Ok(RefinementElimReport {
        schema: REFINEMENT_ELIM_SCHEMA.to_owned(),
        type_name: spec.name.clone(),
        erased_base_type,
        witness_model,
        explicit_witness_verified,
        overflow_vc_passed: true,
        m0_clauses,
        smtlib2_vc: final_smtlib2,
    })
}
