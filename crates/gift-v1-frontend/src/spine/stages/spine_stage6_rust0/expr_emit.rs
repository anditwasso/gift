//! @spec(SPEC-M4)
//! Expression, comparison, logical, and operator-precedence Rust-0 emission.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::analysis::validate_ident;
use super::effects::effect_trait_name;
use super::stmt_emit::{
    emit_block_contents, emit_branch_body, emit_indent, emit_owned_return_expr, emit_scaled_operand,
};
use super::types::{infer_expr_decimal_scale, lower_type};
use super::{ERR_E_CGN_ARITH_UNPROVEN, LowerCtx, LowerState};
use crate::std_prelude_registry::extract_std_exports;
use crate::std_prelude_registry::std_bindings::{StdBindingKind, lookup_std_binding};
use crate::{BinOp, Expr};
use std::fmt::Write as _;

fn emit_checked_arith_suffix(
    op_label: &str,
    fault_variant: &str,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if !ctx.fn_returns_result {
        return Err(format!(
            "{ERR_E_CGN_ARITH_UNPROVEN}: unproven `{op_label}` in non-fallible function `{}` requires either a proven range or an `Outcome<T, E>` / `Result<T, E>` failure channel",
            ctx.fn_name
        ));
    }
    state.needs_gift_failure = true;
    let _ = write!(
        out,
        ".ok_or(GiftFailure::Numeric(GiftFault::{fault_variant}))?"
    );
    Ok(())
}

fn is_none_sentinel(expr: &Expr) -> bool {
    match expr {
        Expr::EnumVariant { variant, .. } => variant == "None",
        Expr::Var(name) => name == "None" || name == "none",
        _ => false,
    }
}

/// Recognizes a positive `Option` check (`x != none`, `none != x`, `is_some(x)`, `!is_none(x)`)
/// and returns the narrowed variable name for D4 flow-sensitive `T? -> T` lowering.
pub(super) fn extract_option_some_guard_var(cond: &Expr) -> Option<&str> {
    match cond {
        Expr::BinOp {
            op: BinOp::Ne,
            lhs,
            rhs,
        } => match (lhs.as_ref(), rhs.as_ref()) {
            (Expr::Var(name), other) if is_none_sentinel(other) && !is_none_sentinel(lhs) => {
                Some(name.as_str())
            }
            (other, Expr::Var(name)) if is_none_sentinel(other) && !is_none_sentinel(rhs) => {
                Some(name.as_str())
            }
            _ => None,
        },
        Expr::Call { name, args } if name == "is_some" && args.len() == 1 => {
            if let Some(Expr::Var(v)) = args.first()
                && !is_none_sentinel(&args[0])
            {
                Some(v.as_str())
            } else {
                None
            }
        }
        Expr::UnaryNot(inner) => extract_option_none_guard_var(inner),
        _ => None,
    }
}

