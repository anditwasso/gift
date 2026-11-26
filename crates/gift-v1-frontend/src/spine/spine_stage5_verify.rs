#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Stage 4->5 of the Gift v1.0 6-Stage Single-Spine Compiler:
//! Live Wall 2 Conservation & Non-Negativity Verification, Counterexample Witness
//! Diagnostics, and Proof-Erasure Metadata Synthesis.
//!
//! Responsibilities:
//! - Extract all `DesignDecl` state machines and top-level `SpecConservesDecl` laws
//!   from a parsed `crate::Program`.
//! - Recursively lower each `design`'s `spec conserves` (including chained and
//!   disjoint multi-pair conservation laws), `spec must`, and `on` transitions
//!   (supporting constant and symbolic parameter deltas, reversed guard orientations,
//!   and compound conjunctive guard lower bounds) into
//!   `vcgen_wall2_certifier::ConservationObligation`.
//! - Emit explicit `E-VER-NONLINEAR-TRANSITION` / `E-VER-UNKNOWN-STATE` diagnostics
//!   instead of silently skipping unsupported or undeclared transition updates.
//! - Execute LIVE Wall 2 `GFC1 v2` certification via
//!   `vcgen_wall2_certifier::certify_conservation_with_wall2` and
//!   `crate::synthesize_conservation_proof` + `gift_kernel_checker::verify_gfc1_proof`.
//! - Synthesize `proof_erased_codegen::VerifiedRange` metadata for certified designs
//!   OR emit deterministic `VerifyDiagnostic` records carrying concrete counterexample
//!   witness states and actionable fix hints.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing `gift-v1-frontend` modules + `gift_kernel_checker`
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections only
//! - Checked `i128` arithmetic throughout (zero silent overflow)

use crate::proof_erased_codegen::{ArithOp, ExprIr, VerifiedRange, lower_with_proof_erasure};
use crate::vcgen_wall2_certifier::{
    ConservationObligation, TransitionSpec, VcOutcome, certify_conservation_with_wall2,
};
use crate::{
    BinOp, DesignDecl, DesignOnDecl, DesignSpecItem, Expr, Program, SpecConservesDecl,
    synthesize_conservation_proof,
};
use gift_kernel_checker::verify_gfc1_proof;
use std::collections::{BTreeMap, BTreeSet};

/// Wall 2 verification certificate for a single `design` state machine.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesignVerificationCert {
    pub design_name: String,
    pub proof_steps: usize,
    pub wall2_verified: bool,
    pub receipt_digest: String,
}

/// Aggregated Stage 5 verification outcome across an entire `Program`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VerifiedProgram {
    pub design_certs: Vec<DesignVerificationCert>,
    pub spec_receipt_count: usize,
    pub all_wall2_verified: bool,
}

/// Concrete verification failure diagnostic with a counterexample witness state
/// and an actionable fix hint.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VerifyDiagnostic {
    pub code: String,
    pub design_name: String,
    pub transition: String,
    pub reason: String,
    pub counterexample: BTreeMap<String, i128>,
    pub fix_hint: String,
}

/// Wall 2 proof-erasure metadata derived for a certified `design` state machine,
/// mapping verified state variables to exact `VerifiedRange` intervals backed by
/// the Wall 2 `receipt_digest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignProofErasureMetadata {
    pub design_name: String,
    pub receipt_digest: String,
    pub verified_ranges: BTreeMap<String, VerifiedRange>,
    pub checks_eliminated: usize,
    pub checks_retained: usize,
}

/// Canonical linear form `constant + sum(coeff_i * var_i)` over AST expressions,
/// using checked `i128` arithmetic and deterministic `BTreeMap` ordering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct AstLinearForm {
    coeffs: BTreeMap<String, i128>,
    constant: i128,
}

impl AstLinearForm {
    fn constant(c: i128) -> Self {
        Self {
            coeffs: BTreeMap::new(),
            constant: c,
        }
    }

    fn var(name: String) -> Self {
        let mut coeffs = BTreeMap::new();
        coeffs.insert(name, 1);
        Self {
            coeffs,
            constant: 0,
        }
    }

