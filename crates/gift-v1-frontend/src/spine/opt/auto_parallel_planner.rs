// SPDX-License-Identifier: MPL-2.0
// @spec(OPT-AUTO-PARALLEL-DET)
#![forbid(unsafe_code)]

//! Wave Horizon Track 6 — Zone A Pure Auto-Parallelization & Deterministic
//! Tree-Reduction Planner (`p1_auto_parallel_planner`).
//!
//! Deterministic, integer-only, zero-unsafe auto-parallelization planner for
//! pure Zone A `map`/`fold` pipelines. Guarantees **100% bit-exact identical**
//! reduction results across 1, 4, 8, 16, or 64 worker cores by decoupling the
//! mathematical reduction tree from the runtime thread count:
//!
//!
//!   **Fail-Closed Soundness Gate**:
//!    Rejects parallelization immediately if any of the following holds:
//!
//!   `!candidate.is_zone_a_pure` (Zone B/C or impure control flow),
//!
//!   `candidate.has_effects` (any effect row / I/O / mutable state), or
//!
//!   `candidate.reduction_op == ReductionOp::NonAssociative` (re-association
//!      would alter semantics).
//!
//!   **Profitability Threshold Gate**:
//!    Only enables parallel dispatch when:
//!
//!   `candidate.estimated_len >= MIN_PARALLEL_LEN` (`4_096` elements), and
//!
//!   `candidate.estimated_len * candidate.per_elem_cycles >= PARALLEL_SPAWN_THRESHOLD_CYCLES`
//!      (`65_536` cycles, avoiding thread-spawn overhead on small inputs).
//!
//!   **Worker-Invariant Chunking & Balanced Binary Tree Reduction**:
//!
//!   Partitions `0..estimated_len` into fixed deterministic chunks of
//!      `CANONICAL_CHUNK_SIZE` (`1_024` elements), strictly independent of
//!      `worker_threads`.
//!
//!   Constructs a canonical left-complete balanced binary reduction tree
//!      over the leaf chunks (`(0, 1), (2, 3), ...`, promoting an unpaired
//!      trailing node unchanged to the next level).
//!
//!   `worker_threads` controls only how many scoped worker threads evaluate
//!      the fixed leaf chunks concurrently; the chunk boundaries, leaf values,
//!      tree merge order, and `determinism_fingerprint` are identical across
//!      all core counts.
//!
//!   **Rust-0 Deterministic Code Emitter** ([`emit_deterministic_tree_reduce_rust0`]):
//!    Emits self-contained, zero-unsafe Rust-0 code using `std::thread::scope`
//!    for multi-core leaf evaluation and an identical balanced binary tree
//!    reduction loop for both single-core and multi-core targets.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

// ============================================================================
// Constants
// ============================================================================

/// Minimum estimated element count required before auto-parallelization is
/// considered profitable.
pub const MIN_PARALLEL_LEN: usize = 4_096;

/// Minimum total estimated work (in CPU cycles) required to amortize
/// scoped worker thread spawn and join overhead.
pub const PARALLEL_SPAWN_THRESHOLD_CYCLES: u64 = 65_536;

/// Fixed deterministic leaf chunk size (elements per leaf reduction task).
///
/// Crucially, this constant is independent of `worker_threads` so that chunk
/// boundaries and the resulting balanced binary reduction tree remain
/// identical on 1, 4, 8, or 64 cores.
pub const CANONICAL_CHUNK_SIZE: usize = 1_024;

/// Maximum worker threads considered by the planner (upper clamp to avoid
/// absurd oversubscription on malformed host inputs).
pub const MAX_PLANNER_WORKERS: usize = 1_024;

/// 64-bit FNV-1a offset basis for deterministic schedule fingerprinting.
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// 64-bit FNV-1a prime for deterministic schedule fingerprinting.
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

// ============================================================================
// Core Types
// ============================================================================

/// Algebraic reduction operator classification for a Zone A `map`/`fold` stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ReductionOp {
    /// Associative wrapping 64-bit integer addition (`identity = 0`).
    IntAdd,
    /// Associative wrapping 64-bit integer multiplication (`identity = 1`).
    IntMul,
    /// Associative 64-bit signed integer minimum (`identity = i64::MAX`).
    IntMin,
    /// Associative 64-bit signed integer maximum (`identity = i64::MIN`).
    IntMax,
    /// Associative boolean conjunction (`identity = true`).
    BoolAnd,
    /// Associative boolean disjunction (`identity = false`).
    BoolOr,
    /// Non-associative or unknown operator; fails closed to sequential fold.
    NonAssociative,
}

impl ReductionOp {
    /// Returns `true` if the operator is algebraically associative and safe
    /// for balanced binary tree reduction.
    pub const fn is_associative(self) -> bool {
        !matches!(self, Self::NonAssociative)
    }

    /// Returns `true` if the operator reduces `i64` elements.
    pub const fn is_int_op(self) -> bool {
        matches!(
            self,
            Self::IntAdd | Self::IntMul | Self::IntMin | Self::IntMax
        )
    }

    /// Returns `true` if the operator reduces `bool` elements.
    pub const fn is_bool_op(self) -> bool {
        matches!(self, Self::BoolAnd | Self::BoolOr)
    }

