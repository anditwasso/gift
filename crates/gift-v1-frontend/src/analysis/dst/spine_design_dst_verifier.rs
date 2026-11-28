// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Bridge from the 6-Stage Single-Spine `.gift` compiler pipeline into
//! `real_design_dst` / `test_dst_runner` for multi-seed Deterministic
//! Simulation Testing (DST) of `design` state machines.
//!
//! Pipeline:
//!
//!   Execute full static verification (`crate::spine_driver::spine_check_source`),
//!    including Stage 0 surface desugaring, Stages 1-4 CST/HIR/THIR/MIR checks,
//!    and Stage 5 Wall 2 `GFC1` conservation & non-negativity proof certification.
//!
//!   Desugar and parse the canonical `.gift` source into `crate::Program` and
//!    lower each `DesignDecl` directly into `crate::real_design_dst::ParsedDesign`
//!    (or the extended Spine DST IR when general value-level `if` expressions
//!    are present), preserving checked arithmetic semantics (including safe
//!    division and modulo), boolean operators, compound conjunctive `when`
//!    guards, chained conservation groups, and non-negativity invariants.
//!
//!   Execute deterministic multi-seed `SplitMix64` simulation via
//!    `crate::real_design_dst::run_single_design_dst` (or the Spine DST
//!    evaluator for general `if` expressions) and aggregate results with
//!    `crate::test_dst_runner::DstSuiteReport`.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules only
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections only

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use crate::real_design_dst::{
    AssignStmt, BinOp as DstBinOp, Expr as DstExpr, ParamDecl, ParsedDesign, SpecDecl,
    StateVarDecl, TransitionDecl, UnaryOp as DstUnaryOp, run_single_design_dst,
};
use crate::spine_driver::{SpineCheckReport, UnifiedDiagnostic, spine_check_source};
use crate::test_dst_runner::{DstConfig, DstSuiteReport, SplitMix64, TestCaseResult};
use crate::{BinOp, DesignDecl, DesignSpecItem, Expr, Program, Type};

const ERR_E_DST_DESUGAR_FAILED: &str = "E-DST-DESUGAR-FAILED";
const ERR_E_DST_LOWER_FAILED: &str = "E-DST-LOWER-FAILED";
#[cfg(test)]
const ERR_PREFIX_E_VER: &str = "E-VER-";
#[cfg(test)]
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";

/// Stage identifier attached to diagnostics produced by the DST bridge.
pub const STAGE_DESIGN_DST: &str = "stage5_design_dst";

/// Default deterministic starting seed for `SplitMix64` simulation runs.
pub const DEFAULT_DST_INITIAL_SEED: u64 = 1;

/// Maximum number of trace entries formatted verbatim in a failure reason
/// before summarizing the prefix while retaining the tail leading to failure.
const MAX_TRACE_ENTRIES_IN_REPORT: usize = 24;

/// Combined static 6-stage verification and multi-seed runtime DST report for
/// `.gift` `design` state machines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineDesignDstReport {
    pub check_report: SpineCheckReport,
    pub designs_simulated: usize,
    pub seeds_per_design: usize,
    pub total_transitions_executed: usize,
    pub all_invariants_held: bool,
    pub dst_summary: String,
}

enum LoweredDesignTarget {
    Real(ParsedDesign),
    Spine(SpineParsedDesign),
}

/// Runs full 6-stage static verification (`spine_check_source`, including
/// Stage 5 Wall 2 `GFC1` static proof) followed by multi-seed deterministic
/// `SplitMix64` simulation (`real_design_dst`) across every `design` state
/// machine in the desugared `.gift` source.
pub fn verify_and_simulate_design_spine(
    file_name: &str,
    source: &str,
    num_seeds: usize,
    steps_per_seed: usize,
) -> Result<SpineDesignDstReport, Vec<UnifiedDiagnostic>> {
    simulate_design_spine_with_seed(
        file_name,
        source,
        DEFAULT_DST_INITIAL_SEED,
        num_seeds,
        steps_per_seed,
    )
}

/// Same as [`verify_and_simulate_design_spine`], allowing an explicit starting
/// `SplitMix64` seed for deterministic single-seed or custom-window replay.
pub fn simulate_design_spine_with_seed(
    file_name: &str,
    source: &str,
    initial_seed: u64,
    num_seeds: usize,
    steps_per_seed: usize,
) -> Result<SpineDesignDstReport, Vec<UnifiedDiagnostic>> {
    // 1. Full 6-stage static verification (including Stage 5 Wall 2 GFC1 proof).
    let check_report = spine_check_source(file_name, source)?;

    // 2. Desugar surface syntax and parse the canonical `Program` AST.
    let canonical_source = crate::surface_desugarer::desugar_surface_gift(source)
        .map_err(|err| {
            vec![UnifiedDiagnostic {
                code: ERR_E_DST_DESUGAR_FAILED.to_string(),
                stage: STAGE_DESIGN_DST.to_string(),
                file: file_name.to_string(),
                line: 1,
                col: 1,
                message: format!("surface desugaring failed: {err}"),
                derivation: vec![
                    "Stage 5 DST bridge failed to desugar surface .gift source".to_string(),
                ],
                witness: None,
                fix_hint: "fix malformed surface syntax before running design DST simulation"
                    .to_string(),
            }]
        })?
        .canonical_source;

    let program: Program = crate::parse(&canonical_source).map_err(|diag| {
        vec![UnifiedDiagnostic {
            code: diag.code,
            stage: STAGE_DESIGN_DST.to_string(),
            file: file_name.to_string(),
            line: diag.span.line.max(1),
            col: diag.span.col.max(1),
            message: diag.message,
            derivation: vec![
                "Stage 5 DST bridge failed to parse canonical .gift source".to_string(),
            ],
            witness: None,
            fix_hint: "ensure the input .gift file contains valid design declarations".to_string(),
        }]
    })?;

    // 3. Lower each parsed `DesignDecl` into `real_design_dst::ParsedDesign`
    //    (or the extended Spine DST IR when general value-level `if` is used).
    simulate_program_dst_with_seed(
        file_name,
        check_report,
        &program,
        initial_seed,
        num_seeds,
        steps_per_seed,
    )
}

/// Executes deterministic multi-seed simulation directly over an already-parsed
/// and checked `Program` AST (`Unified Gift` or `Spine` direct path, zero string re-parsing).
pub fn simulate_program_dst_with_seed(
    file_name: &str,
    check_report: crate::spine_driver::SpineCheckReport,
    program: &Program,
    initial_seed: u64,
    num_seeds: usize,
    steps_per_seed: usize,
) -> Result<SpineDesignDstReport, Vec<UnifiedDiagnostic>> {
    let mut lowered_designs = Vec::with_capacity(program.designs.len());
    for design in &program.designs {
        let target = if design_has_general_if(design) {
            lower_design_decl_to_spine_dst(design).map(LoweredDesignTarget::Spine)
        } else {
            lower_design_decl_to_dst(design).map(LoweredDesignTarget::Real)
        }
        .map_err(|reason| {
            vec![UnifiedDiagnostic {
                code: ERR_E_DST_LOWER_FAILED.to_string(),
                stage: STAGE_DESIGN_DST.to_string(),
                file: file_name.to_string(),
                line: design.span.line.max(1),
                col: design.span.col.max(1),
                message: format!("[design `{}`] {reason}", design.name),
                derivation: vec![format!(
                    "Lowering parsed design `{}` from Program AST into design DST",
                    design.name
                )],
                witness: None,
                fix_hint: "use supported arithmetic, comparison, conditional, and boolean expressions in design guards, updates, and specs".to_string(),
            }]
        })?;
        lowered_designs.push(target);
    }

    // 4. Execute deterministic multi-seed simulation over every lowered design.
    let cfg = DstConfig {
        initial_seed,
        num_seeds,
        steps_per_seed,
        fault_rate_bps: 0,
    };

    let mut results: Vec<TestCaseResult> = Vec::with_capacity(lowered_designs.len());
    let mut total_transitions_executed: usize = 0;

    for target in &lowered_designs {
        let res = match target {
            LoweredDesignTarget::Real(parsed) => run_single_design_dst(parsed, &cfg),
            LoweredDesignTarget::Spine(parsed) => run_spine_design_dst(parsed, &cfg),
        };
        let executed = res.seeds_run.saturating_mul(steps_per_seed);
        total_transitions_executed = total_transitions_executed.saturating_add(executed);
        results.push(res);
    }

    let suite_report = DstSuiteReport::from_results(results);
    let all_invariants_held = suite_report.all_passed();
    let dst_summary = suite_report.to_human_summary();

    Ok(SpineDesignDstReport {
        check_report,
        designs_simulated: lowered_designs.len(),
        seeds_per_design: num_seeds,
        total_transitions_executed,
        all_invariants_held,
        dst_summary,
    })
}

