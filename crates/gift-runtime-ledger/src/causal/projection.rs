// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
//! Pass-5 Glitch-Free Topological Causal UI DAG & Zero-ABA Generational Arena.
//!
//! 1:1 aligned with Lean 4 `Gift12_CausalUiPass5AndGrammarLL2.lean`:
//! - Part 1 (`CausalUI`): `CausalUiDag` with rank-sorted single-pass topological
//!   evaluation (`evalTopo_glitch_free`, `glitch_free_unique`,
//!   `evalTopo_order_independent`, `single_pass_exact_once`).
//! - Part 2 (`ArenaABA`): `GenArena<T>` / `GenKey` (and typed `Key<T>`) with
//!   monotonic generation stamps and deterministic slot recycling
//!   (`get_allocFresh`, `free_live_advances_gen`, `arena_zero_aba`,
//!   `realloc_after_free_strict_gen`, `free_preserves_other_slot`).
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, strictly `BTreeMap`/`BTreeSet`,
//! zero floating-point arithmetic.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

// ============================================================================
// PART 1: Zero-ABA Generational Arena (`GenArena<T>`, `GenKey`, `Key<T>`)
// ============================================================================

/// A generational handle indexing into a `GenArena<T>`.
///
/// Mirrors Lean 4 `Gift12.ArenaABA.Key { idx : Nat, gen : Nat }`.
/// Note: Rust 2024 reserves `gen` as a keyword, so the field uses raw identifier
/// `r#gen` (serialized as `"gen"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GenKey {
    pub idx: usize,
    #[serde(rename = "gen")]
    pub r#gen: u64,
}

impl GenKey {
    /// Constructs a `GenKey` from a slot index and generation stamp.
    pub const fn new(idx: usize, generation: u64) -> Self {
        Self {
            idx,
            r#gen: generation,
        }
    }

    /// Returns the monotonic generation stamp of this key.
    pub const fn generation(self) -> u64 {
        self.r#gen
    }
}

/// Phantom-typed generational key wrapping `GenKey` for `Arena<T>` / `Key<T>` API parity.
pub struct Key<T> {
    pub raw: GenKey,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Key<T> {
    /// Wraps a raw `GenKey` with a phantom payload type `T`.
    pub const fn from_raw(raw: GenKey) -> Self {
        Self {
            raw,
            _marker: PhantomData,
        }
    }

    /// Returns the underlying slot index.
    pub const fn idx(self) -> usize {
        self.raw.idx
    }

    /// Returns the underlying generation stamp.
    pub const fn generation(self) -> u64 {
        self.raw.r#gen
    }
}

impl<T> Clone for Key<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Key<T> {}

impl<T> PartialEq for Key<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for Key<T> {}

impl<T> PartialOrd for Key<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Key<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> Hash for Key<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T> fmt::Debug for Key<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Key")
            .field("idx", &self.raw.idx)
            .field("gen", &self.raw.r#gen)
            .finish()
    }
}

/// A generational arena slot storing a monotonic generation stamp and optional payload.
///
/// Mirrors Lean 4 `Gift12.ArenaABA.Slot`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot<T> {
    #[serde(rename = "gen")]
    pub r#gen: u64,
    pub val: Option<T>,
}

/// Error returned by fallible `GenArena` operations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArenaError {
    /// Slot generation stamp reached `u64::MAX` and cannot advance monotonically without ABA wraparound.
    GenerationOverflow { idx: usize, generation: u64 },
}

impl fmt::Display for ArenaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GenerationOverflow { idx, generation } => write!(
                f,
                "generation stamp overflow at slot {idx} (gen={generation})"
            ),
        }
    }
}

impl std::error::Error for ArenaError {}

/// Zero-ABA generational arena with deterministic `BTreeSet`-backed slot recycling.
///
/// Mirrors Lean 4 `Gift12.ArenaABA.Arena`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenArena<T> {
    slots: Vec<Slot<T>>,
    free_slots: BTreeSet<usize>,
}

/// Type alias matching Lean 4 `Arena<T>` naming.
pub type Arena<T> = GenArena<T>;

