// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(CONC-STRUCTURED-50DIM)

//! P-1 Structured Concurrency, Bounded Backpressure, Static Lock-Order &
//! Zero-Cost Scheduler Target Switch (`p1_structured_concurrency`).
//!
//! `@spec(CONC-STRUCTURED-50DIM)` — Wave Z Track 1 covering orthogonal
//! dimensions `#11` through `#14` with **+0 new language keywords**,
//! `#![forbid(unsafe_code)]`, strictly deterministic `BTreeMap`/`BTreeSet`
//! structures, and zero floating-point arithmetic.
//!
//! # World-SOTA Minimal Pareto-Optimal Designs (`#11`–`#14`)
//!
//! Every dimension follows Gift's **Selective Control** law: humans declare
//! only irreducible domain intent (timeout scopes, finite capacities, resource
//! acquisitions, and deployment target in `gift.toml`), while the compiler
//! synthesizes all mechanical concurrency plumbing.
//!
//! ## Dimension `#11`: Structured Cancellation & Async-Drop Finalizer Lowering
//!
//!   **Intent surface (+0 keywords)**: Existing `within <dur> { ... }` scopes
//!   and linear leases (`std/task.gift` `NurseryScope`, `CancellationToken`).
//!
//!   **Pareto frontier**: Ad-hoc `Drop` cannot await async release, and
//!   unstructured `select!` drops corrupt partial side effects; manual
//!   `try/finally` async coloring adds syntax tax. Lowering every `within`
//!   scope and its acquired leases into a static reverse-acquisition (LIFO)
//!   chain of [`UnmaskableFinalizer`] `PersistedCps` states achieves:
//!
//!   Zero leaked leases or orphaned child tasks on `Cancel` or `Fail`.
//!
//!   Unmaskable cleanup execution bounded by an explicit `drain_budget_ms`
//!      (escalating to `OutcomeSeverity::Halt` only on drain budget overrun).
//!
//!   Strict preservation of the 4-way recovery lattice
//!      (`Ok(0) < Fail(1) < Cancel(2) < Halt(3)`), preventing cleanup from
//!      downgrading uncertain `Cancel`/`Halt` states into retryable `Ok`/`Fail`.
//!
//! ## Dimension `#12`: Credit-Based Bounded Backpressure
//!
//!   **Intent surface (+0 keywords)**: Existing `std/stream.gift` finite
//!   `max_in_flight` capacities and `BackpressureMode` (`Block`, `DropNewest`,
//!   `RouteDeadLetter`).
//!
//!   **Pareto frontier**: Unbounded push queues cause OOM collapse under burst
//!   load; runtime-only semaphores risk permit leaks. Static pull-based linear
//!   [`CreditToken`] conservation (`granted + in_flight == capacity` with
//!   `capacity > 0`) plus acyclic demand verification across
//!   [`BoundedStreamGraph`] achieves:
//!
//!   Zero unbounded queues anywhere in the stream topology.
//!
//!   Exact compile-time memory ceiling (`sum(capacity * max_chunk_bytes)`).
//!
//!   Zero credit-wait deadlocks across blocking edges via deterministic
//!      topological ordering.
//!
//! ## Dimension `#13`: Static Lock-Order Partial Order & Starvation Guard
//!
//!   **Intent surface (+0 keywords)**: Ordinary resource/lock acquisitions
//!   with zero manual lock-rank annotations.
//!
//!   **Pareto frontier**: Runtime deadlock detection fails only in production,
//!   while manual numeric lock levels force brittle global renumbering. Static
//!   directed-graph cycle analysis over [`LockHierarchyGraph`]
//!   (`E-CONC-LOCK-ORDER-CYCLE`) proves deadlock freedom for all static
//!   acquisition orders in `O((V + E) log V)` with exact cycle witnesses,
//!   paired with [`FifoFuelPolicy`] (bounded quantum fuel + monotonic FIFO
//!   tickets) to guarantee starvation-free scheduling under contention.
//!
//! ## Dimension `#14`: Zero-Cost `PersistedCps` Scheduler Target Switch
//!
//!   **Intent surface (+0 keywords)**: A single `[runtime] scheduler = "..."`
//!   entry in `gift.toml`; Gift source code stays 100% executor-agnostic.
//!
//!   **Pareto frontier**: Trait-object executors (`Box<dyn Future>`) impose
//!   heap allocation and vtable overhead incompatible with `#![no_std]` 16 KiB
//!   embedded targets and break DST replay. Compile-time monomorphization of
//!   verified `PersistedCps` state machines onto [`SchedulerTarget`]
//!   (`TokioWorkStealing`, `DstDeterministic`, `EmbassyNoStd`) via
//!   [`emit_scheduler_binding`] yields zero dynamic dispatch, zero runtime
//!   target branches, and identical state-machine semantics across cloud,
//!   deterministic simulation, and embedded firmware.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fmt::Write as _;

// ============================================================================
// Diagnostic Error Codes
// ============================================================================

/// Finalizer lacks a strictly positive drain budget (`drain_budget_ms == 0`).
pub const ERR_CONC_UNBOUNDED_FINALIZER: &str = "E-CONC-UNBOUNDED-FINALIZER";
/// Two finalizers in the same scope bind the same linear `lease_id`.
pub const ERR_CONC_DUPLICATE_LEASE: &str = "E-CONC-DUPLICATE-LEASE";
/// Cancellation scope metadata is invalid (zero ID, empty name, or zero budget).
pub const ERR_CONC_INVALID_SCOPE: &str = "E-CONC-INVALID-SCOPE";
/// Finalizer action symbol or identifier is empty.
pub const ERR_CONC_EMPTY_FINALIZER_ACTION: &str = "E-CONC-EMPTY-FINALIZER-ACTION";

/// Stream edge declares zero capacity or zero chunk bound (unbounded queue).
pub const ERR_CONC_UNBOUNDED_QUEUE: &str = "E-CONC-UNBOUNDED-QUEUE";
/// Linear credit conservation invariant (`granted + in_flight == capacity`) failed.
pub const ERR_CONC_CREDIT_CONSERVATION: &str = "E-CONC-CREDIT-CONSERVATION";
/// Stream edge references an undeclared source or sink node.
pub const ERR_CONC_ORPHAN_STREAM_EDGE: &str = "E-CONC-ORPHAN-STREAM-EDGE";
/// Blocking stream edges form a circular credit-wait deadlock cycle.
pub const ERR_CONC_STREAM_CYCLE_DEADLOCK: &str = "E-CONC-STREAM-CYCLE-DEADLOCK";

/// Static lock-acquisition partial order contains a deadlock cycle.
pub const ERR_CONC_LOCK_ORDER_CYCLE: &str = "E-CONC-LOCK-ORDER-CYCLE";
/// Fuel or starvation-bound configuration is invalid (zero quantum or bound).
pub const ERR_CONC_INVALID_FUEL_POLICY: &str = "E-CONC-INVALID-FUEL-POLICY";

/// Unrecognized `[runtime] scheduler` target in `gift.toml`.
pub const ERR_CONC_UNKNOWN_SCHEDULER: &str = "E-CONC-UNKNOWN-SCHEDULER";
/// `PersistedCps` specification violates target constraints (e.g., 16 KiB stack).
pub const ERR_CONC_INVALID_CPS_CONFIG: &str = "E-CONC-INVALID-CPS-CONFIG";

/// Hard 16 KiB static stack budget for `#![no_std]` Embassy targets.
pub const EMBASSY_NOSTD_STACK_BUDGET_BYTES: usize = 16_384;

// ============================================================================
// Dimension #11: Structured Cancellation & Async-Drop Finalizer Lowering
// ============================================================================

/// 4-way recovery severity lattice aligned with `std/task.gift` and `Outcome4`:
/// `Ok (0) < Fail (1) < Cancel (2) < Halt (3)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OutcomeSeverity {
    Ok = 0,
    Fail = 1,
    Cancel = 2,
    Halt = 3,
}