/// Lowers a parsed `crate::DesignDecl` from the Single-Spine `Program` AST into
/// a `crate::real_design_dst::ParsedDesign` suitable for deterministic
/// multi-seed simulation.
pub fn lower_design_decl_to_dst(design: &DesignDecl) -> Result<ParsedDesign, String> {
    let mut state_vars = Vec::with_capacity(design.states.len());
    let mut init_values: BTreeMap<String, i128> = BTreeMap::new();

    for st in &design.states {
        state_vars.push(StateVarDecl {
            name: st.name.clone(),
            ty: st.ty.to_gift_string(),
            initial_value: st.init,
        });
        init_values.insert(st.name.clone(), st.init);
    }

    let mut transitions = Vec::with_capacity(design.transitions.len());
    for tr in &design.transitions {
        let guard = match &tr.guard {
            Some(g) => Some(lower_expr_to_dst(g)?),
            None => None,
        };

        let mut params = Vec::new();
        if !tr.param_name.is_empty() {
            let param_ty = select_dst_param_type(&tr.param_ty, tr.guard.as_ref(), &tr.param_name);
            params.push(ParamDecl {
                name: tr.param_name.clone(),
                ty: param_ty,
            });
        }

        let mut body = Vec::with_capacity(tr.updates.len());
        for (target, rhs) in &tr.updates {
            body.push(AssignStmt {
                target: target.clone(),
                expr: lower_expr_to_dst(rhs)?,
            });
        }

        transitions.push(TransitionDecl {
            name: tr.cmd_name.clone(),
            params,
            guard,
            body,
        });
    }

    let specs = lower_design_specs(design, &init_values)?;

    Ok(ParsedDesign {
        name: design.name.clone(),
        state_vars,
        transitions,
        specs,
    })
}

/// Selects the DST parameter sampling type string.
///
/// When a `Type::Int` parameter is explicitly bounded from below in its `when`
/// guard (e.g. `amt >= 0` or `amt > 0`), `"Int"` is preserved so DST samples
/// negative values as well and verifies that the guard blocks them. When a
/// `Type::Int` parameter has no explicit lower bound in the guard (e.g.
/// `when from_bal >= amt`), `"Amount"` is used to match Stage 5's default
/// non-negative transfer parameter domain.
fn select_dst_param_type(ty: &Type, guard: Option<&Expr>, param_name: &str) -> String {
    if matches!(ty, Type::Int) {
        let has_explicit_lower_bound =
            guard.is_some_and(|g| guard_bounds_param_below(g, param_name));
        if has_explicit_lower_bound {
            "Int".to_string()
        } else {
            "Amount".to_string()
        }
    } else {
        ty.to_gift_string()
    }
}

fn unwrap_block(mut expr: &Expr) -> &Expr {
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

fn is_bool_lit(expr: &Expr, expected: bool) -> bool {
    matches!(unwrap_block(expr), Expr::BoolLit(b) if *b == expected)
}

fn is_const_int(expr: &Expr) -> bool {
    match unwrap_block(expr) {
        Expr::IntLit(_) => true,
        Expr::UnaryNeg(inner) => matches!(unwrap_block(inner), Expr::IntLit(_)),
        _ => false,
    }
}

fn expr_has_general_if(expr: &Expr) -> bool {
    match unwrap_block(expr) {
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => expr_has_general_if(inner),
        Expr::BinOp { lhs, rhs, .. } => expr_has_general_if(lhs) || expr_has_general_if(rhs),
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let is_simple_bool_if = is_bool_lit(else_expr, false)
                || is_bool_lit(then_expr, true)
                || (is_bool_lit(then_expr, false) && is_bool_lit(else_expr, true));
            if !is_simple_bool_if {
                return true;
            }
            expr_has_general_if(cond)
                || expr_has_general_if(then_expr)
                || expr_has_general_if(else_expr)
        }
        Expr::Call { args, .. } => args.iter().any(expr_has_general_if),
        _ => false,
    }
}

fn design_has_general_if(design: &DesignDecl) -> bool {
    let transition_has = design.transitions.iter().any(|tr| {
        tr.guard.as_ref().is_some_and(expr_has_general_if)
            || tr.updates.iter().any(|(_, rhs)| expr_has_general_if(rhs))
    });
    if transition_has {
        return true;
    }
    design.specs.iter().any(|spec| match spec {
        DesignSpecItem::Must(expr) => expr_has_general_if(expr),
        DesignSpecItem::ConservesSingle(_) | DesignSpecItem::ConservesPair(_, _) => false,
    })
}

fn guard_bounds_param_below(guard: &Expr, param_name: &str) -> bool {
    match unwrap_block(guard) {
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } if is_bool_lit(else_expr, false) => {
            guard_bounds_param_below(cond, param_name)
                || guard_bounds_param_below(then_expr, param_name)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } if is_bool_lit(then_expr, false) => {
            guard_bounds_param_below(else_expr, param_name)
                || matches!(
                    unwrap_block(cond),
                    Expr::UnaryNot(inner) if guard_bounds_param_below(inner, param_name)
                )
        }
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => {
            guard_bounds_param_below(then_expr, param_name)
                && guard_bounds_param_below(else_expr, param_name)
        }
        Expr::BinOp {
            op: BinOp::And,
            lhs,
            rhs,
        } => guard_bounds_param_below(lhs, param_name) || guard_bounds_param_below(rhs, param_name),
        Expr::BinOp {
            op: BinOp::Or,
            lhs,
            rhs,
        } => guard_bounds_param_below(lhs, param_name) && guard_bounds_param_below(rhs, param_name),
        Expr::Call { name, args } if matches!(name.as_str(), "and" | "all" | "&&") => args
            .iter()
            .any(|arg| guard_bounds_param_below(arg, param_name)),
        Expr::BinOp {
            op: BinOp::Ge | BinOp::Gt,
            lhs,
            rhs,
        } => matches!(unwrap_block(lhs), Expr::Var(v) if v == param_name) && is_const_int(rhs),
        Expr::BinOp {
            op: BinOp::Le | BinOp::Lt,
            lhs,
            rhs,
        } => is_const_int(lhs) && matches!(unwrap_block(rhs), Expr::Var(v) if v == param_name),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_lit(lhs, true) => guard_bounds_param_below(rhs, param_name),
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_lit(rhs, true) => guard_bounds_param_below(lhs, param_name),
        _ => false,
    }
}

/// Lowers a `crate::Expr` into a `crate::real_design_dst::Expr`.
pub fn lower_expr_to_dst(expr: &Expr) -> Result<DstExpr, String> {
    match unwrap_block(expr) {
        Expr::IntLit(v) => Ok(DstExpr::Int(*v)),
        Expr::DecimalLit { mantissa, .. } => Ok(DstExpr::Int(*mantissa)),
        Expr::DurationLit { millis, .. } => Ok(DstExpr::Int(*millis)),
        Expr::BoolLit(b) => Ok(DstExpr::Bool(*b)),
        Expr::Var(name) => Ok(DstExpr::Var(name.clone())),
        Expr::UnaryNeg(inner) => Ok(DstExpr::Unary {
            op: DstUnaryOp::Neg,
            expr: Box::new(lower_expr_to_dst(inner)?),
        }),
        Expr::UnaryNot(inner) => Ok(DstExpr::Unary {
            op: DstUnaryOp::Not,
            expr: Box::new(lower_expr_to_dst(inner)?),
        }),
        Expr::BinOp { op, lhs, rhs } => {
            let dst_op = match op {
                BinOp::CheckedMod => {
                    let l = lower_expr_to_dst(lhs)?;
                    let r = lower_expr_to_dst(rhs)?;
                    // Exact i128 truncated remainder `l - (l / r) * r`; safe on
                    // zero divisor and `i128::MIN / -1` via checked `DstBinOp::Div`.
                    return Ok(DstExpr::Binary {
                        op: DstBinOp::Sub,
                        lhs: Box::new(l.clone()),
                        rhs: Box::new(DstExpr::Binary {
                            op: DstBinOp::Mul,
                            lhs: Box::new(DstExpr::Binary {
                                op: DstBinOp::Div,
                                lhs: Box::new(l),
                                rhs: Box::new(r.clone()),
                            }),
                            rhs: Box::new(r),
                        }),
                    });
                }
                BinOp::CheckedAdd | BinOp::Add => DstBinOp::Add,
                BinOp::CheckedSub | BinOp::Sub => DstBinOp::Sub,
                BinOp::CheckedMul | BinOp::Mul => DstBinOp::Mul,
                BinOp::CheckedDiv => DstBinOp::Div,
                BinOp::And => DstBinOp::And,
                BinOp::Or => DstBinOp::Or,
                BinOp::Eq => DstBinOp::Eq,
                BinOp::Ne => DstBinOp::Ne,
                BinOp::Lt => DstBinOp::Lt,
                BinOp::Le => DstBinOp::Le,
                BinOp::Gt => DstBinOp::Gt,
                BinOp::Ge => DstBinOp::Ge,
            };
            Ok(DstExpr::Binary {
                op: dst_op,
                lhs: Box::new(lower_expr_to_dst(lhs)?),
                rhs: Box::new(lower_expr_to_dst(rhs)?),
            })
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            if is_bool_lit(else_expr, false) {
                if is_bool_lit(then_expr, true) {
                    lower_expr_to_dst(cond)
                } else {
                    Ok(DstExpr::Binary {
                        op: DstBinOp::And,
                        lhs: Box::new(lower_expr_to_dst(cond)?),
                        rhs: Box::new(lower_expr_to_dst(then_expr)?),
                    })
                }
            } else if is_bool_lit(then_expr, true) {
                Ok(DstExpr::Binary {
                    op: DstBinOp::Or,
                    lhs: Box::new(lower_expr_to_dst(cond)?),
                    rhs: Box::new(lower_expr_to_dst(else_expr)?),
                })
            } else if is_bool_lit(then_expr, false) && is_bool_lit(else_expr, true) {
                Ok(DstExpr::Unary {
                    op: DstUnaryOp::Not,
                    expr: Box::new(lower_expr_to_dst(cond)?),
                })
            } else {
                // General boolean conditional: `(cond && then_expr) || (!cond && else_expr)`
                // preserves short-circuit evaluation semantics in `real_design_dst`.
                let c = lower_expr_to_dst(cond)?;
                let t = lower_expr_to_dst(then_expr)?;
                let e = lower_expr_to_dst(else_expr)?;
                Ok(DstExpr::Binary {
                    op: DstBinOp::Or,
                    lhs: Box::new(DstExpr::Binary {
                        op: DstBinOp::And,
                        lhs: Box::new(c.clone()),
                        rhs: Box::new(t),
                    }),
                    rhs: Box::new(DstExpr::Binary {
                        op: DstBinOp::And,
                        lhs: Box::new(DstExpr::Unary {
                            op: DstUnaryOp::Not,
                            expr: Box::new(c),
                        }),
                        rhs: Box::new(e),
                    }),
                })
            }
        }
        Expr::Call { name, args } => match name.as_str() {
            "and" | "all" | "&&" => fold_nary_bool(DstBinOp::And, args, name),
            "or" | "any" | "||" => fold_nary_bool(DstBinOp::Or, args, name),
            "not" | "!" => {
                if args.len() != 1 {
                    return Err(format!("`{name}` expects exactly 1 argument"));
                }
                Ok(DstExpr::Unary {
                    op: DstUnaryOp::Not,
                    expr: Box::new(lower_expr_to_dst(&args[0])?),
                })
            }
            other => Err(format!(
                "unsupported call `{other}(...)` in design DST lowering"
            )),
        },
        other => Err(format!(
            "unsupported expression `{other:?}` in design DST lowering"
        )),
    }
}

