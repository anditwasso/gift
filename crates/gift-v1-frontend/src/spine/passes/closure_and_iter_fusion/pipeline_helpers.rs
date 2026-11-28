// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{BinOp, Block, Expr, Program, Stmt};

use super::analyzer::{CallbackSite, RawPipeline};
use super::ast_utils::render_expr;
use super::closure_scanner::{extract_explicit_closure, unwrap_dyn_fn_box};
use super::{
    EffectPurityLattice, FusedIterStage, FusionGateRejection, IterStageKind, IterTerminalKind,
};

// ============================================================================
// Monotone Effect-Purity Lattice & Interprocedural Worklist (O(V + E))
// ============================================================================

fn classify_builtin_call_purity(name: &str) -> EffectPurityLattice {
    match last_segment(name) {
        "write"
        | "print"
        | "println"
        | "eprint"
        | "eprintln"
        | "log"
        | "emit"
        | "send"
        | "panic"
        | "for_each" => EffectPurityLattice::ExternalPort,
        "push"
        | "pop"
        | "insert"
        | "remove"
        | "clear"
        | "set"
        | "inspect"
        | "mutate"
        | "append"
        | "extend"
        | "swap"
        | "drain" => EffectPurityLattice::LocalMut,
        _ => EffectPurityLattice::Pure,
    }
}

fn collect_direct_callees_in_block(block: &Block, callees: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => collect_direct_callees_in_expr(value, callees),
            Stmt::For {
                start, end, body, ..
            } => {
                collect_direct_callees_in_expr(start, callees);
                collect_direct_callees_in_expr(end, callees);
                collect_direct_callees_in_block(body, callees);
            }
            Stmt::Expr { expr, .. } => collect_direct_callees_in_expr(expr, callees),
        }
    }
    if let Some(tail) = &block.tail {
        collect_direct_callees_in_expr(tail, callees);
    }
}

fn collect_direct_callees_in_expr(expr: &Expr, callees: &mut BTreeSet<String>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_direct_callees_in_expr(inner, callees);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_direct_callees_in_expr(lhs, callees);
            collect_direct_callees_in_expr(rhs, callees);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_direct_callees_in_expr(cond, callees);
            collect_direct_callees_in_expr(then_expr, callees);
            collect_direct_callees_in_expr(else_expr, callees);
        }
        Expr::Call { name, args } => {
            callees.insert(name.clone());
            callees.insert(last_segment(name).to_string());
            for arg in args {
                collect_direct_callees_in_expr(arg, callees);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_direct_callees_in_expr(arg, callees);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                collect_direct_callees_in_expr(v, callees);
            }
        }
        Expr::FieldAccess { target, .. } => collect_direct_callees_in_expr(target, callees),
        Expr::Match { scrutinee, arms } => {
            collect_direct_callees_in_expr(scrutinee, callees);
            for arm in arms {
                collect_direct_callees_in_expr(&arm.body, callees);
            }
        }
        Expr::Block(blk) => collect_direct_callees_in_block(blk, callees),
    }
}

