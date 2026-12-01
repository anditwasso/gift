#![forbid(unsafe_code)]
//! Nelson-Oppen Theory Combination Core:
//! - EUF Congruence Closure (`EufSolver`, backed by `gift_ir::unified_kernel::UnionFind`)
//! - QF_IDL Difference Logic via Bellman-Ford (`IdlSolver`)
//! - Fourier-Motzkin Linear Inequality Elimination (`fourier_motzkin_sat`)
//! - Nelson-Oppen Equality-Sharing Combiner (`NelsonOppenCombiner`)
//!
//! Strictly deterministic (`BTreeMap`/`BTreeSet` only), zero external deps, `#![forbid(unsafe_code)]`.

use gift_ir::unified_kernel::UnionFind;
use std::collections::{BTreeMap, BTreeSet};

/// Canonical signature `(function_symbol, canonical_arg_representatives)` for EUF terms.
pub type AppSignature = (u32, Vec<u32>);

// ---- 1. EUF Congruence Closure (`EufSolver`) ----

/// Outcome of an EUF satisfiability check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EufResult {
    Sat,
    Unsat { violated_disequality: (u32, u32) },
}

/// Equality with Uninterpreted Functions (EUF) congruence closure solver backed by
/// `gift_ir::unified_kernel::UnionFind` (smallest-ID root, path compression).
#[derive(Debug, Clone, Default)]
pub struct EufSolver {
    uf: UnionFind,
    terms: BTreeSet<u32>,
    apps: BTreeMap<u32, AppSignature>,
    exact_apps: BTreeMap<AppSignature, u32>,
    sig_table: BTreeMap<AppSignature, u32>,
    disequalities: Vec<(u32, u32)>,
}

impl EufSolver {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_term(&mut self) -> u32 {
        let id = self.uf.push();
        self.terms.insert(id);
        id
    }

    pub fn ensure_term(&mut self, term: u32) {
        while self.uf.len() <= term as usize {
            self.uf.push();
        }
        self.terms.insert(term);
    }

    pub fn add_app(&mut self, func: u32, args: Vec<u32>) -> u32 {
        if let Some(&existing) = self.exact_apps.get(&(func, args.clone())) {
            return existing;
        }
        for &arg in &args {
            self.ensure_term(arg);
        }
        let term = self.new_term();
        self.register_app(term, func, args);
        term
    }

    pub fn register_app(&mut self, term: u32, func: u32, args: Vec<u32>) {
        self.ensure_term(term);
        for &arg in &args {
            self.ensure_term(arg);
        }
        self.exact_apps.entry((func, args.clone())).or_insert(term);
        self.apps.insert(term, (func, args));
        self.propagate();
    }

    pub fn find(&mut self, term: u32) -> u32 {
        self.ensure_term(term);
        self.uf.find(term)
    }

    #[must_use]
    pub fn find_immutable(&self, term: u32) -> u32 {
        self.uf.find_const(term)
    }

    pub fn assert_eq(&mut self, a: u32, b: u32) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.uf.union(ra, rb);
            self.propagate();
        }
    }

    pub fn assert_neq(&mut self, a: u32, b: u32) {
        self.ensure_term(a);
        self.ensure_term(b);
        self.disequalities.push((a, b));
    }

    /// Rebuilds the signature table and merges congruent applications to fixed point.
    pub fn propagate(&mut self) {
        loop {
            self.sig_table.clear();
            let mut changed = false;
            for (&term, (func, args)) in &self.apps {
                let sig = (*func, args.iter().map(|&arg| self.uf.find(arg)).collect());
                if let Some(&prev) = self.sig_table.get(&sig) {
                    let (r1, r2) = (self.uf.find(prev), self.uf.find(term));
                    if r1 != r2 {
                        self.uf.union(r1, r2);
                        changed = true;
                    }
                } else {
                    self.sig_table.insert(sig, term);
                }
            }
            if !changed {
                break;
            }
        }
    }

    pub fn are_equal(&mut self, a: u32, b: u32) -> bool {
        self.find(a) == self.find(b)
    }

    pub fn check_sat(&mut self) -> EufResult {
        self.propagate();
        for &(lhs, rhs) in &self.disequalities {
            if self.uf.same_set(lhs, rhs) {
                return EufResult::Unsat {
                    violated_disequality: (lhs, rhs),
                };
            }
        }
        EufResult::Sat
    }

    #[must_use]
    pub fn signature_table(&self) -> &BTreeMap<AppSignature, u32> {
        &self.sig_table
    }
    #[must_use]
    pub fn terms(&self) -> BTreeSet<u32> {
        self.terms.clone()
    }

    pub fn equivalence_classes(&mut self) -> BTreeMap<u32, Vec<u32>> {
        let mut classes: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &t in &self.terms {
            classes.entry(self.uf.find(t)).or_default().push(t);
        }
        classes
    }
}