fn fold_nary_bool(op: DstBinOp, args: &[Expr], name: &str) -> Result<DstExpr, String> {
    let mut iter = args.iter();
    let Some(first) = iter.next() else {
        return Err(format!("`{name}` requires at least 1 argument"));
    };
    let mut acc = lower_expr_to_dst(first)?;
    for arg in iter {
        acc = DstExpr::Binary {
            op,
            lhs: Box::new(acc),
            rhs: Box::new(lower_expr_to_dst(arg)?),
        };
    }
    Ok(acc)
}

/// Lowers `spec conserves` (grouping chained conservation pairs into connected
/// components) and `spec must` clauses into boolean `real_design_dst::SpecDecl`
/// invariants, plus non-negativity invariants for conserved state variables
/// initialized to `>= 0`.
fn lower_design_specs(
    design: &DesignDecl,
    init_values: &BTreeMap<String, i128>,
) -> Result<Vec<SpecDecl>, String> {
    let mut single_conserves: Vec<String> = Vec::new();
    let mut pair_conserves: Vec<(String, String)> = Vec::new();
    let mut must_specs: Vec<SpecDecl> = Vec::new();
    let mut seen_raw: BTreeSet<String> = BTreeSet::new();

    for spec in &design.specs {
        match spec {
            DesignSpecItem::ConservesSingle(v) => {
                single_conserves.push(v.clone());
            }
            DesignSpecItem::ConservesPair(a, b) => {
                pair_conserves.push((a.clone(), b.clone()));
            }
            DesignSpecItem::Must(expr) => {
                let lowered = lower_expr_to_dst(expr)?;
                let raw = lowered.to_source_string();
                if seen_raw.insert(raw.clone()) {
                    must_specs.push(SpecDecl {
                        kind: "must".to_string(),
                        expr: lowered,
                        raw,
                    });
                }
            }
        }
    }

    let groups = build_connected_conservation_groups(&single_conserves, &pair_conserves);
    let mut specs = Vec::new();
    let mut non_neg_vars: BTreeSet<String> = BTreeSet::new();

    for group in &groups {
        let mut expected_sum: i128 = 0;
        for var in group {
            let init_val = init_values
                .get(var)
                .copied()
                .ok_or_else(|| format!("conserved state variable `{var}` is not declared"))?;
            expected_sum = expected_sum.checked_add(init_val).ok_or_else(|| {
                format!("initial sum overflow for conservation group `{group:?}`")
            })?;
            if init_val >= 0 {
                non_neg_vars.insert(var.clone());
            }
        }

        let mut iter = group.iter();
        let Some(first) = iter.next() else {
            continue;
        };
        let mut sum_expr = DstExpr::Var(first.clone());
        for var in iter {
            sum_expr = DstExpr::Binary {
                op: DstBinOp::Add,
                lhs: Box::new(sum_expr),
                rhs: Box::new(DstExpr::Var(var.clone())),
            };
        }
        let eq_expr = DstExpr::Binary {
            op: DstBinOp::Eq,
            lhs: Box::new(sum_expr),
            rhs: Box::new(DstExpr::Int(expected_sum)),
        };
        let raw = eq_expr.to_source_string();
        if seen_raw.insert(raw.clone()) {
            specs.push(SpecDecl {
                kind: "conserves".to_string(),
                expr: eq_expr,
                raw,
            });
        }
    }

    specs.extend(must_specs);

    for var in non_neg_vars {
        let non_neg_expr = DstExpr::Binary {
            op: DstBinOp::Ge,
            lhs: Box::new(DstExpr::Var(var)),
            rhs: Box::new(DstExpr::Int(0)),
        };
        let raw = non_neg_expr.to_source_string();
        if seen_raw.insert(raw.clone()) {
            specs.push(SpecDecl {
                kind: "non_negative".to_string(),
                expr: non_neg_expr,
                raw,
            });
        }
    }

    Ok(specs)
}

/// Extended DST unary operators supporting both integer negation and boolean negation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpineDstUnaryOp {
    Neg,
    Not,
}

/// Extended DST binary operators supporting checked division, checked modulo,
/// short-circuiting boolean operators, arithmetic, and comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpineDstBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    And,
    Or,
}

impl SpineDstBinOp {
    const fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Mod => "%",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::And => "&&",
            Self::Or => "||",
        }
    }
}

/// Extended DST expression AST supporting general `if`/`else` expressions
/// (returning either `Int` or `Bool`) as well as checked division, checked
/// modulo, and logical operators.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SpineDstExpr {
    Int(i128),
    Bool(bool),
    Var(String),
    Unary {
        op: SpineDstUnaryOp,
        expr: Box<SpineDstExpr>,
    },
    Binary {
        op: SpineDstBinOp,
        lhs: Box<SpineDstExpr>,
        rhs: Box<SpineDstExpr>,
    },
    If {
        cond: Box<SpineDstExpr>,
        then_branch: Box<SpineDstExpr>,
        else_branch: Box<SpineDstExpr>,
    },
}

impl SpineDstExpr {
    fn to_source_string(&self) -> String {
        match self {
            Self::Int(v) => v.to_string(),
            Self::Bool(b) => b.to_string(),
            Self::Var(name) => name.clone(),
            Self::Unary { op, expr } => match op {
                SpineDstUnaryOp::Neg => format!("-{}", expr.to_source_string()),
                SpineDstUnaryOp::Not => format!("!{}", expr.to_source_string()),
            },
            Self::Binary { op, lhs, rhs } => format!(
                "{} {} {}",
                lhs.to_source_string(),
                op.symbol(),
                rhs.to_source_string()
            ),
            Self::If {
                cond,
                then_branch,
                else_branch,
            } => format!(
                "if {} {{ {} }} else {{ {} }}",
                cond.to_source_string(),
                then_branch.to_source_string(),
                else_branch.to_source_string()
            ),
        }
    }
}

struct SpineAssignStmt {
    target: String,
    expr: SpineDstExpr,
}

struct SpineTransitionDecl {
    name: String,
    params: Vec<ParamDecl>,
    guard: Option<SpineDstExpr>,
    body: Vec<SpineAssignStmt>,
}

struct SpineSpecDecl {
    kind: String,
    expr: SpineDstExpr,
    raw: String,
}

