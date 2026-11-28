// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(MEM-CACHE-SOA-DMA-50DIM)

//! Wave Z Track 2 — Memory & Hardware-Affinity Layout Engine (`p1_cache_soa_dma_layout`).
//!
//! `@spec(MEM-CACHE-SOA-DMA-50DIM)`
//!
//! Covers orthogonal memory-performance and safety dimensions **#15–#18** with
//! **+0 new language keywords** (purely compiler-inferred under Gift's Selective
//! Control discipline) and `#![forbid(unsafe_code)]`.
//!
//! # Locked Minimal Pareto-Optimal Designs (#15–#18)
//!
//! ## Dimension #15 — Cache-Line Isolation & Hot/Cold Field Splitting
//!
//!   **Pareto-Optimal Design**: Two-tier hot/cold field segregation paired with
//!   128-byte false-sharing isolation (`#[repr(align(128))]` [`CachePadded<T>`]),
//!   covering both 64-byte x86-64 spatial-prefetch pairs and 128-byte ARM64 /
//!   Apple Silicon L1/L2 cache lines.
//!
//!   **Selective Control (+0 keywords)**: Driven strictly from compiler-derived
//!   or profile-guided [`FieldAccessProfile`] metadata. Contended atomic counters
//!   are wrapped in `CachePadded<T>` (`align = 128`, `size = round_up(size, 128)`).
//!   Cold fields are split into an out-of-line `Box<<Name>Cold>` record only when
//!   doing so strictly shrinks the hot struct's cache-line footprint (or removes
//!   at least one full 64-byte line of cold payload).
//!
//!   **Why Pareto-Optimal**: Eliminates cross-core MESI/MOESI cache-line
//!   ping-pong on contended atomics and maximizes hot L1d density without
//!   penalizing small all-hot structs with pointer indirection or adding layout
//!   keywords to the surface grammar.
//!
//! ## Dimension #16 — Automatic SoA vs AoS Loop-Projection Lowering
//!
//!   **Pareto-Optimal Design**: Compiler-driven AoS-to-SoA lowering triggered by
//!   exact integer rational projection ratio (`projected_bytes / aos_stride <=
//!   threshold_bps / 10_000`, default 50%), minimum element count (default 64
//!   to amortize multi-stream hardware prefetching and TLB entries), and
//!   whole-element non-escape verification.
//!
//!   **Selective Control (+0 keywords)**: Developers author normal AoS records
//!   and loops; [`plan_soa_auto_layout`] inspects [`LoopProjectionProfile`] and
//!   lowers qualifying collections into parallel typed column arrays
//!   ([`SoaColumnPlan`]) while retaining AoS whenever loops read most fields,
//!   collections are small, or element addresses escape.
//!
//!   **Why Pareto-Optimal**: Maximizes cache-line utilization and SIMD
//!   vectorization on sparse hot-loop projections without degrading dense
//!   whole-record accesses or introducing manual AoS/SoA container annotations.
//!
//! ## Dimension #17 — Zero-Copy Linear `OwnedBuf` DMA / `io_uring` Transfer
//!
//!   **Pareto-Optimal Design**: Static linear typestate automaton
//!   (`Owned -> InFlight { op_id, cancel_requested } -> Owned` on CQE completion,
//!   or `Owned -> Released` on drop) verified by [`verify_dma_linear_ownership`].
//!
//!   **Selective Control (+0 keywords)**: `Submit` consumes user-space ownership
//!   of an `OwnedBuf`; `Cancel` marks the operation cancel-requested *without*
//!   restoring user-space access; only kernel `Complete` (matching `op_id`)
//!   restores `Owned`. Any read, write, double-submit, or drop while `InFlight`
//!   fails statically with `E-DMA-USE-AFTER-SUBMIT`; any buffer remaining
//!   `InFlight` at scope exit fails with `E-DMA-LEAKED-INFLIGHT`.
//!
//!   **Why Pareto-Optimal**: Achieves zero-copy kernel-bypass DMA / `io_uring`
//!   throughput with zero runtime reference-counting overhead while making
//!   cancel-UAF structurally unrepresentable at compile time.
//!
//! ## Dimension #18 — `.stack_sizes` ELF Section Verifier & Large-Struct Overflow Guard
//!
//!   **Pareto-Optimal Design**: Two-layer stack safety combining post-codegen
//!   binary verification of real LLVM/rustc `.stack_sizes` frames in Zone A
//!   (`core_m0`, hard 16 KiB = 16,384-byte ceiling aligned with
//!   `stack_bound::MAX_COREM0_STACK_BYTES`, covering both single-frame and
//!   acyclic call-graph cumulative worst-case depth) with automatic Zone B
//!   large-struct boxing ([`plan_zone_b_struct_boxing`], promoting structs above
//!   `ZONE_B_BOX_THRESHOLD_BYTES = 1_024` bytes to `Box<T>`).
//!
//!   **Selective Control (+0 keywords)**: Eliminates source-vs-machine frame
//!   drift (register spills, alignment padding) in Zone A with zero runtime
//!   stack-probing overhead, and prevents Zone B stack-frame blowups from large
//!   value records without requiring manual `Box<T>` annotations.
//!
//!   **Why Pareto-Optimal**: Strict zero-overhead binary proof in Zone A paired
//!   with selective heap promotion only above the stack-frame threshold in Zone B.
//!
//! # Determinism & Hygiene Guarantees
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero floating-point types or operations (exact integer rational arithmetic)
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only (zero hash-based maps/sets)
//!
//!   Zero linear-scan lookups (all lookups are O(log n) tree lookups)

use crate::p1_proof_erasure_layout::{FieldLayout, StructLayoutPlan};
use crate::stack_bound::MAX_COREM0_STACK_BYTES;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Constants & Diagnostic Codes
// ============================================================================

/// Standard L1 data cache-line size on x86-64 / ARM64 (64 bytes).
pub const L1_CACHE_LINE_BYTES: usize = 64;

/// False-sharing isolation alignment (128 bytes: x86-64 spatial prefetch pair & Apple Silicon L1/L2).
pub const FALSE_SHARING_ALIGN_BYTES: usize = 128;

/// Minimum cold payload size (bytes) required before splitting into an out-of-line cold record.
pub const HOT_COLD_SPLIT_MIN_COLD_BYTES: usize = 32;

/// Pointer size on 64-bit targets (used for out-of-line cold pointers and `Box<T>`).
pub const POINTER_SIZE_BYTES: usize = 8;

/// Default maximum projected-width ratio in basis points (5,000 bps = 50.00%) to trigger SoA lowering.
pub const DEFAULT_SOA_PROJECTED_RATIO_MAX_BPS: u32 = 5_000;

/// Default minimum collection element count required to amortize SoA multi-stream prefetching.
pub const DEFAULT_SOA_MIN_ELEMENTS: usize = 64;

/// Hard Zone A (`core_m0`) worst-case stack ceiling in bytes (16 KiB).
pub const ZONE_A_STACK_CEILING_BYTES: usize = MAX_COREM0_STACK_BYTES;

/// Default Zone B struct size threshold (bytes) above which structs are promoted to `Box<T>`.
pub const ZONE_B_BOX_THRESHOLD_BYTES: usize = 1_024;

/// Diagnostic code emitted when user-space accesses, re-submits, or releases an in-flight/released DMA buffer.
pub const ERR_DMA_USE_AFTER_SUBMIT: &str = "E-DMA-USE-AFTER-SUBMIT";