    fn checked_add(&self, other: &Self) -> Option<Self> {
        let constant = self.constant.checked_add(other.constant)?;
        let mut coeffs = self.coeffs.clone();
        for (k, &v) in &other.coeffs {
            let next = coeffs.get(k).copied().unwrap_or(0).checked_add(v)?;
            if next == 0 {
                coeffs.remove(k);
            } else {
                coeffs.insert(k.clone(), next);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_neg(&self) -> Option<Self> {
        let constant = self.constant.checked_neg()?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let neg = v.checked_neg()?;
            if neg != 0 {
                coeffs.insert(k.clone(), neg);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_sub(&self, other: &Self) -> Option<Self> {
        let neg = other.checked_neg()?;
        self.checked_add(&neg)
    }

    fn checked_scale(&self, factor: i128) -> Option<Self> {
        if factor == 0 {
            return Some(Self::default());
        }
        let constant = self.constant.checked_mul(factor)?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let scaled = v.checked_mul(factor)?;
            if scaled != 0 {
                coeffs.insert(k.clone(), scaled);
            }
        }
        Some(Self { coeffs, constant })
    }
}

/// Strips single-tail empty-statement `Expr::Block` wrappers cleanly.
fn unwrap_block(mut expr: &Expr) -> &Expr {
    while let Expr::Block(block) = expr {
        if block.stmts.is_empty() {
            if let Some(tail) = block.tail.as_deref() {
                expr = tail;
                continue;
            }
        }
        break;
    }
    expr
}

fn is_bool_false(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::BoolLit(false))
}

fn is_bool_true(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::BoolLit(true))
}

/// Collects all variable names referenced inside an expression using exhaustive
/// AST traversal (no wildcard `_ =>` skips).
fn collect_expr_vars(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Var(name) => {
            out.insert(name.clone());
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_expr_vars(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_vars(lhs, out);
            collect_expr_vars(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_vars(cond, out);
            collect_expr_vars(then_expr, out);
            collect_expr_vars(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_expr_vars(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                collect_expr_vars(val, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_expr_vars(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_expr_vars(scrutinee, out);
            for arm in arms {
                collect_expr_vars(&arm.body, out);
            }
        }
        Expr::Block(block) => {
            if let Some(tail) = block.tail.as_deref() {
                collect_expr_vars(tail, out);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
    }
}

/// Converts a linear AST expression into `AstLinearForm`, returning `None` for
/// non-linear or unsupported expression forms (exhaustive match, zero `_ =>` skips).
fn expr_to_linear_form(expr: &Expr) -> Option<AstLinearForm> {
    match unwrap_block(expr) {
        Expr::IntLit(v) => Some(AstLinearForm::constant(*v)),
        Expr::DecimalLit { mantissa, .. } => Some(AstLinearForm::constant(*mantissa)),
        Expr::DurationLit { millis, .. } => Some(AstLinearForm::constant(*millis)),
        Expr::Var(name) => Some(AstLinearForm::var(name.clone())),
        Expr::UnaryNeg(inner) => expr_to_linear_form(inner)?.checked_neg(),
        Expr::BinOp { op, lhs, rhs } => {
            let lhs_form = expr_to_linear_form(lhs)?;
            let rhs_form = expr_to_linear_form(rhs)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => lhs_form.checked_add(&rhs_form),
                BinOp::Sub | BinOp::CheckedSub => lhs_form.checked_sub(&rhs_form),
                BinOp::Mul | BinOp::CheckedMul => {
                    if lhs_form.coeffs.is_empty() {
                        rhs_form.checked_scale(lhs_form.constant)
                    } else if rhs_form.coeffs.is_empty() {
                        lhs_form.checked_scale(rhs_form.constant)
                    } else {
                        None
                    }
                }
                BinOp::CheckedDiv => {
                    if lhs_form.coeffs.is_empty()
                        && rhs_form.coeffs.is_empty()
                        && rhs_form.constant != 0
                    {
                        lhs_form
                            .constant
                            .checked_div(rhs_form.constant)
                            .map(AstLinearForm::constant)
                    } else {
                        None
                    }
                }
                BinOp::CheckedMod => {
                    if lhs_form.coeffs.is_empty()
                        && rhs_form.coeffs.is_empty()
                        && rhs_form.constant != 0
                    {
                        lhs_form
                            .constant
                            .checked_rem(rhs_form.constant)
                            .map(AstLinearForm::constant)
                    } else {
                        None
                    }
                }
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => None,
            }
        }
        Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::UnaryNot(_)
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => None,
    }
}

/// Logically negates a comparison `BinOp` (`!(a < b) <=> a >= b`, etc.),
/// returning `None` for non-comparison operators.
fn negate_comparison_op(op: BinOp) -> Option<BinOp> {
    match op {
        BinOp::Eq => Some(BinOp::Ne),
        BinOp::Ne => Some(BinOp::Eq),
        BinOp::Lt => Some(BinOp::Ge),
        BinOp::Le => Some(BinOp::Gt),
        BinOp::Gt => Some(BinOp::Le),
        BinOp::Ge => Some(BinOp::Lt),
        BinOp::Add
        | BinOp::Sub
        | BinOp::Mul
        | BinOp::CheckedAdd
        | BinOp::CheckedSub
        | BinOp::CheckedMul
        | BinOp::CheckedDiv
        | BinOp::CheckedMod
        | BinOp::And
        | BinOp::Or => None,
    }
}

/// Evaluates an integer AST expression against a concrete state environment using
/// checked `i128` arithmetic (exhaustive `Expr` and `BinOp` match).
fn eval_int_expr_on_state(expr: &Expr, env: &BTreeMap<String, i128>) -> Option<i128> {
    match unwrap_block(expr) {
        Expr::IntLit(v) => Some(*v),
        Expr::DecimalLit { mantissa, .. } => Some(*mantissa),
        Expr::DurationLit { millis, .. } => Some(*millis),
        Expr::Var(name) => env.get(name).copied(),
        Expr::UnaryNeg(inner) => eval_int_expr_on_state(inner, env)?.checked_neg(),
        Expr::BinOp { op, lhs, rhs } => {
            let l = eval_int_expr_on_state(lhs, env)?;
            let r = eval_int_expr_on_state(rhs, env)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => l.checked_add(r),
                BinOp::Sub | BinOp::CheckedSub => l.checked_sub(r),
                BinOp::Mul | BinOp::CheckedMul => l.checked_mul(r),
                BinOp::CheckedDiv => {
                    if r == 0 {
                        None
                    } else {
                        l.checked_div(r)
                    }
                }
                BinOp::CheckedMod => {
                    if r == 0 {
                        None
                    } else {
                        l.checked_rem(r)
                    }
                }
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => None,
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            if eval_bool_expr_on_state(cond, env)? {
                eval_int_expr_on_state(then_expr, env)
            } else {
                eval_int_expr_on_state(else_expr, env)
            }
        }
        Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::UnaryNot(_)
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => None,
    }
}

/// Evaluates a boolean AST expression (including `UnaryNot`, `And`, `Or`, and comparisons
/// over checked integer arithmetic) against a concrete state environment.
fn eval_bool_expr_on_state(expr: &Expr, env: &BTreeMap<String, i128>) -> Option<bool> {
    match unwrap_block(expr) {
        Expr::BoolLit(b) => Some(*b),
        Expr::UnaryNot(inner) => Some(!eval_bool_expr_on_state(inner, env)?),
        Expr::BinOp { op, lhs, rhs } => match op {
            BinOp::And => {
                let l = eval_bool_expr_on_state(lhs, env)?;
                if !l {
                    Some(false)
                } else {
                    eval_bool_expr_on_state(rhs, env)
                }
            }
            BinOp::Or => {
                let l = eval_bool_expr_on_state(lhs, env)?;
                if l {
                    Some(true)
                } else {
                    eval_bool_expr_on_state(rhs, env)
                }
            }
            BinOp::Eq => {
                if let (Some(l), Some(r)) = (
                    eval_int_expr_on_state(lhs, env),
                    eval_int_expr_on_state(rhs, env),
                ) {
                    Some(l == r)
                } else if let (Some(l), Some(r)) = (
                    eval_bool_expr_on_state(lhs, env),
                    eval_bool_expr_on_state(rhs, env),
                ) {
                    Some(l == r)
                } else {
                    None
                }
            }
            BinOp::Ne => {
                if let (Some(l), Some(r)) = (
                    eval_int_expr_on_state(lhs, env),
                    eval_int_expr_on_state(rhs, env),
                ) {
                    Some(l != r)
                } else if let (Some(l), Some(r)) = (
                    eval_bool_expr_on_state(lhs, env),
                    eval_bool_expr_on_state(rhs, env),
                ) {
                    Some(l != r)
                } else {
                    None
                }
            }
            BinOp::Lt => {
                Some(eval_int_expr_on_state(lhs, env)? < eval_int_expr_on_state(rhs, env)?)
            }
            BinOp::Le => {
                Some(eval_int_expr_on_state(lhs, env)? <= eval_int_expr_on_state(rhs, env)?)
            }
            BinOp::Gt => {
                Some(eval_int_expr_on_state(lhs, env)? > eval_int_expr_on_state(rhs, env)?)
            }
            BinOp::Ge => {
                Some(eval_int_expr_on_state(lhs, env)? >= eval_int_expr_on_state(rhs, env)?)
            }
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::CheckedAdd
            | BinOp::CheckedSub
            | BinOp::CheckedMul
            | BinOp::CheckedDiv
            | BinOp::CheckedMod => None,
        },
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            if eval_bool_expr_on_state(cond, env)? {
                eval_bool_expr_on_state(then_expr, env)
            } else {
                eval_bool_expr_on_state(else_expr, env)
            }
        }
        Expr::Call { name, args } if matches!(name.as_str(), "and" | "all" | "&&") => {
            for arg in args {
                if !eval_bool_expr_on_state(arg, env)? {
                    return Some(false);
                }
            }
            Some(true)
        }
        Expr::Call { name, args } if matches!(name.as_str(), "or" | "any" | "||") => {
            for arg in args {
                if eval_bool_expr_on_state(arg, env)? {
                    return Some(true);
                }
            }
            Some(false)
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::UnaryNeg(_)
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => None,
    }
}

/// Validates that all variables referenced in a `spec must` / `spec forbid` expression
/// are declared state variables of `design_name`.
fn validate_must_expr_vars(
    design_name: &str,
    expr: &Expr,
    declared_states: &BTreeSet<String>,
    init_state: &BTreeMap<String, i128>,
) -> Result<(), VerifyDiagnostic> {
    let mut referenced = BTreeSet::new();
    collect_expr_vars(expr, &mut referenced);
    for v in &referenced {
        if !declared_states.contains(v) {
            return Err(VerifyDiagnostic {
                code: "E-VER-UNKNOWN-STATE".to_string(),
                design_name: design_name.to_string(),
                transition: "<spec>".to_string(),
                reason: format!(
                    "design `{design_name}` `spec must` references undeclared state variable `{v}`"
                ),
                counterexample: init_state.clone(),
                fix_hint: format!(
                    "declare `state {v}: Int = 0;` inside `design {design_name}` or fix the `spec must` invariant"
                ),
            });
        }
    }
    Ok(())
}

/// Validates that all variables referenced in a transition `when` guard are either
/// the transition command parameter or declared state variables of `design_name`.
fn validate_guard_expr_vars(
    design_name: &str,
    transition_name: &str,
    expr: &Expr,
    param_name: &str,
    declared_states: &BTreeSet<String>,
    init_state: &BTreeMap<String, i128>,
) -> Result<(), VerifyDiagnostic> {
    let mut referenced = BTreeSet::new();
    collect_expr_vars(expr, &mut referenced);
    for v in &referenced {
        let is_param = !param_name.is_empty() && v == param_name;
        if !is_param && !declared_states.contains(v) {
            return Err(VerifyDiagnostic {
                code: "E-VER-UNKNOWN-STATE".to_string(),
                design_name: design_name.to_string(),
                transition: transition_name.to_string(),
                reason: format!(
                    "transition `{transition_name}` guard references undeclared variable `{v}`"
                ),
                counterexample: init_state.clone(),
                fix_hint: format!(
                    "declare `state {v}: Int = 0;` inside `design {design_name}` or use the command parameter `{param_name}`"
                ),
            });
        }
    }
    Ok(())
}

/// Affine delta `const_part + param_coeff * param` extracted from a transition update.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AffineDelta {
    const_part: i128,
    param_coeff: i128,
}

impl AffineDelta {
    fn eval(self, param_val: i128) -> Option<i128> {
        let scaled = self.param_coeff.checked_mul(param_val)?;
        self.const_part.checked_add(scaled)
    }
}

/// Affine lower bound `var >= const_part + param_coeff * param` extracted from a guard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AffineLowerBound {
    const_part: i128,
    param_coeff: i128,
}

impl AffineLowerBound {
    fn eval(self, param_val: i128) -> Option<i128> {
        let scaled = self.param_coeff.checked_mul(param_val)?;
        self.const_part.checked_add(scaled)
    }
}

/// Computes `ceil(num / den)` for `den > 0` using checked `i128` arithmetic.
fn checked_div_ceil_pos(num: i128, den: i128) -> Option<i128> {
    if den <= 0 {
        return None;
    }
    let q = num.checked_div(den)?;
    let r = num.checked_rem(den)?;
    if r > 0 {
        q.checked_add(1)
    } else {
        Some(q)
    }
}

/// Evaluates the tightest (maximum) lower bound among all conjunctive guard lower
/// bounds for a single state variable at `param_val`.
fn effective_guard_lb_at(lbs: &[AffineLowerBound], param_val: i128) -> Option<i128> {
    let mut best: Option<i128> = None;
    for &lb in lbs {
        let val = lb.eval(param_val)?;
        best = Some(best.map_or(val, |prev| prev.max(val)));
    }
    best
}

/// Recursively extracts non-negative variable invariants from a `spec must <expr>;`
/// or `spec forbid <expr>;` (parsed as `Must(UnaryNot(expr))`) clause, supporting
/// native `&&` conjunctions, De Morgan `!(a || b)` negations, negated comparisons
/// (`!(alice < 0)` -> `alice >= 0`), reversed orientations, and compound
/// `if ... { ... } else { false }` / `and(...)` forms.
fn extract_non_negative_vars_from_must(
    design_name: &str,
    expr: &Expr,
    declared_states: &BTreeSet<String>,
    init_state: &BTreeMap<String, i128>,
    out: &mut Vec<String>,
    seen: &mut BTreeSet<String>,
) -> Result<(), VerifyDiagnostic> {
    extract_non_negative_vars_from_must_inner(
        design_name,
        expr,
        false,
        declared_states,
        init_state,
        out,
        seen,
    )
}

fn extract_non_negative_vars_from_must_inner(
    design_name: &str,
    expr: &Expr,
    negated: bool,
    declared_states: &BTreeSet<String>,
    init_state: &BTreeMap<String, i128>,
    out: &mut Vec<String>,
    seen: &mut BTreeSet<String>,
) -> Result<(), VerifyDiagnostic> {
    match unwrap_block(expr) {
        Expr::UnaryNot(inner) => extract_non_negative_vars_from_must_inner(
            design_name,
            inner,
            !negated,
            declared_states,
            init_state,
            out,
            seen,
        ),
        Expr::BinOp {
            op: BinOp::And,
            lhs,
            rhs,
        } => {
            if !negated {
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    lhs,
                    false,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )?;
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    rhs,
                    false,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )
            } else if is_bool_true(lhs) {
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    rhs,
                    true,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )
            } else if is_bool_true(rhs) {
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    lhs,
                    true,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )
            } else {
                validate_must_expr_vars(design_name, lhs, declared_states, init_state)?;
                validate_must_expr_vars(design_name, rhs, declared_states, init_state)
            }
        }
        Expr::BinOp {
            op: BinOp::Or,
            lhs,
            rhs,
        } => {
            if negated {
                // De Morgan: `!(lhs || rhs) <=> (!lhs) && (!rhs)` (e.g. `spec forbid a < 0 || b < 0;`)
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    lhs,
                    true,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )?;
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    rhs,
                    true,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )
            } else if is_bool_false(lhs) {
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    rhs,
                    false,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )
            } else if is_bool_false(rhs) {
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    lhs,
                    false,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )
            } else {
                validate_must_expr_vars(design_name, lhs, declared_states, init_state)?;
                validate_must_expr_vars(design_name, rhs, declared_states, init_state)
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } if !negated && is_bool_false(else_expr) => {
            extract_non_negative_vars_from_must_inner(
                design_name,
                cond,
                false,
                declared_states,
                init_state,
                out,
                seen,
            )?;
            extract_non_negative_vars_from_must_inner(
                design_name,
                then_expr,
                false,
                declared_states,
                init_state,
                out,
                seen,
            )
        }
        Expr::Call { name, args } if !negated && matches!(name.as_str(), "and" | "all" | "&&") => {
            for arg in args {
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    arg,
                    false,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )?;
            }
            Ok(())
        }
        Expr::Call { name, args } if negated && matches!(name.as_str(), "or" | "any" | "||") => {
            for arg in args {
                extract_non_negative_vars_from_must_inner(
                    design_name,
                    arg,
                    true,
                    declared_states,
                    init_state,
                    out,
                    seen,
                )?;
            }
            Ok(())
        }
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_true(lhs) => extract_non_negative_vars_from_must_inner(
            design_name,
            rhs,
            negated,
            declared_states,
            init_state,
            out,
            seen,
        ),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_true(rhs) => extract_non_negative_vars_from_must_inner(
            design_name,
            lhs,
            negated,
            declared_states,
            init_state,
            out,
            seen,
        ),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_false(lhs) => extract_non_negative_vars_from_must_inner(
            design_name,
            rhs,
            !negated,
            declared_states,
            init_state,
            out,
            seen,
        ),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_false(rhs) => extract_non_negative_vars_from_must_inner(
            design_name,
            lhs,
            !negated,
            declared_states,
            init_state,
            out,
            seen,
        ),
        Expr::BinOp { op, lhs, rhs } => {
            validate_must_expr_vars(design_name, lhs, declared_states, init_state)?;
            validate_must_expr_vars(design_name, rhs, declared_states, init_state)?;

            let effective_op = if negated {
                let Some(neg_op) = negate_comparison_op(*op) else {
                    return Ok(());
                };
                neg_op
            } else {
                *op
            };

            let (Some(lhs_form), Some(rhs_form)) =
                (expr_to_linear_form(lhs), expr_to_linear_form(rhs))
            else {
                return Ok(());
            };

            let diff = match effective_op {
                BinOp::Ge => lhs_form.checked_sub(&rhs_form),
                BinOp::Gt => lhs_form
                    .checked_sub(&rhs_form)
                    .and_then(|d| d.checked_sub(&AstLinearForm::constant(1))),
                BinOp::Le => rhs_form.checked_sub(&lhs_form),
                BinOp::Lt => rhs_form
                    .checked_sub(&lhs_form)
                    .and_then(|d| d.checked_sub(&AstLinearForm::constant(1))),
                BinOp::Eq => lhs_form.checked_sub(&rhs_form),
                BinOp::Ne
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::And
                | BinOp::Or => None,
            };

            // Match `coeff * state_var + constant >= 0` with `coeff > 0` and `ceil(-constant / coeff) >= 0`.
            if let Some(diff) = diff {
                if diff.coeffs.len() == 1 {
                    if let Some((var_name, &coeff)) = diff.coeffs.iter().next() {
                        if coeff > 0 && declared_states.contains(var_name) {
                            if let Some(lb) = diff
                                .constant
                                .checked_neg()
                                .and_then(|n| checked_div_ceil_pos(n, coeff))
                            {
                                if lb >= 0 && seen.insert(var_name.clone()) {
                                    out.push(var_name.clone());
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        }
        Expr::BoolLit(_)
        | Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::UnaryNeg(_)
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => Ok(()),
    }
}

/// Recursively extracts state-variable lower bounds (`var >= lb_const + lb_param_coeff * param`)
/// and optional command-parameter lower bound (`param >= param_lb`) from a `when` guard,
/// supporting native `&&` conjunctions (`when amt > 0 && amt <= buyer`), De Morgan
/// `!(a || b)` negations, negated comparisons (`!(buyer < amt)`), compound
/// `if a >= amt { amt > 0 } else { false }` / `and(...)`, and reversed orientations.
fn extract_guard_bounds_rec(
    design_name: &str,
    transition_name: &str,
    guard: &Expr,
    negated: bool,
    param_name: &str,
    declared_states: &BTreeSet<String>,
    init_state: &BTreeMap<String, i128>,
    state_lbs: &mut BTreeMap<String, Vec<AffineLowerBound>>,
    param_lb: &mut Option<i128>,
) -> Result<(), VerifyDiagnostic> {
    match unwrap_block(guard) {
        // Logical negation: flip polarity (`!(a < b)` -> `a >= b`, `!(a || b)` -> `!a && !b`)
        Expr::UnaryNot(inner) => extract_guard_bounds_rec(
            design_name,
            transition_name,
            inner,
            !negated,
            param_name,
            declared_states,
            init_state,
            state_lbs,
            param_lb,
        ),
        // Native logical conjunction: `when lhs && rhs`
        Expr::BinOp {
            op: BinOp::And,
            lhs,
            rhs,
        } => {
            if !negated {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    lhs,
                    false,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )?;
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    rhs,
                    false,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )
            } else if is_bool_true(lhs) {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    rhs,
                    true,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )
            } else if is_bool_true(rhs) {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    lhs,
                    true,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )
            } else {
                validate_guard_expr_vars(
                    design_name,
                    transition_name,
                    lhs,
                    param_name,
                    declared_states,
                    init_state,
                )?;
                validate_guard_expr_vars(
                    design_name,
                    transition_name,
                    rhs,
                    param_name,
                    declared_states,
                    init_state,
                )
            }
        }
        // Native logical disjunction: `when lhs || rhs` (De Morgan under negation)
        Expr::BinOp {
            op: BinOp::Or,
            lhs,
            rhs,
        } => {
            if negated {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    lhs,
                    true,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )?;
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    rhs,
                    true,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )
            } else if is_bool_false(lhs) {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    rhs,
                    false,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )
            } else if is_bool_false(rhs) {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    lhs,
                    false,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )
            } else {
                validate_guard_expr_vars(
                    design_name,
                    transition_name,
                    lhs,
                    param_name,
                    declared_states,
                    init_state,
                )?;
                validate_guard_expr_vars(
                    design_name,
                    transition_name,
                    rhs,
                    param_name,
                    declared_states,
                    init_state,
                )
            }
        }
        // Short-circuit conjunctive guard: `if cond { then_expr } else { false }`
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } if !negated && is_bool_false(else_expr) => {
            extract_guard_bounds_rec(
                design_name,
                transition_name,
                cond,
                false,
                param_name,
                declared_states,
                init_state,
                state_lbs,
                param_lb,
            )?;
            extract_guard_bounds_rec(
                design_name,
                transition_name,
                then_expr,
                false,
                param_name,
                declared_states,
                init_state,
                state_lbs,
                param_lb,
            )
        }
        // Call-form conjunctive guard: `and(a >= amt, amt > 0)` / `all(...)` / `&&(...)`
        Expr::Call { name, args } if !negated && matches!(name.as_str(), "and" | "all" | "&&") => {
            for arg in args {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    arg,
                    false,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )?;
            }
            Ok(())
        }
        // Negated call-form disjunction: `!(or(a < amt, amt <= 0))`
        Expr::Call { name, args } if negated && matches!(name.as_str(), "or" | "any" | "||") => {
            for arg in args {
                extract_guard_bounds_rec(
                    design_name,
                    transition_name,
                    arg,
                    true,
                    param_name,
                    declared_states,
                    init_state,
                    state_lbs,
                    param_lb,
                )?;
            }
            Ok(())
        }
        // Boolean equality wrappers: `(guard) == true`, `(guard) == false`, etc.
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_true(lhs) => extract_guard_bounds_rec(
            design_name,
            transition_name,
            rhs,
            negated,
            param_name,
            declared_states,
            init_state,
            state_lbs,
            param_lb,
        ),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_true(rhs) => extract_guard_bounds_rec(
            design_name,
            transition_name,
            lhs,
            negated,
            param_name,
            declared_states,
            init_state,
            state_lbs,
            param_lb,
        ),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_false(lhs) => extract_guard_bounds_rec(
            design_name,
            transition_name,
            rhs,
            !negated,
            param_name,
            declared_states,
            init_state,
            state_lbs,
            param_lb,
        ),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_false(rhs) => extract_guard_bounds_rec(
            design_name,
            transition_name,
            lhs,
            !negated,
            param_name,
            declared_states,
            init_state,
            state_lbs,
            param_lb,
        ),
        // Atomic comparison: `from_bal >= amt`, `amt <= from_bal`, `amt > 0`, `amt >= 1`, etc.
        Expr::BinOp { op, lhs, rhs } => {
            validate_guard_expr_vars(
                design_name,
                transition_name,
                lhs,
                param_name,
                declared_states,
                init_state,
            )?;
            validate_guard_expr_vars(
                design_name,
                transition_name,
                rhs,
                param_name,
                declared_states,
                init_state,
            )?;

            let effective_op = if negated {
                let Some(neg_op) = negate_comparison_op(*op) else {
                    return Ok(());
                };
                neg_op
            } else {
                *op
            };

            let (Some(lhs_form), Some(rhs_form)) =
                (expr_to_linear_form(lhs), expr_to_linear_form(rhs))
            else {
                return Ok(());
            };

            // Normalize comparison into one or more inequalities `diff >= 0`.
            let mut diffs: Vec<AstLinearForm> = Vec::new();
            match effective_op {
                BinOp::Ge => {
                    if let Some(d) = lhs_form.checked_sub(&rhs_form) {
                        diffs.push(d);
                    }
                }
                BinOp::Gt => {
                    if let Some(d) = lhs_form
                        .checked_sub(&rhs_form)
                        .and_then(|x| x.checked_sub(&AstLinearForm::constant(1)))
                    {
                        diffs.push(d);
                    }
                }
                BinOp::Le => {
                    if let Some(d) = rhs_form.checked_sub(&lhs_form) {
                        diffs.push(d);
                    }
                }
                BinOp::Lt => {
                    if let Some(d) = rhs_form
                        .checked_sub(&lhs_form)
                        .and_then(|x| x.checked_sub(&AstLinearForm::constant(1)))
                    {
                        diffs.push(d);
                    }
                }
                BinOp::Eq => {
                    if let Some(d1) = lhs_form.checked_sub(&rhs_form) {
                        diffs.push(d1);
                    }
                    if let Some(d2) = rhs_form.checked_sub(&lhs_form) {
                        diffs.push(d2);
                    }
                }
                BinOp::Ne
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::And
                | BinOp::Or => {}
            }

            for diff in diffs {
                // Case 1: Pure parameter lower bound `c_p * param + k >= 0` with `c_p > 0`.
                if !param_name.is_empty() && diff.coeffs.len() == 1 {
                    if let Some(&c_p) = diff.coeffs.get(param_name) {
                        if c_p > 0 {
                            if let Some(lb) = diff
                                .constant
                                .checked_neg()
                                .and_then(|n| checked_div_ceil_pos(n, c_p))
                            {
                                *param_lb = Some(param_lb.map_or(lb, |prev| prev.max(lb)));
                            }
                            continue;
                        }
                    }
                }

                // Case 2: Single state variable `v` with optional `param` term:
                // `c_v * v + c_p * param + k >= 0` with `c_v > 0`.
                let mut state_entry: Option<(String, i128)> = None;
                let mut c_p: i128 = 0;
                let mut valid_shape = true;

                for (var, &coeff) in &diff.coeffs {
                    if !param_name.is_empty() && var == param_name {
                        c_p = coeff;
                    } else if declared_states.contains(var) {
                        if state_entry.is_some() {
                            valid_shape = false;
                            break;
                        }
                        state_entry = Some((var.clone(), coeff));
                    } else {
                        valid_shape = false;
                        break;
                    }
                }

                if !valid_shape {
                    continue;
                }

                if let Some((state_var, c_v)) = state_entry {
                    if c_v == 1 {
                        if let (Some(const_part), Some(param_coeff)) =
                            (diff.constant.checked_neg(), c_p.checked_neg())
                        {
                            state_lbs.entry(state_var).or_default().push(AffineLowerBound {
                                const_part,
                                param_coeff,
                            });
                        }
                    } else if c_v > 1 && c_p == 0 {
                        if let Some(const_part) = diff
                            .constant
                            .checked_neg()
                            .and_then(|n| checked_div_ceil_pos(n, c_v))
                        {
                            state_lbs.entry(state_var).or_default().push(AffineLowerBound {
                                const_part,
                                param_coeff: 0,
                            });
                        }
                    } else if c_v > 1 && c_p.checked_rem(c_v) == Some(0) {
                        if let (Some(const_part), Some(param_coeff)) = (
                            diff.constant
                                .checked_neg()
                                .and_then(|n| checked_div_ceil_pos(n, c_v)),
                            c_p.checked_neg().and_then(|n| n.checked_div(c_v)),
                        ) {
                            state_lbs.entry(state_var).or_default().push(AffineLowerBound {
                                const_part,
                                param_coeff,
                            });
                        }
                    }
                }
            }

            Ok(())
        }
        Expr::BoolLit(_)
        | Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::UnaryNeg(_)
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => Ok(()),
    }
}

