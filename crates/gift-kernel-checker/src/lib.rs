// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
// @spec(SPEC-M4)

//! Independent Wall 2 Trusted Computing Base (TCB): `GFC1 v2` Proof Kernel.
//!
//! Aligned with Gift v1.0 Vol. 3 and Lean 4 `Gift02_Wall2Gfc1Kernel.lean`.
//!
//! Hard TCB invariants:
//! - `#![forbid(unsafe_code)]`
//! - Zero floating-point arithmetic (`f32`/`f64`)
//! - Zero `HashMap`/`HashSet` (strictly deterministic `BTreeMap`/`BTreeSet`)
//! - Zero dependency on `gift-author-kernel` or any SMT solver
//! - Strict topological DAG acyclicity (`dep_idx < current_step_idx`)
//! - Single linear `O(|P|)` verification pass
//! - Checked `i128` integer arithmetic (zero overflow)
//! - Zero-hole strict mode (`GfcRule::TrustHole` is unconditionally rejected)

pub mod core_closure_lock;
pub mod obligation_verifier;
pub mod rust0_ast_verifier;

pub use obligation_verifier::{
    AlwaysInvariantObligation, ConstructorInvariantObligation, KeepFrameObligation,
    KernelCheckDiagnostic, NeverInvariantObligation, NonlinearArithmeticObligation, ObligationKind,
    ObligationReceipt, TerminationObligation, formula_contains_nonlinear_arith,
    term_contains_nonlinear_arith, term_is_constant, verify_always_invariant,
    verify_constructor_invariants, verify_keep_frame, verify_never_invariant,
    verify_nonlinear_arithmetic, verify_termination_measure,
};

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, btree_map::Entry};
use std::fmt;

/// Canonical wire magic for `GFC1 v2` proof DAG certificates.
pub const GFC1_V2_MAGIC: &str = "GFC1v2";

/// Ground terms in the `GFC1 v2` proof kernel.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GfcTerm {
    Var(String),
    IntLit(i128),
    App(String, Vec<GfcTerm>),
    Ctor(String, Vec<GfcTerm>),
    Select(Box<GfcTerm>, Box<GfcTerm>),
    Store(Box<GfcTerm>, Box<GfcTerm>, Box<GfcTerm>),
}

/// First-order formulas supported by the `GFC1 v2` proof kernel.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GfcFormula {
    Bot,
    Top,
    Eq(GfcTerm, GfcTerm),
    Neq(GfcTerm, GfcTerm),
    Le(GfcTerm, GfcTerm),
    Not(Box<GfcFormula>),
    Clause(Vec<GfcFormula>),
}

/// `GFC1 v2` proof rule opcodes.
///
/// Every step dependency index references a strictly earlier step (`dep_idx < cur_idx`)
/// in `GfcProofDag::steps`, while `Assume(premise_idx)` references `GfcProofDag::premises`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GfcRule {
    Assume(usize),
    Refl(GfcTerm),
    Symm(usize),
    Trans(usize, usize),
    Cong {
        fn_name: String,
        arg_eqs: Vec<usize>,
    },
    AdtDisjoint {
        lhs_ctor: String,
        rhs_ctor: String,
        eq_step: usize,
    },
    MapSelectSame {
        m: GfcTerm,
        k: GfcTerm,
        v: GfcTerm,
    },
    MapSelectDiff {
        m: GfcTerm,
        k1: GfcTerm,
        k2: GfcTerm,
        v: GfcTerm,
        neq_step: usize,
    },
    FarkasSum {
        lhs_step: usize,
        rhs_step: usize,
    },
    FarkasLinearCombo {
        terms: Vec<(usize, i128)>,
    },
    FarkasContra {
        le_step: usize,
    },
    Contradiction {
        pos_step: usize,
        neg_step: usize,
    },
    Resolution {
        left_step: usize,
        right_step: usize,
        pivot: GfcFormula,
    },
    /// Unconditionally rejected in zero-hole strict mode.
    TrustHole,
}

const RULE_NAMES: [&str; 14] = [
    "Assume",
    "Refl",
    "Symm",
    "Trans",
    "Cong",
    "AdtDisjoint",
    "MapSelectSame",
    "MapSelectDiff",
    "FarkasSum",
    "FarkasLinearCombo",
    "FarkasContra",
    "Contradiction",
    "Resolution",
    "TrustHole",
];

