// SPDX-License-Identifier: MPL-2.0
// @spec(OPT-INLINE-L1I-BUDGET)
#![forbid(unsafe_code)]

//! Wave Apex Track 6 — L1i Instruction-Cache Budget & Optimal Inlining Decision Planner
//! (`p1_inline_l1i_budget`).
//!
//! Deterministic, integer-only, zero-unsafe inlining planner that resolves the
//! speed-vs-code-size Pareto tradeoff under an explicit L1 instruction cache
//! budget (default `32_768` bytes / 32 KiB).
//!
//! # Planning Algorithm
//!
//!   **Cold Error Exclusion (`ColdNever`)**:
//!    Every function with `is_cold_error == true` is unconditionally assigned
//!    `InlineDecision::ColdNever` (`#[cold]\n#[inline(never)]`) so error, trap,
//!    and panic paths are sunk into cold text sections and never pollute L1i.
//!
//!   **Tiny Leaf Inlining (`InlineAlways`)**:
//!    Every non-cold leaf function with `ir_op_count <= 12` is unconditionally
//!    assigned `InlineDecision::InlineAlways` (`#[inline(always)]`) to eliminate
//!    call-frame overhead on trivial helpers.
//!
//!   **Greedy Benefit-per-Byte Allocation (`InlineHint`)**:
//!    Remaining non-cold functions with `call_site_count > 0` are ranked in
//!    descending order of exact rational benefit-per-byte:
//!    `(call_site_count * CALL_OVERHEAD_SAVED) / expanded_bytes`
//!    compared via exact `u128` cross-multiplication (zero floating-point math,
//!    zero truncation bias), with deterministic tie-breaking. Candidates are
//!    greedily marked `InlineDecision::InlineHint` (`#[inline]`) while keeping
//!    total hot L1i footprint strictly within `l1i_budget_bytes`.
//!
//!   **Fallback (`DefaultHeuristic`)**:
//!    Functions that exceed remaining L1i headroom or have zero local call sites
//!    are left to `InlineDecision::DefaultHeuristic` (no forced attribute),
//!    preventing instruction-cache thrashing.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

// ============================================================================
// Constants
// ============================================================================

/// Default L1 instruction cache budget in bytes (32 KiB).
pub const DEFAULT_L1I_BUDGET_BYTES: usize = 32_768;

/// Maximum IR operation count for a non-cold leaf function to receive
/// unconditional `InlineDecision::InlineAlways`.
pub const TINY_LEAF_MAX_IR_OPS: usize = 12;

/// Fixed integer call-overhead cost saved per inlined call site (prologue,
/// epilogue, argument marshalling, and indirect/branch-target penalty).
pub const CALL_OVERHEAD_SAVED: u64 = 16;

/// Fixed-point multiplier for reporting benefit-per-byte in milli-units per byte.
pub const BENEFIT_PER_BYTE_SCALE: u64 = 1_000;

/// Basis-point scale (`10_000` bps = 100%) for L1i cache utilization telemetry.
pub const BPS_SCALE: u128 = 10_000;

/// Emitted Rust attribute for `InlineDecision::InlineAlways`.
pub const ATTR_INLINE_ALWAYS: &str = "#[inline(always)]";

/// Emitted Rust attribute for `InlineDecision::InlineHint`.
pub const ATTR_INLINE_HINT: &str = "#[inline]";

/// Emitted Rust attribute for `InlineDecision::ColdNever`.
pub const ATTR_COLD_NEVER: &str = "#[cold]\n#[inline(never)]";

// ============================================================================
// Public Input Types
// ============================================================================

/// Static inlining cost/benefit profile for a single compiled function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FnInlineProfile {
    /// Canonical symbol or item name of the function.
    pub name: String,
    /// Number of IR operations in the function body.
    pub ir_op_count: usize,
    /// Estimated compiled machine-code size of one body copy in bytes.
    pub estimated_code_bytes: usize,
    /// Number of static call sites within the compilation unit.
    pub call_site_count: usize,
    /// True if the function makes no outgoing calls (leaf in the call graph).
    pub is_leaf: bool,
    /// True if the function is an error, trap, panic, or cold diagnostic path.
    pub is_cold_error: bool,
    /// True if the function is publicly exported across crate boundaries and
    /// therefore must retain an out-of-line symbol even when inlined locally.
    pub is_public_cross_crate: bool,
}

// ============================================================================
// Public Output Types
// ============================================================================

/// Planned inlining directive for a function under the L1i cache budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InlineDecision {
    /// Unconditionally inlined tiny leaf (`#[inline(always)]`).
    InlineAlways,
    /// High benefit-per-byte candidate selected within L1i budget (`#[inline]`).
    InlineHint,
    /// Left to backend default heuristics (no forced attribute).
    DefaultHeuristic,
    /// Cold error path sunk out of L1i (`#[cold]\n#[inline(never)]`).
    ColdNever,
}

