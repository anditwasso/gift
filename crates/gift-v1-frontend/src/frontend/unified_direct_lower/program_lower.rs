//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

use super::*;

// ============================================================================
// P-1 CST -> Canonical crate::Program Direct Lowering (Track 3 / ADR-072)
// ============================================================================

/// Splits a generic argument list on top-level commas (ignoring commas inside nested `<...>` / `[...]`).
fn split_top_level_args(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth_angle: usize = 0;
    let mut depth_bracket: usize = 0;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ',' if depth_angle == 0 && depth_bracket == 0 => {
                let seg = s[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// Finds the first top-level colon outside `<...>` / `[...]` (used to parse `[K: V]`).
fn find_top_level_colon(s: &str) -> Option<usize> {
    let mut depth_angle: usize = 0;
    let mut depth_bracket: usize = 0;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ':' if depth_angle == 0 && depth_bracket == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

/// Parses P-1 type text into a `HirType`.
pub(super) fn parse_hir_type_str(raw: &str) -> HirType {
    parse_hir_type_str_depth(raw, 0)
}

fn parse_hir_type_str_depth(raw: &str, depth: usize) -> HirType {
    if depth >= MAX_RECURSION_DEPTH {
        return HirType::Unknown;
    }
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" {
        return HirType::Unit;
    }
    if s == "!" || s == "Never" {
        return HirType::Never;
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        if let Some(colon_idx) = find_top_level_colon(inner) {
            let k = parse_hir_type_str_depth(&inner[..colon_idx], depth + 1);
            let v = parse_hir_type_str_depth(&inner[colon_idx + 1..], depth + 1);
            return HirType::Map(Box::new(k), Box::new(v));
        }
        return HirType::List(Box::new(parse_hir_type_str_depth(inner, depth + 1)));
    }
    if let (Some(lt), Some(gt)) = (s.find('<'), s.rfind('>'))
        && lt < gt
    {
        let base = s[..lt].trim();
        let args: Vec<HirType> = split_top_level_args(&s[lt + 1..gt])
            .into_iter()
            .map(|arg| parse_hir_type_str_depth(arg, depth + 1))
            .collect();
        return match base {
            "List" if args.len() == 1 => HirType::List(Box::new(args[0].clone())),
            "Set" if args.len() == 1 => HirType::Set(Box::new(args[0].clone())),
            "Map" if args.len() == 2 => {
                HirType::Map(Box::new(args[0].clone()), Box::new(args[1].clone()))
            }
            "Decimal" => {
                let raw_args = split_top_level_args(&s[lt + 1..gt]);
                match raw_args.as_slice() {
                    [a0] => {
                        if let Ok(scale) = a0.trim().parse::<u8>() {
                            HirType::Decimal {
                                unit: "d".to_string(),
                                scale,
                            }
                        } else {
                            HirType::Decimal {
                                unit: a0.trim().to_string(),
                                scale: 0,
                            }
                        }
                    }
                    [u, sc] => HirType::Decimal {
                        unit: u.trim().to_string(),
                        scale: sc.trim().parse::<u8>().unwrap_or(0),
                    },
                    _ => HirType::Decimal {
                        unit: "d".to_string(),
                        scale: 0,
                    },
                }
            }
            _ => HirType::Named(base.to_string(), args),
        };
    }
    match s {
        "Bool" => HirType::Bool,
        "Int" => HirType::Int,
        "Float" => HirType::Float,
        "Str" => HirType::Str,
        "Duration" => HirType::Duration,
        "Decimal" => HirType::Decimal {
            unit: "d".to_string(),
            scale: 0,
        },
        other => HirType::Named(other.to_string(), Vec::new()),
    }
}

/// Parses P-1 type text into a canonical `crate::Type`.
pub(super) fn parse_core_type_str(raw: &str) -> crate::Type {
    parse_core_type_str_depth(raw, 0)
}

fn parse_core_type_str_depth(raw: &str, depth: usize) -> crate::Type {
    if depth >= MAX_RECURSION_DEPTH {
        return crate::Type::Named("Unit".to_string());
    }
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" {
        return crate::Type::Named("Unit".to_string());
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        if let Some(colon_idx) = find_top_level_colon(inner) {
            let k = parse_core_type_str_depth(&inner[..colon_idx], depth + 1);
            let v = parse_core_type_str_depth(&inner[colon_idx + 1..], depth + 1);
            return crate::Type::Generic {
                name: "BTreeMap".to_string(),
                args: vec![k, v],
            };
        }
        return crate::Type::Generic {
            name: "Vec".to_string(),
            args: vec![parse_core_type_str_depth(inner, depth + 1)],
        };
    }
    if let (Some(lt), Some(gt)) = (s.find('<'), s.rfind('>'))
        && lt < gt
    {
        let base = s[..lt].trim();
        let args: Vec<crate::Type> = split_top_level_args(&s[lt + 1..gt])
            .into_iter()
            .map(|arg| parse_core_type_str_depth(arg, depth + 1))
            .collect();
        return crate::Type::Generic {
            name: base.to_string(),
            args,
        };
    }
    match s {
        "Int" => crate::Type::Int,
        "Bool" => crate::Type::Bool,
        other => crate::Type::Named(other.to_string()),
    }
}

fn to_core_span(span: Span) -> crate::Span {
    crate::Span::new(
        span.start as usize,
        span.end as usize,
        span.line as usize,
        span.col as usize,
    )
}

fn recursion_limit_err() -> String {
    format!(
        "[E-LOW-RECURSION-LIMIT] maximum lowering recursion depth ({MAX_RECURSION_DEPTH}) exceeded"
    )
}

fn lower_cst_type_to_core(ty: &CstType, depth: usize) -> Result<crate::Type, String> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err());
    }
    match ty {
        CstType::Unit(_) => Ok(crate::Type::Named("Unit".to_string())),
        CstType::List { elem, .. } => Ok(crate::Type::Generic {
            name: "Vec".to_string(),
            args: vec![lower_cst_type_to_core(elem, depth + 1)?],
        }),
        CstType::Map { key, val, .. } => Ok(crate::Type::Generic {
            name: "BTreeMap".to_string(),
            args: vec![
                lower_cst_type_to_core(key, depth + 1)?,
                lower_cst_type_to_core(val, depth + 1)?,
            ],
        }),
        CstType::Named { name, args, .. } => {
            if args.is_empty() {
                Ok(parse_core_type_str(name))
            } else {
                let mut lowered_args = Vec::with_capacity(args.len());
                for arg in args {
                    lowered_args.push(lower_cst_type_to_core(arg, depth + 1)?);
                }
                Ok(crate::Type::Generic {
                    name: name.clone(),
                    args: lowered_args,
                })
            }
        }
    }
}

