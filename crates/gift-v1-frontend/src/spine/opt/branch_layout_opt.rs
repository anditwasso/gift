// SPDX-License-Identifier: MPL-2.0
// @spec(OPT-BRANCH-LAYOUT-PETTIS)
#![forbid(unsafe_code)]

//! Pettis-Hansen Hot/Cold Branch Ordering & Jump-Table Density Planner
//! (`p1_branch_layout_opt`).
//!
//! Deterministic, integer-only, zero-unsafe branch layout and dispatch strategy
//! planner for Gift P-1 `match` / switch lowering. Operates exclusively with
//! ordered collections (`BTreeMap`, `BTreeSet`, `Vec`) and exact basis-point
//! integer arithmetic (`10_000 bps = 100%`).
//!
//! Responsibilities:
//!
//!   **Static branch-weight estimation**: assigns Ball-Larus-style heuristic
//!    weights when `static_weight_bps == 0` and normalizes all arm weights to
//!    sum to exactly `10_000` bps via largest-remainder apportionment.
//!
//!   **Dispatch strategy selection**:
//!
//!   `DirectJumpTable { span, density_bps }` when distinct tagged
//!      `arm_count >= 4` and exact integer density `arm_count * 10_000 / span >= 5_000` bps;
//!
//!   `BinarySearchTree` when sparse and `arm_count >= 6`;
//!
//!   `LinearFallthrough` ordered hot-first otherwise;
//!
//!   `MatchesMacro` via membership-predicate planning when a match reduces
//!      to a small pure tag-membership test.
//!
//!   **Pettis-Hansen hot/cold ordering**: places hot arms first in descending
//!    weight order, sinks all `is_error_or_halt` arms to the tail, and emits
//!    `#[cold]` + `#[inline(never)]` helper metadata for every sunk cold arm.
//!
//!   **Exact expected comparison accounting**: computes exact fixed-point
//!    expected comparisons (scaled by `10_000`) before and after reordering,
//!    plus exact dispatch comparisons under the chosen strategy.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// Exact basis-point scale (`10_000` bps equals 100%, or 1 comparison unit).
pub const BPS_SCALE: u32 = 10_000;

/// Basis-point scale as `u64` for overflow-safe comparison accounting.
pub const BPS_SCALE_U64: u64 = 10_000;

/// Basis-point scale as `u128` for intermediate density and apportionment math.
const BPS_SCALE_U128: u128 = 10_000;

/// Minimum number of distinct tagged arms required to emit a direct jump table.
pub const JUMP_TABLE_MIN_ARMS: usize = 4;

/// Minimum tag-space density in basis points (50%) required for a direct jump table.
pub const JUMP_TABLE_MIN_DENSITY_BPS: u32 = 5_000;

/// Minimum number of distinct tagged arms required to emit a binary search tree
/// when the tag space is too sparse for a direct jump table.
pub const BINARY_SEARCH_MIN_ARMS: usize = 6;

/// Maximum number of tagged arms considered for `MatchesMacro` predicate lowering.
pub const MATCHES_MACRO_MAX_ARMS: usize = 3;

/// Heuristic raw weight for a normal tagged hot arm when no static weight is provided.
pub const DEFAULT_HOT_ARM_WEIGHT: u32 = 6_000;

/// Heuristic raw weight for an early-return non-error arm when no static weight is provided.
pub const DEFAULT_EARLY_RETURN_WEIGHT: u32 = 2_500;

/// Heuristic raw weight for a non-error wildcard/default arm when no static weight is provided.
pub const DEFAULT_WILDCARD_WEIGHT: u32 = 1_500;

/// Heuristic raw weight for an error/halt arm when no static weight is provided.
pub const DEFAULT_ERROR_OR_HALT_WEIGHT: u32 = 200;

/// Canonical attribute list applied to every sunk cold helper function.
pub const COLD_HELPER_ATTRS: [&str; 2] = ["#[cold]", "#[inline(never)]"];

/// Input descriptor for a single branch arm in a `match` / switch construct.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BranchArm {
    /// Integer discriminant tag, or `None` for a wildcard/default arm.
    pub tag_value: Option<i64>,
    /// Human-readable arm label or block identifier.
    pub label: String,
    /// True when the arm terminates in an error, trap, panic, or halt.
    pub is_error_or_halt: bool,
    /// True when the arm performs an early return from the enclosing function.
    pub is_early_return: bool,
    /// Caller-supplied static probability weight in basis points (`0` triggers heuristic estimation).
    pub static_weight_bps: u32,
}

/// Dispatch lowering strategy selected for a `match` / switch construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DispatchStrategy {
    /// Dense integer range lowered to an O(1) indexed jump table.
    DirectJumpTable {
        /// Inclusive tag span `max_tag - min_tag + 1` (saturated at `u64::MAX`).
        span: u64,
        /// Exact integer density `arm_count * 10_000 / span` in basis points.
        density_bps: u32,
    },
    /// Sparse tag set with 6 or more distinct tags lowered to a balanced BST.
    BinarySearchTree,
    /// Small or sparse tag set ordered hot-first as sequential comparisons.
    LinearFallthrough,
    /// Pure boolean membership predicate lowered to Rust `matches!(...)`.
    MatchesMacro,
}