impl InlineDecision {
    /// Returns the canonical Rust attribute block for this decision, or an
    /// empty string for `DefaultHeuristic`.
    pub fn rust_attribute(self) -> &'static str {
        match self {
            Self::InlineAlways => ATTR_INLINE_ALWAYS,
            Self::InlineHint => ATTR_INLINE_HINT,
            Self::DefaultHeuristic => "",
            Self::ColdNever => ATTR_COLD_NEVER,
        }
    }

    /// Returns true if this decision actively requests inlining.
    pub fn is_inlined(self) -> bool {
        matches!(self, Self::InlineAlways | Self::InlineHint)
    }

    /// Returns true if this decision marks the function as cold / never-inline.
    pub fn is_cold(self) -> bool {
        matches!(self, Self::ColdNever)
    }
}

/// Structured rationale explaining why a function received its `InlineDecision`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InlineDecisionReason {
    /// Marked `ColdNever` because `is_cold_error` is true.
    ColdErrorPathSunk,
    /// Marked `InlineAlways` because `is_leaf` is true and `ir_op_count <= 12`.
    TinyLeafAlwaysInlined,
    /// Marked `InlineHint` via greedy benefit-per-byte allocation within budget.
    GreedyBudgetAllocated,
    /// Left as `DefaultHeuristic` because inlining would exceed `l1i_budget_bytes`.
    BudgetExceeded,
    /// Left as `DefaultHeuristic` because `call_site_count == 0`.
    ZeroLocalCallSites,
}

/// Per-function inlining plan record with exact byte and benefit accounting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedFnInline {
    /// Canonical function name.
    pub name: String,
    /// Selected inlining decision.
    pub decision: InlineDecision,
    /// Structured reason for the decision.
    pub reason: InlineDecisionReason,
    /// Emitted Rust attribute string (empty for `DefaultHeuristic`).
    pub rust_attribute: String,
    /// Hot baseline code bytes counted toward L1i (`0` for `ColdNever`).
    pub baseline_code_bytes: usize,
    /// Additional L1i code bytes added by inlining (`0` if not inlined).
    pub expanded_bytes: usize,
    /// Call-overhead units saved by inlining (`0` if not inlined).
    pub benefit_units: u64,
    /// Fixed-point benefit-per-byte score in milli-units per byte (`u64::MAX`
    /// for zero-expansion positive-benefit single-caller private functions).
    pub benefit_per_byte_milli: u64,
    /// Original static call-site count.
    pub call_site_count: usize,
    /// Original IR operation count.
    pub ir_op_count: usize,
    /// Whether the function is publicly exported across crates.
    pub is_public_cross_crate: bool,
}

/// Complete L1i instruction-cache budget plan and telemetry report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineBudgetReport {
    /// Target L1i instruction cache budget in bytes.
    pub l1i_budget_bytes: usize,
    /// Sum of `estimated_code_bytes` for all non-cold functions.
    pub baseline_hot_bytes: usize,
    /// Sum of `estimated_code_bytes` for all cold error functions excluded from L1i.
    pub cold_excluded_bytes: usize,
    /// Net expansion bytes added by `InlineAlways` tiny leaves.
    pub tiny_leaf_expansion_bytes: usize,
    /// Net expansion bytes added by greedy `InlineHint` selections.
    pub greedy_hint_expansion_bytes: usize,
    /// Total estimated hot L1i footprint (`baseline_hot_bytes + all expansions`).
    pub total_l1i_bytes: usize,
    /// Unused L1i budget headroom (`l1i_budget_bytes.saturating_sub(total_l1i_bytes)`).
    pub remaining_budget_bytes: usize,
    /// L1i budget utilization in basis points (`10_000` bps = 100%).
    pub l1i_utilization_bps: u32,
    /// Total call-overhead units saved across all `InlineAlways` and `InlineHint` functions.
    pub total_call_overhead_saved: u64,
    /// Count of functions assigned `InlineDecision::InlineAlways`.
    pub inline_always_count: usize,
    /// Count of functions assigned `InlineDecision::InlineHint`.
    pub inline_hint_count: usize,
    /// Count of functions assigned `InlineDecision::DefaultHeuristic`.
    pub default_heuristic_count: usize,
    /// Count of functions assigned `InlineDecision::ColdNever`.
    pub cold_never_count: usize,
    /// Per-function decisions in original input order.
    pub decisions_in_input_order: Vec<PlannedFnInline>,
    /// Deterministic `O(log n)` lookup from function name to `InlineDecision`.
    pub decision_by_name: BTreeMap<String, InlineDecision>,
    /// Deterministic `O(log n)` lookup from function name to Rust attribute string.
    pub attribute_by_name: BTreeMap<String, String>,
    /// Sorted set of function names sunk as `ColdNever`.
    pub cold_functions: BTreeSet<String>,
    /// Sorted set of function names actively inlined (`InlineAlways` or `InlineHint`).
    pub inlined_functions: BTreeSet<String>,
}

