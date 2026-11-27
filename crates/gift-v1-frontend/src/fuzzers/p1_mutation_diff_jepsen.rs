// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave Z Track 9 — Orthogonal Verification Dimensions #43–#46.
//!
//! `@spec(MUTATION-DIFF-JEPSEN-50DIM)`
//!
//! Pure `std` + `serde` Rust 2024 implementation aligned with Gift's deterministic
//! simulation conventions (`SplitMix64`, FNV-1a canonical digests, `BTreeMap`/`BTreeSet`
//! ordered collections, zero floating-point arithmetic, zero `unsafe`, +0 language keywords).
//!
//! # Locked World-SOTA Minimal Pareto-Optimal Designs
//!
//! ## Dimension #43 — Targeted Mutation Testing Gate
//! - **Objective**: Maximize fault-detection power on the minimal Trusted Computing Base
//!   (`gift-kernel-checker` and `gift-verifier`) without whole-workspace mutation bloat.
//! - **Pareto Design**: Fixed-point basis-point kill-rate accounting (`kill_rate_bps = killed * 10_000 / effective`)
//!   with explicit `Equivalent` mutant accounting (mandatory non-empty proof/justification
//!   and bounded equivalent-mutant ratio ceiling to prevent equivalent laundering), duplicate
//!   ID rejection, and per-crate floor enforcement (`>= 8_500` bps = 85.00%).
//!
//! ## Dimension #44 — Property-Test Automatic Counterexample Shrinking
//! - **Objective**: Reduce long failing DST/fuzzer traces to minimal, deterministic,
//!   bug-preserving reproducible counterexamples with zero search nondeterminism.
//! - **Pareto Design**: Two-phase deterministic reducer: (1) Zeller's `ddmin` delta-debugging
//!   (`O(k log N)` oracle calls) enforcing exact `failure_tag` preservation to prevent bug drift,
//!   followed by (2) binary-search payload magnitude shrinking toward `0` and 1-minimality
//!   verification. Minimized witnesses are deduplicated in `RegressionSeedVault` keyed by
//!   canonical FNV-1a trace fingerprint.
//!
//! ## Dimension #45 — Three-Way Differential Oracle (VM vs `rustc -O3` vs `wasm32/wasmtime`)
//! - **Objective**: Detect silent miscompilations, ABI drift, or backend semantic divergence
//!   across `GiftVm`, `RustcO3Native`, and `Wasm32Wasmtime`.
//! - **Pareto Design**: Canonical FNV-1a semantic digest over `(ExecutionStatus, canonical_value_bytes,
//!   stdout_bytes, effect_log, state_digest)` (excluding non-semantic fuel telemetry). Classifies
//!   outcomes into `BitExactAgreement`, `SingleBackendOutlier` (pinpointing the exact buggy backend
//!   with field-level diffs), or `ThreeWaySplit`.
//!
//! ## Dimension #46 — Jepsen Asymmetric Partition, Negative Clock Jump & Linearizability Verifier
//! - **Objective**: Exercise distributed consensus/register invariants under unidirectional link
//!   asymmetry and backward wall-clock jumps, and decide linearizability of concurrent histories.
//! - **Pareto Design**:
//!   1. `AsymmetricPartitionSchedule`: `SplitMix64`-driven directed `(from_node, to_node)` drop
//!      windows (allowing `A -> B` drops while `B -> A` delivers) plus negative wall-clock jump
//!      events (`delta_ms < 0`) queried in `O(log N)` via `BTreeMap`/`BTreeSet`.
//!   2. `verify_register_linearizability`: Porcupine/Wing-Gong memoized DFS over `(BitSet, i128)`
//!      states using the exact `O(N)` real-time precedence frontier (`invoke_time <= min_unlinearized_return`),
//!      supporting `Write`, `Read`, `Cas`, Herlihy-Wing incomplete in-flight operations, arbitrary
//!      history lengths via growable `BitSet`, and bounded state-space budgets.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ============================================================================
// Shared Deterministic Primitives (Aligned with dst_1000_harness & test_dst_runner)
// ============================================================================

/// Domain separation salt for deriving fault schedules from a simulation seed.
const FAULT_SCHEDULE_SALT: u64 = 0xD6E8_FEB8_6659_FD93;

/// FNV-1a 64-bit offset basis (matches `dst_1000_harness.rs`).
const FNV1A_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;

/// FNV-1a 64-bit prime (matches `dst_1000_harness.rs`).
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01B3;

/// Default minimum mutation kill-rate threshold in basis points (85.00%).
pub const DEFAULT_MIN_KILL_RATE_BPS: u32 = 8_500;

/// Default maximum equivalent-mutant ratio in basis points (10.00%).
pub const DEFAULT_MAX_EQUIVALENT_RATIO_BPS: u32 = 1_000;

/// Default state exploration budget for the Porcupine linearizability DFS.
pub const DEFAULT_LINEARIZABILITY_STATE_BUDGET: usize = 100_000;

/// Deterministic 64-bit SplitMix64 pseudorandom number generator.
///
/// Bit-exact across all target architectures; uses strictly wrapping integer arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Initializes a `SplitMix64` stream from an arbitrary 64-bit `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advances the generator and returns the next deterministic `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic integer in `[0, upper_exclusive)`.
    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            return 0;
        }
        self.next_u64() % upper_exclusive
    }

    /// Returns a deterministic `i64` in the inclusive range `[low, high]`.
    pub fn next_i64_inclusive(&mut self, low: i64, high: i64) -> i64 {
        if low >= high {
            return low;
        }
        let span = (i128::from(high) - i128::from(low) + 1) as u128;
        let sample = u128::from(self.next_u64());
        let offset = if span == (1u128 << 64) {
            sample
        } else {
            sample % span
        };
        (i128::from(low) + (offset as i128)) as i64
    }

    /// Returns `true` with exact integer probability `bps / 10_000`.
    pub fn chance_bps(&mut self, bps: u16) -> bool {
        if bps == 0 {
            return false;
        }
        if bps >= 10_000 {
            return true;
        }
        self.next_range(10_000) < u64::from(bps)
    }

    /// Derives a deterministic child stream mixed with `domain_tag`.
    #[must_use]
    pub fn fork(&self, domain_tag: u64) -> Self {
        let mut mixer = Self::new(self.state ^ domain_tag);
        let derived = mixer.next_u64();
        Self::new(derived)
    }

    /// Returns the internal state word for diagnostics or checkpointing.
    #[must_use]
    pub const fn state(&self) -> u64 {
        self.state
    }
}

/// Incremental deterministic FNV-1a 64-bit hasher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fnv1a64 {
    state: u64,
}

impl Fnv1a64 {
    const fn new() -> Self {
        Self {
            state: FNV1A_OFFSET_BASIS,
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(FNV1A_PRIME);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_be_bytes());
    }

    fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_be_bytes());
    }

    fn write_i128(&mut self, value: i128) {
        self.write_bytes(&value.to_be_bytes());
    }

    fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    const fn finish(self) -> u64 {
        self.state
    }
}

// ============================================================================
// Dimension #43: Targeted Mutation Testing Gate
// ============================================================================

/// Mutation operator classes applied to TCB crates (`gift-kernel-checker`, `gift-verifier`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MutationOperator {
    /// Off-by-one boundary perturbation (`<` <-> `<=`, `+1` <-> `-1`).
    BoundaryOffByOne,
    /// Logical negation of boolean predicate or condition.
    BooleanNegation,
    /// Inversion of security/proof guard (`if cond` -> `if !cond`).
    GuardInversion,
    /// Deletion or fallback collapse of a pattern-match arm.
    MatchArmDeletion,
    /// Arithmetic operator swap (`+` <-> `-`, `*` <-> `/`).
    ArithmeticOpSwap,
    /// Premature early-return bypass of a verification check.
    ReturnEarlyBypass,
}

/// Execution outcome of a single injected mutant against the test suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MutantOutcome {
    /// Mutant was detected and rejected by at least one test case.
    Killed { killed_by_test: String },
    /// Mutant escaped detection by all tests (security/soundness gap).
    Survived,
    /// Mutant is semantically equivalent to the original program; requires explicit justification.
    Equivalent { justification: String },
    /// Mutant triggered non-termination / execution timeout.
    Timeout,
    /// Mutant failed to compile or violated static type invariants (excluded from denominator).
    Unviable,
}