struct SpineParsedDesign {
    name: String,
    state_vars: Vec<StateVarDecl>,
    transitions: Vec<SpineTransitionDecl>,
    specs: Vec<SpineSpecDecl>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpineEvalValue {
    Int(i128),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SpineEvalError {
    UndefinedVar(String),
    TypeMismatch(&'static str),
    ArithmeticOverflow,
    DivisionByZero,
    ModuloByZero,
}

impl fmt::Display for SpineEvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndefinedVar(name) => write!(f, "undefined variable `{name}`"),
            Self::TypeMismatch(msg) => write!(f, "type mismatch: {msg}"),
            Self::ArithmeticOverflow => write!(f, "checked i128 arithmetic overflow"),
            Self::DivisionByZero => write!(f, "division by zero"),
            Self::ModuloByZero => write!(f, "modulo by zero"),
        }
    }
}

struct SpineEvalEnv<'a> {
    state: &'a BTreeMap<String, i128>,
    args: &'a BTreeMap<String, i128>,
    initial_state: &'a BTreeMap<String, i128>,
    initial_sum: i128,
}

fn lower_expr_to_spine_dst(expr: &Expr) -> Result<SpineDstExpr, String> {
    match unwrap_block(expr) {
        Expr::IntLit(v) => Ok(SpineDstExpr::Int(*v)),
        Expr::DecimalLit { mantissa, .. } => Ok(SpineDstExpr::Int(*mantissa)),
        Expr::DurationLit { millis, .. } => Ok(SpineDstExpr::Int(*millis)),
        Expr::BoolLit(b) => Ok(SpineDstExpr::Bool(*b)),
        Expr::Var(name) => Ok(SpineDstExpr::Var(name.clone())),
        Expr::UnaryNeg(inner) => Ok(SpineDstExpr::Unary {
            op: SpineDstUnaryOp::Neg,
            expr: Box::new(lower_expr_to_spine_dst(inner)?),
        }),
        Expr::UnaryNot(inner) => Ok(SpineDstExpr::Unary {
            op: SpineDstUnaryOp::Not,
            expr: Box::new(lower_expr_to_spine_dst(inner)?),
        }),
        Expr::BinOp { op, lhs, rhs } => {
            let dst_op = match op {
                BinOp::CheckedAdd | BinOp::Add => SpineDstBinOp::Add,
                BinOp::CheckedSub | BinOp::Sub => SpineDstBinOp::Sub,
                BinOp::CheckedMul | BinOp::Mul => SpineDstBinOp::Mul,
                BinOp::CheckedDiv => SpineDstBinOp::Div,
                BinOp::CheckedMod => SpineDstBinOp::Mod,
                BinOp::And => SpineDstBinOp::And,
                BinOp::Or => SpineDstBinOp::Or,
                BinOp::Eq => SpineDstBinOp::Eq,
                BinOp::Ne => SpineDstBinOp::Ne,
                BinOp::Lt => SpineDstBinOp::Lt,
                BinOp::Le => SpineDstBinOp::Le,
                BinOp::Gt => SpineDstBinOp::Gt,
                BinOp::Ge => SpineDstBinOp::Ge,
            };
            Ok(SpineDstExpr::Binary {
                op: dst_op,
                lhs: Box::new(lower_expr_to_spine_dst(lhs)?),
                rhs: Box::new(lower_expr_to_spine_dst(rhs)?),
            })
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => Ok(SpineDstExpr::If {
            cond: Box::new(lower_expr_to_spine_dst(cond)?),
            then_branch: Box::new(lower_expr_to_spine_dst(then_expr)?),
            else_branch: Box::new(lower_expr_to_spine_dst(else_expr)?),
        }),
        Expr::Call { name, args } => match name.as_str() {
            "and" | "all" | "&&" => fold_nary_spine_bool(SpineDstBinOp::And, args, name),
            "or" | "any" | "||" => fold_nary_spine_bool(SpineDstBinOp::Or, args, name),
            "not" | "!" => {
                if args.len() != 1 {
                    return Err(format!("`{name}` expects exactly 1 argument"));
                }
                Ok(SpineDstExpr::Unary {
                    op: SpineDstUnaryOp::Not,
                    expr: Box::new(lower_expr_to_spine_dst(&args[0])?),
                })
            }
            other => Err(format!(
                "unsupported call `{other}(...)` in design DST lowering"
            )),
        },
        other => Err(format!(
            "unsupported expression `{other:?}` in design DST lowering"
        )),
    }
}

fn fold_nary_spine_bool(
    op: SpineDstBinOp,
    args: &[Expr],
    name: &str,
) -> Result<SpineDstExpr, String> {
    let mut iter = args.iter();
    let Some(first) = iter.next() else {
        return Err(format!("`{name}` requires at least 1 argument"));
    };
    let mut acc = lower_expr_to_spine_dst(first)?;
    for arg in iter {
        acc = SpineDstExpr::Binary {
            op,
            lhs: Box::new(acc),
            rhs: Box::new(lower_expr_to_spine_dst(arg)?),
        };
    }
    Ok(acc)
}

fn lower_design_decl_to_spine_dst(design: &DesignDecl) -> Result<SpineParsedDesign, String> {
    let mut state_vars = Vec::with_capacity(design.states.len());
    let mut init_values: BTreeMap<String, i128> = BTreeMap::new();

    for st in &design.states {
        state_vars.push(StateVarDecl {
            name: st.name.clone(),
            ty: st.ty.to_gift_string(),
            initial_value: st.init,
        });
        init_values.insert(st.name.clone(), st.init);
    }

    let mut transitions = Vec::with_capacity(design.transitions.len());
    for tr in &design.transitions {
        let guard = match &tr.guard {
            Some(g) => Some(lower_expr_to_spine_dst(g)?),
            None => None,
        };

        let mut params = Vec::new();
        if !tr.param_name.is_empty() {
            let param_ty = select_dst_param_type(&tr.param_ty, tr.guard.as_ref(), &tr.param_name);
            params.push(ParamDecl {
                name: tr.param_name.clone(),
                ty: param_ty,
            });
        }

        let mut body = Vec::with_capacity(tr.updates.len());
        for (target, rhs) in &tr.updates {
            body.push(SpineAssignStmt {
                target: target.clone(),
                expr: lower_expr_to_spine_dst(rhs)?,
            });
        }

        transitions.push(SpineTransitionDecl {
            name: tr.cmd_name.clone(),
            params,
            guard,
            body,
        });
    }

    let specs = lower_spine_design_specs(design, &init_values)?;

    Ok(SpineParsedDesign {
        name: design.name.clone(),
        state_vars,
        transitions,
        specs,
    })
}

fn lower_spine_design_specs(
    design: &DesignDecl,
    init_values: &BTreeMap<String, i128>,
) -> Result<Vec<SpineSpecDecl>, String> {
    let mut single_conserves: Vec<String> = Vec::new();
    let mut pair_conserves: Vec<(String, String)> = Vec::new();
    let mut must_specs: Vec<SpineSpecDecl> = Vec::new();
    let mut seen_raw: BTreeSet<String> = BTreeSet::new();

    for spec in &design.specs {
        match spec {
            DesignSpecItem::ConservesSingle(v) => {
                single_conserves.push(v.clone());
            }
            DesignSpecItem::ConservesPair(a, b) => {
                pair_conserves.push((a.clone(), b.clone()));
            }
            DesignSpecItem::Must(expr) => {
                let lowered = lower_expr_to_spine_dst(expr)?;
                let raw = lowered.to_source_string();
                if seen_raw.insert(raw.clone()) {
                    must_specs.push(SpineSpecDecl {
                        kind: "must".to_string(),
                        expr: lowered,
                        raw,
                    });
                }
            }
        }
    }

    let groups = build_connected_conservation_groups(&single_conserves, &pair_conserves);
    let mut specs = Vec::new();
    let mut non_neg_vars: BTreeSet<String> = BTreeSet::new();

    for group in &groups {
        let mut expected_sum: i128 = 0;
        for var in group {
            let init_val = init_values
                .get(var)
                .copied()
                .ok_or_else(|| format!("conserved state variable `{var}` is not declared"))?;
            expected_sum = expected_sum.checked_add(init_val).ok_or_else(|| {
                format!("initial sum overflow for conservation group `{group:?}`")
            })?;
            if init_val >= 0 {
                non_neg_vars.insert(var.clone());
            }
        }

        let mut iter = group.iter();
        let Some(first) = iter.next() else {
            continue;
        };
        let mut sum_expr = SpineDstExpr::Var(first.clone());
        for var in iter {
            sum_expr = SpineDstExpr::Binary {
                op: SpineDstBinOp::Add,
                lhs: Box::new(sum_expr),
                rhs: Box::new(SpineDstExpr::Var(var.clone())),
            };
        }
        let eq_expr = SpineDstExpr::Binary {
            op: SpineDstBinOp::Eq,
            lhs: Box::new(sum_expr),
            rhs: Box::new(SpineDstExpr::Int(expected_sum)),
        };
        let raw = eq_expr.to_source_string();
        if seen_raw.insert(raw.clone()) {
            specs.push(SpineSpecDecl {
                kind: "conserves".to_string(),
                expr: eq_expr,
                raw,
            });
        }
    }

    specs.extend(must_specs);

    for var in non_neg_vars {
        let non_neg_expr = SpineDstExpr::Binary {
            op: SpineDstBinOp::Ge,
            lhs: Box::new(SpineDstExpr::Var(var)),
            rhs: Box::new(SpineDstExpr::Int(0)),
        };
        let raw = non_neg_expr.to_source_string();
        if seen_raw.insert(raw.clone()) {
            specs.push(SpineSpecDecl {
                kind: "non_negative".to_string(),
                expr: non_neg_expr,
                raw,
            });
        }
    }

    Ok(specs)
}

fn eval_spine_dst_expr(
    expr: &SpineDstExpr,
    env: &SpineEvalEnv<'_>,
) -> Result<SpineEvalValue, SpineEvalError> {
    match expr {
        SpineDstExpr::Int(v) => Ok(SpineEvalValue::Int(*v)),
        SpineDstExpr::Bool(b) => Ok(SpineEvalValue::Bool(*b)),
        SpineDstExpr::Var(name) => {
            if name == "initial_sum" {
                return Ok(SpineEvalValue::Int(env.initial_sum));
            }
            if let Some(&v) = env.args.get(name) {
                return Ok(SpineEvalValue::Int(v));
            }
            if let Some(&v) = env.state.get(name) {
                return Ok(SpineEvalValue::Int(v));
            }
            if let Some(suffix) = name.strip_prefix("initial_")
                && let Some(&v) = env.initial_state.get(suffix)
            {
                return Ok(SpineEvalValue::Int(v));
            }
            Err(SpineEvalError::UndefinedVar(name.clone()))
        }
        SpineDstExpr::Unary { op, expr } => match op {
            SpineDstUnaryOp::Neg => match eval_spine_dst_expr(expr, env)? {
                SpineEvalValue::Int(v) => v
                    .checked_neg()
                    .map(SpineEvalValue::Int)
                    .ok_or(SpineEvalError::ArithmeticOverflow),
                SpineEvalValue::Bool(_) => {
                    Err(SpineEvalError::TypeMismatch("unary `-` requires integer"))
                }
            },
            SpineDstUnaryOp::Not => match eval_spine_dst_expr(expr, env)? {
                SpineEvalValue::Bool(b) => Ok(SpineEvalValue::Bool(!b)),
                SpineEvalValue::Int(_) => {
                    Err(SpineEvalError::TypeMismatch("unary `!` requires bool"))
                }
            },
        },
        SpineDstExpr::If {
            cond,
            then_branch,
            else_branch,
        } => match eval_spine_dst_expr(cond, env)? {
            SpineEvalValue::Bool(true) => eval_spine_dst_expr(then_branch, env),
            SpineEvalValue::Bool(false) => eval_spine_dst_expr(else_branch, env),
            SpineEvalValue::Int(_) => Err(SpineEvalError::TypeMismatch(
                "`if` condition requires bool operand",
            )),
        },
        SpineDstExpr::Binary { op, lhs, rhs } => match op {
            SpineDstBinOp::And => match eval_spine_dst_expr(lhs, env)? {
                SpineEvalValue::Bool(false) => Ok(SpineEvalValue::Bool(false)),
                SpineEvalValue::Bool(true) => match eval_spine_dst_expr(rhs, env)? {
                    SpineEvalValue::Bool(b) => Ok(SpineEvalValue::Bool(b)),
                    SpineEvalValue::Int(_) => {
                        Err(SpineEvalError::TypeMismatch("`&&` requires bool operands"))
                    }
                },
                SpineEvalValue::Int(_) => {
                    Err(SpineEvalError::TypeMismatch("`&&` requires bool operands"))
                }
            },
            SpineDstBinOp::Or => match eval_spine_dst_expr(lhs, env)? {
                SpineEvalValue::Bool(true) => Ok(SpineEvalValue::Bool(true)),
                SpineEvalValue::Bool(false) => match eval_spine_dst_expr(rhs, env)? {
                    SpineEvalValue::Bool(b) => Ok(SpineEvalValue::Bool(b)),
                    SpineEvalValue::Int(_) => {
                        Err(SpineEvalError::TypeMismatch("`||` requires bool operands"))
                    }
                },
                SpineEvalValue::Int(_) => {
                    Err(SpineEvalError::TypeMismatch("`||` requires bool operands"))
                }
            },
            SpineDstBinOp::Add
            | SpineDstBinOp::Sub
            | SpineDstBinOp::Mul
            | SpineDstBinOp::Div
            | SpineDstBinOp::Mod => {
                let (SpineEvalValue::Int(a), SpineEvalValue::Int(b)) = (
                    eval_spine_dst_expr(lhs, env)?,
                    eval_spine_dst_expr(rhs, env)?,
                ) else {
                    return Err(SpineEvalError::TypeMismatch(
                        "arithmetic operator requires integer operands",
                    ));
                };
                let res = match op {
                    SpineDstBinOp::Add => {
                        a.checked_add(b).ok_or(SpineEvalError::ArithmeticOverflow)?
                    }
                    SpineDstBinOp::Sub => {
                        a.checked_sub(b).ok_or(SpineEvalError::ArithmeticOverflow)?
                    }
                    SpineDstBinOp::Mul => {
                        a.checked_mul(b).ok_or(SpineEvalError::ArithmeticOverflow)?
                    }
                    SpineDstBinOp::Div => {
                        if b == 0 {
                            return Err(SpineEvalError::DivisionByZero);
                        }
                        a.checked_div(b).ok_or(SpineEvalError::ArithmeticOverflow)?
                    }
                    SpineDstBinOp::Mod => {
                        if b == 0 {
                            return Err(SpineEvalError::ModuloByZero);
                        }
                        a.checked_rem(b).ok_or(SpineEvalError::ArithmeticOverflow)?
                    }
                    SpineDstBinOp::Eq
                    | SpineDstBinOp::Ne
                    | SpineDstBinOp::Gt
                    | SpineDstBinOp::Ge
                    | SpineDstBinOp::Lt
                    | SpineDstBinOp::Le
                    | SpineDstBinOp::And
                    | SpineDstBinOp::Or => {
                        return Err(SpineEvalError::TypeMismatch(
                            "arithmetic operator requires integer operands",
                        ));
                    }
                };
                Ok(SpineEvalValue::Int(res))
            }
            SpineDstBinOp::Eq | SpineDstBinOp::Ne => {
                let lv = eval_spine_dst_expr(lhs, env)?;
                let rv = eval_spine_dst_expr(rhs, env)?;
                let eq = match (lv, rv) {
                    (SpineEvalValue::Int(a), SpineEvalValue::Int(b)) => a == b,
                    (SpineEvalValue::Bool(a), SpineEvalValue::Bool(b)) => a == b,
                    _ => {
                        return Err(SpineEvalError::TypeMismatch(
                            "equality comparison requires matching operand types",
                        ));
                    }
                };
                Ok(SpineEvalValue::Bool(if *op == SpineDstBinOp::Eq {
                    eq
                } else {
                    !eq
                }))
            }
            SpineDstBinOp::Gt | SpineDstBinOp::Ge | SpineDstBinOp::Lt | SpineDstBinOp::Le => {
                let (SpineEvalValue::Int(a), SpineEvalValue::Int(b)) = (
                    eval_spine_dst_expr(lhs, env)?,
                    eval_spine_dst_expr(rhs, env)?,
                ) else {
                    return Err(SpineEvalError::TypeMismatch(
                        "ordering comparison requires integer operands",
                    ));
                };
                let cmp = match op {
                    SpineDstBinOp::Gt => a > b,
                    SpineDstBinOp::Ge => a >= b,
                    SpineDstBinOp::Lt => a < b,
                    SpineDstBinOp::Le => a <= b,
                    SpineDstBinOp::Add
                    | SpineDstBinOp::Sub
                    | SpineDstBinOp::Mul
                    | SpineDstBinOp::Div
                    | SpineDstBinOp::Mod
                    | SpineDstBinOp::Eq
                    | SpineDstBinOp::Ne
                    | SpineDstBinOp::And
                    | SpineDstBinOp::Or => {
                        return Err(SpineEvalError::TypeMismatch(
                            "ordering comparison requires integer operands",
                        ));
                    }
                };
                Ok(SpineEvalValue::Bool(cmp))
            }
        },
    }
}

fn eval_spine_bool(expr: &SpineDstExpr, env: &SpineEvalEnv<'_>) -> Result<bool, SpineEvalError> {
    match eval_spine_dst_expr(expr, env)? {
        SpineEvalValue::Bool(b) => Ok(b),
        SpineEvalValue::Int(_) => Err(SpineEvalError::TypeMismatch("expected boolean expression")),
    }
}

fn eval_spine_int(expr: &SpineDstExpr, env: &SpineEvalEnv<'_>) -> Result<i128, SpineEvalError> {
    match eval_spine_dst_expr(expr, env)? {
        SpineEvalValue::Int(v) => Ok(v),
        SpineEvalValue::Bool(_) => Err(SpineEvalError::TypeMismatch("expected integer expression")),
    }
}

fn sample_spine_bounded_arg(prng: &mut SplitMix64, ty: &str) -> i128 {
    match ty {
        "bool" => i128::from(prng.next_range(0, 1)),
        "u8" => i128::from(prng.next_range(0, 255)),
        "u16" | "u32" | "u64" | "u128" | "usize" | "Nat" | "Amount" => {
            i128::from(prng.next_range(0, 1_000))
        }
        "i8" => i128::from(prng.next_range(-32, 127)),
        _ => i128::from(prng.next_range(-50, 1_000)),
    }
}

fn format_spine_state_snapshot(state: &BTreeMap<String, i128>) -> String {
    let mut out = String::from("{");
    for (idx, (k, v)) in state.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{k}={v}");
    }
    out.push('}');
    out
}