/// A single arm in the final Pettis-Hansen layout order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlannedBranchArm {
    /// Zero-based index of this arm in the original input slice.
    pub original_index: usize,
    /// Zero-based index of this arm in the reordered output layout.
    pub planned_index: usize,
    /// Original arm descriptor.
    pub arm: BranchArm,
    /// Normalized static probability weight in basis points (sums to `10_000` across non-empty arms).
    pub effective_weight_bps: u32,
    /// True when this arm was sunk to the cold tail (`is_error_or_halt`).
    pub is_cold: bool,
    /// Outlined cold helper function symbol when `is_cold` is true.
    pub cold_helper_name: Option<String>,
    /// Required Rust attributes for the outlined cold helper (`#[cold]`, `#[inline(never)]`).
    pub helper_attributes: Vec<String>,
}

/// Metadata for an outlined cold helper generated for a sunk `is_error_or_halt` arm.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ColdHelperSpec {
    /// Deterministic Rust identifier for the outlined helper function.
    pub helper_name: String,
    /// Original arm label.
    pub arm_label: String,
    /// Zero-based index in the original input slice.
    pub original_index: usize,
    /// Zero-based index in the reordered layout.
    pub planned_index: usize,
    /// Normalized arm weight in basis points.
    pub effective_weight_bps: u32,
    /// Exact attributes attached to the helper (`#[cold]`, `#[inline(never)]`).
    pub attributes: Vec<String>,
}

/// Complete deterministic branch layout and dispatch strategy plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchLayoutPlan {
    /// Selected lowering strategy (`DirectJumpTable`, `BinarySearchTree`, `LinearFallthrough`, or `MatchesMacro`).
    pub strategy: DispatchStrategy,
    /// Number of distinct integer tags present across all input arms.
    pub distinct_tag_count: usize,
    /// Minimum discriminant tag if at least one tagged arm exists.
    pub min_tag: Option<i64>,
    /// Maximum discriminant tag if at least one tagged arm exists.
    pub max_tag: Option<i64>,
    /// Inclusive tag span `max_tag - min_tag + 1` (0 when no tagged arms exist).
    pub tag_span: u64,
    /// Exact integer density `distinct_tag_count * 10_000 / tag_span` in basis points.
    pub density_bps: u32,
    /// Arms ordered by Pettis-Hansen hot-first / cold-tail placement.
    pub ordered_arms: Vec<PlannedBranchArm>,
    /// Outlined `#[cold] #[inline(never)]` helper specifications for all sunk error/halt arms.
    pub cold_helpers: Vec<ColdHelperSpec>,
    /// Deterministic O(log N) lookup from integer tag to `ordered_arms` index.
    pub tag_to_ordered_index: BTreeMap<i64, usize>,
    /// Ordered set of labels belonging to sunk cold arms.
    pub cold_arm_labels: BTreeSet<String>,
    /// Exact expected linear comparisons before reordering, scaled by `10_000` (`10_000` = 1 comparison).
    pub expected_comparisons_before_bps: u64,
    /// Exact expected linear comparisons after Pettis-Hansen reordering, scaled by `10_000`.
    pub expected_comparisons_after_bps: u64,
    /// Exact expected comparisons under the selected `DispatchStrategy`, scaled by `10_000`.
    pub expected_dispatch_comparisons_bps: u64,
    /// Exact linear comparison reduction (`before - after`, saturating at 0), scaled by `10_000`.
    pub expected_comparison_reduction_bps: u64,
    /// Exact comparison reduction from original linear order to selected strategy, scaled by `10_000`.
    pub dispatch_comparison_reduction_bps: u64,
}

/// Computes a raw heuristic static weight for a single arm when its
/// `static_weight_bps` is `0`.
pub fn heuristic_raw_weight(arm: &BranchArm) -> u32 {
    if arm.static_weight_bps > 0 {
        arm.static_weight_bps
    } else if arm.is_error_or_halt {
        DEFAULT_ERROR_OR_HALT_WEIGHT
    } else if arm.tag_value.is_none() {
        DEFAULT_WILDCARD_WEIGHT
    } else if arm.is_early_return {
        DEFAULT_EARLY_RETURN_WEIGHT
    } else {
        DEFAULT_HOT_ARM_WEIGHT
    }
}

