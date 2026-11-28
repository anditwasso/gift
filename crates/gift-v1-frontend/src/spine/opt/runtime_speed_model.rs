// SPDX-License-Identifier: MPL-2.0
// @spec(PARETO-RUNTIME-SPEED-MODEL)
#![forbid(unsafe_code)]

//! Quantitative Runtime Speed Cost Model & Multi-Objective Pareto Evaluator
//! (`p1_runtime_speed_model`).
//!
//! Makes actual runtime execution speed a first-class, quantitative, deterministic
//! Pareto metric inside the Gift compiler pipeline. Operates exclusively with
//! exact integer arithmetic (`u64` / `i64` / `u128` / `i128` in basis points where
//! `10_000 bps = 100%`) and ordered collections (`BTreeMap`, `BTreeSet`, `Vec`).
//!
//! Responsibilities:
//!
//!   **`SpeedCostVector`**: 6-dimensional exact `u64` runtime cost model
//!    (lower is better) tracking `estimated_cycles`, `heap_allocations`,
//!    `dynamic_dispatches`, `branch_mispredict_risk`, `l1d_cache_lines`, and
//!    `stack_frame_bytes`.
//!
//!   **`ParetoObjectiveVector`**: 4-dimensional multi-objective quality vector
//!    (higher is better, `0..=10_000` bps) unifying `speed_score_bps`,
//!    `safety_score_bps`, `determinism_score_bps`, and `ejectability_score_bps`.
//!
//!   **`estimate_rust0_speed_cost`**: deterministic static analyzer over emitted
//!    Rust-0 source code scoring `wrapping_*` vs `checked_*`, `.clone()`,
//!    `Vec::new` / `Box::new` heap allocations, `dyn ` trait objects,
//!    `match` / `if` branch sites, `chunks_exact` vectorized slices,
//!    explicitly opted-in multi-core/PGO `#[repr(align(128))]` / `#[repr(C, align(64))]` cache-line alignment,
//!    and `const fn` compile-time evaluability.
//!
//!   **`pareto_dominates` & `compare_baseline_vs_optimized_speed`**: strict
//!    multi-objective Pareto dominance predicate, exact integer `speedup_bps`
//!    computation, zero-regression verification, and multi-candidate Pareto
//!    frontier extraction.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// Exact basis-point scale (`10_000` bps = 100%).
pub const BPS_SCALE_U64: u64 = 10_000;

/// Basis-point scale as `i128` for overflow-safe signed delta and speedup math.
const BPS_SCALE_I128: i128 = 10_000;

/// Standard L1 data cache line size in bytes on x86_64 / ARM64 targets.
pub const L1D_CACHE_LINE_BYTES: u64 = 64;

/// Stack slot alignment granularity in bytes.
pub const STACK_SLOT_BYTES: u64 = 8;

/// Baseline function call prologue/epilogue stack frame overhead in bytes.
pub const STACK_FRAME_OVERHEAD_BYTES: u64 = 16;

/// Estimated cycle cost per non-const function definition boundary.
pub const CYCLES_BASE_FN: u64 = 4;

/// Estimated cycle cost per branchless `wrapping_*` ALU operation.
pub const CYCLES_WRAPPING_OP: u64 = 1;

/// Estimated cycle cost per overflow-checking `checked_*` operation.
pub const CYCLES_CHECKED_OP: u64 = 4;

/// Estimated cycle cost per `.clone()` invocation.
pub const CYCLES_CLONE_CALL: u64 = 24;

/// Estimated amortized cycle cost per heap allocation (`Vec::new`, `Box::new`, etc.).
pub const CYCLES_HEAP_ALLOC: u64 = 80;

/// Estimated cycle cost per `dyn ` trait-object dynamic dispatch site.
pub const CYCLES_DYN_DISPATCH: u64 = 18;

/// Estimated cycle cost per `match` / `if` conditional branch site.
pub const CYCLES_BRANCH_SITE: u64 = 3;

/// Estimated cycle saving per `chunks_exact` / `chunks_exact_mut` vectorizable loop.
pub const CYCLES_CHUNKS_EXACT_SAVING: u64 = 6;

/// Estimated cycle saving per explicitly opted-in multi-core/PGO cache-line
/// alignment attribute (`#[repr(align(128))]`, opted-in `#[repr(C, align(64))]`).
/// Blind `align(64)` on single-writer structs receives zero saving.
pub const CYCLES_ALIGNED_REPR_SAVING: u64 = 8;

/// Estimated cycle saving per `const fn` compile-time evaluable function.
pub const CYCLES_CONST_FN_SAVING: u64 = 4;

/// Estimated cycle saving per `#[inline]` / `#[inline(always)]` hint.
pub const CYCLES_INLINE_HINT_SAVING: u64 = 2;

/// Branch misprediction risk points per `checked_*` overflow branch.
pub const BRANCH_RISK_CHECKED_OP: u64 = 2;

/// Branch misprediction risk points per `match` / `if` branch site.
pub const BRANCH_RISK_BRANCH_SITE: u64 = 5;

/// Branch misprediction risk points per `dyn ` indirect call target.
pub const BRANCH_RISK_DYN_DISPATCH: u64 = 12;

/// Branch misprediction risk reduction per `chunks_exact` bounds-free slice loop.
pub const BRANCH_RISK_CHUNKS_EXACT_SAVING: u64 = 3;

/// Branch misprediction risk reduction per `#[cold]` hint sinking error paths.
pub const BRANCH_RISK_COLD_HINT_SAVING: u64 = 2;

/// Composite cost multiplier for each heap allocation.
pub const COMPOSITE_WEIGHT_HEAP_ALLOC: u64 = 50;

/// Composite cost multiplier for each dynamic dispatch site.
pub const COMPOSITE_WEIGHT_DYN_DISPATCH: u64 = 20;

/// Composite cost multiplier for each branch misprediction risk unit.
pub const COMPOSITE_WEIGHT_BRANCH_RISK: u64 = 4;

/// Composite cost multiplier for each L1d cache line touched.
pub const COMPOSITE_WEIGHT_L1D_CACHE_LINE: u64 = 6;

/// Composite cost multiplier for each 8-byte stack slot.
pub const COMPOSITE_WEIGHT_STACK_SLOT: u64 = 1;

/// Half-saturation constant for mapping `SpeedCostVector::composite_cost()`
/// onto `speed_score_bps` (`0..=10_000` bps). At `composite_cost == 500`,
/// `speed_score_bps == 5_000`.
pub const SPEED_SCORE_HALF_SATURATION: u64 = 500;

/// Exact 6-dimensional runtime execution cost vector (all `u64`, lower is better).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SpeedCostVector {
    /// Estimated execution cycles for the lowered Rust-0 unit.
    pub estimated_cycles: u64,
    /// Static count of heap-allocating operations (`Vec::new`, `Box::new`, `.clone()`, etc.).
    pub heap_allocations: u64,
    /// Static count of dynamic dispatch sites (`dyn ` trait objects).
    pub dynamic_dispatches: u64,
    /// Static branch misprediction risk score (conditional + overflow + indirect branches).
    pub branch_mispredict_risk: u64,
    /// Estimated L1 data cache lines touched (64-byte granularity + alignment penalties).
    pub l1d_cache_lines: u64,
    /// Estimated stack frame footprint in bytes (8-byte aligned).
    pub stack_frame_bytes: u64,
}

impl SpeedCostVector {
    /// Returns an all-zero cost vector (ideal lower bound).
    pub const fn zero() -> Self {
        Self {
            estimated_cycles: 0,
            heap_allocations: 0,
            dynamic_dispatches: 0,
            branch_mispredict_risk: 0,
            l1d_cache_lines: 0,
            stack_frame_bytes: 0,
        }
    }

