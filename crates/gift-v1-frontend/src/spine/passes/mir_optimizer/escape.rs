//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Pass 5: Escape analysis & Zone A 100% stack promotion.

use std::collections::{BTreeMap, BTreeSet};

use crate::spine_stage4_mir::P1MirLoweringArtifact;
use crate::{BinOp, Block, Expr, FnDecl, Stmt, Type};

use super::analysis::{
    ProgramContext, is_dynamic_heap_type, is_heap_allocator_call, is_scalar_type, is_synthetic_temp,
};
use super::{EscapeClass, P1MirOptimizationReport};

// ============================================================================
// Pass 5: Escape Analysis & Stack Promotion (Zone A 100% Stack Allocation)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub(super) struct LocalUseSummary {
    pub(super) ty: Option<Type>,
    pub(super) total_uses: usize,
    pub(super) field_only_uses: usize,
    pub(super) returned_directly: bool,
    pub(super) escapes_to_effect: bool,
    pub(super) escapes_to_impure_call: bool,
    pub(super) init_from_heap_alloc: bool,
}

fn infer_expr_type(
    expr: &Expr,
    var_types: &BTreeMap<String, Type>,
    ctx: &ProgramContext<'_>,
) -> Type {
    match expr {
        Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => Type::Int,
        Expr::BoolLit(_) => Type::Bool,
        Expr::StrLit(_) => Type::Named("String".to_string()),
        Expr::Var(name) => var_types.get(name).cloned().unwrap_or(Type::Int),
        Expr::UnaryNeg(_) => Type::Int,
        Expr::UnaryNot(_) => Type::Bool,
        Expr::BinOp { op, .. } => match op {
            BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or => Type::Bool,
            _ => Type::Int,
        },
        Expr::If { then_expr, .. } => infer_expr_type(then_expr, var_types, ctx),
        Expr::Call { name, .. } => ctx
            .fn_ret_types
            .get(name.as_str())
            .copied()
            .cloned()
            .unwrap_or(Type::Int),
        Expr::Perform {
            effect_name, op, ..
        } => ctx
            .effect_op_ret_types
            .get(&(effect_name.as_str(), op.as_str()))
            .copied()
            .cloned()
            .unwrap_or(Type::Int),
        Expr::RecordLit { type_name, .. } => Type::Named(type_name.clone()),
        Expr::FieldAccess { target, field } => {
            if let Type::Named(rec_name) = infer_expr_type(target, var_types, ctx)
                && let Some(fields) = ctx.record_fields.get(rec_name.as_str())
                && let Some(&fty) = fields.get(field.as_str())
            {
                return fty.clone();
            }
            Type::Int
        }
        Expr::EnumVariant { enum_name, .. } => Type::Named(enum_name.clone()),
        Expr::Match { arms, .. } => arms
            .first()
            .map(|a| infer_expr_type(&a.body, var_types, ctx))
            .unwrap_or(Type::Int),
        Expr::Block(block) => block
            .tail
            .as_deref()
            .map(|t| infer_expr_type(t, var_types, ctx))
            .unwrap_or(Type::Int),
    }
}

fn expr_contains_heap_alloc(expr: &Expr) -> bool {
    match expr {
        Expr::Call { name, args } => {
            is_heap_allocator_call(name) || args.iter().any(expr_contains_heap_alloc)
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => expr_contains_heap_alloc(inner),
        Expr::BinOp { lhs, rhs, .. } => {
            expr_contains_heap_alloc(lhs) || expr_contains_heap_alloc(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_contains_heap_alloc(cond)
                || expr_contains_heap_alloc(then_expr)
                || expr_contains_heap_alloc(else_expr)
        }
        Expr::Perform { args, .. } => args.iter().any(expr_contains_heap_alloc),
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, e)| expr_contains_heap_alloc(e)),
        Expr::FieldAccess { target, .. } => expr_contains_heap_alloc(target),
        Expr::Match { scrutinee, arms } => {
            expr_contains_heap_alloc(scrutinee)
                || arms.iter().any(|a| expr_contains_heap_alloc(&a.body))
        }
        Expr::Block(block) => {
            block.stmts.iter().any(|s| match s {
                Stmt::Let { value, .. }
                | Stmt::Var { value, .. }
                | Stmt::Assign { value, .. }
                | Stmt::Return { value, .. } => expr_contains_heap_alloc(value),
                Stmt::For { start, end, .. } => {
                    expr_contains_heap_alloc(start) || expr_contains_heap_alloc(end)
                }
                Stmt::Expr { expr, .. } => expr_contains_heap_alloc(expr),
            }) || block.tail.as_deref().is_some_and(expr_contains_heap_alloc)
        }
        _ => false,
    }
}