fn format_spine_event_call(
    step: usize,
    name: &str,
    params: &[ParamDecl],
    args: &BTreeMap<String, i128>,
) -> String {
    let mut out = String::new();
    let _ = write!(out, "step {step}: {name}(");
    for (idx, param) in params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let val = args.get(&param.name).copied().unwrap_or(0);
        let _ = write!(out, "{}={val}", param.name);
    }
    out.push(')');
    out
}

fn format_spine_event_trace(trace: &[String]) -> String {
    if trace.is_empty() {
        return "<initial state>".to_string();
    }
    if trace.len() <= MAX_TRACE_ENTRIES_IN_REPORT {
        return trace.join(" -> ");
    }
    let skipped = trace.len() - MAX_TRACE_ENTRIES_IN_REPORT;
    let tail = trace[skipped..].join(" -> ");
    format!("<{skipped} earlier events omitted> -> {tail}")
}

fn build_spine_repro_cmd(design_name: &str, seed: u64, cfg: &DstConfig) -> String {
    format!(
        "gift test --dst --design {design_name} --seed {seed} --steps {} --fault-rate-bps {}",
        cfg.steps_per_seed, cfg.fault_rate_bps
    )
}

fn check_all_spine_specs(
    design: &SpineParsedDesign,
    state: &BTreeMap<String, i128>,
    initial_state: &BTreeMap<String, i128>,
    initial_sum: i128,
) -> Result<(), String> {
    let empty_args = BTreeMap::new();
    let env = SpineEvalEnv {
        state,
        args: &empty_args,
        initial_state,
        initial_sum,
    };
    for spec in &design.specs {
        match eval_spine_bool(&spec.expr, &env) {
            Ok(true) => {}
            Ok(false) => {
                return Err(format!("spec {} `{}` violated", spec.kind, spec.raw));
            }
            Err(err) => {
                return Err(format!(
                    "spec {} `{}` evaluation error: {err}",
                    spec.kind, spec.raw
                ));
            }
        }
    }
    Ok(())
}