    /// Computes a strictly monotonic, overflow-safe scalar composite cost
    /// combining all six dimensions for exact integer speedup computation.
    pub const fn composite_cost(&self) -> u64 {
        let stack_slots = self.stack_frame_bytes.div_ceil(STACK_SLOT_BYTES);
        self.estimated_cycles
            .saturating_add(
                self.heap_allocations
                    .saturating_mul(COMPOSITE_WEIGHT_HEAP_ALLOC),
            )
            .saturating_add(
                self.dynamic_dispatches
                    .saturating_mul(COMPOSITE_WEIGHT_DYN_DISPATCH),
            )
            .saturating_add(
                self.branch_mispredict_risk
                    .saturating_mul(COMPOSITE_WEIGHT_BRANCH_RISK),
            )
            .saturating_add(
                self.l1d_cache_lines
                    .saturating_mul(COMPOSITE_WEIGHT_L1D_CACHE_LINE),
            )
            .saturating_add(stack_slots.saturating_mul(COMPOSITE_WEIGHT_STACK_SLOT))
    }

    /// Component-wise saturating sum of two cost vectors.
    pub const fn saturating_add(&self, other: &Self) -> Self {
        Self {
            estimated_cycles: self.estimated_cycles.saturating_add(other.estimated_cycles),
            heap_allocations: self.heap_allocations.saturating_add(other.heap_allocations),
            dynamic_dispatches: self
                .dynamic_dispatches
                .saturating_add(other.dynamic_dispatches),
            branch_mispredict_risk: self
                .branch_mispredict_risk
                .saturating_add(other.branch_mispredict_risk),
            l1d_cache_lines: self.l1d_cache_lines.saturating_add(other.l1d_cache_lines),
            stack_frame_bytes: self
                .stack_frame_bytes
                .saturating_add(other.stack_frame_bytes),
        }
    }

    /// Returns `true` iff `self` is no worse than `other` on every cost axis
    /// (lower is better).
    pub const fn weakly_dominates(&self, other: &Self) -> bool {
        self.estimated_cycles <= other.estimated_cycles
            && self.heap_allocations <= other.heap_allocations
            && self.dynamic_dispatches <= other.dynamic_dispatches
            && self.branch_mispredict_risk <= other.branch_mispredict_risk
            && self.l1d_cache_lines <= other.l1d_cache_lines
            && self.stack_frame_bytes <= other.stack_frame_bytes
    }

    /// Returns `true` iff `self` strictly Pareto-dominates `other` on cost
    /// (`<=` on all 6 axes and `<` on at least one).
    pub const fn dominates(&self, other: &Self) -> bool {
        self.weakly_dominates(other)
            && (self.estimated_cycles < other.estimated_cycles
                || self.heap_allocations < other.heap_allocations
                || self.dynamic_dispatches < other.dynamic_dispatches
                || self.branch_mispredict_risk < other.branch_mispredict_risk
                || self.l1d_cache_lines < other.l1d_cache_lines
                || self.stack_frame_bytes < other.stack_frame_bytes)
    }
}

/// 4-dimensional multi-objective Pareto vector combining runtime speed,
/// memory/type safety, execution determinism, and clean Rust-0 ejectability.
///
/// Every axis is scored in exact basis points (`0..=10_000`, higher is better).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ParetoObjectiveVector {
    /// Runtime execution speed score in basis points (`0..=10_000`).
    pub speed_score_bps: u64,
    /// Memory and panic-freedom safety score in basis points (`0..=10_000`).
    pub safety_score_bps: u64,
    /// Bit-exact cross-run determinism score in basis points (`0..=10_000`).
    pub determinism_score_bps: u64,
    /// Human-readable, idiomatic Rust-0 ejectability score in basis points (`0..=10_000`).
    pub ejectability_score_bps: u64,
}

impl ParetoObjectiveVector {
    /// Constructs a `ParetoObjectiveVector`, clamping every axis to `0..=10_000` bps.
    pub const fn new(
        speed_score_bps: u64,
        safety_score_bps: u64,
        determinism_score_bps: u64,
        ejectability_score_bps: u64,
    ) -> Self {
        Self {
            speed_score_bps: clamp_bps(speed_score_bps),
            safety_score_bps: clamp_bps(safety_score_bps),
            determinism_score_bps: clamp_bps(determinism_score_bps),
            ejectability_score_bps: clamp_bps(ejectability_score_bps),
        }
    }

    /// Returns `true` iff all four objective scores are within `0..=10_000` bps.
    pub const fn is_valid(&self) -> bool {
        self.speed_score_bps <= BPS_SCALE_U64
            && self.safety_score_bps <= BPS_SCALE_U64
            && self.determinism_score_bps <= BPS_SCALE_U64
            && self.ejectability_score_bps <= BPS_SCALE_U64
    }

    /// Returns the minimum (bottleneck) axis score across all four objectives.
    pub const fn min_axis_bps(&self) -> u64 {
        let mut m = self.speed_score_bps;
        if self.safety_score_bps < m {
            m = self.safety_score_bps;
        }
        if self.determinism_score_bps < m {
            m = self.determinism_score_bps;
        }
        if self.ejectability_score_bps < m {
            m = self.ejectability_score_bps;
        }
        m
    }

    /// Returns the exact sum of all four objective scores (`0..=40_000`).
    pub const fn sum_bps(&self) -> u64 {
        self.speed_score_bps
            .saturating_add(self.safety_score_bps)
            .saturating_add(self.determinism_score_bps)
            .saturating_add(self.ejectability_score_bps)
    }

    /// Returns `true` iff `self` is `>=` `other` on every objective axis.
    pub const fn weakly_dominates(&self, other: &Self) -> bool {
        self.speed_score_bps >= other.speed_score_bps
            && self.safety_score_bps >= other.safety_score_bps
            && self.determinism_score_bps >= other.determinism_score_bps
            && self.ejectability_score_bps >= other.ejectability_score_bps
    }
}

/// Detailed static feature counts extracted from emitted Rust-0 source code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rust0SpeedFeatureCounts {
    /// Count of `wrapping_*` arithmetic calls (`wrapping_add`, `wrapping_mul`, etc.).
    pub wrapping_ops: u64,
    /// Count of `checked_*` arithmetic calls (`checked_add`, `checked_mul`, etc.).
    pub checked_ops: u64,
    /// Count of `.clone()` calls.
    pub clone_calls: u64,
    /// Count of explicit heap allocation constructors (`Vec::new`, `Box::new`, etc.).
    pub heap_alloc_calls: u64,
    /// Count of `dyn ` dynamic dispatch trait-object occurrences.
    pub dyn_dispatches: u64,
    /// Count of `match` expressions.
    pub match_exprs: u64,
    /// Count of `if` expressions.
    pub if_exprs: u64,
    /// Count of `chunks_exact` / `chunks_exact_mut` calls.
    pub chunks_exact_calls: u64,
    /// Count of explicitly opted-in multi-core/PGO cache-line alignment attributes
    /// (`#[repr(align(128))]`, opted-in `#[repr(C, align(64))]`). Blind `align(64)` on
    /// single-writer structs is not credited.
    pub aligned_repr_attrs: u64,
    /// Count of `const fn` declarations.
    pub const_fn_decls: u64,
    /// Count of non-const `fn` declarations.
    pub runtime_fn_decls: u64,
    /// Count of `#[inline]` / `#[inline(always)]` attributes.
    pub inline_hints: u64,
    /// Count of `#[cold]` attributes.
    pub cold_hints: u64,
    /// Count of `struct` definitions.
    pub struct_defs: u64,
    /// Count of local `let` bindings.
    pub let_bindings: u64,
    /// Estimated fixed-size local array byte footprint (e.g. `[u64; 16]`).
    pub fixed_array_bytes: u64,
}

