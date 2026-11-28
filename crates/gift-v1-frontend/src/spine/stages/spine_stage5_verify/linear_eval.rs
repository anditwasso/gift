//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Canonical linear forms, state-map AST evaluation, and variable-scope validation.

use super::VerifyDiagnostic;
use crate::{BinOp, Expr};
use std::collections::{BTreeMap, BTreeSet};

const ERR_E_VER_UNKNOWN_STATE: &str = "E-VER-UNKNOWN-STATE";

/// Canonical linear form `constant + sum(coeff_i * var_i)` over AST expressions,
/// using checked `i128` arithmetic and deterministic `BTreeMap` ordering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct AstLinearForm {
    pub(super) coeffs: BTreeMap<String, i128>,
    pub(super) constant: i128,
}

impl AstLinearForm {
    pub(super) fn constant(c: i128) -> Self {
        Self {
            coeffs: BTreeMap::new(),
            constant: c,
        }
    }

    pub(super) fn var(name: String) -> Self {
        let mut coeffs = BTreeMap::new();
        coeffs.insert(name, 1);
        Self {
            coeffs,
            constant: 0,
        }
    }

    pub(super) fn checked_add(&self, other: &Self) -> Option<Self> {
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

    pub(super) fn checked_neg(&self) -> Option<Self> {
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

    pub(super) fn checked_sub(&self, other: &Self) -> Option<Self> {
        let neg = other.checked_neg()?;
        self.checked_add(&neg)
    }

    pub(super) fn checked_scale(&self, factor: i128) -> Option<Self> {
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
pub(super) fn unwrap_block(mut expr: &Expr) -> &Expr {
    while let Expr::Block(block) = expr {
        if block.stmts.is_empty()
            && let Some(tail) = block.tail.as_deref()
        {
            expr = tail;
            continue;
        }
        break;
    }
    expr
}

pub(super) fn is_bool_false(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::BoolLit(false))
}

pub(super) fn is_bool_true(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::BoolLit(true))
}

/// Collects all variable names referenced inside an expression using exhaustive
/// AST traversal (no wildcard `_ =>` skips).
pub(super) fn collect_expr_vars(expr: &Expr, out: &mut BTreeSet<String>) {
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
pub(super) fn expr_to_linear_form(expr: &Expr) -> Option<AstLinearForm> {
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
pub(super) fn negate_comparison_op(op: BinOp) -> Option<BinOp> {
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
pub(super) fn eval_int_expr_on_state(expr: &Expr, env: &BTreeMap<String, i128>) -> Option<i128> {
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
pub(super) fn eval_bool_expr_on_state(expr: &Expr, env: &BTreeMap<String, i128>) -> Option<bool> {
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
pub(super) fn validate_must_expr_vars(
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
                code: ERR_E_VER_UNKNOWN_STATE.to_string(),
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
pub(super) fn validate_guard_expr_vars(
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
                code: ERR_E_VER_UNKNOWN_STATE.to_string(),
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