fn record_escape_expr(
    expr: &Expr,
    in_return: bool,
    in_effect: bool,
    in_impure_call: bool,
    pure_fns: &BTreeSet<String>,
    var_types: &mut BTreeMap<String, Type>,
    ctx: &ProgramContext<'_>,
    uses: &mut BTreeMap<String, LocalUseSummary>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
        Expr::Var(name) => {
            if let Some(entry) = uses.get_mut(name) {
                entry.total_uses += 1;
                if in_return {
                    entry.returned_directly = true;
                }
                if in_effect {
                    entry.escapes_to_effect = true;
                }
                if in_impure_call {
                    entry.escapes_to_impure_call = true;
                }
            }
        }
        Expr::FieldAccess { target, .. } => {
            if let Expr::Var(name) = target.as_ref() {
                if let Some(entry) = uses.get_mut(name) {
                    entry.total_uses += 1;
                    entry.field_only_uses += 1;
                }
            } else {
                record_escape_expr(
                    target,
                    false,
                    in_effect,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            record_escape_expr(
                inner,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            record_escape_expr(
                lhs,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            record_escape_expr(
                rhs,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            record_escape_expr(
                cond,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            record_escape_expr(
                then_expr,
                in_return,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            record_escape_expr(
                else_expr,
                in_return,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
        }
        Expr::Call { name, args } => {
            let impure = !pure_fns.contains(name);
            for arg in args {
                record_escape_expr(
                    arg,
                    false,
                    in_effect,
                    in_impure_call || impure,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                record_escape_expr(
                    arg,
                    false,
                    true,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                record_escape_expr(
                    fexpr,
                    in_return,
                    in_effect,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::Match { scrutinee, arms } => {
            record_escape_expr(
                scrutinee,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            for arm in arms {
                record_escape_expr(
                    &arm.body,
                    in_return,
                    in_effect,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::Block(block) => {
            record_escape_block(block, in_return, pure_fns, var_types, ctx, uses);
        }
    }
}

fn record_escape_block(
    block: &Block,
    tail_is_return: bool,
    pure_fns: &BTreeSet<String>,
    var_types: &mut BTreeMap<String, Type>,
    ctx: &ProgramContext<'_>,
    uses: &mut BTreeMap<String, LocalUseSummary>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            }
            | Stmt::Var {
                name, ty, value, ..
            } => {
                record_escape_expr(value, false, false, false, pure_fns, var_types, ctx, uses);
                let resolved_ty = ty
                    .clone()
                    .unwrap_or_else(|| infer_expr_type(value, var_types, ctx));
                if !is_synthetic_temp(name) {
                    let entry = uses.entry(name.clone()).or_default();
                    entry.ty = Some(resolved_ty.clone());
                    if expr_contains_heap_alloc(value) {
                        entry.init_from_heap_alloc = true;
                    }
                }
                var_types.insert(name.clone(), resolved_ty);
            }
            Stmt::Assign { name, value, .. } => {
                record_escape_expr(value, false, false, false, pure_fns, var_types, ctx, uses);
                if let Some(entry) = uses.get_mut(name)
                    && expr_contains_heap_alloc(value)
                {
                    entry.init_from_heap_alloc = true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                record_escape_expr(start, false, false, false, pure_fns, var_types, ctx, uses);
                record_escape_expr(end, false, false, false, pure_fns, var_types, ctx, uses);
                var_types.insert(var.clone(), Type::Int);
                if !is_synthetic_temp(var) {
                    let entry = uses.entry(var.clone()).or_default();
                    entry.ty = Some(Type::Int);
                }
                record_escape_block(body, false, pure_fns, var_types, ctx, uses);
            }
            Stmt::Return { value, .. } => {
                record_escape_expr(value, true, false, false, pure_fns, var_types, ctx, uses);
            }
            Stmt::Expr { expr, .. } => {
                record_escape_expr(expr, false, false, false, pure_fns, var_types, ctx, uses);
            }
        }
    }
    if let Some(tail) = &block.tail {
        record_escape_expr(
            tail,
            tail_is_return,
            false,
            false,
            pure_fns,
            var_types,
            ctx,
            uses,
        );
    }
}

pub(super) fn classify_local(
    summary: &LocalUseSummary,
    mir: &P1MirLoweringArtifact,
    enum_names: &BTreeSet<&str>,
) -> (EscapeClass, bool, bool) {
    let ty = summary.ty.as_ref().unwrap_or(&Type::Int);

    // Explicit dynamic heap container or raw heap allocator call -> HeapEscaping.
    if is_dynamic_heap_type(ty) || summary.init_from_heap_alloc {
        return (EscapeClass::HeapEscaping, false, false);
    }

    // Outside Zone A zero-alloc compliance, non-scalar values escaping to an
    // external effect or impure boundary are conservatively marked HeapEscaping.
    if !mir.zero_alloc_zone_a_ok
        && !is_scalar_type(ty, enum_names)
        && (summary.escapes_to_effect || summary.escapes_to_impure_call)
    {
        return (EscapeClass::HeapEscaping, false, false);
    }

    // Primitive scalars & enum discriminants -> StackScalar (100% stack promoted).
    if is_scalar_type(ty, enum_names) {
        return (EscapeClass::StackScalar, true, false);
    }

    // Non-escaping aggregate accessed strictly by field borrow -> BorrowedRef
    // (stack-promoted + copy-elided).
    if !summary.returned_directly
        && !summary.escapes_to_effect
        && !summary.escapes_to_impure_call
        && summary.total_uses > 0
        && summary.field_only_uses == summary.total_uses
    {
        return (EscapeClass::BorrowedRef, true, true);
    }

    // Value-semantic aggregate in Zone A: CopyValue, stack-promoted.
    // Single-use move or direct return qualifies for NRVO / copy elision.
    let copy_elided =
        (summary.returned_directly && summary.total_uses <= 1) || summary.total_uses == 1;
    (EscapeClass::CopyValue, true, copy_elided)
}

pub(super) fn run_escape_analysis_fn(
    func: &FnDecl,
    body: &Block,
    mir: &P1MirLoweringArtifact,
    ctx: &ProgramContext<'_>,
    report: &mut P1MirOptimizationReport,
) {
    let mut var_types = BTreeMap::new();
    let mut uses: BTreeMap<String, LocalUseSummary> = BTreeMap::new();

    for param in &func.params {
        var_types.insert(param.name.clone(), param.ty.clone());
        uses.insert(
            param.name.clone(),
            LocalUseSummary {
                ty: Some(param.ty.clone()),
                ..LocalUseSummary::default()
            },
        );
    }

    record_escape_block(body, true, &ctx.pure_fns, &mut var_types, ctx, &mut uses);

    for (local_name, summary) in &uses {
        let (escape_class, stack_promoted, copy_elided) =
            classify_local(summary, mir, &ctx.enum_names);
        let mut key = String::with_capacity(func.name.len() + 2 + local_name.len());
        key.push_str(&func.name);
        key.push_str("::");
        key.push_str(local_name);
        report.escape_classes.insert(key, escape_class);
        if stack_promoted {
            report.stack_promoted_locals += 1;
        }
        if copy_elided {
            report.copy_elided_locals += 1;
        }
    }
}
