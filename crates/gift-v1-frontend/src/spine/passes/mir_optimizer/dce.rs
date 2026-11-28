//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Pass 4: Backward liveness analysis & Dead Code Elimination (DCE).

use std::collections::BTreeSet;

use crate::{BinOp, Block, Expr, Stmt};

use super::analysis::{collect_block_reads, collect_expr_reads, is_expr_pure};
use super::P1MirOptimizationReport;

// ============================================================================
// Pass 4: DCE (Backward Liveness Analysis & Dead Code Elimination)
// ============================================================================

fn dce_nested_expr(expr: &mut Expr, pure_fns: &BTreeSet<String>, removed: &mut usize) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => dce_nested_expr(inner, pure_fns, removed),
        Expr::BinOp { lhs, rhs, .. } => {
            dce_nested_expr(lhs, pure_fns, removed);
            dce_nested_expr(rhs, pure_fns, removed);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            dce_nested_expr(cond, pure_fns, removed);
            dce_nested_expr(then_expr, pure_fns, removed);
            dce_nested_expr(else_expr, pure_fns, removed);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                dce_nested_expr(arg, pure_fns, removed);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                dce_nested_expr(fexpr, pure_fns, removed);
            }
        }
        Expr::FieldAccess { target, .. } => dce_nested_expr(target, pure_fns, removed),
        Expr::Match { scrutinee, arms } => {
            dce_nested_expr(scrutinee, pure_fns, removed);
            for arm in arms {
                dce_nested_expr(&mut arm.body, pure_fns, removed);
            }
        }
        Expr::Block(block) => {
            let mut empty_exit = BTreeSet::new();
            dce_block_fixed_point(block, &mut empty_exit, pure_fns, removed);
        }
    }
}

/// Runs a single backward liveness sweep over `block`, returning the set of
/// variables live at entry to `block` and whether any statement was eliminated.
fn dce_block_pass(
    block: &mut Block,
    live_out: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    removed: &mut usize,
) -> (BTreeSet<String>, bool) {
    let mut changed = false;

    // 1. Eliminate unreachable statements strictly following an unconditional Return.
    if let Some(ret_idx) = block
        .stmts
        .iter()
        .position(|s| matches!(s, Stmt::Return { .. }))
    {
        let trailing = block.stmts.len().saturating_sub(ret_idx + 1);
        if trailing > 0 {
            block.stmts.truncate(ret_idx + 1);
            *removed += trailing;
            changed = true;
        }
        if block.tail.is_some() {
            block.tail = None;
            changed = true;
        }
    }

    // 2. Initialize backward live set from live_out + block.tail.
    let mut live = live_out.clone();
    if let Some(tail) = block.tail.as_deref_mut() {
        dce_nested_expr(tail, pure_fns, removed);
        collect_expr_reads(tail, &mut live);
    }

    // 3. Sweep statements in reverse order.
    let mut kept_rev = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts).into_iter().rev() {
        match &mut stmt {
            Stmt::Return { value, .. } => {
                dce_nested_expr(value, pure_fns, removed);
                live.clear();
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if !live.contains(name) && is_expr_pure(value, pure_fns) {
                    *removed += 1;
                    changed = true;
                    continue;
                }
                dce_nested_expr(value, pure_fns, removed);
                live.remove(name);
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                if !live.contains(name) && is_expr_pure(value, pure_fns) {
                    *removed += 1;
                    changed = true;
                    continue;
                }
                dce_nested_expr(value, pure_fns, removed);
                live.remove(name);
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                if is_expr_pure(expr, pure_fns) {
                    *removed += 1;
                    changed = true;
                    continue;
                }
                dce_nested_expr(expr, pure_fns, removed);
                collect_expr_reads(expr, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                // Compute fixed-point loop exit liveness: variables live after the
                // loop OR carried around the back-edge into the next iteration.
                let mut loop_live = live.clone();
                let mut body_reads = BTreeSet::new();
                collect_block_reads(body, &mut body_reads);
                body_reads.remove(var);
                loop_live.extend(body_reads);

                let (body_live_in, body_changed) =
                    dce_block_pass(body, &loop_live, pure_fns, removed);
                if body_changed {
                    changed = true;
                }

                if body.stmts.is_empty()
                    && body.tail.is_none()
                    && is_expr_pure(start, pure_fns)
                    && is_expr_pure(end, pure_fns)
                {
                    *removed += 1;
                    changed = true;
                    continue;
                }

                dce_nested_expr(start, pure_fns, removed);
                dce_nested_expr(end, pure_fns, removed);

                for v in body_live_in {
                    if v != *var {
                        live.insert(v);
                    }
                }
                collect_expr_reads(start, &mut live);
                collect_expr_reads(end, &mut live);
                kept_rev.push(stmt);
            }
        }
    }

    kept_rev.reverse();
    block.stmts = kept_rev;
    (live, changed)
}

fn dce_block_fixed_point(
    block: &mut Block,
    live_out: &mut BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    removed: &mut usize,
) {
    loop {
        let (_, changed) = dce_block_pass(block, live_out, pure_fns, removed);
        if !changed {
            break;
        }
    }
}

pub(super) fn run_dce_fn(body: &mut Block, pure_fns: &BTreeSet<String>, report: &mut P1MirOptimizationReport) {
    let mut exit_live = BTreeSet::new();
    dce_block_fixed_point(
        body,
        &mut exit_live,
        pure_fns,
        &mut report.dce_removed_stmts,
    );
}