impl<T> Default for GenArena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> GenArena<T> {
    /// Creates an empty generational arena.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_slots: BTreeSet::new(),
        }
    }

    /// Allocates `value`, deterministically recycling the lowest-index freed slot
    /// if available (preserving its strictly incremented generation stamp), or
    /// appending a brand-new slot with generation `0`.
    pub fn alloc(&mut self, value: T) -> GenKey {
        while let Some(idx) = self.free_slots.pop_first() {
            if let Some(slot) = self.slots.get_mut(idx) {
                debug_assert!(slot.val.is_none());
                slot.val = Some(value);
                return GenKey {
                    idx,
                    r#gen: slot.r#gen,
                };
            }
        }
        self.alloc_fresh(value)
    }

    /// Allocates a brand-new slot at the end of the arena with generation `0`.
    ///
    /// Mirrors Lean 4 `Gift12.ArenaABA.allocFresh`.
    pub fn alloc_fresh(&mut self, value: T) -> GenKey {
        let idx = self.slots.len();
        self.slots.push(Slot {
            r#gen: 0,
            val: Some(value),
        });
        GenKey { idx, r#gen: 0 }
    }

    /// Explicitly reallocates a freed slot at `idx` with `value`, preserving its
    /// strictly advanced generation stamp. Returns `None` if `idx` is out of bounds
    /// or currently occupied.
    ///
    /// Mirrors Lean 4 `Gift12.ArenaABA.realloc`.
    pub fn realloc_slot(&mut self, idx: usize, value: T) -> Option<GenKey> {
        let slot = self.slots.get_mut(idx)?;
        if slot.val.is_none() {
            self.free_slots.remove(&idx);
            slot.val = Some(value);
            Some(GenKey {
                idx,
                r#gen: slot.r#gen,
            })
        } else {
            None
        }
    }

    /// Safe generational lookup: returns `Some(&T)` iff `key.idx` is in bounds,
    /// the slot's current generation stamp equals `key.r#gen`, and the slot is occupied.
    ///
    /// Mirrors Lean 4 `Gift12.ArenaABA.get`.
    pub fn get(&self, key: GenKey) -> Option<&T> {
        let slot = self.slots.get(key.idx)?;
        if slot.r#gen == key.r#gen {
            slot.val.as_ref()
        } else {
            None
        }
    }

    /// Safe mutable generational lookup.
    pub fn get_mut(&mut self, key: GenKey) -> Option<&mut T> {
        let slot = self.slots.get_mut(key.idx)?;
        if slot.r#gen == key.r#gen {
            slot.val.as_mut()
        } else {
            None
        }
    }

    /// Frees the slot identified by `key` iff `key` is currently live:
    /// increments `slot.r#gen += 1`, clears `slot.val = None`, and inserts
    /// `key.idx` into the deterministic recycle set. Stale or double frees are
    /// no-ops returning `Ok(None)`. Returns `Err(ArenaError::GenerationOverflow)`
    /// without mutating the slot if `slot.r#gen == u64::MAX`.
    ///
    /// Mirrors Lean 4 `Gift12.ArenaABA.free`.
    pub fn free(&mut self, key: GenKey) -> Result<Option<T>, ArenaError> {
        let Some(slot) = self.slots.get_mut(key.idx) else {
            return Ok(None);
        };
        if slot.r#gen == key.r#gen && slot.val.is_some() {
            let next_gen = slot
                .r#gen
                .checked_add(1)
                .ok_or(ArenaError::GenerationOverflow {
                    idx: key.idx,
                    generation: slot.r#gen,
                })?;
            let removed = slot.val.take();
            slot.r#gen = next_gen;
            self.free_slots.insert(key.idx);
            Ok(removed)
        } else {
            Ok(None)
        }
    }

    /// Typed convenience wrapper around `alloc`.
    pub fn alloc_typed(&mut self, value: T) -> Key<T> {
        Key::from_raw(self.alloc(value))
    }

    /// Typed convenience wrapper around `get`.
    pub fn get_typed(&self, key: Key<T>) -> Option<&T> {
        self.get(key.raw)
    }

    /// Typed convenience wrapper around `free`.
    pub fn free_typed(&mut self, key: Key<T>) -> Result<Option<T>, ArenaError> {
        self.free(key.raw)
    }

    /// Returns `true` iff `key` currently refers to a live, occupied slot.
    ///
    /// Mirrors Lean 4 `Gift12.ArenaABA.IsLiveKey`.
    pub fn is_live(&self, key: GenKey) -> bool {
        self.slots
            .get(key.idx)
            .is_some_and(|s| s.r#gen == key.r#gen && s.val.is_some())
    }

    /// Returns the current generation stamp of slot `idx`, if in bounds.
    pub fn slot_gen(&self, idx: usize) -> Option<u64> {
        self.slots.get(idx).map(|s| s.r#gen)
    }

    /// Total number of allocated slots (occupied + recycled free slots).
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Number of currently occupied (live) slots.
    pub fn live_count(&self) -> usize {
        self.slots.len().saturating_sub(self.free_slots.len())
    }

    /// Number of freed slots waiting for deterministic recycling.
    pub fn free_slot_count(&self) -> usize {
        self.free_slots.len()
    }
}

// ============================================================================
// PART 2: Pass-5 Glitch-Free Topological Causal UI DAG (`CausalUiDag`)
// ============================================================================

/// Unique node identifier in a `CausalUiDag`.
///
/// Mirrors Lean 4 `Gift12.CausalUI.NodeId`.
pub type NodeId = usize;

/// Exact integer valuation map across reactive nodes (zero floats).
///
/// Mirrors Lean 4 `Gift12.CausalUI.State`.
pub type SignalState = BTreeMap<NodeId, i64>;

/// Pure, local, deterministic derived-node computation depending ONLY on its
/// declared dependencies (enforcing Lean 4 `ReactiveDAG.fn_local`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DerivedOp {
    /// `state[dep]`
    Identity(NodeId),
    /// `scale * state[dep] + offset`
    Affine {
        dep: NodeId,
        scale: i64,
        offset: i64,
    },
    /// `sum(state[d] for d in deps)`
    Sum(Vec<NodeId>),
    /// `state[lhs] - state[rhs]`
    Diff { lhs: NodeId, rhs: NodeId },
    /// `state[lhs] * state[rhs]`
    Mul { lhs: NodeId, rhs: NodeId },
    /// `offset + sum(weight * state[dep])`
    Linear {
        terms: Vec<(NodeId, i64)>,
        offset: i64,
    },
}

