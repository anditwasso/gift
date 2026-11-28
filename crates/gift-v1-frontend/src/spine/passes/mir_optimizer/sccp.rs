//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Pass 1: Sparse Conditional Constant Propagation (SCCP) & dead-branch pruning.

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Block, Expr, FnDecl, Stmt};

use super::P1MirOptimizationReport;
use super::analysis::{collect_assigned_vars_block, is_expr_pure};

// ============================================================================
// Pass 1: SCCP (Sparse Conditional Constant Propagation & Dead Branch Pruning)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ConstVal {
    Int(i128),
    Bool(bool),
    Str(String),
    EnumVariant(String, String),
}

impl ConstVal {
    fn to_expr(&self) -> Expr {
        match self {
            Self::Int(v) => Expr::IntLit(*v),
            Self::Bool(b) => Expr::BoolLit(*b),
            Self::Str(s) => Expr::StrLit(s.clone()),
            Self::EnumVariant(en, var) => Expr::EnumVariant {
                enum_name: en.clone(),
                variant: var.clone(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LatticeVal {
    Top,
    Const(ConstVal),
    Bottom,
}

impl LatticeVal {
    fn meet(a: &Self, b: &Self) -> Self {
        match (a, b) {
            (Self::Top, other) | (other, Self::Top) => other.clone(),
            (Self::Const(x), Self::Const(y)) if x == y => Self::Const(x.clone()),
            _ => Self::Bottom,
        }
    }
}

pub(super) type SccpEnv = BTreeMap<String, LatticeVal>;

fn meet_sccp_envs(a: &SccpEnv, b: &SccpEnv) -> SccpEnv {
    let mut merged = BTreeMap::new();
    for (k, va) in a {
        let vb = b.get(k).unwrap_or(&LatticeVal::Top);
        merged.insert(k.clone(), LatticeVal::meet(va, vb));
    }
    for (k, vb) in b {
        if !a.contains_key(k) {
            merged.insert(k.clone(), LatticeVal::meet(&LatticeVal::Top, vb));
        }
    }
    merged
}

fn eval_const_expr(expr: &Expr) -> LatticeVal {
    match expr {
        Expr::IntLit(v) => LatticeVal::Const(ConstVal::Int(*v)),
        Expr::DecimalLit { mantissa, .. } => LatticeVal::Const(ConstVal::Int(*mantissa)),
        Expr::DurationLit { millis, .. } => LatticeVal::Const(ConstVal::Int(*millis)),
        Expr::BoolLit(b) => LatticeVal::Const(ConstVal::Bool(*b)),
        Expr::StrLit(s) => LatticeVal::Const(ConstVal::Str(s.clone())),
        Expr::EnumVariant { enum_name, variant } => {
            LatticeVal::Const(ConstVal::EnumVariant(enum_name.clone(), variant.clone()))
        }
        _ => LatticeVal::Bottom,
    }
}

fn fold_const_binop(op: BinOp, lhs: &ConstVal, rhs: &ConstVal) -> Option<ConstVal> {
    match (op, lhs, rhs) {
        (BinOp::Add | BinOp::CheckedAdd, ConstVal::Int(a), ConstVal::Int(b)) => {
            a.checked_add(*b).map(ConstVal::Int)
        }
        (BinOp::Sub | BinOp::CheckedSub, ConstVal::Int(a), ConstVal::Int(b)) => {
            a.checked_sub(*b).map(ConstVal::Int)
        }
        (BinOp::Mul | BinOp::CheckedMul, ConstVal::Int(a), ConstVal::Int(b)) => {
            a.checked_mul(*b).map(ConstVal::Int)
        }
        (BinOp::CheckedDiv, ConstVal::Int(a), ConstVal::Int(b)) => {
            if *b == 0 {
                None
            } else {
                a.checked_div(*b).map(ConstVal::Int)
            }
        }
        (BinOp::CheckedMod, ConstVal::Int(a), ConstVal::Int(b)) => {
            if *b == 0 {
                None
            } else {
                a.checked_rem(*b).map(ConstVal::Int)
            }
        }
        (BinOp::Eq, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a == b)),
        (BinOp::Ne, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a != b)),
        (BinOp::Lt, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a < b)),
        (BinOp::Le, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a <= b)),
        (BinOp::Gt, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a > b)),
        (BinOp::Ge, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a >= b)),
        (BinOp::Eq, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(a == b)),
        (BinOp::Ne, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(a != b)),
        (BinOp::And, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(*a && *b)),
        (BinOp::Or, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(*a || *b)),
        (BinOp::Eq, ConstVal::Str(a), ConstVal::Str(b)) => Some(ConstVal::Bool(a == b)),
        (BinOp::Ne, ConstVal::Str(a), ConstVal::Str(b)) => Some(ConstVal::Bool(a != b)),
        (BinOp::Eq, ConstVal::EnumVariant(e1, v1), ConstVal::EnumVariant(e2, v2)) => {
            Some(ConstVal::Bool(e1 == e2 && v1 == v2))
        }
        (BinOp::Ne, ConstVal::EnumVariant(e1, v1), ConstVal::EnumVariant(e2, v2)) => {
            Some(ConstVal::Bool(e1 != e2 || v1 != v2))
        }
        _ => None,
    }
}

