//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Pass 3: Loop-Invariant Code Motion (LICM) for bounded `for` loops.

use std::collections::BTreeSet;

use crate::{BinOp, Block, Expr, Span, Stmt};

use super::analysis::{collect_assigned_vars_block, collect_block_reads, is_expr_pure};
use super::P1MirOptimizationReport;

// ============================================================================
// Pass 3: LICM (Loop-Invariant Code Motion for Bounded `for` Loops)
// ============================================================================

fn is_nontrivial_hoistable_expr(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::UnaryNeg(_)
            | Expr::UnaryNot(_)
            | Expr::BinOp { .. }
            | Expr::FieldAccess { .. }
            | Expr::RecordLit { .. }
            | Expr::Call { .. }
            | Expr::If { .. }
            | Expr::Match { .. }
    )
}

fn expr_avoids_vars(expr: &Expr, variant_vars: &BTreeSet<String>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => true,
        Expr::Var(name) => !variant_vars.contains(name),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => expr_avoids_vars(inner, variant_vars),
        Expr::BinOp { lhs, rhs, .. } => {
            expr_avoids_vars(lhs, variant_vars) && expr_avoids_vars(rhs, variant_vars)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_avoids_vars(cond, variant_vars)
                && expr_avoids_vars(then_expr, variant_vars)
                && expr_avoids_vars(else_expr, variant_vars)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            args.iter().all(|a| expr_avoids_vars(a, variant_vars))
        }
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .all(|(_, e)| expr_avoids_vars(e, variant_vars)),
        Expr::FieldAccess { target, .. } => expr_avoids_vars(target, variant_vars),
        Expr::Match { scrutinee, arms } => {
            expr_avoids_vars(scrutinee, variant_vars)
                && arms.iter().all(|a| expr_avoids_vars(&a.body, variant_vars))
        }
        Expr::Block(block) => {
            let mut reads = BTreeSet::new();
            collect_block_reads(block, &mut reads);
            reads.iter().all(|v| !variant_vars.contains(v))
        }
    }
}

fn expr_is_loop_invariant(
    expr: &Expr,
    variant_vars: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
) -> bool {
    is_expr_pure(expr, pure_fns) && expr_avoids_vars(expr, variant_vars)
}

/// Computes the fixed-point set of loop-variant variables inside `body`:
/// the induction variable, any assigned variable, and any local binding whose
/// initializer depends on a variant variable or is impure.
fn compute_loop_variant_vars(
    loop_var: &str,
    body: &Block,
    pure_fns: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut variant = BTreeSet::new();
    variant.insert(loop_var.to_string());
    collect_assigned_vars_block(body, &mut variant);

    loop {
        let mut changed = false;
        for stmt in &body.stmts {
            match stmt {
                Stmt::Let { name, value, .. } => {
                    if !variant.contains(name) && !expr_is_loop_invariant(value, &variant, pure_fns)
                    {
                        variant.insert(name.clone());
                        changed = true;
                    }
                }
                Stmt::Var { name, .. } => {
                    // Mutable loop-local `var` is conservatively treated as variant
                    // if reassigned; if not reassigned, check initializer purity/invariance.
                    if !variant.contains(name) {
                        variant.insert(name.clone());
                        changed = true;
                    }
                }
                Stmt::For { var, .. } => {
                    if variant.insert(var.clone()) {
                        changed = true;
                    }
                }
                Stmt::Assign { .. } | Stmt::Return { .. } | Stmt::Expr { .. } => {}
            }
        }
        if !changed {
            break;
        }
    }
    variant
}