/// Computes interprocedural [`EffectPurityLattice`] summaries for all functions in `program`
/// via a deterministic monotone reverse-call-graph worklist (`O(V + E)`, height 4).
pub(super) fn compute_program_effect_purity(
    program: &Program,
) -> BTreeMap<String, EffectPurityLattice> {
    let empty_purity: BTreeMap<String, EffectPurityLattice> = BTreeMap::new();
    let mut fn_purity: BTreeMap<String, EffectPurityLattice> = BTreeMap::new();
    let mut reverse_callers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for func in &program.functions {
        let mut local_vars: BTreeSet<String> = func.params.iter().map(|p| p.name.clone()).collect();
        let mut seed = if func.effects.is_empty() {
            EffectPurityLattice::Pure
        } else {
            EffectPurityLattice::ExternalPort
        };
        seed = seed.join(block_effect_purity(&func.body, &empty_purity, &mut local_vars));
        fn_purity.insert(func.name.clone(), seed);

        let mut direct_callees = BTreeSet::new();
        collect_direct_callees_in_block(&func.body, &mut direct_callees);
        for callee in direct_callees {
            reverse_callers
                .entry(callee)
                .or_default()
                .insert(func.name.clone());
        }
    }

    let mut queue: VecDeque<String> = fn_purity.keys().cloned().collect();
    let mut in_queue: BTreeSet<String> = fn_purity.keys().cloned().collect();

    while let Some(callee) = queue.pop_front() {
        in_queue.remove(&callee);
        let callee_purity = fn_purity
            .get(&callee)
            .copied()
            .unwrap_or(EffectPurityLattice::Pure);
        if let Some(callers) = reverse_callers.get(&callee) {
            for caller in callers {
                if let Some(caller_purity) = fn_purity.get_mut(caller) {
                    let joined = caller_purity.join(callee_purity);
                    if joined != *caller_purity {
                        *caller_purity = joined;
                        if in_queue.insert(caller.clone()) {
                            queue.push_back(caller.clone());
                        }
                    }
                }
            }
        }
    }

    fn_purity
}

fn block_effect_purity(
    block: &Block,
    fn_purity: &BTreeMap<String, EffectPurityLattice>,
    local_vars: &mut BTreeSet<String>,
) -> EffectPurityLattice {
    let mut purity = EffectPurityLattice::Pure;
    let mut newly_bound = Vec::new();

    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                purity = purity.join(expr_effect_purity(value, fn_purity, local_vars));
                if local_vars.insert(name.clone()) {
                    newly_bound.push(name.clone());
                }
            }
            Stmt::Return { value, .. } => {
                purity = purity.join(expr_effect_purity(value, fn_purity, local_vars));
            }
            Stmt::Assign { name, value, .. } => {
                purity = purity.join(expr_effect_purity(value, fn_purity, local_vars));
                if !local_vars.contains(name) {
                    purity = purity.join(EffectPurityLattice::LocalMut);
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                purity = purity.join(expr_effect_purity(start, fn_purity, local_vars));
                purity = purity.join(expr_effect_purity(end, fn_purity, local_vars));
                let inserted = local_vars.insert(var.clone());
                purity = purity.join(block_effect_purity(body, fn_purity, local_vars));
                if inserted {
                    local_vars.remove(var);
                }
            }
            Stmt::Expr { expr, .. } => {
                purity = purity.join(expr_effect_purity(expr, fn_purity, local_vars));
            }
        }
    }

    if let Some(tail) = &block.tail {
        purity = purity.join(expr_effect_purity(tail, fn_purity, local_vars));
    }

    for name in newly_bound {
        local_vars.remove(&name);
    }

    purity
}

/// Evaluates the [`EffectPurityLattice`] level of `expr` by monotonically joining
/// subexpressions, variable reads, assignments, `Expr::Perform`, and callee summaries.
pub(super) fn expr_effect_purity(
    expr: &Expr,
    fn_purity: &BTreeMap<String, EffectPurityLattice>,
    local_vars: &BTreeSet<String>,
) -> EffectPurityLattice {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => EffectPurityLattice::Pure,
        Expr::Var(name) => {
            if local_vars.contains(name) {
                EffectPurityLattice::Pure
            } else {
                EffectPurityLattice::ReadOnly
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            expr_effect_purity(inner, fn_purity, local_vars)
        }
        Expr::BinOp { lhs, rhs, .. } => expr_effect_purity(lhs, fn_purity, local_vars)
            .join(expr_effect_purity(rhs, fn_purity, local_vars)),
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => expr_effect_purity(cond, fn_purity, local_vars)
            .join(expr_effect_purity(then_expr, fn_purity, local_vars))
            .join(expr_effect_purity(else_expr, fn_purity, local_vars)),
        Expr::Perform { .. } => EffectPurityLattice::ExternalPort,
        Expr::Call { name, args } => {
            let mut acc = fn_purity
                .get(name)
                .or_else(|| fn_purity.get(last_segment(name)))
                .copied()
                .unwrap_or_else(|| classify_builtin_call_purity(name));
            for arg in args {
                acc = acc.join(expr_effect_purity(arg, fn_purity, local_vars));
            }
            acc
        }
        Expr::RecordLit { fields, .. } => {
            let mut acc = EffectPurityLattice::Pure;
            for (_, v) in fields {
                acc = acc.join(expr_effect_purity(v, fn_purity, local_vars));
            }
            acc
        }
        Expr::FieldAccess { target, .. } => expr_effect_purity(target, fn_purity, local_vars),
        Expr::Match { scrutinee, arms } => {
            let mut acc = expr_effect_purity(scrutinee, fn_purity, local_vars);
            for arm in arms {
                acc = acc.join(expr_effect_purity(&arm.body, fn_purity, local_vars));
            }
            acc
        }
        Expr::Block(blk) => {
            let mut scoped_locals = local_vars.clone();
            block_effect_purity(blk, fn_purity, &mut scoped_locals)
        }
    }
}

