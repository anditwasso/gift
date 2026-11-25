#![forbid(unsafe_code)]
//! Stage 17: Structured Deterministic Conformance & Property Fuzz Harness
//! (`src/conformance_v1_harness.rs`).
//!
//! Strictly enforces Gift v1.0 iron laws:
//! - `#![forbid(unsafe_code)]`
//! - Pure deterministic `BTreeMap` / `BTreeSet` state (zero `HashMap` / `HashSet`)
//! - Zero external PRNG or fuzzing dependencies (self-contained seeded `Xorshift64`)
//! - Zero floating-point arithmetic
//! - Verifies zero panics, 100% from-scratch incremental equivalence, SMT model/MUS
//!   soundness & permutation invariance, token-aware cross-file identifier rewriting,
//!   and bit-exact deterministic replay across two runs with the same seed.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::{Deserialize, Serialize};

use crate::incremental_graph::{
    CacheHitKind, Durability, EntityLifecycle, GraphError, IncrementalCausalGraph,
    InputEditOutcome, QueryReadCtx, ReclaimablePayload, canonical_semantic_hash,
};
use crate::smt_solver::{
    ConstraintPriority, LinearAtom, RelOp, SmtBudget, SmtConstraint, SmtVerdict, solve_with_mus,
};
use crate::workspace_gift::{contains_ident_token_aware, replace_qualified_ident_token_aware};

/// Schema identifier for Stage 17 conformance & property fuzz campaign reports.
pub const CONFORMANCE_HARNESS_SCHEMA: &str = "gift.conformance-fuzz-report/1";

/// Non-zero fallback seed used when `seed == 0` so xorshift64 never locks at zero.
const XORSHIFT64_ZERO_FALLBACK: u64 = 0x9E37_79B9_7F4A_7C15;

/// Deterministic 64-bit xorshift PRNG with zero external dependencies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Creates a new seeded xorshift64 generator.
    pub fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            XORSHIFT64_ZERO_FALLBACK
        } else {
            seed
        };
        Self { state }
    }

    /// Advances the generator and returns the next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Returns a deterministic value in `0..bound` (or `0` if `bound == 0`).
    pub fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }

    /// Returns a deterministic signed integer in the inclusive range `[lo, hi]`.
    pub fn next_range_i128(&mut self, lo: i128, hi: i128) -> i128 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo) as u128 + 1;
        let sample = (self.next_u64() as u128) % span;
        lo + (sample as i128)
    }

    /// Returns a deterministic boolean.
    pub fn next_bool(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }

    /// Deterministically shuffles `slice` in place using Fisher-Yates.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        let mut i = slice.len();
        while i > 1 {
            i -= 1;
            let j = self.next_usize(i + 1);
            slice.swap(i, j);
        }
    }
}

/// Deterministic 128-bit two-lane FNV-1a transcript hasher (zero external deps).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TranscriptDigest {
    lo: u64,
    hi: u64,
}

impl TranscriptDigest {
    fn new() -> Self {
        Self {
            lo: 0xcbf2_9ce4_8422_2325,
            hi: 0x8422_2325_cbf2_9ce4,
        }
    }

    fn update_bytes(&mut self, bytes: &[u8]) {
        const PRIME_LO: u64 = 0x0000_0100_0000_01b3;
        const PRIME_HI: u64 = 0x0000_0100_0000_01b3;
        for &b in bytes {
            self.lo ^= u64::from(b);
            self.lo = self.lo.wrapping_mul(PRIME_LO);
            self.hi ^= u64::from(b.rotate_left(3));
            self.hi = self.hi.wrapping_mul(PRIME_HI);
        }
        // Length-delimited domain separator between fields.
        self.lo ^= 0xff;
        self.lo = self.lo.wrapping_mul(PRIME_LO);
        self.hi ^= 0x5a;
        self.hi = self.hi.wrapping_mul(PRIME_HI);
    }

    fn update_str(&mut self, s: &str) {
        self.update_bytes(s.as_bytes());
    }

    fn update_u64(&mut self, v: u64) {
        self.update_bytes(&v.to_le_bytes());
    }

    fn update_i128(&mut self, v: i128) {
        self.update_bytes(&v.to_le_bytes());
    }

    fn to_hex(self) -> String {
        format!("fnv1a128:{:016x}{:016x}", self.hi, self.lo)
    }
}

/// Statistics collected from structured random SMT difference-constraint fuzzing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtFuzzStats {
    pub instances_tested: usize,
    pub sat_count: usize,
    pub unsat_count: usize,
    pub budget_exceeded_count: usize,
    pub sat_models_verified: usize,
    pub unsat_mus_verified: usize,
    pub permutation_invariance_checked: usize,
}

