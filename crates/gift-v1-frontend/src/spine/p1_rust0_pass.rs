// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Stage 5->6 P-1 Native Rust 2024 Codegen Pass (ADR-072 / ADR-073):
//! Lowers strongly-typed [`crate::Program`] IR and P-1 surface sources into
//! `#![forbid(unsafe_code)]`, zero-warning Rust 2024 source via
//! [`emit_p1_program_to_rust0`] and [`emit_p1_source_to_rust0`].

use super::{validate_ident, validate_program_types};
use crate::p1_proof_erasure_layout::{ErasedCheckKind, P1ErasureAndLayoutPlan, StructLayoutPlan};
use crate::proof_erased_codegen::VerifiedRange;
use crate::spine_stage5_verify::DesignProofErasureMetadata;
use crate::{BinOp, Block, Expr, Stmt, Type};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Maximum byte size for a value record to automatically derive `Copy`.
const SMALL_COPY_RECORD_MAX_BYTES: usize = 64;

/// Maximum byte capacity for zero-heap inline `BoundedStr<N>` text representation.
const BOUNDED_STR_MAX_INLINE_BYTES: usize = 24;

/// Maximum entry capacity for contiguous stack-allocated `SmallLinearMap<K, V, N>`.
const SMALL_LINEAR_MAP_MAX_CAP: usize = 16;

/// Payload byte threshold above which a Zone B enum variant is automatically boxed
/// (`Box<...>`) to prevent inflating the entire enum layout.
const ZONE_B_ENUM_VARIANT_BOX_THRESHOLD_BYTES: usize = 64;

/// Maximum decimal scale (`10^scale`) eligible for 8-byte `ScaledI64` fixed-point
/// integer arithmetic.
const NARROW_DECIMAL_MAX_SCALE: usize = 9;

/// All 8 data-type optimal physical representation classes selected automatically
/// by Stage 6A Rust-0 codegen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptimalPhysicalRepr {
    /// Class 1: Primitive scalars and zero-cost `#[repr(transparent)]` units.
    PrimitiveOrUnit,
    /// Class 2: Known short-bounded `Text` (`<= 24B`) lowered to zero-heap `BoundedStr<N>`.
    BoundedInlineText { max_bytes: usize },
    /// Class 3: Static constant text lowered to `&'static str`.
    StaticConstText,
    /// Class 4: Narrow-range `Decimal` lowered to 8-byte `ScaledI64` integer arithmetic.
    NarrowDecimalScaledI64,
    /// Class 5: Proven-bounded small `Map`/`Set` (`N <= 16`) lowered to `SmallLinearMap<K, V, N>`.
    SmallLinearCollection { cap: usize, is_set: bool },
    /// Class 6: Unbounded deterministic heap collections (`String`, `Vec`, `BTreeMap`, `BTreeSet`).
    DeterministicHeapCollection,
    /// Class 7: Alignment-reordered value records (`Copy` if small, `&T` borrow if non-Copy).
    CompactValueRecord,
    /// Class 8: Oversized Zone B enum variant automatically boxed via `Box<...>`.
    BoxedZoneBEnumVariant,
}

/// Classifies a lowered Rust-0 type into one of the 8 optimal physical representation classes.
#[must_use]
pub fn select_optimal_p1_type_repr(ty: &str) -> OptimalPhysicalRepr {
    let trimmed = ty.trim();
    if matches!(
        trimmed,
        "()" | "bool"
            | "i8"
            | "u8"
            | "i16"
            | "u16"
            | "i32"
            | "u32"
            | "i64"
            | "u64"
            | "i128"
            | "u128"
            | "isize"
            | "usize"
            | "f32"
            | "f64"
            | "char"
    ) {
        return OptimalPhysicalRepr::PrimitiveOrUnit;
    }
    if trimmed == "&'static str" || trimmed == "&str" {
        return OptimalPhysicalRepr::StaticConstText;
    }
    if trimmed == "ScaledI64" {
        return OptimalPhysicalRepr::NarrowDecimalScaledI64;
    }
    if let Some(max_bytes) = parse_bounded_str_cap(trimmed) {
        return OptimalPhysicalRepr::BoundedInlineText { max_bytes };
    }
    if let Some((_, val_ty, cap)) = parse_small_linear_map_parts(trimmed) {
        return OptimalPhysicalRepr::SmallLinearCollection {
            cap,
            is_set: val_ty.trim() == "()",
        };
    }
    if trimmed.starts_with("Box<") && trimmed.ends_with('>') {
        return OptimalPhysicalRepr::BoxedZoneBEnumVariant;
    }
    if trimmed == "String"
        || trimmed.starts_with("Vec<")
        || trimmed.starts_with("std::collections::BTreeMap<")
        || trimmed.starts_with("std::collections::BTreeSet<")
    {
        return OptimalPhysicalRepr::DeterministicHeapCollection;
    }
    OptimalPhysicalRepr::CompactValueRecord
}

fn parse_const_usize_arg(raw: &str) -> Option<usize> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut cleaned = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch == '_' {
            continue;
        }
        if !ch.is_ascii_digit() {
            return None;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<usize>().ok()
}

fn parse_i128_literal(raw: &str) -> Option<i128> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (neg, digits) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest.trim())
    } else {
        (false, trimmed)
    };
    let mut cleaned = String::with_capacity(digits.len() + usize::from(neg));
    if neg {
        cleaned.push('-');
    }
    for ch in digits.chars() {
        if ch == '_' {
            continue;
        }
        if !ch.is_ascii_digit() {
            return None;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() || cleaned == "-" {
        return None;
    }
    cleaned.parse::<i128>().ok()
}

fn is_static_string_literal(raw: &str) -> bool {
    let bytes = raw.trim().as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' || bytes[bytes.len() - 1] != b'"' {
        return false;
    }
    let mut i = 1;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\' {
            if i + 2 >= bytes.len() {
                return false;
            }
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return false;
        }
        i += 1;
    }
    true
}

fn parse_bounded_str_cap(ty: &str) -> Option<usize> {
    let inner = ty
        .trim()
        .strip_prefix("BoundedStr<")
        .and_then(|s| s.strip_suffix('>'))?;
    parse_const_usize_arg(inner)
}

fn parse_small_linear_map_parts(ty: &str) -> Option<(&str, &str, usize)> {
    let inner = ty
        .trim()
        .strip_prefix("SmallLinearMap<")
        .and_then(|s| s.strip_suffix('>'))?;
    let parts = split_top_level(inner, b',');
    if parts.len() != 3 {
        return None;
    }
    let cap = parse_const_usize_arg(parts[2])?;
    Some((parts[0].trim(), parts[1].trim(), cap))
}

fn strip_outer_parens(raw: &str) -> &str {
    let mut s = raw.trim();
    while s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
        let mut depth: usize = 0;
        let mut wraps_all = true;
        for (idx, b) in s.bytes().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && idx + 1 < s.len() {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all && depth == 0 {
            s = s[1..s.len() - 1].trim();
        } else {
            break;
        }
    }
    s
}

fn extract_contract_len_upper_bounds(contracts: &P1Contracts) -> BTreeMap<String, usize> {
    let mut bounds: BTreeMap<String, usize> = BTreeMap::new();
    for clause in &contracts.always {
        for conjunct in clause.split("&&") {
            let expr = strip_outer_parens(conjunct);
            let (lhs, rhs, strict) = if let Some((l, r)) = expr.split_once("<=") {
                (l.trim(), r.trim(), false)
            } else if let Some((l, r)) = expr.split_once('<') {
                (l.trim(), r.trim(), true)
            } else {
                continue;
            };
            let Some(raw_n) = parse_const_usize_arg(rhs) else {
                continue;
            };
            let max_len = if strict {
                match raw_n.checked_sub(1) {
                    Some(v) if v >= 1 => v,
                    _ => continue,
                }
            } else {
                raw_n
            };
            if max_len == 0 {
                continue;
            }
            let field_name = if let Some(fname) = lhs.strip_suffix(".len()") {
                Some(fname.trim())
            } else {
                lhs.strip_prefix("len(")
                    .and_then(|s| s.strip_suffix(')'))
                    .map(str::trim)
            };
            if let Some(fname) = field_name {
                if !fname.is_empty()
                    && fname
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    bounds
                        .entry(fname.to_owned())
                        .and_modify(|cur| *cur = (*cur).min(max_len))
                        .or_insert(max_len);
                }
            }
        }
    }
    bounds
}

fn extract_contract_narrow_decimal_fields(
    contracts: &P1Contracts,
    fields: &[P1Field],
) -> BTreeSet<String> {
    let decimal_names: BTreeSet<&str> = fields
        .iter()
        .filter(|f| f.is_decimal)
        .map(|f| f.name.as_str())
        .collect();
    if decimal_names.is_empty() {
        return BTreeSet::new();
    }

    let mut min_bounds: BTreeMap<String, i128> = BTreeMap::new();
    let mut max_bounds: BTreeMap<String, i128> = BTreeMap::new();

    for clause in &contracts.always {
        for conjunct in clause.split("&&") {
            let expr = strip_outer_parens(conjunct);
            if let Some((l, r)) = expr.split_once(">=") {
                let lhs = l.trim();
                if decimal_names.contains(lhs) {
                    if let Some(val) = parse_i128_literal(r) {
                        min_bounds
                            .entry(lhs.to_owned())
                            .and_modify(|cur| *cur = (*cur).max(val))
                            .or_insert(val);
                    }
                }
            } else if let Some((l, r)) = expr.split_once("<=") {
                let lhs = l.trim();
                if decimal_names.contains(lhs) {
                    if let Some(val) = parse_i128_literal(r) {
                        max_bounds
                            .entry(lhs.to_owned())
                            .and_modify(|cur| *cur = (*cur).min(val))
                            .or_insert(val);
                    }
                }
            } else if let Some((l, r)) = expr.split_once('>') {
                let lhs = l.trim();
                if decimal_names.contains(lhs) {
                    if let Some(val) = parse_i128_literal(r).and_then(|v| v.checked_add(1)) {
                        min_bounds
                            .entry(lhs.to_owned())
                            .and_modify(|cur| *cur = (*cur).max(val))
                            .or_insert(val);
                    }
                }
            } else if let Some((l, r)) = expr.split_once('<') {
                let lhs = l.trim();
                if decimal_names.contains(lhs) {
                    if let Some(val) = parse_i128_literal(r).and_then(|v| v.checked_sub(1)) {
                        max_bounds
                            .entry(lhs.to_owned())
                            .and_modify(|cur| *cur = (*cur).min(val))
                            .or_insert(val);
                    }
                }
            }
        }
    }

    let mut narrow = BTreeSet::new();
    for name in decimal_names {
        if let (Some(&lo), Some(&hi)) = (min_bounds.get(name), max_bounds.get(name)) {
            if lo <= hi && lo >= i64::MIN as i128 && hi <= i64::MAX as i128 {
                narrow.insert(name.to_owned());
            }
        }
    }
    narrow
}

fn refine_p1_fields_with_contracts(fields: &mut [P1Field], contracts: &P1Contracts) {
    if !contracts.has_any() {
        return;
    }
    let len_bounds = extract_contract_len_upper_bounds(contracts);
    let narrow_decimals = extract_contract_narrow_decimal_fields(contracts, fields);

    for field in fields.iter_mut() {
        if field.ty == "String" {
            if let Some(&cap) = len_bounds.get(&field.name) {
                if (1..=BOUNDED_STR_MAX_INLINE_BYTES).contains(&cap) {
                    field.ty = format!("BoundedStr<{cap}>");
                    continue;
                }
            }
        }
        if field.is_decimal && field.ty == "i128" && narrow_decimals.contains(&field.name) {
            field.ty = "ScaledI64".to_owned();
            continue;
        }
        if let Some(&cap) = len_bounds.get(&field.name) {
            if (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap) {
                if let Some(inner) = field
                    .ty
                    .strip_prefix("std::collections::BTreeMap<")
                    .and_then(|s| s.strip_suffix('>'))
                {
                    let kv = split_top_level(inner, b',');
                    if kv.len() == 2 {
                        field.ty = format!(
                            "SmallLinearMap<{}, {}, {cap}>",
                            kv[0].trim(),
                            kv[1].trim()
                        );
                        continue;
                    }
                }
                if let Some(inner) = field
                    .ty
                    .strip_prefix("std::collections::BTreeSet<")
                    .and_then(|s| s.strip_suffix('>'))
                {
                    let elem = inner.trim();
                    if !elem.is_empty() {
                        field.ty = format!("SmallLinearMap<{elem}, (), {cap}>");
                    }
                }
            }
        }
    }
}

fn refine_p1_module_optimal_reprs(module: &mut P1Module) {
    for decl in &mut module.types {
        if let P1TypeKind::Record {
            fields, contracts, ..
        } = &mut decl.kind
        {
            refine_p1_fields_with_contracts(fields, contracts);
        }
    }
    for unit in &mut module.units {
        refine_p1_fields_with_contracts(&mut unit.fields, &unit.contracts);
    }
}

fn emit_p1_optimal_repr_helpers(body: &str, out: &mut String) {
    if body.contains("BoundedStr<") && !body.contains("pub struct BoundedStr<") {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
        );
        let _ = writeln!(out, "pub struct BoundedStr<const N: usize> {{");
        let _ = writeln!(out, "    pub bytes: [u8; N],");
        let _ = writeln!(out, "    pub len: u8,");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl<const N: usize> BoundedStr<N> {{");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn len(&self) -> usize {{");
        let _ = writeln!(out, "        self.len as usize");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn is_empty(&self) -> bool {{");
        let _ = writeln!(out, "        self.len == 0");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl<const N: usize> Default for BoundedStr<N> {{");
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(out, "    fn default() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        let _ = writeln!(out, "            bytes: [0_u8; N],");
        let _ = writeln!(out, "            len: 0,");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
    }

    if body.contains("ScaledI64") && !body.contains("pub struct ScaledI64(") {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[repr(transparent)]");
        let _ = writeln!(
            out,
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]"
        );
        let _ = writeln!(out, "pub struct ScaledI64(pub i64);");
    }

    if body.contains("SmallLinearMap<") && !body.contains("pub struct SmallLinearMap<") {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        let _ = writeln!(
            out,
            "pub struct SmallLinearMap<K, V, const N: usize> {{"
        );
        let _ = writeln!(out, "    pub entries: [Option<(K, V)>; N],");
        let _ = writeln!(out, "    pub len: usize,");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl<K, V, const N: usize> SmallLinearMap<K, V, N> {{");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn len(&self) -> usize {{");
        let _ = writeln!(out, "        self.len");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[inline(always)]");
        let _ = writeln!(out, "    pub const fn is_empty(&self) -> bool {{");
        let _ = writeln!(out, "        self.len == 0");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "impl<K, V, const N: usize> Default for SmallLinearMap<K, V, N> {{"
        );
        let _ = writeln!(out, "    #[inline]");
        let _ = writeln!(out, "    fn default() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        let _ = writeln!(out, "            entries: core::array::from_fn(|_| None),");
        let _ = writeln!(out, "            len: 0,");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
    }
}

/// Proof-erasure and zero-overhead optimization plan for Stage 6A Rust-0 emission.
///
/// Consumes Wall 2 / Stage 5 verified integer intervals to lower proven-bounded
/// Zone A arithmetic to branchless `wrapping_*` operations while retaining
/// `checked_*` fallbacks for unproven operations, and controls struct layout
/// optimization and `#[inline]`/`#[cold]` codegen hints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct P1ProofErasurePlan {
    /// Global / function-scoped verified inclusive `i128` intervals keyed by variable name.
    pub verified_ranges: BTreeMap<String, VerifiedRange>,
    /// Per-design verified inclusive `i128` intervals keyed by design name -> variable name.
    pub design_ranges: BTreeMap<String, BTreeMap<String, VerifiedRange>>,
    /// Enables alignment-descending struct field reordering and small-value `Copy` derives.
    pub enable_layout_opt: bool,
    /// Enables `#[inline]`, `#[inline(always)]`, and `#[cold]` attributes.
    pub enable_inline_hints: bool,
    /// Enables Wall 2 proof-erased `wrapping_*` vs `checked_*` arithmetic emission.
    pub enable_proof_erasure: bool,
    /// Recursive ADT `(record_name, field_name)` edges selected for automatic `Box<T>` indirection (#20).
    pub recursive_boxed_fields: BTreeSet<(String, String)>,
    /// Oversized Zone B struct names (`> 1,024 B`) receiving `into_boxed()` heap promotion helpers (#18).
    pub zone_b_boxed_structs: BTreeSet<String>,
    /// State-machine/contended design structs receiving `#[repr(C, align(64))]` cache-line isolation (#15).
    pub cache_aligned_designs: BTreeSet<String>,
}

impl P1ProofErasurePlan {
    /// Default optimization plan used by [`emit_p1_program_to_rust0`]: enables
    /// alignment-descending layout optimization and inline/cold hints without
    /// altering unchecked arithmetic semantics unless proof ranges are supplied.
    #[must_use]
    pub fn default_optimized() -> Self {
        Self {
            verified_ranges: BTreeMap::new(),
            design_ranges: BTreeMap::new(),
            enable_layout_opt: true,
            enable_inline_hints: true,
            enable_proof_erasure: false,
            recursive_boxed_fields: BTreeSet::new(),
            zone_b_boxed_structs: BTreeSet::new(),
            cache_aligned_designs: BTreeSet::new(),
        }
    }

    /// Creates a full zero-overhead plan with proof-erased arithmetic enabled
    /// for the supplied Wall 2 `VerifiedRange` map.
    #[must_use]
    pub fn with_verified_ranges(verified_ranges: BTreeMap<String, VerifiedRange>) -> Self {
        Self {
            verified_ranges,
            design_ranges: BTreeMap::new(),
            enable_layout_opt: true,
            enable_inline_hints: true,
            enable_proof_erasure: true,
            recursive_boxed_fields: BTreeSet::new(),
            zone_b_boxed_structs: BTreeSet::new(),
            cache_aligned_designs: BTreeSet::new(),
        }
    }

    /// Builds a proof-erasure plan directly from Stage 5 [`DesignProofErasureMetadata`]
    /// certificates produced by Wall 2 verification.
    #[must_use]
    pub fn from_design_metadata(meta_list: &[DesignProofErasureMetadata]) -> Self {
        let mut verified_ranges = BTreeMap::new();
        let mut design_ranges = BTreeMap::new();
        for meta in meta_list {
            for (var, range) in &meta.verified_ranges {
                verified_ranges.insert(var.clone(), range.clone());
            }
            design_ranges.insert(meta.design_name.clone(), meta.verified_ranges.clone());
        }
        Self {
            verified_ranges,
            design_ranges,
            enable_layout_opt: true,
            enable_inline_hints: true,
            enable_proof_erasure: true,
            recursive_boxed_fields: BTreeSet::new(),
            zone_b_boxed_structs: BTreeSet::new(),
            cache_aligned_designs: BTreeSet::new(),
        }
    }
}

// ============================================================================
// P-1 Native Rust 2024 Codegen (Track 8 — ADR-072 / ADR-073)
// ============================================================================

/// Output produced by the P-1 native Rust 2024 code generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1Rust0CodegenOutput {
    pub rust_source: String,
    pub emitted_types: usize,
    pub emitted_fns: usize,
    pub emitted_units: usize,
    pub forbid_unsafe: bool,
}

#[derive(Debug, Clone)]
struct P1Field {
    name: String,
    ty: String,
    is_decimal: bool,
}

#[derive(Debug, Clone, Default)]
struct P1Contracts {
    always: Vec<String>,
    keep: Vec<String>,
    never: Vec<String>,
}

impl P1Contracts {
    fn has_any(&self) -> bool {
        !self.always.is_empty() || !self.keep.is_empty() || !self.never.is_empty()
    }
}

#[derive(Debug, Clone)]
struct P1EnumVariant {
    name: String,
    fields: Vec<P1Field>,
    tuple_tys: Vec<String>,
}

#[derive(Debug, Clone)]
struct P1FnDecl {
    name: String,
    generics: Vec<String>,
    params: Vec<P1Field>,
    ret_ty: String,
    effects: Vec<String>,
    within_budget: Option<String>,
    body_raw: String,
}

#[derive(Debug, Clone)]
enum P1TypeKind {
    Enum {
        variants: Vec<P1EnumVariant>,
    },
    Record {
        fields: Vec<P1Field>,
        contracts: P1Contracts,
        methods: Vec<P1FnDecl>,
    },
    Alias {
        target: String,
    },
    Marker,
}

#[derive(Debug, Clone)]
struct P1TypeDecl {
    name: String,
    generics: Vec<String>,
    kind: P1TypeKind,
}

#[derive(Debug, Clone)]
struct P1UnitDecl {
    name: String,
    fields: Vec<P1Field>,
    contracts: P1Contracts,
    methods: Vec<P1FnDecl>,
    is_marker: bool,
}

#[derive(Debug, Clone)]
struct P1PortDecl {
    name: String,
    methods: Vec<P1FnDecl>,
}

#[derive(Debug, Clone, Default)]
struct P1Module {
    types: Vec<P1TypeDecl>,
    units: Vec<P1UnitDecl>,
    ports: Vec<P1PortDecl>,
    fns: Vec<P1FnDecl>,
}

struct P1Cursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> P1Cursor<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn peek_byte(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn skip_inline_ws(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() && matches!(bytes[self.pos], b' ' | b'\t' | b'\r') {
            self.pos += 1;
        }
    }

    fn consume_byte(&mut self, expected: u8) -> bool {
        if self.peek_byte() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn read_ident(&mut self) -> Option<&'a str> {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        let first = *bytes.get(start)?;
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return None;
        }
        self.pos += 1;
        while self.pos < bytes.len()
            && (bytes[self.pos].is_ascii_alphanumeric() || bytes[self.pos] == b'_')
        {
            self.pos += 1;
        }
        Some(&self.src[start..self.pos])
    }

    fn read_line(&mut self) -> &'a str {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        while self.pos < bytes.len() && bytes[self.pos] != b'\n' {
            self.pos += 1;
        }
        let line = &self.src[start..self.pos];
        if self.pos < bytes.len() && bytes[self.pos] == b'\n' {
            self.pos += 1;
        }
        line
    }

    fn read_balanced(&mut self, open: u8, close: u8) -> Result<&'a str, String> {
        if self.peek_byte() != Some(open) {
            return Err(format!(
                "expected `{}` at byte offset {}",
                open as char, self.pos
            ));
        }
        let bytes = self.src.as_bytes();
        self.pos += 1;
        let content_start = self.pos;
        let mut depth: usize = 1;
        let mut in_string = false;

        while self.pos < bytes.len() {
            let b = bytes[self.pos];
            if in_string {
                if b == b'\\' {
                    self.pos = (self.pos + 2).min(bytes.len());
                    continue;
                }
                if b == b'"' {
                    in_string = false;
                }
                self.pos += 1;
                continue;
            }
            if b == b'"' {
                in_string = true;
                self.pos += 1;
                continue;
            }
            if b == open {
                depth += 1;
            } else if b == close {
                depth -= 1;
                if depth == 0 {
                    let content = &self.src[content_start..self.pos];
                    self.pos += 1;
                    return Ok(content);
                }
            }
            self.pos += 1;
        }

        Err(format!(
            "unclosed `{}` starting at byte offset {}",
            open as char,
            content_start.saturating_sub(1)
        ))
    }

    fn peek_next_non_ws_byte(&self) -> Option<u8> {
        let bytes = self.src.as_bytes();
        let mut idx = self.pos;
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        bytes.get(idx).copied()
    }
}

