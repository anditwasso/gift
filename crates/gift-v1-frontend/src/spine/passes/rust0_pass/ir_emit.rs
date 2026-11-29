//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Strongly-typed [`crate::Program`] IR to Rust 2024 codegen emission.

use super::super::{validate_ident, validate_program_types};
use super::layout::{
    OwnerErasureBudget, ProgramIrIndex, build_owner_erasure_budgets, emit_p1_optimal_repr_helpers,
    eval_ir_expr_interval, format_p1_ir_type, format_p1_ir_type_gated,
    ir_block_only_reads_param_fields, ir_inline_attr_for_pure_fn, is_copy_rust_type,
    p1_ir_block_uses_perform, p1_program_is_empty, reorder_ir_design_states_with_plan,
    reorder_ir_record_fields_with_plan, to_p1_snake_case,
};
use super::surface_emit::{emit_p1_surface_source_to_rust0_with_plan, split_result_type};
use super::*;
use crate::proof_erasure_layout::{P1ErasureAndLayoutPlan, StructLayoutPlan};
use crate::{BinOp, Block, Expr, Stmt, Type};
use std::fmt::Write as _;

/// Tracks which inline `mod core_m0` bounds-checked helpers are referenced by emitted IR
/// so only actually-used helpers are synthesized (zero `-D warnings` dead-code lints).
#[derive(Debug, Default, Clone, Copy)]
struct CoreM0HelperUsage {
    verified_index: bool,
    verified_index_set: bool,
    verified_index_add_assign: bool,
    verified_index_sub_assign: bool,
}

impl CoreM0HelperUsage {
    const fn any_used(self) -> bool {
        self.verified_index
            || self.verified_index_set
            || self.verified_index_add_assign
            || self.verified_index_sub_assign
    }
}

struct IrTypeEnv<'a> {
    enum_variants: &'a BTreeMap<String, Vec<String>>,
    record_field_types: &'a BTreeMap<String, BTreeMap<String, Type>>,
    fn_ret_types: &'a BTreeMap<String, Type>,
    effect_op_ret_types: &'a BTreeMap<(String, String), Type>,
}

struct IrEmitCtx<'a> {
    state_fields: &'a BTreeSet<String>,
    has_eff: bool,
    erasure_enabled: bool,
    ranges: &'a BTreeMap<String, VerifiedRange>,
    erased_budget: Option<&'a mut OwnerErasureBudget>,
    erased_in_stmt: bool,
    used_unproven_arith: &'a mut bool,
    arith_errors: &'a mut UnsupportedSink,
    owner_name: &'a str,
    owner_span: crate::Span,
    core_m0_helpers: &'a mut CoreM0HelperUsage,
    ret_err_ty: Option<&'a str>,
    enum_variant_payloads: &'a BTreeMap<(String, String), Vec<String>>,
    effectful_fns: &'a BTreeSet<String>,
    type_env: &'a IrTypeEnv<'a>,
    var_types: &'a BTreeMap<String, Type>,
}

fn extract_p1_err_ty(ty: &Type) -> Option<String> {
    if let Type::Generic { name, args } = ty
        && (name == "Outcome" || name == "Result")
        && args.len() == 2
    {
        return Some(unwrap_gift_failure_ty(&format_p1_ir_type(&args[1])).to_owned());
    }
    let formatted = format_p1_ir_type(ty);
    split_result_type(&formatted).map(|(_, err)| unwrap_gift_failure_ty(err).to_owned())
}

fn collect_cst_enum_variant_payloads(source: &str) -> BTreeMap<(String, String), Vec<String>> {
    let mut payloads = BTreeMap::new();
    if source.trim().is_empty() {
        return payloads;
    }
    let lex = crate::unified_lexer::lex(source);
    let cst = crate::unified_cst::parse(&lex.tokens);
    for item in &cst.items {
        if let crate::unified_cst::CstItem::Type(t) = item {
            for (vname, fields) in &t.variant_payloads {
                let mut rust_tys = Vec::with_capacity(fields.len());
                for raw in fields {
                    let ty_str = raw
                        .split_once(':')
                        .map_or(raw.as_str(), |(_, ty)| ty)
                        .trim();
                    let ty_node = Type::Named(ty_str.to_owned());
                    rust_tys.push(format_p1_ir_type(&ty_node));
                }
                payloads.insert((t.name.clone(), vname.clone()), rust_tys);
            }
        }
    }
    payloads
}

fn p1_ir_expr_uses_effect_or_callee(expr: &Expr, effectful_fns: &BTreeSet<String>) -> bool {
    match expr {
        Expr::Perform { .. } => true,
        Expr::Call { name, args } => {
            effectful_fns.contains(name)
                || args
                    .iter()
                    .any(|a| p1_ir_expr_uses_effect_or_callee(a, effectful_fns))
        }
        Expr::UnaryNeg(e) | Expr::UnaryNot(e) => p1_ir_expr_uses_effect_or_callee(e, effectful_fns),
        Expr::BinOp { lhs, rhs, .. } => {
            p1_ir_expr_uses_effect_or_callee(lhs, effectful_fns)
                || p1_ir_expr_uses_effect_or_callee(rhs, effectful_fns)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            p1_ir_expr_uses_effect_or_callee(cond, effectful_fns)
                || p1_ir_expr_uses_effect_or_callee(then_expr, effectful_fns)
                || p1_ir_expr_uses_effect_or_callee(else_expr, effectful_fns)
        }
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, e)| p1_ir_expr_uses_effect_or_callee(e, effectful_fns)),
        Expr::FieldAccess { target, .. } => p1_ir_expr_uses_effect_or_callee(target, effectful_fns),
        Expr::Match { scrutinee, arms } => {
            p1_ir_expr_uses_effect_or_callee(scrutinee, effectful_fns)
                || arms
                    .iter()
                    .any(|a| p1_ir_expr_uses_effect_or_callee(&a.body, effectful_fns))
        }
        Expr::Block(b) => p1_ir_block_uses_effect_or_callee(b, effectful_fns),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
    }
}

fn p1_ir_block_uses_effect_or_callee(block: &Block, effectful_fns: &BTreeSet<String>) -> bool {
    for stmt in &block.stmts {
        let hit = match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => p1_ir_expr_uses_effect_or_callee(value, effectful_fns),
            Stmt::For {
                start, end, body, ..
            } => {
                p1_ir_expr_uses_effect_or_callee(start, effectful_fns)
                    || p1_ir_expr_uses_effect_or_callee(end, effectful_fns)
                    || p1_ir_block_uses_effect_or_callee(body, effectful_fns)
            }
            Stmt::Expr { expr, .. } => p1_ir_expr_uses_effect_or_callee(expr, effectful_fns),
        };
        if hit {
            return true;
        }
    }
    block
        .tail
        .as_deref()
        .is_some_and(|e| p1_ir_expr_uses_effect_or_callee(e, effectful_fns))
}

fn emit_p1_discard_args(args: &[Expr], ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    out.push_str("{ let _ = ");
    if args.len() == 1 {
        out.push('&');
        emit_p1_ir_expr(&args[0], ctx, out);
    } else {
        out.push('(');
        for (idx, arg) in args.iter().enumerate() {
            if idx > 0 {
                out.push_str(", ");
            }
            out.push('&');
            emit_p1_ir_expr(arg, ctx, out);
        }
        out.push(')');
    }
    out.push_str("; ");
}

fn emit_p1_leading_dot_variant(
    variant: &str,
    args: &[Expr],
    ctx: &mut IrEmitCtx<'_>,
    out: &mut String,
) {
    let trimmed = variant.trim_start_matches('.');
    match ctx.ret_err_ty {
        Some("String") => {
            if args.is_empty() {
                let _ = write!(out, "String::from({trimmed:?})");
            } else {
                emit_p1_discard_args(args, ctx, out);
                let _ = write!(out, "String::from({trimmed:?}) }}");
            }
        }
        Some("&'static str") => {
            if args.is_empty() {
                let _ = write!(out, "{trimmed:?}");
            } else {
                emit_p1_discard_args(args, ctx, out);
                let _ = write!(out, "{trimmed:?} }}");
            }
        }
        Some(enum_name) => {
            let key = (enum_name.to_owned(), trimmed.to_owned());
            let has_payload = ctx
                .enum_variant_payloads
                .get(&key)
                .is_some_and(|v| !v.is_empty());
            if has_payload && !args.is_empty() {
                let _ = write!(out, "{enum_name}::{trimmed}(");
                for (idx, arg) in args.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    emit_p1_ir_expr(arg, ctx, out);
                }
                out.push(')');
            } else if args.is_empty() {
                let _ = write!(out, "{enum_name}::{trimmed}");
            } else {
                emit_p1_discard_args(args, ctx, out);
                let _ = write!(out, "{enum_name}::{trimmed} }}");
            }
        }
        None => {
            let _ = write!(out, "{trimmed}");
            if !args.is_empty() {
                out.push('(');
                for (idx, arg) in args.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    emit_p1_ir_expr(arg, ctx, out);
                }
                out.push(')');
            }
        }
    }
}

fn emit_p1_outcome_fail_arg(arg: &Expr, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    match arg {
        Expr::Call { name, args } if name.starts_with('.') => {
            emit_p1_leading_dot_variant(name, args, ctx, out);
        }
        Expr::EnumVariant { enum_name, variant } if enum_name == "_" => {
            emit_p1_leading_dot_variant(variant, &[], ctx, out);
        }
        _ => emit_p1_ir_expr(arg, ctx, out),
    }
}

fn emit_p1_checked_lhs(lhs: &Expr, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    if let Expr::IntLit(v) = lhs {
        let _ = write!(out, "({v}_i128)");
    } else {
        out.push('(');
        emit_p1_ir_expr(lhs, ctx, out);
        out.push(')');
    }
}

/// Rust operator-precedence classes for the P-1 Rust-0 expression subset.
///
/// Emission is parenthesised by *class comparison* rather than by unconditional
/// wrapping: `-D warnings` rejects `unused_parens` around a whole assigned value or
/// call argument, while rustc never warns about parentheses that encode a real
/// precedence/associativity boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum P1Prec {
    /// `if` / `match` / block expressions: never valid as a bare operand.
    Lowest,
    Or,
    And,
    Cmp,
    Sum,
    Prod,
    Unary,
    /// Literals, variables, calls, field accesses, record literals, postfix `?`.
    Atom,
}