/// Statistics collected from random `BTree` incremental edit/tombstone sequence fuzzing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncrementalFuzzStats {
    pub sequences_tested: usize,
    pub total_edits: usize,
    pub total_tombstones: usize,
    pub resurrection_rejections: usize,
    pub early_cutoff_hits: usize,
    pub from_scratch_checks: usize,
    pub payload_evictions: usize,
}

/// Statistics collected from random token-aware cross-file identifier fuzzing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenAwareFuzzStats {
    pub instances_tested: usize,
    pub active_occurrences_replaced: usize,
    pub comment_and_string_decoys_preserved: usize,
    pub boundary_decoys_preserved: usize,
}

/// Complete Stage 17 conformance & property fuzz campaign report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FuzzCampaignReport {
    pub schema: String,
    pub seed: u64,
    pub iterations: usize,
    pub passed: bool,
    pub panic_count: usize,
    pub incremental_equivalence_verified: bool,
    pub deterministic_replay_verified: bool,
    pub run1_digest: String,
    pub run2_digest: String,
    pub smt: SmtFuzzStats,
    pub incremental: IncrementalFuzzStats,
    pub token_aware: TokenAwareFuzzStats,
    pub invariant_counts: BTreeMap<String, usize>,
    pub failures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SingleRunOutcome {
    panic_count: usize,
    incremental_equivalence_verified: bool,
    digest: String,
    smt: SmtFuzzStats,
    incremental: IncrementalFuzzStats,
    token_aware: TokenAwareFuzzStats,
    invariant_counts: BTreeMap<String, usize>,
    failures: Vec<String>,
}

fn bump_invariant(counts: &mut BTreeMap<String, usize>, key: &str) {
    let entry = counts.entry(key.to_owned()).or_insert(0);
    *entry = entry.saturating_add(1);
}

fn generate_smt_instance(rng: &mut Xorshift64, iter_idx: usize) -> Vec<SmtConstraint> {
    let num_int_vars = 2 + rng.next_usize(5); // 2..=6
    let num_bool_vars = 1 + rng.next_usize(3); // 1..=3
    let num_constraints = 3 + rng.next_usize(12); // 3..=14

    let mut constraints = Vec::with_capacity(num_constraints);
    for c_idx in 0..num_constraints {
        let id = format!("c_{iter_idx:04}_{c_idx:02}");
        let label = format!("fuzz_rule_{c_idx}");
        let priority = if rng.next_usize(3) == 0 {
            ConstraintPriority::Soft
        } else {
            ConstraintPriority::Hard
        };

        let atom = match rng.next_usize(10) {
            // 50% difference constraints `lhs - rhs <= k`
            0..=4 => {
                let lhs_i = rng.next_usize(num_int_vars);
                let mut rhs_i = rng.next_usize(num_int_vars);
                if rhs_i == lhs_i {
                    rhs_i = (lhs_i + 1) % num_int_vars;
                }
                let rhs_const = rng.next_range_i128(-20, 20);
                LinearAtom::DiffLe {
                    lhs: format!("x{lhs_i}"),
                    rhs: format!("x{rhs_i}"),
                    rhs_const,
                }
            }
            // 35% unary integer bounds
            5..=8 => {
                let var = format!("x{}", rng.next_usize(num_int_vars));
                let op = match rng.next_usize(6) {
                    0 => RelOp::Le,
                    1 => RelOp::Ge,
                    2 => RelOp::Lt,
                    3 => RelOp::Gt,
                    4 => RelOp::Eq,
                    _ => RelOp::Ne,
                };
                let value = rng.next_range_i128(-25, 25);
                LinearAtom::Bound { var, op, value }
            }
            // 15% boolean literal constraints
            _ => {
                let var = format!("b{}", rng.next_usize(num_bool_vars));
                let expected = rng.next_bool();
                LinearAtom::BoolLit { var, expected }
            }
        };

        constraints.push(SmtConstraint {
            id,
            label,
            priority,
            atom,
        });
    }

    constraints
}

