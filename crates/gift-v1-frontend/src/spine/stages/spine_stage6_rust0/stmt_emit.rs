//! @spec(SPEC-M4)
//! Block, statement, branch body, and owned-return Rust-0 emission.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::analysis::{is_var_used_in_block_scoped, is_var_used_in_slice_scoped, validate_ident};
use super::expr_emit::{
    emit_expr, emit_operand, extract_option_none_guard_var, extract_option_some_guard_var,
};
use super::types::{infer_expr_decimal_scale, lower_type};
use super::{ERR_E_CGN_ARITH_UNPROVEN, LowerCtx, LowerState};
use crate::{Block, Expr, Stmt};
use std::fmt::Write as _;

/// Returns `true` when `expr` already evaluates to a `Result` constructor (`Ok(...)` / `Err(...)`)
/// or calls a fallible function returning `Result<T, GiftFailure<E>>` so D4 implicit tail/return
/// `Ok(...)` wrapping never double-wraps a `Result`.
fn is_already_result_expr(expr: &Expr, ctx: &LowerCtx<'_>) -> bool {
    match expr {
        Expr::Call { name, .. } => {
            matches!(
                name.as_str(),
                "Ok" | "Err" | "Fail" | "Outcome::Ok" | "Outcome::Fail"
            ) || ctx
                .fn_sigs
                .get(name.as_str())
                .is_some_and(|sig| sig.returns_result)
        }
        Expr::RecordLit { type_name, .. } => {
            matches!(
                type_name.as_str(),
                "Ok" | "Err" | "Fail" | "Outcome::Ok" | "Outcome::Fail"
            )
        }
        Expr::EnumVariant { enum_name, variant } => {
            (matches!(enum_name.as_str(), "Result" | "Outcome")
                && matches!(variant.as_str(), "Ok" | "Err" | "Fail"))
                || variant == "Ok"
                || variant == "Err"
        }
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => is_already_result_expr(then_expr, ctx) && is_already_result_expr(else_expr, ctx),
        Expr::Match { arms, .. } => {
            !arms.is_empty()
                && arms
                    .iter()
                    .all(|arm| is_already_result_expr(&arm.body, ctx))
        }
        Expr::Block(block) => block
            .tail
            .as_deref()
            .is_some_and(|tail| is_already_result_expr(tail, ctx)),
        _ => false,
    }
}

/// Emits an expression in a function return/tail position, applying D4 AUTO_MECHANIZE
/// implicit `Ok(...)` wrapping when `ctx.fn_returns_result` is `true` and `expr` is not
/// already a `Result` expression.
fn emit_result_wrapped_return_expr(
    expr: &Expr,
    indent: usize,
    expect_string: bool,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if ctx.fn_returns_result && !is_already_result_expr(expr, ctx) {
        out.push_str("Ok(");
        emit_owned_return_expr(expr, indent, expect_string, ctx, state, out)?;
        out.push(')');
        Ok(())
    } else {
        emit_owned_return_expr(expr, indent, expect_string, ctx, state, out)
    }
}

/// Recognizes a guard-clause `if x == none { return expr; }` (or `is_none(x)` / `!is_some(x)`)
/// with an empty `else` block for flow-sensitive `T? -> T` narrowing to
/// `let Some(x) = x else { return ...; };`.
fn match_option_return_guard(expr: &Expr) -> Option<(&str, &Expr)> {
    let Expr::If {
        cond,
        then_expr,
        else_expr,
    } = expr
    else {
        return None;
    };
    let var_name = extract_option_none_guard_var(cond)?;
    let Expr::Block(else_block) = else_expr.as_ref() else {
        return None;
    };
    if !else_block.stmts.is_empty() || else_block.tail.is_some() {
        return None;
    }
    let Expr::Block(then_block) = then_expr.as_ref() else {
        return None;
    };
    if then_block.tail.is_some() || then_block.stmts.len() != 1 {
        return None;
    }
    if let Some(Stmt::Return { value, .. }) = then_block.stmts.first() {
        Some((var_name, value))
    } else {
        None
    }
}

fn emit_option_scrutinee_var(name: &str, ctx: &LowerCtx<'_>, out: &mut String) {
    if ctx.design_param.as_deref() == Some(name) {
        out.push_str("payload");
    } else if ctx.design_fields.contains(name) {
        out.push_str("self.");
        out.push_str(name);
    } else {
        out.push_str(name);
    }
}