fn parse_duration_millis(raw: &str) -> i128 {
    let digits: String = raw
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .filter(|c| *c != '_')
        .collect();
    let base = digits.parse::<i128>().unwrap_or(0);
    let suffix = raw.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_');
    match suffix {
        "ms" => base,
        "s" => base.saturating_mul(1_000),
        "m" | "min" => base.saturating_mul(60_000),
        "h" => base.saturating_mul(3_600_000),
        _ => base,
    }
}

fn lower_cst_literal_to_core(lit: &Literal) -> crate::Expr {
    match lit {
        Literal::Int(s) => {
            let cleaned = s.replace('_', "");
            crate::Expr::IntLit(cleaned.parse::<i128>().unwrap_or(0))
        }
        Literal::Float(s) => crate::Expr::StrLit(s.clone()),
        Literal::Duration(s) => crate::Expr::DurationLit {
            raw: s.clone(),
            millis: parse_duration_millis(s),
        },
        Literal::Unit { raw, .. } => {
            if let Ok(parsed) = crate::decimal_units_lowering::parse_unit_literal(raw) {
                crate::Expr::IntLit(parsed.mantissa)
            } else {
                crate::Expr::StrLit(raw.clone())
            }
        }
        Literal::Str(s) => crate::Expr::StrLit(s.clone()),
        Literal::Bool(b) => crate::Expr::BoolLit(*b),
    }
}

fn lower_cst_when_to_core(w: &WhenExpr, depth: usize) -> Result<crate::Expr, String> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err());
    }
    let cond = Box::new(lower_cst_expr_to_core(&w.cond, depth + 1)?);
    let then_expr = Box::new(crate::Expr::Block(lower_cst_block_to_core(
        &w.then_block,
        depth + 1,
    )?));
    let else_expr = match &w.else_branch {
        Some(branch) => match branch.as_ref() {
            ElseBranch::ElseBlock(b) => {
                Box::new(crate::Expr::Block(lower_cst_block_to_core(b, depth + 1)?))
            }
            ElseBranch::ElseWhen(nested) => Box::new(lower_cst_when_to_core(nested, depth + 1)?),
        },
        None => Box::new(crate::Expr::Block(crate::Block {
            stmts: Vec::new(),
            tail: None,
            span: to_core_span(w.span),
        })),
    };
    Ok(crate::Expr::If {
        cond,
        then_expr,
        else_expr,
    })
}