    /// Canonical ASCII identifier for diagnostics, fingerprinting, and codegen.
    pub const fn canonical_name(self) -> &'static str {
        match self {
            Self::IntAdd => "IntAdd",
            Self::IntMul => "IntMul",
            Self::IntMin => "IntMin",
            Self::IntMax => "IntMax",
            Self::BoolAnd => "BoolAnd",
            Self::BoolOr => "BoolOr",
            Self::NonAssociative => "NonAssociative",
        }
    }

    /// Stable numeric tag used in deterministic schedule fingerprinting.
    pub const fn fingerprint_tag(self) -> u64 {
        match self {
            Self::IntAdd => 1,
            Self::IntMul => 2,
            Self::IntMin => 3,
            Self::IntMax => 4,
            Self::BoolAnd => 5,
            Self::BoolOr => 6,
            Self::NonAssociative => 7,
        }
    }

    /// Rust-0 element type for this reduction operator.
    pub const fn elem_rust0_type(self) -> &'static str {
        match self {
            Self::BoolAnd | Self::BoolOr => "bool",
            Self::IntAdd | Self::IntMul | Self::IntMin | Self::IntMax | Self::NonAssociative => {
                "i64"
            }
        }
    }

    /// Rust-0 identity literal expression for associative reductions.
    pub const fn identity_rust0_expr(self) -> Option<&'static str> {
        match self {
            Self::IntAdd => Some("0_i64"),
            Self::IntMul => Some("1_i64"),
            Self::IntMin => Some("i64::MAX"),
            Self::IntMax => Some("i64::MIN"),
            Self::BoolAnd => Some("true"),
            Self::BoolOr => Some("false"),
            Self::NonAssociative => None,
        }
    }

    /// Rust-0 binary combine expression over `lhs` and `rhs`.
    pub const fn combine_rust0_expr(self) -> Option<&'static str> {
        match self {
            Self::IntAdd => Some("lhs.wrapping_add(rhs)"),
            Self::IntMul => Some("lhs.wrapping_mul(rhs)"),
            Self::IntMin => Some("if lhs <= rhs { lhs } else { rhs }"),
            Self::IntMax => Some("if lhs >= rhs { lhs } else { rhs }"),
            Self::BoolAnd => Some("lhs && rhs"),
            Self::BoolOr => Some("lhs || rhs"),
            Self::NonAssociative => None,
        }
    }

    /// Evaluates one integer reduction step for integer operators.
    pub const fn eval_i64(self, lhs: i64, rhs: i64) -> Option<i64> {
        match self {
            Self::IntAdd => Some(lhs.wrapping_add(rhs)),
            Self::IntMul => Some(lhs.wrapping_mul(rhs)),
            Self::IntMin => Some(if lhs <= rhs { lhs } else { rhs }),
            Self::IntMax => Some(if lhs >= rhs { lhs } else { rhs }),
            Self::BoolAnd | Self::BoolOr | Self::NonAssociative => None,
        }
    }

    /// Integer algebraic identity for integer operators.
    pub const fn identity_i64(self) -> Option<i64> {
        match self {
            Self::IntAdd => Some(0),
            Self::IntMul => Some(1),
            Self::IntMin => Some(i64::MAX),
            Self::IntMax => Some(i64::MIN),
            Self::BoolAnd | Self::BoolOr | Self::NonAssociative => None,
        }
    }

    /// Evaluates one boolean reduction step for boolean operators.
    pub const fn eval_bool(self, lhs: bool, rhs: bool) -> Option<bool> {
        match self {
            Self::BoolAnd => Some(lhs && rhs),
            Self::BoolOr => Some(lhs || rhs),
            Self::IntAdd | Self::IntMul | Self::IntMin | Self::IntMax | Self::NonAssociative => {
                None
            }
        }
    }

    /// Boolean algebraic identity for boolean operators.
    pub const fn identity_bool(self) -> Option<bool> {
        match self {
            Self::BoolAnd => Some(true),
            Self::BoolOr => Some(false),
            Self::IntAdd | Self::IntMul | Self::IntMin | Self::IntMax | Self::NonAssociative => {
                None
            }
        }
    }
}

/// Candidate Zone A `map`/`fold` pipeline submitted to the auto-parallelizer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoParCandidate {
    /// Canonical function name in the Gift module.
    pub fn_name: String,
    /// `true` iff the function is verified pure Zone A (`core_m0` total, no
    /// ambient heap/FFI/non-determinism).
    pub is_zone_a_pure: bool,
    /// `true` iff the function carries any non-empty effect row.
    pub has_effects: bool,
    /// Estimated input slice length in elements.
    pub estimated_len: usize,
    /// Reduction operator applied across mapped elements.
    pub reduction_op: ReductionOp,
    /// Estimated CPU cycles per element (map body + combine cost).
    pub per_elem_cycles: u64,
}

/// Canonical fail-closed reason why a candidate was kept sequential.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RejectReason {
    /// Candidate is not verified pure Zone A.
    NotZoneAPure,
    /// Candidate declares or performs observable effects.
    HasEffects,
    /// Reduction operator is non-associative.
    NonAssociativeOp,
    /// Input length is below `MIN_PARALLEL_LEN` (`4_096`).
    BelowMinLength,
    /// Total estimated work is below `PARALLEL_SPAWN_THRESHOLD_CYCLES`.
    BelowCycleThreshold,
}

impl RejectReason {
    /// Canonical ASCII description for emitted comments and diagnostics.
    pub const fn canonical_name(self) -> &'static str {
        match self {
            Self::NotZoneAPure => "NotZoneAPure",
            Self::HasEffects => "HasEffects",
            Self::NonAssociativeOp => "NonAssociativeOp",
            Self::BelowMinLength => "BelowMinLength",
            Self::BelowCycleThreshold => "BelowCycleThreshold",
        }
    }
}

/// High-level execution strategy selected by [`plan_deterministic_auto_parallel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AutoParDecision {
    /// Sound and profitable; dispatches fixed chunks across `effective_workers > 1`
    /// scoped threads and merges via the deterministic balanced binary tree.
    ParallelTreeReduce,
    /// Sound and profitable, executed on 1 thread (`worker_threads <= 1` or
    /// single chunk) using the exact same fixed chunks and balanced binary
    /// tree order to guarantee bit-exact parity with multi-core runs.
    SingleThreadTreeReduce,
    /// Fail-closed rejection; lowered to a plain sequential fold.
    SequentialFallback(RejectReason),
}

/// Fixed half-open element range `[start, end)` for one leaf chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ChunkRange {
    /// Zero-based canonical chunk index (`0..chunk_count`).
    pub chunk_id: usize,
    /// Inclusive starting element index.
    pub start: usize,
    /// Exclusive ending element index.
    pub end: usize,
}

