//! @spec(SPEC-M4)
//! Part 1B: Nested Compile-Time Constant Folding & Witness Verification.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Block, Expr, FnDecl, Stmt};

use super::match_compile::expr_to_rust_str;
use super::{ERR_MIR_CONST_DIV_ZERO, ERR_MIR_CONST_OVERFLOW, MirDiagnostic};

// ============================================================================
// Part 1B: Nested Compile-Time Constant Folding & Witness Verification
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConstVal {
    Int(i128),
    Bool(bool),
}

struct ConstFoldChecker<'a> {
    func_name: &'a str,
    diagnostics: &'a mut Vec<MirDiagnostic>,
    emitted_keys: BTreeSet<(String, String)>,
}

impl<'a> ConstFoldChecker<'a> {
    fn new(func_name: &'a str, diagnostics: &'a mut Vec<MirDiagnostic>) -> Self {
        Self {
            func_name,
            diagnostics,
            emitted_keys: BTreeSet::new(),
        }
    }

    fn emit_div_zero(&mut self, witness: String) {
        let key = (ERR_MIR_CONST_DIV_ZERO.to_string(), witness.clone());
        if !self.emitted_keys.insert(key) {
            return;
        }
        self.diagnostics.push(MirDiagnostic {
            code: ERR_MIR_CONST_DIV_ZERO.to_string(),
            function: self.func_name.to_string(),
            message: format!(
                "{ERR_MIR_CONST_DIV_ZERO}: compile-time division by zero ({witness}) in function `{}`",
                self.func_name
            ),
            witness: Some(witness),
            fix_hint: "Ensure the divisor is proven non-zero before dividing.".to_string(),
        });
    }

    fn emit_overflow(&mut self, op_desc: &str, witness: String) {
        let key = (ERR_MIR_CONST_OVERFLOW.to_string(), witness.clone());
        if !self.emitted_keys.insert(key) {
            return;
        }
        self.diagnostics.push(MirDiagnostic {
            code: ERR_MIR_CONST_OVERFLOW.to_string(),
            function: self.func_name.to_string(),
            message: format!(
                "{ERR_MIR_CONST_OVERFLOW}: compile-time {op_desc} overflow ({witness}) in function `{}`",
                self.func_name
            ),
            witness: Some(witness),
            fix_hint: "Keep compile-time arithmetic operands and results within signed bounds."
                .to_string(),
        });
    }

    fn check_block(
        &mut self,
        block: &Block,
        env: &mut BTreeMap<String, ConstVal>,
    ) -> Option<ConstVal> {
        let outer_keys: BTreeSet<String> = env.keys().cloned().collect();
        let saved_outer = env.clone();
        let mut inner_declared: BTreeSet<String> = BTreeSet::new();

        for stmt in &block.stmts {
            self.check_stmt(stmt, env, &mut inner_declared);
        }
        let tail_val = block
            .tail
            .as_deref()
            .and_then(|tail| self.eval_expr(tail, env));

        // Remove inner-only bindings and restore any outer bindings that were shadowed.
        let current_keys: Vec<String> = env.keys().cloned().collect();
        for key in current_keys {
            if !outer_keys.contains(&key) {
                env.remove(&key);
            }
        }
        for key in inner_declared {
            if let Some(orig) = saved_outer.get(&key).copied() {
                env.insert(key, orig);
            } else {
                env.remove(&key);
            }
        }

        tail_val
    }

