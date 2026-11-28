// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-SIMD-AUTOVEC-SAFE)

//! Safe Rust 2024 LLVM Auto-Vectorization Friendly Loop Emitter.
//!
//! Emits `#![forbid(unsafe_code)]`-compatible Rust 2024 computational kernels
//! structured so LLVM's loop vectorizer emits AVX2, AVX-512, or ARM NEON SIMD
//! instructions automatically without a single `unsafe` block or inner-loop
//! bounds-check panic:
//!
//!
//!   **Pre-loop Equal-Length Slice Narrowing**: proves shared slice bounds
//!    before entering the hot loop (`let n = a.len().min(b.len()); let (a, b) = (&a[..n], &b[..n]);`).
//!
//!   **Fixed-Lane `chunks_exact(LANE)` Vector Loop**: processes contiguous
//!    fixed-width chunks using iterator zipping over slice elements so LLVM
//!    eliminates all inner-loop bounds checks.
//!
//!   **Independent Multi-Lane Accumulators**: for reduction kernels
//!    (`DotProduct`, `PrefixSumFreeReduceAdd`), maintains `let mut acc = [0_<T>; LANE];`
//!    to break loop-carried dependency chains across iterations, followed by a
//!    final horizontal lane reduction and clean scalar remainder loop.
//!
//!   **Static Loop Vectorizability Checker** (`check_loop_vectorizability` and
//!    `check_rust_source_loop_vectorizability`): detects loop-carried RAW/WAR/WAW
//!    dependencies, early breaks/returns, non-contiguous strided or indirect
//!    accesses, and buffer aliasing that inhibit LLVM auto-vectorization.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Supported integer primitive element types (strictly integer, zero floats).
const SUPPORTED_INT_TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
];

/// Reserved Rust 2024 keywords rejected as kernel function identifiers.
const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while",
];

// ============================================================================
// Public Types
// ============================================================================

/// SIMD vector lane width targeting 128-bit, 256-bit, or 512-bit hardware registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(usize)]
pub enum SimdLaneWidth {
    /// 4-wide vector lane (e.g., 4x64-bit on AVX2 or 4x32-bit on NEON/SSE2).
    W4 = 4,
    /// 8-wide vector lane (e.g., 8x32-bit on AVX2 or 8x16-bit on NEON/SSE2).
    W8 = 8,
    /// 16-wide vector lane (e.g., 16x16-bit on AVX2 or 16x8-bit on NEON/SSE2).
    W16 = 16,
}

impl SimdLaneWidth {
    /// Returns the numeric lane count (`4`, `8`, or `16`).
    #[must_use]
    pub const fn lanes(self) -> usize {
        self as usize
    }

    /// Returns the total register width in bits for a given element bit width.
    #[must_use]
    pub const fn register_bit_width(self, elem_bits: usize) -> usize {
        self.lanes() * elem_bits
    }

    /// Returns a human-readable ISA target hint for audit metadata.
    #[must_use]
    pub fn target_isa_hint(self, elem_ty: &str) -> &'static str {
        let bits = self.register_bit_width(elem_bit_width(elem_ty));
        match bits {
            0..=128 => "NEON-128 / SSE2-128",
            129..=256 => "AVX2-256 / 2xNEON-128",
            _ => "AVX-512 / SVE-512 / 2xAVX2-256",
        }
    }
}

/// Supported auto-vectorizable integer kernel operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VectorizableOp {
    /// Element-wise addition with a scalar (`out[i] = input[i].wrapping_add(c)`).
    MapAdd,
    /// Element-wise multiplication with a scalar (`out[i] = input[i].wrapping_mul(c)`).
    MapMul,
    /// Inner product reduction (`sum_i a[i].wrapping_mul(b[i])`) with multi-lane accumulators.
    DotProduct,
    /// Prefix-sum-free parallel additive reduction (`sum_i input[i]`) with multi-lane accumulators.
    PrefixSumFreeReduceAdd,
    /// Element-wise addition of two slices (`out[i] = a[i].wrapping_add(b[i])`).
    ZipAdd,
    /// Element-wise subtraction of two slices (`out[i] = a[i].wrapping_sub(b[i])`).
    ZipSub,
}

impl VectorizableOp {
    /// Returns `true` for operations that accept an optional compile-time `scalar_const`.
    #[must_use]
    pub const fn accepts_scalar_const(self) -> bool {
        matches!(self, Self::MapAdd | Self::MapMul)
    }

    /// Returns `true` for operations that reduce slice inputs to a single scalar via
    /// independent multi-lane accumulators.
    #[must_use]
    pub const fn is_reduction(self) -> bool {
        matches!(self, Self::DotProduct | Self::PrefixSumFreeReduceAdd)
    }

    /// Returns `true` for operations taking two read-only input slices (`a`, `b`).
    #[must_use]
    pub const fn is_binary_input(self) -> bool {
        matches!(self, Self::DotProduct | Self::ZipAdd | Self::ZipSub)
    }

    /// Returns a canonical operation label for diagnostics and metadata.
    #[must_use]
    pub const fn op_name(self) -> &'static str {
        match self {
            Self::MapAdd => "map_add",
            Self::MapMul => "map_mul",
            Self::DotProduct => "dot_product",
            Self::PrefixSumFreeReduceAdd => "prefix_sum_free_reduce_add",
            Self::ZipAdd => "zip_add",
            Self::ZipSub => "zip_sub",
        }
    }
}

/// Specification for emitting a safe Rust 2024 auto-vectorizable kernel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoVecKernelSpec {
    /// Emitted Rust function name (must be a valid non-keyword identifier).
    pub fn_name: String,
    /// Element integer primitive type (e.g., `"i32"`, `"i64"`, `"u32"`, `"u64"`).
    pub elem_ty: String,
    /// Operation pattern to lower.
    pub op: VectorizableOp,
    /// Vector lane width for `chunks_exact(LANE)` and multi-lane accumulators.
    pub lane_width: SimdLaneWidth,
    /// Optional compile-time integer constant for `MapAdd` / `MapMul`.
    /// When `None` on `MapAdd` / `MapMul`, a runtime `scalar` parameter is emitted.
    /// Must be `None` for non-scalar operations.
    pub scalar_const: Option<i64>,
    /// Explicit opt-in gate (default `false` -> `DEFER_TO_LLVM`).
    /// Silent source-level Auto-SIMD chunk rewriting is forbidden; callers must
    /// explicitly opt in to emit chunked SIMD kernels.
    pub explicit_opt_in: bool,
}