/// Structured record for a single mutation test instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutantRecord {
    pub mutant_id: String,
    pub crate_name: String,
    pub file_path: String,
    pub line: u32,
    pub operator: MutationOperator,
    pub outcome: MutantOutcome,
}

/// Policy specification for the targeted mutation testing gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutationTargetSpec {
    /// Required TCB crates that must be covered and independently satisfy `min_kill_rate_bps`.
    pub target_crates: BTreeSet<String>,
    /// Minimum kill-rate threshold in basis points (`8_500` = 85.00%).
    pub min_kill_rate_bps: u32,
    /// Maximum allowed share of `Equivalent` mutants out of viable mutants in basis points.
    pub max_equivalent_ratio_bps: u32,
    /// Whether `Timeout` outcomes count as killed mutants.
    pub count_timeout_as_killed: bool,
    /// Minimum effective mutants required overall for a non-vacuous gate pass.
    pub min_effective_mutants: usize,
}

impl MutationTargetSpec {
    /// Returns the canonical Gift TCB mutation gate targeting `gift-kernel-checker`
    /// and `gift-verifier` with a >=85% (`8_500` bps) kill-rate floor and <=10%
    /// equivalent-mutant ratio ceiling.
    #[must_use]
    pub fn tcb_default() -> Self {
        let mut target_crates = BTreeSet::new();
        target_crates.insert("gift-kernel-checker".to_owned());
        target_crates.insert("gift-verifier".to_owned());
        Self {
            target_crates,
            min_kill_rate_bps: DEFAULT_MIN_KILL_RATE_BPS,
            max_equivalent_ratio_bps: DEFAULT_MAX_EQUIVALENT_RATIO_BPS,
            count_timeout_as_killed: true,
            min_effective_mutants: 1,
        }
    }
}

/// Per-crate mutation testing metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrateMutationStats {
    pub crate_name: String,
    pub total: usize,
    pub killed: usize,
    pub survived: usize,
    pub equivalent: usize,
    pub timeout: usize,
    pub unviable: usize,
    pub effective: usize,
    pub kill_rate_bps: u32,
}

impl CrateMutationStats {
    fn new(crate_name: String) -> Self {
        Self {
            crate_name,
            total: 0,
            killed: 0,
            survived: 0,
            equivalent: 0,
            timeout: 0,
            unviable: 0,
            effective: 0,
            kill_rate_bps: 0,
        }
    }
}

/// Deterministic evaluation report for the targeted mutation testing gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutationRunReport {
    pub target_spec: MutationTargetSpec,
    pub per_crate: BTreeMap<String, CrateMutationStats>,
    pub total_mutants: usize,
    pub effective_mutants: usize,
    pub killed_mutants: usize,
    pub survived_mutants: usize,
    pub equivalent_mutants: usize,
    pub timeout_mutants: usize,
    pub unviable_mutants: usize,
    pub overall_kill_rate_bps: u32,
    pub equivalent_ratio_bps: u32,
    pub surviving_mutant_ids: Vec<String>,
    pub unjustified_equivalent_ids: Vec<String>,
    pub gate_passed: bool,
    pub failure_reasons: Vec<String>,
}

/// Computes exact integer basis points (`numerator * 10_000 / denominator`),
/// returning `0` when `denominator == 0`.
fn compute_bps(numerator: usize, denominator: usize) -> u32 {
    if denominator == 0 {
        return 0;
    }
    let scaled = (numerator as u128).saturating_mul(10_000) / (denominator as u128);
    scaled.min(10_000) as u32
}

/// Evaluates a batch of mutation test records against `spec`.
///
/// Only mutants belonging to `spec.target_crates` contribute to the TCB gate
/// denominator. Enforces duplicate-ID rejection, mandatory justifications on
/// `Equivalent` mutants, bounded equivalent-mutant ratio, non-vacuous coverage
/// for every target crate, and `>= spec.min_kill_rate_bps` both overall and per crate.
#[must_use]
pub fn evaluate_mutation_gate(
    spec: &MutationTargetSpec,
    records: &[MutantRecord],
) -> MutationRunReport {
    let mut per_crate: BTreeMap<String, CrateMutationStats> = BTreeMap::new();
    for crate_name in &spec.target_crates {
        per_crate.insert(
            crate_name.clone(),
            CrateMutationStats::new(crate_name.clone()),
        );
    }

    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    let mut duplicate_ids: Vec<String> = Vec::new();
    let mut surviving_mutant_ids: Vec<String> = Vec::new();
    let mut unjustified_equivalent_ids: Vec<String> = Vec::new();

    let mut total_mutants: usize = 0;
    let mut killed_mutants: usize = 0;
    let mut survived_mutants: usize = 0;
    let mut equivalent_mutants: usize = 0;
    let mut timeout_mutants: usize = 0;
    let mut unviable_mutants: usize = 0;

    for record in records {
        if !spec.target_crates.contains(&record.crate_name) {
            continue;
        }
        if !seen_ids.insert(record.mutant_id.clone()) {
            duplicate_ids.push(record.mutant_id.clone());
            continue;
        }

        let stats = per_crate
            .entry(record.crate_name.clone())
            .or_insert_with(|| CrateMutationStats::new(record.crate_name.clone()));

        total_mutants += 1;
        stats.total += 1;

        match &record.outcome {
            MutantOutcome::Killed { .. } => {
                killed_mutants += 1;
                stats.killed += 1;
            }
            MutantOutcome::Survived => {
                survived_mutants += 1;
                stats.survived += 1;
                surviving_mutant_ids.push(record.mutant_id.clone());
            }
            MutantOutcome::Equivalent { justification } => {
                equivalent_mutants += 1;
                stats.equivalent += 1;
                if justification.trim().is_empty() {
                    unjustified_equivalent_ids.push(record.mutant_id.clone());
                }
            }
            MutantOutcome::Timeout => {
                timeout_mutants += 1;
                stats.timeout += 1;
                if spec.count_timeout_as_killed {
                    killed_mutants += 1;
                    stats.killed += 1;
                } else {
                    survived_mutants += 1;
                    stats.survived += 1;
                    surviving_mutant_ids.push(record.mutant_id.clone());
                }
            }
            MutantOutcome::Unviable => {
                unviable_mutants += 1;
                stats.unviable += 1;
            }
        }
    }

    let effective_mutants = killed_mutants + survived_mutants;
    let viable_mutants = effective_mutants + equivalent_mutants;
    let overall_kill_rate_bps = compute_bps(killed_mutants, effective_mutants);
    let equivalent_ratio_bps = compute_bps(equivalent_mutants, viable_mutants);

    let mut failure_reasons: Vec<String> = Vec::new();

    if !duplicate_ids.is_empty() {
        failure_reasons.push(format!(
            "duplicate mutant IDs detected: {}",
            duplicate_ids.join(", ")
        ));
    }

    if !unjustified_equivalent_ids.is_empty() {
        failure_reasons.push(format!(
            "equivalent mutants missing justification: {}",
            unjustified_equivalent_ids.join(", ")
        ));
    }

    if equivalent_ratio_bps > spec.max_equivalent_ratio_bps {
        failure_reasons.push(format!(
            "equivalent-mutant ratio {equivalent_ratio_bps} bps exceeds cap {} bps",
            spec.max_equivalent_ratio_bps
        ));
    }

    if effective_mutants < spec.min_effective_mutants {
        failure_reasons.push(format!(
            "effective mutants ({effective_mutants}) below minimum required ({})",
            spec.min_effective_mutants
        ));
    }

    if overall_kill_rate_bps < spec.min_kill_rate_bps {
        failure_reasons.push(format!(
            "overall kill rate {overall_kill_rate_bps} bps below threshold {} bps",
            spec.min_kill_rate_bps
        ));
    }

    for (crate_name, stats) in &mut per_crate {
        stats.effective = stats.killed + stats.survived;
        stats.kill_rate_bps = compute_bps(stats.killed, stats.effective);
        if stats.effective == 0 {
            failure_reasons.push(format!(
                "target crate `{crate_name}` has 0 effective mutants"
            ));
        } else if stats.kill_rate_bps < spec.min_kill_rate_bps {
            failure_reasons.push(format!(
                "target crate `{crate_name}` kill rate {} bps below threshold {} bps",
                stats.kill_rate_bps, spec.min_kill_rate_bps
            ));
        }
    }

    let gate_passed = failure_reasons.is_empty();

    MutationRunReport {
        target_spec: spec.clone(),
        per_crate,
        total_mutants,
        effective_mutants,
        killed_mutants,
        survived_mutants,
        equivalent_mutants,
        timeout_mutants,
        unviable_mutants,
        overall_kill_rate_bps,
        equivalent_ratio_bps,
        surviving_mutant_ids,
        unjustified_equivalent_ids,
        gate_passed,
        failure_reasons,
    }
}