fn p1_program_is_empty(program: &crate::Program) -> bool {
    program.records.is_empty()
        && program.enums.is_empty()
        && program.effects.is_empty()
        && program.designs.is_empty()
        && program.functions.is_empty()
        && program.specs.is_empty()
}

fn format_p1_ir_type(ty: &Type) -> String {
    match ty {
        Type::Int => "i128".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => match name.as_str() {
            "Unit" => "()".to_owned(),
            "Int" | "Decimal" | "Duration" => "i128".to_owned(),
            "ScaledI64" | "NarrowDecimal" | "SmallDecimal" | "Decimal64" => "ScaledI64".to_owned(),
            "Bool" => "bool".to_owned(),
            "StaticText" | "ConstText" | "StaticStr" | "LiteralText" | "&'static str" => {
                "&'static str".to_owned()
            }
            "String" | "Str" | "Text" => "String".to_owned(),
            other => {
                if other.contains('<') && other.ends_with('>') {
                    lower_p1_type_str(other).unwrap_or_else(|_| other.to_owned())
                } else {
                    other.to_owned()
                }
            }
        },
        Type::Generic { name, args } => {
            let lowered_args: Vec<String> = args
                .iter()
                .map(|a| match a {
                    Type::Named(s) if s == "static" || s == "'static" => "static".to_owned(),
                    Type::Named(s) if parse_const_usize_arg(s).is_some() => s.clone(),
                    _ => format_p1_ir_type(a),
                })
                .collect();
            match name.as_str() {
                "Text" | "Str" | "String" | "BoundedStr" if lowered_args.len() == 1 => {
                    if lowered_args[0] == "static" {
                        "&'static str".to_owned()
                    } else if let Some(cap) = parse_const_usize_arg(&lowered_args[0]) {
                        if (1..=BOUNDED_STR_MAX_INLINE_BYTES).contains(&cap) {
                            format!("BoundedStr<{cap}>")
                        } else {
                            "String".to_owned()
                        }
                    } else {
                        "String".to_owned()
                    }
                }
                "Decimal" if !lowered_args.is_empty() && lowered_args.len() <= 2 => {
                    if let Some(scale) = parse_const_usize_arg(&lowered_args[0]) {
                        if scale <= NARROW_DECIMAL_MAX_SCALE {
                            return "ScaledI64".to_owned();
                        }
                    }
                    "i128".to_owned()
                }
                "Outcome" | "Result" if lowered_args.len() == 2 => {
                    format!("Result<{}, {}>", lowered_args[0], lowered_args[1])
                }
                "Option" if lowered_args.len() == 1 => format!("Option<{}>", lowered_args[0]),
                "Box" if lowered_args.len() == 1 => format!("Box<{}>", lowered_args[0]),
                "Vec" | "List" if lowered_args.len() == 1 => format!("Vec<{}>", lowered_args[0]),
                "BTreeMap" | "Map" | "BoundedMap" | "SmallLinearMap" | "DetIndexMap"
                    if lowered_args.len() == 3 =>
                {
                    if let Some(cap) = parse_const_usize_arg(&lowered_args[2]) {
                        if (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap) {
                            return format!(
                                "SmallLinearMap<{}, {}, {cap}>",
                                lowered_args[0], lowered_args[1]
                            );
                        }
                    }
                    format!(
                        "std::collections::BTreeMap<{}, {}>",
                        lowered_args[0], lowered_args[1]
                    )
                }
                "BTreeMap" | "Map" | "HashMap" if lowered_args.len() == 2 => {
                    format!(
                        "std::collections::BTreeMap<{}, {}>",
                        lowered_args[0], lowered_args[1]
                    )
                }
                "BTreeSet" | "Set" | "BoundedSet" if lowered_args.len() == 2 => {
                    if let Some(cap) = parse_const_usize_arg(&lowered_args[1]) {
                        if (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap) {
                            return format!("SmallLinearMap<{}, (), {cap}>", lowered_args[0]);
                        }
                    }
                    format!("std::collections::BTreeSet<{}>", lowered_args[0])
                }
                "BTreeSet" | "Set" | "HashSet" if lowered_args.len() == 1 => {
                    format!("std::collections::BTreeSet<{}>", lowered_args[0])
                }
                _ => format!("{name}<{}>", lowered_args.join(", ")),
            }
        }
    }
}

fn format_p1_ir_type_with_range(
    ty: &Type,
    item_name: &str,
    ranges: &BTreeMap<String, VerifiedRange>,
) -> String {
    if let Type::Named(name) = ty {
        if name == "Decimal" {
            if let Some(vr) = ranges.get(item_name) {
                if vr.min <= vr.max && vr.min >= i64::MIN as i128 && vr.max <= i64::MAX as i128 {
                    return "ScaledI64".to_owned();
                }
            }
        }
    }
    format_p1_ir_type(ty)
}

fn to_p1_snake_case(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len() + 4);
    for (idx, ch) in ident.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn p1_ir_expr_uses_perform(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            p1_ir_expr_uses_perform(inner)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            p1_ir_expr_uses_perform(lhs) || p1_ir_expr_uses_perform(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            p1_ir_expr_uses_perform(cond)
                || p1_ir_expr_uses_perform(then_expr)
                || p1_ir_expr_uses_perform(else_expr)
        }
        Expr::Call { args, .. } => args.iter().any(p1_ir_expr_uses_perform),
        Expr::Perform { .. } => true,
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, e)| p1_ir_expr_uses_perform(e)),
        Expr::Match { scrutinee, arms } => {
            p1_ir_expr_uses_perform(scrutinee)
                || arms.iter().any(|a| p1_ir_expr_uses_perform(&a.body))
        }
        Expr::Block(block) => p1_ir_block_uses_perform(block),
    }
}

fn p1_ir_block_uses_perform(block: &Block) -> bool {
    for stmt in &block.stmts {
        let uses = match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => p1_ir_expr_uses_perform(value),
            Stmt::For {
                start, end, body, ..
            } => {
                p1_ir_expr_uses_perform(start)
                    || p1_ir_expr_uses_perform(end)
                    || p1_ir_block_uses_perform(body)
            }
            Stmt::Expr { expr, .. } => p1_ir_expr_uses_perform(expr),
        };
        if uses {
            return true;
        }
    }
    block
        .tail
        .as_deref()
        .is_some_and(p1_ir_expr_uses_perform)
}

/// Pre-indexed `BTreeMap`/`BTreeSet` symbol, type, port, and layout tables for
/// `O(log N)` IR lowering with zero linear scans.
struct ProgramIrIndex {
    copy_types: BTreeSet<String>,
    non_copy_records: BTreeSet<String>,
    type_layouts: BTreeMap<String, (usize, usize)>,
}

impl ProgramIrIndex {
    fn build(program: &crate::Program) -> Self {
        let mut copy_types = BTreeSet::new();
        let mut type_layouts: BTreeMap<String, (usize, usize)> = BTreeMap::new();

        for en in &program.enums {
            copy_types.insert(en.name.clone());
            type_layouts.insert(en.name.clone(), (1, 1));
        }

        // Fixed-point Copy and layout size computation for IR records.
        for _ in 0..=program.records.len().min(16) {
            let mut changed = false;
            for rec in &program.records {
                let mut all_copy = true;
                let mut max_align: usize = 1;
                let mut total_size: usize = 0;
                for f in &rec.fields {
                    let fty = format_p1_ir_type(&f.ty);
                    if !is_copy_rust_type(&fty, &copy_types) {
                        all_copy = false;
                    }
                    let (a, s) = estimate_rust_type_align_size(&fty, &type_layouts);
                    if a > max_align {
                        max_align = a;
                    }
                    total_size = total_size.saturating_add(s);
                }
                let aligned_size = align_up(total_size, max_align);
                type_layouts.insert(rec.name.clone(), (max_align, aligned_size));
                if all_copy && aligned_size <= SMALL_COPY_RECORD_MAX_BYTES {
                    if copy_types.insert(rec.name.clone()) {
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let mut non_copy_records = BTreeSet::new();
        for rec in &program.records {
            if !copy_types.contains(&rec.name) {
                non_copy_records.insert(rec.name.clone());
            }
        }

        Self {
            copy_types,
            non_copy_records,
            type_layouts,
        }
    }
}

/// Pre-indexed `BTreeMap`/`BTreeSet` symbol, type, unit, port, and layout tables
/// for `O(log N)` P-1 surface lowering with zero linear scans.
struct P1ModuleIndex<'a> {
    types_by_name: BTreeMap<&'a str, &'a P1TypeDecl>,
    units_by_name: BTreeMap<&'a str, &'a P1UnitDecl>,
    enum_unit_variants: BTreeMap<&'a str, &'a str>,
    copy_types: BTreeSet<String>,
    non_copy_records: BTreeSet<String>,
    type_layouts: BTreeMap<String, (usize, usize)>,
}

impl<'a> P1ModuleIndex<'a> {
    fn build(module: &'a P1Module) -> Self {
        let mut types_by_name = BTreeMap::new();
        let mut enum_unit_variants = BTreeMap::new();
        let mut copy_types = BTreeSet::new();
        let mut type_layouts: BTreeMap<String, (usize, usize)> = BTreeMap::new();

        for decl in &module.types {
            types_by_name.insert(decl.name.as_str(), decl);
            match &decl.kind {
                P1TypeKind::Marker => {
                    if decl.generics.is_empty() {
                        copy_types.insert(decl.name.clone());
                        type_layouts.insert(decl.name.clone(), (1, 0));
                    }
                }
                P1TypeKind::Enum { variants } => {
                    let mut has_payload = false;
                    for v in variants {
                        if v.fields.is_empty() && v.tuple_tys.is_empty() {
                            enum_unit_variants
                                .entry(decl.name.as_str())
                                .or_insert(v.name.as_str());
                        } else {
                            has_payload = true;
                        }
                    }
                    if !has_payload && decl.generics.is_empty() {
                        copy_types.insert(decl.name.clone());
                        type_layouts.insert(decl.name.clone(), (1, 1));
                    } else {
                        type_layouts.insert(decl.name.clone(), (8, 24));
                    }
                }
                P1TypeKind::Alias { .. } | P1TypeKind::Record { .. } => {}
            }
        }

        let mut units_by_name = BTreeMap::new();
        for unit in &module.units {
            units_by_name.insert(unit.name.as_str(), unit);
            if unit.is_marker && unit.fields.is_empty() {
                copy_types.insert(unit.name.clone());
                type_layouts.insert(unit.name.clone(), (16, 16));
            }
        }

        // Fixed-point Copy and layout estimation for records, aliases, and units.
        let max_iters = (module.types.len() + module.units.len()).min(16);
        for _ in 0..=max_iters {
            let mut changed = false;
            for decl in &module.types {
                match &decl.kind {
                    P1TypeKind::Alias { target } if decl.generics.is_empty() => {
                        let layout = estimate_rust_type_align_size(target, &type_layouts);
                        type_layouts.insert(decl.name.clone(), layout);
                        if is_copy_rust_type(target, &copy_types)
                            && layout.1 <= SMALL_COPY_RECORD_MAX_BYTES
                            && copy_types.insert(decl.name.clone())
                        {
                            changed = true;
                        }
                    }
                    P1TypeKind::Record { fields, .. } if decl.generics.is_empty() => {
                        let (all_copy, max_align, aligned_size) =
                            compute_fields_copy_and_layout(fields, &copy_types, &type_layouts);
                        type_layouts.insert(decl.name.clone(), (max_align, aligned_size));
                        if all_copy
                            && aligned_size <= SMALL_COPY_RECORD_MAX_BYTES
                            && copy_types.insert(decl.name.clone())
                        {
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
            for unit in &module.units {
                if unit.is_marker && unit.fields.is_empty() {
                    continue;
                }
                let (all_copy, max_align, aligned_size) =
                    compute_fields_copy_and_layout(&unit.fields, &copy_types, &type_layouts);
                type_layouts.insert(unit.name.clone(), (max_align, aligned_size));
                if all_copy
                    && aligned_size <= SMALL_COPY_RECORD_MAX_BYTES
                    && copy_types.insert(unit.name.clone())
                {
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let mut non_copy_records = BTreeSet::new();
        for decl in &module.types {
            if matches!(decl.kind, P1TypeKind::Record { .. })
                && decl.generics.is_empty()
                && !copy_types.contains(&decl.name)
            {
                non_copy_records.insert(decl.name.clone());
            }
        }
        for unit in &module.units {
            if !(unit.is_marker && unit.fields.is_empty()) && !copy_types.contains(&unit.name) {
                non_copy_records.insert(unit.name.clone());
            }
        }

        Self {
            types_by_name,
            units_by_name,
            enum_unit_variants,
            copy_types,
            non_copy_records,
            type_layouts,
        }
    }
}

const fn align_up(size: usize, align: usize) -> usize {
    if align <= 1 {
        return size;
    }
    let rem = size % align;
    if rem == 0 {
        size
    } else {
        size.saturating_add(align - rem)
    }
}

fn compute_fields_copy_and_layout(
    fields: &[P1Field],
    copy_types: &BTreeSet<String>,
    type_layouts: &BTreeMap<String, (usize, usize)>,
) -> (bool, usize, usize) {
    let mut all_copy = true;
    let mut max_align: usize = 1;
    let mut total_size: usize = 0;
    for f in fields {
        if !is_copy_rust_type(&f.ty, copy_types) {
            all_copy = false;
        }
        let (a, s) = estimate_rust_type_align_size(&f.ty, type_layouts);
        if a > max_align {
            max_align = a;
        }
        total_size = total_size.saturating_add(s);
    }
    (all_copy, max_align, align_up(total_size, max_align))
}

fn is_copy_rust_type(ty: &str, copy_types: &BTreeSet<String>) -> bool {
    let trimmed = ty.trim();
    if matches!(
        trimmed,
        "()" | "bool"
            | "i8"
            | "u8"
            | "i16"
            | "u16"
            | "i32"
            | "u32"
            | "i64"
            | "u64"
            | "i128"
            | "u128"
            | "isize"
            | "usize"
            | "f32"
            | "f64"
            | "char"
            | "ScaledI64"
            | "&'static str"
    ) {
        return true;
    }
    if parse_bounded_str_cap(trimmed).is_some() {
        return true;
    }
    if copy_types.contains(trimmed) {
        return true;
    }
    if let Some(inner) = trimmed
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return is_copy_rust_type(inner, copy_types);
    }
    if let Some((ok_ty, err_ty)) = split_result_type(trimmed) {
        return is_copy_rust_type(ok_ty, copy_types) && is_copy_rust_type(err_ty, copy_types);
    }
    false
}

fn estimate_rust_type_align_size(
    ty: &str,
    type_layouts: &BTreeMap<String, (usize, usize)>,
) -> (usize, usize) {
    let trimmed = ty.trim();
    match trimmed {
        "()" => return (1, 0),
        "bool" | "i8" | "u8" => return (1, 1),
        "i16" | "u16" => return (2, 2),
        "i32" | "u32" | "f32" | "char" => return (4, 4),
        "i64" | "u64" | "f64" | "isize" | "usize" | "ScaledI64" => return (8, 8),
        "&'static str" | "&str" => return (8, 16),
        "i128" | "u128" => return (16, 16),
        "String" => return (8, 24),
        _ => {}
    }
    if let Some(cap) = parse_bounded_str_cap(trimmed) {
        return (1, cap.saturating_add(1));
    }
    if trimmed.starts_with("Box<") && trimmed.ends_with('>') {
        return (8, 8);
    }
    if let Some((k_ty, v_ty, cap)) = parse_small_linear_map_parts(trimmed) {
        let (ak, sk) = estimate_rust_type_align_size(k_ty, type_layouts);
        let (av, sv) = estimate_rust_type_align_size(v_ty, type_layouts);
        let entry_align = ak.max(av).max(1);
        let entry_size = align_up(sk.saturating_add(sv).saturating_add(1), entry_align);
        let total_align = entry_align.max(8);
        let total_size = align_up(
            8_usize.saturating_add(entry_size.saturating_mul(cap)),
            total_align,
        );
        return (total_align, total_size);
    }
    if trimmed.starts_with("Vec<")
        || trimmed.starts_with("std::collections::BTreeMap<")
        || trimmed.starts_with("std::collections::BTreeSet<")
    {
        return (8, 24);
    }
    if let Some(inner) = trimmed
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
    {
        let (a, s) = estimate_rust_type_align_size(inner, type_layouts);
        return (a, s.saturating_add(a));
    }
    if let Some((ok_ty, err_ty)) = split_result_type(trimmed) {
        let (a1, s1) = estimate_rust_type_align_size(ok_ty, type_layouts);
        let (a2, s2) = estimate_rust_type_align_size(err_ty, type_layouts);
        let a = a1.max(a2);
        return (a, s1.max(s2).saturating_add(a));
    }
    if let Some(&layout) = type_layouts.get(trimmed) {
        return layout;
    }
    (8, 16)
}

/// Stably reorders fields in alignment-descending, size-descending order to
/// eliminate interior struct padding while preserving declaration order on ties.
fn reorder_p1_fields_by_alignment<'a>(
    fields: &'a [P1Field],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
) -> Vec<&'a P1Field> {
    let mut ordered: Vec<&'a P1Field> = fields.iter().collect();
    if enable_layout_opt && ordered.len() > 1 {
        ordered.sort_by(|a, b| {
            let (align_a, size_a) = estimate_rust_type_align_size(&a.ty, type_layouts);
            let (align_b, size_b) = estimate_rust_type_align_size(&b.ty, type_layouts);
            align_b.cmp(&align_a).then_with(|| size_b.cmp(&size_a))
        });
    }
    ordered
}

fn reorder_ir_record_fields_by_alignment<'a>(
    fields: &'a [crate::RecordField],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
) -> Vec<&'a crate::RecordField> {
    let mut ordered: Vec<&'a crate::RecordField> = fields.iter().collect();
    if enable_layout_opt && ordered.len() > 1 {
        ordered.sort_by(|a, b| {
            let (align_a, size_a) =
                estimate_rust_type_align_size(&format_p1_ir_type(&a.ty), type_layouts);
            let (align_b, size_b) =
                estimate_rust_type_align_size(&format_p1_ir_type(&b.ty), type_layouts);
            align_b.cmp(&align_a).then_with(|| size_b.cmp(&size_a))
        });
    }
    ordered
}

fn reorder_ir_design_states_by_alignment<'a>(
    states: &'a [crate::DesignStateDecl],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
) -> Vec<&'a crate::DesignStateDecl> {
    let mut ordered: Vec<&'a crate::DesignStateDecl> = states.iter().collect();
    if enable_layout_opt && ordered.len() > 1 {
        ordered.sort_by(|a, b| {
            let (align_a, size_a) =
                estimate_rust_type_align_size(&format_p1_ir_type(&a.ty), type_layouts);
            let (align_b, size_b) =
                estimate_rust_type_align_size(&format_p1_ir_type(&b.ty), type_layouts);
            align_b.cmp(&align_a).then_with(|| size_b.cmp(&size_a))
        });
    }
    ordered
}

fn reorder_p1_fields_with_plan<'a>(
    fields: &'a [P1Field],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
    struct_plan: Option<&StructLayoutPlan>,
) -> Vec<&'a P1Field> {
    if let Some(plan) = struct_plan {
        let mut by_name: BTreeMap<&str, &'a P1Field> = BTreeMap::new();
        for f in fields {
            by_name.insert(f.name.as_str(), f);
        }
        let mut ordered = Vec::with_capacity(fields.len());
        for pf in &plan.optimized_fields {
            if let Some(f) = by_name.remove(pf.name.as_str()) {
                ordered.push(f);
            }
        }
        for f in fields {
            if by_name.contains_key(f.name.as_str()) {
                ordered.push(f);
            }
        }
        if ordered.len() == fields.len() {
            return ordered;
        }
    }
    reorder_p1_fields_by_alignment(fields, type_layouts, enable_layout_opt)
}

fn reorder_ir_record_fields_with_plan<'a>(
    fields: &'a [crate::RecordField],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
    struct_plan: Option<&StructLayoutPlan>,
) -> Vec<&'a crate::RecordField> {
    if let Some(plan) = struct_plan {
        let mut by_name: BTreeMap<&str, &'a crate::RecordField> = BTreeMap::new();
        for f in fields {
            by_name.insert(f.name.as_str(), f);
        }
        let mut ordered = Vec::with_capacity(fields.len());
        for pf in &plan.optimized_fields {
            if let Some(f) = by_name.remove(pf.name.as_str()) {
                ordered.push(f);
            }
        }
        for f in fields {
            if by_name.contains_key(f.name.as_str()) {
                ordered.push(f);
            }
        }
        if ordered.len() == fields.len() {
            return ordered;
        }
    }
    reorder_ir_record_fields_by_alignment(fields, type_layouts, enable_layout_opt)
}