impl DerivedOp {
    /// Returns the deduplicated, canonically ordered set of declared dependencies.
    pub fn deps(&self) -> BTreeSet<NodeId> {
        let mut set = BTreeSet::new();
        match self {
            DerivedOp::Identity(d) => {
                set.insert(*d);
            }
            DerivedOp::Affine { dep, .. } => {
                set.insert(*dep);
            }
            DerivedOp::Sum(deps) => {
                for &d in deps {
                    set.insert(d);
                }
            }
            DerivedOp::Diff { lhs, rhs } | DerivedOp::Mul { lhs, rhs } => {
                set.insert(*lhs);
                set.insert(*rhs);
            }
            DerivedOp::Linear { terms, .. } => {
                for &(d, _) in terms {
                    set.insert(d);
                }
            }
        }
        set
    }

    /// Evaluates this derived expression purely from `state` using checked integer arithmetic.
    pub fn eval(&self, state: &SignalState) -> Result<i64, CausalDagError> {
        let read = |id: NodeId| -> Result<i64, CausalDagError> {
            state
                .get(&id)
                .copied()
                .ok_or(CausalDagError::UnknownNode(id))
        };
        match self {
            DerivedOp::Identity(d) => read(*d),
            DerivedOp::Affine { dep, scale, offset } => {
                let v = read(*dep)?;
                Ok(v.saturating_mul(*scale).saturating_add(*offset))
            }
            DerivedOp::Sum(deps) => {
                let mut acc: i64 = 0;
                for &d in deps {
                    acc = acc.saturating_add(read(d)?);
                }
                Ok(acc)
            }
            DerivedOp::Diff { lhs, rhs } => Ok(read(*lhs)?.saturating_sub(read(*rhs)?)),
            DerivedOp::Mul { lhs, rhs } => Ok(read(*lhs)?.saturating_mul(read(*rhs)?)),
            DerivedOp::Linear { terms, offset } => {
                let mut acc: i64 = *offset;
                for &(d, weight) in terms {
                    acc = acc.saturating_add(read(d)?.saturating_mul(weight));
                }
                Ok(acc)
            }
        }
    }
}

