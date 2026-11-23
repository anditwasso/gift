//! 5-Gate Adjudicated Orthogonal Projection & Standard L0 Domain Sugar Profiles for:
//! 1. 4D Bitemporal Fact & Norm Ledger (`FourDTimeCut`, `BitemporalFactLedger`)
//!    -> Projection of Primitive 1 (discrete exact-int invariants) + Primitive 3 (Belnap-Dunn `BOTH`)
//!       + Primitive 4 (monotonic generation, tombstones, pos/neg read invalidation) + Primitive 5 (R6 budget).
//! 2. Stratified Chisholm Contrary-To-Duty (CTD) Deontic Engine (`ChisholmDeonticEngine`)
//!    -> Projection of Primitive 1 (hard redlines) + Primitive 2 (stratified branch transitions)
//!       + Primitive 3 (R1 non-collapse, R3 lexicographic hard-first dominance, MUS/MCS)
//!       + Primitive 5 (`UnresolvedHole` honest halting + R6 budget).
//!
//! Strictly obeys all iron laws:
//! - Zero new M0/M1 kernel primitives (Felleisen-eliminable -> isolated as L0 SugarProfiles + pure Rust verifiers).
//! - Pure deterministic Rust (`BTreeMap`/`BTreeSet` only; zero `HashMap`/`HashSet`; zero floats per Axiom A1).
//! - `zero_ai_inside_compiler: true`, Rust-Only M1+.

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use crate::sugar_profile::{SugarProfile, SugarTemplate};

// ============================================================================
// Shared M0 Primitive 3 & Primitive 5 Carriers (Pure Deterministic Rust)
// ============================================================================

/// Belnap-Dunn 4-valued bilattice evidence carrier (Rule R1: `Both` never collapses).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EvidenceBit {
    Neither,
    Support,
    Refute,
    Both,
}

impl EvidenceBit {
    pub const fn label(self) -> &'static str {
        match self {
            EvidenceBit::Neither => "NEITHER",
            EvidenceBit::Support => "SUPPORT",
            EvidenceBit::Refute => "REFUTE",
            EvidenceBit::Both => "BOTH",
        }
    }
}

/// Discrete finite-domain value carrier (Axiom A1: exact integers, booleans, text — zero floats).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum FactValue {
    Int(i64),
    Bool(bool),
    Text(String),
}

/// Closed 5-way M0 Verdict carrier (Primitive 5 + Rule R6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum DeonticVerdict {
    Support {
        witness: BTreeMap<String, String>,
        dep_closure: Vec<String>,
    },
    Refute {
        counterexample: BTreeMap<String, String>,
        dep_closure: Vec<String>,
    },
    Conflict {
        kind: String,
        mus: Vec<String>,
        mcs: Vec<String>,
        relaxable: Vec<String>,
        halt_tag: String,
    },
    UnresolvedHole {
        kind: String,
        missing_ref: String,
        details: String,
        halt_tag: String,
    },
    ResourceLimit {
        budget: usize,
        steps_used: usize,
        reason: String,
        halt_tag: String,
    },
}

// ============================================================================
// Part 1: 4D Bitemporal Fact & Norm Ledger (Primitive 1 + 3 + 4 + 5 Projection)
// ============================================================================

/// 4D Bitemporal evaluation cut: `(fact_time, obs_time, norm_time, judge_time)`.
/// Enforces exact-integer discrete time (A1) and causal validity `judge_time >= obs_time`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FourDTimeCut {
    pub fact_time: i64,
    pub obs_time: i64,
    pub norm_time: i64,
    pub judge_time: i64,
}

impl FourDTimeCut {
    pub fn new(fact_time: i64, obs_time: i64, norm_time: i64, judge_time: i64) -> Result<Self, String> {
        if judge_time < obs_time {
            return Err(format!(
                "Causal violation: judge_time ({judge_time}) < obs_time ({obs_time})"
            ));
        }
        Ok(Self {
            fact_time,
            obs_time,
            norm_time,
            judge_time,
        })
    }
}

