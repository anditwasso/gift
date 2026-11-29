// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use super::in_memory::InMemorySmtWorker;
use super::protocol::validate_smt_inputs;
use super::subprocess::SubprocessWorker;
use super::types::{
    MarcoEnumResult, MarcoMusResult, NamedAssertion, SmtPoolError, SmtQueryResult, SmtWorkerConfig,
};

pub(super) enum WorkerBackend {
    Subprocess(SubprocessWorker),
    InMemory(InMemorySmtWorker),
}

impl WorkerBackend {
    fn execute_scoped(
        &mut self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        match self {
            Self::Subprocess(w) => w.execute_scoped(declarations, assertions),
            Self::InMemory(w) => w.execute_scoped(declarations, assertions),
        }
    }
}

/// Persistent SMT-LIB2 subprocess worker pool (supports Z3/cvc5 and optionally falls back to the in-memory solver when explicitly configured).
pub struct SmtWorkerPool {
    pub(super) config: SmtWorkerConfig,
    /// Persistent worker slots indexed by deterministic `worker_id` (`0..pool_size`); `None` marks a slot awaiting lazy respawn so failed rebuilds never permanently shrink pool capacity.
    pub(super) workers: Mutex<BTreeMap<usize, Option<WorkerBackend>>>,
    pub(super) using_fallback: bool,
}

impl SmtWorkerPool {
    /// Creates a persistent worker pool; falls back deterministically to the in-memory path only if the external binary is unavailable and `allow_in_memory_fallback` is explicitly enabled.
    pub fn new(config: SmtWorkerConfig) -> Result<Self, SmtPoolError> {
        config.validate()?;
        let mut workers: BTreeMap<usize, Option<WorkerBackend>> = BTreeMap::new();
        let mut using_fallback = false;

        for worker_id in 0..config.pool_size {
            if using_fallback {
                workers.insert(
                    worker_id,
                    Some(WorkerBackend::InMemory(InMemorySmtWorker::new(&config))),
                );
                continue;
            }
            match SubprocessWorker::spawn(&config) {
                Ok(worker) => {
                    workers.insert(worker_id, Some(WorkerBackend::Subprocess(worker)));
                }
                Err(err) => {
                    if config.allow_in_memory_fallback {
                        using_fallback = true;
                        workers.clear();
                        for id in 0..config.pool_size {
                            workers.insert(
                                id,
                                Some(WorkerBackend::InMemory(InMemorySmtWorker::new(&config))),
                            );
                        }
                        break;
                    }
                    return Err(err);
                }
            }
        }

        Ok(Self {
            config,
            workers: Mutex::new(workers),
            using_fallback,
        })
    }

    /// Explicitly constructs an in-memory fallback pool without probing or spawning external binaries (for offline deterministic tests).
    pub fn new_in_memory(config: SmtWorkerConfig) -> Result<Self, SmtPoolError> {
        config.validate()?;
        let mut workers: BTreeMap<usize, Option<WorkerBackend>> = BTreeMap::new();
        for worker_id in 0..config.pool_size {
            workers.insert(
                worker_id,
                Some(WorkerBackend::InMemory(InMemorySmtWorker::new(&config))),
            );
        }
        Ok(Self {
            config,
            workers: Mutex::new(workers),
            using_fallback: true,
        })
    }

    #[inline]
    pub const fn config(&self) -> &SmtWorkerConfig {
        &self.config
    }

    #[inline]
    pub const fn is_using_fallback(&self) -> bool {
        self.using_fallback
    }

    #[inline]
    pub const fn pool_size(&self) -> usize {
        self.config.pool_size
    }

