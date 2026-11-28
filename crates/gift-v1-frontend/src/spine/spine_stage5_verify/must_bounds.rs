//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Affine delta/bound primitives and `spec must` non-negativity bound extraction.

use super::VerifyDiagnostic;
use super::linear_eval::{
    AstLinearForm, expr_to_linear_form, is_bool_false, is_bool_true, negate_comparison_op,
    unwrap_block, validate_must_expr_vars,
};
use crate::{BinOp, Expr};
use std::collections::{BTreeMap, BTreeSet};

/// Affine delta `const_part + param_coeff * param` extracted from a transition update.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct AffineDelta {
    pub(super) const_part: i128,
    pub(super) param_coeff: i128,
}

impl AffineDelta {
    pub(super) fn eval(self, param_val: i128) -> Option<i128> {
        let scaled = self.param_coeff.checked_mul(param_val)?;
        self.const_part.checked_add(scaled)
    }
}

/// Affine lower bound `var >= const_part + param_coeff * param` extracted from a guard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct AffineLowerBound {
    pub(super) const_part: i128,
    pub(super) param_coeff: i128,
}

impl AffineLowerBound {
    pub(super) fn eval(self, param_val: i128) -> Option<i128> {
        let scaled = self.param_coeff.checked_mul(param_val)?;
        self.const_part.checked_add(scaled)
    }
}

/// Computes `ceil(num / den)` for `den > 0` using checked `i128` arithmetic.
pub(super) fn checked_div_ceil_pos(num: i128, den: i128) -> Option<i128> {
    if den <= 0 {
        return None;
    }
    let q = num.checked_div(den)?;
    let r = num.checked_rem(den)?;
    if r > 0 { q.checked_add(1) } else { Some(q) }
}

/// Evaluates the tightest (maximum) lower bound among all conjunctive guard lower
/// bounds for a single state variable at `param_val`.
pub(super) fn effective_guard_lb_at(lbs: &[AffineLowerBound], param_val: i128) -> Option<i128> {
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
pub(super) fn extract_non_negative_vars_from_must(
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
            if let Some(diff) = diff
                && diff.coeffs.len() == 1
                && let Some((var_name, &coeff)) = diff.coeffs.iter().next()
                && coeff > 0
                && declared_states.contains(var_name)
                && let Some(lb) = diff
                    .constant
                    .checked_neg()
                    .and_then(|n| checked_div_ceil_pos(n, coeff))
                && lb >= 0
                && seen.insert(var_name.clone())
            {
                out.push(var_name.clone());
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
