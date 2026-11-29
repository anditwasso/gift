//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

use super::*;

use crate::diagnostic_catalog_ssot::{
    ERR_E_NUM_UNIT_MISMATCH, ERR_E_OWN_CAPTURE_ZONE_A, ERR_E_SYN_DUP_FIELD, ERR_E_TYP_ARG_ARITY,
    ERR_E_TYP_ARG_MISMATCH,
};

const ERR_E_LOW_CTOR_ARITY: &str = "E-LOW-CTOR-ARITY";
const ERR_E_LOW_DIVERGE_ARITY: &str = "E-LOW-DIVERGE-ARITY";
const ERR_E_LOW_MISSING_CTOR_FIELD: &str = "E-LOW-MISSING-CTOR-FIELD";
const ERR_E_LOW_UNKNOWN_CALLEE: &str = "E-LOW-UNKNOWN-CALLEE";
const ERR_E_LOW_UNSUPPORTED_METHOD: &str = "E-LOW-UNSUPPORTED-METHOD";
const ERR_E_SEM_LOOP_CTRL_OUTSIDE_LOOP: &str = "E-SEM-LOOP-CTRL-OUTSIDE-LOOP";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNBOUND_VAR: &str = "E-TYP-UNBOUND-VAR";

pub(super) fn collect_pattern_names(pattern: &Pattern, names: &mut std::collections::BTreeSet<String>) {
    match pattern {
        Pattern::Ident(name, _) => {
            names.insert(name.clone());
        }
        Pattern::Construct { fields, .. } => {
            for field in fields {
                if let Some(binding) = &field.binding {
                    collect_pattern_names(binding, names);
                } else {
                    names.insert(field.name.clone());
                }
            }
        }
        Pattern::Wildcard(_) | Pattern::Literal(_, _) => {}
    }
}

pub(super) fn collect_free_expr_names(
    expr: &Expr,
    bound: &mut std::collections::BTreeSet<String>,
    free: &mut std::collections::BTreeSet<String>,
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    match expr {
        Expr::Ident { name, .. } => {
            if !bound.contains(name) {
                free.insert(name.clone());
            }
        }
        Expr::Unary { expr, .. }
        | Expr::IncompleteMemberAccess { base: expr, .. }
        | Expr::Try { expr, .. } => collect_free_expr_names(expr, bound, free, depth + 1),
        Expr::Binary { lhs, rhs, .. } => {
            collect_free_expr_names(lhs, bound, free, depth + 1);
            collect_free_expr_names(rhs, bound, free, depth + 1);
        }
        Expr::Call { args, .. } | Expr::Construct { args, .. } => {
            for arg in args {
                let value = match arg {
                    CallArg::Positional(value) | CallArg::Named { value, .. } => value,
                };
                collect_free_expr_names(value, bound, free, depth + 1);
            }
        }
        Expr::IndirectCall { callee, args, .. } => {
            collect_free_expr_names(callee, bound, free, depth + 1);
            for arg in args {
                let value = match arg {
                    CallArg::Positional(value) | CallArg::Named { value, .. } => value,
                };
                collect_free_expr_names(value, bound, free, depth + 1);
            }
        }
        Expr::Lambda { params, body, .. } => {
            let mut nested_bound = bound.clone();
            for param in params {
                nested_bound.insert(param.name.clone());
            }
            collect_free_expr_names(body, &mut nested_bound, free, depth + 1);
        }
        Expr::MethodCall { receiver, args, .. } => {
            collect_free_expr_names(receiver, bound, free, depth + 1);
            for arg in args {
                let value = match arg {
                    CallArg::Positional(value) | CallArg::Named { value, .. } => value,
                };
                collect_free_expr_names(value, bound, free, depth + 1);
            }
        }
        Expr::FieldAccess { receiver, .. } => {
            collect_free_expr_names(receiver, bound, free, depth + 1);
        }
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            collect_free_expr_names(target, bound, free, depth + 1);
            collect_free_expr_names(index, bound, free, depth + 1);
            for extra in extra_indices {
                collect_free_expr_names(extra, bound, free, depth + 1);
            }
        }
        Expr::ListLit { elements, .. } | Expr::SetLit { elements, .. } => {
            for element in elements {
                collect_free_expr_names(element, bound, free, depth + 1);
            }
        }
        Expr::MapLit { entries, .. } => {
            for (key, value) in entries {
                collect_free_expr_names(key, bound, free, depth + 1);
                collect_free_expr_names(value, bound, free, depth + 1);
            }
        }
        Expr::When(when) => collect_free_when_names(when, bound, free, depth + 1),
        Expr::Match(match_expr) => {
            collect_free_expr_names(&match_expr.scrutinee, bound, free, depth + 1);
            for arm in &match_expr.arms {
                let mut arm_bound = bound.clone();
                collect_pattern_names(&arm.pattern, &mut arm_bound);
                match &arm.body {
                    MatchArmBody::Block(block) => {
                        collect_free_block_names(block, &mut arm_bound, free, depth + 1);
                    }
                    MatchArmBody::Expr(expr) => {
                        collect_free_expr_names(expr, &mut arm_bound, free, depth + 1);
                    }
                }
            }
        }
        Expr::Literal(_, _)
        | Expr::Wildcard(_)
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::IncompleteLeadingDotVariant { .. } => {}
    }
}

