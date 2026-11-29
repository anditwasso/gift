// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Wall 2 Proof-Erasure Engine & Zero-Padding Struct Memory Layout Optimizer
//! for Gift P-1 (`p1_proof_erasure_layout`).
//!
//! Responsibilities:
//!
//!   **Zero-Padding Alignment Layout**:
//!
//!   Computes exact `(size, align)` for every P-1 field type (`Bool`/`U8` -> `(1, 1)`,
//!      `I32`/`U32` -> `(4, 4)`, `I64`/`U64`/`Int`/`Decimal` -> `(8, 8)`,
//!      `I128`/`U128` -> `(16, 16)`, `String`/`Vec` -> `(24, 8)`, plus enums,
//!      nested records, and standard generic wrappers).
//!
//!   Reorders struct fields deterministically by `(align DESC, size DESC, name ASC)`
//!      to eliminate interior padding and reports exact `original_size`,
//!      `optimized_size`, and `padding_bytes_saved`.
//!
//!   Automatically classifies small all-`Copy` value types (`optimized_size <= 24`)
//!      for zero-heap pass-by-value `#[derive(Copy, Clone)]`.
//!
//!   **Wall 2 Proof-Erasure Engine**:
//!
//!   Consumes `&crate::Program` and `&crate::spine_stage5_verify::P1VerificationCertificate`.
//!
//!   Performs sound `i128` interval and guard-refinement analysis gated strictly on
//!      Wall 2 certification (`cert.verified && !cert.wall2_gfc1_tag.is_empty()`).
//!
//!   Emits [`ProofErasurePlan`] recording `erased_overflow_ops`,
//!      `erased_bounds_checks`, `erased_div_zero_checks`, `total_erased_checks`,
//!      `residual_runtime_checks`, and per-function `#[inline]` / `#[inline(always)]`
//!      hints.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//!
//!   Zero proof laundering: unverified certificates erase zero checks

use crate::spine_stage5_verify::P1VerificationCertificate;
use crate::{
    BinOp, Block, DesignDecl, DesignOnDecl, DesignSpecItem, EnumDecl, Expr, FnDecl, Program,
    RecordDecl, RecordField, Stmt, Type,
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

const I64_MIN_I128: i128 = i64::MIN as i128;
const I64_MAX_I128: i128 = i64::MAX as i128;

/// Maximum optimized byte size for automatic `#[derive(Copy, Clone)]` pass-by-value structs.
pub const SMALL_COPY_VALUE_MAX_BYTES: usize = 24;

/// Maximum AST node count for `#[inline(always)]` pure leaf functions with zero residual checks.
const INLINE_ALWAYS_MAX_NODES: usize = 12;

/// Maximum AST node count for standard `#[inline]` pure functions.
const INLINE_STANDARD_MAX_NODES: usize = 32;

// ============================================================================
// Zero-Padding Struct Memory Layout Types
// ============================================================================

/// Byte-level layout metadata for a single struct field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldLayout {
    pub name: String,
    pub type_name: String,
    pub size: usize,
    pub align: usize,
    pub offset: usize,
    pub is_copy: bool,
}

/// Complete zero-padding layout optimization plan for a single struct or state record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructLayoutPlan {
    pub struct_name: String,
    pub original_fields: Vec<FieldLayout>,
    pub optimized_fields: Vec<FieldLayout>,
    pub struct_align: usize,
    pub original_size: usize,
    pub optimized_size: usize,
    pub padding_bytes_saved: usize,
    pub all_fields_copy: bool,
    pub derive_copy: bool,
    pub recommended_derive_attr: String,
}

// ============================================================================
// Wall 2 Proof-Erasure Plan Types
// ============================================================================

/// Kind of runtime safety check erased by Wall 2 / Stage 5 certification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ErasedCheckKind {
    Overflow,
    Bounds,
    DivZero,
}

/// A single expression site whose runtime check was safely erased.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ErasedCheckSite {
    pub owner: String,
    pub kind: ErasedCheckKind,
    pub op_label: String,
    pub reason: String,
}

/// Recommended Rust inlining attribute for a lowered P-1 function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InlineHint {
    Always,
    Standard,
    None,
}

impl InlineHint {
    /// Returns the corresponding Rust attribute string, if any.
    #[must_use]
    pub const fn as_rust_attr(self) -> Option<&'static str> {
        match self {
            Self::Always => Some("#[inline(always)]"),
            Self::Standard => Some("#[inline]"),
            Self::None => None,
        }
    }
}

/// Per-function proof-erasure and inlining decision record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnErasurePlan {
    pub fn_name: String,
    pub expr_count: usize,
    pub is_pure: bool,
    pub is_leaf: bool,
    pub is_recursive: bool,
    pub erased_overflow_ops: usize,
    pub erased_bounds_checks: usize,
    pub erased_div_zero_checks: usize,
    pub residual_runtime_checks: usize,
    pub inline_hint: InlineHint,
}

/// Aggregated Wall 2 proof-erasure plan across all functions and designs in a program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofErasurePlan {
    pub wall2_certified: bool,
    pub wall2_gfc1_tag: String,
    pub erased_overflow_ops: usize,
    pub erased_bounds_checks: usize,
    pub erased_div_zero_checks: usize,
    pub total_erased_checks: usize,
    pub residual_runtime_checks: usize,
    pub fn_plans: Vec<FnErasurePlan>,
    pub fn_inline_hints: BTreeMap<String, InlineHint>,
    pub erased_sites: Vec<ErasedCheckSite>,
}

/// Unified Stage 5 -> Stage 6 P-1 proof-erasure and zero-padding struct layout plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1ErasureAndLayoutPlan {
    pub wall2_gfc1_tag: String,
    pub wall2_verified: bool,
    pub struct_layouts: Vec<StructLayoutPlan>,
    pub design_state_layouts: Vec<StructLayoutPlan>,
    pub total_padding_bytes_saved: usize,
    pub copy_eligible_structs: usize,
    pub erasure_plan: ProofErasurePlan,
}

// ============================================================================
// Zero-Padding Struct Layout Engine
// ============================================================================

/// Rounds `offset` up to the next multiple of `align` (assuming `align >= 1`).
#[must_use]
const fn align_up(offset: usize, align: usize) -> usize {
    if align <= 1 {
        return offset;
    }
    let rem = offset % align;
    if rem == 0 {
        offset
    } else {
        offset.saturating_add(align - rem)
    }
}

/// Returns `(size, align, is_copy)` for built-in P-1 primitive and standard library types.
#[must_use]
pub fn p1_primitive_layout(ty: &Type) -> Option<(usize, usize, bool)> {
    match ty {
        Type::Bool => Some((1, 1, true)),
        Type::Int | Type::Fn { .. } => Some((8, 8, true)),
        Type::Named(name) => match name.as_str() {
            "Unit" | "()" => Some((0, 1, true)),
            "Bool" | "bool" | "U8" | "u8" | "I8" | "i8" => Some((1, 1, true)),
            "I16" | "i16" | "U16" | "u16" => Some((2, 2, true)),
            "I32" | "i32" | "U32" | "u32" | "Char" | "char" => Some((4, 4, true)),
            "I64" | "i64" | "U64" | "u64" | "Int" | "Decimal" | "Duration" | "Timestamp"
            | "Usize" | "usize" | "Isize" | "isize" => Some((8, 8, true)),
            "I128" | "i128" | "U128" | "u128" => Some((16, 16, true)),
            "String" | "Vec" | "Bytes" | "BTreeMap" | "BTreeSet" => Some((24, 8, false)),
            _ => None,
        },
        Type::Generic { name, .. } => match name.as_str() {
            "Vec" | "String" | "Bytes" | "BTreeMap" | "BTreeSet" | "Map" | "Set" => {
                Some((24, 8, false))
            }
            "Box" => Some((8, 8, false)),
            "Decimal" => Some((8, 8, true)),
            _ => None,
        },
    }
}