/// Diagnostic code emitted when a DMA buffer remains in-flight at scope exit without kernel completion.
pub const ERR_DMA_LEAKED_INFLIGHT: &str = "E-DMA-LEAKED-INFLIGHT";

/// Diagnostic code emitted when a DMA operation references an unallocated buffer ID.
pub const ERR_DMA_UNKNOWN_BUFFER: &str = "E-DMA-UNKNOWN-BUFFER";

/// Diagnostic code emitted when a `Cancel` or `Complete` does not match an active in-flight `op_id`.
pub const ERR_DMA_INVALID_COMPLETE: &str = "E-DMA-INVALID-COMPLETE";

/// Diagnostic code emitted when `Allocate` reuses an already-registered buffer ID.
pub const ERR_DMA_DUPLICATE_BUFFER: &str = "E-DMA-DUPLICATE-BUFFER";

/// Diagnostic code emitted when a compiled `.stack_sizes` frame or call chain exceeds the Zone A 16 KiB ceiling.
pub const ERR_ELF_STACK_EXCEEDED: &str = "E-ELF-STACK-EXCEEDED";

/// Diagnostic code emitted when a Zone A call graph contains a direct or mutual recursion cycle.
pub const ERR_ELF_STACK_CYCLE: &str = "E-ELF-STACK-CYCLE";

/// Diagnostic code emitted when an entrypoint or reachable callee is missing from `.stack_sizes`.
pub const ERR_ELF_STACK_MISSING_SYMBOL: &str = "E-ELF-STACK-MISSING-SYMBOL";

/// Diagnostic code emitted when `.stack_sizes` contains duplicate symbol entries.
pub const ERR_ELF_STACK_DUPLICATE_SYMBOL: &str = "E-ELF-STACK-DUPLICATE-SYMBOL";

// ============================================================================
// #15 — Cache-Line Isolation & Hot/Cold Field Splitting
// ============================================================================

/// 128-byte cache-line-aligned wrapper preventing cross-core false sharing on
/// contended atomic counters across both 64-byte x86-64 (spatial prefetch pair)
/// and 128-byte ARM64 / Apple Silicon cache architectures.
#[repr(align(128))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CachePadded<T> {
    pub value: T,
}

impl<T> CachePadded<T> {
    /// Wraps a value inside a 128-byte aligned cache-isolated slot.
    #[must_use]
    pub const fn new(value: T) -> Self {
        Self { value }
    }

    /// Consumes the wrapper and returns the inner value.
    #[must_use]
    pub fn into_inner(self) -> T {
        self.value
    }

    /// Returns a shared reference to the inner value.
    #[must_use]
    pub const fn get(&self) -> &T {
        &self.value
    }

    /// Returns a mutable reference to the inner value.
    #[must_use]
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

/// Access temperature classification for a single struct field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FieldTemperature {
    Hot,
    Cold,
}

/// Static or profile-guided access profile for a single struct field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldAccessProfile {
    pub temperature: FieldTemperature,
    pub is_atomic: bool,
    pub is_contended: bool,
    pub reads_per_k_ops: u64,
    pub writes_per_k_ops: u64,
}

impl FieldAccessProfile {
    /// Returns `true` when this field requires 128-byte `CachePadded<T>` isolation.
    #[must_use]
    pub const fn needs_cache_padding(&self) -> bool {
        self.is_atomic && self.is_contended
    }
}

/// Complete #15 cache-line isolation and hot/cold field-splitting layout plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheLineLayoutPlan {
    pub struct_name: String,
    pub hot_fields: Vec<FieldLayout>,
    pub hot_struct_align: usize,
    pub hot_struct_size: usize,
    pub hot_cache_lines: usize,
    pub baseline_struct_size: usize,
    pub baseline_cache_lines: usize,
    pub cold_split_applied: bool,
    pub cold_struct_name: Option<String>,
    pub cold_fields: Vec<FieldLayout>,
    pub cold_struct_align: usize,
    pub cold_struct_size: usize,
    pub padded_atomic_fields: BTreeSet<String>,
    pub false_sharing_risk_eliminated: bool,
}

#[must_use]
const fn align_up(offset: usize, align: usize) -> usize {
    let effective_align = if align == 0 { 1 } else { align };
    let rem = offset % effective_align;
    if rem == 0 {
        offset
    } else {
        offset.saturating_add(effective_align - rem)
    }
}

/// Packs fields deterministically by `(align DESC, size DESC, name ASC)` and returns
/// `(packed_fields, struct_align, total_size)`.
#[must_use]
fn pack_fields_deterministic(fields: &[FieldLayout]) -> (Vec<FieldLayout>, usize, usize) {
    if fields.is_empty() {
        return (Vec::new(), 1, 0);
    }
    let mut sorted: Vec<FieldLayout> = fields.to_vec();
    sorted.sort_by(|a, b| {
        (Reverse(a.align), Reverse(a.size), &a.name).cmp(&(
            Reverse(b.align),
            Reverse(b.size),
            &b.name,
        ))
    });

    let mut offset = 0usize;
    let mut max_align = 1usize;
    for field in &mut sorted {
        let field_align = field.align.max(1);
        offset = align_up(offset, field_align);
        field.offset = offset;
        offset = offset.saturating_add(field.size);
        if field_align > max_align {
            max_align = field_align;
        }
    }
    let total_size = align_up(offset, max_align);
    (sorted, max_align, total_size)
}