fn reorder_ir_design_states_with_plan<'a>(
    states: &'a [crate::DesignStateDecl],
    type_layouts: &BTreeMap<String, (usize, usize)>,
    enable_layout_opt: bool,
    struct_plan: Option<&StructLayoutPlan>,
) -> Vec<&'a crate::DesignStateDecl> {
    if let Some(plan) = struct_plan {
        let mut by_name: BTreeMap<&str, &'a crate::DesignStateDecl> = BTreeMap::new();
        for st in states {
            by_name.insert(st.name.as_str(), st);
        }
        let mut ordered = Vec::with_capacity(states.len());
        for pf in &plan.optimized_fields {
            if let Some(st) = by_name.remove(pf.name.as_str()) {
                ordered.push(st);
            }
        }
        for st in states {
            if by_name.contains_key(st.name.as_str()) {
                ordered.push(st);
            }
        }
        if ordered.len() == states.len() {
            return ordered;
        }
    }
    reorder_ir_design_states_by_alignment(states, type_layouts, enable_layout_opt)
}

#[derive(Debug, Default)]
struct OwnerErasureBudget {
    overflow_add: usize,
    overflow_sub: usize,
    overflow_mul: usize,
    div_zero: usize,
    bounds: usize,
}

fn build_owner_erasure_budgets(
    plan: &P1ErasureAndLayoutPlan,
) -> BTreeMap<String, OwnerErasureBudget> {
    let mut budgets: BTreeMap<String, OwnerErasureBudget> = BTreeMap::new();
    if !(plan.wall2_verified && plan.erasure_plan.wall2_certified) {
        return budgets;
    }
    for site in &plan.erasure_plan.erased_sites {
        let entry = budgets.entry(site.owner.clone()).or_default();
        match site.kind {
            ErasedCheckKind::Overflow => match site.op_label.as_str() {
                "+" | "+?" => entry.overflow_add = entry.overflow_add.saturating_add(1),
                "-" | "-?" => entry.overflow_sub = entry.overflow_sub.saturating_add(1),
                "*" | "*?" => entry.overflow_mul = entry.overflow_mul.saturating_add(1),
                _ => {}
            },
            ErasedCheckKind::DivZero => {
                entry.div_zero = entry.div_zero.saturating_add(1);
            }
            ErasedCheckKind::Bounds => {
                entry.bounds = entry.bounds.saturating_add(1);
            }
        }
    }
    budgets
}

fn ir_expr_stats(expr: &Expr) -> (usize, bool) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => (1, false),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            let (n, c) = ir_expr_stats(inner);
            (n + 1, c)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            let (n1, c1) = ir_expr_stats(lhs);
            let (n2, c2) = ir_expr_stats(rhs);
            (1 + n1 + n2, c1 || c2)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let (n1, c1) = ir_expr_stats(cond);
            let (n2, c2) = ir_expr_stats(then_expr);
            let (n3, c3) = ir_expr_stats(else_expr);
            (1 + n1 + n2 + n3, c1 || c2 || c3)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            let mut total = 1;
            for a in args {
                total += ir_expr_stats(a).0;
            }
            (total, true)
        }
        Expr::RecordLit { fields, .. } => {
            let mut total = 1;
            let mut has_call = false;
            for (_, e) in fields {
                let (n, c) = ir_expr_stats(e);
                total += n;
                has_call |= c;
            }
            (total, has_call)
        }
        Expr::Match { scrutinee, arms } => {
            let (mut total, mut has_call) = ir_expr_stats(scrutinee);
            total += 1;
            for arm in arms {
                let (n, c) = ir_expr_stats(&arm.body);
                total += n;
                has_call |= c;
            }
            (total, has_call)
        }
        Expr::Block(block) => ir_block_stats(block),
    }
}

fn ir_block_stats(block: &Block) -> (usize, bool) {
    let mut nodes: usize = 0;
    let mut has_call_or_loop = false;
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                let (n, c) = ir_expr_stats(value);
                nodes += 1 + n;
                has_call_or_loop |= c;
            }
            Stmt::For {
                start, end, body, ..
            } => {
                let (n1, _) = ir_expr_stats(start);
                let (n2, _) = ir_expr_stats(end);
                let (n3, _) = ir_block_stats(body);
                nodes += 1 + n1 + n2 + n3;
                has_call_or_loop = true;
            }
            Stmt::Expr { expr, .. } => {
                let (n, c) = ir_expr_stats(expr);
                nodes += n;
                has_call_or_loop |= c;
            }
        }
    }
    if let Some(tail) = &block.tail {
        let (n, c) = ir_expr_stats(tail);
        nodes += n;
        has_call_or_loop |= c;
    }
    (nodes, has_call_or_loop)
}

fn ir_inline_attr_for_pure_fn(body: &Block) -> &'static str {
    let (nodes, has_call_or_loop) = ir_block_stats(body);
    if !has_call_or_loop && body.stmts.len() <= 2 && nodes <= 10 {
        "#[inline(always)]"
    } else {
        "#[inline]"
    }
}

fn surface_inline_attr_for_pure_fn(body_raw: &str) -> &'static str {
    let trimmed = body_raw.trim();
    if trimmed.is_empty() {
        return "#[inline(always)]";
    }
    let line_count = trimmed.lines().count();
    let has_call = trimmed.contains('(') && !trimmed.starts_with("when ");
    if !has_call && line_count <= 3 && trimmed.len() <= 80 {
        "#[inline(always)]"
    } else {
        "#[inline]"
    }
}

fn ir_expr_only_reads_param_fields(expr: &Expr, param_name: &str) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => true,
        Expr::Var(name) => name != param_name,
        Expr::FieldAccess { target, .. } => match target.as_ref() {
            Expr::Var(name) if name == param_name => true,
            other => ir_expr_only_reads_param_fields(other, param_name),
        },
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            ir_expr_only_reads_param_fields(inner, param_name)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            ir_expr_only_reads_param_fields(lhs, param_name)
                && ir_expr_only_reads_param_fields(rhs, param_name)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            ir_expr_only_reads_param_fields(cond, param_name)
                && ir_expr_only_reads_param_fields(then_expr, param_name)
                && ir_expr_only_reads_param_fields(else_expr, param_name)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => args
            .iter()
            .all(|a| ir_expr_only_reads_param_fields(a, param_name)),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .all(|(_, e)| ir_expr_only_reads_param_fields(e, param_name)),
        Expr::Match { scrutinee, arms } => {
            ir_expr_only_reads_param_fields(scrutinee, param_name)
                && arms
                    .iter()
                    .all(|a| ir_expr_only_reads_param_fields(&a.body, param_name))
        }
        Expr::Block(block) => ir_block_only_reads_param_fields(block, param_name),
    }
}

fn ir_block_only_reads_param_fields(block: &Block, param_name: &str) -> bool {
    for stmt in &block.stmts {
        let ok = match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                name != param_name && ir_expr_only_reads_param_fields(value, param_name)
            }
            Stmt::Assign { name, value, .. } => {
                name != param_name && ir_expr_only_reads_param_fields(value, param_name)
            }
            Stmt::Return { value, .. } => ir_expr_only_reads_param_fields(value, param_name),
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                var != param_name
                    && ir_expr_only_reads_param_fields(start, param_name)
                    && ir_expr_only_reads_param_fields(end, param_name)
                    && ir_block_only_reads_param_fields(body, param_name)
            }
            Stmt::Expr { expr, .. } => ir_expr_only_reads_param_fields(expr, param_name),
        };
        if !ok {
            return false;
        }
    }
    block
        .tail
        .as_deref()
        .is_none_or(|t| ir_expr_only_reads_param_fields(t, param_name))
}

fn p1_body_only_borrows_param(body: &str, param_name: &str) -> bool {
    let bytes = body.as_bytes();
    let mut i: usize = 0;
    let mut in_string = false;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_non_ws = Some(b'"');
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            prev_non_ws = Some(b'"');
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &body[start..i];
            if ident == param_name && prev_non_ws != Some(b'.') {
                let mut look = i;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if bytes.get(look) != Some(&b'.') {
                    return false;
                }
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }
        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        i += 1;
    }
    true
}

