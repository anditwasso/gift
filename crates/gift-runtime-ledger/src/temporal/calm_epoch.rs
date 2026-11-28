// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::error::Error;
use std::fmt;

/// Distributed consistency epoch number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EpochId(pub u64);

/// Dataflow operator node ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlanNodeId(pub u32);

/// Globally unique distributed operation ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OpId(pub u64);

/// Aggregate operator kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggregateKind {
    Count,
    Sum,
    Min,
    Max,
    Avg,
}

/// Dataflow / ledger operator abstract syntax tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataflowOp {
    // --- Monotonic operators (CALM: coordination-free) ---
    Scan { relation: String },
    Filter { predicate: String },
    Project { columns: Vec<String> },
    Union,
    EquiJoin { key: String },
    AppendFact,
    LatticeMerge,
    MonotoneCounterAdd,

    // --- Non-monotonic operators (CALM: require an Epoch Seal barrier) ---
    AntiJoinNegation,
    UniversalForAll,
    Aggregate(AggregateKind),
    RetractDelete,
    CompareAndSwap,
    ThresholdCheck { limit_name: String },
    ChisholmDeadlineCheck,
}

/// Dataflow plan node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanNode {
    pub id: PlanNodeId,
    pub op: DataflowOp,
    pub inputs: Vec<PlanNodeId>,
}

/// Dataflow DAG.
#[derive(Debug, Default, Clone)]
pub struct DataflowPlan {
    pub nodes: BTreeMap<PlanNodeId, PlanNode>,
}

impl DataflowPlan {
    pub fn new() -> Self {
        Self {
            nodes: BTreeMap::new(),
        }
    }

    pub fn add_node(&mut self, id: u32, op: DataflowOp, inputs: &[u32]) {
        let node_id = PlanNodeId(id);
        self.nodes.insert(
            node_id,
            PlanNode {
                id: node_id,
                op,
                inputs: inputs.iter().copied().map(PlanNodeId).collect(),
            },
        );
    }
}

/// CALM monotonicity classification result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonotonicityClass {
    /// Logically monotonic: confluent and safe for coordination-free concurrent execution.
    Monotone,
    /// Non-monotonic: must wait for an Epoch Seal barrier before safe evaluation.
    NonMonotone { reason: &'static str },
}

/// CALM static analysis report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalmAnalysisReport {
    pub coordination_free: bool,
    pub node_classes: BTreeMap<PlanNodeId, MonotonicityClass>,
    /// Minimal set of nodes requiring an Epoch Seal barrier.
    pub barrier_nodes: BTreeSet<PlanNodeId>,
}

/// CALM and Epoch coordination error type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalmError {
    MissingInputNode {
        node: PlanNodeId,
        missing_input: PlanNodeId,
    },
    CyclicDataflowPlan,
    UnknownClusterNode(String),
    StaleEpochFenced {
        op_id: OpId,
        op_epoch: EpochId,
        current_epoch: EpochId,
    },
    NonMonotonicNodeWatermark {
        node: String,
        prev: EpochId,
        provided: EpochId,
    },
}

impl fmt::Display for CalmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingInputNode {
                node,
                missing_input,
            } => {
                write!(
                    f,
                    "node {:?} references missing input {:?}",
                    node, missing_input
                )
            }
            Self::CyclicDataflowPlan => write!(f, "dataflow plan contains a cycle"),
            Self::UnknownClusterNode(n) => write!(f, "unknown cluster node '{n}'"),
            Self::StaleEpochFenced {
                op_id,
                op_epoch,
                current_epoch,
            } => write!(
                f,
                "stale non-monotone op {:?} at epoch {} fenced by active epoch {}",
                op_id, op_epoch.0, current_epoch.0
            ),
            Self::NonMonotonicNodeWatermark {
                node,
                prev,
                provided,
            } => write!(
                f,
                "watermark regression on node '{node}': prev={}, provided={}",
                prev.0, provided.0
            ),
        }
    }
}

impl Error for CalmError {}

/// Static CALM monotonicity analyzer.
pub struct CalmAnalyzer;