fn collect_free_when_names(
    when: &WhenExpr,
    bound: &mut std::collections::BTreeSet<String>,
    free: &mut std::collections::BTreeSet<String>,
    depth: usize,
) {
    collect_free_expr_names(&when.cond, bound, free, depth + 1);
    let mut then_bound = bound.clone();
    collect_free_block_names(&when.then_block, &mut then_bound, free, depth + 1);
    if let Some(branch) = &when.else_branch {
        match branch.as_ref() {
            ElseBranch::ElseWhen(nested) => {
                collect_free_when_names(nested, bound, free, depth + 1);
            }
            ElseBranch::ElseBlock(block) => {
                let mut else_bound = bound.clone();
                collect_free_block_names(block, &mut else_bound, free, depth + 1);
            }
        }
    }
}

fn collect_free_block_names(
    block: &Block,
    bound: &mut std::collections::BTreeSet<String>,
    free: &mut std::collections::BTreeSet<String>,
    depth: usize,
) {
    if depth >= MAX_RECURSION_DEPTH {
        return;
    }
    for stmt in &block.stmts {
        match stmt {
            Stmt::Bind(bind) => {
                collect_free_expr_names(&bind.value, bound, free, depth + 1);
                collect_pattern_names(&bind.pattern, bound);
            }
            Stmt::Check {
                cond,
                within,
                else_block,
                ..
            } => {
                collect_free_expr_names(cond, bound, free, depth + 1);
                if let Some(within) = within {
                    collect_free_expr_names(within, bound, free, depth + 1);
                }
                let mut branch_bound = bound.clone();
                collect_free_block_names(else_block, &mut branch_bound, free, depth + 1);
            }
            Stmt::For {
                var,
                iter,
                step,
                within,
                body,
                ..
            } => {
                collect_free_expr_names(iter, bound, free, depth + 1);
                if let Some(step) = step {
                    collect_free_expr_names(step, bound, free, depth + 1);
                }
                if let Some(within) = within {
                    collect_free_expr_names(within, bound, free, depth + 1);
                }
                let mut loop_bound = bound.clone();
                loop_bound.insert(var.clone());
                collect_free_block_names(body, &mut loop_bound, free, depth + 1);
            }
            Stmt::When(when) => collect_free_when_names(when, bound, free, depth + 1),
            Stmt::Match(match_expr) => {
                collect_free_expr_names(&match_expr.scrutinee, bound, free, depth + 1);
                for arm in &match_expr.arms {
                    let mut arm_bound = bound.clone();
                    collect_pattern_names(&arm.pattern, &mut arm_bound);
                    match &arm.body {
                        MatchArmBody::Block(block) => {
                            collect_free_block_names(block, &mut arm_bound, free, depth + 1);
                        }
                        MatchArmBody::Expr(expr) => {
                            collect_free_expr_names(expr, &mut arm_bound, free, depth + 1);
                        }
                    }
                }
            }
            Stmt::StateTransition { target, value, .. } => {
                collect_free_expr_names(target, bound, free, depth + 1);
                collect_free_expr_names(value, bound, free, depth + 1);
            }
            Stmt::Expr(expr) => collect_free_expr_names(expr, bound, free, depth + 1),
        }
    }
}

impl DirectLowerer {
    pub(super) fn lower_expr(&mut self, expr: &Expr) -> HirExpr {
        if self.enter_recursion(expr.span()).is_err() {
            return HirExpr {
                kind: HirExprKind::Wildcard,
                ty: HirType::Unknown,
            };
        }
        let out = self.lower_expr_inner(expr);
        self.leave_recursion();
        out
    }