fn lower_cst_match_to_core(m: &MatchExpr, depth: usize) -> Result<crate::Expr, String> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err());
    }
    let scrutinee = Box::new(lower_cst_expr_to_core(&m.scrutinee, depth + 1)?);
    let mut arms = Vec::with_capacity(m.arms.len());
    for arm in &m.arms {
        let (enum_name, variant) = match &arm.pattern {
            Pattern::Construct { name, .. } => ("_".to_string(), name.clone()),
            Pattern::Ident(name, _) => ("_".to_string(), name.clone()),
            Pattern::Wildcard(_) => ("_".to_string(), "_".to_string()),
            Pattern::Literal(lit, _) => ("_".to_string(), format!("{lit:?}")),
        };
        let body = match &arm.body {
            MatchArmBody::Block(b) => crate::Expr::Block(lower_cst_block_to_core(b, depth + 1)?),
            MatchArmBody::Expr(e) => lower_cst_expr_to_core(e, depth + 1)?,
        };
        arms.push(crate::MatchArm {
            enum_name,
            variant,
            body,
            span: to_core_span(arm.span),
        });
    }
    Ok(crate::Expr::Match { scrutinee, arms })
}

fn lower_cst_call_args_to_core(args: &[CallArg], depth: usize) -> Result<Vec<crate::Expr>, String> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        let e = match arg {
            CallArg::Positional(e) => lower_cst_expr_to_core(e, depth + 1)?,
            CallArg::Named { value, .. } => lower_cst_expr_to_core(value, depth + 1)?,
        };
        out.push(e);
    }
    Ok(out)
}