impl GfcRule {
    #[inline]
    const fn rule_index(&self) -> usize {
        match self {
            GfcRule::Assume(_) => 0,
            GfcRule::Refl(_) => 1,
            GfcRule::Symm(_) => 2,
            GfcRule::Trans(_, _) => 3,
            GfcRule::Cong { .. } => 4,
            GfcRule::AdtDisjoint { .. } => 5,
            GfcRule::MapSelectSame { .. } => 6,
            GfcRule::MapSelectDiff { .. } => 7,
            GfcRule::FarkasSum { .. } => 8,
            GfcRule::FarkasLinearCombo { .. } => 9,
            GfcRule::FarkasContra { .. } => 10,
            GfcRule::Contradiction { .. } => 11,
            GfcRule::Resolution { .. } => 12,
            GfcRule::TrustHole => 13,
        }
    }

    /// Stable canonical rule name for receipts and diagnostics.
    #[inline]
    pub fn rule_name(&self) -> &'static str {
        RULE_NAMES
            .get(self.rule_index())
            .copied()
            .unwrap_or("Unknown")
    }
}

/// A single step in a `GFC1 v2` topological proof DAG.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GfcStep {
    pub rule: GfcRule,
    pub conclusion: GfcFormula,
}

/// Complete `GFC1 v2` proof DAG certificate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GfcProofDag {
    pub magic: String,
    pub premises: Vec<GfcFormula>,
    pub steps: Vec<GfcStep>,
    pub target: GfcFormula,
}

/// Deterministic verification receipt emitted upon successful `GFC1 v2` check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GfcVerifyReceipt {
    pub magic: String,
    pub premise_count: usize,
    pub step_count: usize,
    pub rule_counts: BTreeMap<String, usize>,
    pub verified_target: GfcFormula,
}

/// Errors returned by the `GFC1 v2` Wall 2 proof kernel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GfcVerifyError {
    InvalidMagic {
        expected: String,
        actual: String,
    },
    EmptyProof,
    PremiseOutOfBounds {
        step_idx: usize,
        premise_idx: usize,
        premise_count: usize,
    },
    CycleOrForwardRef {
        step_idx: usize,
        dep_idx: usize,
    },
    ForbiddenTrustHole {
        step_idx: usize,
    },
    ArithmeticOverflow {
        step_idx: usize,
    },
    RuleMismatch {
        step_idx: usize,
        rule: String,
        reason: String,
    },
    TargetMismatch {
        expected: Box<GfcFormula>,
        actual: Box<GfcFormula>,
    },
}

impl fmt::Display for GfcVerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GfcVerifyError::InvalidMagic { expected, actual } => {
                write!(
                    f,
                    "invalid GFC1 magic: expected `{expected}`, got `{actual}`"
                )
            }
            GfcVerifyError::EmptyProof => {
                write!(f, "proof DAG contains zero steps")
            }
            GfcVerifyError::PremiseOutOfBounds {
                step_idx,
                premise_idx,
                premise_count,
            } => write!(
                f,
                "step {step_idx}: premise index {premise_idx} out of bounds (premise_count={premise_count})"
            ),
            GfcVerifyError::CycleOrForwardRef { step_idx, dep_idx } => write!(
                f,
                "step {step_idx}: cyclic or forward step reference {dep_idx} (must satisfy dep_idx < {step_idx})"
            ),
            GfcVerifyError::ForbiddenTrustHole { step_idx } => write!(
                f,
                "step {step_idx}: TrustHole is forbidden in zero-hole strict Wall 2 kernel"
            ),
            GfcVerifyError::ArithmeticOverflow { step_idx } => {
                write!(f, "step {step_idx}: checked i128 arithmetic overflow")
            }
            GfcVerifyError::RuleMismatch {
                step_idx,
                rule,
                reason,
            } => write!(f, "step {step_idx} ({rule}): {reason}"),
            GfcVerifyError::TargetMismatch { expected, actual } => write!(
                f,
                "final step conclusion does not match target: expected {expected:?}, got {actual:?}"
            ),
        }
    }
}

impl std::error::Error for GfcVerifyError {}

/// Strictly acyclic lookup into previously verified steps (`dep_idx < cur_idx`).
#[inline]
fn lookup_prior_step(
    steps: &[GfcStep],
    cur_idx: usize,
    dep_idx: usize,
) -> Result<&GfcFormula, GfcVerifyError> {
    if dep_idx >= cur_idx {
        return Err(GfcVerifyError::CycleOrForwardRef {
            step_idx: cur_idx,
            dep_idx,
        });
    }
    steps
        .get(dep_idx)
        .map(|step| &step.conclusion)
        .ok_or(GfcVerifyError::CycleOrForwardRef {
            step_idx: cur_idx,
            dep_idx,
        })
}