/// Estimates and normalizes static branch weights in exact integer basis points
/// so that non-empty slices sum to exactly `10_000` bps.
///
/// Uses deterministic largest-remainder (Hamilton) apportionment with tie-breaks
/// by original index so there are zero rounding drift or floating-point errors.
pub fn estimate_static_arm_weights(arms: &[BranchArm]) -> Vec<u32> {
    if arms.is_empty() {
        return Vec::new();
    }

    let raw_weights: Vec<u128> = arms
        .iter()
        .map(|arm| u128::from(heuristic_raw_weight(arm)))
        .collect();
    let total_raw: u128 = raw_weights.iter().copied().sum();

    if total_raw == 0 {
        // Fallback uniform distribution if all raw weights were somehow zero.
        let count = arms.len() as u128;
        let base = (BPS_SCALE_U128 / count) as u32;
        let rem = (BPS_SCALE_U128 % count) as usize;
        let mut uniform = vec![base; arms.len()];
        for slot in uniform.iter_mut().take(rem) {
            *slot = slot.saturating_add(1);
        }
        return uniform;
    }

    let mut normalized: Vec<u32> = Vec::with_capacity(arms.len());
    let mut remainders: Vec<(u128, usize)> = Vec::with_capacity(arms.len());
    let mut allocated: u32 = 0;

    for (idx, &raw) in raw_weights.iter().enumerate() {
        let scaled = raw.saturating_mul(BPS_SCALE_U128);
        let floor_bps = (scaled / total_raw) as u32;
        let remainder = scaled % total_raw;
        normalized.push(floor_bps);
        remainders.push((remainder, idx));
        allocated = allocated.saturating_add(floor_bps);
    }

    let leftover = BPS_SCALE.saturating_sub(allocated) as usize;
    if leftover > 0 {
        // Sort by descending remainder, then ascending original index for determinism.
        remainders.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for &(_, idx) in remainders.iter().take(leftover) {
            normalized[idx] = normalized[idx].saturating_add(1);
        }
    }

    normalized
}

/// Returns a cloned arm list with `static_weight_bps` populated by
/// [`estimate_static_arm_weights`].
pub fn with_estimated_static_weights(arms: &[BranchArm]) -> Vec<BranchArm> {
    let weights = estimate_static_arm_weights(arms);
    arms.iter()
        .zip(weights.iter().copied())
        .map(|(arm, w)| {
            let mut updated = arm.clone();
            updated.static_weight_bps = w;
            updated
        })
        .collect()
}

/// Computes exact `(distinct_tag_count, min_tag, max_tag, span, density_bps)`
/// using overflow-safe `i128` / `u128` integer arithmetic.
pub fn compute_tag_density(arms: &[BranchArm]) -> (usize, Option<i64>, Option<i64>, u64, u32) {
    let mut distinct_tags: BTreeSet<i64> = BTreeSet::new();
    for arm in arms {
        if let Some(tag) = arm.tag_value {
            distinct_tags.insert(tag);
        }
    }

    let count = distinct_tags.len();
    if count == 0 {
        return (0, None, None, 0, 0);
    }

    let min_tag = distinct_tags.first().copied();
    let max_tag = distinct_tags.last().copied();
    let (Some(lo), Some(hi)) = (min_tag, max_tag) else {
        return (0, None, None, 0, 0);
    };

    // Inclusive span: (hi - lo + 1) computed in i128 to prevent i64 overflow.
    let span_i128 = i128::from(hi) - i128::from(lo) + 1;
    let span_u128 = if span_i128 <= 0 {
        1u128
    } else {
        span_i128 as u128
    };
    let span_u64 = u64::try_from(span_u128).unwrap_or(u64::MAX);

    let density_u128 = (count as u128).saturating_mul(BPS_SCALE_U128) / span_u128;
    let density_bps = u32::try_from(density_u128).unwrap_or(BPS_SCALE);

    (count, Some(lo), Some(hi), span_u64, density_bps)
}

/// Selects the canonical dispatch strategy from distinct tag count, span, and
/// exact integer basis-point density:
///
///   `DirectJumpTable` when `arm_count >= 4` and `density_bps >= 5_000` bps;
///
///   `BinarySearchTree` when sparse and `arm_count >= 6`;
///
///   `LinearFallthrough` otherwise.
pub fn select_dispatch_strategy(
    distinct_tag_count: usize,
    span: u64,
    density_bps: u32,
) -> DispatchStrategy {
    if distinct_tag_count >= JUMP_TABLE_MIN_ARMS && density_bps >= JUMP_TABLE_MIN_DENSITY_BPS {
        DispatchStrategy::DirectJumpTable { span, density_bps }
    } else if distinct_tag_count >= BINARY_SEARCH_MIN_ARMS {
        DispatchStrategy::BinarySearchTree
    } else {
        DispatchStrategy::LinearFallthrough
    }
}

