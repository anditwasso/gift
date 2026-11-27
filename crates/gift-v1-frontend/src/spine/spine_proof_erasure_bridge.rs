// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Stage 5 -> Stage 6A Proof-Erasure Bridge for Gift v1.0.
//!
//! Bridges live Stage 5 Wall 2 `GFC1` verification certificates
//! ([`crate::spine_stage5_verify`]) and exact `i128` interval analysis
//! ([`crate::proof_erased_codegen`]) directly into Stage 6A Rust-0 emission
//! metrics and proof-erased Rust 2024 source code.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing `gift-v1-frontend` modules
//! - Deterministic `BTreeMap` / `BTreeSet` collections only
//! - Rust 2024 keyword hygiene (avoids `gen` and escapes reserved identifiers)

use crate::proof_erased_codegen::{ArithOp, ExprIr, VerifiedRange, lower_with_proof_erasure};
use crate::spine_stage5_verify::{
    DesignProofErasureMetadata, VerifiedProgram, derive_proof_erasure_metadata,
    verify_program_spine,
};
use crate::{
    BinOp, Block, DesignDecl, DesignOnDecl, EnumDecl, Expr, FnDecl, Program, RecordDecl, Stmt,
    Type,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const I64_MIN_I128: i128 = i64::MIN as i128;
const I64_MAX_I128: i128 = i64::MAX as i128;

/// Rust 2024 strict and reserved keywords (including `gen`).
const RUST_2024_KEYWORDS: [&str; 53] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield", "_",
];

/// Stage 5 -> Stage 6A proof-erasure metrics and emitted Rust 2024 output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofErasureReport {
    pub total_arith_sites: usize,
    pub erased_sites: usize,
    pub retained_checked_sites: usize,
    pub wall2_certified_designs: usize,
    pub erasure_ratio_bps: u32,
    pub emitted_proof_erased_rust: String,
}

/// Internal accumulator tracking arithmetic erasure counts across a program.
#[derive(Debug, Default)]
struct ErasureMetrics {
    total_arith_sites: usize,
    erased_sites: usize,
    retained_checked_sites: usize,
}

impl ErasureMetrics {
    fn record(&mut self, checks_eliminated: usize, checks_retained: usize) {
        self.total_arith_sites += checks_eliminated + checks_retained;
        self.erased_sites += checks_eliminated;
        self.retained_checked_sites += checks_retained;
    }

    fn ratio_bps(&self) -> u32 {
        if self.total_arith_sites == 0 {
            return 0;
        }
        let scaled = (self.erased_sites as u128).saturating_mul(10_000)
            / (self.total_arith_sites as u128);
        u32::try_from(scaled).unwrap_or(10_000)
    }
}

/// Checks whether `[min, max]` is a valid non-empty interval within `i64::MIN..=i64::MAX`.
const fn fits_i64(min: i128, max: i128) -> bool {
    min <= max && min >= I64_MIN_I128 && max <= I64_MAX_I128
}

/// Sanitizes a Gift identifier into a valid Rust 2024 identifier (escaping `gen`, etc.).
fn sanitize_ident(name: &str) -> String {
    if matches!(name, "self" | "Self" | "super" | "crate" | "_") {
        format!("{name}_gift")
    } else if RUST_2024_KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

/// Converts a Gift [`Type`] to its Rust 2024 representation for proof-erased emission.
fn type_to_rust_i64(ty: &Type) -> String {
    match ty {
        Type::Int => "i64".to_string(),
        Type::Bool => "bool".to_string(),
        Type::Named(name) => sanitize_ident(name),
        Type::Generic { name, args } => {
            let rendered_args: Vec<String> = args.iter().map(type_to_rust_i64).collect();
            format!("{}<{}>", sanitize_ident(name), rendered_args.join(", "))
        }
    }
}

/// Maps a Gift [`BinOp`] to a [`proof_erased_codegen::ArithOp`] if it is an add/sub/mul operator.
const fn binop_to_arith(op: BinOp) -> Option<ArithOp> {
    match op {
        BinOp::Add | BinOp::CheckedAdd => Some(ArithOp::Add),
        BinOp::Sub | BinOp::CheckedSub => Some(ArithOp::Sub),
        BinOp::Mul | BinOp::CheckedMul => Some(ArithOp::Mul),
        BinOp::CheckedDiv
        | BinOp::CheckedMod
        | BinOp::Eq
        | BinOp::Ne
        | BinOp::Lt
        | BinOp::Le
        | BinOp::Gt
        | BinOp::Ge
        | BinOp::And
        | BinOp::Or => None,
    }
}

/// Returns `true` when `lhs / rhs` and `lhs % rhs` are provably free of division-by-zero
/// (`rhs >= 1` or `rhs <= -1`) and `i64::MIN / -1` overflow.
fn is_div_mod_provably_safe(
    lhs: Option<&VerifiedRange>,
    rhs: Option<&VerifiedRange>,
) -> bool {
    let Some(rr) = rhs else {
        return false;
    };
    if rr.min > rr.max {
        return false;
    }
    let strictly_positive = rr.min >= 1;
    let strictly_negative = rr.max <= -1;
    if !strictly_positive && !strictly_negative {
        return false;
    }
    let rhs_can_be_neg_one = rr.min <= -1 && rr.max >= -1;
    if rhs_can_be_neg_one {
        matches!(lhs, Some(lr) if lr.min <= lr.max && lr.min > I64_MIN_I128)
    } else {
        true
    }
}

/// Computes a sound `i64`-fitting interval for truncating division `lhs / rhs`
/// when `is_div_mod_provably_safe(Some(lhs), Some(rhs))` holds.
fn eval_div_interval(lhs: &VerifiedRange, rhs: &VerifiedRange) -> Option<(i128, i128)> {
    if !is_div_mod_provably_safe(Some(lhs), Some(rhs)) {
        return None;
    }
    let q1 = lhs.min.checked_div(rhs.min)?;
    let q2 = lhs.min.checked_div(rhs.max)?;
    let q3 = lhs.max.checked_div(rhs.min)?;
    let q4 = lhs.max.checked_div(rhs.max)?;
    let lo = q1.min(q2).min(q3).min(q4);
    let hi = q1.max(q2).max(q3).max(q4);
    if fits_i64(lo, hi) {
        Some((lo, hi))
    } else {
        None
    }
}

/// Computes a sound `i64`-fitting interval for truncating remainder `lhs % rhs`
/// when `is_div_mod_provably_safe(Some(lhs), Some(rhs))` holds.
fn eval_mod_interval(lhs: &VerifiedRange, rhs: &VerifiedRange) -> Option<(i128, i128)> {
    if !is_div_mod_provably_safe(Some(lhs), Some(rhs)) {
        return None;
    }
    if lhs.min == lhs.max && rhs.min == rhs.max {
        let r = lhs.min.checked_rem(rhs.min)?;
        return if fits_i64(r, r) { Some((r, r)) } else { None };
    }
    let max_abs_rhs = rhs.min.unsigned_abs().max(rhs.max.unsigned_abs());
    let bound = i128::try_from(max_abs_rhs.checked_sub(1)?).ok()?;
    let (lo, hi) = if lhs.min >= 0 {
        (0, bound.min(lhs.max))
    } else if lhs.max <= 0 {
        ((-bound).max(lhs.min), 0)
    } else {
        ((-bound).max(lhs.min), bound.min(lhs.max))
    };
    if fits_i64(lo, hi) {
        Some((lo, hi))
    } else {
        None
    }
}

/// Computes the exact `i128` interval for `lhs op rhs`, returning `None` if inverted or overflowing `i128`.
fn eval_arith_interval(lhs: &VerifiedRange, op: ArithOp, rhs: &VerifiedRange) -> Option<(i128, i128)> {
    if lhs.min > lhs.max || rhs.min > rhs.max {
        return None;
    }
    match op {
        ArithOp::Add => Some((lhs.min.checked_add(rhs.min)?, lhs.max.checked_add(rhs.max)?)),
        ArithOp::Sub => Some((lhs.min.checked_sub(rhs.max)?, lhs.max.checked_sub(rhs.min)?)),
        ArithOp::Mul => {
            let p1 = lhs.min.checked_mul(rhs.min)?;
            let p2 = lhs.min.checked_mul(rhs.max)?;
            let p3 = lhs.max.checked_mul(rhs.min)?;
            let p4 = lhs.max.checked_mul(rhs.max)?;
            Some((p1.min(p2).min(p3).min(p4), p1.max(p2).max(p3).max(p4)))
        }
    }
}

/// Strips trivial single-tail `Expr::Block` wrappers.
fn unwrap_block(mut expr: &Expr) -> &Expr {
    while let Expr::Block(block) = expr {
        if block.stmts.is_empty() {
            if let Some(tail) = block.tail.as_deref() {
                expr = tail;
                continue;
            }
        }
        break;
    }
    expr
}

fn is_bool_false(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::BoolLit(false))
}