/// Canonical linear combination `constant + sum(coeffs[t] * t)` with checked `i128` arithmetic.
/// Invariant: `coeffs` never stores zero-valued entries so cancelled variables are eliminated.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LinearExpr<'a> {
    constant: i128,
    coeffs: BTreeMap<&'a GfcTerm, i128>,
}

impl<'a> LinearExpr<'a> {
    #[inline]
    fn zero() -> Self {
        Self {
            constant: 0,
            coeffs: BTreeMap::new(),
        }
    }

    fn from_term(term: &'a GfcTerm, step_idx: usize) -> Result<Self, GfcVerifyError> {
        match term {
            GfcTerm::IntLit(n) => Ok(Self {
                constant: *n,
                coeffs: BTreeMap::new(),
            }),
            GfcTerm::App(op, args) => match (op.as_str(), args.as_slice()) {
                ("+", [lhs_term, rhs_term]) => {
                    let mut lhs = Self::from_term(lhs_term, step_idx)?;
                    let rhs = Self::from_term(rhs_term, step_idx)?;
                    lhs.checked_add_assign(&rhs, step_idx)?;
                    Ok(lhs)
                }
                ("-", [lhs_term, rhs_term]) => {
                    let mut lhs = Self::from_term(lhs_term, step_idx)?;
                    let rhs = Self::from_term(rhs_term, step_idx)?;
                    lhs.checked_sub_assign(&rhs, step_idx)?;
                    Ok(lhs)
                }
                ("-", [inner_term]) => {
                    let mut inner = Self::from_term(inner_term, step_idx)?;
                    inner.checked_scale_assign(-1, step_idx)?;
                    Ok(inner)
                }
                ("*", [lhs_term, rhs_term]) => {
                    let mut lhs = Self::from_term(lhs_term, step_idx)?;
                    let mut rhs = Self::from_term(rhs_term, step_idx)?;
                    if lhs.coeffs.is_empty() {
                        rhs.checked_scale_assign(lhs.constant, step_idx)?;
                        Ok(rhs)
                    } else if rhs.coeffs.is_empty() {
                        lhs.checked_scale_assign(rhs.constant, step_idx)?;
                        Ok(lhs)
                    } else {
                        let mut coeffs = BTreeMap::new();
                        coeffs.insert(term, 1);
                        Ok(Self {
                            constant: 0,
                            coeffs,
                        })
                    }
                }
                _ => {
                    let mut coeffs = BTreeMap::new();
                    coeffs.insert(term, 1);
                    Ok(Self {
                        constant: 0,
                        coeffs,
                    })
                }
            },
            _ => {
                let mut coeffs = BTreeMap::new();
                coeffs.insert(term, 1);
                Ok(Self {
                    constant: 0,
                    coeffs,
                })
            }
        }
    }

    fn checked_add_assign(&mut self, rhs: &Self, step_idx: usize) -> Result<(), GfcVerifyError> {
        self.constant = self
            .constant
            .checked_add(rhs.constant)
            .ok_or(GfcVerifyError::ArithmeticOverflow { step_idx })?;
        for (&term, &coeff) in &rhs.coeffs {
            match self.coeffs.entry(term) {
                Entry::Occupied(mut occ) => {
                    let merged = occ
                        .get()
                        .checked_add(coeff)
                        .ok_or(GfcVerifyError::ArithmeticOverflow { step_idx })?;
                    if merged == 0 {
                        occ.remove();
                    } else {
                        *occ.get_mut() = merged;
                    }
                }
                Entry::Vacant(vac) => {
                    if coeff != 0 {
                        vac.insert(coeff);
                    }
                }
            }
        }
        Ok(())
    }

    fn checked_sub_assign(&mut self, rhs: &Self, step_idx: usize) -> Result<(), GfcVerifyError> {
        self.constant = self
            .constant
            .checked_sub(rhs.constant)
            .ok_or(GfcVerifyError::ArithmeticOverflow { step_idx })?;
        for (&term, &coeff) in &rhs.coeffs {
            match self.coeffs.entry(term) {
                Entry::Occupied(mut occ) => {
                    let merged = occ
                        .get()
                        .checked_sub(coeff)
                        .ok_or(GfcVerifyError::ArithmeticOverflow { step_idx })?;
                    if merged == 0 {
                        occ.remove();
                    } else {
                        *occ.get_mut() = merged;
                    }
                }
                Entry::Vacant(vac) => {
                    let merged = 0_i128
                        .checked_sub(coeff)
                        .ok_or(GfcVerifyError::ArithmeticOverflow { step_idx })?;
                    if merged != 0 {
                        vac.insert(merged);
                    }
                }
            }
        }
        Ok(())
    }

