//! MARCO Minimal Unsatisfiable Subset (MUS) and Maximal Satisfiable Subset (MSS)
//! enumerator over indexed constraint sets (`ConstraintId(u32)`).
//!
//! Strictly deterministic: all map SAT search, seed growing, and core shrinking
//! operations are metered via [`crate::VerifyBudget`] (`op_count` / `rlimit`)
//! with zero wall-clock timers and zero external crate dependencies.

use std::collections::BTreeMap;

use crate::{BudgetExhausted, VerifyBudget};

/// Stable identifier for an individual verification constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConstraintId(pub u32);

/// Deterministic configuration for [`MarcoEnumerator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarcoConfig {
    /// Maximum number of MUSes to enumerate (normative default: `3` per Spec 06 §2.2).
    pub max_mus: usize,
    /// Maximum number of MSSes/MCSes to enumerate before stopping.
    pub max_mss: usize,
    /// Bias the internal map solver toward larger seeds (`true` = MARCO-Max).
    pub prefer_maximal_seeds: bool,
}

impl Default for MarcoConfig {
    fn default() -> Self {
        Self {
            max_mus: 3,
            max_mss: 64,
            prefer_maximal_seeds: true,
        }
    }
}

/// Termination status of a MARCO enumeration run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarcoStatus {
    /// Map formula became UNSAT: all MUSes and MSSes were enumerated.
    Complete,
    /// Stopped upon reaching `MarcoConfig::max_mus` or `MarcoConfig::max_mss`.
    LimitReached,
    /// Stopped because the deterministic [`VerifyBudget`] was exhausted.
    BudgetExhausted(BudgetExhausted),
}

/// Enumeration result containing discovered MUSes, MSSes, and dual MCSes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcoResult {
    /// Minimal Unsatisfiable Subsets (each strictly irreducible).
    pub muses: Vec<Vec<ConstraintId>>,
    /// Maximal Satisfiable Subsets (each strictly inextensible).
    pub msses: Vec<Vec<ConstraintId>>,
    /// Minimal Correction Subsets (`universe \ mss`, one per MSS).
    pub mcses: Vec<Vec<ConstraintId>>,
    /// Total satisfiability oracle queries issued.
    pub oracle_queries: u64,
    /// Deterministic termination reason.
    pub status: MarcoStatus,
}

/// Deterministic satisfiability oracle over subsets of [`ConstraintId`].
pub trait ConstraintOracle {
    /// Returns `Ok(true)` if `subset` is satisfiable, `Ok(false)` if unsatisfiable,
    /// or `Err(BudgetExhausted)` if `budget` is exceeded.
    fn is_sat(
        &mut self,
        subset: &[ConstraintId],
        budget: &mut VerifyBudget,
    ) -> Result<bool, BudgetExhausted>;
}

/// MARCO MUS/MSS enumerator over an indexed universe of constraints.
#[derive(Debug, Clone, Copy)]
pub struct MarcoEnumerator {
    config: MarcoConfig,
}

impl Default for MarcoEnumerator {
    fn default() -> Self {
        Self::new(MarcoConfig::default())
    }
}

impl MarcoEnumerator {
    /// Creates a new enumerator with the given deterministic [`MarcoConfig`].
    #[must_use]
    pub const fn new(config: MarcoConfig) -> Self {
        Self { config }
    }

