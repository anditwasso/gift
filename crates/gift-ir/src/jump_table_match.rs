//! Maranget optimal decision-tree compiler and switch jump-table density planner.
//!
//! Provides two deterministic, zero-dependency IR lowering passes for `gift-ir`:
//! 1. **Switch Jump-Table Density Planner** (`plan_switch_lowering`): partitions
//!    sorted integer switch arms using overflow-safe `i128` basis-point density
//!    (`rho_bps = k * 10_000 / (max - min + 1)`) into O(1) bounds-checked
//!    `JumpTable` clusters (`>= 4` arms and `>= 4_000` bps), balanced binary
//!    search trees for sparse ranges, and linear chains for tiny arm sets
//!    (`<= 3` arms), with exact worst-case conditional branch depth.
//! 2. **Maranget Necessity-Heuristic Decision-Tree Compiler** (`compile_decision_tree`):
//!    compiles multi-column pattern matrices with wildcards and integer/constructor
//!    tags into compact `DecisionTree`s by selecting the column with the highest
//!    necessity score (most non-wildcard rows, tie-broken by leftmost column),
//!    guaranteeing zero redundant scrutinee tests along every path.

use std::collections::BTreeSet;

/// Minimum number of arms required to form a jump table.
pub const MIN_JUMP_TABLE_ARMS: usize = 4;

/// Minimum density in basis points (40.00% = `4_000 / 10_000`) required for a jump table.
pub const MIN_JUMP_TABLE_DENSITY_BPS: u32 = 4_000;

/// Maximum number of arms lowered as a sequential linear comparison chain.
pub const LINEAR_CHAIN_MAX_ARMS: usize = 3;

/// Lowering strategy selected for a switch statement or sub-range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchStrategy {
    /// O(1) bounds-checked indirect jump table for dense discriminant ranges.
    JumpTable {
        /// Lowest discriminant covered by the table (index `0`).
        base: i64,
        /// Number of entries in the table (`max - min + 1`).
        len: usize,
        /// Target block for each offset `discriminant - base`; gaps hold `default_block`.
        table: Vec<u32>,
    },
    /// Balanced binary search tree splitting on `discriminant < pivot`.
    BalancedBinaryTree {
        /// Pivot discriminant: values `< pivot` go `less`, values `>= pivot` go `greater_or_equal`.
        pivot: i64,
        /// Sub-strategy for discriminants strictly less than `pivot`.
        less: Box<SwitchStrategy>,
        /// Sub-strategy for discriminants greater than or equal to `pivot`.
        greater_or_equal: Box<SwitchStrategy>,
    },
    /// Sequential equality chain for tiny arm sets (`<= 3` arms).
    LinearChain {
        /// Sorted `(discriminant, target_block)` pairs tested in order.
        arms: Vec<(i64, u32)>,
    },
}

impl SwitchStrategy {
    /// Returns the exact worst-case number of conditional branches before
    /// reaching a target block.
    #[must_use]
    pub fn worst_case_depth(&self) -> u32 {
        match self {
            Self::JumpTable { .. } => 1,
            Self::LinearChain { arms } => u32::try_from(arms.len()).unwrap_or(u32::MAX),
            Self::BalancedBinaryTree {
                less,
                greater_or_equal,
                ..
            } => 1u32
                .saturating_add(less.worst_case_depth().max(greater_or_equal.worst_case_depth())),
        }
    }

    /// Evaluates the lowered switch strategy for a concrete `discriminant`.
    #[must_use]
    pub fn eval(&self, discriminant: i64, default_block: u32) -> u32 {
        match self {
            Self::JumpTable { base, table, .. } => {
                let offset = i128::from(discriminant) - i128::from(*base);
                usize::try_from(offset)
                    .ok()
                    .and_then(|idx| table.get(idx).copied())
                    .unwrap_or(default_block)
            }
            Self::BalancedBinaryTree {
                pivot,
                less,
                greater_or_equal,
            } => {
                if discriminant < *pivot {
                    less.eval(discriminant, default_block)
                } else {
                    greater_or_equal.eval(discriminant, default_block)
                }
            }
            Self::LinearChain { arms } => {
                for &(arm_disc, target) in arms {
                    if arm_disc == discriminant {
                        return target;
                    }
                }
                default_block
            }
        }
    }
}