// ============================================================================
// Dimension #44: Property-Test Automatic Counterexample Shrinking
// ============================================================================

/// A single replayable step in a DST or fuzzer execution trace.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TraceStep {
    pub step_index: u64,
    pub action_kind: String,
    pub actor_id: u32,
    pub payload: i128,
    pub fault_tag: Option<String>,
}

/// Deterministic, shrinkable execution trace bound to a DST/fuzzer seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShrinkableTrace {
    pub seed: u64,
    pub steps: Vec<TraceStep>,
}

impl ShrinkableTrace {
    /// Creates a new `ShrinkableTrace` from `seed` and `steps`.
    #[must_use]
    pub fn new(seed: u64, steps: Vec<TraceStep>) -> Self {
        Self { seed, steps }
    }

    /// Number of steps in the trace.
    #[must_use]
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Returns `true` if the trace contains zero steps.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Computes a deterministic canonical FNV-1a fingerprint over the trace's
    /// structural steps (independent of `seed`, so identical minimized counterexamples
    /// discovered from different seeds deduplicate cleanly).
    #[must_use]
    pub fn canonical_fingerprint(&self, failure_tag: &str) -> u64 {
        let mut hasher = Fnv1a64::new();
        hasher.write_str("GIFT-TRACE-FP-V1");
        hasher.write_str(failure_tag);
        hasher.write_u64(self.steps.len() as u64);
        for step in &self.steps {
            hasher.write_str(&step.action_kind);
            hasher.write_u32(step.actor_id);
            hasher.write_i128(step.payload);
            match &step.fault_tag {
                Some(tag) => {
                    hasher.write_bytes(&[1]);
                    hasher.write_str(tag);
                }
                None => hasher.write_bytes(&[0]),
            }
        }
        hasher.finish()
    }
}

/// Outcome of running deterministic delta-debugging counterexample shrinking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShrinkReport {
    pub original_seed: u64,
    pub original_len: usize,
    pub minimized_len: usize,
    pub evaluations: usize,
    pub failure_tag: String,
    pub is_one_minimal: bool,
    pub minimized: ShrinkableTrace,
}

/// Deterministically shrinks a failing `ShrinkableTrace` to a 1-minimal counterexample
/// using Zeller's `ddmin` algorithm followed by binary-search payload reduction toward `0`.
///
/// The predicate `fails_with` returns `Some(failure_tag)` when the candidate trace reproduces
/// a failure, or `None` when it passes. Shrinking strictly preserves the initial `failure_tag`
/// so reduction cannot silently drift into an unrelated bug.
///
/// Returns `None` if `trace` does not fail initially.
pub fn shrink_counterexample<F>(
    trace: &ShrinkableTrace,
    mut fails_with: F,
) -> Option<ShrinkReport>
where
    F: FnMut(&ShrinkableTrace) -> Option<String>,
{
    let mut evaluations: usize = 1;
    let initial_tag = fails_with(trace)?;
    let original_len = trace.len();

    let mut current = trace.steps.clone();
    let seed = trace.seed;

    // Phase 1: Zeller's ddmin structural minimization.
    let mut n: usize = 2;
    while current.len() >= 2 {
        let len = current.len();
        let granularity = n.min(len);
        let chunk_size = len.div_ceil(granularity);
        let mut reduced = false;

        // First try keeping a single chunk (aggressive prefix/slice collapse).
        let mut idx = 0;
        while idx < len {
            let end = (idx + chunk_size).min(len);
            if end - idx < len {
                let candidate = ShrinkableTrace {
                    seed,
                    steps: current[idx..end].to_vec(),
                };
                evaluations += 1;
                if fails_with(&candidate).as_deref() == Some(initial_tag.as_str()) {
                    current = candidate.steps;
                    n = 2;
                    reduced = true;
                    break;
                }
            }
            idx = end;
        }
        if reduced {
            continue;
        }

        // Next try removing each chunk (complement reduction).
        let mut start = 0;
        while start < len {
            let end = (start + chunk_size).min(len);
            let mut complement = Vec::with_capacity(len - (end - start));
            complement.extend_from_slice(&current[..start]);
            complement.extend_from_slice(&current[end..]);
            let candidate = ShrinkableTrace {
                seed,
                steps: complement,
            };
            evaluations += 1;
            if fails_with(&candidate).as_deref() == Some(initial_tag.as_str()) {
                current = candidate.steps;
                n = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
            start = end;
        }

        if !reduced {
            if granularity >= len {
                break;
            }
            n = granularity.saturating_mul(2).min(len);
        }
    }

    // Check if even the empty trace fails (0-step counterexample).
    if current.len() == 1 {
        let empty_candidate = ShrinkableTrace {
            seed,
            steps: Vec::new(),
        };
        evaluations += 1;
        if fails_with(&empty_candidate).as_deref() == Some(initial_tag.as_str()) {
            current.clear();
        }
    }

    // Phase 2: Deterministic payload magnitude reduction toward 0 via binary search.
    for pos in 0..current.len() {
        let orig_payload = current[pos].payload;
        if orig_payload == 0 {
            continue;
        }

        // Fast check for payload == 0.
        current[pos].payload = 0;
        let zero_candidate = ShrinkableTrace {
            seed,
            steps: current.clone(),
        };
        evaluations += 1;
        if fails_with(&zero_candidate).as_deref() == Some(initial_tag.as_str()) {
            continue;
        }

        // Binary search between 0 (passes) and orig_payload (fails).
        let mut lo: i128 = 0;
        let mut hi: i128 = orig_payload;
        while lo.abs_diff(hi) > 1 {
            let mid = lo + (hi - lo) / 2;
            current[pos].payload = mid;
            let candidate = ShrinkableTrace {
                seed,
                steps: current.clone(),
            };
            evaluations += 1;
            if fails_with(&candidate).as_deref() == Some(initial_tag.as_str()) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        current[pos].payload = hi;
    }

    // Phase 3: Certify 1-minimality (no single step can be removed while keeping failure).
    let mut is_one_minimal = true;
    for remove_idx in 0..current.len() {
        let mut probe = Vec::with_capacity(current.len() - 1);
        probe.extend_from_slice(&current[..remove_idx]);
        probe.extend_from_slice(&current[remove_idx + 1..]);
        let candidate = ShrinkableTrace { seed, steps: probe };
        evaluations += 1;
        if fails_with(&candidate).as_deref() == Some(initial_tag.as_str()) {
            is_one_minimal = false;
            break;
        }
    }

    let minimized = ShrinkableTrace {
        seed,
        steps: current,
    };

    Some(ShrinkReport {
        original_seed: seed,
        original_len,
        minimized_len: minimized.len(),
        evaluations,
        failure_tag: initial_tag,
        is_one_minimal,
        minimized,
    })
}

/// Stored minimized counterexample entry in `RegressionSeedVault`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegressionVaultEntry {
    pub fingerprint: u64,
    pub original_seed: u64,
    pub failure_tag: String,
    pub original_len: usize,
    pub minimized_trace: ShrinkableTrace,
}

/// Deterministic regression corpus deduplicating minimized counterexamples by fingerprint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegressionSeedVault {
    entries: BTreeMap<u64, RegressionVaultEntry>,
}