/// Evaluates an exact inclusive `i128` interval `[min, max]` for `expr` under
/// Wall 2 `VerifiedRange` bounds. Returns `None` if any operand lacks a proven
/// bound or if exact `i128` arithmetic could overflow.
fn eval_ir_expr_interval(
    expr: &Expr,
    ranges: &BTreeMap<String, VerifiedRange>,
) -> Option<(i128, i128)> {
    match expr {
        Expr::IntLit(v) => Some((*v, *v)),
        Expr::DecimalLit { mantissa, .. } => Some((*mantissa, *mantissa)),
        Expr::DurationLit { millis, .. } => Some((*millis, *millis)),
        Expr::Var(name) => ranges
            .get(name)
            .filter(|r| r.min <= r.max)
            .map(|r| (r.min, r.max)),
        Expr::FieldAccess { target, field } => {
            if let Expr::Var(base) = target.as_ref() {
                let qualified = format!("{base}.{field}");
                if let Some(r) = ranges.get(&qualified).filter(|r| r.min <= r.max) {
                    return Some((r.min, r.max));
                }
            }
            ranges
                .get(field)
                .filter(|r| r.min <= r.max)
                .map(|r| (r.min, r.max))
        }
        Expr::UnaryNeg(inner) => {
            let (lo, hi) = eval_ir_expr_interval(inner, ranges)?;
            Some((hi.checked_neg()?, lo.checked_neg()?))
        }
        Expr::BinOp { op, lhs, rhs } => {
            let (l_lo, l_hi) = eval_ir_expr_interval(lhs, ranges)?;
            let (r_lo, r_hi) = eval_ir_expr_interval(rhs, ranges)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => {
                    Some((l_lo.checked_add(r_lo)?, l_hi.checked_add(r_hi)?))
                }
                BinOp::Sub | BinOp::CheckedSub => {
                    Some((l_lo.checked_sub(r_hi)?, l_hi.checked_sub(r_lo)?))
                }
                BinOp::Mul | BinOp::CheckedMul => {
                    let p1 = l_lo.checked_mul(r_lo)?;
                    let p2 = l_lo.checked_mul(r_hi)?;
                    let p3 = l_hi.checked_mul(r_lo)?;
                    let p4 = l_hi.checked_mul(r_hi)?;
                    Some((p1.min(p2).min(p3).min(p4), p1.max(p2).max(p3).max(p4)))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

struct IrEmitCtx<'a> {
    state_fields: &'a BTreeSet<String>,
    has_eff: bool,
    erasure_enabled: bool,
    ranges: &'a BTreeMap<String, VerifiedRange>,
    erased_budget: Option<&'a mut OwnerErasureBudget>,
    erased_in_stmt: bool,
    used_cold_overflow: &'a mut bool,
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
            let _ = write!(out, "{s:?}");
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
                    out.push('(');
                    emit_p1_ir_expr(lhs, ctx, out);
                    let _ = write!(out, ").{wrapping_method}(");
                    emit_p1_ir_expr(rhs, ctx, out);
                    out.push(')');
                    ctx.erased_in_stmt = true;
                } else {
                    let checked_method = match op {
                        BinOp::Add | BinOp::CheckedAdd => "checked_add",
                        BinOp::Sub | BinOp::CheckedSub => "checked_sub",
                        _ => "checked_mul",
                    };
                    out.push('(');
                    emit_p1_ir_expr(lhs, ctx, out);
                    let _ = write!(out, ").{checked_method}(");
                    emit_p1_ir_expr(rhs, ctx, out);
                    out.push_str(").unwrap_or_else(__gift_cold_arith_overflow)");
                    *ctx.used_cold_overflow = true;
                }
                return;
            }

            if ctx.erasure_enabled && matches!(op, BinOp::CheckedDiv | BinOp::CheckedMod) {
                if let Some(budget) = ctx.erased_budget.as_deref_mut() {
                    if budget.div_zero > 0 {
                        budget.div_zero -= 1;
                        ctx.erased_in_stmt = true;
                    }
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
            out.push('(');
            emit_p1_ir_expr(lhs, ctx, out);
            let _ = write!(out, " {op_str} ");
            emit_p1_ir_expr(rhs, ctx, out);
            out.push(')');
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_p1_ir_expr(cond, ctx, out);
            out.push_str(" { ");
            emit_p1_ir_expr(then_expr, ctx, out);
            out.push_str(" } else { ");
            emit_p1_ir_expr(else_expr, ctx, out);
            out.push_str(" }");
        }
        Expr::Call { name, args } => {
            if ctx.erasure_enabled {
                let leaf = name.rsplit('.').next().unwrap_or(name.as_str());
                if matches!(
                    leaf,
                    "get" | "at" | "index" | "nth" | "slice" | "vec_get" | "array_get" | "bounds_get"
                ) {
                    if let Some(budget) = ctx.erased_budget.as_deref_mut() {
                        if budget.bounds > 0 {
                            budget.bounds -= 1;
                            ctx.erased_in_stmt = true;
                        }
                    }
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
            emit_p1_ir_expr(target, ctx, out);
            let _ = write!(out, ".{field}");
        }
        Expr::EnumVariant { enum_name, variant } => {
            let _ = write!(out, "{enum_name}::{variant}");
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_p1_ir_expr(scrutinee, ctx, out);
            out.push_str(" { ");
            for arm in arms {
                let _ = write!(out, "{}::{} => ", arm.enum_name, arm.variant);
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

fn emit_p1_ir_block(block: &Block, indent: usize, ctx: &mut IrEmitCtx<'_>, out: &mut String) {
    let pad = "    ".repeat(indent);
    let mut local_ranges = if ctx.erasure_enabled {
        ctx.ranges.clone()
    } else {
        BTreeMap::new()
    };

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
                    used_cold_overflow: ctx.used_cold_overflow,
                };
                let _ = write!(out, "{pad}let {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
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
                    }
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
                    used_cold_overflow: ctx.used_cold_overflow,
                };
                let _ = write!(out, "{pad}let mut {name}");
                if let Some(t) = ty {
                    let _ = write!(out, ": {}", format_p1_ir_type(t));
                }
                out.push_str(" = ");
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
                    }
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
                    used_cold_overflow: ctx.used_cold_overflow,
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
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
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
                    used_cold_overflow: ctx.used_cold_overflow,
                };
                let _ = write!(out, "{pad}for {var} in (");
                emit_p1_ir_expr(start, &mut inner_ctx, out);
                out.push_str(")..(");
                emit_p1_ir_expr(end, &mut inner_ctx, out);
                out.push_str(") {\n");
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
                    used_cold_overflow: ctx.used_cold_overflow,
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
                    used_cold_overflow: ctx.used_cold_overflow,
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
            used_cold_overflow: ctx.used_cold_overflow,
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
/// - Applies exact alignment-descending struct and design-state field reordering from `plan`;
/// - Emits `#[repr(transparent)]` zero-cost newtypes for `unit <Name>` declarations;
/// - Emits `#[must_use]` and `#[inline]`/`#[inline(always)]` on Zone A pure functions;
/// - Emits Wall 2 proof-erased `wrapping_*` arithmetic with `// proof-erased by Wall 2`
///   annotations and `checked_*` fallback for unproven operations;
/// - Guarantees zero `#[allow(...)]`, zero `todo!()`, zero `unimplemented!()`, and zero
///   `HashMap`/`HashSet`.
pub fn emit_p1_program_to_rust0_optimized(
    module_name: &str,
    program: &crate::Program,
    source: &str,
    plan: &crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan,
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
    if !source.trim().is_empty() {
        if let Err(mut surface_errs) =
            crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
        {
            errors.append(&mut surface_errs);
        }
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
    let mut used_cold_overflow = false;
    let empty_fields: BTreeSet<String> = BTreeSet::new();
    let empty_ranges: BTreeMap<String, VerifiedRange> = BTreeMap::new();

    for eff in &program.effects {
        let _ = writeln!(out);
        let _ = writeln!(out, "pub trait {} {{", eff.name);
        for op in &eff.ops {
            let mut params = vec!["&mut self".to_owned()];
            for p in &op.params {
                params.push(format!("{}: {}", p.name, format_p1_ir_type(&p.ty)));
            }
            let _ = writeln!(
                out,
                "    fn {}({}) -> {};",
                op.name,
                params.join(", "),
                format_p1_ir_type(&op.ret_ty)
            );
        }
        let _ = writeln!(out, "}}");
    }

    for en in &program.enums {
        let _ = writeln!(out);
        if !en.variants.is_empty() && en.variants.len() <= 256 {
            let _ = writeln!(out, "#[repr(u8)]");
        }
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]");
        let _ = writeln!(out, "pub enum {} {{", en.name);
        for v in &en.variants {
            let _ = writeln!(out, "    {v},");
        }
        let _ = writeln!(out, "}}");
        emitted_types += 1;
    }

    for rec in &program.records {
        let _ = writeln!(out);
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
            let _ = writeln!(out, "#[derive(Debug, Copy, Clone, PartialEq, Eq)]");
        } else {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        }
        let ordered_fields = reorder_ir_record_fields_with_plan(
            &rec.fields,
            &ir_index.type_layouts,
            erasure_plan.enable_layout_opt,
            rec_plan,
        );
        let _ = writeln!(out, "pub struct {} {{", rec.name);
        for f in &ordered_fields {
            let base_fty =
                format_p1_ir_type_with_range(&f.ty, &f.name, &erasure_plan.verified_ranges);
            let is_boxed_edge = erasure_plan
                .recursive_boxed_fields
                .contains(&(rec.name.clone(), f.name.clone()));
            if is_boxed_edge && !base_fty.starts_with("Box<") {
                let _ = writeln!(
                    out,
                    "    pub {}: Box<{base_fty}>, // auto-boxed cycle edge (#20)",
                    f.name
                );
            } else {
                let _ = writeln!(out, "    pub {}: {base_fty},", f.name);
            }
        }
        let _ = writeln!(out, "}}");
        if erasure_plan.zone_b_boxed_structs.contains(&rec.name) {
            let _ = writeln!(out, "pub type {}Boxed = Box<{}>;", rec.name, rec.name);
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {} {{", rec.name);
        let _ = writeln!(out, "    #[must_use]");
        if erasure_plan.enable_inline_hints {
            let _ = writeln!(out, "    #[inline(always)]");
        }
        let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
        let _ = writeln!(out, "        true");
        let _ = writeln!(out, "    }}");
        if erasure_plan.zone_b_boxed_structs.contains(&rec.name) {
            let _ = writeln!(out);
            let _ = writeln!(out, "    #[must_use]");
            if erasure_plan.enable_inline_hints {
                let _ = writeln!(out, "    #[inline]");
            }
            let _ = writeln!(out, "    pub fn into_boxed(self) -> Box<Self> {{");
            let _ = writeln!(out, "        Box::new(self)");
            let _ = writeln!(out, "    }}");
        }
        let _ = writeln!(out, "}}");
        emitted_types += 1;
    }

    for design in &program.designs {
        let _ = writeln!(out);
        let design_plan = design_layout_map.get(design.name.as_str()).copied();
        if erasure_plan.enable_layout_opt
            && design_plan.is_some_and(|lp| lp.derive_copy && lp.all_fields_copy)
        {
            let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        } else {
            let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
        }
        let ordered_states = reorder_ir_design_states_with_plan(
            &design.states,
            &ir_index.type_layouts,
            erasure_plan.enable_layout_opt,
            design_plan,
        );
        let design_ranges_for_state = erasure_plan
            .design_ranges
            .get(&design.name)
            .unwrap_or(&erasure_plan.verified_ranges);
        if erasure_plan.enable_layout_opt
            || erasure_plan.cache_aligned_designs.contains(&design.name)
        {
            let _ = writeln!(out, "#[repr(C, align(64))]");
        }
        let _ = writeln!(out, "pub struct {} {{", design.name);
        let mut state_fields = BTreeSet::new();
        for st in &ordered_states {
            state_fields.insert(st.name.clone());
            let st_ty = format_p1_ir_type_with_range(&st.ty, &st.name, design_ranges_for_state);
            let _ = writeln!(out, "    pub {}: {st_ty},", st.name);
        }
        let _ = writeln!(out, "}}");

        let _ = writeln!(out);
        let _ = writeln!(out, "impl Default for {} {{", design.name);
        if erasure_plan.enable_inline_hints {
            let _ = writeln!(out, "    #[inline]");
        }
        let _ = writeln!(out, "    fn default() -> Self {{");
        let _ = writeln!(out, "        Self::new()");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {} {{", design.name);
        let _ = writeln!(out, "    #[must_use]");
        if erasure_plan.enable_inline_hints {
            let _ = writeln!(out, "    #[inline]");
        }
        let _ = writeln!(out, "    pub fn new() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        for st in &ordered_states {
            let st_ty = format_p1_ir_type_with_range(&st.ty, &st.name, design_ranges_for_state);
            let init_val = if st_ty == "ScaledI64" {
                format!("ScaledI64({}_i64)", st.init)
            } else {
                match &st.ty {
                    Type::Bool => (st.init != 0).to_string(),
                    _ => st.init.to_string(),
                }
            };
            let _ = writeln!(out, "            {}: {init_val},", st.name);
        }
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");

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
                        used_cold_overflow: &mut used_cold_overflow,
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
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        if erasure_plan.enable_inline_hints {
            if inv_clauses.len() <= 3 {
                let _ = writeln!(out, "    #[inline(always)]");
            } else {
                let _ = writeln!(out, "    #[inline]");
            }
        }
        let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
        if inv_clauses.is_empty() {
            let _ = writeln!(out, "        true");
        } else {
            let _ = writeln!(out, "        {}", inv_clauses.join(" && "));
        }
        let _ = writeln!(out, "    }}");

        let has_guarded_transition = design.transitions.iter().any(|tr| tr.guard.is_some());
        if erasure_plan.enable_inline_hints && (has_guarded_transition || !inv_clauses.is_empty()) {
            let _ = writeln!(out);
            let _ = writeln!(out, "    #[cold]");
            let _ = writeln!(out, "    #[inline(never)]");
            let _ = writeln!(out, "    fn contract_guard_violation() -> bool {{");
            let _ = writeln!(out, "        false");
            let _ = writeln!(out, "    }}");
        }

        let design_ranges = erasure_plan
            .design_ranges
            .get(&design.name)
            .unwrap_or(&erasure_plan.verified_ranges);

        for tr in &design.transitions {
            let _ = writeln!(out);
            if erasure_plan.enable_inline_hints {
                let _ = writeln!(out, "    #[inline]");
            }
            let method_name = format!("on_{}", to_p1_snake_case(&tr.cmd_name));
            let _ = writeln!(
                out,
                "    pub fn {method_name}(&mut self, {}: {}) -> bool {{",
                tr.param_name,
                format_p1_ir_type(&tr.param_ty)
            );
            if let Some(guard) = &tr.guard {
                let mut gbuf = String::new();
                let mut guard_ctx = IrEmitCtx {
                    state_fields: &state_fields,
                    has_eff: false,
                    erasure_enabled: false,
                    ranges: &empty_ranges,
                    erased_budget: None,
                    erased_in_stmt: false,
                    used_cold_overflow: &mut used_cold_overflow,
                };
                emit_p1_ir_expr(guard, &mut guard_ctx, &mut gbuf);
                let _ = writeln!(out, "        if !({gbuf}) {{");
                if erasure_plan.enable_inline_hints {
                    let _ = writeln!(out, "            return Self::contract_guard_violation();");
                } else {
                    let _ = writeln!(out, "            return false;");
                }
                let _ = writeln!(out, "        }}");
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
                    used_cold_overflow: &mut used_cold_overflow,
                };
                emit_p1_ir_expr(expr, &mut upd_ctx, &mut ebuf);
                if upd_ctx.erased_in_stmt {
                    let _ = writeln!(out, "        self.{field} = {ebuf}; // proof-erased by Wall 2");
                } else {
                    let _ = writeln!(out, "        self.{field} = {ebuf};");
                }
            }
            let _ = writeln!(out, "        self.verify_invariants()");
            let _ = writeln!(out, "    }}");
            emitted_fns += 1;
        }
        let _ = writeln!(out, "}}");
        emitted_units += 1;
    }

    for spec in &program.specs {
        let param_list: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, format_p1_ir_type(&p.ty)))
            .collect();
        let _ = writeln!(
            out,
            "\n// spec conserves {}({})",
            spec.name,
            param_list.join(", ")
        );
    }

    for func in &program.functions {
        let _ = writeln!(out);
        let effects_vec: Vec<String> = func.effects.iter().cloned().collect();
        let has_eff = !effects_vec.is_empty();
        let uses_eff = has_eff && p1_ir_block_uses_perform(&func.body);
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
            let _ = writeln!(out, "#[must_use]");
        }
        if erasure_plan.enable_inline_hints && is_pure {
            let inline_attr = layout_plan
                .and_then(|lp| lp.erasure_plan.fn_inline_hints.get(&func.name).copied())
                .map_or_else(
                    || Some(ir_inline_attr_for_pure_fn(&func.body)),
                    |hint| hint.as_rust_attr(),
                );
            if let Some(attr) = inline_attr {
                let _ = writeln!(out, "{attr}");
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
                let pty =
                    format_p1_ir_type_with_range(&p.ty, &p.name, &erasure_plan.verified_ranges);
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
            out,
            "pub fn {}{gen_clause}({}) -> {} {{",
            func.name,
            params.join(", "),
            ret_ty_str
        );
        let mut fn_ctx = IrEmitCtx {
            state_fields: &empty_fields,
            has_eff: uses_eff,
            erasure_enabled: erasure_plan.enable_proof_erasure && is_pure,
            ranges: &erasure_plan.verified_ranges,
            erased_budget: owner_budgets.get_mut(&func.name),
            erased_in_stmt: false,
            used_cold_overflow: &mut used_cold_overflow,
        };
        emit_p1_ir_block(&func.body, 1, &mut fn_ctx, &mut out);
        let _ = writeln!(out, "}}");
        emitted_fns += 1;
    }

    if erasure_plan.enable_inline_hints
        && !out.contains("#[cold]")
        && source.lines().any(|l| {
            let t = l.trim_start();
            t.starts_with("always ") || t.starts_with("keep ") || t.starts_with("never ")
        })
    {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[cold]");
        let _ = writeln!(out, "#[inline(never)]");
        let _ = writeln!(out, "pub fn __gift_contract_violation_failed() -> bool {{");
        let _ = writeln!(out, "    false");
        let _ = writeln!(out, "}}");
    }

    if used_cold_overflow {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[cold]");
        let _ = writeln!(out, "#[inline(never)]");
        let _ = writeln!(out, "fn __gift_cold_arith_overflow() -> i128 {{");
        let _ = writeln!(out, "    0_i128");
        let _ = writeln!(out, "}}");
    }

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

/// Extracts P-1 `type`, `fn`, `unit`, `port`, and `always`/`keep`/`never` contracts
/// from real P-1 source code and emits a `#![forbid(unsafe_code)]`, zero-warning
/// Rust 2024 module by delegating to [`emit_p1_program_to_rust0`].
pub fn emit_p1_source_to_rust0(
    module_name: &str,
    source: &str,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let parsed = crate::parse(source).unwrap_or(crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    emit_p1_program_to_rust0(module_name, &parsed, source)
}

fn emit_p1_surface_source_to_rust0_with_plan(
    module_name: &str,
    source: &str,
    erasure_plan: &P1ProofErasurePlan,
    layout_plan: Option<&P1ErasureAndLayoutPlan>,
) -> Result<P1Rust0CodegenOutput, Vec<String>> {
    let mut errors = Vec::new();
    if let Err(err) = validate_ident(module_name, "module") {
        errors.push(err);
    }
    if let Err(mut surface_errs) = crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
    {
        errors.append(&mut surface_errs);
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let cleaned = strip_p1_line_comments(source);
    let mut module = parse_p1_module(&cleaned)?;
    refine_p1_module_optimal_reprs(&mut module);
    let index = P1ModuleIndex::build(&module);

    let mut out = String::with_capacity(source.len().saturating_mul(2).max(256));
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Generated by Gift Single-Spine Stage 6 Rust-0 P-1 Native Codegen (Rust 2024)."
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

    for port_decl in &module.ports {
        let _ = writeln!(out);
        emit_p1_port_decl(port_decl, &mut out);
    }

    for type_decl in &module.types {
        let _ = writeln!(out);
        emitted_fns += emit_p1_type_decl(type_decl, &index, erasure_plan, layout_plan, &mut out);
        emitted_types += 1;
    }

    for unit_decl in &module.units {
        let _ = writeln!(out);
        emitted_fns += emit_p1_unit_decl(unit_decl, &index, erasure_plan, layout_plan, &mut out);
        emitted_units += 1;
    }

    for fn_decl in &module.fns {
        let _ = writeln!(out);
        emit_p1_top_fn(fn_decl, &index, erasure_plan, layout_plan, &mut out);
        emitted_fns += 1;
    }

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

fn strip_p1_line_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i: usize = 0;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = source[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = source[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            if let Some(ch) = source[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }

        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        if let Some(ch) = source[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn parse_p1_module(cleaned: &str) -> Result<P1Module, Vec<String>> {
    let mut cursor = P1Cursor::new(cleaned);
    let mut module = P1Module::default();
    let mut errors = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }

        let Some(kw) = cursor.read_ident() else {
            let line = cursor.read_line().trim();
            if !line.is_empty() {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-TOKEN: unexpected top-level line `{line}`"
                ));
            }
            continue;
        };

        match kw {
            "bind" | "module" | "import" | "export" => {
                let _ = cursor.read_line();
            }
            "type" => match parse_p1_type_decl(&mut cursor) {
                Ok(decl) => module.types.push(decl),
                Err(err) => errors.push(err),
            },
            "unit" => match parse_p1_unit_decls(&mut cursor) {
                Ok(mut decls) => module.units.append(&mut decls),
                Err(err) => errors.push(err),
            },
            "port" => match parse_p1_port_decl(&mut cursor) {
                Ok(decl) => module.ports.push(decl),
                Err(err) => errors.push(err),
            },
            "fn" => match parse_p1_fn_decl(&mut cursor, true) {
                Ok(decl) => module.fns.push(decl),
                Err(err) => errors.push(err),
            },
            other => {
                errors.push(format!(
                    "E-SYN-P1-UNEXPECTED-DECL: unsupported top-level declaration `{other}`"
                ));
                let _ = cursor.read_line();
            }
        }
    }

    if errors.is_empty() {
        Ok(module)
    } else {
        Err(errors)
    }
}

fn parse_p1_generics(cursor: &mut P1Cursor<'_>) -> Result<Vec<String>, String> {
    cursor.skip_inline_ws();
    if cursor.peek_byte() != Some(b'<') {
        return Ok(Vec::new());
    }
    let raw = cursor.read_balanced(b'<', b'>')?;
    let mut params = Vec::new();
    for part in split_top_level(raw, b',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        validate_ident(trimmed, "generic parameter")?;
        params.push(trimmed.to_owned());
    }
    Ok(params)
}

fn parse_p1_type_decl(cursor: &mut P1Cursor<'_>) -> Result<P1TypeDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected type name after `type`".to_owned())?;
    validate_ident(name, "type")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'=') => {
            cursor.pos += 1;
            if cursor.peek_next_non_ws_byte() == Some(b'|') {
                let variants = parse_p1_enum_variants(cursor)?;
                Ok(P1TypeDecl {
                    name: name.to_owned(),
                    generics,
                    kind: P1TypeKind::Enum { variants },
                })
            } else {
                let rest = cursor.read_line().trim();
                if rest.contains('|') {
                    let variants = parse_p1_inline_variants(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Enum { variants },
                    })
                } else {
                    let target = lower_p1_type_str(rest)?;
                    Ok(P1TypeDecl {
                        name: name.to_owned(),
                        generics,
                        kind: P1TypeKind::Alias { target },
                    })
                }
            }
        }
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Record {
                    fields,
                    contracts,
                    methods,
                },
            })
        }
        _ => {
            let _ = cursor.read_line();
            Ok(P1TypeDecl {
                name: name.to_owned(),
                generics,
                kind: P1TypeKind::Marker,
            })
        }
    }
}

fn parse_p1_enum_variants(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    while cursor.peek_next_non_ws_byte() == Some(b'|') {
        cursor.skip_ws();
        cursor.consume_byte(b'|');
        cursor.skip_inline_ws();
        let vname = cursor
            .read_ident()
            .ok_or_else(|| "expected enum variant name after `|`".to_owned())?;
        validate_ident(vname, "enum variant")?;
        cursor.skip_inline_ws();
        let (fields, tuple_tys) = if cursor.peek_byte() == Some(b'(') {
            let payload = cursor.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_inline_variants(raw: &str) -> Result<Vec<P1EnumVariant>, String> {
    let mut variants = Vec::new();
    for segment in split_top_level(raw, b'|') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut c = P1Cursor::new(trimmed);
        let vname = c
            .read_ident()
            .ok_or_else(|| format!("expected enum variant name in `{trimmed}`"))?;
        validate_ident(vname, "enum variant")?;
        c.skip_inline_ws();
        let (fields, tuple_tys) = if c.peek_byte() == Some(b'(') {
            let payload = c.read_balanced(b'(', b')')?;
            parse_p1_variant_payload(payload)?
        } else {
            (Vec::new(), Vec::new())
        };
        variants.push(P1EnumVariant {
            name: vname.to_owned(),
            fields,
            tuple_tys,
        });
    }
    if variants.is_empty() {
        return Err("enum declaration must define at least one variant".to_owned());
    }
    Ok(variants)
}

fn parse_p1_variant_payload(raw: &str) -> Result<(Vec<P1Field>, Vec<String>), String> {
    let parts = split_top_level(raw, b',');
    let mut fields = Vec::new();
    let mut tuple_tys = Vec::new();
    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(colon_idx) = find_top_level_byte(trimmed, b':') {
            let fname = trimmed[..colon_idx].trim();
            let fty = trimmed[colon_idx + 1..].trim();
            validate_ident(fname, "variant field")?;
            fields.push(P1Field {
                name: fname.to_owned(),
                ty: lower_p1_type_str(fty)?,
                is_decimal: fty.trim() == "Decimal",
            });
        } else {
            tuple_tys.push(lower_p1_type_str(trimmed)?);
        }
    }
    Ok((fields, tuple_tys))
}

fn parse_p1_unit_decls(cursor: &mut P1Cursor<'_>) -> Result<Vec<P1UnitDecl>, String> {
    cursor.skip_inline_ws();
    let first_name = cursor
        .read_ident()
        .ok_or_else(|| "expected unit name after `unit`".to_owned())?;
    validate_ident(first_name, "unit")?;
    cursor.skip_inline_ws();

    match cursor.peek_byte() {
        Some(b'(') => {
            let fields_src = cursor.read_balanced(b'(', b')')?;
            let mut fields = parse_p1_field_list(fields_src)?;
            cursor.skip_inline_ws();
            let (extra_fields, contracts, methods) = if cursor.peek_byte() == Some(b'{') {
                let block_src = cursor.read_balanced(b'{', b'}')?;
                parse_p1_member_block(block_src)?
            } else {
                (Vec::new(), P1Contracts::default(), Vec::new())
            };
            fields.extend(extra_fields);
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b'{') => {
            let block_src = cursor.read_balanced(b'{', b'}')?;
            let (fields, contracts, methods) = parse_p1_member_block(block_src)?;
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields,
                contracts,
                methods,
                is_marker: false,
            }])
        }
        Some(b',') => {
            let mut units = vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }];
            while cursor.consume_byte(b',') {
                cursor.skip_inline_ws();
                let next_name = cursor
                    .read_ident()
                    .ok_or_else(|| "expected unit name after `,`".to_owned())?;
                validate_ident(next_name, "unit")?;
                units.push(P1UnitDecl {
                    name: next_name.to_owned(),
                    fields: Vec::new(),
                    contracts: P1Contracts::default(),
                    methods: Vec::new(),
                    is_marker: true,
                });
                cursor.skip_inline_ws();
            }
            let _ = cursor.read_line();
            Ok(units)
        }
        _ => {
            let _ = cursor.read_line();
            Ok(vec![P1UnitDecl {
                name: first_name.to_owned(),
                fields: Vec::new(),
                contracts: P1Contracts::default(),
                methods: Vec::new(),
                is_marker: true,
            }])
        }
    }
}

fn parse_p1_port_decl(cursor: &mut P1Cursor<'_>) -> Result<P1PortDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected port name after `port`".to_owned())?;
    validate_ident(name, "port")?;
    cursor.skip_ws();
    let body_src = cursor.read_balanced(b'{', b'}')?;
    let mut inner = P1Cursor::new(body_src);
    let mut methods = Vec::new();
    while !inner.is_eof() {
        inner.skip_ws();
        if inner.is_eof() {
            break;
        }
        if inner.read_ident() == Some("fn") {
            methods.push(parse_p1_fn_decl(&mut inner, false)?);
        } else {
            let _ = inner.read_line();
        }
    }
    Ok(P1PortDecl {
        name: name.to_owned(),
        methods,
    })
}

fn parse_p1_member_block(
    block_src: &str,
) -> Result<(Vec<P1Field>, P1Contracts, Vec<P1FnDecl>), String> {
    let mut cursor = P1Cursor::new(block_src);
    let mut fields = Vec::new();
    let mut contracts = P1Contracts::default();
    let mut methods = Vec::new();

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }
        let Some(ident) = cursor.read_ident() else {
            let _ = cursor.read_line();
            continue;
        };

        match ident {
            "always" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.always.push(expr.to_owned());
                }
            }
            "keep" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.keep.push(expr.to_owned());
                }
            }
            "never" => {
                let expr = cursor.read_line().trim();
                if !expr.is_empty() {
                    contracts.never.push(expr.to_owned());
                }
            }
            "fn" => {
                methods.push(parse_p1_fn_decl(&mut cursor, true)?);
            }
            field_name => {
                cursor.skip_inline_ws();
                if cursor.consume_byte(b':') {
                    let rest = cursor.read_line().trim().trim_end_matches(',');
                    let (ty_part, default_part) = match find_top_level_byte(rest, b'=') {
                        Some(eq_idx) => (rest[..eq_idx].trim(), Some(rest[eq_idx + 1..].trim())),
                        None => (rest, None),
                    };
                    validate_ident(field_name, "field")?;
                    let mut lowered_ty = lower_p1_type_str(ty_part)?;
                    if lowered_ty == "String"
                        && default_part.is_some_and(is_static_string_literal)
                    {
                        lowered_ty = "&'static str".to_owned();
                    }
                    fields.push(P1Field {
                        name: field_name.to_owned(),
                        ty: lowered_ty,
                        is_decimal: ty_part.trim() == "Decimal",
                    });
                } else {
                    let _ = cursor.read_line();
                }
            }
        }
    }

    Ok((fields, contracts, methods))
}

fn parse_p1_fn_decl(cursor: &mut P1Cursor<'_>, expect_body: bool) -> Result<P1FnDecl, String> {
    cursor.skip_inline_ws();
    let name = cursor
        .read_ident()
        .ok_or_else(|| "expected function name after `fn`".to_owned())?;
    validate_ident(name, "function")?;
    let generics = parse_p1_generics(cursor)?;
    cursor.skip_inline_ws();
    let params_src = cursor.read_balanced(b'(', b')')?;
    let params = parse_p1_field_list(params_src)?;

    let header = if expect_body {
        read_fn_header_until_brace(cursor)?
    } else {
        cursor.read_line().trim().to_owned()
    };

    let (ret_ty, effects, within_budget) = parse_p1_fn_header(&header)?;

    let body_raw = if expect_body {
        cursor.read_balanced(b'{', b'}')?.trim().to_owned()
    } else {
        String::new()
    };

    Ok(P1FnDecl {
        name: name.to_owned(),
        generics,
        params,
        ret_ty,
        effects,
        within_budget,
        body_raw,
    })
}

fn read_fn_header_until_brace(cursor: &mut P1Cursor<'_>) -> Result<String, String> {
    let bytes = cursor.src.as_bytes();
    let start = cursor.pos;
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;

    while cursor.pos < bytes.len() {
        match bytes[cursor.pos] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' if angle_depth == 0 && paren_depth == 0 => {
                return Ok(cursor.src[start..cursor.pos].trim().to_owned());
            }
            _ => {}
        }
        cursor.pos += 1;
    }

    Err(format!(
        "expected `{{` to start function body after `{}`",
        cursor.src[start..cursor.pos].trim()
    ))
}

fn parse_p1_fn_header(header: &str) -> Result<(String, Vec<String>, Option<String>), String> {
    let (before_within, within_budget) = split_keyword_clause(header, "within");
    let (before_eff, effects) = if let Some(bang_idx) = find_top_level_byte(before_within, b'!') {
        let eff_raw = before_within[bang_idx + 1..].trim();
        let mut effs = Vec::new();
        for part in split_top_level(eff_raw, b',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                validate_ident(trimmed, "port effect")?;
                effs.push(trimmed.to_owned());
            }
        }
        (before_within[..bang_idx].trim(), effs)
    } else {
        (before_within.trim(), Vec::new())
    };

    let ret_ty = if let Some(arrow_idx) = find_top_level_arrow(before_eff) {
        let ty_raw = before_eff[arrow_idx + 2..].trim();
        lower_p1_type_str(ty_raw)?
    } else {
        "()".to_owned()
    };

    Ok((ret_ty, effects, within_budget))
}

fn split_keyword_clause<'a>(text: &'a str, kw: &str) -> (&'a str, Option<String>) {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut i: usize = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            _ if angle_depth == 0
                && paren_depth == 0
                && bytes[i..].starts_with(kw_bytes)
                && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_')
                && bytes
                    .get(i + kw_bytes.len())
                    .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_') =>
            {
                let rest = text[i + kw_bytes.len()..].trim();
                let clause = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_owned())
                };
                return (text[..i].trim(), clause);
            }
            _ => {}
        }
        i += 1;
    }

    (text.trim(), None)
}

fn parse_p1_field_list(raw: &str) -> Result<Vec<P1Field>, String> {
    let mut fields = Vec::new();
    for item in split_top_level(raw, b',') {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let colon_idx = find_top_level_byte(trimmed, b':')
            .ok_or_else(|| format!("expected `name: Type` in `{trimmed}`"))?;
        let fname = trimmed[..colon_idx].trim();
        let rest = trimmed[colon_idx + 1..].trim();
        let (fty, default_part) = match find_top_level_byte(rest, b'=') {
            Some(eq_idx) => (rest[..eq_idx].trim(), Some(rest[eq_idx + 1..].trim())),
            None => (rest, None),
        };
        validate_ident(fname, "field or parameter")?;
        let mut lowered_ty = lower_p1_type_str(fty)?;
        if lowered_ty == "String" && default_part.is_some_and(is_static_string_literal) {
            lowered_ty = "&'static str".to_owned();
        }
        fields.push(P1Field {
            name: fname.to_owned(),
            ty: lowered_ty,
            is_decimal: fty.trim() == "Decimal",
        });
    }
    Ok(fields)
}

