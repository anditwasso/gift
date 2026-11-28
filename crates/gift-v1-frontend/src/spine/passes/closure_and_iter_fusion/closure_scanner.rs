// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Block, Expr, Stmt};

use super::pipeline_helpers::last_segment;
use super::type_context::{ProgramTypeContext, ScopeEnv};

// ============================================================================
// Closure Detection & Free-Variable Usage Scanner
// ============================================================================

#[derive(Debug, Default)]
pub(super) struct VarUsage {
    pub(super) is_read: bool,
    pub(super) is_mutated: bool,
    pub(super) is_consumed: bool,
    pub(super) clone_calls: usize,
}

pub(super) fn unwrap_dyn_fn_box(expr: &Expr) -> Option<&Expr> {
    if let Expr::Call { name, args } = expr {
        let is_box_wrapper = matches!(
            name.as_str(),
            "Box::new" | "box_dyn_fn" | "dyn_fn" | "to_dyn_fn" | "boxed_closure" | "box_closure"
        );
        if is_box_wrapper && args.len() == 1 {
            return Some(&args[0]);
        }
    }
    None
}

pub(super) fn extract_explicit_closure(expr: &Expr) -> Option<(Vec<String>, &Expr)> {
    let Expr::Call { name, args } = expr else {
        return None;
    };
    let is_closure_ctor = matches!(
        name.as_str(),
        "closure" | "lambda" | "fn" | "__closure" | "__lambda"
    ) || name.starts_with("closure_")
        || name.starts_with("__closure_");
    if !is_closure_ctor || args.is_empty() {
        return None;
    }

    if args.len() == 1 {
        return Some((Vec::new(), &args[0]));
    }

    let mut params = Vec::new();
    for param_arg in &args[..args.len() - 1] {
        match param_arg {
            Expr::Var(p) => params.push(p.clone()),
            Expr::StrLit(p) => params.push(p.clone()),
            _ => return None,
        }
    }
    Some((params, &args[args.len() - 1]))
}

pub(super) fn detect_direct_clone_source(expr: &Expr) -> Option<String> {
    if let Expr::Call { name, args } = expr {
        if name == "clone"
            && args.len() == 1
            && let Expr::Var(src) = &args[0]
        {
            return Some(src.clone());
        }
        if let Some(target) = name.strip_suffix(".clone")
            && args.is_empty()
            && !target.is_empty()
        {
            return Some(target.to_string());
        }
    }
    None
}

pub(super) fn scan_closure_body(
    expr: &Expr,
    ctx: &ProgramTypeContext,
    env: &ScopeEnv,
    local_bound: &mut BTreeSet<String>,
    usage_map: &mut BTreeMap<String, VarUsage>,
    in_return_pos: bool,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}

        Expr::Var(name) => {
            if is_captured_free_var(name, ctx, env, local_bound) {
                let entry = usage_map.entry(name.clone()).or_default();
                entry.is_read = true;
                if in_return_pos {
                    let is_copy = env.lookup(name).is_some_and(|v| v.is_copy);
                    if !is_copy {
                        entry.is_consumed = true;
                    }
                }
            }
        }

        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            scan_closure_body(inner, ctx, env, local_bound, usage_map, false);
        }

        Expr::BinOp { lhs, rhs, .. } => {
            scan_closure_body(lhs, ctx, env, local_bound, usage_map, false);
            scan_closure_body(rhs, ctx, env, local_bound, usage_map, false);
        }

        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            scan_closure_body(cond, ctx, env, local_bound, usage_map, false);
            scan_closure_body(then_expr, ctx, env, local_bound, usage_map, in_return_pos);
            scan_closure_body(else_expr, ctx, env, local_bound, usage_map, in_return_pos);
        }

        Expr::Call { name, args } => {
            // Check explicit `clone(v)` or `v.clone()`.
            if name == "clone"
                && args.len() == 1
                && let Expr::Var(v) = &args[0]
                && is_captured_free_var(v, ctx, env, local_bound)
            {
                let entry = usage_map.entry(v.clone()).or_default();
                entry.is_read = true;
                entry.clone_calls += 1;
                return;
            }
            if let Some(target) = name.strip_suffix(".clone")
                && args.is_empty()
                && is_captured_free_var(target, ctx, env, local_bound)
            {
                let entry = usage_map.entry(target.to_string()).or_default();
                entry.is_read = true;
                entry.clone_calls += 1;
                return;
            }

            // Check dotted method calls like `v.push(x)` (mutating) or `v.into_iter()` (consuming)
            // or `v.len()` (read-only).
            if let Some((target, method)) = name.rsplit_once('.')
                && is_captured_free_var(target, ctx, env, local_bound)
            {
                let entry = usage_map.entry(target.to_string()).or_default();
                if is_mutating_op(method) {
                    entry.is_mutated = true;
                } else if is_consuming_op(method) {
                    entry.is_consumed = true;
                } else {
                    entry.is_read = true;
                }
            }

            // Check free-function mutating or consuming calls where arg[0] is the target variable.
            let op_tail = last_segment(name);
            if is_mutating_op(op_tail) {
                if let Some(Expr::Var(target)) = args.first()
                    && is_captured_free_var(target, ctx, env, local_bound)
                {
                    usage_map.entry(target.clone()).or_default().is_mutated = true;
                    for rest in &args[1..] {
                        scan_closure_body(rest, ctx, env, local_bound, usage_map, false);
                    }
                    return;
                }
            } else if is_consuming_op(op_tail)
                && let Some(Expr::Var(target)) = args.first()
                && is_captured_free_var(target, ctx, env, local_bound)
            {
                usage_map.entry(target.clone()).or_default().is_consumed = true;
                for rest in &args[1..] {
                    scan_closure_body(rest, ctx, env, local_bound, usage_map, false);
                }
                return;
            }

            for arg in args {
                scan_closure_body(arg, ctx, env, local_bound, usage_map, false);
            }
        }

        Expr::Perform { args, .. } => {
            for arg in args {
                scan_closure_body(arg, ctx, env, local_bound, usage_map, false);
            }
        }

        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                scan_closure_body(val, ctx, env, local_bound, usage_map, in_return_pos);
            }
        }

        Expr::FieldAccess { target, .. } => {
            scan_closure_body(target, ctx, env, local_bound, usage_map, false);
        }

        Expr::Match { scrutinee, arms } => {
            scan_closure_body(scrutinee, ctx, env, local_bound, usage_map, false);
            for arm in arms {
                scan_closure_body(&arm.body, ctx, env, local_bound, usage_map, in_return_pos);
            }
        }

        Expr::Block(block) => {
            scan_closure_block(block, ctx, env, local_bound, usage_map, in_return_pos);
        }
    }
}

