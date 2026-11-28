//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Live Wall 2 `GFC1 v2` conservation & non-negativity certification for designs and specs.

use super::linear_eval::eval_bool_expr_on_state;
use super::must_bounds::{effective_guard_lb_at, extract_non_negative_vars_from_must};
use super::transition_lowering::{
    build_conserved_groups, initial_state_map, lower_transition, select_representative_param_value,
};
use super::{DesignVerificationCert, VerifiedProgram, VerifyDiagnostic};
use crate::vcgen_wall2_certifier::{
    ConservationObligation, TransitionSpec, VcOutcome, certify_conservation_with_wall2,
};
use crate::{
    DesignDecl, DesignSpecItem, Expr, Program, SpecConservesDecl, synthesize_conservation_proof,
};
use gift_kernel_checker::verify_gfc1_proof;
use std::collections::{BTreeMap, BTreeSet};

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