fn verify_sat_model(
    constraints: &[SmtConstraint],
    int_model: &BTreeMap<String, i128>,
    bool_model: &BTreeMap<String, bool>,
) -> Result<(), String> {
    for c in constraints {
        match &c.atom {
            LinearAtom::Bound { var, op, value } => {
                let Some(&actual) = int_model.get(var) else {
                    return Err(format!("missing int var `{var}` in SAT model for `{}`", c.id));
                };
                let ok = match op {
                    RelOp::Eq => actual == *value,
                    RelOp::Ne => actual != *value,
                    RelOp::Lt => actual < *value,
                    RelOp::Le => actual <= *value,
                    RelOp::Gt => actual > *value,
                    RelOp::Ge => actual >= *value,
                };
                if !ok {
                    return Err(format!(
                        "SAT model violated `{}`: {var}={actual} does not satisfy {op:?} {value}",
                        c.id
                    ));
                }
            }
            LinearAtom::DiffLe {
                lhs,
                rhs,
                rhs_const,
            } => {
                let Some(&lv) = int_model.get(lhs) else {
                    return Err(format!("missing lhs `{lhs}` in SAT model for `{}`", c.id));
                };
                let Some(&rv) = int_model.get(rhs) else {
                    return Err(format!("missing rhs `{rhs}` in SAT model for `{}`", c.id));
                };
                let diff = lv
                    .checked_sub(rv)
                    .ok_or_else(|| format!("overflow checking diff `{}`", c.id))?;
                if diff > *rhs_const {
                    return Err(format!(
                        "SAT model violated `{}`: {lhs}({lv}) - {rhs}({rv}) = {diff} > {rhs_const}",
                        c.id
                    ));
                }
            }
            LinearAtom::BoolLit { var, expected } => {
                let Some(&actual) = bool_model.get(var) else {
                    return Err(format!("missing bool var `{var}` in SAT model for `{}`", c.id));
                };
                if actual != *expected {
                    return Err(format!(
                        "SAT model violated `{}`: {var}={actual} != {expected}",
                        c.id
                    ));
                }
            }
        }
    }
    Ok(())
}

fn fuzz_smt_iteration(
    rng: &mut Xorshift64,
    iter_idx: usize,
    stats: &mut SmtFuzzStats,
    invariant_counts: &mut BTreeMap<String, usize>,
    digest: &mut TranscriptDigest,
    panic_count: &mut usize,
    failures: &mut Vec<String>,
) {
    let constraints = generate_smt_instance(rng, iter_idx);
    let budget = SmtBudget::default();

    let mut shuffled = constraints.clone();
    rng.shuffle(&mut shuffled);

    let res = catch_unwind(AssertUnwindSafe(|| {
        let r1 = solve_with_mus(&constraints, budget);
        let r2 = solve_with_mus(&shuffled, budget);
        (r1, r2)
    }));

    let (report, shuffled_report) = match res {
        Ok(pair) => pair,
        Err(_) => {
            *panic_count += 1;
            failures.push(format!("SMT solver panicked on iteration {iter_idx}"));
            return;
        }
    };

    stats.instances_tested += 1;
    bump_invariant(invariant_counts, "smt_zero_panic");

    if report.verdict != shuffled_report.verdict || report.smtlib2 != shuffled_report.smtlib2 {
        failures.push(format!(
            "SMT permutation invariance violated on iteration {iter_idx}"
        ));
    } else {
        stats.permutation_invariance_checked += 1;
        bump_invariant(invariant_counts, "smt_permutation_invariance");
    }

    let by_id: BTreeMap<&str, &SmtConstraint> =
        constraints.iter().map(|c| (c.id.as_str(), c)).collect();

    match &report.verdict {
        SmtVerdict::Sat {
            int_model,
            bool_model,
        } => {
            stats.sat_count += 1;
            digest.update_str("smt:sat");
            for (k, &v) in int_model {
                digest.update_str(k);
                digest.update_i128(v);
            }
            for (k, &v) in bool_model {
                digest.update_str(k);
                digest.update_u64(u64::from(v));
            }
            match verify_sat_model(&constraints, int_model, bool_model) {
                Ok(()) => {
                    stats.sat_models_verified += 1;
                    bump_invariant(invariant_counts, "smt_sat_model_sound");
                }
                Err(msg) => failures.push(format!("iter {iter_idx}: {msg}")),
            }
        }
        SmtVerdict::Unsat {
            mus_ids,
            mcs_soft_drop_candidates,
            has_hard_core,
            ..
        } => {
            stats.unsat_count += 1;
            digest.update_str("smt:unsat");
            digest.update_u64(u64::from(*has_hard_core));
            for id in mus_ids {
                digest.update_str(id);
            }
            for id in mcs_soft_drop_candidates {
                digest.update_str(id);
            }

            let mut mus_ok = !mus_ids.is_empty();
            let mus_set: BTreeSet<&str> = mus_ids.iter().map(String::as_str).collect();
            let mut mus_subset: Vec<SmtConstraint> = Vec::with_capacity(mus_ids.len());

            for id in mus_ids {
                match by_id.get(id.as_str()) {
                    Some(c) => {
                        if *has_hard_core && c.priority != ConstraintPriority::Hard {
                            mus_ok = false;
                            failures.push(format!(
                                "iter {iter_idx}: has_hard_core=true but `{id}` is Soft"
                            ));
                        }
                        mus_subset.push((*c).clone());
                    }
                    None => {
                        mus_ok = false;
                        failures.push(format!(
                            "iter {iter_idx}: MUS id `{id}` not in input constraints"
                        ));
                    }
                }
            }

            if *has_hard_core && !mcs_soft_drop_candidates.is_empty() {
                mus_ok = false;
                failures.push(format!(
                    "iter {iter_idx}: has_hard_core=true but mcs_soft_drop_candidates non-empty"
                ));
            }

            for soft_id in mcs_soft_drop_candidates {
                let is_in_mus = mus_set.contains(soft_id.as_str());
                let is_soft = by_id
                    .get(soft_id.as_str())
                    .is_some_and(|c| c.priority == ConstraintPriority::Soft);
                if !is_in_mus || !is_soft {
                    mus_ok = false;
                    failures.push(format!(
                        "iter {iter_idx}: R3 violated — MCS candidate `{soft_id}` is not a Soft MUS member"
                    ));
                }
            }

            // Re-solving just the extracted MUS must still be Unsat.
            let mus_recheck = solve_with_mus(&mus_subset, budget);
            if !matches!(mus_recheck.verdict, SmtVerdict::Unsat { .. }) {
                mus_ok = false;
                failures.push(format!(
                    "iter {iter_idx}: re-solving extracted MUS did not return Unsat"
                ));
            }

            if mus_ok {
                stats.unsat_mus_verified += 1;
                bump_invariant(invariant_counts, "smt_unsat_mus_and_r3_sound");
            }
        }
        SmtVerdict::BudgetExceeded { reason } => {
            stats.budget_exceeded_count += 1;
            digest.update_str("smt:budget");
            digest.update_str(reason);
        }
    }
}