/// Append-only immutable bitemporal fact or tombstone entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitemporalFactEntry {
    pub fact_id: String,
    pub value: Option<FactValue>,
    pub valid_from: i64,
    pub valid_to: Option<i64>,
    pub recorded_at: i64,
    pub generation: i64,
    pub tombstone: bool,
    pub seq: u64,
}

impl BitemporalFactEntry {
    pub fn covers_fact_time(&self, t_fact: i64) -> bool {
        self.valid_from <= t_fact && self.valid_to.map_or(true, |vt| t_fact < vt)
    }
}

/// Pure deterministic finite-domain normative predicate (zero opaque closures, 100% auditable).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum NormPredicate {
    IntGe(i64),
    IntLe(i64),
    IntEq(i64),
    IntBetween { min_inclusive: i64, max_inclusive: i64 },
    BoolEq(bool),
    TextEq(String),
}

impl NormPredicate {
    pub fn evaluate(&self, value: &FactValue) -> bool {
        match (self, value) {
            (NormPredicate::IntGe(k), FactValue::Int(v)) => *v >= *k,
            (NormPredicate::IntLe(k), FactValue::Int(v)) => *v <= *k,
            (NormPredicate::IntEq(k), FactValue::Int(v)) => *v == *k,
            (NormPredicate::IntBetween { min_inclusive, max_inclusive }, FactValue::Int(v)) => {
                *v >= *min_inclusive && *v <= *max_inclusive
            }
            (NormPredicate::BoolEq(b), FactValue::Bool(v)) => *v == *b,
            (NormPredicate::TextEq(s), FactValue::Text(v)) => v == s,
            _ => false,
        }
    }
}

/// Immutable versioned normative rule with explicit effective window & recording time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormRuleVersion {
    pub norm_id: String,
    pub version: i64,
    pub effective_from: i64,
    pub effective_to: Option<i64>,
    pub recorded_at: i64,
    pub predicate: NormPredicate,
    pub hard: bool,
    pub description: String,
}