impl OutcomeSeverity {
    /// Least upper bound (join) in the 4-way recovery lattice.
    ///
    /// Guarantees cleanup outcomes never downgrade `Cancel` or `Halt` into
    /// retryable `Ok` or `Fail`.
    #[must_use]
    pub fn join(self, other: Self) -> Self {
        if self >= other { self } else { other }
    }

    /// Numeric lattice rank (`0..=3`) matching `std.core.outcome_rank`.
    #[must_use]
    pub fn rank(self) -> u8 {
        self as u8
    }
}

/// Classification of an async-drop resource cleanup step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FinalizerKind {
    LeaseRelease,
    ChildScopeDrain,
    ChannelFlush,
    CheckpointCommit,
}

impl FinalizerKind {
    #[must_use]
    pub fn as_tag(self) -> &'static str {
        match self {
            Self::LeaseRelease => "lease_release",
            Self::ChildScopeDrain => "child_scope_drain",
            Self::ChannelFlush => "channel_flush",
            Self::CheckpointCommit => "checkpoint_commit",
        }
    }
}

/// A single unmaskable async-drop finalizer bound to a linear lease or child scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnmaskableFinalizer {
    pub finalizer_id: String,
    pub lease_id: String,
    pub kind: FinalizerKind,
    pub action_symbol: String,
    pub drain_budget_ms: u64,
    pub acquisition_order: u32,
    pub unmaskable: bool,
}

/// Structured cancellation scope lowered from `within <deadline>` and `NurseryScope`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancellationScope {
    pub scope_id: u64,
    pub name: String,
    pub parent_scope_id: Option<u64>,
    pub deadline_ms: u64,
    pub max_concurrency: u32,
    pub token_epoch: u64,
    pub body_state: String,
    pub finalizers: Vec<UnmaskableFinalizer>,
}

/// One lowered CPS cleanup state in the reverse-order (LIFO) async-drop chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoweredCleanupState {
    pub state_id: String,
    pub scope_id: u64,
    pub lease_id: String,
    pub action_symbol: String,
    pub kind: FinalizerKind,
    pub drain_budget_ms: u64,
    pub unmaskable: bool,
    pub next_state: Option<String>,
    pub escalation_on_timeout: OutcomeSeverity,
}

/// Complete lowered CPS cancellation plan with deterministic LIFO cleanup states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoweredCancellationPlan {
    pub scope_id: u64,
    pub scope_name: String,
    pub entry_state: String,
    pub body_state: String,
    pub deadline_ms: u64,
    pub total_drain_budget_ms: u64,
    pub cleanup_chain: Vec<LoweredCleanupState>,
    pub terminal_join_state: String,
    pub emitted_cps_rust: String,
}

/// Diagnostic error produced during structured cancellation lowering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancellationLoweringError {
    pub code: &'static str,
    pub scope_id: u64,
    pub detail: String,
}

impl fmt::Display for CancellationLoweringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] scope {}: {}",
            self.code, self.scope_id, self.detail
        )
    }
}

impl std::error::Error for CancellationLoweringError {}

/// Lowers a structured [`CancellationScope`] (`within` + linear leases) into a
/// deterministic reverse-order (LIFO) chain of unmaskable async-drop CPS states.
///
/// Guarantees:
///
///   Every finalizer runs in strict reverse acquisition order (`acquisition_order`
///   descending, deterministic `finalizer_id` tie-break).
///
///   Every lowered cleanup state is strictly `unmaskable = true` with a bounded
///   `drain_budget_ms > 0` that escalates to [`OutcomeSeverity::Halt`] on overrun.
///
///   Duplicate `lease_id` bindings within a scope are rejected statically.
pub fn lower_structured_cancellation(
    scope: &CancellationScope,
) -> Result<LoweredCancellationPlan, CancellationLoweringError> {
    if scope.scope_id == 0 {
        return Err(CancellationLoweringError {
            code: ERR_CONC_INVALID_SCOPE,
            scope_id: scope.scope_id,
            detail: "scope_id must be strictly positive (> 0)".to_string(),
        });
    }
    if scope.name.trim().is_empty() {
        return Err(CancellationLoweringError {
            code: ERR_CONC_INVALID_SCOPE,
            scope_id: scope.scope_id,
            detail: "scope name must not be empty".to_string(),
        });
    }
    if scope.deadline_ms == 0 {
        return Err(CancellationLoweringError {
            code: ERR_CONC_INVALID_SCOPE,
            scope_id: scope.scope_id,
            detail: "within deadline_ms must be strictly positive (> 0)".to_string(),
        });
    }
    if scope.max_concurrency == 0 {
        return Err(CancellationLoweringError {
            code: ERR_CONC_INVALID_SCOPE,
            scope_id: scope.scope_id,
            detail: "max_concurrency must be strictly positive (> 0)".to_string(),
        });
    }
    if scope.body_state.trim().is_empty() {
        return Err(CancellationLoweringError {
            code: ERR_CONC_INVALID_SCOPE,
            scope_id: scope.scope_id,
            detail: "body_state identifier must not be empty".to_string(),
        });
    }

    let mut seen_leases: BTreeSet<String> = BTreeSet::new();
    let mut ordered_finalizers: BTreeMap<(u32, String), &UnmaskableFinalizer> = BTreeMap::new();
    let mut total_drain_budget_ms: u64 = 0;

    for fin in &scope.finalizers {
        if fin.finalizer_id.trim().is_empty() || fin.action_symbol.trim().is_empty() {
            return Err(CancellationLoweringError {
                code: ERR_CONC_EMPTY_FINALIZER_ACTION,
                scope_id: scope.scope_id,
                detail: format!(
                    "finalizer '{}' must specify non-empty finalizer_id and action_symbol",
                    fin.finalizer_id
                ),
            });
        }
        if fin.lease_id.trim().is_empty() {
            return Err(CancellationLoweringError {
                code: ERR_CONC_EMPTY_FINALIZER_ACTION,
                scope_id: scope.scope_id,
                detail: format!("finalizer '{}' has empty lease_id", fin.finalizer_id),
            });
        }
        if fin.drain_budget_ms == 0 {
            return Err(CancellationLoweringError {
                code: ERR_CONC_UNBOUNDED_FINALIZER,
                scope_id: scope.scope_id,
                detail: format!(
                    "finalizer '{}' for lease '{}' has drain_budget_ms == 0",
                    fin.finalizer_id, fin.lease_id
                ),
            });
        }
        if !seen_leases.insert(fin.lease_id.clone()) {
            return Err(CancellationLoweringError {
                code: ERR_CONC_DUPLICATE_LEASE,
                scope_id: scope.scope_id,
                detail: format!(
                    "duplicate linear lease '{}' registered in scope '{}'",
                    fin.lease_id, scope.name
                ),
            });
        }
        total_drain_budget_ms = total_drain_budget_ms
            .checked_add(fin.drain_budget_ms)
            .ok_or_else(|| CancellationLoweringError {
                code: ERR_CONC_UNBOUNDED_FINALIZER,
                scope_id: scope.scope_id,
                detail: "total drain_budget_ms overflowed u64".to_string(),
            })?;

        ordered_finalizers.insert((fin.acquisition_order, fin.finalizer_id.clone()), fin);
    }

    let safe_scope = sanitize_ident(&scope.name);
    let entry_state = format!("Scope{}_{}_Enter", scope.scope_id, safe_scope);
    let terminal_join_state = format!("Scope{}_{}_TerminalJoin", scope.scope_id, safe_scope);

    // Reverse iteration over BTreeMap yields strict LIFO acquisition order.
    let lifo_finalizers: Vec<&UnmaskableFinalizer> =
        ordered_finalizers.values().rev().copied().collect();

    let mut cleanup_chain: Vec<LoweredCleanupState> = Vec::with_capacity(lifo_finalizers.len());
    for (idx, fin) in lifo_finalizers.iter().enumerate() {
        let state_id = format!(
            "Scope{}_{}_Cleanup_{}_{}",
            scope.scope_id,
            safe_scope,
            idx,
            sanitize_ident(&fin.lease_id)
        );
        let next_state = if idx + 1 < lifo_finalizers.len() {
            let next_fin = lifo_finalizers[idx + 1];
            Some(format!(
                "Scope{}_{}_Cleanup_{}_{}",
                scope.scope_id,
                safe_scope,
                idx + 1,
                sanitize_ident(&next_fin.lease_id)
            ))
        } else {
            Some(terminal_join_state.clone())
        };

        cleanup_chain.push(LoweredCleanupState {
            state_id,
            scope_id: scope.scope_id,
            lease_id: fin.lease_id.clone(),
            action_symbol: fin.action_symbol.clone(),
            kind: fin.kind,
            drain_budget_ms: fin.drain_budget_ms,
            // Structured cancellation always lowers cleanup as unmaskable.
            unmaskable: true,
            next_state,
            escalation_on_timeout: OutcomeSeverity::Halt,
        });
    }

    let emitted_cps_rust =
        emit_cancellation_cps_rust(scope, &entry_state, &cleanup_chain, &terminal_join_state);

    Ok(LoweredCancellationPlan {
        scope_id: scope.scope_id,
        scope_name: scope.name.clone(),
        entry_state,
        body_state: scope.body_state.clone(),
        deadline_ms: scope.deadline_ms,
        total_drain_budget_ms,
        cleanup_chain,
        terminal_join_state,
        emitted_cps_rust,
    })
}