/// Single point on the speed-vs-L1i-size Pareto frontier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParetoFrontierPoint {
    /// Budget evaluated at this frontier point.
    pub l1i_budget_bytes: usize,
    /// Resulting total hot L1i footprint in bytes.
    pub total_l1i_bytes: usize,
    /// Total call-overhead units saved at this budget.
    pub total_call_overhead_saved: u64,
    /// Number of `InlineAlways` functions.
    pub inline_always_count: usize,
    /// Number of `InlineHint` functions.
    pub inline_hint_count: usize,
    /// Number of `DefaultHeuristic` functions.
    pub default_heuristic_count: usize,
    /// Number of `ColdNever` functions.
    pub cold_never_count: usize,
}

// ============================================================================
// Internal Greedy Candidate Representation
// ============================================================================

#[derive(Debug, Clone, Eq, PartialEq)]
struct GreedyCandidate {
    input_idx: usize,
    name: String,
    ir_op_count: usize,
    expanded_bytes: usize,
    benefit_units: u64,
    benefit_per_byte_milli: u64,
}

/// Exact rational comparison of two greedy candidates in descending order of
/// `benefit_units / expanded_bytes` using `u128` cross-multiplication.
fn compare_greedy_candidates(a: &GreedyCandidate, b: &GreedyCandidate) -> Ordering {
    // Zero-expansion candidates with positive benefit are strictly Pareto-dominant.
    match (a.expanded_bytes == 0, b.expanded_bytes == 0) {
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        (true, true) => {
            // Higher benefit first, then deterministic tie-breakers.
            return b
                .benefit_units
                .cmp(&a.benefit_units)
                .then_with(|| a.ir_op_count.cmp(&b.ir_op_count))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.input_idx.cmp(&b.input_idx));
        }
        (false, false) => {}
    }

    // Compare a.benefit / a.bytes vs b.benefit / b.bytes via exact u128 products:
    // a > b  <=>  a.benefit * b.bytes > b.benefit * a.bytes.
    let lhs = (a.benefit_units as u128).saturating_mul(b.expanded_bytes as u128);
    let rhs = (b.benefit_units as u128).saturating_mul(a.expanded_bytes as u128);

    rhs.cmp(&lhs)
        .then_with(|| b.benefit_units.cmp(&a.benefit_units))
        .then_with(|| a.expanded_bytes.cmp(&b.expanded_bytes))
        .then_with(|| a.ir_op_count.cmp(&b.ir_op_count))
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.input_idx.cmp(&b.input_idx))
}

// ============================================================================
// Public Cost/Benefit Helpers
// ============================================================================

/// Computes the net additional L1i instruction-cache bytes introduced if
/// `profile` is inlined at all `call_site_count` local call sites.
///
///
///   For private functions (`!is_public_cross_crate`), the out-of-line body can
///   be eliminated once all local call sites are inlined, so net growth is
///   `estimated_code_bytes * call_site_count.saturating_sub(1)` (`0` for a
///   single-caller private function).
///
///   For cross-crate public functions (`is_public_cross_crate`), the exported
///   out-of-line symbol must remain, so every local call site adds a copy:
///   `estimated_code_bytes * call_site_count`.
pub fn compute_expanded_bytes(profile: &FnInlineProfile) -> usize {
    if profile.is_public_cross_crate {
        profile
            .estimated_code_bytes
            .saturating_mul(profile.call_site_count)
    } else {
        profile
            .estimated_code_bytes
            .saturating_mul(profile.call_site_count.saturating_sub(1))
    }
}

/// Computes the total call-overhead units saved by inlining `profile` across
/// all static call sites (`call_site_count * CALL_OVERHEAD_SAVED`).
pub fn compute_benefit_units(profile: &FnInlineProfile) -> u64 {
    (profile.call_site_count as u64).saturating_mul(CALL_OVERHEAD_SAVED)
}

/// Computes fixed-point benefit-per-byte in milli-units per byte:
/// `(call_site_count * CALL_OVERHEAD_SAVED * BENEFIT_PER_BYTE_SCALE) / expanded_bytes`.
///
/// Returns `0` when `benefit_units == 0`, and `u64::MAX` when `benefit_units > 0`
/// and `expanded_bytes == 0` (zero-growth single-caller private inlining).
pub fn compute_benefit_per_byte_milli(profile: &FnInlineProfile) -> u64 {
    let benefit = compute_benefit_units(profile);
    if benefit == 0 {
        return 0;
    }
    let expanded = compute_expanded_bytes(profile);
    if expanded == 0 {
        return u64::MAX;
    }
    let scaled = (benefit as u128).saturating_mul(BENEFIT_PER_BYTE_SCALE as u128);
    let ratio = scaled / (expanded as u128);
    if ratio > u64::MAX as u128 {
        u64::MAX
    } else {
        ratio as u64
    }
}