/// Complete switch lowering plan produced by [`plan_switch_lowering`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchPlan {
    /// Root lowering strategy.
    pub strategy: SwitchStrategy,
    /// Fallback target block when no arm matches.
    pub default_block: u32,
    /// Number of distinct switch arms in the normalized input.
    pub arm_count: usize,
    /// Overall switch density in basis points (`k * 10_000 / span`), or `0` if empty.
    pub density_bps: u32,
    /// Exact worst-case number of conditional branches before reaching a target block.
    pub worst_case_depth: u32,
}

impl SwitchPlan {
    /// Evaluates the planned switch lowering for a concrete `discriminant`.
    #[must_use]
    pub fn eval(&self, discriminant: i64) -> u32 {
        self.strategy.eval(discriminant, self.default_block)
    }
}

/// Computes exact switch density in basis points (`k * 10_000 / (max - min + 1)`)
/// using overflow-safe `i128` arithmetic.
///
/// Returns `0` when `k == 0` or `max_disc < min_disc`.
#[must_use]
pub fn compute_density_bps(k: usize, min_disc: i64, max_disc: i64) -> u32 {
    if k == 0 || max_disc < min_disc {
        return 0;
    }
    let span = i128::from(max_disc) - i128::from(min_disc) + 1;
    let numer = (k as i128).saturating_mul(10_000);
    let bps = numer / span;
    u32::try_from(bps.min(10_000)).unwrap_or(0)
}

#[derive(Debug, Clone, Copy)]
enum ArmCluster {
    Dense { start: usize, end: usize },
    Single(usize),
}

fn normalize_arms(arms: &[(i64, u32)]) -> Vec<(i64, u32)> {
    let mut normalized = arms.to_vec();
    normalized.sort_by_key(|&(disc, _)| disc);
    normalized.dedup_by_key(|arm| arm.0);
    normalized
}

fn build_jump_table(arms: &[(i64, u32)], default_block: u32) -> SwitchStrategy {
    let base = arms[0].0;
    let max_disc = arms[arms.len() - 1].0;
    let span = i128::from(max_disc) - i128::from(base) + 1;
    let len = usize::try_from(span).unwrap_or(0);
    let mut table = vec![default_block; len];
    for &(disc, target) in arms {
        if let Some(slot) = usize::try_from(i128::from(disc) - i128::from(base))
            .ok()
            .and_then(|idx| table.get_mut(idx))
        {
            *slot = target;
        }
    }
    SwitchStrategy::JumpTable { base, len, table }
}

fn find_clusters(arms: &[(i64, u32)]) -> Vec<ArmCluster> {
    let n = arms.len();
    let mut clusters = Vec::new();
    let mut i = 0;

    while i < n {
        let mut best_end: Option<usize> = None;
        if i + MIN_JUMP_TABLE_ARMS <= n {
            let max_possible_k = (n - i) as i128;
            let start_disc = i128::from(arms[i].0);
            for (offset, &(end_disc, _)) in arms[i + MIN_JUMP_TABLE_ARMS - 1..].iter().enumerate() {
                let end = i + MIN_JUMP_TABLE_ARMS - 1 + offset;
                let k = end - i + 1;
                let span = i128::from(end_disc) - start_disc + 1;
                if span <= 0 {
                    break;
                }
                if (max_possible_k * 10_000) / span < i128::from(MIN_JUMP_TABLE_DENSITY_BPS) {
                    break;
                }
                if compute_density_bps(k, arms[i].0, end_disc) >= MIN_JUMP_TABLE_DENSITY_BPS
                    && usize::try_from(span).is_ok()
                {
                    best_end = Some(end);
                }
            }
        }

        if let Some(end) = best_end {
            clusters.push(ArmCluster::Dense { start: i, end });
            i = end + 1;
        } else {
            clusters.push(ArmCluster::Single(i));
            i += 1;
        }
    }

    clusters
}

fn cluster_first_discriminant(arms: &[(i64, u32)], cluster: ArmCluster) -> i64 {
    match cluster {
        ArmCluster::Dense { start, .. } => arms[start].0,
        ArmCluster::Single(idx) => arms[idx].0,
    }
}