fn eval_query_pair(ctx: &mut QueryReadCtx<'_>) -> String {
    let a = ctx.get_canonical("mod_0.gift").unwrap_or_default();
    let b = ctx.get_canonical("mod_1.gift").unwrap_or_default();
    format!("pair:[{a}]|[{b}]")
}

fn eval_query_all_canonical(ctx: &mut QueryReadCtx<'_>) -> String {
    let mut parts = Vec::with_capacity(5);
    for idx in 0..5 {
        let key = format!("mod_{idx}.gift");
        let val = ctx.get_canonical(&key).unwrap_or_else(|| "<absent>".to_owned());
        parts.push(format!("{key}={val}"));
    }
    parts.join(";")
}

fn eval_query_negative_presence(ctx: &mut QueryReadCtx<'_>) -> String {
    let mut flags = Vec::with_capacity(5);
    for idx in 0..5 {
        let key = format!("mod_{idx}.gift");
        let present = ctx.contains(&key);
        let hash = ctx.get_semantic_hash(&key).unwrap_or("none");
        flags.push(format!("{idx}:{present}:{hash}"));
    }
    flags.join(",")
}

fn check_from_scratch_equivalence(
    graph: &mut IncrementalCausalGraph,
    stats: &mut IncrementalFuzzStats,
    invariant_counts: &mut BTreeMap<String, usize>,
    equiv_ok: &mut bool,
    failures: &mut Vec<String>,
    iter_idx: usize,
    step_idx: usize,
) -> (String, String, String) {
    let mut fresh = graph.rebuild_from_scratch_snapshot();

    let (inc_pair, hit_pair) = graph.eval_or_reuse("q_pair", eval_query_pair);
    let (fresh_pair, _) = fresh.eval_or_reuse("q_pair", eval_query_pair);

    let (inc_all, hit_all) = graph.eval_or_reuse("q_all_canonical", eval_query_all_canonical);
    let (fresh_all, _) = fresh.eval_or_reuse("q_all_canonical", eval_query_all_canonical);

    let (inc_neg, hit_neg) =
        graph.eval_or_reuse("q_presence_neg", eval_query_negative_presence);
    let (fresh_neg, _) = fresh.eval_or_reuse("q_presence_neg", eval_query_negative_presence);

    for hit in [hit_pair, hit_all, hit_neg] {
        if hit == CacheHitKind::EarlyCutoff {
            stats.early_cutoff_hits += 1;
        }
    }

    stats.from_scratch_checks += 3;
    if inc_pair != fresh_pair || inc_all != fresh_all || inc_neg != fresh_neg {
        *equiv_ok = false;
        failures.push(format!(
            "iter {iter_idx} step {step_idx}: incremental vs from-scratch mismatch"
        ));
    } else {
        bump_invariant(invariant_counts, "btree_incremental_from_scratch_equiv");
    }

    (inc_pair, inc_all, inc_neg)
}