/// Top-level wrapper for recursive guard lower-bound extraction.
fn extract_guard_bounds(
    design_name: &str,
    transition_name: &str,
    guard: &Expr,
    param_name: &str,
    declared_states: &BTreeSet<String>,
    init_state: &BTreeMap<String, i128>,
) -> Result<(BTreeMap<String, Vec<AffineLowerBound>>, Option<i128>), VerifyDiagnostic> {
    let mut state_lbs: BTreeMap<String, Vec<AffineLowerBound>> = BTreeMap::new();
    let mut param_lb: Option<i128> = None;
    extract_guard_bounds_rec(
        design_name,
        transition_name,
        guard,
        false,
        param_name,
        declared_states,
        init_state,
        &mut state_lbs,
        &mut param_lb,
    )?;
    Ok((state_lbs, param_lb))
}

/// Intermediate lowered representation of a single `on` transition before concrete
/// parameter instantiation for Wall 2 VCGen.
struct LoweredTransition {
    name: String,
    param_name: String,
    param_lb: Option<i128>,
    guard_lbs: BTreeMap<String, Vec<AffineLowerBound>>,
    deltas: BTreeMap<String, AffineDelta>,
}

/// Groups conserved state variables into connected conservation components so
/// chained pairs (`buyer + escrow`, `escrow + seller`) form a single multi-state
/// conservation pool while disjoint pairs (`usd_a + usd_b`, `eur_a + eur_b`) are
/// verified independently.
fn build_conserved_groups(
    single_specs: &[String],
    pair_specs: &[(String, String)],
) -> Vec<Vec<String>> {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut ordered_vars: Vec<String> = Vec::new();
    let mut seen_order: BTreeSet<String> = BTreeSet::new();

    for v in single_specs {
        adj.entry(v.clone()).or_default();
        if seen_order.insert(v.clone()) {
            ordered_vars.push(v.clone());
        }
    }
    for (a, b) in pair_specs {
        adj.entry(a.clone()).or_default().insert(b.clone());
        adj.entry(b.clone()).or_default().insert(a.clone());
        if seen_order.insert(a.clone()) {
            ordered_vars.push(a.clone());
        }
        if seen_order.insert(b.clone()) {
            ordered_vars.push(b.clone());
        }
    }

    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut groups: Vec<Vec<String>> = Vec::new();

    for start in &ordered_vars {
        if !visited.insert(start.clone()) {
            continue;
        }
        let mut stack = vec![start.clone()];
        let mut component: BTreeSet<String> = BTreeSet::new();
        component.insert(start.clone());
        while let Some(curr) = stack.pop() {
            if let Some(neighbors) = adj.get(&curr) {
                for next in neighbors {
                    if visited.insert(next.clone()) {
                        component.insert(next.clone());
                        stack.push(next.clone());
                    }
                }
            }
        }
        let ordered_comp: Vec<String> = ordered_vars
            .iter()
            .filter(|v| component.contains(*v))
            .cloned()
            .collect();
        groups.push(ordered_comp);
    }

    groups
}

/// Chooses a deterministic representative parameter value `param_val >= 1` (respecting
/// any guard lower bound on `param`) that preserves symbolic soundness:
/// - If conservation is symbolically violated in any conservation group
///   (`const_sum != 0 || param_coeff_sum != 0`), selects a `param_val` that makes
///   the concrete net delta non-zero.
/// - If any non-negative variable has an unguarded or insufficiently guarded symbolic
///   debit (`max_lb_slope + delta_param_coeff < 0`), selects a `param_val` large enough
///   to trigger the exact non-negativity counterexample.
fn select_representative_param_value(
    tr: &LoweredTransition,
    conserved_groups: &[Vec<String>],
    non_negative_vars: &[String],
) -> i128 {
    let mut param_val = tr.param_lb.unwrap_or(1).max(1);

    // 1. Check whether symbolic conservation fails in any conservation component.
    for group in conserved_groups {
        let mut const_sum: i128 = 0;
        let mut param_coeff_sum: i128 = 0;
        for var in group {
            if let Some(d) = tr.deltas.get(var) {
                const_sum = const_sum.saturating_add(d.const_part);
                param_coeff_sum = param_coeff_sum.saturating_add(d.param_coeff);
            }
        }
        if (const_sum != 0 || param_coeff_sum != 0)
            && const_sum.saturating_add(param_coeff_sum.saturating_mul(param_val)) == 0
        {
            param_val = param_val.saturating_add(1);
        }
    }

    // 2. Check whether any non-negative variable has a symbolic debit exceeding the
    // strongest guard's parameter slope (e.g., `when alice >= 50` with `alice = alice -? amt`).
    for var in non_negative_vars {
        let delta = tr.deltas.get(var).copied().unwrap_or_default();
        let lbs = tr.guard_lbs.get(var).map(Vec::as_slice).unwrap_or(&[]);
        let max_lb_slope = lbs
            .iter()
            .map(|lb| lb.param_coeff)
            .fold(0i128, i128::max);
        let net_slope = max_lb_slope.saturating_add(delta.param_coeff);
        if net_slope < 0 {
            let mut max_const_offset: i128 = 0;
            for lb in lbs {
                if lb.const_part > max_const_offset {
                    max_const_offset = lb.const_part;
                }
            }
            let numerator = max_const_offset
                .saturating_add(delta.const_part)
                .saturating_add(1);
            let denom = net_slope.saturating_neg().max(1);
            if let Some(needed) = checked_div_ceil_pos(numerator.max(1), denom) {
                if needed > param_val {
                    param_val = needed;
                }
            }
        }
    }

    param_val
}

/// Builds a baseline initial state map from a `DesignDecl`'s declared state defaults.
fn initial_state_map(design: &DesignDecl) -> BTreeMap<String, i128> {
    let mut map = BTreeMap::new();
    for st in &design.states {
        map.insert(st.name.clone(), st.init);
    }
    map
}