/// Plans cache-line isolation (`CachePadded<T>` at 128-byte alignment for contended
/// atomic counters) and hot/cold field splitting for a [`StructLayoutPlan`].
#[must_use]
pub fn plan_cache_line_isolation(
    layout: &StructLayoutPlan,
    profiles: &BTreeMap<String, FieldAccessProfile>,
) -> CacheLineLayoutPlan {
    let source_fields: &[FieldLayout] = if layout.optimized_fields.is_empty() {
        &layout.original_fields
    } else {
        &layout.optimized_fields
    };

    let mut hot_candidates: Vec<FieldLayout> = Vec::new();
    let mut cold_candidates: Vec<FieldLayout> = Vec::new();
    let mut padded_atomic_fields: BTreeSet<String> = BTreeSet::new();

    for field in source_fields {
        match profiles.get(&field.name) {
            Some(profile) if profile.needs_cache_padding() => {
                padded_atomic_fields.insert(field.name.clone());
                let padded_size = align_up(field.size.max(1), FALSE_SHARING_ALIGN_BYTES);
                hot_candidates.push(FieldLayout {
                    name: field.name.clone(),
                    type_name: format!("CachePadded<{}>", field.type_name),
                    size: padded_size,
                    align: FALSE_SHARING_ALIGN_BYTES,
                    offset: 0,
                    is_copy: field.is_copy,
                });
            }
            Some(profile) if profile.temperature == FieldTemperature::Cold => {
                cold_candidates.push(field.clone());
            }
            _ => {
                hot_candidates.push(field.clone());
            }
        }
    }

    let mut combined_candidates = hot_candidates.clone();
    combined_candidates.extend(cold_candidates.iter().cloned());
    let (combined_packed, combined_align, combined_size) =
        pack_fields_deterministic(&combined_candidates);
    let combined_lines = combined_size.div_ceil(L1_CACHE_LINE_BYTES);

    let (cold_packed, cold_align, cold_size) = pack_fields_deterministic(&cold_candidates);

    let cold_struct_name = format!("{}Cold", layout.struct_name);
    let mut split_hot_candidates = hot_candidates;
    split_hot_candidates.push(FieldLayout {
        name: "__cold".to_string(),
        type_name: format!("Box<{cold_struct_name}>"),
        size: POINTER_SIZE_BYTES,
        align: POINTER_SIZE_BYTES,
        offset: 0,
        is_copy: false,
    });
    let (split_hot_packed, split_hot_align, split_hot_size) =
        pack_fields_deterministic(&split_hot_candidates);
    let split_hot_lines = split_hot_size.div_ceil(L1_CACHE_LINE_BYTES);

    let should_split_cold = !cold_candidates.is_empty()
        && cold_size >= HOT_COLD_SPLIT_MIN_COLD_BYTES
        && split_hot_size < combined_size
        && (split_hot_lines < combined_lines || cold_size >= L1_CACHE_LINE_BYTES);

    let baseline_struct_size = layout.optimized_size;
    let baseline_cache_lines = baseline_struct_size.div_ceil(L1_CACHE_LINE_BYTES);
    let false_sharing_risk_eliminated = !padded_atomic_fields.is_empty();

    if should_split_cold {
        CacheLineLayoutPlan {
            struct_name: layout.struct_name.clone(),
            hot_fields: split_hot_packed,
            hot_struct_align: split_hot_align,
            hot_struct_size: split_hot_size,
            hot_cache_lines: split_hot_lines,
            baseline_struct_size,
            baseline_cache_lines,
            cold_split_applied: true,
            cold_struct_name: Some(cold_struct_name),
            cold_fields: cold_packed,
            cold_struct_align: cold_align,
            cold_struct_size: cold_size,
            padded_atomic_fields,
            false_sharing_risk_eliminated,
        }
    } else {
        CacheLineLayoutPlan {
            struct_name: layout.struct_name.clone(),
            hot_fields: combined_packed,
            hot_struct_align: combined_align,
            hot_struct_size: combined_size,
            hot_cache_lines: combined_lines,
            baseline_struct_size,
            baseline_cache_lines,
            cold_split_applied: false,
            cold_struct_name: None,
            cold_fields: Vec::new(),
            cold_struct_align: 1,
            cold_struct_size: 0,
            padded_atomic_fields,
            false_sharing_risk_eliminated,
        }
    }
}

// ============================================================================
// #16 — Automatic SoA vs AoS Loop-Projection Lowering
// ============================================================================

/// Loop-level field projection profile for an AoS collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopProjectionProfile {
    pub loop_id: String,
    pub collection_name: String,
    pub projected_fields: BTreeSet<String>,
    pub element_count_hint: usize,
    pub hot_iteration_weight: u64,
    pub whole_element_escapes: bool,
    pub max_projected_ratio_bps: u32,
    pub min_elements: usize,
}

impl LoopProjectionProfile {
    /// Creates a profile using default Pareto thresholds (50% max projected width, 64 min elements).
    #[must_use]
    pub fn with_defaults(
        loop_id: impl Into<String>,
        collection_name: impl Into<String>,
        projected_fields: BTreeSet<String>,
        element_count_hint: usize,
        hot_iteration_weight: u64,
        whole_element_escapes: bool,
    ) -> Self {
        Self {
            loop_id: loop_id.into(),
            collection_name: collection_name.into(),
            projected_fields,
            element_count_hint,
            hot_iteration_weight,
            whole_element_escapes,
            max_projected_ratio_bps: DEFAULT_SOA_PROJECTED_RATIO_MAX_BPS,
            min_elements: DEFAULT_SOA_MIN_ELEMENTS,
        }
    }
}

/// Lowering decision emitted by [`plan_soa_auto_layout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SoaDecision {
    LowerToSoa,
    KeepAos,
}

/// Single parallel column array generated when lowering an AoS struct to SoA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoaColumnPlan {
    pub field_name: String,
    pub array_name: String,
    pub element_type: String,
    pub element_size: usize,
    pub element_align: usize,
    pub accessed_in_hot_loop: bool,
    pub simd_friendly: bool,
}

/// Complete #16 AoS-vs-SoA auto-layout plan for a collection and hot loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoaPlan {
    pub struct_name: String,
    pub collection_name: String,
    pub loop_id: String,
    pub decision: SoaDecision,
    pub reason: String,
    pub aos_stride_bytes: usize,
    pub projected_bytes: usize,
    pub projected_ratio_bps: u32,
    pub bandwidth_saved_bps: u32,
    pub simd_vectorizable_columns: usize,
    pub columns: Vec<SoaColumnPlan>,
    pub unknown_projected_fields: BTreeSet<String>,
}

/// Evaluates whether an AoS collection should be lowered to parallel SoA arrays
/// based on exact integer projected-width ratio, element count, and escape safety.
#[must_use]
pub fn plan_soa_auto_layout(layout: &StructLayoutPlan, profile: &LoopProjectionProfile) -> SoaPlan {
    let source_fields: &[FieldLayout] = if layout.optimized_fields.is_empty() {
        &layout.original_fields
    } else {
        &layout.optimized_fields
    };

    let mut field_index: BTreeMap<&str, &FieldLayout> = BTreeMap::new();
    for field in source_fields {
        field_index.insert(field.name.as_str(), field);
    }

    let mut projected_bytes = 0usize;
    let mut unknown_projected_fields: BTreeSet<String> = BTreeSet::new();
    for name in &profile.projected_fields {
        if let Some(field) = field_index.get(name.as_str()) {
            projected_bytes = projected_bytes.saturating_add(field.size);
        } else {
            unknown_projected_fields.insert(name.clone());
        }
    }

    let aos_stride_bytes = layout.optimized_size;
    let projected_ratio_bps: u32 = if aos_stride_bytes == 0 {
        10_000
    } else {
        let scaled = (projected_bytes as u128)
            .saturating_mul(10_000)
            .checked_div(aos_stride_bytes as u128)
            .unwrap_or(10_000);
        scaled.min(10_000) as u32
    };

    let mut columns: Vec<SoaColumnPlan> = Vec::with_capacity(source_fields.len());
    let mut simd_vectorizable_columns = 0usize;
    for field in source_fields {
        let accessed_in_hot_loop = profile.projected_fields.contains(&field.name);
        let simd_friendly = field.is_copy && matches!(field.size, 1 | 2 | 4 | 8 | 16);
        if accessed_in_hot_loop && simd_friendly {
            simd_vectorizable_columns = simd_vectorizable_columns.saturating_add(1);
        }
        columns.push(SoaColumnPlan {
            field_name: field.name.clone(),
            array_name: format!("{}_{}", profile.collection_name, field.name),
            element_type: field.type_name.clone(),
            element_size: field.size,
            element_align: field.align,
            accessed_in_hot_loop,
            simd_friendly,
        });
    }

    let threshold_bps = profile.max_projected_ratio_bps.min(10_000);
    let min_elements = profile.min_elements;

    let (decision, reason) = if profile.whole_element_escapes {
        (
            SoaDecision::KeepAos,
            "whole element address escapes to opaque callee or FFI boundary".to_string(),
        )
    } else if source_fields.len() < 2 {
        (
            SoaDecision::KeepAos,
            "struct has fewer than 2 fields; AoS layout is already column-minimal".to_string(),
        )
    } else if !unknown_projected_fields.is_empty() {
        (
            SoaDecision::KeepAos,
            "projection profile references unknown struct fields".to_string(),
        )
    } else if profile.projected_fields.is_empty() || projected_bytes == 0 {
        (
            SoaDecision::KeepAos,
            "hot loop projects zero payload bytes".to_string(),
        )
    } else if profile.element_count_hint < min_elements {
        (
            SoaDecision::KeepAos,
            format!(
                "element count hint {} is below SoA amortization threshold {}",
                profile.element_count_hint, min_elements
            ),
        )
    } else if aos_stride_bytes == 0 {
        (
            SoaDecision::KeepAos,
            "zero-sized struct requires no SoA transformation".to_string(),
        )
    } else {
        let lhs = (projected_bytes as u128).saturating_mul(10_000);
        let rhs = (aos_stride_bytes as u128).saturating_mul(threshold_bps as u128);
        if lhs <= rhs {
            (
                SoaDecision::LowerToSoa,
                format!(
                    "projected width {projected_bytes}B / {aos_stride_bytes}B ({projected_ratio_bps} bps) <= threshold {threshold_bps} bps"
                ),
            )
        } else {
            (
                SoaDecision::KeepAos,
                format!(
                    "projected width {projected_bytes}B / {aos_stride_bytes}B ({projected_ratio_bps} bps) exceeds threshold {threshold_bps} bps"
                ),
            )
        }
    };

    let bandwidth_saved_bps = if decision == SoaDecision::LowerToSoa {
        10_000u32.saturating_sub(projected_ratio_bps)
    } else {
        0
    };

    SoaPlan {
        struct_name: layout.struct_name.clone(),
        collection_name: profile.collection_name.clone(),
        loop_id: profile.loop_id.clone(),
        decision,
        reason,
        aos_stride_bytes,
        projected_bytes,
        projected_ratio_bps,
        bandwidth_saved_bps,
        simd_vectorizable_columns,
        columns,
        unknown_projected_fields,
    }
}