fn build_cluster_tree(
    arms: &[(i64, u32)],
    clusters: &[ArmCluster],
    default_block: u32,
) -> SwitchStrategy {
    if clusters.len() == 1 {
        return match clusters[0] {
            ArmCluster::Dense { start, end } => build_jump_table(&arms[start..=end], default_block),
            ArmCluster::Single(idx) => SwitchStrategy::LinearChain {
                arms: vec![arms[idx]],
            },
        };
    }

    if clusters.len() <= LINEAR_CHAIN_MAX_ARMS
        && clusters.iter().all(|c| matches!(c, ArmCluster::Single(_)))
    {
        let chain_arms: Vec<(i64, u32)> = clusters
            .iter()
            .filter_map(|&c| match c {
                ArmCluster::Single(idx) => Some(arms[idx]),
                ArmCluster::Dense { .. } => None,
            })
            .collect();
        return SwitchStrategy::LinearChain { arms: chain_arms };
    }

    let mid = clusters.len() / 2;
    let pivot = cluster_first_discriminant(arms, clusters[mid]);
    let less = Box::new(build_cluster_tree(arms, &clusters[..mid], default_block));
    let greater_or_equal = Box::new(build_cluster_tree(arms, &clusters[mid..], default_block));
    SwitchStrategy::BalancedBinaryTree {
        pivot,
        less,
        greater_or_equal,
    }
}

/// Plans optimal lowering for a switch statement over sorted `(discriminant, target_block)` arms.
///
/// - Tiny sets (`<= 3` arms) lower to [`SwitchStrategy::LinearChain`].
/// - Dense sets (`>= 4` arms and `density_bps >= 4_000`) lower to [`SwitchStrategy::JumpTable`].
/// - Sparse or mixed sets cluster any dense sub-ranges (`>= 4` arms, `>= 4_000` bps) into
///   nested [`SwitchStrategy::JumpTable`] leaves inside a [`SwitchStrategy::BalancedBinaryTree`].
#[must_use]
pub fn plan_switch_lowering(arms: &[(i64, u32)], default_block: u32) -> SwitchPlan {
    let normalized = normalize_arms(arms);
    let arm_count = normalized.len();

    if arm_count == 0 {
        let strategy = SwitchStrategy::LinearChain { arms: Vec::new() };
        return SwitchPlan {
            worst_case_depth: strategy.worst_case_depth(),
            strategy,
            default_block,
            arm_count: 0,
            density_bps: 0,
        };
    }

    let min_disc = normalized[0].0;
    let max_disc = normalized[arm_count - 1].0;
    let density_bps = compute_density_bps(arm_count, min_disc, max_disc);

    let strategy = if arm_count <= LINEAR_CHAIN_MAX_ARMS {
        SwitchStrategy::LinearChain { arms: normalized }
    } else if density_bps >= MIN_JUMP_TABLE_DENSITY_BPS
        && usize::try_from(i128::from(max_disc) - i128::from(min_disc) + 1).is_ok()
    {
        build_jump_table(&normalized, default_block)
    } else {
        let clusters = find_clusters(&normalized);
        build_cluster_tree(&normalized, &clusters, default_block)
    };

    let worst_case_depth = strategy.worst_case_depth();
    SwitchPlan {
        strategy,
        default_block,
        arm_count,
        density_bps,
        worst_case_depth,
    }
}

/// A single cell in a Maranget pattern matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pattern {
    /// Wildcard `_` — matches any scrutinee value without testing the column.
    Wildcard,
    /// Concrete integer or constructor tag discriminant.
    Tag(i64),
}

/// A single row in a Maranget pattern matrix mapping column patterns to a match arm index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternRow {
    /// Pattern for each scrutinee column.
    pub patterns: Vec<Pattern>,
    /// Target arm index selected when this row is the first matching row.
    pub arm: usize,
}

impl PatternRow {
    /// Constructs a new pattern row for `arm`.
    #[must_use]
    pub fn new(patterns: Vec<Pattern>, arm: usize) -> Self {
        Self { patterns, arm }
    }
}