impl NormRuleVersion {
    pub fn active_at(&self, t_norm: i64, t_obs: i64) -> bool {
        self.recorded_at <= t_obs
            && self.effective_from <= t_norm
            && self.effective_to.map_or(true, |et| t_norm < et)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FactStatus {
    Absent,
    Active,
    Tombstoned,
    Conflict,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NormTemporalStatus {
    NoNormRequested,
    FactConflict,
    IndeterminateNoActiveFact,
    IndeterminateNoNorm,
    RetroactiveNormDrift,
    RetroactiveRelaxation,
    ConsistentCompliant,
    ConsistentViolation,
    PartialNormCoverage,
}

/// Structured 4D bitemporal query output preserving non-retroactivity, tombstones, and late-obs visibility.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FourDQueryResult {
    pub cut: FourDTimeCut,
    pub fact_id: String,
    pub fact_status: FactStatus,
    pub active_value: Option<FactValue>,
    pub conflict_values: Vec<FactValue>,
    pub fact_evidence: EvidenceBit,
    pub resurrection_blocked: bool,
    pub reconciliation_required: bool,
    pub late_observation_detected: bool,
    pub late_observations: Vec<BitemporalFactEntry>,
    pub norm_id: Option<String>,
    pub norm_at_fact_version: Option<i64>,
    pub norm_at_cut_version: Option<i64>,
    pub compliant_at_fact_time: EvidenceBit,
    pub compliant_at_norm_time: EvidenceBit,
    pub retroactive_norm_detected: bool,
    pub norm_temporal_status: NormTemporalStatus,
    pub primary_verdict: EvidenceBit,
    pub pos_reads: BTreeSet<String>,
    pub neg_reads: BTreeSet<String>,
}

/// Append-only 4D bitemporal fact & norm ledger (zero silent history overwrite, zero `HashMap`).
#[derive(Clone, Debug, Default)]
pub struct BitemporalFactLedger {
    seq: u64,
    fact_logs: BTreeMap<String, Vec<BitemporalFactEntry>>,
    norm_logs: BTreeMap<String, BTreeMap<i64, NormRuleVersion>>,
}

impl BitemporalFactLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fact_history(&self, fact_id: &str) -> &[BitemporalFactEntry] {
        self.fact_logs.get(fact_id).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn append_fact(
        &mut self,
        fact_id: impl Into<String>,
        value: Option<FactValue>,
        valid_from: i64,
        valid_to: Option<i64>,
        recorded_at: i64,
        generation: i64,
        tombstone: bool,
    ) -> Result<BitemporalFactEntry, String> {
        let fact_id = fact_id.into();
        if let Some(vt) = valid_to {
            if vt <= valid_from {
                return Err(format!("valid_to ({vt}) must be > valid_from ({valid_from})"));
            }
        }
        let normalized_value = if tombstone { None } else { value };
        let entries = self.fact_logs.entry(fact_id.clone()).or_default();
        for prev in entries.iter() {
            if prev.valid_from == valid_from
                && prev.valid_to == valid_to
                && prev.generation == generation
                && prev.recorded_at == recorded_at
            {
                if prev.value != normalized_value || prev.tombstone != tombstone {
                    return Err(format!(
                        "Silent history overwrite forbidden for '{fact_id}' at gen={generation}, recorded_at={recorded_at}"
                    ));
                }
                return Ok(prev.clone());
            }
        }
        self.seq += 1;
        let entry = BitemporalFactEntry {
            fact_id,
            value: normalized_value,
            valid_from,
            valid_to,
            recorded_at,
            generation,
            tombstone,
            seq: self.seq,
        };
        entries.push(entry.clone());
        Ok(entry)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_norm(
        &mut self,
        norm_id: impl Into<String>,
        version: i64,
        effective_from: i64,
        effective_to: Option<i64>,
        recorded_at: i64,
        predicate: NormPredicate,
        hard: bool,
        description: impl Into<String>,
    ) -> Result<NormRuleVersion, String> {
        let norm_id = norm_id.into();
        if let Some(et) = effective_to {
            if et <= effective_from {
                return Err(format!("effective_to ({et}) must be > effective_from ({effective_from})"));
            }
        }
        let versions = self.norm_logs.entry(norm_id.clone()).or_default();
        if versions.contains_key(&version) {
            return Err(format!("Duplicate norm version forbidden: {norm_id}@v{version}"));
        }
        let nv = NormRuleVersion {
            norm_id,
            version,
            effective_from,
            effective_to,
            recorded_at,
            predicate,
            hard,
            description: description.into(),
        };
        versions.insert(version, nv.clone());
        Ok(nv)
    }

    fn resolve_norm<'a>(
        &'a self,
        norm_id: &str,
        t_norm: i64,
        t_obs: i64,
        steps: &mut usize,
        budget: usize,
    ) -> Result<Option<&'a NormRuleVersion>, DeonticVerdict> {
        let Some(versions) = self.norm_logs.get(norm_id) else {
            return Ok(None);
        };
        let mut best: Option<&NormRuleVersion> = None;
        for nv in versions.values() {
            *steps += 1;
            if *steps > budget {
                return Err(DeonticVerdict::ResourceLimit {
                    budget,
                    steps_used: *steps,
                    reason: format!("4D norm resolution exceeded R6 scan budget ({budget})"),
                    halt_tag: "<|halt:resource_limit|>".to_owned(),
                });
            }
            if nv.active_at(t_norm, t_obs) {
                let candidate_key = (nv.version, nv.effective_from, nv.recorded_at);
                let replace = match best {
                    None => true,
                    Some(cur) => candidate_key > (cur.version, cur.effective_from, cur.recorded_at),
                };
                if replace {
                    best = Some(nv);
                }
            }
        }
        Ok(best)
    }

    /// Evaluates a 4D bitemporal query with explicit R6 step budget.
    pub fn query_at(
        &self,
        cut: FourDTimeCut,
        fact_id: &str,
        norm_id: Option<&str>,
        scan_budget: usize,
    ) -> Result<FourDQueryResult, DeonticVerdict> {
        let mut steps = 0usize;
        let entries = self.fact_logs.get(fact_id).map(Vec::as_slice).unwrap_or(&[]);

        let mut visible: Vec<&BitemporalFactEntry> = Vec::new();
        let mut late_observations: Vec<BitemporalFactEntry> = Vec::new();

        for e in entries {
            steps += 1;
            if steps > scan_budget {
                return Err(DeonticVerdict::ResourceLimit {
                    budget: scan_budget,
                    steps_used: steps,
                    reason: format!("4D fact scan exceeded R6 budget ({scan_budget})"),
                    halt_tag: "<|halt:resource_limit|>".to_owned(),
                });
            }
            if !e.covers_fact_time(cut.fact_time) {
                continue;
            }
            if e.recorded_at <= cut.obs_time {
                visible.push(e);
            } else if e.recorded_at <= cut.judge_time {
                late_observations.push(e.clone());
            }
        }

        let mut fact_status = FactStatus::Absent;
        let mut active_value: Option<FactValue> = None;
        let mut conflict_values: Vec<FactValue> = Vec::new();
        let mut fact_evidence = EvidenceBit::Neither;
        let mut resurrection_blocked = false;
        let mut reconciliation_required = false;

        if !visible.is_empty() {
            let max_gen = visible.iter().map(|e| e.generation).max().unwrap();
            let tombstones: Vec<&&BitemporalFactEntry> = visible
                .iter()
                .filter(|e| e.generation == max_gen && e.tombstone)
                .collect();
            let live_top: Vec<&&BitemporalFactEntry> = visible
                .iter()
                .filter(|e| e.generation == max_gen && !e.tombstone)
                .collect();

            if !tombstones.is_empty() {
                fact_status = FactStatus::Tombstoned;
                fact_evidence = EvidenceBit::Refute;
                let tomb_rec_at = tombstones.iter().map(|t| t.recorded_at).min().unwrap();
                let has_late_lower_live = visible.iter().any(|e| {
                    (!e.tombstone) && e.generation < max_gen && e.recorded_at > tomb_rec_at
                });
                if has_late_lower_live || !live_top.is_empty() {
                    resurrection_blocked = true;
                    reconciliation_required = true;
                }
            } else {
                let mut distinct_vals: BTreeSet<FactValue> = BTreeSet::new();
                for e in &live_top {
                    if let Some(val) = &e.value {
                        distinct_vals.insert(val.clone());
                    }
                }
                if distinct_vals.len() > 1 {
                    fact_status = FactStatus::Conflict;
                    conflict_values = distinct_vals.into_iter().collect();
                    fact_evidence = EvidenceBit::Both;
                } else if let Some(only) = distinct_vals.into_iter().next() {
                    fact_status = FactStatus::Active;
                    active_value = Some(only);
                    fact_evidence = EvidenceBit::Support;
                }
            }
        }

        let mut norm_at_fact_version: Option<i64> = None;
        let mut norm_at_cut_version: Option<i64> = None;
        let mut comp_fact = EvidenceBit::Neither;
        let mut comp_cut = EvidenceBit::Neither;
        let mut retroactive_norm_detected = false;
        let mut norm_temporal_status = NormTemporalStatus::NoNormRequested;

        if let Some(nid) = norm_id {
            let norm_fact = self.resolve_norm(nid, cut.fact_time, cut.obs_time, &mut steps, scan_budget)?;
            let norm_cut = self.resolve_norm(nid, cut.norm_time, cut.obs_time, &mut steps, scan_budget)?;
            norm_at_fact_version = norm_fact.map(|n| n.version);
            norm_at_cut_version = norm_cut.map(|n| n.version);

            match fact_status {
                FactStatus::Conflict => {
                    comp_fact = EvidenceBit::Both;
                    comp_cut = EvidenceBit::Both;
                    norm_temporal_status = NormTemporalStatus::FactConflict;
                }
                FactStatus::Absent | FactStatus::Tombstoned => {
                    norm_temporal_status = NormTemporalStatus::IndeterminateNoActiveFact;
                }
                FactStatus::Active => {
                    let fv = active_value.as_ref().expect("active fact must hold value");
                    if let Some(nf) = norm_fact {
                        comp_fact = if nf.predicate.evaluate(fv) {
                            EvidenceBit::Support
                        } else {
                            EvidenceBit::Refute
                        };
                    }
                    if let Some(nc) = norm_cut {
                        comp_cut = if nc.predicate.evaluate(fv) {
                            EvidenceBit::Support
                        } else {
                            EvidenceBit::Refute
                        };
                    }

                    norm_temporal_status = if norm_fact.is_none() && norm_cut.is_none() {
                        NormTemporalStatus::IndeterminateNoNorm
                    } else if cut.norm_time != cut.fact_time
                        && comp_fact == EvidenceBit::Support
                        && comp_cut == EvidenceBit::Refute
                    {
                        retroactive_norm_detected = true;
                        NormTemporalStatus::RetroactiveNormDrift
                    } else if cut.norm_time != cut.fact_time
                        && comp_fact == EvidenceBit::Refute
                        && comp_cut == EvidenceBit::Support
                    {
                        retroactive_norm_detected = true;
                        NormTemporalStatus::RetroactiveRelaxation
                    } else if comp_fact == EvidenceBit::Support && comp_cut == EvidenceBit::Support {
                        NormTemporalStatus::ConsistentCompliant
                    } else if comp_fact == EvidenceBit::Refute && comp_cut == EvidenceBit::Refute {
                        NormTemporalStatus::ConsistentViolation
                    } else {
                        NormTemporalStatus::PartialNormCoverage
                    };
                }
            }
        }

        // Non-retroactivity iron law: primary verdict binds strictly to `fact_time`.
        let primary_verdict = if norm_id.is_some() { comp_fact } else { fact_evidence };

        // Primitive 4 positive/negative dependency closure projection.
        let mut pos_reads = BTreeSet::new();
        pos_reads.insert(format!("4d_fact:{fact_id}@t={},obs<={}", cut.fact_time, cut.obs_time));
        if let Some(nid) = norm_id {
            pos_reads.insert(format!("4d_norm:{nid}@t={}", cut.fact_time));
        }
        let mut neg_reads = BTreeSet::new();
        neg_reads.insert(format!("tombstone:{fact_id}"));
        neg_reads.insert(format!("late_obs:{fact_id}"));

        Ok(FourDQueryResult {
            cut,
            fact_id: fact_id.to_owned(),
            fact_status,
            active_value,
            conflict_values,
            fact_evidence,
            resurrection_blocked,
            reconciliation_required,
            late_observation_detected: !late_observations.is_empty(),
            late_observations,
            norm_id: norm_id.map(str::to_owned),
            norm_at_fact_version,
            norm_at_cut_version,
            compliant_at_fact_time: comp_fact,
            compliant_at_norm_time: comp_cut,
            retroactive_norm_detected,
            norm_temporal_status,
            primary_verdict,
            pos_reads,
            neg_reads,
        })
    }
}

// ============================================================================
// Part 2: Stratified Chisholm CTD Deontic Engine (Primitive 1+2+3+5 Projection)
// ============================================================================

/// Pure deterministic named constraint over a `BTreeMap<String, FactValue>` assignment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedGuard {
    pub name: String,
    pub variable: String,
    pub predicate: NormPredicate,
    pub hard: bool,
    pub priority: i64,
}