/// Evaluates the D5/D6 `GATED_MECHANIZE` fusion gate on a candidate pipeline using
/// [`EffectPurityLattice::join`] across source, stages, callbacks, and closure captures.
///
/// Allows deforestation fusion ONLY when `joined_purity <= EffectPurityLattice::ReadOnly`
/// and no short-circuiting (`Take`, `Any`, `All`) or `FlatMap` stage exists.
pub(super) fn check_pipeline_fusion_gate(
    raw: &RawPipeline,
    fn_purity: &BTreeMap<String, EffectPurityLattice>,
    capture_purity: EffectPurityLattice,
) -> Result<EffectPurityLattice, FusionGateRejection> {
    let mut joined_purity = capture_purity;
    let empty_locals = BTreeSet::new();

    for stage in &raw.stages {
        match stage.kind {
            IterStageKind::Take | IterStageKind::Any | IterStageKind::All => {
                return Err(FusionGateRejection::ShortCircuitingStage);
            }
            IterStageKind::FlatMap => {
                return Err(FusionGateRejection::UnsupportedFlatMap);
            }
            IterStageKind::ForEach => {
                return Err(FusionGateRejection::ImpureEffect);
            }
            IterStageKind::Filter
            | IterStageKind::FilterMap
            | IterStageKind::Map
            | IterStageKind::Skip
            | IterStageKind::Fold
            | IterStageKind::Sum
            | IterStageKind::Count
            | IterStageKind::Collect => {
                let stage_op_purity = fn_purity
                    .get(&stage.op_name)
                    .or_else(|| fn_purity.get(last_segment(&stage.op_name)))
                    .copied()
                    .unwrap_or_else(|| classify_builtin_call_purity(&stage.op_name));
                joined_purity = joined_purity.join(stage_op_purity);
            }
        }
    }

    if let Some(src) = &raw.source_ast {
        joined_purity = joined_purity.join(expr_effect_purity(src, fn_purity, &empty_locals));
    }

    for cb in &raw.callback_exprs {
        let mut cb_locals = BTreeSet::new();
        let body_expr = match extract_explicit_closure(unwrap_dyn_fn_box(&cb.expr).unwrap_or(&cb.expr)) {
            Some((params, body)) => {
                for p in params {
                    cb_locals.insert(p);
                }
                body
            }
            None => &cb.expr,
        };
        joined_purity = joined_purity.join(expr_effect_purity(body_expr, fn_purity, &cb_locals));
    }

    if !joined_purity.is_fusion_eligible() {
        return Err(match joined_purity {
            EffectPurityLattice::ExternalPort => FusionGateRejection::ImpureEffect,
            EffectPurityLattice::LocalMut => FusionGateRejection::MutableCapture,
            EffectPurityLattice::Pure | EffectPurityLattice::ReadOnly => {
                FusionGateRejection::ImpureEffect
            }
        });
    }

    Ok(joined_purity)
}