// ============================================================================
// #17 — Zero-Copy Linear `OwnedBuf` DMA / `io_uring` Transfer
// ============================================================================

/// Linear typestate of a zero-copy DMA / `io_uring` `OwnedBuf`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DmaBufferState {
    /// Buffer is exclusively owned by user space; reads, writes, submit, and release are permitted.
    Owned { byte_len: usize },
    /// Ownership has been linearly transferred to the kernel DMA / `io_uring` ring.
    /// Even if `cancel_requested` is `true`, user-space access remains forbidden until `Complete`.
    InFlight {
        op_id: u64,
        byte_len: usize,
        cancel_requested: bool,
    },
    /// Buffer has been linearly released/dropped and cannot be accessed again.
    Released,
}

/// Abstract MIR/effect operation over linear `OwnedBuf` handles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DmaOp {
    Allocate { buf_id: String, byte_len: usize },
    UserRead { buf_id: String },
    UserWrite { buf_id: String },
    Submit { buf_id: String, op_id: u64 },
    Cancel { buf_id: String, op_id: u64 },
    Complete { buf_id: String, op_id: u64 },
    Release { buf_id: String },
}

/// Structured diagnostic emitted by [`verify_dma_linear_ownership`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmaDiagnostic {
    pub code: String,
    pub buf_id: String,
    pub step_index: usize,
    pub message: String,
}

/// Static verification report for a sequence of zero-copy DMA / `io_uring` operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmaVerificationReport {
    pub verified: bool,
    pub final_states: BTreeMap<String, DmaBufferState>,
    pub diagnostics: Vec<DmaDiagnostic>,
    pub total_submits: usize,
    pub total_completions: usize,
    pub total_cancellations: usize,
}