    /// Checks out a persistent worker and executes `(check-sat)` / `(get-unsat-core)` / `(get-proof)` inside a `(push 1)` / `(pop 1)` scope.
    pub fn check_sat_scoped(
        &self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        validate_smt_inputs(declarations, assertions, self.config.max_sexpr_depth)?;

        let (worker_id, slot_opt) = {
            let mut guard = self
                .workers
                .lock()
                .map_err(|_| SmtPoolError::WorkerPoisoned)?;
            guard.pop_first().ok_or_else(|| {
                SmtPoolError::ProtocolError("worker pool is temporarily empty".to_owned())
            })?
        };

        let mut worker = match slot_opt {
            Some(w) => w,
            None => {
                if self.using_fallback {
                    WorkerBackend::InMemory(InMemorySmtWorker::new(&self.config))
                } else {
                    match SubprocessWorker::spawn(&self.config) {
                        Ok(w) => WorkerBackend::Subprocess(w),
                        Err(err) => {
                            if let Ok(mut guard) = self.workers.lock() {
                                guard.insert(worker_id, None);
                            }
                            return Err(err);
                        }
                    }
                }
            }
        };

        let result = worker.execute_scoped(declarations, assertions);

        let next_slot = if result.is_ok() {
            Some(worker)
        } else if self.using_fallback {
            Some(WorkerBackend::InMemory(InMemorySmtWorker::new(
                &self.config,
            )))
        } else {
            drop(worker);
            SubprocessWorker::spawn(&self.config)
                .ok()
                .map(WorkerBackend::Subprocess)
        };

        let mut guard = self
            .workers
            .lock()
            .map_err(|_| SmtPoolError::WorkerPoisoned)?;
        guard.insert(worker_id, next_slot);
        result
    }

    /// Executes a scoped SMT query and imports any returned Alethe proof into an
    /// independently verified Wall 2 `GFC1 v2` proof frame (fail-closed on timeout,
    /// `unknown`, missing proof, empty-step proof, or forged Alethe certificate).
    pub fn check_sat_and_verify_alethe(
        &self,
        declarations: &[String],
        assertions: &[NamedAssertion],
        strict: bool,
    ) -> Result<crate::alethe_to_gfc1::Gfc1ProofFrame, SmtPoolError> {
        let outcome = self.check_sat_scoped(declarations, assertions)?;
        match outcome {
            SmtQueryResult::Sat => Err(SmtPoolError::FormulaSatisfiable),
            SmtQueryResult::Unknown(reason) => {
                if self.config.timeout_ms == 0 || reason.to_ascii_lowercase().contains("timeout") {
                    Err(SmtPoolError::Timeout {
                        timeout_ms: self.config.timeout_ms,
                        detail: reason,
                    })
                } else {
                    Err(SmtPoolError::SolverUnknown(reason))
                }
            }
            SmtQueryResult::Unsat { alethe_proof, .. } => {
                let Some(proof_text) = alethe_proof else {
                    return Err(SmtPoolError::ProtocolError(
                        "unsat result missing Alethe proof certificate".to_owned(),
                    ));
                };
                let frame = crate::alethe_to_gfc1::translate_alethe_str(&proof_text, strict)
                    .map_err(|err| {
                        SmtPoolError::ProtocolError(format!(
                            "forged or invalid Alethe certificate rejected: {err}"
                        ))
                    })?;
                crate::alethe_to_gfc1::verify_gfc1_proof_frame(&frame, strict).map_err(|err| {
                    SmtPoolError::ProtocolError(format!(
                        "GFC1 v2 proof frame verification failed: {err}"
                    ))
                })?;
                Ok(frame)
            }
        }
    }