fn is_bool_true(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::BoolLit(true))
}

/// Returns `true` if `code` is a simple atomic operand (identifier, field access, or integer literal)
/// that does not need parenthesization before `.wrapping_*()` / `.checked_*()`.
fn is_atomic_operand(code: &str) -> bool {
    !code.is_empty()
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'#')
}

/// Returns `true` if `code` is enclosed by a single matching pair of outer parentheses.
fn is_fully_parenthesized(code: &str) -> bool {
    let bytes = code.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'(' || bytes[bytes.len() - 1] != b')' {
        return false;
    }
    let mut depth = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && idx + 1 < bytes.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

/// Wraps compound operand strings in parentheses so method-call and unary lowering stay syntactically valid.
fn wrap_operand(code: &str) -> String {
    if is_atomic_operand(code) || is_fully_parenthesized(code) {
        code.to_string()
    } else {
        format!("({code})")
    }
}

/// Joins two proof certificate identifiers deterministically without duplicates.
fn join_cert_ids(a: &str, b: &str) -> String {
    if a == b {
        a.to_string()
    } else {
        format!("{a}+{b}")
    }
}

/// Pure interval evaluation (no code emission, no site counting) used for guard refinement
/// and bounded-loop invariant synthesis.
fn eval_expr_range(expr: &Expr, env: &BTreeMap<String, VerifiedRange>) -> Option<VerifiedRange> {
    match unwrap_block(expr) {
        Expr::IntLit(v) => {
            if fits_i64(*v, *v) {
                Some(VerifiedRange {
                    var: v.to_string(),
                    min: *v,
                    max: *v,
                    proof_cert_id: "const-lit".to_string(),
                })
            } else {
                None
            }
        }
        Expr::DecimalLit { mantissa, .. } => {
            if fits_i64(*mantissa, *mantissa) {
                Some(VerifiedRange {
                    var: mantissa.to_string(),
                    min: *mantissa,
                    max: *mantissa,
                    proof_cert_id: "const-decimal".to_string(),
                })
            } else {
                None
            }
        }
        Expr::DurationLit { millis, .. } => {
            if fits_i64(*millis, *millis) {
                Some(VerifiedRange {
                    var: millis.to_string(),
                    min: *millis,
                    max: *millis,
                    proof_cert_id: "const-duration".to_string(),
                })
            } else {
                None
            }
        }
        Expr::Var(name) => env.get(name).cloned(),
        Expr::UnaryNeg(inner) => {
            let r = eval_expr_range(inner, env)?;
            let neg_min = r.max.checked_neg()?;
            let neg_max = r.min.checked_neg()?;
            if fits_i64(neg_min, neg_max) {
                Some(VerifiedRange {
                    var: format!("-({})", r.var),
                    min: neg_min,
                    max: neg_max,
                    proof_cert_id: r.proof_cert_id,
                })
            } else {
                None
            }
        }
        Expr::BinOp { op, lhs, rhs } => {
            if let Some(arith_op) = binop_to_arith(*op) {
                let lr = eval_expr_range(lhs, env)?;
                let rr = eval_expr_range(rhs, env)?;
                let (out_min, out_max) = eval_arith_interval(&lr, arith_op, &rr)?;
                if fits_i64(out_min, out_max) {
                    Some(VerifiedRange {
                        var: "<expr>".to_string(),
                        min: out_min,
                        max: out_max,
                        proof_cert_id: join_cert_ids(&lr.proof_cert_id, &rr.proof_cert_id),
                    })
                } else {
                    None
                }
            } else if matches!(op, BinOp::CheckedDiv | BinOp::CheckedMod) {
                let lr = eval_expr_range(lhs, env)?;
                let rr = eval_expr_range(rhs, env)?;
                let (out_min, out_max) = match op {
                    BinOp::CheckedDiv => eval_div_interval(&lr, &rr)?,
                    BinOp::CheckedMod => eval_mod_interval(&lr, &rr)?,
                    _ => return None,
                };
                Some(VerifiedRange {
                    var: "<expr>".to_string(),
                    min: out_min,
                    max: out_max,
                    proof_cert_id: join_cert_ids(&lr.proof_cert_id, &rr.proof_cert_id),
                })
            } else {
                None
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let mut then_env = env.clone();
            refine_env_from_guard(cond, &mut then_env, "branch-guard");
            let mut else_env = env.clone();
            refine_env_from_negated_guard(cond, &mut else_env, "branch-else-guard");
            let tr = eval_expr_range(then_expr, &then_env)?;
            let er = eval_expr_range(else_expr, &else_env)?;
            let out_min = tr.min.min(er.min);
            let out_max = tr.max.max(er.max);
            if fits_i64(out_min, out_max) {
                Some(VerifiedRange {
                    var: "<if>".to_string(),
                    min: out_min,
                    max: out_max,
                    proof_cert_id: join_cert_ids(&tr.proof_cert_id, &er.proof_cert_id),
                })
            } else {
                None
            }
        }
        Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::UnaryNot(_)
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => None,
    }
}

/// Tightens a variable's interval in `env` with an optional new lower/upper bound.
fn tighten_var_bound(
    env: &mut BTreeMap<String, VerifiedRange>,
    var: &str,
    new_min: Option<i128>,
    new_max: Option<i128>,
    cert_id: &str,
) {
    if let Some(existing) = env.get_mut(var) {
        let updated_min = new_min.map_or(existing.min, |m| existing.min.max(m));
        let updated_max = new_max.map_or(existing.max, |m| existing.max.min(m));
        if fits_i64(updated_min, updated_max) {
            existing.min = updated_min;
            existing.max = updated_max;
            existing.proof_cert_id = join_cert_ids(&existing.proof_cert_id, cert_id);
        }
    } else if new_min.is_some() || new_max.is_some() {
        let lo = new_min.unwrap_or(I64_MIN_I128);
        let hi = new_max.unwrap_or(I64_MAX_I128);
        if fits_i64(lo, hi) {
            env.insert(
                var.to_string(),
                VerifiedRange {
                    var: var.to_string(),
                    min: lo,
                    max: hi,
                    proof_cert_id: cert_id.to_string(),
                },
            );
        }
    }
}

/// Applies collected lower/upper bounds to `env` under `cert_id`.
fn apply_collected_bounds(
    env: &mut BTreeMap<String, VerifiedRange>,
    partial_min: &BTreeMap<String, i128>,
    partial_max: &BTreeMap<String, i128>,
    cert_id: &str,
) {
    let mut all_vars: BTreeSet<String> = BTreeSet::new();
    for k in partial_min.keys() {
        all_vars.insert(k.clone());
    }
    for k in partial_max.keys() {
        all_vars.insert(k.clone());
    }

    for var in all_vars {
        let lo = partial_min.get(&var).copied();
        let hi = partial_max.get(&var).copied();
        tighten_var_bound(env, &var, lo, hi, cert_id);
    }
}

/// Refines `env` using conjunctive comparison guards (`>=`, `>`, `<=`, `<`, `==`, `&&`, `!`,
/// `if c { t } else { false }`, and `and(...)` / `all(...)` / `&&(...)`).
fn refine_env_from_guard(
    guard: &Expr,
    env: &mut BTreeMap<String, VerifiedRange>,
    cert_id: &str,
) {
    let mut partial_min: BTreeMap<String, i128> = BTreeMap::new();
    let mut partial_max: BTreeMap<String, i128> = BTreeMap::new();
    collect_guard_inequalities(guard, env, &mut partial_min, &mut partial_max);
    apply_collected_bounds(env, &partial_min, &partial_max, cert_id);
}

/// Refines `env` assuming `guard` evaluated to `false` (used for `else` branches and `||` RHS).
fn refine_env_from_negated_guard(
    guard: &Expr,
    env: &mut BTreeMap<String, VerifiedRange>,
    cert_id: &str,
) {
    let mut partial_min: BTreeMap<String, i128> = BTreeMap::new();
    let mut partial_max: BTreeMap<String, i128> = BTreeMap::new();
    collect_negated_guard_inequalities(guard, env, &mut partial_min, &mut partial_max);
    apply_collected_bounds(env, &partial_min, &partial_max, cert_id);
}

/// Extracts per-variable bounds from a single comparison `lhs op rhs`.
fn collect_comparison_bounds(
    op: BinOp,
    lhs: &Expr,
    rhs: &Expr,
    env: &BTreeMap<String, VerifiedRange>,
    min_bounds: &mut BTreeMap<String, i128>,
    max_bounds: &mut BTreeMap<String, i128>,
) {
    let lhs_range = eval_expr_range(lhs, env);
    let rhs_range = eval_expr_range(rhs, env);

    // Extract `lhs_var op rhs` bounds.
    if let Expr::Var(lhs_var) = unwrap_block(lhs) {
        if let Some(rr) = &rhs_range {
            match op {
                BinOp::Ge => {
                    min_bounds
                        .entry(lhs_var.clone())
                        .and_modify(|v| *v = (*v).max(rr.min))
                        .or_insert(rr.min);
                }
                BinOp::Gt => {
                    if let Some(lo) = rr.min.checked_add(1) {
                        min_bounds
                            .entry(lhs_var.clone())
                            .and_modify(|v| *v = (*v).max(lo))
                            .or_insert(lo);
                    }
                }
                BinOp::Le => {
                    max_bounds
                        .entry(lhs_var.clone())
                        .and_modify(|v| *v = (*v).min(rr.max))
                        .or_insert(rr.max);
                }
                BinOp::Lt => {
                    if let Some(hi) = rr.max.checked_sub(1) {
                        max_bounds
                            .entry(lhs_var.clone())
                            .and_modify(|v| *v = (*v).min(hi))
                            .or_insert(hi);
                    }
                }
                BinOp::Eq => {
                    min_bounds
                        .entry(lhs_var.clone())
                        .and_modify(|v| *v = (*v).max(rr.min))
                        .or_insert(rr.min);
                    max_bounds
                        .entry(lhs_var.clone())
                        .and_modify(|v| *v = (*v).min(rr.max))
                        .or_insert(rr.max);
                }
                BinOp::Ne
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::And
                | BinOp::Or => {}
            }
        }
    }

    // Extract symmetric `lhs op rhs_var` bounds (e.g. `from_bal >= amt` => `amt <= from_bal.max`).
    if let Expr::Var(rhs_var) = unwrap_block(rhs) {
        if let Some(lr) = &lhs_range {
            match op {
                BinOp::Ge => {
                    max_bounds
                        .entry(rhs_var.clone())
                        .and_modify(|v| *v = (*v).min(lr.max))
                        .or_insert(lr.max);
                }
                BinOp::Gt => {
                    if let Some(hi) = lr.max.checked_sub(1) {
                        max_bounds
                            .entry(rhs_var.clone())
                            .and_modify(|v| *v = (*v).min(hi))
                            .or_insert(hi);
                    }
                }
                BinOp::Le => {
                    min_bounds
                        .entry(rhs_var.clone())
                        .and_modify(|v| *v = (*v).max(lr.min))
                        .or_insert(lr.min);
                }
                BinOp::Lt => {
                    if let Some(lo) = lr.min.checked_add(1) {
                        min_bounds
                            .entry(rhs_var.clone())
                            .and_modify(|v| *v = (*v).max(lo))
                            .or_insert(lo);
                    }
                }
                BinOp::Eq => {
                    min_bounds
                        .entry(rhs_var.clone())
                        .and_modify(|v| *v = (*v).max(lr.min))
                        .or_insert(lr.min);
                    max_bounds
                        .entry(rhs_var.clone())
                        .and_modify(|v| *v = (*v).min(lr.max))
                        .or_insert(lr.max);
                }
                BinOp::Ne
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::And
                | BinOp::Or => {}
            }
        }
    }
}

/// Recursively collects per-variable lower and upper bounds implied by `!guard`.
fn collect_negated_guard_inequalities(
    guard: &Expr,
    env: &BTreeMap<String, VerifiedRange>,
    min_bounds: &mut BTreeMap<String, i128>,
    max_bounds: &mut BTreeMap<String, i128>,
) {
    match unwrap_block(guard) {
        Expr::UnaryNot(inner) => {
            collect_guard_inequalities(inner, env, min_bounds, max_bounds);
        }
        Expr::BinOp {
            op: BinOp::Or,
            lhs,
            rhs,
        } => {
            // De Morgan: !(a || b) == (!a) && (!b)
            collect_negated_guard_inequalities(lhs, env, min_bounds, max_bounds);
            collect_negated_guard_inequalities(rhs, env, min_bounds, max_bounds);
        }
        Expr::BinOp { op, lhs, rhs } => {
            let negated_op = match op {
                BinOp::Lt => Some(BinOp::Ge),
                BinOp::Le => Some(BinOp::Gt),
                BinOp::Gt => Some(BinOp::Le),
                BinOp::Ge => Some(BinOp::Lt),
                BinOp::Ne => Some(BinOp::Eq),
                BinOp::Eq
                | BinOp::And
                | BinOp::Or
                | BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod => None,
            };
            if let Some(neg_op) = negated_op {
                collect_comparison_bounds(neg_op, lhs, rhs, env, min_bounds, max_bounds);
            }
        }
        Expr::BoolLit(_)
        | Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::UnaryNeg(_)
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => {}
    }
}

/// Recursively collects per-variable lower and upper bounds implied by `guard`.
fn collect_guard_inequalities(
    guard: &Expr,
    env: &BTreeMap<String, VerifiedRange>,
    min_bounds: &mut BTreeMap<String, i128>,
    max_bounds: &mut BTreeMap<String, i128>,
) {
    match unwrap_block(guard) {
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } if is_bool_false(else_expr) => {
            collect_guard_inequalities(cond, env, min_bounds, max_bounds);
            collect_guard_inequalities(then_expr, env, min_bounds, max_bounds);
        }
        Expr::Call { name, args } if matches!(name.as_str(), "and" | "all" | "&&") => {
            for arg in args {
                collect_guard_inequalities(arg, env, min_bounds, max_bounds);
            }
        }
        Expr::UnaryNot(inner) => {
            collect_negated_guard_inequalities(inner, env, min_bounds, max_bounds);
        }
        Expr::BinOp {
            op: BinOp::And,
            lhs,
            rhs,
        } => {
            collect_guard_inequalities(lhs, env, min_bounds, max_bounds);
            collect_guard_inequalities(rhs, env, min_bounds, max_bounds);
        }
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_true(lhs) => {
            collect_guard_inequalities(rhs, env, min_bounds, max_bounds);
        }
        Expr::BinOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if is_bool_true(rhs) => {
            collect_guard_inequalities(lhs, env, min_bounds, max_bounds);
        }
        Expr::BinOp { op, lhs, rhs } => {
            collect_comparison_bounds(*op, lhs, rhs, env, min_bounds, max_bounds);
        }
        Expr::BoolLit(_)
        | Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::UnaryNeg(_)
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::EnumVariant { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => {}
    }
}

/// Collects all variable names targeted by `Stmt::Assign` anywhere inside a block.
fn collect_assigned_vars_in_block(block: &Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Assign { name, value, .. } => {
                out.insert(name.clone());
                collect_assigned_vars_in_expr(value, out);
            }
            Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Return { value, .. } => {
                collect_assigned_vars_in_expr(value, out);
            }
            Stmt::Expr { expr, .. } => collect_assigned_vars_in_expr(expr, out),
            Stmt::For {
                start, end, body, ..
            } => {
                collect_assigned_vars_in_expr(start, out);
                collect_assigned_vars_in_expr(end, out);
                collect_assigned_vars_in_block(body, out);
            }
        }
    }
    if let Some(tail) = block.tail.as_deref() {
        collect_assigned_vars_in_expr(tail, out);
    }
}