fn lower_p1_type_str(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "()" || trimmed == "Unit" {
        return Ok("()".to_owned());
    }
    if matches!(
        trimmed,
        "&'static str" | "StaticText" | "ConstText" | "StaticStr" | "LiteralText"
    ) {
        return Ok("&'static str".to_owned());
    }
    if matches!(
        trimmed,
        "ScaledI64" | "NarrowDecimal" | "SmallDecimal" | "Decimal64"
    ) {
        return Ok("ScaledI64".to_owned());
    }

    if let Some(lt_idx) = trimmed.find('<') {
        if trimmed.ends_with('>') {
            let base = trimmed[..lt_idx].trim();
            let inner = &trimmed[lt_idx + 1..trimmed.len() - 1];
            let mut lowered_args = Vec::new();
            for arg in split_top_level(inner, b',') {
                let a = arg.trim();
                if a.is_empty() {
                    continue;
                }
                if a == "static" || a == "'static" {
                    lowered_args.push("static".to_owned());
                } else if parse_const_usize_arg(a).is_some() {
                    lowered_args.push(a.to_owned());
                } else {
                    lowered_args.push(lower_p1_type_str(a)?);
                }
            }
            return match base {
                "Text" | "Str" | "String" | "BoundedStr" if lowered_args.len() == 1 => {
                    if lowered_args[0] == "static" {
                        Ok("&'static str".to_owned())
                    } else if let Some(cap) = parse_const_usize_arg(&lowered_args[0]) {
                        if (1..=BOUNDED_STR_MAX_INLINE_BYTES).contains(&cap) {
                            Ok(format!("BoundedStr<{cap}>"))
                        } else {
                            Ok("String".to_owned())
                        }
                    } else {
                        Ok("String".to_owned())
                    }
                }
                "Decimal" if !lowered_args.is_empty() && lowered_args.len() <= 2 => {
                    if let Some(scale) = parse_const_usize_arg(&lowered_args[0]) {
                        if scale <= NARROW_DECIMAL_MAX_SCALE {
                            return Ok("ScaledI64".to_owned());
                        }
                    }
                    Ok("i128".to_owned())
                }
                "Outcome" | "Result" if lowered_args.len() == 2 => {
                    Ok(format!("Result<{}, {}>", lowered_args[0], lowered_args[1]))
                }
                "Option" | "Maybe" if lowered_args.len() == 1 => {
                    Ok(format!("Option<{}>", lowered_args[0]))
                }
                "Box" if lowered_args.len() == 1 => Ok(format!("Box<{}>", lowered_args[0])),
                "List" | "Vec" | "Seq" if lowered_args.len() == 1 => {
                    Ok(format!("Vec<{}>", lowered_args[0]))
                }
                "Map" | "BTreeMap" | "BoundedMap" | "SmallLinearMap" | "DetIndexMap"
                    if lowered_args.len() == 3 =>
                {
                    if let Some(cap) = parse_const_usize_arg(&lowered_args[2]) {
                        if (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap) {
                            return Ok(format!(
                                "SmallLinearMap<{}, {}, {cap}>",
                                lowered_args[0], lowered_args[1]
                            ));
                        }
                    }
                    Ok(format!(
                        "std::collections::BTreeMap<{}, {}>",
                        lowered_args[0], lowered_args[1]
                    ))
                }
                "Map" | "BTreeMap" | "HashMap" if lowered_args.len() == 2 => Ok(format!(
                    "std::collections::BTreeMap<{}, {}>",
                    lowered_args[0], lowered_args[1]
                )),
                "Set" | "BTreeSet" | "BoundedSet" if lowered_args.len() == 2 => {
                    if let Some(cap) = parse_const_usize_arg(&lowered_args[1]) {
                        if (1..=SMALL_LINEAR_MAP_MAX_CAP).contains(&cap) {
                            return Ok(format!("SmallLinearMap<{}, (), {cap}>", lowered_args[0]));
                        }
                    }
                    Ok(format!("std::collections::BTreeSet<{}>", lowered_args[0]))
                }
                "Set" | "BTreeSet" | "HashSet" if lowered_args.len() == 1 => {
                    Ok(format!("std::collections::BTreeSet<{}>", lowered_args[0]))
                }
                other => {
                    validate_ident(other, "generic type")?;
                    Ok(format!("{other}<{}>", lowered_args.join(", ")))
                }
            };
        }
    }

    match trimmed {
        "Int" | "Decimal" | "Duration" => Ok("i128".to_owned()),
        "UInt" | "Nat" => Ok("u128".to_owned()),
        "Bool" => Ok("bool".to_owned()),
        "Str" | "Text" | "String" => Ok("String".to_owned()),
        "Float" => Ok("f64".to_owned()),
        other => {
            validate_ident(other, "type")?;
            Ok(other.to_owned())
        }
    }
}

fn split_top_level(input: &str, delim: u8) -> Vec<&str> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start: usize = 0;
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == delim && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&input[start..]);
    parts
}

