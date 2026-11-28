// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

use crate::{BinOp, Block, Expr, Stmt};

use super::analyzer::{CallbackSite, RawPipeline};
use super::ast_utils::render_expr;
use super::closure_scanner::{extract_explicit_closure, unwrap_dyn_fn_box};
use super::{FusedIterStage, FusionGateRejection, IterStageKind, IterTerminalKind};

// ============================================================================
// Pipeline Recognition & Loop Plan Rendering Helpers
// ============================================================================

fn is_known_impure_call(name: &str) -> bool {
    matches!(
        last_segment(name),
        "push"
            | "pop"
            | "insert"
            | "remove"
            | "clear"
            | "set"
            | "write"
            | "print"
            | "println"
            | "eprint"
            | "eprintln"
            | "log"
            | "emit"
            | "send"
            | "panic"
            | "for_each"
            | "inspect"
            | "mutate"
            | "append"
            | "extend"
            | "swap"
            | "drain"
    )
}

fn is_block_pure_for_fusion(block: &Block) -> bool {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Return { value, .. } => {
                if !is_expr_pure_for_fusion(value) {
                    return false;
                }
            }
            Stmt::Assign { .. } => return false,
            Stmt::For {
                start, end, body, ..
            } => {
                if !is_expr_pure_for_fusion(start)
                    || !is_expr_pure_for_fusion(end)
                    || !is_block_pure_for_fusion(body)
                {
                    return false;
                }
            }
            Stmt::Expr { expr, .. } => {
                if !is_expr_pure_for_fusion(expr) {
                    return false;
                }
            }
        }
    }
    block
        .tail
        .as_deref()
        .is_none_or(is_expr_pure_for_fusion)
}

/// Returns `true` iff `expr` is free of `Expr::Perform`, assignments, and known
/// side-effecting calls so it is eligible for D5/D6 `GATED_MECHANIZE` fusion.
pub(super) fn is_expr_pure_for_fusion(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => true,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => is_expr_pure_for_fusion(inner),
        Expr::BinOp { lhs, rhs, .. } => {
            is_expr_pure_for_fusion(lhs) && is_expr_pure_for_fusion(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_expr_pure_for_fusion(cond)
                && is_expr_pure_for_fusion(then_expr)
                && is_expr_pure_for_fusion(else_expr)
        }
        Expr::Perform { .. } => false,
        Expr::Call { name, args } => {
            !is_known_impure_call(name) && args.iter().all(is_expr_pure_for_fusion)
        }
        Expr::RecordLit { fields, .. } => fields.iter().all(|(_, v)| is_expr_pure_for_fusion(v)),
        Expr::FieldAccess { target, .. } => is_expr_pure_for_fusion(target),
        Expr::Match { scrutinee, arms } => {
            is_expr_pure_for_fusion(scrutinee)
                && arms.iter().all(|arm| is_expr_pure_for_fusion(&arm.body))
        }
        Expr::Block(blk) => is_block_pure_for_fusion(blk),
    }
}

/// Evaluates the D5/D6 `GATED_MECHANIZE` fusion gate on a candidate pipeline.
/// Rejects short-circuiting stages (`Take`, `Any`, `All`), `FlatMap`, `ForEach`,
/// and any impure source or callback expressions.
pub(super) fn check_pipeline_fusion_gate(raw: &RawPipeline) -> Result<(), FusionGateRejection> {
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
            | IterStageKind::Collect => {}
        }
    }
    if let Some(src) = &raw.source_ast
        && !is_expr_pure_for_fusion(src)
    {
        return Err(FusionGateRejection::ImpureEffect);
    }
    for cb in &raw.callback_exprs {
        if !is_expr_pure_for_fusion(&cb.expr) {
            return Err(FusionGateRejection::ImpureEffect);
        }
    }
    Ok(())
}

pub(super) fn is_candidate_pipeline(raw: &RawPipeline) -> bool {
    raw.stages.len() >= 2 || (raw.has_pipe_syntax && !raw.stages.is_empty())
}

pub(super) fn is_fusible_pipeline(raw: &RawPipeline) -> bool {
    is_candidate_pipeline(raw) && check_pipeline_fusion_gate(raw).is_ok()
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