/// Classification of a node in `CausalUiDag`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeKind {
    /// Root input signal (rank 0, preserved verbatim during derived evaluation).
    Input,
    /// Derived reactive node (rank >= 1, evaluated once per transaction in topological order).
    Derived(DerivedOp),
}

/// Structural or evaluation error in `CausalUiDag`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CausalDagError {
    DuplicateNode(NodeId),
    UnknownNode(NodeId),
    MissingDependency { node: NodeId, dep: NodeId },
    CycleDetected { remaining_nodes: Vec<NodeId> },
    NotAnInputSignal(NodeId),
    InvalidTopoOrder(String),
}

/// Instrumented result of a single synchronous Pass-5 Causal UI transaction.
///
/// Mirrors Lean 4 `Gift12.CausalUI.evalTopoWithTrace` and `evalCount`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransactionReport {
    /// Final post-transaction valuation for every node.
    pub state: SignalState,
    /// Topological rank of every node (inputs = 0, derived >= 1).
    pub ranks: BTreeMap<NodeId, usize>,
    /// Exact sequence of derived nodes evaluated during the transaction.
    pub eval_trace: Vec<NodeId>,
    /// Exact per-node evaluation count during this transaction (1 for every derived node).
    pub eval_counts: BTreeMap<NodeId, usize>,
    /// Every value observed for each derived node during this transaction (length 1 = zero glitch).
    pub observed_values: BTreeMap<NodeId, Vec<i64>>,
}

/// Pass-5 Glitch-Free Topological Causal UI DAG.
///
/// Guarantees:
/// - Acyclicity (`rank[u] < rank[v]` for every edge `u -> v`),
/// - Single-pass optimality (`eval_counts[v] == 1` for every derived node `v`),
/// - Zero transient glitches (`observed_values[v].len() == 1` and post-transaction
///   state satisfies `IsGlitchFree`),
/// - Topological order independence (any rank-sorted duplicate-free order produces
///   the exact same unique fixpoint state).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalUiDag {
    nodes: BTreeMap<NodeId, NodeKind>,
    state: SignalState,
}

impl CausalUiDag {
    /// Creates an empty `CausalUiDag`.
    pub fn new() -> Self {
        Self {
            nodes: BTreeMap::new(),
            state: BTreeMap::new(),
        }
    }

    /// Constructs the canonical diamond reactive DAG:
    /// - `a`: Input signal initialized to `initial_a`
    /// - `b`: Derived `a + 1`
    /// - `c`: Derived `2 * a`
    /// - `d`: Derived `b + c`
    pub fn diamond(
        a: NodeId,
        b: NodeId,
        c: NodeId,
        d: NodeId,
        initial_a: i64,
    ) -> Result<Self, CausalDagError> {
        let mut dag = Self::new();
        dag.add_input(a, initial_a)?;
        dag.add_derived(
            b,
            DerivedOp::Affine {
                dep: a,
                scale: 1,
                offset: 1,
            },
        )?;
        dag.add_derived(
            c,
            DerivedOp::Affine {
                dep: a,
                scale: 2,
                offset: 0,
            },
        )?;
        dag.add_derived(d, DerivedOp::Sum(vec![b, c]))?;
        Ok(dag)
    }

    /// Registers a root input signal node with its initial integer value.
    pub fn add_input(&mut self, id: NodeId, initial: i64) -> Result<(), CausalDagError> {
        if self.nodes.contains_key(&id) {
            return Err(CausalDagError::DuplicateNode(id));
        }
        self.nodes.insert(id, NodeKind::Input);
        self.state.insert(id, initial);
        Ok(())
    }

    /// Registers a derived node with its pure local evaluation expression.
    pub fn add_derived(&mut self, id: NodeId, op: DerivedOp) -> Result<(), CausalDagError> {
        if self.nodes.contains_key(&id) {
            return Err(CausalDagError::DuplicateNode(id));
        }
        self.nodes.insert(id, NodeKind::Derived(op));
        self.state.insert(id, 0);
        Ok(())
    }