    fn checked_scale_assign(
        &mut self,
        factor: i128,
        step_idx: usize,
    ) -> Result<(), GfcVerifyError> {
        if factor == 0 {
            self.constant = 0;
            self.coeffs.clear();
            return Ok(());
        }
        self.constant = self
            .constant
            .checked_mul(factor)
            .ok_or(GfcVerifyError::ArithmeticOverflow { step_idx })?;
        for coeff in self.coeffs.values_mut() {
            *coeff = coeff
                .checked_mul(factor)
                .ok_or(GfcVerifyError::ArithmeticOverflow { step_idx })?;
        }
        Ok(())
    }
}

/// Checks whether two linear inequalities `lhs1 <= rhs1` and `lhs2 <= rhs2` are
/// algebraically equivalent up to canonical normalization and variable cancellation.
fn inequality_equiv<'a>(
    mut lhs1: LinearExpr<'a>,
    rhs1: &LinearExpr<'a>,
    mut lhs2: LinearExpr<'a>,
    rhs2: &LinearExpr<'a>,
    step_idx: usize,
) -> Result<bool, GfcVerifyError> {
    if lhs1 == lhs2 && rhs1 == rhs2 {
        return Ok(true);
    }
    lhs1.checked_sub_assign(rhs1, step_idx)?;
    lhs2.checked_sub_assign(rhs2, step_idx)?;
    Ok(lhs1 == lhs2)
}

/// Zero-allocation propositional clause resolution check matching Lean 4 `resolveFormula`.
fn conclusion_matches_resolvent(
    conclusion: &GfcFormula,
    c1: &[GfcFormula],
    c2: &[GfcFormula],
    pivot: &GfcFormula,
) -> bool {
    let mut expected = c1.iter().filter(|lit| *lit != pivot).chain(
        c2.iter()
            .filter(|lit| !matches!(lit, GfcFormula::Not(inner) if inner.as_ref() == pivot)),
    );
    match conclusion {
        GfcFormula::Bot => expected.next().is_none(),
        GfcFormula::Clause(actual) => !actual.is_empty() && expected.eq(actual.iter()),
        _ => false,
    }
}

fn rule_mismatch(step_idx: usize, rule: &GfcRule, reason: impl Into<String>) -> GfcVerifyError {
    GfcVerifyError::RuleMismatch {
        step_idx,
        rule: rule.rule_name().to_string(),
        reason: reason.into(),
    }
}

