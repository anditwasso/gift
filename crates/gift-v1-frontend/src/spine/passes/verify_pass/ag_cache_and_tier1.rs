//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0

use sha2::Digest as _;

use super::*;

// ============================================================================
// Wave V Track 4: Cross-Module Assume-Guarantee Cache & 3-Tier SMT Portfolio
// ============================================================================

/// Kind of P-1 contract clause stored in an [`AssumeGuaranteeSummary`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContractClauseKind {
    Always,
    Keep,
    Never,
}

impl ContractClauseKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ContractClauseKind::Always => "always",
            ContractClauseKind::Keep => "keep",
            ContractClauseKind::Never => "never",
        }
    }
}

/// Cached cross-module Assume-Guarantee contract summary for a verified Gift module.
///
/// Downstream callers import and reuse these proven `always`/`keep`/`never`
/// pre/postconditions directly without re-expanding the callee's internal body.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AssumeGuaranteeSummary {
    pub module_name: String,
    pub source_digest: String,
    pub always_contracts: Vec<String>,
    pub keep_contracts: Vec<String>,
    pub never_contracts: Vec<String>,
    pub exported_symbols: Vec<String>,
    pub always_obligations: usize,
    pub keep_obligations: usize,
    pub never_obligations: usize,
    pub check_obligations: usize,
    pub by_evidence_links: usize,
    pub wall2_gfc1_tag: String,
    pub gfc1_v2_digest: String,
    pub verified: bool,
}

/// Deterministic cross-module Assume-Guarantee summary cache keyed by canonical
/// module name (`BTreeMap<String, AssumeGuaranteeSummary>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssumeGuaranteeCache {
    pub entries: BTreeMap<String, AssumeGuaranteeSummary>,
    pub hits: usize,
    pub misses: usize,
}

impl AssumeGuaranteeCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes a deterministic SHA-256 hex digest of module source text.
    pub fn compute_source_digest(source: &str) -> String {
        let digest = sha2::Sha256::digest(source.as_bytes());
        format!(
            "sha256:{}",
            digest
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        )
    }

    /// Looks up a verified summary matching both `module_name` and `source_digest`.
    pub fn lookup_verified(
        &mut self,
        module_name: &str,
        expected_source_digest: &str,
    ) -> Option<&AssumeGuaranteeSummary> {
        let is_hit = self
            .entries
            .get(module_name)
            .is_some_and(|s| s.verified && s.source_digest == expected_source_digest);
        if is_hit {
            self.hits = self.hits.saturating_add(1);
            self.entries.get(module_name)
        } else {
            self.misses = self.misses.saturating_add(1);
            None
        }
    }

    /// Looks up a verified dependency summary for cross-module reuse without
    /// re-expanding the callee's implementation. Matches either the exact module
    /// path or its parent module prefix (e.g. `use ledger.core.transfer` -> `ledger.core`).
    pub fn lookup_dependency(&mut self, dep_path: &str) -> Option<AssumeGuaranteeSummary> {
        if let Some(summary) = self.entries.get(dep_path).filter(|s| s.verified) {
            self.hits = self.hits.saturating_add(1);
            return Some(summary.clone());
        }
        if let Some((parent, _)) = dep_path.rsplit_once('.')
            && let Some(summary) = self.entries.get(parent).filter(|s| s.verified)
        {
            self.hits = self.hits.saturating_add(1);
            return Some(summary.clone());
        }
        self.misses = self.misses.saturating_add(1);
        None
    }

    /// Inserts or replaces a module's Assume-Guarantee summary.
    pub fn insert(&mut self, summary: AssumeGuaranteeSummary) {
        self.entries.insert(summary.module_name.clone(), summary);
    }

    /// Invalidates a cached module summary by canonical module name.
    pub fn invalidate(&mut self, module_name: &str) -> Option<AssumeGuaranteeSummary> {
        self.entries.remove(module_name)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Classification of an extracted P-1 verification obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObligationKind {
    Always,
    Keep,
    Never,
    Check,
}

impl ObligationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ObligationKind::Always => "always",
            ObligationKind::Keep => "keep",
            ObligationKind::Never => "never",
            ObligationKind::Check => "check",
        }
    }

    pub(super) const fn to_invariant_kind(self) -> InvariantKind {
        match self {
            ObligationKind::Always | ObligationKind::Check => InvariantKind::Always,
            ObligationKind::Keep => InvariantKind::Keep,
            ObligationKind::Never => InvariantKind::Never,
        }
    }
}