    fn lower_expr_inner(&mut self, expr: &Expr) -> HirExpr {
        match expr {
            Expr::Literal(lit, _) => {
                let ty = match lit {
                    Literal::Int(_) => HirType::Int,
                    Literal::Float(_) => HirType::Float,
                    Literal::Duration(_) => HirType::Duration,
                    Literal::Unit { unit, scale, .. } => HirType::Decimal {
                        unit: unit.clone(),
                        scale: *scale,
                    },
                    Literal::Str(_) => HirType::Str,
                    Literal::Bool(_) => HirType::Bool,
                };
                HirExpr {
                    kind: HirExprKind::Literal(lit.clone()),
                    ty,
                }
            }
            Expr::Wildcard(_) => HirExpr {
                kind: HirExprKind::Wildcard,
                ty: HirType::Unknown,
            },
            Expr::Ident { name, span } => {
                let ty = self.lookup_var(name);
                if !self.is_bound(name) {
                    // Reject unbound identifiers during lowering (preventing forms like `1d`,
                    // where a number is followed by a non-unit letter, from silently passing `check` as `Unknown`).
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_TYP_UNBOUND_VAR,
                        message: format!(
                            "unbound identifier `{name}`: neither a parameter/local binding nor a declared function (if intended as a duration literal, valid SI units are ns/us/ms/s/m, excluding days `d`)"
                        ),
                        span: *span,
                    });
                }
                HirExpr {
                    kind: HirExprKind::Var(name.clone()),
                    ty,
                }
            }
            Expr::Break(span) => {
                if self.loop_depth == 0 {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_SEM_LOOP_CTRL_OUTSIDE_LOOP,
                        message: "`break` is only allowed inside a `for` loop body".to_string(),
                        span: *span,
                    });
                }
                HirExpr {
                    kind: HirExprKind::Break,
                    ty: HirType::Never,
                }
            }
            Expr::Continue(span) => {
                if self.loop_depth == 0 {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_SEM_LOOP_CTRL_OUTSIDE_LOOP,
                        message: "`continue` is only allowed inside a `for` loop body".to_string(),
                        span: *span,
                    });
                }
                HirExpr {
                    kind: HirExprKind::Continue,
                    ty: HirType::Never,
                }
            }
            Expr::Unary { op, expr, .. } => {
                let inner = self.lower_expr(expr);
                let ty = match op {
                    UnaryOp::Not => HirType::Bool,
                    UnaryOp::Neg => inner.ty.clone(),
                };
                HirExpr {
                    kind: HirExprKind::Unary {
                        op: *op,
                        expr: Box::new(inner),
                    },
                    ty,
                }
            }
            Expr::Binary { op, lhs, rhs, .. } => {
                let hl = self.lower_expr(lhs);
                let hr = self.lower_expr(rhs);
                let l_unit = self.decimal_unit_and_scale(&hl.ty);
                let r_unit = self.decimal_unit_and_scale(&hr.ty);
                if l_unit.is_some() || r_unit.is_some() {
                    let ty = match (l_unit, r_unit) {
                        (Some((lu, ls)), Some((ru, rs))) => match op {
                            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Rem => {
                                if let Err(msg) =
                                    crate::decimal_units_lowering::check_same_unit(&lu, &ru)
                                {
                                    self.diagnostics.push(LowerDiagnostic {
                                        code: ERR_E_NUM_UNIT_MISMATCH,
                                        message: msg,
                                        span: expr.span(),
                                    });
                                }
                                HirType::Decimal {
                                    unit: lu,
                                    scale: ls.max(rs),
                                }
                            }
                            BinaryOp::Eq
                            | BinaryOp::Ne
                            | BinaryOp::Lt
                            | BinaryOp::Le
                            | BinaryOp::Gt
                            | BinaryOp::Ge => {
                                if let Err(msg) =
                                    crate::decimal_units_lowering::check_same_unit(&lu, &ru)
                                {
                                    self.diagnostics.push(LowerDiagnostic {
                                        code: ERR_E_NUM_UNIT_MISMATCH,
                                        message: msg,
                                        span: expr.span(),
                                    });
                                }
                                HirType::Bool
                            }
                            BinaryOp::Mul => HirType::Decimal {
                                unit: crate::decimal_units_lowering::combine_units_mul(&lu, &ru),
                                scale: ls.saturating_add(rs),
                            },
                            BinaryOp::Div => HirType::Decimal {
                                unit: crate::decimal_units_lowering::combine_units_div(&lu, &ru),
                                scale: ls.saturating_sub(rs),
                            },
                            BinaryOp::Range | BinaryOp::RangeInclusive => {
                                if let Err(msg) =
                                    crate::decimal_units_lowering::check_same_unit(&lu, &ru)
                                {
                                    self.diagnostics.push(LowerDiagnostic {
                                        code: ERR_E_NUM_UNIT_MISMATCH,
                                        message: msg,
                                        span: expr.span(),
                                    });
                                }
                                HirType::List(Box::new(HirType::Decimal {
                                    unit: lu,
                                    scale: ls.max(rs),
                                }))
                            }
                            BinaryOp::Or | BinaryOp::And => {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_TYP_MISMATCH,
                                    message: "logical operators cannot be applied to unit-bearing numeric values".to_string(),
                                    span: expr.span(),
                                });
                                HirType::Bool
                            }
                        },
                        (Some((u, s)), None) => {
                            if matches!(op, BinaryOp::Mul | BinaryOp::Div)
                                && matches!(hr.ty, HirType::Int | HirType::Unknown)
                            {
                                HirType::Decimal { unit: u, scale: s }
                            } else if !matches!(hr.ty, HirType::Unknown | HirType::Never) {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_NUM_UNIT_MISMATCH,
                                    message: format!(
                                        "unit-bearing value `{u}` cannot be combined with unitless type `{}` via `{op:?}`",
                                        hr.ty.to_rust0()
                                    ),
                                    span: expr.span(),
                                });
                                if matches!(
                                    op,
                                    BinaryOp::Eq
                                        | BinaryOp::Ne
                                        | BinaryOp::Lt
                                        | BinaryOp::Le
                                        | BinaryOp::Gt
                                        | BinaryOp::Ge
                                ) {
                                    HirType::Bool
                                } else {
                                    HirType::Decimal { unit: u, scale: s }
                                }
                            } else if matches!(
                                op,
                                BinaryOp::Eq
                                    | BinaryOp::Ne
                                    | BinaryOp::Lt
                                    | BinaryOp::Le
                                    | BinaryOp::Gt
                                    | BinaryOp::Ge
                            ) {
                                HirType::Bool
                            } else {
                                HirType::Decimal { unit: u, scale: s }
                            }
                        }
                        (None, Some((u, s))) => {
                            if matches!(op, BinaryOp::Mul)
                                && matches!(hl.ty, HirType::Int | HirType::Unknown)
                            {
                                HirType::Decimal { unit: u, scale: s }
                            } else if !matches!(hl.ty, HirType::Unknown | HirType::Never) {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_NUM_UNIT_MISMATCH,
                                    message: format!(
                                        "unitless type `{}` cannot be combined with unit-bearing value `{u}` via `{op:?}`",
                                        hl.ty.to_rust0()
                                    ),
                                    span: expr.span(),
                                });
                                if matches!(
                                    op,
                                    BinaryOp::Eq
                                        | BinaryOp::Ne
                                        | BinaryOp::Lt
                                        | BinaryOp::Le
                                        | BinaryOp::Gt
                                        | BinaryOp::Ge
                                ) {
                                    HirType::Bool
                                } else {
                                    HirType::Decimal { unit: u, scale: s }
                                }
                            } else if matches!(
                                op,
                                BinaryOp::Eq
                                    | BinaryOp::Ne
                                    | BinaryOp::Lt
                                    | BinaryOp::Le
                                    | BinaryOp::Gt
                                    | BinaryOp::Ge
                            ) {
                                HirType::Bool
                            } else {
                                HirType::Decimal { unit: u, scale: s }
                            }
                        }
                        (None, None) => HirType::Unknown,
                    };
                    return HirExpr {
                        kind: HirExprKind::Binary {
                            op: *op,
                            lhs: Box::new(hl),
                            rhs: Box::new(hr),
                        },
                        ty,
                    };
                }
                // Operand typing obligations: arithmetic requires matching numeric types (or both `Duration`;
                // `Str + Str` concatenation is allowed), and comparisons require matching types.
                let numeric =
                    |t: &HirType| matches!(t, HirType::Int | HirType::Float | HirType::Duration);
                let operands_ok = match op {
                    BinaryOp::Add => {
                        (numeric(&hl.ty) && numeric(&hr.ty))
                            || (hl.ty == HirType::Str && hr.ty == HirType::Str)
                    }
                    BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                        numeric(&hl.ty) && numeric(&hr.ty)
                    }
                    BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => hl.ty == hr.ty,
                    BinaryOp::Or | BinaryOp::And => {
                        hl.ty == HirType::Bool && hr.ty == HirType::Bool
                    }
                    BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Range | BinaryOp::RangeInclusive => {
                        true
                    }
                };
                if !operands_ok {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_TYP_MISMATCH,
                        message: format!(
                            "incompatible operand types for operator `{}`: left `{}`, right `{}`",
                            match op {
                                BinaryOp::Add => "+",
                                BinaryOp::Sub => "-",
                                BinaryOp::Mul => "*",
                                BinaryOp::Div => "/",
                                BinaryOp::Rem => "%",
                                BinaryOp::Lt => "<",
                                BinaryOp::Le => "<=",
                                BinaryOp::Gt => ">",
                                BinaryOp::Ge => ">=",
                                BinaryOp::Or => "||",
                                BinaryOp::And => "&&",
                                _ => "?",
                            },
                            hl.ty.to_rust0(),
                            hr.ty.to_rust0()
                        ),
                        span: expr.span(),
                    });
                }
                let ty = match op {
                    BinaryOp::Or
                    | BinaryOp::And
                    | BinaryOp::Eq
                    | BinaryOp::Ne
                    | BinaryOp::Lt
                    | BinaryOp::Le
                    | BinaryOp::Gt
                    | BinaryOp::Ge => HirType::Bool,
                    BinaryOp::Range | BinaryOp::RangeInclusive => {
                        HirType::List(Box::new(HirType::Int))
                    }
                    BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::Mul
                    | BinaryOp::Div
                    | BinaryOp::Rem => hl.ty.unify(&hr.ty),
                };
                HirExpr {
                    kind: HirExprKind::Binary {
                        op: *op,
                        lhs: Box::new(hl),
                        rhs: Box::new(hr),
                    },
                    ty,
                }
            }
            Expr::Call { callee, args, .. } => {
                if self.is_local_bound(callee) {
                    let lowered_callee_ty = self.lookup_var(callee);
                    let lowered_args = self.lower_args(args);
                    let ret_ty = match &lowered_callee_ty {
                        HirType::Fn { params, ret } if params.len() == lowered_args.len() => {
                            for (expected, (_, actual)) in params.iter().zip(&lowered_args) {
                                if !expected.has_unknown()
                                    && !actual.ty.has_unknown()
                                    && expected.unify(&actual.ty).has_unknown()
                                {
                                    self.diagnostics.push(LowerDiagnostic {
                                        code: ERR_E_TYP_ARG_MISMATCH,
                                        message: format!(
                                            "indirect call argument has type `{}`, expected `{}`",
                                            actual.ty.to_rust0(),
                                            expected.to_rust0()
                                        ),
                                        span: expr.span(),
                                    });
                                }
                            }
                            (**ret).clone()
                        }
                        HirType::Fn { params, .. } => {
                            self.diagnostics.push(LowerDiagnostic {
                                code: ERR_E_TYP_ARG_ARITY,
                                message: format!(
                                    "indirect call has {} arguments, function type requires {}",
                                    lowered_args.len(),
                                    params.len()
                                ),
                                span: expr.span(),
                            });
                            HirType::Unknown
                        }
                        _ => {
                            self.diagnostics.push(LowerDiagnostic {
                                code: ERR_E_TYP_MISMATCH,
                                message: format!(
                                    "local value `{callee}` is not callable; expected a `Fn(...) -> ...` type"
                                ),
                                span: expr.span(),
                            });
                            HirType::Unknown
                        }
                    };
                    return HirExpr {
                        kind: HirExprKind::IndirectCall {
                            callee: Box::new(HirExpr {
                                kind: HirExprKind::Var(callee.clone()),
                                ty: lowered_callee_ty,
                            }),
                            args: lowered_args,
                        },
                        ty: ret_ty,
                    };
                }
                let mut lowered_args = self.lower_args(args);
                // Canonical arity of built-in diverging primitives is binary `(code, detail)` to match emitted prelude helpers.
                // Source code may pass only the diagnostic code; pad the second argument here so HIR has a single canonical form.
                if BUILTIN_DIVERGING.contains(&callee.as_str()) {
                    match lowered_args.len() {
                        0 => {
                            self.diagnostics.push(LowerDiagnostic {
                                code: ERR_E_LOW_DIVERGE_ARITY,
                                message: format!("built-in diverging primitive `{callee}` requires at least one diagnostic code argument"),
                                span: expr.span(),
                            });
                        }
                        1 => lowered_args.push((
                            None,
                            HirExpr {
                                kind: HirExprKind::Literal(Literal::Str(String::new())),
                                ty: HirType::Str,
                            },
                        )),
                        2 => {}
                        n => {
                            self.diagnostics.push(LowerDiagnostic {
                                code: ERR_E_LOW_DIVERGE_ARITY,
                                message: format!(
                                    "built-in diverging primitive `{callee}` accepts at most 2 arguments `(code, detail)`, found {n}"
                                ),
                                span: expr.span(),
                            });
                        }
                    }
                }
                let ty = match self.fn_ret_types.get(callee) {
                    Some(ty) => ty.clone(),
                    None => {
                        self.diagnostics.push(LowerDiagnostic {
                            code: ERR_E_LOW_UNKNOWN_CALLEE,
                            message: format!(
                                "call `{callee}(..)` has no matching declaration: v2.4 only allows calling local `decide`, \
                                 `port`, or built-in diverging primitives (`reject`/`abort`/`halt`/`fail`)"
                            ),
                            span: expr.span(),
                        });
                        HirType::Unknown
                    }
                };
                HirExpr {
                    kind: HirExprKind::Call {
                        callee: callee.clone(),
                        args: lowered_args,
                    },
                    ty,
                }
            }
            Expr::IndirectCall { callee, args, .. } => {
                let lowered_callee = self.lower_expr(callee);
                let lowered_args = self.lower_args(args);
                let ret_ty = match &lowered_callee.ty {
                    HirType::Fn { params, ret } if params.len() == lowered_args.len() => {
                        for (expected, (_, actual)) in params.iter().zip(&lowered_args) {
                            if *expected != HirType::Unknown
                                && actual.ty != HirType::Unknown
                                && *expected != actual.ty
                            {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_TYP_MISMATCH,
                                    message: format!(
                                        "indirect call argument has type `{}`, expected `{}`",
                                        actual.ty.to_rust0(),
                                        expected.to_rust0()
                                    ),
                                    span: expr.span(),
                                });
                            }
                        }
                        (**ret).clone()
                    }
                    HirType::Fn { params, .. } => {
                        self.diagnostics.push(LowerDiagnostic {
                            code: ERR_E_TYP_MISMATCH,
                            message: format!(
                                "indirect call has {} arguments, function type requires {}",
                                lowered_args.len(),
                                params.len()
                            ),
                            span: expr.span(),
                        });
                        HirType::Unknown
                    }
                    _ => {
                        self.diagnostics.push(LowerDiagnostic {
                            code: ERR_E_TYP_MISMATCH,
                            message:
                                "indirect callee must have a first-class `Fn(...) -> ...` type"
                                    .to_string(),
                            span: expr.span(),
                        });
                        HirType::Unknown
                    }
                };
                HirExpr {
                    kind: HirExprKind::IndirectCall {
                        callee: Box::new(lowered_callee),
                        args: lowered_args,
                    },
                    ty: ret_ty,
                }
            }
            Expr::Lambda { params, body, span } => {
                let typed_params: Vec<(String, HirType)> = params
                    .iter()
                    .map(|param| {
                        let ty = param
                            .ty
                            .as_ref()
                            .map(Self::lower_type)
                            .unwrap_or(HirType::Unknown);
                        (param.name.clone(), ty)
                    })
                    .collect();
                let mut bound: std::collections::BTreeSet<String> =
                    typed_params.iter().map(|(name, _)| name.clone()).collect();
                let mut free = std::collections::BTreeSet::new();
                collect_free_expr_names(body, &mut bound, &mut free, 0);
                let captures: Vec<String> = free
                    .into_iter()
                    .filter(|name| self.is_bound(name))
                    .collect();
                if !captures.is_empty() {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_OWN_CAPTURE_ZONE_A,
                        message: format!(
                            "Zone A non-capturing function value cannot capture: {}",
                            captures.join(", ")
                        ),
                        span: *span,
                    });
                }
                self.push_scope();
                for (name, ty) in &typed_params {
                    self.define_var(name.clone(), ty.clone());
                }
                let lowered_body = self.lower_expr(body);
                self.pop_scope();
                let fn_ty = HirType::Fn {
                    params: typed_params.iter().map(|(_, ty)| ty.clone()).collect(),
                    ret: Box::new(lowered_body.ty.clone()),
                };
                HirExpr {
                    kind: HirExprKind::Lambda {
                        name: format!("gift_lambda_{:x}", span.start),
                        params: typed_params,
                        body: Box::new(lowered_body),
                    },
                    ty: fn_ty,
                }
            }
            Expr::Construct {
                type_name, args, ..
            } => {
                // ADR-074: leading-dot enum variants `.Variant(...)` bypass `unit` field-order constraints and lower directly.
                if type_name.starts_with('.') {
                    let fields = self.lower_args(args);
                    return HirExpr {
                        kind: HirExprKind::Construct {
                            type_name: type_name.clone(),
                            fields,
                        },
                        ty: HirType::Named(type_name.clone(), Vec::new()),
                    };
                }
                // Positional arguments must resolve to declared field names: Rust struct literals do not accept `_0: ..` placeholders.
                let declared: Vec<String> = self
                    .unit_field_order
                    .get(type_name)
                    .cloned()
                    .unwrap_or_default();
                let defaults = self
                    .unit_field_defaults
                    .get(type_name)
                    .cloned()
                    .unwrap_or_default();
                let raw = self.lower_args(args);
                let mut fields: Vec<(Option<String>, HirExpr)> = Vec::with_capacity(raw.len());
                let mut supplied = std::collections::BTreeSet::new();
                for (idx, (name, value)) in raw.into_iter().enumerate() {
                    match name {
                        Some(field) => {
                            if !declared.is_empty() && !declared.contains(&field) {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_LOW_UNKNOWN_CTOR_FIELD,
                                    message: format!(
                                        "`{type_name}` has no field `{field}`; declared fields: {}",
                                        declared.join(", ")
                                    ),
                                    span: expr.span(),
                                });
                            }
                            if !supplied.insert(field.clone()) {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_SYN_DUP_FIELD,
                                    message: format!(
                                        "constructor for `{type_name}` supplies field `{field}` more than once"
                                    ),
                                    span: expr.span(),
                                });
                            }
                            fields.push((Some(field), value));
                        }
                        None => match declared.get(idx) {
                            Some(k) => {
                                if !supplied.insert(k.clone()) {
                                    self.diagnostics.push(LowerDiagnostic {
                                        code: ERR_E_SYN_DUP_FIELD,
                                        message: format!(
                                            "constructor for `{type_name}` supplies field `{k}` more than once"
                                        ),
                                        span: expr.span(),
                                    });
                                }
                                fields.push((Some(k.clone()), value));
                            }
                            None => {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_LOW_CTOR_ARITY,
                                    message: format!(
                                        "`{type_name}` has only {} field(s), but constructor received positional argument #{}",
                                        declared.len(),
                                        idx + 1
                                    ),
                                    span: expr.span(),
                                });
                                fields.push((None, value));
                            }
                        },
                    }
                }
                if !declared.is_empty() {
                    for k in &declared {
                        if !supplied.contains(k) {
                            if let Some(default) = defaults.get(k) {
                                fields.push((Some(k.clone()), default.clone()));
                            } else {
                                self.diagnostics.push(LowerDiagnostic {
                                    code: ERR_E_LOW_MISSING_CTOR_FIELD,
                                    message: format!(
                                        "constructor for `{type_name}` is missing field `{k}`, which has no declared default"
                                    ),
                                    span: expr.span(),
                                });
                            }
                        }
                    }
                }
                HirExpr {
                    kind: HirExprKind::Construct {
                        type_name: type_name.clone(),
                        fields,
                    },
                    ty: HirType::Named(type_name.clone(), Vec::new()),
                }
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                let hr = self.lower_expr(receiver);
                let hargs = self.lower_args(args);
                let user_method = match &hr.ty {
                    HirType::Named(owner, _) => self
                        .type_methods
                        .get(&(owner.clone(), method.clone()))
                        .cloned(),
                    _ => None,
                };
                let ty = if let Some(decl) = user_method {
                    let params = decl.params.get(1..).unwrap_or_default();
                    if params.len() != hargs.len() {
                        self.diagnostics.push(LowerDiagnostic {
                            code: ERR_E_TYP_ARG_ARITY,
                            message: format!(
                                "method `.{method}` expects {} argument(s), received {}",
                                params.len(),
                                hargs.len()
                            ),
                            span: expr.span(),
                        });
                    }
                    for ((name, expected), (_, actual)) in params.iter().zip(&hargs) {
                        if !expected.has_unknown()
                            && !actual.ty.has_unknown()
                            && expected.unify(&actual.ty).has_unknown()
                        {
                            self.diagnostics.push(LowerDiagnostic {
                                code: ERR_E_TYP_ARG_MISMATCH,
                                message: format!(
                                    "method `.{method}` argument `{name}` expects `{}`, received `{}`",
                                    expected.to_rust0(),
                                    actual.ty.to_rust0()
                                ),
                                span: expr.span(),
                            });
                        }
                    }
                    decl.ret_ty
                } else if let Some(ty) = resolve_pure_method(&hr.ty, method, hargs.len()) {
                    ty
                } else {
                    self.diagnostics.push(LowerDiagnostic {
                        code: ERR_E_LOW_UNSUPPORTED_METHOD,
                        message: format!(
                            "pure method `.{method}(..)` is not registered for receiver `{}` with {} argument(s); \
                             see `SPEC-M4` Section 2.4 for supported methods or define a top-level `decide` function",
                            hr.ty.to_rust0(),
                            hargs.len()
                        ),
                        span: expr.span(),
                    });
                    HirType::Unknown
                };
                HirExpr {
                    kind: HirExprKind::PureMethodCall {
                        receiver: Box::new(hr),
                        method: method.clone(),
                        args: hargs,
                    },
                    ty,
                }
            }
            Expr::FieldAccess {
                receiver, field, ..
            } => {
                let hr = self.lower_expr(receiver);
                let ty = match &hr.ty {
                    HirType::Named(unit_name, _) => self
                        .unit_fields
                        .get(unit_name)
                        .and_then(|m| m.get(field))
                        .cloned()
                        .unwrap_or(HirType::Unknown),
                    _ => HirType::Unknown,
                };
                HirExpr {
                    kind: HirExprKind::FieldAccess {
                        receiver: Box::new(hr),
                        field: field.clone(),
                    },
                    ty,
                }
            }
            Expr::Index {
                target,
                index,
                extra_indices,
                ..
            } => {
                // ADR-074: multidimensional indexing `m[i, j, ...]` lowers to nested deterministic `HirExprKind::Index`.
                let mut acc = self.lower_expr(target);
                for dim_expr in std::iter::once(index.as_ref()).chain(extra_indices.iter()) {
                    let hi = self.lower_expr(dim_expr);
                    let ty = match &acc.ty {
                        HirType::List(e) => (**e).clone(),
                        HirType::Map(_, v) => (**v).clone(),
                        _ => HirType::Unknown,
                    };
                    acc = HirExpr {
                        kind: HirExprKind::Index {
                            target: Box::new(acc),
                            index: Box::new(hi),
                        },
                        ty,
                    };
                }
                acc
            }
            Expr::ListLit { elements, .. } => {
                let elems: Vec<HirExpr> = elements.iter().map(|e| self.lower_expr(e)).collect();
                let elem_ty = elems
                    .first()
                    .map(|e| e.ty.clone())
                    .unwrap_or(HirType::Unknown);
                HirExpr {
                    kind: HirExprKind::ListLit(elems),
                    ty: HirType::List(Box::new(elem_ty)),
                }
            }
            Expr::MapLit { entries, .. } => {
                let lowered: Vec<(HirExpr, HirExpr)> = entries
                    .iter()
                    .map(|(k, v)| (self.lower_expr(k), self.lower_expr(v)))
                    .collect();
                let (kt, vt) = lowered
                    .first()
                    .map(|(k, v)| (k.ty.clone(), v.ty.clone()))
                    .unwrap_or((HirType::Unknown, HirType::Unknown));
                HirExpr {
                    kind: HirExprKind::MapLit(lowered),
                    ty: HirType::Map(Box::new(kt), Box::new(vt)),
                }
            }
            Expr::SetLit { elements, .. } => {
                let elems: Vec<HirExpr> = elements.iter().map(|e| self.lower_expr(e)).collect();
                let elem_ty = elems
                    .first()
                    .map(|e| e.ty.clone())
                    .unwrap_or(HirType::Unknown);
                HirExpr {
                    kind: HirExprKind::SetLit(elems),
                    ty: HirType::Set(Box::new(elem_ty)),
                }
            }
            Expr::When(w) => self.lower_when(w),
            Expr::Match(m) => self.lower_match_checked(m),
            Expr::IncompleteMemberAccess { base, .. } => {
                let hr = self.lower_expr(base);
                HirExpr {
                    kind: HirExprKind::FieldAccess {
                        receiver: Box::new(hr),
                        field: String::new(),
                    },
                    ty: HirType::Unknown,
                }
            }
            Expr::IncompleteLeadingDotVariant { .. } => HirExpr {
                kind: HirExprKind::Wildcard,
                ty: HirType::Unknown,
            },
            Expr::Try { expr: inner, .. } => {
                let mut lowered = self.lower_expr(inner);
                if let HirType::Named(ref n, ref args) = lowered.ty
                    && (n == "Outcome" || n == "Result")
                    && !args.is_empty()
                {
                    lowered.ty = args[0].clone();
                }
                lowered
            }
        }
    }

    fn decimal_unit_and_scale(&self, ty: &HirType) -> Option<(String, u8)> {
        match ty {
            HirType::Decimal { unit, scale } => Some((unit.clone(), *scale)),
            HirType::Named(name, args)
                if args.is_empty() && self.dimensional_units.contains(name) =>
            {
                Some((name.clone(), 0))
            }
            _ => None,
        }
    }

    pub(super) fn lower_args(&mut self, args: &[CallArg]) -> Vec<(Option<String>, HirExpr)> {
        args.iter()
            .map(|arg| match arg {
                CallArg::Positional(e) => (None, self.lower_expr(e)),
                CallArg::Named { name, value, .. } => (Some(name.clone()), self.lower_expr(value)),
            })
            .collect()
    }
}