fn emit_cancellation_cps_rust(
    scope: &CancellationScope,
    entry_state: &str,
    cleanup_chain: &[LoweredCleanupState],
    terminal_join_state: &str,
) -> String {
    let mut out = String::new();
    let enum_name = format!(
        "Scope{}_{}_CpsState",
        scope.scope_id,
        sanitize_ident(&scope.name)
    );
    let _ = writeln!(
        out,
        "// Lowered by p1_structured_concurrency (#11) @spec(CONC-STRUCTURED-50DIM)"
    );
    let _ = writeln!(
        out,
        "// Scope: {} (id={}, deadline_ms={}, max_concurrency={}, token_epoch={})",
        scope.name, scope.scope_id, scope.deadline_ms, scope.max_concurrency, scope.token_epoch
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {enum_name} {{");
    let _ = writeln!(out, "    {entry_state},");
    let _ = writeln!(out, "    Body_{},", sanitize_ident(&scope.body_state));
    for step in cleanup_chain {
        let _ = writeln!(
            out,
            "    /// Unmaskable LIFO async-drop ({}) for lease `{}` (budget={}ms)",
            step.kind.as_tag(),
            step.lease_id,
            step.drain_budget_ms
        );
        let _ = writeln!(out, "    {}(u8),", step.state_id);
    }
    let _ = writeln!(out, "    {terminal_join_state}(u8),");
    let _ = writeln!(out, "}}");
    out
}

// ============================================================================
// Dimension #12: Credit-Based Bounded Backpressure
// ============================================================================

/// Bounded backpressure policy aligned with `std/stream.gift` (`BackpressureMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StreamBackpressureMode {
    Block,
    DropNewest,
    RouteDeadLetter,
}

/// Role of a node in a [`BoundedStreamGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StreamNodeRole {
    Source,
    Transform,
    Sink,
}

/// Linear pull-based credit token conserving `granted + in_flight == capacity`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditToken {
    pub edge_id: String,
    pub epoch: u64,
    pub granted: u64,
    pub in_flight: u64,
    pub capacity: u64,
}

impl CreditToken {
    /// Creates a new linear [`CreditToken`] with all credits initially granted
    /// (available to pull) and zero in-flight chunks.
    pub fn new(
        edge_id: impl Into<String>,
        epoch: u64,
        capacity: u64,
    ) -> Result<Self, BackpressureError> {
        let edge_id = edge_id.into();
        if capacity == 0 {
            return Err(BackpressureError {
                code: ERR_CONC_UNBOUNDED_QUEUE,
                edge_id,
                detail: "credit capacity must be strictly positive (> 0); unbounded queues are forbidden"
                    .to_string(),
            });
        }
        Ok(Self {
            edge_id,
            epoch,
            granted: capacity,
            in_flight: 0,
            capacity,
        })
    }

    /// Returns `true` iff `capacity > 0` and `granted + in_flight == capacity`.
    #[must_use]
    pub fn is_conserved(&self) -> bool {
        self.capacity > 0 && self.granted.checked_add(self.in_flight) == Some(self.capacity)
    }

    /// Consumes `count` granted credits when admitting chunks into flight.
    ///
    /// Preserves `granted + in_flight == capacity` atomically.
    pub fn consume(&mut self, count: u64) -> Result<(), BackpressureError> {
        if !self.is_conserved() {
            return Err(BackpressureError {
                code: ERR_CONC_CREDIT_CONSERVATION,
                edge_id: self.edge_id.clone(),
                detail: format!(
                    "credit invariant violated before consume: granted={} + in_flight={} != capacity={}",
                    self.granted, self.in_flight, self.capacity
                ),
            });
        }
        if count > self.granted {
            return Err(BackpressureError {
                code: ERR_CONC_CREDIT_CONSERVATION,
                edge_id: self.edge_id.clone(),
                detail: format!(
                    "insufficient pull credits: requested {count}, available {}",
                    self.granted
                ),
            });
        }
        self.granted -= count;
        self.in_flight += count;
        Ok(())
    }

    /// Replenishes `count` credits when downstream commits or quarantines chunks.
    ///
    /// Preserves `granted + in_flight == capacity` atomically.
    pub fn replenish(&mut self, count: u64) -> Result<(), BackpressureError> {
        if !self.is_conserved() {
            return Err(BackpressureError {
                code: ERR_CONC_CREDIT_CONSERVATION,
                edge_id: self.edge_id.clone(),
                detail: format!(
                    "credit invariant violated before replenish: granted={} + in_flight={} != capacity={}",
                    self.granted, self.in_flight, self.capacity
                ),
            });
        }
        if count > self.in_flight {
            return Err(BackpressureError {
                code: ERR_CONC_CREDIT_CONSERVATION,
                edge_id: self.edge_id.clone(),
                detail: format!(
                    "credit over-replenish rejected: returned {count}, in_flight {}",
                    self.in_flight
                ),
            });
        }
        self.in_flight -= count;
        self.granted += count;
        Ok(())
    }
}

/// Directed bounded stream edge carrying a conserved [`CreditToken`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedStreamEdge {
    pub edge_id: String,
    pub from_node: String,
    pub to_node: String,
    pub capacity: u64,
    pub max_chunk_bytes: u64,
    pub mode: StreamBackpressureMode,
    pub credit: CreditToken,
}

/// Deterministic bounded stream topology graph (`BTreeMap`-backed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedStreamGraph {
    pub graph_id: String,
    pub nodes: BTreeMap<String, StreamNodeRole>,
    pub edges: BTreeMap<String, BoundedStreamEdge>,
}

impl BoundedStreamGraph {
    /// Creates an empty deterministic [`BoundedStreamGraph`].
    #[must_use]
    pub fn new(graph_id: impl Into<String>) -> Self {
        Self {
            graph_id: graph_id.into(),
            nodes: BTreeMap::new(),
            edges: BTreeMap::new(),
        }
    }

    /// Registers a stream node with its [`StreamNodeRole`].
    pub fn add_node(&mut self, node_id: impl Into<String>, role: StreamNodeRole) {
        self.nodes.insert(node_id.into(), role);
    }

    /// Registers a bounded edge with its conserved [`CreditToken`].
    pub fn add_edge(&mut self, edge: BoundedStreamEdge) {
        self.edges.insert(edge.edge_id.clone(), edge);
    }
}

/// Verification summary for a bounded, credit-conserving stream graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackpressureReport {
    pub graph_id: String,
    pub verified_edges: usize,
    pub total_capacity_credits: u64,
    pub max_buffered_bytes: u64,
    pub topological_order: Vec<String>,
}