fn collect_assigned_vars_in_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Block(b) => collect_assigned_vars_in_block(b, out),
        Expr::UnaryNeg(inner)
        | Expr::UnaryNot(inner)
        | Expr::FieldAccess { target: inner, .. } => {
            collect_assigned_vars_in_expr(inner, out);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_assigned_vars_in_expr(lhs, out);
            collect_assigned_vars_in_expr(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_assigned_vars_in_expr(cond, out);
            collect_assigned_vars_in_expr(then_expr, out);
            collect_assigned_vars_in_expr(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_assigned_vars_in_expr(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                collect_assigned_vars_in_expr(v, out);
            }
        }
        Expr::Match { scrutinee, arms } => {
            collect_assigned_vars_in_expr(scrutinee, out);
            for arm in arms {
                collect_assigned_vars_in_expr(&arm.body, out);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

/// Checks if `value` is a simple additive update `target + delta`, `delta + target`, or
/// `target - delta` where `delta` has a statically proven interval in `probe_env`.
fn extract_additive_update_delta(
    target: &str,
    value: &Expr,
    probe_env: &BTreeMap<String, VerifiedRange>,
) -> Option<(i128, i128)> {
    let Expr::BinOp { op, lhs, rhs } = unwrap_block(value) else {
        return None;
    };
    match op {
        BinOp::Add | BinOp::CheckedAdd => {
            if matches!(unwrap_block(lhs), Expr::Var(v) if v == target) {
                let r = eval_expr_range(rhs, probe_env)?;
                Some((r.min, r.max))
            } else if matches!(unwrap_block(rhs), Expr::Var(v) if v == target) {
                let r = eval_expr_range(lhs, probe_env)?;
                Some((r.min, r.max))
            } else {
                None
            }
        }
        BinOp::Sub | BinOp::CheckedSub => {
            if matches!(unwrap_block(lhs), Expr::Var(v) if v == target) {
                let r = eval_expr_range(rhs, probe_env)?;
                let neg_min = r.max.checked_neg()?;
                let neg_max = r.min.checked_neg()?;
                Some((neg_min, neg_max))
            } else {
                None
            }
        }
        BinOp::Mul
        | BinOp::CheckedMul
        | BinOp::CheckedDiv
        | BinOp::CheckedMod
        | BinOp::Eq
        | BinOp::Ne
        | BinOp::Lt
        | BinOp::Le
        | BinOp::Gt
        | BinOp::Ge
        | BinOp::And
        | BinOp::Or => None,
    }
}

/// Synthesizes sound loop-invariant `VerifiedRange` bounds for outer variables mutated
/// inside a bounded `for var in start..end { body }` loop.
fn synthesize_loop_invariants(
    loop_var: &str,
    loop_var_range: Option<&VerifiedRange>,
    max_iters: Option<i128>,
    body: &Block,
    outer_env: &BTreeMap<String, VerifiedRange>,
    assigned_vars: &BTreeSet<String>,
) -> BTreeMap<String, VerifiedRange> {
    let mut loop_env = outer_env.clone();
    // Sound default: drop all mutated outer variables unless we prove a bounded invariant.
    for v in assigned_vars {
        loop_env.remove(v);
    }
    if let Some(vr) = loop_var_range {
        loop_env.insert(loop_var.to_string(), vr.clone());
    } else {
        loop_env.remove(loop_var);
    }

    let Some(iters) = max_iters else {
        return loop_env;
    };

    // Dry-run top-level statements of `body` to discover simple additive accumulators.
    let mut probe_env = loop_env.clone();
    let mut iter_deltas: BTreeMap<String, (i128, i128)> = BTreeMap::new();
    let mut unprovable: BTreeSet<String> = BTreeSet::new();

    for stmt in &body.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if let Some(r) = eval_expr_range(value, &probe_env) {
                    probe_env.insert(
                        name.clone(),
                        VerifiedRange {
                            var: name.clone(),
                            min: r.min,
                            max: r.max,
                            proof_cert_id: r.proof_cert_id,
                        },
                    );
                } else {
                    probe_env.remove(name);
                }
            }
            Stmt::Assign { name, value, .. } => {
                if assigned_vars.contains(name) {
                    if let Some((d_min, d_max)) =
                        extract_additive_update_delta(name, value, &probe_env)
                    {
                        let entry = iter_deltas.entry(name.clone()).or_insert((0, 0));
                        match (entry.0.checked_add(d_min), entry.1.checked_add(d_max)) {
                            (Some(lo), Some(hi)) => *entry = (lo, hi),
                            _ => {
                                unprovable.insert(name.clone());
                            }
                        }
                    } else {
                        unprovable.insert(name.clone());
                    }
                }
            }
            Stmt::For { body: nested, .. } => {
                let mut nested_assigned = BTreeSet::new();
                collect_assigned_vars_in_block(nested, &mut nested_assigned);
                for v in nested_assigned {
                    unprovable.insert(v);
                }
            }
            Stmt::Return { .. } | Stmt::Expr { .. } => {}
        }
    }

    for v in assigned_vars {
        if unprovable.contains(v) {
            continue;
        }
        let Some(init_r) = outer_env.get(v) else {
            continue;
        };
        let Some(&(d_min, d_max)) = iter_deltas.get(v) else {
            continue;
        };
        let Some(total_min_delta) = d_min.min(0).checked_mul(iters) else {
            continue;
        };
        let Some(total_max_delta) = d_max.max(0).checked_mul(iters) else {
            continue;
        };
        let Some(inv_min) = init_r.min.checked_add(total_min_delta) else {
            continue;
        };
        let Some(inv_max) = init_r.max.checked_add(total_max_delta) else {
            continue;
        };
        if fits_i64(inv_min, inv_max) {
            loop_env.insert(
                v.clone(),
                VerifiedRange {
                    var: v.clone(),
                    min: inv_min,
                    max: inv_max,
                    proof_cert_id: format!("loop-inv:{v}:[{inv_min}..={inv_max}]"),
                },
            );
        }
    }

    loop_env
}

/// Lowers an expression to proof-erased Rust 2024 source via `proof_erased_codegen`,
/// updating `metrics` and returning `(emitted_rust, Option<VerifiedRange>)`.
fn emit_expr(
    expr: &Expr,
    env: &BTreeMap<String, VerifiedRange>,
    design_fields: &BTreeSet<String>,
    metrics: &mut ErasureMetrics,
) -> (String, Option<VerifiedRange>) {
    match expr {
        Expr::IntLit(v) => {
            let code = format!("{v}i64");
            let range = if fits_i64(*v, *v) {
                Some(VerifiedRange {
                    var: code.clone(),
                    min: *v,
                    max: *v,
                    proof_cert_id: "const-lit".to_string(),
                })
            } else {
                None
            };
            (code, range)
        }
        Expr::DecimalLit { mantissa, .. } => {
            let code = format!("{mantissa}i64");
            let range = if fits_i64(*mantissa, *mantissa) {
                Some(VerifiedRange {
                    var: code.clone(),
                    min: *mantissa,
                    max: *mantissa,
                    proof_cert_id: "const-decimal".to_string(),
                })
            } else {
                None
            };
            (code, range)
        }
        Expr::DurationLit { millis, .. } => {
            let code = format!("{millis}i64");
            let range = if fits_i64(*millis, *millis) {
                Some(VerifiedRange {
                    var: code.clone(),
                    min: *millis,
                    max: *millis,
                    proof_cert_id: "const-duration".to_string(),
                })
            } else {
                None
            };
            (code, range)
        }
        Expr::BoolLit(b) => (b.to_string(), None),
        Expr::StrLit(s) => (format!("{s:?}"), None),
        Expr::Var(name) => {
            let rust_name = if design_fields.contains(name) {
                format!("self.{}", sanitize_ident(name))
            } else {
                sanitize_ident(name)
            };
            let range = env.get(name).cloned();
            (rust_name, range)
        }
        Expr::UnaryNeg(inner) => {
            let (inner_code, inner_range) = emit_expr(inner, env, design_fields, metrics);
            let wrapped = wrap_operand(&inner_code);
            let out_range = inner_range.and_then(|r| {
                let lo = r.max.checked_neg()?;
                let hi = r.min.checked_neg()?;
                if fits_i64(lo, hi) {
                    Some(VerifiedRange {
                        var: format!("-{wrapped}"),
                        min: lo,
                        max: hi,
                        proof_cert_id: r.proof_cert_id,
                    })
                } else {
                    None
                }
            });
            (format!("-{wrapped}"), out_range)
        }
        Expr::UnaryNot(inner) => {
            let (inner_code, _) = emit_expr(inner, env, design_fields, metrics);
            let wrapped = wrap_operand(&inner_code);
            (format!("!{wrapped}"), None)
        }
        Expr::BinOp { op, lhs, rhs } => {
            let (lhs_code, lhs_range) = emit_expr(lhs, env, design_fields, metrics);
            let (rhs_code, rhs_range) = match op {
                BinOp::And => {
                    let mut rhs_env = env.clone();
                    refine_env_from_guard(lhs, &mut rhs_env, "short-circuit-and");
                    emit_expr(rhs, &rhs_env, design_fields, metrics)
                }
                BinOp::Or => {
                    let mut rhs_env = env.clone();
                    refine_env_from_negated_guard(lhs, &mut rhs_env, "short-circuit-or");
                    emit_expr(rhs, &rhs_env, design_fields, metrics)
                }
                _ => emit_expr(rhs, env, design_fields, metrics),
            };

            if let Some(arith_op) = binop_to_arith(*op) {
                let lhs_key = wrap_operand(&lhs_code);
                let rhs_key = wrap_operand(&rhs_code);
                let mut local_env: BTreeMap<String, VerifiedRange> = BTreeMap::new();

                if let Some(lr) = &lhs_range {
                    local_env.insert(
                        lhs_key.clone(),
                        VerifiedRange {
                            var: lhs_key.clone(),
                            min: lr.min,
                            max: lr.max,
                            proof_cert_id: lr.proof_cert_id.clone(),
                        },
                    );
                }
                if let Some(rr) = &rhs_range {
                    local_env.insert(
                        rhs_key.clone(),
                        VerifiedRange {
                            var: rhs_key.clone(),
                            min: rr.min,
                            max: rr.max,
                            proof_cert_id: rr.proof_cert_id.clone(),
                        },
                    );
                }

                let ir = ExprIr {
                    lhs: lhs_key,
                    op: arith_op,
                    rhs: rhs_key,
                };
                let lowered = lower_with_proof_erasure(&ir, &local_env);
                metrics.record(lowered.checks_eliminated, lowered.checks_retained);

                let (emitted, result_range) = if lowered.checks_eliminated == 1 {
                    let out_r = lhs_range.zip(rhs_range).and_then(|(lr, rr)| {
                        let (lo, hi) = eval_arith_interval(&lr, arith_op, &rr)?;
                        if fits_i64(lo, hi) {
                            Some(VerifiedRange {
                                var: "<erased>".to_string(),
                                min: lo,
                                max: hi,
                                proof_cert_id: lowered.proof_citations.join("+"),
                            })
                        } else {
                            None
                        }
                    });
                    (lowered.emitted_rust, out_r)
                } else {
                    (
                        format!(
                            "({}).expect(\"gift checked arithmetic overflow\")",
                            lowered.emitted_rust
                        ),
                        None,
                    )
                };

                (emitted, result_range)
            } else if matches!(op, BinOp::CheckedDiv | BinOp::CheckedMod) {
                let lhs_key = wrap_operand(&lhs_code);
                if is_div_mod_provably_safe(lhs_range.as_ref(), rhs_range.as_ref()) {
                    metrics.record(1, 0);
                    let emitted = match op {
                        BinOp::CheckedDiv => format!("{lhs_key}.wrapping_div({rhs_code})"),
                        BinOp::CheckedMod => format!("{lhs_key}.wrapping_rem({rhs_code})"),
                        _ => unreachable!("handled by checked div/mod branch"),
                    };
                    let result_range = lhs_range.zip(rhs_range).and_then(|(lr, rr)| {
                        let (lo, hi) = match op {
                            BinOp::CheckedDiv => eval_div_interval(&lr, &rr)?,
                            BinOp::CheckedMod => eval_mod_interval(&lr, &rr)?,
                            _ => return None,
                        };
                        Some(VerifiedRange {
                            var: "<erased>".to_string(),
                            min: lo,
                            max: hi,
                            proof_cert_id: join_cert_ids(&lr.proof_cert_id, &rr.proof_cert_id),
                        })
                    });
                    (emitted, result_range)
                } else {
                    metrics.record(0, 1);
                    let emitted = match op {
                        BinOp::CheckedDiv => {
                            format!("{lhs_key}.checked_div({rhs_code}).unwrap_or(0)")
                        }
                        BinOp::CheckedMod => {
                            format!("{lhs_key}.checked_rem({rhs_code}).unwrap_or(0)")
                        }
                        _ => unreachable!("handled by checked div/mod branch"),
                    };
                    (emitted, None)
                }
            } else {
                let op_str = match op {
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    BinOp::Ge => ">=",
                    BinOp::And => "&&",
                    BinOp::Or => "||",
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul
                    | BinOp::CheckedDiv
                    | BinOp::CheckedMod => {
                        unreachable!("handled by arithmetic and div/mod branches")
                    }
                };
                (format!("({lhs_code} {op_str} {rhs_code})"), None)
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let (cond_code, _) = emit_expr(cond, env, design_fields, metrics);
            let mut then_env = env.clone();
            refine_env_from_guard(cond, &mut then_env, "branch-guard");
            let mut else_env = env.clone();
            refine_env_from_negated_guard(cond, &mut else_env, "branch-else-guard");
            let (then_code, then_range) = emit_expr(then_expr, &then_env, design_fields, metrics);
            let (else_code, else_range) = emit_expr(else_expr, &else_env, design_fields, metrics);

            let joined = then_range.zip(else_range).and_then(|(tr, er)| {
                let lo = tr.min.min(er.min);
                let hi = tr.max.max(er.max);
                if fits_i64(lo, hi) {
                    Some(VerifiedRange {
                        var: "<if>".to_string(),
                        min: lo,
                        max: hi,
                        proof_cert_id: join_cert_ids(&tr.proof_cert_id, &er.proof_cert_id),
                    })
                } else {
                    None
                }
            });

            (
                format!("if {cond_code} {{ {then_code} }} else {{ {else_code} }}"),
                joined,
            )
        }
        Expr::Call { name, args } => {
            let rendered: Vec<String> = args
                .iter()
                .map(|a| emit_expr(a, env, design_fields, metrics).0)
                .collect();
            (format!("{}({})", sanitize_ident(name), rendered.join(", ")), None)
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            let rendered: Vec<String> = args
                .iter()
                .map(|a| emit_expr(a, env, design_fields, metrics).0)
                .collect();
            (
                format!(
                    "/* perform {}.{} */ {}({})",
                    sanitize_ident(effect_name),
                    sanitize_ident(op),
                    sanitize_ident(op),
                    rendered.join(", ")
                ),
                None,
            )
        }
        Expr::RecordLit { type_name, fields } => {
            let rendered: Vec<String> = fields
                .iter()
                .map(|(k, v)| {
                    let (v_code, _) = emit_expr(v, env, design_fields, metrics);
                    format!("{}: {v_code}", sanitize_ident(k))
                })
                .collect();
            (
                format!("{} {{ {} }}", sanitize_ident(type_name), rendered.join(", ")),
                None,
            )
        }
        Expr::FieldAccess { target, field } => {
            let (t_code, _) = emit_expr(target, env, design_fields, metrics);
            (format!("{}.{}", wrap_operand(&t_code), sanitize_ident(field)), None)
        }
        Expr::EnumVariant { enum_name, variant } => (
            format!("{}::{}", sanitize_ident(enum_name), sanitize_ident(variant)),
            None,
        ),
        Expr::Match { scrutinee, arms } => {
            let (scrut_code, _) = emit_expr(scrutinee, env, design_fields, metrics);
            let mut arm_strs = Vec::with_capacity(arms.len());
            for arm in arms {
                let (body_code, _) = emit_expr(&arm.body, env, design_fields, metrics);
                arm_strs.push(format!(
                    "{}::{} => {body_code}",
                    sanitize_ident(&arm.enum_name),
                    sanitize_ident(&arm.variant),
                ));
            }
            (format!("match {scrut_code} {{ {} }}", arm_strs.join(", ")), None)
        }
        Expr::Block(block) => {
            let mut inner_env = env.clone();
            let mut out = String::from("{\n");
            let tail_range = emit_block_body(block, &mut inner_env, design_fields, metrics, &mut out, 2);
            out.push('}');
            (out, tail_range)
        }
    }
}

/// Emits statements and optional tail expression of a [`Block`] into `out`,
/// returning the proven [`VerifiedRange`] of the tail expression if any.
fn emit_block_body(
    block: &Block,
    env: &mut BTreeMap<String, VerifiedRange>,
    design_fields: &BTreeSet<String>,
    metrics: &mut ErasureMetrics,
    out: &mut String,
    indent: usize,
) -> Option<VerifiedRange> {
    let pad = " ".repeat(indent);

    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let (val_code, val_range) = emit_expr(value, env, design_fields, metrics);
                if let Some(r) = val_range {
                    env.insert(
                        name.clone(),
                        VerifiedRange {
                            var: name.clone(),
                            min: r.min,
                            max: r.max,
                            proof_cert_id: r.proof_cert_id,
                        },
                    );
                } else {
                    env.remove(name);
                }
                let ty_ann = ty
                    .as_ref()
                    .map(|t| format!(": {}", type_to_rust_i64(t)))
                    .unwrap_or_default();
                let _ = writeln!(out, "{pad}let {}{ty_ann} = {val_code};", sanitize_ident(name));
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                let (val_code, val_range) = emit_expr(value, env, design_fields, metrics);
                if let Some(r) = val_range {
                    env.insert(
                        name.clone(),
                        VerifiedRange {
                            var: name.clone(),
                            min: r.min,
                            max: r.max,
                            proof_cert_id: r.proof_cert_id,
                        },
                    );
                } else {
                    env.remove(name);
                }
                let ty_ann = ty
                    .as_ref()
                    .map(|t| format!(": {}", type_to_rust_i64(t)))
                    .unwrap_or_default();
                let _ = writeln!(
                    out,
                    "{pad}let mut {}{ty_ann} = {val_code};",
                    sanitize_ident(name)
                );
            }
            Stmt::Assign { name, value, .. } => {
                let (val_code, val_range) = emit_expr(value, env, design_fields, metrics);
                if let Some(r) = val_range {
                    env.insert(
                        name.clone(),
                        VerifiedRange {
                            var: name.clone(),
                            min: r.min,
                            max: r.max,
                            proof_cert_id: r.proof_cert_id,
                        },
                    );
                } else {
                    env.remove(name);
                }
                let target = if design_fields.contains(name) {
                    format!("self.{}", sanitize_ident(name))
                } else {
                    sanitize_ident(name)
                };
                let _ = writeln!(out, "{pad}{target} = {val_code};");
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let (start_code, start_range) = emit_expr(start, env, design_fields, metrics);
                let (end_code, end_range) = emit_expr(end, env, design_fields, metrics);

                let (loop_var_range, max_iters) = match (start_range, end_range) {
                    (Some(sr), Some(er)) => {
                        let iters = er.max.checked_sub(sr.min).map(|d| d.max(0));
                        let var_r = er.max.checked_sub(1).and_then(|hi| {
                            if fits_i64(sr.min, hi) {
                                Some(VerifiedRange {
                                    var: var.clone(),
                                    min: sr.min,
                                    max: hi,
                                    proof_cert_id: format!(
                                        "loop-bound:{var}:[{}..={hi}]",
                                        sr.min
                                    ),
                                })
                            } else {
                                None
                            }
                        });
                        (var_r, iters)
                    }
                    _ => (None, None),
                };

                let mut assigned_vars = BTreeSet::new();
                collect_assigned_vars_in_block(body, &mut assigned_vars);

                let mut loop_env = synthesize_loop_invariants(
                    var,
                    loop_var_range.as_ref(),
                    max_iters,
                    body,
                    env,
                    &assigned_vars,
                );

                // Propagate proven loop invariants back to the post-loop environment.
                for v in &assigned_vars {
                    if let Some(inv_r) = loop_env.get(v).cloned() {
                        env.insert(v.clone(), inv_r);
                    } else {
                        env.remove(v);
                    }
                }

                let _ = writeln!(
                    out,
                    "{pad}for {} in {start_code}..{end_code} {{",
                    sanitize_ident(var)
                );
                emit_block_body(body, &mut loop_env, design_fields, metrics, out, indent + 4);
                let _ = writeln!(out, "{pad}}}");
            }
            Stmt::Return { value, .. } => {
                let (val_code, _) = emit_expr(value, env, design_fields, metrics);
                let _ = writeln!(out, "{pad}return {val_code};");
            }
            Stmt::Expr { expr, .. } => {
                let (expr_code, _) = emit_expr(expr, env, design_fields, metrics);
                let _ = writeln!(out, "{pad}{expr_code};");
            }
        }
    }

    if let Some(tail) = block.tail.as_deref() {
        let (tail_code, tail_range) = emit_expr(tail, env, design_fields, metrics);
        let _ = writeln!(out, "{pad}{tail_code}");
        tail_range
    } else {
        None
    }
}