/// Overall classification of a baseline vs. optimized Pareto comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParetoVerdict {
    /// Optimized candidate strictly Pareto-dominates baseline on the 4-axis
    /// objective vector with zero regression on any cost or objective axis.
    StrictlyDominates,
    /// Optimized candidate improved at least one speed cost axis without
    /// regressing any cost or objective axis (objective scores tied or better).
    WeaklyImprovedNoRegression,
    /// Baseline and optimized candidates have identical cost and objective vectors.
    Equivalent,
    /// Neither candidate dominates the other: at least one axis improved while
    /// another axis regressed.
    TradeoffNonDominated,
    /// Optimized candidate regressed without any compensating Pareto improvement.
    Regressed,
}

/// Complete deterministic report comparing baseline vs. optimized Rust-0 code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedParetoReport {
    /// Extracted static feature counts for the baseline Rust-0 source.
    pub baseline_features: Rust0SpeedFeatureCounts,
    /// Extracted static feature counts for the optimized Rust-0 source.
    pub optimized_features: Rust0SpeedFeatureCounts,
    /// Estimated runtime speed cost vector for baseline.
    pub baseline_cost: SpeedCostVector,
    /// Estimated runtime speed cost vector for optimized.
    pub optimized_cost: SpeedCostVector,
    /// 4-axis Pareto objective vector for baseline.
    pub baseline_objectives: ParetoObjectiveVector,
    /// 4-axis Pareto objective vector for optimized.
    pub optimized_objectives: ParetoObjectiveVector,
    /// Exact integer composite speedup in basis points
    /// (`(baseline_composite - optimized_composite) * 10_000 / baseline_composite`).
    /// Positive means faster; negative means slower.
    pub speedup_bps: i64,
    /// Exact integer estimated cycle reduction in basis points.
    pub cycle_reduction_bps: i64,
    /// Signed delta in heap allocations (`optimized - baseline`, negative is better).
    pub heap_alloc_delta: i64,
    /// Signed delta in dynamic dispatches (`optimized - baseline`, negative is better).
    pub dynamic_dispatch_delta: i64,
    /// Signed delta in branch misprediction risk (`optimized - baseline`, negative is better).
    pub branch_risk_delta: i64,
    /// Signed delta in L1d cache lines (`optimized - baseline`, negative is better).
    pub l1d_cache_line_delta: i64,
    /// Signed delta in stack frame bytes (`optimized - baseline`, negative is better).
    pub stack_frame_bytes_delta: i64,
    /// `true` iff no dimension of `SpeedCostVector` regressed.
    pub zero_speed_regression: bool,
    /// `true` iff no dimension of `ParetoObjectiveVector` regressed.
    pub zero_objective_regression: bool,
    /// `true` iff `pareto_dominates(&optimized_objectives, &baseline_objectives)`.
    pub pareto_strictly_improved: bool,
    /// High-level Pareto comparison verdict.
    pub verdict: ParetoVerdict,
    /// Names of any cost or objective axes that regressed (empty when zero regression).
    pub regressed_axes: Vec<String>,
    /// Concise deterministic summary string.
    pub summary: String,
}

/// Evaluation record for a named Rust-0 candidate in a multi-candidate Pareto sweep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParetoCandidateEvaluation {
    /// Candidate identifier.
    pub name: String,
    /// Estimated speed cost vector.
    pub cost: SpeedCostVector,
    /// 4-axis Pareto objective vector.
    pub objectives: ParetoObjectiveVector,
    /// Whether this candidate lies on the non-dominated Pareto frontier.
    pub on_pareto_frontier: bool,
    /// Names of candidates that strictly Pareto-dominate this candidate (sorted).
    pub dominated_by: Vec<String>,
}

/// Clamps an unsigned basis-point value to `0..=10_000`.
const fn clamp_bps(val: u64) -> u64 {
    if val > BPS_SCALE_U64 {
        BPS_SCALE_U64
    } else {
        val
    }
}

/// Returns `true` iff `a` strictly Pareto-dominates `b` on the 4-axis
/// multi-objective vector (higher is better): `a >= b` on every axis and
/// `a > b` on at least one axis.
pub const fn pareto_dominates(a: &ParetoObjectiveVector, b: &ParetoObjectiveVector) -> bool {
    a.weakly_dominates(b)
        && (a.speed_score_bps > b.speed_score_bps
            || a.safety_score_bps > b.safety_score_bps
            || a.determinism_score_bps > b.determinism_score_bps
            || a.ejectability_score_bps > b.ejectability_score_bps)
}

/// Converts a `SpeedCostVector` monotonically into an exact `speed_score_bps`
/// (`0..=10_000` bps, higher is better) using pure `u128` integer arithmetic.
pub const fn speed_cost_to_score_bps(cost: &SpeedCostVector) -> u64 {
    let composite = cost.composite_cost() as u128;
    let half = SPEED_SCORE_HALF_SATURATION as u128;
    let denom = half.saturating_add(composite);
    if denom == 0 {
        return BPS_SCALE_U64;
    }
    let numerator = (BPS_SCALE_U64 as u128).saturating_mul(half);
    (numerator / denom) as u64
}

/// Extracts deterministic static speed-relevant features from emitted Rust-0 source.
///
/// Comments (`// ...` and nested `/* ... */`) and double-quoted string literals
/// are stripped prior to token and pattern analysis so documentation text never
/// perturbs cost accounting.
pub fn analyze_rust0_speed_features(rust_source: &str) -> Rust0SpeedFeatureCounts {
    let cleaned = strip_comments_and_strings(rust_source);
    let mut counts = Rust0SpeedFeatureCounts {
        aligned_repr_attrs: count_aligned_repr_attrs(rust_source, &cleaned),
        inline_hints: count_attr_prefix(&cleaned, "#[inline"),
        cold_hints: count_attr_exact(&cleaned, "#[cold]"),
        ..Rust0SpeedFeatureCounts::default()
    };

    // Method & constructor call patterns.
    counts.wrapping_ops = count_ident_prefix_calls(&cleaned, "wrapping_");
    counts.checked_ops = count_ident_prefix_calls(&cleaned, "checked_");
    counts.clone_calls = count_method_call(&cleaned, "clone");
    counts.chunks_exact_calls = count_ident_prefix_calls(&cleaned, "chunks_exact");

    // Heap allocation constructors.
    counts.heap_alloc_calls = count_substring(&cleaned, "Vec::new")
        .saturating_add(count_substring(&cleaned, "Vec::with_capacity"))
        .saturating_add(count_substring(&cleaned, "Box::new"))
        .saturating_add(count_substring(&cleaned, "String::new"))
        .saturating_add(count_substring(&cleaned, "String::from"))
        .saturating_add(count_substring(&cleaned, "BTreeMap::new"))
        .saturating_add(count_substring(&cleaned, "BTreeSet::new"))
        .saturating_add(count_substring(&cleaned, "Rc::new"))
        .saturating_add(count_substring(&cleaned, "Arc::new"))
        .saturating_add(count_substring(&cleaned, "vec!["));

    // Token-level structural scan for keywords (`const fn`, `fn`, `dyn`, `match`, `if`, `struct`, `let`).
    let tokens = tokenize_identifiers_and_punct(&cleaned);
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i].as_str();
        match tok {
            "const" => {
                if i + 1 < tokens.len() && tokens[i + 1] == "fn" {
                    counts.const_fn_decls = counts.const_fn_decls.saturating_add(1);
                    i += 2;
                    continue;
                }
            }
            "fn" => {
                counts.runtime_fn_decls = counts.runtime_fn_decls.saturating_add(1);
            }
            "dyn" => {
                counts.dyn_dispatches = counts.dyn_dispatches.saturating_add(1);
            }
            "match" => {
                counts.match_exprs = counts.match_exprs.saturating_add(1);
            }
            "if" => {
                counts.if_exprs = counts.if_exprs.saturating_add(1);
            }
            "struct" => {
                counts.struct_defs = counts.struct_defs.saturating_add(1);
            }
            "let" => {
                counts.let_bindings = counts.let_bindings.saturating_add(1);
            }
            _ => {}
        }
        i += 1;
    }

    counts.fixed_array_bytes = estimate_fixed_array_bytes(&tokens);
    counts
}