/// Compiled decision tree produced by [`compile_decision_tree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionTree {
    /// Match succeeded; dispatch to the given arm index.
    Leaf(usize),
    /// Match failed (non-exhaustive pattern matrix).
    Fail,
    /// Test scrutinee column `col` against concrete tags, falling back to `default`.
    Switch {
        /// Original scrutinee column index tested at this node.
        col: usize,
        /// Sorted `(tag, subtree)` branches for distinct constructor/integer tags.
        cases: Vec<(i64, DecisionTree)>,
        /// Fallback subtree when the scrutinee value does not match any tag in `cases`.
        default: Box<DecisionTree>,
    },
}

impl DecisionTree {
    /// Evaluates the decision tree against a slice of scrutinee tag values.
    ///
    /// Returns `Some(arm)` on a match or `None` on [`DecisionTree::Fail`].
    #[must_use]
    pub fn eval(&self, scrutinees: &[i64]) -> Option<usize> {
        match self {
            Self::Leaf(arm) => Some(*arm),
            Self::Fail => None,
            Self::Switch {
                col,
                cases,
                default,
            } => {
                let value = *scrutinees.get(*col)?;
                if let Ok(idx) = cases.binary_search_by_key(&value, |&(tag, _)| tag) {
                    cases[idx].1.eval(scrutinees)
                } else {
                    default.eval(scrutinees)
                }
            }
        }
    }

    /// Returns the maximum number of scrutinee tests along any root-to-leaf path.
    #[must_use]
    pub fn max_depth(&self) -> usize {
        match self {
            Self::Leaf(_) | Self::Fail => 0,
            Self::Switch { cases, default, .. } => {
                let max_case = cases
                    .iter()
                    .map(|(_, sub)| sub.max_depth())
                    .max()
                    .unwrap_or(0);
                1 + max_case.max(default.max_depth())
            }
        }
    }

    /// Returns `true` if any root-to-leaf path tests the same scrutinee column more than once.
    #[must_use]
    pub fn has_redundant_tests(&self) -> bool {
        let mut seen = BTreeSet::new();
        self.has_redundant_tests_inner(&mut seen)
    }

    fn has_redundant_tests_inner(&self, seen: &mut BTreeSet<usize>) -> bool {
        match self {
            Self::Leaf(_) | Self::Fail => false,
            Self::Switch {
                col,
                cases,
                default,
            } => {
                if !seen.insert(*col) {
                    return true;
                }
                let redundant = cases
                    .iter()
                    .any(|(_, sub)| sub.has_redundant_tests_inner(seen))
                    || default.has_redundant_tests_inner(seen);
                seen.remove(col);
                redundant
            }
        }
    }

    /// Returns the total number of nodes in the decision tree.
    #[must_use]
    pub fn node_count(&self) -> usize {
        match self {
            Self::Leaf(_) | Self::Fail => 1,
            Self::Switch { cases, default, .. } => {
                let case_nodes: usize = cases.iter().map(|(_, sub)| sub.node_count()).sum();
                1 + case_nodes + default.node_count()
            }
        }
    }
}

fn remove_column(row: &PatternRow, col_pos: usize) -> PatternRow {
    let mut patterns = Vec::with_capacity(row.patterns.len().saturating_sub(1));
    patterns.extend_from_slice(&row.patterns[..col_pos]);
    patterns.extend_from_slice(&row.patterns[col_pos + 1..]);
    PatternRow {
        patterns,
        arm: row.arm,
    }
}

fn select_necessity_column(rows: &[PatternRow], col_count: usize) -> usize {
    let mut best_pos = 0;
    let mut best_score = 0;
    for pos in 0..col_count {
        let score = rows
            .iter()
            .filter(|row| row.patterns[pos] != Pattern::Wildcard)
            .count();
        if score > best_score {
            best_score = score;
            best_pos = pos;
        }
    }
    best_pos
}