    /// Extracts a single Minimal Unsatisfiable Subset (MUS) using the MARCO algorithm.
    pub fn extract_mus_marco(
        &self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<MarcoMusResult, SmtPoolError> {
        let mut solver_queries = 0usize;
        let full_res = self.check_sat_scoped(declarations, assertions)?;
        solver_queries += 1;

        let (initial_core, mut last_proof) = match full_res {
            SmtQueryResult::Sat => return Err(SmtPoolError::FormulaSatisfiable),
            SmtQueryResult::Unknown(reason) => return Err(SmtPoolError::SolverUnknown(reason)),
            SmtQueryResult::Unsat {
                unsat_core,
                alethe_proof,
            } => (unsat_core, alethe_proof),
        };

        let label_index = build_assertion_label_index(assertions);
        let mut active: BTreeSet<usize> = if !initial_core.is_empty() {
            let filtered = resolve_core_indices(&initial_core, &label_index, None);
            if filtered.is_empty() {
                (0..assertions.len()).collect()
            } else {
                filtered
            }
        } else {
            (0..assertions.len()).collect()
        };

        let candidates: Vec<usize> = active.iter().copied().collect();
        for idx in candidates {
            if !active.remove(&idx) {
                continue;
            }
            let sub = collect_subset(assertions, &active);
            let res = self.check_sat_scoped(declarations, &sub)?;
            solver_queries += 1;
            match res {
                SmtQueryResult::Unsat {
                    unsat_core,
                    alethe_proof,
                } => {
                    if alethe_proof.is_some() {
                        last_proof = alethe_proof;
                    }
                    if !unsat_core.is_empty() {
                        let tightened =
                            resolve_core_indices(&unsat_core, &label_index, Some(&active));
                        if !tightened.is_empty() {
                            active = tightened;
                        }
                    }
                }
                SmtQueryResult::Sat => {
                    active.insert(idx);
                }
                SmtQueryResult::Unknown(reason) => {
                    return Err(SmtPoolError::SolverUnknown(reason));
                }
            }
        }

        let mut mus_labels = Vec::with_capacity(active.len());
        for &i in &active {
            if let Some(a) = assertions.get(i) {
                mus_labels.push(a.label.clone());
            }
        }

        Ok(MarcoMusResult {
            mus_labels,
            alethe_proof: last_proof,
            solver_queries,
        })
    }

    /// Full MARCO power-set lattice exploration: enumerates up to `max_muses` distinct MUSes and corresponding MCSes.
    pub fn extract_all_muses_marco(
        &self,
        declarations: &[String],
        assertions: &[NamedAssertion],
        max_muses: usize,
    ) -> Result<MarcoEnumResult, SmtPoolError> {
        let n = assertions.len();
        let label_index = build_assertion_label_index(assertions);
        let mut map = MarcoPowerSetMap::new(n);
        let mut muses = Vec::with_capacity(max_muses.min(16));
        let mut mcses = Vec::new();
        let mut solver_queries = 0usize;

        while muses.len() < max_muses {
            let Some(mut seed) = map.next_maximal_unexplored_seed() else {
                break;
            };
            let sub = collect_subset(assertions, &seed);
            let res = self.check_sat_scoped(declarations, &sub)?;
            solver_queries += 1;

            match res {
                SmtQueryResult::Unsat { unsat_core, .. } => {
                    if !unsat_core.is_empty() {
                        let tightened =
                            resolve_core_indices(&unsat_core, &label_index, Some(&seed));
                        if !tightened.is_empty() {
                            seed = tightened;
                        }
                    }
                    // Shrink seed to an exact MUS (in-place O(log N) rollback, avoiding BTreeSet clone)
                    let items: Vec<usize> = seed.iter().copied().collect();
                    for idx in items {
                        if !seed.remove(&idx) {
                            continue;
                        }
                        let trial_sub = collect_subset(assertions, &seed);
                        let trial_res = self.check_sat_scoped(declarations, &trial_sub)?;
                        solver_queries += 1;
                        match trial_res {
                            SmtQueryResult::Unsat { .. } => {}
                            SmtQueryResult::Sat => {
                                seed.insert(idx);
                            }
                            SmtQueryResult::Unknown(reason) => {
                                return Err(SmtPoolError::SolverUnknown(reason));
                            }
                        }
                    }
                    map.block_up(&seed);
                    let mut labels = Vec::with_capacity(seed.len());
                    for &i in &seed {
                        if let Some(a) = assertions.get(i) {
                            labels.push(a.label.clone());
                        }
                    }
                    muses.push(labels);
                }
                SmtQueryResult::Sat => {
                    // Grow seed to an exact MSS (in-place O(log N) rollback, avoiding BTreeSet clone)
                    for idx in 0..n {
                        if !seed.insert(idx) {
                            continue;
                        }
                        let trial_sub = collect_subset(assertions, &seed);
                        let trial_res = self.check_sat_scoped(declarations, &trial_sub)?;
                        solver_queries += 1;
                        match trial_res {
                            SmtQueryResult::Sat => {}
                            SmtQueryResult::Unsat { .. } => {
                                seed.remove(&idx);
                            }
                            SmtQueryResult::Unknown(reason) => {
                                return Err(SmtPoolError::SolverUnknown(reason));
                            }
                        }
                    }
                    map.block_down(&seed);
                    let mut mcs_labels = Vec::with_capacity(n.saturating_sub(seed.len()));
                    for i in 0..n {
                        if !seed.contains(&i)
                            && let Some(a) = assertions.get(i)
                        {
                            mcs_labels.push(a.label.clone());
                        }
                    }
                    mcses.push(mcs_labels);
                }
                SmtQueryResult::Unknown(reason) => {
                    return Err(SmtPoolError::SolverUnknown(reason));
                }
            }
        }

        Ok(MarcoEnumResult {
            muses,
            mcses,
            solver_queries,
        })
    }
}

/// Builds an O(log N) inverted index from assertion label to assertion index sets.
fn build_assertion_label_index(assertions: &[NamedAssertion]) -> BTreeMap<&str, Vec<usize>> {
    let mut index: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (idx, assertion) in assertions.iter().enumerate() {
        index.entry(assertion.label.as_str()).or_default().push(idx);
    }
    index
}

/// Maps unsat-core labels to assertion indices in O(|core| log N) via inverted-index lookups.
fn resolve_core_indices(
    unsat_core: &[String],
    label_index: &BTreeMap<&str, Vec<usize>>,
    scope: Option<&BTreeSet<usize>>,
) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for lbl in unsat_core {
        if let Some(indices) = label_index.get(lbl.as_str()) {
            for &idx in indices {
                if scope.is_none_or(|s| s.contains(&idx)) {
                    out.insert(idx);
                }
            }
        }
    }
    out
}