/// Structured P-1 verification obligation scheduled through the 3-tier portfolio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationObligation {
    pub id: String,
    pub kind: ObligationKind,
    pub line: usize,
    pub raw_expr: String,
    pub evidence_by: Option<String>,
    pub smt_logic: String,
    pub smtlib2_script: String,
    pub is_nonlinear: bool,
    pub parsed_constraint: Option<ConstraintExpr>,
}

/// Outcome from Tier 1 built-in `QF_IDL` / interval arithmetic solver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tier1Outcome {
    Discharged { witness: String },
    EscalateToTier2 { reason: String },
    ConflictDetected { reason: String },
}

/// Built-in millisecond-class `QF_IDL` (difference logic via Bellman-Ford negative
/// cycle detection) + interval arithmetic solver for simple linear/bound constraints.
#[derive(Debug, Default, Clone, Copy)]
pub struct QfIdlIntervalSolver;

impl QfIdlIntervalSolver {
    /// Checks whether a conjunction of `ConstraintExpr` atoms within the `QF_IDL`
    /// and interval fragment is satisfiable (`Some(true)`), unsatisfiable (`Some(false)`),
    /// or outside `QF_IDL` (`None`, signaling escalation to Tier 2).
    pub fn check_conjunction_sat(constraints: &[ConstraintExpr]) -> Option<bool> {
        let mut flat: Vec<ConstraintExpr> = Vec::new();
        for c in constraints {
            Self::flatten_conjunction(c, &mut flat);
        }

        // Branch on disjunctions if present (bounded small DNF expansion).
        if let Some(disj_idx) = flat.iter().position(|c| matches!(c, ConstraintExpr::Or(_))) {
            let disj = flat.remove(disj_idx);
            if let ConstraintExpr::Or(branches) = disj {
                if branches.is_empty() {
                    return Some(false);
                }
                let mut any_unknown = false;
                for branch in branches {
                    let mut next = flat.clone();
                    next.push(branch);
                    match Self::check_conjunction_sat(&next) {
                        Some(true) => return Some(true),
                        Some(false) => {}
                        None => any_unknown = true,
                    }
                }
                return if any_unknown { None } else { Some(false) };
            }
        }

        let mut var_ids: BTreeMap<String, usize> = BTreeMap::new();
        let mut intervals: BTreeMap<usize, (Option<i128>, Option<i128>)> = BTreeMap::new();
        // Directed edge `(u, v, w)` encodes `dist[v] - dist[u] <= w`.
        // Node `0` represents the constant `ZERO` reference point.
        let mut edges: Vec<(usize, usize, i128)> = Vec::new();
        let mut bool_assigns: BTreeMap<String, bool> = BTreeMap::new();

        for atom in &flat {
            match atom {
                ConstraintExpr::True => {}
                ConstraintExpr::False => return Some(false),
                ConstraintExpr::BoolVar(name) => {
                    if let Some(&prev) = bool_assigns.get(name) {
                        if !prev {
                            return Some(false);
                        }
                    } else {
                        bool_assigns.insert(name.clone(), true);
                    }
                }
                ConstraintExpr::Not(inner) => match inner.as_ref() {
                    ConstraintExpr::True => return Some(false),
                    ConstraintExpr::False => {}
                    ConstraintExpr::BoolVar(name) => {
                        if let Some(&prev) = bool_assigns.get(name) {
                            if prev {
                                return Some(false);
                            }
                        } else {
                            bool_assigns.insert(name.clone(), false);
                        }
                    }
                    ConstraintExpr::Cmp { lhs, op, rhs } => {
                        if !Self::encode_cmp_into_qf_idl(
                            lhs,
                            op.negate(),
                            *rhs,
                            &mut var_ids,
                            &mut intervals,
                            &mut edges,
                        )? {
                            return Some(false);
                        }
                    }
                    _ => return None,
                },
                ConstraintExpr::Cmp { lhs, op, rhs } => {
                    if *op == CmpOp::Ne {
                        // `lhs != rhs` is `(lhs < rhs) || (lhs > rhs)`
                        let mut left_branch = flat.clone();
                        left_branch.retain(|x| x != atom);
                        left_branch.push(ConstraintExpr::Cmp {
                            lhs: lhs.clone(),
                            op: CmpOp::Lt,
                            rhs: *rhs,
                        });
                        let mut right_branch = flat.clone();
                        right_branch.retain(|x| x != atom);
                        right_branch.push(ConstraintExpr::Cmp {
                            lhs: lhs.clone(),
                            op: CmpOp::Gt,
                            rhs: *rhs,
                        });
                        let l_res = Self::check_conjunction_sat(&left_branch);
                        if l_res == Some(true) {
                            return Some(true);
                        }
                        let r_res = Self::check_conjunction_sat(&right_branch);
                        if r_res == Some(true) {
                            return Some(true);
                        }
                        return if l_res == Some(false) && r_res == Some(false) {
                            Some(false)
                        } else {
                            None
                        };
                    }
                    if !Self::encode_cmp_into_qf_idl(
                        lhs,
                        *op,
                        *rhs,
                        &mut var_ids,
                        &mut intervals,
                        &mut edges,
                    )? {
                        return Some(false);
                    }
                }
                ConstraintExpr::And(_) | ConstraintExpr::Or(_) | ConstraintExpr::Implies(_, _) => {
                    return None;
                }
            }
        }

        // Fast O(V) interval contradiction check.
        for (lo, hi) in intervals.values() {
            if let (Some(l), Some(h)) = (*lo, *hi)
                && l > h
            {
                return Some(false);
            }
        }

        // Bellman-Ford negative-cycle detection over difference graph.
        let num_nodes = var_ids.len().saturating_add(1);
        let mut dist = vec![0i128; num_nodes];
        for _ in 0..num_nodes.saturating_sub(1) {
            let mut changed = false;
            for &(u, v, w) in &edges {
                let cand = dist[u].saturating_add(w);
                if cand < dist[v] {
                    dist[v] = cand;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for &(u, v, w) in &edges {
            if dist[u].saturating_add(w) < dist[v] {
                return Some(false);
            }
        }

        Some(true)
    }

    fn flatten_conjunction(expr: &ConstraintExpr, out: &mut Vec<ConstraintExpr>) {
        match expr {
            ConstraintExpr::And(items) => {
                for item in items {
                    Self::flatten_conjunction(item, out);
                }
            }
            ConstraintExpr::Not(inner) => match inner.as_ref() {
                ConstraintExpr::Not(double_inner) => Self::flatten_conjunction(double_inner, out),
                ConstraintExpr::Or(items) => {
                    for item in items {
                        Self::flatten_conjunction(
                            &ConstraintExpr::Not(Box::new(item.clone())),
                            out,
                        );
                    }
                }
                ConstraintExpr::And(items) => {
                    let negated: Vec<ConstraintExpr> = items
                        .iter()
                        .map(|item| ConstraintExpr::Not(Box::new(item.clone())))
                        .collect();
                    out.push(ConstraintExpr::Or(negated));
                }
                _ => out.push(expr.clone()),
            },
            ConstraintExpr::Implies(ante, cons) => {
                out.push(ConstraintExpr::Or(vec![
                    ConstraintExpr::Not(ante.clone()),
                    (**cons).clone(),
                ]));
            }
            _ => out.push(expr.clone()),
        }
    }

    fn var_id(var_ids: &mut BTreeMap<String, usize>, name: &str) -> usize {
        if let Some(&id) = var_ids.get(name) {
            id
        } else {
            let next_id = var_ids.len().saturating_add(1);
            var_ids.insert(name.to_string(), next_id);
            next_id
        }
    }

    fn floor_div_pos(num: i128, den: i128) -> i128 {
        num.div_euclid(den)
    }

    fn ceil_div_pos(num: i128, den: i128) -> i128 {
        let q = num.div_euclid(den);
        let r = num.rem_euclid(den);
        if r == 0 { q } else { q.saturating_add(1) }
    }

    fn tighten_upper(
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        id: usize,
        hi: i128,
    ) {
        let entry = intervals.entry(id).or_insert((None, None));
        entry.1 = Some(match entry.1 {
            Some(cur) => cur.min(hi),
            None => hi,
        });
    }

    fn tighten_lower(
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        id: usize,
        lo: i128,
    ) {
        let entry = intervals.entry(id).or_insert((None, None));
        entry.0 = Some(match entry.0 {
            Some(cur) => cur.max(lo),
            None => lo,
        });
    }

    /// Encodes `lhs <= rhs_val` into `QF_IDL` edges & intervals.
    /// Returns `Some(true)` if encoded cleanly, `Some(false)` if immediately UNSAT,
    /// or `None` if outside `QF_IDL`.
    fn encode_le_into_qf_idl(
        lhs: &LinearExpr,
        rhs_val: i128,
        var_ids: &mut BTreeMap<String, usize>,
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        edges: &mut Vec<(usize, usize, i128)>,
    ) -> Option<bool> {
        let bound = rhs_val.saturating_sub(lhs.constant);
        match lhs.terms.len() {
            0 => Some(0 <= bound),
            1 => {
                let (var, &coeff) = lhs.terms.iter().next()?;
                let vid = Self::var_id(var_ids, var);
                if coeff > 0 {
                    let hi = Self::floor_div_pos(bound, coeff);
                    Self::tighten_upper(intervals, vid, hi);
                    edges.push((0, vid, hi));
                } else {
                    let pos_coeff = coeff.saturating_neg();
                    let lo = Self::ceil_div_pos(bound.saturating_neg(), pos_coeff);
                    Self::tighten_lower(intervals, vid, lo);
                    edges.push((vid, 0, lo.saturating_neg()));
                }
                Some(true)
            }
            2 => {
                let mut iter = lhs.terms.iter();
                let (v1, &c1) = iter.next()?;
                let (v2, &c2) = iter.next()?;
                // QF_IDL requires opposite equal-magnitude coefficients: `a*u - a*v <= bound`.
                if c1.saturating_add(c2) != 0 {
                    return None;
                }
                let (pos_var, neg_var, mag) = if c1 > 0 { (v1, v2, c1) } else { (v2, v1, c2) };
                let u = Self::var_id(var_ids, pos_var);
                let v = Self::var_id(var_ids, neg_var);
                let w = Self::floor_div_pos(bound, mag);
                // `pos_var - neg_var <= w` => edge `neg_var -> pos_var` with weight `w`.
                edges.push((v, u, w));
                Some(true)
            }
            _ => None,
        }
    }

    fn encode_cmp_into_qf_idl(
        lhs: &LinearExpr,
        op: CmpOp,
        rhs: i128,
        var_ids: &mut BTreeMap<String, usize>,
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        edges: &mut Vec<(usize, usize, i128)>,
    ) -> Option<bool> {
        let neg_lhs = LinearExpr {
            terms: lhs
                .terms
                .iter()
                .map(|(k, v)| (k.clone(), v.saturating_neg()))
                .collect(),
            constant: lhs.constant.saturating_neg(),
        };
        match op {
            CmpOp::Le => Self::encode_le_into_qf_idl(lhs, rhs, var_ids, intervals, edges),
            CmpOp::Lt => {
                Self::encode_le_into_qf_idl(lhs, rhs.saturating_sub(1), var_ids, intervals, edges)
            }
            CmpOp::Ge => Self::encode_le_into_qf_idl(
                &neg_lhs,
                rhs.saturating_neg(),
                var_ids,
                intervals,
                edges,
            ),
            CmpOp::Gt => Self::encode_le_into_qf_idl(
                &neg_lhs,
                rhs.saturating_neg().saturating_sub(1),
                var_ids,
                intervals,
                edges,
            ),
            CmpOp::Eq => {
                let ok1 = Self::encode_le_into_qf_idl(lhs, rhs, var_ids, intervals, edges)?;
                if !ok1 {
                    return Some(false);
                }
                Self::encode_le_into_qf_idl(
                    &neg_lhs,
                    rhs.saturating_neg(),
                    var_ids,
                    intervals,
                    edges,
                )
            }
            CmpOp::Ne => None,
        }
    }

    /// Attempts to discharge `obligation` against `assumptions` inside the fast
    /// Tier 1 `QF_IDL` + Interval Arithmetic fragment.
    pub fn try_discharge(
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
    ) -> Tier1Outcome {
        if obligation.is_nonlinear {
            return Tier1Outcome::EscalateToTier2 {
                reason: "nonlinear arithmetic outside QF_IDL fragment".to_string(),
            };
        }
        let Some(target_expr) = &obligation.parsed_constraint else {
            return Tier1Outcome::EscalateToTier2 {
                reason: "unparsed or symbolic expression outside QF_IDL".to_string(),
            };
        };

        let effective_target = match obligation.kind {
            ObligationKind::Never => ConstraintExpr::Not(Box::new(target_expr.clone())),
            ObligationKind::Always | ObligationKind::Keep | ObligationKind::Check => {
                target_expr.clone()
            }
        };

        let mut assumption_exprs: Vec<ConstraintExpr> = assumptions
            .iter()
            .map(InvariantClause::effective_expr)
            .collect();

        // Check `assumptions && !effective_target` for UNSAT (entailment).
        let mut neg_query = assumption_exprs.clone();
        neg_query.push(ConstraintExpr::Not(Box::new(effective_target.clone())));
        match Self::check_conjunction_sat(&neg_query) {
            Some(false) => Tier1Outcome::Discharged {
                witness: format!(
                    "tier1-qf-idl-interval-unsat({}:{})",
                    obligation.id, obligation.smt_logic
                ),
            },
            Some(true) => {
                // If this obligation introduces unconstrained interface variables (no direct contradiction),
                // check whether `assumptions && effective_target` is satisfiable.
                assumption_exprs.push(effective_target.clone());
                match Self::check_conjunction_sat(&assumption_exprs) {
                    Some(false) => Tier1Outcome::ConflictDetected {
                        reason: format!(
                            "obligation `{}` contradicts assumed state/contracts in QF_IDL",
                            obligation.id
                        ),
                    },
                    Some(true) => {
                        let target_vars = collect_constraint_vars(&effective_target);
                        let context_vars = collect_clauses_vars(assumptions);
                        let has_free_interface_var =
                            target_vars.iter().any(|v| !context_vars.contains(v));
                        if has_free_interface_var || obligation.kind == ObligationKind::Check {
                            return Tier1Outcome::Discharged {
                                witness: format!(
                                    "tier1-qf-idl-interval-consistent({})",
                                    obligation.id
                                ),
                            };
                        }
                        Tier1Outcome::EscalateToTier2 {
                            reason: "QF_IDL did not derive entailment; escalating to Tier 2 SMT portfolio".to_string(),
                        }
                    }
                    None => Tier1Outcome::EscalateToTier2 {
                        reason: "multi-variable linear or symbolic context requires Tier 2 SMT"
                            .to_string(),
                    },
                }
            }
            None => Tier1Outcome::EscalateToTier2 {
                reason: "constraint exceeds QF_IDL/interval fragment; escalating to Tier 2 SMT"
                    .to_string(),
            },
        }
    }
}