/// Recognizes a negative `Option` check (`x == none`, `none == x`, `is_none(x)`, `!is_some(x)`)
/// and returns the narrowed variable name for guard-clause `let Some(x) = x else { return ...; };`.
pub(super) fn extract_option_none_guard_var(cond: &Expr) -> Option<&str> {
    match cond {
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } => match (lhs.as_ref(), rhs.as_ref()) {
            (Expr::Var(name), other) if is_none_sentinel(other) && !is_none_sentinel(lhs) => {
                Some(name.as_str())
            }
            (other, Expr::Var(name)) if is_none_sentinel(other) && !is_none_sentinel(rhs) => {
                Some(name.as_str())
            }
            _ => None,
        },
        Expr::Call { name, args } if name == "is_none" && args.len() == 1 => {
            if let Some(Expr::Var(v)) = args.first()
                && !is_none_sentinel(&args[0])
            {
                Some(v.as_str())
            } else {
                None
            }
        }
        Expr::UnaryNot(inner) => {
            if let Expr::Call { name, args } = inner.as_ref()
                && name == "is_some"
                && args.len() == 1
                && let Some(Expr::Var(v)) = args.first()
                && !is_none_sentinel(&args[0])
            {
                Some(v.as_str())
            } else {
                None
            }
        }
        _ => None,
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

/// Resolves a dotted `std.<mod>.<fn>` call using [`lookup_std_binding`] and
/// [`embedded_std_source`], returning either the unqualified lowered function name
/// (when linked into `ctx.fn_sigs` from embedded `std/*.gift` source) or a clean
/// Rust-0 helper path (`gift_std_<mod>::<fn>`).
fn resolve_std_call_target(name: &str, ctx: &LowerCtx<'_>) -> Result<Option<String>, String> {
    if !name.starts_with("std.") {
        return Ok(None);
    }
    let Some((module_path, fn_name)) = name.rsplit_once('.') else {
        return Ok(None);
    };
    let Some(binding) = lookup_std_binding(module_path) else {
        return Ok(None);
    };
    validate_ident(fn_name, "std callee function")?;
    let mod_ident = binding
        .module
        .strip_prefix("std.")
        .unwrap_or(binding.module);
    validate_ident(mod_ident, "std callee module")?;

    let is_linked_from_embedded = ctx.fn_sigs.contains_key(fn_name)
        && extract_std_exports(binding.module)
            .is_some_and(|exports| exports.fns.iter().any(|f| f == fn_name));

    if is_linked_from_embedded {
        Ok(Some(fn_name.to_owned()))
    } else {
        match binding.kind {
            StdBindingKind::PureGift
            | StdBindingKind::RustCrateIntrinsic
            | StdBindingKind::HostPort => Ok(Some(format!("gift_std_{mod_ident}::{fn_name}"))),
        }
    }
}

fn emit_outcome_error_value(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    let (variant, args) = match expr {
        Expr::EnumVariant { enum_name, variant } if enum_name == "_" => (variant.as_str(), &[][..]),
        Expr::Call { name, args } if name.starts_with('.') => {
            (name.trim_start_matches('.'), args.as_slice())
        }
        _ => return emit_expr(expr, indent, ctx, state, out),
    };

    let Some(enum_name) = ctx.result_err_enum.as_deref() else {
        return Err(format!(
            "Outcome::Fail variant `.{variant}` has no declared enum error type in function `{}`",
            ctx.fn_name
        ));
    };
    let variants = ctx
        .enum_variant_names
        .get(enum_name)
        .ok_or_else(|| format!("Outcome error type `{enum_name}` is not a declared enum"))?;
    if !variants.contains(variant) {
        return Err(format!(
            "unknown variant `.{variant}` for Outcome error type `{enum_name}`"
        ));
    }
    if !args.is_empty() {
        return Err(format!(
            "enum payload variant `.{variant}` is not preserved by the canonical Program IR"
        ));
    }
    validate_ident(enum_name, "Outcome error enum")?;
    validate_ident(variant, "Outcome error variant")?;
    out.push_str(enum_name);
    out.push_str("::");
    out.push_str(variant);
    Ok(())
}

/// Exhaustively emits a `crate::Expr` as `-D warnings`-clean Rust 2024 code.
pub(super) fn emit_expr(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}_i128");
        }
        Expr::DecimalLit {
            raw,
            mantissa,
            scale,
        } => {
            let _ = write!(out, "{mantissa}_i128 /* decimal {raw} (scale={scale}) */");
        }
        Expr::DurationLit { raw: _, millis } => {
            let _ = write!(out, "{millis}_i128");
        }
        Expr::BoolLit(b) => {
            out.push_str(if *b { "true" } else { "false" });
        }
        Expr::StrLit(s) => {
            let _ = write!(out, "{s:?}");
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
            } else {
                out.push_str(name);
            }
        }
        Expr::UnaryNeg(inner) => {
            emit_operand(inner, indent, ctx, state, out)?;
            out.push_str(".checked_neg()");
            emit_checked_arith_suffix("checked_neg", "Overflow", ctx, state, out)?;
        }
        Expr::UnaryNot(inner) => {
            out.push('!');
            if is_tight_expr(inner)
                || matches!(
                    inner.as_ref(),
                    Expr::UnaryNot(_)
                        | Expr::Block(_)
                        | Expr::If { .. }
                        | Expr::Match { .. }
                        | Expr::Perform { .. }
                )
            {
                emit_expr(inner, indent, ctx, state, out)?;
            } else {
                out.push('(');
                emit_expr(inner, indent, ctx, state, out)?;
                out.push(')');
            }
        }
        Expr::BinOp { op, lhs, rhs } => {
            let lhs_scale = infer_expr_decimal_scale(lhs, state);
            let rhs_scale = infer_expr_decimal_scale(rhs, state);
            let aligned_scale = match (lhs_scale, rhs_scale) {
                (Some(sl), Some(sr)) if sl != sr => Some(sl.max(sr)),
                _ => None,
            };
            match op {
                BinOp::CheckedAdd => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_add(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push(')');
                    emit_checked_arith_suffix("checked_add", "Overflow", ctx, state, out)?;
                }
                BinOp::CheckedSub => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_sub(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push(')');
                    emit_checked_arith_suffix("checked_sub", "Overflow", ctx, state, out)?;
                }
                BinOp::CheckedMul => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_mul(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push(')');
                    emit_checked_arith_suffix("checked_mul", "Overflow", ctx, state, out)?;
                }
                BinOp::CheckedDiv => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_div(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push(')');
                    emit_checked_arith_suffix("checked_div", "DivisionByZero", ctx, state, out)?;
                }
                BinOp::CheckedMod => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_rem(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push(')');
                    emit_checked_arith_suffix("checked_mod", "DivisionByZero", ctx, state, out)?;
                }
                BinOp::Add => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_add(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push(')');
                    emit_checked_arith_suffix("add", "Overflow", ctx, state, out)?;
                }
                BinOp::Sub => {
                    emit_scaled_operand(
                        lhs,
                        lhs_scale,
                        aligned_scale,
                        true,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push_str(".checked_sub(");
                    emit_scaled_operand(
                        rhs,
                        rhs_scale,
                        aligned_scale,
                        false,
                        indent,
                        ctx,
                        state,
                        out,
                    )?;
                    out.push(')');
                    emit_checked_arith_suffix("sub", "Overflow", ctx, state, out)?;
                }
                BinOp::Mul => {
                    emit_operand(lhs, indent, ctx, state, out)?;
                    out.push_str(".checked_mul(");
                    emit_expr(rhs, indent, ctx, state, out)?;
                    out.push(')');
                    emit_checked_arith_suffix("mul", "Overflow", ctx, state, out)?;
                }
                BinOp::Eq => emit_cmp_binop(
                    " == ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Ne => emit_cmp_binop(
                    " != ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Lt => emit_cmp_binop(
                    " < ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Le => emit_cmp_binop(
                    " <= ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Gt => emit_cmp_binop(
                    " > ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::Ge => emit_cmp_binop(
                    " >= ",
                    lhs,
                    rhs,
                    lhs_scale,
                    rhs_scale,
                    aligned_scale,
                    indent,
                    ctx,
                    state,
                    out,
                )?,
                BinOp::And => {
                    emit_logical_operand(lhs, true, indent, ctx, state, out)?;
                    out.push_str(" && ");
                    emit_logical_operand(rhs, true, indent, ctx, state, out)?;
                }
                BinOp::Or => {
                    emit_logical_operand(lhs, false, indent, ctx, state, out)?;
                    out.push_str(" || ");
                    emit_logical_operand(rhs, false, indent, ctx, state, out)?;
                }
            }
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
                emit_branch_body(then_expr, indent + 1, ctx, state, out)?;
                state.narrowed_opt_vars = saved_narrowed;
                emit_indent(indent, out);
                out.push_str("} else {\n");
                emit_branch_body(else_expr, indent + 1, ctx, state, out)?;
                emit_indent(indent, out);
                out.push('}');
            } else {
                out.push_str("if ");
                emit_expr(cond, indent, ctx, state, out)?;
                out.push_str(" {\n");
                emit_branch_body(then_expr, indent + 1, ctx, state, out)?;
                emit_indent(indent, out);
                out.push_str("} else {\n");
                emit_branch_body(else_expr, indent + 1, ctx, state, out)?;
                emit_indent(indent, out);
                out.push('}');
            }
        }
        Expr::Call { name, args } => {
            if name == "Outcome::Ok" || name == "Ok" {
                if args.len() != 1 {
                    return Err(format!(
                        "Outcome::Ok expects one argument, got {}",
                        args.len()
                    ));
                }
                out.push_str("Ok(");
                emit_expr(&args[0], indent, ctx, state, out)?;
                out.push(')');
                return Ok(());
            }
            if name == "Outcome::Fail" || name == "Fail" || name == "Err" {
                if args.len() != 1 {
                    return Err(format!(
                        "Outcome::Fail expects one argument, got {}",
                        args.len()
                    ));
                }
                state.needs_gift_failure = true;
                out.push_str("Err(GiftFailure::Domain(");
                emit_outcome_error_value(&args[0], indent, ctx, state, out)?;
                out.push_str("))");
                return Ok(());
            }
            // HIR-07 / D4 LOCK (EXPLICIT_HUMAN_CHOICE):
            // Cross-function call-site `?` / `check` is a visible control-flow anchor and MUST
            // NEVER be silently inserted or erased during `Expr::Call` emission. Emit the direct
            // call expression verbatim without implicit `?` propagation.
            let resolved_target = resolve_std_call_target(name, ctx)?;
            let callee_str = if let Some(ref resolved) = resolved_target {
                resolved.as_str()
            } else {
                validate_ident(name, "callee")?;
                name.as_str()
            };
            let callee_sig = ctx.fn_sigs.get(callee_str);
            out.push_str(callee_str);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let expects_borrow = callee_sig
                    .and_then(|sig| sig.param_is_borrowed.get(idx))
                    .copied()
                    .unwrap_or(false);
                let expects_str = callee_sig
                    .and_then(|sig| sig.param_is_str_slice.get(idx))
                    .copied()
                    .unwrap_or(false);
                let expects_owned_str = callee_sig
                    .and_then(|sig| sig.param_is_owned_string.get(idx))
                    .copied()
                    .unwrap_or(false);
                let already_borrowed = match arg {
                    Expr::StrLit(_) if expects_str => true,
                    Expr::Var(v) => ctx.borrowed_params.contains(v),
                    _ => false,
                };
                if expects_borrow && !already_borrowed {
                    out.push('&');
                    emit_operand(arg, indent, ctx, state, out)?;
                } else if expects_owned_str {
                    emit_owned_return_expr(arg, indent, true, ctx, state, out)?;
                } else {
                    emit_expr(arg, indent, ctx, state, out)?;
                }
            }
            if callee_sig.is_some_and(|sig| sig.has_effects) && ctx.has_eff {
                if !args.is_empty() {
                    out.push_str(", ");
                }
                out.push_str("eff");
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            validate_ident(effect_name, "effect")?;
            validate_ident(op, "effect operation")?;
            if !ctx.has_eff || !ctx.fn_effects.contains(effect_name) {
                return Err(format!(
                    "E-EFF-UNDECLARED: effect `{effect_name}` (operation `{op}`) is not declared in `with` clause of function `{}`",
                    ctx.fn_name
                ));
            }
            let trait_name = effect_trait_name(effect_name);
            let op_sig = ctx.effect_ops.get(&(effect_name.clone(), op.clone()));
            let _ = write!(out, "<E as {trait_name}>::{op}(eff");
            for (idx, arg) in args.iter().enumerate() {
                out.push_str(", ");
                let expects_str = op_sig
                    .and_then(|sig| sig.params.get(idx))
                    .is_some_and(|(_, _, is_str)| *is_str);
                if expects_str {
                    match arg {
                        Expr::StrLit(_) => emit_expr(arg, indent, ctx, state, out)?,
                        Expr::Var(v) if ctx.borrowed_str_params.contains(v) => {
                            emit_expr(arg, indent, ctx, state, out)?;
                        }
                        _ => {
                            out.push('&');
                            emit_operand(arg, indent, ctx, state, out)?;
                        }
                    }
                } else {
                    emit_owned_return_expr(arg, indent, false, ctx, state, out)?;
                }
            }
            out.push(')');
        }
        Expr::RecordLit { type_name, fields } => {
            if type_name == "Outcome::Ok" || type_name == "Ok" {
                if fields.len() != 1 {
                    return Err(format!(
                        "Outcome::Ok expects one field, got {}",
                        fields.len()
                    ));
                }
                out.push_str("Ok(");
                emit_owned_return_expr(&fields[0].1, indent, false, ctx, state, out)?;
                out.push(')');
                return Ok(());
            }
            if type_name == "Outcome::Fail" || type_name == "Fail" || type_name == "Err" {
                if fields.len() != 1 {
                    return Err(format!(
                        "Outcome::Fail expects one field, got {}",
                        fields.len()
                    ));
                }
                state.needs_gift_failure = true;
                out.push_str("Err(GiftFailure::Domain(");
                emit_outcome_error_value(&fields[0].1, indent, ctx, state, out)?;
                out.push_str("))");
                return Ok(());
            }
            validate_ident(type_name, "record literal")?;
            let field_tys = ctx.record_field_types.get(type_name);
            out.push_str(type_name);
            out.push_str(" { ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                validate_ident(fname, "record literal field")?;
                if idx > 0 {
                    out.push_str(", ");
                }
                let expects_string = field_tys
                    .and_then(|m| m.get(fname))
                    .and_then(|ty| lower_type(ty).ok())
                    .is_some_and(|rty| rty == "String" || rty == "std::string::String");
                out.push_str(fname);
                out.push_str(": ");
                emit_owned_return_expr(fexpr, indent, expects_string, ctx, state, out)?;
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            validate_ident(field, "field access")?;
            emit_operand(target, indent, ctx, state, out)?;
            out.push('.');
            out.push_str(field);
        }
        Expr::EnumVariant { enum_name, variant } => {
            validate_ident(enum_name, "enum")?;
            validate_ident(variant, "enum variant")?;
            if ctx.enum_names.contains(enum_name) {
                out.push_str(enum_name);
                out.push_str("::");
            } else if ctx.design_param.as_deref() == Some(enum_name.as_str()) {
                out.push_str("payload.");
            } else if ctx.design_fields.contains(enum_name) {
                out.push_str("self.");
                out.push_str(enum_name);
                out.push('.');
            } else {
                out.push_str(enum_name);
                out.push('.');
            }
            out.push_str(variant);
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
                emit_owned_return_expr(&arm.body, indent + 1, false, ctx, state, out)?;
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            emit_block_contents(block, indent + 1, false, false, ctx, state, out)?;
            emit_indent(indent, out);
            out.push('}');
        }
    }
    Ok(())
}