/// Maps extracted `Rust0SpeedFeatureCounts` deterministically to a `SpeedCostVector`.
pub const fn cost_from_features(features: &Rust0SpeedFeatureCounts) -> SpeedCostVector {
    let branch_sites = features.match_exprs.saturating_add(features.if_exprs);

    // Total heap allocations: explicit heap constructors + `.clone()` calls.
    let heap_allocations = features
        .heap_alloc_calls
        .saturating_add(features.clone_calls);

    let dynamic_dispatches = features.dyn_dispatches;

    // Branch misprediction risk.
    let raw_branch_risk = branch_sites
        .saturating_mul(BRANCH_RISK_BRANCH_SITE)
        .saturating_add(features.checked_ops.saturating_mul(BRANCH_RISK_CHECKED_OP))
        .saturating_add(dynamic_dispatches.saturating_mul(BRANCH_RISK_DYN_DISPATCH));
    let branch_savings = features
        .chunks_exact_calls
        .saturating_mul(BRANCH_RISK_CHUNKS_EXACT_SAVING)
        .saturating_add(
            features
                .cold_hints
                .saturating_mul(BRANCH_RISK_COLD_HINT_SAVING),
        );
    let branch_mispredict_risk = raw_branch_risk.saturating_sub(branch_savings);

    // Stack frame bytes: runtime fn overhead + local bindings + fixed-size arrays, 8-byte aligned.
    let raw_stack_bytes = features
        .runtime_fn_decls
        .saturating_mul(STACK_FRAME_OVERHEAD_BYTES)
        .saturating_add(features.let_bindings.saturating_mul(STACK_SLOT_BYTES))
        .saturating_add(features.fixed_array_bytes);
    let stack_frame_bytes = align_up_u64(raw_stack_bytes, STACK_SLOT_BYTES);

    // L1d cache lines: stack lines + heap/clone/vtable touches + unaligned struct penalty.
    let stack_lines = stack_frame_bytes.div_ceil(L1D_CACHE_LINE_BYTES);
    let unaligned_structs = features
        .struct_defs
        .saturating_sub(features.aligned_repr_attrs);
    let raw_cache_lines = stack_lines
        .saturating_add(heap_allocations)
        .saturating_add(dynamic_dispatches)
        .saturating_add(unaligned_structs);
    let extra_align_bonus = features
        .aligned_repr_attrs
        .saturating_sub(features.struct_defs);
    let l1d_cache_lines = raw_cache_lines.saturating_sub(extra_align_bonus);

    // Estimated cycles: sum of positive costs minus verified optimization savings.
    let raw_cycles = features
        .runtime_fn_decls
        .saturating_mul(CYCLES_BASE_FN)
        .saturating_add(features.wrapping_ops.saturating_mul(CYCLES_WRAPPING_OP))
        .saturating_add(features.checked_ops.saturating_mul(CYCLES_CHECKED_OP))
        .saturating_add(features.clone_calls.saturating_mul(CYCLES_CLONE_CALL))
        .saturating_add(features.heap_alloc_calls.saturating_mul(CYCLES_HEAP_ALLOC))
        .saturating_add(dynamic_dispatches.saturating_mul(CYCLES_DYN_DISPATCH))
        .saturating_add(branch_sites.saturating_mul(CYCLES_BRANCH_SITE));

    let cycle_savings = features
        .chunks_exact_calls
        .saturating_mul(CYCLES_CHUNKS_EXACT_SAVING)
        .saturating_add(
            features
                .aligned_repr_attrs
                .saturating_mul(CYCLES_ALIGNED_REPR_SAVING),
        )
        .saturating_add(
            features
                .const_fn_decls
                .saturating_mul(CYCLES_CONST_FN_SAVING),
        )
        .saturating_add(
            features
                .inline_hints
                .saturating_mul(CYCLES_INLINE_HINT_SAVING),
        );

    // Preserve a non-zero cycle floor of 1 whenever any executable code exists.
    let has_code = features.runtime_fn_decls > 0
        || features.const_fn_decls > 0
        || features.wrapping_ops > 0
        || features.checked_ops > 0
        || branch_sites > 0
        || heap_allocations > 0
        || dynamic_dispatches > 0;
    let reduced_cycles = raw_cycles.saturating_sub(cycle_savings);
    let estimated_cycles = if has_code && reduced_cycles == 0 {
        1
    } else {
        reduced_cycles
    };

    SpeedCostVector {
        estimated_cycles,
        heap_allocations,
        dynamic_dispatches,
        branch_mispredict_risk,
        l1d_cache_lines,
        stack_frame_bytes,
    }
}

/// Deterministically estimates the 6-dimensional `SpeedCostVector` of emitted
/// Rust-0 source code.
pub fn estimate_rust0_speed_cost(rust_source: &str) -> SpeedCostVector {
    let features = analyze_rust0_speed_features(rust_source);
    cost_from_features(&features)
}

/// Computes the 4-axis `ParetoObjectiveVector` (`speed`, `safety`, `determinism`,
/// `ejectability`) for an emitted Rust-0 source unit and its `SpeedCostVector`.
pub fn score_rust0_objectives(rust_source: &str, cost: &SpeedCostVector) -> ParetoObjectiveVector {
    let cleaned = strip_comments_and_strings(rust_source);
    let speed_score_bps = speed_cost_to_score_bps(cost);

    // Safety score: starts at 10_000 bps; penalizes unsafe blocks/fns, panicking unwraps,
    // explicit panics, transmute, and raw pointers. Never penalizes `#![forbid(unsafe_code)]`.
    let unsafe_tokens = count_unsafe_keyword_excluding_forbid(&cleaned);
    let unwrap_calls = count_method_call(&cleaned, "unwrap");
    let expect_calls = count_method_call(&cleaned, "expect");
    let panic_macros = count_substring(&cleaned, concat!("panic", "!("));
    let transmute_calls = count_substring(&cleaned, "transmute");
    let raw_ptrs =
        count_substring(&cleaned, "*mut ").saturating_add(count_substring(&cleaned, "*const "));
    let safety_penalty = unsafe_tokens
        .saturating_mul(2_500)
        .saturating_add(unwrap_calls.saturating_mul(400))
        .saturating_add(expect_calls.saturating_mul(300))
        .saturating_add(panic_macros.saturating_mul(500))
        .saturating_add(transmute_calls.saturating_mul(2_500))
        .saturating_add(raw_ptrs.saturating_mul(1_200));
    let safety_score_bps = BPS_SCALE_U64.saturating_sub(safety_penalty);

    // Determinism score: starts at 10_000 bps; penalizes nondeterministic hashers,
    // wall-clock reads, RNGs, and non-deterministic concurrency primitives.
    let nondet_hash = count_substring(&cleaned, "RandomState")
        .saturating_add(count_substring(&cleaned, "BuildHasher"));
    let nondet_time = count_substring(&cleaned, "SystemTime")
        .saturating_add(count_substring(&cleaned, "Instant::now"));
    let nondet_rng =
        count_substring(&cleaned, "thread_rng").saturating_add(count_substring(&cleaned, "rand::"));
    let nondet_penalty = nondet_hash
        .saturating_mul(2_000)
        .saturating_add(nondet_time.saturating_mul(1_500))
        .saturating_add(nondet_rng.saturating_mul(2_000));
    let determinism_score_bps = BPS_SCALE_U64.saturating_sub(nondet_penalty);

    // Ejectability (readability & idiomatic standalone Rust) score:
    // starts at 10_000 bps; penalizes opaque macros, mangled internal symbols,
    // overly long lines (> 120 chars), and excessive dynamic dispatch indirection.
    let macro_rules_count = count_substring(&cleaned, "macro_rules!");
    let mangled_symbols = count_substring(&cleaned, "__gift_internal_")
        .saturating_add(count_substring(&cleaned, "__mangled_"));
    let long_lines = rust_source
        .lines()
        .filter(|line| line.chars().count() > 120)
        .count() as u64;
    let eject_penalty = macro_rules_count
        .saturating_mul(800)
        .saturating_add(mangled_symbols.saturating_mul(300))
        .saturating_add(long_lines.saturating_mul(100))
        .saturating_add(cost.dynamic_dispatches.saturating_mul(150));
    let ejectability_score_bps = BPS_SCALE_U64.saturating_sub(eject_penalty);

    ParetoObjectiveVector::new(
        speed_score_bps,
        safety_score_bps,
        determinism_score_bps,
        ejectability_score_bps,
    )
}