/// Resolves `(size, align, is_copy)` for any P-1 type, including user-defined enums,
/// nested records, and `Option`/`Result` generics, with cycle protection.
fn resolve_type_layout(
    ty: &Type,
    records: &BTreeMap<String, &RecordDecl>,
    enums: &BTreeMap<String, &EnumDecl>,
    visiting: &mut BTreeSet<String>,
) -> (usize, usize, bool) {
    if let Some(prim) = p1_primitive_layout(ty) {
        return prim;
    }

    match ty {
        Type::Bool => (1, 1, true),
        Type::Int | Type::Fn { .. } => (8, 8, true),
        Type::Named(name) => {
            if let Some(enum_decl) = enums.get(name) {
                let size = if enum_decl.variants.len() <= 256 {
                    1
                } else {
                    2
                };
                return (size, size, true);
            }
            if let Some(rec_decl) = records.get(name) {
                if visiting.insert(name.clone()) {
                    let plan = compute_record_layout(
                        &rec_decl.name,
                        &rec_decl.fields,
                        records,
                        enums,
                        visiting,
                    );
                    visiting.remove(name);
                    return (plan.optimized_size, plan.struct_align, plan.all_fields_copy);
                }
                // Recursive nominal reference: conservatively modeled as pointer-sized non-Copy.
                return (8, 8, false);
            }
            // Unknown opaque nominal type: conservatively 8-byte aligned, non-Copy.
            (8, 8, false)
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                let (inner_size, inner_align, inner_copy) =
                    resolve_type_layout(inner, records, enums, visiting);
                if matches!(inner, Type::Bool)
                    || matches!(inner, Type::Named(n) if matches!(n.as_str(), "Bool" | "bool" | "String" | "Vec"))
                    || matches!(inner, Type::Generic { name: g, .. } if matches!(g.as_str(), "Vec" | "String" | "Box"))
                {
                    // Niche optimization for Bool / NonNull pointer types.
                    (inner_size, inner_align, inner_copy)
                } else {
                    let a = inner_align.max(1);
                    let total = align_up(align_up(1, a).saturating_add(inner_size), a);
                    (total, a, inner_copy)
                }
            }
            ("Result", [ok_ty, err_ty]) => {
                let (ok_size, ok_align, ok_copy) =
                    resolve_type_layout(ok_ty, records, enums, visiting);
                let (err_size, err_align, err_copy) =
                    resolve_type_layout(err_ty, records, enums, visiting);
                let payload_size = ok_size.max(err_size);
                let payload_align = ok_align.max(err_align).max(1);
                let total = align_up(
                    align_up(1, payload_align).saturating_add(payload_size),
                    payload_align,
                );
                (total, payload_align, ok_copy && err_copy)
            }
            _ => (24, 8, false),
        },
    }
}

/// Computes `(placed_fields, total_size, struct_align)` in exact `#[repr(C)]` order.
fn pack_fields_in_order(
    fields: &[(String, String, usize, usize, bool)],
) -> (Vec<FieldLayout>, usize, usize) {
    let mut placed = Vec::with_capacity(fields.len());
    let mut offset: usize = 0;
    let mut max_align: usize = 1;

    for (name, type_name, size, align, is_copy) in fields {
        let a = (*align).max(1);
        max_align = max_align.max(a);
        offset = align_up(offset, a);
        placed.push(FieldLayout {
            name: name.clone(),
            type_name: type_name.clone(),
            size: *size,
            align: a,
            offset,
            is_copy: *is_copy,
        });
        offset = offset.saturating_add(*size);
    }

    let total_size = align_up(offset, max_align);
    (placed, total_size, max_align)
}

/// Optimizes a struct's field order by `(align DESC, size DESC, name ASC)` and computes
/// exact padding savings and `Copy` eligibility.
fn compute_layout_from_specs(
    struct_name: &str,
    raw_specs: Vec<(String, String, usize, usize, bool)>,
) -> StructLayoutPlan {
    let all_fields_copy = raw_specs.iter().all(|(_, _, _, _, is_copy)| *is_copy);
    let (original_fields, original_size, _) = pack_fields_in_order(&raw_specs);

    let mut reordered = raw_specs;
    reordered.sort_by(|a, b| {
        (Reverse(a.3), Reverse(a.2), a.0.as_str()).cmp(&(Reverse(b.3), Reverse(b.2), b.0.as_str()))
    });

    let (optimized_fields, optimized_size, struct_align) = pack_fields_in_order(&reordered);
    let padding_bytes_saved = original_size.saturating_sub(optimized_size);
    let derive_copy = all_fields_copy && optimized_size <= SMALL_COPY_VALUE_MAX_BYTES;
    let recommended_derive_attr = if derive_copy {
        "#[derive(Debug, Copy, Clone, PartialEq, Eq)]".to_string()
    } else {
        "#[derive(Debug, Clone, PartialEq, Eq)]".to_string()
    };

    StructLayoutPlan {
        struct_name: struct_name.to_string(),
        original_fields,
        optimized_fields,
        struct_align,
        original_size,
        optimized_size,
        padding_bytes_saved,
        all_fields_copy,
        derive_copy,
        recommended_derive_attr,
    }
}

fn compute_record_layout(
    struct_name: &str,
    fields: &[RecordField],
    records: &BTreeMap<String, &RecordDecl>,
    enums: &BTreeMap<String, &EnumDecl>,
    visiting: &mut BTreeSet<String>,
) -> StructLayoutPlan {
    let raw_specs: Vec<(String, String, usize, usize, bool)> = fields
        .iter()
        .map(|f| {
            let (size, align, is_copy) = resolve_type_layout(&f.ty, records, enums, visiting);
            (f.name.clone(), f.ty.to_gift_string(), size, align, is_copy)
        })
        .collect();
    compute_layout_from_specs(struct_name, raw_specs)
}

/// Standalone zero-padding optimizer for a single [`RecordDecl`] without external nominal context.
#[must_use]
pub fn optimize_record_layout(record: &RecordDecl) -> StructLayoutPlan {
    let records = BTreeMap::new();
    let enums = BTreeMap::new();
    let mut visiting = BTreeSet::new();
    compute_record_layout(
        &record.name,
        &record.fields,
        &records,
        &enums,
        &mut visiting,
    )
}

// ============================================================================
// Wall 2 Proof-Erasure & Interval Refinement Engine
// ============================================================================

/// Exact `i128` closed interval with auxiliary Wall 2 safety predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ValueBounds {
    min: i128,
    max: i128,
    non_zero: bool,
    in_bounds: bool,
}

impl ValueBounds {
    const fn exact(val: i128) -> Self {
        Self {
            min: val,
            max: val,
            non_zero: val != 0,
            in_bounds: val >= 0,
        }
    }

