//! Nelson-Oppen Theory Combination Core:
//! - EUF Congruence Closure (`EufSolver`)
//! - QF_IDL Difference Logic via Bellman-Ford (`IdlSolver`)
//! - Fourier-Motzkin Linear Inequality Elimination (`fourier_motzkin_sat`)
//! - Nelson-Oppen Equality-Sharing Combiner (`NelsonOppenCombiner`)
//!
//! Strictly deterministic (`BTreeMap`/`BTreeSet` only, zero hashing randomness),
//! zero external dependencies (`std` only), and zero `unsafe` code.

use std::collections::{BTreeMap, BTreeSet};

/// Canonical signature `(function_symbol, canonical_arg_representatives)` for EUF terms.
pub type AppSignature = (u32, Vec<u32>);

// ============================================================================
// 1. EUF Congruence Closure (`EufSolver`)
// ============================================================================

/// Outcome of an EUF satisfiability check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EufResult {
    /// All equalities and disequalities are jointly satisfiable.
    Sat,
    /// A disequality `x != y` is violated because `x` and `y` are congruent.
    Unsat {
        /// The conflicting disequality `(lhs, rhs)`.
        violated_disequality: (u32, u32),
    },
}

/// Equality with Uninterpreted Functions (EUF) congruence closure solver.
///
/// Uses a deterministic Union-Find (smallest-ID canonical representative with path
/// compression) paired with a signature table `BTreeMap<(u32, Vec<u32>), u32>` to
/// propagate `a = b => f(a) = f(b)` to fixed point and check disequalities `x != y`.
#[derive(Debug, Clone, Default)]
pub struct EufSolver {
    parent: BTreeMap<u32, u32>,
    apps: BTreeMap<u32, AppSignature>,
    exact_apps: BTreeMap<AppSignature, u32>,
    sig_table: BTreeMap<AppSignature, u32>,
    disequalities: Vec<(u32, u32)>,
    next_term_id: u32,
}

impl EufSolver {
    /// Creates an empty EUF solver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates and registers a fresh uninterpreted term ID.
    pub fn new_term(&mut self) -> u32 {
        let id = self.next_term_id;
        self.next_term_id = self.next_term_id.saturating_add(1);
        self.parent.entry(id).or_insert(id);
        id
    }

    /// Ensures an explicit term ID is tracked in the Union-Find forest.
    pub fn ensure_term(&mut self, term: u32) {
        self.parent.entry(term).or_insert(term);
        if term >= self.next_term_id {
            self.next_term_id = term.saturating_add(1);
        }
    }

    /// Registers an uninterpreted function application `func(args)` and returns its term ID.
    ///
    /// If the exact syntactic application `(func, args)` was already registered, returns
    /// its existing term ID; otherwise allocates a fresh term ID and propagates congruence.
    pub fn add_app(&mut self, func: u32, args: Vec<u32>) -> u32 {
        let key = (func, args.clone());
        if let Some(&existing) = self.exact_apps.get(&key) {
            return existing;
        }
        for &arg in &args {
            self.ensure_term(arg);
        }
        let term = self.new_term();
        self.apps.insert(term, (func, args));
        self.exact_apps.insert(key, term);
        self.propagate();
        term
    }

    /// Associates an explicit `term` ID with the function application `func(args)`
    /// and propagates congruence to fixed point.
    pub fn register_app(&mut self, term: u32, func: u32, args: Vec<u32>) {
        self.ensure_term(term);
        for &arg in &args {
            self.ensure_term(arg);
        }
        self.exact_apps.entry((func, args.clone())).or_insert(term);
        self.apps.insert(term, (func, args));
        self.propagate();
    }

    /// Finds the canonical representative of `term` with iterative path compression.
    pub fn find(&mut self, term: u32) -> u32 {
        self.ensure_term(term);
        let mut root = term;
        while let Some(&p) = self.parent.get(&root) {
            if p == root {
                break;
            }
            root = p;
        }
        let mut curr = term;
        while let Some(&p) = self.parent.get(&curr) {
            if p == root {
                break;
            }
            self.parent.insert(curr, root);
            curr = p;
        }
        root
    }

    /// Read-only canonical representative lookup (without path compression).
    #[must_use]
    pub fn find_immutable(&self, term: u32) -> u32 {
        let mut curr = term;
        while let Some(&p) = self.parent.get(&curr) {
            if p == curr {
                break;
            }
            curr = p;
        }
        curr
    }