fn fuzz_incremental_iteration(
    rng: &mut Xorshift64,
    iter_idx: usize,
    stats: &mut IncrementalFuzzStats,
    invariant_counts: &mut BTreeMap<String, usize>,
    digest: &mut TranscriptDigest,
    panic_count: &mut usize,
    equiv_ok: &mut bool,
    failures: &mut Vec<String>,
) {
    let step_count = 6 + rng.next_usize(7); // 6..=12 steps

    let res = catch_unwind(AssertUnwindSafe(|| {
        let mut graph = IncrementalCausalGraph::new();
        let mut alive_texts: BTreeMap<String, String> = BTreeMap::new();
        let mut tombstoned_keys: BTreeSet<String> = BTreeSet::new();
        let mut local_failures: Vec<String> = Vec::new();
        let mut last_outputs = (String::new(), String::new(), String::new());

        for step_idx in 0..step_count {
            let key = format!("mod_{}.gift", rng.next_usize(5));
            let op = rng.next_usize(10);

            match op {
                // 0..=4: Insert or semantically modify an input
                0..=4 => {
                    let dur = if rng.next_usize(3) == 0 {
                        Durability::High
                    } else {
                        Durability::Low
                    };
                    let val = rng.next_usize(1000);
                    let raw = format!("design M{step_idx} {{ state count = {val}; }}");

                    match graph.set_input(key.clone(), raw.clone(), dur) {
                        Ok(outcome) => {
                            if tombstoned_keys.contains(&key) {
                                local_failures.push(format!(
                                    "iter {iter_idx} step {step_idx}: tombstoned key `{key}` was resurrected"
                                ));
                            } else {
                                stats.total_edits += 1;
                                alive_texts.insert(key.clone(), raw.clone());
                                let sem_hash = canonical_semantic_hash(&raw);
                                let payload = ReclaimablePayload {
                                    ast_summary: format!("ast:{key}:{val}"),
                                    smt_facts: vec![format!("count == {val}")],
                                    semantic_hash: sem_hash,
                                };
                                if let Err(err) = graph.set_payload(&key, payload) {
                                    local_failures.push(format!(
                                        "iter {iter_idx} step {step_idx}: set_payload failed on Alive `{key}`: {err}"
                                    ));
                                }
                                if matches!(outcome, InputEditOutcome::EarlyCutoff { .. }) {
                                    stats.early_cutoff_hits += 1;
                                }
                            }
                        }
                        Err(GraphError::CannotResurrectTombstoned { .. }) => {
                            if !tombstoned_keys.contains(&key) {
                                local_failures.push(format!(
                                    "iter {iter_idx} step {step_idx}: unexpected CannotResurrectTombstoned on `{key}`"
                                ));
                            } else {
                                stats.resurrection_rejections += 1;
                                bump_invariant(invariant_counts, "btree_tombstone_monotonic");
                            }
                        }
                        Err(other) => {
                            local_failures.push(format!(
                                "iter {iter_idx} step {step_idx}: unexpected set_input error: {other}"
                            ));
                        }
                    }
                }
                // 5..=6: Whitespace/comment-only edit on an existing Alive key (Early-Cutoff check)
                5..=6 => {
                    if let Some(existing_raw) = alive_texts.get(&key).cloned() {
                        let padded = format!(
                            "  // fuzz comment {step_idx}\n{existing_raw}   /* pad {step_idx} */  "
                        );
                        match graph.set_input(key.clone(), padded, Durability::Low) {
                            Ok(InputEditOutcome::EarlyCutoff { .. }) => {
                                stats.total_edits += 1;
                                stats.early_cutoff_hits += 1;
                                bump_invariant(invariant_counts, "btree_early_cutoff_verified");
                            }
                            Ok(other) => {
                                local_failures.push(format!(
                                    "iter {iter_idx} step {step_idx}: expected EarlyCutoff on comment/whitespace edit of `{key}`, got {other:?}"
                                ));
                            }
                            Err(err) => {
                                local_failures.push(format!(
                                    "iter {iter_idx} step {step_idx}: unexpected error on comment edit `{key}`: {err}"
                                ));
                            }
                        }
                    }
                }
                // 7..=8: Tombstone an Alive key
                7..=8 => {
                    if alive_texts.contains_key(&key) {
                        match graph.tombstone_input(&key) {
                            Ok(true) => {
                                alive_texts.remove(&key);
                                tombstoned_keys.insert(key.clone());
                                stats.total_tombstones += 1;
                                if graph.lifecycle(&key) != Some(EntityLifecycle::Tombstoned) {
                                    local_failures.push(format!(
                                        "iter {iter_idx} step {step_idx}: `{key}` lifecycle not Tombstoned"
                                    ));
                                }
                            }
                            Ok(false) => {
                                local_failures.push(format!(
                                    "iter {iter_idx} step {step_idx}: Alive `{key}` returned Ok(false) on tombstone"
                                ));
                            }
                            Err(err) => {
                                local_failures.push(format!(
                                    "iter {iter_idx} step {step_idx}: tombstone_input failed on `{key}`: {err}"
                                ));
                            }
                        }
                    }
                }
                // 9: Evict tombstoned payloads and verify ledger preservation
                _ => {
                    let evicted = graph.evict_tombstoned_payloads();
                    stats.payload_evictions += evicted;
                    for tk in &tombstoned_keys {
                        if graph.get_payload(tk).is_some() {
                            local_failures.push(format!(
                                "iter {iter_idx} step {step_idx}: tombstoned payload not evicted for `{tk}`"
                            ));
                        }
                        if graph.lifecycle(tk) != Some(EntityLifecycle::Tombstoned) {
                            local_failures.push(format!(
                                "iter {iter_idx} step {step_idx}: eviction erased tombstone ledger for `{tk}`"
                            ));
                        }
                    }
                    for ak in alive_texts.keys() {
                        if graph.get_payload(ak).is_none() {
                            local_failures.push(format!(
                                "iter {iter_idx} step {step_idx}: eviction dropped Alive payload for `{ak}`"
                            ));
                        }
                    }
                }
            }

            // Verify 100% from-scratch equivalence after every single step.
            last_outputs = check_from_scratch_equivalence(
                &mut graph,
                stats,
                invariant_counts,
                equiv_ok,
                &mut local_failures,
                iter_idx,
                step_idx,
            );
        }

        (graph, last_outputs, local_failures)
    }));

    match res {
        Ok((graph, (out_pair, out_all, out_neg), local_failures)) => {
            stats.sequences_tested += 1;
            bump_invariant(invariant_counts, "btree_zero_panic");
            failures.extend(local_failures);

            digest.update_str("inc:seq");
            digest.update_u64(graph.rev());
            digest.update_str(&out_pair);
            digest.update_str(&out_all);
            digest.update_str(&out_neg);
            for (k, &state) in graph.entity_lifecycle() {
                digest.update_str(k);
                digest.update_u64(match state {
                    EntityLifecycle::Alive => 1,
                    EntityLifecycle::Tombstoned => 2,
                });
            }
        }
        Err(_) => {
            *panic_count += 1;
            *equiv_ok = false;
            failures.push(format!(
                "IncrementalCausalGraph panicked on iteration {iter_idx}"
            ));
        }
    }
}