fn compile_matrix(rows: &[PatternRow], active_cols: &[usize]) -> DecisionTree {
    let Some(first_row) = rows.first() else {
        return DecisionTree::Fail;
    };

    if active_cols.is_empty()
        || first_row
            .patterns
            .iter()
            .all(|&pat| pat == Pattern::Wildcard)
    {
        return DecisionTree::Leaf(first_row.arm);
    }

    let best_pos = select_necessity_column(rows, active_cols.len());
    let col = active_cols[best_pos];

    let mut tags = BTreeSet::new();
    for row in rows {
        if let Pattern::Tag(tag) = row.patterns[best_pos] {
            tags.insert(tag);
        }
    }

    let remaining_cols: Vec<usize> = active_cols
        .iter()
        .enumerate()
        .filter_map(|(idx, &c)| if idx == best_pos { None } else { Some(c) })
        .collect();

    let default_rows: Vec<PatternRow> = rows
        .iter()
        .filter(|row| row.patterns[best_pos] == Pattern::Wildcard)
        .map(|row| remove_column(row, best_pos))
        .collect();
    let default_tree = compile_matrix(&default_rows, &remaining_cols);

    let mut cases = Vec::new();
    for tag in tags {
        let specialized_rows: Vec<PatternRow> = rows
            .iter()
            .filter(|row| {
                row.patterns[best_pos] == Pattern::Wildcard
                    || row.patterns[best_pos] == Pattern::Tag(tag)
            })
            .map(|row| remove_column(row, best_pos))
            .collect();
        let subtree = compile_matrix(&specialized_rows, &remaining_cols);
        if subtree != default_tree {
            cases.push((tag, subtree));
        }
    }

    if cases.is_empty() {
        default_tree
    } else {
        DecisionTree::Switch {
            col,
            cases,
            default: Box::new(default_tree),
        }
    }
}

