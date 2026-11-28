//! @spec(SPEC-M4)
//! Rust 2024 identifier hygiene and scoped variable/effect usage analysis.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::LowerCtx;
use crate::{Block, Expr, Stmt};

/// Rust 2024 strict and reserved keywords (including `gen`).
const RUST_2024_KEYWORDS: [&str; 53] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield", "_",
];

/// Validates a Rust 2024 identifier and rejects all keywords including `gen`.
pub(super) fn validate_ident(name: &str, role: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!("{role} name must not be empty"));
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap_or('\0');
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(format!(
            "invalid {role} identifier `{name}`: must start with ASCII letter or `_`"
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!(
            "invalid {role} identifier `{name}`: must be ASCII alphanumeric or `_`"
        ));
    }
    if RUST_2024_KEYWORDS.contains(&name) {
        return Err(format!(
            "invalid {role} identifier `{name}`: collides with Rust 2024 keyword"
        ));
    }
    Ok(())
}

/// Converts a snake_case or mixed identifier into PascalCase.
pub(super) fn to_pascal_case(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch == '_' || ch == '-' {
            cap_next = true;
        } else if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Returns `true` if `var_name` (respecting shadowing) is assigned within `block`.
pub(super) fn is_var_assigned_in_block_scoped(var_name: &str, block: &Block) -> bool {
    is_var_assigned_in_slice_scoped(var_name, &block.stmts, block.tail.as_deref())
}

fn is_var_assigned_in_slice_scoped(var_name: &str, stmts: &[Stmt], tail: Option<&Expr>) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if is_var_assigned_in_expr_scoped(var_name, value) {
                    return true;
                }
                if name == var_name {
                    return false;
                }
            }
            Stmt::Assign { name, value, .. } => {
                if name == var_name || is_var_assigned_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                if is_var_assigned_in_expr_scoped(var_name, start)
                    || is_var_assigned_in_expr_scoped(var_name, end)
                    || (var != var_name && is_var_assigned_in_block_scoped(var_name, body))
                {
                    return true;
                }
            }
            Stmt::Return { value, .. } => {
                if is_var_assigned_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::Expr { expr, .. } => {
                if is_var_assigned_in_expr_scoped(var_name, expr) {
                    return true;
                }
            }
        }
    }
    tail.is_some_and(|e| is_var_assigned_in_expr_scoped(var_name, e))
}

fn is_var_assigned_in_expr_scoped(var_name: &str, expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            is_var_assigned_in_expr_scoped(var_name, inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            is_var_assigned_in_expr_scoped(var_name, lhs)
                || is_var_assigned_in_expr_scoped(var_name, rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_var_assigned_in_expr_scoped(var_name, cond)
                || is_var_assigned_in_expr_scoped(var_name, then_expr)
                || is_var_assigned_in_expr_scoped(var_name, else_expr)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => args
            .iter()
            .any(|a| is_var_assigned_in_expr_scoped(var_name, a)),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, fexpr)| is_var_assigned_in_expr_scoped(var_name, fexpr)),
        Expr::Match { scrutinee, arms } => {
            is_var_assigned_in_expr_scoped(var_name, scrutinee)
                || arms
                    .iter()
                    .any(|arm| is_var_assigned_in_expr_scoped(var_name, &arm.body))
        }
        Expr::Block(block) => is_var_assigned_in_block_scoped(var_name, block),
    }
}

/// Returns `true` if `var_name` (respecting shadowing) is referenced within `stmts` or `tail`.
pub(super) fn is_var_used_in_slice_scoped(
    var_name: &str,
    stmts: &[Stmt],
    tail: Option<&Expr>,
) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if is_var_used_in_expr_scoped(var_name, value) {
                    return true;
                }
                if name == var_name {
                    return false;
                }
            }
            Stmt::Assign { name, value, .. } => {
                if name == var_name || is_var_used_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                if is_var_used_in_expr_scoped(var_name, start)
                    || is_var_used_in_expr_scoped(var_name, end)
                    || (var != var_name && is_var_used_in_block_scoped(var_name, body))
                {
                    return true;
                }
            }
            Stmt::Return { value, .. } => {
                if is_var_used_in_expr_scoped(var_name, value) {
                    return true;
                }
            }
            Stmt::Expr { expr, .. } => {
                if is_var_used_in_expr_scoped(var_name, expr) {
                    return true;
                }
            }
        }
    }
    tail.is_some_and(|e| is_var_used_in_expr_scoped(var_name, e))
}

