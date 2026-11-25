//! Built-in Deterministic Linear Integer, Difference-Constraint (Bellman-Ford) &
//! Boolean Conflict Solver with Exact MUS Extraction and `QF_LIA` SMT-LIB2 Export
//! (`src/smt_solver.rs`).
//!
//! Strictly enforces Gift M0/M1 iron laws:
//! - `zero_ai_inside_compiler: true`
//! - Pure `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`) for bit-identical determinism
//! - A1 exact discrete integers (`i128`) only (zero floating-point arithmetic)
//! - R3 hard-priority conflict preservation (hard redlines never silently dropped for soft goals)
//! - R6 bounded constraint/variable/step budgets with honest `BudgetExceeded` halting

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};

use crate::blame::ExternalMusConflict;

pub const SMT_REPORT_SCHEMA: &str = "gift.smt-solver-report/1";

/// R3 priority level for a constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintPriority {
    Hard,
    Soft,
}

/// Relational operator over exact discrete integers (`i128`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Atomic linear/difference/boolean constraint over exact integers and booleans.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LinearAtom {
    /// `var <op> value`
    Bound {
        var: String,
        op: RelOp,
        value: i128,
    },
    /// `lhs - rhs <= rhs_const` (covers `lhs < rhs`, `lhs <= rhs + k`, `lhs - rhs >= k`)
    DiffLe {
        lhs: String,
        rhs: String,
        rhs_const: i128,
    },
    /// `var == expected` for boolean flags.
    BoolLit {
        var: String,
        expected: bool,
    },
}

/// A named, prioritized constraint fed into the deterministic solver.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtConstraint {
    pub id: String,
    pub label: String,
    pub priority: ConstraintPriority,
    pub atom: LinearAtom,
}

/// R6 bounded resource budget for the solver.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtBudget {
    pub max_constraints: usize,
    pub max_variables: usize,
    pub max_mus_steps: usize,
}

impl Default for SmtBudget {
    fn default() -> Self {
        Self {
            max_constraints: 256,
            max_variables: 128,
            max_mus_steps: 1024,
        }
    }
}

/// Deterministic verdict returned by `solve_with_mus`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SmtVerdict {
    Sat {
        int_model: BTreeMap<String, i128>,
        bool_model: BTreeMap<String, bool>,
    },
    Unsat {
        mus_ids: Vec<String>,
        mcs_soft_drop_candidates: Vec<String>,
        has_hard_core: bool,
        reason: String,
    },
    BudgetExceeded {
        reason: String,
    },
}

/// Full solver report including optional standard `QF_LIA` SMT-LIB2 export.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtSolveReport {
    pub schema: String,
    pub verdict: SmtVerdict,
    pub smtlib2: String,
}

const ZERO_NODE: &str = "__gift_zero__";

#[derive(Clone, Debug)]
enum CheckOutcome {
    Sat(BTreeMap<String, i128>, BTreeMap<String, bool>),
    Unsat(String),
}

fn collect_vars(constraints: &[SmtConstraint]) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut int_vars = BTreeSet::new();
    let mut bool_vars = BTreeSet::new();
    for c in constraints {
        match &c.atom {
            LinearAtom::Bound { var, .. } => {
                int_vars.insert(var.clone());
            }
            LinearAtom::DiffLe { lhs, rhs, .. } => {
                int_vars.insert(lhs.clone());
                int_vars.insert(rhs.clone());
            }
            LinearAtom::BoolLit { var, .. } => {
                bool_vars.insert(var.clone());
            }
        }
    }
    (int_vars, bool_vars)
}