/// Artifact returned by [`emit_autovec_safe_kernel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoVecArtifact {
    /// Emitted safe Rust 2024 function source code (zero `unsafe`).
    pub rust_source: String,
    /// Emitted function name.
    pub fn_name: String,
    /// Element integer type.
    pub elem_ty: String,
    /// Lowered operation kind.
    pub op: VectorizableOp,
    /// Selected SIMD lane width.
    pub lane_width: SimdLaneWidth,
    /// `true` when pre-loop equal-length slice narrowing was emitted.
    pub has_slice_narrowing: bool,
    /// `true` when a `chunks_exact(LANE)` vector loop was emitted.
    pub has_chunks_exact_loop: bool,
    /// `true` when independent multi-lane accumulators were emitted.
    pub has_multi_lane_accumulators: bool,
    /// `true` when a scalar remainder loop was emitted.
    pub has_remainder_loop: bool,
    /// `true` when verified free of `unsafe` and inner-loop bounds-check indexing.
    pub is_zero_unsafe_bounds_free: bool,
    /// Deterministic audit notes describing emission decisions.
    pub audit_notes: BTreeMap<String, String>,
}

// ============================================================================
// Loop Vectorizability Analysis Types
// ============================================================================

/// Memory access descriptor for a single read or write inside a candidate loop.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemoryAccess {
    /// Name of the accessed slice or buffer (e.g., `"a"`, `"out"`).
    pub buffer: String,
    /// Constant offset relative to the loop induction variable (`0` for `buf[i]`, `-1` for `buf[i - 1]`).
    pub index_offset: i64,
    /// Access stride in elements (`1` = contiguous unit stride).
    pub stride: i64,
    /// `true` if indexed indirectly (gather/scatter such as `a[idx[i]]`).
    pub is_indirect: bool,
    /// Optional alias group; distinct buffer names sharing an alias group may overlap in memory.
    pub alias_group: Option<String>,
}

/// Reduction accumulator descriptor inside a candidate loop.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReductionVar {
    /// Accumulator variable name.
    pub var_name: String,
    /// `true` if the reduction operation is associative and commutative (e.g., integer wrapping add).
    pub is_associative_commutative: bool,
    /// `true` if lowered with independent multi-lane accumulators to break dependency chains.
    pub uses_multi_lane_accumulator: bool,
}

/// Structured description of a candidate loop audited by [`check_loop_vectorizability`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopCandidate {
    /// Human-readable label or function name for diagnostics.
    pub loop_label: String,
    /// Element type operated on by the loop.
    pub elem_ty: String,
    /// Primary induction variable name (e.g., `"i"`).
    pub induction_var: String,
    /// Loop step stride (`1` for unit-stride contiguous traversal).
    pub stride: i64,
    /// `true` if the loop body contains an early `break`.
    pub has_early_break: bool,
    /// `true` if the loop body contains an early `return`.
    pub has_early_return: bool,
    /// `true` if the loop body contains a conditional `continue` branch.
    pub has_continue_branch: bool,
    /// `true` if the loop body invokes a side-effecting or opaque function call.
    pub has_function_call_side_effect: bool,
    /// `true` if the loop body contains unchecked indexing or panic branches.
    pub has_panic_branch: bool,
    /// Memory reads performed inside the loop body.
    pub reads: Vec<MemoryAccess>,
    /// Memory writes performed inside the loop body.
    pub writes: Vec<MemoryAccess>,
    /// Reduction variables updated inside the loop body.
    pub reductions: Vec<ReductionVar>,
}

/// Category of LLVM auto-vectorization inhibitor detected by [`check_loop_vectorizability`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VectorizationInhibitorKind {
    /// Loop-carried RAW, WAR, or WAW dependency across iterations (e.g., `a[i] = a[i - 1] + 1`).
    LoopCarriedDependency,
    /// Reduction operation that is not associative/commutative and cannot be lane-split.
    NonAssociativeReduction,
    /// Early `break`, `return`, or irregular `continue` control flow.
    EarlyExitControlFlow,
    /// Non-unit stride or indirect gather/scatter memory access.
    NonContiguousAccess,
    /// Potential memory aliasing between a written buffer and another accessed buffer.
    BufferAliasing,
    /// Element type is not a supported integer primitive.
    UnsupportedElementType,
    /// Opaque side-effecting call, `unsafe` block, or panic branch inside the loop body.
    SideEffectOrPanicBranch,
}

/// Single diagnostic inhibitor explaining why a loop cannot be auto-vectorized cleanly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VectorizationInhibitor {
    /// Classification of the inhibitor.
    pub kind: VectorizationInhibitorKind,
    /// Concise, deterministic explanation of the detected hazard.
    pub detail: String,
}

/// Result of [`check_loop_vectorizability`] and [`check_rust_source_loop_vectorizability`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VectorizabilityVerdict {
    /// `true` when zero inhibitors were found and LLVM auto-vectorization is unblocked.
    pub is_vectorizable: bool,
    /// Recommended SIMD lane width when vectorizable; `None` when inhibited.
    pub recommended_lane_width: Option<SimdLaneWidth>,
    /// Deterministic list of detected inhibitors (empty when `is_vectorizable` is `true`).
    pub inhibitors: Vec<VectorizationInhibitor>,
    /// Deterministic key-value diagnostic metadata.
    pub diagnostics: BTreeMap<String, String>,
}

// ============================================================================
// Kernel Emitter Implementation
// ============================================================================