impl RegressionSeedVault {
    /// Creates an empty `RegressionSeedVault`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Inserts a minimized counterexample from `report` if its canonical fingerprint
    /// is not yet present. Returns `true` if newly inserted, `false` if deduplicated.
    pub fn record_shrunk(&mut self, report: &ShrinkReport) -> bool {
        let fingerprint = report.minimized.canonical_fingerprint(&report.failure_tag);
        if self.entries.contains_key(&fingerprint) {
            return false;
        }
        self.entries.insert(
            fingerprint,
            RegressionVaultEntry {
                fingerprint,
                original_seed: report.original_seed,
                failure_tag: report.failure_tag.clone(),
                original_len: report.original_len,
                minimized_trace: report.minimized.clone(),
            },
        );
        true
    }

    /// Returns the number of unique regression counterexamples stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the vault is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Looks up a regression entry by canonical fingerprint in `O(log N)`.
    #[must_use]
    pub fn get(&self, fingerprint: u64) -> Option<&RegressionVaultEntry> {
        self.entries.get(&fingerprint)
    }

    /// Returns an ordered map reference of all stored regression entries.
    #[must_use]
    pub fn entries(&self) -> &BTreeMap<u64, RegressionVaultEntry> {
        &self.entries
    }

    /// Replays every stored counterexample against `oracle` and returns the fingerprints
    /// of regressions that STILL reproduce a failure.
    pub fn replay_still_failing<F>(&self, mut oracle: F) -> Vec<u64>
    where
        F: FnMut(&ShrinkableTrace) -> Option<String>,
    {
        let mut still_failing = Vec::new();
        for (&fp, entry) in &self.entries {
            if oracle(&entry.minimized_trace).is_some() {
                still_failing.push(fp);
            }
        }
        still_failing
    }
}

// ============================================================================
// Dimension #45: Three-Way Differential Oracle (VM vs rustc -O3 vs wasm32/wasmtime)
// ============================================================================

/// The three independent execution backends verified by the differential oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ExecutionBackend {
    GiftVm,
    RustcO3Native,
    Wasm32Wasmtime,
}

impl fmt::Display for ExecutionBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GiftVm => write!(f, "gift-vm"),
            Self::RustcO3Native => write!(f, "rustc-O3"),
            Self::Wasm32Wasmtime => write!(f, "wasm32-wasmtime"),
        }
    }
}

/// Canonical termination status of a program execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionStatus {
    Ok,
    Trapped { code: String },
    FuelExhausted,
}

/// Bit-exact observable outcome emitted by one execution backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleExecutionOutcome {
    pub backend: ExecutionBackend,
    pub status: ExecutionStatus,
    pub canonical_value_bytes: Vec<u8>,
    pub stdout_bytes: Vec<u8>,
    pub effect_log: Vec<String>,
    pub state_digest: u64,
    /// Diagnostic fuel metric (not part of cross-backend semantic bit-exactness).
    pub fuel_consumed: u64,
}

impl OracleExecutionOutcome {
    /// Computes the canonical FNV-1a digest over all semantically observable fields:
    /// `(status, canonical_value_bytes, stdout_bytes, effect_log, state_digest)`.
    #[must_use]
    pub fn canonical_semantic_digest(&self) -> u64 {
        let mut hasher = Fnv1a64::new();
        hasher.write_str("GIFT-3WAY-ORACLE-V1");
        match &self.status {
            ExecutionStatus::Ok => hasher.write_bytes(&[0]),
            ExecutionStatus::Trapped { code } => {
                hasher.write_bytes(&[1]);
                hasher.write_str(code);
            }
            ExecutionStatus::FuelExhausted => hasher.write_bytes(&[2]),
        }
        hasher.write_u64(self.canonical_value_bytes.len() as u64);
        hasher.write_bytes(&self.canonical_value_bytes);
        hasher.write_u64(self.stdout_bytes.len() as u64);
        hasher.write_bytes(&self.stdout_bytes);
        hasher.write_u64(self.effect_log.len() as u64);
        for entry in &self.effect_log {
            hasher.write_str(entry);
        }
        hasher.write_u64(self.state_digest);
        hasher.finish()
    }
}

/// Specific semantic field where two execution backends diverged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MismatchField {
    Status,
    CanonicalValueBytes,
    StdoutBytes,
    EffectLog,
    StateDigest,
}

/// Field-level diagnostic record of a cross-backend mismatch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendMismatch {
    pub left: ExecutionBackend,
    pub right: ExecutionBackend,
    pub field: MismatchField,
    pub detail: String,
}

/// Classification verdict returned by `verify_three_way_bit_exact`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreeWayDiffVerdict {
    /// All three backends (`gift-vm`, `rustc -O3`, `wasm32/wasmtime`) agree bit-for-bit.
    BitExactAgreement { canonical_digest: u64 },
    /// Two backends agree bit-for-bit while one backend diverges (likely backend bug).
    SingleBackendOutlier {
        outlier: ExecutionBackend,
        consensus_digest: u64,
        outlier_digest: u64,
        diffs: Vec<BackendMismatch>,
    },
    /// All three backends produced distinct observable outcomes.
    ThreeWaySplit {
        digests: BTreeMap<ExecutionBackend, u64>,
        diffs: Vec<BackendMismatch>,
    },
}

impl ThreeWayDiffVerdict {
    /// Returns `true` iff all three backends achieved bit-exact agreement.
    #[must_use]
    pub const fn is_bit_exact(&self) -> bool {
        matches!(self, Self::BitExactAgreement { .. })
    }
}

fn semantically_equal(a: &OracleExecutionOutcome, b: &OracleExecutionOutcome) -> bool {
    a.status == b.status
        && a.canonical_value_bytes == b.canonical_value_bytes
        && a.stdout_bytes == b.stdout_bytes
        && a.effect_log == b.effect_log
        && a.state_digest == b.state_digest
}

fn collect_pair_diffs(
    left: &OracleExecutionOutcome,
    right: &OracleExecutionOutcome,
    out: &mut Vec<BackendMismatch>,
) {
    if left.status != right.status {
        out.push(BackendMismatch {
            left: left.backend,
            right: right.backend,
            field: MismatchField::Status,
            detail: format!("{:?} != {:?}", left.status, right.status),
        });
    }
    if left.canonical_value_bytes != right.canonical_value_bytes {
        out.push(BackendMismatch {
            left: left.backend,
            right: right.backend,
            field: MismatchField::CanonicalValueBytes,
            detail: format!(
                "{} bytes != {} bytes",
                left.canonical_value_bytes.len(),
                right.canonical_value_bytes.len()
            ),
        });
    }
    if left.stdout_bytes != right.stdout_bytes {
        out.push(BackendMismatch {
            left: left.backend,
            right: right.backend,
            field: MismatchField::StdoutBytes,
            detail: format!(
                "{} bytes != {} bytes",
                left.stdout_bytes.len(),
                right.stdout_bytes.len()
            ),
        });
    }
    if left.effect_log != right.effect_log {
        out.push(BackendMismatch {
            left: left.backend,
            right: right.backend,
            field: MismatchField::EffectLog,
            detail: format!(
                "{} events != {} events",
                left.effect_log.len(),
                right.effect_log.len()
            ),
        });
    }
    if left.state_digest != right.state_digest {
        out.push(BackendMismatch {
            left: left.backend,
            right: right.backend,
            field: MismatchField::StateDigest,
            detail: format!("0x{:016x} != 0x{:016x}", left.state_digest, right.state_digest),
        });
    }
}

