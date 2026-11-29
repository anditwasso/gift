//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Program-wide metadata, purity analysis, and variable read/write collectors.

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Block, Expr, Program, Stmt, Type};

// ============================================================================
// Program-Wide Metadata & Purity Helpers
// ============================================================================

pub(super) struct ProgramContext<'a> {
    pub(super) pure_fns: BTreeSet<String>,
    pub(super) fn_ret_types: BTreeMap<&'a str, &'a Type>,
    pub(super) effect_op_ret_types: BTreeMap<(&'a str, &'a str), &'a Type>,
    pub(super) record_fields: BTreeMap<&'a str, BTreeMap<&'a str, &'a Type>>,
    pub(super) enum_names: BTreeSet<&'a str>,
}

impl<'a> ProgramContext<'a> {
    pub(super) fn from_program(program: &'a Program) -> Self {
        let mut pure_fns = BTreeSet::new();
        let mut fn_ret_types = BTreeMap::new();
        for f in &program.functions {
            if f.effects.is_empty() {
                pure_fns.insert(f.name.clone());
            }
            fn_ret_types.insert(f.name.as_str(), &f.ret_ty);
        }

        let mut effect_op_ret_types = BTreeMap::new();
        for eff in &program.effects {
            for op in &eff.ops {
                effect_op_ret_types.insert((eff.name.as_str(), op.name.as_str()), &op.ret_ty);
            }
        }

        let mut record_fields = BTreeMap::new();
        for rec in &program.records {
            let mut fields = BTreeMap::new();
            for field in &rec.fields {
                fields.insert(field.name.as_str(), &field.ty);
            }
            record_fields.insert(rec.name.as_str(), fields);
        }

        let mut enum_names = BTreeSet::new();
        for en in &program.enums {
            enum_names.insert(en.name.as_str());
        }

        Self {
            pure_fns,
            fn_ret_types,
            effect_op_ret_types,
            record_fields,
            enum_names,
        }
    }
}

pub(super) fn is_synthetic_temp(name: &str) -> bool {
    name.starts_with("__gvn_") || name.starts_with("__licm_")
}

pub(super) fn is_heap_allocator_call(name: &str) -> bool {
    matches!(
        name,
        "malloc" | "calloc" | "realloc" | "alloc" | "alloc_zeroed" | "heap_alloc" | "box_new"
    )
}

pub(super) fn is_dynamic_heap_type(ty: &Type) -> bool {
    match ty {
        Type::Int | Type::Bool | Type::Fn { .. } => false,
        Type::Named(name) => matches!(
            name.as_str(),
            "Box" | "Vec" | "Rc" | "Arc" | "BTreeMap" | "BTreeSet" | "LinkedList" | "VecDeque"
        ),
        Type::Generic { name, args } => {
            matches!(
                name.as_str(),
                "Box" | "Vec" | "Rc" | "Arc" | "BTreeMap" | "BTreeSet" | "LinkedList" | "VecDeque"
            ) || args.iter().any(is_dynamic_heap_type)
        }
    }
}

pub(super) fn is_scalar_type(ty: &Type, enum_names: &BTreeSet<&str>) -> bool {
    match ty {
        Type::Int | Type::Bool | Type::Fn { .. } => true,
        Type::Named(name) => {
            enum_names.contains(name.as_str())
                || matches!(
                    name.as_str(),
                    "Int"
                        | "Bool"
                        | "Unit"
                        | "Never"
                        | "Byte"
                        | "Decimal"
                        | "Duration"
                        | "u8"
                        | "i8"
                        | "u16"
                        | "i16"
                        | "u32"
                        | "i32"
                        | "u64"
                        | "i64"
                        | "u128"
                        | "i128"
                        | "usize"
                        | "isize"
                )
        }
        Type::Generic { .. } => false,
    }
}

pub(super) fn is_nonzero_const_int(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(v) => *v != 0,
        Expr::DecimalLit { mantissa, .. } => *mantissa != 0,
        Expr::DurationLit { millis, .. } => *millis != 0,
        _ => false,
    }
}

/// Returns `true` if `expr` has no observable side effects (no `Perform`,
/// no impure/unknown calls, and no potentially trapping division by unknown 0).
pub(super) fn is_expr_pure(expr: &Expr, pure_fns: &BTreeSet<String>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => true,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => is_expr_pure(inner, pure_fns),
        Expr::BinOp { op, lhs, rhs } => {
            let safe_op = match op {
                BinOp::CheckedDiv | BinOp::CheckedMod => is_nonzero_const_int(rhs),
                _ => true,
            };
            safe_op && is_expr_pure(lhs, pure_fns) && is_expr_pure(rhs, pure_fns)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_expr_pure(cond, pure_fns)
                && is_expr_pure(then_expr, pure_fns)
                && is_expr_pure(else_expr, pure_fns)
        }
        Expr::Call { name, args } => {
            pure_fns.contains(name) && args.iter().all(|a| is_expr_pure(a, pure_fns))
        }
        Expr::Perform { .. } => false,
        Expr::RecordLit { fields, .. } => fields.iter().all(|(_, e)| is_expr_pure(e, pure_fns)),
        Expr::FieldAccess { target, .. } => is_expr_pure(target, pure_fns),
        Expr::Match { scrutinee, arms } => {
            is_expr_pure(scrutinee, pure_fns)
                && arms.iter().all(|a| is_expr_pure(&a.body, pure_fns))
        }
        Expr::Block(block) => is_block_pure(block, pure_fns),
    }
}