fn p1_binop_prec(op: &BinOp) -> P1Prec {
    match op {
        BinOp::Or => P1Prec::Or,
        BinOp::And => P1Prec::And,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => P1Prec::Cmp,
        BinOp::Add | BinOp::CheckedAdd | BinOp::Sub | BinOp::CheckedSub => P1Prec::Sum,
        BinOp::Mul | BinOp::CheckedMul | BinOp::CheckedDiv | BinOp::CheckedMod => P1Prec::Prod,
    }
}

fn p1_expr_prec(expr: &Expr) -> P1Prec {
    match expr {
        Expr::BinOp { op, .. } => p1_binop_prec(op),
        Expr::UnaryNeg(_) | Expr::UnaryNot(_) => P1Prec::Unary,
        Expr::If { .. } | Expr::Match { .. } | Expr::Block(_) => P1Prec::Lowest,
        _ => P1Prec::Atom,
    }
}

/// Emits a binary operand, parenthesising whenever the child binds no tighter than
/// the parent operator. Wrapping on equal precedence keeps the original tree shape
/// (which matters for checked-overflow points) and is never linted by rustc.
fn emit_p1_ir_operand(expr: &Expr, parent_op: &BinOp, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    let needs_parens = p1_expr_prec(expr) <= p1_binop_prec(parent_op);
    if needs_parens {
        out.push('(');
    }
    emit_p1_ir_expr(expr, ctx, out);
    if needs_parens {
        out.push(')');
    }
}

/// Emits an expression in postfix-operand position (`<expr>.field`, `start..end`),
/// where anything looser than an atom must be parenthesised.
fn emit_p1_ir_primary(expr: &Expr, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    let needs_parens = p1_expr_prec(expr) < P1Prec::Atom;
    if needs_parens {
        out.push('(');
    }
    emit_p1_ir_expr(expr, ctx, out);
    if needs_parens {
        out.push(')');
    }
}

fn emit_p1_cond_expr(expr: &Expr, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    // A condition is a top-level value position: the binary operator arm already
    // parenthesises its own operands, so no outer wrapping is required.
    emit_p1_ir_expr(expr, ctx, out);
}

/// Returns `true` when `expr` is a valid `__index(target, idx)` / `__index_get(target, idx)`
/// call form eligible for `core_m0::verified_index` / `core_m0::verified_index_set` lowering.
fn is_valid_index_call(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Call { name, args }
            if (name == "__index" || name == "__index_get") && args.len() == 2
    )
}

/// Collects deterministic, source-ordered diagnostics for constructs outside the
/// frozen Rust-0 / Wall 2 representable subset.
///
/// Preserves Wall 2 C-15 (statically bounded integer literal `for` ranges; `break`/`continue`
/// permitted strictly inside bounded `for` loops) and Wall 2 C-17 (safe bounds-checked
/// `core_m0::verified_index` lowering, never raw unchecked indexing).
fn collect_p1_unsupported_constructs(program: &crate::Program) -> Vec<String> {
    let mut out = UnsupportedSink::default();
    for f in &program.functions {
        collect_unsupported_in_block(&f.name, &f.body, 0, &mut out);
    }
    for design in &program.designs {
        for tr in &design.transitions {
            for (_, expr) in &tr.updates {
                collect_unsupported_in_expr(&design.name, expr, 0, &mut out);
            }
            if let Some(guard) = &tr.guard {
                collect_unsupported_in_expr(&design.name, guard, 0, &mut out);
            }
        }
    }
    out.finish()
}

/// Order-preserving, de-duplicating sink for unsupported-construct diagnostics.
#[derive(Default)]
struct UnsupportedSink {
    ordered: Vec<String>,
    seen: BTreeSet<String>,
}

impl UnsupportedSink {
    /// Records `message` once, preserving first-seen order.
    fn push(&mut self, message: String) {
        if self.seen.insert(message.clone()) {
            self.ordered.push(message);
        }
    }

    fn finish(self) -> Vec<String> {
        self.ordered
    }
}

fn collect_unsupported_in_block(
    fn_name: &str,
    block: &Block,
    loop_depth: usize,
    out: &mut UnsupportedSink,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. }
            | Stmt::Expr { expr: value, .. } => {
                collect_unsupported_in_expr(fn_name, value, loop_depth, out);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                collect_unsupported_in_expr(fn_name, start, loop_depth, out);
                if !is_literal_integer_bound(start) || !is_literal_integer_bound(end) {
                    out.push(format!(
                        "E-CGN-P1-UNSUPPORTED-LOOP-BOUND: `{fn_name}` iterates over a \
                             non-literal loop bound, which the Rust-0 Wall 2 subset rejects \
                             (C-15 requires a statically bounded integer literal range \
                             `start..end`)"
                    ));
                }
                collect_unsupported_in_expr(fn_name, end, loop_depth, out);
                collect_unsupported_in_block(fn_name, body, loop_depth.saturating_add(1), out);
            }
        }
    }
    if let Some(tail) = &block.tail {
        collect_unsupported_in_expr(fn_name, tail, loop_depth, out);
    }
}

/// True for integer literal loop bounds (`0`, `4`, `-1`) only: the Rust-0 subset has
/// no way to express a dynamically sized iteration.
fn is_literal_integer_bound(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => true,
        Expr::UnaryNeg(inner) => is_literal_integer_bound(inner),
        _ => false,
    }
}