    /// Merges the equivalence classes of `a` and `b` using the smaller ID as root.
    /// Returns `true` if the two classes were distinct before merging.
    fn union_raw(&mut self, a: u32, b: u32) -> bool {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return false;
        }
        let (root, child) = if ra < rb { (ra, rb) } else { (rb, ra) };
        self.parent.insert(child, root);
        true
    }

    /// Asserts `a = b` and propagates congruence closure to fixed point.
    pub fn assert_eq(&mut self, a: u32, b: u32) {
        if self.union_raw(a, b) {
            self.propagate();
        }
    }

    /// Asserts the disequality `a != b`.
    pub fn assert_neq(&mut self, a: u32, b: u32) {
        self.ensure_term(a);
        self.ensure_term(b);
        self.disequalities.push((a, b));
    }

    /// Rebuilds the signature table `BTreeMap<(u32, Vec<u32>), u32>` and merges
    /// congruent function applications until reaching a fixed point.
    pub fn propagate(&mut self) {
        let app_entries: Vec<(u32, u32, Vec<u32>)> = self
            .apps
            .iter()
            .map(|(&term, (func, args))| (term, *func, args.clone()))
            .collect();

        loop {
            self.sig_table.clear();
            let mut changed = false;

            for (term, func, args) in &app_entries {
                let canon_args: Vec<u32> = args.iter().map(|&arg| self.find(arg)).collect();
                let sig = (*func, canon_args);
                if let Some(&prev_term) = self.sig_table.get(&sig) {
                    if self.union_raw(prev_term, *term) {
                        changed = true;
                    }
                } else {
                    self.sig_table.insert(sig, *term);
                }
            }

            if !changed {
                break;
            }
        }
    }

    /// Returns `true` if `a` and `b` are in the same equivalence class.
    pub fn are_equal(&mut self, a: u32, b: u32) -> bool {
        self.find(a) == self.find(b)
    }

    /// Checks whether all asserted equalities and disequalities are satisfiable.
    pub fn check_sat(&mut self) -> EufResult {
        self.propagate();
        let diseqs = self.disequalities.clone();
        for (lhs, rhs) in diseqs {
            if self.find(lhs) == self.find(rhs) {
                return EufResult::Unsat {
                    violated_disequality: (lhs, rhs),
                };
            }
        }
        EufResult::Sat
    }

    /// Returns a reference to the current canonical signature table.
    #[must_use]
    pub fn signature_table(&self) -> &BTreeMap<AppSignature, u32> {
        &self.sig_table
    }

    /// Returns all term IDs currently registered in the solver.
    #[must_use]
    pub fn terms(&self) -> BTreeSet<u32> {
        self.parent.keys().copied().collect()
    }

    /// Returns all equivalence classes as a deterministic map `rep -> sorted_members`.
    pub fn equivalence_classes(&mut self) -> BTreeMap<u32, Vec<u32>> {
        let all_terms: Vec<u32> = self.parent.keys().copied().collect();
        let mut classes: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for t in all_terms {
            let rep = self.find(t);
            classes.entry(rep).or_default().push(t);
        }
        classes
    }
}

// ============================================================================
// 2. QF_IDL Difference Logic Solver (`IdlSolver`)
// ============================================================================

/// A single difference constraint `x - y <= bound`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffConstraint {
    /// Left-hand variable `x` in `x - y <= bound`.
    pub x: u32,
    /// Right-hand variable `y` in `x - y <= bound`.
    pub y: u32,
    /// Exact integer upper bound `c` in `x - y <= c`.
    pub bound: i128,
}

/// Outcome of a QF_IDL satisfiability check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdlResult {
    /// Satisfiable with an integer assignment `var -> value` satisfying every `x - y <= bound`.
    Sat(BTreeMap<u32, i128>),
    /// Unsatisfiable with an exact negative-cycle UNSAT core (indices into `constraints()`).
    Unsat(Vec<usize>),
}

/// Quantifier-Free Integer Difference Logic (`QF_IDL`) solver.
///
/// Decides conjunctions of `x - y <= c` with exact `i128` weights using Bellman-Ford
/// negative-cycle detection in $O(V \cdot E)$, returning either a satisfying integer
/// model `BTreeMap<u32, i128>` or an exact negative-cycle UNSAT core `Vec<usize>`.
#[derive(Debug, Clone, Default)]
pub struct IdlSolver {
    constraints: Vec<DiffConstraint>,
    variables: BTreeSet<u32>,
}

impl IdlSolver {
    /// Creates an empty QF_IDL solver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a difference constraint `x - y <= bound` and returns its constraint index.
    pub fn add_constraint(&mut self, x: u32, y: u32, bound: i128) -> usize {
        self.variables.insert(x);
        self.variables.insert(y);
        let idx = self.constraints.len();
        self.constraints.push(DiffConstraint { x, y, bound });
        idx
    }

    /// Adds `x <= y` (i.e. `x - y <= 0`) and returns its constraint index.
    pub fn add_le(&mut self, x: u32, y: u32) -> usize {
        self.add_constraint(x, y, 0)
    }