/// Verifies bit-exact canonical equivalence across `gift-vm`, `rustc -O3`, and `wasm32/wasmtime`.
#[must_use]
pub fn verify_three_way_bit_exact(
    vm: &OracleExecutionOutcome,
    rustc_o3: &OracleExecutionOutcome,
    wasm32: &OracleExecutionOutcome,
) -> ThreeWayDiffVerdict {
    let vm_eq_rust = semantically_equal(vm, rustc_o3);
    let vm_eq_wasm = semantically_equal(vm, wasm32);
    let rust_eq_wasm = semantically_equal(rustc_o3, wasm32);

    let vm_digest = vm.canonical_semantic_digest();
    let rust_digest = rustc_o3.canonical_semantic_digest();
    let wasm_digest = wasm32.canonical_semantic_digest();

    if vm_eq_rust && vm_eq_wasm {
        return ThreeWayDiffVerdict::BitExactAgreement {
            canonical_digest: vm_digest,
        };
    }

    let mut diffs = Vec::new();
    if vm_eq_rust {
        collect_pair_diffs(vm, wasm32, &mut diffs);
        return ThreeWayDiffVerdict::SingleBackendOutlier {
            outlier: wasm32.backend,
            consensus_digest: vm_digest,
            outlier_digest: wasm_digest,
            diffs,
        };
    }
    if vm_eq_wasm {
        collect_pair_diffs(vm, rustc_o3, &mut diffs);
        return ThreeWayDiffVerdict::SingleBackendOutlier {
            outlier: rustc_o3.backend,
            consensus_digest: vm_digest,
            outlier_digest: rust_digest,
            diffs,
        };
    }
    if rust_eq_wasm {
        collect_pair_diffs(rustc_o3, vm, &mut diffs);
        return ThreeWayDiffVerdict::SingleBackendOutlier {
            outlier: vm.backend,
            consensus_digest: rust_digest,
            outlier_digest: vm_digest,
            diffs,
        };
    }

    collect_pair_diffs(vm, rustc_o3, &mut diffs);
    collect_pair_diffs(vm, wasm32, &mut diffs);
    collect_pair_diffs(rustc_o3, wasm32, &mut diffs);

    let mut digests = BTreeMap::new();
    digests.insert(vm.backend, vm_digest);
    digests.insert(rustc_o3.backend, rust_digest);
    digests.insert(wasm32.backend, wasm_digest);

    ThreeWayDiffVerdict::ThreeWaySplit { digests, diffs }
}

/// Evaluates a named corpus of three-way execution outcomes in deterministic key order.
#[must_use]
pub fn verify_three_way_corpus(
    cases: &[(
        String,
        OracleExecutionOutcome,
        OracleExecutionOutcome,
        OracleExecutionOutcome,
    )],
) -> BTreeMap<String, ThreeWayDiffVerdict> {
    let mut verdicts = BTreeMap::new();
    for (case_name, vm, rustc_o3, wasm32) in cases {
        verdicts.insert(
            case_name.clone(),
            verify_three_way_bit_exact(vm, rustc_o3, wasm32),
        );
    }
    verdicts
}

// ============================================================================
// Dimension #46: Jepsen Asymmetric Partition, Negative Clock Jump & Linearizability
// ============================================================================

/// Directed network link `from_node -> to_node` for asymmetric partition modeling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DirectedLink {
    pub from_node: u32,
    pub to_node: u32,
}

/// Unidirectional packet-drop window active on `[start_step, end_step_exclusive)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnidirectionalDropWindow {
    pub link: DirectedLink,
    pub start_step: u64,
    pub end_step_exclusive: u64,
}

/// Wall-clock jump fault injected on `node_id` at `at_step` (`delta_ms < 0` is a backward jump).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockJumpEvent {
    pub node_id: u32,
    pub at_step: u64,
    pub delta_ms: i64,
}

/// Deterministic Jepsen-style fault schedule supporting unidirectional asymmetric
/// network partitions and negative wall-clock jumps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsymmetricPartitionSchedule {
    pub seed: u64,
    pub node_count: u32,
    pub drop_windows: Vec<UnidirectionalDropWindow>,
    pub clock_jumps: Vec<ClockJumpEvent>,
    active_drops_by_step: BTreeMap<u64, BTreeSet<DirectedLink>>,
    clock_jumps_by_node_step: BTreeMap<(u32, u64), i64>,
}

impl AsymmetricPartitionSchedule {
    /// Deterministically generates an asymmetric partition and negative clock-jump schedule
    /// from `seed` over `[0, total_steps)`.
    #[must_use]
    pub fn generate(
        seed: u64,
        node_count: u32,
        total_steps: u64,
        drop_rate_bps: u16,
        neg_clock_jump_bps: u16,
    ) -> Self {
        let mut prng = SplitMix64::new(seed ^ FAULT_SCHEDULE_SALT);
        let mut drop_windows = Vec::new();
        let mut clock_jumps = Vec::new();
        let mut active_drops_by_step: BTreeMap<u64, BTreeSet<DirectedLink>> = BTreeMap::new();
        let mut clock_jumps_by_node_step: BTreeMap<(u32, u64), i64> = BTreeMap::new();

        if node_count < 2 || total_steps == 0 {
            return Self {
                seed,
                node_count,
                drop_windows,
                clock_jumps,
                active_drops_by_step,
                clock_jumps_by_node_step,
            };
        }

        for step in 0..total_steps {
            if prng.chance_bps(drop_rate_bps) {
                let from_node = prng.next_range(u64::from(node_count)) as u32;
                let mut to_node = prng.next_range(u64::from(node_count - 1)) as u32;
                if to_node >= from_node {
                    to_node += 1;
                }
                let duration = 1 + prng.next_range(4);
                let end_step_exclusive = (step + duration).min(total_steps);
                let link = DirectedLink { from_node, to_node };
                drop_windows.push(UnidirectionalDropWindow {
                    link,
                    start_step: step,
                    end_step_exclusive,
                });
                for active_step in step..end_step_exclusive {
                    active_drops_by_step
                        .entry(active_step)
                        .or_default()
                        .insert(link);
                }
            }

            if prng.chance_bps(neg_clock_jump_bps) {
                let node_id = prng.next_range(u64::from(node_count)) as u32;
                // Strictly negative wall-clock jump in [-15_000 ms, -50 ms].
                let delta_ms = prng.next_i64_inclusive(-15_000, -50);
                clock_jumps.push(ClockJumpEvent {
                    node_id,
                    at_step: step,
                    delta_ms,
                });
                let entry = clock_jumps_by_node_step.entry((node_id, step)).or_insert(0);
                *entry = entry.saturating_add(delta_ms);
            }
        }

        Self {
            seed,
            node_count,
            drop_windows,
            clock_jumps,
            active_drops_by_step,
            clock_jumps_by_node_step,
        }
    }

    /// Constructs a schedule from explicit unidirectional drop windows and clock jumps.
    #[must_use]
    pub fn from_explicit(
        seed: u64,
        node_count: u32,
        drop_windows: Vec<UnidirectionalDropWindow>,
        clock_jumps: Vec<ClockJumpEvent>,
    ) -> Self {
        let mut active_drops_by_step: BTreeMap<u64, BTreeSet<DirectedLink>> = BTreeMap::new();
        for w in &drop_windows {
            for active_step in w.start_step..w.end_step_exclusive {
                active_drops_by_step
                    .entry(active_step)
                    .or_default()
                    .insert(w.link);
            }
        }
        let mut clock_jumps_by_node_step: BTreeMap<(u32, u64), i64> = BTreeMap::new();
        for cj in &clock_jumps {
            let entry = clock_jumps_by_node_step
                .entry((cj.node_id, cj.at_step))
                .or_insert(0);
            *entry = entry.saturating_add(cj.delta_ms);
        }
        Self {
            seed,
            node_count,
            drop_windows,
            clock_jumps,
            active_drops_by_step,
            clock_jumps_by_node_step,
        }
    }

    /// Returns `true` iff traffic on the directed link `from_node -> to_node` is dropped at `step`.
    #[must_use]
    pub fn is_message_dropped(&self, step: u64, from_node: u32, to_node: u32) -> bool {
        self.active_drops_by_step
            .get(&step)
            .is_some_and(|links| links.contains(&DirectedLink { from_node, to_node }))
    }

    /// Returns `true` iff nodes `a` and `b` experience a unidirectional (asymmetric) partition at `step`.
    #[must_use]
    pub fn has_asymmetry_at(&self, step: u64, a: u32, b: u32) -> bool {
        self.is_message_dropped(step, a, b) != self.is_message_dropped(step, b, a)
    }