/// Emits a safe Rust 2024 LLVM auto-vectorization friendly kernel with zero `unsafe`
/// and zero inner-loop bounds-check panics.
///
/// # Errors
/// Returns `Err(String)` when:
///
///   `spec.fn_name` is empty, malformed, or a reserved Rust keyword;
///
///   `spec.elem_ty` is not a supported integer primitive type;
///
///   `spec.scalar_const` is provided for a non-scalar op (`DotProduct`,
///   `PrefixSumFreeReduceAdd`, `ZipAdd`, `ZipSub`); or
///
///   `spec.scalar_const` overflows the range of `spec.elem_ty`.
pub fn emit_autovec_safe_kernel(spec: &AutoVecKernelSpec) -> Result<AutoVecArtifact, String> {
    if !spec.explicit_opt_in {
        return Err(
            "Auto-SIMD chunked loop emission requires explicit_opt_in = true (default policy is DEFER_TO_LLVM)"
                .to_string(),
        );
    }
    validate_fn_name(&spec.fn_name)?;
    validate_elem_ty(&spec.elem_ty)?;

    if let Some(c) = spec.scalar_const {
        if !spec.op.accepts_scalar_const() {
            return Err(format!(
                "scalar_const is only valid for MapAdd and MapMul, not `{}`",
                spec.op.op_name()
            ));
        }
        validate_scalar_const_range(c, &spec.elem_ty)?;
    }

    let lane = spec.lane_width.lanes();
    let ty = spec.elem_ty.as_str();
    let mut code = String::new();

    match spec.op {
        VectorizableOp::MapAdd => emit_map_op(
            &mut code,
            &spec.fn_name,
            ty,
            lane,
            spec.scalar_const,
            "wrapping_add",
        ),
        VectorizableOp::MapMul => emit_map_op(
            &mut code,
            &spec.fn_name,
            ty,
            lane,
            spec.scalar_const,
            "wrapping_mul",
        ),
        VectorizableOp::DotProduct => emit_dot_product(&mut code, &spec.fn_name, ty, lane),
        VectorizableOp::PrefixSumFreeReduceAdd => {
            emit_reduce_add(&mut code, &spec.fn_name, ty, lane)
        }
        VectorizableOp::ZipAdd => emit_zip_op(&mut code, &spec.fn_name, ty, lane, "wrapping_add"),
        VectorizableOp::ZipSub => emit_zip_op(&mut code, &spec.fn_name, ty, lane, "wrapping_sub"),
    }

    let mut audit_notes = BTreeMap::new();
    audit_notes.insert("op".to_string(), spec.op.op_name().to_string());
    audit_notes.insert("elem_ty".to_string(), spec.elem_ty.clone());
    audit_notes.insert("lane_width".to_string(), lane.to_string());
    audit_notes.insert(
        "target_isa_hint".to_string(),
        spec.lane_width.target_isa_hint(ty).to_string(),
    );
    audit_notes.insert(
        "arithmetic_mode".to_string(),
        "wrapping_panic_free".to_string(),
    );
    audit_notes.insert(
        "bounds_check_strategy".to_string(),
        "pre_loop_slice_narrowing_plus_chunks_exact".to_string(),
    );

    let artifact = AutoVecArtifact {
        rust_source: code,
        fn_name: spec.fn_name.clone(),
        elem_ty: spec.elem_ty.clone(),
        op: spec.op,
        lane_width: spec.lane_width,
        has_slice_narrowing: true,
        has_chunks_exact_loop: true,
        has_multi_lane_accumulators: spec.op.is_reduction(),
        has_remainder_loop: true,
        is_zero_unsafe_bounds_free: true,
        audit_notes,
    };

    verify_emitted_kernel_invariants(&artifact)
        .map_err(|errs| format!("internal kernel invariant violation: {}", errs.join("; ")))?;

    Ok(artifact)
}