pub(super) fn is_candidate_pipeline(raw: &RawPipeline) -> bool {
    raw.stages.len() >= 2 || (raw.has_pipe_syntax && !raw.stages.is_empty())
}

pub(super) fn last_segment(name: &str) -> &str {
    let after_colon = match name.rsplit_once("::") {
        Some((_, tail)) => tail,
        None => name,
    };
    match after_colon.rsplit_once('.') {
        Some((_, tail)) => tail,
        None => after_colon,
    }
}

fn classify_stage_name(raw_name: &str) -> Option<IterStageKind> {
    let seg = last_segment(raw_name);
    let stripped = seg
        .strip_prefix("iter_")
        .or_else(|| seg.strip_prefix("vec_"))
        .or_else(|| seg.strip_prefix("list_"))
        .or_else(|| seg.strip_prefix("slice_"))
        .unwrap_or(seg);
    match stripped {
        "filter" => Some(IterStageKind::Filter),
        "filter_map" => Some(IterStageKind::FilterMap),
        "map" => Some(IterStageKind::Map),
        "flat_map" => Some(IterStageKind::FlatMap),
        "take" | "take_while" | "limit" => Some(IterStageKind::Take),
        "skip" | "skip_while" => Some(IterStageKind::Skip),
        "fold" | "reduce" => Some(IterStageKind::Fold),
        "sum" => Some(IterStageKind::Sum),
        "count" => Some(IterStageKind::Count),
        "any" => Some(IterStageKind::Any),
        "all" => Some(IterStageKind::All),
        "for_each" => Some(IterStageKind::ForEach),
        "collect" | "to_vec" => Some(IterStageKind::Collect),
        _ => None,
    }
}

pub(super) fn is_namespace_prefix(prefix: &str) -> bool {
    let tail = last_segment(prefix);
    matches!(
        tail,
        "iter"
            | "vec"
            | "list"
            | "slice"
            | "seq"
            | "stream"
            | "std"
            | "core"
            | "Iterator"
            | "Iter"
            | "Vec"
    )
}

/// Classifies a call expression's name as an iterator stage, returning
/// `(stage_kind, optional_implicit_receiver_var)`.
pub(super) fn classify_call_stage(name: &str, arg_count: usize) -> Option<(IterStageKind, Option<&str>)> {
    let kind = classify_stage_name(name)?;
    if let Some((prefix, _)) = name.rsplit_once('.')
        && !is_namespace_prefix(prefix)
    {
        let expected_no_recv = match kind {
            IterStageKind::Sum | IterStageKind::Count | IterStageKind::Collect => 0,
            IterStageKind::Fold => 2,
            _ => 1,
        };
        if arg_count == expected_no_recv {
            return Some((kind, Some(prefix)));
        }
    }
    Some((kind, None))
}

pub(super) fn extract_pipe_rhs_stage(rhs: &Expr) -> Option<(FusedIterStage, Option<CallbackSite>)> {
    match rhs {
        Expr::Call { name, args } => {
            if let Some(kind) = classify_stage_name(name) {
                return Some(build_stage_from_args(kind, name, args, true));
            }
            // Generic piped function call `xs |> transform(k)` treated as a fused Map stage.
            let stage = FusedIterStage {
                kind: IterStageKind::Map,
                op_name: name.clone(),
                binders: vec!["__item".to_string()],
                expr_summary: render_expr(rhs),
                fold_init: None,
                static_take_cap: None,
                from_pipe: true,
            };
            Some((stage, None))
        }
        Expr::Var(name) => {
            let kind = classify_stage_name(name).unwrap_or(IterStageKind::Map);
            let stage = FusedIterStage {
                kind,
                op_name: name.clone(),
                binders: vec!["__item".to_string()],
                expr_summary: name.clone(),
                fold_init: None,
                static_take_cap: None,
                from_pipe: true,
            };
            Some((stage, None))
        }
        Expr::Block(_) => {
            let stage = FusedIterStage {
                kind: IterStageKind::Map,
                op_name: "pipe_closure".to_string(),
                binders: vec!["__item".to_string()],
                expr_summary: render_expr(rhs),
                fold_init: None,
                static_take_cap: None,
                from_pipe: true,
            };
            Some((
                stage,
                Some(CallbackSite {
                    stage_kind: IterStageKind::Map,
                    expr: rhs.clone(),
                }),
            ))
        }
        _ => None,
    }
}