#[inline]
fn collect_subset(assertions: &[NamedAssertion], indices: &BTreeSet<usize>) -> Vec<NamedAssertion> {
    let mut out = Vec::with_capacity(indices.len());
    for &i in indices {
        if let Some(a) = assertions.get(i) {
            out.push(a.clone());
        }
    }
    out
}

/// MARCO power-set lattice blocking map maintaining upper-blocking MUS clauses and lower-blocking MSS clauses with O(log N) per-variable inverted indices.
struct MarcoPowerSetMap {
    n: usize,
    empty_clause_blocked: bool,
    /// `BlockUp(U)`: forbids any superset (at least one `u` in `U` must be false).
    blocked_supersets: Vec<BTreeSet<usize>>,
    /// Deduplication index for `BlockUp` clauses.
    blocked_supersets_dedup: BTreeSet<BTreeSet<usize>>,
    /// Variable ID -> `BlockUp` clause IDs referencing that variable (for O(log N) incremental consistency checks).
    superset_by_var: BTreeMap<usize, Vec<usize>>,
    /// `BlockDown(S)`: forbids any subset (at least one `i` not in `S` must be true).
    blocked_subsets: Vec<BTreeSet<usize>>,
    /// Deduplication index for `BlockDown` complement clauses.
    blocked_subsets_dedup: BTreeSet<BTreeSet<usize>>,
    /// Variable ID -> `BlockDown` complement clause IDs referencing that variable (for O(log N) incremental consistency checks).
    subset_by_var: BTreeMap<usize, Vec<usize>>,
}