/// Verifies structural safety and auto-vectorization invariants on an emitted [`AutoVecArtifact`].
///
/// # Errors
/// Returns `Err(Vec<String>)` listing any violated invariant.
pub fn verify_emitted_kernel_invariants(artifact: &AutoVecArtifact) -> Result<(), Vec<String>> {
    let mut violations = Vec::new();
    let src = &artifact.rust_source;

    if !src.contains("#[must_use]") {
        violations.push("missing #[must_use] attribute".to_string());
    }
    if !src.contains("chunks_exact(LANE)") {
        violations.push("missing chunks_exact(LANE) vector loop".to_string());
    }
    if !src.contains(".remainder()") && !src.contains(".into_remainder()") {
        violations.push("missing scalar remainder loop".to_string());
    }
    if contains_identifier_token(src, "unsafe") {
        violations.push("emitted source contains forbidden unsafe token".to_string());
    }
    if src.contains(concat!("panic", "!"))
        || src.contains(concat!(".", "unwrap", "("))
        || src.contains(concat!(".", "expect", "("))
    {
        violations.push("emitted source contains panic-prone call".to_string());
    }
    if artifact.has_multi_lane_accumulators && !src.contains("let mut acc = [") {
        violations
            .push("reduction kernel missing independent multi-lane accumulator array".to_string());
    }
    if !has_balanced_delimiters(src) {
        violations.push("emitted source has unbalanced delimiters".to_string());
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

// ============================================================================
// Loop Vectorizability Analysis Implementation
// ============================================================================

/// Analyzes a structured [`LoopCandidate`] for LLVM auto-vectorization inhibitors:
/// loop-carried dependencies (RAW/WAR/WAW), non-associative reductions, early breaks
/// or returns, non-contiguous strides or indirect gathers, buffer aliasing, and
/// side-effecting/panic branches.
#[must_use]
pub fn check_loop_vectorizability(candidate: &LoopCandidate) -> VectorizabilityVerdict {
    let mut inhibitors = Vec::new();
    let mut diagnostics = BTreeMap::new();
    diagnostics.insert("loop_label".to_string(), candidate.loop_label.clone());
    diagnostics.insert("elem_ty".to_string(), candidate.elem_ty.clone());
    diagnostics.insert("stride".to_string(), candidate.stride.to_string());

    if !is_supported_int_type(&candidate.elem_ty) {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::UnsupportedElementType,
            detail: format!(
                "element type `{}` is not a supported integer primitive",
                candidate.elem_ty
            ),
        });
    }

    if candidate.has_early_break {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::EarlyExitControlFlow,
            detail: format!("loop `{}` contains an early `break`", candidate.loop_label),
        });
    }
    if candidate.has_early_return {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::EarlyExitControlFlow,
            detail: format!("loop `{}` contains an early `return`", candidate.loop_label),
        });
    }
    if candidate.has_continue_branch {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::EarlyExitControlFlow,
            detail: format!(
                "loop `{}` contains a conditional `continue` branch",
                candidate.loop_label
            ),
        });
    }
    if candidate.has_function_call_side_effect {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::SideEffectOrPanicBranch,
            detail: format!(
                "loop `{}` invokes a side-effecting or opaque function call",
                candidate.loop_label
            ),
        });
    }
    if candidate.has_panic_branch {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::SideEffectOrPanicBranch,
            detail: format!(
                "loop `{}` contains a panic or unchecked bounds-check branch",
                candidate.loop_label
            ),
        });
    }

    if candidate.stride != 1 {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::NonContiguousAccess,
            detail: format!(
                "loop `{}` has non-unit stride {} (expected stride 1)",
                candidate.loop_label, candidate.stride
            ),
        });
    }

    for access in candidate.reads.iter().chain(candidate.writes.iter()) {
        if access.is_indirect {
            inhibitors.push(VectorizationInhibitor {
                kind: VectorizationInhibitorKind::NonContiguousAccess,
                detail: format!(
                    "indirect gather/scatter access on buffer `{}` inhibits contiguous SIMD load/store",
                    access.buffer
                ),
            });
        } else if access.stride != 1 {
            inhibitors.push(VectorizationInhibitor {
                kind: VectorizationInhibitorKind::NonContiguousAccess,
                detail: format!(
                    "non-unit stride {} on buffer `{}` inhibits contiguous SIMD load/store",
                    access.stride, access.buffer
                ),
            });
        }
    }

    // Detect loop-carried RAW/WAR dependencies and cross-buffer aliasing.
    let mut seen_alias_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    for write in &candidate.writes {
        for read in &candidate.reads {
            let same_buffer = write.buffer == read.buffer;
            let shared_alias = match (&write.alias_group, &read.alias_group) {
                (Some(wg), Some(rg)) => wg == rg,
                _ => false,
            };

            if same_buffer && read.index_offset != write.index_offset {
                let dep_kind = if read.index_offset < write.index_offset {
                    "RAW (flow)"
                } else {
                    "WAR (anti)"
                };
                inhibitors.push(VectorizationInhibitor {
                    kind: VectorizationInhibitorKind::LoopCarriedDependency,
                    detail: format!(
                        "loop-carried {dep_kind} dependency on `{}`: write offset {} vs read offset {}",
                        write.buffer, write.index_offset, read.index_offset
                    ),
                });
            } else if !same_buffer && shared_alias {
                let pair = ordered_pair(&write.buffer, &read.buffer);
                if seen_alias_pairs.insert(pair) {
                    inhibitors.push(VectorizationInhibitor {
                        kind: VectorizationInhibitorKind::BufferAliasing,
                        detail: format!(
                            "potential aliasing between written buffer `{}` and read buffer `{}`",
                            write.buffer, read.buffer
                        ),
                    });
                }
            }
        }
    }

    // Detect loop-carried WAW dependencies and write-write aliasing.
    for (idx, w1) in candidate.writes.iter().enumerate() {
        for w2 in candidate.writes.iter().skip(idx + 1) {
            let same_buffer = w1.buffer == w2.buffer;
            let shared_alias = match (&w1.alias_group, &w2.alias_group) {
                (Some(g1), Some(g2)) => g1 == g2,
                _ => false,
            };

            if same_buffer && w1.index_offset != w2.index_offset {
                inhibitors.push(VectorizationInhibitor {
                    kind: VectorizationInhibitorKind::LoopCarriedDependency,
                    detail: format!(
                        "loop-carried WAW dependency on `{}`: write offsets {} and {}",
                        w1.buffer, w1.index_offset, w2.index_offset
                    ),
                });
            } else if !same_buffer && shared_alias {
                let pair = ordered_pair(&w1.buffer, &w2.buffer);
                if seen_alias_pairs.insert(pair) {
                    inhibitors.push(VectorizationInhibitor {
                        kind: VectorizationInhibitorKind::BufferAliasing,
                        detail: format!(
                            "potential write-write aliasing between `{}` and `{}`",
                            w1.buffer, w2.buffer
                        ),
                    });
                }
            }
        }
    }

    // Audit reductions for associativity and multi-lane splitting.
    for red in &candidate.reductions {
        if !red.is_associative_commutative {
            inhibitors.push(VectorizationInhibitor {
                kind: VectorizationInhibitorKind::NonAssociativeReduction,
                detail: format!(
                    "reduction `{}` is not associative/commutative and cannot be safely lane-split",
                    red.var_name
                ),
            });
        } else if !red.uses_multi_lane_accumulator {
            diagnostics.insert(
                format!("reduction_hint_{}", red.var_name),
                "promote to independent multi-lane accumulator array to break dependency chain"
                    .to_string(),
            );
        }
    }

    let is_vectorizable = inhibitors.is_empty();
    let recommended_lane_width = if is_vectorizable {
        Some(recommend_lane_width_for_type(&candidate.elem_ty))
    } else {
        None
    };

    diagnostics.insert("inhibitor_count".to_string(), inhibitors.len().to_string());
    diagnostics.insert(
        "verdict".to_string(),
        if is_vectorizable {
            "vectorizable"
        } else {
            "inhibited"
        }
        .to_string(),
    );

    VectorizabilityVerdict {
        is_vectorizable,
        recommended_lane_width,
        inhibitors,
        diagnostics,
    }
}

/// Performs a comment- and string-literal-aware static vectorizability scan directly
/// over a Rust loop source snippet.
#[must_use]
pub fn check_rust_source_loop_vectorizability(
    loop_label: &str,
    elem_ty: &str,
    loop_source: &str,
) -> VectorizabilityVerdict {
    let stripped = strip_rust_comments_and_strings(loop_source);
    let mut inhibitors = Vec::new();
    let mut diagnostics = BTreeMap::new();
    diagnostics.insert("loop_label".to_string(), loop_label.to_string());
    diagnostics.insert("elem_ty".to_string(), elem_ty.to_string());

    if !is_supported_int_type(elem_ty) {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::UnsupportedElementType,
            detail: format!("element type `{elem_ty}` is not a supported integer primitive"),
        });
    }

    if contains_identifier_token(&stripped, "break") {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::EarlyExitControlFlow,
            detail: "early `break` detected in loop body".to_string(),
        });
    }
    if contains_identifier_token(&stripped, "return") {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::EarlyExitControlFlow,
            detail: "early `return` detected in loop body".to_string(),
        });
    }
    if contains_identifier_token(&stripped, "continue") {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::EarlyExitControlFlow,
            detail: "conditional `continue` detected in loop body".to_string(),
        });
    }
    if contains_identifier_token(&stripped, "unsafe") {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::SideEffectOrPanicBranch,
            detail: "`unsafe` block detected in loop body".to_string(),
        });
    }
    if stripped.contains(concat!("panic", "!"))
        || stripped.contains(concat!(".", "unwrap", "("))
        || stripped.contains(concat!(".", "expect", "("))
    {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::SideEffectOrPanicBranch,
            detail: "panic-inducing call detected in loop body".to_string(),
        });
    }
    if stripped.contains("*mut ")
        || stripped.contains("*const ")
        || stripped.contains(".as_mut_ptr(")
        || stripped.contains(".as_ptr(")
    {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::BufferAliasing,
            detail: "raw pointer aliasing hazard detected in loop body".to_string(),
        });
    }
    if has_non_unit_step_by(&stripped) {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::NonContiguousAccess,
            detail: "non-unit `.step_by(...)` stride detected in loop".to_string(),
        });
    }
    if has_shifted_index_pattern(&stripped) {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::LoopCarriedDependency,
            detail: "shifted index expression (e.g., `[i - 1]` or `[i + 1]`) indicates potential loop-carried dependency".to_string(),
        });
    }
    if has_nested_bracket_indexing(&stripped) {
        inhibitors.push(VectorizationInhibitor {
            kind: VectorizationInhibitorKind::NonContiguousAccess,
            detail:
                "nested indirect indexing (e.g., `a[idx[i]]`) inhibits contiguous SIMD load/store"
                    .to_string(),
        });
    }

    let is_vectorizable = inhibitors.is_empty();
    let recommended_lane_width = if is_vectorizable {
        Some(recommend_lane_width_for_type(elem_ty))
    } else {
        None
    };

    diagnostics.insert("inhibitor_count".to_string(), inhibitors.len().to_string());
    diagnostics.insert(
        "verdict".to_string(),
        if is_vectorizable {
            "vectorizable"
        } else {
            "inhibited"
        }
        .to_string(),
    );

    VectorizabilityVerdict {
        is_vectorizable,
        recommended_lane_width,
        inhibitors,
        diagnostics,
    }
}