/// Exhaustively emits all statements and optional tail expression of a `Block`.
pub(super) fn emit_block_contents(
    block: &Block,
    indent: usize,
    discard_tail: bool,
    expect_string_tail: bool,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    let saved_str_vars = state.local_string_vars.clone();
    let saved_dec_scales = state.decimal_scales.clone();
    let saved_narrowed = state.narrowed_opt_vars.clone();

    for (idx, stmt) in block.stmts.iter().enumerate() {
        let rest_stmts = &block.stmts[idx + 1..];
        emit_indent(indent, out);
        match stmt {
            Stmt::Let {
                name,
                ty,
                value,
                span: _,
            } => {
                validate_ident(name, "local variable")?;
                out.push_str("let ");
                out.push_str(name);
                let mut expects_owned_str = false;
                if let Some(t) = ty {
                    let lowered_ty = lower_type(t)?;
                    expects_owned_str =
                        lowered_ty == "String" || lowered_ty == "std::string::String";
                    out.push_str(": ");
                    out.push_str(&lowered_ty);
                }
                out.push_str(" = ");
                let dec_comment = if let Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                } = value
                {
                    let _ = write!(out, "{mantissa}_i128");
                    Some(format!(" // decimal {raw} (scale={scale})"))
                } else {
                    emit_owned_return_expr(value, indent, expects_owned_str, ctx, state, out)?;
                    None
                };
                out.push(';');
                if let Some(comment) = dec_comment {
                    out.push_str(&comment);
                }
                out.push('\n');
                state.narrowed_opt_vars.remove(name);
                if expects_owned_str {
                    state.local_string_vars.insert(name.clone());
                } else {
                    state.local_string_vars.remove(name);
                }
                if let Some(scale) = infer_expr_decimal_scale(value, state) {
                    state.decimal_scales.insert(name.clone(), scale);
                } else {
                    state.decimal_scales.remove(name);
                }
                if !name.starts_with('_')
                    && !is_var_used_in_slice_scoped(name, rest_stmts, block.tail.as_deref())
                {
                    emit_indent(indent, out);
                    let _ = writeln!(out, "let _ = &{name};");
                }
            }
            Stmt::Var {
                name,
                ty,
                value,
                span: _,
            } => {
                validate_ident(name, "mutable variable")?;
                out.push_str("let mut ");
                out.push_str(name);
                let mut expects_owned_str = false;
                if let Some(t) = ty {
                    let lowered_ty = lower_type(t)?;
                    expects_owned_str =
                        lowered_ty == "String" || lowered_ty == "std::string::String";
                    out.push_str(": ");
                    out.push_str(&lowered_ty);
                }
                out.push_str(" = ");
                let dec_comment = if let Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                } = value
                {
                    let _ = write!(out, "{mantissa}_i128");
                    Some(format!(" // decimal {raw} (scale={scale})"))
                } else {
                    emit_owned_return_expr(value, indent, expects_owned_str, ctx, state, out)?;
                    None
                };
                out.push(';');
                if let Some(comment) = dec_comment {
                    out.push_str(&comment);
                }
                out.push('\n');
                state.narrowed_opt_vars.remove(name);
                if expects_owned_str {
                    state.local_string_vars.insert(name.clone());
                } else {
                    state.local_string_vars.remove(name);
                }
                if let Some(scale) = infer_expr_decimal_scale(value, state) {
                    state.decimal_scales.insert(name.clone(), scale);
                } else {
                    state.decimal_scales.remove(name);
                }
                // Always witness a mutable borrow at zero runtime cost so `var` bindings
                // that are never mutated, overwritten before first read, or unused never
                // trigger `unused_mut`, `unused_assignments`, or `unused_variables`.
                emit_indent(indent, out);
                let _ = writeln!(out, "let _ = &mut {name};");
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                validate_ident(name, "assignment target")?;
                let expects_owned_str = state.local_string_vars.contains(name);
                out.push_str(name);
                out.push_str(" = ");
                emit_owned_return_expr(value, indent, expects_owned_str, ctx, state, out)?;
                out.push_str(";\n");
                if let Some(scale) = infer_expr_decimal_scale(value, state) {
                    state.decimal_scales.insert(name.clone(), scale);
                }
                if !is_var_used_in_slice_scoped(name, rest_stmts, block.tail.as_deref()) {
                    emit_indent(indent, out);
                    let _ = writeln!(out, "let _ = &{name};");
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span: _,
            } => {
                validate_ident(var, "loop variable")?;
                let loop_binding = if is_var_used_in_block_scoped(var, body) {
                    var.as_str()
                } else {
                    "_"
                };
                out.push_str("for ");
                out.push_str(loop_binding);
                out.push_str(" in ");
                emit_operand(start, indent, ctx, state, out)?;
                out.push_str("..");
                emit_operand(end, indent, ctx, state, out)?;
                out.push_str(" {\n");
                emit_block_contents(body, indent + 1, true, false, ctx, state, out)?;
                emit_indent(indent, out);
                out.push_str("}\n");
            }
            Stmt::Return { value, span: _ } => {
                out.push_str("return ");
                emit_result_wrapped_return_expr(
                    value,
                    indent,
                    ctx.fn_returns_string,
                    ctx,
                    state,
                    out,
                )?;
                out.push_str(";\n");
            }
            Stmt::Expr { expr, span: _ } => {
                if let Some((var_name, return_val)) = match_option_return_guard(expr) {
                    validate_ident(var_name, "narrowed option variable")?;
                    out.push_str("let Some(");
                    out.push_str(var_name);
                    out.push_str(") = ");
                    emit_option_scrutinee_var(var_name, ctx, out);
                    out.push_str(" else {\n");
                    emit_indent(indent + 1, out);
                    out.push_str("return ");
                    emit_result_wrapped_return_expr(
                        return_val,
                        indent + 1,
                        ctx.fn_returns_string,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(";\n");
                    emit_indent(indent, out);
                    out.push_str("};\n");
                    state.narrowed_opt_vars.insert(var_name.to_owned());
                } else {
                    out.push_str("let _ = ");
                    emit_expr(expr, indent, ctx, state, out)?;
                    out.push_str(";\n");
                }
            }
        }
    }

    if let Some(tail) = &block.tail {
        emit_indent(indent, out);
        if discard_tail {
            out.push_str("let _ = ");
            emit_expr(tail, indent, ctx, state, out)?;
            out.push_str(";\n");
        } else if indent == 0 && ctx.fn_returns_result {
            emit_result_wrapped_return_expr(tail, indent, expect_string_tail, ctx, state, out)?;
            out.push('\n');
        } else {
            emit_owned_return_expr(tail, indent, expect_string_tail, ctx, state, out)?;
            out.push('\n');
        }
    }

    state.local_string_vars = saved_str_vars;
    state.decimal_scales = saved_dec_scales;
    state.narrowed_opt_vars = saved_narrowed;
    Ok(())
}