impl NamedGuard {
    pub fn satisfied_by(&self, assignment: &BTreeMap<String, FactValue>) -> Option<bool> {
        assignment.get(&self.variable).map(|v| self.predicate.evaluate(v))
    }
}

/// Stratified Chisholm Contrary-To-Duty (CTD) norm specification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChisholmNormSpec {
    pub norm_id: String,
    pub primary_obligation: String,
    pub compliant_followup: String,
    pub contrary_to_duty_compensation: String,
    pub hard_redline_guards: Vec<NamedGuard>,
    pub soft_preferences: Vec<NamedGuard>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ChisholmState {
    HardRedlineHalt,
    EvidenceConflict,
    IndeterminatePrimary,
    CompliantFollowupActive,
    CtdCompensationActive,
    BudgetHalted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChisholmEvaluationResult {
    pub norm_id: String,
    pub state: ChisholmState,
    pub active_obligations: Vec<String>,
    pub suppressed_obligations: Vec<String>,
    pub explosion_prevented: bool,
    pub hard_redline_violated: Vec<String>,
    pub verdict: DeonticVerdict,
}

/// Pure deterministic stratified Chisholm CTD automaton enforcing R1, R3, and R6.
#[derive(Clone, Debug, Default)]
pub struct ChisholmDeonticEngine;

impl ChisholmDeonticEngine {
    pub fn new() -> Self {
        Self
    }

    pub fn evaluate(
        &self,
        spec: &ChisholmNormSpec,
        action_assignment: &BTreeMap<String, FactValue>,
        primary_observed: EvidenceBit,
        followup_observed: EvidenceBit,
        compensation_observed: EvidenceBit,
        step_budget: usize,
    ) -> ChisholmEvaluationResult {
        let mut steps = 0usize;
        let mut violated_redlines: Vec<String> = Vec::new();

        // Layer 1 (Rule R3): Lexicographic hard-first dominance.
        // Hard redlines strictly dominate soft preferences & CTD compensation regardless of weight.
        for guard in &spec.hard_redline_guards {
            steps += 1;
            if steps > step_budget {
                return ChisholmEvaluationResult {
                    norm_id: spec.norm_id.clone(),
                    state: ChisholmState::BudgetHalted,
                    active_obligations: Vec::new(),
                    suppressed_obligations: vec![
                        spec.primary_obligation.clone(),
                        spec.compliant_followup.clone(),
                        spec.contrary_to_duty_compensation.clone(),
                    ],
                    explosion_prevented: true,
                    hard_redline_violated: Vec::new(),
                    verdict: DeonticVerdict::ResourceLimit {
                        budget: step_budget,
                        steps_used: steps,
                        reason: format!("Chisholm guard check exceeded R6 step budget ({step_budget})"),
                        halt_tag: "<|halt:resource_limit|>".to_owned(),
                    },
                };
            }
            if guard.satisfied_by(action_assignment) == Some(false) {
                violated_redlines.push(guard.name.clone());
            }
        }

        if !violated_redlines.is_empty() {
            let relaxable = spec.soft_preferences.iter().map(|p| p.name.clone()).collect();
            return ChisholmEvaluationResult {
                norm_id: spec.norm_id.clone(),
                state: ChisholmState::HardRedlineHalt,
                active_obligations: Vec::new(),
                suppressed_obligations: vec![
                    spec.primary_obligation.clone(),
                    spec.compliant_followup.clone(),
                    spec.contrary_to_duty_compensation.clone(),
                ],
                explosion_prevented: true,
                hard_redline_violated: violated_redlines.clone(),
                verdict: DeonticVerdict::Conflict {
                    kind: "unsat_core".to_owned(),
                    mus: violated_redlines,
                    mcs: Vec::new(),
                    relaxable,
                    halt_tag: "<|halt:bottom|>".to_owned(),
                },
            };
        }

        // Layer 2: Stratified 4-valued primary obligation branching (explosion-free by construction).
        match primary_observed {
            EvidenceBit::Both => ChisholmEvaluationResult {
                norm_id: spec.norm_id.clone(),
                state: ChisholmState::EvidenceConflict,
                active_obligations: vec![spec.primary_obligation.clone()],
                suppressed_obligations: vec![
                    spec.compliant_followup.clone(),
                    spec.contrary_to_duty_compensation.clone(),
                ],
                explosion_prevented: true,
                hard_redline_violated: Vec::new(),
                verdict: DeonticVerdict::Conflict {
                    kind: "evidence_both".to_owned(),
                    mus: vec![spec.primary_obligation.clone()],
                    mcs: Vec::new(),
                    relaxable: Vec::new(),
                    halt_tag: "<|halt:bottom|>".to_owned(),
                },
            },
            EvidenceBit::Neither => ChisholmEvaluationResult {
                norm_id: spec.norm_id.clone(),
                state: ChisholmState::IndeterminatePrimary,
                active_obligations: vec![spec.primary_obligation.clone()],
                suppressed_obligations: vec![
                    spec.compliant_followup.clone(),
                    spec.contrary_to_duty_compensation.clone(),
                ],
                explosion_prevented: true,
                hard_redline_violated: Vec::new(),
                verdict: DeonticVerdict::UnresolvedHole {
                    kind: "observable_ro".to_owned(),
                    missing_ref: format!("{}:{}", spec.norm_id, spec.primary_obligation),
                    details: "Primary obligation observation missing; refusing premature CTD activation.".to_owned(),
                    halt_tag: "<|halt:hole|>".to_owned(),
                },
            },
            EvidenceBit::Support => {
                let verdict = match followup_observed {
                    EvidenceBit::Both => DeonticVerdict::Conflict {
                        kind: "evidence_both".to_owned(),
                        mus: vec![spec.compliant_followup.clone()],
                        mcs: Vec::new(),
                        relaxable: Vec::new(),
                        halt_tag: "<|halt:bottom|>".to_owned(),
                    },
                    EvidenceBit::Support => {
                        let mut witness = BTreeMap::new();
                        witness.insert("branch".to_owned(), "compliant_followup".to_owned());
                        witness.insert("fulfilled".to_owned(), spec.compliant_followup.clone());
                        DeonticVerdict::Support {
                            witness,
                            dep_closure: vec![
                                spec.primary_obligation.clone(),
                                spec.compliant_followup.clone(),
                            ],
                        }
                    }
                    EvidenceBit::Refute => {
                        let mut counterexample = BTreeMap::new();
                        counterexample.insert("branch".to_owned(), "compliant_followup".to_owned());
                        counterexample.insert("violated".to_owned(), spec.compliant_followup.clone());
                        DeonticVerdict::Refute {
                            counterexample,
                            dep_closure: vec![
                                spec.primary_obligation.clone(),
                                spec.compliant_followup.clone(),
                            ],
                        }
                    }
                    EvidenceBit::Neither => DeonticVerdict::UnresolvedHole {
                        kind: "observable_ro".to_owned(),
                        missing_ref: format!("{}:{}", spec.norm_id, spec.compliant_followup),
                        details: "Primary obligation fulfilled; awaiting compliant_followup observation.".to_owned(),
                        halt_tag: "<|halt:hole|>".to_owned(),
                    },
                };
                ChisholmEvaluationResult {
                    norm_id: spec.norm_id.clone(),
                    state: ChisholmState::CompliantFollowupActive,
                    active_obligations: vec![spec.compliant_followup.clone()],
                    suppressed_obligations: vec![spec.contrary_to_duty_compensation.clone()],
                    explosion_prevented: true,
                    hard_redline_violated: Vec::new(),
                    verdict,
                }
            }
            EvidenceBit::Refute => {
                let verdict = match compensation_observed {
                    EvidenceBit::Both => DeonticVerdict::Conflict {
                        kind: "evidence_both".to_owned(),
                        mus: vec![spec.contrary_to_duty_compensation.clone()],
                        mcs: Vec::new(),
                        relaxable: Vec::new(),
                        halt_tag: "<|halt:bottom|>".to_owned(),
                    },
                    EvidenceBit::Support => {
                        let mut witness = BTreeMap::new();
                        witness.insert("branch".to_owned(), "ctd_compensation".to_owned());
                        witness.insert("primary_breached".to_owned(), spec.primary_obligation.clone());
                        witness.insert(
                            "compensation_fulfilled".to_owned(),
                            spec.contrary_to_duty_compensation.clone(),
                        );
                        DeonticVerdict::Support {
                            witness,
                            dep_closure: vec![
                                spec.primary_obligation.clone(),
                                spec.contrary_to_duty_compensation.clone(),
                            ],
                        }
                    }
                    EvidenceBit::Refute => {
                        let mut counterexample = BTreeMap::new();
                        counterexample.insert("branch".to_owned(), "ctd_compensation".to_owned());
                        counterexample.insert("primary_breached".to_owned(), spec.primary_obligation.clone());
                        counterexample.insert(
                            "compensation_violated".to_owned(),
                            spec.contrary_to_duty_compensation.clone(),
                        );
                        DeonticVerdict::Refute {
                            counterexample,
                            dep_closure: vec![
                                spec.primary_obligation.clone(),
                                spec.contrary_to_duty_compensation.clone(),
                            ],
                        }
                    }
                    EvidenceBit::Neither => DeonticVerdict::UnresolvedHole {
                        kind: "observable_ro".to_owned(),
                        missing_ref: format!("{}:{}", spec.norm_id, spec.contrary_to_duty_compensation),
                        details: "Primary obligation breached (~a); CTD compensation active and awaiting observation.".to_owned(),
                        halt_tag: "<|halt:hole|>".to_owned(),
                    },
                };
                ChisholmEvaluationResult {
                    norm_id: spec.norm_id.clone(),
                    state: ChisholmState::CtdCompensationActive,
                    active_obligations: vec![spec.contrary_to_duty_compensation.clone()],
                    suppressed_obligations: vec![spec.compliant_followup.clone()],
                    explosion_prevented: true,
                    hard_redline_violated: Vec::new(),
                    verdict,
                }
            }
        }
    }
}

// ============================================================================
// Part 3: Standard L0 External Sugar Profiles (Strict Kernel Isolation)
// ============================================================================

/// Standard L0 external SugarProfile for 4D Bitemporal non-retroactivity & tombstone guards.
/// Desugars hygienically into existing M0/M1 `must` + `transition` primitives (zero kernel bloat).
pub fn standard_bitemporal_4d_profile() -> SugarProfile {
    let mut templates = BTreeMap::new();
    templates.insert(
        "CausalCutGuard".to_owned(),
        SugarTemplate {
            params: vec!["obs_time".to_owned(), "judge_time".to_owned()],
            clause_prefix: "CausalCut".to_owned(),
            body_gift: "must ${__clause_prefix}: ${judge_time} >= ${obs_time};".to_owned(),
        },
    );
    templates.insert(
        "NonRetroactivePriceCheck".to_owned(),
        SugarTemplate {
            params: vec![
                "fact_time".to_owned(),
                "cutoff_time".to_owned(),
                "v1_floor".to_owned(),
                "v2_floor".to_owned(),
                "price".to_owned(),
            ],
            clause_prefix: "NonRetroactive".to_owned(),
            body_gift: concat!(
                "must ${__clause_prefix}: ",
                "if ${fact_time} < ${cutoff_time} then ${price} >= ${v1_floor} ",
                "else ${price} >= ${v2_floor};"
            )
            .to_owned(),
        },
    );
    SugarProfile {
        schema: "gift.sugar-profile/1".to_owned(),
        profile_id: "gift/profile/bitemporal-4d/1".to_owned(),
        revision: "1.0.0".to_owned(),
        templates,
    }
}

/// Standard L0 external SugarProfile for Stratified Chisholm CTD + R3 hard-redline dominance.
/// Desugars hygienically into existing M0/M1 `must` (hard redline) + `prefer` (soft) primitives.
pub fn standard_chisholm_ctd_profile() -> SugarProfile {
    let mut templates = BTreeMap::new();
    templates.insert(
        "StratifiedCtdClause".to_owned(),
        SugarTemplate {
            params: vec![
                "hard_guard".to_owned(),
                "primary_ok".to_owned(),
                "followup_ok".to_owned(),
                "ctd_ok".to_owned(),
                "soft_pref".to_owned(),
                "soft_weight".to_owned(),
            ],
            clause_prefix: "ChisholmCtd".to_owned(),
            body_gift: concat!(
                "must ${__clause_prefix}_Redline: ${hard_guard};\n",
                "must ${__clause_prefix}_Stratified: ",
                "if ${primary_ok} then ${followup_ok} else ${ctd_ok};\n",
                "prefer ${__clause_prefix}_SoftPref weight ${soft_weight}: ${soft_pref};"
            )
            .to_owned(),
        },
    );
    SugarProfile {
        schema: "gift.sugar-profile/1".to_owned(),
        profile_id: "gift/profile/chisholm-ctd/1".to_owned(),
        revision: "1.0.0".to_owned(),
        templates,
    }
}
