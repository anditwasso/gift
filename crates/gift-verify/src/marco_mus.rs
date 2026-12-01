//! Deterministic MARCO MUS/MSS enumerator and QuickXplain core shrinker
//! metered via [`crate::VerifyBudget`] with zero external dependencies.

use std::collections::BTreeMap;

use crate::{BudgetExhausted, VerifyBudget};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConstraintId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarcoConfig {
    pub max_mus: usize,
    pub max_mss: usize,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarcoStatus {
    Complete,
    LimitReached,
    BudgetExhausted(BudgetExhausted),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcoResult {
    pub muses: Vec<Vec<ConstraintId>>,
    pub msses: Vec<Vec<ConstraintId>>,
    pub mcses: Vec<Vec<ConstraintId>>,
    pub oracle_queries: u64,
    pub status: MarcoStatus,
}

pub trait ConstraintOracle {
    fn is_sat(
        &mut self,
        subset: &[ConstraintId],
        budget: &mut VerifyBudget,
    ) -> Result<bool, BudgetExhausted>;
}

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
    #[must_use]
    pub const fn new(config: MarcoConfig) -> Self {
        Self { config }
    }

    pub fn enumerate<O: ConstraintOracle>(
        &self,
        constraints: &[ConstraintId],
        oracle: &mut O,
        budget: &mut VerifyBudget,
    ) -> MarcoResult {
        let mut universe = constraints.to_vec();
        universe.sort();
        universe.dedup();
        let mut res = MarcoResult {
            muses: Vec::new(),
            msses: Vec::new(),
            mcses: Vec::new(),
            oracle_queries: 0,
            status: MarcoStatus::Complete,
        };
        res.status = match self.enumerate_loop(&universe, oracle, budget, &mut res) {
            Ok(status) => status,
            Err(exhausted) => MarcoStatus::BudgetExhausted(exhausted),
        };
        res
    }

    fn enumerate_loop<O: ConstraintOracle>(
        &self,
        universe: &[ConstraintId],
        oracle: &mut O,
        budget: &mut VerifyBudget,
        res: &mut MarcoResult,
    ) -> Result<MarcoStatus, BudgetExhausted> {
        let mut map = MapSolver::new(universe.len(), self.config.prefer_maximal_seeds);
        loop {
            if res.muses.len() >= self.config.max_mus || res.msses.len() >= self.config.max_mss {
                return Ok(MarcoStatus::LimitReached);
            }
            let Some(seed_mask) = map.next_seed(budget)? else {
                return Ok(MarcoStatus::Complete);
            };
            let seed_ids = mask_to_ids(universe, &seed_mask);
            res.oracle_queries = res.oracle_queries.saturating_add(1);
            let sat = oracle.is_sat(&seed_ids, budget)?;
            let refined = refine_mask(
                universe,
                seed_mask,
                sat,
                oracle,
                budget,
                &mut res.oracle_queries,
            )?;
            if sat {
                map.add_clause(
                    refined
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &in_mss)| (!in_mss).then_some(MapLit::pos(i)))
                        .collect(),
                );
                res.msses.push(mask_to_ids(universe, &refined));
                res.mcses.push(
                    refined
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &in_mss)| (!in_mss).then_some(universe[i]))
                        .collect(),
                );
            } else {
                map.add_clause(
                    refined
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &in_mus)| in_mus.then_some(MapLit::neg(i)))
                        .collect(),
                );
                res.muses.push(mask_to_ids(universe, &refined));
            }
        }
    }
}

