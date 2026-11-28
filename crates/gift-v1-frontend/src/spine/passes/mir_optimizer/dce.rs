//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Pass 4: Backward liveness analysis & Dead Code Elimination (DCE).

use std::collections::BTreeSet;

use crate::{Block, Expr, Stmt};

use super::analysis::{collect_block_reads, collect_expr_reads, is_expr_pure};
use super::P1MirOptimizationReport;

// ============================================================================
// Pass 4: DCE (Backward Liveness Analysis & Dead Code Elimination)
// ============================================================================

fn dce_nested_expr(
    expr: &mut Expr,
    live_out: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    removed: &mut usize,
) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            dce_nested_expr(inner, live_out, pure_fns, removed)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            let l_changed = dce_nested_expr(lhs, live_out, pure_fns, removed);
            let r_changed = dce_nested_expr(rhs, live_out, pure_fns, removed);
            l_changed || r_changed
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let c_changed = dce_nested_expr(cond, live_out, pure_fns, removed);
            let t_changed = dce_nested_expr(then_expr, live_out, pure_fns, removed);
            let e_changed = dce_nested_expr(else_expr, live_out, pure_fns, removed);
            c_changed || t_changed || e_changed
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            let mut changed = false;
            for arg in args {
                if dce_nested_expr(arg, live_out, pure_fns, removed) {
                    changed = true;
                }
            }
            changed
        }
        Expr::RecordLit { fields, .. } => {
            let mut changed = false;
            for (_, fexpr) in fields {
                if dce_nested_expr(fexpr, live_out, pure_fns, removed) {
                    changed = true;
                }
            }
            changed
        }
        Expr::FieldAccess { target, .. } => dce_nested_expr(target, live_out, pure_fns, removed),
        Expr::Match { scrutinee, arms } => {
            let mut changed = dce_nested_expr(scrutinee, live_out, pure_fns, removed);
            for arm in arms {
                if dce_nested_expr(&mut arm.body, live_out, pure_fns, removed) {
                    changed = true;
                }
            }
            changed
        }
        Expr::Block(block) => {
            let mut changed = dce_block_fixed_point(block, live_out, pure_fns, removed);
            // Prune trivial single-expression wrapper block `{ tail }` once all dead statements are gone.
            if block.stmts.is_empty()
                && let Some(tail) = block.tail.take()
            {
                *expr = *tail;
                *removed = removed.saturating_add(1);
                changed = true;
            }
            changed
        }
    }
}

/// Runs a single backward liveness sweep over `block`, returning the set of
/// variables live at entry to `block` and whether any statement or dead block was eliminated.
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
        let keep_len = ret_idx.saturating_add(1);
        let trailing = block.stmts.len().saturating_sub(keep_len);
        if trailing > 0 {
            block.stmts.truncate(keep_len);
            *removed = removed.saturating_add(trailing);
            changed = true;
        }
        if block.tail.is_some() {
            block.tail = None;
            *removed = removed.saturating_add(1);
            changed = true;
        }
    }

    // 2. Initialize backward live set from live_out + block.tail.
    let mut live = live_out.clone();
    if let Some(tail) = block.tail.as_deref_mut() {
        if dce_nested_expr(tail, &live, pure_fns, removed) {
            changed = true;
        }
        collect_expr_reads(tail, &mut live);
    }

    // 3. Sweep statements in reverse order.
    let mut kept_rev = Vec::with_capacity(block.stmts.len());
    let empty_live = BTreeSet::new();
    for mut stmt in std::mem::take(&mut block.stmts).into_iter().rev() {
        match &mut stmt {
            Stmt::Return { value, .. } => {
                if dce_nested_expr(value, &empty_live, pure_fns, removed) {
                    changed = true;
                }
                live.clear();
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if !live.contains(name) && is_expr_pure(value, pure_fns) {
                    *removed = removed.saturating_add(1);
                    changed = true;
                    continue;
                }
                live.remove(name);
                if dce_nested_expr(value, &live, pure_fns, removed) {
                    changed = true;
                }
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                if !live.contains(name) && is_expr_pure(value, pure_fns) {
                    *removed = removed.saturating_add(1);
                    changed = true;
                    continue;
                }
                live.remove(name);
                if dce_nested_expr(value, &live, pure_fns, removed) {
                    changed = true;
                }
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                if is_expr_pure(expr, pure_fns) {
                    *removed = removed.saturating_add(1);
                    changed = true;
                    continue;
                }
                if dce_nested_expr(expr, &live, pure_fns, removed) {
                    changed = true;
                }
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
                    *removed = removed.saturating_add(1);
                    changed = true;
                    continue;
                }

                for v in body_live_in {
                    if v != *var {
                        live.insert(v);
                    }
                }
                if dce_nested_expr(start, &live, pure_fns, removed) {
                    changed = true;
                }
                if dce_nested_expr(end, &live, pure_fns, removed) {
                    changed = true;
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
    live_out: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    removed: &mut usize,
) -> bool {
    let mut any_changed = false;
    loop {
        let (_, changed) = dce_block_pass(block, live_out, pure_fns, removed);
        if !changed {
            break;
        }
        any_changed = true;
    }
    any_changed
}

pub(super) fn run_dce_fn(
    body: &mut Block,
    pure_fns: &BTreeSet<String>,
    report: &mut P1MirOptimizationReport,
) {
    let exit_live = BTreeSet::new();
    let _ = dce_block_fixed_point(
        body,
        &exit_live,
        pure_fns,
        &mut report.dce_removed_stmts,
    );
}