/// Verify a single `GFC1 v2` proof step against `premises` and strictly earlier steps `steps[..step_idx]`.
fn verify_step(
    premises: &[GfcFormula],
    steps: &[GfcStep],
    step_idx: usize,
) -> Result<(), GfcVerifyError> {
    let Some(step) = steps.get(step_idx) else {
        return Err(GfcVerifyError::EmptyProof);
    };
    match &step.rule {
        GfcRule::Assume(premise_idx) => {
            let premise = premises
                .get(*premise_idx)
                .ok_or(GfcVerifyError::PremiseOutOfBounds {
                    step_idx,
                    premise_idx: *premise_idx,
                    premise_count: premises.len(),
                })?;
            if &step.conclusion != premise {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match referenced premise",
                ));
            }
            Ok(())
        }

        GfcRule::Refl(t) => {
            if !matches!(&step.conclusion, GfcFormula::Eq(cl, cr) if cl == t && cr == t) {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match Eq(t, t)",
                ));
            }
            Ok(())
        }

        GfcRule::Symm(dep_idx) => {
            let dep = lookup_prior_step(steps, step_idx, *dep_idx)?;
            let GfcFormula::Eq(lhs, rhs) = dep else {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "referenced step is not an equality",
                ));
            };
            if !matches!(&step.conclusion, GfcFormula::Eq(cl, cr) if cl == rhs && cr == lhs) {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match symmetric equality",
                ));
            }
            Ok(())
        }

        GfcRule::Trans(lhs_idx, rhs_idx) => {
            let lhs = lookup_prior_step(steps, step_idx, *lhs_idx)?;
            let rhs = lookup_prior_step(steps, step_idx, *rhs_idx)?;
            let (GfcFormula::Eq(a, b1), GfcFormula::Eq(b2, c)) = (lhs, rhs) else {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "both referenced steps must be equalities",
                ));
            };
            if b1 != b2 {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "middle terms of transitive equalities do not match",
                ));
            }
            if !matches!(&step.conclusion, GfcFormula::Eq(cl, cr) if cl == a && cr == c) {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match transitive equality",
                ));
            }
            Ok(())
        }

        GfcRule::Cong { fn_name, arg_eqs } => {
            let concl_args = match &step.conclusion {
                GfcFormula::Eq(GfcTerm::App(lhs_fn, lhs_args), GfcTerm::App(rhs_fn, rhs_args))
                    if lhs_fn == fn_name
                        && rhs_fn == fn_name
                        && lhs_args.len() == arg_eqs.len()
                        && rhs_args.len() == arg_eqs.len() =>
                {
                    Some((lhs_args.as_slice(), rhs_args.as_slice()))
                }
                _ => None,
            };
            let mut args_match = concl_args.is_some();
            for (i, &dep_idx) in arg_eqs.iter().enumerate() {
                let dep = lookup_prior_step(steps, step_idx, dep_idx)?;
                let GfcFormula::Eq(a, b) = dep else {
                    return Err(rule_mismatch(
                        step_idx,
                        &step.rule,
                        "all congruence argument steps must be equalities",
                    ));
                };
                if args_match {
                    match concl_args {
                        Some((la, ra)) if la.get(i) != Some(a) || ra.get(i) != Some(b) => {
                            args_match = false;
                        }
                        _ => {}
                    }
                }
            }
            if !args_match {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match function congruence equality",
                ));
            }
            Ok(())
        }

        GfcRule::AdtDisjoint {
            lhs_ctor,
            rhs_ctor,
            eq_step,
        } => {
            let dep = lookup_prior_step(steps, step_idx, *eq_step)?;
            if lhs_ctor == rhs_ctor {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "ADT constructor tags must be distinct",
                ));
            }
            let GfcFormula::Eq(GfcTerm::Ctor(c1, _), GfcTerm::Ctor(c2, _)) = dep else {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "referenced step must be an equality between ADT constructors",
                ));
            };
            if c1 != lhs_ctor || c2 != rhs_ctor {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "constructor names do not match referenced equality",
                ));
            }
            if step.conclusion != GfcFormula::Bot {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "AdtDisjoint conclusion must be Bot",
                ));
            }
            Ok(())
        }

        GfcRule::MapSelectSame { m, k, v } => {
            let matched = matches!(
                &step.conclusion,
                GfcFormula::Eq(GfcTerm::Select(store_term, sel_k), concl_v)
                    if matches!(
                        store_term.as_ref(),
                        GfcTerm::Store(sm, sk, sv)
                            if sm.as_ref() == m && sk.as_ref() == k && sv.as_ref() == v
                    ) && sel_k.as_ref() == k
                        && concl_v == v
            );
            if !matched {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match McCarthy select(store(m, k, v), k) = v",
                ));
            }
            Ok(())
        }

        GfcRule::MapSelectDiff {
            m,
            k1,
            k2,
            v,
            neq_step,
        } => {
            let dep = lookup_prior_step(steps, step_idx, *neq_step)?;
            if !matches!(dep, GfcFormula::Neq(dk1, dk2) if dk1 == k1 && dk2 == k2) {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "referenced step must be Neq(k1, k2)",
                ));
            }
            let matched = matches!(
                &step.conclusion,
                GfcFormula::Eq(
                    GfcTerm::Select(lhs_store, lhs_k2),
                    GfcTerm::Select(rhs_m, rhs_k2),
                ) if matches!(
                    lhs_store.as_ref(),
                    GfcTerm::Store(sm, sk1, sv)
                        if sm.as_ref() == m && sk1.as_ref() == k1 && sv.as_ref() == v
                ) && lhs_k2.as_ref() == k2
                    && rhs_m.as_ref() == m
                    && rhs_k2.as_ref() == k2
            );
            if !matched {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match McCarthy select(store(m, k1, v), k2) = select(m, k2)",
                ));
            }
            Ok(())
        }

        GfcRule::FarkasSum { lhs_step, rhs_step } => {
            let lhs = lookup_prior_step(steps, step_idx, *lhs_step)?;
            let rhs = lookup_prior_step(steps, step_idx, *rhs_step)?;
            let (GfcFormula::Le(a, b), GfcFormula::Le(c, d)) = (lhs, rhs) else {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "both referenced steps must be Le inequalities",
                ));
            };
            let mut sum_lhs = LinearExpr::from_term(a, step_idx)?;
            let rhs_c = LinearExpr::from_term(c, step_idx)?;
            sum_lhs.checked_add_assign(&rhs_c, step_idx)?;
            let mut sum_rhs = LinearExpr::from_term(b, step_idx)?;
            let rhs_d = LinearExpr::from_term(d, step_idx)?;
            sum_rhs.checked_add_assign(&rhs_d, step_idx)?;
            match &step.conclusion {
                GfcFormula::Le(cl, cr) => {
                    let concl_lhs = LinearExpr::from_term(cl, step_idx)?;
                    let concl_rhs = LinearExpr::from_term(cr, step_idx)?;
                    if !inequality_equiv(sum_lhs, &sum_rhs, concl_lhs, &concl_rhs, step_idx)? {
                        return Err(rule_mismatch(
                            step_idx,
                            &step.rule,
                            "conclusion does not match Farkas sum of referenced inequalities",
                        ));
                    }
                    Ok(())
                }
                _ => Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "FarkasSum conclusion must be an Le inequality",
                )),
            }
        }

        GfcRule::FarkasLinearCombo { terms } => {
            if terms.is_empty() {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "FarkasLinearCombo requires at least one weighted inequality",
                ));
            }
            let mut sum_lhs = LinearExpr::zero();
            let mut sum_rhs = LinearExpr::zero();
            for &(dep_idx, coeff) in terms {
                if coeff <= 0 {
                    return Err(rule_mismatch(
                        step_idx,
                        &step.rule,
                        "FarkasLinearCombo requires strictly positive integer scalar coefficients",
                    ));
                }
                let dep = lookup_prior_step(steps, step_idx, dep_idx)?;
                let GfcFormula::Le(a, b) = dep else {
                    return Err(rule_mismatch(
                        step_idx,
                        &step.rule,
                        "all referenced steps in FarkasLinearCombo must be Le inequalities",
                    ));
                };
                let mut scaled_lhs = LinearExpr::from_term(a, step_idx)?;
                scaled_lhs.checked_scale_assign(coeff, step_idx)?;
                let mut scaled_rhs = LinearExpr::from_term(b, step_idx)?;
                scaled_rhs.checked_scale_assign(coeff, step_idx)?;
                sum_lhs.checked_add_assign(&scaled_lhs, step_idx)?;
                sum_rhs.checked_add_assign(&scaled_rhs, step_idx)?;
            }
            match &step.conclusion {
                GfcFormula::Le(cl, cr) => {
                    let concl_lhs = LinearExpr::from_term(cl, step_idx)?;
                    let concl_rhs = LinearExpr::from_term(cr, step_idx)?;
                    if !inequality_equiv(sum_lhs, &sum_rhs, concl_lhs, &concl_rhs, step_idx)? {
                        return Err(rule_mismatch(
                            step_idx,
                            &step.rule,
                            "conclusion does not match positive linear combination of referenced inequalities",
                        ));
                    }
                    Ok(())
                }
                GfcFormula::Bot => {
                    if sum_lhs.coeffs != sum_rhs.coeffs {
                        return Err(rule_mismatch(
                            step_idx,
                            &step.rule,
                            "FarkasLinearCombo deriving Bot requires all symbolic terms to cancel out",
                        ));
                    }
                    if sum_lhs.constant <= sum_rhs.constant {
                        return Err(rule_mismatch(
                            step_idx,
                            &step.rule,
                            "FarkasLinearCombo deriving Bot requires strictly contradictory lhs > rhs",
                        ));
                    }
                    Ok(())
                }
                _ => Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "FarkasLinearCombo conclusion must be an Le inequality or Bot",
                )),
            }
        }

        GfcRule::FarkasContra { le_step } => {
            let dep = lookup_prior_step(steps, step_idx, *le_step)?;
            let GfcFormula::Le(lhs, rhs) = dep else {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "referenced step must be an Le inequality",
                ));
            };
            let lhs_expr = LinearExpr::from_term(lhs, step_idx)?;
            let rhs_expr = LinearExpr::from_term(rhs, step_idx)?;
            if lhs_expr.coeffs != rhs_expr.coeffs {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "FarkasContra requires all symbolic terms to cancel out",
                ));
            }
            if lhs_expr.constant <= rhs_expr.constant {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "FarkasContra requires strictly contradictory lhs > rhs",
                ));
            }
            if step.conclusion != GfcFormula::Bot {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "FarkasContra conclusion must be Bot",
                ));
            }
            Ok(())
        }

        GfcRule::Contradiction { pos_step, neg_step } => {
            let pos = lookup_prior_step(steps, step_idx, *pos_step)?;
            let neg = lookup_prior_step(steps, step_idx, *neg_step)?;
            let is_direct_neg = matches!(neg, GfcFormula::Not(inner) if inner.as_ref() == pos);
            let is_eq_neq = matches!(
                (pos, neg),
                (GfcFormula::Eq(a1, b1), GfcFormula::Neq(a2, b2)) if a1 == a2 && b1 == b2
            );
            if !is_direct_neg && !is_eq_neq {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "referenced steps are not contradictory (expected P and Not(P), or Eq(a,b) and Neq(a,b))",
                ));
            }
            if step.conclusion != GfcFormula::Bot {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "Contradiction conclusion must be Bot",
                ));
            }
            Ok(())
        }

        GfcRule::Resolution {
            left_step,
            right_step,
            pivot,
        } => {
            let left = lookup_prior_step(steps, step_idx, *left_step)?;
            let right = lookup_prior_step(steps, step_idx, *right_step)?;
            let (GfcFormula::Clause(c1), GfcFormula::Clause(c2)) = (left, right) else {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "both referenced steps must be Clauses",
                ));
            };
            if !conclusion_matches_resolvent(&step.conclusion, c1, c2, pivot) {
                return Err(rule_mismatch(
                    step_idx,
                    &step.rule,
                    "conclusion does not match clause resolvent on pivot",
                ));
            }
            Ok(())
        }

        GfcRule::TrustHole => Err(GfcVerifyError::ForbiddenTrustHole { step_idx }),
    }
}