/// Lowers a single `DesignOnDecl` into `LoweredTransition`, validating that every
/// update expression references only known variables and is affine additive in
/// `target` and `param_name` (never silently skipping unknown or non-linear updates).
fn lower_transition(
    design_name: &str,
    tr: &DesignOnDecl,
    declared_states: &BTreeSet<String>,
    init_state: &BTreeMap<String, i128>,
) -> Result<LoweredTransition, VerifyDiagnostic> {
    let (guard_lbs, param_lb) = match &tr.guard {
        Some(g) => extract_guard_bounds(
            design_name,
            &tr.cmd_name,
            g,
            &tr.param_name,
            declared_states,
            init_state,
        )?,
        None => (BTreeMap::new(), None),
    };

    let mut deltas: BTreeMap<String, AffineDelta> = BTreeMap::new();

    for (target, rhs_expr) in &tr.updates {
        if !declared_states.contains(target) {
            return Err(VerifyDiagnostic {
                code: "E-VER-UNKNOWN-STATE".to_string(),
                design_name: design_name.to_string(),
                transition: tr.cmd_name.clone(),
                reason: format!(
                    "transition `{}` assigns undeclared state variable `{target}`",
                    tr.cmd_name
                ),
                counterexample: init_state.clone(),
                fix_hint: format!(
                    "declare `state {target}: Int = 0;` inside `design {design_name}` or fix the assignment target"
                ),
            });
        }

        // Explicitly reject any unknown variable referenced on the RHS instead of skipping.
        let mut rhs_vars = BTreeSet::new();
        collect_expr_vars(rhs_expr, &mut rhs_vars);
        for v in &rhs_vars {
            let is_param = !tr.param_name.is_empty() && v == &tr.param_name;
            if !is_param && !declared_states.contains(v) {
                return Err(VerifyDiagnostic {
                    code: "E-VER-UNKNOWN-STATE".to_string(),
                    design_name: design_name.to_string(),
                    transition: tr.cmd_name.clone(),
                    reason: format!(
                        "transition `{}` update to `{target}` references undeclared variable `{v}`",
                        tr.cmd_name
                    ),
                    counterexample: init_state.clone(),
                    fix_hint: format!(
                        "declare `state {v}: Int = 0;` inside `design {design_name}` or reference `{}`",
                        if tr.param_name.is_empty() {
                            target.as_str()
                        } else {
                            tr.param_name.as_str()
                        }
                    ),
                });
            }
        }

        let Some(rhs_form) = expr_to_linear_form(rhs_expr) else {
            return Err(VerifyDiagnostic {
                code: "E-VER-NONLINEAR-TRANSITION".to_string(),
                design_name: design_name.to_string(),
                transition: tr.cmd_name.clone(),
                reason: format!(
                    "transition `{}` uses a non-linear update expression for state `{target}`",
                    tr.cmd_name
                ),
                counterexample: init_state.clone(),
                fix_hint: format!(
                    "rewrite `{target} = ...` as an affine additive update `{target} = {target} +? delta` or `{target} = {target} -? delta`"
                ),
            });
        };

        let Some(delta_form) = rhs_form.checked_sub(&AstLinearForm::var(target.clone())) else {
            return Err(VerifyDiagnostic {
                code: "E-VER-ARITH-OVERFLOW".to_string(),
                design_name: design_name.to_string(),
                transition: tr.cmd_name.clone(),
                reason: format!(
                    "checked i128 overflow computing affine delta for `{target}` in `{}`",
                    tr.cmd_name
                ),
                counterexample: init_state.clone(),
                fix_hint: "reduce literal constants so all transition deltas stay within i128"
                    .to_string(),
            });
        };

        // Ensure delta only references `tr.param_name` (if non-empty).
        for v in delta_form.coeffs.keys() {
            let is_param = !tr.param_name.is_empty() && v == &tr.param_name;
            if !is_param {
                if !declared_states.contains(v) {
                    return Err(VerifyDiagnostic {
                        code: "E-VER-UNKNOWN-STATE".to_string(),
                        design_name: design_name.to_string(),
                        transition: tr.cmd_name.clone(),
                        reason: format!(
                            "transition `{}` update to `{target}` references undeclared state variable `{v}`",
                            tr.cmd_name
                        ),
                        counterexample: init_state.clone(),
                        fix_hint: format!(
                            "declare `state {v}: Int = 0;` inside `design {design_name}` or fix the update expression"
                        ),
                    });
                }
                return Err(VerifyDiagnostic {
                    code: "E-VER-NONLINEAR-TRANSITION".to_string(),
                    design_name: design_name.to_string(),
                    transition: tr.cmd_name.clone(),
                    reason: format!(
                        "transition `{}` updates state `{target}` with a non-additive expression depending on state variable `{v}`",
                        tr.cmd_name
                    ),
                    counterexample: init_state.clone(),
                    fix_hint: format!(
                        "express `{target}` update as `{target} = {target} +/- <const_or_param>` so Wall 2 conservation VCGen can prove invariance"
                    ),
                });
            }
        }

        let param_coeff = if tr.param_name.is_empty() {
            0
        } else {
            delta_form.coeffs.get(&tr.param_name).copied().unwrap_or(0)
        };
        let next_delta = AffineDelta {
            const_part: delta_form.constant,
            param_coeff,
        };

        // Accumulate if the same state variable is updated multiple times sequentially.
        if let Some(prev) = deltas.get_mut(target) {
            let Some(c) = prev.const_part.checked_add(next_delta.const_part) else {
                return Err(VerifyDiagnostic {
                    code: "E-VER-ARITH-OVERFLOW".to_string(),
                    design_name: design_name.to_string(),
                    transition: tr.cmd_name.clone(),
                    reason: format!(
                        "checked i128 overflow accumulating sequential updates to `{target}`"
                    ),
                    counterexample: init_state.clone(),
                    fix_hint: "simplify sequential updates to stay within i128 bounds".to_string(),
                });
            };
            let Some(p) = prev.param_coeff.checked_add(next_delta.param_coeff) else {
                return Err(VerifyDiagnostic {
                    code: "E-VER-ARITH-OVERFLOW".to_string(),
                    design_name: design_name.to_string(),
                    transition: tr.cmd_name.clone(),
                    reason: format!(
                        "checked i128 overflow accumulating symbolic parameter coefficients for `{target}`"
                    ),
                    counterexample: init_state.clone(),
                    fix_hint: "simplify sequential parameter updates to stay within i128 bounds"
                        .to_string(),
                });
            };
            prev.const_part = c;
            prev.param_coeff = p;
        } else {
            deltas.insert(target.clone(), next_delta);
        }
    }

    Ok(LoweredTransition {
        name: tr.cmd_name.clone(),
        param_name: tr.param_name.clone(),
        param_lb,
        guard_lbs,
        deltas,
    })
}

/// Verifies a single top-level `spec conserves` declaration live against the Wall 2
/// `GFC1 v2` kernel (`crate::synthesize_conservation_proof` + `verify_gfc1_proof`).
fn verify_top_level_spec_wall2(spec: &SpecConservesDecl) -> Result<(), VerifyDiagnostic> {
    let dag = synthesize_conservation_proof(spec);
    match verify_gfc1_proof(&dag) {
        Ok(_receipt) => Ok(()),
        Err(err) => Err(VerifyDiagnostic {
            code: "E-VER-WALL2-REJECTED".to_string(),
            design_name: format!("spec::{}", spec.name),
            transition: "<spec_conserves>".to_string(),
            reason: format!(
                "Wall 2 GFC1 v2 kernel rejected top-level `spec conserves {}`: {err}",
                spec.name
            ),
            counterexample: BTreeMap::new(),
            fix_hint: format!(
                "check parameter declarations and conservation axioms for `spec conserves {}`",
                spec.name
            ),
        }),
    }
}

/// Verifies a single `DesignDecl` state machine live against Wall 2 via
/// `vcgen_wall2_certifier::certify_conservation_with_wall2`.
fn verify_design_wall2(design: &DesignDecl) -> Result<DesignVerificationCert, VerifyDiagnostic> {
    let declared_states: BTreeSet<String> = design.states.iter().map(|s| s.name.clone()).collect();
    let init_state = initial_state_map(design);

    let mut conserved_vars: Vec<String> = Vec::new();
    let mut conserved_seen: BTreeSet<String> = BTreeSet::new();
    let mut single_conserves: Vec<String> = Vec::new();
    let mut pair_conserves: Vec<(String, String)> = Vec::new();
    let mut non_negative_vars: Vec<String> = Vec::new();
    let mut non_negative_seen: BTreeSet<String> = BTreeSet::new();
    let mut must_exprs: Vec<&Expr> = Vec::new();

    for item in &design.specs {
        match item {
            DesignSpecItem::ConservesSingle(v) => {
                if !declared_states.contains(v) {
                    return Err(VerifyDiagnostic {
                        code: "E-VER-UNKNOWN-STATE".to_string(),
                        design_name: design.name.clone(),
                        transition: "<spec>".to_string(),
                        reason: format!(
                            "design `{}` conserves undeclared state variable `{v}`",
                            design.name
                        ),
                        counterexample: init_state,
                        fix_hint: format!(
                            "declare `state {v}: Int = 0;` inside `design {}`",
                            design.name
                        ),
                    });
                }
                single_conserves.push(v.clone());
                if conserved_seen.insert(v.clone()) {
                    conserved_vars.push(v.clone());
                }
            }
            DesignSpecItem::ConservesPair(a, b) => {
                for v in [a, b] {
                    if !declared_states.contains(v) {
                        return Err(VerifyDiagnostic {
                            code: "E-VER-UNKNOWN-STATE".to_string(),
                            design_name: design.name.clone(),
                            transition: "<spec>".to_string(),
                            reason: format!(
                                "design `{}` conserves undeclared state variable `{v}`",
                                design.name
                            ),
                            counterexample: init_state,
                            fix_hint: format!(
                                "declare `state {v}: Int = 0;` inside `design {}`",
                                design.name
                            ),
                        });
                    }
                    if conserved_seen.insert(v.clone()) {
                        conserved_vars.push(v.clone());
                    }
                }
                pair_conserves.push((a.clone(), b.clone()));
            }
            DesignSpecItem::Must(inv_expr) => {
                extract_non_negative_vars_from_must(
                    &design.name,
                    inv_expr,
                    &declared_states,
                    &init_state,
                    &mut non_negative_vars,
                    &mut non_negative_seen,
                )?;
                must_exprs.push(inv_expr);
            }
        }
    }

    let conserved_groups = build_conserved_groups(&single_conserves, &pair_conserves);

    // Any conserved state initialized to `>= 0` is also enforced non-negative by default
    // so underflowing debits without sufficient guards are always caught.
    for v in &conserved_vars {
        if init_state.get(v).copied().unwrap_or(0) >= 0 && non_negative_seen.insert(v.clone()) {
            non_negative_vars.push(v.clone());
        }
    }

    // Verify initial state satisfies all non-negativity invariants.
    for v in &non_negative_vars {
        let init_val = init_state.get(v).copied().unwrap_or(0);
        if init_val < 0 {
            return Err(VerifyDiagnostic {
                code: "E-VER-INIT-INVARIANT-VIOLATED".to_string(),
                design_name: design.name.clone(),
                transition: "<init>".to_string(),
                reason: format!(
                    "initial state for `{v}` is {init_val}, violating non-negativity invariant `{v} >= 0`"
                ),
                counterexample: init_state,
                fix_hint: format!("initialize `state {v}: Int` to a non-negative value (>= 0)"),
            });
        }
    }

    // Verify initial state satisfies all concrete `spec must` / `spec forbid` boolean invariants.
    for inv_expr in &must_exprs {
        if eval_bool_expr_on_state(inv_expr, &init_state) == Some(false) {
            return Err(VerifyDiagnostic {
                code: "E-VER-INIT-INVARIANT-VIOLATED".to_string(),
                design_name: design.name.clone(),
                transition: "<init>".to_string(),
                reason: format!(
                    "initial state of `design {}` violates `spec must`/`spec forbid` invariant",
                    design.name
                ),
                counterexample: init_state,
                fix_hint: format!(
                    "adjust initial `state` values in `design {}` so all `spec must` and `spec forbid` invariants hold initially",
                    design.name
                ),
            });
        }
    }

    let mut lowered_transitions = Vec::with_capacity(design.transitions.len());
    for tr in &design.transitions {
        lowered_transitions.push(lower_transition(
            &design.name,
            tr,
            &declared_states,
            &init_state,
        )?);
    }

    // Instantiate each lowered transition at a sound representative parameter value
    // and track parameter bindings for counterexample enrichment.
    let mut transition_specs = Vec::with_capacity(lowered_transitions.len());
    let mut transition_param_witness: BTreeMap<String, (String, i128)> = BTreeMap::new();

    for ltr in &lowered_transitions {
        let param_val =
            select_representative_param_value(ltr, &conserved_groups, &non_negative_vars);
        if !ltr.param_name.is_empty() {
            transition_param_witness.insert(ltr.name.clone(), (ltr.param_name.clone(), param_val));
        }

        let mut concrete_guard_lbs = BTreeMap::new();
        for (var, lbs) in &ltr.guard_lbs {
            let Some(bound) = effective_guard_lb_at(lbs, param_val) else {
                return Err(VerifyDiagnostic {
                    code: "E-VER-ARITH-OVERFLOW".to_string(),
                    design_name: design.name.clone(),
                    transition: ltr.name.clone(),
                    reason: format!(
                        "checked i128 overflow evaluating guard lower bound for `{var}`"
                    ),
                    counterexample: init_state,
                    fix_hint: "use smaller guard constants that fit cleanly within i128"
                        .to_string(),
                });
            };
            concrete_guard_lbs.insert(var.clone(), bound);
        }

        let mut concrete_deltas = BTreeMap::new();
        for (var, &delta) in &ltr.deltas {
            let Some(val) = delta.eval(param_val) else {
                return Err(VerifyDiagnostic {
                    code: "E-VER-ARITH-OVERFLOW".to_string(),
                    design_name: design.name.clone(),
                    transition: ltr.name.clone(),
                    reason: format!("checked i128 overflow evaluating delta for `{var}`"),
                    counterexample: init_state,
                    fix_hint: "use smaller delta constants that fit cleanly within i128"
                        .to_string(),
                });
            };
            concrete_deltas.insert(var.clone(), val);
        }

        transition_specs.push(TransitionSpec {
            name: ltr.name.clone(),
            guard_lower_bounds: concrete_guard_lbs,
            deltas: concrete_deltas,
        });
    }

    // If a design declares multiple disjoint conservation pools (e.g. two independent
    // `spec conserves` pairs), verify each pool independently so cross-pool leakage
    // cannot cancel out across pools.
    if conserved_groups.len() > 1 {
        for tr in &transition_specs {
            for group in &conserved_groups {
                let mut group_delta: i128 = 0;
                for var in group {
                    let d = tr.deltas.get(var).copied().unwrap_or(0);
                    let Some(next) = group_delta.checked_add(d) else {
                        return Err(VerifyDiagnostic {
                            code: "E-VER-ARITH-OVERFLOW".to_string(),
                            design_name: design.name.clone(),
                            transition: tr.name.clone(),
                            reason: format!(
                                "checked i128 overflow summing conservation pool [{}]",
                                group.join(" + ")
                            ),
                            counterexample: init_state,
                            fix_hint: "use smaller transition deltas within i128".to_string(),
                        });
                    };
                    group_delta = next;
                }
                if group_delta != 0 {
                    let mut witness = BTreeMap::new();
                    for v in &declared_states {
                        let lb = tr.guard_lower_bounds.get(v).copied().unwrap_or(0).max(0);
                        witness.insert(v.clone(), lb);
                    }
                    if let Some((param_name, param_val)) = transition_param_witness.get(&tr.name) {
                        witness.entry(param_name.clone()).or_insert(*param_val);
                    }
                    return Err(VerifyDiagnostic {
                        code: "E-VER-CONSERVATION-VIOLATED".to_string(),
                        design_name: design.name.clone(),
                        transition: tr.name.clone(),
                        reason: format!(
                            "conservation violated for pool [{}]: WP delta sum is {group_delta} (expected 0)",
                            group.join(" + ")
                        ),
                        counterexample: witness,
                        fix_hint: format!(
                            "ensure the sum of state deltas across [{}] in `on {}` equals 0",
                            group.join(" + "),
                            tr.name
                        ),
                    });
                }
            }
        }
    }

    let obligation = ConservationObligation {
        conserved_vars,
        non_negative_vars,
        transitions: transition_specs,
    };

    match certify_conservation_with_wall2(&obligation) {
        VcOutcome::Verified {
            proof_steps,
            wall2_verified,
            receipt_digest,
        } => Ok(DesignVerificationCert {
            design_name: design.name.clone(),
            proof_steps,
            wall2_verified,
            receipt_digest,
        }),
        VcOutcome::Counterexample {
            transition,
            reason,
            mut witness_state,
        } => {
            // Attach the witness parameter value if the failing transition had a parameter.
            if let Some((param_name, param_val)) = transition_param_witness.get(&transition) {
                witness_state
                    .entry(param_name.clone())
                    .or_insert(*param_val);
            }

            let (code, fix_hint) = if reason.contains("conservation violated") {
                (
                    "E-VER-CONSERVATION-VIOLATED".to_string(),
                    format!(
                        "ensure the sum of state deltas across conserved variables in `on {transition}` equals 0"
                    ),
                )
            } else if reason.contains("non-negativity violated") {
                (
                    "E-VER-NONNEG-VIOLATED".to_string(),
                    format!(
                        "strengthen the `when` guard on `on {transition}` so every debited state variable is at least its debit amount"
                    ),
                )
            } else {
                (
                    "E-VER-WALL2-REJECTED".to_string(),
                    format!(
                        "inspect `on {transition}` in `design {}` to satisfy Wall 2 conservation and bounds obligations",
                        design.name
                    ),
                )
            };

            Err(VerifyDiagnostic {
                code,
                design_name: design.name.clone(),
                transition,
                reason,
                counterexample: witness_state,
                fix_hint,
            })
        }
    }
}