/// Emits a comparison binary operator, aligning `&T` borrowed non-str parameters
/// and mixed-scale decimals without emitting unnecessary parentheses.
fn emit_cmp_binop(
    op_str: &str,
    lhs: &Expr,
    rhs: &Expr,
    lhs_scale: Option<u8>,
    rhs_scale: Option<u8>,
    aligned_scale: Option<u8>,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if aligned_scale.is_some() {
        emit_scaled_operand(
            lhs,
            lhs_scale,
            aligned_scale,
            false,
            indent,
            ctx,
            state,
            out,
        )?;
        out.push_str(op_str);
        emit_scaled_operand(
            rhs,
            rhs_scale,
            aligned_scale,
            false,
            indent,
            ctx,
            state,
            out,
        )?;
        return Ok(());
    }

    let lhs_is_borrowed_ref = matches!(
        lhs,
        Expr::Var(v) if ctx.borrowed_non_str_params.contains(v)
    );
    let rhs_is_borrowed_ref = matches!(
        rhs,
        Expr::Var(v) if ctx.borrowed_non_str_params.contains(v)
    );

    if rhs_is_borrowed_ref && !lhs_is_borrowed_ref {
        out.push('&');
        emit_operand(lhs, indent, ctx, state, out)?;
    } else {
        emit_cmp_operand(lhs, indent, ctx, state, out)?;
    }
    out.push_str(op_str);
    if lhs_is_borrowed_ref && !rhs_is_borrowed_ref {
        out.push('&');
        emit_operand(rhs, indent, ctx, state, out)?;
    } else {
        emit_cmp_operand(rhs, indent, ctx, state, out)?;
    }
    Ok(())
}