fn lower_cst_expr_to_core(expr: &Expr, depth: usize) -> Result<crate::Expr, String> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err());
    }
    match expr {
        Expr::Literal(lit, _) => Ok(lower_cst_literal_to_core(lit)),
        Expr::Wildcard(_) => Ok(crate::Expr::Var("_".to_string())),
        Expr::Ident { name, .. } => Ok(crate::Expr::Var(name.clone())),
        Expr::Break(_) => Ok(crate::Expr::Call {
            name: "break".to_string(),
            args: Vec::new(),
        }),
        Expr::Continue(_) => Ok(crate::Expr::Call {
            name: "continue".to_string(),
            args: Vec::new(),
        }),
        Expr::Unary { op, expr, .. } => {
            let inner = Box::new(lower_cst_expr_to_core(expr, depth + 1)?);
            Ok(match op {
                UnaryOp::Not => crate::Expr::UnaryNot(inner),
                UnaryOp::Neg => crate::Expr::UnaryNeg(inner),
            })
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let l = lower_cst_expr_to_core(lhs, depth + 1)?;
            let r = lower_cst_expr_to_core(rhs, depth + 1)?;
            let mapped = match op {
                BinaryOp::Add => Some(crate::BinOp::Add),
                BinaryOp::Sub => Some(crate::BinOp::Sub),
                BinaryOp::Mul => Some(crate::BinOp::Mul),
                BinaryOp::Div => Some(crate::BinOp::CheckedDiv),
                BinaryOp::Rem => Some(crate::BinOp::CheckedMod),
                BinaryOp::Eq => Some(crate::BinOp::Eq),
                BinaryOp::Ne => Some(crate::BinOp::Ne),
                BinaryOp::Lt => Some(crate::BinOp::Lt),
                BinaryOp::Le => Some(crate::BinOp::Le),
                BinaryOp::Gt => Some(crate::BinOp::Gt),
                BinaryOp::Ge => Some(crate::BinOp::Ge),
                BinaryOp::And => Some(crate::BinOp::And),
                BinaryOp::Or => Some(crate::BinOp::Or),
                BinaryOp::Range | BinaryOp::RangeInclusive => None,
            };
            Ok(match mapped {
                Some(bin_op) => crate::Expr::BinOp {
                    op: bin_op,
                    lhs: Box::new(l),
                    rhs: Box::new(r),
                },
                None => crate::Expr::Call {
                    name: if matches!(op, BinaryOp::RangeInclusive) {
                        "__range_inclusive".to_string()
                    } else {
                        "__range".to_string()
                    },
                    args: vec![l, r],
                },
            })
        }
        Expr::Call { callee, args, .. } => Ok(crate::Expr::Call {
            name: callee.clone(),
            args: lower_cst_call_args_to_core(args, depth)?,
        }),
        Expr::Construct {
            type_name, args, ..
        } => {
            let mut fields = Vec::with_capacity(args.len());
            for (i, arg) in args.iter().enumerate() {
                let entry = match arg {
                    CallArg::Named { name, value, .. } => {
                        (name.clone(), lower_cst_expr_to_core(value, depth + 1)?)
                    }
                    CallArg::Positional(value) => {
                        (format!("_{i}"), lower_cst_expr_to_core(value, depth + 1)?)
                    }
                };
                fields.push(entry);
            }
            Ok(crate::Expr::RecordLit {
                type_name: type_name.clone(),
                fields,
            })
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            ..
        } => {
            let mut full_args = Vec::with_capacity(args.len() + 1);
            full_args.push(lower_cst_expr_to_core(receiver, depth + 1)?);
            full_args.extend(lower_cst_call_args_to_core(args, depth)?);
            Ok(crate::Expr::Call {
                name: method.clone(),
                args: full_args,
            })
        }
        Expr::FieldAccess {
            receiver, field, ..
        } => Ok(crate::Expr::FieldAccess {
            target: Box::new(lower_cst_expr_to_core(receiver, depth + 1)?),
            field: field.clone(),
        }),
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            // ADR-074: multidimensional indexing `m[i, j, ...]` deterministically lowers to nested `__index` expressions.
            let mut acc = crate::Expr::Call {
                name: "__index".to_string(),
                args: vec![
                    lower_cst_expr_to_core(target, depth + 1)?,
                    lower_cst_expr_to_core(index, depth + 1)?,
                ],
            };
            for extra in extra_indices {
                acc = crate::Expr::Call {
                    name: "__index".to_string(),
                    args: vec![acc, lower_cst_expr_to_core(extra, depth + 1)?],
                };
            }
            Ok(acc)
        }
        Expr::ListLit { elements, .. } => {
            let mut args = Vec::with_capacity(elements.len());
            for el in elements {
                args.push(lower_cst_expr_to_core(el, depth + 1)?);
            }
            Ok(crate::Expr::Call {
                name: "__list".to_string(),
                args,
            })
        }
        Expr::MapLit { entries, .. } => {
            let mut args = Vec::with_capacity(entries.len() * 2);
            for (k, v) in entries {
                args.push(lower_cst_expr_to_core(k, depth + 1)?);
                args.push(lower_cst_expr_to_core(v, depth + 1)?);
            }
            Ok(crate::Expr::Call {
                name: "__map".to_string(),
                args,
            })
        }
        Expr::SetLit { elements, .. } => {
            let mut args = Vec::with_capacity(elements.len());
            for el in elements {
                args.push(lower_cst_expr_to_core(el, depth + 1)?);
            }
            Ok(crate::Expr::Call {
                name: "__set".to_string(),
                args,
            })
        }
        Expr::When(w) => lower_cst_when_to_core(w, depth + 1),
        Expr::Match(m) => lower_cst_match_to_core(m, depth + 1),
        Expr::IncompleteMemberAccess { base, .. } => Ok(crate::Expr::FieldAccess {
            target: Box::new(lower_cst_expr_to_core(base, depth + 1)?),
            field: String::new(),
        }),
        Expr::IncompleteLeadingDotVariant { .. } => Ok(crate::Expr::EnumVariant {
            enum_name: "_".to_string(),
            variant: String::new(),
        }),
    }
}