fn is_block_pure(block: &Block, pure_fns: &BTreeSet<String>) -> bool {
    let stmts_ok = block.stmts.iter().all(|stmt| match stmt {
        Stmt::Let { value, .. } | Stmt::Var { value, .. } => is_expr_pure(value, pure_fns),
        Stmt::Assign { .. } | Stmt::Return { .. } => false,
        Stmt::For {
            start, end, body, ..
        } => {
            is_expr_pure(start, pure_fns)
                && is_expr_pure(end, pure_fns)
                && is_block_pure(body, pure_fns)
        }
        Stmt::Expr { expr, .. } => is_expr_pure(expr, pure_fns),
    });
    let tail_ok = block
        .tail
        .as_deref()
        .is_none_or(|t| is_expr_pure(t, pure_fns));
    stmts_ok && tail_ok
}

pub(super) fn collect_assigned_vars_block(block: &Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        collect_assigned_vars_stmt(stmt, out);
    }
    if let Some(tail) = &block.tail {
        collect_assigned_vars_expr(tail, out);
    }
}

fn collect_assigned_vars_stmt(stmt: &Stmt, out: &mut BTreeSet<String>) {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Return { value, .. } => {
            collect_assigned_vars_expr(value, out);
        }
        Stmt::Assign { name, value, .. } => {
            out.insert(name.clone());
            collect_assigned_vars_expr(value, out);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            collect_assigned_vars_expr(start, out);
            collect_assigned_vars_expr(end, out);
            collect_assigned_vars_block(body, out);
        }
        Stmt::Expr { expr, .. } => collect_assigned_vars_expr(expr, out),
    }
}

pub(super) fn collect_assigned_vars_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_assigned_vars_expr(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_assigned_vars_expr(lhs, out);
            collect_assigned_vars_expr(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_assigned_vars_expr(cond, out);
            collect_assigned_vars_expr(then_expr, out);
            collect_assigned_vars_expr(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_assigned_vars_expr(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, e) in fields {
                collect_assigned_vars_expr(e, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_assigned_vars_expr(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_assigned_vars_expr(scrutinee, out);
            for arm in arms {
                collect_assigned_vars_expr(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_assigned_vars_block(block, out),
    }
}

pub(super) fn collect_expr_reads(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
        Expr::Var(name) => {
            out.insert(name.clone());
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_expr_reads(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_reads(lhs, out);
            collect_expr_reads(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_reads(cond, out);
            collect_expr_reads(then_expr, out);
            collect_expr_reads(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_expr_reads(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, e) in fields {
                collect_expr_reads(e, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_expr_reads(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_expr_reads(scrutinee, out);
            for arm in arms {
                collect_expr_reads(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_block_reads(block, out),
    }
}

pub(super) fn collect_block_reads(block: &Block, out: &mut BTreeSet<String>) {
    let mut local_defs = BTreeSet::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                let mut rhs_reads = BTreeSet::new();
                collect_expr_reads(value, &mut rhs_reads);
                for r in rhs_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
                    }
                }
                local_defs.insert(name.clone());
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                let mut rhs_reads = BTreeSet::new();
                collect_expr_reads(value, &mut rhs_reads);
                for r in rhs_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
                    }
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let mut loop_reads = BTreeSet::new();
                collect_expr_reads(start, &mut loop_reads);
                collect_expr_reads(end, &mut loop_reads);
                let mut body_reads = BTreeSet::new();
                collect_block_reads(body, &mut body_reads);
                body_reads.remove(var);
                loop_reads.extend(body_reads);
                for r in loop_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
                    }
                }
            }
            Stmt::Expr { expr, .. } => {
                let mut expr_reads = BTreeSet::new();
                collect_expr_reads(expr, &mut expr_reads);
                for r in expr_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
                    }
                }
            }
        }
    }
    if let Some(tail) = &block.tail {
        let mut tail_reads = BTreeSet::new();
        collect_expr_reads(tail, &mut tail_reads);
        for r in tail_reads {
            if !local_defs.contains(&r) {
                out.insert(r);
            }
        }
    }
}