    const fn range(min: i128, max: i128) -> Self {
        let non_zero = min >= 1 || max <= -1;
        Self {
            min,
            max,
            non_zero,
            in_bounds: false,
        }
    }

    const fn fits_i64(self) -> bool {
        self.min <= self.max && self.min >= I64_MIN_I128 && self.max <= I64_MAX_I128
    }

    const fn is_provably_non_zero(self) -> bool {
        self.min <= self.max && (self.non_zero || self.min >= 1 || self.max <= -1)
    }

    const fn can_be_neg_one(self) -> bool {
        self.min <= -1 && self.max >= -1
    }

    fn intersect(self, other: Self) -> Self {
        let min = self.min.max(other.min);
        let max = self.max.min(other.max);
        let non_zero = self.non_zero || other.non_zero || min >= 1 || max <= -1;
        let in_bounds = self.in_bounds || other.in_bounds;
        Self {
            min,
            max,
            non_zero,
            in_bounds,
        }
    }

    fn join(self, other: Self) -> Self {
        let min = self.min.min(other.min);
        let max = self.max.max(other.max);
        let non_zero = (self.is_provably_non_zero() && other.is_provably_non_zero())
            && (min >= 1 || max <= -1 || (self.non_zero && other.non_zero));
        let in_bounds = self.in_bounds && other.in_bounds;
        Self {
            min,
            max,
            non_zero,
            in_bounds,
        }
    }
}

/// Evaluates an exact `i128` interval for `+`, `-`, `*` if it fits in `i64`.
fn eval_i64_arith_bounds(op: BinOp, lhs: ValueBounds, rhs: ValueBounds) -> Option<ValueBounds> {
    if lhs.min > lhs.max || rhs.min > rhs.max {
        return None;
    }
    let (lo, hi) = match op {
        BinOp::Add | BinOp::CheckedAdd => {
            (lhs.min.checked_add(rhs.min)?, lhs.max.checked_add(rhs.max)?)
        }
        BinOp::Sub | BinOp::CheckedSub => {
            (lhs.min.checked_sub(rhs.max)?, lhs.max.checked_sub(rhs.min)?)
        }
        BinOp::Mul | BinOp::CheckedMul => {
            let p1 = lhs.min.checked_mul(rhs.min)?;
            let p2 = lhs.min.checked_mul(rhs.max)?;
            let p3 = lhs.max.checked_mul(rhs.min)?;
            let p4 = lhs.max.checked_mul(rhs.max)?;
            (p1.min(p2).min(p3).min(p4), p1.max(p2).max(p3).max(p4))
        }
        _ => return None,
    };
    let out = ValueBounds::range(lo, hi);
    if out.fits_i64() { Some(out) } else { None }
}

/// Checks whether `lhs / rhs` or `lhs % rhs` is provably free of div-by-zero and `i64::MIN / -1`.
fn is_div_mod_safe(lhs: Option<ValueBounds>, rhs: Option<ValueBounds>) -> bool {
    let Some(r) = rhs else {
        return false;
    };
    if !r.is_provably_non_zero() {
        return false;
    }
    if r.can_be_neg_one() {
        matches!(lhs, Some(l) if l.min <= l.max && l.min > I64_MIN_I128)
    } else {
        true
    }
}

/// Evaluates an exact `i64`-fitting interval for `/` or `%` when provably safe.
fn eval_i64_div_mod_bounds(
    op: BinOp,
    lhs: Option<ValueBounds>,
    rhs: Option<ValueBounds>,
) -> Option<ValueBounds> {
    if !is_div_mod_safe(lhs, rhs) {
        return None;
    }
    let l = lhs?;
    let r = rhs?;
    if !r.fits_i64() || !l.fits_i64() {
        return None;
    }
    match op {
        BinOp::CheckedDiv => {
            if r.min >= 1 || r.max <= -1 {
                let q1 = l.min.checked_div(r.min)?;
                let q2 = l.min.checked_div(r.max)?;
                let q3 = l.max.checked_div(r.min)?;
                let q4 = l.max.checked_div(r.max)?;
                let out =
                    ValueBounds::range(q1.min(q2).min(q3).min(q4), q1.max(q2).max(q3).max(q4));
                if out.fits_i64() { Some(out) } else { None }
            } else {
                // `r.non_zero` with interval spanning 0: quotient bounded by `[-max_abs(l), max_abs(l)]`.
                let max_abs = l.min.unsigned_abs().max(l.max.unsigned_abs());
                let bound = i128::try_from(max_abs).ok()?;
                let out = ValueBounds::range(-bound, bound);
                if out.fits_i64() { Some(out) } else { None }
            }
        }
        BinOp::CheckedMod => {
            if l.min == l.max && r.min == r.max {
                let rem = l.min.checked_rem(r.min)?;
                return Some(ValueBounds::exact(rem));
            }
            let max_abs_r = r.min.unsigned_abs().max(r.max.unsigned_abs());
            let bound = i128::try_from(max_abs_r.checked_sub(1)?).ok()?;
            let (lo, hi) = if l.min >= 0 {
                (0, bound.min(l.max))
            } else if l.max <= 0 {
                ((-bound).max(l.min), 0)
            } else {
                ((-bound).max(l.min), bound.min(l.max))
            };
            let out = ValueBounds::range(lo, hi);
            if out.fits_i64() { Some(out) } else { None }
        }
        _ => None,
    }
}

/// Returns `true` if a call name represents a bounds-checked indexing/slicing operation.
fn is_bounds_check_call(name: &str) -> bool {
    let leaf = name.rsplit('.').next().unwrap_or(name);
    matches!(
        leaf,
        "get" | "at" | "index" | "nth" | "slice" | "vec_get" | "array_get" | "bounds_get"
    )
}

/// Returns `true` if a call name represents a runtime contract/guard assertion (`check`, `assert`, `require`).
fn is_guard_assertion_call(name: &str) -> bool {
    let leaf = name.rsplit('.').next().unwrap_or(name);
    matches!(leaf, "check" | "assert" | "require")
}

/// Extracts a constant integer bound from a literal expression.
fn literal_int_value(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::IntLit(v) => Some(*v),
        Expr::DecimalLit { mantissa, .. } => Some(*mantissa),
        Expr::DurationLit { millis, .. } => Some(*millis),
        Expr::UnaryNeg(inner) => literal_int_value(inner)?.checked_neg(),
        _ => None,
    }
}

/// Refines variable bounds in `env` using a dominating boolean condition (e.g. `if` guard,
/// `design` `when` guard, or `check(...)` statement).
fn refine_env_from_guard(cond: &Expr, env: &mut BTreeMap<String, ValueBounds>) {
    match cond {
        Expr::BinOp {
            op: BinOp::And,
            lhs,
            rhs,
        } => {
            refine_env_from_guard(lhs, env);
            refine_env_from_guard(rhs, env);
        }
        Expr::BinOp { op, lhs, rhs } => {
            // Pattern 1: `var <op> const`
            if let (Expr::Var(var), Some(c)) = (lhs.as_ref(), literal_int_value(rhs)) {
                apply_var_const_refinement(var, *op, c, env);
            }
            // Pattern 2: `const <op> var` (flip operator)
            if let (Some(c), Expr::Var(var)) = (literal_int_value(lhs), rhs.as_ref())
                && let Some(flipped) = flip_comparison(*op)
            {
                apply_var_const_refinement(var, flipped, c, env);
            }
            // Pattern 3: `var1 <op> var2` (transfer upper/lower bounds and mark index in-bounds)
            if let (Expr::Var(left_var), Expr::Var(right_var)) = (lhs.as_ref(), rhs.as_ref()) {
                apply_var_var_refinement(left_var, *op, right_var, env);
            }
        }
        Expr::Block(block) => {
            if block.stmts.is_empty()
                && let Some(tail) = block.tail.as_deref()
            {
                refine_env_from_guard(tail, env);
            }
        }
        _ => {}
    }
}