pub(super) fn build_stage_from_args(
    kind: IterStageKind,
    raw_name: &str,
    stage_args: &[Expr],
    from_pipe: bool,
) -> (FusedIterStage, Option<CallbackSite>) {
    match kind {
        IterStageKind::Fold => {
            let init = stage_args.first().map(render_expr);
            let cb_expr = stage_args.get(1);
            let (binders, expr_summary) = match cb_expr {
                Some(cb) => describe_callback(cb, &["__acc", "__item"]),
                None => (
                    vec!["__acc".to_string(), "__item".to_string()],
                    "__acc".to_string(),
                ),
            };
            let site = cb_expr.map(|cb| CallbackSite {
                stage_kind: kind,
                expr: cb.clone(),
            });
            (
                FusedIterStage {
                    kind,
                    op_name: raw_name.to_string(),
                    binders,
                    expr_summary,
                    fold_init: init,
                    static_take_cap: None,
                    from_pipe,
                },
                site,
            )
        }
        IterStageKind::Take | IterStageKind::Skip => {
            let cap = stage_args.first().and_then(eval_const_int);
            let summary = stage_args
                .first()
                .map_or_else(|| "0".to_string(), render_expr);
            let site = if raw_name.ends_with("_while") {
                stage_args.first().map(|cb| CallbackSite {
                    stage_kind: kind,
                    expr: cb.clone(),
                })
            } else {
                None
            };
            (
                FusedIterStage {
                    kind,
                    op_name: raw_name.to_string(),
                    binders: Vec::new(),
                    expr_summary: summary,
                    fold_init: None,
                    static_take_cap: if kind == IterStageKind::Take {
                        cap
                    } else {
                        None
                    },
                    from_pipe,
                },
                site,
            )
        }
        IterStageKind::Sum | IterStageKind::Count | IterStageKind::Collect => (
            FusedIterStage {
                kind,
                op_name: raw_name.to_string(),
                binders: Vec::new(),
                expr_summary: kind.as_str().to_string(),
                fold_init: None,
                static_take_cap: None,
                from_pipe,
            },
            None,
        ),
        IterStageKind::Filter
        | IterStageKind::FilterMap
        | IterStageKind::Map
        | IterStageKind::FlatMap
        | IterStageKind::Any
        | IterStageKind::All
        | IterStageKind::ForEach => {
            let cb_expr = stage_args.first();
            let (binders, expr_summary) = match cb_expr {
                Some(cb) => describe_callback(cb, &["__item"]),
                None => (vec!["__item".to_string()], "__item".to_string()),
            };
            let site = cb_expr.map(|cb| CallbackSite {
                stage_kind: kind,
                expr: cb.clone(),
            });
            (
                FusedIterStage {
                    kind,
                    op_name: raw_name.to_string(),
                    binders,
                    expr_summary,
                    fold_init: None,
                    static_take_cap: None,
                    from_pipe,
                },
                site,
            )
        }
    }
}

fn describe_callback(expr: &Expr, default_binders: &[&str]) -> (Vec<String>, String) {
    let inner = unwrap_dyn_fn_box(expr).unwrap_or(expr);
    if let Some((params, body)) = extract_explicit_closure(inner) {
        let binders = if params.is_empty() {
            default_binders.iter().map(|s| (*s).to_string()).collect()
        } else {
            params
        };
        return (binders, render_expr(body));
    }
    (
        default_binders.iter().map(|s| (*s).to_string()).collect(),
        render_expr(inner),
    )
}