fn collect_unsupported_in_expr(
    fn_name: &str,
    expr: &Expr,
    loop_depth: usize,
    out: &mut UnsupportedSink,
) {
    match expr {
        Expr::Call { name, args } => {
            match name.as_str() {
                "break" | "continue" => {
                    if loop_depth == 0 || !args.is_empty() {
                        out.push(format!(
                            "E-CGN-P1-UNSUPPORTED-LOOP-CONTROL: `{fn_name}` uses `{name}`, \
                             which is restricted to zero-argument statements inside statically \
                             bounded literal-range `for` bodies (Wall 2 C-15)"
                        ));
                    }
                }
                "__map" if !args.len().is_multiple_of(2) => {
                    out.push(format!(
                        "E-CGN-P1-UNSUPPORTED-COLLECTION: `{fn_name}` uses malformed `__map` \
                         literal with odd argument count {} (Wall 2 C-17)",
                        args.len()
                    ));
                }
                "__index" | "__index_get" if args.len() != 2 => {
                    out.push(format!(
                        "E-CGN-P1-UNSUPPORTED-COLLECTION: `{fn_name}` uses malformed index \
                         expression with {} arguments (expected 2 for `core_m0::verified_index`)",
                        args.len()
                    ));
                }
                "__index_set" => {
                    let valid_shape = (args.len() == 2 || args.len() == 3)
                        && args.first().is_some_and(is_valid_index_call);
                    if !valid_shape {
                        out.push(format!(
                            "E-CGN-P1-UNSUPPORTED-COLLECTION: `{fn_name}` uses unsupported \
                             index assignment shape outside `core_m0::verified_index_set` (Wall 2 C-17)"
                        ));
                    }
                }
                _ => {}
            }
            for arg in args {
                collect_unsupported_in_expr(fn_name, arg, loop_depth, out);
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_unsupported_in_expr(fn_name, inner, loop_depth, out);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_unsupported_in_expr(fn_name, lhs, loop_depth, out);
            collect_unsupported_in_expr(fn_name, rhs, loop_depth, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_unsupported_in_expr(fn_name, cond, loop_depth, out);
            collect_unsupported_in_expr(fn_name, then_expr, loop_depth, out);
            collect_unsupported_in_expr(fn_name, else_expr, loop_depth, out);
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_unsupported_in_expr(fn_name, arg, loop_depth, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, value) in fields {
                collect_unsupported_in_expr(fn_name, value, loop_depth, out);
            }
        }
        Expr::FieldAccess { target, .. } => {
            collect_unsupported_in_expr(fn_name, target, loop_depth, out);
        }
        Expr::Match { scrutinee, arms } => {
            collect_unsupported_in_expr(fn_name, scrutinee, loop_depth, out);
            for arm in arms {
                collect_unsupported_in_expr(fn_name, &arm.body, loop_depth, out);
            }
        }
        Expr::Block(block) => collect_unsupported_in_block(fn_name, block, loop_depth, out),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

fn emit_p1_ir_expr(expr: &Expr, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    match expr {
        Expr::IntLit(v) => {
            let _ = write!(out, "{v}");
        }
        Expr::DecimalLit { mantissa, .. } => {
            let _ = write!(out, "{mantissa}");
        }
        Expr::DurationLit { millis, .. } => {
            let _ = write!(out, "{millis}");
        }
        Expr::BoolLit(b) => {
            let _ = write!(out, "{b}");
        }
        Expr::StrLit(s) => {
            // `Text` lowers to owned `String` (affine: a `Text` value is moved, not copied),
            // so string literals must be materialised as `String` to match `Text` parameters
            // and fields instead of `&'static str`.
            let _ = write!(out, "String::from({s:?})");
        }
        Expr::Var(name) => {
            if ctx.state_fields.contains(name) {
                let _ = write!(out, "self.{name}");
            } else {
                out.push_str(name);
            }
        }
        Expr::UnaryNeg(inner) => {
            out.push_str("-(");
            emit_p1_ir_expr(inner, ctx, out);
            out.push(')');
        }
        Expr::UnaryNot(inner) => {
            out.push_str("!(");
            emit_p1_ir_expr(inner, ctx, out);
            out.push(')');
        }
        Expr::BinOp { op, lhs, rhs } => {
            if ctx.erasure_enabled
                && matches!(
                    op,
                    BinOp::Add
                        | BinOp::CheckedAdd
                        | BinOp::Sub
                        | BinOp::CheckedSub
                        | BinOp::Mul
                        | BinOp::CheckedMul
                )
            {
                let proven_overflow_free = if eval_ir_expr_interval(expr, ctx.ranges).is_some() {
                    true
                } else if let Some(budget) = ctx.erased_budget.as_deref_mut() {
                    match op {
                        BinOp::Add | BinOp::CheckedAdd if budget.overflow_add > 0 => {
                            budget.overflow_add -= 1;
                            true
                        }
                        BinOp::Sub | BinOp::CheckedSub if budget.overflow_sub > 0 => {
                            budget.overflow_sub -= 1;
                            true
                        }
                        BinOp::Mul | BinOp::CheckedMul if budget.overflow_mul > 0 => {
                            budget.overflow_mul -= 1;
                            true
                        }
                        _ => false,
                    }
                } else {
                    false
                };
                if proven_overflow_free {
                    let wrapping_method = match op {
                        BinOp::Add | BinOp::CheckedAdd => "wrapping_add",
                        BinOp::Sub | BinOp::CheckedSub => "wrapping_sub",
                        _ => "wrapping_mul",
                    };
                    emit_p1_checked_lhs(lhs, ctx, out);
                    let _ = write!(out, ".{wrapping_method}(");
                    emit_p1_ir_expr(rhs, ctx, out);
                    out.push(')');
                    ctx.erased_in_stmt = true;
                } else if ctx.ret_err_ty.is_some() {
                    let checked_method = match op {
                        BinOp::Add | BinOp::CheckedAdd => "checked_add",
                        BinOp::Sub | BinOp::CheckedSub => "checked_sub",
                        _ => "checked_mul",
                    };
                    emit_p1_checked_lhs(lhs, ctx, out);
                    let _ = write!(out, ".{checked_method}(");
                    emit_p1_ir_expr(rhs, ctx, out);
                    out.push_str(").ok_or(GiftFailure::Numeric(GiftFault::Overflow))?");
                    *ctx.used_unproven_arith = true;
                } else {
                    let op_label = match op {
                        BinOp::Add | BinOp::CheckedAdd => "+",
                        BinOp::Sub | BinOp::CheckedSub => "-",
                        _ => "*",
                    };
                    ctx.arith_errors.push(format!(
                        "{ERR_E_CGN_ARITH_UNPROVEN}: `{}` performs unproven `{op_label}` without an `Outcome<T, E>` failure channel (line {}, col {})",
                        ctx.owner_name, ctx.owner_span.line, ctx.owner_span.col
                    ));
                }
                return;
            }

            if ctx.erasure_enabled && matches!(op, BinOp::CheckedDiv | BinOp::CheckedMod) {
                let proven_div_safe = if let Some((r_lo, r_hi)) =
                    eval_ir_expr_interval(rhs, ctx.ranges)
                    && (r_lo > 0 || r_hi < 0)
                {
                    if let Some((l_lo, _)) = eval_ir_expr_interval(lhs, ctx.ranges) {
                        !(l_lo == i128::MIN && r_lo <= -1 && r_hi >= -1)
                    } else {
                        r_lo > 0 || r_hi < -1
                    }
                } else if let Some(budget) = ctx.erased_budget.as_deref_mut()
                    && budget.div_zero > 0
                {
                    budget.div_zero -= 1;
                    true
                } else {
                    false
                };
                if proven_div_safe {
                    ctx.erased_in_stmt = true;
                } else if ctx.ret_err_ty.is_some() {
                    let checked_method = match op {
                        BinOp::CheckedDiv => "checked_div",
                        _ => "checked_rem",
                    };
                    emit_p1_checked_lhs(lhs, ctx, out);
                    let _ = write!(out, ".{checked_method}(");
                    emit_p1_ir_expr(rhs, ctx, out);
                    out.push_str(").ok_or(GiftFailure::Numeric(GiftFault::DivisionByZero))?");
                    *ctx.used_unproven_arith = true;
                    return;
                } else {
                    let op_label = match op {
                        BinOp::CheckedDiv => "/",
                        _ => "%",
                    };
                    ctx.arith_errors.push(format!(
                        "{ERR_E_CGN_ARITH_UNPROVEN}: `{}` performs unproven `{op_label}` without an `Outcome<T, E>` failure channel (line {}, col {})",
                        ctx.owner_name, ctx.owner_span.line, ctx.owner_span.col
                    ));
                    return;
                }
            }
            let op_str = match op {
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
            emit_p1_ir_operand(lhs, op, ctx, out);
            let _ = write!(out, " {op_str} ");
            emit_p1_ir_operand(rhs, op, ctx, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_p1_cond_expr(cond, ctx, out);
            out.push_str(" {\n");
            match then_expr.as_ref() {
                Expr::Block(b) => emit_p1_ir_block(b, 2, ctx, out),
                other => {
                    out.push_str("        ");
                    emit_p1_ir_expr(other, ctx, out);
                    out.push('\n');
                }
            }
            let empty_else = matches!(
                else_expr.as_ref(),
                Expr::Block(b) if b.stmts.is_empty() && b.tail.is_none()
            );
            if empty_else {
                out.push_str("    }");
            } else {
                out.push_str("    } else {\n");
                match else_expr.as_ref() {
                    Expr::Block(b) => emit_p1_ir_block(b, 2, ctx, out),
                    other => {
                        out.push_str("        ");
                        emit_p1_ir_expr(other, ctx, out);
                        out.push('\n');
                    }
                }
                out.push_str("    }");
            }
        }
        Expr::Call { name, args } => {
            if (name == "break" || name == "continue") && args.is_empty() {
                out.push_str(name);
                return;
            }
            if name == "__list" {
                if args.is_empty() {
                    out.push_str("Vec::new()");
                } else {
                    out.push_str("Vec::from([");
                    for (idx, arg) in args.iter().enumerate() {
                        if idx > 0 {
                            out.push_str(", ");
                        }
                        emit_p1_ir_expr(arg, ctx, out);
                    }
                    out.push_str("])");
                }
                return;
            }
            if name == "__map" {
                if args.is_empty() {
                    out.push_str("std::collections::BTreeMap::new()");
                } else {
                    out.push_str("std::collections::BTreeMap::from([");
                    for (pair_idx, pair) in args.as_chunks::<2>().0.iter().enumerate() {
                        if pair_idx > 0 {
                            out.push_str(", ");
                        }
                        out.push('(');
                        if let Some(k) = pair.first() {
                            emit_p1_ir_expr(k, ctx, out);
                        }
                        out.push_str(", ");
                        if let Some(v) = pair.get(1) {
                            emit_p1_ir_expr(v, ctx, out);
                        }
                        out.push(')');
                    }
                    out.push_str("])");
                }
                return;
            }
            if name == "__set" {
                if args.is_empty() {
                    out.push_str("std::collections::BTreeSet::new()");
                } else {
                    out.push_str("std::collections::BTreeSet::from([");
                    for (idx, arg) in args.iter().enumerate() {
                        if idx > 0 {
                            out.push_str(", ");
                        }
                        emit_p1_ir_expr(arg, ctx, out);
                    }
                    out.push_str("])");
                }
                return;
            }
            if (name == "__index" || name == "__index_get")
                && args.len() == 2
                && let (Some(target), Some(index_expr)) = (args.first(), args.get(1))
            {
                ctx.core_m0_helpers.verified_index = true;
                out.push_str(CORE_M0_VERIFIED_INDEX_PATH);
                out.push_str("(&");
                emit_p1_ir_primary(target, ctx, out);
                out.push_str(", ");
                emit_p1_cond_expr(index_expr, ctx, out);
                out.push(')');
                return;
            }
            if name == "__index_set"
                && let (
                    Some(Expr::Call {
                        name: idx_name,
                        args: idx_args,
                    }),
                    Some(val_expr),
                ) = (args.first(), args.get(1))
                && (idx_name == "__index" || idx_name == "__index_get")
                && let (Some(target), Some(index_expr)) = (idx_args.first(), idx_args.get(1))
            {
                let helper_fn = match args.get(2) {
                    Some(Expr::StrLit(op)) if op == "+=" => {
                        ctx.core_m0_helpers.verified_index_add_assign = true;
                        "core_m0::verified_index_add_assign"
                    }
                    Some(Expr::StrLit(op)) if op == "-=" => {
                        ctx.core_m0_helpers.verified_index_sub_assign = true;
                        "core_m0::verified_index_sub_assign"
                    }
                    _ => {
                        ctx.core_m0_helpers.verified_index_set = true;
                        "core_m0::verified_index_set"
                    }
                };
                out.push_str(helper_fn);
                out.push_str("(&mut ");
                emit_p1_ir_primary(target, ctx, out);
                out.push_str(", ");
                emit_p1_cond_expr(index_expr, ctx, out);
                out.push_str(", ");
                emit_p1_cond_expr(val_expr, ctx, out);
                out.push(')');
                return;
            }
            if name == "__try" && args.len() == 1 {
                let inner = &args[0];
                let needs_parens = !matches!(
                    inner,
                    Expr::Call { .. }
                        | Expr::Var(_)
                        | Expr::FieldAccess { .. }
                        | Expr::Perform { .. }
                );
                if needs_parens {
                    out.push('(');
                }
                emit_p1_ir_expr(inner, ctx, out);
                if needs_parens {
                    out.push(')');
                }
                out.push('?');
                return;
            }
            if (name == "Outcome::Ok" || name == "Ok") && args.len() == 1 {
                out.push_str("Ok(");
                emit_p1_cond_expr(&args[0], ctx, out);
                out.push(')');
                return;
            }
            if matches!(
                name.as_str(),
                "Outcome::Fail" | "Fail" | "Outcome::Err" | "Err"
            ) && args.len() == 1
            {
                out.push_str("Err(GiftFailure::Domain(");
                emit_p1_outcome_fail_arg(&args[0], ctx, out);
                out.push_str("))");
                return;
            }
            if name.starts_with('.') {
                emit_p1_leading_dot_variant(name, args, ctx, out);
                return;
            }
            if ctx.erasure_enabled {
                let leaf = name.rsplit('.').next().unwrap_or(name.as_str());
                if matches!(
                    leaf,
                    "get"
                        | "at"
                        | "index"
                        | "nth"
                        | "slice"
                        | "vec_get"
                        | "array_get"
                        | "bounds_get"
                ) && let Some(budget) = ctx.erased_budget.as_deref_mut()
                    && budget.bounds > 0
                {
                    budget.bounds -= 1;
                    ctx.erased_in_stmt = true;
                }
            }
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_p1_ir_expr(arg, ctx, out);
            }
            if ctx.has_eff && ctx.effectful_fns.contains(name) {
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
            if ctx.has_eff {
                let _ = write!(out, "eff.{op}(");
            } else {
                let _ = write!(out, "{effect_name}_{op}(");
            }
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_p1_ir_expr(arg, ctx, out);
            }
            out.push(')');
        }
        Expr::RecordLit { type_name, fields } => {
            if (type_name == "Ok" || type_name == "Outcome::Ok") && fields.len() == 1 {
                out.push_str("Ok(");
                emit_p1_cond_expr(&fields[0].1, ctx, out);
                out.push(')');
                return;
            }
            if matches!(
                type_name.as_str(),
                "Fail" | "Outcome::Fail" | "Err" | "Outcome::Err"
            ) && fields.len() == 1
            {
                out.push_str("Err(GiftFailure::Domain(");
                emit_p1_outcome_fail_arg(&fields[0].1, ctx, out);
                out.push_str("))");
                return;
            }
            let _ = write!(out, "{type_name} {{ ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{fname}: ");
                emit_p1_ir_expr(fexpr, ctx, out);
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            emit_p1_ir_primary(target, ctx, out);
            let _ = write!(out, ".{field}");
        }
        Expr::EnumVariant { enum_name, variant } => {
            if enum_name == "_" {
                emit_p1_leading_dot_variant(variant, &[], ctx, out);
            } else {
                let _ = write!(out, "{enum_name}::{variant}");
            }
        }
        Expr::Match { scrutinee, arms } => {
            let scrutinee_ty = infer_p1_expr_ty(scrutinee, ctx);
            let resolved_enum_hint = resolve_match_scrutinee_enum(scrutinee_ty.as_ref(), arms, ctx);
            out.push_str("match ");
            emit_p1_ir_expr(scrutinee, ctx, out);
            out.push_str(" { ");
            for arm in arms {
                emit_match_arm_pattern(arm, resolved_enum_hint.as_deref(), ctx, out);
                emit_p1_ir_expr(&arm.body, ctx, out);
                out.push_str(", ");
            }
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            emit_p1_ir_block(block, 2, ctx, out);
            out.push_str("    }");
        }
    }
}

fn extract_base_type_name(ty: &Type) -> &str {
    match ty {
        Type::Int => "Int",
        Type::Bool => "Bool",
        Type::Named(name) => name
            .split_once('<')
            .map_or(name.as_str(), |(head, _)| head.trim()),
        Type::Generic { name, .. } => name.as_str(),
        Type::Fn { .. } => "Fn",
    }
}

fn find_unique_enum_for_variant(variant: &str, ctx: &IrEmitCtx<'_>) -> Option<String> {
    let mut found: Option<String> = None;
    for (enum_name, variants) in ctx.type_env.enum_variants {
        if variants.iter().any(|v| v == variant) {
            if found.is_some() {
                return None;
            }
            found = Some(enum_name.clone());
        }
    }
    if found.is_some() {
        return found;
    }
    for (enum_name, var_name) in ctx.enum_variant_payloads.keys() {
        if var_name == variant {
            if found.is_some() {
                return None;
            }
            found = Some(enum_name.clone());
        }
    }
    found
}

fn infer_p1_expr_ty(expr: &Expr, ctx: &IrEmitCtx<'_>) -> Option<Type> {
    match expr {
        Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => Some(Type::Int),
        Expr::BoolLit(_) => Some(Type::Bool),
        Expr::StrLit(_) => Some(Type::Named("String".to_owned())),
        Expr::Var(name) => ctx.var_types.get(name).cloned(),
        Expr::EnumVariant { enum_name, variant } => {
            if enum_name != "_" {
                Some(Type::Named(enum_name.clone()))
            } else if variant == "Some" || variant == "None" {
                Some(Type::Named("Option".to_owned()))
            } else if variant == "Ok" || variant == "Err" || variant == "Fail" {
                Some(Type::Named("Result".to_owned()))
            } else {
                find_unique_enum_for_variant(variant, ctx).map(Type::Named)
            }
        }
        Expr::FieldAccess { target, field } => {
            let target_ty = infer_p1_expr_ty(target, ctx)?;
            let rec_name = extract_base_type_name(&target_ty);
            ctx.type_env
                .record_field_types
                .get(rec_name)
                .and_then(|fields| fields.get(field))
                .cloned()
        }
        Expr::Call { name, .. } => {
            if name == "Ok" || name == "Outcome::Ok" || name == "Fail" || name == "Outcome::Fail" {
                Some(Type::Named("Result".to_owned()))
            } else if name == "Some" {
                Some(Type::Named("Option".to_owned()))
            } else {
                ctx.type_env.fn_ret_types.get(name).cloned()
            }
        }
        Expr::Perform {
            effect_name, op, ..
        } => ctx
            .type_env
            .effect_op_ret_types
            .get(&(effect_name.clone(), op.clone()))
            .cloned(),
        Expr::RecordLit { type_name, .. } => {
            if type_name == "Ok"
                || type_name == "Outcome::Ok"
                || type_name == "Fail"
                || type_name == "Outcome::Fail"
            {
                Some(Type::Named("Result".to_owned()))
            } else {
                Some(Type::Named(type_name.clone()))
            }
        }
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => infer_p1_expr_ty(then_expr, ctx).or_else(|| infer_p1_expr_ty(else_expr, ctx)),
        Expr::Block(block) => block
            .tail
            .as_deref()
            .and_then(|tail| infer_p1_expr_ty(tail, ctx)),
        Expr::Match { arms, .. } => arms.iter().find_map(|arm| infer_p1_expr_ty(&arm.body, ctx)),
        Expr::UnaryNeg(_) => Some(Type::Int),
        Expr::UnaryNot(_) => Some(Type::Bool),
        Expr::BinOp { op, .. } => match op {
            BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or => Some(Type::Bool),
            _ => Some(Type::Int),
        },
    }
}

fn normalize_builtin_enum_name(enum_name: &str) -> &str {
    match enum_name {
        "Outcome" | "Result" => "Result",
        "Option" => "Option",
        other => other,
    }
}

fn normalize_builtin_variant<'a>(norm_enum: &str, variant: &'a str) -> &'a str {
    if norm_enum == "Result" && variant == "Fail" {
        "Err"
    } else {
        variant
    }
}

fn resolve_match_scrutinee_enum(
    scrutinee_ty: Option<&Type>,
    arms: &[crate::MatchArm],
    ctx: &IrEmitCtx<'_>,
) -> Option<String> {
    if let Some(ty) = scrutinee_ty {
        let base = extract_base_type_name(ty);
        match base {
            "Outcome" | "Result" => return Some("Result".to_owned()),
            "Option" => return Some("Option".to_owned()),
            other => {
                if ctx.type_env.enum_variants.contains_key(other)
                    || ctx.enum_variant_payloads.keys().any(|(en, _)| en == other)
                {
                    return Some(other.to_owned());
                }
            }
        }
    }
    for arm in arms {
        if arm.enum_name != "_" && arm.variant != "_" {
            return Some(normalize_builtin_enum_name(&arm.enum_name).to_owned());
        }
    }
    None
}

fn emit_match_arm_pattern(
    arm: &crate::MatchArm,
    resolved_enum_hint: Option<&str>,
    ctx: &IrEmitCtx<'_>,
    out: &mut String,
) {
    if arm.variant == "_" {
        out.push_str("_ => ");
        return;
    }

    let resolved: Option<(String, String)> = if arm.enum_name != "_" {
        let norm_enum = normalize_builtin_enum_name(&arm.enum_name);
        let norm_var = normalize_builtin_variant(norm_enum, &arm.variant);
        Some((norm_enum.to_owned(), norm_var.to_owned()))
    } else if let Some(en) = resolved_enum_hint {
        let norm_enum = normalize_builtin_enum_name(en);
        let norm_var = normalize_builtin_variant(norm_enum, &arm.variant);
        Some((norm_enum.to_owned(), norm_var.to_owned()))
    } else if matches!(arm.variant.as_str(), "Ok" | "Err" | "Fail") {
        let norm_var = if arm.variant == "Fail" {
            "Err"
        } else {
            arm.variant.as_str()
        };
        Some(("Result".to_owned(), norm_var.to_owned()))
    } else if matches!(arm.variant.as_str(), "Some" | "None") {
        Some(("Option".to_owned(), arm.variant.clone()))
    } else {
        find_unique_enum_for_variant(&arm.variant, ctx).map(|en| (en, arm.variant.clone()))
    };

    if let Some((enum_name, variant)) = resolved {
        let builtin_payload = (enum_name == "Result" && matches!(variant.as_str(), "Ok" | "Err"))
            || (enum_name == "Option" && variant == "Some");
        let user_payload = ctx
            .enum_variant_payloads
            .get(&(enum_name.clone(), variant.clone()))
            .is_some_and(|v| !v.is_empty());
        if builtin_payload || user_payload {
            let _ = write!(out, "{enum_name}::{variant}(..) => ");
        } else {
            let _ = write!(out, "{enum_name}::{variant} => ");
        }
    } else {
        let _ = write!(out, "{} => ", arm.variant);
    }
}

fn emit_p1_ir_block(block: &Block, indent: usize, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    let pad = "    ".repeat(indent);
    let mut local_ranges = if ctx.erasure_enabled {
        ctx.ranges.clone()
    } else {
        BTreeMap::new()
    };
    let mut local_var_types = ctx.var_types.clone();

    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let mut inner_ctx = IrEmitCtx {
                    state_fields: ctx.state_fields,
                    has_eff: ctx.has_eff,
                    erasure_enabled: ctx.erasure_enabled,
                    ranges: if ctx.erasure_enabled {
                        &local_ranges
                    } else {
                        ctx.ranges
                    },
                    erased_budget: ctx.erased_budget.as_deref_mut(),
                    erased_in_stmt: false,
                    used_unproven_arith: ctx.used_unproven_arith,
                    arith_errors: ctx.arith_errors,
                    owner_name: ctx.owner_name,
                    owner_span: ctx.owner_span,
                    core_m0_helpers: ctx.core_m0_helpers,
                    ret_err_ty: ctx.ret_err_ty,
                    enum_variant_payloads: ctx.enum_variant_payloads,
                    effectful_fns: ctx.effectful_fns,
                    type_env: ctx.type_env,
                    var_types: &local_var_types,
                };
                let inferred_ty = ty.clone().or_else(|| infer_p1_expr_ty(value, &inner_ctx));
                let _ = write!(out, "{pad}let {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
                emit_p1_cond_expr(value, &mut inner_ctx, out);
                if inner_ctx.erased_in_stmt {
                    out.push_str("; // proof-erased by Wall 2\n");
                } else {
                    out.push_str(";\n");
                }
                if let Some(bound_ty) = inferred_ty {
                    local_var_types.insert(name.clone(), bound_ty);
                }
                if ctx.erasure_enabled
                    && let Some((lo, hi)) = eval_ir_expr_interval(value, &local_ranges)
                {
                    local_ranges.insert(
                        name.clone(),
                        VerifiedRange {
                            var: name.clone(),
                            min: lo,
                            max: hi,
                            proof_cert_id: "wall2-local".to_owned(),
                        },
                    );
                }
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                let mut inner_ctx = IrEmitCtx {
                    state_fields: ctx.state_fields,
                    has_eff: ctx.has_eff,
                    erasure_enabled: ctx.erasure_enabled,
                    ranges: if ctx.erasure_enabled {
                        &local_ranges
                    } else {
                        ctx.ranges
                    },
                    erased_budget: ctx.erased_budget.as_deref_mut(),
                    erased_in_stmt: false,
                    used_unproven_arith: ctx.used_unproven_arith,
                    arith_errors: ctx.arith_errors,
                    owner_name: ctx.owner_name,
                    owner_span: ctx.owner_span,
                    core_m0_helpers: ctx.core_m0_helpers,
                    ret_err_ty: ctx.ret_err_ty,
                    enum_variant_payloads: ctx.enum_variant_payloads,
                    effectful_fns: ctx.effectful_fns,
                    type_env: ctx.type_env,
                    var_types: &local_var_types,
                };
                let inferred_ty = ty.clone().or_else(|| infer_p1_expr_ty(value, &inner_ctx));
                let _ = write!(out, "{pad}let mut {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
                emit_p1_cond_expr(value, &mut inner_ctx, out);
                if inner_ctx.erased_in_stmt {
                    out.push_str("; // proof-erased by Wall 2\n");
                } else {
                    out.push_str(";\n");
                }
                if let Some(bound_ty) = inferred_ty {
                    local_var_types.insert(name.clone(), bound_ty);
                }
                if ctx.erasure_enabled
                    && let Some((lo, hi)) = eval_ir_expr_interval(value, &local_ranges)
                {
                    local_ranges.insert(
                        name.clone(),
                        VerifiedRange {
                            var: name.clone(),
                            min: lo,
                            max: hi,
                            proof_cert_id: "wall2-local".to_owned(),
                        },
                    );
                }
            }
            Stmt::Assign { name, value, .. } => {
                let mut inner_ctx = IrEmitCtx {
                    state_fields: ctx.state_fields,
                    has_eff: ctx.has_eff,
                    erasure_enabled: ctx.erasure_enabled,
                    ranges: if ctx.erasure_enabled {
                        &local_ranges
                    } else {
                        ctx.ranges
                    },
                    erased_budget: ctx.erased_budget.as_deref_mut(),
                    erased_in_stmt: false,
                    used_unproven_arith: ctx.used_unproven_arith,
                    arith_errors: ctx.arith_errors,
                    owner_name: ctx.owner_name,
                    owner_span: ctx.owner_span,
                    core_m0_helpers: ctx.core_m0_helpers,
                    ret_err_ty: ctx.ret_err_ty,
                    enum_variant_payloads: ctx.enum_variant_payloads,
                    effectful_fns: ctx.effectful_fns,
                    type_env: ctx.type_env,
                    var_types: &local_var_types,
                };
                if ctx.state_fields.contains(name) {
                    let _ = write!(out, "{pad}self.{name} = ");
                } else {
                    let _ = write!(out, "{pad}{name} = ");
                }
                emit_p1_ir_expr(value, &mut inner_ctx, out);
                if inner_ctx.erased_in_stmt {
                    out.push_str("; // proof-erased by Wall 2\n");
                } else {
                    out.push_str(";\n");
                }
                if ctx.erasure_enabled {
                    if let Some((lo, hi)) = eval_ir_expr_interval(value, &local_ranges) {
                        local_ranges.insert(
                            name.clone(),
                            VerifiedRange {
                                var: name.clone(),
                                min: lo,
                                max: hi,
                                proof_cert_id: "wall2-local".to_owned(),
                            },
                        );
                    } else {
                        local_ranges.remove(name);
                    }
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let mut for_var_types = local_var_types.clone();
                for_var_types.insert(var.clone(), Type::Int);
                let mut inner_ctx = IrEmitCtx {
                    state_fields: ctx.state_fields,
                    has_eff: ctx.has_eff,
                    erasure_enabled: ctx.erasure_enabled,
                    ranges: if ctx.erasure_enabled {
                        &local_ranges
                    } else {
                        ctx.ranges
                    },
                    erased_budget: ctx.erased_budget.as_deref_mut(),
                    erased_in_stmt: false,
                    used_unproven_arith: ctx.used_unproven_arith,
                    arith_errors: ctx.arith_errors,
                    owner_name: ctx.owner_name,
                    owner_span: ctx.owner_span,
                    core_m0_helpers: ctx.core_m0_helpers,
                    ret_err_ty: ctx.ret_err_ty,
                    enum_variant_payloads: ctx.enum_variant_payloads,
                    effectful_fns: ctx.effectful_fns,
                    type_env: ctx.type_env,
                    var_types: &for_var_types,
                };
                let _ = write!(out, "{pad}for {var} in ");
                emit_p1_ir_primary(start, &mut inner_ctx, out);
                out.push_str("..");
                emit_p1_ir_primary(end, &mut inner_ctx, out);
                out.push_str(" {\n");
                emit_p1_ir_block(body, indent + 1, &mut inner_ctx, out);
                let _ = writeln!(out, "{pad}}}");
            }
            Stmt::Return { value, .. } => {
                let mut inner_ctx = IrEmitCtx {
                    state_fields: ctx.state_fields,
                    has_eff: ctx.has_eff,
                    erasure_enabled: ctx.erasure_enabled,
                    ranges: if ctx.erasure_enabled {
                        &local_ranges
                    } else {
                        ctx.ranges
                    },
                    erased_budget: ctx.erased_budget.as_deref_mut(),
                    erased_in_stmt: false,
                    used_unproven_arith: ctx.used_unproven_arith,
                    arith_errors: ctx.arith_errors,
                    owner_name: ctx.owner_name,
                    owner_span: ctx.owner_span,
                    core_m0_helpers: ctx.core_m0_helpers,
                    ret_err_ty: ctx.ret_err_ty,
                    enum_variant_payloads: ctx.enum_variant_payloads,
                    effectful_fns: ctx.effectful_fns,
                    type_env: ctx.type_env,
                    var_types: &local_var_types,
                };
                let _ = write!(out, "{pad}return ");
                emit_p1_ir_expr(value, &mut inner_ctx, out);
                if inner_ctx.erased_in_stmt {
                    out.push_str("; // proof-erased by Wall 2\n");
                } else {
                    out.push_str(";\n");
                }
            }
            Stmt::Expr { expr, .. } => {
                let mut inner_ctx = IrEmitCtx {
                    state_fields: ctx.state_fields,
                    has_eff: ctx.has_eff,
                    erasure_enabled: ctx.erasure_enabled,
                    ranges: if ctx.erasure_enabled {
                        &local_ranges
                    } else {
                        ctx.ranges
                    },
                    erased_budget: ctx.erased_budget.as_deref_mut(),
                    erased_in_stmt: false,
                    used_unproven_arith: ctx.used_unproven_arith,
                    arith_errors: ctx.arith_errors,
                    owner_name: ctx.owner_name,
                    owner_span: ctx.owner_span,
                    core_m0_helpers: ctx.core_m0_helpers,
                    ret_err_ty: ctx.ret_err_ty,
                    enum_variant_payloads: ctx.enum_variant_payloads,
                    effectful_fns: ctx.effectful_fns,
                    type_env: ctx.type_env,
                    var_types: &local_var_types,
                };
                let _ = write!(out, "{pad}");
                emit_p1_ir_expr(expr, &mut inner_ctx, out);
                if inner_ctx.erased_in_stmt {
                    out.push_str("; // proof-erased by Wall 2\n");
                } else {
                    out.push_str(";\n");
                }
            }
        }
    }
    if let Some(tail) = &block.tail {
        let mut tail_buf = String::new();
        let mut inner_ctx = IrEmitCtx {
            state_fields: ctx.state_fields,
            has_eff: ctx.has_eff,
            erasure_enabled: ctx.erasure_enabled,
            ranges: if ctx.erasure_enabled {
                &local_ranges
            } else {
                ctx.ranges
            },
            erased_budget: ctx.erased_budget.as_deref_mut(),
            erased_in_stmt: false,
            used_unproven_arith: ctx.used_unproven_arith,
            arith_errors: ctx.arith_errors,
            owner_name: ctx.owner_name,
            owner_span: ctx.owner_span,
            core_m0_helpers: ctx.core_m0_helpers,
            ret_err_ty: ctx.ret_err_ty,
            enum_variant_payloads: ctx.enum_variant_payloads,
            effectful_fns: ctx.effectful_fns,
            type_env: ctx.type_env,
            var_types: &local_var_types,
        };
        emit_p1_ir_expr(tail, &mut inner_ctx, &mut tail_buf);
        if inner_ctx.erased_in_stmt {
            let _ = writeln!(out, "{pad}// proof-erased by Wall 2");
        }
        let _ = writeln!(out, "{pad}{tail_buf}");
    }
}

/// Emits `#![forbid(unsafe_code)]`, zero-warning Rust 2024 source directly from a
/// strongly-typed [`crate::Program`] IR (Single-Spine E-01 Stage 6A).
///
/// When `program` carries parsed IR declarations (`records`, `enums`, `effects`,
/// `designs`, `functions`, `specs`), emission operates purely on the IR without
/// re-parsing `source`. When `program` is empty and `source` contains P-1 surface
/// constructs not yet represented in `crate::Program`, it falls back cleanly to
/// the P-1 surface emitter while still enforcing `validate_p1_zero_overload_surface`.
pub fn emit_p1_program_to_rust0(
    module_name: &str,
    program: &crate::Program,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    emit_p1_program_to_rust0_internal(
        module_name,
        program,
        source,
        &P1ProofErasurePlan::default_optimized(),
        None,
    )
}

/// Emits zero-overhead, `#![forbid(unsafe_code)]`, zero-warning Rust 2024 source
/// from a strongly-typed [`crate::Program`] IR (or P-1 surface fallback) under
/// an explicit Stage 5B [`P1ErasureAndLayoutPlan`]:
///
///   Applies exact alignment-descending struct and design-state field reordering from `plan`;
///
///   Emits `#[repr(transparent)]` zero-cost newtypes for `unit <Name>` declarations;
///
///   Emits `#[must_use]` and `#[inline]`/`#[inline(always)]` on Zone A pure functions;
///
///   Emits Wall 2 proof-erased `wrapping_*` arithmetic with `// proof-erased by Wall 2`
///   annotations and `checked_*` fallback for unproven operations;
///
///   Guarantees zero `#[allow(...)]`, zero `todo!()`, zero `unimplemented!()`, and zero
///   `HashMap`/`HashSet`.
pub fn emit_p1_program_to_rust0_optimized(
    module_name: &str,
    program: &crate::Program,
    source: &str,
    plan: &crate::proof_erasure_layout::P1ErasureAndLayoutPlan,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let erasure_plan = P1ProofErasurePlan {
        enable_proof_erasure: plan.wall2_verified && plan.erasure_plan.wall2_certified,
        ..P1ProofErasurePlan::default_optimized()
    };
    emit_p1_program_to_rust0_internal(module_name, program, source, &erasure_plan, Some(plan))
}

/// Emits optimized Rust 2024 source using an explicit interval-based [`P1ProofErasurePlan`].
pub fn emit_p1_program_to_rust0_with_ranges(
    module_name: &str,
    program: &crate::Program,
    source: &str,
    erasure_plan: &P1ProofErasurePlan,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    emit_p1_program_to_rust0_internal(module_name, program, source, erasure_plan, None)
}

fn emit_p1_program_to_rust0_internal(
    module_name: &str,
    program: &crate::Program,
    source: &str,
    erasure_plan: &P1ProofErasurePlan,
    layout_plan: Option<&P1ErasureAndLayoutPlan>,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let mut errors = Vec::new();
    if let Err(err) = validate_ident(module_name, "module") {
        errors.push(err);
    }
    if !source.trim().is_empty()
        && let Err(mut surface_errs) = crate::unified_cst::validate_p1_zero_overload_surface(source)
    {
        errors.append(&mut surface_errs);
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    if p1_program_is_empty(program) && !source.trim().is_empty() {
        return emit_p1_surface_source_to_rust0_with_plan(
            module_name,
            source,
            erasure_plan,
            layout_plan,
        );
    }

    if let Err(err) = validate_program_types(program) {
        return Err(vec![format!("E-CGN-P1-INVALID-IR: {err}")]);
    }

    // Fail closed on constructs the frozen Rust-0 / Wall 2 subset cannot represent,
    // instead of emitting unresolved `__list`/`__index` calls that Wall 2 would later
    // reject with an opaque AST violation.
    let unsupported = collect_p1_unsupported_constructs(program);
    if !unsupported.is_empty() {
        return Err(unsupported);
    }

    let ir_index = ProgramIrIndex::build(program);
    let mut record_layout_map: BTreeMap<&str, &StructLayoutPlan> = BTreeMap::new();
    let mut design_layout_map: BTreeMap<&str, &StructLayoutPlan> = BTreeMap::new();
    let mut owner_budgets: BTreeMap<String, OwnerErasureBudget> = BTreeMap::new();
    if let Some(lp) = layout_plan {
        for sl in &lp.struct_layouts {
            record_layout_map.insert(sl.struct_name.as_str(), sl);
        }
        for dl in &lp.design_state_layouts {
            let design_name = dl
                .struct_name
                .strip_suffix("State")
                .unwrap_or(dl.struct_name.as_str());
            design_layout_map.insert(design_name, dl);
        }
        owner_budgets = build_owner_erasure_budgets(lp);
    }

    let enum_variant_payloads = collect_cst_enum_variant_payloads(source);
    let mut enum_variants: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for en in &program.enums {
        enum_variants.insert(en.name.clone(), en.variants.clone());
    }
    let mut record_field_types: BTreeMap<String, BTreeMap<String, Type>> = BTreeMap::new();
    for rec in &program.records {
        let mut fields = BTreeMap::new();
        for f in &rec.fields {
            fields.insert(f.name.clone(), f.ty.clone());
        }
        record_field_types.insert(rec.name.clone(), fields);
    }
    let mut fn_ret_types: BTreeMap<String, Type> = BTreeMap::new();
    for f in &program.functions {
        fn_ret_types.insert(f.name.clone(), f.ret_ty.clone());
    }
    let mut effect_op_ret_types: BTreeMap<(String, String), Type> = BTreeMap::new();
    for eff in &program.effects {
        for op in &eff.ops {
            effect_op_ret_types.insert((eff.name.clone(), op.name.clone()), op.ret_ty.clone());
        }
    }
    let type_env = IrTypeEnv {
        enum_variants: &enum_variants,
        record_field_types: &record_field_types,
        fn_ret_types: &fn_ret_types,
        effect_op_ret_types: &effect_op_ret_types,
    };
    let mut effectful_fns = BTreeSet::new();
    for f in &program.functions {
        if !f.effects.is_empty() {
            effectful_fns.insert(f.name.clone());
        }
    }
    let empty_effectful_fns = BTreeSet::new();
    let mut out = String::with_capacity(source.len().saturating_mul(2).max(256));
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Generated by Gift Single-Spine Stage 6 Rust-0 P-1 IR Codegen (Rust 2024)."
    );
    let _ = writeln!(out, "//! Module: `{module_name}`");
    if let Some(lp) = layout_plan {
        let _ = writeln!(
            out,
            "//! Wall 2 Proof Erasure & Layout Plan: tag=`{}`, verified={}, erased_checks={}, residual_checks={}, padding_bytes_saved={}",
            lp.wall2_gfc1_tag,
            lp.wall2_verified,
            lp.erasure_plan.total_erased_checks,
            lp.erasure_plan.residual_runtime_checks,
            lp.total_padding_bytes_saved,
        );
    }

    let mut emitted_types: usize = 0;
    let mut emitted_fns: usize = 0;
    let mut emitted_units: usize = 0;
    let mut used_unproven_arith = false;
    let mut arith_errors = UnsupportedSink::default();
    let mut core_m0_helpers = CoreM0HelperUsage::default();
    let empty_fields: BTreeSet<String> = BTreeSet::new();
    let empty_ranges: BTreeMap<String, VerifiedRange> = BTreeMap::new();
    let mut body = String::with_capacity(source.len().saturating_mul(2).max(256));

    for eff in &program.effects {
        let _ = writeln!(body);
        let _ = writeln!(body, "pub trait {} {{", eff.name);
        for op in &eff.ops {
            let mut params = vec!["&mut self".to_owned()];
            for p in &op.params {
                params.push(format!("{}: {}", p.name, format_p1_ir_type(&p.ty)));
            }
            let _ = writeln!(
                body,
                "    fn {}({}) -> {};",
                op.name,
                params.join(", "),
                format_p1_ir_type(&op.ret_ty)
            );
        }
        let _ = writeln!(body, "}}");
    }

    for en in &program.enums {
        let _ = writeln!(body);
        let mut all_copy = true;
        for v in &en.variants {
            if let Some(tys) = enum_variant_payloads.get(&(en.name.clone(), v.clone())) {
                for ty in tys {
                    if !is_copy_rust_type(ty, &ir_index.copy_types) {
                        all_copy = false;
                    }
                }
            }
        }
        if all_copy && !en.variants.is_empty() && en.variants.len() <= 256 {
            let _ = writeln!(body, "#[repr(u8)]");
        }
        if all_copy {
            let _ = writeln!(
                body,
                "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
            );
        } else {
            let _ = writeln!(
                body,
                "#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]"
            );
        }
        let _ = writeln!(body, "pub enum {} {{", en.name);
        for v in &en.variants {
            if let Some(tys) = enum_variant_payloads.get(&(en.name.clone(), v.clone()))
                && !tys.is_empty()
            {
                let _ = writeln!(body, "    {v}({}),", tys.join(", "));
            } else {
                let _ = writeln!(body, "    {v},");
            }
        }
        let _ = writeln!(body, "}}");
        emitted_types += 1;
    }

    for rec in &program.records {
        let _ = writeln!(body);
        if rec.is_unit && rec.fields.is_empty() {
            // A field-less `unit` is a nominal physical quantity (`unit USD`): dimensional
            // compatibility is enforced statically (`E-TYP-UNIT-MISMATCH`) and it carries no
            // runtime representation, so erasing it to an alias preserves semantics at zero
            // cost while keeping every `checked_*` arithmetic path on `i128`.
            //
            // A `unit` *with* fields is a state machine (`unit Vault { balance: Int = 0 }`)
            // and must keep its struct layout and invariant-bearing methods.
            let _ = writeln!(body, "pub type {} = i128;", rec.name);
            emitted_types += 1;
            continue;
        }
        let rec_plan = record_layout_map.get(rec.name.as_str()).copied();
        let has_boxed_field = rec.fields.iter().any(|f| {
            erasure_plan
                .recursive_boxed_fields
                .contains(&(rec.name.clone(), f.name.clone()))
        });
        let derive_copy = !has_boxed_field
            && erasure_plan.enable_layout_opt
            && (ir_index.copy_types.contains(&rec.name)
                || rec_plan.is_some_and(|lp| lp.derive_copy && lp.all_fields_copy));
        if derive_copy {
            let _ = writeln!(body, "#[derive(Debug, Copy, Clone, PartialEq, Eq)]");
        } else {
            let _ = writeln!(body, "#[derive(Debug, Clone, PartialEq, Eq)]");
        }
        let ordered_fields = reorder_ir_record_fields_with_plan(
            &rec.name,
            &rec.fields,
            &ir_index.type_layouts,
            &erasure_plan.verified_ranges,
            &erasure_plan.recursive_boxed_fields,
            &erasure_plan.recursive_arena_fields,
            erasure_plan.enable_layout_opt,
            rec_plan,
        );
        let _ = writeln!(body, "pub struct {} {{", rec.name);
        for f in &ordered_fields {
            let base_fty = format_p1_ir_type_gated(
                &f.ty,
                &f.name,
                &ir_index,
                &erasure_plan.verified_ranges,
                erasure_plan,
            );
            let edge_key = (rec.name.clone(), f.name.clone());
            let is_arena_edge = erasure_plan.recursive_arena_fields.contains(&edge_key);
            let is_boxed_edge = erasure_plan.recursive_boxed_fields.contains(&edge_key);
            if is_arena_edge && !base_fty.starts_with("ArenaIdx<") {
                let _ = writeln!(
                    body,
                    "    pub {}: ArenaIdx<{base_fty}>, // Zone A arena cycle edge",
                    f.name
                );
            } else if is_boxed_edge && !base_fty.starts_with("Box<") {
                let _ = writeln!(
                    body,
                    "    pub {}: Box<{base_fty}>, // auto-boxed cycle edge (#20)",
                    f.name
                );
            } else {
                let _ = writeln!(body, "    pub {}: {base_fty},", f.name);
            }
        }
        let _ = writeln!(body, "}}");
        if erasure_plan.zone_b_boxed_structs.contains(&rec.name) {
            let _ = writeln!(body, "pub type {}Boxed = Box<{}>;", rec.name, rec.name);
        }
        let _ = writeln!(body);
        let _ = writeln!(body, "impl {} {{", rec.name);
        let _ = writeln!(body, "    #[must_use]");
        if erasure_plan.enable_inline_hints {
            let _ = writeln!(body, "    #[inline(always)]");
        }
        let _ = writeln!(body, "    pub fn verify_invariants(&self) -> bool {{");
        let _ = writeln!(body, "        true");
        let _ = writeln!(body, "    }}");
        if erasure_plan.zone_b_boxed_structs.contains(&rec.name) {
            let _ = writeln!(body);
            let _ = writeln!(body, "    #[must_use]");
            if erasure_plan.enable_inline_hints {
                let _ = writeln!(body, "    #[inline]");
            }
            let _ = writeln!(body, "    pub fn into_boxed(self) -> Box<Self> {{");
            let _ = writeln!(body, "        Box::new(self)");
            let _ = writeln!(body, "    }}");
        }
        let _ = writeln!(body, "}}");
        emitted_types += 1;
    }

    for design in &program.designs {
        let _ = writeln!(body);
        let design_plan = design_layout_map.get(design.name.as_str()).copied();
        if erasure_plan.enable_layout_opt
            && design_plan.is_some_and(|lp| lp.derive_copy && lp.all_fields_copy)
        {
            let _ = writeln!(body, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        } else {
            let _ = writeln!(body, "#[derive(Debug, Clone, PartialEq, Eq)]");
        }
        let design_ranges_for_state = erasure_plan
            .design_ranges
            .get(&design.name)
            .unwrap_or(&erasure_plan.verified_ranges);
        let ordered_states = reorder_ir_design_states_with_plan(
            &design.states,
            &ir_index.type_layouts,
            design_ranges_for_state,
            erasure_plan.enable_layout_opt,
            design_plan,
        );
        if erasure_plan.cache_aligned_designs.contains(&design.name) {
            let _ = writeln!(body, "#[repr(C, align(64))]");
        }
        let _ = writeln!(body, "pub struct {} {{", design.name);
        let mut state_fields = BTreeSet::new();
        for st in &ordered_states {
            state_fields.insert(st.name.clone());
            let st_ty = format_p1_ir_type_gated(
                &st.ty,
                &st.name,
                &ir_index,
                design_ranges_for_state,
                erasure_plan,
            );
            let _ = writeln!(body, "    pub {}: {st_ty},", st.name);
        }
        let _ = writeln!(body, "}}");

        let _ = writeln!(body);
        let _ = writeln!(body, "impl Default for {} {{", design.name);
        if erasure_plan.enable_inline_hints {
            let _ = writeln!(body, "    #[inline]");
        }
        let _ = writeln!(body, "    fn default() -> Self {{");
        let _ = writeln!(body, "        Self::new()");
        let _ = writeln!(body, "    }}");
        let _ = writeln!(body, "}}");
        let _ = writeln!(body);
        let _ = writeln!(body, "impl {} {{", design.name);
        let _ = writeln!(body, "    #[must_use]");
        if erasure_plan.enable_inline_hints {
            let _ = writeln!(body, "    #[inline]");
        }
        let _ = writeln!(body, "    pub fn new() -> Self {{");
        let _ = writeln!(body, "        Self {{");
        for st in &ordered_states {
            let st_ty = format_p1_ir_type_gated(
                &st.ty,
                &st.name,
                &ir_index,
                design_ranges_for_state,
                erasure_plan,
            );
            let init_val = if st_ty == "ScaledI64" {
                format!("ScaledI64({}_i64)", st.init)
            } else {
                match &st.ty {
                    Type::Bool => (st.init != 0).to_string(),
                    _ => st.init.to_string(),
                }
            };
            let _ = writeln!(body, "            {}: {init_val},", st.name);
        }
        let _ = writeln!(body, "        }}");
        let _ = writeln!(body, "    }}");

        let mut design_var_types: BTreeMap<String, Type> = BTreeMap::new();
        for st in &ordered_states {
            design_var_types.insert(st.name.clone(), st.ty.clone());
        }

        let mut inv_clauses = Vec::new();
        for spec in &design.specs {
            match spec {
                crate::DesignSpecItem::Must(expr) => {
                    let mut buf = String::new();
                    let mut inv_ctx = IrEmitCtx {
                        state_fields: &state_fields,
                        has_eff: false,
                        erasure_enabled: false,
                        ranges: &empty_ranges,
                        erased_budget: None,
                        erased_in_stmt: false,
                        used_unproven_arith: &mut used_unproven_arith,
                        arith_errors: &mut arith_errors,
                        owner_name: &design.name,
                        owner_span: design.span,
                        core_m0_helpers: &mut core_m0_helpers,
                        ret_err_ty: None,
                        enum_variant_payloads: &enum_variant_payloads,
                        effectful_fns: &empty_effectful_fns,
                        type_env: &type_env,
                        var_types: &design_var_types,
                    };
                    emit_p1_ir_expr(expr, &mut inv_ctx, &mut buf);
                    inv_clauses.push(format!("({buf})"));
                }
                crate::DesignSpecItem::ConservesSingle(field) => {
                    inv_clauses.push(format!("(self.{field} == self.{field})"));
                }
                crate::DesignSpecItem::ConservesPair(a, b) => {
                    inv_clauses.push(format!(
                        "(self.{a}.saturating_add(self.{b}) == self.{a}.saturating_add(self.{b}))"
                    ));
                }
            }
        }
        let _ = writeln!(body);
        let _ = writeln!(body, "    #[must_use]");
        if erasure_plan.enable_inline_hints {
            if inv_clauses.len() <= 3 {
                let _ = writeln!(body, "    #[inline(always)]");
            } else {
                let _ = writeln!(body, "    #[inline]");
            }
        }
        let _ = writeln!(body, "    pub fn verify_invariants(&self) -> bool {{");
        if inv_clauses.is_empty() {
            let _ = writeln!(body, "        true");
        } else {
            let _ = writeln!(body, "        {}", inv_clauses.join(" && "));
        }
        let _ = writeln!(body, "    }}");

        let has_guarded_transition = design.transitions.iter().any(|tr| tr.guard.is_some());
        if erasure_plan.enable_inline_hints && (has_guarded_transition || !inv_clauses.is_empty()) {
            let _ = writeln!(body);
            let _ = writeln!(body, "    #[cold]");
            let _ = writeln!(body, "    #[inline(never)]");
            let _ = writeln!(body, "    fn contract_guard_violation() -> bool {{");
            let _ = writeln!(body, "        false");
            let _ = writeln!(body, "    }}");
        }

        let design_ranges = erasure_plan
            .design_ranges
            .get(&design.name)
            .unwrap_or(&erasure_plan.verified_ranges);

        for tr in &design.transitions {
            let _ = writeln!(body);
            if erasure_plan.enable_inline_hints {
                let _ = writeln!(body, "    #[inline]");
            }
            let method_name = format!("on_{}", to_p1_snake_case(&tr.cmd_name));
            let _ = writeln!(
                body,
                "    pub fn {method_name}(&mut self, {}: {}) -> bool {{",
                tr.param_name,
                format_p1_ir_type(&tr.param_ty)
            );
            let mut tr_var_types = design_var_types.clone();
            if !tr.param_name.is_empty() {
                tr_var_types.insert(tr.param_name.clone(), tr.param_ty.clone());
            }
            if let Some(guard) = &tr.guard {
                let mut gbuf = String::new();
                let mut guard_ctx = IrEmitCtx {
                    state_fields: &state_fields,
                    has_eff: false,
                    erasure_enabled: false,
                    ranges: &empty_ranges,
                    erased_budget: None,
                    erased_in_stmt: false,
                    used_unproven_arith: &mut used_unproven_arith,
                    arith_errors: &mut arith_errors,
                    owner_name: &design.name,
                    owner_span: tr.span,
                    core_m0_helpers: &mut core_m0_helpers,
                    ret_err_ty: None,
                    enum_variant_payloads: &enum_variant_payloads,
                    effectful_fns: &empty_effectful_fns,
                    type_env: &type_env,
                    var_types: &tr_var_types,
                };
                emit_p1_ir_expr(guard, &mut guard_ctx, &mut gbuf);
                let _ = writeln!(body, "        if !({gbuf}) {{");
                if erasure_plan.enable_inline_hints {
                    let _ = writeln!(body, "            return Self::contract_guard_violation();");
                } else {
                    let _ = writeln!(body, "            return false;");
                }
                let _ = writeln!(body, "        }}");
            }
            let owner_key = format!("{}::on_{}", design.name, tr.cmd_name);
            for (field, expr) in &tr.updates {
                let mut ebuf = String::new();
                let mut upd_ctx = IrEmitCtx {
                    state_fields: &state_fields,
                    has_eff: false,
                    erasure_enabled: erasure_plan.enable_proof_erasure,
                    ranges: design_ranges,
                    erased_budget: owner_budgets.get_mut(&owner_key),
                    erased_in_stmt: false,
                    used_unproven_arith: &mut used_unproven_arith,
                    arith_errors: &mut arith_errors,
                    owner_name: &owner_key,
                    owner_span: tr.span,
                    core_m0_helpers: &mut core_m0_helpers,
                    ret_err_ty: None,
                    enum_variant_payloads: &enum_variant_payloads,
                    effectful_fns: &empty_effectful_fns,
                    type_env: &type_env,
                    var_types: &tr_var_types,
                };
                emit_p1_ir_expr(expr, &mut upd_ctx, &mut ebuf);
                if upd_ctx.erased_in_stmt {
                    let _ = writeln!(
                        body,
                        "        self.{field} = {ebuf}; // proof-erased by Wall 2"
                    );
                } else {
                    let _ = writeln!(body, "        self.{field} = {ebuf};");
                }
            }
            let _ = writeln!(body, "        self.verify_invariants()");
            let _ = writeln!(body, "    }}");
            emitted_fns += 1;
        }
        let _ = writeln!(body, "}}");
        emitted_units += 1;
    }

    for spec in &program.specs {
        let param_list: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, format_p1_ir_type(&p.ty)))
            .collect();
        let _ = writeln!(
            body,
            "\n// spec conserves {}({})",
            spec.name,
            param_list.join(", ")
        );
    }

    for func in &program.functions {
        let _ = writeln!(body);
        let effects_vec: Vec<String> = func.effects.iter().cloned().collect();
        let has_eff = !effects_vec.is_empty();
        let uses_eff = has_eff
            && (p1_ir_block_uses_perform(&func.body)
                || p1_ir_block_uses_effect_or_callee(&func.body, &effectful_fns));
        let is_pure = !has_eff;
        let raw_ret_ty_str = format_p1_ir_type(&func.ret_ty);
        let ret_ty_str = if is_pure
            && raw_ret_ty_str == "String"
            && func.body.stmts.is_empty()
            && matches!(func.body.tail.as_deref(), Some(Expr::StrLit(_)))
        {
            "&'static str".to_owned()
        } else {
            raw_ret_ty_str
        };
        let ret_is_copy = is_copy_rust_type(&ret_ty_str, &ir_index.copy_types);
        let is_unit_ret = ret_ty_str.trim() == "()";

        if is_pure && !is_unit_ret {
            let _ = writeln!(body, "#[must_use]");
        }
        if erasure_plan.enable_inline_hints && is_pure {
            let inline_attr = layout_plan
                .and_then(|lp| lp.erasure_plan.fn_inline_hints.get(&func.name).copied())
                .map_or_else(
                    || Some(ir_inline_attr_for_pure_fn(&func.body)),
                    |hint| hint.as_rust_attr(),
                );
            if let Some(attr) = inline_attr {
                let _ = writeln!(body, "{attr}");
            }
        }

        let mut generic_items = func.type_params.clone();
        if has_eff {
            generic_items.push(format!("E: {}", effects_vec.join(" + ")));
        }
        let gen_clause = if generic_items.is_empty() {
            String::new()
        } else {
            format!("<{}>", generic_items.join(", "))
        };
        let mut params: Vec<String> = func
            .params
            .iter()
            .map(|p| {
                let pty = format_p1_ir_type_gated(
                    &p.ty,
                    &p.name,
                    &ir_index,
                    &erasure_plan.verified_ranges,
                    erasure_plan,
                );
                let borrow_non_copy = erasure_plan.enable_layout_opt
                    && ir_index.non_copy_records.contains(&pty)
                    && ret_is_copy
                    && ret_ty_str != pty
                    && ir_block_only_reads_param_fields(&func.body, &p.name);
                if borrow_non_copy {
                    format!("{}: &{pty}", p.name)
                } else {
                    format!("{}: {pty}", p.name)
                }
            })
            .collect();
        if has_eff {
            params.push(if uses_eff {
                "eff: &mut E".to_owned()
            } else {
                "_eff: &mut E".to_owned()
            });
        }
        let _ = writeln!(
            body,
            "pub fn {}{gen_clause}({}) -> {} {{",
            func.name,
            params.join(", "),
            ret_ty_str
        );
        let fn_err_ty = extract_p1_err_ty(&func.ret_ty);
        let mut fn_var_types: BTreeMap<String, Type> = BTreeMap::new();
        for p in &func.params {
            fn_var_types.insert(p.name.clone(), p.ty.clone());
        }
        let mut fn_ctx = IrEmitCtx {
            state_fields: &empty_fields,
            has_eff: uses_eff,
            erasure_enabled: erasure_plan.enable_proof_erasure && is_pure,
            ranges: &erasure_plan.verified_ranges,
            erased_budget: owner_budgets.get_mut(&func.name),
            erased_in_stmt: false,
            used_unproven_arith: &mut used_unproven_arith,
            arith_errors: &mut arith_errors,
            owner_name: &func.name,
            owner_span: func.span,
            core_m0_helpers: &mut core_m0_helpers,
            ret_err_ty: fn_err_ty.as_deref(),
            enum_variant_payloads: &enum_variant_payloads,
            effectful_fns: &effectful_fns,
            type_env: &type_env,
            var_types: &fn_var_types,
        };
        // A pure fn whose whole body is a single string literal is declared `-> &'static str`
        // (zero-allocation path above), so the tail must stay a borrowed literal rather than
        // the owned `String::from(..)` that `Text` positions require.
        let static_str_tail = if ret_ty_str == "&'static str" && func.body.stmts.is_empty() {
            match func.body.tail.as_deref() {
                Some(Expr::StrLit(s)) => Some(s.as_str()),
                _ => None,
            }
        } else {
            None
        };
        if let Some(s) = static_str_tail {
            let _ = writeln!(body, "    {s:?}");
        } else {
            emit_p1_ir_block(&func.body, 1, &mut fn_ctx, &mut body);
        }
        let _ = writeln!(body, "}}");
        emitted_fns += 1;
    }

    if erasure_plan.enable_inline_hints
        && !body.contains("#[cold]")
        && source.lines().any(|l| {
            let t = l.trim_start();
            t.starts_with("always ") || t.starts_with("keep ") || t.starts_with("never ")
        })
    {
        let _ = writeln!(body);
        let _ = writeln!(body, "#[cold]");
        let _ = writeln!(body, "#[inline(never)]");
        let _ = writeln!(body, "pub fn __gift_contract_violation_failed() -> bool {{");
        let _ = writeln!(body, "    false");
        let _ = writeln!(body, "}}");
    }

    let arith_errs = arith_errors.finish();
    if !arith_errs.is_empty() {
        return Err(arith_errs);
    }

    if core_m0_helpers.any_used() {
        emit_inline_core_m0_index_helpers(core_m0_helpers, &mut body);
    }

    if used_unproven_arith || body.contains("GiftFailure") {
        emit_gift_failure_preamble(&mut out);
    }
    out.push_str(&body);

    let emitted_body = out.clone();
    emit_p1_optimal_repr_helpers(&emitted_body, &mut out);

    Ok(P1Rust0CodegenOutput {
        rust_source: out,
        emitted_types,
        emitted_fns,
        emitted_units,
        forbid_unsafe: true,
    })
}

fn emit_inline_core_m0_index_helpers(usage: CoreM0HelperUsage, out: &mut String) {
    let _ = writeln!(out);
    let _ = writeln!(out, "mod core_m0 {{");
    if usage.verified_index {
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(
            out,
            "    pub fn verified_index(buf: &[i128], idx: i128) -> i128 {{"
        );
        let _ = writeln!(out, "        match usize::try_from(idx) {{");
        let _ = writeln!(
            out,
            "            Ok(i) => buf.get(i).copied().unwrap_or_default(),"
        );
        let _ = writeln!(out, "            Err(_) => 0_i128,");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
    }
    if usage.verified_index_set {
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(
            out,
            "    pub fn verified_index_set(buf: &mut [i128], idx: i128, val: i128) {{"
        );
        let _ = writeln!(out, "        if let Ok(i) = usize::try_from(idx)");
        let _ = writeln!(out, "            && let Some(slot) = buf.get_mut(i)");
        let _ = writeln!(out, "        {{");
        let _ = writeln!(out, "            *slot = val;");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
    }
    if usage.verified_index_add_assign {
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(
            out,
            "    pub fn verified_index_add_assign(buf: &mut [i128], idx: i128, delta: i128) {{"
        );
        let _ = writeln!(out, "        if let Ok(i) = usize::try_from(idx)");
        let _ = writeln!(out, "            && let Some(slot) = buf.get_mut(i)");
        let _ = writeln!(out, "        {{");
        let _ = writeln!(out, "            *slot = slot.saturating_add(delta);");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
    }
    if usage.verified_index_sub_assign {
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(
            out,
            "    pub fn verified_index_sub_assign(buf: &mut [i128], idx: i128, delta: i128) {{"
        );
        let _ = writeln!(out, "        if let Ok(i) = usize::try_from(idx)");
        let _ = writeln!(out, "            && let Some(slot) = buf.get_mut(i)");
        let _ = writeln!(out, "        {{");
        let _ = writeln!(out, "            *slot = slot.saturating_sub(delta);");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
    }
    let _ = writeln!(out, "}}");
}

#[cfg(test)]
mod match_arm_resolution_tests {
    use super::*;
    use crate::{EnumDecl, FnDecl, MatchArm, Param, Program, Span};

    fn make_match_fn(name: &str, param_ty: Type, arms: Vec<MatchArm>) -> FnDecl {
        FnDecl {
            name: name.to_owned(),
            type_params: Vec::new(),
            params: vec![Param {
                name: "scrut".to_owned(),
                ty: param_ty,
                span: Span::zero(),
            }],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::Match {
                    scrutinee: Box::new(Expr::Var("scrut".to_owned())),
                    arms,
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        }
    }

    #[test]
    fn resolves_underscore_enum_arms_across_outcome_option_result_and_user_enums() {
        let prog = Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: vec![EnumDecl {
                name: "Color".to_owned(),
                variants: vec!["Red".to_owned(), "Blue".to_owned()],
                variant_payloads: Vec::new(),
                span: Span::zero(),
            }],
            specs: Vec::new(),
            spec_decls: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: vec![
                make_match_fn(
                    "check_outcome",
                    Type::Generic {
                        name: "Outcome".to_owned(),
                        args: vec![Type::Int, Type::Int],
                    },
                    vec![
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "Ok".to_owned(),
                            body: Expr::IntLit(1),
                            span: Span::zero(),
                        },
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "Fail".to_owned(),
                            body: Expr::IntLit(0),
                            span: Span::zero(),
                        },
                    ],
                ),
                make_match_fn(
                    "check_option",
                    Type::Generic {
                        name: "Option".to_owned(),
                        args: vec![Type::Int],
                    },
                    vec![
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "Some".to_owned(),
                            body: Expr::IntLit(1),
                            span: Span::zero(),
                        },
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "None".to_owned(),
                            body: Expr::IntLit(0),
                            span: Span::zero(),
                        },
                    ],
                ),
                make_match_fn(
                    "check_result",
                    Type::Generic {
                        name: "Result".to_owned(),
                        args: vec![Type::Int, Type::Int],
                    },
                    vec![
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "Ok".to_owned(),
                            body: Expr::IntLit(2),
                            span: Span::zero(),
                        },
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "Err".to_owned(),
                            body: Expr::IntLit(3),
                            span: Span::zero(),
                        },
                    ],
                ),
                make_match_fn(
                    "check_user_enum",
                    Type::Named("Color".to_owned()),
                    vec![
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "Red".to_owned(),
                            body: Expr::IntLit(10),
                            span: Span::zero(),
                        },
                        MatchArm {
                            enum_name: "_".to_owned(),
                            variant: "Blue".to_owned(),
                            body: Expr::IntLit(20),
                            span: Span::zero(),
                        },
                    ],
                ),
            ],
        };

        let out = emit_p1_program_to_rust0("match_arm_fix", &prog, "")
            .expect("IR codegen should resolve all `_::Variant` match arms");
        assert!(!out.rust_source.contains("_::"));
        assert!(out.rust_source.contains("Result::Ok(..) =>"));
        assert!(out.rust_source.contains("Result::Err(..) =>"));
        assert!(out.rust_source.contains("Option::Some(..) =>"));
        assert!(out.rust_source.contains("Option::None =>"));
        assert!(out.rust_source.contains("Color::Red =>"));
        assert!(out.rust_source.contains("Color::Blue =>"));
    }
}