impl CalmAnalyzer {
    #[inline]
    pub fn classify_op(op: &DataflowOp) -> MonotonicityClass {
        match op {
            DataflowOp::Scan { .. }
            | DataflowOp::Filter { .. }
            | DataflowOp::Project { .. }
            | DataflowOp::Union
            | DataflowOp::EquiJoin { .. }
            | DataflowOp::AppendFact
            | DataflowOp::LatticeMerge
            | DataflowOp::MonotoneCounterAdd => MonotonicityClass::Monotone,

            DataflowOp::AntiJoinNegation => MonotonicityClass::NonMonotone {
                reason: "set difference / negation requires closed-world completeness",
            },
            DataflowOp::UniversalForAll => MonotonicityClass::NonMonotone {
                reason: "universal quantification requires sealed epoch domain",
            },
            DataflowOp::Aggregate(_) => MonotonicityClass::NonMonotone {
                reason: "aggregation over open stream is non-monotone until epoch seal",
            },
            DataflowOp::RetractDelete => MonotonicityClass::NonMonotone {
                reason: "retraction breaks grow-only monotonicity",
            },
            DataflowOp::CompareAndSwap => MonotonicityClass::NonMonotone {
                reason: "CAS depends on absence of concurrent conflicting mutations",
            },
            DataflowOp::ThresholdCheck { .. } => MonotonicityClass::NonMonotone {
                reason: "global upper-bound/balance check requires coordination or escrow",
            },
            DataflowOp::ChisholmDeadlineCheck => MonotonicityClass::NonMonotone {
                reason: "detecting obligation non-fulfillment by deadline is negation-as-failure",
            },
        }
    }

    /// Validates DAG topology and performs static CALM monotonicity classification.
    pub fn analyze(plan: &DataflowPlan) -> Result<CalmAnalysisReport, CalmError> {
        let mut indegree: BTreeMap<PlanNodeId, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<PlanNodeId, Vec<PlanNodeId>> = BTreeMap::new();

        for (&id, node) in &plan.nodes {
            indegree.entry(id).or_insert(0);
            for &inp in &node.inputs {
                if !plan.nodes.contains_key(&inp) {
                    return Err(CalmError::MissingInputNode {
                        node: id,
                        missing_input: inp,
                    });
                }
                *indegree.entry(id).or_insert(0) += 1;
                dependents.entry(inp).or_default().push(id);
            }
        }

        let mut queue: VecDeque<PlanNodeId> = VecDeque::with_capacity(plan.nodes.len());
        for (&id, &deg) in &indegree {
            if deg == 0 {
                queue.push_back(id);
            }
        }

        let mut visited = 0usize;
        let mut node_classes = BTreeMap::new();
        let mut barrier_nodes = BTreeSet::new();

        while let Some(id) = queue.pop_front() {
            let Some(node) = plan.nodes.get(&id) else {
                continue;
            };
            visited += 1;
            let class = Self::classify_op(&node.op);
            if matches!(class, MonotonicityClass::NonMonotone { .. }) {
                barrier_nodes.insert(id);
            }
            node_classes.insert(id, class);

            if let Some(children) = dependents.get(&id) {
                for &child in children {
                    if let Some(deg) = indegree.get_mut(&child) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push_back(child);
                        }
                    }
                }
            }
        }

        if visited != plan.nodes.len() {
            return Err(CalmError::CyclicDataflowPlan);
        }

        Ok(CalmAnalysisReport {
            coordination_free: barrier_nodes.is_empty(),
            node_classes,
            barrier_nodes,
        })
    }
}

/// Operation envelope submitted to the distributed Epoch coordinator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmittedOp {
    pub op_id: OpId,
    pub epoch: EpochId,
    pub logical_ts: u64,
    pub origin_node: String,
    pub op: DataflowOp,
}

/// Coordinator scheduling decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchDecision {
    /// Monotonic operation: executes immediately without waiting for Epoch sealing.
    ExecuteImmediately { op_id: OpId, epoch: EpochId },
    /// Non-monotonic operation: queued at the barrier until the target Epoch seals.
    GatedOnEpochBarrier {
        op_id: OpId,
        required_epoch: EpochId,
    },
}

/// Sealed Epoch snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedEpoch {
    pub epoch: EpochId,
    /// Non-monotonic operations released in deterministic total order.
    pub released_non_monotone_ops: Vec<OpId>,
}