/// Plans match dispatch strategy and Pettis-Hansen hot/cold arm ordering.
///
/// Guarantees:
///
///   Selects `DirectJumpTable` when distinct tagged `arm_count >= 4` and
///   exact density `arm_count * 10_000 / span >= 5_000` bps;
///
///   Selects `BinarySearchTree` when sparse and `arm_count >= 6`;
///
///   Selects `LinearFallthrough` ordered hot-first otherwise;
///
///   Sinks every `is_error_or_halt` arm to the tail and attaches
///   `#[cold]` and `#[inline(never)]` helper metadata;
///
///   Computes exact expected comparisons before vs after reordering in
///   integer basis points (`10_000` = 1 comparison).
pub fn plan_match_dispatch_and_layout(arms: &[BranchArm]) -> BranchLayoutPlan {
    let (distinct_tag_count, min_tag, max_tag, tag_span, density_bps) = compute_tag_density(arms);
    let strategy = select_dispatch_strategy(distinct_tag_count, tag_span, density_bps);
    build_layout_plan(
        arms,
        strategy,
        distinct_tag_count,
        min_tag,
        max_tag,
        tag_span,
        density_bps,
    )
}

/// Specialized planner for pure boolean membership predicates (e.g.
/// `matches!(scrutinee, A | B)`).
///
/// Selects [`DispatchStrategy::MatchesMacro`] when there are `1..=3` distinct
/// tagged arms, zero `is_error_or_halt` arms, and at most one wildcard arm;
/// otherwise delegates to [`plan_match_dispatch_and_layout`].
pub fn plan_membership_predicate_dispatch(arms: &[BranchArm]) -> BranchLayoutPlan {
    let (distinct_tag_count, min_tag, max_tag, tag_span, density_bps) = compute_tag_density(arms);
    let has_error_arm = arms.iter().any(|arm| arm.is_error_or_halt);
    let wildcard_count = arms.iter().filter(|arm| arm.tag_value.is_none()).count();

    if !has_error_arm
        && (1..=MATCHES_MACRO_MAX_ARMS).contains(&distinct_tag_count)
        && wildcard_count <= 1
    {
        build_layout_plan(
            arms,
            DispatchStrategy::MatchesMacro,
            distinct_tag_count,
            min_tag,
            max_tag,
            tag_span,
            density_bps,
        )
    } else {
        let strategy = select_dispatch_strategy(distinct_tag_count, tag_span, density_bps);
        build_layout_plan(
            arms,
            strategy,
            distinct_tag_count,
            min_tag,
            max_tag,
            tag_span,
            density_bps,
        )
    }
}

