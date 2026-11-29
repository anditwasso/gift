//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 5->6 P-1 Native Rust 2024 Codegen Pass (ADR-072 / ADR-073):
//! Lowers strongly-typed [`crate::Program`] IR and P-1 surface sources into
//! `#![forbid(unsafe_code)]`, zero-warning Rust 2024 source via
//! [`emit_p1_program_to_rust0`] and [`emit_p1_source_to_rust0`].

mod ir_emit;
mod layout;
mod surface_emit;
mod surface_parse;

#[cfg(test)]
mod tests;

pub use ir_emit::{
    emit_p1_program_to_rust0, emit_p1_program_to_rust0_optimized,
    emit_p1_program_to_rust0_with_ranges,
};
pub use layout::compute_optimal_struct_layout_bytes;
pub use surface_emit::emit_p1_source_to_rust0;

use crate::proof_erased_codegen::VerifiedRange;
use crate::spine_stage5_verify::DesignProofErasureMetadata;
use layout::{
    parse_arena_idx_inner, parse_bounded_inline_vec_parts, parse_bounded_str_cap,
    parse_enum_array_map_parts, parse_small_linear_map_parts,
};
use std::collections::{BTreeMap, BTreeSet};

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

/// Default inline byte budget for `GATED_MECHANIZE` lowering of `Map<Enum, V> -> [Option<V>; N]`.
pub const DEFAULT_ENUM_MAP_MAX_INLINE_BYTES: usize = 1_024;

/// Default bitset ceiling for `GATED_MECHANIZE` lowering of `Set<Int> -> u64 / [u64; 4]`.
pub const DEFAULT_BITSET_MAX_BITS: usize = 256;

/// Default inline byte budget for `BoundedInlineVec<T, N>` lowering.
pub const DEFAULT_INLINE_VEC_MAX_BYTES: usize = 512;

/// Certified Wall 2 C-17 bounds-checked indexing primitive path emitted by Stage 6A Rust-0.
pub const CORE_M0_VERIFIED_INDEX_PATH: &str = "core_m0::verified_index";

/// Structured diagnostic code for unproven arithmetic in functions without an `Outcome<T, E>` failure channel.
pub(super) const ERR_E_CGN_ARITH_UNPROVEN: &str = "E-CGN-ARITH-UNPROVEN";

/// Wraps a lowered Rust domain error type `E` in `GiftFailure<E>` unless already wrapped.
pub(super) fn wrap_gift_failure_ty(err_ty: &str) -> String {
    let trimmed = err_ty.trim();
    if trimmed.starts_with("GiftFailure<") && trimmed.ends_with('>') {
        trimmed.to_owned()
    } else {
        format!("GiftFailure<{trimmed}>")
    }
}

/// Returns `Some(E)` when `ty` is `GiftFailure<E>`.
pub(super) fn strip_gift_failure_type(ty: &str) -> Option<&str> {
    ty.trim()
        .strip_prefix("GiftFailure<")
        .and_then(|s| s.strip_suffix('>'))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Unwraps `GiftFailure<E>` to `E`, or returns `err_ty` trimmed when unwrapped.
pub(super) fn unwrap_gift_failure_ty(err_ty: &str) -> &str {
    strip_gift_failure_type(err_ty).unwrap_or_else(|| err_ty.trim())
}

/// Emits the canonical `GiftFault` and `GiftFailure<E>` preamble definitions.
pub(super) fn emit_gift_failure_preamble(out: &mut String) {
    use std::fmt::Write as _;
    let _ = writeln!(out);
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
    );
    let _ = writeln!(out, "pub enum GiftFault {{");
    let _ = writeln!(out, "    Overflow,");
    let _ = writeln!(out, "    DivisionByZero,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
    );
    let _ = writeln!(out, "pub enum GiftFailure<E> {{");
    let _ = writeln!(out, "    Domain(E),");
    let _ = writeln!(out, "    Numeric(GiftFault),");
    let _ = writeln!(out, "}}");
}