fn hoist_subexprs_in_expr(
    expr: &mut Expr,
    variant_vars: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    hoisted: &mut Vec<Stmt>,
    next_id: &mut u32,
    hoisted_count: &mut usize,
    span: Span,
) {
    // Hoist maximal non-trivial invariant subexpression directly.
    if is_nontrivial_hoistable_expr(expr) && expr_is_loop_invariant(expr, variant_vars, pure_fns) {
        let temp_name = format!("__licm_{}", *next_id);
        *next_id += 1;
        let orig = std::mem::replace(expr, Expr::Var(temp_name.clone()));
        hoisted.push(Stmt::Let {
            name: temp_name,
            ty: None,
            value: orig,
            span,
        });
        *hoisted_count += 1;
        return;
    }

    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            hoist_subexprs_in_expr(
                inner,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            hoist_subexprs_in_expr(
                lhs,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            hoist_subexprs_in_expr(
                rhs,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            hoist_subexprs_in_expr(
                cond,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            hoist_subexprs_in_expr(
                then_expr,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            hoist_subexprs_in_expr(
                else_expr,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                hoist_subexprs_in_expr(
                    arg,
                    variant_vars,
                    pure_fns,
                    hoisted,
                    next_id,
                    hoisted_count,
                    span,
                );
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                hoist_subexprs_in_expr(
                    fexpr,
                    variant_vars,
                    pure_fns,
                    hoisted,
                    next_id,
                    hoisted_count,
                    span,
                );
            }
        }
        Expr::FieldAccess { target, .. } => {
            hoist_subexprs_in_expr(
                target,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::Match { scrutinee, arms } => {
            hoist_subexprs_in_expr(
                scrutinee,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            for arm in arms {
                hoist_subexprs_in_expr(
                    &mut arm.body,
                    variant_vars,
                    pure_fns,
                    hoisted,
                    next_id,
                    hoisted_count,
                    span,
                );
            }
        }
        Expr::Block(_) => {}
    }
}

fn licm_block(
    block: &mut Block,
    pure_fns: &BTreeSet<String>,
    next_id: &mut u32,
    hoisted_count: &mut usize,
) {
    let mut new_stmts = Vec::with_capacity(block.stmts.len());

    for mut stmt in std::mem::take(&mut block.stmts) {
        match &mut stmt {
            Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => {
                // Process nested blocks/loops innermost-first so invariants can bubble out.
                licm_expr(start, pure_fns, next_id, hoisted_count);
                licm_expr(end, pure_fns, next_id, hoisted_count);
                licm_block(body, pure_fns, next_id, hoisted_count);

                let variant_vars = compute_loop_variant_vars(var, body, pure_fns);
                let mut hoisted_before_loop = Vec::new();
                let mut remaining_body_stmts = Vec::with_capacity(body.stmts.len());
                let loop_span = *span;

                for mut inner_stmt in std::mem::take(&mut body.stmts) {
                    match &mut inner_stmt {
                        Stmt::Let { name, value, .. } => {
                            if !variant_vars.contains(name)
                                && expr_is_loop_invariant(value, &variant_vars, pure_fns)
                            {
                                hoisted_before_loop.push(inner_stmt);
                                *hoisted_count += 1;
                                continue;
                            }
                            hoist_subexprs_in_expr(
                                value,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                        Stmt::Var { value, .. }
                        | Stmt::Assign { value, .. }
                        | Stmt::Return { value, .. } => {
                            hoist_subexprs_in_expr(
                                value,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                        Stmt::Expr { expr, .. } => {
                            hoist_subexprs_in_expr(
                                expr,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                        Stmt::For {
                            start: inner_start,
                            end: inner_end,
                            ..
                        } => {
                            hoist_subexprs_in_expr(
                                inner_start,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            hoist_subexprs_in_expr(
                                inner_end,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                    }
                }
                body.stmts = remaining_body_stmts;
                if let Some(tail) = body.tail.as_deref_mut() {
                    hoist_subexprs_in_expr(
                        tail,
                        &variant_vars,
                        pure_fns,
                        &mut hoisted_before_loop,
                        next_id,
                        hoisted_count,
                        loop_span,
                    );
                }

                new_stmts.extend(hoisted_before_loop);
                new_stmts.push(stmt);
            }
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                licm_expr(value, pure_fns, next_id, hoisted_count);
                new_stmts.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                licm_expr(expr, pure_fns, next_id, hoisted_count);
                new_stmts.push(stmt);
            }
        }
    }

    block.stmts = new_stmts;
    if let Some(tail) = block.tail.as_deref_mut() {
        licm_expr(tail, pure_fns, next_id, hoisted_count);
    }
}

fn licm_expr(
    expr: &mut Expr,
    pure_fns: &BTreeSet<String>,
    next_id: &mut u32,
    hoisted_count: &mut usize,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            licm_expr(inner, pure_fns, next_id, hoisted_count);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            licm_expr(lhs, pure_fns, next_id, hoisted_count);
            licm_expr(rhs, pure_fns, next_id, hoisted_count);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            licm_expr(cond, pure_fns, next_id, hoisted_count);
            licm_expr(then_expr, pure_fns, next_id, hoisted_count);
            licm_expr(else_expr, pure_fns, next_id, hoisted_count);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                licm_expr(arg, pure_fns, next_id, hoisted_count);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                licm_expr(fexpr, pure_fns, next_id, hoisted_count);
            }
        }
        Expr::FieldAccess { target, .. } => {
            licm_expr(target, pure_fns, next_id, hoisted_count);
        }
        Expr::Match { scrutinee, arms } => {
            licm_expr(scrutinee, pure_fns, next_id, hoisted_count);
            for arm in arms {
                licm_expr(&mut arm.body, pure_fns, next_id, hoisted_count);
            }
        }
        Expr::Block(block) => {
            licm_block(block, pure_fns, next_id, hoisted_count);
        }
    }
}

pub(super) fn run_licm_fn(
    body: &mut Block,
    pure_fns: &BTreeSet<String>,
    report: &mut P1MirOptimizationReport,
) {
    let mut next_id: u32 = 0;
    licm_block(body, pure_fns, &mut next_id, &mut report.hoisted_invariants);
}