    /// Returns the current valuation map.
    pub fn state(&self) -> &SignalState {
        &self.state
    }

    /// Returns the current value of `id`, if registered.
    pub fn value(&self, id: NodeId) -> Option<i64> {
        self.state.get(&id).copied()
    }

    /// Computes exact topological ranks via deterministic Kahn's algorithm
    /// (`BTreeSet`-ordered ready queue). Rejects missing dependencies and cycles.
    ///
    /// Guarantees Lean 4 `ReactiveDAG.acyclic`: `u ∈ deps(v) => rank[u] < rank[v]`.
    pub fn compute_ranks(&self) -> Result<BTreeMap<NodeId, usize>, CausalDagError> {
        let mut indegree: BTreeMap<NodeId, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
        let mut node_deps: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();

        for (&id, kind) in &self.nodes {
            indegree.entry(id).or_insert(0);
            dependents.entry(id).or_default();
            match kind {
                NodeKind::Input => {
                    node_deps.insert(id, BTreeSet::new());
                }
                NodeKind::Derived(op) => {
                    let deps = op.deps();
                    for &dep in &deps {
                        if !self.nodes.contains_key(&dep) {
                            return Err(CausalDagError::MissingDependency { node: id, dep });
                        }
                        dependents.entry(dep).or_default().insert(id);
                    }
                    indegree.insert(id, deps.len());
                    node_deps.insert(id, deps);
                }
            }
        }

        let mut ready: BTreeSet<NodeId> = indegree
            .iter()
            .filter_map(|(&id, &deg)| if deg == 0 { Some(id) } else { None })
            .collect();

        let mut ranks: BTreeMap<NodeId, usize> = BTreeMap::new();
        while let Some(u) = ready.pop_first() {
            let rank_u = match self.nodes.get(&u) {
                Some(NodeKind::Input) => 0,
                Some(NodeKind::Derived(_)) => {
                    let deps = node_deps.get(&u).ok_or(CausalDagError::UnknownNode(u))?;
                    deps.iter()
                        .filter_map(|d| ranks.get(d).copied())
                        .max()
                        .map_or(1, |m| m + 1)
                }
                None => return Err(CausalDagError::UnknownNode(u)),
            };
            ranks.insert(u, rank_u);

            if let Some(children) = dependents.get(&u) {
                for &v in children {
                    let deg = indegree.get_mut(&v).ok_or(CausalDagError::UnknownNode(v))?;
                    *deg -= 1;
                    if *deg == 0 {
                        ready.insert(v);
                    }
                }
            }
        }

        if ranks.len() != self.nodes.len() {
            let remaining_nodes: Vec<NodeId> = self
                .nodes
                .keys()
                .copied()
                .filter(|id| !ranks.contains_key(id))
                .collect();
            return Err(CausalDagError::CycleDetected { remaining_nodes });
        }

        Ok(ranks)
    }

    /// Returns all derived nodes in canonical `(rank, node_id)` topological order.
    ///
    /// Guarantees both Lean 4 `RankSorted` and `Nodup`.
    pub fn topological_derived_order(&self) -> Result<Vec<NodeId>, CausalDagError> {
        let ranks = self.compute_ranks()?;
        let mut by_rank: BTreeMap<(usize, NodeId), ()> = BTreeMap::new();
        for (&id, kind) in &self.nodes {
            if matches!(kind, NodeKind::Derived(_)) {
                let rank = *ranks.get(&id).ok_or(CausalDagError::UnknownNode(id))?;
                by_rank.insert((rank, id), ());
            }
        }
        Ok(by_rank.into_keys().map(|(_, id)| id).collect())
    }

    /// Executes a synchronous, single-pass, glitch-free transaction applying `updates`
    /// to input signals and evaluating every derived node exactly once in topological
    /// rank order.
    pub fn eval_transaction(
        &mut self,
        updates: &BTreeMap<NodeId, i64>,
    ) -> Result<TransactionReport, CausalDagError> {
        let order = self.topological_derived_order()?;
        let report = self.eval_with_order(updates, &order)?;
        self.state = report.state.clone();
        Ok(report)
    }