/// Extracts a single MUS using QuickXplain, returning `Ok(None)` if `constraints` is SAT.
pub fn quickxplain<O: ConstraintOracle>(
    constraints: &[ConstraintId],
    oracle: &mut O,
    budget: &mut VerifyBudget,
) -> Result<Option<Vec<ConstraintId>>, BudgetExhausted> {
    let mut universe = constraints.to_vec();
    universe.sort();
    universe.dedup();
    if oracle.is_sat(&universe, budget)? {
        return Ok(None);
    }
    Ok(Some(qx_rec(
        &mut Vec::new(),
        false,
        &universe,
        oracle,
        budget,
    )?))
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
    let (c1, c2) = candidates.split_at(candidates.len() / 2);
    let bg_len = bg.len();
    bg.extend_from_slice(c1);
    let d2 = qx_rec(bg, !c1.is_empty(), c2, oracle, budget)?;
    bg.truncate(bg_len);
    bg.extend_from_slice(&d2);
    let mut d1 = qx_rec(bg, !d2.is_empty(), c1, oracle, budget)?;
    bg.truncate(bg_len);
    d1.extend(d2);
    Ok(d1)
}

fn mask_to_ids(universe: &[ConstraintId], mask: &[bool]) -> Vec<ConstraintId> {
    mask.iter()
        .enumerate()
        .filter_map(|(i, &inc)| inc.then_some(universe[i]))
        .collect()
}