// ---- 2. QF_IDL Difference Logic Solver (`IdlSolver`) ----

/// A single difference constraint `x - y <= bound`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffConstraint {
    pub x: u32,
    pub y: u32,
    pub bound: i128,
}

/// Outcome of a QF_IDL satisfiability check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdlResult {
    Sat(BTreeMap<u32, i128>),
    Unsat(Vec<usize>),
}

/// Quantifier-Free Integer Difference Logic (`QF_IDL`) solver via Bellman-Ford in O(V * E).
#[derive(Debug, Clone, Default)]
pub struct IdlSolver {
    constraints: Vec<DiffConstraint>,
    variables: BTreeSet<u32>,
}

impl IdlSolver {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_constraint(&mut self, x: u32, y: u32, bound: i128) -> usize {
        self.variables.insert(x);
        self.variables.insert(y);
        let idx = self.constraints.len();
        self.constraints.push(DiffConstraint { x, y, bound });
        idx
    }

    pub fn add_le(&mut self, x: u32, y: u32) -> usize {
        self.add_constraint(x, y, 0)
    }
    pub fn add_lt(&mut self, x: u32, y: u32) -> usize {
        self.add_constraint(x, y, -1)
    }
    pub fn add_eq(&mut self, x: u32, y: u32) -> (usize, usize) {
        (self.add_constraint(x, y, 0), self.add_constraint(y, x, 0))
    }
    #[must_use]
    pub fn constraints(&self) -> &[DiffConstraint] {
        &self.constraints
    }
    #[must_use]
    pub fn variables(&self) -> &BTreeSet<u32> {
        &self.variables
    }

    /// Decides satisfiability via Bellman-Ford in O(V * E), returning a model or negative-cycle core.
    #[must_use]
    pub fn check_sat(&self) -> IdlResult {
        if self.variables.is_empty() {
            return IdlResult::Sat(BTreeMap::new());
        }
        let mut dist: BTreeMap<u32, i128> = self.variables.iter().map(|&v| (v, 0_i128)).collect();
        let mut pred_edge: BTreeMap<u32, usize> = BTreeMap::new();
        let n = self.variables.len();

        for pass in 0..n {
            let mut last_updated = None;
            for (idx, c) in self.constraints.iter().enumerate() {
                if let Some(cand) = dist[&c.y].checked_add(c.bound)
                    && cand < dist[&c.x]
                {
                    dist.insert(c.x, cand);
                    pred_edge.insert(c.x, idx);
                    last_updated = Some(c.x);
                }
            }
            let Some(mut curr) = last_updated else {
                return IdlResult::Sat(dist);
            };
            if pass + 1 == n {
                for _ in 0..n {
                    if let Some(&edge_idx) = pred_edge.get(&curr) {
                        curr = self.constraints[edge_idx].y;
                    }
                }
                let (start, mut cycle) = (curr, Vec::new());
                loop {
                    let edge_idx = pred_edge[&curr];
                    cycle.push(edge_idx);
                    curr = self.constraints[edge_idx].y;
                    if curr == start {
                        break;
                    }
                }
                cycle.reverse();
                return IdlResult::Unsat(cycle);
            }
        }
        IdlResult::Sat(dist)
    }

