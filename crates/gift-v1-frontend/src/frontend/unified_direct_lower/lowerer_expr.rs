//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

use super::*;

use crate::diagnostic_catalog_ssot::ERR_E_NUM_UNIT_MISMATCH;

const ERR_E_LOW_CTOR_ARITY: &str = "E-LOW-CTOR-ARITY";
const ERR_E_LOW_DIVERGE_ARITY: &str = "E-LOW-DIVERGE-ARITY";
const ERR_E_LOW_MISSING_CTOR_FIELD: &str = "E-LOW-MISSING-CTOR-FIELD";
const ERR_E_LOW_UNKNOWN_CALLEE: &str = "E-LOW-UNKNOWN-CALLEE";
const ERR_E_LOW_UNKNOWN_CTOR_FIELD: &str = "E-LOW-UNKNOWN-CTOR-FIELD";
const ERR_E_LOW_UNSUPPORTED_METHOD: &str = "E-LOW-UNSUPPORTED-METHOD";
const ERR_E_SEM_LOOP_CTRL_OUTSIDE_LOOP: &str = "E-SEM-LOOP-CTRL-OUTSIDE-LOOP";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNBOUND_VAR: &str = "E-TYP-UNBOUND-VAR";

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
                let raw = self.lower_args(args);
                let mut fields: Vec<(Option<String>, HirExpr)> = Vec::with_capacity(raw.len());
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
                            fields.push((Some(field), value));
                        }
                        None => match declared.get(idx) {
                            Some(k) => fields.push((Some(k.clone()), value)),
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
                        if !fields.iter().any(|(n, _)| n.as_deref() == Some(k.as_str())) {
                            self.diagnostics.push(LowerDiagnostic {
                                code: ERR_E_LOW_MISSING_CTOR_FIELD,
                                message: format!(
                                    "constructor for `{type_name}` is missing field `{k}`: v2.4 requires named construction to cover all fields \
                                     (no implicit defaults)"
                                ),
                                span: expr.span(),
                            });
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
                let ty = match resolve_pure_method(&hr.ty, method, hargs.len()) {
                    Some(ty) => ty,
                    None => {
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
                    }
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