fn is_tight_expr(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(v) => *v >= 0,
        Expr::DecimalLit { mantissa, .. } => *mantissa >= 0,
        Expr::DurationLit { millis, .. } => *millis >= 0,
        Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::Call { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::UnaryNeg(_)
        | Expr::BinOp {
            op:
                BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul,
            ..
        } => true,
        _ => false,
    }
}

pub(super) fn emit_operand(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if is_tight_expr(expr) {
        emit_expr(expr, indent, ctx, state, out)
    } else {
        out.push('(');
        emit_expr(expr, indent, ctx, state, out)?;
        out.push(')');
        Ok(())
    }
}

/// Emits an operand of a comparison operator (`==`, `!=`, `<`, `<=`, `>`, `>=`)
/// without wrapping negative literals in unnecessary parentheses.
fn emit_cmp_operand(
    expr: &Expr,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if is_tight_expr(expr)
        || matches!(
            expr,
            Expr::IntLit(_)
                | Expr::DecimalLit { .. }
                | Expr::DurationLit { .. }
                | Expr::UnaryNot(_)
        )
    {
        emit_expr(expr, indent, ctx, state, out)
    } else {
        out.push('(');
        emit_expr(expr, indent, ctx, state, out)?;
        out.push(')');
        Ok(())
    }
}

/// Emits an operand of a logical operator (`&&`, `||`) without unnecessary parentheses,
/// parenthesizing `||` only when nested directly inside `&&`.
fn emit_logical_operand(
    expr: &Expr,
    parent_is_and: bool,
    indent: usize,
    ctx: &LowerCtx<'_>,
    state: &mut LowerState,
    out: &mut String,
) -> Result<(), String> {
    if parent_is_and && matches!(expr, Expr::BinOp { op: BinOp::Or, .. }) {
        out.push('(');
        emit_expr(expr, indent, ctx, state, out)?;
        out.push(')');
        Ok(())
    } else {
        emit_expr(expr, indent, ctx, state, out)
    }
}