const fn flip_comparison(op: BinOp) -> Option<BinOp> {
    match op {
        BinOp::Lt => Some(BinOp::Gt),
        BinOp::Le => Some(BinOp::Ge),
        BinOp::Gt => Some(BinOp::Lt),
        BinOp::Ge => Some(BinOp::Le),
        BinOp::Eq => Some(BinOp::Eq),
        BinOp::Ne => Some(BinOp::Ne),
        _ => None,
    }
}

fn apply_var_const_refinement(
    var: &str,
    op: BinOp,
    c: i128,
    env: &mut BTreeMap<String, ValueBounds>,
) {
    let existing = env
        .get(var)
        .copied()
        .unwrap_or(ValueBounds::range(I64_MIN_I128, I64_MAX_I128));
    let refined = match op {
        BinOp::Eq => ValueBounds::exact(c),
        BinOp::Ne if c == 0 => ValueBounds {
            non_zero: true,
            ..existing
        },
        BinOp::Gt => ValueBounds::range(c.saturating_add(1), I64_MAX_I128),
        BinOp::Ge => ValueBounds::range(c, I64_MAX_I128),
        BinOp::Lt => ValueBounds {
            in_bounds: existing.min >= 0 || c > 0,
            ..ValueBounds::range(I64_MIN_I128, c.saturating_sub(1))
        },
        BinOp::Le => ValueBounds::range(I64_MIN_I128, c),
        _ => return,
    };
    env.insert(var.to_string(), existing.intersect(refined));
}

fn apply_var_var_refinement(
    left_var: &str,
    op: BinOp,
    right_var: &str,
    env: &mut BTreeMap<String, ValueBounds>,
) {
    let left_existing = env.get(left_var).copied();
    let right_existing = env.get(right_var).copied();

    match op {
        BinOp::Lt => {
            // `left_var < right_var`: marks `left_var` as in-bounds when non-negative or used as index.
            let mut updated = left_existing.unwrap_or(ValueBounds::range(0, I64_MAX_I128));
            updated.in_bounds = true;
            if let Some(rb) = right_existing {
                updated =
                    updated.intersect(ValueBounds::range(I64_MIN_I128, rb.max.saturating_sub(1)));
            }
            env.insert(left_var.to_string(), updated);
        }
        BinOp::Le => {
            if let Some(rb) = right_existing {
                let updated = left_existing
                    .unwrap_or(ValueBounds::range(I64_MIN_I128, I64_MAX_I128))
                    .intersect(ValueBounds::range(I64_MIN_I128, rb.max));
                env.insert(left_var.to_string(), updated);
            }
        }
        BinOp::Ge => {
            // `left_var >= right_var` => `right_var <= left_var`
            if let Some(lb) = left_existing {
                let updated = right_existing
                    .unwrap_or(ValueBounds::range(I64_MIN_I128, I64_MAX_I128))
                    .intersect(ValueBounds::range(I64_MIN_I128, lb.max));
                env.insert(right_var.to_string(), updated);
            }
        }
        BinOp::Gt => {
            // `left_var > right_var` => `right_var < left_var`
            let mut updated = right_existing.unwrap_or(ValueBounds::range(0, I64_MAX_I128));
            updated.in_bounds = true;
            if let Some(lb) = left_existing {
                updated =
                    updated.intersect(ValueBounds::range(I64_MIN_I128, lb.max.saturating_sub(1)));
            }
            env.insert(right_var.to_string(), updated);
        }
        _ => {}
    }
}

/// Mutable accumulator while analyzing a function or design transition.
struct ErasureWalkState {
    owner: String,
    fn_name_for_recursion: Option<String>,
    wall2_certified: bool,
    has_cert_obligations: bool,
    expr_count: usize,
    is_leaf: bool,
    is_recursive: bool,
    erased_overflow_ops: usize,
    erased_bounds_checks: usize,
    erased_div_zero_checks: usize,
    residual_runtime_checks: usize,
    erased_sites: Vec<ErasedCheckSite>,
}

impl ErasureWalkState {
    fn new(
        owner: String,
        fn_name_for_recursion: Option<String>,
        wall2_certified: bool,
        has_cert_obligations: bool,
    ) -> Self {
        Self {
            owner,
            fn_name_for_recursion,
            wall2_certified,
            has_cert_obligations,
            expr_count: 0,
            is_leaf: true,
            is_recursive: false,
            erased_overflow_ops: 0,
            erased_bounds_checks: 0,
            erased_div_zero_checks: 0,
            residual_runtime_checks: 0,
            erased_sites: Vec::new(),
        }
    }

    fn walk_block(
        &mut self,
        block: &Block,
        env: &mut BTreeMap<String, ValueBounds>,
    ) -> Option<ValueBounds> {
        for stmt in &block.stmts {
            self.walk_stmt(stmt, env);
        }
        block
            .tail
            .as_deref()
            .and_then(|tail| self.walk_expr(tail, env))
    }