    /// Adds strict integer inequality `x < y` (i.e. `x - y <= -1`) and returns its index.
    pub fn add_lt(&mut self, x: u32, y: u32) -> usize {
        self.add_constraint(x, y, -1)
    }

    /// Adds equality `x = y` as `x - y <= 0` and `y - x <= 0`, returning both indices.
    pub fn add_eq(&mut self, x: u32, y: u32) -> (usize, usize) {
        let i1 = self.add_constraint(x, y, 0);
        let i2 = self.add_constraint(y, x, 0);
        (i1, i2)
    }

    /// Returns the slice of all asserted difference constraints.
    #[must_use]
    pub fn constraints(&self) -> &[DiffConstraint] {
        &self.constraints
    }

    /// Returns all variable IDs referenced in this solver.
    #[must_use]
    pub fn variables(&self) -> &BTreeSet<u32> {
        &self.variables
    }

    /// Decides satisfiability via Bellman-Ford in $O(V \cdot E)$.
    ///
    /// Each constraint `x - y <= c` corresponds to a directed edge `y -> x` of weight `c`.
    /// A valid potential `d` satisfies `d[x] <= d[y] + c` (so `d[x] - d[y] <= c`).
    #[must_use]
    pub fn check_sat(&self) -> IdlResult {
        if self.variables.is_empty() {
            return IdlResult::Sat(BTreeMap::new());
        }

        let mut dist: BTreeMap<u32, i128> = self.variables.iter().map(|&v| (v, 0_i128)).collect();
        let mut pred_edge: BTreeMap<u32, usize> = BTreeMap::new();
        let num_vertices = self.variables.len();

        for pass in 0..num_vertices {
            let mut last_updated: Option<u32> = None;

            for (idx, c) in self.constraints.iter().enumerate() {
                let dy = dist[&c.y];
                let dx = dist[&c.x];
                if let Some(cand) = dy.checked_add(c.bound)
                    && cand < dx
                {
                    dist.insert(c.x, cand);
                    pred_edge.insert(c.x, idx);
                    last_updated = Some(c.x);
                }
            }

            if last_updated.is_none() {
                return IdlResult::Sat(dist);
            }

            if pass + 1 == num_vertices
                && let Some(mut curr) = last_updated
            {
                // Walk backwards `num_vertices` steps to guarantee landing on the cycle.
                for _ in 0..num_vertices {
                    if let Some(&edge_idx) = pred_edge.get(&curr) {
                        curr = self.constraints[edge_idx].y;
                    }
                }
                let cycle_start = curr;
                let mut cycle_edges = Vec::new();
                loop {
                    let edge_idx = pred_edge[&curr];
                    cycle_edges.push(edge_idx);
                    curr = self.constraints[edge_idx].y;
                    if curr == cycle_start {
                        break;
                    }
                }
                cycle_edges.reverse();
                return IdlResult::Unsat(cycle_edges);
            }
        }

        IdlResult::Sat(dist)
    }

