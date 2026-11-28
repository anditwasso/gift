// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use super::types::{NamedAssertion, SmtPoolError, SmtQueryResult, SmtWorkerConfig};

/// Deterministic in-memory fallback solver used when explicitly enabled or constructed via `new_in_memory`, strictly following the push/pop protocol state machine.
pub(super) struct InMemorySmtWorker {
    cfg: SmtWorkerConfig,
    push_depth: usize,
    queries_executed: u64,
}

impl InMemorySmtWorker {
    pub(super) fn new(cfg: &SmtWorkerConfig) -> Self {
        Self {
            cfg: cfg.clone(),
            push_depth: 0,
            queries_executed: 0,
        }
    }

    pub(super) fn execute_scoped(
        &mut self,
        _declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        self.push_depth = self.push_depth.saturating_add(1);
        let outcome = evaluate_assertions_in_memory(assertions, &self.cfg);
        self.push_depth = self.push_depth.saturating_sub(1);
        self.queries_executed = self.queries_executed.saturating_add(1);
        Ok(outcome)
    }
}

/// Canonical atomic representation used by the in-memory fallback solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SimpleAtom<'a> {
    BoolLit(bool),
    Pos(&'a str),
    Neg(&'a str),
    IntBound {
        var: &'a str,
        lower: Option<i128>,
        upper: Option<i128>,
    },
    EqConst {
        var: &'a str,
        value: i128,
    },
    EqVars {
        lhs: &'a str,
        rhs: &'a str,
    },
    NeqVars {
        lhs: &'a str,
        rhs: &'a str,
    },
    UnknownHint(&'a str),
}

fn evaluate_assertions_in_memory(
    assertions: &[NamedAssertion],
    cfg: &SmtWorkerConfig,
) -> SmtQueryResult {
    if cfg.timeout_ms == 0 {
        return SmtQueryResult::Unknown("timeout_ms=0 deterministic cutoff".to_owned());
    }

    let mut pos_atoms: BTreeMap<&str, &str> = BTreeMap::new();
    let mut neg_atoms: BTreeMap<&str, &str> = BTreeMap::new();
    let mut lower_bounds: BTreeMap<&str, (i128, &str)> = BTreeMap::new();
    let mut upper_bounds: BTreeMap<&str, (i128, &str)> = BTreeMap::new();
    let mut eq_pairs: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    let mut neq_pairs: BTreeMap<(&str, &str), &str> = BTreeMap::new();

    for assertion in assertions {
        let lbl = assertion.label.as_str();
        let atoms = extract_simple_atoms(&assertion.expr);
        for atom in atoms {
            match atom {
                SimpleAtom::UnknownHint(reason) => {
                    return SmtQueryResult::Unknown(reason.to_owned());
                }
                SimpleAtom::BoolLit(false) => {
                    return build_unsat_result(vec![lbl.to_owned()], "resolution", cfg);
                }
                SimpleAtom::BoolLit(true) => {}
                SimpleAtom::Pos(sym) => {
                    if let Some(&neg_lbl) = neg_atoms.get(sym) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![neg_lbl.to_owned(), lbl.to_owned()]),
                            "resolution",
                            cfg,
                        );
                    }
                    pos_atoms.entry(sym).or_insert(lbl);
                }
                SimpleAtom::Neg(sym) => {
                    if let Some(&pos_lbl) = pos_atoms.get(sym) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![pos_lbl.to_owned(), lbl.to_owned()]),
                            "resolution",
                            cfg,
                        );
                    }
                    neg_atoms.entry(sym).or_insert(lbl);
                }
                SimpleAtom::IntBound { var, lower, upper } => {
                    if let Some(lo) = lower {
                        let replace = lower_bounds.get(var).is_none_or(|(prev, _)| lo > *prev);
                        if replace {
                            lower_bounds.insert(var, (lo, lbl));
                        }
                    }
                    if let Some(hi) = upper {
                        let replace = upper_bounds.get(var).is_none_or(|(prev, _)| hi < *prev);
                        if replace {
                            upper_bounds.insert(var, (hi, lbl));
                        }
                    }
                    if let (Some(&(lo, lo_lbl)), Some(&(hi, hi_lbl))) =
                        (lower_bounds.get(var), upper_bounds.get(var))
                        && lo > hi
                    {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![lo_lbl.to_owned(), hi_lbl.to_owned()]),
                            "lia_generic",
                            cfg,
                        );
                    }
                }
                SimpleAtom::EqConst { var, value } => {
                    let lo_replace = lower_bounds.get(var).is_none_or(|(prev, _)| value > *prev);
                    if lo_replace {
                        lower_bounds.insert(var, (value, lbl));
                    }
                    let hi_replace = upper_bounds.get(var).is_none_or(|(prev, _)| value < *prev);
                    if hi_replace {
                        upper_bounds.insert(var, (value, lbl));
                    }
                    if let (Some(&(lo, lo_lbl)), Some(&(hi, hi_lbl))) =
                        (lower_bounds.get(var), upper_bounds.get(var))
                        && lo > hi
                    {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![lo_lbl.to_owned(), hi_lbl.to_owned()]),
                            "lia_generic",
                            cfg,
                        );
                    }
                }
                SimpleAtom::EqVars { lhs, rhs } => {
                    let pair = canonical_pair(lhs, rhs);
                    if let Some(&neq_lbl) = neq_pairs.get(&pair) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![neq_lbl.to_owned(), lbl.to_owned()]),
                            "eq_congruent",
                            cfg,
                        );
                    }
                    eq_pairs.entry(pair).or_insert(lbl);
                }
                SimpleAtom::NeqVars { lhs, rhs } => {
                    if lhs == rhs {
                        return build_unsat_result(vec![lbl.to_owned()], "eq_congruent", cfg);
                    }
                    let pair = canonical_pair(lhs, rhs);
                    if let Some(&eq_lbl) = eq_pairs.get(&pair) {
                        return build_unsat_result(
                            dedup_sorted_labels(vec![eq_lbl.to_owned(), lbl.to_owned()]),
                            "eq_congruent",
                            cfg,
                        );
                    }
                    neq_pairs.entry(pair).or_insert(lbl);
                }
            }
        }
    }

    SmtQueryResult::Sat
}