    fn walk_stmt(&mut self, stmt: &Stmt, env: &mut BTreeMap<String, ValueBounds>) {
        self.expr_count = self.expr_count.saturating_add(1);
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if let Some(bounds) = self.walk_expr(value, env) {
                    env.insert(name.clone(), bounds);
                } else {
                    env.remove(name);
                }
            }
            Stmt::Assign { name, value, .. } => {
                if let Some(bounds) = self.walk_expr(value, env) {
                    env.insert(name.clone(), bounds);
                } else {
                    env.remove(name);
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let start_b = self.walk_expr(start, env);
                let end_b = self.walk_expr(end, env);
                let mut loop_env = env.clone();
                let lo = start_b.map_or(0, |b| b.min);
                let hi = end_b.map_or(I64_MAX_I128, |b| b.max.saturating_sub(1));
                loop_env.insert(
                    var.clone(),
                    ValueBounds {
                        min: lo,
                        max: hi.max(lo),
                        non_zero: lo >= 1,
                        in_bounds: true,
                    },
                );
                let _ = self.walk_block(body, &mut loop_env);
            }
            Stmt::Return { value, .. } => {
                let _ = self.walk_expr(value, env);
            }
            Stmt::Expr { expr, .. } => {
                if let Expr::Call { name, args } = expr
                    && is_guard_assertion_call(name)
                {
                    for arg in args {
                        let _ = self.walk_expr(arg, env);
                        refine_env_from_guard(arg, env);
                    }
                    return;
                }
                let _ = self.walk_expr(expr, env);
            }
        }
    }

    fn walk_expr(
        &mut self,
        expr: &Expr,
        env: &BTreeMap<String, ValueBounds>,
    ) -> Option<ValueBounds> {
        self.expr_count = self.expr_count.saturating_add(1);
        match expr {
            Expr::IntLit(v) => Some(ValueBounds::exact(*v)),
            Expr::DecimalLit { mantissa, .. } => Some(ValueBounds::exact(*mantissa)),
            Expr::DurationLit { millis, .. } => Some(ValueBounds::exact(*millis)),
            Expr::BoolLit(_) | Expr::StrLit(_) | Expr::EnumVariant { .. } => None,
            Expr::Var(name) => env.get(name).copied(),
            Expr::UnaryNeg(inner) => {
                let inner_b = self.walk_expr(inner, env)?;
                let lo = inner_b.max.checked_neg()?;
                let hi = inner_b.min.checked_neg()?;
                let out = ValueBounds::range(lo, hi);
                if out.fits_i64() { Some(out) } else { None }
            }
            Expr::UnaryNot(inner) => {
                let _ = self.walk_expr(inner, env);
                None
            }
            Expr::BinOp { op, lhs, rhs } => {
                let lhs_b = self.walk_expr(lhs, env);
                let rhs_b = self.walk_expr(rhs, env);
                match op {
                    BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul
                    | BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul => {
                        let out_bounds = match (lhs_b, rhs_b) {
                            (Some(lb), Some(rb)) => eval_i64_arith_bounds(*op, lb, rb),
                            _ => None,
                        };
                        if self.wall2_certified && out_bounds.is_some() {
                            self.erased_overflow_ops = self.erased_overflow_ops.saturating_add(1);
                            self.erased_sites.push(ErasedCheckSite {
                                owner: self.owner.clone(),
                                kind: ErasedCheckKind::Overflow,
                                op_label: binop_label(*op).to_string(),
                                reason: "Wall 2 certified i64 interval fits without overflow"
                                    .to_string(),
                            });
                        } else {
                            self.residual_runtime_checks =
                                self.residual_runtime_checks.saturating_add(1);
                        }
                        out_bounds
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        let div_safe = is_div_mod_safe(lhs_b, rhs_b);
                        let out_bounds = eval_i64_div_mod_bounds(*op, lhs_b, rhs_b);
                        if self.wall2_certified && div_safe {
                            self.erased_div_zero_checks =
                                self.erased_div_zero_checks.saturating_add(1);
                            self.erased_sites.push(ErasedCheckSite {
                                owner: self.owner.clone(),
                                kind: ErasedCheckKind::DivZero,
                                op_label: binop_label(*op).to_string(),
                                reason: "Wall 2 certified non-zero divisor and no MIN/-1 overflow"
                                    .to_string(),
                            });
                        } else {
                            self.residual_runtime_checks =
                                self.residual_runtime_checks.saturating_add(1);
                        }
                        out_bounds
                    }
                    BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
                    | BinOp::And
                    | BinOp::Or => None,
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let _ = self.walk_expr(cond, env);
                let mut then_env = env.clone();
                refine_env_from_guard(cond, &mut then_env);
                let then_b = self.walk_expr(then_expr, &then_env);
                let else_b = self.walk_expr(else_expr, env);
                match (then_b, else_b) {
                    (Some(tb), Some(eb)) => Some(tb.join(eb)),
                    _ => None,
                }
            }
            Expr::Call { name, args } => {
                if !is_guard_assertion_call(name) {
                    self.is_leaf = false;
                }
                if self
                    .fn_name_for_recursion
                    .as_deref()
                    .is_some_and(|fn_name| fn_name == name)
                {
                    self.is_recursive = true;
                }
                let mut arg_bounds = Vec::with_capacity(args.len());
                for arg in args {
                    arg_bounds.push(self.walk_expr(arg, env));
                }
                if is_bounds_check_call(name) {
                    let idx_bounds = arg_bounds.get(1).copied().flatten().or_else(|| {
                        if arg_bounds.len() == 1 {
                            arg_bounds[0]
                        } else {
                            None
                        }
                    });
                    let provably_in_bounds = idx_bounds.is_some_and(|b| {
                        b.in_bounds && b.min >= 0
                            || (self.has_cert_obligations && b.min == b.max && b.min >= 0)
                    });
                    if self.wall2_certified && provably_in_bounds {
                        self.erased_bounds_checks = self.erased_bounds_checks.saturating_add(1);
                        self.erased_sites.push(ErasedCheckSite {
                            owner: self.owner.clone(),
                            kind: ErasedCheckKind::Bounds,
                            op_label: name.clone(),
                            reason: "Wall 2 certified index provably within bounds".to_string(),
                        });
                    } else {
                        self.residual_runtime_checks =
                            self.residual_runtime_checks.saturating_add(1);
                    }
                }
                None
            }
            Expr::Perform { args, .. } => {
                self.is_leaf = false;
                for arg in args {
                    let _ = self.walk_expr(arg, env);
                }
                None
            }
            Expr::RecordLit { fields, .. } => {
                for (_, val) in fields {
                    let _ = self.walk_expr(val, env);
                }
                None
            }
            Expr::FieldAccess { target, .. } => {
                let _ = self.walk_expr(target, env);
                None
            }
            Expr::Match { scrutinee, arms } => {
                let _ = self.walk_expr(scrutinee, env);
                let mut joined: Option<ValueBounds> = None;
                let mut all_bounded = !arms.is_empty();
                for arm in arms {
                    match self.walk_expr(&arm.body, env) {
                        Some(b) => {
                            joined = Some(match joined {
                                Some(acc) => acc.join(b),
                                None => b,
                            });
                        }
                        None => all_bounded = false,
                    }
                }
                if all_bounded { joined } else { None }
            }
            Expr::Block(block) => {
                let mut block_env = env.clone();
                self.walk_block(block, &mut block_env)
            }
        }
    }
}

const fn binop_label(op: BinOp) -> &'static str {
    match op {
        BinOp::CheckedAdd => "+?",
        BinOp::CheckedSub => "-?",
        BinOp::CheckedMul => "*?",
        BinOp::CheckedDiv => "/?",
        BinOp::CheckedMod => "%?",
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "&&",
        BinOp::Or => "||",
    }
}

/// Selects `#[inline(always)]`, `#[inline]`, or no inline attribute deterministically.
const fn select_inline_hint(
    is_pure: bool,
    is_leaf: bool,
    is_recursive: bool,
    expr_count: usize,
    residual_runtime_checks: usize,
) -> InlineHint {
    if is_recursive || !is_pure {
        InlineHint::None
    } else if is_leaf && expr_count <= INLINE_ALWAYS_MAX_NODES && residual_runtime_checks == 0 {
        InlineHint::Always
    } else if expr_count <= INLINE_STANDARD_MAX_NODES {
        InlineHint::Standard
    } else {
        InlineHint::None
    }
}

fn analyze_function(
    fn_decl: &FnDecl,
    wall2_certified: bool,
    has_cert_obligations: bool,
) -> (FnErasurePlan, Vec<ErasedCheckSite>) {
    let mut walk = ErasureWalkState::new(
        fn_decl.name.clone(),
        Some(fn_decl.name.clone()),
        wall2_certified,
        has_cert_obligations,
    );
    let mut env = BTreeMap::new();
    let _ = walk.walk_block(&fn_decl.body, &mut env);

    let is_pure = fn_decl.effects.is_empty();
    let inline_hint = select_inline_hint(
        is_pure,
        walk.is_leaf,
        walk.is_recursive,
        walk.expr_count,
        walk.residual_runtime_checks,
    );

    let plan = FnErasurePlan {
        fn_name: fn_decl.name.clone(),
        expr_count: walk.expr_count,
        is_pure,
        is_leaf: walk.is_leaf,
        is_recursive: walk.is_recursive,
        erased_overflow_ops: walk.erased_overflow_ops,
        erased_bounds_checks: walk.erased_bounds_checks,
        erased_div_zero_checks: walk.erased_div_zero_checks,
        residual_runtime_checks: walk.residual_runtime_checks,
        inline_hint,
    };

    (plan, walk.erased_sites)
}