/// Diagnostic error produced by [`verify_bounded_backpressure`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackpressureError {
    pub code: &'static str,
    pub edge_id: String,
    pub detail: String,
}

impl fmt::Display for BackpressureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] edge '{}': {}",
            self.code, self.edge_id, self.detail
        )
    }
}

impl std::error::Error for BackpressureError {}

/// Statically verifies pull-based linear credit conservation, zero unbounded
/// queues, and cycle-free blocking demand over a [`BoundedStreamGraph`].
pub fn verify_bounded_backpressure(
    graph: &BoundedStreamGraph,
) -> Result<BackpressureReport, BackpressureError> {
    let mut total_capacity_credits: u64 = 0;
    let mut max_buffered_bytes: u64 = 0;

    // Build deterministic adjacency & in-degree tables for blocking-edge DAG check.
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut adjacency: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node_id in graph.nodes.keys() {
        in_degree.insert(node_id.clone(), 0);
        adjacency.insert(node_id.clone(), BTreeSet::new());
    }

    for (edge_key, edge) in &graph.edges {
        if !graph.nodes.contains_key(&edge.from_node) {
            return Err(BackpressureError {
                code: ERR_CONC_ORPHAN_STREAM_EDGE,
                edge_id: edge_key.clone(),
                detail: format!("source node '{}' is not declared in graph", edge.from_node),
            });
        }
        if !graph.nodes.contains_key(&edge.to_node) {
            return Err(BackpressureError {
                code: ERR_CONC_ORPHAN_STREAM_EDGE,
                edge_id: edge_key.clone(),
                detail: format!("target node '{}' is not declared in graph", edge.to_node),
            });
        }
        if edge.capacity == 0 || edge.max_chunk_bytes == 0 {
            return Err(BackpressureError {
                code: ERR_CONC_UNBOUNDED_QUEUE,
                edge_id: edge_key.clone(),
                detail: format!(
                    "edge '{}' must have capacity > 0 and max_chunk_bytes > 0 (got capacity={}, max_chunk_bytes={})",
                    edge.edge_id, edge.capacity, edge.max_chunk_bytes
                ),
            });
        }
        if edge.credit.edge_id != edge.edge_id
            || edge.credit.capacity != edge.capacity
            || !edge.credit.is_conserved()
        {
            return Err(BackpressureError {
                code: ERR_CONC_CREDIT_CONSERVATION,
                edge_id: edge_key.clone(),
                detail: format!(
                    "linear credit conservation failed: granted={} + in_flight={} != edge capacity={}",
                    edge.credit.granted, edge.credit.in_flight, edge.capacity
                ),
            });
        }

        total_capacity_credits = total_capacity_credits
            .checked_add(edge.capacity)
            .ok_or_else(|| BackpressureError {
                code: ERR_CONC_UNBOUNDED_QUEUE,
                edge_id: edge_key.clone(),
                detail: "total graph credit capacity overflowed u64".to_string(),
            })?;

        let edge_bytes = edge
            .capacity
            .checked_mul(edge.max_chunk_bytes)
            .ok_or_else(|| BackpressureError {
                code: ERR_CONC_UNBOUNDED_QUEUE,
                edge_id: edge_key.clone(),
                detail: "edge max buffered bytes overflowed u64".to_string(),
            })?;
        max_buffered_bytes =
            max_buffered_bytes
                .checked_add(edge_bytes)
                .ok_or_else(|| BackpressureError {
                    code: ERR_CONC_UNBOUNDED_QUEUE,
                    edge_id: edge_key.clone(),
                    detail: "total graph max buffered bytes overflowed u64".to_string(),
                })?;

        // Blocking edges participate in pull-demand dependency ordering.
        if edge.mode == StreamBackpressureMode::Block {
            if edge.from_node == edge.to_node {
                return Err(BackpressureError {
                    code: ERR_CONC_STREAM_CYCLE_DEADLOCK,
                    edge_id: edge_key.clone(),
                    detail: format!(
                        "self-blocking stream edge on node '{}' causes credit deadlock",
                        edge.from_node
                    ),
                });
            }
            let inserted = adjacency
                .entry(edge.from_node.clone())
                .or_default()
                .insert(edge.to_node.clone());
            if inserted && let Some(deg) = in_degree.get_mut(&edge.to_node) {
                *deg += 1;
            }
        }
    }

    // Deterministic Kahn topological sort over blocking edges.
    let mut ready: BTreeSet<String> = BTreeSet::new();
    for (node, &deg) in &in_degree {
        if deg == 0 {
            ready.insert(node.clone());
        }
    }

    let mut topological_order: Vec<String> = Vec::with_capacity(graph.nodes.len());
    while let Some(node) = ready.pop_first() {
        topological_order.push(node.clone());
        if let Some(neighbors) = adjacency.get(&node) {
            for next in neighbors {
                if let Some(deg) = in_degree.get_mut(next) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(next.clone());
                    }
                }
            }
        }
    }

    if topological_order.len() != graph.nodes.len() {
        let mut cycle_nodes: Vec<String> = Vec::new();
        for (node, &deg) in &in_degree {
            if deg > 0 {
                cycle_nodes.push(node.clone());
            }
        }
        return Err(BackpressureError {
            code: ERR_CONC_STREAM_CYCLE_DEADLOCK,
            edge_id: graph.graph_id.clone(),
            detail: format!(
                "blocking credit-demand cycle detected among nodes: {}",
                cycle_nodes.join(" -> ")
            ),
        });
    }

    Ok(BackpressureReport {
        graph_id: graph.graph_id.clone(),
        verified_edges: graph.edges.len(),
        total_capacity_credits,
        max_buffered_bytes,
        topological_order,
    })
}

// ============================================================================
// Dimension #13: Static Lock-Order Partial Order & Starvation Guard
// ============================================================================

/// Static directed lock-acquisition graph (`held_lock -> acquired_lock`).
///
/// Backed exclusively by `BTreeSet` and `BTreeMap` for deterministic traversal
/// and `O(log N)` edge lookup (zero linear scans).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockHierarchyGraph {
    pub locks: BTreeSet<String>,
    /// `held_lock -> (acquired_lock -> source_site)`.
    pub edges: BTreeMap<String, BTreeMap<String, String>>,
}

impl LockHierarchyGraph {
    /// Creates an empty [`LockHierarchyGraph`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            locks: BTreeSet::new(),
            edges: BTreeMap::new(),
        }
    }

    /// Registers a named lock in the static hierarchy.
    pub fn register_lock(&mut self, lock_name: impl Into<String>) {
        self.locks.insert(lock_name.into());
    }

    /// Records that `acquired_lock` is acquired while `held_lock` is already held.
    pub fn record_acquisition(
        &mut self,
        held_lock: impl Into<String>,
        acquired_lock: impl Into<String>,
        site: impl Into<String>,
    ) {
        let held = held_lock.into();
        let acquired = acquired_lock.into();
        self.locks.insert(held.clone());
        self.locks.insert(acquired.clone());
        self.edges
            .entry(held)
            .or_default()
            .entry(acquired)
            .or_insert_with(|| site.into());
    }

    /// Records a nested lock acquisition sequence `[L0, L1, L2, ...]` as
    /// directed edges `L0 -> L1`, `L1 -> L2`, etc.
    pub fn record_lock_chain(&mut self, chain: &[&str], site: &str) {
        for lock in chain {
            self.locks.insert((*lock).to_string());
        }
        for pair in chain.windows(2) {
            self.record_acquisition(pair[0], pair[1], site);
        }
    }
}

/// Diagnostic error returned when a static lock-order cycle or invalid fuel
/// policy is detected (`E-CONC-LOCK-ORDER-CYCLE`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockOrderError {
    pub code: &'static str,
    pub cycle_path: Vec<String>,
    pub witness_sites: Vec<String>,
    pub detail: String,
}