impl ChunkRange {
    /// Number of elements covered by this chunk.
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` if this chunk covers zero elements.
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

/// One deterministic merge step in the balanced binary reduction tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TreeMergeStep {
    /// 1-based tree level (`1` merges level-0 leaf chunks).
    pub level: usize,
    /// Zero-based output node index within `level`.
    pub out_node: usize,
    /// Left child index in `level - 1`.
    pub left_node: usize,
    /// Right child index in `level - 1`, or `None` when an odd trailing node
    /// is promoted unchanged to `level`.
    pub right_node: Option<usize>,
}

/// Complete worker-invariant balanced binary tree reduction schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeReductionSchedule {
    /// Number of leaf chunks at level 0.
    pub leaf_count: usize,
    /// Number of merge levels (`ceil(log2(leaf_count))` for `leaf_count > 0`).
    pub depth: usize,
    /// Ordered merge steps from level `1` up to `depth`.
    pub steps: Vec<TreeMergeStep>,
}

/// Deterministic auto-parallelization plan produced for a single candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoParPlan {
    /// Source function name.
    pub fn_name: String,
    /// Reduction operator.
    pub reduction_op: ReductionOp,
    /// Selected execution strategy.
    pub decision: AutoParDecision,
    /// Primary rejection reason if `decision` is `SequentialFallback`.
    pub reject_reason: Option<RejectReason>,
    /// All rejection reasons detected (soundness checks first, then thresholds).
    pub all_reject_reasons: Vec<RejectReason>,
    /// Estimated element count from the candidate.
    pub estimated_len: usize,
    /// Estimated cycles per element from the candidate.
    pub per_elem_cycles: u64,
    /// Saturating product `estimated_len * per_elem_cycles`.
    pub total_estimated_cycles: u64,
    /// Requested worker thread count from the caller.
    pub requested_workers: usize,
    /// Clamped worker thread count used for leaf dispatch (`1..=chunk_count`).
    pub effective_workers: usize,
    /// Fixed deterministic chunk size (invariant across 1, 4, 8, 64 cores).
    pub chunk_size: usize,
    /// Deterministic leaf chunk boundaries partitioning `0..estimated_len`.
    pub chunks: Vec<ChunkRange>,
    /// Deterministic balanced binary tree reduction schedule over `chunks`.
    pub tree_schedule: TreeReductionSchedule,
    /// Deterministic static mapping from `worker_id` to its assigned chunk IDs.
    pub worker_assignments: BTreeMap<usize, Vec<usize>>,
    /// 64-bit FNV-1a fingerprint over `(reduction_op, chunk_size, chunks, tree_schedule)`.
    /// Guaranteed identical across `worker_threads` for any eligible candidate.
    pub determinism_fingerprint: u64,
}

impl AutoParPlan {
    /// Returns `true` if the plan dispatches leaf chunks across multiple worker threads.
    pub const fn uses_multi_thread_dispatch(&self) -> bool {
        matches!(self.decision, AutoParDecision::ParallelTreeReduce)
    }

    /// Returns `true` if the candidate passed all soundness and profitability gates.
    pub const fn is_eligible_for_tree_reduce(&self) -> bool {
        matches!(
            self.decision,
            AutoParDecision::ParallelTreeReduce | AutoParDecision::SingleThreadTreeReduce
        )
    }
}

/// Aggregated deterministic summary across a batch of candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoParBatchSummary {
    /// Plans keyed by canonical function name.
    pub plans: BTreeMap<String, AutoParPlan>,
    /// Sorted set of function names that use multi-threaded tree reduction.
    pub parallelized_fns: BTreeSet<String>,
    /// Sorted set of function names that use single-thread deterministic tree reduction.
    pub single_thread_tree_fns: BTreeSet<String>,
    /// Rejection counts grouped by primary [`RejectReason`].
    pub rejection_counts: BTreeMap<RejectReason, usize>,
}

// ============================================================================
// Deterministic Planning & Tree Schedule Construction
// ============================================================================

/// Builds fixed half-open chunk boundaries partitioning `0..estimated_len`
/// with stride `chunk_size`.
pub fn build_fixed_chunks(estimated_len: usize, chunk_size: usize) -> Vec<ChunkRange> {
    let stride = chunk_size.max(1);
    if estimated_len == 0 {
        return Vec::new();
    }
    let chunk_count = estimated_len.div_ceil(stride);
    let mut chunks = Vec::with_capacity(chunk_count);
    let mut chunk_id: usize = 0;
    let mut start: usize = 0;
    while start < estimated_len {
        let end = start.saturating_add(stride).min(estimated_len);
        chunks.push(ChunkRange {
            chunk_id,
            start,
            end,
        });
        chunk_id += 1;
        start = end;
    }
    chunks
}

/// Builds the canonical balanced binary tree reduction schedule over
/// `leaf_count` leaves.
///
/// At every level, adjacent pairs `(2k, 2k + 1)` are combined in left-to-right
/// order. If a level has an odd number of nodes, the trailing node is promoted
/// unchanged to the next level. The schedule depends solely on `leaf_count`.
pub fn build_balanced_tree_schedule(leaf_count: usize) -> TreeReductionSchedule {
    if leaf_count <= 1 {
        return TreeReductionSchedule {
            leaf_count,
            depth: 0,
            steps: Vec::new(),
        };
    }

    let mut steps = Vec::new();
    let mut current_width = leaf_count;
    let mut level: usize = 0;

    while current_width > 1 {
        level += 1;
        let mut idx: usize = 0;
        let mut out_node: usize = 0;
        while idx < current_width {
            let right_node = if idx + 1 < current_width {
                Some(idx + 1)
            } else {
                None
            };
            steps.push(TreeMergeStep {
                level,
                out_node,
                left_node: idx,
                right_node,
            });
            out_node += 1;
            idx += 2;
        }
        current_width = out_node;
    }

    TreeReductionSchedule {
        leaf_count,
        depth: level,
        steps,
    }
}

/// Assigns canonical chunk IDs `0..chunk_count` contiguously across
/// `effective_workers` workers using a `BTreeMap` for deterministic ordering.
fn assign_chunks_to_workers(
    chunk_count: usize,
    effective_workers: usize,
) -> BTreeMap<usize, Vec<usize>> {
    let mut assignments = BTreeMap::new();
    if chunk_count == 0 {
        return assignments;
    }
    let workers = effective_workers.max(1).min(chunk_count);
    let chunks_per_worker = chunk_count.div_ceil(workers);
    let mut worker_id: usize = 0;
    let mut chunk_id: usize = 0;
    while chunk_id < chunk_count {
        let end_chunk = chunk_id.saturating_add(chunks_per_worker).min(chunk_count);
        let mut owned = Vec::with_capacity(end_chunk.saturating_sub(chunk_id));
        let mut c = chunk_id;
        while c < end_chunk {
            owned.push(c);
            c += 1;
        }
        assignments.insert(worker_id, owned);
        worker_id += 1;
        chunk_id = end_chunk;
    }
    assignments
}

/// Mixes a `u64` value into a 64-bit FNV-1a accumulator.
const fn fnv1a_mix_u64(mut hash: u64, value: u64) -> u64 {
    let bytes = value.to_le_bytes();
    let mut i: usize = 0;
    while i < 8 {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(FNV1A_PRIME);
        i += 1;
    }
    hash
}

/// Computes the worker-invariant 64-bit fingerprint of the reduction algebra,
/// fixed chunk boundaries, and balanced binary tree merge schedule.
fn compute_determinism_fingerprint(
    op: ReductionOp,
    chunk_size: usize,
    chunks: &[ChunkRange],
    schedule: &TreeReductionSchedule,
) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    h = fnv1a_mix_u64(h, op.fingerprint_tag());
    h = fnv1a_mix_u64(h, chunk_size as u64);
    h = fnv1a_mix_u64(h, chunks.len() as u64);
    for chunk in chunks {
        h = fnv1a_mix_u64(h, chunk.chunk_id as u64);
        h = fnv1a_mix_u64(h, chunk.start as u64);
        h = fnv1a_mix_u64(h, chunk.end as u64);
    }
    h = fnv1a_mix_u64(h, schedule.leaf_count as u64);
    h = fnv1a_mix_u64(h, schedule.depth as u64);
    h = fnv1a_mix_u64(h, schedule.steps.len() as u64);
    for step in &schedule.steps {
        h = fnv1a_mix_u64(h, step.level as u64);
        h = fnv1a_mix_u64(h, step.out_node as u64);
        h = fnv1a_mix_u64(h, step.left_node as u64);
        let right_tag = match step.right_node {
            Some(r) => (r as u64).saturating_add(1),
            None => 0,
        };
        h = fnv1a_mix_u64(h, right_tag);
    }
    h
}

/// Plans deterministic auto-parallelization for a single Zone A `map`/`fold`
/// candidate given the target `worker_threads`.
///
/// # Soundness & Profitability Rules
///
///   Fails closed to [`AutoParDecision::SequentialFallback`] if
///   `!candidate.is_zone_a_pure`, `candidate.has_effects`, or
///   `candidate.reduction_op == ReductionOp::NonAssociative`.
///
///   Fails closed to [`AutoParDecision::SequentialFallback`] if
///   `candidate.estimated_len < MIN_PARALLEL_LEN` (`4_096`) or
///   `estimated_len * per_elem_cycles < PARALLEL_SPAWN_THRESHOLD_CYCLES`.
///
///   For eligible candidates, fixes `chunk_size = CANONICAL_CHUNK_SIZE` and
///   constructs a worker-invariant balanced binary tree reduction schedule so
///   the computed output is bit-exact identical across 1, 4, 8, or 64 cores.
pub fn plan_deterministic_auto_parallel(
    candidate: &AutoParCandidate,
    worker_threads: usize,
) -> AutoParPlan {
    let len_u64 = u64::try_from(candidate.estimated_len).unwrap_or(u64::MAX);
    let total_estimated_cycles = len_u64.saturating_mul(candidate.per_elem_cycles);

    let mut all_reject_reasons = Vec::new();
    if !candidate.is_zone_a_pure {
        all_reject_reasons.push(RejectReason::NotZoneAPure);
    }
    if candidate.has_effects {
        all_reject_reasons.push(RejectReason::HasEffects);
    }
    if !candidate.reduction_op.is_associative() {
        all_reject_reasons.push(RejectReason::NonAssociativeOp);
    }
    if candidate.estimated_len < MIN_PARALLEL_LEN {
        all_reject_reasons.push(RejectReason::BelowMinLength);
    }
    if total_estimated_cycles < PARALLEL_SPAWN_THRESHOLD_CYCLES {
        all_reject_reasons.push(RejectReason::BelowCycleThreshold);
    }

    if let Some(&primary_reason) = all_reject_reasons.first() {
        let seq_chunk_size = candidate.estimated_len.max(1);
        let chunks = build_fixed_chunks(candidate.estimated_len, seq_chunk_size);
        let tree_schedule = TreeReductionSchedule {
            leaf_count: chunks.len(),
            depth: 0,
            steps: Vec::new(),
        };
        let worker_assignments = assign_chunks_to_workers(chunks.len(), 1);
        let determinism_fingerprint = compute_determinism_fingerprint(
            candidate.reduction_op,
            seq_chunk_size,
            &chunks,
            &tree_schedule,
        );
        return AutoParPlan {
            fn_name: candidate.fn_name.clone(),
            reduction_op: candidate.reduction_op,
            decision: AutoParDecision::SequentialFallback(primary_reason),
            reject_reason: Some(primary_reason),
            all_reject_reasons,
            estimated_len: candidate.estimated_len,
            per_elem_cycles: candidate.per_elem_cycles,
            total_estimated_cycles,
            requested_workers: worker_threads,
            effective_workers: 1,
            chunk_size: seq_chunk_size,
            chunks,
            tree_schedule,
            worker_assignments,
            determinism_fingerprint,
        };
    }

    let chunk_size = CANONICAL_CHUNK_SIZE;
    let chunks = build_fixed_chunks(candidate.estimated_len, chunk_size);
    let tree_schedule = build_balanced_tree_schedule(chunks.len());
    let clamped_workers = worker_threads
        .clamp(1, MAX_PLANNER_WORKERS)
        .min(chunks.len().max(1));
    let decision = if clamped_workers > 1 {
        AutoParDecision::ParallelTreeReduce
    } else {
        AutoParDecision::SingleThreadTreeReduce
    };
    let worker_assignments = assign_chunks_to_workers(chunks.len(), clamped_workers);
    let determinism_fingerprint = compute_determinism_fingerprint(
        candidate.reduction_op,
        chunk_size,
        &chunks,
        &tree_schedule,
    );

    AutoParPlan {
        fn_name: candidate.fn_name.clone(),
        reduction_op: candidate.reduction_op,
        decision,
        reject_reason: None,
        all_reject_reasons,
        estimated_len: candidate.estimated_len,
        per_elem_cycles: candidate.per_elem_cycles,
        total_estimated_cycles,
        requested_workers: worker_threads,
        effective_workers: clamped_workers,
        chunk_size,
        chunks,
        tree_schedule,
        worker_assignments,
        determinism_fingerprint,
    }
}

/// Plans deterministic auto-parallelization for a batch of candidates and
/// produces a sorted summary using `BTreeMap`/`BTreeSet`.
pub fn plan_batch_auto_parallel(
    candidates: &[AutoParCandidate],
    worker_threads: usize,
) -> AutoParBatchSummary {
    let mut plans = BTreeMap::new();
    let mut parallelized_fns = BTreeSet::new();
    let mut single_thread_tree_fns = BTreeSet::new();
    let mut rejection_counts = BTreeMap::new();

    for candidate in candidates {
        let plan = plan_deterministic_auto_parallel(candidate, worker_threads);
        match plan.decision {
            AutoParDecision::ParallelTreeReduce => {
                parallelized_fns.insert(plan.fn_name.clone());
            }
            AutoParDecision::SingleThreadTreeReduce => {
                single_thread_tree_fns.insert(plan.fn_name.clone());
            }
            AutoParDecision::SequentialFallback(reason) => {
                let entry = rejection_counts.entry(reason).or_insert(0);
                *entry += 1;
            }
        }
        plans.insert(plan.fn_name.clone(), plan);
    }

    AutoParBatchSummary {
        plans,
        parallelized_fns,
        single_thread_tree_fns,
        rejection_counts,
    }
}

// ============================================================================
// Deterministic Reference Evaluators (for Verification & Parity Proofs)
// ============================================================================

/// Executes an `i64` reduction strictly following `plan`'s fixed chunk
/// boundaries and balanced binary tree merge schedule.
///
/// `worker_visit_order` optionally specifies an arbitrary permutation of worker
/// completion order (e.g., reversed or interleaved) to prove that leaf
/// completion order never alters the final reduced integer.
pub fn evaluate_tree_reduction_i64(
    data: &[i64],
    plan: &AutoParPlan,
    worker_visit_order: Option<&[usize]>,
) -> Option<i64> {
    let identity = plan.reduction_op.identity_i64()?;
    if data.is_empty() {
        return Some(identity);
    }

    let chunks = build_fixed_chunks(data.len(), plan.chunk_size);
    let mut leaf_partials = vec![identity; chunks.len()];

    if let Some(order) = worker_visit_order {
        let assignments = assign_chunks_to_workers(chunks.len(), plan.effective_workers);
        let mut visited = BTreeSet::new();
        for &worker_id in order {
            if let Some(chunk_ids) = assignments.get(&worker_id) {
                for &cid in chunk_ids {
                    if visited.insert(cid) {
                        let range = chunks[cid];
                        leaf_partials[cid] = reduce_slice_i64(
                            &data[range.start..range.end],
                            plan.reduction_op,
                            identity,
                        )?;
                    }
                }
            }
        }
        for chunk in &chunks {
            if !visited.contains(&chunk.chunk_id) {
                leaf_partials[chunk.chunk_id] =
                    reduce_slice_i64(&data[chunk.start..chunk.end], plan.reduction_op, identity)?;
            }
        }
    } else {
        for chunk in &chunks {
            leaf_partials[chunk.chunk_id] =
                reduce_slice_i64(&data[chunk.start..chunk.end], plan.reduction_op, identity)?;
        }
    }

    let schedule = build_balanced_tree_schedule(chunks.len());
    reduce_tree_levels_i64(leaf_partials, &schedule, plan.reduction_op)
}

/// Executes a `bool` reduction strictly following `plan`'s fixed chunk
/// boundaries and balanced binary tree merge schedule.
pub fn evaluate_tree_reduction_bool(data: &[bool], plan: &AutoParPlan) -> Option<bool> {
    let identity = plan.reduction_op.identity_bool()?;
    if data.is_empty() {
        return Some(identity);
    }

    let chunks = build_fixed_chunks(data.len(), plan.chunk_size);
    let mut leaf_partials = vec![identity; chunks.len()];
    for chunk in &chunks {
        let mut acc = identity;
        for &elem in &data[chunk.start..chunk.end] {
            acc = plan.reduction_op.eval_bool(acc, elem)?;
        }
        leaf_partials[chunk.chunk_id] = acc;
    }

    let schedule = build_balanced_tree_schedule(chunks.len());
    let mut current = leaf_partials;
    let mut step_idx: usize = 0;
    for level in 1..=schedule.depth {
        let mut next = Vec::new();
        while step_idx < schedule.steps.len() && schedule.steps[step_idx].level == level {
            let step = schedule.steps[step_idx];
            let merged = match step.right_node {
                Some(r) => plan
                    .reduction_op
                    .eval_bool(current[step.left_node], current[r])?,
                None => current[step.left_node],
            };
            next.push(merged);
            step_idx += 1;
        }
        current = next;
    }
    current.first().copied()
}

fn reduce_slice_i64(slice: &[i64], op: ReductionOp, identity: i64) -> Option<i64> {
    let mut acc = identity;
    for &elem in slice {
        acc = op.eval_i64(acc, elem)?;
    }
    Some(acc)
}

fn reduce_tree_levels_i64(
    mut current: Vec<i64>,
    schedule: &TreeReductionSchedule,
    op: ReductionOp,
) -> Option<i64> {
    let mut step_idx: usize = 0;
    for level in 1..=schedule.depth {
        let mut next = Vec::new();
        while step_idx < schedule.steps.len() && schedule.steps[step_idx].level == level {
            let step = schedule.steps[step_idx];
            let merged = match step.right_node {
                Some(r) => op.eval_i64(current[step.left_node], current[r])?,
                None => current[step.left_node],
            };
            next.push(merged);
            step_idx += 1;
        }
        current = next;
    }
    current.first().copied()
}

// ============================================================================
// Rust-0 Deterministic Code Emitter
// ============================================================================

/// Sanitizes a Gift function name into a valid ASCII Rust identifier.
fn sanitize_rust0_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().saturating_add(4));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("anon_reduce");
    } else if out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "fn_");
    }
    out
}

/// Emits self-contained, zero-unsafe Rust-0 code implementing `plan`.
///
///
///   For [`AutoParDecision::ParallelTreeReduce`]: emits a scoped multi-threaded
///   leaf chunk reducer (`std::thread::scope`) followed by the canonical
///   left-complete balanced binary tree reduction loop.
///
///   For [`AutoParDecision::SingleThreadTreeReduce`]: emits the exact same
///   fixed-chunk leaf reduction and balanced binary tree reduction loop
///   without thread-spawn overhead.
///
///   For [`AutoParDecision::SequentialFallback`]: emits a fail-closed
///   sequential fold annotated with the exact rejection reason.
pub fn emit_deterministic_tree_reduce_rust0(plan: &AutoParPlan) -> String {
    let ident = sanitize_rust0_ident(&plan.fn_name);
    let elem_ty = plan.reduction_op.elem_rust0_type();
    let mut out = String::with_capacity(1_536);

    let _ = writeln!(out, "// @spec(OPT-AUTO-PARALLEL-DET)");
    let _ = writeln!(
        out,
        "// fn: {} | op: {} | fingerprint: 0x{:016x}",
        plan.fn_name,
        plan.reduction_op.canonical_name(),
        plan.determinism_fingerprint
    );

    match plan.decision {
        AutoParDecision::SequentialFallback(reason) => {
            let _ = writeln!(
                out,
                "// decision: SequentialFallback({}) | effective_workers: 1",
                reason.canonical_name()
            );
            if let (Some(identity), Some(combine)) = (
                plan.reduction_op.identity_rust0_expr(),
                plan.reduction_op.combine_rust0_expr(),
            ) {
                let _ = writeln!(
                    out,
                    "pub fn {ident}_seq_reduce(input: &[{elem_ty}]) -> {elem_ty} {{"
                );
                let _ = writeln!(out, "    let mut acc: {elem_ty} = {identity};");
                let _ = writeln!(out, "    for &elem in input {{");
                let _ = writeln!(out, "        let lhs = acc;");
                let _ = writeln!(out, "        let rhs = elem;");
                let _ = writeln!(out, "        acc = {combine};");
                let _ = writeln!(out, "    }}");
                let _ = writeln!(out, "    acc");
                let _ = writeln!(out, "}}");
            } else {
                let _ = writeln!(
                    out,
                    "pub fn {ident}_seq_fold<F: FnMut(i64, i64) -> i64>(input: &[i64], init: i64, mut combine: F) -> i64 {{"
                );
                let _ = writeln!(out, "    let mut acc: i64 = init;");
                let _ = writeln!(out, "    for &elem in input {{");
                let _ = writeln!(out, "        acc = combine(acc, elem);");
                let _ = writeln!(out, "    }}");
                let _ = writeln!(out, "    acc");
                let _ = writeln!(out, "}}");
            }
            return out;
        }
        AutoParDecision::ParallelTreeReduce | AutoParDecision::SingleThreadTreeReduce => {}
    }

    let identity = plan.reduction_op.identity_rust0_expr().unwrap_or("0_i64");
    let combine = plan
        .reduction_op
        .combine_rust0_expr()
        .unwrap_or("lhs.wrapping_add(rhs)");
    let mode_label = if plan.uses_multi_thread_dispatch() {
        "ParallelTreeReduce"
    } else {
        "SingleThreadTreeReduce"
    };

    let _ = writeln!(
        out,
        "// decision: {mode_label} | chunk_size: {} | planned_chunks: {} | tree_depth: {} | effective_workers: {}",
        plan.chunk_size,
        plan.chunks.len(),
        plan.tree_schedule.depth,
        plan.effective_workers
    );
    let _ = writeln!(
        out,
        "pub fn {ident}_tree_reduce(input: &[{elem_ty}]) -> {elem_ty} {{"
    );
    let _ = writeln!(out, "    const CHUNK_SIZE: usize = {};", plan.chunk_size);
    let _ = writeln!(
        out,
        "    const EFFECTIVE_WORKERS: usize = {};",
        plan.effective_workers
    );
    let _ = writeln!(out, "    if input.is_empty() {{");
    let _ = writeln!(out, "        return {identity};");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(
        out,
        "    let chunk_count: usize = input.len().div_ceil(CHUNK_SIZE);"
    );
    let _ = writeln!(
        out,
        "    let mut leaf_partials: Vec<{elem_ty}> = vec![{identity}; chunk_count];"
    );

    if plan.uses_multi_thread_dispatch() {
        let _ = writeln!(
            out,
            "    let chunks_per_worker: usize = chunk_count.div_ceil(EFFECTIVE_WORKERS);"
        );
        let _ = writeln!(out, "    std::thread::scope(|scope| {{");
        let _ = writeln!(
            out,
            "        for (worker_idx, out_band) in leaf_partials.chunks_mut(chunks_per_worker).enumerate() {{"
        );
        let _ = writeln!(
            out,
            "            let base_chunk: usize = worker_idx.saturating_mul(chunks_per_worker);"
        );
        let _ = writeln!(out, "            scope.spawn(move || {{");
        let _ = writeln!(
            out,
            "                for (offset, slot) in out_band.iter_mut().enumerate() {{"
        );
        let _ = writeln!(
            out,
            "                    let chunk_id: usize = base_chunk + offset;"
        );
        let _ = writeln!(
            out,
            "                    let start: usize = chunk_id.saturating_mul(CHUNK_SIZE);"
        );
        let _ = writeln!(
            out,
            "                    let end: usize = start.saturating_add(CHUNK_SIZE).min(input.len());"
        );
        let _ = writeln!(
            out,
            "                    let mut acc: {elem_ty} = {identity};"
        );
        let _ = writeln!(
            out,
            "                    for &elem in &input[start..end] {{"
        );
        let _ = writeln!(out, "                        let lhs = acc;");
        let _ = writeln!(out, "                        let rhs = elem;");
        let _ = writeln!(out, "                        acc = {combine};");
        let _ = writeln!(out, "                    }}");
        let _ = writeln!(out, "                    *slot = acc;");
        let _ = writeln!(out, "                }}");
        let _ = writeln!(out, "            }});");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }});");
    } else {
        let _ = writeln!(out, "    let _ = EFFECTIVE_WORKERS;");
        let _ = writeln!(
            out,
            "    for (chunk_id, slot) in leaf_partials.iter_mut().enumerate() {{"
        );
        let _ = writeln!(
            out,
            "        let start: usize = chunk_id.saturating_mul(CHUNK_SIZE);"
        );
        let _ = writeln!(
            out,
            "        let end: usize = start.saturating_add(CHUNK_SIZE).min(input.len());"
        );
        let _ = writeln!(out, "        let mut acc: {elem_ty} = {identity};");
        let _ = writeln!(out, "        for &elem in &input[start..end] {{");
        let _ = writeln!(out, "            let lhs = acc;");
        let _ = writeln!(out, "            let rhs = elem;");
        let _ = writeln!(out, "            acc = {combine};");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "        *slot = acc;");
        let _ = writeln!(out, "    }}");
    }

    let _ = writeln!(
        out,
        "    // Deterministic balanced binary tree reduction (worker-count invariant)."
    );
    let _ = writeln!(out, "    let mut level: Vec<{elem_ty}> = leaf_partials;");
    let _ = writeln!(out, "    while level.len() > 1 {{");
    let _ = writeln!(
        out,
        "        let mut next_level: Vec<{elem_ty}> = Vec::with_capacity(level.len().div_ceil(2));"
    );
    let _ = writeln!(out, "        let mut idx: usize = 0;");
    let _ = writeln!(out, "        while idx + 1 < level.len() {{");
    let _ = writeln!(out, "            let lhs = level[idx];");
    let _ = writeln!(out, "            let rhs = level[idx + 1];");
    let _ = writeln!(out, "            next_level.push({combine});");
    let _ = writeln!(out, "            idx += 2;");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        if idx < level.len() {{");
    let _ = writeln!(out, "            next_level.push(level[idx]);");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        level = next_level;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    level[0]");
    let _ = writeln!(out, "}}");

    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn pure_candidate(
        fn_name: &str,
        estimated_len: usize,
        reduction_op: ReductionOp,
        per_elem_cycles: u64,
    ) -> AutoParCandidate {
        AutoParCandidate {
            fn_name: fn_name.to_string(),
            is_zone_a_pure: true,
            has_effects: false,
            estimated_len,
            reduction_op,
            per_elem_cycles,
        }
    }

    #[test]
    fn test_bit_exact_determinism_across_1_4_8_64_cores() {
        let cand = pure_candidate("sum_telemetry", 10_000, ReductionOp::IntAdd, 24);
        let worker_counts = [1_usize, 4, 8, 64];
        let plans: Vec<AutoParPlan> = worker_counts
            .iter()
            .map(|&w| plan_deterministic_auto_parallel(&cand, w))
            .collect();

        assert_eq!(plans[0].decision, AutoParDecision::SingleThreadTreeReduce);
        assert_eq!(plans[1].decision, AutoParDecision::ParallelTreeReduce);
        assert_eq!(plans[2].decision, AutoParDecision::ParallelTreeReduce);
        assert_eq!(plans[3].decision, AutoParDecision::ParallelTreeReduce);

        let baseline = &plans[0];
        assert_eq!(baseline.chunk_size, CANONICAL_CHUNK_SIZE);
        assert_eq!(baseline.chunks.len(), 10);
        assert_eq!(baseline.tree_schedule.depth, 4);

        for plan in &plans[1..] {
            assert_eq!(plan.chunk_size, baseline.chunk_size);
            assert_eq!(plan.chunks, baseline.chunks);
            assert_eq!(plan.tree_schedule, baseline.tree_schedule);
            assert_eq!(
                plan.determinism_fingerprint,
                baseline.determinism_fingerprint
            );
        }

        // Verify bit-exact numeric parity across all worker counts and reversed completion order.
        let mut data = Vec::with_capacity(10_000);
        for i in 0_i64..10_000 {
            data.push(i.wrapping_mul(31).wrapping_sub(17_000));
        }

        let expected = evaluate_tree_reduction_i64(&data, &plans[0], None);
        assert!(expected.is_some());
        for plan in &plans {
            let normal = evaluate_tree_reduction_i64(&data, plan, None);
            let reversed_workers: Vec<usize> = (0..plan.effective_workers).rev().collect();
            let reversed = evaluate_tree_reduction_i64(&data, plan, Some(&reversed_workers));
            assert_eq!(normal, expected);
            assert_eq!(reversed, expected);
        }
    }

    #[test]
    fn test_fail_closed_rejects_impure_zone_and_effects() {
        let mut impure = pure_candidate("zone_b_sum", 16_384, ReductionOp::IntAdd, 32);
        impure.is_zone_a_pure = false;
        let impure_plan = plan_deterministic_auto_parallel(&impure, 8);
        assert_eq!(
            impure_plan.decision,
            AutoParDecision::SequentialFallback(RejectReason::NotZoneAPure)
        );
        assert_eq!(impure_plan.reject_reason, Some(RejectReason::NotZoneAPure));
        assert_eq!(impure_plan.effective_workers, 1);

        let mut effectful = pure_candidate("audit_sum", 16_384, ReductionOp::IntAdd, 32);
        effectful.has_effects = true;
        let eff_plan = plan_deterministic_auto_parallel(&effectful, 8);
        assert_eq!(
            eff_plan.decision,
            AutoParDecision::SequentialFallback(RejectReason::HasEffects)
        );
        assert_eq!(eff_plan.reject_reason, Some(RejectReason::HasEffects));
        assert!(!eff_plan.uses_multi_thread_dispatch());

        // When both impure and effectful, both reasons are recorded in canonical order.
        let mut both = pure_candidate("impure_eff", 16_384, ReductionOp::IntAdd, 32);
        both.is_zone_a_pure = false;
        both.has_effects = true;
        let both_plan = plan_deterministic_auto_parallel(&both, 16);
        assert_eq!(
            both_plan.all_reject_reasons,
            vec![RejectReason::NotZoneAPure, RejectReason::HasEffects]
        );
    }

    #[test]
    fn test_fail_closed_rejects_non_associative_op() {
        let cand = pure_candidate("stateful_sub", 32_768, ReductionOp::NonAssociative, 64);
        let plan = plan_deterministic_auto_parallel(&cand, 16);
        assert_eq!(
            plan.decision,
            AutoParDecision::SequentialFallback(RejectReason::NonAssociativeOp)
        );
        assert_eq!(plan.reject_reason, Some(RejectReason::NonAssociativeOp));
        assert_eq!(plan.effective_workers, 1);

        let emitted = emit_deterministic_tree_reduce_rust0(&plan);
        assert!(emitted.contains("// @spec(OPT-AUTO-PARALLEL-DET)"));
        assert!(emitted.contains("SequentialFallback(NonAssociativeOp)"));
        assert!(emitted.contains("pub fn stateful_sub_seq_fold<F: FnMut(i64, i64) -> i64>"));
        assert!(!emitted.contains("std::thread::scope"));
    }

    #[test]
    fn test_threshold_gates_reject_small_len_and_low_cycle_work() {
        // Below MIN_PARALLEL_LEN (4_095 < 4_096) even with high cycles/elem.
        let small_len = pure_candidate("tiny_slice", 4_095, ReductionOp::IntAdd, 1_000);
        let small_plan = plan_deterministic_auto_parallel(&small_len, 8);
        assert_eq!(
            small_plan.decision,
            AutoParDecision::SequentialFallback(RejectReason::BelowMinLength)
        );

        // Meets MIN_PARALLEL_LEN (4_096) but total cycles (4_096 * 15 = 61_440) < 65_536.
        let low_cycles = pure_candidate("cheap_map", 4_096, ReductionOp::IntMin, 15);
        let low_plan = plan_deterministic_auto_parallel(&low_cycles, 8);
        assert_eq!(
            low_plan.decision,
            AutoParDecision::SequentialFallback(RejectReason::BelowCycleThreshold)
        );
        assert_eq!(low_plan.total_estimated_cycles, 61_440);

        // Exact boundary (4_096 * 16 = 65_536) passes both gates.
        let exact_boundary = pure_candidate("boundary_min", 4_096, ReductionOp::IntMin, 16);
        let boundary_plan = plan_deterministic_auto_parallel(&exact_boundary, 8);
        assert_eq!(boundary_plan.decision, AutoParDecision::ParallelTreeReduce);
        assert_eq!(boundary_plan.chunks.len(), 4);
        assert_eq!(boundary_plan.effective_workers, 4);
    }

    #[test]
    fn test_balanced_binary_tree_handles_odd_chunk_counts() {
        // 5 chunks of 1_024 -> 5_120 elements:
        // Level 1: (0,1)->0, (2,3)->1, (4,None)->2
        // Level 2: (0,1)->0, (2,None)->1
        // Level 3: (0,1)->0
        let cand = pure_candidate("odd_chunks_max", 5_120, ReductionOp::IntMax, 20);
        let plan = plan_deterministic_auto_parallel(&cand, 8);
        assert_eq!(plan.decision, AutoParDecision::ParallelTreeReduce);
        assert_eq!(plan.chunks.len(), 5);
        assert_eq!(plan.effective_workers, 5);
        assert_eq!(plan.tree_schedule.depth, 3);
        assert_eq!(plan.tree_schedule.steps.len(), 6);
        assert_eq!(plan.tree_schedule.steps[2].right_node, None);
        assert_eq!(plan.tree_schedule.steps[4].right_node, None);
        assert_eq!(plan.tree_schedule.steps[5].right_node, Some(1));

        let mut data = vec![-100_i64; 5_120];
        data[5_119] = 999_999;
        let single_plan = plan_deterministic_auto_parallel(&cand, 1);
        assert_eq!(
            evaluate_tree_reduction_i64(&data, &plan, None),
            Some(999_999)
        );
        assert_eq!(
            evaluate_tree_reduction_i64(&data, &single_plan, None),
            Some(999_999)
        );
    }

    #[test]
    fn test_bool_and_int_ops_parity_across_all_associative_variants() {
        let int_ops = [
            ReductionOp::IntAdd,
            ReductionOp::IntMul,
            ReductionOp::IntMin,
            ReductionOp::IntMax,
        ];
        let mut int_data = Vec::with_capacity(4_500);
        for i in 0_i64..4_500 {
            int_data.push((i % 7) + 1);
        }

        for op in int_ops {
            let cand = pure_candidate("int_op_check", 4_500, op, 32);
            let p1 = plan_deterministic_auto_parallel(&cand, 1);
            let p4 = plan_deterministic_auto_parallel(&cand, 4);
            let p64 = plan_deterministic_auto_parallel(&cand, 64);
            assert_eq!(p1.determinism_fingerprint, p4.determinism_fingerprint);
            assert_eq!(p4.determinism_fingerprint, p64.determinism_fingerprint);
            let r1 = evaluate_tree_reduction_i64(&int_data, &p1, None);
            let r64 = evaluate_tree_reduction_i64(&int_data, &p64, None);
            assert_eq!(r1, r64);
        }

        let bool_ops = [ReductionOp::BoolAnd, ReductionOp::BoolOr];
        let mut bool_data = vec![true; 4_200];
        bool_data[3_333] = false;
        for op in bool_ops {
            let cand = pure_candidate("bool_op_check", 4_200, op, 32);
            let p1 = plan_deterministic_auto_parallel(&cand, 1);
            let p8 = plan_deterministic_auto_parallel(&cand, 8);
            assert_eq!(p1.determinism_fingerprint, p8.determinism_fingerprint);
            assert_eq!(
                evaluate_tree_reduction_bool(&bool_data, &p1),
                evaluate_tree_reduction_bool(&bool_data, &p8)
            );
        }
    }

    #[test]
    fn test_emit_rust0_parallel_and_single_thread_and_sanitization() {
        let cand = pure_candidate("pkg::metrics-sum", 8_192, ReductionOp::IntAdd, 20);
        let par_plan = plan_deterministic_auto_parallel(&cand, 8);
        let par_code = emit_deterministic_tree_reduce_rust0(&par_plan);

        assert!(par_code.contains("// @spec(OPT-AUTO-PARALLEL-DET)"));
        assert!(par_code.contains("pub fn pkg__metrics_sum_tree_reduce(input: &[i64]) -> i64"));
        assert!(par_code.contains("const CHUNK_SIZE: usize = 1024;"));
        assert!(par_code.contains("std::thread::scope(|scope| {"));
        assert!(par_code.contains("while level.len() > 1 {"));
        assert!(par_code.contains("lhs.wrapping_add(rhs)"));

        let single_plan = plan_deterministic_auto_parallel(&cand, 1);
        let single_code = emit_deterministic_tree_reduce_rust0(&single_plan);
        assert!(single_code.contains("SingleThreadTreeReduce"));
        assert!(!single_code.contains("std::thread::scope"));
        assert!(single_code.contains("const CHUNK_SIZE: usize = 1024;"));
        assert!(single_code.contains("while level.len() > 1 {"));
    }

    #[test]
    fn test_batch_summary_and_zero_worker_clamping() {
        let candidates = vec![
            pure_candidate("par_ok", 8_192, ReductionOp::IntAdd, 20),
            pure_candidate("too_small", 512, ReductionOp::IntAdd, 200),
            AutoParCandidate {
                fn_name: "has_io".to_string(),
                is_zone_a_pure: true,
                has_effects: true,
                estimated_len: 16_384,
                reduction_op: ReductionOp::IntAdd,
                per_elem_cycles: 40,
            },
        ];

        let batch = plan_batch_auto_parallel(&candidates, 4);
        assert_eq!(batch.plans.len(), 3);
        assert!(batch.parallelized_fns.contains("par_ok"));
        assert_eq!(
            batch.rejection_counts.get(&RejectReason::BelowMinLength),
            Some(&1)
        );
        assert_eq!(
            batch.rejection_counts.get(&RejectReason::HasEffects),
            Some(&1)
        );

        // Zero workers clamps safely to 1 without panicking.
        let zero_plan = plan_deterministic_auto_parallel(&candidates[0], 0);
        assert_eq!(zero_plan.effective_workers, 1);
        assert_eq!(zero_plan.decision, AutoParDecision::SingleThreadTreeReduce);
    }
}