/// Core layout builder shared by [`plan_match_dispatch_and_layout`] and
/// [`plan_membership_predicate_dispatch`].
fn build_layout_plan(
    arms: &[BranchArm],
    strategy: DispatchStrategy,
    distinct_tag_count: usize,
    min_tag: Option<i64>,
    max_tag: Option<i64>,
    tag_span: u64,
    density_bps: u32,
) -> BranchLayoutPlan {
    let weights = estimate_static_arm_weights(arms);

    let expected_comparisons_before_bps = compute_expected_linear_comparisons_bps(
        arms.iter()
            .zip(weights.iter().copied())
            .map(|(arm, w)| (arm.tag_value.is_none(), w)),
    );

    // Deterministic Pettis-Hansen ordering key:
    // 1. Hot/normal arms before cold (`is_error_or_halt`) arms.
    // 2. Within hot/cold bucket, tagged arms before wildcard (`None`) so
    //    wildcard fallbacks never shadow explicit tags.
    // 3. Descending effective weight (hottest first).
    // 4. Non-early-return before early-return on equal weight.
    // 5. Ascending tag value, then label, then original index for total determinism.
    let mut indexed: Vec<(usize, &BranchArm, u32)> = arms
        .iter()
        .zip(weights.iter().copied())
        .enumerate()
        .map(|(idx, (arm, w))| (idx, arm, w))
        .collect();

    indexed.sort_by(|a, b| {
        let a_cold = a.1.is_error_or_halt;
        let b_cold = b.1.is_error_or_halt;
        let a_wild = a.1.tag_value.is_none();
        let b_wild = b.1.tag_value.is_none();

        a_cold
            .cmp(&b_cold)
            .then_with(|| a_wild.cmp(&b_wild))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.1.is_early_return.cmp(&b.1.is_early_return))
            .then_with(|| a.1.tag_value.cmp(&b.1.tag_value))
            .then_with(|| a.1.label.cmp(&b.1.label))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut ordered_arms: Vec<PlannedBranchArm> = Vec::with_capacity(arms.len());
    let mut cold_helpers: Vec<ColdHelperSpec> = Vec::new();
    let mut tag_to_ordered_index: BTreeMap<i64, usize> = BTreeMap::new();
    let mut cold_arm_labels: BTreeSet<String> = BTreeSet::new();

    for (planned_idx, (orig_idx, arm, effective_weight_bps)) in indexed.into_iter().enumerate() {
        let is_cold = arm.is_error_or_halt;
        let (cold_helper_name, helper_attributes) = if is_cold {
            let helper_name = make_cold_helper_name(&arm.label, planned_idx);
            let attrs: Vec<String> = COLD_HELPER_ATTRS.iter().map(|s| (*s).to_string()).collect();
            cold_helpers.push(ColdHelperSpec {
                helper_name: helper_name.clone(),
                arm_label: arm.label.clone(),
                original_index: orig_idx,
                planned_index: planned_idx,
                effective_weight_bps,
                attributes: attrs.clone(),
            });
            cold_arm_labels.insert(arm.label.clone());
            (Some(helper_name), attrs)
        } else {
            (None, Vec::new())
        };

        if let Some(tag) = arm.tag_value {
            tag_to_ordered_index.entry(tag).or_insert(planned_idx);
        }

        ordered_arms.push(PlannedBranchArm {
            original_index: orig_idx,
            planned_index: planned_idx,
            arm: arm.clone(),
            effective_weight_bps,
            is_cold,
            cold_helper_name,
            helper_attributes,
        });
    }

    let expected_comparisons_after_bps = compute_expected_linear_comparisons_bps(
        ordered_arms
            .iter()
            .map(|p| (p.arm.tag_value.is_none(), p.effective_weight_bps)),
    );

    let expected_dispatch_comparisons_bps = compute_strategy_expected_comparisons_bps(
        strategy,
        &ordered_arms,
        expected_comparisons_after_bps,
    );

    let expected_comparison_reduction_bps =
        expected_comparisons_before_bps.saturating_sub(expected_comparisons_after_bps);
    let dispatch_comparison_reduction_bps =
        expected_comparisons_before_bps.saturating_sub(expected_dispatch_comparisons_bps);

    BranchLayoutPlan {
        strategy,
        distinct_tag_count,
        min_tag,
        max_tag,
        tag_span,
        density_bps,
        ordered_arms,
        cold_helpers,
        tag_to_ordered_index,
        cold_arm_labels,
        expected_comparisons_before_bps,
        expected_comparisons_after_bps,
        expected_dispatch_comparisons_bps,
        expected_comparison_reduction_bps,
        dispatch_comparison_reduction_bps,
    }
}

/// Computes exact expected comparisons in basis points (`10_000` = 1 comparison)
/// for a sequential linear scan over `(is_wildcard, weight_bps)` pairs.
///
/// The arm at 0-based position `pos` requires `pos + 1` comparisons, except a
/// trailing wildcard arm (`pos + 1 == len && is_wildcard`) which requires `pos`
/// comparisons because no tag check is performed on the final fallback.
fn compute_expected_linear_comparisons_bps<I>(sequence: I) -> u64
where
    I: IntoIterator<Item = (bool, u32)>,
{
    let items: Vec<(bool, u32)> = sequence.into_iter().collect();
    let len = items.len();
    if len == 0 {
        return 0;
    }

    let mut total: u64 = 0;
    for (pos, (is_wildcard, weight_bps)) in items.into_iter().enumerate() {
        let comparisons = if pos + 1 == len && is_wildcard {
            pos as u64
        } else {
            (pos + 1) as u64
        };
        total = total.saturating_add(u64::from(weight_bps).saturating_mul(comparisons));
    }
    total
}

/// Computes exact expected comparisons under the chosen [`DispatchStrategy`]
/// scaled by `10_000`.
fn compute_strategy_expected_comparisons_bps(
    strategy: DispatchStrategy,
    ordered_arms: &[PlannedBranchArm],
    linear_after_bps: u64,
) -> u64 {
    if ordered_arms.is_empty() {
        return 0;
    }

    match strategy {
        DispatchStrategy::DirectJumpTable { .. } => {
            // Single bounds check + O(1) indexed jump table lookup for every input.
            let total_weight: u64 = ordered_arms
                .iter()
                .map(|p| u64::from(p.effective_weight_bps))
                .sum();
            total_weight
        }
        DispatchStrategy::BinarySearchTree => {
            compute_balanced_bst_expected_comparisons_bps(ordered_arms)
        }
        DispatchStrategy::LinearFallthrough | DispatchStrategy::MatchesMacro => linear_after_bps,
    }
}

/// Computes exact expected comparisons in a balanced binary search tree over
/// all sorted distinct integer tags (scaled by `10_000`).
fn compute_balanced_bst_expected_comparisons_bps(ordered_arms: &[PlannedBranchArm]) -> u64 {
    let mut distinct_tags: BTreeSet<i64> = BTreeSet::new();
    for planned in ordered_arms {
        if let Some(tag) = planned.arm.tag_value {
            distinct_tags.insert(tag);
        }
    }

    let sorted_tags: Vec<i64> = distinct_tags.into_iter().collect();
    if sorted_tags.is_empty() {
        return 0;
    }

    let mut tag_depths: BTreeMap<i64, u64> = BTreeMap::new();
    assign_balanced_bst_depths(&sorted_tags, 1, &mut tag_depths);

    let max_depth = tag_depths.values().copied().max().unwrap_or(1);
    let mut total: u64 = 0;

    for planned in ordered_arms {
        let depth = match planned.arm.tag_value {
            Some(tag) => tag_depths.get(&tag).copied().unwrap_or(max_depth),
            None => max_depth,
        };
        total = total.saturating_add(u64::from(planned.effective_weight_bps).saturating_mul(depth));
    }

    total
}

/// Recursively assigns 1-based probe depths for a balanced binary search tree
/// over a sorted slice of tags.
fn assign_balanced_bst_depths(sorted_tags: &[i64], depth: u64, depths: &mut BTreeMap<i64, u64>) {
    if sorted_tags.is_empty() {
        return;
    }
    let mid = sorted_tags.len() / 2;
    depths.insert(sorted_tags[mid], depth);
    assign_balanced_bst_depths(&sorted_tags[..mid], depth.saturating_add(1), depths);
    assign_balanced_bst_depths(&sorted_tags[mid + 1..], depth.saturating_add(1), depths);
}

/// Produces a deterministic, valid Rust identifier for an outlined cold helper.
fn make_cold_helper_name(label: &str, planned_idx: usize) -> String {
    let mut sanitized = String::with_capacity(label.len());
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            sanitized.push(ch.to_ascii_lowercase());
        } else if !sanitized.ends_with('_') {
            sanitized.push('_');
        }
    }
    let trimmed = sanitized.trim_matches('_');
    if trimmed.is_empty() {
        format!("cold_branch_arm_{planned_idx}")
    } else {
        format!("cold_branch_{trimmed}_{planned_idx}")
    }
}