impl fmt::Display for LockOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.cycle_path.is_empty() {
            write!(f, "[{}] {}", self.code, self.detail)
        } else {
            write!(
                f,
                "[{}] {}: {}",
                self.code,
                self.detail,
                self.cycle_path.join(" -> ")
            )
        }
    }
}

impl std::error::Error for LockOrderError {}

/// Static proof certificate that a [`LockHierarchyGraph`] admits a strict
/// partial order (deadlock-free lock ranking).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockOrderCertificate {
    pub topological_ranks: BTreeMap<String, u32>,
    pub lock_count: usize,
    pub edge_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitColor {
    Gray,
    Black,
}

/// Statically verifies that all lock acquisitions in [`LockHierarchyGraph`]
/// form a strict partial order (DAG).
///
/// Returns `Err(LockOrderError)` with code [`ERR_CONC_LOCK_ORDER_CYCLE`]
/// (`"E-CONC-LOCK-ORDER-CYCLE"`) and the exact cycle path + source witness sites
/// if any cycle (including self-reentrant acquisition) exists.
pub fn verify_lock_partial_order(
    graph: &LockHierarchyGraph,
) -> Result<LockOrderCertificate, LockOrderError> {
    let mut color: BTreeMap<String, VisitColor> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut stack_index: BTreeMap<String, usize> = BTreeMap::new();

    for lock in &graph.locks {
        if color.contains_key(lock) {
            continue;
        }
        if let Some((cycle_path, witness_sites)) =
            dfs_find_cycle(graph, lock, &mut color, &mut stack, &mut stack_index)
        {
            return Err(LockOrderError {
                code: ERR_CONC_LOCK_ORDER_CYCLE,
                cycle_path,
                witness_sites,
                detail: "static lock-order cycle detected".to_string(),
            });
        }
    }

    // Graph is a verified DAG; assign deterministic partial-order ranks via Kahn.
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    for lock in &graph.locks {
        in_degree.insert(lock.clone(), 0);
    }
    let mut edge_count: usize = 0;
    for targets in graph.edges.values() {
        for target in targets.keys() {
            edge_count += 1;
            if let Some(deg) = in_degree.get_mut(target) {
                *deg += 1;
            }
        }
    }

    let mut ready: BTreeSet<String> = BTreeSet::new();
    for (lock, &deg) in &in_degree {
        if deg == 0 {
            ready.insert(lock.clone());
        }
    }

    let mut topological_ranks: BTreeMap<String, u32> = BTreeMap::new();
    let mut next_rank: u32 = 0;
    while let Some(lock) = ready.pop_first() {
        topological_ranks.insert(lock.clone(), next_rank);
        next_rank = next_rank.saturating_add(1);
        if let Some(targets) = graph.edges.get(&lock) {
            for target in targets.keys() {
                if let Some(deg) = in_degree.get_mut(target) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(target.clone());
                    }
                }
            }
        }
    }

    Ok(LockOrderCertificate {
        topological_ranks,
        lock_count: graph.locks.len(),
        edge_count,
    })
}

fn dfs_find_cycle(
    graph: &LockHierarchyGraph,
    node: &str,
    color: &mut BTreeMap<String, VisitColor>,
    stack: &mut Vec<String>,
    stack_index: &mut BTreeMap<String, usize>,
) -> Option<(Vec<String>, Vec<String>)> {
    color.insert(node.to_string(), VisitColor::Gray);
    stack_index.insert(node.to_string(), stack.len());
    stack.push(node.to_string());

    if let Some(neighbors) = graph.edges.get(node) {
        for (next, site) in neighbors {
            match color.get(next) {
                Some(VisitColor::Gray) => {
                    let start_idx = stack_index.get(next).copied().unwrap_or(0);
                    let mut cycle_path: Vec<String> = stack[start_idx..].to_vec();
                    cycle_path.push(next.clone());

                    let mut witness_sites: Vec<String> = Vec::new();
                    for pair in cycle_path.windows(2) {
                        if let Some(targets) = graph.edges.get(&pair[0])
                            && let Some(edge_site) = targets.get(&pair[1])
                        {
                            witness_sites.push(edge_site.clone());
                        }
                    }
                    if witness_sites.is_empty() {
                        witness_sites.push(site.clone());
                    }
                    return Some((cycle_path, witness_sites));
                }
                Some(VisitColor::Black) => {}
                None => {
                    if let Some(found) = dfs_find_cycle(graph, next, color, stack, stack_index) {
                        return Some(found);
                    }
                }
            }
        }
    }

    stack.pop();
    stack_index.remove(node);
    color.insert(node.to_string(), VisitColor::Black);
    None
}

/// Deterministic FIFO ticket + bounded-fuel scheduler guard preventing
/// runnable-task starvation under heavy lock or CPU contention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FifoFuelPolicy {
    pub quantum_fuel: u64,
    pub max_starvation_rounds: u64,
    pub next_ticket: u64,
    /// Ordered FIFO ready queue (`ticket -> task_id`).
    pub ready_queue: BTreeMap<u64, String>,
    /// Tracks how many dispatch rounds each waiting task has been deferred.
    pub wait_rounds: BTreeMap<String, u64>,
}

impl FifoFuelPolicy {
    /// Creates a new [`FifoFuelPolicy`] with strictly positive `quantum_fuel`
    /// and `max_starvation_rounds`.
    pub fn new(quantum_fuel: u64, max_starvation_rounds: u64) -> Result<Self, LockOrderError> {
        if quantum_fuel == 0 || max_starvation_rounds == 0 {
            return Err(LockOrderError {
                code: ERR_CONC_INVALID_FUEL_POLICY,
                cycle_path: Vec::new(),
                witness_sites: Vec::new(),
                detail: "quantum_fuel and max_starvation_rounds must both be > 0".to_string(),
            });
        }
        Ok(Self {
            quantum_fuel,
            max_starvation_rounds,
            next_ticket: 0,
            ready_queue: BTreeMap::new(),
            wait_rounds: BTreeMap::new(),
        })
    }

    /// Enqueues a runnable task at the tail of the strict FIFO ticket queue.
    pub fn enqueue(&mut self, task_id: impl Into<String>) -> u64 {
        let task_id = task_id.into();
        let ticket = self.next_ticket;
        self.next_ticket = self.next_ticket.saturating_add(1);
        self.ready_queue.insert(ticket, task_id.clone());
        self.wait_rounds.entry(task_id).or_insert(0);
        ticket
    }

    /// Dispatches the oldest queued task (lowest FIFO ticket) with a bounded
    /// `quantum_fuel` budget, incrementing wait counters for remaining tasks.
    pub fn dispatch_next(&mut self) -> Option<(u64, String, u64)> {
        let (ticket, task_id) = self.ready_queue.pop_first()?;
        self.wait_rounds.remove(&task_id);
        for waiting_task in self.ready_queue.values() {
            let entry = self.wait_rounds.entry(waiting_task.clone()).or_insert(0);
            *entry = entry.saturating_add(1);
        }
        Some((ticket, task_id, self.quantum_fuel))
    }

    /// Returns the maximum wait-round count across all currently queued tasks.
    #[must_use]
    pub fn max_observed_wait(&self) -> u64 {
        self.wait_rounds.values().copied().max().unwrap_or(0)
    }

    /// Returns `true` iff no waiting task exceeds `max_starvation_rounds`.
    #[must_use]
    pub fn is_starvation_free(&self) -> bool {
        self.max_observed_wait() <= self.max_starvation_rounds
    }

    /// Returns the current number of runnable tasks in the FIFO queue.
    #[must_use]
    pub fn queue_len(&self) -> usize {
        self.ready_queue.len()
    }
}

// ============================================================================
// Dimension #14: Zero-Cost `PersistedCps` Scheduler Target Switch
// ============================================================================

/// Compile-time scheduler target selected via `gift.toml` (`[runtime] scheduler`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SchedulerTarget {
    TokioWorkStealing,
    DstDeterministic,
    EmbassyNoStd,
}