    /// Discovers all equality classes entailed by the current satisfiable constraint set.
    ///
    /// For any valid potential `model`, a cycle has zero total weight if and only if every
    /// edge on it is tight (`model[x] == model[y] + bound`). Two variables satisfy `x = y`
    /// in every model if and only if they belong to the same strongly connected component
    /// (SCC) of the tight-edge graph and have equal values in `model`.
    #[must_use]
    pub fn entailed_equality_classes(&self, model: &BTreeMap<u32, i128>) -> Vec<Vec<u32>> {
        if model.len() < 2 {
            return Vec::new();
        }

        let mut adj: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        let mut rev_adj: BTreeMap<u32, Vec<u32>> = BTreeMap::new();

        for c in &self.constraints {
            if let (Some(&dx), Some(&dy)) = (model.get(&c.x), model.get(&c.y))
                && dy.checked_add(c.bound) == Some(dx)
            {
                adj.entry(c.y).or_default().push(c.x);
                rev_adj.entry(c.x).or_default().push(c.y);
            }
        }

        // Kosaraju Pass 1: iterative DFS on `adj` to compute finishing order.
        let mut visited: BTreeSet<u32> = BTreeSet::new();
        let mut finish_order: Vec<u32> = Vec::with_capacity(model.len());

        for &start in model.keys() {
            if !visited.insert(start) {
                continue;
            }
            let mut stack: Vec<(u32, usize)> = vec![(start, 0)];
            while let Some((u, idx)) = stack.last_mut() {
                let u_val = *u;
                let next_opt = adj.get(&u_val).and_then(|nbrs| nbrs.get(*idx)).copied();
                if let Some(next) = next_opt {
                    *idx += 1;
                    if visited.insert(next) {
                        stack.push((next, 0));
                    }
                } else {
                    stack.pop();
                    finish_order.push(u_val);
                }
            }
        }

        // Kosaraju Pass 2: iterative DFS on `rev_adj` in reverse finishing order.
        visited.clear();
        let mut classes: Vec<Vec<u32>> = Vec::new();

        for &start in finish_order.iter().rev() {
            if !visited.insert(start) {
                continue;
            }
            let mut comp: Vec<u32> = Vec::new();
            let mut stack: Vec<u32> = vec![start];
            while let Some(u) = stack.pop() {
                comp.push(u);
                if let Some(nbrs) = rev_adj.get(&u) {
                    for &next in nbrs {
                        if visited.insert(next) {
                            stack.push(next);
                        }
                    }
                }
            }

            if comp.len() > 1 {
                let mut by_value: BTreeMap<i128, Vec<u32>> = BTreeMap::new();
                for v in comp {
                    by_value.entry(model[&v]).or_default().push(v);
                }
                for mut group in by_value.into_values() {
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

// ============================================================================
// 3. Fourier-Motzkin Linear Inequality Elimination (`fourier_motzkin_sat`)
// ============================================================================

/// A linear inequality `sum(a_i * x_i) <= rhs` with exact `i128` coefficients.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinearInequality {
    /// Sparse map `var_id -> non-zero coefficient`.
    pub coeffs: BTreeMap<u32, i128>,
    /// Right-hand side upper bound `rhs`.
    pub rhs: i128,
}

impl LinearInequality {
    /// Constructs a normalized linear inequality, stripping zero coefficients.
    #[must_use]
    pub fn new(coeffs: BTreeMap<u32, i128>, rhs: i128) -> Self {
        let filtered: BTreeMap<u32, i128> =
            coeffs.into_iter().filter(|&(_, c)| c != 0).collect();
        let mut ineq = Self {
            coeffs: filtered,
            rhs,
        };
        ineq.normalize_gcd();
        ineq
    }

    /// Divides all coefficients and `rhs` by their positive GCD when `coeffs` is non-empty.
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
            for c in self.coeffs.values_mut() {
                *c /= g_i128;
            }
            self.rhs /= g_i128;
        }
    }
}

/// Outcome of Fourier-Motzkin variable elimination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FmResult {
    /// Satisfiable (no contradiction `0 <= c` with `c < 0` derived).
    Sat,
    /// Unsatisfiable (derived `0 <= c` with `c < 0`).
    Unsat,
    /// Exceeded the explicit constraint-count budget cap or `i128` arithmetic range.
    BudgetExceeded,
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Combines `pos` (where `pos.coeffs[var] > 0`) and `neg` (where `neg.coeffs[var] < 0`)
/// to eliminate `var` using exact scaled `i128` arithmetic.
///
/// Returns `None` if an intermediate `i128` calculation overflows.
fn combine_eliminate(
    pos: &LinearInequality,
    neg: &LinearInequality,
    var: u32,
) -> Option<LinearInequality> {
    let a_pos = pos.coeffs[&var].unsigned_abs();
    let b_neg = neg.coeffs[&var].unsigned_abs();
    let g = gcd_u128(a_pos, b_neg);

    let scale_pos = i128::try_from(b_neg / g).ok()?;
    let scale_neg = i128::try_from(a_pos / g).ok()?;

    let mut combined: BTreeMap<u32, i128> = BTreeMap::new();
    for (&v, &c) in &pos.coeffs {
        if v == var {
            continue;
        }
        let scaled = c.checked_mul(scale_pos)?;
        if scaled != 0 {
            combined.insert(v, scaled);
        }
    }
    for (&v, &c) in &neg.coeffs {
        if v == var {
            continue;
        }
        let scaled = c.checked_mul(scale_neg)?;
        let entry = combined.entry(v).or_insert(0);
        *entry = entry.checked_add(scaled)?;
        if *entry == 0 {
            combined.remove(&v);
        }
    }

    let rhs = pos
        .rhs
        .checked_mul(scale_pos)?
        .checked_add(neg.rhs.checked_mul(scale_neg)?)?;

    Some(LinearInequality::new(combined, rhs))
}

/// Deduplicates inequalities with identical coefficient vectors by keeping the tightest RHS,
/// dropping tautologies (`0 <= c` with `c >= 0`), and detecting immediate contradictions.
fn prune_and_check(ineqs: Vec<LinearInequality>) -> Result<Vec<LinearInequality>, FmResult> {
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
            .and_modify(|existing| {
                if ineq.rhs < *existing {
                    *existing = ineq.rhs;
                }
            })
            .or_insert(ineq.rhs);
    }

    Ok(best_rhs
        .into_iter()
        .map(|(coeffs, rhs)| LinearInequality { coeffs, rhs })
        .collect())
}

/// Decides satisfiability of linear inequalities `sum(a_i * x_i) <= rhs` via
/// Fourier-Motzkin variable elimination using exact `i128` scaled arithmetic.
///
/// Stops and returns [`FmResult::BudgetExceeded`] if the active constraint count
/// ever exceeds `max_constraints` or if exact `i128` scaling overflows.
#[must_use]
pub fn fourier_motzkin_sat(
    inequalities: &[LinearInequality],
    max_constraints: usize,
) -> FmResult {
    let initial: Vec<LinearInequality> = inequalities
        .iter()
        .map(|i| LinearInequality::new(i.coeffs.clone(), i.rhs))
        .collect();

    let mut current = match prune_and_check(initial) {
        Ok(c) => c,
        Err(res) => return res,
    };

    if current.len() > max_constraints {
        return FmResult::BudgetExceeded;
    }

    loop {
        // Count positive and negative occurrences of each remaining variable.
        let mut counts: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
        for ineq in &current {
            for (&var, &coeff) in &ineq.coeffs {
                let entry = counts.entry(var).or_insert((0, 0));
                if coeff > 0 {
                    entry.0 += 1;
                } else if coeff < 0 {
                    entry.1 += 1;
                }
            }
        }

        // Select the variable minimizing `pos_count * neg_count` (deterministic tie-break).
        let Some(elim_var) = counts
            .iter()
            .min_by_key(|&(&var, &(pos, neg))| (pos.saturating_mul(neg), var))
            .map(|(&var, _)| var)
        else {
            return FmResult::Sat;
        };

        let mut pos_list = Vec::new();
        let mut neg_list = Vec::new();
        let mut next_ineqs = Vec::new();

        for ineq in current {
            match ineq.coeffs.get(&elim_var).copied().unwrap_or(0) {
                c if c > 0 => pos_list.push(ineq),
                c if c < 0 => neg_list.push(ineq),
                _ => next_ineqs.push(ineq),
            }
        }

        // Bail early on catastrophic pair blowup before allocating.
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
                    // Deduplicate before declaring budget exhaustion.
                    let pruned = match prune_and_check(next_ineqs) {
                        Ok(pruned) => pruned,
                        Err(res) => return res,
                    };
                    if pruned.len() > max_constraints {
                        return FmResult::BudgetExceeded;
                    }
                    next_ineqs = pruned;
                }
            }
        }

        current = match prune_and_check(next_ineqs) {
            Ok(c) => c,
            Err(res) => return res,
        };

        if current.len() > max_constraints {
            return FmResult::BudgetExceeded;
        }
    }
}