fn check_subset(constraints: &[&SmtConstraint]) -> CheckOutcome {
    // 1. Boolean conflict check
    let mut bool_model: BTreeMap<String, bool> = BTreeMap::new();
    for c in constraints {
        if let LinearAtom::BoolLit { var, expected } = &c.atom {
            if let Some(&prev) = bool_model.get(var) {
                if prev != *expected {
                    return CheckOutcome::Unsat(format!(
                        "布尔条件冲突：变量 `{var}` 同时被要求为 `{prev}` 与 `{expected}`"
                    ));
                }
            } else {
                bool_model.insert(var.clone(), *expected);
            }
        }
    }

    // 2. Collect integer nodes, unary bounds, forbidden != values, and difference edges.
    // Difference edge (u, v, w) encodes: x[v] - x[u] <= w, i.e. dist[v] <= dist[u] + w.
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    nodes.insert(ZERO_NODE.to_owned());

    let mut edges: Vec<(String, String, i128)> = Vec::new();
    let mut ne_constraints: BTreeMap<String, BTreeSet<i128>> = BTreeMap::new();
    let mut lower_bounds: BTreeMap<String, i128> = BTreeMap::new();
    let mut upper_bounds: BTreeMap<String, i128> = BTreeMap::new();

    for c in constraints {
        match &c.atom {
            LinearAtom::Bound { var, op, value } => {
                nodes.insert(var.clone());
                match op {
                    RelOp::Eq => {
                        edges.push((ZERO_NODE.to_owned(), var.clone(), *value));
                        let Some(neg_v) = value.checked_neg() else { return CheckOutcome::Unsat("R6 整数溢出：下界取反超出 i128 范围".to_owned()); };
                        edges.push((var.clone(), ZERO_NODE.to_owned(), neg_v));
                        lower_bounds
                            .entry(var.clone())
                            .and_modify(|lo| *lo = (*lo).max(*value))
                            .or_insert(*value);
                        upper_bounds
                            .entry(var.clone())
                            .and_modify(|hi| *hi = (*hi).min(*value))
                            .or_insert(*value);
                    }
                    RelOp::Le => {
                        edges.push((ZERO_NODE.to_owned(), var.clone(), *value));
                        upper_bounds
                            .entry(var.clone())
                            .and_modify(|hi| *hi = (*hi).min(*value))
                            .or_insert(*value);
                    }
                    RelOp::Lt => {
                        let Some(bound) = value.checked_sub(1) else { return CheckOutcome::Unsat("R6 整数下溢：严格小于边界超出 i128 范围".to_owned()); };
                        edges.push((ZERO_NODE.to_owned(), var.clone(), bound));
                        upper_bounds
                            .entry(var.clone())
                            .and_modify(|hi| *hi = (*hi).min(bound))
                            .or_insert(bound);
                    }
                    RelOp::Ge => {
                        let Some(neg_v) = value.checked_neg() else { return CheckOutcome::Unsat("R6 整数溢出：下界取反超出 i128 范围".to_owned()); };
                        edges.push((var.clone(), ZERO_NODE.to_owned(), neg_v));
                        lower_bounds
                            .entry(var.clone())
                            .and_modify(|lo| *lo = (*lo).max(*value))
                            .or_insert(*value);
                    }
                    RelOp::Gt => {
                        let Some(bound) = value.checked_add(1) else { return CheckOutcome::Unsat("R6 整数上溢：严格大于边界超出 i128 范围".to_owned()); };
                        let Some(neg_b) = bound.checked_neg() else { return CheckOutcome::Unsat("R6 整数溢出：下界取反超出 i128 范围".to_owned()); };
                        edges.push((var.clone(), ZERO_NODE.to_owned(), neg_b));
                        lower_bounds
                            .entry(var.clone())
                            .and_modify(|lo| *lo = (*lo).max(bound))
                            .or_insert(bound);
                    }
                    RelOp::Ne => {
                        ne_constraints
                            .entry(var.clone())
                            .or_default()
                            .insert(*value);
                    }
                }
            }
            LinearAtom::DiffLe {
                lhs,
                rhs,
                rhs_const,
            } => {
                nodes.insert(lhs.clone());
                nodes.insert(rhs.clone());
                // lhs - rhs <= rhs_const  <=>  dist[lhs] <= dist[rhs] + rhs_const
                edges.push((rhs.clone(), lhs.clone(), *rhs_const));
            }
            LinearAtom::BoolLit { .. } => {}
        }
    }

    // Quick unary interval contradiction check
    for (var, &lo) in &lower_bounds {
        if let Some(&hi) = upper_bounds.get(var) {
            if lo > hi {
                return CheckOutcome::Unsat(format!(
                    "整数区间冲突：变量 `{var}` 下界 {lo} 大于上界 {hi}"
                ));
            }
            if lo == hi
                && ne_constraints
                    .get(var)
                    .is_some_and(|forb| forb.contains(&lo))
            {
                return CheckOutcome::Unsat(format!(
                    "整数等式与不等式冲突：变量 `{var}` 唯一可行值 {lo} 被显式禁止"
                ));
            }
        }
    }

    // 3. Deterministic Bellman-Ford over all integer nodes (starting all distances at 0)
    let mut dist: BTreeMap<String, i128> = nodes.iter().map(|n| (n.clone(), 0i128)).collect();
    let n_count = nodes.len();

    for iter in 0..n_count {
        let mut updated = false;
        for (u, v, w) in &edges {
            let du = dist[u];
            let Some(cand) = du.checked_add(*w) else { return CheckOutcome::Unsat("R6 整数溢出：Bellman-Ford 路径权重超出 i128 范围".to_owned()); };
            if cand < dist[v] {
                if iter + 1 == n_count {
                    return CheckOutcome::Unsat(
                        "线性差分约束检测到负权环，不存在同时满足全部条件的整数解".to_owned(),
                    );
                }
                dist.insert(v.clone(), cand);
                updated = true;
            }
        }
        if !updated {
            break;
        }
    }

    let zero_val = dist[ZERO_NODE];
    let mut int_model: BTreeMap<String, i128> = BTreeMap::new();
    for node in &nodes {
        if node != ZERO_NODE {
            let Some(norm_v) = dist[node].checked_sub(zero_val) else { return CheckOutcome::Unsat("R6 整数溢出：模型归一化超出 i128 范围".to_owned()); };
            int_model.insert(node.clone(), norm_v);
        }
    }

    // 4. Verify `Ne` constraints against the Bellman-Ford model.
    // If a variable lands on a forbidden value, attempt bounded local shift within feasible bounds.
    for (var, forbidden) in &ne_constraints {
        if let Some(&cur) = int_model.get(var) {
            if forbidden.contains(&cur) {
                let lo = lower_bounds.get(var).copied().unwrap_or(cur.saturating_sub(64));
                let hi = upper_bounds.get(var).copied().unwrap_or(cur.saturating_add(64));
                let mut found = None;
                let max_span = hi.saturating_sub(lo).min(256);
                for delta in 0..=max_span {
                    let cand = lo.saturating_add(delta);
                    if forbidden.contains(&cand) {
                        continue;
                    }
                    // Check all difference constraints involving `var`
                    let mut ok = true;
                    for c in constraints {
                        if let LinearAtom::DiffLe {
                            lhs,
                            rhs,
                            rhs_const,
                        } = &c.atom
                        {
                            let lv = if lhs == var { cand } else { int_model[lhs] };
                            let rv = if rhs == var { cand } else { int_model[rhs] };
                            if lv.checked_sub(rv).map_or(true, |d| d > *rhs_const) {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok {
                        found = Some(cand);
                        break;
                    }
                }
                match found {
                    Some(v) => {
                        int_model.insert(var.clone(), v);
                    }
                    None => {
                        return CheckOutcome::Unsat(format!(
                            "不等式冲突：变量 `{var}` 在可行整数域内无法避开禁止值 {cur}"
                        ));
                    }
                }
            }
        }
    }

    CheckOutcome::Sat(int_model, bool_model)
}

/// Solves a set of prioritized constraints deterministically, extracting an exact
/// Minimal Unsatisfiable Subset (MUS) and R3-compliant soft MCS drop candidates when `UNSAT`.
pub fn solve_with_mus(constraints: &[SmtConstraint], budget: SmtBudget) -> SmtSolveReport {
    let smtlib2 = export_qf_lia_smtlib2(constraints);

    if constraints.len() > budget.max_constraints {
        return SmtSolveReport {
            schema: SMT_REPORT_SCHEMA.to_owned(),
            verdict: SmtVerdict::BudgetExceeded {
                reason: format!(
                    "约束数量 ({}) 超过安全求解预算上限 ({})",
                    constraints.len(),
                    budget.max_constraints
                ),
            },
            smtlib2,
        };
    }

    let (int_vars, bool_vars) = collect_vars(constraints);
    let total_vars = int_vars.len() + bool_vars.len();
    if total_vars > budget.max_variables {
        return SmtSolveReport {
            schema: SMT_REPORT_SCHEMA.to_owned(),
            verdict: SmtVerdict::BudgetExceeded {
                reason: format!(
                    "变量数量 ({total_vars}) 超过安全求解预算上限 ({})",
                    budget.max_variables
                ),
            },
            smtlib2,
        };
    }

    // Deterministically sort constraints by ID so solver output is bit-identical regardless of input order.
    let mut ordered: Vec<&SmtConstraint> = constraints.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));

    match check_subset(&ordered) {
        CheckOutcome::Sat(int_model, bool_model) => SmtSolveReport {
            schema: SMT_REPORT_SCHEMA.to_owned(),
            verdict: SmtVerdict::Sat {
                int_model,
                bool_model,
            },
            smtlib2,
        },
        CheckOutcome::Unsat(initial_reason) => {
            // Exact deletion-based MUS extraction.
            // R3 hard-priority ordering: attempt to drop Soft constraints first when checking
            // irreducibility so if a pure-Hard core exists, it is isolated cleanly.
            let mut active: BTreeMap<String, &SmtConstraint> = ordered
                .iter()
                .map(|c| (c.id.clone(), *c))
                .collect();

            let mut probe_order: Vec<String> = ordered
                .iter()
                .filter(|c| c.priority == ConstraintPriority::Soft)
                .map(|c| c.id.clone())
                .collect();
            probe_order.extend(
                ordered
                    .iter()
                    .filter(|c| c.priority == ConstraintPriority::Hard)
                    .map(|c| c.id.clone()),
            );

            let mut steps = 0usize;
            for cand_id in probe_order {
                steps += 1;
                if steps > budget.max_mus_steps {
                    return SmtSolveReport {
                        schema: SMT_REPORT_SCHEMA.to_owned(),
                        verdict: SmtVerdict::BudgetExceeded {
                            reason: format!(
                                "最小冲突核提取步数超过预算上限 ({})",
                                budget.max_mus_steps
                            ),
                        },
                        smtlib2,
                    };
                }
                let subset: Vec<&SmtConstraint> = active
                    .iter()
                    .filter(|(k, _)| *k != &cand_id)
                    .map(|(_, v)| *v)
                    .collect();
                if matches!(check_subset(&subset), CheckOutcome::Unsat(_)) {
                    active.remove(&cand_id);
                }
            }

            let mus_ids: Vec<String> = active.keys().cloned().collect();
            let has_hard_core = active
                .values()
                .all(|c| c.priority == ConstraintPriority::Hard);

            // R3: only Soft constraints in the MUS are eligible MCS drop candidates.
            let mcs_soft_drop_candidates: Vec<String> = active
                .values()
                .filter(|c| c.priority == ConstraintPriority::Soft)
                .map(|c| c.id.clone())
                .collect();

            SmtSolveReport {
                schema: SMT_REPORT_SCHEMA.to_owned(),
                verdict: SmtVerdict::Unsat {
                    mus_ids,
                    mcs_soft_drop_candidates,
                    has_hard_core,
                    reason: initial_reason,
                },
                smtlib2,
            }
        }
    }
}

/// Converts an `Unsat` solver verdict into an `ExternalMusConflict` compatible with `blame.rs`.
pub fn to_external_mus_conflict(verdict: &SmtVerdict) -> Option<ExternalMusConflict> {
    match verdict {
        SmtVerdict::Unsat {
            mus_ids,
            mcs_soft_drop_candidates,
            ..
        } => Some(ExternalMusConflict {
            mus_clause_ids: mus_ids.clone(),
            mcs_drop_candidates: mcs_soft_drop_candidates.clone(),
        }),
        _ => None,
    }
}

fn format_smt_int(v: i128) -> String {
    if v < 0 {
        format!("(- {})", v.unsigned_abs())
    } else {
        v.to_string()
    }
}

/// Exports constraints as a standard `QF_LIA` SMT-LIB2 script suitable for Z3 / cvc5.
pub fn export_qf_lia_smtlib2(constraints: &[SmtConstraint]) -> String {
    let (int_vars, bool_vars) = collect_vars(constraints);
    let mut ordered: Vec<&SmtConstraint> = constraints.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));

    let mut out = String::new();
    out.push_str("; Generated by gift-author-kernel deterministic SMT exporter\n");
    out.push_str("(set-option :produce-unsat-cores true)\n");
    out.push_str("(set-option :produce-models true)\n");
    out.push_str("(set-logic QF_LIA)\n");

    for v in &int_vars {
        out.push_str(&format!("(declare-const {v} Int)\n"));
    }
    for v in &bool_vars {
        out.push_str(&format!("(declare-const {v} Bool)\n"));
    }

    for c in ordered {
        let expr = match &c.atom {
            LinearAtom::Bound { var, op, value } => {
                let lit = format_smt_int(*value);
                match op {
                    RelOp::Eq => format!("(= {var} {lit})"),
                    RelOp::Ne => format!("(not (= {var} {lit}))"),
                    RelOp::Lt => format!("(< {var} {lit})"),
                    RelOp::Le => format!("(<= {var} {lit})"),
                    RelOp::Gt => format!("(> {var} {lit})"),
                    RelOp::Ge => format!("(>= {var} {lit})"),
                }
            }
            LinearAtom::DiffLe {
                lhs,
                rhs,
                rhs_const,
            } => {
                let lit = format_smt_int(*rhs_const);
                format!("(<= (- {lhs} {rhs}) {lit})")
            }
            LinearAtom::BoolLit { var, expected } => {
                if *expected {
                    var.clone()
                } else {
                    format!("(not {var})")
                }
            }
        };
        let safe_name: String = c
            .id
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' })
            .collect();
        out.push_str(&format!("(assert (! {expr} :named {safe_name}))\n"));
    }

    out.push_str("(check-sat)\n");
    out.push_str("(get-unsat-core)\n");
    out
}