/// Returns true if `profile` qualifies as a non-cold tiny leaf (`is_leaf` and
/// `ir_op_count <= TINY_LEAF_MAX_IR_OPS`).
pub fn is_tiny_leaf(profile: &FnInlineProfile) -> bool {
    !profile.is_cold_error && profile.is_leaf && profile.ir_op_count <= TINY_LEAF_MAX_IR_OPS
}

// ============================================================================
// Core Planner
// ============================================================================

/// Plans optimal `#[inline]` / `#[cold]` attributes for `fns` under an explicit
/// `l1i_budget_bytes` instruction-cache budget.
pub fn plan_l1i_optimal_inlining(
    fns: &[FnInlineProfile],
    l1i_budget_bytes: usize,
) -> InlineBudgetReport {
    let mut planned: Vec<Option<PlannedFnInline>> = vec![None; fns.len()];
    let mut candidates: Vec<GreedyCandidate> = Vec::new();

    let mut baseline_hot_bytes: usize = 0;
    let mut cold_excluded_bytes: usize = 0;
    let mut tiny_leaf_expansion_bytes: usize = 0;
    let mut greedy_hint_expansion_bytes: usize = 0;
    let mut total_call_overhead_saved: u64 = 0;

    let mut inline_always_count: usize = 0;
    let mut inline_hint_count: usize = 0;
    let mut default_heuristic_count: usize = 0;
    let mut cold_never_count: usize = 0;

    // Pass 1: Classify cold error paths, unconditional tiny leaves, zero-caller
    // functions, and greedy InlineHint candidates.
    for (idx, profile) in fns.iter().enumerate() {
        if profile.is_cold_error {
            cold_excluded_bytes = cold_excluded_bytes.saturating_add(profile.estimated_code_bytes);
            cold_never_count += 1;
            let decision = InlineDecision::ColdNever;
            planned[idx] = Some(PlannedFnInline {
                name: profile.name.clone(),
                decision,
                reason: InlineDecisionReason::ColdErrorPathSunk,
                rust_attribute: decision.rust_attribute().to_string(),
                baseline_code_bytes: 0,
                expanded_bytes: 0,
                benefit_units: 0,
                benefit_per_byte_milli: 0,
                call_site_count: profile.call_site_count,
                ir_op_count: profile.ir_op_count,
                is_public_cross_crate: profile.is_public_cross_crate,
            });
            continue;
        }

        // Non-cold function contributes its baseline body to the hot L1i set.
        baseline_hot_bytes = baseline_hot_bytes.saturating_add(profile.estimated_code_bytes);

        if is_tiny_leaf(profile) {
            let expanded = compute_expanded_bytes(profile);
            let benefit = compute_benefit_units(profile);
            let score = compute_benefit_per_byte_milli(profile);
            tiny_leaf_expansion_bytes = tiny_leaf_expansion_bytes.saturating_add(expanded);
            total_call_overhead_saved = total_call_overhead_saved.saturating_add(benefit);
            inline_always_count += 1;
            let decision = InlineDecision::InlineAlways;
            planned[idx] = Some(PlannedFnInline {
                name: profile.name.clone(),
                decision,
                reason: InlineDecisionReason::TinyLeafAlwaysInlined,
                rust_attribute: decision.rust_attribute().to_string(),
                baseline_code_bytes: profile.estimated_code_bytes,
                expanded_bytes: expanded,
                benefit_units: benefit,
                benefit_per_byte_milli: score,
                call_site_count: profile.call_site_count,
                ir_op_count: profile.ir_op_count,
                is_public_cross_crate: profile.is_public_cross_crate,
            });
            continue;
        }

        if profile.call_site_count == 0 {
            default_heuristic_count += 1;
            let decision = InlineDecision::DefaultHeuristic;
            planned[idx] = Some(PlannedFnInline {
                name: profile.name.clone(),
                decision,
                reason: InlineDecisionReason::ZeroLocalCallSites,
                rust_attribute: decision.rust_attribute().to_string(),
                baseline_code_bytes: profile.estimated_code_bytes,
                expanded_bytes: 0,
                benefit_units: 0,
                benefit_per_byte_milli: 0,
                call_site_count: 0,
                ir_op_count: profile.ir_op_count,
                is_public_cross_crate: profile.is_public_cross_crate,
            });
            continue;
        }

        candidates.push(GreedyCandidate {
            input_idx: idx,
            name: profile.name.clone(),
            ir_op_count: profile.ir_op_count,
            expanded_bytes: compute_expanded_bytes(profile),
            benefit_units: compute_benefit_units(profile),
            benefit_per_byte_milli: compute_benefit_per_byte_milli(profile),
        });
    }

    // Pass 2: Sort candidates by descending exact rational benefit-per-byte and
    // greedily allocate InlineHint strictly within l1i_budget_bytes.
    candidates.sort_by(compare_greedy_candidates);

    let mut used_l1i_bytes = baseline_hot_bytes.saturating_add(tiny_leaf_expansion_bytes);

    for cand in &candidates {
        let profile = &fns[cand.input_idx];
        let projected = used_l1i_bytes.saturating_add(cand.expanded_bytes);

        if projected <= l1i_budget_bytes {
            used_l1i_bytes = projected;
            greedy_hint_expansion_bytes =
                greedy_hint_expansion_bytes.saturating_add(cand.expanded_bytes);
            total_call_overhead_saved =
                total_call_overhead_saved.saturating_add(cand.benefit_units);
            inline_hint_count += 1;
            let decision = InlineDecision::InlineHint;
            planned[cand.input_idx] = Some(PlannedFnInline {
                name: profile.name.clone(),
                decision,
                reason: InlineDecisionReason::GreedyBudgetAllocated,
                rust_attribute: decision.rust_attribute().to_string(),
                baseline_code_bytes: profile.estimated_code_bytes,
                expanded_bytes: cand.expanded_bytes,
                benefit_units: cand.benefit_units,
                benefit_per_byte_milli: cand.benefit_per_byte_milli,
                call_site_count: profile.call_site_count,
                ir_op_count: profile.ir_op_count,
                is_public_cross_crate: profile.is_public_cross_crate,
            });
        } else {
            default_heuristic_count += 1;
            let decision = InlineDecision::DefaultHeuristic;
            planned[cand.input_idx] = Some(PlannedFnInline {
                name: profile.name.clone(),
                decision,
                reason: InlineDecisionReason::BudgetExceeded,
                rust_attribute: decision.rust_attribute().to_string(),
                baseline_code_bytes: profile.estimated_code_bytes,
                expanded_bytes: 0,
                benefit_units: 0,
                benefit_per_byte_milli: cand.benefit_per_byte_milli,
                call_site_count: profile.call_site_count,
                ir_op_count: profile.ir_op_count,
                is_public_cross_crate: profile.is_public_cross_crate,
            });
        }
    }

    // Pass 3: Materialize ordered telemetry collections.
    let mut decisions_in_input_order: Vec<PlannedFnInline> = Vec::with_capacity(fns.len());
    let mut decision_by_name: BTreeMap<String, InlineDecision> = BTreeMap::new();
    let mut attribute_by_name: BTreeMap<String, String> = BTreeMap::new();
    let mut cold_functions: BTreeSet<String> = BTreeSet::new();
    let mut inlined_functions: BTreeSet<String> = BTreeSet::new();

    for entry in planned.into_iter().flatten() {
        decision_by_name.insert(entry.name.clone(), entry.decision);
        attribute_by_name.insert(entry.name.clone(), entry.rust_attribute.clone());
        if entry.decision.is_cold() {
            cold_functions.insert(entry.name.clone());
        }
        if entry.decision.is_inlined() {
            inlined_functions.insert(entry.name.clone());
        }
        decisions_in_input_order.push(entry);
    }

    let total_l1i_bytes = used_l1i_bytes;
    let remaining_budget_bytes = l1i_budget_bytes.saturating_sub(total_l1i_bytes);
    let l1i_utilization_bps = if l1i_budget_bytes == 0 {
        0
    } else {
        let bps = (total_l1i_bytes as u128).saturating_mul(BPS_SCALE) / (l1i_budget_bytes as u128);
        if bps > u32::MAX as u128 {
            u32::MAX
        } else {
            bps as u32
        }
    };

    InlineBudgetReport {
        l1i_budget_bytes,
        baseline_hot_bytes,
        cold_excluded_bytes,
        tiny_leaf_expansion_bytes,
        greedy_hint_expansion_bytes,
        total_l1i_bytes,
        remaining_budget_bytes,
        l1i_utilization_bps,
        total_call_overhead_saved,
        inline_always_count,
        inline_hint_count,
        default_heuristic_count,
        cold_never_count,
        decisions_in_input_order,
        decision_by_name,
        attribute_by_name,
        cold_functions,
        inlined_functions,
    }
}