/// Verify a `GFC1 v2` topological-DAG proof certificate in a single linear `O(|P|)` pass.
///
/// Enforces:
/// 1. `dag.magic == "GFC1v2"`
/// 2. Non-empty step list
/// 3. Strict topological acyclicity (`dep_idx < current_step_idx`) on every step
/// 4. Checked `i128` arithmetic with zero overflow
/// 5. Zero `TrustHole` acceptance (`GfcVerifyError::ForbiddenTrustHole`)
/// 6. Final step conclusion equals `dag.target`
pub fn verify_gfc1_proof(dag: &GfcProofDag) -> Result<GfcVerifyReceipt, GfcVerifyError> {
    if dag.magic != GFC1_V2_MAGIC {
        return Err(GfcVerifyError::InvalidMagic {
            expected: GFC1_V2_MAGIC.to_string(),
            actual: dag.magic.clone(),
        });
    }
    if dag.steps.is_empty() {
        return Err(GfcVerifyError::EmptyProof);
    }

    let mut rule_counts_arr = [0usize; 14];
    for (step_idx, step) in dag.steps.iter().enumerate() {
        verify_step(&dag.premises, &dag.steps, step_idx)?;
        if let Some(slot) = rule_counts_arr.get_mut(step.rule.rule_index()) {
            *slot += 1;
        }
    }
    let mut rule_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (&name, &count) in RULE_NAMES.iter().zip(rule_counts_arr.iter()) {
        if count > 0 {
            rule_counts.insert(name.to_string(), count);
        }
    }

    let last_conclusion = &dag
        .steps
        .last()
        .ok_or(GfcVerifyError::EmptyProof)?
        .conclusion;
    if last_conclusion != &dag.target {
        return Err(GfcVerifyError::TargetMismatch {
            expected: Box::new(dag.target.clone()),
            actual: Box::new(last_conclusion.clone()),
        });
    }

    Ok(GfcVerifyReceipt {
        magic: dag.magic.clone(),
        premise_count: dag.premises.len(),
        step_count: dag.steps.len(),
        rule_counts,
        verified_target: dag.target.clone(),
    })
}

