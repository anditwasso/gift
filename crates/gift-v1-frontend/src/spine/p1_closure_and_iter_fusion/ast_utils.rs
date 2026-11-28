// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::{BinOp, Block, Expr, Stmt};

use super::pipeline_helpers::is_namespace_prefix;

// ============================================================================
// Block Variable Use Counter & Deterministic Expression Renderer
// ============================================================================

pub(super) fn count_block_var_uses(block: &Block) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Return { value, .. } => {
                count_expr_var_uses(value, &mut counts);
            }
            Stmt::Assign { name, value, .. } => {
                // Reassigned variables cannot be treated as single-use deforested `let` bindings.
                *counts.entry(name.clone()).or_insert(0) += 2;
                count_expr_var_uses(value, &mut counts);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                count_expr_var_uses(start, &mut counts);
                count_expr_var_uses(end, &mut counts);
                let inner = count_block_var_uses(body);
                for (k, v) in inner {
                    *counts.entry(k).or_insert(0) += v;
                }
            }
            Stmt::Expr { expr, .. } => {
                count_expr_var_uses(expr, &mut counts);
            }
        }
    }
    if let Some(tail) = &block.tail {
        count_expr_var_uses(tail, &mut counts);
    }
    counts
}

fn count_expr_var_uses(expr: &Expr, counts: &mut BTreeMap<String, usize>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
        Expr::Var(name) => {
            *counts.entry(name.clone()).or_insert(0) += 1;
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            count_expr_var_uses(inner, counts);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            count_expr_var_uses(lhs, counts);
            count_expr_var_uses(rhs, counts);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            count_expr_var_uses(cond, counts);
            count_expr_var_uses(then_expr, counts);
            count_expr_var_uses(else_expr, counts);
        }
        Expr::Call { name, args } => {
            if let Some((prefix, _)) = name.rsplit_once('.')
                && !is_namespace_prefix(prefix)
            {
                *counts.entry(prefix.to_string()).or_insert(0) += 1;
            }
            for arg in args {
                count_expr_var_uses(arg, counts);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                count_expr_var_uses(arg, counts);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                count_expr_var_uses(val, counts);
            }
        }
        Expr::FieldAccess { target, .. } => {
            count_expr_var_uses(target, counts);
        }
        Expr::Match { scrutinee, arms } => {
            count_expr_var_uses(scrutinee, counts);
            for arm in arms {
                count_expr_var_uses(&arm.body, counts);
            }
        }
        Expr::Block(blk) => {
            let inner = count_block_var_uses(blk);
            for (k, v) in inner {
                *counts.entry(k).or_insert(0) += v;
            }
        }
    }
}

pub(super) fn render_expr(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit { raw, .. } => raw.clone(),
        Expr::DurationLit { raw, .. } => raw.clone(),
        Expr::BoolLit(b) => b.to_string(),
        Expr::StrLit(s) => format!("{s:?}"),
        Expr::Var(name) => name.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", render_expr(inner)),
        Expr::UnaryNot(inner) => format!("(!{})", render_expr(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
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
            format!("({} {sym} {})", render_expr(lhs), render_expr(rhs))
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => format!(
            "if {} {{ {} }} else {{ {} }}",
            render_expr(cond),
            render_expr(then_expr),
            render_expr(else_expr)
        ),
        Expr::Call { name, args } => {
            let rendered_args: Vec<String> = args.iter().map(render_expr).collect();
            format!("{name}({})", rendered_args.join(", "))
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            let rendered_args: Vec<String> = args.iter().map(render_expr).collect();
            format!("perform {effect_name}.{op}({})", rendered_args.join(", "))
        }
        Expr::RecordLit { type_name, fields } => {
            let rendered_fields: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", render_expr(v)))
                .collect();
            format!("{type_name} {{ {} }}", rendered_fields.join(", "))
        }
        Expr::FieldAccess { target, field } => format!("{}.{field}", render_expr(target)),
        Expr::EnumVariant { enum_name, variant } => format!("{enum_name}::{variant}"),
        Expr::Match { scrutinee, arms } => {
            format!(
                "match {} {{ /* {} arms */ }}",
                render_expr(scrutinee),
                arms.len()
            )
        }
        Expr::Block(blk) => match &blk.tail {
            Some(t) => format!("{{ {} }}", render_expr(t)),
            None => "{ /* block */ }".to_string(),
        },
    }
}

