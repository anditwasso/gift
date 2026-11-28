//! @spec(SPEC-M4)
//! Part 3: Exhaustive AST Match Collection & Maranget Decision Tree Compilation.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::pattern_decision_tree::{
    MatchArm as PatMatchArm, Pat, PatternCompileReport, TypeConstructors, compile_match_arms,
};
use crate::{BinOp, Block, Expr, Stmt, Type};

use super::{ERR_PAT_NON_EXHAUSTIVE, MirDiagnostic, WARN_PAT_REDUNDANT};

// ============================================================================
// Part 3: Exhaustive AST Match Collection & Maranget Decision Tree Compilation
// ============================================================================

pub(super) fn collect_and_compile_matches_block(
    block: &Block,
    func_name: &str,
    ctors: &TypeConstructors,
    var_types: &mut BTreeMap<String, Type>,
    reports: &mut Vec<PatternCompileReport>,
    warnings: &mut Vec<String>,
    diagnostics: &mut Vec<MirDiagnostic>,
) {
    let saved = var_types.clone();
    for stmt in &block.stmts {
        collect_and_compile_matches_stmt(
            stmt,
            func_name,
            ctors,
            var_types,
            reports,
            warnings,
            diagnostics,
        );
    }
    if let Some(tail) = &block.tail {
        collect_and_compile_matches_expr(
            tail,
            func_name,
            ctors,
            var_types,
            reports,
            warnings,
            diagnostics,
        );
    }
    *var_types = saved;
}