    /// Enumerates Minimal Unsatisfiable Subsets (MUSes) and Maximal Satisfiable
    /// Subsets (MSSes) over `constraints` under deterministic `budget`.
    pub fn enumerate<O: ConstraintOracle>(
        &self,
        constraints: &[ConstraintId],
        oracle: &mut O,
        budget: &mut VerifyBudget,
    ) -> MarcoResult {
        let mut universe: Vec<ConstraintId> = constraints.to_vec();
        universe.sort();
        universe.dedup();

        let n = universe.len();
        let mut map = MapSolver::new(n, self.config.prefer_maximal_seeds);
        let mut muses = Vec::new();
        let mut msses = Vec::new();
        let mut mcses = Vec::new();
        let mut oracle_queries = 0u64;

        loop {
            if muses.len() >= self.config.max_mus || msses.len() >= self.config.max_mss {
                return MarcoResult {
                    muses,
                    msses,
                    mcses,
                    oracle_queries,
                    status: MarcoStatus::LimitReached,
                };
            }

            let seed_mask = match map.next_seed(budget) {
                Ok(Some(mask)) => mask,
                Ok(None) => {
                    return MarcoResult {
                        muses,
                        msses,
                        mcses,
                        oracle_queries,
                        status: MarcoStatus::Complete,
                    };
                }
                Err(exhausted) => {
                    return MarcoResult {
                        muses,
                        msses,
                        mcses,
                        oracle_queries,
                        status: MarcoStatus::BudgetExhausted(exhausted),
                    };
                }
            };

            let seed_ids = mask_to_ids(&universe, &seed_mask);
            oracle_queries = oracle_queries.saturating_add(1);
            let sat = match oracle.is_sat(&seed_ids, budget) {
                Ok(v) => v,
                Err(exhausted) => {
                    return MarcoResult {
                        muses,
                        msses,
                        mcses,
                        oracle_queries,
                        status: MarcoStatus::BudgetExhausted(exhausted),
                    };
                }
            };

            if sat {
                match grow_to_mss(&universe, seed_mask, oracle, budget, &mut oracle_queries) {
                    Ok(mss_mask) => {
                        // Block all subsets of this MSS: OR_{i not in MSS} x_i
                        let block_clause: Vec<MapLit> = mss_mask
                            .iter()
                            .enumerate()
                            .filter_map(|(idx, &in_mss)| {
                                if in_mss {
                                    None
                                } else {
                                    Some(MapLit::pos(idx))
                                }
                            })
                            .collect();
                        map.add_clause(block_clause);

                        let mss_ids = mask_to_ids(&universe, &mss_mask);
                        let mcs_ids: Vec<ConstraintId> = mss_mask
                            .iter()
                            .enumerate()
                            .filter_map(|(idx, &in_mss)| {
                                if in_mss { None } else { Some(universe[idx]) }
                            })
                            .collect();
                        msses.push(mss_ids);
                        mcses.push(mcs_ids);
                    }
                    Err(exhausted) => {
                        return MarcoResult {
                            muses,
                            msses,
                            mcses,
                            oracle_queries,
                            status: MarcoStatus::BudgetExhausted(exhausted),
                        };
                    }
                }
            } else {
                match shrink_to_mus(&universe, seed_mask, oracle, budget, &mut oracle_queries) {
                    Ok(mus_mask) => {
                        // Block all supersets of this MUS: OR_{i in MUS} !x_i
                        let block_clause: Vec<MapLit> = mus_mask
                            .iter()
                            .enumerate()
                            .filter_map(|(idx, &in_mus)| {
                                if in_mus {
                                    Some(MapLit::neg(idx))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        map.add_clause(block_clause);
                        muses.push(mask_to_ids(&universe, &mus_mask));
                    }
                    Err(exhausted) => {
                        return MarcoResult {
                            muses,
                            msses,
                            mcses,
                            oracle_queries,
                            status: MarcoStatus::BudgetExhausted(exhausted),
                        };
                    }
                }
            }
        }
    }
}

/// Extracts a single Minimal Unsatisfiable Subset (MUS) using QuickXplain
/// divide-and-conquer shrinking, returning `Ok(None)` if `constraints` is SAT.
pub fn quickxplain<O: ConstraintOracle>(
    constraints: &[ConstraintId],
    oracle: &mut O,
    budget: &mut VerifyBudget,
) -> Result<Option<Vec<ConstraintId>>, BudgetExhausted> {
    let mut universe: Vec<ConstraintId> = constraints.to_vec();
    universe.sort();
    universe.dedup();

    if oracle.is_sat(&universe, budget)? {
        return Ok(None);
    }
    let mut bg = Vec::new();
    let mus = qx_rec(&mut bg, false, &universe, oracle, budget)?;
    Ok(Some(mus))
}

fn qx_rec<O: ConstraintOracle>(
    bg: &mut Vec<ConstraintId>,
    delta_non_empty: bool,
    candidates: &[ConstraintId],
    oracle: &mut O,
    budget: &mut VerifyBudget,
) -> Result<Vec<ConstraintId>, BudgetExhausted> {
    if delta_non_empty && !oracle.is_sat(bg, budget)? {
        return Ok(Vec::new());
    }
    if candidates.len() == 1 {
        return Ok(vec![candidates[0]]);
    }
    let mid = candidates.len() / 2;
    let (c1, c2) = candidates.split_at(mid);

    let bg_len = bg.len();
    bg.extend_from_slice(c1);
    let d2 = qx_rec(bg, !c1.is_empty(), c2, oracle, budget)?;
    bg.truncate(bg_len);

    bg.extend_from_slice(&d2);
    let d1 = qx_rec(bg, !d2.is_empty(), c1, oracle, budget)?;
    bg.truncate(bg_len);

    let mut out = d1;
    out.extend(d2);
    Ok(out)
}

fn mask_to_ids(universe: &[ConstraintId], mask: &[bool]) -> Vec<ConstraintId> {
    mask.iter()
        .enumerate()
        .filter_map(|(i, &included)| if included { Some(universe[i]) } else { None })
        .collect()
}

fn grow_to_mss<O: ConstraintOracle>(
    universe: &[ConstraintId],
    mut mask: Vec<bool>,
    oracle: &mut O,
    budget: &mut VerifyBudget,
    oracle_queries: &mut u64,
) -> Result<Vec<bool>, BudgetExhausted> {
    for idx in 0..universe.len() {
        if mask[idx] {
            continue;
        }
        mask[idx] = true;
        let candidate = mask_to_ids(universe, &mask);
        *oracle_queries = oracle_queries.saturating_add(1);
        if !oracle.is_sat(&candidate, budget)? {
            mask[idx] = false;
        }
    }
    Ok(mask)
}

fn shrink_to_mus<O: ConstraintOracle>(
    universe: &[ConstraintId],
    mut mask: Vec<bool>,
    oracle: &mut O,
    budget: &mut VerifyBudget,
    oracle_queries: &mut u64,
) -> Result<Vec<bool>, BudgetExhausted> {
    for idx in 0..universe.len() {
        if !mask[idx] {
            continue;
        }
        mask[idx] = false;
        let candidate = mask_to_ids(universe, &mask);
        *oracle_queries = oracle_queries.saturating_add(1);
        if oracle.is_sat(&candidate, budget)? {
            // Removing `idx` restored satisfiability -> `idx` is necessary in this MUS.
            mask[idx] = true;
        }
    }
    Ok(mask)
}

// ============================================================================
// Internal Deterministic DPLL Map Solver (Zero External Dependencies)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MapLit {
    var: usize,
    positive: bool,
}

impl MapLit {
    const fn pos(var: usize) -> Self {
        Self {
            var,
            positive: true,
        }
    }

    const fn neg(var: usize) -> Self {
        Self {
            var,
            positive: false,
        }
    }
}

struct MapSolver {
    num_vars: usize,
    prefer_true: bool,
    clauses: Vec<Vec<MapLit>>,
}

impl MapSolver {
    fn new(num_vars: usize, prefer_true: bool) -> Self {
        Self {
            num_vars,
            prefer_true,
            clauses: Vec::new(),
        }
    }

    fn add_clause(&mut self, clause: Vec<MapLit>) {
        self.clauses.push(clause);
    }

    fn next_seed(&self, budget: &mut VerifyBudget) -> Result<Option<Vec<bool>>, BudgetExhausted> {
        let mut assignment = vec![None; self.num_vars];
        if self.dpll(&mut assignment, budget)? {
            Ok(Some(
                assignment
                    .into_iter()
                    .map(|v| v.unwrap_or(self.prefer_true))
                    .collect(),
            ))
        } else {
            Ok(None)
        }
    }

    fn dpll(
        &self,
        assignment: &mut [Option<bool>],
        budget: &mut VerifyBudget,
    ) -> Result<bool, BudgetExhausted> {
        budget.charge_ops(1)?;
        let mut trail: Vec<usize> = Vec::new();

        // Unit propagation loop.
        loop {
            let mut propagated = false;
            for clause in &self.clauses {
                let mut satisfied = false;
                let mut unassigned_lit: Option<MapLit> = None;
                let mut unassigned_count = 0usize;

                for &lit in clause {
                    match assignment[lit.var] {
                        Some(val) if val == lit.positive => {
                            satisfied = true;
                            break;
                        }
                        Some(_) => {}
                        None => {
                            unassigned_lit = Some(lit);
                            unassigned_count += 1;
                        }
                    }
                }

                if satisfied {
                    continue;
                }
                if unassigned_count == 0 {
                    for var in trail {
                        assignment[var] = None;
                    }
                    return Ok(false);
                }
                if unassigned_count == 1
                    && let Some(unit) = unassigned_lit
                {
                    assignment[unit.var] = Some(unit.positive);
                    trail.push(unit.var);
                    propagated = true;
                    budget.charge_ops(1)?;
                }
            }
            if !propagated {
                break;
            }
        }

        // Pick the first unassigned variable deterministically.
        let Some(next_var) = assignment.iter().position(Option::is_none) else {
            return Ok(true);
        };

        let order = if self.prefer_true {
            [true, false]
        } else {
            [false, true]
        };

        for branch in order {
            assignment[next_var] = Some(branch);
            if self.dpll(assignment, budget)? {
                return Ok(true);
            }
            assignment[next_var] = None;
        }

        for var in trail {
            assignment[var] = None;
        }
        Ok(false)
    }
}

// ============================================================================
// Built-in Exact QF_IDL + Propositional Oracle for In-Process Shrinking
// ============================================================================

/// Primitive linear/propositional constraint for [`BuiltinLinearOracle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinearConstraint {
    /// `var >= min`.
    LowerBound { var: u32, min: i64 },
    /// `var <= max`.
    UpperBound { var: u32, max: i64 },
    /// `lhs - rhs <= bound`.
    DiffLe { lhs: u32, rhs: u32, bound: i64 },
    /// Boolean literal `var == positive`.
    BoolLit { var: u32, positive: bool },
}

/// Self-contained exact `QF_IDL` (Bellman-Ford negative cycle detection) and
/// propositional literal consistency oracle for MARCO shrinking.
#[derive(Debug, Default, Clone)]
pub struct BuiltinLinearOracle {
    constraints: BTreeMap<ConstraintId, LinearConstraint>,
}

impl BuiltinLinearOracle {
    /// Creates an empty linear/propositional constraint oracle.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a constraint under `id`.
    pub fn insert(&mut self, id: ConstraintId, constraint: LinearConstraint) {
        self.constraints.insert(id, constraint);
    }