fn lower_cst_block_to_core(block: &Block, depth: usize) -> Result<crate::Block, String> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err());
    }
    let mut stmts = Vec::with_capacity(block.stmts.len());
    let mut tail: Option<Box<crate::Expr>> = None;
    let total = block.stmts.len();

    for (idx, stmt) in block.stmts.iter().enumerate() {
        let is_last = idx + 1 == total;
        match stmt {
            Stmt::Bind(b) => match &b.pattern {
                Pattern::Ident(n, _) => {
                    stmts.push(crate::Stmt::Let {
                        name: n.clone(),
                        ty: None,
                        value: lower_cst_expr_to_core(&b.value, depth + 1)?,
                        span: to_core_span(b.span),
                    });
                }
                Pattern::Construct { fields, .. } => {
                    // ADR-074: constructor destructuring patterns (including trailing `..`) pass through deterministically, binding only explicit fields.
                    if fields.is_empty() {
                        stmts.push(crate::Stmt::Let {
                            name: "_".to_string(),
                            ty: None,
                            value: lower_cst_expr_to_core(&b.value, depth + 1)?,
                            span: to_core_span(b.span),
                        });
                    } else {
                        let tmp_name = format!("__pat_{idx}");
                        stmts.push(crate::Stmt::Let {
                            name: tmp_name.clone(),
                            ty: None,
                            value: lower_cst_expr_to_core(&b.value, depth + 1)?,
                            span: to_core_span(b.span),
                        });
                        for field in fields {
                            let bound_name = match &field.binding {
                                Some(Pattern::Ident(alias, _)) => alias.clone(),
                                Some(Pattern::Wildcard(_)) => "_".to_string(),
                                None => field.name.clone(),
                                _ => field.name.clone(),
                            };
                            stmts.push(crate::Stmt::Let {
                                name: bound_name,
                                ty: None,
                                value: crate::Expr::FieldAccess {
                                    target: Box::new(crate::Expr::Var(tmp_name.clone())),
                                    field: field.name.clone(),
                                },
                                span: to_core_span(field.span),
                            });
                        }
                    }
                }
                _ => {
                    stmts.push(crate::Stmt::Let {
                        name: "_".to_string(),
                        ty: None,
                        value: lower_cst_expr_to_core(&b.value, depth + 1)?,
                        span: to_core_span(b.span),
                    });
                }
            },
            Stmt::Check {
                cond,
                else_block,
                span,
                ..
            } => {
                if let Some((variant_name, variant_args)) =
                    extract_leading_dot_check_variant(else_block)
                {
                    // ADR-074: `check cond else .Variant(...)` automatically desugars to
                    // `when !cond { return Outcome::Fail(.Variant(...)) }`.
                    let variant_expr = if variant_args.is_empty() {
                        crate::Expr::EnumVariant {
                            enum_name: "_".to_string(),
                            variant: variant_name.trim_start_matches('.').to_string(),
                        }
                    } else {
                        crate::Expr::Call {
                            name: variant_name.to_string(),
                            args: lower_cst_call_args_to_core(variant_args, depth)?,
                        }
                    };
                    let outcome_fail = crate::Expr::Call {
                        name: "Outcome::Fail".to_string(),
                        args: vec![variant_expr],
                    };
                    let check_span = to_core_span(*span);
                    stmts.push(crate::Stmt::Expr {
                        expr: crate::Expr::If {
                            cond: Box::new(crate::Expr::UnaryNot(Box::new(
                                lower_cst_expr_to_core(cond, depth + 1)?,
                            ))),
                            then_expr: Box::new(crate::Expr::Block(crate::Block {
                                stmts: vec![crate::Stmt::Return {
                                    value: outcome_fail,
                                    span: to_core_span(else_block.span),
                                }],
                                tail: None,
                                span: to_core_span(else_block.span),
                            })),
                            else_expr: Box::new(crate::Expr::Block(crate::Block {
                                stmts: Vec::new(),
                                tail: None,
                                span: check_span,
                            })),
                        },
                        span: check_span,
                    });
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr: crate::Expr::If {
                            cond: Box::new(lower_cst_expr_to_core(cond, depth + 1)?),
                            then_expr: Box::new(crate::Expr::BoolLit(true)),
                            else_expr: Box::new(crate::Expr::Block(lower_cst_block_to_core(
                                else_block,
                                depth + 1,
                            )?)),
                        },
                        span: to_core_span(*span),
                    });
                }
            }
            Stmt::For {
                var,
                iter,
                body,
                span,
                ..
            } => {
                let (start, end) = match iter {
                    Expr::Binary {
                        op: BinaryOp::Range | BinaryOp::RangeInclusive,
                        lhs,
                        rhs,
                        ..
                    } => (
                        lower_cst_expr_to_core(lhs, depth + 1)?,
                        lower_cst_expr_to_core(rhs, depth + 1)?,
                    ),
                    other => (
                        crate::Expr::IntLit(0),
                        lower_cst_expr_to_core(other, depth + 1)?,
                    ),
                };
                stmts.push(crate::Stmt::For {
                    var: var.clone(),
                    start,
                    end,
                    body: lower_cst_block_to_core(body, depth + 1)?,
                    span: to_core_span(*span),
                });
            }
            Stmt::When(w) => {
                let expr = lower_cst_when_to_core(w, depth + 1)?;
                if is_last {
                    tail = Some(Box::new(expr));
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr,
                        span: to_core_span(w.span),
                    });
                }
            }
            Stmt::Match(m) => {
                let expr = lower_cst_match_to_core(m, depth + 1)?;
                if is_last {
                    tail = Some(Box::new(expr));
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr,
                        span: to_core_span(m.span),
                    });
                }
            }
            Stmt::StateTransition {
                target,
                op,
                value,
                span,
            } => {
                let target_name = match target {
                    Expr::Ident { name, .. } => name.clone(),
                    Expr::FieldAccess { field, .. } => field.clone(),
                    _ => "_".to_string(),
                };
                let rhs = lower_cst_expr_to_core(value, depth + 1)?;
                let assigned = match op {
                    TransitionOp::Assign => rhs,
                    TransitionOp::AddAssign => crate::Expr::BinOp {
                        op: crate::BinOp::Add,
                        lhs: Box::new(lower_cst_expr_to_core(target, depth + 1)?),
                        rhs: Box::new(rhs),
                    },
                    TransitionOp::SubAssign => crate::Expr::BinOp {
                        op: crate::BinOp::Sub,
                        lhs: Box::new(lower_cst_expr_to_core(target, depth + 1)?),
                        rhs: Box::new(rhs),
                    },
                };
                stmts.push(crate::Stmt::Assign {
                    name: target_name,
                    value: assigned,
                    span: to_core_span(*span),
                });
            }
            Stmt::Expr(e) => {
                let lowered = lower_cst_expr_to_core(e, depth + 1)?;
                if is_last {
                    tail = Some(Box::new(lowered));
                } else {
                    stmts.push(crate::Stmt::Expr {
                        expr: lowered,
                        span: to_core_span(e.span()),
                    });
                }
            }
        }
    }

    Ok(crate::Block {
        stmts,
        tail,
        span: to_core_span(block.span),
    })
}

