//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Transition lowering, conserved-group partitioning, and representative parameter selection.

const ERR_E_VER_ARITH_OVERFLOW: &str = "E-VER-ARITH-OVERFLOW";
const ERR_E_VER_NONLINEAR_TRANSITION: &str = "E-VER-NONLINEAR-TRANSITION";
const ERR_E_VER_UNKNOWN_STATE: &str = "E-VER-UNKNOWN-STATE";

use super::VerifyDiagnostic;
use super::guard_bounds::extract_guard_bounds;
use super::linear_eval::{AstLinearForm, collect_expr_vars, expr_to_linear_form};
use super::must_bounds::{AffineDelta, AffineLowerBound, checked_div_ceil_pos};
use crate::{DesignDecl, DesignOnDecl};
use std::collections::{BTreeMap, BTreeSet};

/// Intermediate lowered representation of a single `on` transition before concrete
/// parameter instantiation for Wall 2 VCGen.
pub(super) struct LoweredTransition {
    pub(super) name: String,
    pub(super) param_name: String,
    pub(super) param_lb: Option<i128>,
    pub(super) guard_lbs: BTreeMap<String, Vec<AffineLowerBound>>,
    pub(super) deltas: BTreeMap<String, AffineDelta>,
}

/// Groups conserved state variables into connected conservation components so
/// chained pairs (`buyer + escrow`, `escrow + seller`) form a single multi-state
/// conservation pool while disjoint pairs (`usd_a + usd_b`, `eur_a + eur_b`) are
/// verified independently.
pub(super) fn build_conserved_groups(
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
///
///   If conservation is symbolically violated in any conservation group
///   (`const_sum != 0 || param_coeff_sum != 0`), selects a `param_val` that makes
///   the concrete net delta non-zero.
///
///   If any non-negative variable has an unguarded or insufficiently guarded symbolic
///   debit (`max_lb_slope + delta_param_coeff < 0`), selects a `param_val` large enough
///   to trigger the exact non-negativity counterexample.
pub(super) fn select_representative_param_value(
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
        let max_lb_slope = lbs.iter().map(|lb| lb.param_coeff).fold(0i128, i128::max);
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
            if let Some(needed) = checked_div_ceil_pos(numerator.max(1), denom)
                && needed > param_val
            {
                param_val = needed;
            }
        }
    }

    param_val
}

/// Builds a baseline initial state map from a `DesignDecl`'s declared state defaults.
pub(super) fn initial_state_map(design: &DesignDecl) -> BTreeMap<String, i128> {
    let mut map = BTreeMap::new();
    for st in &design.states {
        map.insert(st.name.clone(), st.init);
    }
    map
}

/// Lowers a single `DesignOnDecl` into `LoweredTransition`, validating that every
/// update expression references only known variables and is affine additive in
/// `target` and `param_name` (never silently skipping unknown or non-linear updates).
pub(super) fn lower_transition(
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
                code: ERR_E_VER_UNKNOWN_STATE.to_string(),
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
                    code: ERR_E_VER_UNKNOWN_STATE.to_string(),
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
                code: ERR_E_VER_NONLINEAR_TRANSITION.to_string(),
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
                code: ERR_E_VER_ARITH_OVERFLOW.to_string(),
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
                        code: ERR_E_VER_UNKNOWN_STATE.to_string(),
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
                    code: ERR_E_VER_NONLINEAR_TRANSITION.to_string(),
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
                    code: ERR_E_VER_ARITH_OVERFLOW.to_string(),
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
                    code: ERR_E_VER_ARITH_OVERFLOW.to_string(),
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