/// Compares baseline vs. optimized Rust-0 source code, computing exact integer
/// speedup in basis points (`speedup_bps`), per-axis deltas, Pareto dominance,
/// and zero-regression verification.
pub fn compare_baseline_vs_optimized_speed(
    baseline_rs: &str,
    optimized_rs: &str,
) -> SpeedParetoReport {
    let baseline_features = analyze_rust0_speed_features(baseline_rs);
    let optimized_features = analyze_rust0_speed_features(optimized_rs);
    let baseline_cost = cost_from_features(&baseline_features);
    let optimized_cost = cost_from_features(&optimized_features);
    let baseline_objectives = score_rust0_objectives(baseline_rs, &baseline_cost);
    let optimized_objectives = score_rust0_objectives(optimized_rs, &optimized_cost);

    let baseline_composite = baseline_cost.composite_cost();
    let optimized_composite = optimized_cost.composite_cost();
    let speedup_bps = exact_reduction_bps(baseline_composite, optimized_composite);
    let cycle_reduction_bps = exact_reduction_bps(
        baseline_cost.estimated_cycles,
        optimized_cost.estimated_cycles,
    );

    let heap_alloc_delta = signed_delta_u64(
        optimized_cost.heap_allocations,
        baseline_cost.heap_allocations,
    );
    let dynamic_dispatch_delta = signed_delta_u64(
        optimized_cost.dynamic_dispatches,
        baseline_cost.dynamic_dispatches,
    );
    let branch_risk_delta = signed_delta_u64(
        optimized_cost.branch_mispredict_risk,
        baseline_cost.branch_mispredict_risk,
    );
    let l1d_cache_line_delta = signed_delta_u64(
        optimized_cost.l1d_cache_lines,
        baseline_cost.l1d_cache_lines,
    );
    let stack_frame_bytes_delta = signed_delta_u64(
        optimized_cost.stack_frame_bytes,
        baseline_cost.stack_frame_bytes,
    );

    let mut regressed_axes = Vec::new();
    if optimized_cost.estimated_cycles > baseline_cost.estimated_cycles {
        regressed_axes.push("estimated_cycles".to_string());
    }
    if optimized_cost.heap_allocations > baseline_cost.heap_allocations {
        regressed_axes.push("heap_allocations".to_string());
    }
    if optimized_cost.dynamic_dispatches > baseline_cost.dynamic_dispatches {
        regressed_axes.push("dynamic_dispatches".to_string());
    }
    if optimized_cost.branch_mispredict_risk > baseline_cost.branch_mispredict_risk {
        regressed_axes.push("branch_mispredict_risk".to_string());
    }
    if optimized_cost.l1d_cache_lines > baseline_cost.l1d_cache_lines {
        regressed_axes.push("l1d_cache_lines".to_string());
    }
    if optimized_cost.stack_frame_bytes > baseline_cost.stack_frame_bytes {
        regressed_axes.push("stack_frame_bytes".to_string());
    }
    if optimized_objectives.speed_score_bps < baseline_objectives.speed_score_bps {
        regressed_axes.push("speed_score_bps".to_string());
    }
    if optimized_objectives.safety_score_bps < baseline_objectives.safety_score_bps {
        regressed_axes.push("safety_score_bps".to_string());
    }
    if optimized_objectives.determinism_score_bps < baseline_objectives.determinism_score_bps {
        regressed_axes.push("determinism_score_bps".to_string());
    }
    if optimized_objectives.ejectability_score_bps < baseline_objectives.ejectability_score_bps {
        regressed_axes.push("ejectability_score_bps".to_string());
    }

    let zero_speed_regression = optimized_cost.weakly_dominates(&baseline_cost);
    let zero_objective_regression = optimized_objectives.weakly_dominates(&baseline_objectives);
    let pareto_strictly_improved = pareto_dominates(&optimized_objectives, &baseline_objectives);
    let baseline_dominates_opt = pareto_dominates(&baseline_objectives, &optimized_objectives);

    let verdict = if pareto_strictly_improved && zero_speed_regression {
        ParetoVerdict::StrictlyDominates
    } else if zero_speed_regression && zero_objective_regression {
        if optimized_cost.dominates(&baseline_cost) {
            ParetoVerdict::WeaklyImprovedNoRegression
        } else {
            ParetoVerdict::Equivalent
        }
    } else if baseline_dominates_opt
        || (baseline_cost.dominates(&optimized_cost) && !pareto_strictly_improved)
    {
        ParetoVerdict::Regressed
    } else {
        ParetoVerdict::TradeoffNonDominated
    };

    let mut summary = String::new();
    let _ = write!(
        summary,
        "verdict={:?} speedup_bps={} cycle_reduction_bps={} zero_speed_regression={} zero_objective_regression={} pareto_strictly_improved={}",
        verdict,
        speedup_bps,
        cycle_reduction_bps,
        zero_speed_regression,
        zero_objective_regression,
        pareto_strictly_improved
    );

    SpeedParetoReport {
        baseline_features,
        optimized_features,
        baseline_cost,
        optimized_cost,
        baseline_objectives,
        optimized_objectives,
        speedup_bps,
        cycle_reduction_bps,
        heap_alloc_delta,
        dynamic_dispatch_delta,
        branch_risk_delta,
        l1d_cache_line_delta,
        stack_frame_bytes_delta,
        zero_speed_regression,
        zero_objective_regression,
        pareto_strictly_improved,
        verdict,
        regressed_axes,
        summary,
    }
}

/// Extracts the deterministic sorted list of non-dominated candidate names on
/// the 4-axis Pareto frontier.
pub fn pareto_frontier(candidates: &[(String, ParetoObjectiveVector)]) -> Vec<String> {
    let mut frontier = BTreeSet::new();
    let mut idx = 0;
    while idx < candidates.len() {
        let (ref name_a, ref vec_a) = candidates[idx];
        let mut dominated = false;
        let mut other_idx = 0;
        while other_idx < candidates.len() {
            if other_idx != idx {
                let (_, ref vec_b) = candidates[other_idx];
                if pareto_dominates(vec_b, vec_a) {
                    dominated = true;
                    break;
                }
            }
            other_idx += 1;
        }
        if !dominated {
            frontier.insert(name_a.clone());
        }
        idx += 1;
    }
    frontier.into_iter().collect()
}