fn eval_const_int(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::IntLit(v) => Some(*v),
        Expr::UnaryNeg(inner) => eval_const_int(inner).and_then(i128::checked_neg),
        Expr::BinOp { op, lhs, rhs } => {
            let l = eval_const_int(lhs)?;
            let r = eval_const_int(rhs)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => l.checked_add(r),
                BinOp::Sub | BinOp::CheckedSub => l.checked_sub(r),
                BinOp::Mul | BinOp::CheckedMul => l.checked_mul(r),
                BinOp::CheckedDiv => l.checked_div(r),
                BinOp::CheckedMod => l.checked_rem(r),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(super) fn render_fused_loop_plan(
    source_expr: &str,
    stages: &[FusedIterStage],
    terminal: IterTerminalKind,
) -> String {
    let mut lines = Vec::new();
    let has_take = stages.iter().any(|s| s.kind == IterStageKind::Take);
    let has_skip = stages.iter().any(|s| s.kind == IterStageKind::Skip);

    if has_take {
        lines.push("let mut __taken: i128 = 0;".to_string());
    }
    if has_skip {
        lines.push("let mut __skipped: i128 = 0;".to_string());
    }

    match terminal {
        IterTerminalKind::Fold => {
            let init = stages
                .last()
                .and_then(|s| s.fold_init.as_deref())
                .unwrap_or("0");
            lines.push(format!("let mut __acc = {init};"));
        }
        IterTerminalKind::Sum => {
            lines.push("let mut __acc: i128 = 0;".to_string());
        }
        IterTerminalKind::Count => {
            lines.push("let mut __count: usize = 0;".to_string());
        }
        IterTerminalKind::Any => {
            lines.push("let mut __found: bool = false;".to_string());
        }
        IterTerminalKind::All => {
            lines.push("let mut __all: bool = true;".to_string());
        }
        IterTerminalKind::Collect => {
            lines.push("let mut __out = Vec::new();".to_string());
        }
        IterTerminalKind::ForEach | IterTerminalKind::LazyStream => {}
    }

    lines.push(format!("for __item in ({source_expr}).into_iter() {{"));

    for stage in stages {
        match stage.kind {
            IterStageKind::Skip => {
                lines.push(format!(
                    "    if __skipped < ({}) {{ __skipped += 1; continue; }}",
                    stage.expr_summary
                ));
            }
            IterStageKind::Filter => {
                lines.push(format!("    if !({}) {{ continue; }}", stage.expr_summary));
            }
            IterStageKind::FilterMap => {
                lines.push(format!(
                    "    let Some(__item) = ({}) else {{ continue; }};",
                    stage.expr_summary
                ));
            }
            IterStageKind::Map => {
                lines.push(format!("    let __item = ({});", stage.expr_summary));
            }
            IterStageKind::FlatMap => {
                lines.push(format!("    let __item = ({});", stage.expr_summary));
            }
            IterStageKind::Take => {
                lines.push(format!(
                    "    if __taken >= ({}) {{ break; }}",
                    stage.expr_summary
                ));
                lines.push("    __taken += 1;".to_string());
            }
            IterStageKind::Fold => {
                lines.push(format!("    __acc = ({});", stage.expr_summary));
            }
            IterStageKind::Sum => {
                lines.push("    __acc = __acc.saturating_add(__item);".to_string());
            }
            IterStageKind::Count => {
                lines.push("    __count += 1;".to_string());
            }
            IterStageKind::Any => {
                lines.push(format!(
                    "    if ({}) {{ __found = true; break; }}",
                    stage.expr_summary
                ));
            }
            IterStageKind::All => {
                lines.push(format!(
                    "    if !({}) {{ __all = false; break; }}",
                    stage.expr_summary
                ));
            }
            IterStageKind::ForEach => {
                lines.push(format!("    let _ = ({});", stage.expr_summary));
            }
            IterStageKind::Collect => {
                lines.push("    __out.push(__item);".to_string());
            }
        }
    }

    lines.push("}".to_string());
    lines.join("\n")
}