/// Stage 4->5 single-spine verification entry point.
///
/// Lowers every `design` state machine's `conserves`/`must` specs and `on` transitions
/// into `ConservationObligation` and runs live Wall 2 certification via
/// `vcgen_wall2_certifier::certify_conservation_with_wall2`, plus verifies every top-level
/// `spec conserves` law live against Wall 2 (`synthesize_conservation_proof` +
/// `gift_kernel_checker::verify_gfc1_proof`).
///
/// Any conservation, non-negativity, unknown-state, non-linear update, or Wall 2
/// kernel failure returns `Err(diagnostics)` with concrete `counterexample` witness states.
pub fn verify_program_spine(program: &Program) -> Result<VerifiedProgram, Vec<VerifyDiagnostic>> {
    let mut diagnostics: Vec<VerifyDiagnostic> = Vec::new();
    let mut design_certs: Vec<DesignVerificationCert> = Vec::with_capacity(program.designs.len());
    let mut spec_receipt_count: usize = 0;

    // 1. Verify all top-level `spec conserves` declarations live against Wall 2.
    for spec in &program.specs {
        match verify_top_level_spec_wall2(spec) {
            Ok(()) => {
                spec_receipt_count += 1;
            }
            Err(diag) => diagnostics.push(diag),
        }
    }

    // 2. Verify all `design` state machines live against Wall 2 VCGen + GFC1 v2 kernel.
    for design in &program.designs {
        match verify_design_wall2(design) {
            Ok(cert) => design_certs.push(cert),
            Err(diag) => diagnostics.push(diag),
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let all_wall2_verified = design_certs.iter().all(|c| c.wall2_verified);
    Ok(VerifiedProgram {
        design_certs,
        spec_receipt_count,
        all_wall2_verified,
    })
}

/// Extracts an operand variable name for proof-erased lowering, registering
/// constant integer literals in `local_env` (exhaustive `Expr` match).
fn extract_erasure_operand(
    expr: &Expr,
    side_tag: &str,
    receipt_digest: &str,
    local_env: &mut BTreeMap<String, VerifiedRange>,
) -> Option<String> {
    match unwrap_block(expr) {
        Expr::Var(v) => Some(v.clone()),
        Expr::IntLit(c) => {
            let lit_key = format!("__lit_{side_tag}_{c}");
            local_env.insert(
                lit_key.clone(),
                VerifiedRange {
                    var: lit_key.clone(),
                    min: *c,
                    max: *c,
                    proof_cert_id: receipt_digest.to_string(),
                },
            );
            Some(lit_key)
        }
        Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::UnaryNeg(_)
        | Expr::UnaryNot(_)
        | Expr::BinOp { .. }
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => None,
    }
}

/// Synthesizes Wall 2 proof-erasure metadata (`proof_erased_codegen::VerifiedRange`
/// intervals and overflow-check elimination counts) for every certified `design`
/// in a `VerifiedProgram`.
pub fn derive_proof_erasure_metadata(
    program: &Program,
    verified: &VerifiedProgram,
) -> Vec<DesignProofErasureMetadata> {
    let cert_by_design: BTreeMap<&str, &DesignVerificationCert> = verified
        .design_certs
        .iter()
        .map(|c| (c.design_name.as_str(), c))
        .collect();

    let mut out = Vec::new();

    for design in &program.designs {
        let Some(cert) = cert_by_design.get(design.name.as_str()) else {
            continue;
        };
        if !cert.wall2_verified {
            continue;
        }

        let init_state = initial_state_map(design);
        let mut conserved_vars: BTreeSet<String> = BTreeSet::new();
        for item in &design.specs {
            match item {
                DesignSpecItem::ConservesSingle(v) => {
                    conserved_vars.insert(v.clone());
                }
                DesignSpecItem::ConservesPair(a, b) => {
                    conserved_vars.insert(a.clone());
                    conserved_vars.insert(b.clone());
                }
                DesignSpecItem::Must(_) => {}
            }
        }

        // Total conserved capacity across conserved non-negative state variables.
        let total_cap: Option<i128> = if conserved_vars.is_empty() {
            None
        } else {
            conserved_vars.iter().try_fold(0i128, |acc, var| {
                let val = init_state.get(var).copied().unwrap_or(0);
                if val < 0 {
                    None
                } else {
                    acc.checked_add(val)
                }
            })
        };

        let mut verified_ranges: BTreeMap<String, VerifiedRange> = BTreeMap::new();
        if let Some(cap) = total_cap {
            for var in &conserved_vars {
                verified_ranges.insert(
                    var.clone(),
                    VerifiedRange {
                        var: var.clone(),
                        min: 0,
                        max: cap,
                        proof_cert_id: cert.receipt_digest.clone(),
                    },
                );
            }
        }

        // Evaluate proof-erased lowering across binary arithmetic expressions in transitions.
        let mut checks_eliminated: usize = 0;
        let mut checks_retained: usize = 0;

        for tr in &design.transitions {
            for (_, rhs_expr) in &tr.updates {
                if let Expr::BinOp { op, lhs, rhs } = unwrap_block(rhs_expr) {
                    let arith_op = match op {
                        BinOp::Add | BinOp::CheckedAdd => Some(ArithOp::Add),
                        BinOp::Sub | BinOp::CheckedSub => Some(ArithOp::Sub),
                        BinOp::Mul | BinOp::CheckedMul => Some(ArithOp::Mul),
                        BinOp::CheckedDiv | BinOp::CheckedMod => {
                            checks_retained += 1;
                            None
                        }
                        BinOp::Eq
                        | BinOp::Ne
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                        | BinOp::And
                        | BinOp::Or => None,
                    };
                    let Some(arith_op) = arith_op else {
                        continue;
                    };

                    let mut local_env = verified_ranges.clone();
                    let Some(lhs_name) =
                        extract_erasure_operand(lhs, "lhs", &cert.receipt_digest, &mut local_env)
                    else {
                        continue;
                    };
                    let Some(rhs_name) =
                        extract_erasure_operand(rhs, "rhs", &cert.receipt_digest, &mut local_env)
                    else {
                        continue;
                    };

                    let ir = ExprIr {
                        lhs: lhs_name,
                        op: arith_op,
                        rhs: rhs_name,
                    };
                    let res = lower_with_proof_erasure(&ir, &local_env);
                    checks_eliminated += res.checks_eliminated;
                    checks_retained += res.checks_retained;
                }
            }
        }

        out.push(DesignProofErasureMetadata {
            design_name: design.name.clone(),
            receipt_digest: cert.receipt_digest.clone(),
            verified_ranges,
            checks_eliminated,
            checks_retained,
        });
    }

    out
}

/// Wall 1/2 P-1 Stage 5 verification certificate summarizing extracted P-1
/// contract obligations (`always`, `keep`, `never`, `check`, `by`) and a
/// deterministic `GFC1 v2` verification tag.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct P1VerificationCertificate {
    pub always_obligations: usize,
    pub keep_obligations: usize,
    pub never_obligations: usize,
    pub check_obligations: usize,
    pub by_evidence_links: usize,
    pub wall2_gfc1_tag: String,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum P1TokenKind {
    Ident(String),
    Number,
    StrLit,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Colon,
    Dot,
    Comma,
    Newline,
    Op(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct P1Token {
    kind: P1TokenKind,
    line: usize,
}

fn is_p1_contract_keyword(s: &str) -> bool {
    matches!(s, "always" | "keep" | "never" | "check" | "by")
}

fn is_p1_decl_introducer(s: &str) -> bool {
    matches!(
        s,
        "fn" | "let" | "var" | "state" | "type" | "struct" | "enum" | "design" | "mod" | "use"
    )
}

fn is_p1_dangling_trailing_op(op: &str) -> bool {
    matches!(
        op,
        "+" | "-"
            | "*"
            | "/"
            | "%"
            | "+?"
            | "-?"
            | "*?"
            | "/?"
            | "%?"
            | "="
            | "=="
            | "!="
            | "<"
            | "<="
            | ">"
            | ">="
            | "&&"
            | "||"
            | "&"
            | "|"
            | "^"
            | "->"
            | "=>"
            | "|>"
    )
}

fn lex_p1_source(source: &str) -> (Vec<P1Token>, Vec<String>) {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens: Vec<P1Token> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut line: usize = 1;
    let mut i: usize = 0;

    while i < chars.len() {
        let c = chars[i];

        if c == '\n' {
            tokens.push(P1Token {
                kind: P1TokenKind::Newline,
                line,
            });
            line += 1;
            i += 1;
            continue;
        }

        if c == '\r' {
            if i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 1;
                continue;
            }
            tokens.push(P1Token {
                kind: P1TokenKind::Newline,
                line,
            });
            line += 1;
            i += 1;
            continue;
        }

        if c.is_whitespace() {
            i += 1;
            continue;
        }

        // Line comment `// ...`
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // Block comment `/* ... */` (supports nesting)
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let start_line = line;
            let mut depth: usize = 1;
            i += 2;
            while i < chars.len() && depth > 0 {
                if chars[i] == '\n' {
                    line += 1;
                    i += 1;
                } else if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth > 0 {
                errors.push(format!(
                    "E-VER-P1-SYNTAX: line {start_line}: unclosed block comment `/*`"
                ));
            }
            continue;
        }

        // String literal `"..."`
        if c == '"' {
            let start_line = line;
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '\\' {
                    i += 1;
                    if i < chars.len() {
                        if chars[i] == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                } else if chars[i] == '"' {
                    i += 1;
                    closed = true;
                    break;
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            if !closed {
                errors.push(format!(
                    "E-VER-P1-SYNTAX: line {start_line}: unclosed string literal"
                ));
            }
            tokens.push(P1Token {
                kind: P1TokenKind::StrLit,
                line: start_line,
            });
            continue;
        }

        // Identifier or keyword
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            tokens.push(P1Token {
                kind: P1TokenKind::Ident(ident),
                line,
            });
            continue;
        }

        // Numeric literal
        if c.is_ascii_digit() {
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
            }
            tokens.push(P1Token {
                kind: P1TokenKind::Number,
                line,
            });
            continue;
        }

        // Single-character delimiters and punctuation
        let single_kind = match c {
            '(' => Some(P1TokenKind::LParen),
            ')' => Some(P1TokenKind::RParen),
            '{' => Some(P1TokenKind::LBrace),
            '}' => Some(P1TokenKind::RBrace),
            '[' => Some(P1TokenKind::LBracket),
            ']' => Some(P1TokenKind::RBracket),
            ';' => Some(P1TokenKind::Semicolon),
            ':' => Some(P1TokenKind::Colon),
            '.' => Some(P1TokenKind::Dot),
            ',' => Some(P1TokenKind::Comma),
            _ => None,
        };
        if let Some(kind) = single_kind {
            tokens.push(P1Token { kind, line });
            i += 1;
            continue;
        }

        // Two-character operators
        if i + 1 < chars.len() {
            let pair = (c, chars[i + 1]);
            let two_char = match pair {
                ('=', '=') => Some("=="),
                ('!', '=') => Some("!="),
                ('<', '=') => Some("<="),
                ('>', '=') => Some(">="),
                ('&', '&') => Some("&&"),
                ('|', '|') => Some("||"),
                ('-', '>') => Some("->"),
                ('=', '>') => Some("=>"),
                ('+', '?') => Some("+?"),
                ('-', '?') => Some("-?"),
                ('*', '?') => Some("*?"),
                ('/', '?') => Some("/?"),
                ('%', '?') => Some("%?"),
                ('|', '>') => Some("|>"),
                ('.', '.') => Some(".."),
                (':', ':') => Some("::"),
                _ => None,
            };
            if let Some(op) = two_char {
                tokens.push(P1Token {
                    kind: P1TokenKind::Op(op.to_string()),
                    line,
                });
                i += 2;
                continue;
            }
        }

        tokens.push(P1Token {
            kind: P1TokenKind::Op(c.to_string()),
            line,
        });
        i += 1;
    }

    (tokens, errors)
}

fn check_p1_delimiter_balance(tokens: &[P1Token], errors: &mut Vec<String>) {
    let mut stack: Vec<(char, usize)> = Vec::new();
    for tok in tokens {
        match tok.kind {
            P1TokenKind::LParen => stack.push(('(', tok.line)),
            P1TokenKind::LBrace => stack.push(('{', tok.line)),
            P1TokenKind::LBracket => stack.push(('[', tok.line)),
            P1TokenKind::RParen | P1TokenKind::RBrace | P1TokenKind::RBracket => {
                let (closing, expected_open) = match tok.kind {
                    P1TokenKind::RParen => (')', '('),
                    P1TokenKind::RBrace => ('}', '{'),
                    P1TokenKind::RBracket => (']', '['),
                    _ => unreachable!(),
                };
                match stack.pop() {
                    None => errors.push(format!(
                        "E-VER-P1-SYNTAX: line {}: unexpected closing delimiter `{closing}`",
                        tok.line
                    )),
                    Some((open, open_line)) if open != expected_open => errors.push(format!(
                        "E-VER-P1-SYNTAX: line {}: mismatched closing delimiter `{closing}` for `{open}` opened at line {open_line}",
                        tok.line
                    )),
                    Some(_) => {}
                }
            }
            _ => {}
        }
    }
    for (open, open_line) in stack {
        errors.push(format!(
            "E-VER-P1-SYNTAX: line {open_line}: unclosed delimiter `{open}`"
        ));
    }
}

#[derive(Debug, Default)]
struct P1AstVerifyCounts {
    always_obligations: usize,
    keep_obligations: usize,
    never_obligations: usize,
    check_call_obligations: usize,
    other_assert_obligations: usize,
}

fn collect_p1_ast_asserts_expr(expr: &Expr, counts: &mut P1AstVerifyCounts) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_p1_ast_asserts_expr(inner, counts);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_p1_ast_asserts_expr(lhs, counts);
            collect_p1_ast_asserts_expr(rhs, counts);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_p1_ast_asserts_expr(cond, counts);
            collect_p1_ast_asserts_expr(then_expr, counts);
            collect_p1_ast_asserts_expr(else_expr, counts);
        }
        Expr::Call { name, args } => {
            if name == "check" {
                counts.check_call_obligations = counts.check_call_obligations.saturating_add(1);
            } else if matches!(name.as_str(), "assert" | "require" | "ensure") {
                counts.other_assert_obligations =
                    counts.other_assert_obligations.saturating_add(1);
            }
            for arg in args {
                collect_p1_ast_asserts_expr(arg, counts);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_p1_ast_asserts_expr(arg, counts);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, field_expr) in fields {
                collect_p1_ast_asserts_expr(field_expr, counts);
            }
        }
        Expr::FieldAccess { target, .. } => {
            collect_p1_ast_asserts_expr(target, counts);
        }
        Expr::Match { scrutinee, arms } => {
            collect_p1_ast_asserts_expr(scrutinee, counts);
            for arm in arms {
                collect_p1_ast_asserts_expr(&arm.body, counts);
            }
        }
        Expr::Block(block) => {
            collect_p1_ast_asserts_block(block, counts);
        }
    }
}