/// Distributed Epoch consistency coordinator.
#[derive(Debug)]
pub struct EpochCoordinator {
    current_epoch: EpochId,
    /// Highest confirmed Epoch watermark per cluster node.
    node_watermarks: BTreeMap<String, Option<EpochId>>,
    /// Pending non-monotonic operations grouped by Epoch.
    pending_barriers: BTreeMap<EpochId, Vec<SubmittedOp>>,
    /// History of sealed Epochs.
    sealed_epochs: BTreeMap<EpochId, SealedEpoch>,
    /// Log of coordination-free monotonic operations executed immediately.
    immediate_monotone_log: Vec<OpId>,
}

impl EpochCoordinator {
    pub fn new(cluster_nodes: impl IntoIterator<Item = String>) -> Self {
        let mut node_watermarks = BTreeMap::new();
        for node in cluster_nodes {
            node_watermarks.insert(node, None);
        }
        Self {
            current_epoch: EpochId(1),
            node_watermarks,
            pending_barriers: BTreeMap::new(),
            sealed_epochs: BTreeMap::new(),
            immediate_monotone_log: Vec::new(),
        }
    }

    #[inline]
    pub fn current_epoch(&self) -> EpochId {
        self.current_epoch
    }

    /// Submits an operation, routing monotonic ops directly and gating non-monotonic ops at the Epoch barrier.
    pub fn submit_op(&mut self, submitted: SubmittedOp) -> Result<DispatchDecision, CalmError> {
        if !self.node_watermarks.contains_key(&submitted.origin_node) {
            return Err(CalmError::UnknownClusterNode(submitted.origin_node));
        }

        match CalmAnalyzer::classify_op(&submitted.op) {
            MonotonicityClass::Monotone => {
                self.immediate_monotone_log.push(submitted.op_id);
                Ok(DispatchDecision::ExecuteImmediately {
                    op_id: submitted.op_id,
                    epoch: submitted.epoch,
                })
            }
            MonotonicityClass::NonMonotone { .. } => {
                // Fencing token guard: reject stale-epoch non-monotonic writes.
                if submitted.epoch < self.current_epoch {
                    return Err(CalmError::StaleEpochFenced {
                        op_id: submitted.op_id,
                        op_epoch: submitted.epoch,
                        current_epoch: self.current_epoch,
                    });
                }
                let op_id = submitted.op_id;
                let required_epoch = submitted.epoch;
                self.pending_barriers
                    .entry(required_epoch)
                    .or_default()
                    .push(submitted);
                Ok(DispatchDecision::GatedOnEpochBarrier {
                    op_id,
                    required_epoch,
                })
            }
        }
    }

    /// Reports a node watermark; automatically seals and advances `current_epoch` once all active nodes confirm.
    pub fn ack_node_watermark(
        &mut self,
        node: &str,
        completed_epoch: EpochId,
    ) -> Result<Vec<SealedEpoch>, CalmError> {
        let entry = self
            .node_watermarks
            .get_mut(node)
            .ok_or_else(|| CalmError::UnknownClusterNode(node.to_string()))?;

        if let Some(prev) = *entry
            && completed_epoch < prev
        {
            return Err(CalmError::NonMonotonicNodeWatermark {
                node: node.to_string(),
                prev,
                provided: completed_epoch,
            });
        }
        *entry = Some(completed_epoch);

        let Some(min_wm) = self.min_node_watermark() else {
            return Ok(Vec::new());
        };
        if min_wm < self.current_epoch {
            return Ok(Vec::new());
        }

        let seal_count = usize::try_from(
            min_wm
                .0
                .saturating_sub(self.current_epoch.0)
                .saturating_add(1),
        )
        .unwrap_or(1)
        .min(1024);
        let mut newly_sealed = Vec::with_capacity(seal_count);
        while self.current_epoch <= min_wm {
            let sealing = self.current_epoch;
            let released: Vec<OpId> = match self.pending_barriers.remove(&sealing) {
                Some(mut gated) => {
                    if gated.len() > 1 {
                        // Deterministic total ordering ensures all replicas execute non-monotonic ops in identical order.
                        gated.sort_unstable_by(|a, b| {
                            (a.epoch, a.logical_ts, a.origin_node.as_str(), a.op_id).cmp(&(
                                b.epoch,
                                b.logical_ts,
                                b.origin_node.as_str(),
                                b.op_id,
                            ))
                        });
                    }
                    gated.into_iter().map(|o| o.op_id).collect()
                }
                None => Vec::new(),
            };
            let snapshot = SealedEpoch {
                epoch: sealing,
                released_non_monotone_ops: released,
            };
            self.sealed_epochs.insert(sealing, snapshot.clone());
            newly_sealed.push(snapshot);
            if sealing.0 == u64::MAX {
                break;
            }
            self.current_epoch = EpochId(sealing.0 + 1);
        }

        Ok(newly_sealed)
    }