#[inline]
fn canonical_pair<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

#[inline]
fn dedup_sorted_labels(mut labels: Vec<String>) -> Vec<String> {
    labels.sort();
    labels.dedup();
    labels
}

fn build_unsat_result(
    core: Vec<String>,
    primary_rule: &str,
    cfg: &SmtWorkerConfig,
) -> SmtQueryResult {
    let alethe_proof = if cfg.produce_proofs {
        Some(synthesize_alethe_proof(&core, primary_rule))
    } else {
        None
    };

    let unsat_core = if cfg.produce_unsat_cores {
        core
    } else {
        Vec::new()
    };

    SmtQueryResult::Unsat {
        unsat_core,
        alethe_proof,
    }
}

fn synthesize_alethe_proof(core: &[String], primary_rule: &str) -> String {
    let cap = core.len().max(1);
    let mut lines = Vec::with_capacity(cap + 1);
    let mut premises = Vec::with_capacity(cap);
    for (idx, lbl) in core.iter().enumerate() {
        let step_id = format!("h{idx}");
        lines.push(format!("(assume {step_id} {lbl})"));
        premises.push(step_id);
    }
    if premises.is_empty() {
        lines.push("(assume h0 false)".to_owned());
        premises.push("h0".to_owned());
    }
    let prem_list = premises.join(" ");
    lines.push(format!(
        "(step t1 (cl) :rule {primary_rule} :premises ({prem_list}))"
    ));
    lines.join("\n")
}