    /// Discovers all equality classes entailed by zero-weight tight-edge SCCs under `model`.
    #[must_use]
    pub fn entailed_equality_classes(&self, model: &BTreeMap<u32, i128>) -> Vec<Vec<u32>> {
        if model.len() < 2 {
            return Vec::new();
        }
        let (mut adj, mut rev): (BTreeMap<u32, Vec<u32>>, BTreeMap<u32, Vec<u32>>) =
            (BTreeMap::new(), BTreeMap::new());
        for c in &self.constraints {
            if let (Some(&dx), Some(&dy)) = (model.get(&c.x), model.get(&c.y))
                && dy.checked_add(c.bound) == Some(dx)
            {
                adj.entry(c.y).or_default().push(c.x);
                rev.entry(c.x).or_default().push(c.y);
            }
        }

        // Kosaraju Pass 1: iterative DFS on `adj` for finishing order.
        let (mut visited, mut finish) = (BTreeSet::new(), Vec::with_capacity(model.len()));
        for &start in model.keys() {
            if !visited.insert(start) {
                continue;
            }
            let mut stack = vec![(start, 0usize)];
            while let Some((u, idx)) = stack.last_mut() {
                let u_val = *u;
                if let Some(&next) = adj.get(&u_val).and_then(|n| n.get(*idx)) {
                    *idx += 1;
                    if visited.insert(next) {
                        stack.push((next, 0));
                    }
                } else {
                    stack.pop();
                    finish.push(u_val);
                }
            }
        }

        // Kosaraju Pass 2: iterative DFS on `rev` in reverse finishing order.
        visited.clear();
        let mut classes = Vec::new();
        for &start in finish.iter().rev() {
            if !visited.insert(start) {
                continue;
            }
            let (mut comp, mut stack) = (Vec::new(), vec![start]);
            while let Some(u) = stack.pop() {
                comp.push(u);
                for &next in rev.get(&u).into_iter().flatten() {
                    if visited.insert(next) {
                        stack.push(next);
                    }
                }
            }
            if comp.len() > 1 {
                let mut by_val: BTreeMap<i128, Vec<u32>> = BTreeMap::new();
                for v in comp {
                    by_val.entry(model[&v]).or_default().push(v);
                }
                for mut group in by_val.into_values() {
                    if group.len() > 1 {
                        group.sort_unstable();
                        classes.push(group);
                    }
                }
            }
        }
        classes.sort();
        classes
    }
}

// ---- 3. Fourier-Motzkin Linear Inequality Elimination (`fourier_motzkin_sat`) ----

/// A linear inequality `sum(a_i * x_i) <= rhs` with exact `i128` coefficients.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinearInequality {
    pub coeffs: BTreeMap<u32, i128>,
    pub rhs: i128,
}

impl LinearInequality {
    #[must_use]
    pub fn new(coeffs: BTreeMap<u32, i128>, rhs: i128) -> Self {
        let mut ineq = Self {
            coeffs: coeffs.into_iter().filter(|&(_, c)| c != 0).collect(),
            rhs,
        };
        ineq.normalize_gcd();
        ineq
    }

    fn normalize_gcd(&mut self) {
        if self.coeffs.is_empty() {
            return;
        }
        let mut g = self.rhs.unsigned_abs();
        for &c in self.coeffs.values() {
            g = gcd_u128(g, c.unsigned_abs());
            if g == 1 {
                return;
            }
        }
        if g > 1
            && let Ok(g_i128) = i128::try_from(g)
        {
            self.coeffs.values_mut().for_each(|c| *c /= g_i128);
            self.rhs /= g_i128;
        }
    }
}

/// Outcome of Fourier-Motzkin variable elimination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FmResult {
    Sat,
    Unsat,
    BudgetExceeded,
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn combine_eliminate(
    pos: &LinearInequality,
    neg: &LinearInequality,
    var: u32,
) -> Option<LinearInequality> {
    let (a_pos, b_neg) = (
        pos.coeffs[&var].unsigned_abs(),
        neg.coeffs[&var].unsigned_abs(),
    );
    let g = gcd_u128(a_pos, b_neg);
    let (scale_pos, scale_neg) = (
        i128::try_from(b_neg / g).ok()?,
        i128::try_from(a_pos / g).ok()?,
    );

    let mut combined: BTreeMap<u32, i128> = BTreeMap::new();
    for (ineq, scale) in [(pos, scale_pos), (neg, scale_neg)] {
        for (&v, &c) in &ineq.coeffs {
            if v == var {
                continue;
            }
            let entry = combined.entry(v).or_insert(0);
            *entry = entry.checked_add(c.checked_mul(scale)?)?;
            if *entry == 0 {
                combined.remove(&v);
            }
        }
    }
    let rhs = pos
        .rhs
        .checked_mul(scale_pos)?
        .checked_add(neg.rhs.checked_mul(scale_neg)?)?;
    Some(LinearInequality::new(combined, rhs))
}