    /// Computes `node_id`'s simulated wall-clock timestamp at `step` given a monotonically
    /// advancing `base_wall_ms`, incorporating all cumulative clock jumps at `<= step`.
    #[must_use]
    pub fn wall_clock_ms(&self, node_id: u32, base_wall_ms: i64, step: u64) -> i64 {
        let mut total_delta: i64 = 0;
        for (_, &delta) in self
            .clock_jumps_by_node_step
            .range((node_id, 0)..=(node_id, step))
        {
            total_delta = total_delta.saturating_add(delta);
        }
        base_wall_ms.saturating_add(total_delta)
    }
}

/// Atomic register operations checked by the linearizability verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegisterOp {
    Write(i128),
    Read,
    Cas { expected: i128, new_value: i128 },
}

/// Return values for atomic register operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegisterResult {
    WriteOk,
    ReadValue(i128),
    CasResult(bool),
}

/// Whether a history event marks an operation invocation or completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryEventKind {
    Invoke { op: RegisterOp },
    Return { result: RegisterResult },
}

/// Single invocation or return event in a concurrent execution history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEvent {
    pub event_id: u64,
    pub client_id: u32,
    pub op_id: u64,
    pub logical_time: u64,
    pub kind: HistoryEventKind,
}

/// Verdict of the Porcupine-style register linearizability checker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinearizabilityVerdict {
    /// History is linearizable; `witness_op_order` gives a valid sequential linearization.
    Linearizable {
        witness_op_order: Vec<u64>,
        final_register_value: i128,
        states_explored: usize,
    },
    /// Exhaustive memoized search proved no valid sequential linearization exists.
    NonLinearizable {
        states_explored: usize,
        reason: String,
    },
    /// Input history violated structural well-formedness (e.g., orphan return, inverted timestamps).
    MalformedHistory { reason: String },
    /// Search exceeded the configured state-exploration budget before deciding.
    BudgetExhausted { states_explored: usize },
}

impl LinearizabilityVerdict {
    /// Returns `true` iff the history was proven linearizable.
    #[must_use]
    pub const fn is_linearizable(&self) -> bool {
        matches!(self, Self::Linearizable { .. })
    }
}

/// Growable, ordered bitset used as a deterministic memoization key in Porcupine DFS.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    fn new(bit_len: usize) -> Self {
        let word_count = bit_len.div_ceil(64).max(1);
        Self {
            words: vec![0u64; word_count],
        }
    }

    fn contains(&self, idx: usize) -> bool {
        let word = idx / 64;
        let bit = idx % 64;
        (self.words[word] & (1u64 << bit)) != 0
    }

    fn insert(&mut self, idx: usize) {
        let word = idx / 64;
        let bit = idx % 64;
        self.words[word] |= 1u64 << bit;
    }

    fn remove(&mut self, idx: usize) {
        let word = idx / 64;
        let bit = idx % 64;
        self.words[word] &= !(1u64 << bit);
    }

    fn is_superset_of(&self, required: &Self) -> bool {
        for (mine, req) in self.words.iter().zip(required.words.iter()) {
            if (mine & req) != *req {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone)]
struct OpInterval {
    op_id: u64,
    invoke_time: u64,
    return_time: u64,
    completed: bool,
    op: RegisterOp,
    result: Option<RegisterResult>,
}

fn eval_register_transition(
    current_val: i128,
    op: RegisterOp,
    expected_result: Option<RegisterResult>,
) -> Option<i128> {
    match (op, expected_result) {
        (RegisterOp::Write(v), Some(RegisterResult::WriteOk)) | (RegisterOp::Write(v), None) => {
            Some(v)
        }
        (RegisterOp::Read, Some(RegisterResult::ReadValue(observed))) => {
            if observed == current_val {
                Some(current_val)
            } else {
                None
            }
        }
        (RegisterOp::Read, None) => Some(current_val),
        (
            RegisterOp::Cas {
                expected,
                new_value,
            },
            Some(RegisterResult::CasResult(succeeded)),
        ) => {
            if current_val == expected && succeeded {
                Some(new_value)
            } else if current_val != expected && !succeeded {
                Some(current_val)
            } else {
                None
            }
        }
        (
            RegisterOp::Cas {
                expected,
                new_value,
            },
            None,
        ) => {
            if current_val == expected {
                Some(new_value)
            } else {
                Some(current_val)
            }
        }
        _ => None,
    }
}

struct LinearizeSearchCtx<'a> {
    ops: &'a [OpInterval],
    required_mask: BitSet,
    visited_dead: BTreeSet<(BitSet, i128)>,
    states_explored: usize,
    max_states: usize,
    budget_hit: bool,
    witness_order: Vec<u64>,
    final_value: i128,
}

impl<'a> LinearizeSearchCtx<'a> {
    fn dfs(&mut self, linearized: &mut BitSet, current_val: i128) -> bool {
        if linearized.is_superset_of(&self.required_mask) {
            self.final_value = current_val;
            return true;
        }
        if self.states_explored >= self.max_states {
            self.budget_hit = true;
            return false;
        }
        let memo_key = (linearized.clone(), current_val);
        if self.visited_dead.contains(&memo_key) {
            return false;
        }
        self.states_explored += 1;

        // Exact real-time precedence frontier:
        // An unlinearized op `i` has no unlinearized completed predecessor `j`
        // iff `ops[i].invoke_time <= min { ops[j].return_time | j unlinearized & completed }`.
        let mut earliest_return = u64::MAX;
        for (idx, op) in self.ops.iter().enumerate() {
            if op.completed && !linearized.contains(idx) && op.return_time < earliest_return {
                earliest_return = op.return_time;
            }
        }

        for (idx, op) in self.ops.iter().enumerate() {
            if linearized.contains(idx) {
                continue;
            }
            if op.invoke_time > earliest_return {
                continue;
            }
            let Some(next_val) = eval_register_transition(current_val, op.op, op.result) else {
                continue;
            };
            linearized.insert(idx);
            self.witness_order.push(op.op_id);
            if self.dfs(linearized, next_val) {
                return true;
            }
            self.witness_order.pop();
            linearized.remove(idx);
            if self.budget_hit {
                return false;
            }
        }

        self.visited_dead.insert(memo_key);
        false
    }
}

/// Checks whether a concurrent atomic-register history is linearizable using
/// the default state-exploration budget (`DEFAULT_LINEARIZABILITY_STATE_BUDGET`).
#[must_use]
pub fn verify_register_linearizability(
    initial_value: i128,
    history: &[HistoryEvent],
) -> LinearizabilityVerdict {
    verify_register_linearizability_with_budget(
        initial_value,
        history,
        DEFAULT_LINEARIZABILITY_STATE_BUDGET,
    )
}

/// Checks whether a concurrent atomic-register history is linearizable using a
/// Porcupine-style memoized DFS with an explicit `max_states` exploration budget.
#[must_use]
pub fn verify_register_linearizability_with_budget(
    initial_value: i128,
    history: &[HistoryEvent],
    max_states: usize,
) -> LinearizabilityVerdict {
    let mut pending: BTreeMap<u64, OpInterval> = BTreeMap::new();

    for ev in history {
        match ev.kind {
            HistoryEventKind::Invoke { op } => {
                if pending.contains_key(&ev.op_id) {
                    return LinearizabilityVerdict::MalformedHistory {
                        reason: format!("duplicate Invoke for op_id {}", ev.op_id),
                    };
                }
                pending.insert(
                    ev.op_id,
                    OpInterval {
                        op_id: ev.op_id,
                        invoke_time: ev.logical_time,
                        return_time: u64::MAX,
                        completed: false,
                        op,
                        result: None,
                    },
                );
            }
            HistoryEventKind::Return { result } => {
                let Some(entry) = pending.get_mut(&ev.op_id) else {
                    return LinearizabilityVerdict::MalformedHistory {
                        reason: format!("orphan Return without Invoke for op_id {}", ev.op_id),
                    };
                };
                if entry.completed {
                    return LinearizabilityVerdict::MalformedHistory {
                        reason: format!("duplicate Return for op_id {}", ev.op_id),
                    };
                }
                if ev.logical_time < entry.invoke_time {
                    return LinearizabilityVerdict::MalformedHistory {
                        reason: format!(
                            "Return time {} precedes Invoke time {} for op_id {}",
                            ev.logical_time, entry.invoke_time, ev.op_id
                        ),
                    };
                }
                entry.return_time = ev.logical_time;
                entry.completed = true;
                entry.result = Some(result);
            }
        }
    }

    let mut ops: Vec<OpInterval> = pending.into_values().collect();
    // Deterministic ordering by (return_time, invoke_time, op_id) accelerates DFS pruning.
    ops.sort_by_key(|op| (op.return_time, op.invoke_time, op.op_id));

    let mut required_mask = BitSet::new(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        if op.completed {
            required_mask.insert(idx);
        }
    }

    let mut ctx = LinearizeSearchCtx {
        ops: &ops,
        required_mask,
        visited_dead: BTreeSet::new(),
        states_explored: 0,
        max_states,
        budget_hit: false,
        witness_order: Vec::with_capacity(ops.len()),
        final_value: initial_value,
    };

    let mut linearized = BitSet::new(ops.len());
    if ctx.dfs(&mut linearized, initial_value) {
        LinearizabilityVerdict::Linearizable {
            witness_op_order: ctx.witness_order,
            final_register_value: ctx.final_value,
            states_explored: ctx.states_explored,
        }
    } else if ctx.budget_hit {
        LinearizabilityVerdict::BudgetExhausted {
            states_explored: ctx.states_explored,
        }
    } else {
        LinearizabilityVerdict::NonLinearizable {
            states_explored: ctx.states_explored,
            reason: "no sequential linearization satisfies all real-time and register-value constraints"
                .to_owned(),
        }
    }
}