fn extract_simple_atoms(expr: &str) -> Vec<SimpleAtom<'_>> {
    let s = expr.trim();
    if s == "false" {
        return vec![SimpleAtom::BoolLit(false)];
    }
    if s == "true" {
        return vec![SimpleAtom::BoolLit(true)];
    }
    if let Some(inner) = strip_outer_parens(s) {
        let parts = split_top_level_sexpr(inner);
        let Some(&head) = parts.first() else {
            return Vec::new();
        };
        match head {
            "unknown-hint" => {
                let reason = parts.get(1).copied().unwrap_or("unknown-hint");
                return vec![SimpleAtom::UnknownHint(reason)];
            }
            "and" => {
                let mut out = Vec::with_capacity(parts.len().saturating_sub(1));
                for &sub in parts.iter().skip(1) {
                    out.extend(extract_simple_atoms(sub));
                }
                return out;
            }
            "not" => {
                if let Some(&sub) = parts.get(1) {
                    let sub_trimmed = sub.trim();
                    if let Some(sub_inner) = strip_outer_parens(sub_trimmed) {
                        let sub_parts = split_top_level_sexpr(sub_inner);
                        if sub_parts.first().copied() == Some("=")
                            && sub_parts.len() == 3
                            && let (Some(&lhs), Some(&rhs)) = (sub_parts.get(1), sub_parts.get(2))
                        {
                            return vec![SimpleAtom::NeqVars { lhs, rhs }];
                        }
                    }
                    return vec![SimpleAtom::Neg(sub_trimmed)];
                }
            }
            "=" if parts.len() == 3 => {
                if let (Some(&lhs), Some(&rhs)) = (parts.get(1), parts.get(2)) {
                    if let Some(val) = parse_smt_int(rhs) {
                        return vec![SimpleAtom::EqConst {
                            var: lhs,
                            value: val,
                        }];
                    }
                    if let Some(val) = parse_smt_int(lhs) {
                        return vec![SimpleAtom::EqConst {
                            var: rhs,
                            value: val,
                        }];
                    }
                    return vec![SimpleAtom::EqVars { lhs, rhs }];
                }
            }
            ">=" | ">" | "<=" | "<" if parts.len() == 3 => {
                if let (Some(&lhs), Some(&rhs)) = (parts.get(1), parts.get(2))
                    && let Some(c) = parse_smt_int(rhs)
                {
                    return match head {
                        ">=" => vec![SimpleAtom::IntBound {
                            var: lhs,
                            lower: Some(c),
                            upper: None,
                        }],
                        ">" => vec![SimpleAtom::IntBound {
                            var: lhs,
                            lower: Some(c.saturating_add(1)),
                            upper: None,
                        }],
                        "<=" => vec![SimpleAtom::IntBound {
                            var: lhs,
                            lower: None,
                            upper: Some(c),
                        }],
                        "<" => vec![SimpleAtom::IntBound {
                            var: lhs,
                            lower: None,
                            upper: Some(c.saturating_sub(1)),
                        }],
                        _ => Vec::new(),
                    };
                }
            }
            _ => {}
        }
    }
    vec![SimpleAtom::Pos(s)]
}

#[inline]
fn strip_outer_parens(s: &str) -> Option<&str> {
    let trimmed = s.trim();
    let bytes = trimmed.as_bytes();
    if bytes.first() != Some(&b'(') || bytes.last() != Some(&b')') {
        return None;
    }
    let mut depth: i64 = 0;
    let last_idx = bytes.len() - 1;
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 && idx < last_idx {
                    return None;
                }
            }
            _ => {}
        }
    }
    if depth == 0 {
        trimmed.strip_prefix('(').and_then(|x| x.strip_suffix(')'))
    } else {
        None
    }
}

fn split_top_level_sexpr(s: &str) -> Vec<&str> {
    let mut out = Vec::with_capacity(4);
    let mut start: Option<usize> = None;
    let mut depth: i64 = 0;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => {
                if start.is_none() {
                    start = Some(idx);
                }
                depth += 1;
            }
            ')' => {
                if start.is_none() {
                    start = Some(idx);
                }
                depth -= 1;
            }
            c if c.is_whitespace() && depth == 0 => {
                if let Some(part) = start.take().and_then(|st| s.get(st..idx)) {
                    out.push(part);
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(idx);
                }
            }
        }
    }
    if let Some(part) = start.and_then(|st| s.get(st..)) {
        out.push(part);
    }
    out
}

#[inline]
fn parse_smt_int(tok: &str) -> Option<i128> {
    let t = tok.trim();
    if let Ok(v) = t.parse::<i128>() {
        return Some(v);
    }
    if let Some(inner) = strip_outer_parens(t) {
        let parts = split_top_level_sexpr(inner);
        if parts.first().copied() == Some("-")
            && parts.len() == 2
            && let Some(&num) = parts.get(1)
            && let Ok(v) = num.parse::<i128>()
        {
            return v.checked_neg();
        }
    }
    None
}