pub(super) fn is_var_used_in_block_scoped(var_name: &str, block: &Block) -> bool {
    is_var_used_in_slice_scoped(var_name, &block.stmts, block.tail.as_deref())
}

fn is_var_used_in_expr_scoped(var_name: &str, expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => false,
        Expr::Var(name) => name == var_name,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            is_var_used_in_expr_scoped(var_name, inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            is_var_used_in_expr_scoped(var_name, lhs) || is_var_used_in_expr_scoped(var_name, rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_var_used_in_expr_scoped(var_name, cond)
                || is_var_used_in_expr_scoped(var_name, then_expr)
                || is_var_used_in_expr_scoped(var_name, else_expr)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            args.iter().any(|a| is_var_used_in_expr_scoped(var_name, a))
        }
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, fexpr)| is_var_used_in_expr_scoped(var_name, fexpr)),
        Expr::Match { scrutinee, arms } => {
            is_var_used_in_expr_scoped(var_name, scrutinee)
                || arms
                    .iter()
                    .any(|arm| is_var_used_in_expr_scoped(var_name, &arm.body))
        }
        Expr::Block(block) => is_var_used_in_block_scoped(var_name, block),
    }
}

/// Returns `true` if emitting `block` will emit a real reference to the `eff` evidence parameter.
pub(super) fn block_uses_eff(block: &Block, ctx: &LowerCtx<'_>) -> bool {
    for stmt in &block.stmts {
        if stmt_uses_eff(stmt, ctx) {
            return true;
        }
    }
    block.tail.as_deref().is_some_and(|e| expr_uses_eff(e, ctx))
}

fn stmt_uses_eff(stmt: &Stmt, ctx: &LowerCtx<'_>) -> bool {
    match stmt {
        Stmt::Let { value, .. }
        | Stmt::Var { value, .. }
        | Stmt::Assign { value, .. }
        | Stmt::Return { value, .. } => expr_uses_eff(value, ctx),
        Stmt::For {
            start, end, body, ..
        } => expr_uses_eff(start, ctx) || expr_uses_eff(end, ctx) || block_uses_eff(body, ctx),
        Stmt::Expr { expr, .. } => expr_uses_eff(expr, ctx),
    }
}

fn expr_uses_eff(expr: &Expr, ctx: &LowerCtx<'_>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            expr_uses_eff(inner, ctx)
        }
        Expr::BinOp { lhs, rhs, .. } => expr_uses_eff(lhs, ctx) || expr_uses_eff(rhs, ctx),
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_uses_eff(cond, ctx)
                || expr_uses_eff(then_expr, ctx)
                || expr_uses_eff(else_expr, ctx)
        }
        Expr::Call { name, args } => {
            args.iter().any(|a| expr_uses_eff(a, ctx))
                || (ctx.has_eff && ctx.fn_sigs.get(name).is_some_and(|sig| sig.has_effects))
        }
        Expr::Perform {
            effect_name, args, ..
        } => {
            args.iter().any(|a| expr_uses_eff(a, ctx))
                || (ctx.has_eff && ctx.fn_effects.contains(effect_name))
        }
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, fexpr)| expr_uses_eff(fexpr, ctx)),
        Expr::Match { scrutinee, arms } => {
            expr_uses_eff(scrutinee, ctx) || arms.iter().any(|arm| expr_uses_eff(&arm.body, ctx))
        }
        Expr::Block(block) => block_uses_eff(block, ctx),
    }
}