/// Emits a deterministic Rust0 codegen skeleton demonstrating the selected
/// dispatch strategy and outlined `#[cold] #[inline(never)]` helper stubs.
pub fn emit_rust0_dispatch_skeleton(plan: &BranchLayoutPlan, scrutinee: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Strategy: {:?} | density={} bps | expected_cmp_before={} bps | expected_cmp_after={} bps",
        plan.strategy,
        plan.density_bps,
        plan.expected_comparisons_before_bps,
        plan.expected_comparisons_after_bps
    );

    match plan.strategy {
        DispatchStrategy::MatchesMacro => {
            let mut tags: Vec<String> = Vec::new();
            for planned in &plan.ordered_arms {
                if let Some(tag) = planned.arm.tag_value {
                    tags.push(tag.to_string());
                }
            }
            let pattern = if tags.is_empty() {
                "_".to_string()
            } else {
                tags.join(" | ")
            };
            let _ = writeln!(out, "let matched = matches!({scrutinee}, {pattern});");
        }
        DispatchStrategy::DirectJumpTable { .. }
        | DispatchStrategy::BinarySearchTree
        | DispatchStrategy::LinearFallthrough => {
            let _ = writeln!(out, "match {scrutinee} {{");
            for planned in &plan.ordered_arms {
                let pat = match planned.arm.tag_value {
                    Some(tag) => tag.to_string(),
                    None => "_".to_string(),
                };
                if let Some(helper) = &planned.cold_helper_name {
                    let _ = writeln!(out, "    {pat} => {helper}(),");
                } else {
                    let _ = writeln!(out, "    {pat} => /* hot: {} */ {{}},", planned.arm.label);
                }
            }
            let _ = writeln!(out, "}}");
        }
    }

    for helper in &plan.cold_helpers {
        let _ = writeln!(out);
        for attr in &helper.attributes {
            let _ = writeln!(out, "{attr}");
        }
        let _ = writeln!(
            out,
            "fn {}() {{ /* cold arm: {} (weight={} bps) */ }}",
            helper.helper_name, helper.arm_label, helper.effective_weight_bps
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm(
        tag: Option<i64>,
        label: &str,
        is_error_or_halt: bool,
        is_early_return: bool,
        static_weight_bps: u32,
    ) -> BranchArm {
        BranchArm {
            tag_value: tag,
            label: label.to_string(),
            is_error_or_halt,
            is_early_return,
            static_weight_bps,
        }
    }

    #[test]
    fn test_dense_jump_table_selection_exact_bps() {
        // 4 contiguous tags: span = 4, density = 4 * 10_000 / 4 = 10_000 bps.
        let contiguous = vec![
            arm(Some(0), "init", false, false, 4_000),
            arm(Some(1), "run", false, false, 3_000),
            arm(Some(2), "pause", false, false, 2_000),
            arm(Some(3), "stop", false, true, 1_000),
        ];
        let plan_full = plan_match_dispatch_and_layout(&contiguous);
        assert_eq!(
            plan_full.strategy,
            DispatchStrategy::DirectJumpTable {
                span: 4,
                density_bps: 10_000,
            }
        );
        assert_eq!(plan_full.expected_dispatch_comparisons_bps, 10_000);

        // 4 tags over span 7 (0, 2, 4, 6): density = 4 * 10_000 / 7 = 5_714 bps >= 5_000 bps.
        let half_dense = vec![
            arm(Some(0), "a", false, false, 2_500),
            arm(Some(2), "b", false, false, 2_500),
            arm(Some(4), "c", false, false, 2_500),
            arm(Some(6), "d", false, false, 2_500),
        ];
        let plan_half = plan_match_dispatch_and_layout(&half_dense);
        assert_eq!(
            plan_half.strategy,
            DispatchStrategy::DirectJumpTable {
                span: 7,
                density_bps: 5_714,
            }
        );

        // 4 tags over span 9 (0, 3, 6, 8): density = 4 * 10_000 / 9 = 4_444 bps < 5_000 bps -> LinearFallthrough.
        let below_threshold = vec![
            arm(Some(0), "a", false, false, 2_500),
            arm(Some(3), "b", false, false, 2_500),
            arm(Some(6), "c", false, false, 2_500),
            arm(Some(8), "d", false, false, 2_500),
        ];
        let plan_below = plan_match_dispatch_and_layout(&below_threshold);
        assert_eq!(plan_below.strategy, DispatchStrategy::LinearFallthrough);
        assert_eq!(plan_below.density_bps, 4_444);
    }

    #[test]
    fn test_sparse_binary_search_selection() {
        // 6 sparse tags: span = 501, density = 6 * 10_000 / 501 = 119 bps < 5_000 bps.
        let sparse = vec![
            arm(Some(0), "opcode_0", false, false, 2_000),
            arm(Some(100), "opcode_100", false, false, 2_000),
            arm(Some(200), "opcode_200", false, false, 2_000),
            arm(Some(300), "opcode_300", false, false, 1_500),
            arm(Some(400), "opcode_400", false, false, 1_500),
            arm(Some(500), "opcode_500", false, false, 1_000),
        ];
        let plan = plan_match_dispatch_and_layout(&sparse);
        assert_eq!(plan.strategy, DispatchStrategy::BinarySearchTree);
        assert_eq!(plan.distinct_tag_count, 6);
        assert_eq!(plan.tag_span, 501);
        assert_eq!(plan.density_bps, 119);
        assert!(
            plan.expected_dispatch_comparisons_bps < plan.expected_comparisons_after_bps,
            "balanced BST comparisons should beat linear fallthrough on 6 uniform-ish arms"
        );
    }

    #[test]
    fn test_hot_cold_reordering_sinks_errors_and_marks_cold_helpers() {
        // Error arms appear first in source order; hot arms appear last.
        let arms = vec![
            arm(Some(99), "panic_overflow", true, false, 200),
            arm(Some(98), "err_invalid", true, false, 300),
            arm(Some(1), "fast_path", false, false, 8_000),
            arm(Some(2), "secondary_path", false, true, 1_500),
        ];
        let plan = plan_match_dispatch_and_layout(&arms);
        assert_eq!(plan.strategy, DispatchStrategy::LinearFallthrough);

        // Hot arms come first by descending weight, cold error arms sunk to tail.
        let labels: Vec<&str> = plan
            .ordered_arms
            .iter()
            .map(|p| p.arm.label.as_str())
            .collect();
        assert_eq!(
            labels,
            vec![
                "fast_path",
                "secondary_path",
                "err_invalid",
                "panic_overflow"
            ]
        );

        // Cold arms carry exact #[cold] #[inline(never)] attributes.
        assert_eq!(plan.cold_helpers.len(), 2);
        for helper in &plan.cold_helpers {
            assert_eq!(
                helper.attributes,
                vec!["#[cold]".to_string(), "#[inline(never)]".to_string()]
            );
        }
        assert!(plan.cold_arm_labels.contains("panic_overflow"));
        assert!(plan.cold_arm_labels.contains("err_invalid"));

        // Exact expected comparisons:
        // Before: 200*1 + 300*2 + 8000*3 + 1500*4 = 200 + 600 + 24000 + 6000 = 30_800
        // After:  8000*1 + 1500*2 + 300*3 + 200*4 = 8000 + 3000 + 900 + 800 = 12_700
        assert_eq!(plan.expected_comparisons_before_bps, 30_800);
        assert_eq!(plan.expected_comparisons_after_bps, 12_700);
        assert_eq!(plan.expected_comparison_reduction_bps, 18_100);
    }

    #[test]
    fn test_linear_fallthrough_hot_first_with_wildcard_tail() {
        let arms = vec![
            arm(Some(10), "rare_hit", false, true, 1_000),
            arm(Some(20), "hot_hit", false, false, 7_000),
            arm(None, "default_ok", false, false, 2_000),
        ];
        let plan = plan_match_dispatch_and_layout(&arms);
        assert_eq!(plan.strategy, DispatchStrategy::LinearFallthrough);

        let labels: Vec<&str> = plan
            .ordered_arms
            .iter()
            .map(|p| p.arm.label.as_str())
            .collect();
        // Tagged arms sorted hot-first, wildcard remains after tagged arms.
        assert_eq!(labels, vec!["hot_hit", "rare_hit", "default_ok"]);

        // Before: 1000*1 + 7000*2 + 2000*2 (trailing wildcard needs 2 checks) = 19_000
        // After:  7000*1 + 1000*2 + 2000*2 = 13_000
        assert_eq!(plan.expected_comparisons_before_bps, 19_000);
        assert_eq!(plan.expected_comparisons_after_bps, 13_000);
        assert_eq!(plan.expected_comparison_reduction_bps, 6_000);
    }

    #[test]
    fn test_static_weight_estimation_heuristics_and_normalization() {
        let arms = vec![
            arm(Some(1), "hot_normal", false, false, 0),
            arm(Some(2), "early_ret", false, true, 0),
            arm(Some(3), "halt_err", true, false, 0),
            arm(None, "wildcard_ok", false, false, 0),
        ];
        let weights = estimate_static_arm_weights(&arms);
        assert_eq!(weights.len(), 4);
        assert_eq!(weights.iter().copied().sum::<u32>(), BPS_SCALE);
        assert!(weights[0] > weights[1]);
        assert!(weights[1] > weights[3]);
        assert!(weights[3] > weights[2]);

        let populated = with_estimated_static_weights(&arms);
        assert_eq!(populated[0].static_weight_bps, weights[0]);
    }

    #[test]
    fn test_negative_and_wide_i64_tag_span_overflow_safe() {
        let neg_dense = vec![
            arm(Some(-2), "m2", false, false, 2_500),
            arm(Some(-1), "m1", false, false, 2_500),
            arm(Some(0), "z0", false, false, 2_500),
            arm(Some(1), "p1", false, false, 2_500),
        ];
        let plan_neg = plan_match_dispatch_and_layout(&neg_dense);
        assert_eq!(
            plan_neg.strategy,
            DispatchStrategy::DirectJumpTable {
                span: 4,
                density_bps: 10_000,
            }
        );

        let extreme_sparse = vec![
            arm(Some(i64::MIN), "min", false, false, 1_500),
            arm(Some(-1_000), "n1", false, false, 1_500),
            arm(Some(0), "zero", false, false, 2_000),
            arm(Some(1_000), "p1", false, false, 2_000),
            arm(Some(1_000_000), "p2", false, false, 1_500),
            arm(Some(i64::MAX), "max", false, false, 1_500),
        ];
        let plan_wide = plan_match_dispatch_and_layout(&extreme_sparse);
        assert_eq!(plan_wide.strategy, DispatchStrategy::BinarySearchTree);
        assert_eq!(plan_wide.tag_span, u64::MAX);
        assert_eq!(plan_wide.density_bps, 0);
    }

    #[test]
    fn test_matches_macro_predicate_dispatch() {
        let pred = vec![
            arm(Some(1), "is_yes_a", false, false, 5_000),
            arm(Some(2), "is_yes_b", false, false, 3_000),
            arm(None, "is_no", false, false, 2_000),
        ];
        let plan = plan_membership_predicate_dispatch(&pred);
        assert_eq!(plan.strategy, DispatchStrategy::MatchesMacro);
        let code = emit_rust0_dispatch_skeleton(&plan, "tag");
        assert!(code.contains("matches!(tag, 1 | 2)"));
    }

    #[test]
    fn test_determinism_and_rust0_skeleton_emission() {
        let arms_a = vec![
            arm(Some(404), "err_not_found", true, false, 100),
            arm(Some(200), "ok", false, false, 8_500),
            arm(Some(304), "not_modified", false, true, 1_300),
            arm(Some(500), "err_internal", true, false, 100),
        ];
        let arms_b = vec![
            arm(Some(500), "err_internal", true, false, 100),
            arm(Some(304), "not_modified", false, true, 1_300),
            arm(Some(200), "ok", false, false, 8_500),
            arm(Some(404), "err_not_found", true, false, 100),
        ];

        let plan_a1 = plan_match_dispatch_and_layout(&arms_a);
        let plan_a2 = plan_match_dispatch_and_layout(&arms_a);
        assert_eq!(plan_a1, plan_a2);

        let plan_b = plan_match_dispatch_and_layout(&arms_b);
        let labels_a: Vec<&str> = plan_a1
            .ordered_arms
            .iter()
            .map(|p| p.arm.label.as_str())
            .collect();
        let labels_b: Vec<&str> = plan_b
            .ordered_arms
            .iter()
            .map(|p| p.arm.label.as_str())
            .collect();
        assert_eq!(labels_a, labels_b);
        assert_eq!(plan_a1.tag_to_ordered_index, plan_b.tag_to_ordered_index);

        let skeleton = emit_rust0_dispatch_skeleton(&plan_a1, "status_code");
        assert!(skeleton.contains("#[cold]"));
        assert!(skeleton.contains("#[inline(never)]"));
        assert!(skeleton.contains("cold_branch_err_internal_"));
        assert!(skeleton.contains("cold_branch_err_not_found_"));
    }
}