impl MarcoPowerSetMap {
    fn new(n: usize) -> Self {
        Self {
            n,
            empty_clause_blocked: false,
            blocked_supersets: Vec::new(),
            blocked_supersets_dedup: BTreeSet::new(),
            superset_by_var: BTreeMap::new(),
            blocked_subsets: Vec::new(),
            blocked_subsets_dedup: BTreeSet::new(),
            subset_by_var: BTreeMap::new(),
        }
    }

    fn block_up(&mut self, mus: &BTreeSet<usize>) {
        if mus.is_empty() {
            self.empty_clause_blocked = true;
            return;
        }
        if !self.blocked_supersets_dedup.contains(mus) {
            let clause_id = self.blocked_supersets.len();
            for &var in mus {
                self.superset_by_var.entry(var).or_default().push(clause_id);
            }
            self.blocked_supersets_dedup.insert(mus.clone());
            self.blocked_supersets.push(mus.clone());
        }
    }

    fn block_down(&mut self, mss: &BTreeSet<usize>) {
        let complement: BTreeSet<usize> = (0..self.n).filter(|i| !mss.contains(i)).collect();
        if complement.is_empty() {
            self.empty_clause_blocked = true;
            return;
        }
        if !self.blocked_subsets_dedup.contains(&complement) {
            let clause_id = self.blocked_subsets.len();
            for &var in &complement {
                self.subset_by_var.entry(var).or_default().push(clause_id);
            }
            self.blocked_subsets_dedup.insert(complement.clone());
            self.blocked_subsets.push(complement);
        }
    }

    /// Deterministically backtracks to find a maximal unexplored seed (preferring `true` assignments for fast top-down convergence to a MUS).
    fn next_maximal_unexplored_seed(&self) -> Option<BTreeSet<usize>> {
        if self.empty_clause_blocked {
            return None;
        }
        let mut assignment = vec![None; self.n];
        if self.search_seed(0, &mut assignment) {
            let seed = assignment
                .iter()
                .enumerate()
                .filter_map(|(idx, val)| if *val == Some(true) { Some(idx) } else { None })
                .collect();
            Some(seed)
        } else {
            None
        }
    }

    fn search_seed(&self, pos: usize, assignment: &mut [Option<bool>]) -> bool {
        if pos == self.n {
            return true;
        }
        // Prefer `true` first to obtain a maximal unexplored seed (checking only `BlockUp` clauses touching `pos`).
        if let Some(slot) = assignment.get_mut(pos) {
            *slot = Some(true);
        }
        if self.is_consistent_after_true(pos, assignment) && self.search_seed(pos + 1, assignment) {
            return true;
        }
        // Backtrack to `false` (checking only `BlockDown` complement clauses touching `pos`).
        if let Some(slot) = assignment.get_mut(pos) {
            *slot = Some(false);
        }
        if self.is_consistent_after_false(pos, assignment) && self.search_seed(pos + 1, assignment)
        {
            return true;
        }
        if let Some(slot) = assignment.get_mut(pos) {
            *slot = None;
        }
        false
    }

    #[inline]
    fn is_consistent_after_true(&self, var: usize, assignment: &[Option<bool>]) -> bool {
        let Some(clause_ids) = self.superset_by_var.get(&var) else {
            return true;
        };
        for &cid in clause_ids {
            if let Some(clause) = self.blocked_supersets.get(cid)
                && clause
                    .iter()
                    .all(|&idx| assignment.get(idx).copied().flatten() == Some(true))
            {
                return false;
            }
        }
        true
    }

    #[inline]
    fn is_consistent_after_false(&self, var: usize, assignment: &[Option<bool>]) -> bool {
        let Some(clause_ids) = self.subset_by_var.get(&var) else {
            return true;
        };
        for &cid in clause_ids {
            if let Some(complement) = self.blocked_subsets.get(cid)
                && complement
                    .iter()
                    .all(|&idx| assignment.get(idx).copied().flatten() == Some(false))
            {
                return false;
            }
        }
        true
    }
}