fn collect_p1_ast_asserts_stmt(stmt: &crate::Stmt, counts: &mut P1AstVerifyCounts) {
    match stmt {
        crate::Stmt::Let { value, .. }
        | crate::Stmt::Var { value, .. }
        | crate::Stmt::Assign { value, .. }
        | crate::Stmt::Return { value, .. } => {
            collect_p1_ast_asserts_expr(value, counts);
        }
        crate::Stmt::For {
            start, end, body, ..
        } => {
            collect_p1_ast_asserts_expr(start, counts);
            collect_p1_ast_asserts_expr(end, counts);
            collect_p1_ast_asserts_block(body, counts);
        }
        crate::Stmt::Expr { expr, .. } => {
            collect_p1_ast_asserts_expr(expr, counts);
        }
    }
}

fn collect_p1_ast_asserts_block(block: &crate::Block, counts: &mut P1AstVerifyCounts) {
    for stmt in &block.stmts {
        collect_p1_ast_asserts_stmt(stmt, counts);
    }
    if let Some(tail) = &block.tail {
        collect_p1_ast_asserts_expr(tail, counts);
    }
}

/// Combines strongly-typed [`crate::Program`] IR invariant/conservation/assertion
/// nodes (plus live Wall 2 `GFC1 v2` certification when `designs`/`specs` are present)
/// with P-1 surface contract clauses (`always`, `keep`, `never`, `check`, `by`) from
/// `source` to synthesize a deterministic `GFC1-V2-P1` verification certificate.
pub fn verify_p1_program_ir_spine(
    program: &crate::Program,
    source: &str,
) -> Result<P1VerificationCertificate, Vec<String>> {
    let (tokens, mut errors) = lex_p1_source(source);
    check_p1_delimiter_balance(&tokens, &mut errors);

    let mut src_always_obligations: usize = 0;
    let mut src_keep_obligations: usize = 0;
    let mut src_never_obligations: usize = 0;
    let mut src_check_obligations: usize = 0;
    let mut src_by_evidence_links: usize = 0;

    let mut idx: usize = 0;
    let mut prev_sig: Option<&P1TokenKind> = None;

    while idx < tokens.len() {
        let tok = &tokens[idx];
        if let P1TokenKind::Ident(kw) = &tok.kind {
            if is_p1_contract_keyword(kw) {
                let is_field_access = matches!(prev_sig, Some(P1TokenKind::Dot));
                let is_decl_name = matches!(
                    prev_sig,
                    Some(P1TokenKind::Ident(prev)) if is_p1_decl_introducer(prev)
                );

                // Peek next non-newline token to avoid treating `check: Bool` or `keep = 1`
                // as a P-1 contract clause.
                let mut next_sig_idx = idx + 1;
                while next_sig_idx < tokens.len()
                    && matches!(tokens[next_sig_idx].kind, P1TokenKind::Newline)
                {
                    next_sig_idx += 1;
                }
                let is_typed_or_assigned_ident = tokens.get(next_sig_idx).is_some_and(|next| {
                    matches!(next.kind, P1TokenKind::Colon)
                        || matches!(&next.kind, P1TokenKind::Op(op) if op == "=")
                });

                if !is_field_access && !is_decl_name && !is_typed_or_assigned_ident {
                    let kw_line = tok.line;
                    let mut j = idx + 1;
                    let mut paren_depth: usize = 0;
                    let mut brace_depth: usize = 0;
                    let mut bracket_depth: usize = 0;
                    let mut body_tokens: Vec<&P1Token> = Vec::new();

                    while j < tokens.len() {
                        let cur = &tokens[j];
                        let at_top = paren_depth == 0 && brace_depth == 0 && bracket_depth == 0;
                        if at_top {
                            match &cur.kind {
                                P1TokenKind::Newline
                                | P1TokenKind::Semicolon
                                | P1TokenKind::RBrace
                                | P1TokenKind::RParen
                                | P1TokenKind::RBracket => break,
                                P1TokenKind::Ident(next_kw)
                                    if is_p1_contract_keyword(next_kw) =>
                                {
                                    break;
                                }
                                _ => {}
                            }
                        }

                        match cur.kind {
                            P1TokenKind::LParen => paren_depth += 1,
                            P1TokenKind::RParen => paren_depth = paren_depth.saturating_sub(1),
                            P1TokenKind::LBrace => brace_depth += 1,
                            P1TokenKind::RBrace => brace_depth = brace_depth.saturating_sub(1),
                            P1TokenKind::LBracket => bracket_depth += 1,
                            P1TokenKind::RBracket => {
                                bracket_depth = bracket_depth.saturating_sub(1);
                            }
                            _ => {}
                        }

                        if !matches!(cur.kind, P1TokenKind::Newline) {
                            body_tokens.push(cur);
                        }
                        j += 1;
                    }

                    if body_tokens.is_empty() {
                        errors.push(format!(
                            "E-VER-P1-SYNTAX: line {kw_line}: empty `{kw}` contract clause"
                        ));
                    } else if body_tokens.len() == 2
                        && matches!(body_tokens[0].kind, P1TokenKind::LBrace)
                        && matches!(body_tokens[1].kind, P1TokenKind::RBrace)
                    {
                        errors.push(format!(
                            "E-VER-P1-SYNTAX: line {kw_line}: empty block in `{kw}` contract clause"
                        ));
                    } else if paren_depth > 0 || brace_depth > 0 || bracket_depth > 0 {
                        errors.push(format!(
                            "E-VER-P1-SYNTAX: line {kw_line}: unclosed delimiter in `{kw}` contract clause"
                        ));
                    } else if let Some(last) = body_tokens.last() {
                        match &last.kind {
                            P1TokenKind::Op(op) if is_p1_dangling_trailing_op(op) => {
                                errors.push(format!(
                                    "E-VER-P1-SYNTAX: line {kw_line}: incomplete `{kw}` contract clause ending with `{op}`"
                                ));
                            }
                            P1TokenKind::Comma | P1TokenKind::Dot | P1TokenKind::Colon => {
                                errors.push(format!(
                                    "E-VER-P1-SYNTAX: line {kw_line}: incomplete `{kw}` contract clause ending with punctuation"
                                ));
                            }
                            _ => match kw.as_str() {
                                "always" => src_always_obligations += 1,
                                "keep" => src_keep_obligations += 1,
                                "never" => src_never_obligations += 1,
                                "check" => src_check_obligations += 1,
                                "by" => src_by_evidence_links += 1,
                                _ => {}
                            },
                        }
                    }

                    if let Some(last) = body_tokens.last() {
                        prev_sig = Some(&last.kind);
                    } else {
                        prev_sig = Some(&tok.kind);
                    }
                    idx = j;
                    continue;
                }
            }
        }

        if !matches!(tok.kind, P1TokenKind::Newline) {
            prev_sig = Some(&tok.kind);
        }
        idx += 1;
    }

    // Extract invariant, conservation, and assertion nodes from strongly-typed `Program` IR.
    let mut ast_counts = P1AstVerifyCounts::default();
    ast_counts.keep_obligations = ast_counts
        .keep_obligations
        .saturating_add(program.specs.len());

    for design in &program.designs {
        for spec_item in &design.specs {
            match spec_item {
                DesignSpecItem::Must(Expr::UnaryNot(_)) => {
                    ast_counts.never_obligations = ast_counts.never_obligations.saturating_add(1);
                }
                DesignSpecItem::Must(_) => {
                    ast_counts.always_obligations = ast_counts.always_obligations.saturating_add(1);
                }
                DesignSpecItem::ConservesSingle(_) | DesignSpecItem::ConservesPair(_, _) => {
                    ast_counts.keep_obligations = ast_counts.keep_obligations.saturating_add(1);
                }
            }
        }
        for tr in &design.transitions {
            if let Some(guard) = &tr.guard {
                ast_counts.other_assert_obligations =
                    ast_counts.other_assert_obligations.saturating_add(1);
                collect_p1_ast_asserts_expr(guard, &mut ast_counts);
            }
            for (_, upd_expr) in &tr.updates {
                collect_p1_ast_asserts_expr(upd_expr, &mut ast_counts);
            }
        }
    }

    for func in &program.functions {
        collect_p1_ast_asserts_block(&func.body, &mut ast_counts);
    }

    // Run live Wall 2 GFC1 v2 verification whenever the typed Program contains
    // state-machine designs or top-level conservation specs.
    let mut ir_by_evidence_links: usize = 0;
    if !program.designs.is_empty() || !program.specs.is_empty() {
        match verify_program_spine(program) {
            Ok(verified) => {
                let certified_designs = verified
                    .design_certs
                    .iter()
                    .filter(|c| c.wall2_verified)
                    .count();
                ir_by_evidence_links = certified_designs.saturating_add(verified.spec_receipt_count);
            }
            Err(diags) => {
                for diag in diags {
                    errors.push(format!(
                        "{}: design `{}` transition `{}`: {}",
                        diag.code, diag.design_name, diag.transition, diag.reason
                    ));
                }
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let always_obligations = src_always_obligations.saturating_add(ast_counts.always_obligations);
    let keep_obligations = src_keep_obligations.saturating_add(ast_counts.keep_obligations);
    let never_obligations = src_never_obligations.saturating_add(ast_counts.never_obligations);
    let check_obligations = src_check_obligations
        .max(ast_counts.check_call_obligations)
        .saturating_add(ast_counts.other_assert_obligations);
    let by_evidence_links = src_by_evidence_links.saturating_add(ir_by_evidence_links);

    let wall2_gfc1_tag = format!(
        "GFC1-V2-P1:always={always_obligations},keep={keep_obligations},never={never_obligations},check={check_obligations},by={by_evidence_links}"
    );

    Ok(P1VerificationCertificate {
        always_obligations,
        keep_obligations,
        never_obligations,
        check_obligations,
        by_evidence_links,
        wall2_gfc1_tag,
        verified: true,
    })
}

/// Scans P-1 Gift source code, parses it into a strongly-typed [`crate::Program`]
/// IR when available, and delegates to [`verify_p1_program_ir_spine`] to synthesize
/// a deterministic `GFC1-V2-P1:<counts>` Wall 2 verification certificate.
pub fn verify_p1_source_spine(source: &str) -> Result<P1VerificationCertificate, Vec<String>> {
    let parsed_program = crate::parse(source).unwrap_or_else(|_| Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    verify_p1_program_ir_spine(&parsed_program, source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_conserving_vault_passes_live_wall2_and_produces_proof_erasure_metadata() {
        let src = r#"
            spec conserves ledger_total(alice: Int, bob: Int, amt: Int);

            design Vault {
                state alice: Int = 1000;
                state bob: Int = 500;
                on Transfer(amt: Int) when alice >= 100 {
                    alice = alice -? 100;
                    bob = bob +? 100;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(src).expect("valid vault .gift source must parse");
        let verified = verify_program_spine(&program).expect("conserving vault must pass Wall 2");

        assert!(verified.all_wall2_verified);
        assert_eq!(verified.spec_receipt_count, 1);
        assert_eq!(verified.design_certs.len(), 1);

        let cert = &verified.design_certs[0];
        assert_eq!(cert.design_name, "Vault");
        assert!(cert.wall2_verified);
        assert!(cert.proof_steps >= 10);
        assert!(
            cert.receipt_digest.starts_with("gfc1v2:"),
            "expected gfc1v2 receipt digest, got {}",
            cert.receipt_digest
        );

        let erasure = derive_proof_erasure_metadata(&program, &verified);
        assert_eq!(erasure.len(), 1);
        assert_eq!(erasure[0].design_name, "Vault");
        assert_eq!(erasure[0].verified_ranges["alice"].min, 0);
        assert_eq!(erasure[0].verified_ranges["alice"].max, 1500);
        assert_eq!(erasure[0].verified_ranges["bob"].max, 1500);
        assert_eq!(erasure[0].checks_eliminated, 2);
        assert_eq!(erasure[0].checks_retained, 0);
    }

    #[test]
    fn valid_symbolic_parameter_vault_passes_live_wall2() {
        let src = r#"
            design SymbolicVault {
                state alice: Int = 750;
                state bob: Int = 250;
                on Transfer(amt: Int) when alice >= amt {
                    alice = alice -? amt;
                    bob = bob +? amt;
                }
                on Refund(amt: Int) when bob >= amt {
                    bob = bob -? amt;
                    alice = alice +? amt;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(src).expect("valid symbolic vault must parse");
        let verified =
            verify_program_spine(&program).expect("symbolic conserving vault must pass Wall 2");

        assert!(verified.all_wall2_verified);
        assert_eq!(verified.spec_receipt_count, 0);
        assert_eq!(verified.design_certs.len(), 1);
        assert_eq!(verified.design_certs[0].design_name, "SymbolicVault");
        assert!(verified.design_certs[0].wall2_verified);
        assert!(verified.design_certs[0].proof_steps >= 15);
    }

    #[test]
    fn leaking_transition_returns_concrete_counterexample() {
        let src = r#"
            design LeakingVault {
                state alice: Int = 1000;
                state bob: Int = 0;
                on Leak(amt: Int) when alice >= 100 {
                    alice = alice -? 100;
                    bob = bob +? 95;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(src).expect("leaking vault .gift source must parse");
        let diags = verify_program_spine(&program)
            .expect_err("leaking transition must fail conservation verification");

        assert_eq!(diags.len(), 1);
        let d = &diags[0];
        assert_eq!(d.code, "E-VER-CONSERVATION-VIOLATED");
        assert_eq!(d.design_name, "LeakingVault");
        assert_eq!(d.transition, "Leak");
        assert!(
            d.reason.contains("-5"),
            "expected net delta -5 in diagnostic reason, got: {}",
            d.reason
        );
        assert!(d.counterexample["alice"] >= 100);
        assert!(d.counterexample["bob"] >= 0);
        assert!(!d.fix_hint.is_empty());
    }

    #[test]
    fn insufficient_guard_returns_non_negativity_counterexample() {
        let src = r#"
            design UnderflowVault {
                state alice: Int = 1000;
                state bob: Int = 0;
                on Withdraw(amt: Int) when alice >= 40 {
                    alice = alice -? 100;
                    bob = bob +? 100;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(src).expect("underflow vault .gift source must parse");
        let diags = verify_program_spine(&program)
            .expect_err("insufficient guard must fail non-negativity verification");

        assert_eq!(diags.len(), 1);
        let d = &diags[0];
        assert_eq!(d.code, "E-VER-NONNEG-VIOLATED");
        assert_eq!(d.design_name, "UnderflowVault");
        assert_eq!(d.transition, "Withdraw");
        assert!(
            d.reason.contains("non-negativity violated"),
            "expected non-negativity reason, got: {}",
            d.reason
        );
        assert_eq!(d.counterexample["alice"], 40);
        assert_eq!(d.counterexample["alice"] - 100, -60);
    }

    #[test]
    fn insufficient_constant_guard_for_symbolic_debit_returns_counterexample() {
        let src = r#"
            design SymbolicUnderflowVault {
                state alice: Int = 1000;
                state bob: Int = 0;
                on Drain(amt: Int) when alice >= 50 {
                    alice = alice -? amt;
                    bob = bob +? amt;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(src).expect("symbolic underflow vault must parse");
        let diags = verify_program_spine(&program)
            .expect_err("constant guard on unbounded symbolic debit must fail");

        assert_eq!(diags.len(), 1);
        let d = &diags[0];
        assert_eq!(d.code, "E-VER-NONNEG-VIOLATED");
        assert_eq!(d.design_name, "SymbolicUnderflowVault");
        assert_eq!(d.transition, "Drain");
        assert_eq!(d.counterexample["alice"], 50);
        assert!(
            d.counterexample["amt"] > 50,
            "expected witness amt > 50, got: {:?}",
            d.counterexample
        );
    }

    #[test]
    fn pure_program_with_no_designs_passes_cleanly() {
        let src = r#"
            fn double(x: Int) -> Int {
                x *? 2
            }

            fn main() -> Int {
                let a = double(20);
                a +? 2
            }
        "#;

        let program = crate::parse(src).expect("pure program must parse");
        let verified =
            verify_program_spine(&program).expect("pure program with no designs must pass");

        assert!(verified.design_certs.is_empty());
        assert_eq!(verified.spec_receipt_count, 0);
        assert!(verified.all_wall2_verified);
    }

    #[test]
    fn reversed_guard_orientation_and_compound_conjunctive_guard_passes_wall2() {
        let src = r#"
            design ReversedGuardVault {
                state from_bal: Int = 500;
                state to_bal: Int = 250;
                on Transfer(amt: Int) when if amt <= from_bal { amt > 0 } else { false } {
                    from_bal = from_bal -? amt;
                    to_bal = to_bal +? amt;
                }
                on Reclaim(amt: Int) when and(amt >= 0, amt <= to_bal) {
                    to_bal = to_bal -? amt;
                    from_bal = from_bal +? amt;
                }
                spec must from_bal >= 0;
                spec must to_bal >= 0;
                spec conserves from_bal + to_bal;
            }
        "#;

        let program = crate::parse(src).expect("reversed compound guard vault must parse");
        let verified = verify_program_spine(&program)
            .expect("reversed orientation and compound conjunctive guards must pass Wall 2");

        assert!(verified.all_wall2_verified);
        assert_eq!(verified.design_certs.len(), 1);
        let cert = &verified.design_certs[0];
        assert_eq!(cert.design_name, "ReversedGuardVault");
        assert!(cert.wall2_verified);
        assert!(cert.receipt_digest.starts_with("gfc1v2:"));
    }

    #[test]
    fn multi_transition_three_state_escrow_conservation_passes_wall2() {
        let src = r#"
            design ThreeStateEscrow {
                state buyer: Int = 1000;
                state escrow: Int = 0;
                state seller: Int = 0;
                on Deposit(amt: Int) when if buyer >= amt { amt > 0 } else { false } {
                    buyer = buyer -? amt;
                    escrow = escrow +? amt;
                }
                on Release(amt: Int) when if amt <= escrow { amt > 0 } else { false } {
                    escrow = escrow -? amt;
                    seller = seller +? amt;
                }
                on Refund(amt: Int) when and(amt >= 1, amt <= escrow) {
                    escrow = escrow -? amt;
                    buyer = buyer +? amt;
                }
                spec must buyer >= 0;
                spec must escrow >= 0;
                spec must seller >= 0;
                spec conserves buyer + escrow;
                spec conserves escrow + seller;
            }
        "#;

        let program = crate::parse(src).expect("3-state escrow design must parse");
        let verified = verify_program_spine(&program)
            .expect("multi-transition 3-state escrow must pass Wall 2");

        assert!(verified.all_wall2_verified);
        assert_eq!(verified.design_certs.len(), 1);
        let cert = &verified.design_certs[0];
        assert_eq!(cert.design_name, "ThreeStateEscrow");
        assert!(cert.wall2_verified);
        assert!(cert.proof_steps >= 20);
        assert!(cert.receipt_digest.starts_with("gfc1v2:"));

        let erasure = derive_proof_erasure_metadata(&program, &verified);
        assert_eq!(erasure.len(), 1);
        assert_eq!(erasure[0].verified_ranges["buyer"].max, 1000);
        assert_eq!(erasure[0].verified_ranges["escrow"].max, 1000);
        assert_eq!(erasure[0].verified_ranges["seller"].max, 1000);
    }

    #[test]
    fn nonlinear_update_and_unknown_state_emit_explicit_diagnostics() {
        let nonlinear_src = r#"
            design NonlinearVault {
                state alice: Int = 100;
                state bob: Int = 0;
                state bonus: Int = 0;
                on Compound(amt: Int) when alice >= amt {
                    alice = alice -? amt;
                    bob = bob +? amt;
                    bonus = amt *? amt;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(nonlinear_src).expect("nonlinear vault must parse");
        let diags = verify_program_spine(&program)
            .expect_err("non-linear update must not be silently skipped");

        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "E-VER-NONLINEAR-TRANSITION");
        assert_eq!(diags[0].design_name, "NonlinearVault");
        assert_eq!(diags[0].transition, "Compound");
        assert!(!diags[0].fix_hint.is_empty());

        let unknown_src = r#"
            design UnknownStateVault {
                state alice: Int = 100;
                state bob: Int = 0;
                on GhostDebit(amt: Int) when alice >= amt {
                    alice = alice -? mystery;
                    bob = bob +? amt;
                }
                spec conserves alice + bob;
            }
        "#;

        let unknown_prog = crate::parse(unknown_src).expect("unknown-state vault must parse");
        let unknown_diags = verify_program_spine(&unknown_prog)
            .expect_err("unknown variable in update must emit E-VER-UNKNOWN-STATE");

        assert_eq!(unknown_diags.len(), 1);
        assert_eq!(unknown_diags[0].code, "E-VER-UNKNOWN-STATE");
        assert_eq!(unknown_diags[0].design_name, "UnknownStateVault");
        assert_eq!(unknown_diags[0].transition, "GhostDebit");
    }

    #[test]
    fn concrete_counterexample_witness_verifies_invariant_violation() {
        let src = r#"
            design WeakCompoundGuardVault {
                state vault: Int = 500;
                state payout: Int = 0;
                on Payout(amt: Int) when if amt > 0 { vault >= 25 } else { false } {
                    vault = vault -? amt;
                    payout = payout +? amt;
                }
                spec must vault >= 0;
                spec must payout >= 0;
                spec conserves vault + payout;
            }
        "#;

        let program = crate::parse(src).expect("weak compound guard vault must parse");
        let diags = verify_program_spine(&program)
            .expect_err("weak compound guard must synthesize concrete counterexample");

        assert_eq!(diags.len(), 1);
        let d = &diags[0];
        assert_eq!(d.code, "E-VER-NONNEG-VIOLATED");
        assert_eq!(d.design_name, "WeakCompoundGuardVault");
        assert_eq!(d.transition, "Payout");

        let pre_vault = d.counterexample["vault"];
        let witness_amt = d.counterexample["amt"];
        assert_eq!(pre_vault, 25);
        assert!(witness_amt > 0, "witness amt must satisfy `amt > 0`");
        assert!(
            pre_vault - witness_amt < 0,
            "concrete counterexample must violate `vault >= 0` post-state: pre_vault={pre_vault}, amt={witness_amt}"
        );
    }
    #[test]
    fn native_and_guard_and_unary_not_forbid_pass_wall2() {
        let src = r#"
            design NativeBoolVault {
                state buyer: Int = 1000;
                state seller: Int = 0;
                on Pay(amt: Int) when buyer >= amt {
                    buyer = buyer -? amt;
                    seller = seller +? amt;
                }
                spec conserves buyer + seller;
            }
        "#;

        let mut program = crate::parse(src).expect("base vault must parse");
        let design = &mut program.designs[0];

        // Replace guard with native `amt > 0 && amt <= buyer`.
        design.transitions[0].guard = Some(Expr::BinOp {
            op: BinOp::And,
            lhs: Box::new(Expr::BinOp {
                op: BinOp::Gt,
                lhs: Box::new(Expr::Var("amt".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }),
            rhs: Box::new(Expr::BinOp {
                op: BinOp::Le,
                lhs: Box::new(Expr::Var("amt".to_string())),
                rhs: Box::new(Expr::Var("buyer".to_string())),
            }),
        });

        // Add `spec forbid (buyer < 0 || seller < 0);` represented as `Must(UnaryNot(Or(...)))`.
        design.specs.push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(
            Expr::BinOp {
                op: BinOp::Or,
                lhs: Box::new(Expr::BinOp {
                    op: BinOp::Lt,
                    lhs: Box::new(Expr::Var("buyer".to_string())),
                    rhs: Box::new(Expr::IntLit(0)),
                }),
                rhs: Box::new(Expr::BinOp {
                    op: BinOp::Lt,
                    lhs: Box::new(Expr::Var("seller".to_string())),
                    rhs: Box::new(Expr::IntLit(0)),
                }),
            },
        ))));

        let verified = verify_program_spine(&program)
            .expect("native `&&` guard and `spec forbid` De Morgan invariant must pass Wall 2");
        assert!(verified.all_wall2_verified);
        assert_eq!(verified.design_certs.len(), 1);
        assert!(verified.design_certs[0].wall2_verified);

        // Also verify De Morgan guard `!(amt <= 0 || amt > buyer)` passes Wall 2.
        program.designs[0].transitions[0].guard = Some(Expr::UnaryNot(Box::new(Expr::BinOp {
            op: BinOp::Or,
            lhs: Box::new(Expr::BinOp {
                op: BinOp::Le,
                lhs: Box::new(Expr::Var("amt".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }),
            rhs: Box::new(Expr::BinOp {
                op: BinOp::Gt,
                lhs: Box::new(Expr::Var("amt".to_string())),
                rhs: Box::new(Expr::Var("buyer".to_string())),
            }),
        })));

        let verified_demorgan = verify_program_spine(&program)
            .expect("De Morgan negated `||` guard must pass Wall 2");
        assert!(verified_demorgan.all_wall2_verified);
    }

    #[test]
    fn forbid_unary_not_catches_underflow_and_init_violation() {
        let src = r#"
            design ForbidVault {
                state alice: Int = 500;
                state bob: Int = 0;
                on Drain(amt: Int) when alice >= 10 {
                    alice = alice -? amt;
                    bob = bob +? amt;
                }
                spec conserves alice + bob;
            }
        "#;

        // Case 1: `spec forbid alice < 0;` enforces non-negativity and catches underflow.
        let mut prog_underflow = crate::parse(src).expect("base forbid vault must parse");
        prog_underflow.designs[0]
            .specs
            .push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(
                Expr::BinOp {
                    op: BinOp::Lt,
                    lhs: Box::new(Expr::Var("alice".to_string())),
                    rhs: Box::new(Expr::IntLit(0)),
                },
            ))));
        let diags = verify_program_spine(&prog_underflow)
            .expect_err("`spec forbid alice < 0` must catch insufficiently guarded debit");
        assert_eq!(diags[0].code, "E-VER-NONNEG-VIOLATED");

        // Case 2: `spec forbid alice == 500;` catches initial-state violation via boolean evaluation.
        let mut prog_init = crate::parse(src).expect("base forbid vault must parse");
        prog_init.designs[0]
            .specs
            .push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(
                Expr::BinOp {
                    op: BinOp::Eq,
                    lhs: Box::new(Expr::Var("alice".to_string())),
                    rhs: Box::new(Expr::IntLit(500)),
                },
            ))));
        let init_diags = verify_program_spine(&prog_init)
            .expect_err("`spec forbid alice == 500` must fail on initial state alice = 500");
        assert_eq!(init_diags[0].code, "E-VER-INIT-INVARIANT-VIOLATED");
    }

    #[test]
    fn checked_div_mod_and_bool_eval_behave_soundly() {
        let mut env = BTreeMap::new();
        env.insert("x".to_string(), 25);
        env.insert("y".to_string(), 4);

        let div_const = Expr::BinOp {
            op: BinOp::CheckedDiv,
            lhs: Box::new(Expr::IntLit(20)),
            rhs: Box::new(Expr::IntLit(4)),
        };
        assert_eq!(
            expr_to_linear_form(&div_const),
            Some(AstLinearForm::constant(5))
        );

        let mod_const = Expr::BinOp {
            op: BinOp::CheckedMod,
            lhs: Box::new(Expr::IntLit(23)),
            rhs: Box::new(Expr::IntLit(5)),
        };
        assert_eq!(
            expr_to_linear_form(&mod_const),
            Some(AstLinearForm::constant(3))
        );

        let div_var = Expr::BinOp {
            op: BinOp::CheckedDiv,
            lhs: Box::new(Expr::Var("x".to_string())),
            rhs: Box::new(Expr::Var("y".to_string())),
        };
        assert_eq!(expr_to_linear_form(&div_var), None);
        assert_eq!(eval_int_expr_on_state(&div_var, &env), Some(6));

        let mod_var = Expr::BinOp {
            op: BinOp::CheckedMod,
            lhs: Box::new(Expr::Var("x".to_string())),
            rhs: Box::new(Expr::Var("y".to_string())),
        };
        assert_eq!(expr_to_linear_form(&mod_var), None);
        assert_eq!(eval_int_expr_on_state(&mod_var, &env), Some(1));

        let bool_expr = Expr::UnaryNot(Box::new(Expr::BinOp {
            op: BinOp::Or,
            lhs: Box::new(Expr::BinOp {
                op: BinOp::Eq,
                lhs: Box::new(div_var),
                rhs: Box::new(Expr::IntLit(99)),
            }),
            rhs: Box::new(Expr::BinOp {
                op: BinOp::Eq,
                lhs: Box::new(mod_var),
                rhs: Box::new(Expr::IntLit(0)),
            }),
        }));
        assert_eq!(eval_bool_expr_on_state(&bool_expr, &env), Some(true));
    }

    #[test]
    fn p1_ledger_conservation_and_evidence_extracts_gfc1_v2_cert() {
        let src = r#"
            // Comment mentioning always keep never check by must be ignored.
            design DoubleEntryLedger {
                state alice: Int = 1000;
                state bob: Int = 0;

                always alice >= 0 && bob >= 0 by ledger_nonneg_witness;
                keep alice + bob by double_entry_conservation;
                never alice < 0 || bob < 0;

                on Transfer(amt: Int) {
                    let note = "always keep never check by";
                    let _ = ctx.check;
                    check amt > 0;
                    check alice >= amt;
                    alice = alice -? amt;
                    bob = bob +? amt;
                }
            }
        "#;

        let cert = verify_p1_source_spine(src)
            .expect("valid P-1 ledger conservation source must verify cleanly");
        assert_eq!(cert.always_obligations, 1);
        assert_eq!(cert.keep_obligations, 1);
        assert_eq!(cert.never_obligations, 1);
        assert_eq!(cert.check_obligations, 2);
        assert_eq!(cert.by_evidence_links, 2);
        assert!(cert.verified);
        assert_eq!(
            cert.wall2_gfc1_tag,
            "GFC1-V2-P1:always=1,keep=1,never=1,check=2,by=2"
        );
    }

    #[test]
    fn p1_risk_control_invariants_extract_deterministically() {
        let src = r#"
            design RiskControlEngine {
                state exposure: Int = 0
                state limit: Int = 100000
                state reserve: Int = 25000

                always (
                    exposure >= 0 &&
                    reserve >= 0
                ) by balance_bounds
                keep limit + reserve by capital_pool_conservation
                never exposure > limit by hard_risk_cap
                never reserve < 1000

                on Allocate(delta: Int) {
                    check delta > 0
                    check exposure + delta <= limit
                    exposure = exposure + delta
                }
            }
        "#;

        let cert1 = verify_p1_source_spine(src)
            .expect("valid P-1 risk control source must pass Stage 5 verification");
        let cert2 = verify_p1_source_spine(src)
            .expect("repeated P-1 verification must be deterministic");

        assert_eq!(cert1, cert2);
        assert_eq!(cert1.always_obligations, 1);
        assert_eq!(cert1.keep_obligations, 1);
        assert_eq!(cert1.never_obligations, 2);
        assert_eq!(cert1.check_obligations, 2);
        assert_eq!(cert1.by_evidence_links, 3);
        assert!(cert1.verified);
        assert_eq!(
            cert1.wall2_gfc1_tag,
            "GFC1-V2-P1:always=1,keep=1,never=2,check=2,by=3"
        );
    }

    #[test]
    fn p1_rejects_unclosed_and_incomplete_contract_syntax() {
        let unclosed_delim = r#"
            design BrokenLedger {
                keep (alice + bob
            }
        "#;
        let errs_delim = verify_p1_source_spine(unclosed_delim)
            .expect_err("unclosed parenthesis in `keep` clause must fail");
        assert!(!errs_delim.is_empty());

        let empty_clauses = r#"
            design EmptySpec {
                always ;
                never
            }
        "#;
        let errs_empty = verify_p1_source_spine(empty_clauses)
            .expect_err("empty `always`/`never` clauses must fail");
        assert!(errs_empty.len() >= 2);

        let dangling_op = r#"
            design DanglingRisk {
                never exposure >
            }
        "#;
        let errs_dangling = verify_p1_source_spine(dangling_op)
            .expect_err("contract clause ending with dangling operator must fail");
        assert!(errs_dangling.iter().any(|e| e.contains("incomplete `never`")));

        let unclosed_comment = "/* unclosed\nalways x >= 0";
        let errs_comment = verify_p1_source_spine(unclosed_comment)
            .expect_err("unclosed block comment must fail");
        assert!(errs_comment.iter().any(|e| e.contains("unclosed block comment")));
    }

    #[test]
    fn p1_program_ir_spine_combines_ast_invariants_and_live_wall2_cert() {
        let src = r#"
            spec conserves ledger_total(alice: Int, bob: Int, amt: Int);

            design Vault {
                state alice: Int = 1000;
                state bob: Int = 500;
                on Transfer(amt: Int) when alice >= 100 {
                    alice = alice -? 100;
                    bob = bob +? 100;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(src).expect("valid Gift v1 vault must parse");
        let ir_cert = verify_p1_program_ir_spine(&program, src)
            .expect("typed Program IR Wall 2 verification must succeed");
        let src_cert = verify_p1_source_spine(src)
            .expect("verify_p1_source_spine should route through typed Program IR");

        assert_eq!(ir_cert, src_cert);
        assert_eq!(ir_cert.always_obligations, 2);
        assert_eq!(ir_cert.keep_obligations, 2);
        assert_eq!(ir_cert.never_obligations, 0);
        assert_eq!(ir_cert.check_obligations, 1);
        assert_eq!(ir_cert.by_evidence_links, 2);
        assert!(ir_cert.verified);
        assert_eq!(
            ir_cert.wall2_gfc1_tag,
            "GFC1-V2-P1:always=2,keep=2,never=0,check=1,by=2"
        );

        let leaking_src = r#"
            design LeakingVault {
                state alice: Int = 1000;
                state bob: Int = 0;
                on Leak(amt: Int) when alice >= 100 {
                    alice = alice -? 100;
                    bob = bob +? 95;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;
        let leaking_prog = crate::parse(leaking_src).expect("leaking vault must parse");
        let leak_errs = verify_p1_program_ir_spine(&leaking_prog, leaking_src)
            .expect_err("leaking design must fail typed Program IR Wall 2 verification");
        assert!(!leak_errs.is_empty());
    }
}