/// Derives the proven transition environment for a Wall 2 certified `design` `on` handler.
///
/// Combines Wall 2 certified state variable intervals (`[0, cap]`) with explicit `when`
/// guard inequalities (e.g. `when from_bal >= amt` bounding `amt <= cap`) and Wall 2
/// conservation lower bounds (`amt >= -cap` when crediting a conserved `[0, cap]` state).
fn build_transition_env(
    tr: &DesignOnDecl,
    meta: Option<&DesignProofErasureMetadata>,
) -> BTreeMap<String, VerifiedRange> {
    let Some(meta) = meta else {
        return BTreeMap::new();
    };

    let mut env = meta.verified_ranges.clone();
    let guard_cert = format!("{}:guard:{}", meta.receipt_digest, tr.cmd_name);

    if let Some(guard) = &tr.guard {
        let mut min_bounds: BTreeMap<String, i128> = BTreeMap::new();
        let mut max_bounds: BTreeMap<String, i128> = BTreeMap::new();
        collect_guard_inequalities(guard, &env, &mut min_bounds, &mut max_bounds);

        // Apply any tightened bounds on already-known state variables.
        for (var, &lo) in &min_bounds {
            if env.contains_key(var) {
                tighten_var_bound(&mut env, var, Some(lo), None, &guard_cert);
            }
        }
        for (var, &hi) in &max_bounds {
            if env.contains_key(var) {
                tighten_var_bound(&mut env, var, None, Some(hi), &guard_cert);
            }
        }

        // Derive sound interval bounds for the transition command parameter (if any).
        if !tr.param_name.is_empty() {
            let mut param_min = min_bounds.get(&tr.param_name).copied();
            let param_max = max_bounds.get(&tr.param_name).copied();

            // Under a Wall 2 certified conserving design, if the guard bounds `param <= cap`
            // (e.g., `when from_bal >= amt`) and `param` updates a conserved `[0, cap]` state
            // variable, conservation + non-negativity guarantees `param >= -cap`.
            if param_min.is_none() && param_max.is_some() {
                let mut conservation_cap: Option<i128> = None;
                for (target, rhs_expr) in &tr.updates {
                    if let Some(target_range) = meta.verified_ranges.get(target) {
                        if expr_references_var(rhs_expr, &tr.param_name) {
                            conservation_cap = Some(
                                conservation_cap
                                    .map_or(target_range.max, |prev| prev.max(target_range.max)),
                            );
                        }
                    }
                }
                if let Some(cap) = conservation_cap {
                    if let Some(neg_cap) = cap.checked_neg() {
                        param_min = Some(neg_cap);
                    }
                }
            }

            if let (Some(lo), Some(hi)) = (param_min, param_max) {
                if fits_i64(lo, hi) {
                    env.insert(
                        tr.param_name.clone(),
                        VerifiedRange {
                            var: tr.param_name.clone(),
                            min: lo,
                            max: hi,
                            proof_cert_id: guard_cert,
                        },
                    );
                }
            }
        }
    }

    env
}