/// Optimal physical representation classes selected by Stage 6A Rust-0 codegen.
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
    /// Class 9: Stack-allocated bounded vector `BoundedInlineVec<T, N>` (`<= inline_vec_max_bytes`).
    BoundedInlineVec { cap: usize },
    /// Class 10: Gated unit-enum array map `[Option<V>; N]` (`N * size_of::<Option<V>>() <= 1024B`).
    EnumArrayMap { len: usize },
    /// Class 11: Gated integer bitset (`SmallBitSet64` / `SmallBitSet256` / `[u64; 4]`).
    InlineBitSet { bits: usize },
    /// Class 12: Zero-heap Zone A arena handle (`ArenaIdx<T>` / `GenArenaIdx<T>`).
    ArenaHandle { generational: bool },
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
    if let Some((_, cap)) = parse_bounded_inline_vec_parts(trimmed) {
        return OptimalPhysicalRepr::BoundedInlineVec { cap };
    }
    if let Some((_, val_ty, cap)) = parse_small_linear_map_parts(trimmed) {
        return OptimalPhysicalRepr::SmallLinearCollection {
            cap,
            is_set: val_ty.trim() == "()",
        };
    }
    if let Some((_, len)) = parse_enum_array_map_parts(trimmed) {
        return OptimalPhysicalRepr::EnumArrayMap { len };
    }
    if trimmed == "SmallBitSet64" {
        return OptimalPhysicalRepr::InlineBitSet { bits: 64 };
    }
    if trimmed == "SmallBitSet256" || trimmed == "[u64; 4]" {
        return OptimalPhysicalRepr::InlineBitSet { bits: 256 };
    }
    if let Some((_, generational)) = parse_arena_idx_inner(trimmed) {
        return OptimalPhysicalRepr::ArenaHandle { generational };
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

/// Proof-erasure and zero-overhead optimization plan for Stage 6A Rust-0 emission.
///
/// Consumes Wall 2 / Stage 5 verified integer intervals to lower proven-bounded
/// Zone A arithmetic to branchless `wrapping_*` operations while retaining
/// `checked_*` fallbacks for unproven operations, and controls struct layout
/// optimization and `#[inline]`/`#[cold]` codegen hints.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Recursive ADT `(record_name, field_name)` edges lowered to Zone A zero-heap `ArenaIdx<T>`.
    pub recursive_arena_fields: BTreeSet<(String, String)>,
    /// Oversized Zone B struct names (`> 1,024 B`) receiving `into_boxed()` heap promotion helpers (#18).
    pub zone_b_boxed_structs: BTreeSet<String>,
    /// State-machine/contended design structs receiving `#[repr(C, align(64))]` cache-line isolation (#15).
    pub cache_aligned_designs: BTreeSet<String>,
    /// Byte budget for `GATED_MECHANIZE` lowering of `Map<Enum, V> -> [Option<V>; N]` (default 1,024 B).
    pub enum_map_max_inline_bytes: usize,
    /// Bitset ceiling for `GATED_MECHANIZE` lowering of `Set<Int> -> u64 / [u64; 4]` (default 256).
    pub bitset_max_bits: usize,
    /// Byte budget for `BoundedInlineVec<T, N>` inline vector lowering (default 512 B).
    pub inline_vec_max_bytes: usize,
    /// Locked D3 policy: silent AoS->SoA rewriting is strictly `EXPLICIT_HUMAN_CHOICE` (always `true`).
    pub forbid_silent_aos_to_soa: bool,
    /// Locked D3 policy: silent hot-cold struct splitting is strictly `EXPLICIT_HUMAN_CHOICE` (always `true`).
    pub forbid_silent_hot_cold_split: bool,
}

impl Default for P1ProofErasurePlan {
    fn default() -> Self {
        Self {
            verified_ranges: BTreeMap::new(),
            design_ranges: BTreeMap::new(),
            enable_layout_opt: false,
            enable_inline_hints: false,
            enable_proof_erasure: false,
            recursive_boxed_fields: BTreeSet::new(),
            recursive_arena_fields: BTreeSet::new(),
            zone_b_boxed_structs: BTreeSet::new(),
            cache_aligned_designs: BTreeSet::new(),
            enum_map_max_inline_bytes: DEFAULT_ENUM_MAP_MAX_INLINE_BYTES,
            bitset_max_bits: DEFAULT_BITSET_MAX_BITS,
            inline_vec_max_bytes: DEFAULT_INLINE_VEC_MAX_BYTES,
            forbid_silent_aos_to_soa: true,
            forbid_silent_hot_cold_split: true,
        }
    }
}

impl P1ProofErasurePlan {
    /// Default optimization plan used by [`emit_p1_program_to_rust0`]: enables
    /// alignment-descending layout optimization and inline/cold hints without
    /// altering unchecked arithmetic semantics unless proof ranges are supplied.
    #[must_use]
    pub fn default_optimized() -> Self {
        Self {
            enable_layout_opt: true,
            enable_inline_hints: true,
            ..Self::default()
        }
    }

    /// Creates a full zero-overhead plan with proof-erased arithmetic enabled
    /// for the supplied Wall 2 `VerifiedRange` map.
    #[must_use]
    pub fn with_verified_ranges(verified_ranges: BTreeMap<String, VerifiedRange>) -> Self {
        Self {
            verified_ranges,
            enable_layout_opt: true,
            enable_inline_hints: true,
            enable_proof_erasure: true,
            ..Self::default()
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
            ..Self::default()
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