fn prune_within_budget(
    ineqs: Vec<LinearInequality>,
    max_constraints: usize,
) -> Result<Vec<LinearInequality>, FmResult> {
    let mut best_rhs: BTreeMap<BTreeMap<u32, i128>, i128> = BTreeMap::new();
    for ineq in ineqs {
        if ineq.coeffs.is_empty() {
            if ineq.rhs < 0 {
                return Err(FmResult::Unsat);
            }
            continue;
        }
        best_rhs
            .entry(ineq.coeffs)
            .and_modify(|e| *e = (*e).min(ineq.rhs))
            .or_insert(ineq.rhs);
    }
    if best_rhs.len() > max_constraints {
        return Err(FmResult::BudgetExceeded);
    }
    Ok(best_rhs
        .into_iter()
        .map(|(coeffs, rhs)| LinearInequality { coeffs, rhs })
        .collect())
}

/// Decides satisfiability of linear inequalities `sum(a_i * x_i) <= rhs` via
/// Fourier-Motzkin variable elimination using exact `i128` scaled arithmetic.
#[must_use]
pub fn fourier_motzkin_sat(inequalities: &[LinearInequality], max_constraints: usize) -> FmResult {
    let initial = inequalities
        .iter()
        .map(|i| LinearInequality::new(i.coeffs.clone(), i.rhs))
        .collect();
    let mut current = match prune_within_budget(initial, max_constraints) {
        Ok(c) => c,
        Err(res) => return res,
    };

    loop {
        let mut counts: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
        for ineq in &current {
            for (&var, &coeff) in &ineq.coeffs {
                let entry = counts.entry(var).or_insert((0, 0));
                if coeff > 0 {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        let Some(elim_var) = counts
            .iter()
            .min_by_key(|&(&var, &(pos, neg))| (pos.saturating_mul(neg), var))
            .map(|(&var, _)| var)
        else {
            return FmResult::Sat;
        };

        let (mut pos_list, mut neg_list, mut next_ineqs) = (Vec::new(), Vec::new(), Vec::new());
        for ineq in current {
            match ineq.coeffs.get(&elim_var).copied().unwrap_or(0) {
                c if c > 0 => pos_list.push(ineq),
                c if c < 0 => neg_list.push(ineq),
                _ => next_ineqs.push(ineq),
            }
        }
        let new_pairs = pos_list.len().saturating_mul(neg_list.len());
        if next_ineqs.len().saturating_add(new_pairs) > max_constraints.saturating_mul(4)
            && (pos_list.len() > max_constraints || neg_list.len() > max_constraints)
        {
            return FmResult::BudgetExceeded;
        }

        for p in &pos_list {
            for n in &neg_list {
                let Some(combined) = combine_eliminate(p, n, elim_var) else {
                    return FmResult::BudgetExceeded;
                };
                if combined.coeffs.is_empty() {
                    if combined.rhs < 0 {
                        return FmResult::Unsat;
                    }
                    continue;
                }
                next_ineqs.push(combined);
                if next_ineqs.len() > max_constraints {
                    next_ineqs = match prune_within_budget(next_ineqs, max_constraints) {
                        Ok(pruned) => pruned,
                        Err(res) => return res,
                    };
                }
            }
        }

        current = match prune_within_budget(next_ineqs, max_constraints) {
            Ok(c) => c,
            Err(res) => return res,
        };
    }
}

// ---- 4. Nelson-Oppen Equality-Sharing Combiner (`NelsonOppenCombiner`) ----

/// Outcome of combined EUF + QF_IDL Nelson-Oppen satisfiability checking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NelsonOppenResult {
    Sat {
        idl_model: BTreeMap<u32, i128>,
        rounds: usize,
    },
    UnsatEuf {
        violated_disequality: (u32, u32),
        rounds: usize,
    },
    UnsatIdl {
        negative_cycle: Vec<usize>,
        rounds: usize,
    },
}

/// Nelson-Oppen equality-sharing combiner for EUF + QF_IDL.
#[derive(Debug, Clone, Default)]
pub struct NelsonOppenCombiner {
    euf: EufSolver,
    idl: IdlSolver,
    propagated_to_idl: BTreeSet<(u32, u32)>,
}

fn share_pairs(members: &[u32], mut emit: impl FnMut(u32, u32) -> bool) -> bool {
    let Some((&first, rest)) = members.split_first() else {
        return false;
    };
    rest.iter()
        .fold(false, |learned, &other| learned | emit(first, other))
}

impl NelsonOppenCombiner {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    #[must_use]
    pub fn euf(&self) -> &EufSolver {
        &self.euf
    }
    pub fn euf_mut(&mut self) -> &mut EufSolver {
        &mut self.euf
    }
    #[must_use]
    pub fn idl(&self) -> &IdlSolver {
        &self.idl
    }
    pub fn idl_mut(&mut self) -> &mut IdlSolver {
        &mut self.idl
    }
    pub fn new_term(&mut self) -> u32 {
        self.euf.new_term()
    }
    pub fn add_app(&mut self, func: u32, args: Vec<u32>) -> u32 {
        self.euf.add_app(func, args)
    }
    pub fn register_app(&mut self, term: u32, func: u32, args: Vec<u32>) {
        self.euf.register_app(term, func, args);
    }
    pub fn assert_eq(&mut self, a: u32, b: u32) {
        self.euf.assert_eq(a, b);
    }
    pub fn assert_neq(&mut self, a: u32, b: u32) {
        self.euf.assert_neq(a, b);
    }
    pub fn assert_diff(&mut self, x: u32, y: u32, bound: i128) -> usize {
        self.idl.add_constraint(x, y, bound)
    }
    pub fn assert_le(&mut self, x: u32, y: u32) -> usize {
        self.idl.add_le(x, y)
    }
    pub fn assert_lt(&mut self, x: u32, y: u32) -> usize {
        self.idl.add_lt(x, y)
    }

    /// Runs the Nelson-Oppen equality-sharing fixed-point loop until SAT or UNSAT.
    pub fn check_sat(&mut self) -> NelsonOppenResult {
        let mut rounds = 0usize;
        loop {
            rounds += 1;
            let mut learned_new = false;

            if let EufResult::Unsat {
                violated_disequality,
            } = self.euf.check_sat()
            {
                return NelsonOppenResult::UnsatEuf {
                    violated_disequality,
                    rounds,
                };
            }

            let euf_terms = self.euf.terms();
            let shared: BTreeSet<u32> = self
                .idl
                .variables()
                .intersection(&euf_terms)
                .copied()
                .collect();

            // Propagate EUF-derived equalities among shared variables to QF_IDL.
            let mut by_rep: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            for &v in &shared {
                by_rep.entry(self.euf.find(v)).or_default().push(v);
            }
            for group in by_rep.values() {
                learned_new |= share_pairs(group, |a, b| {
                    let pair = (a.min(b), a.max(b));
                    self.propagated_to_idl.insert(pair) && {
                        self.idl.add_eq(pair.0, pair.1);
                        true
                    }
                });
            }

            let model = match self.idl.check_sat() {
                IdlResult::Sat(m) => m,
                IdlResult::Unsat(negative_cycle) => {
                    return NelsonOppenResult::UnsatIdl {
                        negative_cycle,
                        rounds,
                    };
                }
            };

            // Propagate QF_IDL tight-bound equalities among shared variables to EUF.
            for class in self.idl.entailed_equality_classes(&model) {
                let members: Vec<u32> = class.into_iter().filter(|v| shared.contains(v)).collect();
                learned_new |= share_pairs(&members, |a, b| {
                    !self.euf.are_equal(a, b) && {
                        self.euf.assert_eq(a, b);
                        true
                    }
                });
            }

            if !learned_new {
                return NelsonOppenResult::Sat {
                    idl_model: model,
                    rounds,
                };
            }
        }
    }
}

// ---- Comprehensive Unit Tests ----

#[cfg(test)]
mod tests {
    use super::*;

    fn ineq(terms: &[(u32, i128)], rhs: i128) -> LinearInequality {
        LinearInequality::new(terms.iter().copied().collect(), rhs)
    }

    #[test]
    fn euf_basic_congruence_unsat() {
        let mut euf = EufSolver::new();
        let (a, b) = (euf.new_term(), euf.new_term());
        let (fa, fb) = (euf.add_app(100, vec![a]), euf.add_app(100, vec![b]));
        euf.assert_eq(a, b);
        euf.assert_neq(fa, fb);
        assert_eq!(
            euf.check_sat(),
            EufResult::Unsat {
                violated_disequality: (fa, fb)
            }
        );
    }

    #[test]
    fn euf_nested_congruence_fixed_point() {
        let mut euf = EufSolver::new();
        let (a, b) = (euf.new_term(), euf.new_term());
        let f3a = (0..3).fold(a, |acc, _| euf.add_app(1, vec![acc]));
        let f3b = (0..3).fold(b, |acc, _| euf.add_app(1, vec![acc]));
        euf.assert_neq(f3a, f3b);
        assert_eq!(euf.check_sat(), EufResult::Sat);
        euf.assert_eq(a, b);
        assert_eq!(
            euf.check_sat(),
            EufResult::Unsat {
                violated_disequality: (f3a, f3b)
            }
        );
        assert!(euf.are_equal(f3a, f3b));
    }

    #[test]
    fn euf_distinct_functions_remain_sat() {
        let mut euf = EufSolver::new();
        let (a, b) = (euf.new_term(), euf.new_term());
        let (fa, gb) = (euf.add_app(1, vec![a]), euf.add_app(2, vec![b]));
        euf.assert_eq(a, b);
        euf.assert_neq(fa, gb);
        assert_eq!(euf.check_sat(), EufResult::Sat);
        assert!(!euf.are_equal(fa, gb));
        assert_eq!(euf.signature_table().len(), 2);
    }

    #[test]
    fn euf_multi_arity_congruence() {
        let mut euf = EufSolver::new();
        let (x1, y1, x2, y2) = (
            euf.new_term(),
            euf.new_term(),
            euf.new_term(),
            euf.new_term(),
        );
        let (hx, hy) = (euf.add_app(7, vec![x1, x2]), euf.add_app(7, vec![y1, y2]));
        euf.assert_eq(x1, y1);
        euf.assert_neq(hx, hy);
        assert_eq!(euf.check_sat(), EufResult::Sat);
        euf.assert_eq(x2, y2);
        assert_eq!(
            euf.check_sat(),
            EufResult::Unsat {
                violated_disequality: (hx, hy)
            }
        );
    }

    #[test]
    fn idl_negative_cycle_unsat_core() {
        let mut idl = IdlSolver::new();
        let (c0, c1, c2) = (
            idl.add_constraint(0, 1, 1),
            idl.add_constraint(1, 2, 1),
            idl.add_constraint(2, 0, -3),
        );
        let _unrelated = idl.add_constraint(10, 11, 5);
        let IdlResult::Unsat(core) = idl.check_sat() else {
            panic!("expected UNSAT");
        };
        assert_eq!(core.len(), 3);
        assert_eq!(
            core.iter().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([c0, c1, c2])
        );
        assert!(
            core.iter()
                .map(|&i| idl.constraints()[i].bound)
                .sum::<i128>()
                < 0
        );
    }

    #[test]
    fn idl_sat_model_verifies_all_constraints() {
        let mut idl = IdlSolver::new();
        for (x, y, b) in [(0, 1, 3), (1, 2, -2), (2, 0, 0), (3, 0, 10)] {
            idl.add_constraint(x, y, b);
        }
        let IdlResult::Sat(model) = idl.check_sat() else {
            panic!("expected SAT");
        };
        for c in idl.constraints() {
            assert!(model[&c.x] - model[&c.y] <= c.bound);
        }
    }

    #[test]
    fn idl_self_loop_negative_unsat() {
        let mut idl = IdlSolver::new();
        let c0 = idl.add_constraint(5, 5, -1);
        assert_eq!(idl.check_sat(), IdlResult::Unsat(vec![c0]));
    }

    #[test]
    fn idl_entailed_equality_transitive_chain() {
        let mut idl = IdlSolver::new();
        for (x, y) in [(1, 2), (2, 3), (3, 1), (4, 1)] {
            idl.add_le(x, y);
        }
        let IdlResult::Sat(model) = idl.check_sat() else {
            panic!("expected SAT");
        };
        assert_eq!(idl.entailed_equality_classes(&model), vec![vec![1, 2, 3]]);
    }

    #[test]
    fn fourier_motzkin_unsat_system() {
        let ineqs = [
            ineq(&[(0, 1), (1, 1)], 1),
            ineq(&[(0, -1), (1, 1)], 1),
            ineq(&[(1, -1)], -2),
        ];
        assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Unsat);
    }

    #[test]
    fn fourier_motzkin_sat_system() {
        let ineqs = [
            ineq(&[(0, 2), (1, 3)], 12),
            ineq(&[(0, -1), (1, 1)], 1),
            ineq(&[(0, -1)], 0),
            ineq(&[(1, -1)], 0),
        ];
        assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Sat);
    }

    #[test]
    fn fourier_motzkin_respects_budget_cap() {
        let ineqs: Vec<_> = (1_u32..=3)
            .flat_map(|i| {
                [
                    ineq(&[(0, 1), (i, 1)], 10),
                    ineq(&[(0, -1), (i + 10, 1)], 10),
                ]
            })
            .collect();
        assert_eq!(fourier_motzkin_sat(&ineqs, 4), FmResult::BudgetExceeded);
        assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Sat);
    }

    #[test]
    fn nelson_oppen_idl_to_euf_unsat() {
        let mut no = NelsonOppenCombiner::new();
        let (x, y) = (no.new_term(), no.new_term());
        let (fx, fy) = (no.add_app(42, vec![x]), no.add_app(42, vec![y]));
        no.assert_le(x, y);
        no.assert_le(y, x);
        no.assert_neq(fx, fy);
        let NelsonOppenResult::UnsatEuf {
            violated_disequality,
            rounds,
        } = no.check_sat()
        else {
            panic!("expected UnsatEuf");
        };
        assert_eq!(violated_disequality, (fx, fy));
        assert!(rounds >= 2);
    }

    #[test]
    fn nelson_oppen_euf_to_idl_unsat() {
        let mut no = NelsonOppenCombiner::new();
        let (a, b) = (no.new_term(), no.new_term());
        let (fa, fb) = (no.add_app(7, vec![a]), no.add_app(7, vec![b]));
        no.assert_eq(a, b);
        no.assert_lt(fa, fb);
        let NelsonOppenResult::UnsatIdl {
            negative_cycle,
            rounds,
        } = no.check_sat()
        else {
            panic!("expected UnsatIdl");
        };
        assert!(!negative_cycle.is_empty());
        assert_eq!(rounds, 1);
    }

    #[test]
    fn nelson_oppen_multi_round_ping_pong_unsat() {
        let mut no = NelsonOppenCombiner::new();
        let (x, y, w) = (no.new_term(), no.new_term(), no.new_term());
        let (fx, fy) = (no.add_app(1, vec![x]), no.add_app(1, vec![y]));
        let (gfx, gw) = (no.add_app(2, vec![fx]), no.add_app(2, vec![w]));
        for (l, r) in [(x, y), (y, x), (fx, w), (w, fy)] {
            no.assert_le(l, r);
        }
        no.assert_neq(gfx, gw);
        let NelsonOppenResult::UnsatEuf {
            violated_disequality,
            rounds,
        } = no.check_sat()
        else {
            panic!("expected UnsatEuf");
        };
        assert_eq!(violated_disequality, (gfx, gw));
        assert!(rounds >= 3);
    }

    #[test]
    fn nelson_oppen_combined_sat() {
        let mut no = NelsonOppenCombiner::new();
        let (x, y) = (no.new_term(), no.new_term());
        let (fx, fy) = (no.add_app(1, vec![x]), no.add_app(1, vec![y]));
        no.assert_le(x, y);
        no.assert_neq(fx, fy);
        let NelsonOppenResult::Sat { idl_model, rounds } = no.check_sat() else {
            panic!("expected Sat");
        };
        assert!(idl_model[&x] <= idl_model[&y]);
        assert_eq!(rounds, 1);
    }
}