fn run_spine_design_dst(design: &SpineParsedDesign, cfg: &DstConfig) -> TestCaseResult {
    let mut initial_state = BTreeMap::new();
    let mut initial_sum = 0i128;
    for decl in &design.state_vars {
        initial_state.insert(decl.name.clone(), decl.initial_value);
        match initial_sum.checked_add(decl.initial_value) {
            Some(sum) => initial_sum = sum,
            None => {
                return TestCaseResult {
                    name: design.name.clone(),
                    passed: false,
                    seeds_run: 0,
                    failing_seed: Some(cfg.initial_seed),
                    failure_reason: Some(format!(
                        "design `{}` initial_sum overflowed i128",
                        design.name
                    )),
                    repro_cmd: Some(build_spine_repro_cmd(&design.name, cfg.initial_seed, cfg)),
                };
            }
        }
    }

    for seed_idx in 0..cfg.num_seeds {
        let seed = cfg.initial_seed.wrapping_add(seed_idx as u64);
        let mut prng = SplitMix64::new(seed);
        let mut state = initial_state.clone();
        let mut trace: Vec<String> = Vec::new();

        if let Err(violation) = check_all_spine_specs(design, &state, &initial_state, initial_sum) {
            let reason = format!(
                "{violation} at initial state; state={}; trace=[{}]",
                format_spine_state_snapshot(&state),
                format_spine_event_trace(&trace)
            );
            return TestCaseResult {
                name: design.name.clone(),
                passed: false,
                seeds_run: seed_idx + 1,
                failing_seed: Some(seed),
                failure_reason: Some(reason),
                repro_cmd: Some(build_spine_repro_cmd(&design.name, seed, cfg)),
            };
        }

        if design.transitions.is_empty() {
            continue;
        }

        for step in 0..cfg.steps_per_seed {
            let tx_idx = (prng.next_u64() % (design.transitions.len() as u64)) as usize;
            let tx = &design.transitions[tx_idx];

            let mut args = BTreeMap::new();
            for param in &tx.params {
                let val = sample_spine_bounded_arg(&mut prng, &param.ty);
                args.insert(param.name.clone(), val);
            }

            if let Some(guard_expr) = &tx.guard {
                let env = SpineEvalEnv {
                    state: &state,
                    args: &args,
                    initial_state: &initial_state,
                    initial_sum,
                };
                match eval_spine_bool(guard_expr, &env) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(err) => {
                        let event_str = format_spine_event_call(step, &tx.name, &tx.params, &args);
                        trace.push(event_str);
                        let reason = format!(
                            "guard evaluation error in `{}`: {err}; state={}; trace=[{}]",
                            tx.name,
                            format_spine_state_snapshot(&state),
                            format_spine_event_trace(&trace)
                        );
                        return TestCaseResult {
                            name: design.name.clone(),
                            passed: false,
                            seeds_run: seed_idx + 1,
                            failing_seed: Some(seed),
                            failure_reason: Some(reason),
                            repro_cmd: Some(build_spine_repro_cmd(&design.name, seed, cfg)),
                        };
                    }
                }
            }

            let event_str = format_spine_event_call(step, &tx.name, &tx.params, &args);
            trace.push(event_str);

            let mut next_state = state.clone();
            for stmt in &tx.body {
                if !next_state.contains_key(&stmt.target) {
                    let reason = format!(
                        "assignment to undeclared state variable `{}` in `{}`; state={}; trace=[{}]",
                        stmt.target,
                        tx.name,
                        format_spine_state_snapshot(&next_state),
                        format_spine_event_trace(&trace)
                    );
                    return TestCaseResult {
                        name: design.name.clone(),
                        passed: false,
                        seeds_run: seed_idx + 1,
                        failing_seed: Some(seed),
                        failure_reason: Some(reason),
                        repro_cmd: Some(build_spine_repro_cmd(&design.name, seed, cfg)),
                    };
                }
                let env = SpineEvalEnv {
                    state: &next_state,
                    args: &args,
                    initial_state: &initial_state,
                    initial_sum,
                };
                match eval_spine_int(&stmt.expr, &env) {
                    Ok(new_val) => {
                        next_state.insert(stmt.target.clone(), new_val);
                    }
                    Err(err) => {
                        let reason = format!(
                            "transition `{}` arithmetic error updating `{}`: {err}; state={}; trace=[{}]",
                            tx.name,
                            stmt.target,
                            format_spine_state_snapshot(&next_state),
                            format_spine_event_trace(&trace)
                        );
                        return TestCaseResult {
                            name: design.name.clone(),
                            passed: false,
                            seeds_run: seed_idx + 1,
                            failing_seed: Some(seed),
                            failure_reason: Some(reason),
                            repro_cmd: Some(build_spine_repro_cmd(&design.name, seed, cfg)),
                        };
                    }
                }
            }

            state = next_state;

            if let Err(violation) =
                check_all_spine_specs(design, &state, &initial_state, initial_sum)
            {
                let reason = format!(
                    "{violation}; state={}; trace=[{}]",
                    format_spine_state_snapshot(&state),
                    format_spine_event_trace(&trace)
                );
                return TestCaseResult {
                    name: design.name.clone(),
                    passed: false,
                    seeds_run: seed_idx + 1,
                    failing_seed: Some(seed),
                    failure_reason: Some(reason),
                    repro_cmd: Some(build_spine_repro_cmd(&design.name, seed, cfg)),
                };
            }
        }
    }

    TestCaseResult {
        name: design.name.clone(),
        passed: true,
        seeds_run: cfg.num_seeds,
        failing_seed: None,
        failure_reason: None,
        repro_cmd: None,
    }
}

