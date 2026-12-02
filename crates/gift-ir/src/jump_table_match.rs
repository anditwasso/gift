// SPDX-License-Identifier: MPL-2.0
//! Maranget optimal decision-tree compiler and switch jump-table density planner.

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
    JumpTable {
        base: i64,
        len: usize,
        table: Vec<u32>,
    },
    BalancedBinaryTree {
        pivot: i64,
        less: Box<SwitchStrategy>,
        greater_or_equal: Box<SwitchStrategy>,
    },
    LinearChain {
        arms: Vec<(i64, u32)>,
    },
}

impl SwitchStrategy {
    /// Returns the worst-case comparison/dispatch depth of this strategy.
    #[must_use]
    pub fn worst_case_depth(&self) -> u32 {
        match self {
            Self::JumpTable { .. } => 1,
            Self::LinearChain { arms } => u32::try_from(arms.len()).unwrap_or(u32::MAX),
            Self::BalancedBinaryTree {
                less,
                greater_or_equal,
                ..
            } => 1u32.saturating_add(
                less.worst_case_depth()
                    .max(greater_or_equal.worst_case_depth()),
            ),
        }
    }

    /// Evaluates the lowered switch strategy for `discriminant`.
    #[must_use]
    pub fn eval(&self, discriminant: i64, default_block: u32) -> u32 {
        match self {
            Self::JumpTable { base, table, .. } => {
                usize::try_from(i128::from(discriminant) - i128::from(*base))
                    .ok()
                    .and_then(|idx| table.get(idx).copied())
                    .unwrap_or(default_block)
            }
            Self::BalancedBinaryTree {
                pivot,
                less,
                greater_or_equal,
            } => if discriminant < *pivot {
                less
            } else {
                greater_or_equal
            }
            .eval(discriminant, default_block),
            Self::LinearChain { arms } => arms
                .iter()
                .find_map(|&(d, target)| (d == discriminant).then_some(target))
                .unwrap_or(default_block),
        }
    }
}

/// Complete switch lowering plan produced by [`plan_switch_lowering`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchPlan {
    pub strategy: SwitchStrategy,
    pub default_block: u32,
    pub arm_count: usize,
    pub density_bps: u32,
    pub worst_case_depth: u32,
}

impl SwitchPlan {
    /// Evaluates this switch plan for `discriminant`.
    #[must_use]
    pub fn eval(&self, discriminant: i64) -> u32 {
        self.strategy.eval(discriminant, self.default_block)
    }
}

/// Computes exact switch density in basis points (`k * 10_000 / (max - min + 1)`).
#[must_use]
pub fn compute_density_bps(k: usize, min_disc: i64, max_disc: i64) -> u32 {
    if k == 0 || max_disc < min_disc {
        return 0;
    }
    let span = i128::from(max_disc) - i128::from(min_disc) + 1;
    let bps = (k as i128).saturating_mul(10_000) / span;
    u32::try_from(bps.min(10_000)).unwrap_or(0)
}

#[derive(Debug, Clone, Copy)]
enum ArmCluster {
    Dense(usize, usize),
    Single(usize),
}

fn build_jump_table(arms: &[(i64, u32)], default_block: u32) -> SwitchStrategy {
    let base = arms[0].0;
    let span = i128::from(arms[arms.len() - 1].0) - i128::from(base) + 1;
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
    let (n, mut clusters, mut i) = (arms.len(), Vec::new(), 0);
    while i < n {
        let mut best_end = None;
        if i + MIN_JUMP_TABLE_ARMS <= n {
            let (max_k, start_disc) = ((n - i) as i128, i128::from(arms[i].0));
            for (off, &(end_disc, _)) in arms[i + MIN_JUMP_TABLE_ARMS - 1..].iter().enumerate() {
                let end = i + MIN_JUMP_TABLE_ARMS - 1 + off;
                let span = i128::from(end_disc) - start_disc + 1;
                if span <= 0 || (max_k * 10_000) / span < i128::from(MIN_JUMP_TABLE_DENSITY_BPS) {
                    break;
                }
                if compute_density_bps(end - i + 1, arms[i].0, end_disc)
                    >= MIN_JUMP_TABLE_DENSITY_BPS
                    && usize::try_from(span).is_ok()
                {
                    best_end = Some(end);
                }
            }
        }
        if let Some(end) = best_end {
            clusters.push(ArmCluster::Dense(i, end));
            i = end + 1;
        } else {
            clusters.push(ArmCluster::Single(i));
            i += 1;
        }
    }
    clusters
}