fn fuzz_token_aware_iteration(
    rng: &mut Xorshift64,
    iter_idx: usize,
    stats: &mut TokenAwareFuzzStats,
    invariant_counts: &mut BTreeMap<String, usize>,
    digest: &mut TranscriptDigest,
    panic_count: &mut usize,
    failures: &mut Vec<String>,
) {
    const TYPE_NAMES: [&str; 8] = [
        "Order", "Ledger", "Policy", "Quota", "Vault", "Route", "Epoch", "Token",
    ];

    let alias = format!("m{}", rng.next_usize(8));
    let ty = TYPE_NAMES[rng.next_usize(TYPE_NAMES.len())];
    let needle = format!("{alias}.{ty}");
    let replacement = format!("{alias}__{ty}__v{iter_idx}");

    let segments = 5 + rng.next_usize(8); // 5..=12 segments
    let mut src = String::new();
    let mut expected = String::new();
    let mut active_count = 0usize;
    let mut decoy_comment_str = 0usize;
    let mut decoy_boundary = 0usize;

    for seg in 0..segments {
        match rng.next_usize(7) {
            // Active standalone qualified identifier in code context
            0 | 1 => {
                let prefix = match seg % 3 {
                    0 => format!("let v{seg}: "),
                    1 => format!("fn f{seg}(x: "),
                    _ => format!("type T{seg} = "),
                };
                let suffix = match seg % 3 {
                    0 => ";\n",
                    1 => ") -> Bool;\n",
                    _ => ";\n",
                };
                src.push_str(&prefix);
                src.push_str(&needle);
                src.push_str(suffix);

                expected.push_str(&prefix);
                expected.push_str(&replacement);
                expected.push_str(suffix);
                active_count += 1;
            }
            // Double-quoted string literal decoy (including escaped quotes)
            2 => {
                let piece = format!("let s{seg} = \"msg \\\"{needle}\\\" {needle}\";\n");
                src.push_str(&piece);
                expected.push_str(&piece);
                decoy_comment_str += 1;
            }
            // Single-line comment decoy
            3 => {
                let piece = format!("// comment referencing {needle} safely\n");
                src.push_str(&piece);
                expected.push_str(&piece);
                decoy_comment_str += 1;
            }
            // Block comment decoy
            4 => {
                let piece = format!("/* block {needle} comment */ let k{seg} = 1;\n");
                src.push_str(&piece);
                expected.push_str(&piece);
                decoy_comment_str += 1;
            }
            // Prefix boundary decoy (`pre_alias.Type`)
            5 => {
                let piece = format!("let p{seg}: pre_{needle};\n");
                src.push_str(&piece);
                expected.push_str(&piece);
                decoy_boundary += 1;
            }
            // Suffix boundary decoy (`alias.Type_ext`)
            _ => {
                let piece = format!("let q{seg}: {needle}_ext;\n");
                src.push_str(&piece);
                expected.push_str(&piece);
                decoy_boundary += 1;
            }
        }
    }

    let res = catch_unwind(AssertUnwindSafe(|| {
        let detected_before = contains_ident_token_aware(&src, &needle);
        let replaced = replace_qualified_ident_token_aware(&src, &needle, &replacement);
        let detected_needle_after = contains_ident_token_aware(&replaced, &needle);
        let detected_repl_after = contains_ident_token_aware(&replaced, &replacement);
        let idempotent = replace_qualified_ident_token_aware(&replaced, &needle, &replacement);
        (
            detected_before,
            replaced,
            detected_needle_after,
            detected_repl_after,
            idempotent,
        )
    }));

    match res {
        Ok((detected_before, replaced, detected_needle_after, detected_repl_after, idempotent)) => {
            stats.instances_tested += 1;
            stats.active_occurrences_replaced += active_count;
            stats.comment_and_string_decoys_preserved += decoy_comment_str;
            stats.boundary_decoys_preserved += decoy_boundary;
            bump_invariant(invariant_counts, "token_aware_zero_panic");

            let expect_present = active_count > 0;
            if detected_before != expect_present {
                failures.push(format!(
                    "iter {iter_idx}: contains_ident_token_aware before mismatch (got {detected_before}, expected {expect_present})"
                ));
            } else if replaced != expected {
                failures.push(format!(
                    "iter {iter_idx}: token-aware replacement mismatch for `{needle}`"
                ));
            } else if detected_needle_after {
                failures.push(format!(
                    "iter {iter_idx}: `{needle}` still detected after replacement"
                ));
            } else if detected_repl_after != expect_present {
                failures.push(format!(
                    "iter {iter_idx}: replacement `{replacement}` detection mismatch after rewrite"
                ));
            } else if idempotent != replaced {
                failures.push(format!(
                    "iter {iter_idx}: token-aware replacement is not idempotent"
                ));
            } else {
                bump_invariant(invariant_counts, "token_aware_exact_rewrite");
            }

            digest.update_str("tok:iter");
            digest.update_str(&needle);
            digest.update_str(&replaced);
            digest.update_u64(active_count as u64);
        }
        Err(_) => {
            *panic_count += 1;
            failures.push(format!(
                "token-aware identifier rewrite panicked on iteration {iter_idx}"
            ));
        }
    }
}