    #[inline]
    fn min_node_watermark(&self) -> Option<EpochId> {
        let mut min_wm: Option<EpochId> = None;
        for wm in self.node_watermarks.values() {
            let epoch = (*wm)?;
            min_wm = Some(match min_wm {
                Some(cur) if cur <= epoch => cur,
                _ => epoch,
            });
        }
        min_wm
    }

    #[inline]
    pub fn immediate_monotone_log(&self) -> &[OpId] {
        &self.immediate_monotone_log
    }
}

/// E2 (Eventual-to-Epoch) concurrent write payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum E2WritePayload {
    /// Monotonic grow-only set merge (naturally commutative and conflict-free).
    GSetMerge {
        key: String,
        elements: BTreeSet<String>,
    },
    /// Escrow quota debit (all pass within budget; excess debits are deterministically rejected with compensation).
    EscrowDebit { account: String, amount: u64 },
    /// Non-monotonic same-key state transition (deterministic total order picks one winner; losers receive E2 compensation).
    StateTransition {
        key: String,
        expected_state: String,
        next_state: String,
    },
}

/// E2 concurrent write request envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct E2WriteRequest {
    pub op_id: OpId,
    pub epoch: EpochId,
    pub logical_ts: u64,
    pub node_id: String,
    pub payload: E2WritePayload,
}

/// Single E2 conflict-resolution verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum E2ResolutionOutcome {
    Committed { op_id: OpId },
    RejectedWithCompensation { op_id: OpId, reason: String },
}

/// Deterministic E2 state store and conflict resolver.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct E2StateStore {
    pub gsets: BTreeMap<String, BTreeSet<String>>,
    pub escrow_balances: BTreeMap<String, u64>,
    pub entity_states: BTreeMap<String, String>,
}