impl SchedulerTarget {
    /// Canonical `gift.toml` configuration value for this target.
    #[must_use]
    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::TokioWorkStealing => "tokio-work-stealing",
            Self::DstDeterministic => "dst-deterministic",
            Self::EmbassyNoStd => "embassy-no-std",
        }
    }

    /// Parses a `gift.toml` `[runtime] scheduler` value into a [`SchedulerTarget`].
    pub fn from_gift_toml_value(raw: &str) -> Result<Self, SchedulerBindingError> {
        let normalized = raw.trim().trim_matches('"').trim_matches('\'');
        match normalized {
            "tokio" | "tokio-work-stealing" | "tokio_work_stealing" => Ok(Self::TokioWorkStealing),
            "dst" | "dst-deterministic" | "dst_deterministic" => Ok(Self::DstDeterministic),
            "embassy" | "embassy-no-std" | "embassy_no_std" => Ok(Self::EmbassyNoStd),
            other => Err(SchedulerBindingError {
                code: ERR_CONC_UNKNOWN_SCHEDULER,
                detail: format!(
                    "unknown [runtime] scheduler '{other}'; expected one of: tokio-work-stealing, dst-deterministic, embassy-no-std"
                ),
            }),
        }
    }

    /// Extracts `[runtime] scheduler = "..."` from a `gift.toml` document.
    ///
    /// Defaults to [`SchedulerTarget::DstDeterministic`] when `[runtime]` omits
    /// `scheduler`, ensuring reproducible simulation by default.
    pub fn parse_from_gift_toml(toml_src: &str) -> Result<Self, SchedulerBindingError> {
        let mut in_runtime_section = false;
        for raw_line in toml_src.lines() {
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let header = line[1..line.len() - 1].trim();
                in_runtime_section = header == "runtime";
                continue;
            }
            if in_runtime_section
                && let Some((key, val)) = line.split_once('=')
                && key.trim() == "scheduler"
            {
                return Self::from_gift_toml_value(val);
            }
        }
        Ok(Self::DstDeterministic)
    }
}

/// Verified `PersistedCps` state-machine metadata bound to a concrete scheduler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedCpsSpec {
    pub machine_name: String,
    pub epoch: u64,
    pub state_count: usize,
    pub frame_bytes: usize,
    pub fuel_quantum: u64,
    pub requires_no_std: bool,
}

/// Zero-cost monomorphized scheduler binding artifact emitted for `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulerBindingArtifact {
    pub target: SchedulerTarget,
    pub machine_name: String,
    pub zero_runtime_overhead: bool,
    pub uses_heap_alloc: bool,
    pub deterministic_replay: bool,
    pub stack_budget_bytes: Option<usize>,
    pub cargo_feature_gate: &'static str,
    pub emitted_rust: String,
}

/// Diagnostic error produced by [`emit_scheduler_binding`] or `gift.toml` parsing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulerBindingError {
    pub code: &'static str,
    pub detail: String,
}

impl fmt::Display for SchedulerBindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.detail)
    }
}

impl std::error::Error for SchedulerBindingError {}

/// Emits a zero-cost, monomorphized `PersistedCps` scheduler binding for the
/// requested [`SchedulerTarget`] (driven by `gift.toml`) with zero `dyn`
/// dispatch and zero runtime target branching.
pub fn emit_scheduler_binding(
    target: SchedulerTarget,
    spec: &PersistedCpsSpec,
) -> Result<SchedulerBindingArtifact, SchedulerBindingError> {
    if !is_valid_rust_ident(&spec.machine_name) {
        return Err(SchedulerBindingError {
            code: ERR_CONC_INVALID_CPS_CONFIG,
            detail: format!(
                "invalid PersistedCps machine_name '{}': must be a valid non-reserved Rust 2024 identifier",
                spec.machine_name
            ),
        });
    }
    if spec.state_count == 0 {
        return Err(SchedulerBindingError {
            code: ERR_CONC_INVALID_CPS_CONFIG,
            detail: "PersistedCps state_count must be > 0".to_string(),
        });
    }
    if spec.frame_bytes == 0 {
        return Err(SchedulerBindingError {
            code: ERR_CONC_INVALID_CPS_CONFIG,
            detail: "PersistedCps frame_bytes must be > 0".to_string(),
        });
    }
    if spec.fuel_quantum == 0 {
        return Err(SchedulerBindingError {
            code: ERR_CONC_INVALID_CPS_CONFIG,
            detail: "PersistedCps fuel_quantum must be > 0".to_string(),
        });
    }

    match target {
        SchedulerTarget::TokioWorkStealing => {
            if spec.requires_no_std {
                return Err(SchedulerBindingError {
                    code: ERR_CONC_INVALID_CPS_CONFIG,
                    detail: format!(
                        "machine '{}' requires #![no_std] and cannot bind to tokio-work-stealing",
                        spec.machine_name
                    ),
                });
            }
            let emitted_rust = emit_tokio_binding_rust(spec);
            Ok(SchedulerBindingArtifact {
                target,
                machine_name: spec.machine_name.clone(),
                zero_runtime_overhead: true,
                uses_heap_alloc: true,
                deterministic_replay: false,
                stack_budget_bytes: None,
                cargo_feature_gate: "scheduler-tokio",
                emitted_rust,
            })
        }
        SchedulerTarget::DstDeterministic => {
            let emitted_rust = emit_dst_binding_rust(spec);
            Ok(SchedulerBindingArtifact {
                target,
                machine_name: spec.machine_name.clone(),
                zero_runtime_overhead: true,
                uses_heap_alloc: false,
                deterministic_replay: true,
                stack_budget_bytes: None,
                cargo_feature_gate: "scheduler-dst",
                emitted_rust,
            })
        }
        SchedulerTarget::EmbassyNoStd => {
            if spec.frame_bytes > EMBASSY_NOSTD_STACK_BUDGET_BYTES {
                return Err(SchedulerBindingError {
                    code: ERR_CONC_INVALID_CPS_CONFIG,
                    detail: format!(
                        "machine '{}' frame_bytes ({}) exceeds Embassy #![no_std] 16 KiB budget ({})",
                        spec.machine_name, spec.frame_bytes, EMBASSY_NOSTD_STACK_BUDGET_BYTES
                    ),
                });
            }
            let emitted_rust = emit_embassy_binding_rust(spec);
            Ok(SchedulerBindingArtifact {
                target,
                machine_name: spec.machine_name.clone(),
                zero_runtime_overhead: true,
                uses_heap_alloc: false,
                deterministic_replay: true,
                stack_budget_bytes: Some(EMBASSY_NOSTD_STACK_BUDGET_BYTES),
                cargo_feature_gate: "scheduler-embassy",
                emitted_rust,
            })
        }
    }
}

/// Parses `[runtime] scheduler` from `gift.toml` and emits the corresponding
/// zero-cost [`SchedulerBindingArtifact`].
pub fn emit_scheduler_binding_from_toml(
    gift_toml: &str,
    spec: &PersistedCpsSpec,
) -> Result<SchedulerBindingArtifact, SchedulerBindingError> {
    let target = SchedulerTarget::parse_from_gift_toml(gift_toml)?;
    emit_scheduler_binding(target, spec)
}