// ============================================================================
// 4. Nelson-Oppen Equality-Sharing Combiner (`NelsonOppenCombiner`)
// ============================================================================

/// Outcome of combined EUF + QF_IDL Nelson-Oppen satisfiability checking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NelsonOppenResult {
    /// Combined theories reached an equality-sharing fixed point with a satisfying IDL model.
    Sat {
        /// Satisfying integer assignment for all QF_IDL variables.
        idl_model: BTreeMap<u32, i128>,
        /// Number of Nelson-Oppen equality-sharing rounds executed.
        rounds: usize,
    },
    /// Contradiction detected in EUF after congruence and equality sharing.
    UnsatEuf {
        /// Violated EUF disequality `(lhs, rhs)`.
        violated_disequality: (u32, u32),
        /// Number of Nelson-Oppen rounds executed.
        rounds: usize,
    },
    /// Contradiction detected in QF_IDL after equality sharing.
    UnsatIdl {
        /// Exact negative-cycle UNSAT core (indices into `idl().constraints()`).
        negative_cycle: Vec<usize>,
        /// Number of Nelson-Oppen rounds executed.
        rounds: usize,
    },
}

/// Nelson-Oppen equality-sharing combiner for EUF + QF_IDL.
///
/// Alternates EUF congruence closure equality propagation and QF_IDL tight-bound
/// equality discovery (`x - y <= 0 && y - x <= 0 => x = y`, generalized to zero-weight
/// tight-edge SCCs) across shared variables until fixed point or UNSAT.
#[derive(Debug, Clone, Default)]
pub struct NelsonOppenCombiner {
    euf: EufSolver,
    idl: IdlSolver,
    propagated_to_idl: BTreeSet<(u32, u32)>,
}

impl NelsonOppenCombiner {
    /// Creates an empty Nelson-Oppen combiner.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Borrows the underlying EUF solver.
    #[must_use]
    pub fn euf(&self) -> &EufSolver {
        &self.euf
    }

    /// Mutably borrows the underlying EUF solver.
    pub fn euf_mut(&mut self) -> &mut EufSolver {
        &mut self.euf
    }