// ============================================================================
// Private Codegen Helpers
// ============================================================================

fn emit_map_op(
    out: &mut String,
    fn_name: &str,
    ty: &str,
    lane: usize,
    scalar_const: Option<i64>,
    wrapping_method: &str,
) {
    let _ = writeln!(out, "#[must_use]");
    match scalar_const {
        Some(c) => {
            let _ = writeln!(
                out,
                "pub fn {fn_name}(input: &[{ty}], out: &mut [{ty}]) -> usize {{"
            );
            let _ = writeln!(out, "    const LANE: usize = {lane};");
            let _ = writeln!(out, "    const SCALAR: {ty} = {c}_{ty};");
        }
        None => {
            let _ = writeln!(
                out,
                "pub fn {fn_name}(input: &[{ty}], out: &mut [{ty}], scalar: {ty}) -> usize {{"
            );
            let _ = writeln!(out, "    const LANE: usize = {lane};");
        }
    }
    let scalar_ident = if scalar_const.is_some() {
        "SCALAR"
    } else {
        "scalar"
    };
    let _ = writeln!(out, "    let n = input.len().min(out.len());");
    let _ = writeln!(out, "    let (input, out) = (&input[..n], &mut out[..n]);");
    let _ = writeln!(out, "    let in_chunks = input.chunks_exact(LANE);");
    let _ = writeln!(out, "    let in_rem = in_chunks.remainder();");
    let _ = writeln!(out, "    let mut out_chunks = out.chunks_exact_mut(LANE);");
    let _ = writeln!(
        out,
        "    for (out_chunk, in_chunk) in (&mut out_chunks).zip(in_chunks) {{"
    );
    let _ = writeln!(
        out,
        "        for (dst, &src) in out_chunk.iter_mut().zip(in_chunk.iter()) {{"
    );
    let _ = writeln!(
        out,
        "            *dst = src.{wrapping_method}({scalar_ident});"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    let out_rem = out_chunks.into_remainder();");
    let _ = writeln!(
        out,
        "    for (dst, &src) in out_rem.iter_mut().zip(in_rem.iter()) {{"
    );
    let _ = writeln!(out, "        *dst = src.{wrapping_method}({scalar_ident});");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    n");
    let _ = writeln!(out, "}}");
}

fn emit_dot_product(out: &mut String, fn_name: &str, ty: &str, lane: usize) {
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(out, "pub fn {fn_name}(a: &[{ty}], b: &[{ty}]) -> {ty} {{");
    let _ = writeln!(out, "    const LANE: usize = {lane};");
    let _ = writeln!(out, "    let n = a.len().min(b.len());");
    let _ = writeln!(out, "    let (a, b) = (&a[..n], &b[..n]);");
    let _ = writeln!(out, "    let a_chunks = a.chunks_exact(LANE);");
    let _ = writeln!(out, "    let a_rem = a_chunks.remainder();");
    let _ = writeln!(out, "    let b_chunks = b.chunks_exact(LANE);");
    let _ = writeln!(out, "    let b_rem = b_chunks.remainder();");
    let _ = writeln!(out, "    let mut acc = [0_{ty}; LANE];");
    let _ = writeln!(out, "    for (ca, cb) in a_chunks.zip(b_chunks) {{");
    let _ = writeln!(
        out,
        "        for ((slot, &x), &y) in acc.iter_mut().zip(ca.iter()).zip(cb.iter()) {{"
    );
    let _ = writeln!(
        out,
        "            *slot = slot.wrapping_add(x.wrapping_mul(y));"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    let mut total: {ty} = 0_{ty};");
    let _ = writeln!(out, "    for &lane_val in &acc {{");
    let _ = writeln!(out, "        total = total.wrapping_add(lane_val);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    for (&x, &y) in a_rem.iter().zip(b_rem.iter()) {{");
    let _ = writeln!(
        out,
        "        total = total.wrapping_add(x.wrapping_mul(y));"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    total");
    let _ = writeln!(out, "}}");
}

fn emit_reduce_add(out: &mut String, fn_name: &str, ty: &str, lane: usize) {
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(out, "pub fn {fn_name}(input: &[{ty}]) -> {ty} {{");
    let _ = writeln!(out, "    const LANE: usize = {lane};");
    let _ = writeln!(out, "    let n = input.len();");
    let _ = writeln!(out, "    let input = &input[..n];");
    let _ = writeln!(out, "    let chunks = input.chunks_exact(LANE);");
    let _ = writeln!(out, "    let rem = chunks.remainder();");
    let _ = writeln!(out, "    let mut acc = [0_{ty}; LANE];");
    let _ = writeln!(out, "    for chunk in chunks {{");
    let _ = writeln!(
        out,
        "        for (slot, &x) in acc.iter_mut().zip(chunk.iter()) {{"
    );
    let _ = writeln!(out, "            *slot = slot.wrapping_add(x);");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    let mut total: {ty} = 0_{ty};");
    let _ = writeln!(out, "    for &lane_val in &acc {{");
    let _ = writeln!(out, "        total = total.wrapping_add(lane_val);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    for &x in rem {{");
    let _ = writeln!(out, "        total = total.wrapping_add(x);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    total");
    let _ = writeln!(out, "}}");
}

fn emit_zip_op(out: &mut String, fn_name: &str, ty: &str, lane: usize, wrapping_method: &str) {
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(
        out,
        "pub fn {fn_name}(a: &[{ty}], b: &[{ty}], out: &mut [{ty}]) -> usize {{"
    );
    let _ = writeln!(out, "    const LANE: usize = {lane};");
    let _ = writeln!(out, "    let n = a.len().min(b.len()).min(out.len());");
    let _ = writeln!(
        out,
        "    let (a, b, out) = (&a[..n], &b[..n], &mut out[..n]);"
    );
    let _ = writeln!(out, "    let a_chunks = a.chunks_exact(LANE);");
    let _ = writeln!(out, "    let a_rem = a_chunks.remainder();");
    let _ = writeln!(out, "    let b_chunks = b.chunks_exact(LANE);");
    let _ = writeln!(out, "    let b_rem = b_chunks.remainder();");
    let _ = writeln!(out, "    let mut out_chunks = out.chunks_exact_mut(LANE);");
    let _ = writeln!(
        out,
        "    for ((out_chunk, ca), cb) in (&mut out_chunks).zip(a_chunks).zip(b_chunks) {{"
    );
    let _ = writeln!(
        out,
        "        for ((dst, &x), &y) in out_chunk.iter_mut().zip(ca.iter()).zip(cb.iter()) {{"
    );
    let _ = writeln!(out, "            *dst = x.{wrapping_method}(y);");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    let out_rem = out_chunks.into_remainder();");
    let _ = writeln!(
        out,
        "    for ((dst, &x), &y) in out_rem.iter_mut().zip(a_rem.iter()).zip(b_rem.iter()) {{"
    );
    let _ = writeln!(out, "        *dst = x.{wrapping_method}(y);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    n");
    let _ = writeln!(out, "}}");
}

// ============================================================================
// Private Validation & Static Scan Helpers
// ============================================================================

fn validate_fn_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("kernel function name must not be empty".to_string());
    }
    let mut chars = name.chars();
    if let Some(first) = chars.next()
        && !(first.is_ascii_alphabetic() || first == '_')
    {
        return Err(format!(
            "invalid kernel function name `{name}`: must start with ASCII letter or `_`"
        ));
    }
    for ch in chars {
        if !(ch.is_ascii_alphanumeric() || ch == '_') {
            return Err(format!(
                "invalid kernel function name `{name}`: contains non-identifier character `{ch}`"
            ));
        }
    }
    for kw in RUST_KEYWORDS {
        if *kw == name {
            return Err(format!(
                "invalid kernel function name `{name}`: reserved Rust keyword"
            ));
        }
    }
    Ok(())
}

fn is_supported_int_type(ty: &str) -> bool {
    for allowed in SUPPORTED_INT_TYPES {
        if *allowed == ty {
            return true;
        }
    }
    false
}

fn validate_elem_ty(ty: &str) -> Result<(), String> {
    if is_supported_int_type(ty) {
        Ok(())
    } else {
        Err(format!(
            "unsupported element type `{ty}`: only integer primitive types are permitted"
        ))
    }
}

fn validate_scalar_const_range(val: i64, ty: &str) -> Result<(), String> {
    let valid = match ty {
        "i8" => i8::try_from(val).is_ok(),
        "i16" => i16::try_from(val).is_ok(),
        "i32" => i32::try_from(val).is_ok(),
        "i64" | "i128" | "isize" => true,
        "u8" => u8::try_from(val).is_ok(),
        "u16" => u16::try_from(val).is_ok(),
        "u32" => u32::try_from(val).is_ok(),
        "u64" | "u128" | "usize" => val >= 0,
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(format!(
            "scalar constant {val} is out of range for element type `{ty}`"
        ))
    }
}

fn elem_bit_width(ty: &str) -> usize {
    match ty {
        "i8" | "u8" => 8,
        "i16" | "u16" => 16,
        "i32" | "u32" => 32,
        "i128" | "u128" => 128,
        _ => 64,
    }
}

fn recommend_lane_width_for_type(ty: &str) -> SimdLaneWidth {
    match elem_bit_width(ty) {
        8 | 16 => SimdLaneWidth::W16,
        32 => SimdLaneWidth::W8,
        _ => SimdLaneWidth::W4,
    }
}

fn ordered_pair(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_identifier_token(src: &str, token: &str) -> bool {
    let bytes = src.as_bytes();
    let tok = token.as_bytes();
    if tok.is_empty() || bytes.len() < tok.len() {
        return false;
    }
    let mut i = 0;
    while i + tok.len() <= bytes.len() {
        if &bytes[i..i + tok.len()] == tok {
            let left_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
            let right_ok = i + tok.len() == bytes.len() || !is_ident_byte(bytes[i + tok.len()]);
            if left_ok && right_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn has_balanced_delimiters(src: &str) -> bool {
    let mut stack: Vec<char> = Vec::new();
    let stripped = strip_rust_comments_and_strings(src);
    for ch in stripped.chars() {
        match ch {
            '(' | '[' | '{' => stack.push(ch),
            ')' => {
                if stack.pop() != Some('(') {
                    return false;
                }
            }
            ']' => {
                if stack.pop() != Some('[') {
                    return false;
                }
            }
            '}' if stack.pop() != Some('{') => {
                return false;
            }
            _ => {}
        }
    }
    stack.is_empty()
}

fn strip_rust_comments_and_strings(src: &str) -> String {
    crate::rust_lex::strip_rust_comments_and_strings(src)
}

fn has_non_unit_step_by(stripped: &str) -> bool {
    let marker = ".step_by(";
    let mut rest = stripped;
    while let Some(pos) = rest.find(marker) {
        let after = &rest[pos + marker.len()..];
        if let Some(close) = after.find(')') {
            let arg = after[..close].trim();
            if arg != "1" && arg != "1usize" && arg != "1_usize" {
                return true;
            }
            rest = &after[close + 1..];
        } else {
            return true;
        }
    }
    false
}

fn has_shifted_index_pattern(stripped: &str) -> bool {
    let bytes = stripped.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'[' {
            let start = i + 1;
            let mut depth = 1usize;
            let mut j = start;
            while j < len && depth > 0 {
                if bytes[j] == b'[' {
                    depth += 1;
                } else if bytes[j] == b']' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            if j < len && depth == 0 {
                let inner = &stripped[start..j];
                if !inner.contains("..") && (inner.contains('-') || inner.contains('+')) {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn has_nested_bracket_indexing(stripped: &str) -> bool {
    let mut depth = 0usize;
    for ch in stripped.chars() {
        match ch {
            '[' => {
                depth += 1;
                if depth >= 2 {
                    return true;
                }
            }
            ']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    false
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_emit_dot_product_w8_i64_structure() {
        let spec = AutoVecKernelSpec {
            fn_name: "dot_i64_w8".to_string(),
            elem_ty: "i64".to_string(),
            op: VectorizableOp::DotProduct,
            lane_width: SimdLaneWidth::W8,
            scalar_const: None,
            explicit_opt_in: true,
        };
        let art = emit_autovec_safe_kernel(&spec).expect("dot product kernel must emit cleanly");
        assert!(art.has_slice_narrowing);
        assert!(art.has_chunks_exact_loop);
        assert!(art.has_multi_lane_accumulators);
        assert!(art.has_remainder_loop);
        assert!(art.is_zero_unsafe_bounds_free);
        assert!(art.rust_source.contains("#[must_use]"));
        assert!(!art.rust_source.contains("#[inline]"));
        assert!(art.rust_source.contains("const LANE: usize = 8;"));
        assert!(art.rust_source.contains("let n = a.len().min(b.len());"));
        assert!(art.rust_source.contains("let (a, b) = (&a[..n], &b[..n]);"));
        assert!(art.rust_source.contains("let mut acc = [0_i64; LANE];"));
        assert!(art.rust_source.contains("a.chunks_exact(LANE)"));
        assert!(art.rust_source.contains("a_chunks.remainder()"));
        assert!(!art.rust_source.contains("unsafe"));
    }

    #[test]
    fn test_emit_prefix_sum_free_reduce_add_w16_i32() {
        let spec = AutoVecKernelSpec {
            fn_name: "sum_i32_w16".to_string(),
            elem_ty: "i32".to_string(),
            op: VectorizableOp::PrefixSumFreeReduceAdd,
            lane_width: SimdLaneWidth::W16,
            scalar_const: None,
            explicit_opt_in: true,
        };
        let art = emit_autovec_safe_kernel(&spec).expect("reduce_add kernel must emit cleanly");
        assert!(art.has_multi_lane_accumulators);
        assert!(art.rust_source.contains("const LANE: usize = 16;"));
        assert!(art.rust_source.contains("let mut acc = [0_i32; LANE];"));
        assert!(art.rust_source.contains("input.chunks_exact(LANE)"));
        assert!(art.rust_source.contains("chunks.remainder()"));
        assert_eq!(
            art.audit_notes.get("op").map(String::as_str),
            Some("prefix_sum_free_reduce_add")
        );
    }

    #[test]
    fn test_emit_map_add_const_and_runtime_scalar() {
        let const_spec = AutoVecKernelSpec {
            fn_name: "add_bias_i32".to_string(),
            elem_ty: "i32".to_string(),
            op: VectorizableOp::MapAdd,
            lane_width: SimdLaneWidth::W8,
            scalar_const: Some(42),
            explicit_opt_in: true,
        };
        let art_const = emit_autovec_safe_kernel(&const_spec).expect("const MapAdd must succeed");
        assert!(
            art_const
                .rust_source
                .contains("const SCALAR: i32 = 42_i32;")
        );
        assert!(art_const.rust_source.contains("src.wrapping_add(SCALAR)"));
        assert!(art_const.rust_source.contains("out.chunks_exact_mut(LANE)"));
        assert!(
            art_const
                .rust_source
                .contains("out_chunks.into_remainder()")
        );
        assert!(!art_const.has_multi_lane_accumulators);

        let runtime_spec = AutoVecKernelSpec {
            fn_name: "mul_scale_u64".to_string(),
            elem_ty: "u64".to_string(),
            op: VectorizableOp::MapMul,
            lane_width: SimdLaneWidth::W4,
            scalar_const: None,
            explicit_opt_in: true,
        };
        let art_rt = emit_autovec_safe_kernel(&runtime_spec).expect("runtime MapMul must succeed");
        assert!(art_rt.rust_source.contains("scalar: u64"));
        assert!(art_rt.rust_source.contains("src.wrapping_mul(scalar)"));
    }

    #[test]
    fn test_emit_zip_add_and_zip_sub_narrowing() {
        let add_spec = AutoVecKernelSpec {
            fn_name: "zip_add_u32".to_string(),
            elem_ty: "u32".to_string(),
            op: VectorizableOp::ZipAdd,
            lane_width: SimdLaneWidth::W8,
            scalar_const: None,
            explicit_opt_in: true,
        };
        let add_art = emit_autovec_safe_kernel(&add_spec).expect("ZipAdd must emit");
        assert!(
            add_art
                .rust_source
                .contains("let n = a.len().min(b.len()).min(out.len());")
        );
        assert!(add_art.rust_source.contains("x.wrapping_add(y)"));

        let sub_spec = AutoVecKernelSpec {
            fn_name: "zip_sub_i16".to_string(),
            elem_ty: "i16".to_string(),
            op: VectorizableOp::ZipSub,
            lane_width: SimdLaneWidth::W16,
            scalar_const: None,
            explicit_opt_in: true,
        };
        let sub_art = emit_autovec_safe_kernel(&sub_spec).expect("ZipSub must emit");
        assert!(sub_art.rust_source.contains("const LANE: usize = 16;"));
        assert!(sub_art.rust_source.contains("x.wrapping_sub(y)"));
    }

    #[test]
    fn test_validation_rejects_bad_spec() {
        let bad_ty = AutoVecKernelSpec {
            fn_name: "bad_kernel".to_string(),
            elem_ty: "String".to_string(),
            op: VectorizableOp::DotProduct,
            lane_width: SimdLaneWidth::W4,
            scalar_const: None,
            explicit_opt_in: true,
        };
        assert!(emit_autovec_safe_kernel(&bad_ty).is_err());

        let bad_scalar_on_zip = AutoVecKernelSpec {
            fn_name: "bad_zip".to_string(),
            elem_ty: "i64".to_string(),
            op: VectorizableOp::ZipAdd,
            lane_width: SimdLaneWidth::W4,
            scalar_const: Some(7),
            explicit_opt_in: true,
        };
        assert!(emit_autovec_safe_kernel(&bad_scalar_on_zip).is_err());

        let overflow_u8 = AutoVecKernelSpec {
            fn_name: "bad_u8".to_string(),
            elem_ty: "u8".to_string(),
            op: VectorizableOp::MapAdd,
            lane_width: SimdLaneWidth::W16,
            scalar_const: Some(-1),
            explicit_opt_in: true,
        };
        assert!(emit_autovec_safe_kernel(&overflow_u8).is_err());

        let kw_name = AutoVecKernelSpec {
            fn_name: "match".to_string(),
            elem_ty: "i32".to_string(),
            op: VectorizableOp::DotProduct,
            lane_width: SimdLaneWidth::W8,
            scalar_const: None,
            explicit_opt_in: true,
        };
        assert!(emit_autovec_safe_kernel(&kw_name).is_err());
    }

    #[test]
    fn test_check_loop_vectorizability_clean_loop_passes() {
        let candidate = LoopCandidate {
            loop_label: "clean_zip_add".to_string(),
            elem_ty: "i32".to_string(),
            induction_var: "i".to_string(),
            stride: 1,
            has_early_break: false,
            has_early_return: false,
            has_continue_branch: false,
            has_function_call_side_effect: false,
            has_panic_branch: false,
            reads: vec![
                MemoryAccess {
                    buffer: "a".to_string(),
                    index_offset: 0,
                    stride: 1,
                    is_indirect: false,
                    alias_group: Some("ro_a".to_string()),
                },
                MemoryAccess {
                    buffer: "b".to_string(),
                    index_offset: 0,
                    stride: 1,
                    is_indirect: false,
                    alias_group: Some("ro_b".to_string()),
                },
            ],
            writes: vec![MemoryAccess {
                buffer: "out".to_string(),
                index_offset: 0,
                stride: 1,
                is_indirect: false,
                alias_group: Some("rw_out".to_string()),
            }],
            reductions: Vec::new(),
        };
        let verdict = check_loop_vectorizability(&candidate);
        assert!(verdict.is_vectorizable);
        assert_eq!(verdict.recommended_lane_width, Some(SimdLaneWidth::W8));
        assert!(verdict.inhibitors.is_empty());
    }

    #[test]
    fn test_check_loop_vectorizability_detects_loop_carried_dependency() {
        let candidate = LoopCandidate {
            loop_label: "prefix_sum".to_string(),
            elem_ty: "i64".to_string(),
            induction_var: "i".to_string(),
            stride: 1,
            has_early_break: false,
            has_early_return: false,
            has_continue_branch: false,
            has_function_call_side_effect: false,
            has_panic_branch: false,
            reads: vec![MemoryAccess {
                buffer: "a".to_string(),
                index_offset: -1,
                stride: 1,
                is_indirect: false,
                alias_group: None,
            }],
            writes: vec![MemoryAccess {
                buffer: "a".to_string(),
                index_offset: 0,
                stride: 1,
                is_indirect: false,
                alias_group: None,
            }],
            reductions: Vec::new(),
        };
        let verdict = check_loop_vectorizability(&candidate);
        assert!(!verdict.is_vectorizable);
        assert_eq!(verdict.recommended_lane_width, None);
        assert!(
            verdict
                .inhibitors
                .iter()
                .any(|inh| inh.kind == VectorizationInhibitorKind::LoopCarriedDependency)
        );
    }

    #[test]
    fn test_check_loop_vectorizability_detects_early_break_and_aliasing() {
        let candidate = LoopCandidate {
            loop_label: "aliased_early_exit".to_string(),
            elem_ty: "i64".to_string(),
            induction_var: "i".to_string(),
            stride: 2,
            has_early_break: true,
            has_early_return: false,
            has_continue_branch: false,
            has_function_call_side_effect: false,
            has_panic_branch: false,
            reads: vec![MemoryAccess {
                buffer: "src".to_string(),
                index_offset: 0,
                stride: 1,
                is_indirect: true,
                alias_group: Some("shared_arena".to_string()),
            }],
            writes: vec![MemoryAccess {
                buffer: "dst".to_string(),
                index_offset: 0,
                stride: 1,
                is_indirect: false,
                alias_group: Some("shared_arena".to_string()),
            }],
            reductions: Vec::new(),
        };
        let verdict = check_loop_vectorizability(&candidate);
        assert!(!verdict.is_vectorizable);
        let kinds: BTreeSet<VectorizationInhibitorKind> =
            verdict.inhibitors.iter().map(|i| i.kind).collect();
        assert!(kinds.contains(&VectorizationInhibitorKind::EarlyExitControlFlow));
        assert!(kinds.contains(&VectorizationInhibitorKind::NonContiguousAccess));
        assert!(kinds.contains(&VectorizationInhibitorKind::BufferAliasing));
    }

    #[test]
    fn test_check_rust_source_loop_vectorizability_scanner() {
        let bad_loop = r#"
            for i in (1..n).step_by(2) {
                if a[i] == 0 {
                    break;
                }
                a[i] = a[i - 1] + b[idx[i]];
            }
        "#;
        let verdict = check_rust_source_loop_vectorizability("bad_src", "i64", bad_loop);
        assert!(!verdict.is_vectorizable);
        let kinds: BTreeSet<VectorizationInhibitorKind> =
            verdict.inhibitors.iter().map(|i| i.kind).collect();
        assert!(kinds.contains(&VectorizationInhibitorKind::EarlyExitControlFlow));
        assert!(kinds.contains(&VectorizationInhibitorKind::NonContiguousAccess));
        assert!(kinds.contains(&VectorizationInhibitorKind::LoopCarriedDependency));

        let clean_loop = r#"
            // comment mentioning break and a[i - 1] must be ignored
            for (dst, &src) in out.iter_mut().zip(input.iter()) {
                *dst = src.wrapping_add(1_i64);
            }
        "#;
        let clean_verdict = check_rust_source_loop_vectorizability("clean_src", "i64", clean_loop);
        assert!(clean_verdict.is_vectorizable);
        assert_eq!(
            clean_verdict.recommended_lane_width,
            Some(SimdLaneWidth::W4)
        );
    }

    #[test]
    fn test_emit_autovec_fails_closed_without_explicit_opt_in() {
        let spec = AutoVecKernelSpec {
            fn_name: "blocked_dot_i64".to_string(),
            elem_ty: "i64".to_string(),
            op: VectorizableOp::DotProduct,
            lane_width: SimdLaneWidth::W4,
            scalar_const: None,
            explicit_opt_in: false,
        };
        let err = emit_autovec_safe_kernel(&spec)
            .expect_err("Auto-SIMD emission must fail closed when explicit_opt_in is false");
        assert!(err.contains("DEFER_TO_LLVM"));
    }
}
