#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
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
    /// Creates an empty EUF congruence-closure solver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates and registers a fresh EUF term identifier.
    /// Allocates and registers a fresh shared term identifier.
    pub fn new_term(&mut self) -> u32 {
        let id = self.uf.push();
        self.terms.insert(id);
        id
    }

    /// Ensures `term` exists in the union-find structure and active term set.
    pub fn ensure_term(&mut self, term: u32) {
        while self.uf.len() <= term as usize {
            self.uf.push();
        }
        self.terms.insert(term);
    }

    /// Interns or returns the existing term ID for application `func(args...)`.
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

    /// Associates `term` with application `func(args...)` and propagates congruences.
    /// Associates `term` with application `func(args...)` in the EUF theory.
    pub fn register_app(&mut self, term: u32, func: u32, args: Vec<u32>) {
        self.ensure_term(term);
        for &arg in &args {
            self.ensure_term(arg);
        }
        self.exact_apps.entry((func, args.clone())).or_insert(term);
        self.apps.insert(term, (func, args));
        self.propagate();
    }

    /// Returns the canonical equivalence-class representative for `term`, registering it if needed.
    pub fn find(&mut self, term: u32) -> u32 {
        self.ensure_term(term);
        self.uf.find(term)
    }

    /// Returns the canonical representative for `term` without path compression.
    #[must_use]
    pub fn find_immutable(&self, term: u32) -> u32 {
        self.uf.find_const(term)
    }

    /// Asserts `a = b` and propagates resulting congruences.
    /// Asserts equality `a = b` in the EUF theory.
    pub fn assert_eq(&mut self, a: u32, b: u32) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.uf.union(ra, rb);
            self.propagate();
        }
    }

    /// Records a disequality constraint `a != b`.
    /// Asserts disequality `a != b` in the EUF theory.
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

    /// Returns `true` iff `a` and `b` are currently in the same equivalence class.
    pub fn are_equal(&mut self, a: u32, b: u32) -> bool {
        self.find(a) == self.find(b)
    }

    /// Checks satisfiability of all asserted equalities and disequalities.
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

    /// Returns the current canonical application signature table.
    #[must_use]
    pub fn signature_table(&self) -> &BTreeMap<AppSignature, u32> {
        &self.sig_table
    }
    /// Returns a copy of all registered EUF term identifiers.
    #[must_use]
    pub fn terms(&self) -> BTreeSet<u32> {
        self.terms.clone()
    }

    /// Groups all registered terms by their canonical equivalence-class representative.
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
    /// Creates an empty `QF_IDL` difference-logic solver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds difference constraint `x - y <= bound` and returns its edge index.
    pub fn add_constraint(&mut self, x: u32, y: u32, bound: i128) -> usize {
        self.variables.insert(x);
        self.variables.insert(y);
        let idx = self.constraints.len();
        self.constraints.push(DiffConstraint { x, y, bound });
        idx
    }

    /// Adds `x <= y` (`x - y <= 0`) and returns its edge index.
    pub fn add_le(&mut self, x: u32, y: u32) -> usize {
        self.add_constraint(x, y, 0)
    }
    /// Adds `x < y` (`x - y <= -1`) and returns its edge index.
    pub fn add_lt(&mut self, x: u32, y: u32) -> usize {
        self.add_constraint(x, y, -1)
    }
    /// Adds `x == y` as paired `x <= y` and `y <= x` constraints.
    pub fn add_eq(&mut self, x: u32, y: u32) -> (usize, usize) {
        (self.add_constraint(x, y, 0), self.add_constraint(y, x, 0))
    }
    /// Returns all asserted difference constraints in insertion order.
    #[must_use]
    pub fn constraints(&self) -> &[DiffConstraint] {
        &self.constraints
    }
    /// Returns the set of all variables referenced by difference constraints.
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
    /// Constructs a GCD-normalized linear inequality `sum(a_i * x_i) <= rhs`.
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
    /// Creates an empty Nelson-Oppen EUF + QF_IDL combiner.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Returns a shared reference to the underlying EUF solver.
    #[must_use]
    pub fn euf(&self) -> &EufSolver {
        &self.euf
    }
    /// Returns a mutable reference to the underlying EUF solver.
    pub fn euf_mut(&mut self) -> &mut EufSolver {
        &mut self.euf
    }
    /// Returns a shared reference to the underlying QF_IDL solver.
    #[must_use]
    pub fn idl(&self) -> &IdlSolver {
        &self.idl
    }
    /// Returns a mutable reference to the underlying QF_IDL solver.
    pub fn idl_mut(&mut self) -> &mut IdlSolver {
        &mut self.idl
    }
    /// Allocates and registers a fresh shared term identifier.
    pub fn new_term(&mut self) -> u32 {
        self.euf.new_term()
    }
    /// Interns or returns the existing term ID for application `func(args...)`.
    pub fn add_app(&mut self, func: u32, args: Vec<u32>) -> u32 {
        self.euf.add_app(func, args)
    }
    /// Associates `term` with application `func(args...)` in the EUF theory.
    pub fn register_app(&mut self, term: u32, func: u32, args: Vec<u32>) {
        self.euf.register_app(term, func, args);
    }
    /// Asserts equality `a = b` in the EUF theory.
    pub fn assert_eq(&mut self, a: u32, b: u32) {
        self.euf.assert_eq(a, b);
    }
    /// Asserts disequality `a != b` in the EUF theory.
    pub fn assert_neq(&mut self, a: u32, b: u32) {
        self.euf.assert_neq(a, b);
    }
    /// Asserts `x - y <= bound` in the QF_IDL theory.
    pub fn assert_diff(&mut self, x: u32, y: u32, bound: i128) -> usize {
        self.idl.add_constraint(x, y, bound)
    }
    /// Asserts `x <= y` in the QF_IDL theory.
    pub fn assert_le(&mut self, x: u32, y: u32) -> usize {
        self.idl.add_le(x, y)
    }
    /// Asserts `x < y` in the QF_IDL theory.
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
#[path = "congruence_euf_arith_tests.rs"]
mod tests;