pub(super) fn sccp_expr(
    expr: &mut Expr,
    env: &mut SccpEnv,
    pure_fns: &BTreeSet<String>,
    folded: &mut usize,
) {
    let replacement: Option<Expr> = match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => None,
        Expr::Var(name) => {
            if let Some(LatticeVal::Const(c)) = env.get(name) {
                *folded = folded.saturating_add(1);
                Some(c.to_expr())
            } else {
                None
            }
        }
        Expr::UnaryNeg(inner) => {
            sccp_expr(inner, env, pure_fns, folded);
            if let Expr::IntLit(v) = inner.as_ref() {
                if let Some(neg) = v.checked_neg() {
                    *folded = folded.saturating_add(1);
                    Some(Expr::IntLit(neg))
                } else {
                    None
                }
            } else {
                None
            }
        }
        Expr::UnaryNot(inner) => {
            sccp_expr(inner, env, pure_fns, folded);
            match inner.as_mut() {
                Expr::BoolLit(b) => {
                    *folded = folded.saturating_add(1);
                    Some(Expr::BoolLit(!*b))
                }
                Expr::UnaryNot(double_inner) => {
                    *folded = folded.saturating_add(1);
                    Some(std::mem::replace(
                        double_inner.as_mut(),
                        Expr::BoolLit(false),
                    ))
                }
                _ => None,
            }
        }
        Expr::BinOp { op, lhs, rhs } => {
            let op_copy = *op;
            sccp_expr(lhs, env, pure_fns, folded);

            // Short-circuit constant boolean folding before evaluating RHS.
            if op_copy == BinOp::And {
                if matches!(lhs.as_ref(), Expr::BoolLit(false)) {
                    *folded = folded.saturating_add(1);
                    *expr = Expr::BoolLit(false);
                    return;
                }
                if matches!(lhs.as_ref(), Expr::BoolLit(true)) {
                    sccp_expr(rhs, env, pure_fns, folded);
                    *folded = folded.saturating_add(1);
                    let taken = std::mem::replace(rhs.as_mut(), Expr::BoolLit(false));
                    *expr = taken;
                    return;
                }
            } else if op_copy == BinOp::Or {
                if matches!(lhs.as_ref(), Expr::BoolLit(true)) {
                    *folded = folded.saturating_add(1);
                    *expr = Expr::BoolLit(true);
                    return;
                }
                if matches!(lhs.as_ref(), Expr::BoolLit(false)) {
                    sccp_expr(rhs, env, pure_fns, folded);
                    *folded = folded.saturating_add(1);
                    let taken = std::mem::replace(rhs.as_mut(), Expr::BoolLit(false));
                    *expr = taken;
                    return;
                }
            }

            sccp_expr(rhs, env, pure_fns, folded);

            if let (LatticeVal::Const(lc), LatticeVal::Const(rc)) =
                (eval_const_expr(lhs), eval_const_expr(rhs))
            {
                if let Some(res) = fold_const_binop(op_copy, &lc, &rc) {
                    *folded = folded.saturating_add(1);
                    Some(res.to_expr())
                } else {
                    None
                }
            } else {
                // Algebraic identity simplifications for pure operands.
                match op_copy {
                    BinOp::Add | BinOp::CheckedAdd => {
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(lhs.as_mut(), Expr::IntLit(0)))
                        } else if matches!(lhs.as_ref(), Expr::IntLit(0)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(rhs.as_mut(), Expr::IntLit(0)))
                        } else {
                            None
                        }
                    }
                    BinOp::Sub | BinOp::CheckedSub => {
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(lhs.as_mut(), Expr::IntLit(0)))
                        } else if lhs == rhs && is_expr_pure(lhs, pure_fns) {
                            *folded = folded.saturating_add(1);
                            Some(Expr::IntLit(0))
                        } else {
                            None
                        }
                    }
                    BinOp::Mul | BinOp::CheckedMul => {
                        if matches!(rhs.as_ref(), Expr::IntLit(1)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(lhs.as_mut(), Expr::IntLit(0)))
                        } else if matches!(lhs.as_ref(), Expr::IntLit(1)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(rhs.as_mut(), Expr::IntLit(0)))
                        } else if (matches!(rhs.as_ref(), Expr::IntLit(0))
                            && is_expr_pure(lhs, pure_fns))
                            || (matches!(lhs.as_ref(), Expr::IntLit(0))
                                && is_expr_pure(rhs, pure_fns))
                        {
                            *folded = folded.saturating_add(1);
                            Some(Expr::IntLit(0))
                        } else {
                            None
                        }
                    }
                    BinOp::CheckedDiv => {
                        if matches!(rhs.as_ref(), Expr::IntLit(1)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(lhs.as_mut(), Expr::IntLit(0)))
                        } else {
                            None
                        }
                    }
                    BinOp::CheckedMod => {
                        if matches!(rhs.as_ref(), Expr::IntLit(1)) && is_expr_pure(lhs, pure_fns) {
                            *folded = folded.saturating_add(1);
                            Some(Expr::IntLit(0))
                        } else {
                            None
                        }
                    }
                    BinOp::And => {
                        if matches!(rhs.as_ref(), Expr::BoolLit(true)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(lhs.as_mut(), Expr::BoolLit(false)))
                        } else if matches!(rhs.as_ref(), Expr::BoolLit(false))
                            && is_expr_pure(lhs, pure_fns)
                        {
                            *folded = folded.saturating_add(1);
                            Some(Expr::BoolLit(false))
                        } else {
                            None
                        }
                    }
                    BinOp::Or => {
                        if matches!(rhs.as_ref(), Expr::BoolLit(false)) {
                            *folded = folded.saturating_add(1);
                            Some(std::mem::replace(lhs.as_mut(), Expr::BoolLit(false)))
                        } else if matches!(rhs.as_ref(), Expr::BoolLit(true))
                            && is_expr_pure(lhs, pure_fns)
                        {
                            *folded = folded.saturating_add(1);
                            Some(Expr::BoolLit(true))
                        } else {
                            None
                        }
                    }
                    BinOp::Eq | BinOp::Le | BinOp::Ge => {
                        if lhs == rhs && is_expr_pure(lhs, pure_fns) {
                            *folded = folded.saturating_add(1);
                            Some(Expr::BoolLit(true))
                        } else {
                            None
                        }
                    }
                    BinOp::Ne | BinOp::Lt | BinOp::Gt => {
                        if lhs == rhs && is_expr_pure(lhs, pure_fns) {
                            *folded = folded.saturating_add(1);
                            Some(Expr::BoolLit(false))
                        } else {
                            None
                        }
                    }
                }
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            sccp_expr(cond, env, pure_fns, folded);
            match cond.as_ref() {
                Expr::BoolLit(true) => {
                    // Dead else-branch pruned.
                    sccp_expr(then_expr, env, pure_fns, folded);
                    *folded = folded.saturating_add(1);
                    Some(std::mem::replace(then_expr.as_mut(), Expr::BoolLit(false)))
                }
                Expr::BoolLit(false) => {
                    // Dead then-branch pruned.
                    sccp_expr(else_expr, env, pure_fns, folded);
                    *folded = folded.saturating_add(1);
                    Some(std::mem::replace(else_expr.as_mut(), Expr::BoolLit(false)))
                }
                _ => {
                    let mut then_env = env.clone();
                    let mut else_env = env.clone();
                    sccp_expr(then_expr, &mut then_env, pure_fns, folded);
                    sccp_expr(else_expr, &mut else_env, pure_fns, folded);
                    *env = meet_sccp_envs(&then_env, &else_env);
                    if then_expr == else_expr && is_expr_pure(cond, pure_fns) {
                        *folded = folded.saturating_add(1);
                        Some(std::mem::replace(then_expr.as_mut(), Expr::BoolLit(false)))
                    } else {
                        None
                    }
                }
            }
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                sccp_expr(arg, env, pure_fns, folded);
            }
            None
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                sccp_expr(val, env, pure_fns, folded);
            }
            None
        }
        Expr::FieldAccess { target, field } => {
            sccp_expr(target, env, pure_fns, folded);
            if let Expr::RecordLit { fields, .. } = target.as_mut() {
                let all_others_pure = fields
                    .iter()
                    .all(|(k, v)| k == field || is_expr_pure(v, pure_fns));
                if all_others_pure {
                    if let Some(idx) = fields.iter().position(|(k, _)| k == field)
                        && let Some((_, field_expr)) = fields.get_mut(idx)
                    {
                        *folded = folded.saturating_add(1);
                        Some(std::mem::replace(field_expr, Expr::IntLit(0)))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        }
        Expr::Match { scrutinee, arms } => {
            sccp_expr(scrutinee, env, pure_fns, folded);
            if let Expr::EnumVariant { enum_name, variant } = scrutinee.as_ref() {
                let matched_idx = arms
                    .iter()
                    .position(|arm| arm.enum_name == *enum_name && arm.variant == *variant);
                if let Some(idx) = matched_idx
                    && let Some(arm) = arms.get_mut(idx)
                {
                    sccp_expr(&mut arm.body, env, pure_fns, folded);
                    *folded = folded.saturating_add(1);
                    Some(std::mem::replace(&mut arm.body, Expr::IntLit(0)))
                } else {
                    None
                }
            } else {
                let mut merged: Option<SccpEnv> = None;
                for arm in arms {
                    let mut arm_env = env.clone();
                    sccp_expr(&mut arm.body, &mut arm_env, pure_fns, folded);
                    merged = Some(match merged {
                        None => arm_env,
                        Some(prev) => meet_sccp_envs(&prev, &arm_env),
                    });
                }
                if let Some(m) = merged {
                    *env = m;
                }
                None
            }
        }
        Expr::Block(block) => {
            let mut inner_env = env.clone();
            sccp_block(block, &mut inner_env, pure_fns, folded);
            // Propagate updates to outer mutable variables.
            for (k, v) in env.iter_mut() {
                if let Some(inner_v) = inner_env.remove(k) {
                    *v = inner_v;
                }
            }
            None
        }
    };

    if let Some(new_expr) = replacement {
        *expr = new_expr;
    }
}

fn sccp_block(
    block: &mut Block,
    env: &mut SccpEnv,
    pure_fns: &BTreeSet<String>,
    folded: &mut usize,
) {
    let mut new_stmts = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts) {
        match &mut stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                sccp_expr(value, env, pure_fns, folded);
                let val = eval_const_expr(value);
                env.insert(name.clone(), val);
                new_stmts.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                sccp_expr(value, env, pure_fns, folded);
                let val = eval_const_expr(value);
                env.insert(name.clone(), val);
                new_stmts.push(stmt);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                sccp_expr(start, env, pure_fns, folded);
                sccp_expr(end, env, pure_fns, folded);

                // Zero-trip constant loop pruning.
                if let (Expr::IntLit(s), Expr::IntLit(e)) = (&*start, &*end)
                    && s >= e
                {
                    *folded = folded.saturating_add(1);
                    continue;
                }

                // Sound fixed-point widening: all variables mutated in the loop
                // body become Bottom before analyzing the body.
                let mut mutated = BTreeSet::new();
                collect_assigned_vars_block(body, &mut mutated);
                for m in &mutated {
                    env.insert(m.clone(), LatticeVal::Bottom);
                }

                let prev_var = env.get(var).cloned();
                let induction_val = match (&*start, &*end) {
                    (Expr::IntLit(s), Expr::IntLit(e)) if s.checked_add(1) == Some(*e) => {
                        LatticeVal::Const(ConstVal::Int(*s))
                    }
                    _ => LatticeVal::Bottom,
                };
                env.insert(var.clone(), induction_val);

                sccp_block(body, env, pure_fns, folded);

                match prev_var {
                    Some(prev) => {
                        env.insert(var.clone(), prev);
                    }
                    None => {
                        env.remove(var);
                    }
                }
                for m in mutated {
                    env.insert(m, LatticeVal::Bottom);
                }
                new_stmts.push(stmt);
            }
            Stmt::Return { value, .. } => {
                sccp_expr(value, env, pure_fns, folded);
                new_stmts.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                sccp_expr(expr, env, pure_fns, folded);
                new_stmts.push(stmt);
            }
        }
    }
    block.stmts = new_stmts;
    if let Some(tail) = block.tail.as_deref_mut() {
        sccp_expr(tail, env, pure_fns, folded);
    }
}

pub(super) fn run_sccp_fn(
    func: &FnDecl,
    body: &mut Block,
    pure_fns: &BTreeSet<String>,
    report: &mut P1MirOptimizationReport,
) {
    let mut env = SccpEnv::new();
    for param in &func.params {
        env.insert(param.name.clone(), LatticeVal::Bottom);
    }
    sccp_block(body, &mut env, pure_fns, &mut report.folded_constants);
}