/// Convenience wrapper planning inlining under the default 32 KiB L1i budget
/// (`DEFAULT_L1I_BUDGET_BYTES = 32_768`).
pub fn plan_default_l1i_inlining(fns: &[FnInlineProfile]) -> InlineBudgetReport {
    plan_l1i_optimal_inlining(fns, DEFAULT_L1I_BUDGET_BYTES)
}

/// Evaluates the exact speed-vs-L1i-size Pareto frontier across a slice of
/// cache budgets (deduplicated and sorted ascending).
pub fn estimate_pareto_frontier(
    fns: &[FnInlineProfile],
    budgets: &[usize],
) -> Vec<ParetoFrontierPoint> {
    let mut sorted_budgets: BTreeSet<usize> = BTreeSet::new();
    for &b in budgets {
        sorted_budgets.insert(b);
    }

    let mut frontier = Vec::with_capacity(sorted_budgets.len());
    for budget in sorted_budgets {
        let report = plan_l1i_optimal_inlining(fns, budget);
        frontier.push(ParetoFrontierPoint {
            l1i_budget_bytes: report.l1i_budget_bytes,
            total_l1i_bytes: report.total_l1i_bytes,
            total_call_overhead_saved: report.total_call_overhead_saved,
            inline_always_count: report.inline_always_count,
            inline_hint_count: report.inline_hint_count,
            default_heuristic_count: report.default_heuristic_count,
            cold_never_count: report.cold_never_count,
        });
    }
    frontier
}