fn emit_tokio_binding_rust(spec: &PersistedCpsSpec) -> String {
    let mut out = String::new();
    let m = &spec.machine_name;
    let _ = writeln!(
        out,
        "// Zero-cost PersistedCps binding: tokio-work-stealing @spec(CONC-STRUCTURED-50DIM)"
    );
    let _ = writeln!(
        out,
        "// Machine: {m} | epoch={} | states={} | frame={}B",
        spec.epoch, spec.state_count, spec.frame_bytes
    );
    let _ = writeln!(out, "pub struct {m}TokioDriver<M> {{");
    let _ = writeln!(out, "    machine: M,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "impl<M> {m}TokioDriver<M> {{");
    let _ = writeln!(
        out,
        "    pub const FUEL_QUANTUM: u64 = {};",
        spec.fuel_quantum
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(
        out,
        "    pub const fn new(machine: M) -> Self {{ Self {{ machine }} }}"
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    pub fn into_inner(self) -> M {{ self.machine }}");
    let _ = writeln!(out, "}}");
    out
}

fn emit_dst_binding_rust(spec: &PersistedCpsSpec) -> String {
    let mut out = String::new();
    let m = &spec.machine_name;
    let _ = writeln!(
        out,
        "// Zero-cost PersistedCps binding: dst-deterministic @spec(CONC-STRUCTURED-50DIM)"
    );
    let _ = writeln!(
        out,
        "// Machine: {m} | epoch={} | states={} | frame={}B",
        spec.epoch, spec.state_count, spec.frame_bytes
    );
    let _ = writeln!(out, "pub struct {m}DstDriver<M> {{");
    let _ = writeln!(out, "    machine: M,");
    let _ = writeln!(out, "    virtual_clock_ms: u64,");
    let _ = writeln!(out, "    seed: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "impl<M> {m}DstDriver<M> {{");
    let _ = writeln!(
        out,
        "    pub const FUEL_QUANTUM: u64 = {};",
        spec.fuel_quantum
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(
        out,
        "    pub const fn new(machine: M, seed: u64) -> Self {{"
    );
    let _ = writeln!(out, "        Self {{ machine, virtual_clock_ms: 0, seed }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(
        out,
        "    pub const fn now_ms(&self) -> u64 {{ self.virtual_clock_ms }}"
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    pub const fn seed(&self) -> u64 {{ self.seed }}");
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    pub fn advance_clock(&mut self, delta_ms: u64) {{");
    let _ = writeln!(
        out,
        "        self.virtual_clock_ms = self.virtual_clock_ms.saturating_add(delta_ms);"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    pub fn into_inner(self) -> M {{ self.machine }}");
    let _ = writeln!(out, "}}");
    out
}

fn emit_embassy_binding_rust(spec: &PersistedCpsSpec) -> String {
    let mut out = String::new();
    let m = &spec.machine_name;
    let _ = writeln!(
        out,
        "// Zero-cost PersistedCps binding: embassy-no-std @spec(CONC-STRUCTURED-50DIM)"
    );
    let _ = writeln!(
        out,
        "// Machine: {m} | epoch={} | states={} | frame={}B",
        spec.epoch, spec.state_count, spec.frame_bytes
    );
    let _ = writeln!(
        out,
        "const _: () = assert!({} <= {EMBASSY_NOSTD_STACK_BUDGET_BYTES});",
        spec.frame_bytes
    );
    let _ = writeln!(out, "pub struct {m}EmbassyDriver<M> {{");
    let _ = writeln!(out, "    machine: M,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "impl<M> {m}EmbassyDriver<M> {{");
    let _ = writeln!(
        out,
        "    pub const FUEL_QUANTUM: u64 = {};",
        spec.fuel_quantum
    );
    let _ = writeln!(
        out,
        "    pub const FRAME_BYTES: usize = {};",
        spec.frame_bytes
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(
        out,
        "    pub const fn new(machine: M) -> Self {{ Self {{ machine }} }}"
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    pub fn into_inner(self) -> M {{ self.machine }}");
    let _ = writeln!(out, "}}");
    out
}

// ============================================================================
// Internal Deterministic Helpers
// ============================================================================

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    if out == "gen" {
        out.push_str("_id");
    }
    out
}

fn is_valid_rust_ident(raw: &str) -> bool {
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    raw != "gen"
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_double && !in_single => return &line[..idx],
            _ => {}
        }
    }
    line
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dim11_structured_cancellation_lifo_unmaskable() {
        let scope = CancellationScope {
            scope_id: 7,
            name: "payment_settlement".to_string(),
            parent_scope_id: Some(1),
            deadline_ms: 2_000,
            max_concurrency: 16,
            token_epoch: 3,
            body_state: "ExecuteTransfer".to_string(),
            finalizers: vec![
                UnmaskableFinalizer {
                    finalizer_id: "f_db".to_string(),
                    lease_id: "db_txn_lease".to_string(),
                    kind: FinalizerKind::LeaseRelease,
                    action_symbol: "release_db_txn".to_string(),
                    drain_budget_ms: 250,
                    acquisition_order: 1,
                    unmaskable: false,
                },
                UnmaskableFinalizer {
                    finalizer_id: "f_child".to_string(),
                    lease_id: "audit_nursery".to_string(),
                    kind: FinalizerKind::ChildScopeDrain,
                    action_symbol: "drain_audit_nursery".to_string(),
                    drain_budget_ms: 500,
                    acquisition_order: 2,
                    unmaskable: true,
                },
                UnmaskableFinalizer {
                    finalizer_id: "f_outbox".to_string(),
                    lease_id: "outbox_flush".to_string(),
                    kind: FinalizerKind::ChannelFlush,
                    action_symbol: "flush_outbox".to_string(),
                    drain_budget_ms: 150,
                    acquisition_order: 3,
                    unmaskable: true,
                },
            ],
        };

        let plan = lower_structured_cancellation(&scope).expect("valid cancellation scope");
        assert_eq!(plan.total_drain_budget_ms, 900);
        assert_eq!(plan.cleanup_chain.len(), 3);
        // Strict LIFO order: acquisition 3 -> 2 -> 1.
        assert_eq!(plan.cleanup_chain[0].lease_id, "outbox_flush");
        assert_eq!(plan.cleanup_chain[1].lease_id, "audit_nursery");
        assert_eq!(plan.cleanup_chain[2].lease_id, "db_txn_lease");
        // All lowered cleanup states are forced unmaskable and escalate to Halt.
        for step in &plan.cleanup_chain {
            assert!(step.unmaskable);
            assert_eq!(step.escalation_on_timeout, OutcomeSeverity::Halt);
        }
        assert_eq!(
            plan.cleanup_chain[2].next_state.as_deref(),
            Some(plan.terminal_join_state.as_str())
        );
        assert!(
            plan.emitted_cps_rust
                .contains("Scope7_payment_settlement_CpsState")
        );
        // Verify OutcomeSeverity lattice order: Ok < Fail < Cancel < Halt.
        assert_eq!(
            OutcomeSeverity::Fail.join(OutcomeSeverity::Cancel),
            OutcomeSeverity::Cancel
        );
        assert_eq!(
            OutcomeSeverity::Cancel.join(OutcomeSeverity::Halt),
            OutcomeSeverity::Halt
        );
    }

    #[test]
    fn test_dim11_rejects_unbounded_finalizer_and_duplicate_lease() {
        let mut scope = CancellationScope {
            scope_id: 2,
            name: "bad_scope".to_string(),
            parent_scope_id: None,
            deadline_ms: 500,
            max_concurrency: 4,
            token_epoch: 0,
            body_state: "Run".to_string(),
            finalizers: vec![UnmaskableFinalizer {
                finalizer_id: "f1".to_string(),
                lease_id: "lease_a".to_string(),
                kind: FinalizerKind::LeaseRelease,
                action_symbol: "release_a".to_string(),
                drain_budget_ms: 0,
                acquisition_order: 1,
                unmaskable: true,
            }],
        };

        let err = lower_structured_cancellation(&scope).expect_err("zero budget must fail");
        assert_eq!(err.code, ERR_CONC_UNBOUNDED_FINALIZER);

        scope.finalizers[0].drain_budget_ms = 100;
        scope.finalizers.push(UnmaskableFinalizer {
            finalizer_id: "f2".to_string(),
            lease_id: "lease_a".to_string(),
            kind: FinalizerKind::LeaseRelease,
            action_symbol: "release_a_again".to_string(),
            drain_budget_ms: 100,
            acquisition_order: 2,
            unmaskable: true,
        });
        let dup = lower_structured_cancellation(&scope).expect_err("duplicate lease must fail");
        assert_eq!(dup.code, ERR_CONC_DUPLICATE_LEASE);
    }

    #[test]
    fn test_dim12_credit_conservation_and_bounded_graph() {
        let mut tok = CreditToken::new("e_ingest", 1, 32).expect("bounded credit token");
        assert!(tok.is_conserved());
        tok.consume(10).expect("consume 10 credits");
        assert_eq!(tok.granted, 22);
        assert_eq!(tok.in_flight, 10);
        assert!(tok.is_conserved());
        tok.replenish(4).expect("replenish 4 credits");
        assert_eq!(tok.granted, 26);
        assert_eq!(tok.in_flight, 6);
        assert!(tok.is_conserved());

        let mut graph = BoundedStreamGraph::new("orders_pipeline");
        graph.add_node("ingest", StreamNodeRole::Source);
        graph.add_node("enrich", StreamNodeRole::Transform);
        graph.add_node("sink", StreamNodeRole::Sink);

        graph.add_edge(BoundedStreamEdge {
            edge_id: "e_ingest".to_string(),
            from_node: "ingest".to_string(),
            to_node: "enrich".to_string(),
            capacity: 32,
            max_chunk_bytes: 1_024,
            mode: StreamBackpressureMode::Block,
            credit: tok,
        });
        let sink_tok = CreditToken::new("e_sink", 1, 16).expect("sink token");
        graph.add_edge(BoundedStreamEdge {
            edge_id: "e_sink".to_string(),
            from_node: "enrich".to_string(),
            to_node: "sink".to_string(),
            capacity: 16,
            max_chunk_bytes: 2_048,
            mode: StreamBackpressureMode::RouteDeadLetter,
            credit: sink_tok,
        });

        let report = verify_bounded_backpressure(&graph).expect("valid bounded stream graph");
        assert_eq!(report.verified_edges, 2);
        assert_eq!(report.total_capacity_credits, 48);
        assert_eq!(report.max_buffered_bytes, 32 * 1_024 + 16 * 2_048);
        assert_eq!(report.topological_order.len(), 3);
    }

    #[test]
    fn test_dim12_rejects_unbounded_queue_and_blocking_cycle() {
        let mut graph = BoundedStreamGraph::new("cyclic_stream");
        graph.add_node("a", StreamNodeRole::Transform);
        graph.add_node("b", StreamNodeRole::Transform);
        graph.add_edge(BoundedStreamEdge {
            edge_id: "ab".to_string(),
            from_node: "a".to_string(),
            to_node: "b".to_string(),
            capacity: 8,
            max_chunk_bytes: 256,
            mode: StreamBackpressureMode::Block,
            credit: CreditToken::new("ab", 1, 8).expect("ab credit"),
        });
        graph.add_edge(BoundedStreamEdge {
            edge_id: "ba".to_string(),
            from_node: "b".to_string(),
            to_node: "a".to_string(),
            capacity: 8,
            max_chunk_bytes: 256,
            mode: StreamBackpressureMode::Block,
            credit: CreditToken::new("ba", 1, 8).expect("ba credit"),
        });

        let err = verify_bounded_backpressure(&graph).expect_err("blocking cycle must fail");
        assert_eq!(err.code, ERR_CONC_STREAM_CYCLE_DEADLOCK);

        let zero_err = CreditToken::new("unbounded", 1, 0).expect_err("zero capacity must fail");
        assert_eq!(zero_err.code, ERR_CONC_UNBOUNDED_QUEUE);
    }

    #[test]
    fn test_dim13_lock_partial_order_dag_and_cycle_detection() {
        let mut dag = LockHierarchyGraph::new();
        dag.record_lock_chain(
            &["ledger_lock", "account_lock", "audit_lock"],
            "transfer.gift:42",
        );
        let cert = verify_lock_partial_order(&dag).expect("acyclic lock order");
        assert_eq!(cert.lock_count, 3);
        assert_eq!(cert.edge_count, 2);
        assert!(cert.topological_ranks["ledger_lock"] < cert.topological_ranks["account_lock"]);
        assert!(cert.topological_ranks["account_lock"] < cert.topological_ranks["audit_lock"]);

        // Introduce AB-BA cycle: audit_lock -> ledger_lock.
        dag.record_acquisition("audit_lock", "ledger_lock", "reconcile.gift:88");
        let err = verify_lock_partial_order(&dag).expect_err("lock cycle must be rejected");
        assert_eq!(err.code, ERR_CONC_LOCK_ORDER_CYCLE);
        assert_eq!(err.cycle_path.first(), err.cycle_path.last());
        assert!(err.cycle_path.len() >= 4);
        assert!(!err.witness_sites.is_empty());
    }

    #[test]
    fn test_dim13_fifo_fuel_policy_prevents_starvation() {
        let mut policy = FifoFuelPolicy::new(1_000, 3).expect("valid fuel policy");
        let t0 = policy.enqueue("task_alpha");
        let t1 = policy.enqueue("task_beta");
        let t2 = policy.enqueue("task_gamma");
        assert_eq!((t0, t1, t2), (0, 1, 2));
        assert_eq!(policy.queue_len(), 3);

        let first = policy.dispatch_next().expect("dispatch first");
        assert_eq!(first, (0, "task_alpha".to_string(), 1_000));
        assert!(policy.is_starvation_free());

        let second = policy.dispatch_next().expect("dispatch second");
        assert_eq!(second, (1, "task_beta".to_string(), 1_000));
        assert_eq!(policy.max_observed_wait(), 2);
        assert!(policy.is_starvation_free());

        let third = policy.dispatch_next().expect("dispatch third");
        assert_eq!(third, (2, "task_gamma".to_string(), 1_000));
        assert_eq!(policy.queue_len(), 0);
    }

    #[test]
    fn test_dim14_scheduler_target_switch_from_gift_toml() {
        let spec = PersistedCpsSpec {
            machine_name: "OrderSettlementCps".to_string(),
            epoch: 2,
            state_count: 6,
            frame_bytes: 512,
            fuel_quantum: 2_048,
            requires_no_std: false,
        };

        let tokio_toml =
            "[package]\nname = \"demo\"\n[runtime]\nscheduler = \"tokio-work-stealing\"\n";
        let tokio_art = emit_scheduler_binding_from_toml(tokio_toml, &spec).expect("tokio binding");
        assert_eq!(tokio_art.target, SchedulerTarget::TokioWorkStealing);
        assert!(tokio_art.zero_runtime_overhead);
        assert!(
            tokio_art
                .emitted_rust
                .contains("OrderSettlementCpsTokioDriver")
        );

        let dst_toml = "[package]\nname = \"demo\"\n[runtime]\nscheduler = \"dst-deterministic\"\n";
        let dst_art = emit_scheduler_binding_from_toml(dst_toml, &spec).expect("dst binding");
        assert_eq!(dst_art.target, SchedulerTarget::DstDeterministic);
        assert!(dst_art.deterministic_replay);
        assert!(!dst_art.uses_heap_alloc);
        assert!(dst_art.emitted_rust.contains("OrderSettlementCpsDstDriver"));

        let embassy_toml = "[runtime]\nscheduler = \"embassy-no-std\" # embedded\n";
        let embassy_art =
            emit_scheduler_binding_from_toml(embassy_toml, &spec).expect("embassy binding");
        assert_eq!(embassy_art.target, SchedulerTarget::EmbassyNoStd);
        assert_eq!(
            embassy_art.stack_budget_bytes,
            Some(EMBASSY_NOSTD_STACK_BUDGET_BYTES)
        );
        assert!(
            embassy_art
                .emitted_rust
                .contains("const _: () = assert!(512 <= 16384);")
        );

        // Oversized frame must fail Embassy 16 KiB static stack budget.
        let mut huge_spec = spec.clone();
        huge_spec.frame_bytes = EMBASSY_NOSTD_STACK_BUDGET_BYTES + 1;
        let err = emit_scheduler_binding(SchedulerTarget::EmbassyNoStd, &huge_spec)
            .expect_err("oversized frame must fail embassy stack check");
        assert_eq!(err.code, ERR_CONC_INVALID_CPS_CONFIG);
    }
}