/// Partitions `ConservesSingle` and `ConservesPair` declarations into
/// deterministic connected components using `BTreeMap`/`BTreeSet`.
fn build_connected_conservation_groups(
    singles: &[String],
    pairs: &[(String, String)],
) -> Vec<Vec<String>> {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for v in singles {
        adj.entry(v.clone()).or_default();
    }
    for (a, b) in pairs {
        adj.entry(a.clone()).or_default().insert(b.clone());
        adj.entry(b.clone()).or_default().insert(a.clone());
    }

    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut groups: Vec<Vec<String>> = Vec::new();

    for node in adj.keys() {
        if visited.contains(node) {
            continue;
        }
        let mut stack = vec![node.clone()];
        let mut component = BTreeSet::new();
        while let Some(curr) = stack.pop() {
            if !visited.insert(curr.clone()) {
                continue;
            }
            component.insert(curr.clone());
            if let Some(neighbors) = adj.get(&curr) {
                for next in neighbors {
                    if !visited.contains(next) {
                        stack.push(next.clone());
                    }
                }
            }
        }
        groups.push(component.into_iter().collect());
    }

    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spine_driver::STAGE_5;
    use crate::{DesignOnDecl, DesignStateDecl, Span};

    const ESCROW_VAULT_SRC: &str = r#"
        design EscrowVault {
            state buyer: Int = 1000;
            state escrow: Int = 0;

            on Deposit(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
                buyer = buyer -? amt;
                escrow = escrow +? amt;
            }

            on Refund(amt: Int) when and(amt >= 1, amt <= escrow) {
                escrow = escrow -? amt;
                buyer = buyer +? amt;
            }

            spec must buyer >= 0;
            spec must escrow >= 0;
            spec conserves buyer + escrow;
        }
    "#;

    #[test]
    fn escrow_vault_passes_wall2_and_5000_dst_transitions() {
        let report =
            verify_and_simulate_design_spine("escrow_vault.gift", ESCROW_VAULT_SRC, 100, 50)
                .expect(
                    "conserving EscrowVault must pass Stage 1-5 static proof and 5,000 DST steps",
                );

        assert_eq!(report.check_report.wall2_designs_verified, 1);
        assert_eq!(report.designs_simulated, 1);
        assert_eq!(report.seeds_per_design, 100);
        assert_eq!(report.total_transitions_executed, 5_000);
        assert!(report.all_invariants_held);
        assert!(
            report
                .dst_summary
                .contains("[PASS] EscrowVault (100 seeds)"),
            "unexpected DST summary: {}",
            report.dst_summary
        );
    }

    #[test]
    fn deterministic_replay_produces_identical_reports() {
        let first =
            verify_and_simulate_design_spine("escrow_vault.gift", ESCROW_VAULT_SRC, 100, 50)
                .expect("first run must succeed");
        let second =
            verify_and_simulate_design_spine("escrow_vault.gift", ESCROW_VAULT_SRC, 100, 50)
                .expect("second run must succeed");
        assert_eq!(first, second);

        let custom_a =
            simulate_design_spine_with_seed("escrow_vault.gift", ESCROW_VAULT_SRC, 9_999, 25, 40)
                .expect("custom seed run A must succeed");
        let custom_b =
            simulate_design_spine_with_seed("escrow_vault.gift", ESCROW_VAULT_SRC, 9_999, 25, 40)
                .expect("custom seed run B must succeed");
        assert_eq!(custom_a, custom_b);
        assert_eq!(custom_a.total_transitions_executed, 1_000);
    }

    #[test]
    fn static_wall2_rejects_leaking_design_before_simulation_starts() {
        let leaking_src = r#"
            design LeakingEscrow {
                state buyer: Int = 1000;
                state escrow: Int = 0;

                on Deposit(amt: Int) when if buyer >= amt { amt > 0 } else { false } {
                    buyer = buyer -? amt;
                    escrow = escrow +? amt +? 1;
                }

                spec must buyer >= 0;
                spec must escrow >= 0;
                spec conserves buyer + escrow;
            }
        "#;

        let diags = verify_and_simulate_design_spine("leaking.gift", leaking_src, 100, 50)
            .expect_err("Wall 2 must reject leaking design statically before DST starts");
        assert!(!diags.is_empty());
        assert!(
            diags.iter().all(|d| d.code.starts_with(ERR_PREFIX_E_VER)
                && (d.stage == STAGE_5 || d.stage == "stage3_thir")),
            "expected Wall 2 E-VER-* diagnostics, got: {diags:?}"
        );

        let weak_guard_src = r#"
            design WeakGuardVault {
                state from_bal: Int = 100;
                state to_bal: Int = 0;

                on Transfer(amt: Int) when amt >= 0 {
                    from_bal = from_bal -? amt;
                    to_bal = to_bal +? amt;
                }

                spec conserves from_bal + to_bal;
            }
        "#;

        let weak_diags = verify_and_simulate_design_spine("weak.gift", weak_guard_src, 100, 50)
            .expect_err("Wall 2 must reject under-guarded design before DST starts");
        assert!(
            weak_diags.iter().any(|d| d.stage == STAGE_5
                && d.code == ERR_E_VER_NONNEG_VIOLATED
                && d.witness.is_some()),
            "expected E-VER-NONNEG-VIOLATED with witness, got: {weak_diags:?}"
        );
    }

    #[test]
    fn pure_program_without_designs_completes_with_zero_simulations() {
        let pure_src = r#"
            module demo.pure_math;

            fn add_ten(x: Int) -> Int {
                x +? 10
            }

            fn main() -> Int {
                32 |> add_ten
            }
        "#;

        let report = verify_and_simulate_design_spine("pure.gift", pure_src, 50, 20)
            .expect("pure program without designs must pass cleanly");

        assert_eq!(report.check_report.wall2_designs_verified, 0);
        assert_eq!(report.designs_simulated, 0);
        assert_eq!(report.seeds_per_design, 50);
        assert_eq!(report.total_transitions_executed, 0);
        assert!(report.all_invariants_held);
    }

    #[test]
    fn lowered_parsed_design_catches_runtime_leak_deterministically() {
        let leaky_src = r#"
            design RuntimeLeakyVault {
                state buyer: Int = 500;
                state escrow: Int = 0;

                on Deposit(amt: Int) when if buyer >= amt { amt > 0 } else { false } {
                    buyer = buyer -? amt;
                    escrow = escrow +? amt +? 1;
                }

                spec must buyer >= 0;
                spec must escrow >= 0;
                spec conserves buyer + escrow;
            }
        "#;

        let program = crate::parse(leaky_src).expect("leaky design must parse");
        assert_eq!(program.designs.len(), 1);

        let parsed = lower_design_decl_to_dst(&program.designs[0]).expect("lowering must succeed");
        let cfg = DstConfig {
            initial_seed: 7,
            num_seeds: 20,
            steps_per_seed: 30,
            fault_rate_bps: 0,
        };

        let first = run_single_design_dst(&parsed, &cfg);
        assert!(!first.passed, "DST must catch runtime conservation leak");
        let failing_seed = first
            .failing_seed
            .expect("failing run must report failing_seed");
        let reason = first
            .failure_reason
            .as_deref()
            .expect("failing run must report failure_reason");
        assert!(
            reason.contains("buyer + escrow == 500"),
            "expected conservation spec in failure reason, got: {reason}"
        );

        let replay_cfg = DstConfig::single_seed(failing_seed, cfg.steps_per_seed, 0);
        let replay = run_single_design_dst(&parsed, &replay_cfg);
        assert!(!replay.passed);
        assert_eq!(replay.failing_seed, Some(failing_seed));
        assert_eq!(replay.failure_reason.as_deref(), Some(reason));
    }

    #[test]
    fn lower_expr_to_dst_supports_general_if_and_new_ops() {
        let not_expr = Expr::UnaryNot(Box::new(Expr::BoolLit(false)));
        assert_eq!(
            lower_expr_to_dst(&not_expr).expect("UnaryNot must lower"),
            DstExpr::Unary {
                op: DstUnaryOp::Not,
                expr: Box::new(DstExpr::Bool(false)),
            }
        );

        let and_expr = Expr::BinOp {
            op: BinOp::And,
            lhs: Box::new(Expr::BoolLit(true)),
            rhs: Box::new(Expr::BoolLit(false)),
        };
        assert_eq!(
            lower_expr_to_dst(&and_expr).expect("BinOp::And must lower"),
            DstExpr::Binary {
                op: DstBinOp::And,
                lhs: Box::new(DstExpr::Bool(true)),
                rhs: Box::new(DstExpr::Bool(false)),
            }
        );

        let or_expr = Expr::BinOp {
            op: BinOp::Or,
            lhs: Box::new(Expr::BoolLit(false)),
            rhs: Box::new(Expr::BoolLit(true)),
        };
        assert_eq!(
            lower_expr_to_dst(&or_expr).expect("BinOp::Or must lower"),
            DstExpr::Binary {
                op: DstBinOp::Or,
                lhs: Box::new(DstExpr::Bool(false)),
                rhs: Box::new(DstExpr::Bool(true)),
            }
        );

        let div_expr = Expr::BinOp {
            op: BinOp::CheckedDiv,
            lhs: Box::new(Expr::IntLit(10)),
            rhs: Box::new(Expr::IntLit(3)),
        };
        assert_eq!(
            lower_expr_to_dst(&div_expr).expect("BinOp::CheckedDiv must lower"),
            DstExpr::Binary {
                op: DstBinOp::Div,
                lhs: Box::new(DstExpr::Int(10)),
                rhs: Box::new(DstExpr::Int(3)),
            }
        );

        let mod_expr = Expr::BinOp {
            op: BinOp::CheckedMod,
            lhs: Box::new(Expr::IntLit(10)),
            rhs: Box::new(Expr::IntLit(3)),
        };
        assert_eq!(
            lower_expr_to_dst(&mod_expr).expect("BinOp::CheckedMod must lower"),
            DstExpr::Binary {
                op: DstBinOp::Sub,
                lhs: Box::new(DstExpr::Int(10)),
                rhs: Box::new(DstExpr::Binary {
                    op: DstBinOp::Mul,
                    lhs: Box::new(DstExpr::Binary {
                        op: DstBinOp::Div,
                        lhs: Box::new(DstExpr::Int(10)),
                        rhs: Box::new(DstExpr::Int(3)),
                    }),
                    rhs: Box::new(DstExpr::Int(3)),
                }),
            }
        );

        let general_if = Expr::If {
            cond: Box::new(Expr::Var("c".to_string())),
            then_expr: Box::new(Expr::Var("a".to_string())),
            else_expr: Box::new(Expr::Var("b".to_string())),
        };
        assert_eq!(
            lower_expr_to_dst(&general_if).expect("general if must lower without error"),
            DstExpr::Binary {
                op: DstBinOp::Or,
                lhs: Box::new(DstExpr::Binary {
                    op: DstBinOp::And,
                    lhs: Box::new(DstExpr::Var("c".to_string())),
                    rhs: Box::new(DstExpr::Var("a".to_string())),
                }),
                rhs: Box::new(DstExpr::Binary {
                    op: DstBinOp::And,
                    lhs: Box::new(DstExpr::Unary {
                        op: DstUnaryOp::Not,
                        expr: Box::new(DstExpr::Var("c".to_string())),
                    }),
                    rhs: Box::new(DstExpr::Var("b".to_string())),
                }),
            }
        );
    }

    #[test]
    fn spine_dst_evaluates_general_if_div_mod_and_logical_ops_safely() {
        let mut state = BTreeMap::new();
        state.insert("a".to_string(), 10);
        state.insert("b".to_string(), 0);
        let args = BTreeMap::new();
        let env = SpineEvalEnv {
            state: &state,
            args: &args,
            initial_state: &state,
            initial_sum: 10,
        };

        // Safe div-by-zero and mod-by-zero return Err instead of panicking.
        let div_zero = lower_expr_to_spine_dst(&Expr::BinOp {
            op: BinOp::CheckedDiv,
            lhs: Box::new(Expr::Var("a".to_string())),
            rhs: Box::new(Expr::Var("b".to_string())),
        })
        .expect("div lowers");
        assert_eq!(
            eval_spine_dst_expr(&div_zero, &env),
            Err(SpineEvalError::DivisionByZero)
        );

        let mod_zero = lower_expr_to_spine_dst(&Expr::BinOp {
            op: BinOp::CheckedMod,
            lhs: Box::new(Expr::Var("a".to_string())),
            rhs: Box::new(Expr::Var("b".to_string())),
        })
        .expect("mod lowers");
        assert_eq!(
            eval_spine_dst_expr(&mod_zero, &env),
            Err(SpineEvalError::ModuloByZero)
        );

        // Guarded general `if` short-circuits and avoids div-by-zero when b == 0.
        let guarded_div = lower_expr_to_spine_dst(&Expr::If {
            cond: Box::new(Expr::BinOp {
                op: BinOp::Ne,
                lhs: Box::new(Expr::Var("b".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }),
            then_expr: Box::new(Expr::BinOp {
                op: BinOp::CheckedDiv,
                lhs: Box::new(Expr::Var("a".to_string())),
                rhs: Box::new(Expr::Var("b".to_string())),
            }),
            else_expr: Box::new(Expr::IntLit(0)),
        })
        .expect("guarded if lowers");
        assert_eq!(
            eval_spine_dst_expr(&guarded_div, &env),
            Ok(SpineEvalValue::Int(0))
        );

        // Short-circuit `&&`, `||`, and unary `!` avoid div/mod-by-zero.
        let short_and = lower_expr_to_spine_dst(&Expr::BinOp {
            op: BinOp::And,
            lhs: Box::new(Expr::UnaryNot(Box::new(Expr::BinOp {
                op: BinOp::Eq,
                lhs: Box::new(Expr::Var("b".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }))),
            rhs: Box::new(Expr::BinOp {
                op: BinOp::Gt,
                lhs: Box::new(Expr::BinOp {
                    op: BinOp::CheckedDiv,
                    lhs: Box::new(Expr::Var("a".to_string())),
                    rhs: Box::new(Expr::Var("b".to_string())),
                }),
                rhs: Box::new(Expr::IntLit(0)),
            }),
        })
        .expect("short_and lowers");
        assert_eq!(
            eval_spine_dst_expr(&short_and, &env),
            Ok(SpineEvalValue::Bool(false))
        );

        let short_or = lower_expr_to_spine_dst(&Expr::BinOp {
            op: BinOp::Or,
            lhs: Box::new(Expr::BinOp {
                op: BinOp::Eq,
                lhs: Box::new(Expr::Var("b".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }),
            rhs: Box::new(Expr::BinOp {
                op: BinOp::Eq,
                lhs: Box::new(Expr::BinOp {
                    op: BinOp::CheckedMod,
                    lhs: Box::new(Expr::Var("a".to_string())),
                    rhs: Box::new(Expr::Var("b".to_string())),
                }),
                rhs: Box::new(Expr::IntLit(0)),
            }),
        })
        .expect("short_or lowers");
        assert_eq!(
            eval_spine_dst_expr(&short_or, &env),
            Ok(SpineEvalValue::Bool(true))
        );

        // Non-zero divisor evaluates CheckedDiv and CheckedMod accurately.
        let mut nonzero_state = BTreeMap::new();
        nonzero_state.insert("a".to_string(), 10);
        nonzero_state.insert("b".to_string(), 3);
        let nonzero_env = SpineEvalEnv {
            state: &nonzero_state,
            args: &args,
            initial_state: &nonzero_state,
            initial_sum: 13,
        };
        assert_eq!(
            eval_spine_dst_expr(&div_zero, &nonzero_env),
            Ok(SpineEvalValue::Int(3))
        );
        assert_eq!(
            eval_spine_dst_expr(&mod_zero, &nonzero_env),
            Ok(SpineEvalValue::Int(1))
        );
    }

    #[test]
    fn spine_dst_simulates_design_with_general_value_if_updates() {
        let span = Span::new(0, 0, 1, 1);
        let cap_expr = Expr::If {
            cond: Box::new(Expr::BinOp {
                op: BinOp::Gt,
                lhs: Box::new(Expr::Var("amt".to_string())),
                rhs: Box::new(Expr::IntLit(100)),
            }),
            then_expr: Box::new(Expr::IntLit(100)),
            else_expr: Box::new(Expr::Var("amt".to_string())),
        };
        let design = DesignDecl {
            name: "CappedEscrow".to_string(),
            states: vec![
                DesignStateDecl {
                    name: "buyer".to_string(),
                    ty: Type::Int,
                    init: 1000,
                    span,
                },
                DesignStateDecl {
                    name: "escrow".to_string(),
                    ty: Type::Int,
                    init: 0,
                    span,
                },
            ],
            transitions: vec![DesignOnDecl {
                cmd_name: "Deposit".to_string(),
                param_name: "amt".to_string(),
                param_ty: Type::Int,
                guard: Some(Expr::BinOp {
                    op: BinOp::And,
                    lhs: Box::new(Expr::BinOp {
                        op: BinOp::Gt,
                        lhs: Box::new(Expr::Var("amt".to_string())),
                        rhs: Box::new(Expr::IntLit(0)),
                    }),
                    rhs: Box::new(Expr::BinOp {
                        op: BinOp::Le,
                        lhs: Box::new(cap_expr.clone()),
                        rhs: Box::new(Expr::Var("buyer".to_string())),
                    }),
                }),
                updates: vec![
                    (
                        "buyer".to_string(),
                        Expr::BinOp {
                            op: BinOp::CheckedSub,
                            lhs: Box::new(Expr::Var("buyer".to_string())),
                            rhs: Box::new(cap_expr.clone()),
                        },
                    ),
                    (
                        "escrow".to_string(),
                        Expr::BinOp {
                            op: BinOp::CheckedAdd,
                            lhs: Box::new(Expr::Var("escrow".to_string())),
                            rhs: Box::new(cap_expr),
                        },
                    ),
                ],
                span,
            }],
            specs: vec![
                DesignSpecItem::ConservesPair("buyer".to_string(), "escrow".to_string()),
                DesignSpecItem::Must(Expr::BinOp {
                    op: BinOp::Ge,
                    lhs: Box::new(Expr::Var("buyer".to_string())),
                    rhs: Box::new(Expr::IntLit(0)),
                }),
            ],
            span,
        };

        assert!(design_has_general_if(&design));
        let lowered =
            lower_design_decl_to_spine_dst(&design).expect("general-if design must lower");
        let cfg = DstConfig {
            initial_seed: 1,
            num_seeds: 25,
            steps_per_seed: 40,
            fault_rate_bps: 0,
        };
        let res = run_spine_design_dst(&lowered, &cfg);
        assert!(res.passed, "expected CappedEscrow DST pass, got: {res:?}");
        assert_eq!(res.seeds_run, 25);
    }
}