/// Emits an expression in an owned value/return position, dereferencing borrowed
/// `Copy` parameters (`*x`), converting borrowed `&str`/`&[T]` slices (`.to_string()` / `.to_vec()`),
/// and cloning borrowed non-`Copy` parameters (`Clone::clone(x)`) so borrow-first `&T`
/// signatures always satisfy Rust 2024 owned return and field types without E0507/E0308.
pub(super) fn emit_owned_return_expr(
    expr: &Expr,
    indent: usize,
    expect_string: bool,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    match expr {
        Expr::StrLit(s) => {
            if expect_string {
                let _ = write!(out, "{s:?}.to_string()");
            } else {
                let _ = write!(out, "{s:?}");
            }
            Ok(())
        }
        Expr::Var(name) => {
            validate_ident(name, "variable")?;
            if state.narrowed_opt_vars.contains(name) {
                out.push_str(name);
            } else if ctx.design_param.as_deref() == Some(name.as_str()) {
                out.push_str("payload");
            } else if ctx.design_fields.contains(name) {
                out.push_str("self.");
                out.push_str(name);
            } else if ctx.borrowed_copy_params.contains(name) {
                out.push('*');
                out.push_str(name);
            } else if ctx.borrowed_str_params.contains(name) {
                out.push_str(name);
                if expect_string {
                    out.push_str(".to_string()");
                }
            } else if ctx.borrowed_vec_params.contains(name) {
                out.push_str(name);
                out.push_str(".to_vec()");
            } else if ctx.borrowed_non_str_params.contains(name) {
                out.push_str("Clone::clone(");
                out.push_str(name);
                out.push(')');
            } else {
                out.push_str(name);
            }
            Ok(())
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            if let Some(var_name) = extract_option_some_guard_var(cond) {
                validate_ident(var_name, "narrowed option variable")?;
                out.push_str("if let Some(");
                out.push_str(var_name);
                out.push_str(") = ");
                emit_option_scrutinee_var(var_name, ctx, out);
                out.push_str(" {\n");
                let saved_narrowed = state.narrowed_opt_vars.clone();
                state.narrowed_opt_vars.insert(var_name.to_owned());
                emit_branch_body_owned(then_expr, indent + 1, expect_string, ctx, state, out)?;
                state.narrowed_opt_vars = saved_narrowed;
                emit_indent(indent, out);
                out.push_str("} else {\n");
                emit_branch_body_owned(else_expr, indent + 1, expect_string, ctx, state, out)?;
                emit_indent(indent, out);
                out.push('}');
            } else {
                out.push_str("if ");
                emit_expr(cond, indent, ctx, state, out)?;
                out.push_str(" {\n");
                emit_branch_body_owned(then_expr, indent + 1, expect_string, ctx, state, out)?;
                emit_indent(indent, out);
                out.push_str("} else {\n");
                emit_branch_body_owned(else_expr, indent + 1, expect_string, ctx, state, out)?;
                emit_indent(indent, out);
                out.push('}');
            }
            Ok(())
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_expr(scrutinee, indent, ctx, state, out)?;
            out.push_str(" {\n");
            for arm in arms {
                validate_ident(&arm.enum_name, "match enum")?;
                validate_ident(&arm.variant, "match variant")?;
                emit_indent(indent + 1, out);
                out.push_str(&arm.enum_name);
                out.push_str("::");
                out.push_str(&arm.variant);
                out.push_str(" => ");
                emit_owned_return_expr(&arm.body, indent + 1, expect_string, ctx, state, out)?;
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
            Ok(())
        }
        Expr::Block(b) => {
            out.push_str("{\n");
            emit_block_contents(b, indent + 1, false, expect_string, ctx, state, out)?;
            emit_indent(indent, out);
            out.push('}');
            Ok(())
        }
        _ => emit_expr(expr, indent, ctx, state, out),
    }
}

/// Emits a binary arithmetic operand, applying panic-free `gift_decimal_rescale` if its
/// decimal scale is smaller than `target_scale`, propagating rescale faults through
/// `GiftFailure::Numeric(...)` or rejecting non-fallible callers with `E-CGN-ARITH-UNPROVEN`.
pub(super) fn emit_scaled_operand(
    expr: &Expr,
    expr_scale: Option<u8>,
    target_scale: Option<u8>,
    as_receiver: bool,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if let (Some(from_s), Some(to_s)) = (expr_scale, target_scale)
        && from_s < to_s
    {
        if !ctx.fn_returns_result {
            return Err(format!(
                "{ERR_E_CGN_ARITH_UNPROVEN}: unproven decimal rescale in non-fallible function `{}` requires an `Outcome<T, E>` / `Result<T, E>` failure channel",
                ctx.fn_name
            ));
        }
        state.needs_decimal_rescale = true;
        state.needs_gift_failure = true;
        out.push_str("gift_decimal_rescale(");
        emit_expr(expr, indent, ctx, state, out)?;
        let _ = write!(
            out,
            ", {from_s}_u8, {to_s}_u8).map_err(|err| match err {{ DecimalError::ScaleOverflow => GiftFailure::Numeric(GiftFault::Overflow), DecimalError::ArithmeticOverflow => GiftFailure::Numeric(GiftFault::Overflow) }})?"
        );
        return Ok(());
    }
    if as_receiver {
        emit_operand(expr, indent, ctx, state, out)
    } else {
        emit_expr(expr, indent, ctx, state, out)
    }
}

pub(super) fn emit_branch_body(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, false, false, ctx, state, out)
    } else {
        emit_indent(indent, out);
        emit_expr(expr, indent, ctx, state, out)?;
        out.push('\n');
        Ok(())
    }
}

fn emit_branch_body_owned(
    expr: &Expr,
    indent: usize,
    expect_string: bool,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, false, expect_string, ctx, state, out)
    } else {
        emit_indent(indent, out);
        emit_owned_return_expr(expr, indent, expect_string, ctx, state, out)?;
        out.push('\n');
        Ok(())
    }
}

pub(super) fn emit_indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("    ");
    }
}