/// Statically verifies linear `OwnedBuf` ownership transitions across DMA / `io_uring`
/// operations so submit-consumes-ownership, completion-restores-ownership, and
/// cancel-UAF is structurally unrepresentable.
#[must_use]
pub fn verify_dma_linear_ownership(ops: &[DmaOp]) -> DmaVerificationReport {
    let mut states: BTreeMap<String, DmaBufferState> = BTreeMap::new();
    let mut diagnostics: Vec<DmaDiagnostic> = Vec::new();
    let mut total_submits = 0usize;
    let mut total_completions = 0usize;
    let mut total_cancellations = 0usize;

    for (step_index, op) in ops.iter().enumerate() {
        match op {
            DmaOp::Allocate { buf_id, byte_len } => {
                if states.contains_key(buf_id) {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_DUPLICATE_BUFFER.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!("DMA buffer `{buf_id}` is already registered"),
                    });
                } else {
                    states.insert(
                        buf_id.clone(),
                        DmaBufferState::Owned {
                            byte_len: *byte_len,
                        },
                    );
                }
            }
            DmaOp::UserRead { buf_id } | DmaOp::UserWrite { buf_id } => {
                let action = match op {
                    DmaOp::UserRead { .. } => "read",
                    _ => "write",
                };
                match states.get(buf_id) {
                    Some(DmaBufferState::Owned { .. }) => {}
                    Some(DmaBufferState::InFlight {
                        op_id,
                        cancel_requested,
                        ..
                    }) => {
                        let cancel_note = if *cancel_requested {
                            " (cancellation was requested, but kernel completion has not restored ownership)"
                        } else {
                            ""
                        };
                        diagnostics.push(DmaDiagnostic {
                            code: ERR_DMA_USE_AFTER_SUBMIT.to_string(),
                            buf_id: buf_id.clone(),
                            step_index,
                            message: format!(
                                "cannot {action} DMA buffer `{buf_id}` while in-flight under op #{op_id}{cancel_note}"
                            ),
                        });
                    }
                    Some(DmaBufferState::Released) => {
                        diagnostics.push(DmaDiagnostic {
                            code: ERR_DMA_USE_AFTER_SUBMIT.to_string(),
                            buf_id: buf_id.clone(),
                            step_index,
                            message: format!(
                                "cannot {action} DMA buffer `{buf_id}` after it was released"
                            ),
                        });
                    }
                    None => {
                        diagnostics.push(DmaDiagnostic {
                            code: ERR_DMA_UNKNOWN_BUFFER.to_string(),
                            buf_id: buf_id.clone(),
                            step_index,
                            message: format!(
                                "cannot {action} unknown DMA buffer `{buf_id}` before allocation"
                            ),
                        });
                    }
                }
            }
            DmaOp::Submit { buf_id, op_id } => match states.get(buf_id).cloned() {
                Some(DmaBufferState::Owned { byte_len }) => {
                    states.insert(
                        buf_id.clone(),
                        DmaBufferState::InFlight {
                            op_id: *op_id,
                            byte_len,
                            cancel_requested: false,
                        },
                    );
                    total_submits = total_submits.saturating_add(1);
                }
                Some(DmaBufferState::InFlight {
                    op_id: active_op, ..
                }) => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_USE_AFTER_SUBMIT.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot submit DMA buffer `{buf_id}` for op #{op_id}: already in-flight under op #{active_op}"
                        ),
                    });
                }
                Some(DmaBufferState::Released) => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_USE_AFTER_SUBMIT.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot submit DMA buffer `{buf_id}` for op #{op_id}: buffer was already released"
                        ),
                    });
                }
                None => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_UNKNOWN_BUFFER.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot submit unknown DMA buffer `{buf_id}` for op #{op_id}"
                        ),
                    });
                }
            },
            DmaOp::Cancel { buf_id, op_id } => match states.get(buf_id).cloned() {
                Some(DmaBufferState::InFlight {
                    op_id: active_op,
                    byte_len,
                    ..
                }) if active_op == *op_id => {
                    states.insert(
                        buf_id.clone(),
                        DmaBufferState::InFlight {
                            op_id: active_op,
                            byte_len,
                            cancel_requested: true,
                        },
                    );
                    total_cancellations = total_cancellations.saturating_add(1);
                }
                Some(DmaBufferState::InFlight {
                    op_id: active_op, ..
                }) => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_INVALID_COMPLETE.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot cancel op #{op_id} on DMA buffer `{buf_id}`: active in-flight op is #{active_op}"
                        ),
                    });
                }
                Some(DmaBufferState::Owned { .. }) | Some(DmaBufferState::Released) => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_INVALID_COMPLETE.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot cancel op #{op_id} on DMA buffer `{buf_id}`: buffer is not in-flight"
                        ),
                    });
                }
                None => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_UNKNOWN_BUFFER.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot cancel op #{op_id} on unknown DMA buffer `{buf_id}`"
                        ),
                    });
                }
            },
            DmaOp::Complete { buf_id, op_id } => match states.get(buf_id).cloned() {
                Some(DmaBufferState::InFlight {
                    op_id: active_op,
                    byte_len,
                    ..
                }) if active_op == *op_id => {
                    states.insert(buf_id.clone(), DmaBufferState::Owned { byte_len });
                    total_completions = total_completions.saturating_add(1);
                }
                Some(DmaBufferState::InFlight {
                    op_id: active_op, ..
                }) => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_INVALID_COMPLETE.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot complete op #{op_id} on DMA buffer `{buf_id}`: active in-flight op is #{active_op}"
                        ),
                    });
                }
                Some(DmaBufferState::Owned { .. }) | Some(DmaBufferState::Released) => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_INVALID_COMPLETE.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "spurious completion for op #{op_id} on DMA buffer `{buf_id}`: buffer is not in-flight"
                        ),
                    });
                }
                None => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_UNKNOWN_BUFFER.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot complete op #{op_id} on unknown DMA buffer `{buf_id}`"
                        ),
                    });
                }
            },
            DmaOp::Release { buf_id } => match states.get(buf_id) {
                Some(DmaBufferState::Owned { .. }) => {
                    states.insert(buf_id.clone(), DmaBufferState::Released);
                }
                Some(DmaBufferState::InFlight {
                    op_id,
                    cancel_requested,
                    ..
                }) => {
                    let cancel_note = if *cancel_requested {
                        " (cancel-UAF prevented: must await kernel completion before dropping buffer)"
                    } else {
                        ""
                    };
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_USE_AFTER_SUBMIT.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!(
                            "cannot release DMA buffer `{buf_id}` while in-flight under op #{op_id}{cancel_note}"
                        ),
                    });
                }
                Some(DmaBufferState::Released) => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_USE_AFTER_SUBMIT.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!("double release of DMA buffer `{buf_id}`"),
                    });
                }
                None => {
                    diagnostics.push(DmaDiagnostic {
                        code: ERR_DMA_UNKNOWN_BUFFER.to_string(),
                        buf_id: buf_id.clone(),
                        step_index,
                        message: format!("cannot release unknown DMA buffer `{buf_id}`"),
                    });
                }
            },
        }
    }

    for (buf_id, state) in &states {
        if let DmaBufferState::InFlight {
            op_id,
            cancel_requested,
            ..
        } = state
        {
            let cancel_note = if *cancel_requested {
                " (cancel requested, completion never observed)"
            } else {
                ""
            };
            diagnostics.push(DmaDiagnostic {
                code: ERR_DMA_LEAKED_INFLIGHT.to_string(),
                buf_id: buf_id.clone(),
                step_index: ops.len(),
                message: format!(
                    "DMA buffer `{buf_id}` remained in-flight under op #{op_id} at scope exit{cancel_note}"
                ),
            });
        }
    }

    DmaVerificationReport {
        verified: diagnostics.is_empty(),
        final_states: states,
        diagnostics,
        total_submits,
        total_completions,
        total_cancellations,
    }
}

// ============================================================================
// #18 — `.stack_sizes` ELF Section Verifier & Large-Struct Overflow Guard
// ============================================================================

/// Execution zone classification for compiled functions and structs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StackZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

/// Single decoded entry from an ELF `.stack_sizes` section (`-Z emit-stack-sizes`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StackSizeEntry {
    pub symbol: String,
    pub address: u64,
    pub frame_bytes: usize,
    pub zone: StackZone,
}

/// Structured diagnostic emitted by [`verify_elf_stack_sizes`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElfStackDiagnostic {
    pub code: String,
    pub symbol: String,
    pub observed_bytes: usize,
    pub ceiling_bytes: usize,
    pub call_path: Vec<String>,
    pub message: String,
}

/// Verification report for real compiled ELF `.stack_sizes` frames against the Zone A ceiling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElfStackVerificationReport {
    pub verified: bool,
    pub ceiling_bytes: usize,
    pub max_single_frame_bytes: usize,
    pub max_call_chain_bytes: usize,
    pub heaviest_call_path: Vec<String>,
    pub per_entrypoint_bytes: BTreeMap<String, usize>,
    pub diagnostics: Vec<ElfStackDiagnostic>,
}