/// Returns `true` if `expr` references variable `needle`.
fn expr_references_var(expr: &Expr, needle: &str) -> bool {
    match expr {
        Expr::Var(v) => v == needle,
        Expr::UnaryNeg(inner)
        | Expr::UnaryNot(inner)
        | Expr::FieldAccess { target: inner, .. } => {
            expr_references_var(inner, needle)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            expr_references_var(lhs, needle) || expr_references_var(rhs, needle)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_references_var(cond, needle)
                || expr_references_var(then_expr, needle)
                || expr_references_var(else_expr, needle)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            args.iter().any(|a| expr_references_var(a, needle))
        }
        Expr::RecordLit { fields, .. } => {
            fields.iter().any(|(_, v)| expr_references_var(v, needle))
        }
        Expr::Match { scrutinee, arms } => {
            expr_references_var(scrutinee, needle)
                || arms.iter().any(|a| expr_references_var(&a.body, needle))
        }
        Expr::Block(b) => {
            b.tail
                .as_deref()
                .is_some_and(|t| expr_references_var(t, needle))
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => false,
    }
}

/// Emits nominal record and enum definitions.
fn emit_types(records: &[RecordDecl], enums: &[EnumDecl], out: &mut String) {
    for rec in records {
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        let _ = writeln!(out, "pub struct {} {{", sanitize_ident(&rec.name));
        for field in &rec.fields {
            let _ = writeln!(
                out,
                "    pub {}: {},",
                sanitize_ident(&field.name),
                type_to_rust_i64(&field.ty)
            );
        }
        let _ = writeln!(out, "}}\n");
    }

    for en in enums {
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        let _ = writeln!(out, "pub enum {} {{", sanitize_ident(&en.name));
        for variant in &en.variants {
            let _ = writeln!(out, "    {},", sanitize_ident(variant));
        }
        let _ = writeln!(out, "}}\n");
    }
}

/// Emits a Wall 2 certified `design` state machine with proof-erased transitions.
fn emit_design(
    design: &DesignDecl,
    meta: Option<&DesignProofErasureMetadata>,
    metrics: &mut ErasureMetrics,
    out: &mut String,
) {
    let struct_name = sanitize_ident(&design.name);
    let design_fields: BTreeSet<String> = design.states.iter().map(|s| s.name.clone()).collect();

    if let Some(m) = meta {
        let _ = writeln!(
            out,
            "// Wall 2 GFC1 certified design `{}` (receipt: {})",
            design.name, m.receipt_digest
        );
    }
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {struct_name} {{");
    for st in &design.states {
        let _ = writeln!(
            out,
            "    pub {}: {},",
            sanitize_ident(&st.name),
            type_to_rust_i64(&st.ty)
        );
    }
    let _ = writeln!(out, "}}\n");

    let _ = writeln!(out, "impl {struct_name} {{");
    let _ = writeln!(out, "    pub fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    for st in &design.states {
        let _ = writeln!(out, "            {}: {}i64,", sanitize_ident(&st.name), st.init);
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}\n");

    for tr in &design.transitions {
        let tr_env = build_transition_env(tr, meta);
        let method_name = sanitize_ident(&format!("on_{}", tr.cmd_name.to_lowercase()));
        let param_sig = if tr.param_name.is_empty() {
            String::new()
        } else {
            format!(
                ", {}: {}",
                sanitize_ident(&tr.param_name),
                type_to_rust_i64(&tr.param_ty)
            )
        };
        let _ = writeln!(
            out,
            "    pub fn {method_name}(&mut self{param_sig}) -> bool {{"
        );
        if let Some(guard) = &tr.guard {
            let (guard_code, _) = emit_expr(guard, &tr_env, &design_fields, metrics);
            let _ = writeln!(out, "        if !({guard_code}) {{");
            let _ = writeln!(out, "            return false;");
            let _ = writeln!(out, "        }}");
        }
        for (target, rhs_expr) in &tr.updates {
            let (rhs_code, _) = emit_expr(rhs_expr, &tr_env, &design_fields, metrics);
            let _ = writeln!(out, "        self.{} = {rhs_code};", sanitize_ident(target));
        }
        let _ = writeln!(out, "        true");
        let _ = writeln!(out, "    }}\n");
    }

    let _ = writeln!(out, "}}\n");
}

/// Emits a top-level Gift function with interval-driven proof erasure.
fn emit_function(func: &FnDecl, metrics: &mut ErasureMetrics, out: &mut String) {
    let fn_name = sanitize_ident(&func.name);
    let type_params = if func.type_params.is_empty() {
        String::new()
    } else {
        let tp: Vec<String> = func.type_params.iter().map(|t| sanitize_ident(t)).collect();
        format!("<{}>", tp.join(", "))
    };
    let params: Vec<String> = func
        .params
        .iter()
        .map(|p| format!("{}: {}", sanitize_ident(&p.name), type_to_rust_i64(&p.ty)))
        .collect();
    let ret_ty = type_to_rust_i64(&func.ret_ty);

    let _ = writeln!(
        out,
        "pub fn {fn_name}{type_params}({}) -> {ret_ty} {{",
        params.join(", ")
    );

    // Function parameters start unbounded until proven by guards or bounded loops.
    let mut env: BTreeMap<String, VerifiedRange> = BTreeMap::new();
    let empty_fields: BTreeSet<String> = BTreeSet::new();
    emit_block_body(&func.body, &mut env, &empty_fields, metrics, out, 4);

    let _ = writeln!(out, "}}\n");
}

/// Formats Stage 5 Wall 2 verification diagnostics into a deterministic error string.
fn format_stage5_errors(diags: &[crate::spine_stage5_verify::VerifyDiagnostic]) -> String {
    let mut msg = String::from("Stage 5 Wall 2 verification failed:");
    for d in diags {
        let _ = write!(
            msg,
            "\n  [{}] design `{}` transition `{}`: {} (hint: {})",
            d.code, d.design_name, d.transition, d.reason, d.fix_hint
        );
    }
    msg
}

/// Bridges Stage 5 Wall 2 verification certificates and interval analysis directly
/// into Stage 6A proof-erased Rust-0 emission and metrics.
///
/// Steps:
/// 1. Runs [`crate::spine_stage5_verify::verify_program_spine`] to certify all `design`
///    transitions and top-level `spec conserves` laws under live Wall 2 `GFC1`.
/// 2. Extracts Wall 2 `VerifiedRange` bounds per certified design and performs interval
///    analysis across function bodies (bounded `for i in a..b` loops, constants, guarded
///    branches) and `design` guarded transitions (`when from_bal >= amt`).
/// 3. Lowers every arithmetic site via [`crate::proof_erased_codegen::lower_with_proof_erasure`],
///    computing exact erasure counts, basis points (`0..=10000`), and `#![forbid(unsafe_code)]`
///    Rust 2024 source code.
pub fn analyze_and_emit_proof_erased(program: &Program) -> Result<ProofErasureReport, String> {
    // Step 1: Live Stage 5 Wall 2 GFC1 verification of all designs & conservation specs.
    let verified: VerifiedProgram =
        verify_program_spine(program).map_err(|diags| format_stage5_errors(&diags))?;

    let wall2_certified_designs = verified
        .design_certs
        .iter()
        .filter(|cert| cert.wall2_verified)
        .count();

    let design_meta_list = derive_proof_erasure_metadata(program, &verified);
    let design_meta_by_name: BTreeMap<&str, &DesignProofErasureMetadata> = design_meta_list
        .iter()
        .map(|m| (m.design_name.as_str(), m))
        .collect();

    // Step 2 & 3: Interval-driven proof-erased lowering across designs and functions.
    let mut metrics = ErasureMetrics::default();
    let mut body_out = String::new();

    emit_types(&program.records, &program.enums, &mut body_out);

    for design in &program.designs {
        let meta = design_meta_by_name.get(design.name.as_str()).copied();
        emit_design(design, meta, &mut metrics, &mut body_out);
    }

    for func in &program.functions {
        emit_function(func, &mut metrics, &mut body_out);
    }

    let erasure_ratio_bps = metrics.ratio_bps();

    let mut emitted_proof_erased_rust = String::new();
    let _ = writeln!(emitted_proof_erased_rust, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        emitted_proof_erased_rust,
        "// Stage 5->6A Wall 2 Proof-Erased Rust 2024 Emission"
    );
    let _ = writeln!(
        emitted_proof_erased_rust,
        "// Metrics: total_arith_sites={}, erased_sites={}, retained_checked_sites={}, wall2_certified_designs={}, erasure_ratio_bps={}",
        metrics.total_arith_sites,
        metrics.erased_sites,
        metrics.retained_checked_sites,
        wall2_certified_designs,
        erasure_ratio_bps
    );
    let _ = writeln!(emitted_proof_erased_rust);
    emitted_proof_erased_rust.push_str(&body_out);

    Ok(ProofErasureReport {
        total_arith_sites: metrics.total_arith_sites,
        erased_sites: metrics.erased_sites,
        retained_checked_sites: metrics.retained_checked_sites,
        wall2_certified_designs,
        erasure_ratio_bps,
        emitted_proof_erased_rust,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bounded_loop_arithmetic_erasure() {
        let src = r#"
            fn sum_bounded() -> Int {
                var acc: Int = 0;
                for i in 0..16 {
                    let term: Int = i * 2 + 1;
                    acc = acc + term;
                }
                acc
            }
        "#;

        let program = crate::parse(src).expect("bounded loop program must parse");
        let report =
            analyze_and_emit_proof_erased(&program).expect("bounded loop analysis must succeed");

        assert_eq!(report.wall2_certified_designs, 0);
        assert_eq!(report.total_arith_sites, 3);
        assert_eq!(report.erased_sites, 3);
        assert_eq!(report.retained_checked_sites, 0);
        assert_eq!(report.erasure_ratio_bps, 10_000);
        assert!(report.emitted_proof_erased_rust.starts_with("#![forbid(unsafe_code)]"));
        assert!(report.emitted_proof_erased_rust.contains("wrapping_mul"));
        assert!(report.emitted_proof_erased_rust.contains("wrapping_add"));
        assert!(!report.emitted_proof_erased_rust.contains("checked_mul"));
        assert!(!report.emitted_proof_erased_rust.contains("checked_add"));
    }

    #[test]
    fn test_wall2_certified_design_transition_erasure() {
        let src = r#"
            design TreasuryVault {
                state from_bal: Int = 1000;
                state to_bal: Int = 500;
                on Transfer(amt: Int) when from_bal >= amt {
                    from_bal = from_bal -? amt;
                    to_bal = to_bal +? amt;
                }
                spec must from_bal >= 0;
                spec must to_bal >= 0;
                spec conserves from_bal + to_bal;
            }
        "#;

        let program = crate::parse(src).expect("valid conserving design must parse");
        let report =
            analyze_and_emit_proof_erased(&program).expect("Wall 2 certified design must succeed");

        assert_eq!(report.wall2_certified_designs, 1);
        assert_eq!(report.total_arith_sites, 2);
        assert_eq!(report.erased_sites, 2);
        assert_eq!(report.retained_checked_sites, 0);
        assert_eq!(report.erasure_ratio_bps, 10_000);
        assert!(report.emitted_proof_erased_rust.contains("wrapping_sub"));
        assert!(report.emitted_proof_erased_rust.contains("wrapping_add"));
        assert!(report.emitted_proof_erased_rust.contains("gfc1v2:"));
        assert!(!report.emitted_proof_erased_rust.contains("checked_sub"));
        assert!(!report.emitted_proof_erased_rust.contains("checked_add"));
    }

    #[test]
    fn test_unguarded_parameter_arithmetic_retains_checked_ops() {
        let src = r#"
            fn unguarded_math(a: Int, b: Int) -> Int {
                let sum: Int = a + b;
                let prod: Int = sum * 3;
                prod
            }
        "#;

        let program = crate::parse(src).expect("unguarded function must parse");
        let report =
            analyze_and_emit_proof_erased(&program).expect("unguarded analysis must succeed");

        assert_eq!(report.wall2_certified_designs, 0);
        assert_eq!(report.total_arith_sites, 2);
        assert_eq!(report.erased_sites, 0);
        assert_eq!(report.retained_checked_sites, 2);
        assert_eq!(report.erasure_ratio_bps, 0);
        assert!(report.emitted_proof_erased_rust.contains("checked_add"));
        assert!(report.emitted_proof_erased_rust.contains("checked_mul"));
        assert!(!report.emitted_proof_erased_rust.contains("wrapping_add"));
        assert!(!report.emitted_proof_erased_rust.contains("wrapping_mul"));
    }

    #[test]
    fn test_leaked_transition_rejected_by_wall2() {
        let src = r#"
            design LeakingVault {
                state from_bal: Int = 1000;
                state to_bal: Int = 0;
                on Leak(amt: Int) when from_bal >= 100 {
                    from_bal = from_bal -? 100;
                    to_bal = to_bal +? 95;
                }
                spec must from_bal >= 0;
                spec must to_bal >= 0;
                spec conserves from_bal + to_bal;
            }
        "#;

        let program = crate::parse(src).expect("leaking design must parse");
        let err = analyze_and_emit_proof_erased(&program)
            .expect_err("leaking transition must be rejected by live Wall 2");

        assert!(
            err.contains("E-VER-CONSERVATION-VIOLATED"),
            "expected conservation violation diagnostic, got: {err}"
        );
        assert!(
            err.contains("LeakingVault"),
            "expected design name in error, got: {err}"
        );
    }

    #[test]
    fn test_mixed_program_computes_exact_erasure_ratio_bps() {
        let src = r#"
            design Escrow {
                state from_bal: Int = 800;
                state to_bal: Int = 200;
                on Settle(amt: Int) when from_bal >= amt {
                    from_bal = from_bal -? amt;
                    to_bal = to_bal +? amt;
                }
                spec must from_bal >= 0;
                spec must to_bal >= 0;
                spec conserves from_bal + to_bal;
            }

            fn raw_combine(x: Int, y: Int) -> Int {
                let s: Int = x + y;
                s - 1
            }
        "#;

        let program = crate::parse(src).expect("mixed program must parse");
        let report =
            analyze_and_emit_proof_erased(&program).expect("mixed program analysis must succeed");

        assert_eq!(report.wall2_certified_designs, 1);
        assert_eq!(report.total_arith_sites, 4);
        assert_eq!(report.erased_sites, 2);
        assert_eq!(report.retained_checked_sites, 2);
        assert_eq!(report.erasure_ratio_bps, 5_000);
        assert!(report.emitted_proof_erased_rust.contains("wrapping_sub"));
        assert!(report.emitted_proof_erased_rust.contains("wrapping_add"));
        assert!(report.emitted_proof_erased_rust.contains("checked_add"));
        assert!(report.emitted_proof_erased_rust.contains("checked_sub"));
    }

    #[test]
    fn test_checked_div_mod_proof_erasure_and_overflow_guard() {
        let empty_fields = BTreeSet::new();

        // Case 1: strictly positive divisor [1, 10] -> provably safe even with unbounded lhs.
        let mut env = BTreeMap::new();
        env.insert(
            "d".to_string(),
            VerifiedRange {
                var: "d".to_string(),
                min: 1,
                max: 10,
                proof_cert_id: "pos-div".to_string(),
            },
        );
        let div_expr = Expr::BinOp {
            op: BinOp::CheckedDiv,
            lhs: Box::new(Expr::Var("x".to_string())),
            rhs: Box::new(Expr::Var("d".to_string())),
        };
        let mut metrics = ErasureMetrics::default();
        let (code, _) = emit_expr(&div_expr, &env, &empty_fields, &mut metrics);
        assert_eq!(metrics.erased_sites, 1);
        assert_eq!(metrics.retained_checked_sites, 0);
        assert_eq!(code, "x.wrapping_div(d)");

        // Case 2: strictly negative divisor [-10, -1] with unbounded lhs -> retains checked_rem
        // to guard against i64::MIN % -1 overflow.
        let mut neg_env = BTreeMap::new();
        neg_env.insert(
            "d".to_string(),
            VerifiedRange {
                var: "d".to_string(),
                min: -10,
                max: -1,
                proof_cert_id: "neg-div".to_string(),
            },
        );
        let mod_expr = Expr::BinOp {
            op: BinOp::CheckedMod,
            lhs: Box::new(Expr::Var("x".to_string())),
            rhs: Box::new(Expr::Var("d".to_string())),
        };
        let mut neg_metrics = ErasureMetrics::default();
        let (neg_code, _) = emit_expr(&mod_expr, &neg_env, &empty_fields, &mut neg_metrics);
        assert_eq!(neg_metrics.erased_sites, 0);
        assert_eq!(neg_metrics.retained_checked_sites, 1);
        assert_eq!(neg_code, "x.checked_rem(d).unwrap_or(0)");

        // Case 3: strictly negative divisor [-10, -1] with lhs proven > i64::MIN -> erased.
        neg_env.insert(
            "x".to_string(),
            VerifiedRange {
                var: "x".to_string(),
                min: -100,
                max: 100,
                proof_cert_id: "bounded-x".to_string(),
            },
        );
        let mut safe_neg_metrics = ErasureMetrics::default();
        let (safe_neg_code, safe_neg_range) =
            emit_expr(&mod_expr, &neg_env, &empty_fields, &mut safe_neg_metrics);
        assert_eq!(safe_neg_metrics.erased_sites, 1);
        assert_eq!(safe_neg_metrics.retained_checked_sites, 0);
        assert_eq!(safe_neg_code, "x.wrapping_rem(d)");
        let out_r = safe_neg_range.expect("bounded mod must produce output range");
        assert_eq!((out_r.min, out_r.max), (-9, 9));
    }

    #[test]
    fn test_boolean_and_or_unary_not_guard_refinement_and_emission() {
        let empty_fields = BTreeSet::new();
        let env = BTreeMap::new();

        // `if !(d <= 0) && (x >= 0) { x /? d } else { 0 }`
        let guard = Expr::BinOp {
            op: BinOp::And,
            lhs: Box::new(Expr::UnaryNot(Box::new(Expr::BinOp {
                op: BinOp::Le,
                lhs: Box::new(Expr::Var("d".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }))),
            rhs: Box::new(Expr::BinOp {
                op: BinOp::Ge,
                lhs: Box::new(Expr::Var("x".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }),
        };
        let if_expr = Expr::If {
            cond: Box::new(guard),
            then_expr: Box::new(Expr::BinOp {
                op: BinOp::CheckedDiv,
                lhs: Box::new(Expr::Var("x".to_string())),
                rhs: Box::new(Expr::Var("d".to_string())),
            }),
            else_expr: Box::new(Expr::IntLit(0)),
        };

        let mut metrics = ErasureMetrics::default();
        let (code, _) = emit_expr(&if_expr, &env, &empty_fields, &mut metrics);
        assert_eq!(metrics.erased_sites, 1);
        assert_eq!(metrics.retained_checked_sites, 0);
        assert!(code.contains("!(d <= 0i64)"));
        assert!(code.contains("&&"));
        assert!(code.contains("x.wrapping_div(d)"));

        // `d <= 0 || (x /? d) > 0` -> short-circuit `||` proves `d >= 1` on RHS.
        let or_expr = Expr::BinOp {
            op: BinOp::Or,
            lhs: Box::new(Expr::BinOp {
                op: BinOp::Le,
                lhs: Box::new(Expr::Var("d".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            }),
            rhs: Box::new(Expr::BinOp {
                op: BinOp::Gt,
                lhs: Box::new(Expr::BinOp {
                    op: BinOp::CheckedDiv,
                    lhs: Box::new(Expr::Var("x".to_string())),
                    rhs: Box::new(Expr::Var("d".to_string())),
                }),
                rhs: Box::new(Expr::IntLit(0)),
            }),
        };
        let mut or_metrics = ErasureMetrics::default();
        let (or_code, _) = emit_expr(&or_expr, &env, &empty_fields, &mut or_metrics);
        assert_eq!(or_metrics.erased_sites, 1);
        assert_eq!(or_metrics.retained_checked_sites, 0);
        assert!(or_code.contains("||"));
        assert!(or_code.contains("x.wrapping_div(d)"));
    }
}