fn collect_and_compile_matches_stmt(
    stmt: &Stmt,
    func_name: &str,
    ctors: &TypeConstructors,
    var_types: &mut BTreeMap<String, Type>,
    reports: &mut Vec<PatternCompileReport>,
    warnings: &mut Vec<String>,
    diagnostics: &mut Vec<MirDiagnostic>,
) {
    match stmt {
        Stmt::Let {
            name,
            ty,
            value,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            if let Some(explicit_ty) = ty {
                var_types.insert(name.clone(), explicit_ty.clone());
            } else if let Some(inferred) = infer_simple_expr_type(value, var_types) {
                var_types.insert(name.clone(), inferred);
            }
        }
        Stmt::Var {
            name,
            ty,
            value,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            if let Some(explicit_ty) = ty {
                var_types.insert(name.clone(), explicit_ty.clone());
            } else if let Some(inferred) = infer_simple_expr_type(value, var_types) {
                var_types.insert(name.clone(), inferred);
            }
        }
        Stmt::Assign {
            name: _,
            value,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Stmt::For {
            var,
            start,
            end,
            body,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                start,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            collect_and_compile_matches_expr(
                end,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            let prev = var_types.insert(var.clone(), Type::Int);
            collect_and_compile_matches_block(
                body,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            match prev {
                Some(ty) => {
                    var_types.insert(var.clone(), ty);
                }
                None => {
                    var_types.remove(var);
                }
            }
        }
        Stmt::Return { value, span: _ } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Stmt::Expr { expr, span: _ } => {
            collect_and_compile_matches_expr(
                expr,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
    }
}

fn collect_and_compile_matches_expr(
    expr: &Expr,
    func_name: &str,
    ctors: &TypeConstructors,
    var_types: &mut BTreeMap<String, Type>,
    reports: &mut Vec<PatternCompileReport>,
    warnings: &mut Vec<String>,
    diagnostics: &mut Vec<MirDiagnostic>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_and_compile_matches_expr(
                inner,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::BinOp { op: _, lhs, rhs } => {
            collect_and_compile_matches_expr(
                lhs,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            collect_and_compile_matches_expr(
                rhs,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_and_compile_matches_expr(
                cond,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            let mut then_types = var_types.clone();
            collect_and_compile_matches_expr(
                then_expr,
                func_name,
                ctors,
                &mut then_types,
                reports,
                warnings,
                diagnostics,
            );
            let mut else_types = var_types.clone();
            collect_and_compile_matches_expr(
                else_expr,
                func_name,
                ctors,
                &mut else_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::Call { name: _, args } => {
            for arg in args {
                collect_and_compile_matches_expr(
                    arg,
                    func_name,
                    ctors,
                    var_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::Perform {
            effect_name: _,
            op: _,
            args,
        } => {
            for arg in args {
                collect_and_compile_matches_expr(
                    arg,
                    func_name,
                    ctors,
                    var_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::RecordLit {
            type_name: _,
            fields,
        } => {
            for (_, field_expr) in fields {
                collect_and_compile_matches_expr(
                    field_expr,
                    func_name,
                    ctors,
                    var_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::FieldAccess { target, field: _ } => {
            collect_and_compile_matches_expr(
                target,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::Match { scrutinee, arms } => {
            collect_and_compile_matches_expr(
                scrutinee,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );

            let scrutinee_str = expr_to_rust_str(scrutinee);
            let root_ty = arms
                .first()
                .map(|arm| arm.enum_name.clone())
                .or_else(|| {
                    infer_simple_expr_type(scrutinee, var_types).map(|t| t.as_str().to_string())
                })
                .unwrap_or_default();

            let pat_arms: Vec<PatMatchArm> = arms
                .iter()
                .map(|arm| PatMatchArm {
                    pat: Pat::Ctor {
                        ty: arm.enum_name.clone(),
                        name: arm.variant.clone(),
                        subpats: Vec::new(),
                    },
                    guard: None,
                    body_rust: expr_to_rust_str(&arm.body),
                })
                .collect();

            let report = compile_match_arms(&scrutinee_str, &root_ty, &pat_arms, ctors);
            if !report.exhaustive {
                let witness_list = report.missing_witnesses.join(", ");
                let witness = if report.missing_witnesses.is_empty() {
                    None
                } else {
                    Some(witness_list.clone())
                };
                diagnostics.push(MirDiagnostic {
                    code: ERR_PAT_NON_EXHAUSTIVE.to_string(),
                    function: func_name.to_string(),
                    message: format!(
                        "non-exhaustive match on `{scrutinee_str}` of type `{root_ty}` in function `{func_name}`; missing pattern(s): {witness_list}"
                    ),
                    witness,
                    fix_hint: format!(
                        "Add match arm(s) covering the missing pattern(s): {witness_list}."
                    ),
                });
            }
            for &arm_idx in &report.unreachable_arms {
                let arm_label = arms
                    .get(arm_idx)
                    .map(|a| format!("{}.{}", a.enum_name, a.variant))
                    .unwrap_or_else(|| format!("arm #{arm_idx}"));
                warnings.push(format!(
                    "{WARN_PAT_REDUNDANT}: redundant/unreachable match arm #{arm_idx} (`{arm_label}`) on `{scrutinee_str}` in function `{func_name}`"
                ));
            }
            reports.push(report);

            for arm in arms {
                let mut arm_types = var_types.clone();
                collect_and_compile_matches_expr(
                    &arm.body,
                    func_name,
                    ctors,
                    &mut arm_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::Block(block) => {
            collect_and_compile_matches_block(
                block,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
    }
}

pub(super) fn infer_simple_expr_type(
    expr: &Expr,
    var_types: &BTreeMap<String, Type>,
) -> Option<Type> {
    match expr {
        Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => Some(Type::Int),
        Expr::BoolLit(_) => Some(Type::Bool),
        Expr::StrLit(_) => Some(Type::Named("String".to_string())),
        Expr::Var(name) => var_types.get(name).cloned(),
        Expr::UnaryNeg(_) => Some(Type::Int),
        Expr::UnaryNot(_) => Some(Type::Bool),
        Expr::BinOp { op, .. } => match op {
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::CheckedAdd
            | BinOp::CheckedSub
            | BinOp::CheckedMul
            | BinOp::CheckedDiv
            | BinOp::CheckedMod => Some(Type::Int),
            BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or => Some(Type::Bool),
        },
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => infer_simple_expr_type(then_expr, var_types)
            .or_else(|| infer_simple_expr_type(else_expr, var_types)),
        Expr::Call { .. } | Expr::Perform { .. } | Expr::FieldAccess { .. } => None,
        Expr::RecordLit { type_name, .. } => Some(Type::Named(type_name.clone())),
        Expr::EnumVariant { enum_name, .. } => Some(Type::Named(enum_name.clone())),
        Expr::Match { arms, .. } => arms
            .iter()
            .find_map(|arm| infer_simple_expr_type(&arm.body, var_types)),
        Expr::Block(block) => block
            .tail
            .as_deref()
            .and_then(|tail| infer_simple_expr_type(tail, var_types)),
    }
}

pub(super) fn expr_to_rust_str(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit {
            raw: _,
            mantissa,
            scale: _,
        } => mantissa.to_string(),
        Expr::DurationLit { raw: _, millis } => millis.to_string(),
        Expr::BoolLit(b) => if *b { "true" } else { "false" }.to_string(),
        Expr::StrLit(s) => format!("{s:?}"),
        Expr::Var(name) => name.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", expr_to_rust_str(inner)),
        Expr::UnaryNot(inner) => format!("(!{})", expr_to_rust_str(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::Add | BinOp::CheckedAdd => "+",
                BinOp::Sub | BinOp::CheckedSub => "-",
                BinOp::Mul | BinOp::CheckedMul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "({} {sym} {})",
                expr_to_rust_str(lhs),
                expr_to_rust_str(rhs)
            )
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => format!(
            "if {} {{ {} }} else {{ {} }}",
            expr_to_rust_str(cond),
            expr_to_rust_str(then_expr),
            expr_to_rust_str(else_expr)
        ),
        Expr::Call { name, args } => {
            let rendered: Vec<String> = args.iter().map(expr_to_rust_str).collect();
            format!("{name}({})", rendered.join(", "))
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            let rendered: Vec<String> = args.iter().map(expr_to_rust_str).collect();
            format!("{effect_name}::{op}({})", rendered.join(", "))
        }
        Expr::RecordLit { type_name, fields } => {
            let rendered: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", expr_to_rust_str(v)))
                .collect();
            format!("{type_name} {{ {} }}", rendered.join(", "))
        }
        Expr::FieldAccess { target, field } => {
            format!("{}.{field}", expr_to_rust_str(target))
        }
        Expr::EnumVariant { enum_name, variant } => format!("{enum_name}::{variant}"),
        Expr::Match { scrutinee, arms } => {
            let rendered_arms: Vec<String> = arms
                .iter()
                .map(|a| {
                    format!(
                        "{}::{} => {}",
                        a.enum_name,
                        a.variant,
                        expr_to_rust_str(&a.body)
                    )
                })
                .collect();
            format!(
                "match {} {{ {} }}",
                expr_to_rust_str(scrutinee),
                rendered_arms.join(", ")
            )
        }
        Expr::Block(block) => {
            if let Some(tail) = &block.tail {
                format!("{{ {} }}", expr_to_rust_str(tail))
            } else {
                "{ () }".to_string()
            }
        }
    }
}