    fn check_stmt(
        &mut self,
        stmt: &Stmt,
        env: &mut BTreeMap<String, ConstVal>,
        inner_declared: &mut BTreeSet<String>,
    ) {
        match stmt {
            Stmt::Let {
                name,
                ty: _,
                value,
                span: _,
            }
            | Stmt::Var {
                name,
                ty: _,
                value,
                span: _,
            } => {
                let val = self.eval_expr(value, env);
                inner_declared.insert(name.clone());
                match val {
                    Some(v) => {
                        env.insert(name.clone(), v);
                    }
                    None => {
                        env.remove(name);
                    }
                }
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                let val = self.eval_expr(value, env);
                match val {
                    Some(v) => {
                        env.insert(name.clone(), v);
                    }
                    None => {
                        env.remove(name);
                    }
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span: _,
            } => {
                let _ = self.eval_expr(start, env);
                let _ = self.eval_expr(end, env);

                // Invalidate any variable mutated inside the loop body before checking it
                // so loop-carried `var` accumulators are never treated as loop-invariant constants.
                let mut mutated = BTreeSet::new();
                collect_assigned_vars_block(body, &mut mutated);
                for name in &mutated {
                    env.remove(name);
                }

                let mut body_env = env.clone();
                body_env.remove(var);
                let _ = self.check_block(body, &mut body_env);

                for name in &mutated {
                    env.remove(name);
                }
            }
            Stmt::Return { value, span: _ } => {
                let _ = self.eval_expr(value, env);
            }
            Stmt::Expr { expr, span: _ } => {
                let _ = self.eval_expr(expr, env);
            }
        }
    }

    fn eval_expr(&mut self, expr: &Expr, env: &mut BTreeMap<String, ConstVal>) -> Option<ConstVal> {
        match expr {
            Expr::IntLit(v) => Some(ConstVal::Int(*v)),
            Expr::DecimalLit { mantissa, .. } => Some(ConstVal::Int(*mantissa)),
            Expr::DurationLit { millis, .. } => Some(ConstVal::Int(*millis)),
            Expr::BoolLit(b) => Some(ConstVal::Bool(*b)),
            Expr::StrLit(_) | Expr::EnumVariant { .. } => None,
            Expr::Var(name) => env.get(name).copied(),
            Expr::UnaryNeg(inner) => {
                let val = self.eval_expr(inner, env)?;
                let ConstVal::Int(v) = val else {
                    return None;
                };
                match v.checked_neg() {
                    Some(neg) if i64::try_from(neg).is_ok() => Some(ConstVal::Int(neg)),
                    _ => {
                        self.emit_overflow("negation", format!("-({v})"));
                        None
                    }
                }
            }
            Expr::UnaryNot(inner) => {
                let val = self.eval_expr(inner, env)?;
                let ConstVal::Bool(b) = val else {
                    return None;
                };
                Some(ConstVal::Bool(!b))
            }
            Expr::BinOp { op, lhs, rhs } => {
                let lhs_val = self.eval_expr(lhs, env);
                let rhs_val = self.eval_expr(rhs, env);
                match (lhs_val, rhs_val) {
                    (Some(ConstVal::Int(a)), Some(ConstVal::Int(b))) => {
                        self.eval_int_binop(*op, a, b)
                    }
                    (None, Some(ConstVal::Int(0)))
                        if matches!(op, BinOp::CheckedDiv | BinOp::CheckedMod) =>
                    {
                        let sym = if matches!(op, BinOp::CheckedDiv) {
                            "/"
                        } else {
                            "%"
                        };
                        self.emit_div_zero(format!("{} {sym} 0", expr_to_rust_str(lhs)));
                        None
                    }
                    (Some(ConstVal::Bool(a)), Some(ConstVal::Bool(b))) => match op {
                        BinOp::Eq => Some(ConstVal::Bool(a == b)),
                        BinOp::Ne => Some(ConstVal::Bool(a != b)),
                        BinOp::And => Some(ConstVal::Bool(a && b)),
                        BinOp::Or => Some(ConstVal::Bool(a || b)),
                        BinOp::Add
                        | BinOp::Sub
                        | BinOp::Mul
                        | BinOp::CheckedAdd
                        | BinOp::CheckedSub
                        | BinOp::CheckedMul
                        | BinOp::CheckedDiv
                        | BinOp::CheckedMod
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge => None,
                    },
                    (Some(ConstVal::Bool(false)), None) if *op == BinOp::And => {
                        Some(ConstVal::Bool(false))
                    }
                    (Some(ConstVal::Bool(true)), None) if *op == BinOp::Or => {
                        Some(ConstVal::Bool(true))
                    }
                    _ => None,
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let cond_val = self.eval_expr(cond, env);

                // Always inspect BOTH branches for nested constant overflow / div-by-zero.
                let mut then_env = env.clone();
                let then_val = self.eval_expr(then_expr, &mut then_env);

                let mut else_env = env.clone();
                let else_val = self.eval_expr(else_expr, &mut else_env);

                // Reconcile outer bindings: retain only bindings whose constant value agrees
                // across both branches.
                let outer_keys: Vec<String> = env.keys().cloned().collect();
                for key in outer_keys {
                    match (then_env.get(&key).copied(), else_env.get(&key).copied()) {
                        (Some(a), Some(b)) if a == b => {
                            env.insert(key, a);
                        }
                        _ => {
                            env.remove(&key);
                        }
                    }
                }

                match cond_val {
                    Some(ConstVal::Bool(true)) => then_val,
                    Some(ConstVal::Bool(false)) => else_val,
                    _ => match (then_val, else_val) {
                        (Some(a), Some(b)) if a == b => Some(a),
                        _ => None,
                    },
                }
            }
            Expr::Call { name, args } => {
                let mut eval_args = Vec::with_capacity(args.len());
                for arg in args {
                    eval_args.push(self.eval_expr(arg, env));
                }

                if (name == "div" || name == "checked_div") && eval_args.len() == 2 {
                    if eval_args[1] == Some(ConstVal::Int(0)) {
                        let witness = match eval_args[0] {
                            Some(ConstVal::Int(a)) => format!("{a} / 0"),
                            _ => format!("{} / 0", expr_to_rust_str(&args[0])),
                        };
                        self.emit_div_zero(witness);
                        return None;
                    }
                    if let (Some(ConstVal::Int(a)), Some(ConstVal::Int(b))) =
                        (eval_args[0], eval_args[1])
                    {
                        let i128_res = a.checked_div(b);
                        let i64_res = i64::try_from(a)
                            .ok()
                            .zip(i64::try_from(b).ok())
                            .and_then(|(x, y)| x.checked_div(y));
                        match (i128_res, i64_res) {
                            (Some(res), Some(_)) => return Some(ConstVal::Int(res)),
                            _ => {
                                self.emit_overflow("division", format!("{a} / {b}"));
                                return None;
                            }
                        }
                    }
                }
                None
            }
            Expr::Perform { args, .. } => {
                for arg in args {
                    let _ = self.eval_expr(arg, env);
                }
                None
            }
            Expr::RecordLit { fields, .. } => {
                for (_, field_expr) in fields {
                    let _ = self.eval_expr(field_expr, env);
                }
                None
            }
            Expr::FieldAccess { target, .. } => {
                let _ = self.eval_expr(target, env);
                None
            }
            Expr::Match { scrutinee, arms } => {
                let _ = self.eval_expr(scrutinee, env);
                if arms.is_empty() {
                    return None;
                }
                let mut arm_envs = Vec::with_capacity(arms.len());
                let mut arm_vals = Vec::with_capacity(arms.len());
                for arm in arms {
                    let mut arm_env = env.clone();
                    let arm_val = self.eval_expr(&arm.body, &mut arm_env);
                    arm_envs.push(arm_env);
                    arm_vals.push(arm_val);
                }

                // Reconcile outer bindings across all match arms.
                let outer_keys: Vec<String> = env.keys().cloned().collect();
                for key in outer_keys {
                    let first = arm_envs[0].get(&key).copied();
                    let all_agree = first.is_some()
                        && arm_envs
                            .iter()
                            .all(|a_env| a_env.get(&key).copied() == first);
                    if let (true, Some(val)) = (all_agree, first) {
                        env.insert(key, val);
                    } else {
                        env.remove(&key);
                    }
                }

                let first_val = arm_vals[0];
                if first_val.is_some() && arm_vals.iter().all(|v| *v == first_val) {
                    first_val
                } else {
                    None
                }
            }
            Expr::Block(block) => self.check_block(block, env),
        }
    }

    fn eval_int_binop(&mut self, op: BinOp, a: i128, b: i128) -> Option<ConstVal> {
        match op {
            BinOp::Add | BinOp::CheckedAdd => {
                let i128_res = a.checked_add(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_add(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("addition", format!("{a} + {b}"));
                        None
                    }
                }
            }
            BinOp::Sub | BinOp::CheckedSub => {
                let i128_res = a.checked_sub(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_sub(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("subtraction", format!("{a} - {b}"));
                        None
                    }
                }
            }
            BinOp::Mul | BinOp::CheckedMul => {
                let i128_res = a.checked_mul(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_mul(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("multiplication", format!("{a} * {b}"));
                        None
                    }
                }
            }
            BinOp::CheckedDiv => {
                if b == 0 {
                    self.emit_div_zero(format!("{a} / 0"));
                    return None;
                }
                let i128_res = a.checked_div(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_div(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("division", format!("{a} / {b}"));
                        None
                    }
                }
            }
            BinOp::CheckedMod => {
                if b == 0 {
                    self.emit_div_zero(format!("{a} % 0"));
                    return None;
                }
                let i128_res = a.checked_rem(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_rem(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("remainder", format!("{a} % {b}"));
                        None
                    }
                }
            }
            BinOp::Eq => Some(ConstVal::Bool(a == b)),
            BinOp::Ne => Some(ConstVal::Bool(a != b)),
            BinOp::Lt => Some(ConstVal::Bool(a < b)),
            BinOp::Le => Some(ConstVal::Bool(a <= b)),
            BinOp::Gt => Some(ConstVal::Bool(a > b)),
            BinOp::Ge => Some(ConstVal::Bool(a >= b)),
            BinOp::And | BinOp::Or => None,
        }
    }
}

fn collect_assigned_vars_block(block: &Block, out: &mut BTreeSet<String>) {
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
        Stmt::Expr { expr, .. } => {
            collect_assigned_vars_expr(expr, out);
        }
    }
}

fn collect_assigned_vars_expr(expr: &Expr, out: &mut BTreeSet<String>) {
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
            for (_, field_expr) in fields {
                collect_assigned_vars_expr(field_expr, out);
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

pub(super) fn check_nested_const_folding_fn(func: &FnDecl, diagnostics: &mut Vec<MirDiagnostic>) {
    let mut checker = ConstFoldChecker::new(&func.name, diagnostics);
    let mut env = BTreeMap::new();
    let _ = checker.check_block(&func.body, &mut env);
}