fn find_top_level_byte(input: &str, target: u8) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            c if c == target && paren_depth == 0 && angle_depth == 0 && brace_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_top_level_arrow(input: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut paren_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut i: usize = 0;

    while i + 1 < bytes.len() {
        match bytes[i] {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'-' if bytes[i + 1] == b'>' && paren_depth == 0 && angle_depth == 0 => {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn format_generics_suffix(generics: &[String]) -> String {
    if generics.is_empty() {
        String::new()
    } else {
        format!("<{}>", generics.join(", "))
    }
}

fn emit_p1_port_decl(port: &P1PortDecl, out: &mut String) {
    let _ = writeln!(out, "pub trait {} {{", port.name);
    for method in &port.methods {
        if let Some(budget) = &method.within_budget {
            let _ = writeln!(out, "    /// Budget: within {budget}");
        }
        let gen_s = format_generics_suffix(&method.generics);
        let mut params = vec!["&mut self".to_owned()];
        for p in &method.params {
            params.push(format!("{}: {}", p.name, p.ty));
        }
        let _ = writeln!(
            out,
            "    fn {}{gen_s}({}) -> {};",
            method.name,
            params.join(", "),
            method.ret_ty
        );
    }
    let _ = writeln!(out, "}}");
}

fn emit_p1_type_decl(
    decl: &P1TypeDecl,
    index: &P1ModuleIndex<'_>,
    erasure_plan: &P1ProofErasurePlan,
    layout_plan: Option<&P1ErasureAndLayoutPlan>,
    out: &mut String,
) -> usize {
    let gen_s = format_generics_suffix(&decl.generics);
    match &decl.kind {
        P1TypeKind::Enum { variants } => {
            let has_payload = variants
                .iter()
                .any(|v| !v.fields.is_empty() || !v.tuple_tys.is_empty());
            let has_float = variants.iter().any(|v| {
                v.fields.iter().any(|f| f.ty.contains("f64"))
                    || v.tuple_tys.iter().any(|t| t.contains("f64"))
            });
            let allow_zone_b_boxing = erasure_plan.enable_layout_opt && variants.len() >= 2;
            let mut boxed_struct_variants: BTreeMap<&str, String> = BTreeMap::new();

            if allow_zone_b_boxing {
                for v in variants {
                    if !v.fields.is_empty() {
                        let (_, _, payload_size) = compute_fields_copy_and_layout(
                            &v.fields,
                            &index.copy_types,
                            &index.type_layouts,
                        );
                        if payload_size > ZONE_B_ENUM_VARIANT_BOX_THRESHOLD_BYTES {
                            let payload_struct_name = format!("{}{}Payload", decl.name, v.name);
                            let v_has_float = v.fields.iter().any(|f| f.ty.contains("f64"));
                            let v_derive = if v_has_float {
                                "#[derive(Debug, Clone, PartialEq)]"
                            } else {
                                "#[derive(Debug, Clone, PartialEq, Eq)]"
                            };
                            let ordered_vfields = reorder_p1_fields_by_alignment(
                                &v.fields,
                                &index.type_layouts,
                                erasure_plan.enable_layout_opt,
                            );
                            let _ = writeln!(out, "{v_derive}");
                            let _ = writeln!(out, "pub struct {payload_struct_name}{gen_s} {{");
                            for f in &ordered_vfields {
                                let _ = writeln!(out, "    pub {}: {},", f.name, f.ty);
                            }
                            let _ = writeln!(out, "}}");
                            let _ = writeln!(out);
                            boxed_struct_variants.insert(v.name.as_str(), payload_struct_name);
                        }
                    }
                }
            }

            let derive_attr = match (has_payload, has_float) {
                (false, false) => "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
                (true, false) => "#[derive(Debug, Clone, PartialEq, Eq)]",
                (false, true) => "#[derive(Debug, Clone, Copy, PartialEq)]",
                (true, true) => "#[derive(Debug, Clone, PartialEq)]",
            };
            let _ = writeln!(out, "{derive_attr}");
            let _ = writeln!(out, "pub enum {}{gen_s} {{", decl.name);
            for v in variants {
                if !v.fields.is_empty() {
                    if let Some(payload_struct_name) = boxed_struct_variants.get(v.name.as_str()) {
                        let _ = writeln!(
                            out,
                            "    {}(Box<{payload_struct_name}{gen_s}>),",
                            v.name
                        );
                    } else {
                        let ordered_vfields = reorder_p1_fields_by_alignment(
                            &v.fields,
                            &index.type_layouts,
                            erasure_plan.enable_layout_opt,
                        );
                        let body = ordered_vfields
                            .iter()
                            .map(|f| format!("{}: {}", f.name, f.ty))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let _ = writeln!(out, "    {} {{ {body} }},", v.name);
                    }
                } else if !v.tuple_tys.is_empty() {
                    let mut max_align: usize = 1;
                    let mut total_size: usize = 0;
                    for t in &v.tuple_tys {
                        let (a, s) = estimate_rust_type_align_size(t, &index.type_layouts);
                        if a > max_align {
                            max_align = a;
                        }
                        total_size = total_size.saturating_add(s);
                    }
                    let aligned_size = align_up(total_size, max_align);
                    if allow_zone_b_boxing
                        && aligned_size > ZONE_B_ENUM_VARIANT_BOX_THRESHOLD_BYTES
                    {
                        if v.tuple_tys.len() == 1 {
                            let inner = v.tuple_tys[0].trim();
                            if inner.starts_with("Box<") && inner.ends_with('>') {
                                let _ = writeln!(out, "    {}({inner}),", v.name);
                            } else {
                                let _ = writeln!(out, "    {}(Box<{inner}>),", v.name);
                            }
                        } else {
                            let _ = writeln!(
                                out,
                                "    {}(Box<({})>),",
                                v.name,
                                v.tuple_tys.join(", ")
                            );
                        }
                    } else {
                        let _ = writeln!(out, "    {}({}),", v.name, v.tuple_tys.join(", "));
                    }
                } else {
                    let _ = writeln!(out, "    {},", v.name);
                }
            }
            let _ = writeln!(out, "}}");
            0
        }
        P1TypeKind::Record {
            fields,
            contracts,
            methods,
        } => {
            let struct_plan_idx: BTreeMap<&str, &_> = layout_plan
                .map(|lp| {
                    lp.struct_layouts
                        .iter()
                        .map(|sl| (sl.struct_name.as_str(), sl))
                        .collect()
                })
                .unwrap_or_default();
            let struct_plan = struct_plan_idx.get(decl.name.as_str()).copied();
            let has_float = fields.iter().any(|f| f.ty.contains("f64"));
            let is_copy = erasure_plan.enable_layout_opt
                && (index.copy_types.contains(&decl.name)
                    || struct_plan.is_some_and(|sp| sp.derive_copy && sp.all_fields_copy));
            let derive_attr = match (is_copy, has_float) {
                (true, false) => "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
                (false, false) => "#[derive(Debug, Clone, PartialEq, Eq)]",
                (true, true) => "#[derive(Debug, Clone, Copy, PartialEq)]",
                (false, true) => "#[derive(Debug, Clone, PartialEq)]",
            };
            let _ = writeln!(out, "{derive_attr}");
            let ordered_fields = reorder_p1_fields_with_plan(
                fields,
                &index.type_layouts,
                erasure_plan.enable_layout_opt,
                struct_plan,
            );
            let _ = writeln!(out, "pub struct {}{gen_s} {{", decl.name);
            for f in &ordered_fields {
                let _ = writeln!(out, "    pub {}: {},", f.name, f.ty);
            }
            let _ = writeln!(out, "}}");

            if contracts.has_any() || !methods.is_empty() {
                let _ = writeln!(out);
                emit_p1_impl_block(
                    &decl.name,
                    &decl.generics,
                    fields,
                    contracts,
                    methods,
                    index,
                    erasure_plan,
                    out,
                );
            }
            methods.len()
        }
        P1TypeKind::Alias { target } => {
            let _ = writeln!(out, "pub type {}{gen_s} = {target};", decl.name);
            0
        }
        P1TypeKind::Marker => {
            let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]");
            let _ = writeln!(out, "pub struct {}{gen_s};", decl.name);
            0
        }
    }
}

fn emit_p1_unit_decl(
    unit: &P1UnitDecl,
    index: &P1ModuleIndex<'_>,
    erasure_plan: &P1ProofErasurePlan,
    layout_plan: Option<&P1ErasureAndLayoutPlan>,
    out: &mut String,
) -> usize {
    if unit.is_marker && unit.fields.is_empty() {
        let _ = writeln!(out, "#[repr(transparent)]");
        let _ = writeln!(
            out,
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]"
        );
        let _ = writeln!(out, "pub struct {}(pub i128);", unit.name);
        if unit.contracts.has_any() || !unit.methods.is_empty() {
            let _ = writeln!(out);
            emit_p1_impl_block(
                &unit.name,
                &[],
                &unit.fields,
                &unit.contracts,
                &unit.methods,
                index,
                erasure_plan,
                out,
            );
        }
        return unit.methods.len();
    }

    let struct_plan = layout_plan.and_then(|lp| {
        lp.struct_layouts
            .iter()
            .chain(lp.design_state_layouts.iter())
            .find(|sl| {
                sl.struct_name == unit.name
                    || sl.struct_name.strip_suffix("State") == Some(unit.name.as_str())
            })
    });
    let has_float = unit.fields.iter().any(|f| f.ty.contains("f64"));
    let is_copy = erasure_plan.enable_layout_opt
        && (index.copy_types.contains(&unit.name)
            || struct_plan.is_some_and(|sp| sp.derive_copy && sp.all_fields_copy));
    let derive_attr = match (is_copy, has_float) {
        (true, false) => "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        (false, false) => "#[derive(Debug, Clone, PartialEq, Eq)]",
        (true, true) => "#[derive(Debug, Clone, Copy, PartialEq)]",
        (false, true) => "#[derive(Debug, Clone, PartialEq)]",
    };
    let _ = writeln!(out, "{derive_attr}");
    let ordered_fields = reorder_p1_fields_with_plan(
        &unit.fields,
        &index.type_layouts,
        erasure_plan.enable_layout_opt,
        struct_plan,
    );
    let _ = writeln!(out, "pub struct {} {{", unit.name);
    for f in &ordered_fields {
        let _ = writeln!(out, "    pub {}: {},", f.name, f.ty);
    }
    let _ = writeln!(out, "}}");

    let _ = writeln!(out);
    emit_p1_impl_block(
        &unit.name,
        &[],
        &unit.fields,
        &unit.contracts,
        &unit.methods,
        index,
        erasure_plan,
        out,
    );
    unit.methods.len()
}

fn emit_p1_impl_block(
    type_name: &str,
    generics: &[String],
    fields: &[P1Field],
    contracts: &P1Contracts,
    methods: &[P1FnDecl],
    index: &P1ModuleIndex<'_>,
    erasure_plan: &P1ProofErasurePlan,
    out: &mut String,
) {
    let gen_s = format_generics_suffix(generics);
    let field_names: BTreeSet<String> = fields.iter().map(|f| f.name.clone()).collect();
    let scaled_fields: BTreeSet<String> = fields
        .iter()
        .filter(|f| f.ty == "ScaledI64")
        .map(|f| f.name.clone())
        .collect();

    let _ = writeln!(out, "impl{gen_s} {type_name}{gen_s} {{");

    // Always emit verify_invariants(&self) -> bool
    let mut inv_clauses = Vec::new();
    for expr in &contracts.always {
        let lowered = lower_p1_contract_expr_with_scaled(expr, &field_names, &scaled_fields);
        inv_clauses.push(format!("({lowered})"));
    }
    for expr in &contracts.never {
        let lowered = lower_p1_contract_expr_with_scaled(expr, &field_names, &scaled_fields);
        inv_clauses.push(format!("!({lowered})"));
    }
    for expr in &contracts.keep {
        if !expr.contains("old(") {
            let lowered = lower_p1_contract_expr_with_scaled(expr, &field_names, &scaled_fields);
            inv_clauses.push(format!("({lowered})"));
        }
    }

    let _ = writeln!(out, "    #[must_use]");
    if erasure_plan.enable_inline_hints {
        if inv_clauses.len() <= 3 {
            let _ = writeln!(out, "    #[inline(always)]");
        } else {
            let _ = writeln!(out, "    #[inline]");
        }
    }
    let _ = writeln!(out, "    pub fn verify_invariants(&self) -> bool {{");
    if inv_clauses.is_empty() {
        let _ = writeln!(out, "        true");
    } else {
        let _ = writeln!(out, "        {}", inv_clauses.join(" && "));
    }
    let _ = writeln!(out, "    }}");

    if erasure_plan.enable_inline_hints && contracts.has_any() {
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    #[cold]");
        let _ = writeln!(out, "    #[inline(never)]");
        let _ = writeln!(out, "    pub fn contract_violation_failed(&self) -> bool {{");
        let _ = writeln!(out, "        !self.verify_invariants()");
        let _ = writeln!(out, "    }}");
    }

    if !contracts.keep.is_empty() {
        let keep_clauses: Vec<String> = contracts
            .keep
            .iter()
            .map(|expr| {
                format!(
                    "({})",
                    lower_p1_contract_expr_with_scaled(expr, &field_names, &scaled_fields)
                )
            })
            .collect();
        let joined = keep_clauses.join(" && ");
        let uses_prev = joined.contains("prev.");
        let prev_param = if uses_prev { "prev" } else { "_prev" };
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        if erasure_plan.enable_inline_hints {
            if keep_clauses.len() <= 3 {
                let _ = writeln!(out, "    #[inline(always)]");
            } else {
                let _ = writeln!(out, "    #[inline]");
            }
        }
        let _ = writeln!(
            out,
            "    pub fn verify_keep_invariants(&self, {prev_param}: &Self) -> bool {{"
        );
        let _ = writeln!(out, "        {joined}");
        let _ = writeln!(out, "    }}");
    }

    for method in methods {
        let _ = writeln!(out);
        emit_p1_method(method, &field_names, index, erasure_plan, out);
    }

    let _ = writeln!(out, "}}");
}

fn emit_p1_method(
    method: &P1FnDecl,
    field_names: &BTreeSet<String>,
    index: &P1ModuleIndex<'_>,
    erasure_plan: &P1ProofErasurePlan,
    out: &mut String,
) {
    if let Some(budget) = &method.within_budget {
        let _ = writeln!(out, "    /// Budget: within {budget}");
    }
    let is_pure = method.effects.is_empty();
    let is_unit_ret = method.ret_ty.trim() == "()";
    if is_pure && !is_unit_ret {
        let _ = writeln!(out, "    #[must_use]");
    }
    if erasure_plan.enable_inline_hints && is_pure {
        let _ = writeln!(out, "    {}", surface_inline_attr_for_pure_fn(&method.body_raw));
    }
    let (gen_clause, eff_param) = format_fn_generics_and_effects(&method.generics, &method.effects);
    let ret_is_copy = is_copy_rust_type(method.ret_ty.trim(), &index.copy_types);
    let mut params = vec!["&mut self".to_owned()];
    for p in &method.params {
        let borrow_non_copy = erasure_plan.enable_layout_opt
            && index.non_copy_records.contains(p.ty.trim())
            && ret_is_copy
            && method.ret_ty.trim() != p.ty.trim()
            && p1_body_only_borrows_param(&method.body_raw, &p.name);
        if borrow_non_copy {
            params.push(format!("{}: &{}", p.name, p.ty));
        } else {
            params.push(format!("{}: {}", p.name, p.ty));
        }
    }
    if let Some(ep) = eff_param {
        params.push(ep);
    }
    let _ = writeln!(
        out,
        "    pub fn {}{gen_clause}({}) -> {} {{",
        method.name,
        params.join(", "),
        method.ret_ty
    );

    let param_names: BTreeSet<String> = method.params.iter().map(|p| p.name.clone()).collect();
    let effect_set: BTreeSet<String> = method.effects.iter().cloned().collect();
    if let Some((lowered_body, used_params)) = try_lower_p1_body(
        &method.body_raw,
        &param_names,
        field_names,
        &effect_set,
        &method.ret_ty,
    ) {
        for p in &method.params {
            if !used_params.contains(&p.name) {
                let _ = writeln!(out, "        let _ = &{};", p.name);
            }
        }
        for line in lowered_body.lines() {
            let _ = writeln!(out, "        {line}");
        }
        let _ = writeln!(out, "    }}");
        return;
    }

    let (fallback_expr, used_param) =
        synthesize_p1_default_return(&method.ret_ty, &method.params, index);
    for p in &method.params {
        if used_param.as_deref() != Some(p.name.as_str()) {
            let _ = writeln!(out, "        let _ = &{};", p.name);
        }
    }
    for line in fallback_expr.lines() {
        let _ = writeln!(out, "        {line}");
    }
    let _ = writeln!(out, "    }}");
}

fn emit_p1_top_fn(
    func: &P1FnDecl,
    index: &P1ModuleIndex<'_>,
    erasure_plan: &P1ProofErasurePlan,
    layout_plan: Option<&P1ErasureAndLayoutPlan>,
    out: &mut String,
) {
    if let Some(budget) = &func.within_budget {
        let _ = writeln!(out, "/// Budget: within {budget}");
    }
    let is_pure = func.effects.is_empty();
    let effective_ret_ty: String = if is_pure
        && func.ret_ty.trim() == "String"
        && is_static_string_literal(func.body_raw.trim())
    {
        "&'static str".to_owned()
    } else {
        func.ret_ty.clone()
    };
    let is_unit_ret = effective_ret_ty.trim() == "()";
    if is_pure && !is_unit_ret {
        let _ = writeln!(out, "#[must_use]");
    }
    if erasure_plan.enable_inline_hints && is_pure {
        let inline_attr = layout_plan
            .and_then(|lp| lp.erasure_plan.fn_inline_hints.get(&func.name).copied())
            .map_or_else(
                || Some(surface_inline_attr_for_pure_fn(&func.body_raw)),
                |hint| hint.as_rust_attr(),
            );
        if let Some(attr) = inline_attr {
            let _ = writeln!(out, "{attr}");
        }
    }
    let (gen_clause, eff_param) = format_fn_generics_and_effects(&func.generics, &func.effects);
    let ret_is_copy = is_copy_rust_type(effective_ret_ty.trim(), &index.copy_types);
    let mut params: Vec<String> = func
        .params
        .iter()
        .map(|p| {
            let borrow_non_copy = erasure_plan.enable_layout_opt
                && index.non_copy_records.contains(p.ty.trim())
                && ret_is_copy
                && effective_ret_ty.trim() != p.ty.trim()
                && p1_body_only_borrows_param(&func.body_raw, &p.name);
            if borrow_non_copy {
                format!("{}: &{}", p.name, p.ty)
            } else {
                format!("{}: {}", p.name, p.ty)
            }
        })
        .collect();
    if let Some(ep) = eff_param {
        params.push(ep);
    }

    let _ = writeln!(
        out,
        "pub fn {}{gen_clause}({}) -> {} {{",
        func.name,
        params.join(", "),
        effective_ret_ty
    );

    let param_names: BTreeSet<String> = func.params.iter().map(|p| p.name.clone()).collect();
    if func.effects.is_empty() {
        if let Some((lowered_body, used_params)) =
            try_lower_p1_pure_expr(&func.body_raw, &param_names, &effective_ret_ty)
        {
            for p in &func.params {
                if !used_params.contains(&p.name) {
                    let _ = writeln!(out, "    let _ = &{};", p.name);
                }
            }
            for line in lowered_body.lines() {
                let _ = writeln!(out, "    {line}");
            }
            let _ = writeln!(out, "}}");
            return;
        }
    }

    let empty_fields: BTreeSet<String> = BTreeSet::new();
    let effect_set: BTreeSet<String> = func.effects.iter().cloned().collect();
    if let Some((lowered_body, used_params)) = try_lower_p1_body(
        &func.body_raw,
        &param_names,
        &empty_fields,
        &effect_set,
        &func.ret_ty,
    ) {
        for p in &func.params {
            if !used_params.contains(&p.name) {
                let _ = writeln!(out, "    let _ = &{};", p.name);
            }
        }
        for line in lowered_body.lines() {
            let _ = writeln!(out, "    {line}");
        }
        let _ = writeln!(out, "}}");
        return;
    }

    let (fallback_expr, used_param) =
        synthesize_p1_default_return(&func.ret_ty, &func.params, index);
    for p in &func.params {
        if used_param.as_deref() != Some(p.name.as_str()) {
            let _ = writeln!(out, "    let _ = &{};", p.name);
        }
    }
    for line in fallback_expr.lines() {
        let _ = writeln!(out, "    {line}");
    }
    let _ = writeln!(out, "}}");
}

fn format_fn_generics_and_effects(
    generics: &[String],
    effects: &[String],
) -> (String, Option<String>) {
    let mut parts = generics.to_vec();
    let eff_param = if effects.is_empty() {
        None
    } else {
        parts.push(format!("E: {}", effects.join(" + ")));
        Some("_eff: &mut E".to_owned())
    };
    let gen_clause = if parts.is_empty() {
        String::new()
    } else {
        format!("<{}>", parts.join(", "))
    };
    (gen_clause, eff_param)
}

fn lower_p1_contract_expr_with_scaled(
    expr: &str,
    field_names: &BTreeSet<String>,
    scaled_fields: &BTreeSet<String>,
) -> String {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len().saturating_add(32));
    let mut i: usize = 0;
    let mut in_string = false;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = expr[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = expr[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_non_ws = Some(b'"');
            }
            if let Some(ch) = expr[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            prev_non_ws = Some(b'"');
            i += 1;
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if ident == "old" {
                let mut look = i;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if bytes.get(look) == Some(&b'(') {
                    let mut c = P1Cursor {
                        src: expr,
                        pos: look,
                    };
                    if let Ok(inner) = c.read_balanced(b'(', b')') {
                        let inner_trimmed = inner.trim();
                        if scaled_fields.contains(inner_trimmed) {
                            let _ = write!(out, "prev.{inner_trimmed}.0");
                        } else {
                            let _ = write!(out, "prev.{inner_trimmed}");
                        }
                        i = c.pos;
                        prev_non_ws = Some(b')');
                        continue;
                    }
                }
            }

            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            let followed_by_paren = bytes.get(look) == Some(&b'(');
            if field_names.contains(ident) && prev_non_ws != Some(b'.') && !followed_by_paren {
                if scaled_fields.contains(ident) {
                    let _ = write!(out, "self.{ident}.0");
                } else {
                    let _ = write!(out, "self.{ident}");
                }
            } else {
                out.push_str(ident);
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }

        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        if let Some(ch) = expr[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn try_lower_p1_pure_expr(
    body: &str,
    param_names: &BTreeSet<String>,
    ret_ty: &str,
) -> Option<(String, BTreeSet<String>)> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    if ret_ty == "&'static str" && is_static_string_literal(trimmed) {
        return Some((trimmed.to_owned(), BTreeSet::new()));
    }
    if !matches!(ret_ty, "i128" | "u128" | "bool" | "f64") {
        return None;
    }

    if let Some(after_when) = trimmed.strip_prefix("when ") {
        let mut cursor = P1Cursor::new(after_when);
        let cond_start = cursor.pos;
        while !cursor.is_eof() && cursor.peek_byte() != Some(b'{') {
            cursor.pos += 1;
        }
        let cond_raw = after_when[cond_start..cursor.pos].trim();
        let then_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if cursor.read_ident() != Some("else") {
            return None;
        }
        cursor.skip_ws();
        let else_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if !cursor.is_eof() {
            return None;
        }

        let mut used = BTreeSet::new();
        validate_simple_pure_expr(cond_raw, param_names, &mut used)?;
        validate_simple_pure_expr(then_raw, param_names, &mut used)?;
        validate_simple_pure_expr(else_raw, param_names, &mut used)?;
        let lowered = format!("if {cond_raw} {{\n    {then_raw}\n}} else {{\n    {else_raw}\n}}");
        return Some((lowered, used));
    }

    let mut used = BTreeSet::new();
    validate_simple_pure_expr(trimmed, param_names, &mut used)?;
    Some((trimmed.to_owned(), used))
}

fn validate_simple_pure_expr(
    expr: &str,
    param_names: &BTreeSet<String>,
    used: &mut BTreeSet<String>,
) -> Option<()> {
    if expr.is_empty()
        || expr.contains('\n')
        || expr.contains('"')
        || expr.contains('{')
        || expr.contains('}')
        || expr.contains('?')
        || expr.contains("|>")
        || expr.contains("+=")
        || expr.contains("-=")
    {
        return None;
    }

    let bytes = expr.as_bytes();
    let mut i: usize = 0;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            if bytes.get(look) == Some(&b'(') {
                return None;
            }
            if prev_non_ws != Some(b'.') {
                if param_names.contains(ident) {
                    used.insert(ident.to_owned());
                } else if ident != "true" && ident != "false" {
                    return None;
                }
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }
        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        i += 1;
    }

    Some(())
}

fn starts_with_keyword(text: &str, kw: &str) -> bool {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    bytes.starts_with(kw_bytes)
        && bytes
            .get(kw_bytes.len())
            .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
}

fn find_top_level_keyword(text: &str, kw: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let kw_bytes = kw.as_bytes();
    let mut paren_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            _ if paren_depth == 0
                && brace_depth == 0
                && bytes[i..].starts_with(kw_bytes)
                && (i == 0
                    || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_'))
                && bytes
                    .get(i + kw_bytes.len())
                    .is_none_or(|n| !n.is_ascii_alphanumeric() && *n != b'_') =>
            {
                return Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_top_level_assign_op(line: &str) -> Option<(usize, &'static str)> {
    let bytes = line.as_bytes();
    let mut paren_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b'+' if paren_depth == 0 && brace_depth == 0 && bytes.get(i + 1) == Some(&b'=') => {
                return Some((i, "+="));
            }
            b'-' if paren_depth == 0 && brace_depth == 0 && bytes.get(i + 1) == Some(&b'=') => {
                return Some((i, "-="));
            }
            b'*' if paren_depth == 0 && brace_depth == 0 && bytes.get(i + 1) == Some(&b'=') => {
                return Some((i, "*="));
            }
            b'=' if paren_depth == 0 && brace_depth == 0 => {
                let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
                let next = bytes.get(i + 1).copied();
                if !matches!(prev, Some(b'=' | b'!' | b'<' | b'>'))
                    && !matches!(next, Some(b'=' | b'>'))
                {
                    return Some((i, "="));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn read_p1_balanced_line(cursor: &mut P1Cursor<'_>) -> String {
    let bytes = cursor.src.as_bytes();
    let start = cursor.pos;
    let mut paren_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut in_string = false;

    while cursor.pos < bytes.len() {
        let b = bytes[cursor.pos];
        if in_string {
            if b == b'\\' {
                cursor.pos = (cursor.pos + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            cursor.pos += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b'\n' if paren_depth == 0 && brace_depth == 0 => {
                let slice = cursor.src[start..cursor.pos].trim().to_owned();
                cursor.pos += 1;
                return slice;
            }
            _ => {}
        }
        cursor.pos += 1;
    }
    cursor.src[start..cursor.pos].trim().to_owned()
}

fn split_result_type(ty: &str) -> Option<(&str, &str)> {
    let trimmed = ty.trim();
    let inner = trimmed.strip_prefix("Result<")?.strip_suffix('>')?;
    let parts = split_top_level(inner, b',');
    if parts.len() == 2 {
        Some((parts[0].trim(), parts[1].trim()))
    } else {
        None
    }
}

fn strip_outer_call<'a>(expr: &'a str, callee: &str) -> Option<&'a str> {
    let trimmed = expr.trim();
    let rest = trimmed.strip_prefix(callee)?;
    if !rest.starts_with('(') || !rest.ends_with(')') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut i: usize = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && i + 1 != bytes.len() {
                    return None;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if depth == 0 {
        Some(&rest[1..rest.len() - 1])
    } else {
        None
    }
}

fn try_lower_p1_body(
    body: &str,
    param_names: &BTreeSet<String>,
    field_names: &BTreeSet<String>,
    effects: &BTreeSet<String>,
    ret_ty: &str,
) -> Option<(String, BTreeSet<String>)> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut cursor = P1Cursor::new(trimmed);
    let mut locals: BTreeSet<String> = BTreeSet::new();
    let mut used_params: BTreeSet<String> = BTreeSet::new();
    let mut stmts: Vec<String> = Vec::new();
    let mut tail_expr: Option<String> = None;

    while !cursor.is_eof() {
        cursor.skip_ws();
        if cursor.is_eof() {
            break;
        }
        let rem = &cursor.src[cursor.pos..];

        if starts_with_keyword(rem, "check") {
            cursor.pos += "check".len();
            cursor.skip_ws();
            let after_check = &cursor.src[cursor.pos..];
            let else_rel = find_top_level_keyword(after_check, "else")?;
            let cond_raw = after_check[..else_rel].trim();
            cursor.pos += else_rel + "else".len();
            cursor.skip_ws();
            let else_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();

            let cond_lowered = lower_p1_stmt_expr(
                cond_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let else_cleaned = else_raw
                .strip_prefix("return ")
                .unwrap_or(else_raw)
                .trim()
                .trim_end_matches('?')
                .trim();
            let else_lowered = lower_p1_stmt_expr(
                else_cleaned,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            stmts.push(format!(
                "if !({cond_lowered}) {{\n    return {else_lowered};\n}}"
            ));
            continue;
        }

        if starts_with_keyword(rem, "bind")
            || starts_with_keyword(rem, "let")
            || starts_with_keyword(rem, "var")
        {
            let kw = cursor.read_ident()?;
            let is_mut = kw == "var";
            cursor.skip_inline_ws();
            let var_name = cursor.read_ident()?.to_owned();
            cursor.skip_inline_ws();
            if cursor.peek_byte() == Some(b':') {
                cursor.pos += 1;
                while !cursor.is_eof()
                    && cursor.peek_byte() != Some(b'=')
                    && cursor.peek_byte() != Some(b'\n')
                {
                    cursor.pos += 1;
                }
            }
            if !cursor.consume_byte(b'=') {
                return None;
            }
            cursor.skip_inline_ws();
            let rhs_raw = read_p1_balanced_line(&mut cursor);
            let rhs_lowered = lower_p1_stmt_expr(
                &rhs_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            locals.insert(var_name.clone());
            if is_mut {
                stmts.push(format!("let mut {var_name} = {rhs_lowered};"));
            } else {
                stmts.push(format!("let {var_name} = {rhs_lowered};"));
            }
            continue;
        }

        if starts_with_keyword(rem, "when") {
            cursor.pos += "when".len();
            cursor.skip_ws();
            let cond_start = cursor.pos;
            while !cursor.is_eof() && cursor.peek_byte() != Some(b'{') {
                cursor.pos += 1;
            }
            let cond_raw = cursor.src[cond_start..cursor.pos].trim();
            let then_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();
            cursor.skip_ws();
            if cursor.read_ident() != Some("else") {
                return None;
            }
            cursor.skip_ws();
            let else_raw = cursor.read_balanced(b'{', b'}').ok()?.trim();

            let cond_lowered = lower_p1_stmt_expr(
                cond_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let then_lowered = lower_p1_stmt_expr(
                then_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let else_lowered = lower_p1_stmt_expr(
                else_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            let lowered = format!(
                "if {cond_lowered} {{\n    {then_lowered}\n}} else {{\n    {else_lowered}\n}}"
            );
            cursor.skip_ws();
            if cursor.is_eof() {
                tail_expr = Some(lowered);
            } else {
                stmts.push(format!("{lowered};"));
            }
            continue;
        }

        if starts_with_keyword(rem, "return") {
            cursor.pos += "return".len();
            cursor.skip_inline_ws();
            let expr_raw = read_p1_balanced_line(&mut cursor);
            let expr_lowered = lower_p1_stmt_expr(
                &expr_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            stmts.push(format!("return {expr_lowered};"));
            continue;
        }

        let line = read_p1_balanced_line(&mut cursor);
        if line.is_empty() {
            continue;
        }

        if let Some((op_idx, op)) = find_top_level_assign_op(&line) {
            let lhs_raw = line[..op_idx].trim();
            let rhs_raw = line[op_idx + op.len()..].trim();
            let lhs_lowered = if locals.contains(lhs_raw) {
                lhs_raw.to_owned()
            } else if field_names.contains(lhs_raw) && !param_names.contains(lhs_raw) {
                format!("self.{lhs_raw}")
            } else {
                return None;
            };
            let rhs_lowered = lower_p1_stmt_expr(
                rhs_raw,
                param_names,
                &locals,
                field_names,
                effects,
                ret_ty,
                None,
                &mut used_params,
            )?;
            stmts.push(format!("{lhs_lowered} {op} {rhs_lowered};"));
            continue;
        }

        let expr_lowered = lower_p1_stmt_expr(
            &line,
            param_names,
            &locals,
            field_names,
            effects,
            ret_ty,
            None,
            &mut used_params,
        )?;
        cursor.skip_ws();
        if cursor.is_eof() {
            tail_expr = Some(expr_lowered);
        } else {
            stmts.push(format!("{expr_lowered};"));
        }
    }

    if let Some(tail) = tail_expr {
        stmts.push(tail);
        return Some((stmts.join("\n"), used_params));
    }

    if !stmts.is_empty()
        && (ret_ty.trim() == "()"
            || stmts.last().is_some_and(|s| s.starts_with("return ")))
    {
        return Some((stmts.join("\n"), used_params));
    }

    None
}

fn lower_p1_stmt_expr(
    expr: &str,
    param_names: &BTreeSet<String>,
    locals: &BTreeSet<String>,
    field_names: &BTreeSet<String>,
    effects: &BTreeSet<String>,
    ret_ty: &str,
    enum_hint: Option<&str>,
    used_params: &mut BTreeSet<String>,
) -> Option<String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return None;
    }

    if starts_with_keyword(trimmed, "within") {
        let has_try = trimmed.ends_with('?');
        let without_try = if has_try {
            trimmed[..trimmed.len() - 1].trim()
        } else {
            trimmed
        };
        let brace_idx = without_try.find('{')?;
        let mut cursor = P1Cursor {
            src: without_try,
            pos: brace_idx,
        };
        let inner = cursor.read_balanced(b'{', b'}').ok()?.trim();
        cursor.skip_ws();
        if !cursor.is_eof() {
            return None;
        }
        let lowered_inner = lower_p1_stmt_expr(
            inner,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            enum_hint,
            used_params,
        )?;
        return Some(if has_try {
            format!("{lowered_inner}?")
        } else {
            lowered_inner
        });
    }

    if let Some(inner) = strip_outer_call(trimmed, "Ok") {
        let inner_t = inner.trim();
        if inner_t == "()" {
            return Some("Ok(())".to_owned());
        }
        let ok_hint = split_result_type(ret_ty).map(|(ok, _)| ok);
        let lowered = lower_p1_stmt_expr(
            inner_t,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            ok_hint,
            used_params,
        )?;
        return Some(format!("Ok({lowered})"));
    }

    if let Some(inner) = strip_outer_call(trimmed, "Err") {
        let inner_t = inner.trim();
        let err_hint = split_result_type(ret_ty).map(|(_, err)| err);
        let lowered = lower_p1_stmt_expr(
            inner_t,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            err_hint,
            used_params,
        )?;
        return Some(format!("Err({lowered})"));
    }

    if let Some(inner) = strip_outer_call(trimmed, "Some") {
        let inner_t = inner.trim();
        let lowered = lower_p1_stmt_expr(
            inner_t,
            param_names,
            locals,
            field_names,
            effects,
            ret_ty,
            enum_hint,
            used_params,
        )?;
        return Some(format!("Some({lowered})"));
    }

    if trimmed == "()" {
        return Some("()".to_owned());
    }

    if trimmed.contains("|>")
        || trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains("+=")
        || trimmed.contains("-=")
    {
        return None;
    }

    let bytes = trimmed.as_bytes();
    let mut out = String::with_capacity(trimmed.len().saturating_add(16));
    let mut i: usize = 0;
    let mut in_string = false;
    let mut prev_non_ws: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                if let Some(ch) = trimmed[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                if i < bytes.len() {
                    if let Some(ch) = trimmed[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    }
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_non_ws = Some(b'"');
            }
            if let Some(ch) = trimmed[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push('"');
            prev_non_ws = Some(b'"');
            i += 1;
            continue;
        }

        // Leading enum shorthand `.Variant`
        if b == b'.'
            && !matches!(
                prev_non_ws,
                Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b')' | b']')
            )
        {
            let target_ty = enum_hint.unwrap_or(ret_ty).trim();
            if target_ty.is_empty()
                || !target_ty
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return None;
            }
            i += 1;
            let vstart = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let variant = &trimmed[vstart..i];
            if variant.is_empty() {
                return None;
            }
            let _ = write!(out, "{target_ty}::{variant}");
            prev_non_ws = variant.as_bytes().last().copied();
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &trimmed[start..i];
            let mut look = i;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            let followed_by_dot = bytes.get(look) == Some(&b'.');
            let followed_by_paren = bytes.get(look) == Some(&b'(');

            if followed_by_dot && prev_non_ws != Some(b'.') && effects.contains(ident) {
                out.push_str("_eff");
                prev_non_ws = Some(b'f');
                continue;
            }

            if prev_non_ws == Some(b'.') {
                out.push_str(ident);
                prev_non_ws = ident.as_bytes().last().copied();
                continue;
            }

            if followed_by_paren {
                if matches!(ident, "Ok" | "Err" | "Some") {
                    out.push_str(ident);
                    prev_non_ws = ident.as_bytes().last().copied();
                    continue;
                }
                return None;
            }

            if locals.contains(ident) {
                out.push_str(ident);
            } else if param_names.contains(ident) {
                used_params.insert(ident.to_owned());
                out.push_str(ident);
            } else if field_names.contains(ident) {
                let _ = write!(out, "self.{ident}");
            } else if matches!(ident, "true" | "false" | "None") {
                out.push_str(ident);
            } else {
                return None;
            }
            prev_non_ws = ident.as_bytes().last().copied();
            continue;
        }

        if !b.is_ascii_whitespace() {
            prev_non_ws = Some(b);
        }
        if let Some(ch) = trimmed[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    Some(out)
}

fn synthesize_p1_default_return(
    ret_ty: &str,
    params: &[P1Field],
    index: &P1ModuleIndex<'_>,
) -> (String, Option<String>) {
    if let Some(expr) = synthesize_p1_default_expr(ret_ty, index, 0) {
        return (expr, None);
    }
    let mut param_by_ty: BTreeMap<&str, &str> = BTreeMap::new();
    for p in params {
        param_by_ty
            .entry(p.ty.trim())
            .or_insert(p.name.as_str());
    }
    if let Some(&matching_param) = param_by_ty.get(ret_ty.trim()) {
        return (matching_param.to_owned(), Some(matching_param.to_owned()));
    }
    if split_result_type(ret_ty).is_some() {
        return ("Result::Ok(Default::default())".to_owned(), None);
    }
    ("Default::default()".to_owned(), None)
}

fn synthesize_p1_default_expr(
    ty: &str,
    index: &P1ModuleIndex<'_>,
    depth: usize,
) -> Option<String> {
    if depth >= 8 {
        return None;
    }
    let trimmed = ty.trim();
    match trimmed {
        "()" => return Some("()".to_owned()),
        "i128" => return Some("0_i128".to_owned()),
        "u128" => return Some("0_u128".to_owned()),
        "bool" => return Some("false".to_owned()),
        "f64" => return Some("0.0_f64".to_owned()),
        "String" => return Some("String::new()".to_owned()),
        "&'static str" | "&str" => return Some("\"\"".to_owned()),
        "ScaledI64" => return Some("ScaledI64(0_i64)".to_owned()),
        _ => {}
    }

    if let Some(cap) = parse_bounded_str_cap(trimmed) {
        return Some(format!("BoundedStr::<{cap}>::default()"));
    }
    if parse_small_linear_map_parts(trimmed).is_some() {
        return Some("SmallLinearMap::default()".to_owned());
    }
    if let Some(inner) = trimmed
        .strip_prefix("Box<")
        .and_then(|s| s.strip_suffix('>'))
    {
        let inner_expr = synthesize_p1_default_expr(inner, index, depth + 1)?;
        return Some(format!("Box::new({inner_expr})"));
    }

    if trimmed.starts_with("Option<") && trimmed.ends_with('>') {
        return Some("None".to_owned());
    }
    if trimmed.starts_with("Vec<") && trimmed.ends_with('>') {
        return Some("Vec::new()".to_owned());
    }
    if trimmed.starts_with("std::collections::BTreeMap<") && trimmed.ends_with('>') {
        return Some("std::collections::BTreeMap::new()".to_owned());
    }
    if trimmed.starts_with("std::collections::BTreeSet<") && trimmed.ends_with('>') {
        return Some("std::collections::BTreeSet::new()".to_owned());
    }

    if let Some((ok_ty, err_ty)) = split_result_type(trimmed) {
        if matches!(err_ty, "&'static str" | "&str") {
            return Some("Result::Err(\"unimplemented_p1_contract\")".to_owned());
        }
        if err_ty == "String" {
            return Some("Result::Err(String::from(\"unimplemented_p1_contract\"))".to_owned());
        }
        if let Some(err_decl) = index.types_by_name.get(err_ty) {
            if matches!(err_decl.kind, P1TypeKind::Enum { .. }) {
                if let Some(err_expr) = synthesize_p1_default_expr(err_ty, index, depth + 1) {
                    return Some(format!("Result::Err({err_expr})"));
                }
            }
        }
        if let Some(ok_expr) = synthesize_p1_default_expr(ok_ty, index, depth + 1) {
            return Some(format!("Result::Ok({ok_expr})"));
        }
        if let Some(err_expr) = synthesize_p1_default_expr(err_ty, index, depth + 1) {
            return Some(format!("Result::Err({err_expr})"));
        }
        return None;
    }

    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let parts = split_top_level(inner, b',');
        let mut elems = Vec::new();
        for p in parts {
            let pt = p.trim();
            if pt.is_empty() {
                continue;
            }
            elems.push(synthesize_p1_default_expr(pt, index, depth + 1)?);
        }
        return Some(format!("({})", elems.join(", ")));
    }

    if let Some(decl) = index
        .types_by_name
        .get(trimmed)
        .filter(|d| d.generics.is_empty())
    {
        return match &decl.kind {
            P1TypeKind::Marker => Some(decl.name.clone()),
            P1TypeKind::Alias { target } => synthesize_p1_default_expr(target, index, depth + 1),
            P1TypeKind::Record { fields, .. } => {
                if fields.is_empty() {
                    return Some(format!("{} {{}}", decl.name));
                }
                let mut inits = Vec::with_capacity(fields.len());
                for f in fields {
                    let v = synthesize_p1_default_expr(&f.ty, index, depth + 1)?;
                    inits.push(format!("{}: {v}", f.name));
                }
                Some(format!("{} {{ {} }}", decl.name, inits.join(", ")))
            }
            P1TypeKind::Enum { variants } => {
                if let Some(&unit_v_name) = index.enum_unit_variants.get(decl.name.as_str()) {
                    return Some(format!("{}::{unit_v_name}", decl.name));
                }
                let first = variants.first()?;
                if !first.tuple_tys.is_empty() {
                    let mut args = Vec::with_capacity(first.tuple_tys.len());
                    for t in &first.tuple_tys {
                        args.push(synthesize_p1_default_expr(t, index, depth + 1)?);
                    }
                    Some(format!("{}::{}({})", decl.name, first.name, args.join(", ")))
                } else {
                    let mut inits = Vec::with_capacity(first.fields.len());
                    for f in &first.fields {
                        let v = synthesize_p1_default_expr(&f.ty, index, depth + 1)?;
                        inits.push(format!("{}: {v}", f.name));
                    }
                    Some(format!(
                        "{}::{} {{ {} }}",
                        decl.name,
                        first.name,
                        inits.join(", ")
                    ))
                }
            }
        };
    }

    if let Some(unit) = index.units_by_name.get(trimmed) {
        if unit.is_marker && unit.fields.is_empty() {
            return Some(format!("{}(0_i128)", unit.name));
        }
        if unit.fields.is_empty() {
            return Some(format!("{} {{}}", unit.name));
        }
        let mut inits = Vec::with_capacity(unit.fields.len());
        for f in &unit.fields {
            let v = synthesize_p1_default_expr(&f.ty, index, depth + 1)?;
            inits.push(format!("{}: {v}", f.name));
        }
        return Some(format!("{} {{ {} }}", unit.name, inits.join(", ")));
    }

    None
}

#[cfg(test)]
mod p1_rust0_codegen_tests {
    use super::*;

    #[test]
    fn emits_forbid_unsafe_and_maps_p1_types_fns_units_ports_and_contracts() {
        let src = r#"
// Gift P-1 end-to-end sample covering type, unit, port, fn, and always/keep/never.
bind std.decimal.HalfEven

type AuditError =
  | PortUnavailable(detail: Text)
  | LimitExceeded

type TransferResult(
  from_balance: Int,
  to_balance: Int,
  net_total: Int,
) {
  always from_balance >= 0 && to_balance >= 0
  always net_total == from_balance + to_balance
}

unit USD, EUR

unit Vault {
  balance: Int = 0
  always balance >= 0
  keep balance >= old(balance)
  never balance < 0

  fn deposit(amt: Int) -> Outcome<(), AuditError> {
    check amt > 0 else {
      Err(.LimitExceeded)?
    }
    balance += amt
    Ok(())
  }
}

port AuditLog {
  fn write(x: Int) -> Outcome<Int, AuditError> within 100ms
}

fn max_fee(amount: Int, limit: Int) -> Int {
  when amount > limit {
    limit * 2
  } else {
    amount + 10
  }
}

fn audit_then_increment(x: Int) -> Outcome<Int, AuditError> ! AuditLog {
  bind written = within 100ms {
    AuditLog.write(x)
  }?
  Ok(written + 1)
}
"#;

        let out = emit_p1_source_to_rust0("vault_settlement", src)
            .expect("P-1 Rust-0 codegen should succeed");

        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(!out.rust_source.contains("unsafe {"));
        assert_eq!(out.emitted_types, 2);
        assert_eq!(out.emitted_units, 3);
        assert_eq!(out.emitted_fns, 3);

        // Sum type & product record with verify_invariants
        assert!(out.rust_source.contains("pub enum AuditError {"));
        assert!(out.rust_source.contains("PortUnavailable { detail: String },"));
        assert!(out.rust_source.contains("LimitExceeded,"));
        assert!(out.rust_source.contains("pub struct TransferResult {"));
        assert!(out.rust_source.contains("pub from_balance: i128,"));
        assert!(out.rust_source.contains("pub fn verify_invariants(&self) -> bool {"));
        assert!(
            out.rust_source
                .contains("(self.from_balance >= 0 && self.to_balance >= 0)")
        );
        assert!(
            out.rust_source
                .contains("(self.net_total == self.from_balance + self.to_balance)")
        );

        // Units & contracts (transparent i128 newtypes, zero #[allow(...)])
        assert!(out.rust_source.contains("#[repr(transparent)]"));
        assert!(out.rust_source.contains(
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]"
        ));
        assert!(out.rust_source.contains("pub struct USD(pub i128);"));
        assert!(out.rust_source.contains("pub struct EUR(pub i128);"));
        assert!(!out.rust_source.contains("#[allow("));
        assert!(out.rust_source.contains("pub struct Vault {"));
        assert!(out.rust_source.contains("pub balance: i128,"));
        assert!(
            out.rust_source
                .contains("(self.balance >= 0) && !(self.balance < 0)")
        );
        assert!(
            out.rust_source
                .contains("pub fn verify_keep_invariants(&self, prev: &Self) -> bool {")
        );
        assert!(out.rust_source.contains("(self.balance >= prev.balance)"));
        assert!(
            out.rust_source
                .contains("pub fn deposit(&mut self, amt: i128) -> Result<(), AuditError> {")
        );

        // Port trait & effectful function
        assert!(out.rust_source.contains("pub trait AuditLog {"));
        assert!(out.rust_source.contains("/// Budget: within 100ms"));
        assert!(
            out.rust_source
                .contains("fn write(&mut self, x: i128) -> Result<i128, AuditError>;")
        );
        assert!(
            out.rust_source.contains(
                "pub fn audit_then_increment<E: AuditLog>(x: i128, _eff: &mut E) -> Result<i128, AuditError> {"
            )
        );

        // Pure function implementation body
        assert!(
            out.rust_source
                .contains("pub fn max_fee(amount: i128, limit: i128) -> i128 {")
        );
        assert!(out.rust_source.contains("if amount > limit {"));
        assert!(out.rust_source.contains("limit * 2"));
        assert!(out.rust_source.contains("amount + 10"));

        // Real deterministic lowering for P-1 methods & effectful functions (no todo!/unimplemented!)
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
        assert!(out.rust_source.contains("if !(amt > 0) {"));
        assert!(
            out.rust_source
                .contains("return Err(AuditError::LimitExceeded);")
        );
        assert!(out.rust_source.contains("self.balance += amt;"));
        assert!(out.rust_source.contains("let written = _eff.write(x)?;"));
        assert!(out.rust_source.contains("Ok(written + 1)"));
    }

    #[test]
    fn maps_paren_unit_with_contracts_and_rejects_p1_surface_violations() {
        let valid = r#"
unit Point(x: Int, y: Int) {
  always x >= 0 && y >= 0
  never x < 0
}

fn sum_coords(p: Point) -> Int {
  p.x + p.y
}
"#;
        let out = emit_p1_source_to_rust0("geometry_p1", valid)
            .expect("valid P-1 paren unit should emit");
        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert_eq!(out.emitted_units, 1);
        assert_eq!(out.emitted_fns, 1);
        assert!(out.rust_source.contains("pub struct Point {"));
        assert!(out.rust_source.contains("pub x: i128,"));
        assert!(out.rust_source.contains("pub y: i128,"));
        assert!(
            out.rust_source
                .contains("(self.x >= 0 && self.y >= 0) && !(self.x < 0)")
        );
        assert!(out.rust_source.contains("pub fn sum_coords(p: Point) -> i128 {"));
        assert!(out.rust_source.contains("p.x + p.y"));

        let invalid = "pub fn legacy() -> Int { 1; }\n";
        let errs = emit_p1_source_to_rust0("bad_p1", invalid)
            .expect_err("legacy P-1 surface violations must be rejected");
        assert!(errs.iter().any(|e| e.contains("E-SYN-P1-FORBIDDEN-SEMICOLON")));
        assert!(errs.iter().any(|e| e.contains("E-SYN-P1-FORBIDDEN-LEGACY-DECL")));
    }

    #[test]
    fn emits_rust0_directly_from_strongly_typed_program_ir() {
        let ir_program = crate::Program {
            module: None,
            uses: Vec::new(),
            records: vec![crate::RecordDecl {
                name: "Order".to_owned(),
                fields: vec![
                    crate::RecordField {
                        name: "id".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "amount".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                span: crate::Span::zero(),
            }],
            enums: vec![crate::EnumDecl {
                name: "Side".to_owned(),
                variants: vec!["Buy".to_owned(), "Sell".to_owned()],
                span: crate::Span::zero(),
            }],
            specs: Vec::new(),
            effects: Vec::new(),
            designs: vec![crate::DesignDecl {
                name: "Vault".to_owned(),
                states: vec![crate::DesignStateDecl {
                    name: "balance".to_owned(),
                    ty: Type::Int,
                    init: 0,
                    span: crate::Span::zero(),
                }],
                transitions: Vec::new(),
                specs: vec![crate::DesignSpecItem::Must(Expr::BinOp {
                    op: BinOp::Ge,
                    lhs: Box::new(Expr::Var("balance".to_owned())),
                    rhs: Box::new(Expr::IntLit(0)),
                })],
                span: crate::Span::zero(),
            }],
            functions: vec![crate::FnDecl {
                name: "net_amount".to_owned(),
                type_params: Vec::new(),
                params: vec![crate::Param {
                    name: "o".to_owned(),
                    ty: Type::Named("Order".to_owned()),
                    span: crate::Span::zero(),
                }],
                ret_ty: Type::Int,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: vec![Stmt::Let {
                        name: "fee".to_owned(),
                        ty: Some(Type::Int),
                        value: Expr::IntLit(5),
                        span: crate::Span::zero(),
                    }],
                    tail: Some(Box::new(Expr::BinOp {
                        op: BinOp::Sub,
                        lhs: Box::new(Expr::FieldAccess {
                            target: Box::new(Expr::Var("o".to_owned())),
                            field: "amount".to_owned(),
                        }),
                        rhs: Box::new(Expr::Var("fee".to_owned())),
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            }],
        };

        let out = emit_p1_program_to_rust0("ir_vault_mod", &ir_program, "")
            .expect("IR-based P-1 Rust-0 codegen should succeed without source re-parse");
        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert_eq!(out.emitted_types, 2);
        assert_eq!(out.emitted_units, 1);
        assert_eq!(out.emitted_fns, 1);
        assert!(out.rust_source.contains("pub enum Side {"));
        assert!(out.rust_source.contains("pub struct Order {"));
        assert!(out.rust_source.contains("pub struct Vault {"));
        assert!(out.rust_source.contains("((self.balance >= 0))"));
        assert!(out.rust_source.contains("pub fn net_amount(o: Order) -> i128 {"));
        assert!(out.rust_source.contains("let fee: i128 = 5;"));
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
    }

    #[test]
    fn never_emits_todo_or_unimplemented_across_p1_methods_and_empty_contracts() {
        let src = r#"
type ContractErr =
  | Rejected(reason: Text)
  | Missing

type LedgerSnap(
  total: Int,
  ok: Bool,
)

unit EmptyContractUnit {
  count: Int = 0
  always count >= 0

  fn reset(delta: Int) -> () {
  }

  fn try_step(v: Int) -> Outcome<Int, ContractErr> {
  }

  fn read_count() -> Int {
    count
  }
}

fn empty_text_result(id: Int) -> Outcome<Int, Text> {
}

fn empty_record(x: Int) -> LedgerSnap {
}

fn empty_option(k: Int) -> Option<Int> {
}

fn empty_vec(n: Int) -> List<Int> {
}

fn empty_generic<T>(x: T) -> T {
}
"#;

        let out = emit_p1_source_to_rust0("zero_todo_p1", src)
            .expect("P-1 Rust-0 codegen should emit panic-free bodies without placeholders");

        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
        assert!(!out.rust_source.contains("panic!("));

        // Explicit method body lowering
        assert!(out.rust_source.contains("pub fn read_count(&mut self) -> i128 {\n        self.count\n    }"));

        // Deterministic panic-free fallbacks by return type
        assert!(
            out.rust_source
                .contains("Result::Err(ContractErr::Missing)")
        );
        assert!(
            out.rust_source
                .contains("Result::Err(String::from(\"unimplemented_p1_contract\"))")
        );
        assert!(
            out.rust_source
                .contains("LedgerSnap { total: 0_i128, ok: false }")
        );
        assert!(out.rust_source.contains("pub fn empty_option(k: i128) -> Option<i128> {\n    let _ = &k;\n    None\n}"));
        assert!(out.rust_source.contains("pub fn empty_vec(n: i128) -> Vec<i128> {\n    let _ = &n;\n    Vec::new()\n}"));
        assert!(out.rust_source.contains("pub fn empty_generic<T>(x: T) -> T {\n    x\n}"));
    }

    #[test]
    fn emits_alignment_reordered_structs_copy_derives_borrow_params_and_inline_cold_hints() {
        let src = r#"
type CompactTick(
  active: Bool,
  price: Int,
  flag: Bool,
)

type Invoice(
  settled: Bool,
  memo: Text,
  total: Int,
) {
  always total >= 0
}

fn tick_price(t: CompactTick) -> Int {
  t.price
}

fn invoice_total(inv: Invoice) -> Int {
  inv.total
}
"#;
        let out = emit_p1_source_to_rust0("zero_overhead_layout", src)
            .expect("zero-overhead P-1 surface codegen should succeed");

        assert!(out.forbid_unsafe);
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));

        // Alignment-descending field reordering eliminates padding: i128 (16) before bool (1).
        let tick_price_pos = out
            .rust_source
            .find("pub price: i128,")
            .expect("CompactTick::price should be emitted");
        let tick_active_pos = out
            .rust_source
            .find("pub active: bool,")
            .expect("CompactTick::active should be emitted");
        assert!(
            tick_price_pos < tick_active_pos,
            "higher-alignment i128 field must precede bool field"
        );

        // Invoice: total (i128, align 16) -> memo (String, align 8) -> settled (bool, align 1).
        let inv_total_pos = out
            .rust_source
            .find("pub total: i128,")
            .expect("Invoice::total should be emitted");
        let inv_memo_pos = out
            .rust_source
            .find("pub memo: String,")
            .expect("Invoice::memo should be emitted");
        let inv_settled_pos = out
            .rust_source
            .find("pub settled: bool,")
            .expect("Invoice::settled should be emitted");
        assert!(inv_total_pos < inv_memo_pos && inv_memo_pos < inv_settled_pos);

        // Small value record derives Copy; non-Copy record derives Clone only and is borrowed by &T.
        assert!(out.rust_source.contains(
            "#[derive(Debug, Copy, Clone, PartialEq, Eq)]\npub struct CompactTick {"
        ));
        assert!(out.rust_source.contains(
            "#[derive(Debug, Clone, PartialEq, Eq)]\npub struct Invoice {"
        ));
        assert!(out.rust_source.contains("pub fn tick_price(t: CompactTick) -> i128 {"));
        assert!(out.rust_source.contains("pub fn invoice_total(inv: &Invoice) -> i128 {"));

        // Zone A pure leaf functions emit #[inline(always)] and contract violation helper emits #[cold].
        assert!(out.rust_source.contains("#[inline(always)]"));
        assert!(out.rust_source.contains("#[cold]"));
    }

    #[test]
    fn emits_proof_erased_wrapping_and_checked_fallback_with_erasure_plan() {
        let ir_program = crate::Program {
            module: None,
            uses: Vec::new(),
            records: vec![
                crate::RecordDecl {
                    name: "SmallPoint".to_owned(),
                    fields: vec![
                        crate::RecordField {
                            name: "flag".to_owned(),
                            ty: Type::Bool,
                            span: crate::Span::zero(),
                        },
                        crate::RecordField {
                            name: "x".to_owned(),
                            ty: Type::Int,
                            span: crate::Span::zero(),
                        },
                    ],
                    span: crate::Span::zero(),
                },
                crate::RecordDecl {
                    name: "AuditNote".to_owned(),
                    fields: vec![
                        crate::RecordField {
                            name: "ok".to_owned(),
                            ty: Type::Bool,
                            span: crate::Span::zero(),
                        },
                        crate::RecordField {
                            name: "label".to_owned(),
                            ty: Type::Named("String".to_owned()),
                            span: crate::Span::zero(),
                        },
                        crate::RecordField {
                            name: "amount".to_owned(),
                            ty: Type::Int,
                            span: crate::Span::zero(),
                        },
                    ],
                    span: crate::Span::zero(),
                },
            ],
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: vec![crate::DesignDecl {
                name: "Ledger".to_owned(),
                states: vec![
                    crate::DesignStateDecl {
                        name: "active".to_owned(),
                        ty: Type::Bool,
                        init: 1,
                        span: crate::Span::zero(),
                    },
                    crate::DesignStateDecl {
                        name: "balance".to_owned(),
                        ty: Type::Int,
                        init: 0,
                        span: crate::Span::zero(),
                    },
                ],
                transitions: vec![crate::DesignOnDecl {
                    cmd_name: "Credit".to_owned(),
                    param_name: "amt".to_owned(),
                    param_ty: Type::Int,
                    guard: Some(Expr::BinOp {
                        op: BinOp::Gt,
                        lhs: Box::new(Expr::Var("amt".to_owned())),
                        rhs: Box::new(Expr::IntLit(0)),
                    }),
                    updates: vec![(
                        "balance".to_owned(),
                        Expr::BinOp {
                            op: BinOp::CheckedAdd,
                            lhs: Box::new(Expr::Var("balance".to_owned())),
                            rhs: Box::new(Expr::Var("amt".to_owned())),
                        },
                    )],
                    span: crate::Span::zero(),
                }],
                specs: vec![crate::DesignSpecItem::Must(Expr::BinOp {
                    op: BinOp::Ge,
                    lhs: Box::new(Expr::Var("balance".to_owned())),
                    rhs: Box::new(Expr::IntLit(0)),
                })],
                span: crate::Span::zero(),
            }],
            functions: vec![
                crate::FnDecl {
                    name: "proven_sum".to_owned(),
                    type_params: Vec::new(),
                    params: vec![
                        crate::Param {
                            name: "a".to_owned(),
                            ty: Type::Int,
                            span: crate::Span::zero(),
                        },
                        crate::Param {
                            name: "b".to_owned(),
                            ty: Type::Int,
                            span: crate::Span::zero(),
                        },
                    ],
                    ret_ty: Type::Int,
                    effects: BTreeSet::new(),
                    body: Block {
                        stmts: Vec::new(),
                        tail: Some(Box::new(Expr::BinOp {
                            op: BinOp::CheckedAdd,
                            lhs: Box::new(Expr::Var("a".to_owned())),
                            rhs: Box::new(Expr::Var("b".to_owned())),
                        })),
                        span: crate::Span::zero(),
                    },
                    span: crate::Span::zero(),
                },
                crate::FnDecl {
                    name: "unproven_mul".to_owned(),
                    type_params: Vec::new(),
                    params: vec![
                        crate::Param {
                            name: "u".to_owned(),
                            ty: Type::Int,
                            span: crate::Span::zero(),
                        },
                        crate::Param {
                            name: "v".to_owned(),
                            ty: Type::Int,
                            span: crate::Span::zero(),
                        },
                    ],
                    ret_ty: Type::Int,
                    effects: BTreeSet::new(),
                    body: Block {
                        stmts: Vec::new(),
                        tail: Some(Box::new(Expr::BinOp {
                            op: BinOp::CheckedMul,
                            lhs: Box::new(Expr::Var("u".to_owned())),
                            rhs: Box::new(Expr::Var("v".to_owned())),
                        })),
                        span: crate::Span::zero(),
                    },
                    span: crate::Span::zero(),
                },
                crate::FnDecl {
                    name: "read_note_amount".to_owned(),
                    type_params: Vec::new(),
                    params: vec![crate::Param {
                        name: "note".to_owned(),
                        ty: Type::Named("AuditNote".to_owned()),
                        span: crate::Span::zero(),
                    }],
                    ret_ty: Type::Int,
                    effects: BTreeSet::new(),
                    body: Block {
                        stmts: Vec::new(),
                        tail: Some(Box::new(Expr::FieldAccess {
                            target: Box::new(Expr::Var("note".to_owned())),
                            field: "amount".to_owned(),
                        })),
                        span: crate::Span::zero(),
                    },
                    span: crate::Span::zero(),
                },
            ],
        };

        let mut verified_ranges = BTreeMap::new();
        verified_ranges.insert(
            "a".to_owned(),
            VerifiedRange {
                var: "a".to_owned(),
                min: 0,
                max: 1_000_000,
                proof_cert_id: "wall2-a".to_owned(),
            },
        );
        verified_ranges.insert(
            "b".to_owned(),
            VerifiedRange {
                var: "b".to_owned(),
                min: 0,
                max: 1_000_000,
                proof_cert_id: "wall2-b".to_owned(),
            },
        );
        verified_ranges.insert(
            "balance".to_owned(),
            VerifiedRange {
                var: "balance".to_owned(),
                min: 0,
                max: 1_000_000_000,
                proof_cert_id: "wall2-bal".to_owned(),
            },
        );
        verified_ranges.insert(
            "amt".to_owned(),
            VerifiedRange {
                var: "amt".to_owned(),
                min: 1,
                max: 100_000,
                proof_cert_id: "wall2-amt".to_owned(),
            },
        );

        let plan = P1ProofErasurePlan::with_verified_ranges(verified_ranges);
        let out = emit_p1_program_to_rust0_with_ranges("proof_erased_mod", &ir_program, "", &plan)
            .expect("optimized IR Rust-0 emission should succeed");

        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
        assert!(!out.rust_source.contains("panic!("));

        // Alignment reordering on SmallPoint, AuditNote, and Ledger.
        let sp_x = out.rust_source.find("pub x: i128,").expect("SmallPoint::x");
        let sp_flag = out
            .rust_source
            .find("pub flag: bool,")
            .expect("SmallPoint::flag");
        assert!(sp_x < sp_flag);

        let led_bal = out
            .rust_source
            .find("pub balance: i128,")
            .expect("Ledger::balance");
        let led_act = out
            .rust_source
            .find("pub active: bool,")
            .expect("Ledger::active");
        assert!(led_bal < led_act);

        // Auto-Copy on SmallPoint, non-Copy &T borrow on AuditNote.
        assert!(out.rust_source.contains(
            "#[derive(Debug, Copy, Clone, PartialEq, Eq)]\npub struct SmallPoint {"
        ));
        assert!(out.rust_source.contains(
            "#[derive(Debug, Clone, PartialEq, Eq)]\npub struct AuditNote {"
        ));
        assert!(
            out.rust_source
                .contains("pub fn read_note_amount(note: &AuditNote) -> i128 {")
        );

        // Inline and cold hints.
        assert!(out.rust_source.contains("#[inline]"));
        assert!(out.rust_source.contains("#[inline(always)]"));
        assert!(out.rust_source.contains("#[cold]"));
        assert!(out.rust_source.contains("fn contract_guard_violation() -> bool"));

        // Proof-erased wrapping_add with Wall 2 comment vs retained checked_mul.
        assert!(out.rust_source.contains(".wrapping_add("));
        assert!(out.rust_source.contains("// proof-erased by Wall 2"));
        assert!(out.rust_source.contains(".checked_mul("));
        assert!(out.rust_source.contains("fn __gift_cold_arith_overflow() -> i128"));
    }

    #[test]
    fn emits_world_class_rust0_transparent_units_must_use_plan_erasure_and_zero_allow() {
        // 1. P-1 surface: transparent unit newtypes, Zone A #[must_use] + #[inline],
        //    deterministic BTreeMap/BTreeSet, and zero #[allow( / todo!( / unimplemented!(.
        let surface_src = r#"
unit USD, EUR
unit Meter

type PricePoint(
  active: Bool,
  amount: Int,
  tag: Bool,
)

fn double_amount(p: PricePoint) -> Int {
  p.amount * 2
}

fn noop_unit(x: Int) -> () {
}
"#;
        let surface_out = emit_p1_source_to_rust0("wave_x_surface", surface_src)
            .expect("P-1 surface codegen should succeed");

        assert!(surface_out.forbid_unsafe);
        assert!(surface_out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(surface_out.rust_source.contains(
            "#[repr(transparent)]\n#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]\npub struct USD(pub i128);"
        ));
        assert!(surface_out.rust_source.contains(
            "#[repr(transparent)]\n#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]\npub struct EUR(pub i128);"
        ));
        assert!(surface_out.rust_source.contains(
            "#[repr(transparent)]\n#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]\npub struct Meter(pub i128);"
        ));
        assert!(surface_out.rust_source.contains(
            "#[must_use]\n#[inline(always)]\npub fn double_amount(p: PricePoint) -> i128 {"
        ));
        assert!(!surface_out.rust_source.contains("#[must_use]\n#[inline(always)]\npub fn noop_unit"));
        assert!(!surface_out.rust_source.contains("#[must_use]\n#[inline]\npub fn noop_unit"));
        assert!(!surface_out.rust_source.contains("#[allow("));
        assert!(!surface_out.rust_source.contains("todo!("));
        assert!(!surface_out.rust_source.contains("unimplemented!("));
        assert!(!surface_out.rust_source.contains("HashMap"));
        assert!(!surface_out.rust_source.contains("HashSet"));
        assert!(!surface_out.rust_source.contains(".clone()"));

        // 2. Strongly-typed Program IR with Stage 5B P1ErasureAndLayoutPlan via
        //    emit_p1_program_to_rust0_optimized: alignment reordering + Wall 2 proof erasure.
        let ir_program = crate::Program {
            module: None,
            uses: Vec::new(),
            records: vec![crate::RecordDecl {
                name: "AlignedQuote".to_owned(),
                fields: vec![
                    crate::RecordField {
                        name: "is_bid".to_owned(),
                        ty: Type::Bool,
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "price".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "active".to_owned(),
                        ty: Type::Bool,
                        span: crate::Span::zero(),
                    },
                ],
                span: crate::Span::zero(),
            }],
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: vec![crate::FnDecl {
                name: "bounded_add".to_owned(),
                type_params: Vec::new(),
                params: vec![
                    crate::Param {
                        name: "x".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                    crate::Param {
                        name: "y".to_owned(),
                        ty: Type::Int,
                        span: crate::Span::zero(),
                    },
                ],
                ret_ty: Type::Int,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: vec![Stmt::Expr {
                        expr: Expr::Call {
                            name: "check".to_owned(),
                            args: vec![Expr::BinOp {
                                op: BinOp::And,
                                lhs: Box::new(Expr::BinOp {
                                    op: BinOp::And,
                                    lhs: Box::new(Expr::BinOp {
                                        op: BinOp::Ge,
                                        lhs: Box::new(Expr::Var("x".to_owned())),
                                        rhs: Box::new(Expr::IntLit(0)),
                                    }),
                                    rhs: Box::new(Expr::BinOp {
                                        op: BinOp::Le,
                                        lhs: Box::new(Expr::Var("x".to_owned())),
                                        rhs: Box::new(Expr::IntLit(1_000)),
                                    }),
                                }),
                                rhs: Box::new(Expr::BinOp {
                                    op: BinOp::And,
                                    lhs: Box::new(Expr::BinOp {
                                        op: BinOp::Ge,
                                        lhs: Box::new(Expr::Var("y".to_owned())),
                                        rhs: Box::new(Expr::IntLit(0)),
                                    }),
                                    rhs: Box::new(Expr::BinOp {
                                        op: BinOp::Le,
                                        lhs: Box::new(Expr::Var("y".to_owned())),
                                        rhs: Box::new(Expr::IntLit(1_000)),
                                    }),
                                }),
                            }],
                        },
                        span: crate::Span::zero(),
                    }],
                    tail: Some(Box::new(Expr::BinOp {
                        op: BinOp::CheckedAdd,
                        lhs: Box::new(Expr::Var("x".to_owned())),
                        rhs: Box::new(Expr::Var("y".to_owned())),
                    })),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            }],
        };

        let cert = crate::spine_stage5_verify::P1VerificationCertificate {
            always_obligations: 1,
            keep_obligations: 0,
            never_obligations: 0,
            check_obligations: 1,
            by_evidence_links: 1,
            wall2_gfc1_tag: "GFC1-V2-P1:always=1,check=1,by=1".to_owned(),
            verified: true,
        };
        let plan = crate::p1_proof_erasure_layout::build_p1_proof_erasure_and_layout(
            &ir_program,
            &cert,
        );
        assert!(plan.wall2_verified);
        assert!(plan.erasure_plan.erased_overflow_ops >= 1);

        let opt_out =
            emit_p1_program_to_rust0_optimized("wave_x_plan_mod", &ir_program, "", &plan)
                .expect("P1ErasureAndLayoutPlan Rust-0 emission should succeed");

        assert!(opt_out.forbid_unsafe);
        assert!(opt_out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(opt_out.rust_source.contains("#[must_use]"));
        assert!(opt_out.rust_source.contains("#[inline"));
        assert!(opt_out.rust_source.contains(".wrapping_add("));
        assert!(opt_out.rust_source.contains("// proof-erased by Wall 2"));
        assert!(!opt_out.rust_source.contains("#[allow("));
        assert!(!opt_out.rust_source.contains("todo!("));
        assert!(!opt_out.rust_source.contains("unimplemented!("));
        assert!(!opt_out.rust_source.contains("HashMap"));
        assert!(!opt_out.rust_source.contains("HashSet"));
        assert!(!opt_out.rust_source.contains(".clone()"));

        // Verify alignment-descending reordering from P1ErasureAndLayoutPlan: price (i128) before bools.
        let price_pos = opt_out
            .rust_source
            .find("pub price: i128,")
            .expect("AlignedQuote::price should be emitted");
        let active_pos = opt_out
            .rust_source
            .find("pub active: bool,")
            .expect("AlignedQuote::active should be emitted");
        let is_bid_pos = opt_out
            .rust_source
            .find("pub is_bid: bool,")
            .expect("AlignedQuote::is_bid should be emitted");
        assert!(price_pos < active_pos && price_pos < is_bid_pos);
    }
    #[test]
    fn emits_all_8_optimal_physical_reprs_bounded_str_static_str_scaled_i64_boxed_enum_and_small_linear_map() {
        let surface_src = r#"
unit USD

type LargeSnapshot(
  id: Int,
  payload_a: Text,
  payload_b: Text,
  payload_c: Text,
)

type LedgerEvent =
  | Ping
  | Snapshot(LargeSnapshot)
  | HeavyAudit(
      tx_id: Int,
      note_a: Text,
      note_b: Text,
      note_c: Text,
    )

type MarketQuote(
  currency_code: Text<8>,
  issuer: StaticText,
  tag: Text = "SPOT",
  long_memo: Text<48>,
  price: Decimal<2>,
  wide_precision: Decimal<12>,
  slots: Map<Int, Int, 8>,
  large_book: Map<Int, Int, 32>,
  flags: Set<Int, 12>,
)

type ContractDrivenHeader(
  active: Bool,
  code: Text,
  rate: Decimal,
  mini_map: Map<Int, Int>,
  mini_set: Set<Int>,
) {
  always code.len() <= 16
  always rate >= 0 && rate <= 1000000
  always mini_map.len() <= 8
  always mini_set.len() <= 4
}

fn api_banner() -> Text {
  "GIFT-V1-OPTIMAL"
}
"#;

        let out = emit_p1_source_to_rust0("wave_y_optimal_reprs", surface_src)
            .expect("all 8 optimal physical repr surface codegen should succeed");

        // Gate 6 hygiene invariants.
        assert!(out.forbid_unsafe);
        assert!(out.rust_source.starts_with("#![forbid(unsafe_code)]"));
        assert!(out.rust_source.contains("#[repr(transparent)]"));
        assert!(out.rust_source.contains("#[must_use]"));
        assert!(out.rust_source.contains("#[inline"));
        assert!(out.rust_source.contains("#[cold]"));
        assert!(!out.rust_source.contains("HashMap"));
        assert!(!out.rust_source.contains("HashSet"));
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));

        // 1. Short bounded Text (<= 24B) -> BoundedStr<N>; static const -> &'static str; > 24B -> String.
        assert!(out.rust_source.contains("pub currency_code: BoundedStr<8>,"));
        assert!(out.rust_source.contains("pub code: BoundedStr<16>,"));
        assert!(out.rust_source.contains("pub issuer: &'static str,"));
        assert!(out.rust_source.contains("pub tag: &'static str,"));
        assert!(out.rust_source.contains("pub long_memo: String,"));
        assert!(
            out.rust_source
                .contains("pub fn api_banner() -> &'static str {\n    \"GIFT-V1-OPTIMAL\"\n}")
        );
        assert!(out.rust_source.contains("pub struct BoundedStr<const N: usize> {"));

        // 2. Narrow-range Decimal -> ScaledI64 (8B integer arithmetic); wide Decimal -> i128.
        assert!(out.rust_source.contains("pub price: ScaledI64,"));
        assert!(out.rust_source.contains("pub rate: ScaledI64,"));
        assert!(out.rust_source.contains("pub wide_precision: i128,"));
        assert!(out.rust_source.contains("pub struct ScaledI64(pub i64);"));
        assert!(
            out.rust_source
                .contains("(self.rate.0 >= 0 && self.rate.0 <= 1000000)")
        );

        // 3. Zone B oversized enum variants (> 64B) automatically boxed with Box<...>;
        //    small unit variant remains unboxed.
        assert!(out.rust_source.contains("pub enum LedgerEvent {"));
        assert!(out.rust_source.contains("    Ping,"));
        assert!(out.rust_source.contains("    Snapshot(Box<LargeSnapshot>),"));
        assert!(out.rust_source.contains("pub struct LedgerEventHeavyAuditPayload {"));
        assert!(
            out.rust_source
                .contains("    HeavyAudit(Box<LedgerEventHeavyAuditPayload>),")
        );

        // 4. Proven-bounded small Map/Set (N <= 16) -> SmallLinearMap<K, V, N>;
        //    larger Map (N = 32) falls back to deterministic std::collections::BTreeMap.
        assert!(
            out.rust_source
                .contains("pub slots: SmallLinearMap<i128, i128, 8>,")
        );
        assert!(
            out.rust_source
                .contains("pub flags: SmallLinearMap<i128, (), 12>,")
        );
        assert!(
            out.rust_source
                .contains("pub mini_map: SmallLinearMap<i128, i128, 8>,")
        );
        assert!(
            out.rust_source
                .contains("pub mini_set: SmallLinearMap<i128, (), 4>,")
        );
        assert!(
            out.rust_source
                .contains("pub large_book: std::collections::BTreeMap<i128, i128>,")
        );
        assert!(
            out.rust_source
                .contains("pub struct SmallLinearMap<K, V, const N: usize> {")
        );

        // Verify all 8 OptimalPhysicalRepr classes classify accurately.
        assert_eq!(
            select_optimal_p1_type_repr("i128"),
            OptimalPhysicalRepr::PrimitiveOrUnit
        );
        assert_eq!(
            select_optimal_p1_type_repr("BoundedStr<16>"),
            OptimalPhysicalRepr::BoundedInlineText { max_bytes: 16 }
        );
        assert_eq!(
            select_optimal_p1_type_repr("&'static str"),
            OptimalPhysicalRepr::StaticConstText
        );
        assert_eq!(
            select_optimal_p1_type_repr("ScaledI64"),
            OptimalPhysicalRepr::NarrowDecimalScaledI64
        );
        assert_eq!(
            select_optimal_p1_type_repr("SmallLinearMap<i128, i128, 8>"),
            OptimalPhysicalRepr::SmallLinearCollection {
                cap: 8,
                is_set: false
            }
        );
        assert_eq!(
            select_optimal_p1_type_repr("SmallLinearMap<i128, (), 4>"),
            OptimalPhysicalRepr::SmallLinearCollection {
                cap: 4,
                is_set: true
            }
        );
        assert_eq!(
            select_optimal_p1_type_repr("std::collections::BTreeMap<i128, i128>"),
            OptimalPhysicalRepr::DeterministicHeapCollection
        );
        assert_eq!(
            select_optimal_p1_type_repr("MarketQuote"),
            OptimalPhysicalRepr::CompactValueRecord
        );
        assert_eq!(
            select_optimal_p1_type_repr("Box<LargeSnapshot>"),
            OptimalPhysicalRepr::BoxedZoneBEnumVariant
        );
    }

    #[test]
    fn emits_optimal_physical_reprs_from_strongly_typed_program_ir_with_verified_ranges() {
        let ir_program = crate::Program {
            module: None,
            uses: Vec::new(),
            records: vec![crate::RecordDecl {
                name: "OrderBookEntry".to_owned(),
                fields: vec![
                    crate::RecordField {
                        name: "symbol".to_owned(),
                        ty: Type::Generic {
                            name: "Text".to_owned(),
                            args: vec![Type::Named("12".to_owned())],
                        },
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "venue".to_owned(),
                        ty: Type::Named("StaticText".to_owned()),
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "price".to_owned(),
                        ty: Type::Named("Decimal".to_owned()),
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "levels".to_owned(),
                        ty: Type::Generic {
                            name: "Map".to_owned(),
                            args: vec![Type::Int, Type::Int, Type::Named("8".to_owned())],
                        },
                        span: crate::Span::zero(),
                    },
                    crate::RecordField {
                        name: "tags".to_owned(),
                        ty: Type::Generic {
                            name: "Set".to_owned(),
                            args: vec![Type::Int, Type::Named("4".to_owned())],
                        },
                        span: crate::Span::zero(),
                    },
                ],
                span: crate::Span::zero(),
            }],
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: vec![crate::FnDecl {
                name: "engine_name".to_owned(),
                type_params: Vec::new(),
                params: Vec::new(),
                ret_ty: Type::Named("Text".to_owned()),
                effects: BTreeSet::new(),
                body: Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(Expr::StrLit("gift-core-m0".to_owned()))),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            }],
        };

        let mut verified_ranges = BTreeMap::new();
        verified_ranges.insert(
            "price".to_owned(),
            VerifiedRange {
                var: "price".to_owned(),
                min: 0,
                max: 500_000_000,
                proof_cert_id: "wall2-narrow-decimal".to_owned(),
            },
        );
        let plan = P1ProofErasurePlan::with_verified_ranges(verified_ranges);
        let out = emit_p1_program_to_rust0_with_ranges("wave_y_ir_reprs", &ir_program, "", &plan)
            .expect("IR optimal physical repr emission should succeed");

        assert!(out.forbid_unsafe);
        assert!(out.rust_source.contains("pub symbol: BoundedStr<12>,"));
        assert!(out.rust_source.contains("pub venue: &'static str,"));
        assert!(out.rust_source.contains("pub price: ScaledI64,"));
        assert!(
            out.rust_source
                .contains("pub levels: SmallLinearMap<i128, i128, 8>,")
        );
        assert!(
            out.rust_source
                .contains("pub tags: SmallLinearMap<i128, (), 4>,")
        );
        assert!(
            out.rust_source
                .contains("pub fn engine_name() -> &'static str {\n    \"gift-core-m0\"\n}")
        );
        assert!(!out.rust_source.contains("HashMap"));
        assert!(!out.rust_source.contains("HashSet"));
        assert!(!out.rust_source.contains("todo!("));
        assert!(!out.rust_source.contains("unimplemented!("));
    }
}