/// Decodes a raw little-endian LLVM/rustc `.stack_sizes` ELF section (`address`
/// of 4 or 8 bytes followed by a ULEB128 stack frame size) into [`StackSizeEntry`] records.
pub fn parse_elf_stack_sizes_section(
    section_bytes: &[u8],
    addr_width_bytes: usize,
    symbol_table: &BTreeMap<u64, String>,
    default_zone: StackZone,
) -> Result<Vec<StackSizeEntry>, String> {
    if addr_width_bytes != 4 && addr_width_bytes != 8 {
        return Err(format!(
            "unsupported ELF address width {addr_width_bytes} (expected 4 or 8)"
        ));
    }
    let mut cursor = 0usize;
    let mut entries = Vec::new();
    while cursor < section_bytes.len() {
        let addr_end = cursor.saturating_add(addr_width_bytes);
        if addr_end > section_bytes.len() {
            return Err(format!(
                "truncated ELF .stack_sizes address at byte offset {cursor}"
            ));
        }
        let address = if addr_width_bytes == 4 {
            u64::from(u32::from_le_bytes([
                section_bytes[cursor],
                section_bytes[cursor + 1],
                section_bytes[cursor + 2],
                section_bytes[cursor + 3],
            ]))
        } else {
            u64::from_le_bytes([
                section_bytes[cursor],
                section_bytes[cursor + 1],
                section_bytes[cursor + 2],
                section_bytes[cursor + 3],
                section_bytes[cursor + 4],
                section_bytes[cursor + 5],
                section_bytes[cursor + 6],
                section_bytes[cursor + 7],
            ])
        };
        cursor = addr_end;

        let mut frame_size_u64 = 0u64;
        let mut shift = 0u32;
        let mut decoded_uleb = false;
        while cursor < section_bytes.len() {
            let byte = section_bytes[cursor];
            cursor += 1;
            if shift >= 64 {
                return Err(format!(
                    "ULEB128 overflow in ELF .stack_sizes at offset {cursor}"
                ));
            }
            let payload = u64::from(byte & 0x7F);
            frame_size_u64 |= payload.wrapping_shl(shift);
            if (byte & 0x80) == 0 {
                decoded_uleb = true;
                break;
            }
            shift += 7;
        }
        if !decoded_uleb {
            return Err(format!(
                "truncated ULEB128 frame size in ELF .stack_sizes at offset {cursor}"
            ));
        }
        let frame_bytes = usize::try_from(frame_size_u64).map_err(|_| {
            format!("frame size {frame_size_u64} exceeds host usize in ELF .stack_sizes")
        })?;
        let symbol = symbol_table
            .get(&address)
            .cloned()
            .unwrap_or_else(|| format!("sub_{address:#018x}"));
        entries.push(StackSizeEntry {
            symbol,
            address,
            frame_bytes,
            zone: default_zone,
        });
    }
    Ok(entries)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitColor {
    Visiting,
    Done,
}

/// Verifies real compiled `.stack_sizes` entries against the Zone A 16 KiB stack
/// ceiling (`ceiling_bytes`, typically [`ZONE_A_STACK_CEILING_BYTES`]), checking
/// single-frame bounds, call-graph acyclicity, and cumulative worst-case stack depth.
#[must_use]
pub fn verify_elf_stack_sizes(
    entries: &[StackSizeEntry],
    call_graph: &BTreeMap<String, Vec<String>>,
    entrypoints: &[String],
    ceiling_bytes: usize,
) -> ElfStackVerificationReport {
    let mut entry_map: BTreeMap<String, &StackSizeEntry> = BTreeMap::new();
    let mut diagnostics: Vec<ElfStackDiagnostic> = Vec::new();
    let mut max_single_frame_bytes = 0usize;

    for entry in entries {
        if entry_map.insert(entry.symbol.clone(), entry).is_some() {
            diagnostics.push(ElfStackDiagnostic {
                code: ERR_ELF_STACK_DUPLICATE_SYMBOL.to_string(),
                symbol: entry.symbol.clone(),
                observed_bytes: entry.frame_bytes,
                ceiling_bytes,
                call_path: vec![entry.symbol.clone()],
                message: format!(
                    "duplicate symbol `{}` in ELF .stack_sizes section",
                    entry.symbol
                ),
            });
        }
        if entry.zone == StackZone::ZoneA {
            if entry.frame_bytes > max_single_frame_bytes {
                max_single_frame_bytes = entry.frame_bytes;
            }
            if entry.frame_bytes > ceiling_bytes {
                diagnostics.push(ElfStackDiagnostic {
                    code: ERR_ELF_STACK_EXCEEDED.to_string(),
                    symbol: entry.symbol.clone(),
                    observed_bytes: entry.frame_bytes,
                    ceiling_bytes,
                    call_path: vec![entry.symbol.clone()],
                    message: format!(
                        "Zone A function `{}` single frame {} bytes exceeds ceiling {} bytes",
                        entry.symbol, entry.frame_bytes, ceiling_bytes
                    ),
                });
            }
        }
    }

    let roots: Vec<String> = if entrypoints.is_empty() {
        entry_map
            .iter()
            .filter(|(_, entry)| entry.zone == StackZone::ZoneA)
            .map(|(sym, _)| sym.clone())
            .collect()
    } else {
        entrypoints.to_vec()
    };

    let mut colors: BTreeMap<String, VisitColor> = BTreeMap::new();
    let mut memo: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let mut per_entrypoint_bytes: BTreeMap<String, usize> = BTreeMap::new();
    let mut max_call_chain_bytes = 0usize;
    let mut heaviest_call_path: Vec<String> = Vec::new();
    let mut reported_cycles: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut reported_missing: BTreeSet<String> = BTreeSet::new();

    for root in &roots {
        if !entry_map.contains_key(root) {
            if reported_missing.insert(root.clone()) {
                diagnostics.push(ElfStackDiagnostic {
                    code: ERR_ELF_STACK_MISSING_SYMBOL.to_string(),
                    symbol: root.clone(),
                    observed_bytes: 0,
                    ceiling_bytes,
                    call_path: vec![root.clone()],
                    message: format!(
                        "Zone A entrypoint `{root}` not found in ELF .stack_sizes section"
                    ),
                });
            }
            continue;
        }

        // Iterative DFS with explicit traversal stack (no recursion risk).
        let mut stack: Vec<(String, usize)> = vec![(root.clone(), 0)];
        let mut active_path: Vec<String> = Vec::new();
        let mut active_index: BTreeMap<String, usize> = BTreeMap::new();
        let mut root_failed = false;

        while let Some((node, callee_idx)) = stack.pop() {
            if callee_idx == 0 {
                match colors.get(&node).copied() {
                    Some(VisitColor::Done) => continue,
                    Some(VisitColor::Visiting) => continue,
                    None => {
                        colors.insert(node.clone(), VisitColor::Visiting);
                        active_index.insert(node.clone(), active_path.len());
                        active_path.push(node.clone());
                    }
                }
            }

            let callees: &[String] = call_graph.get(&node).map(Vec::as_slice).unwrap_or(&[]);

            if callee_idx < callees.len() {
                let next_callee = &callees[callee_idx];
                stack.push((node.clone(), callee_idx + 1));

                if !entry_map.contains_key(next_callee) {
                    if reported_missing.insert(next_callee.clone()) {
                        let mut missing_path = active_path.clone();
                        missing_path.push(next_callee.clone());
                        diagnostics.push(ElfStackDiagnostic {
                            code: ERR_ELF_STACK_MISSING_SYMBOL.to_string(),
                            symbol: next_callee.clone(),
                            observed_bytes: 0,
                            ceiling_bytes,
                            call_path: missing_path,
                            message: format!(
                                "callee `{next_callee}` reachable from `{root}` is missing from ELF .stack_sizes"
                            ),
                        });
                    }
                    root_failed = true;
                    continue;
                }

                match colors.get(next_callee).copied() {
                    Some(VisitColor::Visiting) => {
                        let start = active_index.get(next_callee).copied().unwrap_or(0);
                        let mut cycle_path = active_path[start..].to_vec();
                        cycle_path.push(next_callee.clone());
                        if reported_cycles.insert(cycle_path.clone()) {
                            let formatted = cycle_path.join(" -> ");
                            diagnostics.push(ElfStackDiagnostic {
                                code: ERR_ELF_STACK_CYCLE.to_string(),
                                symbol: next_callee.clone(),
                                observed_bytes: 0,
                                ceiling_bytes,
                                call_path: cycle_path,
                                message: format!(
                                    "recursion cycle detected in Zone A .stack_sizes call graph: {formatted}"
                                ),
                            });
                        }
                        root_failed = true;
                    }
                    Some(VisitColor::Done) => {}
                    None => {
                        stack.push((next_callee.clone(), 0));
                    }
                }
            } else {
                let own_bytes = entry_map.get(&node).map(|e| e.frame_bytes).unwrap_or(0);
                let mut best_child_bytes = 0usize;
                let mut best_child_path: Vec<String> = Vec::new();
                for callee in callees {
                    if let Some((c_bytes, c_path)) = memo.get(callee) {
                        let is_better = *c_bytes > best_child_bytes
                            || (*c_bytes == best_child_bytes
                                && best_child_path.is_empty()
                                && !c_path.is_empty());
                        if is_better {
                            best_child_bytes = *c_bytes;
                            best_child_path = c_path.clone();
                        }
                    }
                }
                let total_bytes = own_bytes.saturating_add(best_child_bytes);
                let mut path = Vec::with_capacity(1 + best_child_path.len());
                path.push(node.clone());
                path.extend(best_child_path);

                memo.insert(node.clone(), (total_bytes, path));
                colors.insert(node.clone(), VisitColor::Done);
                active_path.pop();
                active_index.remove(&node);
            }
        }

        if !root_failed && let Some((total_bytes, path)) = memo.get(root) {
            per_entrypoint_bytes.insert(root.clone(), *total_bytes);
            if *total_bytes > max_call_chain_bytes {
                max_call_chain_bytes = *total_bytes;
                heaviest_call_path = path.clone();
            }
            if *total_bytes > ceiling_bytes {
                let formatted = path.join(" -> ");
                diagnostics.push(ElfStackDiagnostic {
                        code: ERR_ELF_STACK_EXCEEDED.to_string(),
                        symbol: root.clone(),
                        observed_bytes: *total_bytes,
                        ceiling_bytes,
                        call_path: path.clone(),
                        message: format!(
                            "Zone A worst-case .stack_sizes call chain {total_bytes} bytes exceeds ceiling {ceiling_bytes} bytes along: {formatted}"
                        ),
                    });
            }
        }
    }

    ElfStackVerificationReport {
        verified: diagnostics.is_empty(),
        ceiling_bytes,
        max_single_frame_bytes,
        max_call_chain_bytes,
        heaviest_call_path,
        per_entrypoint_bytes,
        diagnostics,
    }
}

/// Large-struct stack overflow guard plan for a Zone B struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneBBoxingPlan {
    pub struct_name: String,
    pub inline_size_bytes: usize,
    pub threshold_bytes: usize,
    pub promote_to_box: bool,
    pub resulting_stack_bytes: usize,
    pub stack_bytes_saved: usize,
    pub recommended_rust_type: String,
}