/// Evaluates a map of named Rust-0 candidate emissions, computing each candidate's
/// `SpeedCostVector`, `ParetoObjectiveVector`, and Pareto frontier membership.
pub fn rank_candidates_pareto(
    candidates: &BTreeMap<String, String>,
) -> BTreeMap<String, ParetoCandidateEvaluation> {
    let mut scored: Vec<(String, SpeedCostVector, ParetoObjectiveVector)> =
        Vec::with_capacity(candidates.len());
    for (name, src) in candidates {
        let cost = estimate_rust0_speed_cost(src);
        let objectives = score_rust0_objectives(src, &cost);
        scored.push((name.clone(), cost, objectives));
    }

    let mut out = BTreeMap::new();
    let mut i = 0;
    while i < scored.len() {
        let (ref name_a, cost_a, obj_a) = scored[i];
        let mut dominated_by = Vec::new();
        let mut j = 0;
        while j < scored.len() {
            if i != j {
                let (ref name_b, _, obj_b) = scored[j];
                if pareto_dominates(&obj_b, &obj_a) {
                    dominated_by.push(name_b.clone());
                }
            }
            j += 1;
        }
        dominated_by.sort();
        let on_pareto_frontier = dominated_by.is_empty();
        out.insert(
            name_a.clone(),
            ParetoCandidateEvaluation {
                name: name_a.clone(),
                cost: cost_a,
                objectives: obj_a,
                on_pareto_frontier,
                dominated_by,
            },
        );
        i += 1;
    }
    out
}

/// Computes exact integer reduction in basis points:
/// `(baseline - optimized) * 10_000 / baseline`, rounded toward zero.
const fn exact_reduction_bps(baseline: u64, optimized: u64) -> i64 {
    if baseline == 0 {
        if optimized == 0 {
            return 0;
        }
        return -(BPS_SCALE_U64 as i64);
    }
    let diff = (baseline as i128) - (optimized as i128);
    let scaled = diff.saturating_mul(BPS_SCALE_I128);
    let q = scaled / (baseline as i128);
    if q > i64::MAX as i128 {
        i64::MAX
    } else if q < i64::MIN as i128 {
        i64::MIN
    } else {
        q as i64
    }
}

/// Computes `a - b` as a saturating `i64`.
const fn signed_delta_u64(a: u64, b: u64) -> i64 {
    let diff = (a as i128) - (b as i128);
    if diff > i64::MAX as i128 {
        i64::MAX
    } else if diff < i64::MIN as i128 {
        i64::MIN
    } else {
        diff as i64
    }
}

/// Rounds `value` up to the next multiple of `align` (power of two or non-zero).
const fn align_up_u64(value: u64, align: u64) -> u64 {
    if align == 0 || value == 0 {
        return value;
    }
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value.saturating_add(align - rem)
    }
}