fn execute_single_campaign(seed: u64, iterations: usize) -> SingleRunOutcome {
    let mut rng = Xorshift64::new(seed);
    let mut digest = TranscriptDigest::new();
    let mut smt = SmtFuzzStats::default();
    let mut incremental = IncrementalFuzzStats::default();
    let mut token_aware = TokenAwareFuzzStats::default();
    let mut invariant_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures: Vec<String> = Vec::new();
    let mut panic_count = 0usize;
    let mut incremental_equivalence_verified = true;

    digest.update_u64(seed);
    digest.update_u64(iterations as u64);

    for iter_idx in 0..iterations {
        fuzz_smt_iteration(
            &mut rng,
            iter_idx,
            &mut smt,
            &mut invariant_counts,
            &mut digest,
            &mut panic_count,
            &mut failures,
        );
        fuzz_incremental_iteration(
            &mut rng,
            iter_idx,
            &mut incremental,
            &mut invariant_counts,
            &mut digest,
            &mut panic_count,
            &mut incremental_equivalence_verified,
            &mut failures,
        );
        fuzz_token_aware_iteration(
            &mut rng,
            iter_idx,
            &mut token_aware,
            &mut invariant_counts,
            &mut digest,
            &mut panic_count,
            &mut failures,
        );
    }

    SingleRunOutcome {
        panic_count,
        incremental_equivalence_verified,
        digest: digest.to_hex(),
        smt,
        incremental,
        token_aware,
        invariant_counts,
        failures,
    }
}