/// Renders a deterministic, human-readable Rust attribute manifest for an
/// `InlineBudgetReport` suitable for codegen diagnostics and snapshot audits.
pub fn render_inline_attribute_map(report: &InlineBudgetReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// L1i Inlining Plan: {}/{} bytes ({} bps), saved={} units, cold_excluded={} bytes",
        report.total_l1i_bytes,
        report.l1i_budget_bytes,
        report.l1i_utilization_bps,
        report.total_call_overhead_saved,
        report.cold_excluded_bytes
    );
    for (name, decision) in &report.decision_by_name {
        let attr = decision.rust_attribute();
        if attr.is_empty() {
            let _ = writeln!(out, "// default heuristic: fn {name}");
        } else {
            let _ = writeln!(out, "{attr}\n// -> fn {name}");
        }
    }
    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_fn(
        name: &str,
        ir_op_count: usize,
        estimated_code_bytes: usize,
        call_site_count: usize,
        is_leaf: bool,
        is_cold_error: bool,
        is_public_cross_crate: bool,
    ) -> FnInlineProfile {
        FnInlineProfile {
            name: name.to_string(),
            ir_op_count,
            estimated_code_bytes,
            call_site_count,
            is_leaf,
            is_cold_error,
            is_public_cross_crate,
        }
    }

    #[test]
    fn test_cold_error_always_cold_never_even_if_tiny_leaf() {
        let fns = vec![
            make_fn("cold_panic_trap", 4, 64, 50, true, true, false),
            make_fn("cold_err_format", 80, 2_048, 12, false, true, true),
            make_fn("hot_step", 20, 512, 2, false, false, false),
        ];

        let report = plan_default_l1i_inlining(&fns);

        assert_eq!(
            report.decision_by_name.get("cold_panic_trap"),
            Some(&InlineDecision::ColdNever)
        );
        assert_eq!(
            report.decision_by_name.get("cold_err_format"),
            Some(&InlineDecision::ColdNever)
        );
        assert_eq!(
            report
                .attribute_by_name
                .get("cold_panic_trap")
                .map(String::as_str),
            Some("#[cold]\n#[inline(never)]")
        );
        assert_eq!(report.cold_never_count, 2);
        assert_eq!(report.cold_excluded_bytes, 64 + 2_048);
        // Cold error bytes must never be counted in hot L1i footprint.
        assert_eq!(report.baseline_hot_bytes, 512);
        assert!(report.cold_functions.contains("cold_panic_trap"));
        assert!(report.cold_functions.contains("cold_err_format"));
        assert!(!report.inlined_functions.contains("cold_panic_trap"));
    }

    #[test]
    fn test_tiny_leaf_threshold_boundary_12_vs_13() {
        let fns = vec![
            make_fn("leaf_12_ops", 12, 96, 10, true, false, false),
            make_fn("leaf_13_ops", 13, 104, 10, true, false, false),
            make_fn("non_leaf_8_ops", 8, 80, 10, false, false, false),
        ];

        let report = plan_default_l1i_inlining(&fns);

        assert_eq!(
            report.decision_by_name.get("leaf_12_ops"),
            Some(&InlineDecision::InlineAlways)
        );
        assert_eq!(
            report
                .attribute_by_name
                .get("leaf_12_ops")
                .map(String::as_str),
            Some("#[inline(always)]")
        );
        assert_eq!(
            report.decision_by_name.get("leaf_13_ops"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(
            report.decision_by_name.get("non_leaf_8_ops"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(report.inline_always_count, 1);
        assert_eq!(report.inline_hint_count, 2);
        assert_eq!(report.tiny_leaf_expansion_bytes, 96 * 9);
    }

    #[test]
    fn test_greedy_benefit_per_byte_knapsack_strict_32k_budget() {
        // Total baseline hot bytes = 500 + 2_000 + 8_000 + 1_000 = 11_500 B.
        // Remaining budget for expansion under 32_768 B = 21_268 B.
        // Candidates (all non-leaf, private):
        // - hot_tiny_util:   500 B * (20 - 1) =  9_500 B exp, benefit = 320 -> 33.68 milli/B (best)
        // - hot_mid_parser: 1_000 B * (10 - 1) =  9_000 B exp, benefit = 160 -> 17.77 milli/B (2nd)
        // - huge_bloated:   8_000 B * (4 - 1)  = 24_000 B exp, benefit =  64 ->  2.66 milli/B (overflows!)
        // - warm_codec:     2_000 B * (2 - 1)  =  2_000 B exp, benefit =  32 -> 16.00 milli/B (3rd, fits!)
        // Sum of selected expansions = 9_500 + 9_000 + 2_000 = 20_500 B <= 21_268 B.
        // Total L1i = 11_500 + 20_500 = 32_000 B <= 32_768 B.
        let fns = vec![
            make_fn("huge_bloated", 200, 8_000, 4, false, false, false),
            make_fn("warm_codec", 60, 2_000, 2, false, false, false),
            make_fn("hot_tiny_util", 24, 500, 20, false, false, false),
            make_fn("hot_mid_parser", 40, 1_000, 10, false, false, false),
        ];

        let report = plan_l1i_optimal_inlining(&fns, DEFAULT_L1I_BUDGET_BYTES);

        assert_eq!(
            report.decision_by_name.get("hot_tiny_util"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(
            report.decision_by_name.get("hot_mid_parser"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(
            report.decision_by_name.get("warm_codec"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(
            report.decision_by_name.get("huge_bloated"),
            Some(&InlineDecision::DefaultHeuristic)
        );
        assert_eq!(report.total_l1i_bytes, 32_000);
        assert!(report.total_l1i_bytes <= DEFAULT_L1I_BUDGET_BYTES);
        assert_eq!(report.remaining_budget_bytes, 768);
        assert_eq!(report.inline_hint_count, 3);
        assert_eq!(report.default_heuristic_count, 1);
    }

    #[test]
    fn test_exact_cross_multiplication_ranking_without_float_rounding() {
        // Construct two candidates whose integer floor ratios collide at 0
        // without scaling, and even collide closely, to prove exact u128
        // cross-multiplication selects the strictly higher ratio:
        // - fn_slightly_better: expanded = 1_000 B (code=1_000, calls=2, priv), benefit = 32 -> 32/1000
        // - fn_slightly_worse:  expanded = 1_001 B (code=1_001, calls=2, priv), benefit = 32 -> 32/1001
        // Baseline = 2_001 B. Budget = 3_050 B -> headroom = 1_049 B (only ONE fits!).
        let fns = vec![
            make_fn("fn_slightly_worse", 30, 1_001, 2, false, false, false),
            make_fn("fn_slightly_better", 30, 1_000, 2, false, false, false),
        ];

        let report = plan_l1i_optimal_inlining(&fns, 3_050);

        assert_eq!(
            report.decision_by_name.get("fn_slightly_better"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(
            report.decision_by_name.get("fn_slightly_worse"),
            Some(&InlineDecision::DefaultHeuristic)
        );
        assert_eq!(report.total_l1i_bytes, 3_001);
        assert!(report.total_l1i_bytes <= 3_050);
    }

    #[test]
    fn test_private_single_caller_zero_expansion_vs_public_cross_crate() {
        let priv_single = make_fn("priv_single_caller", 40, 2_048, 1, false, false, false);
        let pub_single = make_fn("pub_single_caller", 40, 2_048, 1, false, false, true);

        // Private single-caller eliminates out-of-line body => 0 expanded bytes.
        assert_eq!(compute_expanded_bytes(&priv_single), 0);
        assert_eq!(compute_benefit_per_byte_milli(&priv_single), u64::MAX);

        // Public cross-crate symbol must retain out-of-line copy => 2_048 expanded bytes.
        assert_eq!(compute_expanded_bytes(&pub_single), 2_048);
        assert!(compute_benefit_per_byte_milli(&pub_single) < u64::MAX);

        // Baseline = 4_096 B. With budget = 4_500 B (headroom 404 B),
        // priv_single_caller fits at 0 expansion cost while pub_single_caller exceeds budget.
        let report = plan_l1i_optimal_inlining(&[pub_single, priv_single], 4_500);

        assert_eq!(
            report.decision_by_name.get("priv_single_caller"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(
            report.decision_by_name.get("pub_single_caller"),
            Some(&InlineDecision::DefaultHeuristic)
        );
        assert_eq!(report.greedy_hint_expansion_bytes, 0);
        assert_eq!(report.total_l1i_bytes, 4_096);
    }

    #[test]
    fn test_zero_budget_and_empty_input_edge_cases() {
        let empty = plan_default_l1i_inlining(&[]);
        assert_eq!(empty.total_l1i_bytes, 0);
        assert_eq!(empty.remaining_budget_bytes, DEFAULT_L1I_BUDGET_BYTES);
        assert_eq!(empty.l1i_utilization_bps, 0);
        assert!(empty.decisions_in_input_order.is_empty());

        let fns = vec![
            make_fn("cold_err", 10, 256, 3, true, true, false),
            make_fn("tiny_leaf", 6, 32, 4, true, false, false),
            make_fn("regular_hot", 30, 512, 5, false, false, false),
            make_fn("unused_fn", 20, 256, 0, false, false, false),
        ];

        let zero_budget = plan_l1i_optimal_inlining(&fns, 0);
        assert_eq!(
            zero_budget.decision_by_name.get("cold_err"),
            Some(&InlineDecision::ColdNever)
        );
        assert_eq!(
            zero_budget.decision_by_name.get("tiny_leaf"),
            Some(&InlineDecision::InlineAlways)
        );
        assert_eq!(
            zero_budget.decision_by_name.get("regular_hot"),
            Some(&InlineDecision::DefaultHeuristic)
        );
        assert_eq!(
            zero_budget.decision_by_name.get("unused_fn"),
            Some(&InlineDecision::DefaultHeuristic)
        );
        assert_eq!(zero_budget.inline_hint_count, 0);
        assert_eq!(zero_budget.l1i_utilization_bps, 0);
        assert_eq!(zero_budget.remaining_budget_bytes, 0);
    }

    #[test]
    fn test_determinism_under_input_permutation_and_tie_breaking() {
        let a = make_fn("alpha_fn", 25, 1_000, 3, false, false, false);
        let b = make_fn("beta_fn", 25, 1_000, 3, false, false, false);
        let c = make_fn("gamma_leaf", 8, 64, 5, true, false, false);
        let d = make_fn("delta_cold", 15, 512, 2, false, true, false);

        // Baseline = 2_064 B; gamma_leaf expansion = 256 B; total = 2_320 B.
        // Budget = 4_500 B -> headroom = 2_180 B -> only ONE of alpha_fn / beta_fn
        // (each 2_000 B expansion) fits. Deterministic tie-break picks "alpha_fn".
        let r1 = plan_l1i_optimal_inlining(&[a.clone(), b.clone(), c.clone(), d.clone()], 4_500);
        let r2 = plan_l1i_optimal_inlining(&[d, b, c, a], 4_500);

        assert_eq!(r1.decision_by_name, r2.decision_by_name);
        assert_eq!(r1.total_l1i_bytes, r2.total_l1i_bytes);
        assert_eq!(r1.total_call_overhead_saved, r2.total_call_overhead_saved);
        assert_eq!(
            r1.decision_by_name.get("alpha_fn"),
            Some(&InlineDecision::InlineHint)
        );
        assert_eq!(
            r1.decision_by_name.get("beta_fn"),
            Some(&InlineDecision::DefaultHeuristic)
        );
    }

    #[test]
    fn test_pareto_frontier_monotonic_speed_and_render_manifest() {
        let fns = vec![
            make_fn("cold_abort", 10, 512, 2, true, true, false),
            make_fn("leaf_add", 4, 32, 10, true, false, false),
            make_fn("fast_hash", 32, 1_024, 8, false, false, false),
            make_fn("parse_hdr", 50, 2_048, 6, false, false, false),
            make_fn("emit_ir", 90, 4_096, 4, false, false, false),
        ];

        let frontier = estimate_pareto_frontier(&fns, &[65_536, 16_384, 32_768, 8_192, 32_768]);
        assert_eq!(frontier.len(), 4);

        // Budgets are deduplicated and sorted ascending; saved overhead is non-decreasing.
        let mut prev_budget = 0usize;
        let mut prev_saved = 0u64;
        for pt in &frontier {
            assert!(pt.l1i_budget_bytes > prev_budget);
            assert!(pt.total_l1i_bytes <= pt.l1i_budget_bytes);
            assert!(pt.total_call_overhead_saved >= prev_saved);
            assert_eq!(pt.cold_never_count, 1);
            assert_eq!(pt.inline_always_count, 1);
            prev_budget = pt.l1i_budget_bytes;
            prev_saved = pt.total_call_overhead_saved;
        }

        let report_32k = plan_default_l1i_inlining(&fns);
        let rendered = render_inline_attribute_map(&report_32k);
        assert!(rendered.contains("L1i Inlining Plan:"));
        assert!(rendered.contains("#[cold]\n#[inline(never)]\n// -> fn cold_abort"));
        assert!(rendered.contains("#[inline(always)]\n// -> fn leaf_add"));
        assert!(rendered.contains("#[inline]\n// -> fn fast_hash"));
    }
}