/// Strips `//` line comments, nested `/* ... */` block comments, and double-quoted
/// string literals while preserving newlines and Rust lifetimes (`'a`).
fn strip_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    while i < len {
        // Line comment: // ... \n
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            if i < len && bytes[i] == b'\n' {
                out.push('\n');
                i += 1;
            }
            continue;
        }
        // Nested block comment: /* ... */
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let mut depth: u32 = 1;
            i += 2;
            out.push(' ');
            while i < len && depth > 0 {
                if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth = depth.saturating_add(1);
                    i += 2;
                } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth = depth.saturating_sub(1);
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            continue;
        }
        // Double-quoted string literal: "..."
        if bytes[i] == b'"' {
            out.push(' ');
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            continue;
        }
        // Copy UTF-8 character verbatim.
        if let Some(ch) = src[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Returns `true` if `b` is an ASCII Rust identifier character.
const fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Tokenizes cleaned Rust source into identifiers, numbers, and single-byte punctuation.
fn tokenize_identifiers_and_punct(cleaned: &str) -> Vec<String> {
    let bytes = cleaned.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if is_ident_byte(b) {
            let start = i;
            while i < len && is_ident_byte(bytes[i]) {
                i += 1;
            }
            tokens.push(cleaned[start..i].to_string());
            continue;
        }
        if let Some(ch) = cleaned[i..].chars().next() {
            tokens.push(ch.to_string());
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    tokens
}

/// Counts non-overlapping occurrences of `needle` in `haystack`.
fn count_substring(haystack: &str, needle: &str) -> u64 {
    if needle.is_empty() {
        return 0;
    }
    haystack.matches(needle).count() as u64
}

/// Counts identifier calls starting with `prefix` (e.g., `wrapping_`, `checked_`, `chunks_exact`)
/// followed by optional identifier suffix and `(`.
fn count_ident_prefix_calls(cleaned: &str, prefix: &str) -> u64 {
    let bytes = cleaned.as_bytes();
    let prefix_bytes = prefix.as_bytes();
    let len = bytes.len();
    let plen = prefix_bytes.len();
    if plen == 0 || len < plen {
        return 0;
    }
    let mut count: u64 = 0;
    let mut i = 0;
    while i + plen <= len {
        if &bytes[i..i + plen] == prefix_bytes {
            let prev_is_ident = i > 0 && is_ident_byte(bytes[i - 1]);
            if !prev_is_ident {
                let mut end = i + plen;
                while end < len && is_ident_byte(bytes[end]) {
                    end += 1;
                }
                let mut look = end;
                while look < len && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if look < len && bytes[look] == b'(' {
                    count = count.saturating_add(1);
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
    count
}

/// Counts `.method(` invocations (e.g., `.clone()`, panicking unwrap/expect calls).
fn count_method_call(cleaned: &str, method: &str) -> u64 {
    let bytes = cleaned.as_bytes();
    let mbytes = method.as_bytes();
    let len = bytes.len();
    let mlen = mbytes.len();
    if mlen == 0 || len < mlen + 2 {
        return 0;
    }
    let mut count: u64 = 0;
    let mut i = 0;
    while i + 1 + mlen < len {
        if bytes[i] == b'.' && &bytes[i + 1..i + 1 + mlen] == mbytes {
            let after = i + 1 + mlen;
            if after < len && !is_ident_byte(bytes[after]) {
                let mut look = after;
                while look < len && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if look < len && bytes[look] == b'(' {
                    count = count.saturating_add(1);
                    i = look + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    count
}

/// Extracts all `#![...]` / `#[...]` attribute strings with internal whitespace stripped.
fn extract_normalized_attrs(cleaned: &str) -> Vec<String> {
    let bytes = cleaned.as_bytes();
    let len = bytes.len();
    let mut attrs = Vec::new();
    let mut i = 0;

    while i + 1 < len {
        if bytes[i] == b'#' {
            let mut j = i + 1;
            if j < len && bytes[j] == b'!' {
                j += 1;
            }
            if j < len && bytes[j] == b'[' {
                let mut depth: u32 = 1;
                let mut norm = String::new();
                norm.push('#');
                if bytes[i + 1] == b'!' {
                    norm.push('!');
                }
                norm.push('[');
                j += 1;
                while j < len && depth > 0 {
                    let b = bytes[j];
                    if b == b'[' {
                        depth = depth.saturating_add(1);
                    } else if b == b']' {
                        depth = depth.saturating_sub(1);
                    }
                    if !b.is_ascii_whitespace() {
                        norm.push(b as char);
                    }
                    j += 1;
                }
                attrs.push(norm);
                i = j;
                continue;
            }
        }
        i += 1;
    }
    attrs
}

/// Returns `true` iff the source explicitly opts into multi-core contention or
/// PGO cache-line alignment (`@cache-align-opt-in`, `@pgo-cache-align`,
/// `@multi-core-contended`, `CachePadded`, or `Atomic*` types).
fn has_explicit_cache_align_opt_in(raw_source: &str, cleaned: &str) -> bool {
    raw_source.contains("@cache-align-opt-in")
        || raw_source.contains("@pgo-cache-align")
        || raw_source.contains("@multi-core-contended")
        || cleaned.contains("CachePadded")
        || cleaned.contains("Atomic")
}

/// Counts cache-line alignment attributes (`#[repr(align(128))]`,
/// `#[repr(C, align(64))]`, `#[repr(align(64))]`, `#[repr(C, align(128))]`)
/// strictly when gated by explicit multi-core contention or PGO opt-in.
/// Blind `align(64)` on single-writer state structs is never credited.
fn count_aligned_repr_attrs(raw_source: &str, cleaned: &str) -> u64 {
    if !has_explicit_cache_align_opt_in(raw_source, cleaned) {
        return 0;
    }
    let attrs = extract_normalized_attrs(cleaned);
    let mut count: u64 = 0;
    for attr in attrs {
        if attr.starts_with("#[repr(")
            && (attr.contains("align(64)") || attr.contains("align(128)"))
        {
            count = count.saturating_add(1);
        }
    }
    count
}

/// Counts normalized attributes starting with `prefix` (e.g., `#[inline`).
fn count_attr_prefix(cleaned: &str, prefix: &str) -> u64 {
    let attrs = extract_normalized_attrs(cleaned);
    let mut count: u64 = 0;
    for attr in attrs {
        if attr.starts_with(prefix) {
            count = count.saturating_add(1);
        }
    }
    count
}

/// Counts normalized attributes equal to `exact` (e.g., `#[cold]`).
fn count_attr_exact(cleaned: &str, exact: &str) -> u64 {
    let attrs = extract_normalized_attrs(cleaned);
    let mut count: u64 = 0;
    for attr in attrs {
        if attr == exact {
            count = count.saturating_add(1);
        }
    }
    count
}

/// Counts `unsafe` keyword occurrences while excluding `#![forbid(unsafe_code)]`
/// and `#![deny(unsafe_code)]` safety lints.
fn count_unsafe_keyword_excluding_forbid(cleaned: &str) -> u64 {
    let tokens = tokenize_identifiers_and_punct(cleaned);
    let mut count: u64 = 0;
    for tok in tokens {
        if tok == "unsafe" {
            count = count.saturating_add(1);
        }
    }
    count
}

/// Estimates byte footprint of fixed-size array types `[T; N]` in token stream.
fn estimate_fixed_array_bytes(tokens: &[String]) -> u64 {
    let mut total_bytes: u64 = 0;
    let mut i = 0;
    while i + 4 < tokens.len() {
        if tokens[i] == "[" && tokens[i + 2] == ";" && tokens[i + 4] == "]" {
            let elem_bytes = primitive_type_bytes(tokens[i + 1].as_str());
            if elem_bytes > 0
                && let Some(count) = parse_decimal_u64(tokens[i + 3].as_str())
            {
                total_bytes = total_bytes.saturating_add(elem_bytes.saturating_mul(count));
                i += 5;
                continue;
            }
        }
        i += 1;
    }
    total_bytes
}

/// Returns byte size for primitive Rust integer/bool types (0 for unknown types).
fn primitive_type_bytes(ty: &str) -> u64 {
    match ty {
        "bool" | "u8" | "i8" => 1,
        "u16" | "i16" => 2,
        "u32" | "i32" | "char" => 4,
        "u64" | "i64" | "usize" | "isize" => 8,
        "u128" | "i128" => 16,
        _ => 0,
    }
}

/// Parses a Rust integer literal (allowing `_` separators) into `u64`.
fn parse_decimal_u64(raw: &str) -> Option<u64> {
    let mut acc: u64 = 0;
    let mut saw_digit = false;
    for b in raw.bytes() {
        if b == b'_' {
            continue;
        }
        if b.is_ascii_digit() {
            saw_digit = true;
            let digit = (b - b'0') as u64;
            acc = acc.checked_mul(10)?.checked_add(digit)?;
        } else {
            return None;
        }
    }
    if saw_digit { Some(acc) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_wrapping_vs_checked_and_const_fn() {
        let baseline = r#"
            pub fn sum_checked(a: u64, b: u64) -> Option<u64> {
                let x = a.checked_add(b)?;
                let y = x.checked_mul(2)?;
                if y > 100 {
                    Some(y)
                } else {
                    Some(x)
                }
            }
        "#;

        let optimized = r#"
            pub const fn sum_wrapping(a: u64, b: u64) -> u64 {
                let x = a.wrapping_add(b);
                x.wrapping_mul(2)
            }
        "#;

        let base_cost = estimate_rust0_speed_cost(baseline);
        let opt_cost = estimate_rust0_speed_cost(optimized);

        assert!(opt_cost.estimated_cycles < base_cost.estimated_cycles);
        assert!(opt_cost.branch_mispredict_risk < base_cost.branch_mispredict_risk);
        assert!(opt_cost.stack_frame_bytes < base_cost.stack_frame_bytes);
        assert!(opt_cost.dominates(&base_cost));

        let report = compare_baseline_vs_optimized_speed(baseline, optimized);
        assert!(report.speedup_bps > 0);
        assert!(report.cycle_reduction_bps > 0);
        assert!(report.zero_speed_regression);
        assert!(report.zero_objective_regression);
        assert!(report.pareto_strictly_improved);
        assert_eq!(report.verdict, ParetoVerdict::StrictlyDominates);
        assert!(report.regressed_axes.is_empty());
    }

    #[test]
    fn test_heap_alloc_clone_and_dyn_dispatch_elimination() {
        let baseline = r#"
            pub fn process_slow(items: &[u64], handler: &dyn Fn(u64) -> u64) -> Vec<u64> {
                let mut out = Vec::new();
                let boxed = Box::new(items.to_vec());
                let cloned = boxed.clone();
                for v in cloned.iter() {
                    if *v > 0 {
                        out.push(handler(*v));
                    }
                }
                out
            }
        "#;

        let optimized = r#"
            pub struct Accumulator {
                pub total: u64,
            }

            #[inline]
            pub fn process_fast(items: &[u64], acc: &mut Accumulator) -> u64 {
                for chunk in items.chunks_exact(4) {
                    acc.total = acc.total.wrapping_add(chunk[0]);
                    acc.total = acc.total.wrapping_add(chunk[1]);
                    acc.total = acc.total.wrapping_add(chunk[2]);
                    acc.total = acc.total.wrapping_add(chunk[3]);
                }
                acc.total
            }
        "#;

        let report = compare_baseline_vs_optimized_speed(baseline, optimized);
        assert_eq!(report.baseline_cost.heap_allocations, 3);
        assert_eq!(report.optimized_cost.heap_allocations, 0);
        assert_eq!(report.baseline_cost.dynamic_dispatches, 1);
        assert_eq!(report.optimized_cost.dynamic_dispatches, 0);
        assert_eq!(report.optimized_features.chunks_exact_calls, 1);
        assert_eq!(report.optimized_features.aligned_repr_attrs, 0);
        assert!(report.heap_alloc_delta < 0);
        assert!(report.dynamic_dispatch_delta < 0);
        assert!(report.speedup_bps > 5_000);
        assert!(report.zero_speed_regression);
        assert!(report.zero_objective_regression);
        assert_eq!(report.verdict, ParetoVerdict::StrictlyDominates);
    }

    #[test]
    fn test_aligned_repr_128_and_64_reduce_cache_line_cost() {
        let unaligned = r#"
            pub struct HotCounter {
                pub value: u64,
            }
            pub struct ColdCounter {
                pub value: u64,
            }
            pub fn bump(c: &mut HotCounter) -> u64 {
                c.value = c.value.wrapping_add(1);
                c.value
            }
        "#;

        // Blind align(64)/align(128) on single-writer structs without multi-core/PGO opt-in
        // must NOT be credited as a speed win.
        let blind_aligned = r#"
            #[repr(align(128))]
            pub struct HotCounter {
                pub value: u64,
            }
            #[repr(C, align(64))]
            pub struct ColdCounter {
                pub value: u64,
            }
            pub fn bump(c: &mut HotCounter) -> u64 {
                c.value = c.value.wrapping_add(1);
                c.value
            }
        "#;
        let blind_report = compare_baseline_vs_optimized_speed(unaligned, blind_aligned);
        assert_eq!(blind_report.optimized_features.aligned_repr_attrs, 0);
        assert_eq!(blind_report.speedup_bps, 0);

        // Explicit multi-core contention / PGO opt-in credits cache-line alignment.
        let opted_in_aligned = r#"
            // @cache-align-opt-in
            #[repr(align(128))]
            pub struct HotCounter {
                pub value: u64,
            }
            #[repr(C, align(64))]
            pub struct ColdCounter {
                pub value: u64,
            }
            pub fn bump(c: &mut HotCounter) -> u64 {
                c.value = c.value.wrapping_add(1);
                c.value
            }
        "#;

        let report = compare_baseline_vs_optimized_speed(unaligned, opted_in_aligned);
        assert_eq!(report.baseline_features.aligned_repr_attrs, 0);
        assert_eq!(report.optimized_features.aligned_repr_attrs, 2);
        assert!(report.l1d_cache_line_delta < 0);
        assert!(report.speedup_bps > 0);
        assert!(report.zero_speed_regression);
        assert!(report.pareto_strictly_improved);
    }

    #[test]
    fn test_pareto_dominates_strict_irreflexive_and_asymmetric() {
        let a = ParetoObjectiveVector::new(9_000, 10_000, 10_000, 9_500);
        let b = ParetoObjectiveVector::new(8_000, 10_000, 10_000, 9_500);
        let c = ParetoObjectiveVector::new(9_500, 7_500, 10_000, 9_500);

        // Strict dominance: a > b on speed, >= on all others.
        assert!(pareto_dominates(&a, &b));
        assert!(!pareto_dominates(&b, &a));

        // Irreflexivity: no vector dominates itself.
        assert!(!pareto_dominates(&a, &a));

        // Trade-off: c is faster than a, but less safe than a -> non-dominated.
        assert!(!pareto_dominates(&a, &c));
        assert!(!pareto_dominates(&c, &a));
    }

    #[test]
    fn test_regression_and_safety_tradeoff_detection() {
        let baseline = r#"
            #![forbid(unsafe_code)]
            pub const fn add_clean(a: u64, b: u64) -> u64 {
                a.wrapping_add(b)
            }
        "#;

        let regressed = r#"
            pub fn add_slow(a: u64, b: u64) -> u64 {
                let mut v = Vec::new();
                v.push(a.checked_add(b).unwrap());
                let w = v.clone();
                match w.first() {
                    Some(x) => *x,
                    None => 0,
                }
            }
        "#;

        let report = compare_baseline_vs_optimized_speed(baseline, regressed);
        assert!(report.speedup_bps < 0);
        assert!(!report.zero_speed_regression);
        assert!(!report.zero_objective_regression);
        assert!(!report.pareto_strictly_improved);
        assert_eq!(report.verdict, ParetoVerdict::Regressed);
        assert!(!report.regressed_axes.is_empty());

        // Faster via unsafe trades safety for speed -> TradeoffNonDominated.
        let slow_safe = r#"
            #![forbid(unsafe_code)]
            pub fn slow_safe(a: u64, b: u64) -> u64 {
                let mut v = Vec::new();
                v.push(a.wrapping_add(b));
                v[0]
            }
        "#;
        let fast_unsafe = r#"
            pub fn fast_unsafe(a: u64, b: u64) -> u64 {
                unsafe { a.wrapping_add(b) }
            }
        "#;
        let tradeoff = compare_baseline_vs_optimized_speed(slow_safe, fast_unsafe);
        assert!(tradeoff.speedup_bps > 0);
        assert!(!tradeoff.zero_objective_regression);
        assert_eq!(tradeoff.verdict, ParetoVerdict::TradeoffNonDominated);
        assert!(
            tradeoff
                .regressed_axes
                .iter()
                .any(|axis| axis == "safety_score_bps")
        );
    }

    #[test]
    fn test_equivalent_source_and_comment_isolation() {
        let src_a = r#"
            pub const fn mul_fast(a: u64, b: u64) -> u64 {
                a.wrapping_mul(b)
            }
        "#;
        let src_b = r#"
            // Comment mentioning Vec::new Box::new .clone() dyn checked_add match if
            /* Nested /* block comment with unsafe panic!() */ */
            pub const fn mul_fast(a: u64, b: u64) -> u64 {
                a.wrapping_mul(b)
            }
        "#;

        let report = compare_baseline_vs_optimized_speed(src_a, src_b);
        assert_eq!(report.speedup_bps, 0);
        assert_eq!(report.cycle_reduction_bps, 0);
        assert!(report.zero_speed_regression);
        assert!(report.zero_objective_regression);
        assert!(!report.pareto_strictly_improved);
        assert_eq!(report.verdict, ParetoVerdict::Equivalent);
        assert!(report.regressed_axes.is_empty());
    }

    #[test]
    fn test_pareto_frontier_and_candidate_ranking() {
        let mut candidates = BTreeMap::new();
        candidates.insert(
            "baseline_alloc".to_string(),
            r#"
                pub fn run(x: u64) -> u64 {
                    let v = Vec::new();
                    let _ = v.clone();
                    if x > 10 { x.checked_add(1).unwrap_or(0) } else { x }
                }
            "#
            .to_string(),
        );
        candidates.insert(
            "opt_zero_alloc".to_string(),
            r#"
                #![forbid(unsafe_code)]
                pub const fn run(x: u64) -> u64 {
                    x.wrapping_add(1)
                }
            "#
            .to_string(),
        );
        candidates.insert(
            "opt_unsafe_fast".to_string(),
            r#"
                pub fn run(x: u64) -> u64 {
                    unsafe { x.wrapping_add(1) }
                }
            "#
            .to_string(),
        );

        let ranked = rank_candidates_pareto(&candidates);
        assert_eq!(ranked.len(), 3);
        assert!(ranked["opt_zero_alloc"].on_pareto_frontier);
        assert!(!ranked["baseline_alloc"].on_pareto_frontier);
        assert!(
            ranked["baseline_alloc"]
                .dominated_by
                .iter()
                .any(|name| name == "opt_zero_alloc")
        );

        let vec_pairs: Vec<(String, ParetoObjectiveVector)> = ranked
            .iter()
            .map(|(k, v)| (k.clone(), v.objectives))
            .collect();
        let frontier = pareto_frontier(&vec_pairs);
        assert_eq!(frontier, vec!["opt_zero_alloc".to_string()]);
    }

    #[test]
    fn test_fixed_array_stack_frame_and_cache_lines() {
        let src = r#"
            pub fn scratch_pad() -> u64 {
                let buf: [u64; 32] = [0; 32];
                buf[0]
            }
        "#;
        let cost = estimate_rust0_speed_cost(src);
        // 16 (fn overhead) + 8 (1 let) + 256 ([u64; 32]) = 280 bytes -> 5 L1d cache lines.
        assert_eq!(cost.stack_frame_bytes, 280);
        assert_eq!(cost.l1d_cache_lines, 5);
    }
}