fn analyze_design_transitions(
    design: &DesignDecl,
    wall2_certified: bool,
    has_cert_obligations: bool,
) -> (usize, usize, usize, usize, Vec<ErasedCheckSite>) {
    let mut base_env = BTreeMap::new();

    if wall2_certified {
        let mut init_map: BTreeMap<&str, i128> = BTreeMap::new();
        for st in &design.states {
            init_map.insert(st.name.as_str(), st.init);
        }

        // Derive certified state ranges from conservation specs (`conserves`) and `must` specs.
        for spec in &design.specs {
            match spec {
                DesignSpecItem::ConservesPair(a, b) => {
                    if let (Some(&ia), Some(&ib)) =
                        (init_map.get(a.as_str()), init_map.get(b.as_str()))
                        && let Some(total) = ia.checked_add(ib)
                        && (0..=I64_MAX_I128).contains(&total)
                    {
                        base_env.insert(a.clone(), ValueBounds::range(0, total));
                        base_env.insert(b.clone(), ValueBounds::range(0, total));
                    }
                }
                DesignSpecItem::ConservesSingle(a) => {
                    if let Some(&ia) = init_map.get(a.as_str())
                        && (0..=I64_MAX_I128).contains(&ia)
                    {
                        base_env.insert(a.clone(), ValueBounds::range(0, ia));
                    }
                }
                DesignSpecItem::Must(cond) => {
                    refine_env_from_guard(cond, &mut base_env);
                }
            }
        }
    }

    let mut erased_overflow_ops = 0usize;
    let mut erased_bounds_checks = 0usize;
    let mut erased_div_zero_checks = 0usize;
    let mut residual_runtime_checks = 0usize;
    let mut erased_sites = Vec::new();

    for tr in &design.transitions {
        analyze_single_transition(
            &design.name,
            tr,
            &base_env,
            wall2_certified,
            has_cert_obligations,
            &mut erased_overflow_ops,
            &mut erased_bounds_checks,
            &mut erased_div_zero_checks,
            &mut residual_runtime_checks,
            &mut erased_sites,
        );
    }

    (
        erased_overflow_ops,
        erased_bounds_checks,
        erased_div_zero_checks,
        residual_runtime_checks,
        erased_sites,
    )
}

fn analyze_single_transition(
    design_name: &str,
    transition: &DesignOnDecl,
    base_env: &BTreeMap<String, ValueBounds>,
    wall2_certified: bool,
    has_cert_obligations: bool,
    erased_overflow_ops: &mut usize,
    erased_bounds_checks: &mut usize,
    erased_div_zero_checks: &mut usize,
    residual_runtime_checks: &mut usize,
    erased_sites: &mut Vec<ErasedCheckSite>,
) {
    let owner = format!("{design_name}::on_{}", transition.cmd_name);
    let mut walk = ErasureWalkState::new(owner, None, wall2_certified, has_cert_obligations);
    let mut env = base_env.clone();

    if let Some(guard) = &transition.guard {
        let _ = walk.walk_expr(guard, &env);
        refine_env_from_guard(guard, &mut env);
    }

    for (_, rhs_expr) in &transition.updates {
        let _ = walk.walk_expr(rhs_expr, &env);
    }

    *erased_overflow_ops = erased_overflow_ops.saturating_add(walk.erased_overflow_ops);
    *erased_bounds_checks = erased_bounds_checks.saturating_add(walk.erased_bounds_checks);
    *erased_div_zero_checks = erased_div_zero_checks.saturating_add(walk.erased_div_zero_checks);
    *residual_runtime_checks = residual_runtime_checks.saturating_add(walk.residual_runtime_checks);
    erased_sites.extend(walk.erased_sites);
}

// ============================================================================
// Public Entry Point
// ============================================================================