fn refine_mask<O: ConstraintOracle>(
    universe: &[ConstraintId],
    mut mask: Vec<bool>,
    grow: bool,
    oracle: &mut O,
    budget: &mut VerifyBudget,
    oracle_queries: &mut u64,
) -> Result<Vec<bool>, BudgetExhausted> {
    for idx in 0..universe.len() {
        if mask[idx] == grow {
            continue;
        }
        mask[idx] = grow;
        let candidate = mask_to_ids(universe, &mask);
        *oracle_queries = oracle_queries.saturating_add(1);
        if oracle.is_sat(&candidate, budget)? != grow {
            mask[idx] = !grow;
        }
    }
    Ok(mask)
}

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
        Ok(self.dpll(&mut assignment, budget)?.then(|| {
            assignment
                .into_iter()
                .map(|v| v.unwrap_or(self.prefer_true))
                .collect()
        }))
    }

    fn dpll(
        &self,
        assignment: &mut [Option<bool>],
        budget: &mut VerifyBudget,
    ) -> Result<bool, BudgetExhausted> {
        budget.charge_ops(1)?;
        let mut trail = Vec::new();
        loop {
            let mut propagated = false;
            for clause in &self.clauses {
                let (mut sat, mut unit_lit, mut unassigned) = (false, None, 0usize);
                for &lit in clause {
                    match assignment[lit.var] {
                        Some(val) if val == lit.positive => {
                            sat = true;
                            break;
                        }
                        Some(_) => {}
                        None => {
                            unit_lit = Some(lit);
                            unassigned += 1;
                        }
                    }
                }
                if sat {
                    continue;
                }
                if unassigned == 0 {
                    for var in trail {
                        assignment[var] = None;
                    }
                    return Ok(false);
                }
                if unassigned == 1
                    && let Some(unit) = unit_lit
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

/// Primitive linear/propositional constraint for [`BuiltinLinearOracle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinearConstraint {
    LowerBound { var: u32, min: i64 },
    UpperBound { var: u32, max: i64 },
    DiffLe { lhs: u32, rhs: u32, bound: i64 },
    BoolLit { var: u32, positive: bool },
}

/// Self-contained exact `QF_IDL` (Bellman-Ford) and propositional oracle for MARCO shrinking.
#[derive(Debug, Default, Clone)]
pub struct BuiltinLinearOracle {
    constraints: BTreeMap<ConstraintId, LinearConstraint>,
}

impl BuiltinLinearOracle {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, id: ConstraintId, constraint: LinearConstraint) {
        self.constraints.insert(id, constraint);
    }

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
        let (mut bool_vals, mut nodes, mut edges) = (BTreeMap::new(), vec![0u32], Vec::new());
        let mut node_idx = |raw: u32| -> usize {
            nodes.iter().position(|&x| x == raw).unwrap_or_else(|| {
                nodes.push(raw);
                nodes.len() - 1
            })
        };

        for id in subset {
            let Some(&c) = self.constraints.get(id) else {
                continue;
            };
            match c {
                LinearConstraint::BoolLit { var, positive } => {
                    if bool_vals
                        .insert(var, positive)
                        .is_some_and(|prev| prev != positive)
                    {
                        return Ok(false);
                    }
                }
                LinearConstraint::LowerBound { var, min } => {
                    let u = node_idx(var.saturating_add(1));
                    edges.push((u, 0, -i128::from(min)));
                }
                LinearConstraint::UpperBound { var, max } => {
                    let v = node_idx(var.saturating_add(1));
                    edges.push((0, v, i128::from(max)));
                }
                LinearConstraint::DiffLe { lhs, rhs, bound } => {
                    let (u, v) = (
                        node_idx(rhs.saturating_add(1)),
                        node_idx(lhs.saturating_add(1)),
                    );
                    edges.push((u, v, i128::from(bound)));
                }
            }
        }
        if edges.is_empty() {
            return Ok(true);
        }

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

    fn make_oracle(entries: &[(u32, LinearConstraint)]) -> BuiltinLinearOracle {
        let mut oracle = BuiltinLinearOracle::new();
        for &(id, c) in entries {
            oracle.insert(ConstraintId(id), c);
        }
        oracle
    }

    #[test]
    fn marco_extracts_exact_minimal_muses_and_msses() {
        let mut oracle = make_oracle(&[
            (0, LinearConstraint::LowerBound { var: 0, min: 10 }),
            (1, LinearConstraint::UpperBound { var: 0, max: 5 }),
            (
                2,
                LinearConstraint::DiffLe {
                    lhs: 1,
                    rhs: 2,
                    bound: -1,
                },
            ),
            (
                3,
                LinearConstraint::DiffLe {
                    lhs: 2,
                    rhs: 1,
                    bound: 0,
                },
            ),
            (4, LinearConstraint::LowerBound { var: 3, min: 0 }),
            (
                5,
                LinearConstraint::BoolLit {
                    var: 10,
                    positive: true,
                },
            ),
        ]);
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
        assert!(
            result
                .muses
                .contains(&vec![ConstraintId(0), ConstraintId(1)])
        );
        assert!(
            result
                .muses
                .contains(&vec![ConstraintId(2), ConstraintId(3)])
        );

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
        assert_eq!(result.msses.len(), 4);
        for mss in &result.msses {
            assert_eq!(mss.len(), 4);
            assert!(oracle.is_sat(mss, &mut budget).expect("oracle"));
        }
    }

    #[test]
    fn marco_respects_max_mus_and_budget() {
        let mut oracle = BuiltinLinearOracle::new();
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
        let default_enum = MarcoEnumerator::default();
        let res = default_enum.enumerate(&ids, &mut oracle, &mut VerifyBudget::tier1_default());
        assert_eq!(res.status, MarcoStatus::LimitReached);
        assert_eq!(res.muses.len(), 3);

        let res_tiny = default_enum.enumerate(&ids, &mut oracle, &mut VerifyBudget::new(5, 5));
        assert!(matches!(res_tiny.status, MarcoStatus::BudgetExhausted(_)));
    }

    #[test]
    fn quickxplain_shrinks_single_core_on_overconstrained_set() {
        let mut oracle = make_oracle(&[
            (10, LinearConstraint::LowerBound { var: 0, min: 0 }),
            (11, LinearConstraint::UpperBound { var: 0, max: 100 }),
            (
                12,
                LinearConstraint::DiffLe {
                    lhs: 0,
                    rhs: 1,
                    bound: -1,
                },
            ),
            (
                13,
                LinearConstraint::DiffLe {
                    lhs: 1,
                    rhs: 2,
                    bound: -1,
                },
            ),
            (
                14,
                LinearConstraint::DiffLe {
                    lhs: 2,
                    rhs: 0,
                    bound: 0,
                },
            ),
            (15, LinearConstraint::LowerBound { var: 9, min: 42 }),
        ]);
        let ids = oracle.constraint_ids();
        let mus = quickxplain(&ids, &mut oracle, &mut VerifyBudget::tier1_default())
            .expect("within budget")
            .expect("unsat core");
        assert_eq!(
            mus,
            vec![ConstraintId(12), ConstraintId(13), ConstraintId(14)]
        );
    }
}