// ============================================================================
// Unit Tests (#43–#46)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_mutant(id: &str, crate_name: &str, outcome: MutantOutcome) -> MutantRecord {
        MutantRecord {
            mutant_id: id.to_owned(),
            crate_name: crate_name.to_owned(),
            file_path: format!("crates/{crate_name}/src/lib.rs"),
            line: 42,
            operator: MutationOperator::GuardInversion,
            outcome,
        }
    }

    // --- #43 Targeted Mutation Testing Gate ---

    #[test]
    fn dim43_mutation_gate_passes_at_or_above_85_percent_with_justified_equivalents() {
        let spec = MutationTargetSpec::tcb_default();
        let mut records = Vec::new();
        // gift-kernel-checker: 9 killed, 1 survived => 90% (9_000 bps), 1 justified equivalent
        for i in 0..9 {
            records.push(mk_mutant(
                &format!("kc-k-{i}"),
                "gift-kernel-checker",
                MutantOutcome::Killed {
                    killed_by_test: format!("test_kc_{i}"),
                },
            ));
        }
        records.push(mk_mutant(
            "kc-s-0",
            "gift-kernel-checker",
            MutantOutcome::Survived,
        ));
        records.push(mk_mutant(
            "kc-eq-0",
            "gift-kernel-checker",
            MutantOutcome::Equivalent {
                justification: "dead branch dominated by invariant check at line 18".to_owned(),
            },
        ));
        // gift-verifier: 17 killed, 3 survived => 85% (8_500 bps)
        for i in 0..17 {
            records.push(mk_mutant(
                &format!("vf-k-{i}"),
                "gift-verifier",
                MutantOutcome::Killed {
                    killed_by_test: format!("test_vf_{i}"),
                },
            ));
        }
        for i in 0..3 {
            records.push(mk_mutant(
                &format!("vf-s-{i}"),
                "gift-verifier",
                MutantOutcome::Survived,
            ));
        }
        // Non-TCB crate record is ignored by the TCB gate.
        records.push(mk_mutant("cli-s-0", "gift-cli", MutantOutcome::Survived));

        let report = evaluate_mutation_gate(&spec, &records);
        assert!(report.gate_passed, "reasons: {:?}", report.failure_reasons);
        assert_eq!(report.effective_mutants, 30);
        assert_eq!(report.killed_mutants, 26);
        assert_eq!(report.survived_mutants, 4);
        assert_eq!(report.equivalent_mutants, 1);
        assert_eq!(report.overall_kill_rate_bps, 8_666);
        assert_eq!(report.per_crate["gift-kernel-checker"].kill_rate_bps, 9_000);
        assert_eq!(report.per_crate["gift-verifier"].kill_rate_bps, 8_500);
    }

    #[test]
    fn dim43_mutation_gate_rejects_low_kill_rate_and_unjustified_equivalents() {
        let spec = MutationTargetSpec::tcb_default();
        let records = vec![
            mk_mutant(
                "kc-1",
                "gift-kernel-checker",
                MutantOutcome::Killed {
                    killed_by_test: "t1".to_owned(),
                },
            ),
            mk_mutant("kc-2", "gift-kernel-checker", MutantOutcome::Survived),
            mk_mutant(
                "kc-eq-blank",
                "gift-kernel-checker",
                MutantOutcome::Equivalent {
                    justification: "   ".to_owned(),
                },
            ),
            mk_mutant(
                "vf-1",
                "gift-verifier",
                MutantOutcome::Killed {
                    killed_by_test: "t2".to_owned(),
                },
            ),
        ];

        let report = evaluate_mutation_gate(&spec, &records);
        assert!(!report.gate_passed);
        assert_eq!(report.unjustified_equivalent_ids, vec!["kc-eq-blank"]);
        assert_eq!(report.surviving_mutant_ids, vec!["kc-2"]);
        assert!(report.failure_reasons.len() >= 3);
    }

    // --- #44 Property-Test Automatic Counterexample Shrinking ---

    #[test]
    fn dim44_ddmin_shrinks_long_trace_and_minimizes_payload_deterministically() {
        let mut steps = Vec::new();
        for i in 0..40u64 {
            let (kind, payload) = match i {
                11 => ("lock_funds", 500i128),
                29 => ("withdraw_unverified", 12_345i128),
                _ => ("noop_tick", (i as i128) * 7),
            };
            steps.push(TraceStep {
                step_index: i,
                action_kind: kind.to_owned(),
                actor_id: (i % 3) as u32,
                payload,
                fault_tag: None,
            });
        }
        let trace = ShrinkableTrace::new(0xBEEF, steps);

        // Bug triggers iff `lock_funds` with payload >= 10 precedes `withdraw_unverified` with payload >= 100.
        let oracle = |t: &ShrinkableTrace| -> Option<String> {
            let mut locked = false;
            for s in &t.steps {
                if s.action_kind == "lock_funds" && s.payload >= 10 {
                    locked = true;
                } else if locked && s.action_kind == "withdraw_unverified" && s.payload >= 100 {
                    return Some("E-INV-CONSERVATION".to_owned());
                }
            }
            None
        };

        let report = shrink_counterexample(&trace, oracle).expect("initial trace must fail");
        assert_eq!(report.failure_tag, "E-INV-CONSERVATION");
        assert_eq!(report.minimized_len, 2);
        assert!(report.is_one_minimal);
        assert_eq!(report.minimized.steps[0].action_kind, "lock_funds");
        assert_eq!(report.minimized.steps[0].payload, 10);
        assert_eq!(report.minimized.steps[1].action_kind, "withdraw_unverified");
        assert_eq!(report.minimized.steps[1].payload, 100);

        // Vault deduplicates identical minimized traces across different seeds.
        let mut vault = RegressionSeedVault::new();
        assert!(vault.record_shrunk(&report));
        let mut cloned_report = report.clone();
        cloned_report.original_seed = 0xCAFE;
        assert!(!vault.record_shrunk(&cloned_report));
        assert_eq!(vault.len(), 1);
        assert_eq!(vault.replay_still_failing(oracle).len(), 1);
    }

    // --- #45 Three-Way Differential Oracle ---

    fn mk_outcome(
        backend: ExecutionBackend,
        val: &[u8],
        digest: u64,
        fuel: u64,
    ) -> OracleExecutionOutcome {
        OracleExecutionOutcome {
            backend,
            status: ExecutionStatus::Ok,
            canonical_value_bytes: val.to_vec(),
            stdout_bytes: b"ok\n".to_vec(),
            effect_log: vec!["audit:commit".to_owned()],
            state_digest: digest,
            fuel_consumed: fuel,
        }
    }

    #[test]
    fn dim45_three_way_oracle_verifies_agreement_outlier_and_split() {
        let vm = mk_outcome(ExecutionBackend::GiftVm, &[0, 0, 0, 42], 0x1111, 120);
        let rustc = mk_outcome(ExecutionBackend::RustcO3Native, &[0, 0, 0, 42], 0x1111, 15);
        let wasm = mk_outcome(ExecutionBackend::Wasm32Wasmtime, &[0, 0, 0, 42], 0x1111, 88);

        let agree = verify_three_way_bit_exact(&vm, &rustc, &wasm);
        assert!(agree.is_bit_exact());

        // Single outlier: wasm diverges on value bytes.
        let wasm_bad = mk_outcome(ExecutionBackend::Wasm32Wasmtime, &[0, 0, 0, 99], 0x1111, 88);
        let outlier = verify_three_way_bit_exact(&vm, &rustc, &wasm_bad);
        match outlier {
            ThreeWayDiffVerdict::SingleBackendOutlier {
                outlier,
                ref diffs,
                ..
            } => {
                assert_eq!(outlier, ExecutionBackend::Wasm32Wasmtime);
                assert_eq!(diffs.len(), 1);
                assert_eq!(diffs[0].field, MismatchField::CanonicalValueBytes);
            }
            other => panic!("expected SingleBackendOutlier, got {other:?}"),
        }

        // Three-way split: all three disagree.
        let rustc_bad = mk_outcome(ExecutionBackend::RustcO3Native, &[0, 0, 0, 77], 0x2222, 15);
        let split = verify_three_way_bit_exact(&vm, &rustc_bad, &wasm_bad);
        assert!(matches!(split, ThreeWayDiffVerdict::ThreeWaySplit { .. }));
    }

    // --- #46 Jepsen Asymmetric Partition, Negative Clock Jump & Linearizability ---

    #[test]
    fn dim46_asymmetric_partition_and_negative_clock_jump_are_deterministic() {
        let s1 = AsymmetricPartitionSchedule::generate(0x50D1_0046, 5, 120, 4_000, 3_000);
        let s2 = AsymmetricPartitionSchedule::generate(0x50D1_0046, 5, 120, 4_000, 3_000);
        assert_eq!(s1, s2);
        assert!(!s1.drop_windows.is_empty());
        assert!(!s1.clock_jumps.is_empty());

        // Verify at least one genuine unidirectional asymmetry exists.
        let mut found_asymmetry = false;
        for w in &s1.drop_windows {
            if s1.has_asymmetry_at(w.start_step, w.link.from_node, w.link.to_node) {
                found_asymmetry = true;
                break;
            }
        }
        assert!(found_asymmetry, "expected unidirectional partition asymmetry");

        // Verify negative wall-clock jump causes simulated wall clock to regress.
        let jump = s1.clock_jumps[0];
        assert!(jump.delta_ms < 0);
        let before = if jump.at_step == 0 {
            100_000
        } else {
            s1.wall_clock_ms(jump.node_id, 100_000, jump.at_step - 1)
        };
        let after = s1.wall_clock_ms(jump.node_id, 100_000, jump.at_step);
        assert!(after < before);
    }

    #[test]
    fn dim46_linearizability_accepts_concurrent_valid_and_rejects_stale_read() {
        // Valid concurrent history:
        // op 1: Write(10) [t=0..5]
        // op 2: Read() -> 10 [t=2..4] (overlaps Write(10), so can linearize after it)
        // op 3: Cas(10 -> 20) -> true [t=6..8]
        // op 4: Read() -> 20 [t=9..10]
        let valid_history = vec![
            HistoryEvent {
                event_id: 1,
                client_id: 1,
                op_id: 1,
                logical_time: 0,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Write(10),
                },
            },
            HistoryEvent {
                event_id: 2,
                client_id: 2,
                op_id: 2,
                logical_time: 2,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Read,
                },
            },
            HistoryEvent {
                event_id: 3,
                client_id: 2,
                op_id: 2,
                logical_time: 4,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::ReadValue(10),
                },
            },
            HistoryEvent {
                event_id: 4,
                client_id: 1,
                op_id: 1,
                logical_time: 5,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::WriteOk,
                },
            },
            HistoryEvent {
                event_id: 5,
                client_id: 3,
                op_id: 3,
                logical_time: 6,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Cas {
                        expected: 10,
                        new_value: 20,
                    },
                },
            },
            HistoryEvent {
                event_id: 6,
                client_id: 3,
                op_id: 3,
                logical_time: 8,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::CasResult(true),
                },
            },
            HistoryEvent {
                event_id: 7,
                client_id: 4,
                op_id: 4,
                logical_time: 9,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Read,
                },
            },
            HistoryEvent {
                event_id: 8,
                client_id: 4,
                op_id: 4,
                logical_time: 10,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::ReadValue(20),
                },
            },
        ];

        let verdict = verify_register_linearizability(0, &valid_history);
        match verdict {
            LinearizabilityVerdict::Linearizable {
                witness_op_order,
                final_register_value,
                ..
            } => {
                assert_eq!(witness_op_order, vec![1, 2, 3, 4]);
                assert_eq!(final_register_value, 20);
            }
            other => panic!("expected Linearizable, got {other:?}"),
        }

        // Non-linearizable stale-read history:
        // op 1: Write(1) [t=0..1]
        // op 2: Write(2) [t=2..3]
        // op 3: Read() -> 2 [t=4..5]
        // op 4: Read() -> 1 [t=6..7] (strictly after Read(2) returned!)
        let stale_history = vec![
            HistoryEvent {
                event_id: 1,
                client_id: 1,
                op_id: 1,
                logical_time: 0,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Write(1),
                },
            },
            HistoryEvent {
                event_id: 2,
                client_id: 1,
                op_id: 1,
                logical_time: 1,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::WriteOk,
                },
            },
            HistoryEvent {
                event_id: 3,
                client_id: 1,
                op_id: 2,
                logical_time: 2,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Write(2),
                },
            },
            HistoryEvent {
                event_id: 4,
                client_id: 1,
                op_id: 2,
                logical_time: 3,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::WriteOk,
                },
            },
            HistoryEvent {
                event_id: 5,
                client_id: 2,
                op_id: 3,
                logical_time: 4,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Read,
                },
            },
            HistoryEvent {
                event_id: 6,
                client_id: 2,
                op_id: 3,
                logical_time: 5,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::ReadValue(2),
                },
            },
            HistoryEvent {
                event_id: 7,
                client_id: 3,
                op_id: 4,
                logical_time: 6,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Read,
                },
            },
            HistoryEvent {
                event_id: 8,
                client_id: 3,
                op_id: 4,
                logical_time: 7,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::ReadValue(1),
                },
            },
        ];

        let stale_verdict = verify_register_linearizability(0, &stale_history);
        assert!(matches!(
            stale_verdict,
            LinearizabilityVerdict::NonLinearizable { .. }
        ));
    }

    #[test]
    fn dim46_linearizability_handles_incomplete_inflight_write_and_malformed_history() {
        // Incomplete Write(99) invoked at t=0 (client crashed before Return),
        // followed by Read() -> 99 [t=1..2]: linearizable under Herlihy-Wing semantics.
        let inflight_history = vec![
            HistoryEvent {
                event_id: 1,
                client_id: 1,
                op_id: 1,
                logical_time: 0,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Write(99),
                },
            },
            HistoryEvent {
                event_id: 2,
                client_id: 2,
                op_id: 2,
                logical_time: 1,
                kind: HistoryEventKind::Invoke {
                    op: RegisterOp::Read,
                },
            },
            HistoryEvent {
                event_id: 3,
                client_id: 2,
                op_id: 2,
                logical_time: 2,
                kind: HistoryEventKind::Return {
                    result: RegisterResult::ReadValue(99),
                },
            },
        ];
        assert!(verify_register_linearizability(0, &inflight_history).is_linearizable());

        // Malformed history: Return without Invoke.
        let malformed = vec![HistoryEvent {
            event_id: 1,
            client_id: 1,
            op_id: 77,
            logical_time: 3,
            kind: HistoryEventKind::Return {
                result: RegisterResult::WriteOk,
            },
        }];
        assert!(matches!(
            verify_register_linearizability(0, &malformed),
            LinearizabilityVerdict::MalformedHistory { .. }
        ));
    }
}