/// Promotes oversized Zone B structs (`optimized_size > threshold_bytes`,
/// default [`ZONE_B_BOX_THRESHOLD_BYTES`]) to `Box<T>` to prevent stack-frame
/// overflow while keeping small value structs inline on the stack.
#[must_use]
pub fn plan_zone_b_struct_boxing(
    layouts: &[StructLayoutPlan],
    threshold_bytes: usize,
) -> Vec<ZoneBBoxingPlan> {
    let mut plans = Vec::with_capacity(layouts.len());
    for layout in layouts {
        let inline_size = layout.optimized_size;
        let promote_to_box = inline_size > threshold_bytes && inline_size > POINTER_SIZE_BYTES;
        let (resulting_stack_bytes, stack_bytes_saved, recommended_rust_type) = if promote_to_box {
            (
                POINTER_SIZE_BYTES,
                inline_size.saturating_sub(POINTER_SIZE_BYTES),
                format!("Box<{}>", layout.struct_name),
            )
        } else {
            (inline_size, 0, layout.struct_name.clone())
        };
        plans.push(ZoneBBoxingPlan {
            struct_name: layout.struct_name.clone(),
            inline_size_bytes: inline_size,
            threshold_bytes,
            promote_to_box,
            resulting_stack_bytes,
            stack_bytes_saved,
            recommended_rust_type,
        });
    }
    plans
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_field(name: &str, ty: &str, size: usize, align: usize, is_copy: bool) -> FieldLayout {
        FieldLayout {
            name: name.to_string(),
            type_name: ty.to_string(),
            size,
            align,
            offset: 0,
            is_copy,
        }
    }

    fn make_struct_plan(name: &str, fields: Vec<FieldLayout>) -> StructLayoutPlan {
        let (packed, struct_align, optimized_size) = pack_fields_deterministic(&fields);
        let all_copy = packed.iter().all(|f| f.is_copy);
        StructLayoutPlan {
            struct_name: name.to_string(),
            original_fields: fields,
            optimized_fields: packed,
            struct_align,
            original_size: optimized_size,
            optimized_size,
            padding_bytes_saved: 0,
            all_fields_copy: all_copy,
            derive_copy: all_copy && optimized_size <= 24,
            recommended_derive_attr: if all_copy && optimized_size <= 24 {
                "#[derive(Debug, Clone, Copy, PartialEq, Eq)]".to_string()
            } else {
                "#[derive(Debug, Clone, PartialEq, Eq)]".to_string()
            },
        }
    }

    #[test]
    fn test_dim15_cache_padded_alignment_is_128_bytes() {
        assert_eq!(std::mem::align_of::<CachePadded<u64>>(), 128);
        assert_eq!(std::mem::size_of::<CachePadded<u64>>(), 128);
        let mut padded = CachePadded::new(42u64);
        assert_eq!(*padded.get(), 42);
        *padded.get_mut() = 99;
        assert_eq!(padded.into_inner(), 99);
    }

    #[test]
    fn test_dim15_contended_atomic_and_hot_cold_splitting() {
        let layout = make_struct_plan(
            "OrderBookShard",
            vec![
                make_field("best_bid", "i64", 8, 8, true),
                make_field("best_ask", "i64", 8, 8, true),
                make_field("tx_counter", "AtomicU64", 8, 8, false),
                make_field("audit_blob", "[u8; 128]", 128, 1, true),
                make_field("debug_label", "String", 24, 8, false),
            ],
        );

        let mut profiles = BTreeMap::new();
        profiles.insert(
            "best_bid".to_string(),
            FieldAccessProfile {
                temperature: FieldTemperature::Hot,
                is_atomic: false,
                is_contended: false,
                reads_per_k_ops: 980,
                writes_per_k_ops: 400,
            },
        );
        profiles.insert(
            "best_ask".to_string(),
            FieldAccessProfile {
                temperature: FieldTemperature::Hot,
                is_atomic: false,
                is_contended: false,
                reads_per_k_ops: 980,
                writes_per_k_ops: 400,
            },
        );
        profiles.insert(
            "tx_counter".to_string(),
            FieldAccessProfile {
                temperature: FieldTemperature::Hot,
                is_atomic: true,
                is_contended: true,
                reads_per_k_ops: 1000,
                writes_per_k_ops: 1000,
            },
        );
        profiles.insert(
            "audit_blob".to_string(),
            FieldAccessProfile {
                temperature: FieldTemperature::Cold,
                is_atomic: false,
                is_contended: false,
                reads_per_k_ops: 1,
                writes_per_k_ops: 1,
            },
        );
        profiles.insert(
            "debug_label".to_string(),
            FieldAccessProfile {
                temperature: FieldTemperature::Cold,
                is_atomic: false,
                is_contended: false,
                reads_per_k_ops: 0,
                writes_per_k_ops: 1,
            },
        );

        let plan = plan_cache_line_isolation(&layout, &profiles);
        assert!(plan.false_sharing_risk_eliminated);
        assert!(plan.padded_atomic_fields.contains("tx_counter"));
        assert_eq!(plan.hot_struct_align, 128);
        assert!(plan.cold_split_applied);
        assert_eq!(plan.cold_struct_name.as_deref(), Some("OrderBookShardCold"));
        assert_eq!(plan.cold_fields.len(), 2);
        assert!(plan.cold_struct_size >= 152);
    }

    #[test]
    fn test_dim16_soa_auto_layout_triggers_on_sparse_projection() {
        let layout = make_struct_plan(
            "Particle",
            vec![
                make_field("pos_x", "i64", 8, 8, true),
                make_field("pos_y", "i64", 8, 8, true),
                make_field("metadata", "[u8; 96]", 96, 1, true),
                make_field("label", "String", 24, 8, false),
            ],
        );

        let mut projected = BTreeSet::new();
        projected.insert("pos_x".to_string());
        projected.insert("pos_y".to_string());

        let profile = LoopProjectionProfile::with_defaults(
            "integrate_pos",
            "particles",
            projected,
            4096,
            100_000,
            false,
        );

        let plan = plan_soa_auto_layout(&layout, &profile);
        assert_eq!(plan.decision, SoaDecision::LowerToSoa);
        assert_eq!(plan.projected_bytes, 16);
        assert!(plan.projected_ratio_bps <= DEFAULT_SOA_PROJECTED_RATIO_MAX_BPS);
        assert!(plan.bandwidth_saved_bps >= 8_000);
        assert_eq!(plan.simd_vectorizable_columns, 2);
        assert_eq!(plan.columns.len(), 4);
    }

    #[test]
    fn test_dim16_soa_keeps_aos_when_escaping_or_dense() {
        let layout = make_struct_plan(
            "CompactPair",
            vec![
                make_field("a", "i64", 8, 8, true),
                make_field("b", "i64", 8, 8, true),
            ],
        );

        let mut projected = BTreeSet::new();
        projected.insert("a".to_string());
        projected.insert("b".to_string());

        let dense_profile = LoopProjectionProfile::with_defaults(
            "sum_all",
            "pairs",
            projected.clone(),
            1024,
            50_000,
            false,
        );
        let dense_plan = plan_soa_auto_layout(&layout, &dense_profile);
        assert_eq!(dense_plan.decision, SoaDecision::KeepAos);
        assert_eq!(dense_plan.bandwidth_saved_bps, 0);

        let escaping_profile = LoopProjectionProfile::with_defaults(
            "ffi_scan", "pairs", projected, 1024, 50_000, true,
        );
        let escaping_plan = plan_soa_auto_layout(&layout, &escaping_profile);
        assert_eq!(escaping_plan.decision, SoaDecision::KeepAos);
    }

    #[test]
    fn test_dim17_dma_linear_ownership_happy_path() {
        let ops = vec![
            DmaOp::Allocate {
                buf_id: "rx_0".to_string(),
                byte_len: 4096,
            },
            DmaOp::UserWrite {
                buf_id: "rx_0".to_string(),
            },
            DmaOp::Submit {
                buf_id: "rx_0".to_string(),
                op_id: 7,
            },
            DmaOp::Complete {
                buf_id: "rx_0".to_string(),
                op_id: 7,
            },
            DmaOp::UserRead {
                buf_id: "rx_0".to_string(),
            },
            DmaOp::Release {
                buf_id: "rx_0".to_string(),
            },
        ];

        let report = verify_dma_linear_ownership(&ops);
        assert!(report.verified);
        assert_eq!(report.total_submits, 1);
        assert_eq!(report.total_completions, 1);
        assert_eq!(
            report.final_states.get("rx_0"),
            Some(&DmaBufferState::Released)
        );
    }

    #[test]
    fn test_dim17_dma_prevents_cancel_uaf_and_leaked_inflight() {
        let ops = vec![
            DmaOp::Allocate {
                buf_id: "tx_1".to_string(),
                byte_len: 8192,
            },
            DmaOp::Submit {
                buf_id: "tx_1".to_string(),
                op_id: 11,
            },
            DmaOp::Cancel {
                buf_id: "tx_1".to_string(),
                op_id: 11,
            },
            // Illegal cancel-UAF: buffer is still owned by the kernel until Complete arrives.
            DmaOp::UserRead {
                buf_id: "tx_1".to_string(),
            },
            DmaOp::Release {
                buf_id: "tx_1".to_string(),
            },
        ];

        let report = verify_dma_linear_ownership(&ops);
        assert!(!report.verified);
        assert_eq!(report.total_cancellations, 1);
        assert_eq!(report.diagnostics.len(), 3);
        assert_eq!(report.diagnostics[0].code, ERR_DMA_USE_AFTER_SUBMIT);
        assert_eq!(report.diagnostics[1].code, ERR_DMA_USE_AFTER_SUBMIT);
        assert_eq!(report.diagnostics[2].code, ERR_DMA_LEAKED_INFLIGHT);
    }

    #[test]
    fn test_dim18_elf_stack_sizes_parser_and_zone_a_ceiling_verifier() {
        // Encode two 64-bit .stack_sizes entries:
        // 0x1000 -> frame 4096 (ULEB128: 0x80 0x20)
        // 0x2000 -> frame 13000 (ULEB128: 0xC8 0x65)
        let mut raw = Vec::new();
        raw.extend_from_slice(&0x1000u64.to_le_bytes());
        raw.extend_from_slice(&[0x80, 0x20]);
        raw.extend_from_slice(&0x2000u64.to_le_bytes());
        raw.extend_from_slice(&[0xC8, 0x65]);

        let mut symtab = BTreeMap::new();
        symtab.insert(0x1000u64, "core_step".to_string());
        symtab.insert(0x2000u64, "core_helper".to_string());

        let parsed = parse_elf_stack_sizes_section(&raw, 8, &symtab, StackZone::ZoneA)
            .expect("valid .stack_sizes binary should decode");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].frame_bytes, 4096);
        assert_eq!(parsed[1].frame_bytes, 13000);

        let mut call_graph = BTreeMap::new();
        call_graph.insert("core_step".to_string(), vec!["core_helper".to_string()]);
        call_graph.insert("core_helper".to_string(), Vec::new());

        let report = verify_elf_stack_sizes(
            &parsed,
            &call_graph,
            &["core_step".to_string()],
            ZONE_A_STACK_CEILING_BYTES,
        );
        assert!(!report.verified);
        assert_eq!(report.max_call_chain_bytes, 17_096);
        assert_eq!(
            report.heaviest_call_path,
            vec!["core_step".to_string(), "core_helper".to_string()]
        );
        assert_eq!(report.diagnostics[0].code, ERR_ELF_STACK_EXCEEDED);
    }

    #[test]
    fn test_dim18_zone_b_large_struct_boxing_guard() {
        let small = make_struct_plan("SmallHeader", vec![make_field("id", "u64", 8, 8, true)]);
        let huge = make_struct_plan(
            "HugeSnapshot",
            vec![make_field("payload", "[u8; 4096]", 4096, 8, true)],
        );

        let plans = plan_zone_b_struct_boxing(&[small, huge], ZONE_B_BOX_THRESHOLD_BYTES);
        assert_eq!(plans.len(), 2);
        assert!(!plans[0].promote_to_box);
        assert_eq!(plans[0].recommended_rust_type, "SmallHeader");
        assert!(plans[1].promote_to_box);
        assert_eq!(plans[1].resulting_stack_bytes, POINTER_SIZE_BYTES);
        assert_eq!(plans[1].stack_bytes_saved, 4088);
        assert_eq!(plans[1].recommended_rust_type, "Box<HugeSnapshot>");
    }
}