impl E2StateStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves a batch of concurrent E2 write requests deterministically at an Epoch seal point.
    ///
    /// Guarantees confluence: regardless of input arrival order,
    /// the resulting state and verdict sequence are identical.
    pub fn resolve_epoch_batch(&mut self, requests: &[E2WriteRequest]) -> Vec<E2ResolutionOutcome> {
        let mut canonical: Vec<&E2WriteRequest> = requests.iter().collect();
        canonical.sort_by(|a, b| {
            (a.epoch, a.logical_ts, a.node_id.as_str(), a.op_id).cmp(&(
                b.epoch,
                b.logical_ts,
                b.node_id.as_str(),
                b.op_id,
            ))
        });

        let mut outcomes = Vec::with_capacity(canonical.len());
        for req in canonical {
            match &req.payload {
                E2WritePayload::GSetMerge { key, elements } => {
                    if let Some(set) = self.gsets.get_mut(key.as_str()) {
                        for elem in elements {
                            if !set.contains(elem.as_str()) {
                                set.insert(elem.clone());
                            }
                        }
                    } else {
                        self.gsets.insert(key.clone(), elements.clone());
                    }
                    outcomes.push(E2ResolutionOutcome::Committed { op_id: req.op_id });
                }
                E2WritePayload::EscrowDebit { account, amount } => {
                    if let Some(balance) = self.escrow_balances.get_mut(account.as_str()) {
                        if *balance >= *amount {
                            *balance -= *amount;
                            outcomes.push(E2ResolutionOutcome::Committed { op_id: req.op_id });
                        } else {
                            outcomes.push(E2ResolutionOutcome::RejectedWithCompensation {
                                op_id: req.op_id,
                                reason: format!(
                                    "escrow quota exhausted on '{account}': remaining={}, requested={amount}",
                                    *balance
                                ),
                            });
                        }
                    } else {
                        self.escrow_balances.insert(account.clone(), 0);
                        if *amount == 0 {
                            outcomes.push(E2ResolutionOutcome::Committed { op_id: req.op_id });
                        } else {
                            outcomes.push(E2ResolutionOutcome::RejectedWithCompensation {
                                op_id: req.op_id,
                                reason: format!(
                                    "escrow quota exhausted on '{account}': remaining=0, requested={amount}"
                                ),
                            });
                        }
                    }
                }
                E2WritePayload::StateTransition {
                    key,
                    expected_state,
                    next_state,
                } => {
                    let current = self
                        .entity_states
                        .get(key.as_str())
                        .map(String::as_str)
                        .unwrap_or("");
                    if current == expected_state.as_str() {
                        if let Some(slot) = self.entity_states.get_mut(key.as_str()) {
                            slot.clone_from(next_state);
                        } else {
                            self.entity_states.insert(key.clone(), next_state.clone());
                        }
                        outcomes.push(E2ResolutionOutcome::Committed { op_id: req.op_id });
                    } else {
                        outcomes.push(E2ResolutionOutcome::RejectedWithCompensation {
                            op_id: req.op_id,
                            reason: format!(
                                "concurrent E2 transition conflict on '{key}': expected='{expected_state}', actual='{current}'"
                            ),
                        });
                    }
                }
            }
        }
        outcomes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calm_static_analyzer_separates_monotone_and_barrier_ops() {
        let mut plan = DataflowPlan::new();
        plan.add_node(
            1,
            DataflowOp::Scan {
                relation: "payments".into(),
            },
            &[],
        );
        plan.add_node(
            2,
            DataflowOp::Filter {
                predicate: "amount > 0".into(),
            },
            &[1],
        );
        plan.add_node(
            3,
            DataflowOp::EquiJoin {
                key: "invoice_id".into(),
            },
            &[2],
        );
        // Purely monotonic pipeline -> coordination-free.
        let mono_report = CalmAnalyzer::analyze(&plan).unwrap();
        assert!(mono_report.coordination_free);
        assert!(mono_report.barrier_nodes.is_empty());

        // Append non-monotonic operators: Chisholm deadline check + aggregation.
        plan.add_node(4, DataflowOp::ChisholmDeadlineCheck, &[3]);
        plan.add_node(5, DataflowOp::Aggregate(AggregateKind::Sum), &[4]);
        let mixed_report = CalmAnalyzer::analyze(&plan).unwrap();
        assert!(!mixed_report.coordination_free);
        assert_eq!(
            mixed_report.barrier_nodes,
            BTreeSet::from([PlanNodeId(4), PlanNodeId(5)])
        );
    }

    #[test]
    fn epoch_coordinator_routes_monotone_immediately_and_gates_non_monotone() {
        let mut coord = EpochCoordinator::new(["node-a".into(), "node-b".into()]);

        // Monotonic operation bypasses coordination.
        let d1 = coord
            .submit_op(SubmittedOp {
                op_id: OpId(101),
                epoch: EpochId(1),
                logical_ts: 10,
                origin_node: "node-a".into(),
                op: DataflowOp::AppendFact,
            })
            .unwrap();
        assert_eq!(
            d1,
            DispatchDecision::ExecuteImmediately {
                op_id: OpId(101),
                epoch: EpochId(1),
            }
        );

        // Non-monotonic operation parks until Epoch 1 seals.
        let d2 = coord
            .submit_op(SubmittedOp {
                op_id: OpId(202),
                epoch: EpochId(1),
                logical_ts: 20,
                origin_node: "node-b".into(),
                op: DataflowOp::CompareAndSwap,
            })
            .unwrap();
        assert_eq!(
            d2,
            DispatchDecision::GatedOnEpochBarrier {
                op_id: OpId(202),
                required_epoch: EpochId(1),
            }
        );

        // With only node-a confirming, Epoch 1 is not yet sealed.
        assert!(
            coord
                .ack_node_watermark("node-a", EpochId(1))
                .unwrap()
                .is_empty()
        );
        assert_eq!(coord.current_epoch(), EpochId(1));

        // Once node-b confirms, Epoch 1 seals, releases OpId(202), and advances to Epoch 2.
        let sealed = coord.ack_node_watermark("node-b", EpochId(1)).unwrap();
        assert_eq!(sealed.len(), 1);
        assert_eq!(sealed[0].epoch, EpochId(1));
        assert_eq!(sealed[0].released_non_monotone_ops, vec![OpId(202)]);
        assert_eq!(coord.current_epoch(), EpochId(2));

        // Stale Epoch 1 non-monotonic write is rejected by fencing.
        let stale = coord.submit_op(SubmittedOp {
            op_id: OpId(303),
            epoch: EpochId(1),
            logical_ts: 30,
            origin_node: "node-a".into(),
            op: DataflowOp::RetractDelete,
        });
        assert!(matches!(stale, Err(CalmError::StaleEpochFenced { .. })));
    }

    #[test]
    fn e2_conflict_resolution_is_order_independent_and_preserves_invariants() {
        let op_gset_a = E2WriteRequest {
            op_id: OpId(1),
            epoch: EpochId(1),
            logical_ts: 10,
            node_id: "node-a".into(),
            payload: E2WritePayload::GSetMerge {
                key: "tags".into(),
                elements: BTreeSet::from(["verified".into()]),
            },
        };
        let op_gset_b = E2WriteRequest {
            op_id: OpId(2),
            epoch: EpochId(1),
            logical_ts: 10,
            node_id: "node-b".into(),
            payload: E2WritePayload::GSetMerge {
                key: "tags".into(),
                elements: BTreeSet::from(["settled".into()]),
            },
        };
        // Concurrent debits (balance 100): node-a debits 70 first; node-b debits 50 (overdraft rejected with compensation).
        let op_debit_a = E2WriteRequest {
            op_id: OpId(3),
            epoch: EpochId(1),
            logical_ts: 15,
            node_id: "node-a".into(),
            payload: E2WritePayload::EscrowDebit {
                account: "acct-1".into(),
                amount: 70,
            },
        };
        let op_debit_b = E2WriteRequest {
            op_id: OpId(4),
            epoch: EpochId(1),
            logical_ts: 16,
            node_id: "node-b".into(),
            payload: E2WritePayload::EscrowDebit {
                account: "acct-1".into(),
                amount: 50,
            },
        };
        // Concurrent state transition conflict: both expect "OPEN"; node-a transitions to "PAID", node-b to "CANCELLED".
        let op_tx_a = E2WriteRequest {
            op_id: OpId(5),
            epoch: EpochId(1),
            logical_ts: 20,
            node_id: "node-a".into(),
            payload: E2WritePayload::StateTransition {
                key: "order-9".into(),
                expected_state: "OPEN".into(),
                next_state: "PAID".into(),
            },
        };
        let op_tx_b = E2WriteRequest {
            op_id: OpId(6),
            epoch: EpochId(1),
            logical_ts: 20,
            node_id: "node-b".into(),
            payload: E2WritePayload::StateTransition {
                key: "order-9".into(),
                expected_state: "OPEN".into(),
                next_state: "CANCELLED".into(),
            },
        };

        let make_initial_store = || {
            let mut s = E2StateStore::new();
            s.escrow_balances.insert("acct-1".into(), 100);
            s.entity_states.insert("order-9".into(), "OPEN".into());
            s
        };

        // Replica 1 receives concurrent messages in forward order.
        let mut replica1 = make_initial_store();
        let out1 = replica1.resolve_epoch_batch(&[
            op_gset_a.clone(),
            op_gset_b.clone(),
            op_debit_a.clone(),
            op_debit_b.clone(),
            op_tx_a.clone(),
            op_tx_b.clone(),
        ]);

        // Replica 2 receives concurrent messages in reversed/shuffled order.
        let mut replica2 = make_initial_store();
        let out2 = replica2.resolve_epoch_batch(&[
            op_tx_b, op_debit_b, op_gset_b, op_tx_a, op_debit_a, op_gset_a,
        ]);

        // 1) Strong confluence: both replicas reach identical final state and verdict sequences.
        assert_eq!(replica1, replica2);
        assert_eq!(out1, out2);

        // 2) Invariant check: G-Set fully merged, non-negative balance (30 left), order-9 converges to "PAID".
        assert_eq!(
            replica1.gsets["tags"],
            BTreeSet::from(["settled".into(), "verified".into()])
        );
        assert_eq!(replica1.escrow_balances["acct-1"], 30);
        assert_eq!(replica1.entity_states["order-9"], "PAID");

        // 3) Conflict losers (OpId(4) overdraft, OpId(6) concurrent cancel) receive deterministic E2 compensation verdicts.
        assert!(matches!(
            out1[3],
            E2ResolutionOutcome::RejectedWithCompensation { op_id: OpId(4), .. }
        ));
        assert!(matches!(
            out1[5],
            E2ResolutionOutcome::RejectedWithCompensation { op_id: OpId(6), .. }
        ));
    }
}