/// Runs a Stage 17 structured deterministic conformance & property fuzz campaign.
///
/// Generates `iterations` structured random SMT difference-constraint instances,
/// random `BTree` incremental edit/tombstone sequences, and random token-aware
/// cross-file identifier rewriting instances, executing the full campaign twice
/// with the same `seed` and asserting:
/// 1. Zero panics across all subsystems.
/// 2. 100% bit-exact from-scratch equivalence for every incremental edit/tombstone step.
/// 3. Exact bit-for-bit deterministic replay across both runs with the same seed.
pub fn run_deterministic_fuzz_campaign(seed: u64, iterations: usize) -> FuzzCampaignReport {
    let run1 = execute_single_campaign(seed, iterations);
    let run2 = execute_single_campaign(seed, iterations);

    let deterministic_replay_verified = run1 == run2;
    let total_panics = run1.panic_count.saturating_add(run2.panic_count);
    let incremental_equivalence_verified =
        run1.incremental_equivalence_verified && run2.incremental_equivalence_verified;

    let mut failures = run1.failures;
    if !deterministic_replay_verified {
        failures.push(format!(
            "deterministic replay mismatch for seed {seed}: run1={} vs run2={}",
            run1.digest, run2.digest
        ));
    }

    let passed = total_panics == 0
        && incremental_equivalence_verified
        && deterministic_replay_verified
        && failures.is_empty();

    let report = FuzzCampaignReport {
        schema: CONFORMANCE_HARNESS_SCHEMA.to_owned(),
        seed,
        iterations,
        passed,
        panic_count: total_panics,
        incremental_equivalence_verified,
        deterministic_replay_verified,
        run1_digest: run1.digest,
        run2_digest: run2.digest,
        smt: run1.smt,
        incremental: run1.incremental,
        token_aware: run1.token_aware,
        invariant_counts: run1.invariant_counts,
        failures,
    };

    assert_eq!(
        report.panic_count, 0,
        "Stage 17 conformance fuzz campaign encountered panics: {:?}",
        report.failures
    );
    assert!(
        report.incremental_equivalence_verified,
        "Stage 17 conformance fuzz campaign violated from-scratch incremental equivalence: {:?}",
        report.failures
    );
    assert!(
        report.deterministic_replay_verified,
        "Stage 17 conformance fuzz campaign violated deterministic replay: run1={} vs run2={}",
        report.run1_digest, report.run2_digest
    );
    assert!(
        report.passed,
        "Stage 17 conformance fuzz campaign failed invariants: {:?}",
        report.failures
    );

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xorshift64_is_deterministic_and_handles_zero_seed() {
        let mut a = Xorshift64::new(0);
        let mut b = Xorshift64::new(0);
        let seq_a: Vec<u64> = (0..16).map(|_| a.next_u64()).collect();
        let seq_b: Vec<u64> = (0..16).map(|_| b.next_u64()).collect();
        assert_eq!(seq_a, seq_b);
        assert!(seq_a.iter().all(|&v| v != 0));
    }

    #[test]
    fn stage17_deterministic_fuzz_campaign_passes_and_replays_identically() {
        let report = run_deterministic_fuzz_campaign(0x5EED_0017_2026_u64, 48);
        assert!(report.passed);
        assert_eq!(report.panic_count, 0);
        assert!(report.incremental_equivalence_verified);
        assert!(report.deterministic_replay_verified);
        assert_eq!(report.run1_digest, report.run2_digest);
        assert_eq!(report.smt.instances_tested, 48);
        assert_eq!(report.incremental.sequences_tested, 48);
        assert_eq!(report.token_aware.instances_tested, 48);
        assert!(report.incremental.from_scratch_checks > 0);
    }

    #[test]
    fn stage17_distinct_seeds_produce_distinct_transcripts() {
        let r1 = run_deterministic_fuzz_campaign(101, 16);
        let r2 = run_deterministic_fuzz_campaign(202, 16);
        assert_ne!(r1.run1_digest, r2.run1_digest);
    }
}