fn build_cluster_tree(
    arms: &[(i64, u32)],
    clusters: &[ArmCluster],
    default_block: u32,
) -> SwitchStrategy {
    if clusters.len() == 1 {
        return match clusters[0] {
            ArmCluster::Dense(s, e) => build_jump_table(&arms[s..=e], default_block),
            ArmCluster::Single(idx) => SwitchStrategy::LinearChain {
                arms: vec![arms[idx]],
            },
        };
    }
    if clusters.len() <= LINEAR_CHAIN_MAX_ARMS
        && clusters.iter().all(|c| matches!(c, ArmCluster::Single(_)))
    {
        return SwitchStrategy::LinearChain {
            arms: clusters
                .iter()
                .filter_map(|&c| match c {
                    ArmCluster::Single(idx) => Some(arms[idx]),
                    ArmCluster::Dense(..) => None,
                })
                .collect(),
        };
    }
    let mid = clusters.len() / 2;
    let pivot = match clusters[mid] {
        ArmCluster::Dense(s, _) | ArmCluster::Single(s) => arms[s].0,
    };
    SwitchStrategy::BalancedBinaryTree {
        pivot,
        less: Box::new(build_cluster_tree(arms, &clusters[..mid], default_block)),
        greater_or_equal: Box::new(build_cluster_tree(arms, &clusters[mid..], default_block)),
    }
}

/// Plans optimal lowering for a switch statement over `(discriminant, target_block)` arms.
#[must_use]
pub fn plan_switch_lowering(arms: &[(i64, u32)], default_block: u32) -> SwitchPlan {
    let mut normalized = arms.to_vec();
    normalized.sort_by_key(|&(disc, _)| disc);
    normalized.dedup_by_key(|arm| arm.0);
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

    let (min_disc, max_disc) = (normalized[0].0, normalized[arm_count - 1].0);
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
    Wildcard,
    Tag(i64),
}

/// A single row in a Maranget pattern matrix mapping column patterns to an arm index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternRow {
    pub patterns: Vec<Pattern>,
    pub arm: usize,
}

impl PatternRow {
    /// Constructs a [`PatternRow`] mapping `patterns` to `arm`.
    #[must_use]
    pub fn new(patterns: Vec<Pattern>, arm: usize) -> Self {
        Self { patterns, arm }
    }
}

/// Compiled decision tree produced by [`compile_decision_tree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionTree {
    Leaf(usize),
    Fail,
    Switch {
        col: usize,
        cases: Vec<(i64, DecisionTree)>,
        default: Box<DecisionTree>,
    },
}