// Wire codec modules.
pub mod wire_codecs;

#[cfg(test)]
mod kernel_checker_unit_tests {
    use super::*;

    #[test]
    fn accepts_minimal_valid_gfc1_v2_transitivity_proof() {
        let x = GfcTerm::Var("x".to_string());
        let y = GfcTerm::Var("y".to_string());
        let z = GfcTerm::Var("z".to_string());
        let dag = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: vec![
                GfcFormula::Eq(x.clone(), y.clone()),
                GfcFormula::Eq(y.clone(), z.clone()),
            ],
            steps: vec![
                GfcStep {
                    rule: GfcRule::Assume(0),
                    conclusion: GfcFormula::Eq(x.clone(), y.clone()),
                },
                GfcStep {
                    rule: GfcRule::Assume(1),
                    conclusion: GfcFormula::Eq(y, z.clone()),
                },
                GfcStep {
                    rule: GfcRule::Trans(0, 1),
                    conclusion: GfcFormula::Eq(x.clone(), z.clone()),
                },
            ],
            target: GfcFormula::Eq(x, z),
        };
        let receipt = verify_gfc1_proof(&dag).expect("valid transitivity DAG must verify");
        assert_eq!(receipt.step_count, 3);
    }

    #[test]
    fn unconditionally_rejects_trust_hole_rule() {
        let dag = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: Vec::new(),
            steps: vec![GfcStep {
                rule: GfcRule::TrustHole,
                conclusion: GfcFormula::Bot,
            }],
            target: GfcFormula::Bot,
        };
        assert_eq!(
            verify_gfc1_proof(&dag),
            Err(GfcVerifyError::ForbiddenTrustHole { step_idx: 0 })
        );
    }

    #[test]
    fn rejects_invalid_magic_header() {
        let dag = GfcProofDag {
            magic: "BADMAGIC".to_string(),
            premises: Vec::new(),
            steps: Vec::new(),
            target: GfcFormula::Top,
        };
        assert!(matches!(
            verify_gfc1_proof(&dag),
            Err(GfcVerifyError::InvalidMagic { .. })
        ));
    }

    #[test]
    fn rejects_out_of_bounds_premise_index() {
        let dag = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: Vec::new(),
            steps: vec![GfcStep {
                rule: GfcRule::Assume(7),
                conclusion: GfcFormula::Top,
            }],
            target: GfcFormula::Top,
        };
        assert!(matches!(
            verify_gfc1_proof(&dag),
            Err(GfcVerifyError::PremiseOutOfBounds {
                step_idx: 0,
                premise_idx: 7,
                premise_count: 0,
            })
        ));
    }

    #[test]
    fn farkas_sum_cancels_variables_and_derives_bot() {
        let x = GfcTerm::Var("x".to_string());
        let p0 = GfcFormula::Le(x.clone(), GfcTerm::IntLit(5));
        let p1 = GfcFormula::Le(GfcTerm::IntLit(10), x);
        let dag = GfcProofDag {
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
                    conclusion: GfcFormula::Le(GfcTerm::IntLit(10), GfcTerm::IntLit(5)),
                },
                GfcStep {
                    rule: GfcRule::FarkasContra { le_step: 2 },
                    conclusion: GfcFormula::Bot,
                },
            ],
            target: GfcFormula::Bot,
        };
        let receipt =
            verify_gfc1_proof(&dag).expect("x <= 5 and 10 <= x must cancel x and derive Bot");
        assert_eq!(receipt.verified_target, GfcFormula::Bot);
        assert_eq!(receipt.rule_counts.get("FarkasSum"), Some(&1));
        assert_eq!(receipt.rule_counts.get("FarkasContra"), Some(&1));
    }

    #[test]
    fn farkas_linear_combo_scales_cancels_and_rejects_nonpositive_coeff() {
        let x = GfcTerm::Var("x".to_string());
        let two_x = GfcTerm::App("*".to_string(), vec![GfcTerm::IntLit(2), x.clone()]);
        let p0 = GfcFormula::Le(x, GfcTerm::IntLit(5));
        let p1 = GfcFormula::Le(GfcTerm::IntLit(11), two_x);
        let valid_dag = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: vec![p0.clone(), p1.clone()],
            steps: vec![
                GfcStep {
                    rule: GfcRule::Assume(0),
                    conclusion: p0.clone(),
                },
                GfcStep {
                    rule: GfcRule::Assume(1),
                    conclusion: p1.clone(),
                },
                GfcStep {
                    rule: GfcRule::FarkasLinearCombo {
                        terms: vec![(0, 2), (1, 1)],
                    },
                    conclusion: GfcFormula::Le(GfcTerm::IntLit(11), GfcTerm::IntLit(10)),
                },
                GfcStep {
                    rule: GfcRule::FarkasContra { le_step: 2 },
                    conclusion: GfcFormula::Bot,
                },
            ],
            target: GfcFormula::Bot,
        };
        let receipt = verify_gfc1_proof(&valid_dag)
            .expect("2*(x <= 5) + 1*(11 <= 2*x) must cancel 2*x and derive Bot");
        assert_eq!(receipt.verified_target, GfcFormula::Bot);
        assert_eq!(receipt.rule_counts.get("FarkasLinearCombo"), Some(&1));

        let bad_coeff_dag = GfcProofDag {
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
                    rule: GfcRule::FarkasLinearCombo {
                        terms: vec![(0, -1), (1, 1)],
                    },
                    conclusion: GfcFormula::Bot,
                },
            ],
            target: GfcFormula::Bot,
        };
        assert!(matches!(
            verify_gfc1_proof(&bad_coeff_dag),
            Err(GfcVerifyError::RuleMismatch { step_idx: 2, .. })
        ));
    }
}