/// Lowers the preserved `body_src` of `CstItem::Fn` into a canonical `crate::Block`.
///
/// Parse priority:
///
///   Direct P-1 lexer/CST lowering (wrapped in a `decide` block), natively supporting `bind`/`when`/`match`/`for`/`check`;
///
///   Fallback to canonical `crate::parse` (supporting explicit `let`/`if`/`return` blocks);
///
///   If still empty or non-statement text, preserve `body_src` semantics verbatim to avoid data loss.
fn lower_fn_body_src(
    params: &[(String, String)],
    ret_type: Option<&str>,
    body_src: &str,
    span: crate::Span,
    depth: usize,
) -> Result<crate::Block, String> {
    if depth >= MAX_RECURSION_DEPTH {
        return Err(recursion_limit_err());
    }
    let trimmed = body_src.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .map(str::trim)
        .unwrap_or(trimmed);

    if inner.is_empty() {
        return Ok(crate::Block {
            stmts: Vec::new(),
            tail: None,
            span,
        });
    }

    let param_list: String = params
        .iter()
        .map(|(n, t)| format!("{n}: {t}"))
        .collect::<Vec<_>>()
        .join(", ");
    let ret_suffix = match ret_type {
        Some(rt) if !rt.trim().is_empty() => format!(" -> {}", rt.trim()),
        _ => String::new(),
    };

    // Path 1: Native P-1 block parsing (lossless direct lowering)
    let p1_wrapper = format!("decide __p1_body({param_list}){ret_suffix} {{ {inner} }}");
    let lex_out = crate::v27_unified_lexer::lex(&p1_wrapper);
    if lex_out.diagnostics.is_empty() {
        let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
        if cst.diagnostics.is_empty()
            && let Some(CstItem::Decide(d)) = cst.items.first()
        {
            return lower_cst_block_to_core(&d.body, depth + 1);
        }
    }

    // Path 2: Canonical Gift v1 block parser fallback
    let v1_ret = ret_type
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Int");
    let v1_wrapper = format!("fn __p1_body({param_list}) -> {v1_ret} {{ {inner} }}");
    if let Ok(prog) = crate::parse(&v1_wrapper)
        && let Some(func) = prog.functions.into_iter().next()
    {
        return Ok(func.body);
    }

    // Path 3: Preserve raw body semantics as fallback
    Ok(crate::Block {
        stmts: Vec::new(),
        tail: Some(Box::new(crate::Expr::StrLit(inner.to_string()))),
        span,
    })
}

const ADR074_EVIDENCE_META_CALL: &str = "__evidence_by";

/// Recognizes the ADR-074 `check cond else .Variant(...)` single-variant early-exit block form in CST.
pub(super) fn extract_leading_dot_check_variant(else_block: &Block) -> Option<(&str, &[CallArg])> {
    if else_block.stmts.len() != 1 {
        return None;
    }
    match &else_block.stmts[0] {
        Stmt::Expr(Expr::Construct {
            type_name, args, ..
        }) if type_name.starts_with('.') => Some((type_name.as_str(), args.as_slice())),
        _ => None,
    }
}