/// Compiles a pattern matrix into a compact [`DecisionTree`] using Maranget's
/// column-necessity heuristic (most non-wildcard rows, tie-broken deterministically
/// by the leftmost column).
///
/// Each scrutinee column is tested at most once along any root-to-leaf path.
#[must_use]
pub fn compile_decision_tree(matrix: Vec<PatternRow>) -> DecisionTree {
    if matrix.is_empty() {
        return DecisionTree::Fail;
    }

    let num_cols = matrix
        .iter()
        .map(|row| row.patterns.len())
        .max()
        .unwrap_or(0);
    let active_cols: Vec<usize> = (0..num_cols).collect();
    let normalized: Vec<PatternRow> = matrix
        .into_iter()
        .map(|mut row| {
            if row.patterns.len() < num_cols {
                row.patterns.resize(num_cols, Pattern::Wildcard);
            }
            row
        })
        .collect();

    compile_matrix(&normalized, &active_cols)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_match(matrix: &[PatternRow], scrutinees: &[i64]) -> Option<usize> {
        for row in matrix {
            let matched = row
                .patterns
                .iter()
                .zip(scrutinees.iter())
                .all(|(&pat, &val)| pat == Pattern::Wildcard || pat == Pattern::Tag(val));
            if matched {
                return Some(row.arm);
            }
        }
        None
    }

    #[test]
    fn dense_jump_table_contiguous_zero_to_seven() {
        let arms: Vec<(i64, u32)> = (0..=7).map(|d| (d, (d as u32) + 10)).collect();
        let plan = plan_switch_lowering(&arms, 99);

        assert_eq!(plan.arm_count, 8);
        assert_eq!(plan.density_bps, 10_000);
        assert_eq!(plan.worst_case_depth, 1);
        assert_eq!(
            plan.strategy,
            SwitchStrategy::JumpTable {
                base: 0,
                len: 8,
                table: vec![10, 11, 12, 13, 14, 15, 16, 17],
            }
        );

        for d in -2..=10 {
            let expected = if (0..=7).contains(&d) {
                (d as u32) + 10
            } else {
                99
            };
            assert_eq!(plan.eval(d), expected);
        }
    }

    #[test]
    fn dense_jump_table_with_gaps_at_exact_threshold() {
        // 4 arms over span 10 (0..=9) => exact density 4_000 bps.
        let arms = [(0, 1), (3, 2), (6, 3), (9, 4)];
        let plan = plan_switch_lowering(&arms, 77);

        assert_eq!(plan.density_bps, 4_000);
        assert_eq!(plan.worst_case_depth, 1);
        assert_eq!(
            plan.strategy,
            SwitchStrategy::JumpTable {
                base: 0,
                len: 10,
                table: vec![1, 77, 77, 2, 77, 77, 3, 77, 77, 4],
            }
        );

        for d in -1..=11 {
            let expected = arms
                .iter()
                .find(|&&(k, _)| k == d)
                .map_or(77, |&(_, blk)| blk);
            assert_eq!(plan.eval(d), expected);
        }
    }

    #[test]
    fn sparse_arms_lower_to_balanced_binary_tree() {
        let arms = [
            (1, 10),
            (1_000, 20),
            (1_000_000, 30),
            (1_000_000_000, 40),
            (2_000_000_000, 50),
            (3_000_000_000, 60),
            (4_000_000_000, 70),
            (5_000_000_000, 80),
        ];
        let plan = plan_switch_lowering(&arms, 999);

        assert_eq!(plan.arm_count, 8);
        assert!(plan.density_bps < MIN_JUMP_TABLE_DENSITY_BPS);
        assert!(matches!(
            plan.strategy,
            SwitchStrategy::BalancedBinaryTree { .. }
        ));
        // 8 sparse arms -> 2 levels of binary splits + linear chains of 2 => depth 4.
        assert_eq!(plan.worst_case_depth, 4);

        for &(disc, target) in &arms {
            assert_eq!(plan.eval(disc), target);
            assert_eq!(plan.eval(disc - 1), 999);
            assert_eq!(plan.eval(disc + 1), 999);
        }
        assert_eq!(plan.eval(i64::MIN), 999);
        assert_eq!(plan.eval(i64::MAX), 999);
    }

    #[test]
    fn tiny_arm_sets_lower_to_linear_chain() {
        let empty = plan_switch_lowering(&[], 42);
        assert_eq!(empty.worst_case_depth, 0);
        assert_eq!(empty.density_bps, 0);
        assert_eq!(empty.eval(0), 42);
        assert!(matches!(empty.strategy, SwitchStrategy::LinearChain { .. }));

        let three = plan_switch_lowering(&[(10, 1), (20, 2), (30, 3)], 42);
        assert_eq!(three.worst_case_depth, 3);
        assert_eq!(
            three.strategy,
            SwitchStrategy::LinearChain {
                arms: vec![(10, 1), (20, 2), (30, 3)],
            }
        );
        assert_eq!(three.eval(10), 1);
        assert_eq!(three.eval(20), 2);
        assert_eq!(three.eval(30), 3);
        assert_eq!(three.eval(15), 42);
    }

    #[test]
    fn mixed_dense_cluster_and_sparse_outliers() {
        let arms = [
            (-1_000_000, 1),
            (10, 10),
            (11, 11),
            (12, 12),
            (13, 13),
            (14, 14),
            (15, 15),
            (1_000_000, 2),
        ];
        let plan = plan_switch_lowering(&arms, 0);

        assert!(matches!(
            plan.strategy,
            SwitchStrategy::BalancedBinaryTree { .. }
        ));
        assert!(plan.worst_case_depth <= 3);

        fn contains_jump_table(
            strategy: &SwitchStrategy,
            expected_base: i64,
            expected_len: usize,
        ) -> bool {
            match strategy {
                SwitchStrategy::JumpTable { base, len, .. } => {
                    *base == expected_base && *len == expected_len
                }
                SwitchStrategy::BalancedBinaryTree {
                    less,
                    greater_or_equal,
                    ..
                } => {
                    contains_jump_table(less, expected_base, expected_len)
                        || contains_jump_table(greater_or_equal, expected_base, expected_len)
                }
                SwitchStrategy::LinearChain { .. } => false,
            }
        }
        assert!(contains_jump_table(&plan.strategy, 10, 6));

        for &(disc, target) in &arms {
            assert_eq!(plan.eval(disc), target);
        }
        assert_eq!(plan.eval(9), 0);
        assert_eq!(plan.eval(16), 0);
        assert_eq!(plan.eval(0), 0);
    }

    #[test]
    fn i128_overflow_safe_density_across_full_i64_range() {
        assert_eq!(compute_density_bps(2, i64::MIN, i64::MAX), 0);
        assert_eq!(compute_density_bps(0, 0, 10), 0);
        assert_eq!(compute_density_bps(4, 10, 5), 0);

        let arms = [(i64::MIN, 1), (-1, 2), (0, 3), (i64::MAX, 4)];
        let plan = plan_switch_lowering(&arms, 9);
        assert_eq!(plan.density_bps, 0);
        assert!(matches!(
            plan.strategy,
            SwitchStrategy::BalancedBinaryTree { .. }
        ));
        assert_eq!(plan.eval(i64::MIN), 1);
        assert_eq!(plan.eval(i64::MIN + 1), 9);
        assert_eq!(plan.eval(-1), 2);
        assert_eq!(plan.eval(0), 3);
        assert_eq!(plan.eval(1), 9);
        assert_eq!(plan.eval(i64::MAX - 1), 9);
        assert_eq!(plan.eval(i64::MAX), 4);
    }

    #[test]
    fn maranget_necessity_selects_highest_score_column() {
        // Column 0 has 1 non-wildcard; Column 1 has 3 non-wildcards; Column 2 has 2.
        // Maranget's necessity heuristic must pick Column 1 at the root.
        let matrix = vec![
            PatternRow::new(vec![Pattern::Wildcard, Pattern::Tag(1), Pattern::Tag(10)], 0),
            PatternRow::new(vec![Pattern::Tag(7), Pattern::Tag(2), Pattern::Wildcard], 1),
            PatternRow::new(vec![Pattern::Wildcard, Pattern::Tag(3), Pattern::Tag(20)], 2),
            PatternRow::new(vec![Pattern::Wildcard, Pattern::Wildcard, Pattern::Wildcard], 3),
        ];

        let tree = compile_decision_tree(matrix.clone());
        assert!(!tree.has_redundant_tests());
        assert!(tree.max_depth() <= 2);

        match &tree {
            DecisionTree::Switch { col, .. } => assert_eq!(*col, 1),
            other => panic!("expected root Switch on column 1, got {other:?}"),
        }

        for c0 in [0, 7] {
            for c1 in [0, 1, 2, 3] {
                for c2 in [0, 10, 20] {
                    let input = [c0, c1, c2];
                    assert_eq!(tree.eval(&input), reference_match(&matrix, &input));
                }
            }
        }
    }

    #[test]
    fn maranget_tie_breaks_deterministically_by_leftmost_column() {
        // Columns 0 and 1 both have necessity score 2 -> must pick column 0.
        let matrix = vec![
            PatternRow::new(vec![Pattern::Tag(1), Pattern::Tag(10)], 0),
            PatternRow::new(vec![Pattern::Tag(2), Pattern::Tag(20)], 1),
        ];

        let tree = compile_decision_tree(matrix.clone());
        assert!(!tree.has_redundant_tests());
        match &tree {
            DecisionTree::Switch { col, .. } => assert_eq!(*col, 0),
            other => panic!("expected root Switch on column 0, got {other:?}"),
        }

        for c0 in [0, 1, 2] {
            for c1 in [0, 10, 20] {
                let input = [c0, c1];
                assert_eq!(tree.eval(&input), reference_match(&matrix, &input));
            }
        }
    }

    #[test]
    fn maranget_empty_and_non_exhaustive_and_compacted_trees() {
        assert_eq!(compile_decision_tree(Vec::new()), DecisionTree::Fail);

        // Redundant specialization: both Tag(1) and wildcard lead to arm 0 -> compacts to Leaf(0).
        let redundant_matrix = vec![
            PatternRow::new(vec![Pattern::Tag(1), Pattern::Wildcard], 0),
            PatternRow::new(vec![Pattern::Wildcard, Pattern::Wildcard], 0),
        ];
        let compacted = compile_decision_tree(redundant_matrix);
        assert_eq!(compacted, DecisionTree::Leaf(0));
        assert_eq!(compacted.node_count(), 1);

        // Non-exhaustive matrix yields Fail on uncovered combinations.
        let partial = vec![
            PatternRow::new(vec![Pattern::Tag(1), Pattern::Tag(1)], 10),
            PatternRow::new(vec![Pattern::Tag(2), Pattern::Wildcard], 20),
        ];
        let tree = compile_decision_tree(partial);
        assert!(!tree.has_redundant_tests());
        assert_eq!(tree.eval(&[1, 1]), Some(10));
        assert_eq!(tree.eval(&[1, 2]), None);
        assert_eq!(tree.eval(&[2, 99]), Some(20));
        assert_eq!(tree.eval(&[3, 1]), None);
    }
}