    /// Borrows the underlying QF_IDL solver.
    #[must_use]
    pub fn idl(&self) -> &IdlSolver {
        &self.idl
    }

    /// Mutably borrows the underlying QF_IDL solver.
    pub fn idl_mut(&mut self) -> &mut IdlSolver {
        &mut self.idl
    }

    /// Allocates a fresh term ID in EUF.
    pub fn new_term(&mut self) -> u32 {
        self.euf.new_term()
    }

    /// Registers an uninterpreted function application `func(args)` in EUF.
    pub fn add_app(&mut self, func: u32, args: Vec<u32>) -> u32 {
        self.euf.add_app(func, args)
    }

    /// Associates an explicit `term` ID with `func(args)` in EUF.
    pub fn register_app(&mut self, term: u32, func: u32, args: Vec<u32>) {
        self.euf.register_app(term, func, args);
    }

    /// Asserts `a = b` in EUF (shared to QF_IDL during combination if both are shared).
    pub fn assert_eq(&mut self, a: u32, b: u32) {
        self.euf.assert_eq(a, b);
    }

    /// Asserts `a != b` in EUF.
    pub fn assert_neq(&mut self, a: u32, b: u32) {
        self.euf.assert_neq(a, b);
    }

    /// Asserts `x - y <= bound` in QF_IDL.
    pub fn assert_diff(&mut self, x: u32, y: u32, bound: i128) -> usize {
        self.idl.add_constraint(x, y, bound)
    }

    /// Asserts `x <= y` (i.e. `x - y <= 0`) in QF_IDL.
    pub fn assert_le(&mut self, x: u32, y: u32) -> usize {
        self.idl.add_le(x, y)
    }

    /// Asserts `x < y` (i.e. `x - y <= -1`) in QF_IDL.
    pub fn assert_lt(&mut self, x: u32, y: u32) -> usize {
        self.idl.add_lt(x, y)
    }