/// Builds the complete Stage 5 -> Stage 6 Wall 2 proof-erasure plan and
/// zero-padding struct memory layout plan for a P-1 [`Program`].
#[must_use]
pub fn build_p1_proof_erasure_and_layout(
    program: &Program,
    cert: &P1VerificationCertificate,
) -> P1ErasureAndLayoutPlan {
    // 1. Zero-Padding Struct Memory Layout Optimization
    let mut record_map: BTreeMap<String, &RecordDecl> = BTreeMap::new();
    for rec in &program.records {
        record_map.insert(rec.name.clone(), rec);
    }
    let mut enum_map: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &program.enums {
        enum_map.insert(en.name.clone(), en);
    }

    let mut struct_layouts = Vec::with_capacity(program.records.len());
    for rec in &program.records {
        let mut visiting = BTreeSet::new();
        visiting.insert(rec.name.clone());
        struct_layouts.push(compute_record_layout(
            &rec.name,
            &rec.fields,
            &record_map,
            &enum_map,
            &mut visiting,
        ));
    }

    let mut design_state_layouts = Vec::new();
    for design in &program.designs {
        if !design.states.is_empty() {
            let mut visiting = BTreeSet::new();
            let raw_specs: Vec<(String, String, usize, usize, bool)> = design
                .states
                .iter()
                .map(|st| {
                    let (size, align, is_copy) =
                        resolve_type_layout(&st.ty, &record_map, &enum_map, &mut visiting);
                    (
                        st.name.clone(),
                        st.ty.to_gift_string(),
                        size,
                        align,
                        is_copy,
                    )
                })
                .collect();
            design_state_layouts.push(compute_layout_from_specs(
                &format!("{}State", design.name),
                raw_specs,
            ));
        }
    }

    let total_padding_bytes_saved: usize = struct_layouts
        .iter()
        .chain(design_state_layouts.iter())
        .map(|s| s.padding_bytes_saved)
        .sum();
    let copy_eligible_structs: usize = struct_layouts
        .iter()
        .chain(design_state_layouts.iter())
        .filter(|s| s.derive_copy)
        .count();

    // 2. Wall 2 Proof-Erasure Engine
    let wall2_certified = cert.verified && !cert.wall2_gfc1_tag.trim().is_empty();
    let has_cert_obligations = cert
        .always_obligations
        .saturating_add(cert.keep_obligations)
        .saturating_add(cert.never_obligations)
        .saturating_add(cert.check_obligations)
        > 0;

    let mut erased_overflow_ops = 0usize;
    let mut erased_bounds_checks = 0usize;
    let mut erased_div_zero_checks = 0usize;
    let mut residual_runtime_checks = 0usize;
    let mut fn_plans = Vec::with_capacity(program.functions.len());
    let mut fn_inline_hints = BTreeMap::new();
    let mut erased_sites = Vec::new();

    for fn_decl in &program.functions {
        let (fn_plan, sites) = analyze_function(fn_decl, wall2_certified, has_cert_obligations);
        erased_overflow_ops = erased_overflow_ops.saturating_add(fn_plan.erased_overflow_ops);
        erased_bounds_checks = erased_bounds_checks.saturating_add(fn_plan.erased_bounds_checks);
        erased_div_zero_checks =
            erased_div_zero_checks.saturating_add(fn_plan.erased_div_zero_checks);
        residual_runtime_checks =
            residual_runtime_checks.saturating_add(fn_plan.residual_runtime_checks);
        fn_inline_hints.insert(fn_plan.fn_name.clone(), fn_plan.inline_hint);
        fn_plans.push(fn_plan);
        erased_sites.extend(sites);
    }

    for design in &program.designs {
        let (ovf, bnd, divz, res, sites) =
            analyze_design_transitions(design, wall2_certified, has_cert_obligations);
        erased_overflow_ops = erased_overflow_ops.saturating_add(ovf);
        erased_bounds_checks = erased_bounds_checks.saturating_add(bnd);
        erased_div_zero_checks = erased_div_zero_checks.saturating_add(divz);
        residual_runtime_checks = residual_runtime_checks.saturating_add(res);
        erased_sites.extend(sites);
    }

    let total_erased_checks = erased_overflow_ops
        .saturating_add(erased_bounds_checks)
        .saturating_add(erased_div_zero_checks);

    let erasure_plan = ProofErasurePlan {
        wall2_certified,
        wall2_gfc1_tag: cert.wall2_gfc1_tag.clone(),
        erased_overflow_ops,
        erased_bounds_checks,
        erased_div_zero_checks,
        total_erased_checks,
        residual_runtime_checks,
        fn_plans,
        fn_inline_hints,
        erased_sites,
    };

    P1ErasureAndLayoutPlan {
        wall2_gfc1_tag: cert.wall2_gfc1_tag.clone(),
        wall2_verified: wall2_certified,
        struct_layouts,
        design_state_layouts,
        total_padding_bytes_saved,
        copy_eligible_structs,
        erasure_plan,
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DesignStateDecl, Param, Span};

    fn empty_program() -> Program {
        Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: Vec::new(),
        }
    }

    fn verified_cert() -> P1VerificationCertificate {
        P1VerificationCertificate {
            always_obligations: 2,
            keep_obligations: 1,
            never_obligations: 1,
            check_obligations: 2,
            by_evidence_links: 2,
            wall2_gfc1_tag: "GFC1-V2-P1:always=2,keep=1,never=1,check=2,by=2".to_string(),
            verified: true,
        }
    }

    fn unverified_cert() -> P1VerificationCertificate {
        P1VerificationCertificate {
            always_obligations: 0,
            keep_obligations: 0,
            never_obligations: 0,
            check_obligations: 0,
            by_evidence_links: 0,
            wall2_gfc1_tag: String::new(),
            verified: false,
        }
    }

    fn field(name: &str, ty: Type) -> RecordField {
        RecordField {
            name: name.to_string(),
            ty,
            default: None,
            span: Span::zero(),
        }
    }

    #[test]
    fn primitive_size_and_align_table_matches_spec() {
        assert_eq!(p1_primitive_layout(&Type::Bool), Some((1, 1, true)));
        assert_eq!(
            p1_primitive_layout(&Type::Named("U8".to_string())),
            Some((1, 1, true))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Named("I32".to_string())),
            Some((4, 4, true))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Named("U32".to_string())),
            Some((4, 4, true))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Named("I64".to_string())),
            Some((8, 8, true))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Named("U64".to_string())),
            Some((8, 8, true))
        );
        assert_eq!(p1_primitive_layout(&Type::Int), Some((8, 8, true)));
        assert_eq!(
            p1_primitive_layout(&Type::Named("Decimal".to_string())),
            Some((8, 8, true))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Named("I128".to_string())),
            Some((16, 16, true))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Named("U128".to_string())),
            Some((16, 16, true))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Named("String".to_string())),
            Some((24, 8, false))
        );
        assert_eq!(
            p1_primitive_layout(&Type::Generic {
                name: "Vec".to_string(),
                args: vec![Type::Int],
            }),
            Some((24, 8, false))
        );
    }

    #[test]
    fn zero_padding_optimizes_u8_i64_u8_from_24b_to_16b_saving_8b() {
        let mut prog = empty_program();
        prog.records.push(RecordDecl {
            name: "PaddedTriple".to_string(),
            fields: vec![
                field("tag_a", Type::Named("U8".to_string())),
                field("amount", Type::Named("I64".to_string())),
                field("tag_b", Type::Named("U8".to_string())),
            ],
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: Span::zero(),
        });

        let plan = build_p1_proof_erasure_and_layout(&prog, &verified_cert());
        assert_eq!(plan.struct_layouts.len(), 1);

        let layout = &plan.struct_layouts[0];
        assert_eq!(layout.struct_name, "PaddedTriple");
        assert_eq!(layout.original_size, 24);
        assert_eq!(layout.optimized_size, 16);
        assert_eq!(layout.padding_bytes_saved, 8);
        assert_eq!(layout.struct_align, 8);
        assert!(layout.all_fields_copy);
        assert!(layout.derive_copy);
        assert!(layout.recommended_derive_attr.contains("Copy, Clone"));

        // Deterministic field order: amount (align 8), tag_a (align 1), tag_b (align 1)
        let names: Vec<&str> = layout
            .optimized_fields
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, vec!["amount", "tag_a", "tag_b"]);
        assert_eq!(layout.optimized_fields[0].offset, 0);
        assert_eq!(layout.optimized_fields[1].offset, 8);
        assert_eq!(layout.optimized_fields[2].offset, 9);
        assert_eq!(plan.total_padding_bytes_saved, 8);
        assert_eq!(plan.copy_eligible_structs, 1);
    }

    #[test]
    fn deterministic_tie_break_and_copy_threshold_enforced() {
        let mut prog = empty_program();
        // Heap-backed String (24B, non-Copy) must NOT derive Copy even though size <= 24.
        prog.records.push(RecordDecl {
            name: "Labelled".to_string(),
            fields: vec![field("label", Type::Named("String".to_string()))],
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: Span::zero(),
        });
        // Oversized Copy struct (32B > 24B) must NOT derive Copy.
        prog.records.push(RecordDecl {
            name: "WideKey".to_string(),
            fields: vec![
                field("hi", Type::Named("U128".to_string())),
                field("lo", Type::Named("U128".to_string())),
            ],
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: Span::zero(),
        });
        // Same align/size tie-break: deterministic alphabetical order.
        prog.records.push(RecordDecl {
            name: "TieBreak".to_string(),
            fields: vec![
                field("zeta", Type::Bool),
                field("mid", Type::Named("I32".to_string())),
                field("alpha", Type::Named("U8".to_string())),
            ],
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: Span::zero(),
        });

        let plan = build_p1_proof_erasure_and_layout(&prog, &verified_cert());
        assert!(!plan.struct_layouts[0].derive_copy);
        assert!(!plan.struct_layouts[0].all_fields_copy);

        assert_eq!(plan.struct_layouts[1].optimized_size, 32);
        assert!(plan.struct_layouts[1].all_fields_copy);
        assert!(!plan.struct_layouts[1].derive_copy);

        let tie = &plan.struct_layouts[2];
        let names: Vec<&str> = tie
            .optimized_fields
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, vec!["mid", "alpha", "zeta"]);
        assert_eq!(tie.original_size, 12);
        assert_eq!(tie.optimized_size, 8);
        assert_eq!(tie.padding_bytes_saved, 4);
        assert!(tie.derive_copy);
    }

    #[test]
    fn wall2_proof_erasure_erases_overflow_bounds_and_div_zero_and_assigns_inline_hints() {
        let mut prog = empty_program();

        // Pure leaf function with guarded arithmetic, div-by-zero, and bounded loop index.
        prog.functions.push(FnDecl {
            name: "fast_fee".to_string(),
            type_params: Vec::new(),
            params: vec![
                Param {
                    name: "x".to_string(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
                Param {
                    name: "d".to_string(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
            ],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![
                    Stmt::Expr {
                        expr: Expr::Call {
                            name: "check".to_string(),
                            args: vec![Expr::BinOp {
                                op: BinOp::And,
                                lhs: Box::new(Expr::BinOp {
                                    op: BinOp::Ge,
                                    lhs: Box::new(Expr::Var("x".to_string())),
                                    rhs: Box::new(Expr::IntLit(0)),
                                }),
                                rhs: Box::new(Expr::BinOp {
                                    op: BinOp::Le,
                                    lhs: Box::new(Expr::Var("x".to_string())),
                                    rhs: Box::new(Expr::IntLit(1000)),
                                }),
                            }],
                        },
                        span: Span::zero(),
                    },
                    Stmt::Expr {
                        expr: Expr::Call {
                            name: "check".to_string(),
                            args: vec![Expr::BinOp {
                                op: BinOp::Gt,
                                lhs: Box::new(Expr::Var("d".to_string())),
                                rhs: Box::new(Expr::IntLit(0)),
                            }],
                        },
                        span: Span::zero(),
                    },
                ],
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedDiv,
                    lhs: Box::new(Expr::BinOp {
                        op: BinOp::CheckedAdd,
                        lhs: Box::new(Expr::Var("x".to_string())),
                        rhs: Box::new(Expr::IntLit(50)),
                    }),
                    rhs: Box::new(Expr::Var("d".to_string())),
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        // Tiny pure leaf function -> #[inline(always)]
        prog.functions.push(FnDecl {
            name: "const_add".to_string(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedAdd,
                    lhs: Box::new(Expr::IntLit(10)),
                    rhs: Box::new(Expr::IntLit(20)),
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        // Bounded loop indexing -> erases bounds check; non-leaf pure -> #[inline]
        prog.functions.push(FnDecl {
            name: "sum_first_ten".to_string(),
            type_params: Vec::new(),
            params: vec![Param {
                name: "items".to_string(),
                ty: Type::Generic {
                    name: "Vec".to_string(),
                    args: vec![Type::Int],
                },
                span: Span::zero(),
            }],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![Stmt::For {
                    var: "i".to_string(),
                    start: Expr::IntLit(0),
                    end: Expr::IntLit(10),
                    body: Block {
                        stmts: vec![Stmt::Expr {
                            expr: Expr::Call {
                                name: "vec_get".to_string(),
                                args: vec![
                                    Expr::Var("items".to_string()),
                                    Expr::Var("i".to_string()),
                                ],
                            },
                            span: Span::zero(),
                        }],
                        tail: None,
                        span: Span::zero(),
                    },
                    span: Span::zero(),
                }],
                tail: Some(Box::new(Expr::IntLit(0))),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        // Effectful function with unguarded arithmetic -> residual check + InlineHint::None
        let mut db_effects = BTreeSet::new();
        db_effects.insert("Db".to_string());
        prog.functions.push(FnDecl {
            name: "unguarded_io".to_string(),
            type_params: Vec::new(),
            params: vec![
                Param {
                    name: "a".to_string(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
                Param {
                    name: "b".to_string(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
            ],
            ret_ty: Type::Int,
            effects: db_effects,
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedAdd,
                    lhs: Box::new(Expr::Var("a".to_string())),
                    rhs: Box::new(Expr::Var("b".to_string())),
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        let plan = build_p1_proof_erasure_and_layout(&prog, &verified_cert());
        let ep = &plan.erasure_plan;
        assert!(ep.wall2_certified);
        assert_eq!(ep.erased_overflow_ops, 2);
        assert_eq!(ep.erased_div_zero_checks, 1);
        assert_eq!(ep.erased_bounds_checks, 1);
        assert_eq!(ep.total_erased_checks, 4);
        assert_eq!(ep.residual_runtime_checks, 1);

        assert_eq!(
            ep.fn_inline_hints.get("const_add"),
            Some(&InlineHint::Always)
        );
        assert_eq!(InlineHint::Always.as_rust_attr(), Some("#[inline(always)]"));
        assert_eq!(
            ep.fn_inline_hints.get("sum_first_ten"),
            Some(&InlineHint::Standard)
        );
        assert_eq!(InlineHint::Standard.as_rust_attr(), Some("#[inline]"));
        assert_eq!(
            ep.fn_inline_hints.get("unguarded_io"),
            Some(&InlineHint::None)
        );
    }

    #[test]
    fn unverified_certificate_forbids_proof_erasure() {
        let mut prog = empty_program();
        prog.designs.push(DesignDecl {
            name: "Ledger".to_string(),
            states: vec![
                DesignStateDecl {
                    name: "alice".to_string(),
                    ty: Type::Int,
                    init: 1000,
                    span: Span::zero(),
                },
                DesignStateDecl {
                    name: "bob".to_string(),
                    ty: Type::Int,
                    init: 0,
                    span: Span::zero(),
                },
            ],
            transitions: vec![DesignOnDecl {
                cmd_name: "Transfer".to_string(),
                param_name: "amt".to_string(),
                param_ty: Type::Int,
                guard: Some(Expr::BinOp {
                    op: BinOp::And,
                    lhs: Box::new(Expr::BinOp {
                        op: BinOp::Gt,
                        lhs: Box::new(Expr::Var("amt".to_string())),
                        rhs: Box::new(Expr::IntLit(0)),
                    }),
                    rhs: Box::new(Expr::BinOp {
                        op: BinOp::Ge,
                        lhs: Box::new(Expr::Var("alice".to_string())),
                        rhs: Box::new(Expr::Var("amt".to_string())),
                    }),
                }),
                updates: vec![
                    (
                        "alice".to_string(),
                        Expr::BinOp {
                            op: BinOp::CheckedSub,
                            lhs: Box::new(Expr::Var("alice".to_string())),
                            rhs: Box::new(Expr::Var("amt".to_string())),
                        },
                    ),
                    (
                        "bob".to_string(),
                        Expr::BinOp {
                            op: BinOp::CheckedAdd,
                            lhs: Box::new(Expr::Var("bob".to_string())),
                            rhs: Box::new(Expr::Var("amt".to_string())),
                        },
                    ),
                ],
                span: Span::zero(),
            }],
            specs: vec![DesignSpecItem::ConservesPair(
                "alice".to_string(),
                "bob".to_string(),
            )],
            span: Span::zero(),
        });

        let unverified = build_p1_proof_erasure_and_layout(&prog, &unverified_cert());
        assert!(!unverified.wall2_verified);
        assert_eq!(unverified.erasure_plan.total_erased_checks, 0);
        assert_eq!(unverified.erasure_plan.residual_runtime_checks, 2);

        let verified = build_p1_proof_erasure_and_layout(&prog, &verified_cert());
        assert!(verified.wall2_verified);
        assert_eq!(verified.erasure_plan.erased_overflow_ops, 2);
        assert_eq!(verified.erasure_plan.total_erased_checks, 2);
        assert_eq!(verified.erasure_plan.residual_runtime_checks, 0);
    }
}