    /// Purely evaluates a transaction under a caller-supplied topological `order`,
    /// verifying `Nodup`, completeness over derived nodes, and `RankSorted`.
    ///
    /// Useful for directly validating Lean 4 Corollary `evalTopo_order_independent`.
    pub fn eval_with_order(
        &self,
        updates: &BTreeMap<NodeId, i64>,
        order: &[NodeId],
    ) -> Result<TransactionReport, CausalDagError> {
        let ranks = self.compute_ranks()?;

        // Validate updates target only registered Input signals.
        let mut next_state = self.state.clone();
        for (&id, &val) in updates {
            match self.nodes.get(&id) {
                Some(NodeKind::Input) => {
                    next_state.insert(id, val);
                }
                Some(NodeKind::Derived(_)) => {
                    return Err(CausalDagError::NotAnInputSignal(id));
                }
                None => return Err(CausalDagError::UnknownNode(id)),
            }
        }

        // Validate `order` is Nodup, RankSorted, and covers all derived nodes.
        let expected_derived: BTreeSet<NodeId> = self
            .nodes
            .iter()
            .filter_map(|(&id, kind)| matches!(kind, NodeKind::Derived(_)).then_some(id))
            .collect();
        let mut seen = BTreeSet::new();
        let mut prev_rank: Option<usize> = None;
        for &id in order {
            if !expected_derived.contains(&id) {
                return Err(CausalDagError::InvalidTopoOrder(format!(
                    "node {id} is not a derived node"
                )));
            }
            if !seen.insert(id) {
                return Err(CausalDagError::InvalidTopoOrder(format!(
                    "duplicate node {id} in topological order"
                )));
            }
            let r = *ranks.get(&id).ok_or(CausalDagError::UnknownNode(id))?;
            if let Some(pr) = prev_rank
                && r < pr
            {
                return Err(CausalDagError::InvalidTopoOrder(format!(
                    "rank inversion at node {id}: rank {r} < previous rank {pr}"
                )));
            }
            prev_rank = Some(r);
        }
        if seen != expected_derived {
            return Err(CausalDagError::InvalidTopoOrder(
                "topological order omits one or more derived nodes".to_string(),
            ));
        }

        // Single-pass synchronous evaluation (`evalTopoWithTrace`).
        let mut eval_trace = Vec::with_capacity(order.len());
        let mut eval_counts: BTreeMap<NodeId, usize> = BTreeMap::new();
        let mut observed_values: BTreeMap<NodeId, Vec<i64>> = BTreeMap::new();

        for &id in order {
            let op = match self.nodes.get(&id) {
                Some(NodeKind::Derived(op)) => op,
                Some(NodeKind::Input) => {
                    return Err(CausalDagError::InvalidTopoOrder(format!(
                        "node {id} is not a derived node"
                    )));
                }
                None => return Err(CausalDagError::UnknownNode(id)),
            };
            let val = op.eval(&next_state)?;
            next_state.insert(id, val);
            eval_trace.push(id);
            *eval_counts.entry(id).or_insert(0) += 1;
            observed_values.entry(id).or_default().push(val);
        }

        Ok(TransactionReport {
            state: next_state,
            ranks,
            eval_trace,
            eval_counts,
            observed_values,
        })
    }

    /// Checks Lean 4 `Gift12.CausalUI.IsGlitchFree`:
    /// 1. Every input signal retains its pre-transaction value from `input_snapshot`.
    /// 2. Every derived node equals its expression evaluated on the FINAL `state`.
    pub fn is_glitch_free(&self, input_snapshot: &SignalState, state: &SignalState) -> bool {
        for (&id, kind) in &self.nodes {
            match kind {
                NodeKind::Input => {
                    if input_snapshot.get(&id) != state.get(&id) {
                        return false;
                    }
                }
                NodeKind::Derived(op) => {
                    let Ok(expected) = op.eval(state) else {
                        return false;
                    };
                    if state.get(&id).copied() != Some(expected) {
                        return false;
                    }
                }
            }
        }
        true
    }
}