    /// Runs the Nelson-Oppen equality-sharing fixed-point loop until SAT or UNSAT.
    pub fn check_sat(&mut self) -> NelsonOppenResult {
        let mut rounds = 0usize;

        loop {
            rounds += 1;
            let mut learned_new = false;

            // Step 1: Check EUF satisfiability and propagate congruence.
            if let EufResult::Unsat {
                violated_disequality,
            } = self.euf.check_sat()
            {
                return NelsonOppenResult::UnsatEuf {
                    violated_disequality,
                    rounds,
                };
            }

            // Compute shared variables present in both EUF and QF_IDL.
            let euf_terms = self.euf.terms();
            let shared: Vec<u32> = self
                .idl
                .variables()
                .iter()
                .copied()
                .filter(|v| euf_terms.contains(v))
                .collect();

            // Step 2: Propagate EUF-derived equalities among shared variables to QF_IDL.
            let mut by_euf_rep: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            for &v in &shared {
                let rep = self.euf.find(v);
                by_euf_rep.entry(rep).or_default().push(v);
            }
            for group in by_euf_rep.values() {
                if let Some(&first) = group.first() {
                    for &other in &group[1..] {
                        let pair = if first < other {
                            (first, other)
                        } else {
                            (other, first)
                        };
                        if self.propagated_to_idl.insert(pair) {
                            self.idl.add_eq(pair.0, pair.1);
                            learned_new = true;
                        }
                    }
                }
            }

            // Step 3: Check QF_IDL satisfiability.
            let model = match self.idl.check_sat() {
                IdlResult::Sat(m) => m,
                IdlResult::Unsat(negative_cycle) => {
                    return NelsonOppenResult::UnsatIdl {
                        negative_cycle,
                        rounds,
                    };
                }
            };

            // Step 4: Discover QF_IDL tight-bound equalities and propagate to EUF.
            let shared_set: BTreeSet<u32> = shared.iter().copied().collect();
            for class in self.idl.entailed_equality_classes(&model) {
                let shared_members: Vec<u32> = class
                    .into_iter()
                    .filter(|v| shared_set.contains(v))
                    .collect();
                if let Some(&first) = shared_members.first() {
                    for &other in &shared_members[1..] {
                        if !self.euf.are_equal(first, other) {
                            self.euf.assert_eq(first, other);
                            learned_new = true;
                        }
                    }
                }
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

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // ---- 1. EUF Congruence Closure Tests ----

    #[test]
    fn euf_basic_congruence_unsat() {
        // a = b && f(a) != f(b) => UNSAT
        let mut euf = EufSolver::new();
        let a = euf.new_term();
        let b = euf.new_term();
        let f_sym = 100;
        let fa = euf.add_app(f_sym, vec![a]);
        let fb = euf.add_app(f_sym, vec![b]);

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
        // a = b && f(f(f(a))) != f(f(f(b))) => UNSAT via multi-step propagation
        let mut euf = EufSolver::new();
        let a = euf.new_term();
        let b = euf.new_term();
        let f = 1;
        let f1a = euf.add_app(f, vec![a]);
        let f2a = euf.add_app(f, vec![f1a]);
        let f3a = euf.add_app(f, vec![f2a]);

        let f1b = euf.add_app(f, vec![b]);
        let f2b = euf.add_app(f, vec![f1b]);
        let f3b = euf.add_app(f, vec![f2b]);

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
        // a = b && f(a) != g(b) => SAT (different function symbols)
        let mut euf = EufSolver::new();
        let a = euf.new_term();
        let b = euf.new_term();
        let fa = euf.add_app(1, vec![a]);
        let gb = euf.add_app(2, vec![b]);

        euf.assert_eq(a, b);
        euf.assert_neq(fa, gb);

        assert_eq!(euf.check_sat(), EufResult::Sat);
        assert!(!euf.are_equal(fa, gb));
        assert_eq!(euf.signature_table().len(), 2);
    }

    #[test]
    fn euf_multi_arity_congruence() {
        // x1 = y1 && x2 = y2 && h(x1, x2) != h(y1, y2) => UNSAT
        let mut euf = EufSolver::new();
        let x1 = euf.new_term();
        let y1 = euf.new_term();
        let x2 = euf.new_term();
        let y2 = euf.new_term();
        let hx = euf.add_app(7, vec![x1, x2]);
        let hy = euf.add_app(7, vec![y1, y2]);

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

    // ---- 2. QF_IDL Difference Logic Tests ----

    #[test]
    fn idl_negative_cycle_unsat_core() {
        // x - y <= 1, y - z <= 1, z - x <= -3 => UNSAT (sum = -1 < 0)
        let mut idl = IdlSolver::new();
        let (x, y, z) = (0, 1, 2);
        let c0 = idl.add_constraint(x, y, 1);
        let c1 = idl.add_constraint(y, z, 1);
        let c2 = idl.add_constraint(z, x, -3);
        // Add an unrelated constraint that must NOT appear in the negative-cycle core.
        let _unrelated = idl.add_constraint(10, 11, 5);

        match idl.check_sat() {
            IdlResult::Unsat(core) => {
                assert_eq!(core.len(), 3);
                let core_set: BTreeSet<usize> = core.iter().copied().collect();
                assert_eq!(core_set, BTreeSet::from([c0, c1, c2]));
                let total_weight: i128 = core.iter().map(|&i| idl.constraints()[i].bound).sum();
                assert!(total_weight < 0);
            }
            IdlResult::Sat(model) => panic!("expected UNSAT, got model {model:?}"),
        }
    }

    #[test]
    fn idl_sat_model_verifies_all_constraints() {
        let mut idl = IdlSolver::new();
        idl.add_constraint(0, 1, 3);
        idl.add_constraint(1, 2, -2);
        idl.add_constraint(2, 0, 0);
        idl.add_constraint(3, 0, 10);

        match idl.check_sat() {
            IdlResult::Sat(model) => {
                for c in idl.constraints() {
                    assert!(
                        model[&c.x] - model[&c.y] <= c.bound,
                        "model violated x({}) - y({}) <= {}",
                        c.x,
                        c.y,
                        c.bound
                    );
                }
            }
            IdlResult::Unsat(core) => panic!("expected SAT, got core {core:?}"),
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
        // x <= y, y <= z, z <= x => {x, y, z} all equal; w <= x does NOT force w = x
        let mut idl = IdlSolver::new();
        idl.add_le(1, 2);
        idl.add_le(2, 3);
        idl.add_le(3, 1);
        idl.add_le(4, 1);

        match idl.check_sat() {
            IdlResult::Sat(model) => {
                let classes = idl.entailed_equality_classes(&model);
                assert_eq!(classes, vec![vec![1, 2, 3]]);
            }
            IdlResult::Unsat(core) => panic!("expected SAT, got {core:?}"),
        }
    }

    // ---- 3. Fourier-Motzkin Linear Elimination Tests ----

    #[test]
    fn fourier_motzkin_unsat_system() {
        // x + y <= 1, -x + y <= 1, -y <= -2  (implies 2y <= 2 => y <= 1, contradicts y >= 2)
        let ineqs = [
            LinearInequality::new(BTreeMap::from([(0, 1), (1, 1)]), 1),
            LinearInequality::new(BTreeMap::from([(0, -1), (1, 1)]), 1),
            LinearInequality::new(BTreeMap::from([(1, -1)]), -2),
        ];
        assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Unsat);
    }

    #[test]
    fn fourier_motzkin_sat_system() {
        // 2x + 3y <= 12, -x + y <= 1, -x <= 0, -y <= 0 (e.g. x = 0, y = 0)
        let ineqs = [
            LinearInequality::new(BTreeMap::from([(0, 2), (1, 3)]), 12),
            LinearInequality::new(BTreeMap::from([(0, -1), (1, 1)]), 1),
            LinearInequality::new(BTreeMap::from([(0, -1)]), 0),
            LinearInequality::new(BTreeMap::from([(1, -1)]), 0),
        ];
        assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Sat);
    }

    #[test]
    fn fourier_motzkin_respects_budget_cap() {
        // 3 positive and 3 negative constraints on var 0 => 9 combinations > budget of 4.
        let mut ineqs = Vec::new();
        for i in 1_u32..=3 {
            ineqs.push(LinearInequality::new(BTreeMap::from([(0, 1), (i, 1)]), 10));
            ineqs.push(LinearInequality::new(
                BTreeMap::from([(0, -1), (i + 10, 1)]),
                10,
            ));
        }
        assert_eq!(fourier_motzkin_sat(&ineqs, 4), FmResult::BudgetExceeded);
        assert_eq!(fourier_motzkin_sat(&ineqs, 64), FmResult::Sat);
    }

    // ---- 4. Nelson-Oppen Theory Combination Tests ----

    #[test]
    fn nelson_oppen_idl_to_euf_unsat() {
        // x <= y && y <= x && f(x) != f(y) => UNSAT
        let mut no = NelsonOppenCombiner::new();
        let x = no.new_term();
        let y = no.new_term();
        let f_sym = 42;
        let fx = no.add_app(f_sym, vec![x]);
        let fy = no.add_app(f_sym, vec![y]);

        no.assert_le(x, y);
        no.assert_le(y, x);
        no.assert_neq(fx, fy);

        match no.check_sat() {
            NelsonOppenResult::UnsatEuf {
                violated_disequality,
                rounds,
            } => {
                assert_eq!(violated_disequality, (fx, fy));
                assert!(rounds >= 2);
            }
            other => panic!("expected UnsatEuf, got {other:?}"),
        }
    }

    #[test]
    fn nelson_oppen_euf_to_idl_unsat() {
        // a = b && f(a) < f(b) => EUF proves f(a) = f(b), IDL detects negative cycle!
        let mut no = NelsonOppenCombiner::new();
        let a = no.new_term();
        let b = no.new_term();
        let fa = no.add_app(7, vec![a]);
        let fb = no.add_app(7, vec![b]);

        no.assert_eq(a, b);
        no.assert_lt(fa, fb);

        match no.check_sat() {
            NelsonOppenResult::UnsatIdl {
                negative_cycle,
                rounds,
            } => {
                assert!(!negative_cycle.is_empty());
                assert_eq!(rounds, 1);
            }
            other => panic!("expected UnsatIdl, got {other:?}"),
        }
    }

    #[test]
    fn nelson_oppen_multi_round_ping_pong_unsat() {
        // Round 1: x <= y && y <= x => IDL proves x = y => EUF proves f(x) = f(y)
        // Round 2: EUF pushes f(x) = f(y) => IDL has f(x) <= w <= f(y) => proves f(x) = w
        // Round 3: EUF proves g(f(x)) = g(w), contradicting g(f(x)) != g(w)!
        let mut no = NelsonOppenCombiner::new();
        let x = no.new_term();
        let y = no.new_term();
        let w = no.new_term();
        let fx = no.add_app(1, vec![x]);
        let fy = no.add_app(1, vec![y]);
        let gfx = no.add_app(2, vec![fx]);
        let gw = no.add_app(2, vec![w]);

        no.assert_le(x, y);
        no.assert_le(y, x);
        no.assert_le(fx, w);
        no.assert_le(w, fy);
        no.assert_neq(gfx, gw);

        match no.check_sat() {
            NelsonOppenResult::UnsatEuf {
                violated_disequality,
                rounds,
            } => {
                assert_eq!(violated_disequality, (gfx, gw));
                assert!(rounds >= 3);
            }
            other => panic!("expected UnsatEuf, got {other:?}"),
        }
    }

    #[test]
    fn nelson_oppen_combined_sat() {
        // x <= y && f(x) != f(y) => SAT (x can be strictly less than y)
        let mut no = NelsonOppenCombiner::new();
        let x = no.new_term();
        let y = no.new_term();
        let fx = no.add_app(1, vec![x]);
        let fy = no.add_app(1, vec![y]);

        no.assert_le(x, y);
        no.assert_neq(fx, fy);

        match no.check_sat() {
            NelsonOppenResult::Sat { idl_model, rounds } => {
                assert!(idl_model[&x] <= idl_model[&y]);
                assert_eq!(rounds, 1);
            }
            other => panic!("expected Sat, got {other:?}"),
        }
    }
}