    /// Returns all registered [`ConstraintId`]s in deterministic ascending order.
    #[must_use]
    pub fn constraint_ids(&self) -> Vec<ConstraintId> {
        self.constraints.keys().copied().collect()
    }
}

impl ConstraintOracle for BuiltinLinearOracle {
    fn is_sat(
        &mut self,
        subset: &[ConstraintId],
        budget: &mut VerifyBudget,
    ) -> Result<bool, BudgetExhausted> {
        budget.charge_ops(1)?;

        let mut bool_vals: BTreeMap<u32, bool> = BTreeMap::new();
        // Difference graph over node 0 (zero reference) and shifted var nodes (var + 1).
        // Edge `(u, v, w)` represents `dist[v] <= dist[u] + w`, i.e., `v - u <= w`.
        let mut nodes: Vec<u32> = vec![0];
        let mut edges: Vec<(usize, usize, i128)> = Vec::new();

        let mut node_index = |raw_node: u32| -> usize {
            if let Some(pos) = nodes.iter().position(|&x| x == raw_node) {
                pos
            } else {
                nodes.push(raw_node);
                nodes.len() - 1
            }
        };

        for id in subset {
            let Some(&c) = self.constraints.get(id) else {
                continue;
            };
            match c {
                LinearConstraint::BoolLit { var, positive } => {
                    if let Some(&prev) = bool_vals.get(&var) {
                        if prev != positive {
                            return Ok(false);
                        }
                    } else {
                        bool_vals.insert(var, positive);
                    }
                }
                LinearConstraint::LowerBound { var, min } => {
                    // var >= min  <=>  0 - var <= -min
                    let u = node_index(var.saturating_add(1));
                    let v = 0;
                    edges.push((u, v, -i128::from(min)));
                }
                LinearConstraint::UpperBound { var, max } => {
                    // var <= max  <=>  var - 0 <= max
                    let u = 0;
                    let v = node_index(var.saturating_add(1));
                    edges.push((u, v, i128::from(max)));
                }
                LinearConstraint::DiffLe { lhs, rhs, bound } => {
                    // lhs - rhs <= bound
                    let u = node_index(rhs.saturating_add(1));
                    let v = node_index(lhs.saturating_add(1));
                    edges.push((u, v, i128::from(bound)));
                }
            }
        }

        if edges.is_empty() {
            return Ok(true);
        }

        // Bellman-Ford starting from 0 at all vertices detects any negative cycle.
        let n = nodes.len();
        let mut dist = vec![0i128; n];
        for iter in 0..n {
            let mut updated = false;
            for &(u, v, w) in &edges {
                budget.charge_ops(1)?;
                let cand = dist[u].saturating_add(w);
                if cand < dist[v] {
                    if iter + 1 == n {
                        return Ok(false);
                    }
                    dist[v] = cand;
                    updated = true;
                }
            }
            if !updated {
                break;
            }
        }

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marco_extracts_exact_minimal_muses_and_msses() {
        // Over-constrained set with 2 independent minimal cores + 2 irrelevant constraints:
        // Core 1: c0 (x >= 10) AND c1 (x <= 5)
        // Core 2: c2 (y - z <= -1) AND c3 (z - y <= 0) -> sum -1 < 0
        // Irrelevant: c4 (w >= 0), c5 (flag == true)
        let mut oracle = BuiltinLinearOracle::new();
        oracle.insert(ConstraintId(0), LinearConstraint::LowerBound { var: 0, min: 10 });
        oracle.insert(ConstraintId(1), LinearConstraint::UpperBound { var: 0, max: 5 });
        oracle.insert(
            ConstraintId(2),
            LinearConstraint::DiffLe {
                lhs: 1,
                rhs: 2,
                bound: -1,
            },
        );
        oracle.insert(
            ConstraintId(3),
            LinearConstraint::DiffLe {
                lhs: 2,
                rhs: 1,
                bound: 0,
            },
        );
        oracle.insert(ConstraintId(4), LinearConstraint::LowerBound { var: 3, min: 0 });
        oracle.insert(
            ConstraintId(5),
            LinearConstraint::BoolLit {
                var: 10,
                positive: true,
            },
        );

        let ids = oracle.constraint_ids();
        let mut budget = VerifyBudget::tier1_default();
        let enumerator = MarcoEnumerator::new(MarcoConfig {
            max_mus: 10,
            max_mss: 16,
            prefer_maximal_seeds: true,
        });

        let result = enumerator.enumerate(&ids, &mut oracle, &mut budget);
        assert_eq!(result.status, MarcoStatus::Complete);
        assert_eq!(result.muses.len(), 2);
        assert!(result.muses.contains(&vec![ConstraintId(0), ConstraintId(1)]));
        assert!(result.muses.contains(&vec![ConstraintId(2), ConstraintId(3)]));

        // Verify every MUS is truly unsatisfiable and strictly minimal.
        for mus in &result.muses {
            assert!(!oracle.is_sat(mus, &mut budget).expect("oracle"));
            for drop_idx in 0..mus.len() {
                let mut sub = mus.clone();
                sub.remove(drop_idx);
                assert!(
                    oracle.is_sat(&sub, &mut budget).expect("oracle"),
                    "MUS {mus:?} was not minimal"
                );
            }
        }

        // With 2 disjoint 2-element cores, there are 2 * 2 = 4 MSSes, each of size 4.
        assert_eq!(result.msses.len(), 4);
        for mss in &result.msses {
            assert_eq!(mss.len(), 4);
            assert!(oracle.is_sat(mss, &mut budget).expect("oracle"));
        }
    }

    #[test]
    fn marco_respects_max_mus_and_budget() {
        let mut oracle = BuiltinLinearOracle::new();
        // 4 disjoint boolean contradictions -> 4 MUSes total.
        for k in 0..4u32 {
            oracle.insert(
                ConstraintId(k * 2),
                LinearConstraint::BoolLit {
                    var: k,
                    positive: true,
                },
            );
            oracle.insert(
                ConstraintId(k * 2 + 1),
                LinearConstraint::BoolLit {
                    var: k,
                    positive: false,
                },
            );
        }

        let ids = oracle.constraint_ids();
        let mut budget = VerifyBudget::tier1_default();
        let default_enum = MarcoEnumerator::default(); // max_mus = 3
        let res = default_enum.enumerate(&ids, &mut oracle, &mut budget);
        assert_eq!(res.status, MarcoStatus::LimitReached);
        assert_eq!(res.muses.len(), 3);

        // Tiny deterministic op budget terminates cleanly without panicking.
        let mut tiny_budget = VerifyBudget::new(5, 5);
        let res_tiny = default_enum.enumerate(&ids, &mut oracle, &mut tiny_budget);
        assert!(matches!(res_tiny.status, MarcoStatus::BudgetExhausted(_)));
    }

    #[test]
    fn quickxplain_shrinks_single_core_on_overconstrained_set() {
        let mut oracle = BuiltinLinearOracle::new();
        oracle.insert(ConstraintId(10), LinearConstraint::LowerBound { var: 0, min: 0 });
        oracle.insert(ConstraintId(11), LinearConstraint::UpperBound { var: 0, max: 100 });
        oracle.insert(
            ConstraintId(12),
            LinearConstraint::DiffLe {
                lhs: 0,
                rhs: 1,
                bound: -1,
            },
        );
        oracle.insert(
            ConstraintId(13),
            LinearConstraint::DiffLe {
                lhs: 1,
                rhs: 2,
                bound: -1,
            },
        );
        oracle.insert(
            ConstraintId(14),
            LinearConstraint::DiffLe {
                lhs: 2,
                rhs: 0,
                bound: 0,
            },
        );
        oracle.insert(ConstraintId(15), LinearConstraint::LowerBound { var: 9, min: 42 });

        let ids = oracle.constraint_ids();
        let mut budget = VerifyBudget::tier1_default();
        let mus = quickxplain(&ids, &mut oracle, &mut budget)
            .expect("within budget")
            .expect("unsat core");
        assert_eq!(
            mus,
            vec![ConstraintId(12), ConstraintId(13), ConstraintId(14)]
        );
    }
}