impl DecisionTree {
    /// Evaluates this decision tree against `scrutinees`, returning the matched arm.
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
                match cases.binary_search_by_key(&value, |&(tag, _)| tag) {
                    Ok(idx) => cases[idx].1.eval(scrutinees),
                    Err(_) => default.eval(scrutinees),
                }
            }
        }
    }

    /// Returns the maximum decision-tree test depth.
    #[must_use]
    pub fn max_depth(&self) -> usize {
        match self {
            Self::Leaf(_) | Self::Fail => 0,
            Self::Switch { cases, default, .. } => {
                1 + cases
                    .iter()
                    .map(|(_, sub)| sub.max_depth())
                    .max()
                    .unwrap_or(0)
                    .max(default.max_depth())
            }
        }
    }

    /// Returns `true` if any root-to-leaf path tests the same column twice.
    #[must_use]
    pub fn has_redundant_tests(&self) -> bool {
        fn visit(tree: &DecisionTree, seen: &mut BTreeSet<usize>) -> bool {
            let DecisionTree::Switch {
                col,
                cases,
                default,
            } = tree
            else {
                return false;
            };
            if !seen.insert(*col) {
                return true;
            }
            let redundant = cases.iter().any(|(_, sub)| visit(sub, seen)) || visit(default, seen);
            seen.remove(col);
            redundant
        }
        visit(self, &mut BTreeSet::new())
    }

    /// Returns the total number of nodes in this decision tree.
    #[must_use]
    pub fn node_count(&self) -> usize {
        match self {
            Self::Leaf(_) | Self::Fail => 1,
            Self::Switch { cases, default, .. } => {
                1 + cases.iter().map(|(_, sub)| sub.node_count()).sum::<usize>()
                    + default.node_count()
            }
        }
    }
}

fn specialize_rows(rows: &[PatternRow], pos: usize, target: Option<i64>) -> Vec<PatternRow> {
    rows.iter()
        .filter(|row| match (row.patterns[pos], target) {
            (Pattern::Wildcard, _) => true,
            (Pattern::Tag(t), Some(want)) => t == want,
            _ => false,
        })
        .map(|row| {
            let mut patterns = Vec::with_capacity(row.patterns.len().saturating_sub(1));
            patterns.extend_from_slice(&row.patterns[..pos]);
            patterns.extend_from_slice(&row.patterns[pos + 1..]);
            PatternRow {
                patterns,
                arm: row.arm,
            }
        })
        .collect()
}

fn compile_matrix(rows: &[PatternRow], active_cols: &[usize]) -> DecisionTree {
    let Some(first_row) = rows.first() else {
        return DecisionTree::Fail;
    };
    if active_cols.is_empty() || first_row.patterns.iter().all(|&p| p == Pattern::Wildcard) {
        return DecisionTree::Leaf(first_row.arm);
    }

    let (mut best_pos, mut best_score) = (0, 0);
    for pos in 0..active_cols.len() {
        let score = rows
            .iter()
            .filter(|r| r.patterns[pos] != Pattern::Wildcard)
            .count();
        if score > best_score {
            (best_pos, best_score) = (pos, score);
        }
    }

    let tags: BTreeSet<i64> = rows
        .iter()
        .filter_map(|r| match r.patterns[best_pos] {
            Pattern::Tag(t) => Some(t),
            Pattern::Wildcard => None,
        })
        .collect();
    let remaining_cols: Vec<usize> = active_cols
        .iter()
        .enumerate()
        .filter_map(|(idx, &c)| (idx != best_pos).then_some(c))
        .collect();

    let default_tree = compile_matrix(&specialize_rows(rows, best_pos, None), &remaining_cols);
    let cases: Vec<(i64, DecisionTree)> = tags
        .into_iter()
        .filter_map(|tag| {
            let sub = compile_matrix(&specialize_rows(rows, best_pos, Some(tag)), &remaining_cols);
            (sub != default_tree).then_some((tag, sub))
        })
        .collect();

    if cases.is_empty() {
        default_tree
    } else {
        DecisionTree::Switch {
            col: active_cols[best_pos],
            cases,
            default: Box::new(default_tree),
        }
    }
}

/// Compiles a pattern matrix into a compact [`DecisionTree`] using Maranget's
/// column-necessity heuristic (highest non-wildcard count, tie-broken leftmost).
#[must_use]
pub fn compile_decision_tree(matrix: Vec<PatternRow>) -> DecisionTree {
    if matrix.is_empty() {
        return DecisionTree::Fail;
    }
    let num_cols = matrix.iter().map(|r| r.patterns.len()).max().unwrap_or(0);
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
#[path = "jump_table_match_tests.rs"]
mod tests;
