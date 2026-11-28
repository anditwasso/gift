//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Recursive `on` transition guard lower-bound extraction.

use super::VerifyDiagnostic;
use super::linear_eval::{
    AstLinearForm, expr_to_linear_form, is_bool_false, is_bool_true, negate_comparison_op,
    unwrap_block, validate_guard_expr_vars,
};
use super::must_bounds::{AffineLowerBound, checked_div_ceil_pos};
use crate::{BinOp, Expr};
use std::collections::{BTreeMap, BTreeSet};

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
                if !param_name.is_empty()
                    && diff.coeffs.len() == 1
                    && let Some(&c_p) = diff.coeffs.get(param_name)
                    && c_p > 0
                {
                    if let Some(lb) = diff
                        .constant
                        .checked_neg()
                        .and_then(|n| checked_div_ceil_pos(n, c_p))
                    {
                        *param_lb = Some(param_lb.map_or(lb, |prev| prev.max(lb)));
                    }
                    continue;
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
                            state_lbs
                                .entry(state_var)
                                .or_default()
                                .push(AffineLowerBound {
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
                            state_lbs
                                .entry(state_var)
                                .or_default()
                                .push(AffineLowerBound {
                                    const_part,
                                    param_coeff: 0,
                                });
                        }
                    } else if c_v > 1
                        && c_p.checked_rem(c_v) == Some(0)
                        && let (Some(const_part), Some(param_coeff)) = (
                            diff.constant
                                .checked_neg()
                                .and_then(|n| checked_div_ceil_pos(n, c_v)),
                            c_p.checked_neg().and_then(|n| n.checked_div(c_v)),
                        )
                    {
                        state_lbs
                            .entry(state_var)
                            .or_default()
                            .push(AffineLowerBound {
                                const_part,
                                param_coeff,
                            });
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
pub(super) fn extract_guard_bounds(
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