fn scan_closure_block(
    block: &Block,
    ctx: &ProgramTypeContext,
    env: &ScopeEnv,
    local_bound: &mut BTreeSet<String>,
    usage_map: &mut BTreeMap<String, VarUsage>,
    in_return_pos: bool,
) {
    let mut newly_bound = Vec::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                scan_closure_body(value, ctx, env, local_bound, usage_map, false);
                if local_bound.insert(name.clone()) {
                    newly_bound.push(name.clone());
                }
            }
            Stmt::Assign { name, value, .. } => {
                scan_closure_body(value, ctx, env, local_bound, usage_map, false);
                if is_captured_free_var(name, ctx, env, local_bound) {
                    usage_map.entry(name.clone()).or_default().is_mutated = true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                scan_closure_body(start, ctx, env, local_bound, usage_map, false);
                scan_closure_body(end, ctx, env, local_bound, usage_map, false);
                let inserted = local_bound.insert(var.clone());
                scan_closure_block(body, ctx, env, local_bound, usage_map, false);
                if inserted {
                    local_bound.remove(var);
                }
            }
            Stmt::Return { value, .. } => {
                scan_closure_body(value, ctx, env, local_bound, usage_map, true);
            }
            Stmt::Expr { expr, .. } => {
                scan_closure_body(expr, ctx, env, local_bound, usage_map, false);
            }
        }
    }

    if let Some(tail) = &block.tail {
        scan_closure_body(tail, ctx, env, local_bound, usage_map, in_return_pos);
    }

    for name in newly_bound {
        local_bound.remove(&name);
    }
}

fn is_captured_free_var(
    name: &str,
    ctx: &ProgramTypeContext,
    env: &ScopeEnv,
    local_bound: &BTreeSet<String>,
) -> bool {
    !local_bound.contains(name) && env.lookup(name).is_some() && !ctx.is_global_symbol(name)
}

fn is_mutating_op(op: &str) -> bool {
    matches!(
        op,
        "push"
            | "insert"
            | "remove"
            | "pop"
            | "clear"
            | "set"
            | "append"
            | "swap"
            | "extend"
            | "truncate"
            | "vec_push"
            | "map_insert"
    )
}

fn is_consuming_op(op: &str) -> bool {
    matches!(
        op,
        "drop"
            | "consume"
            | "move"
            | "into_iter"
            | "into_inner"
            | "into_bytes"
            | "send"
            | "take_ownership"
            | "finalize"
    )
}