/// Extracts all invariant `by Path` witness slots from lowered `crate::Program` IR contract metadata (ADR-074).
pub fn extract_invariant_evidence(program: &crate::Program) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for design in &program.designs {
        for spec in &design.specs {
            if let crate::DesignSpecItem::Must(crate::Expr::Call { name, args }) = spec
                && name == ADR074_EVIDENCE_META_CALL
                && args.len() == 3
                && let (
                    crate::Expr::StrLit(_kind),
                    crate::Expr::StrLit(inv_name),
                    crate::Expr::StrLit(proof_path),
                ) = (&args[0], &args[1], &args[2])
            {
                out.insert(inv_name.clone(), proof_path.clone());
            }
        }
    }
    out
}

/// Directly lowers a P-1 `CstProgram` into canonical `crate::Program` IR (records, enums, functions, effects, and state-machine invariants).
pub fn lower_cst_to_program(cst: &CstProgram) -> Result<crate::Program, Vec<String>> {
    if !cst.diagnostics.is_empty() {
        let errs = cst
            .diagnostics
            .iter()
            .map(|d| {
                format!(
                    "[{}] {} ({}:{})",
                    d.code, d.message, d.span.line, d.span.col
                )
            })
            .collect();
        return Err(errs);
    }

    let mut program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    };

    for item in &cst.items {
        match item {
            CstItem::Type(t) => {
                let span = to_core_span(t.span);
                if !t.variants.is_empty() {
                    program.enums.push(crate::EnumDecl {
                        name: t.name.clone(),
                        variants: t.variants.clone(),
                        span,
                    });
                } else if !t.fields.is_empty() {
                    let fields = t
                        .fields
                        .iter()
                        .map(|(fname, fty)| crate::RecordField {
                            name: fname.clone(),
                            ty: parse_core_type_str(fty),
                            span,
                        })
                        .collect();
                    program.records.push(crate::RecordDecl {
                        name: t.name.clone(),
                        fields,
                        span,
                    });
                } else if let Some(target) = &t.alias_target {
                    program.records.push(crate::RecordDecl {
                        name: t.name.clone(),
                        fields: vec![crate::RecordField {
                            name: "value".to_string(),
                            ty: parse_core_type_str(target),
                            span,
                        }],
                        span,
                    });
                } else {
                    program.records.push(crate::RecordDecl {
                        name: t.name.clone(),
                        fields: Vec::new(),
                        span,
                    });
                }
            }
            CstItem::Fn(f) => {
                let span = to_core_span(f.span);
                let params = f
                    .params
                    .iter()
                    .map(|(pname, pty)| crate::Param {
                        name: pname.clone(),
                        ty: parse_core_type_str(pty),
                        span,
                    })
                    .collect();
                let ret_ty = f
                    .ret_type
                    .as_deref()
                    .map(parse_core_type_str)
                    .unwrap_or_else(|| crate::Type::Named("Unit".to_string()));
                let effects: BTreeSet<String> = f.effects.iter().cloned().collect();
                let body = if !f.body.stmts.is_empty() {
                    lower_cst_block_to_core(&f.body, 0).map_err(|e| vec![e])?
                } else {
                    lower_fn_body_src(&f.params, f.ret_type.as_deref(), &f.body_src, span, 0)
                        .map_err(|e| vec![e])?
                };
                program.functions.push(crate::FnDecl {
                    name: f.name.clone(),
                    type_params: Vec::new(),
                    params,
                    ret_ty,
                    effects,
                    body,
                    span,
                });
            }
            CstItem::Unit(u) => {
                let span = to_core_span(u.span);
                let mut fields = Vec::with_capacity(u.fields.len());
                for f in &u.fields {
                    fields.push(crate::RecordField {
                        name: f.name.clone(),
                        ty: lower_cst_type_to_core(&f.ty, 0).map_err(|e| vec![e])?,
                        span: to_core_span(f.span),
                    });
                }
                program.records.push(crate::RecordDecl {
                    name: u.name.clone(),
                    fields,
                    span,
                });
            }
            CstItem::Port(p) => {
                let span = to_core_span(p.span);
                let mut params = Vec::with_capacity(p.params.len());
                for param in &p.params {
                    params.push(crate::Param {
                        name: param.name.clone(),
                        ty: lower_cst_type_to_core(&param.ty, 0).map_err(|e| vec![e])?,
                        span: to_core_span(param.span),
                    });
                }
                let ret_ty = match &p.ret_ty {
                    Some(rt) => lower_cst_type_to_core(rt, 0).map_err(|e| vec![e])?,
                    None => crate::Type::Named("Unit".to_string()),
                };
                program.effects.push(crate::EffectDecl {
                    name: p.name.clone(),
                    ops: vec![crate::EffectOp {
                        name: p.name.clone(),
                        params,
                        ret_ty,
                        span,
                    }],
                    span,
                });
            }
            CstItem::Decide(d) => {
                let span = to_core_span(d.span);
                let mut params = Vec::with_capacity(d.params.len());
                for param in &d.params {
                    params.push(crate::Param {
                        name: param.name.clone(),
                        ty: lower_cst_type_to_core(&param.ty, 0).map_err(|e| vec![e])?,
                        span: to_core_span(param.span),
                    });
                }
                let ret_ty = match &d.ret_ty {
                    Some(rt) => lower_cst_type_to_core(rt, 0).map_err(|e| vec![e])?,
                    None => crate::Type::Named("Unit".to_string()),
                };
                let body = lower_cst_block_to_core(&d.body, 0).map_err(|e| vec![e])?;
                program.functions.push(crate::FnDecl {
                    name: d.name.clone(),
                    type_params: Vec::new(),
                    params,
                    ret_ty,
                    effects: BTreeSet::new(),
                    body,
                    span,
                });
            }
            CstItem::Invariant(inv) => {
                let span = to_core_span(inv.span);
                let block = lower_cst_block_to_core(&inv.body, 0).map_err(|e| vec![e])?;
                let raw_expr = match block.tail {
                    Some(tail) if block.stmts.is_empty() => *tail,
                    _ => crate::Expr::Block(block),
                };
                let cond = match inv.kind {
                    InvariantKind::Never => crate::Expr::UnaryNot(Box::new(raw_expr)),
                    InvariantKind::Always | InvariantKind::Keep => raw_expr,
                };
                let mut specs = vec![crate::DesignSpecItem::Must(cond)];
                if let Some(proof_path) = &inv.proof_by {
                    let kind_tag = match inv.kind {
                        InvariantKind::Always => "always",
                        InvariantKind::Keep => "keep",
                        InvariantKind::Never => "never",
                    };
                    specs.push(crate::DesignSpecItem::Must(crate::Expr::Call {
                        name: ADR074_EVIDENCE_META_CALL.to_string(),
                        args: vec![
                            crate::Expr::StrLit(kind_tag.to_string()),
                            crate::Expr::StrLit(inv.name.clone()),
                            crate::Expr::StrLit(proof_path.clone()),
                        ],
                    }));
                }
                program.designs.push(crate::DesignDecl {
                    name: inv.name.clone(),
                    states: Vec::new(),
                    transitions: Vec::new(),
                    specs,
                    span,
                });
            }
            CstItem::TopBind(b) => {
                let span = to_core_span(b.span);
                let const_name = match &b.pattern {
                    Pattern::Ident(n, _) => n.clone(),
                    _ => "_".to_string(),
                };
                program.functions.push(crate::FnDecl {
                    name: format!("__const_{const_name}"),
                    type_params: Vec::new(),
                    params: Vec::new(),
                    ret_ty: crate::Type::Named("Unit".to_string()),
                    effects: BTreeSet::new(),
                    body: crate::Block {
                        stmts: Vec::new(),
                        tail: Some(Box::new(
                            lower_cst_expr_to_core(&b.value, 0).map_err(|e| vec![e])?,
                        )),
                        span,
                    },
                    span,
                });
            }
        }
    }

    Ok(program)
}

/// Single entry point for directly lowering P-1 source into canonical `crate::Program` IR:
/// `v27_unified_lexer::lex` -> `v27_unified_cst::parse` -> `lower_cst_to_program`.
pub fn lower_p1_source_direct(source: &str) -> Result<crate::Program, Vec<String>> {
    let lex_out = crate::v27_unified_lexer::lex(source);
    if !lex_out.diagnostics.is_empty() {
        let errs = lex_out
            .diagnostics
            .iter()
            .map(|d| {
                format!(
                    "[{}] {} ({}:{})",
                    d.code, d.message, d.span.line, d.span.col
                )
            })
            .collect();
        return Err(errs);
    }
    let cst = crate::v27_unified_cst::parse(&lex_out.tokens);
    lower_cst_to_program(&cst)
}

