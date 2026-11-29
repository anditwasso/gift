// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

//! E-09 1,000-Seed Deterministic Simulation Testing (DST) Harness.
//!
//! Zero external dependencies beyond workspace `std` and `serde`.
//! Strictly enforces Gift runtime determinism laws:
//! - Zero `unsafe` (`#![forbid(unsafe_code)]`)
//! - Zero floating-point arithmetic (`f32`/`f64`)
//! - Zero `HashMap`/`HashSet` (strictly `BTreeMap`/`BTreeSet`)
//! - Zero wall-clock or OS entropy; all randomness flows from `SplitMix64`.
//!
//! After every single step of every seed, enforces:
//! 1. Noether total-funds conservation (`available + locked + committed == initial_budget`
//!    and sum of sharded node balances == initial cluster funds).
//! 2. Non-negative balance invariants across all ledger buckets and node accounts.
//! 3. Belnap `UnknownDisconnect` safety (no premature auto-void or CTD compensation).
//!
//! Any violation immediately halts the suite and returns the minimal reproducible
//! `(seed, step)` counterexample alongside the recent injected fault trace.

use crate::{BelnapVoucherState, EffectTier, LedgerError, ProbeResult, VoucherLedger};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const INITIAL_LEDGER_BUDGET: i128 = 1_000_000;
const INITIAL_NODE_BALANCE: i128 = 100_000;
const RECENT_FAULT_WINDOW: usize = 16;
const FNV1A_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01B3;

/// Deterministic 64-bit SplitMix64 pseudorandom number generator.
///
/// Bit-exact across all target architectures; uses strictly wrapping integer arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Initializes a `SplitMix64` stream from an arbitrary 64-bit `seed`.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advances the generator and returns the next deterministic `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic integer in `[0, upper_exclusive)`.
    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            return 0;
        }
        self.next_u64() % upper_exclusive
    }

    /// Returns a deterministic `usize` in `[0, upper_exclusive)`.
    pub fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            return 0;
        }
        (self.next_u64() % (upper_exclusive as u64)) as usize
    }

    /// Returns `true` with exact integer probability `bps / 10_000` (zero floats).
    pub fn chance_bps(&mut self, bps: u16) -> bool {
        if bps == 0 {
            return false;
        }
        if bps >= 10_000 {
            return true;
        }
        self.next_range(10_000) < u64::from(bps)
    }

    /// Returns the internal state word for diagnostics or checkpointing.
    pub const fn state(&self) -> u64 {
        self.state
    }
}

/// Fault categories injected by `FaultSchedule` during deterministic simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FaultKind {
    /// Bidirectional link cut between two simulated cluster nodes.
    NetworkPartition,
    /// Out-of-order delayed delivery of an in-flight protocol envelope.
    MessageReorder,
    /// Silent drop of an in-flight message on the wire.
    MessageDrop,
    /// Deterministic positive or negative logical clock offset on a node.
    ClockSkew,
    /// Abrupt fail-stop crash of a simulated node.
    NodeCrash,
    /// Recovery and rejoin of a previously crashed node.
    NodeRestart,
}

/// Concrete fault event emitted at a specific simulation step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaultEvent {
    pub step: usize,
    pub kind: FaultKind,
    pub node_id: u8,
    pub peer_node_id: Option<u8>,
    pub skew_delta_ms: i64,
    pub delay_steps: usize,
}

/// Deterministic fault injection schedule parameterized in basis points (`0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaultSchedule {
    pub partition_bps: u16,
    pub reorder_bps: u16,
    pub drop_bps: u16,
    pub clock_skew_bps: u16,
    pub crash_bps: u16,
    pub restart_bps: u16,
    pub max_clock_skew_ms: i64,
    pub max_reorder_delay_steps: usize,
    pub node_count: u8,
}

impl Default for FaultSchedule {
    fn default() -> Self {
        Self {
            partition_bps: 1_200,
            reorder_bps: 2_000,
            drop_bps: 1_500,
            clock_skew_bps: 1_800,
            crash_bps: 800,
            restart_bps: 3_500,
            max_clock_skew_ms: 5_000,
            max_reorder_delay_steps: 4,
            node_count: 3,
        }
    }
}

impl FaultSchedule {
    /// Returns the effective cluster size (clamped to at least 2 nodes).
    pub const fn effective_node_count(&self) -> u8 {
        if self.node_count < 2 {
            2
        } else {
            self.node_count
        }
    }

    /// Deterministically samples topology, clock, and crash/restart faults for `step`.
    pub fn sample_step_faults(
        &self,
        rng: &mut SplitMix64,
        step: usize,
        crashed_nodes: &BTreeSet<u8>,
    ) -> Vec<FaultEvent> {
        let nodes = self.effective_node_count();
        let mut events = Vec::new();

        if rng.chance_bps(self.partition_bps) {
            let a = rng.next_range(u64::from(nodes)) as u8;
            let offset = (rng.next_range(u64::from(nodes - 1)) + 1) as u8;
            let b = (a + offset) % nodes;
            events.push(FaultEvent {
                step,
                kind: FaultKind::NetworkPartition,
                node_id: a,
                peer_node_id: Some(b),
                skew_delta_ms: 0,
                delay_steps: 0,
            });
        }

        if rng.chance_bps(self.clock_skew_bps) {
            let node_id = rng.next_range(u64::from(nodes)) as u8;
            let bound = self.max_clock_skew_ms.unsigned_abs().max(1);
            let mag = (rng.next_range(bound) + 1) as i64;
            let skew_delta_ms = if rng.next_range(2) == 0 { mag } else { -mag };
            events.push(FaultEvent {
                step,
                kind: FaultKind::ClockSkew,
                node_id,
                peer_node_id: None,
                skew_delta_ms,
                delay_steps: 0,
            });
        }

        if !crashed_nodes.is_empty() && rng.chance_bps(self.restart_bps) {
            let idx = rng.next_usize(crashed_nodes.len());
            if let Some(&node_id) = crashed_nodes.iter().nth(idx) {
                events.push(FaultEvent {
                    step,
                    kind: FaultKind::NodeRestart,
                    node_id,
                    peer_node_id: None,
                    skew_delta_ms: 0,
                    delay_steps: 0,
                });
            }
        }

        // Keep at least one live node so progress and probes remain exercisable.
        if (crashed_nodes.len() + 1) < usize::from(nodes) && rng.chance_bps(self.crash_bps) {
            let live_nodes: Vec<u8> = (0..nodes)
                .filter(|id| !crashed_nodes.contains(id))
                .collect();
            if !live_nodes.is_empty() {
                let idx = rng.next_usize(live_nodes.len());
                if let Some(&node_id) = live_nodes.get(idx) {
                    events.push(FaultEvent {
                        step,
                        kind: FaultKind::NodeCrash,
                        node_id,
                        peer_node_id: None,
                        skew_delta_ms: 0,
                        delay_steps: 0,
                    });
                }
            }
        }

        events
    }
}

/// Specific invariant breach detected after a simulation step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvariantViolationKind {
    /// Noether total-funds conservation failed (`available + locked + committed != initial`
    /// or cluster account sum drifted).
    NoetherConservationBreach {
        scope: String,
        expected_total: i128,
        actual_total: i128,
    },
    /// A ledger budget bucket or node balance became strictly negative.
    NegativeBalance { bucket: String, balance: i128 },
    /// Recomputed locked voucher amounts diverged from `ledger.locked_budget()`.
    LockedAccountingMismatch { recorded_locked: i128 },
    /// Belnap `UnknownDisconnect` safety ban was violated.
    BelnapSafetyViolation { voucher_id: u128, detail: String },
}

/// Minimal reproducible counterexample returned immediately upon any invariant violation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counterexample {
    pub seed: u64,
    pub step: usize,
    pub violation: InvariantViolationKind,
    pub available_budget: i128,
    pub locked_budget: i128,
    pub committed_budget: i128,
    pub initial_budget: i128,
    pub recent_faults: Vec<FaultEvent>,
}

/// Deterministic outcome of executing a single DST seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedRunOutcome {
    pub seed: u64,
    pub steps_executed: usize,
    pub counterexample: Option<Counterexample>,
    pub fault_counts: BTreeMap<FaultKind, u64>,
    pub vouchers_reserved: u64,
    pub vouchers_committed: u64,
    pub vouchers_aborted: u64,
    pub conflicts_arbitrated: u64,
    pub trace_digest: u64,
}

/// Aggregated report produced by `run_dst_1000_suite`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DstSuiteReport {
    pub seeds_requested: u64,
    pub seeds_executed: u64,
    pub steps_per_seed: usize,
    pub total_steps_executed: u64,
    pub passed: bool,
    pub minimal_counterexample: Option<Counterexample>,
    pub fault_counts: BTreeMap<FaultKind, u64>,
    pub total_vouchers_reserved: u64,
    pub total_vouchers_committed: u64,
    pub total_vouchers_aborted: u64,
    pub total_conflicts_arbitrated: u64,
    pub final_trace_digest: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InFlightMessage {
    voucher_id: u128,
    src_node: u8,
    dst_node: u8,
    receipt_hash: String,
    remote_executed: bool,
}

/// Verifies Noether total-funds conservation and non-negative balance invariants.
pub fn check_ledger_invariants(
    ledger: &VoucherLedger,
    node_balances: &BTreeMap<u8, i128>,
    expected_node_total: i128,
) -> Result<(), InvariantViolationKind> {
    if ledger.available_budget() < 0 {
        return Err(InvariantViolationKind::NegativeBalance {
            bucket: "available_budget".to_string(),
            balance: ledger.available_budget(),
        });
    }
    if ledger.locked_budget() < 0 {
        return Err(InvariantViolationKind::NegativeBalance {
            bucket: "locked_budget".to_string(),
            balance: ledger.locked_budget(),
        });
    }
    if ledger.committed_budget() < 0 {
        return Err(InvariantViolationKind::NegativeBalance {
            bucket: "committed_budget".to_string(),
            balance: ledger.committed_budget(),
        });
    }

    let actual_ledger_total = ledger
        .available_budget()
        .checked_add(ledger.locked_budget())
        .and_then(|v| v.checked_add(ledger.committed_budget()))
        .ok_or_else(|| InvariantViolationKind::NoetherConservationBreach {
            scope: "voucher_ledger_overflow".to_string(),
            expected_total: ledger.initial_budget(),
            actual_total: i128::MAX,
        })?;

    if actual_ledger_total != ledger.initial_budget() {
        return Err(InvariantViolationKind::NoetherConservationBreach {
            scope: "voucher_ledger".to_string(),
            expected_total: ledger.initial_budget(),
            actual_total: actual_ledger_total,
        });
    }

    if !ledger.verify_budget_conservation() {
        return Err(InvariantViolationKind::LockedAccountingMismatch {
            recorded_locked: ledger.locked_budget(),
        });
    }

    let mut actual_node_total: i128 = 0;
    for (&node_id, &balance) in node_balances {
        if balance < 0 {
            return Err(InvariantViolationKind::NegativeBalance {
                bucket: format!("node_{node_id}"),
                balance,
            });
        }
        actual_node_total = actual_node_total.checked_add(balance).ok_or_else(|| {
            InvariantViolationKind::NoetherConservationBreach {
                scope: "cluster_node_balances_overflow".to_string(),
                expected_total: expected_node_total,
                actual_total: i128::MAX,
            }
        })?;
    }

    if actual_node_total != expected_node_total {
        return Err(InvariantViolationKind::NoetherConservationBreach {
            scope: "cluster_node_balances".to_string(),
            expected_total: expected_node_total,
            actual_total: actual_node_total,
        });
    }

    Ok(())
}

/// Runs a single deterministic seed for up to `steps_per_seed` steps under `schedule`.
///
/// Immediately returns a `Counterexample` if any step violates Noether conservation,
/// non-negative balances, or Belnap `UnknownDisconnect` safety.
pub fn run_single_seed(
    seed: u64,
    steps_per_seed: usize,
    schedule: FaultSchedule,
) -> SeedRunOutcome {
    let mut rng = SplitMix64::new(seed);
    let nodes = schedule.effective_node_count();

    let Ok(mut ledger) = VoucherLedger::new(INITIAL_LEDGER_BUDGET) else {
        return SeedRunOutcome {
            seed,
            steps_executed: 0,
            counterexample: Some(Counterexample {
                seed,
                step: 0,
                violation: InvariantViolationKind::NegativeBalance {
                    bucket: "initial_budget".to_string(),
                    balance: INITIAL_LEDGER_BUDGET,
                },
                available_budget: 0,
                locked_budget: 0,
                committed_budget: 0,
                initial_budget: INITIAL_LEDGER_BUDGET,
                recent_faults: Vec::new(),
            }),
            fault_counts: zero_fault_counts(),
            vouchers_reserved: 0,
            vouchers_committed: 0,
            vouchers_aborted: 0,
            conflicts_arbitrated: 0,
            trace_digest: fnv1a_mix_u64(FNV1A_OFFSET_BASIS, seed),
        };
    };
    let mut node_balances: BTreeMap<u8, i128> = BTreeMap::new();
    let mut node_clocks_ms: BTreeMap<u8, i64> = BTreeMap::new();
    for node_id in 0..nodes {
        node_balances.insert(node_id, INITIAL_NODE_BALANCE);
        node_clocks_ms.insert(node_id, 0);
    }
    let expected_node_total = i128::from(nodes) * INITIAL_NODE_BALANCE;

    let mut partitioned_links: BTreeSet<(u8, u8)> = BTreeSet::new();
    let mut crashed_nodes: BTreeSet<u8> = BTreeSet::new();
    let mut in_flight: BTreeMap<usize, Vec<InFlightMessage>> = BTreeMap::new();
    let mut remote_receipts: BTreeMap<u128, String> = BTreeMap::new();
    let mut fault_counts = zero_fault_counts();
    let mut recent_faults: Vec<FaultEvent> = Vec::new();
    let mut vouchers_reserved: u64 = 0;
    let mut trace_digest = fnv1a_mix_u64(FNV1A_OFFSET_BASIS, seed);

    for step in 0..steps_per_seed {
        // 1. Sample and apply topology, clock skew, and crash/restart faults.
        let step_faults = schedule.sample_step_faults(&mut rng, step, &crashed_nodes);
        for ev in step_faults {
            *fault_counts.entry(ev.kind).or_insert(0) += 1;
            match ev.kind {
                FaultKind::NetworkPartition => {
                    if let Some(peer) = ev.peer_node_id {
                        let link = canonical_pair(ev.node_id, peer);
                        if !partitioned_links.remove(&link) {
                            partitioned_links.insert(link);
                        }
                    }
                }
                FaultKind::ClockSkew => {
                    let clock = node_clocks_ms.entry(ev.node_id).or_insert(0);
                    *clock = clock.saturating_add(ev.skew_delta_ms);
                }
                FaultKind::NodeCrash => {
                    crashed_nodes.insert(ev.node_id);
                }
                FaultKind::NodeRestart => {
                    crashed_nodes.remove(&ev.node_id);
                }
                FaultKind::MessageReorder | FaultKind::MessageDrop => {}
            }
            push_recent_fault(&mut recent_faults, ev);
        }

        // Advance logical clocks monotonically for all live nodes.
        for node_id in 0..nodes {
            if !crashed_nodes.contains(&node_id)
                && let Some(clock) = node_clocks_ms.get_mut(&node_id)
            {
                *clock = clock.saturating_add(10);
            }
        }

        // 2. Deliver any delayed/reordered messages scheduled for this step.
        if let Some(messages) = in_flight.remove(&step) {
            for msg in messages {
                let blocked = crashed_nodes.contains(&msg.src_node)
                    || crashed_nodes.contains(&msg.dst_node)
                    || partitioned_links.contains(&canonical_pair(msg.src_node, msg.dst_node));
                if blocked {
                    if matches!(
                        ledger.state(msg.voucher_id),
                        Some(BelnapVoucherState::ReservePending)
                    ) {
                        let _ = ledger.mark_disconnect_unknown(msg.voucher_id);
                        if let Some(violation) = verify_unknown_safety(&mut ledger, msg.voucher_id)
                        {
                            return build_failed_outcome(FailedOutcomeInput {
                                seed,
                                step,
                                violation,
                                ledger: &ledger,
                                recent_faults,
                                fault_counts,
                                vouchers_reserved,
                                trace_digest,
                            });
                        }
                    }
                } else if msg.remote_executed {
                    remote_receipts.insert(msg.voucher_id, msg.receipt_hash.clone());
                    let _ = ledger.apply_readonly_probe(
                        msg.voucher_id,
                        ProbeResult::ConfirmedCommitted {
                            receipt_hash: msg.receipt_hash,
                        },
                    );
                } else {
                    let _ = ledger.apply_readonly_probe(
                        msg.voucher_id,
                        ProbeResult::ConfirmedNotExecuted {
                            reason: "delayed_delivery_not_executed".to_string(),
                        },
                    );
                }
            }
        }

        // 3. Issue a deterministic ledger or cluster transfer workload step.
        let op = rng.next_range(5);
        match op {
            0 | 1 => {
                let voucher_id = ((u128::from(seed) + 1) << 32) | (step as u128);
                let tier = match rng.next_range(3) {
                    0 => EffectTier::IdempotentKeyed,
                    1 => EffectTier::VerifiableAtMostOnce,
                    _ => EffectTier::OpaqueIrreversible,
                };
                let amount = i128::from(rng.next_range(3_500) + 50);
                let src_node = rng.next_range(u64::from(nodes)) as u8;
                let dst_node = (src_node + 1 + rng.next_range(u64::from(nodes - 1)) as u8) % nodes;

                if ledger.reserve(voucher_id, tier, amount).is_ok() {
                    vouchers_reserved += 1;
                    let receipt_hash = format!("rcpt-{seed:016x}-{step:08x}");

                    if rng.chance_bps(schedule.drop_bps) {
                        *fault_counts.entry(FaultKind::MessageDrop).or_insert(0) += 1;
                        push_recent_fault(
                            &mut recent_faults,
                            FaultEvent {
                                step,
                                kind: FaultKind::MessageDrop,
                                node_id: src_node,
                                peer_node_id: Some(dst_node),
                                skew_delta_ms: 0,
                                delay_steps: 0,
                            },
                        );
                        if rng.next_range(2) == 0 {
                            remote_receipts.insert(voucher_id, receipt_hash);
                        }
                        let _ = ledger.mark_disconnect_unknown(voucher_id);
                        if let Some(violation) = verify_unknown_safety(&mut ledger, voucher_id) {
                            return build_failed_outcome(FailedOutcomeInput {
                                seed,
                                step,
                                violation,
                                ledger: &ledger,
                                recent_faults,
                                fault_counts,
                                vouchers_reserved,
                                trace_digest,
                            });
                        }
                    } else if rng.chance_bps(schedule.reorder_bps) {
                        let max_delay = schedule.max_reorder_delay_steps.max(1);
                        let delay_steps = rng.next_usize(max_delay) + 1;
                        *fault_counts.entry(FaultKind::MessageReorder).or_insert(0) += 1;
                        push_recent_fault(
                            &mut recent_faults,
                            FaultEvent {
                                step,
                                kind: FaultKind::MessageReorder,
                                node_id: src_node,
                                peer_node_id: Some(dst_node),
                                skew_delta_ms: 0,
                                delay_steps,
                            },
                        );
                        let deliver_step = step.saturating_add(delay_steps);
                        let remote_executed = rng.next_range(3) != 0;
                        in_flight
                            .entry(deliver_step)
                            .or_default()
                            .push(InFlightMessage {
                                voucher_id,
                                src_node,
                                dst_node,
                                receipt_hash,
                                remote_executed,
                            });
                    } else if crashed_nodes.contains(&src_node)
                        || crashed_nodes.contains(&dst_node)
                        || partitioned_links.contains(&canonical_pair(src_node, dst_node))
                    {
                        let _ = ledger.mark_disconnect_unknown(voucher_id);
                        if let Some(violation) = verify_unknown_safety(&mut ledger, voucher_id) {
                            return build_failed_outcome(FailedOutcomeInput {
                                seed,
                                step,
                                violation,
                                ledger: &ledger,
                                recent_faults,
                                fault_counts,
                                vouchers_reserved,
                                trace_digest,
                            });
                        }
                    } else {
                        remote_receipts.insert(voucher_id, receipt_hash.clone());
                        let _ = ledger.commit(voucher_id, receipt_hash);
                    }
                }
            }
            2 => {
                // Reconcile an active UnknownDisconnect voucher via read-only probe.
                let unknowns = ledger.active_unknown_ids();
                if !unknowns.is_empty() {
                    let idx = rng.next_usize(unknowns.len());
                    if let Some(&voucher_id) = unknowns.iter().nth(idx) {
                        let probe = if rng.next_range(4) == 0 {
                            ProbeResult::StillIndeterminate
                        } else if let Some(rcpt) = remote_receipts.get(&voucher_id) {
                            ProbeResult::ConfirmedCommitted {
                                receipt_hash: rcpt.clone(),
                            }
                        } else {
                            ProbeResult::ConfirmedNotExecuted {
                                reason: "dst_probe_not_executed".to_string(),
                            }
                        };
                        let _ = ledger.apply_readonly_probe(voucher_id, probe);
                    }
                }
            }
            3 => {
                // Atomic conservation-preserving transfer across two live, unpartitioned nodes.
                let src = rng.next_range(u64::from(nodes)) as u8;
                let dst = (src + 1 + rng.next_range(u64::from(nodes - 1)) as u8) % nodes;
                let can_transfer = !crashed_nodes.contains(&src)
                    && !crashed_nodes.contains(&dst)
                    && !partitioned_links.contains(&canonical_pair(src, dst));
                if can_transfer {
                    let src_bal = node_balances.get(&src).copied().unwrap_or(0);
                    let transfer = i128::from(rng.next_range(2_500) + 1);
                    if src_bal >= transfer
                        && let (Some(next_src), Some(next_dst)) = (
                            src_bal.checked_sub(transfer),
                            node_balances
                                .get(&dst)
                                .copied()
                                .unwrap_or(0)
                                .checked_add(transfer),
                        )
                    {
                        node_balances.insert(src, next_src);
                        node_balances.insert(dst, next_dst);
                    }
                }
            }
            _ => {
                // Attempt CTD compensation or conflict escalation on a committed voucher.
                let committed_ids: Vec<(u128, EffectTier)> = ledger
                    .vouchers()
                    .iter()
                    .filter_map(|(&id, rec)| match rec.state {
                        BelnapVoucherState::Committed { .. } => Some((id, rec.tier)),
                        _ => None,
                    })
                    .collect();
                if !committed_ids.is_empty() {
                    let idx = rng.next_usize(committed_ids.len());
                    if let Some(&(voucher_id, tier)) = committed_ids.get(idx) {
                        if rng.next_range(5) == 0 {
                            let conflict_rcpt = format!("rcpt-conflict-{seed:016x}-{step:08x}");
                            let _ = ledger.apply_readonly_probe(
                                voucher_id,
                                ProbeResult::ConfirmedCommitted {
                                    receipt_hash: conflict_rcpt,
                                },
                            );
                        } else if tier != EffectTier::OpaqueIrreversible {
                            let _ = ledger.attempt_ctd_compensation(voucher_id);
                        }
                    }
                }
            }
        }

        // 4. Mandatory post-step Noether conservation & non-negative balance check.
        if let Err(violation) =
            check_ledger_invariants(&ledger, &node_balances, expected_node_total)
        {
            return build_failed_outcome(FailedOutcomeInput {
                seed,
                step,
                violation,
                ledger: &ledger,
                recent_faults,
                fault_counts,
                vouchers_reserved,
                trace_digest,
            });
        }

        // 5. Mix step state into the bit-exact trace digest.
        trace_digest = fnv1a_mix_u64(trace_digest, step as u64);
        trace_digest = fnv1a_mix_u64(trace_digest, ledger.available_budget() as u64);
        trace_digest = fnv1a_mix_u64(trace_digest, ledger.locked_budget() as u64);
        trace_digest = fnv1a_mix_u64(trace_digest, ledger.committed_budget() as u64);
        for (&node_id, &bal) in &node_balances {
            trace_digest = fnv1a_mix_u64(trace_digest, u64::from(node_id));
            trace_digest = fnv1a_mix_u64(trace_digest, bal as u64);
        }
        for (&node_id, &clk) in &node_clocks_ms {
            trace_digest = fnv1a_mix_u64(trace_digest, u64::from(node_id));
            trace_digest = fnv1a_mix_u64(trace_digest, clk as u64);
        }
    }

    let (vouchers_committed, vouchers_aborted, conflicts_arbitrated) =
        summarize_voucher_states(&ledger);

    SeedRunOutcome {
        seed,
        steps_executed: steps_per_seed,
        counterexample: None,
        fault_counts,
        vouchers_reserved,
        vouchers_committed,
        vouchers_aborted,
        conflicts_arbitrated,
        trace_digest,
    }
}

/// Executes the E-09 deterministic simulation suite with a custom `FaultSchedule`.
pub fn run_dst_suite_with_schedule(
    seeds: u64,
    steps_per_seed: usize,
    schedule: FaultSchedule,
) -> DstSuiteReport {
    let mut fault_counts = zero_fault_counts();
    let mut seeds_executed: u64 = 0;
    let mut total_steps_executed: u64 = 0;
    let mut total_vouchers_reserved: u64 = 0;
    let mut total_vouchers_committed: u64 = 0;
    let mut total_vouchers_aborted: u64 = 0;
    let mut total_conflicts_arbitrated: u64 = 0;
    let mut final_trace_digest = FNV1A_OFFSET_BASIS;

    for seed in 0..seeds {
        let outcome = run_single_seed(seed, steps_per_seed, schedule);
        seeds_executed += 1;
        total_steps_executed += outcome.steps_executed as u64;
        total_vouchers_reserved += outcome.vouchers_reserved;
        total_vouchers_committed += outcome.vouchers_committed;
        total_vouchers_aborted += outcome.vouchers_aborted;
        total_conflicts_arbitrated += outcome.conflicts_arbitrated;
        final_trace_digest = fnv1a_mix_u64(final_trace_digest, outcome.trace_digest);

        for (kind, count) in outcome.fault_counts {
            *fault_counts.entry(kind).or_insert(0) += count;
        }

        if let Some(counterexample) = outcome.counterexample {
            return DstSuiteReport {
                seeds_requested: seeds,
                seeds_executed,
                steps_per_seed,
                total_steps_executed,
                passed: false,
                minimal_counterexample: Some(counterexample),
                fault_counts,
                total_vouchers_reserved,
                total_vouchers_committed,
                total_vouchers_aborted,
                total_conflicts_arbitrated,
                final_trace_digest,
            };
        }
    }

    DstSuiteReport {
        seeds_requested: seeds,
        seeds_executed,
        steps_per_seed,
        total_steps_executed,
        passed: true,
        minimal_counterexample: None,
        fault_counts,
        total_vouchers_reserved,
        total_vouchers_committed,
        total_vouchers_aborted,
        total_conflicts_arbitrated,
        final_trace_digest,
    }
}

/// Runs the canonical E-09 1,000-seed deterministic simulation testing suite.
///
/// For each seed in `0..seeds` and each step in `0..steps_per_seed`, injects faults
/// according to `FaultSchedule::default()` and verifies Noether total-funds conservation
/// and non-negative balance invariants after every step.
pub fn run_dst_1000_suite(seeds: u64, steps_per_seed: usize) -> DstSuiteReport {
    run_dst_suite_with_schedule(seeds, steps_per_seed, FaultSchedule::default())
}


/// Result produced by the deterministic Zeller `ddmin` counterexample shrinker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdminReport<T> {
    pub original_len: usize,
    pub minimized: Vec<T>,
    pub predicate_evals: usize,
}

/// Deterministic Zeller `ddmin` delta-debugging shrinker.
///
/// Reduces `trace` to a 1-minimal failing subsequence (removing any single element causes
/// `fails` to return `false`) using strictly safe slicing and deterministic traversal order.
pub fn ddmin_shrink_trace<T: Clone, F: FnMut(&[T]) -> bool>(
    trace: &[T],
    mut fails: F,
) -> DdminReport<T> {
    let original_len = trace.len();
    let mut predicate_evals: usize = 0;

    if trace.is_empty() {
        return DdminReport {
            original_len: 0,
            minimized: Vec::new(),
            predicate_evals: 0,
        };
    }

    predicate_evals = predicate_evals.saturating_add(1);
    if !fails(trace) {
        return DdminReport {
            original_len,
            minimized: trace.to_vec(),
            predicate_evals,
        };
    }

    let mut current: Vec<T> = trace.to_vec();
    let mut granularity: usize = 2;

    while current.len() >= 2 {
        let n = granularity.min(current.len());
        let base_chunk = current.len() / n;
        let remainder = current.len() % n;

        let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(n);
        let mut cursor: usize = 0;
        for idx in 0..n {
            let chunk_len = base_chunk + usize::from(idx < remainder);
            let next_cursor = cursor.saturating_add(chunk_len);
            ranges.push((cursor, next_cursor));
            cursor = next_cursor;
        }

        let mut reduced = false;

        // 1. Try reducing to a single chunk subset.
        for &(start, end) in &ranges {
            if let Some(sub) = current.get(start..end) {
                predicate_evals = predicate_evals.saturating_add(1);
                if fails(sub) {
                    current = sub.to_vec();
                    granularity = 2;
                    reduced = true;
                    break;
                }
            }
        }
        if reduced {
            continue;
        }

        // 2. Try removing one chunk (complement).
        for &(start, end) in &ranges {
            let mut complement = Vec::with_capacity(current.len().saturating_sub(end - start));
            if let Some(prefix) = current.get(..start) {
                complement.extend_from_slice(prefix);
            }
            if let Some(suffix) = current.get(end..) {
                complement.extend_from_slice(suffix);
            }
            if complement.is_empty() {
                continue;
            }
            predicate_evals = predicate_evals.saturating_add(1);
            if fails(&complement) {
                current = complement;
                granularity = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
        }
        if reduced {
            continue;
        }

        // 3. Increase granularity until 1-minimal fixpoint is reached.
        if granularity >= current.len() {
            break;
        }
        granularity = granularity.saturating_mul(2).min(current.len());
    }

    DdminReport {
        original_len,
        minimized: current,
        predicate_evals,
    }
}

/// Convenience `ddmin` shrinker specialized for DST [`FaultEvent`] traces.
pub fn shrink_fault_events<F: FnMut(&[FaultEvent]) -> bool>(
    faults: &[FaultEvent],
    fails: F,
) -> DdminReport<FaultEvent> {
    ddmin_shrink_trace(faults, fails)
}

fn verify_unknown_safety(
    ledger: &mut VoucherLedger,
    voucher_id: u128,
) -> Option<InvariantViolationKind> {
    if ledger.attempt_auto_void(voucher_id) != Err(LedgerError::ForbiddenAutoVoidOnUnknown) {
        return Some(InvariantViolationKind::BelnapSafetyViolation {
            voucher_id,
            detail: "attempt_auto_void was not rejected on UnknownDisconnect".to_string(),
        });
    }
    if ledger.attempt_ctd_compensation(voucher_id) != Err(LedgerError::ForbiddenCtdOnUnknown) {
        return Some(InvariantViolationKind::BelnapSafetyViolation {
            voucher_id,
            detail: "attempt_ctd_compensation was not rejected on UnknownDisconnect".to_string(),
        });
    }
    None
}

struct FailedOutcomeInput<'a> {
    seed: u64,
    step: usize,
    violation: InvariantViolationKind,
    ledger: &'a VoucherLedger,
    recent_faults: Vec<FaultEvent>,
    fault_counts: BTreeMap<FaultKind, u64>,
    vouchers_reserved: u64,
    trace_digest: u64,
}

fn build_failed_outcome(input: FailedOutcomeInput<'_>) -> SeedRunOutcome {
    let (vouchers_committed, vouchers_aborted, conflicts_arbitrated) =
        summarize_voucher_states(input.ledger);
    SeedRunOutcome {
        seed: input.seed,
        steps_executed: input.step + 1,
        counterexample: Some(Counterexample {
            seed: input.seed,
            step: input.step,
            violation: input.violation,
            available_budget: input.ledger.available_budget(),
            locked_budget: input.ledger.locked_budget(),
            committed_budget: input.ledger.committed_budget(),
            initial_budget: input.ledger.initial_budget(),
            recent_faults: input.recent_faults,
        }),
        fault_counts: input.fault_counts,
        vouchers_reserved: input.vouchers_reserved,
        vouchers_committed,
        vouchers_aborted,
        conflicts_arbitrated,
        trace_digest: input.trace_digest,
    }
}

fn summarize_voucher_states(ledger: &VoucherLedger) -> (u64, u64, u64) {
    let mut committed = 0u64;
    let mut aborted = 0u64;
    let mut conflicts = 0u64;
    for rec in ledger.vouchers().values() {
        match rec.state {
            BelnapVoucherState::Committed { .. } => committed += 1,
            BelnapVoucherState::Aborted { .. } => aborted += 1,
            BelnapVoucherState::ConflictArbitration { .. } => conflicts += 1,
            BelnapVoucherState::ReservePending | BelnapVoucherState::UnknownDisconnect { .. } => {}
        }
    }
    (committed, aborted, conflicts)
}

fn zero_fault_counts() -> BTreeMap<FaultKind, u64> {
    let mut map = BTreeMap::new();
    map.insert(FaultKind::NetworkPartition, 0);
    map.insert(FaultKind::MessageReorder, 0);
    map.insert(FaultKind::MessageDrop, 0);
    map.insert(FaultKind::ClockSkew, 0);
    map.insert(FaultKind::NodeCrash, 0);
    map.insert(FaultKind::NodeRestart, 0);
    map
}

fn push_recent_fault(window: &mut Vec<FaultEvent>, ev: FaultEvent) {
    if window.len() == RECENT_FAULT_WINDOW {
        window.remove(0);
    }
    window.push(ev);
}

fn canonical_pair(a: u8, b: u8) -> (u8, u8) {
    if a <= b { (a, b) } else { (b, a) }
}

fn fnv1a_mix_u64(mut hash: u64, value: u64) -> u64 {
    for byte in value.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_bit_exact_reproducibility() {
        let mut a = SplitMix64::new(0x0123_4567_89AB_CDEF);
        let mut b = SplitMix64::new(0x0123_4567_89AB_CDEF);
        let mut c = SplitMix64::new(0xFEDC_BA98_7654_3210);

        let mut seq_a = Vec::with_capacity(64);
        let mut seq_b = Vec::with_capacity(64);
        let mut seq_c = Vec::with_capacity(64);
        for _ in 0..64 {
            seq_a.push(a.next_u64());
            seq_b.push(b.next_u64());
            seq_c.push(c.next_u64());
        }

        assert_eq!(seq_a, seq_b);
        assert_eq!(a.state(), b.state());
        assert_ne!(seq_a, seq_c);
    }

    #[test]
    fn single_seed_bit_exact_reproducibility() {
        let schedule = FaultSchedule::default();
        let run_one = run_single_seed(42, 128, schedule);
        let run_two = run_single_seed(42, 128, schedule);

        assert!(run_one.counterexample.is_none());
        assert_eq!(run_one, run_two);
    }

    #[test]
    fn dst_suite_bit_exact_reproducibility_and_fault_coverage() {
        let report_a = run_dst_1000_suite(64, 48);
        let report_b = run_dst_1000_suite(64, 48);

        assert!(report_a.passed);
        assert!(report_a.minimal_counterexample.is_none());
        assert_eq!(report_a, report_b);

        for kind in [
            FaultKind::NetworkPartition,
            FaultKind::MessageReorder,
            FaultKind::MessageDrop,
            FaultKind::ClockSkew,
            FaultKind::NodeCrash,
            FaultKind::NodeRestart,
        ] {
            let count = report_a.fault_counts.get(&kind).copied().unwrap_or(0);
            assert!(count > 0, "expected fault kind {kind:?} to be exercised");
        }
    }

    #[test]
    fn dst_1000_seeds_conservation_passes() {
        let report = run_dst_1000_suite(1_000, 16);
        assert!(report.passed);
        assert_eq!(report.seeds_executed, 1_000);
        assert_eq!(report.total_steps_executed, 16_000);
        assert!(report.minimal_counterexample.is_none());
    }

    #[test]
    fn invariant_checker_detects_noether_breach_and_negative_balance() {
        let ledger = VoucherLedger::new(1_000).expect("valid budget");

        let mut broken_sum = BTreeMap::new();
        broken_sum.insert(0, 500);
        broken_sum.insert(1, 499);
        assert_eq!(
            check_ledger_invariants(&ledger, &broken_sum, 1_000),
            Err(InvariantViolationKind::NoetherConservationBreach {
                scope: "cluster_node_balances".to_string(),
                expected_total: 1_000,
                actual_total: 999,
            })
        );

        let mut negative_node = BTreeMap::new();
        negative_node.insert(0, -1);
        negative_node.insert(1, 1_001);
        assert_eq!(
            check_ledger_invariants(&ledger, &negative_node, 1_000),
            Err(InvariantViolationKind::NegativeBalance {
                bucket: "node_0".to_string(),
                balance: -1,
            })
        );
    }

    #[test]
    fn ddmin_shrinks_fault_trace_to_1_minimal_subset() {
        let mut trace = Vec::new();
        for step in 0..32_usize {
            let kind = match step {
                5 => FaultKind::NetworkPartition,
                19 => FaultKind::NodeCrash,
                s if s % 3 == 0 => FaultKind::ClockSkew,
                s if s % 2 == 0 => FaultKind::MessageReorder,
                _ => FaultKind::MessageDrop,
            };
            trace.push(FaultEvent {
                step,
                kind,
                node_id: (step % 3) as u8,
                peer_node_id: if kind == FaultKind::NetworkPartition {
                    Some(1)
                } else {
                    None
                },
                skew_delta_ms: if kind == FaultKind::ClockSkew { 25 } else { 0 },
                delay_steps: if kind == FaultKind::MessageReorder { 2 } else { 0 },
            });
        }

        let predicate = |events: &[FaultEvent]| -> bool {
            let mut saw_partition_5 = false;
            for ev in events {
                if ev.step == 5 && ev.kind == FaultKind::NetworkPartition {
                    saw_partition_5 = true;
                } else if saw_partition_5 && ev.step == 19 && ev.kind == FaultKind::NodeCrash {
                    return true;
                }
            }
            false
        };

        let rep_a = shrink_fault_events(&trace, predicate);
        let rep_b = shrink_fault_events(&trace, predicate);
        assert_eq!(rep_a, rep_b, "ddmin must be 100% deterministic");
        assert_eq!(rep_a.original_len, 32);
        assert_eq!(rep_a.minimized.len(), 2);
        assert_eq!(rep_a.minimized[0].step, 5);
        assert_eq!(rep_a.minimized[0].kind, FaultKind::NetworkPartition);
        assert_eq!(rep_a.minimized[1].step, 19);
        assert_eq!(rep_a.minimized[1].kind, FaultKind::NodeCrash);
        assert!(predicate(&rep_a.minimized));

        // Verify strict 1-minimality: dropping any single element clears the failure.
        for drop_idx in 0..rep_a.minimized.len() {
            let mut sub = rep_a.minimized.clone();
            sub.remove(drop_idx);
            assert!(
                !predicate(&sub),
                "1-minimal trace must not fail after removing element {drop_idx}"
            );
        }
    }

    #[test]
    fn ddmin_handles_empty_and_non_failing_traces_without_panic() {
        let empty: Vec<FaultEvent> = Vec::new();
        let rep_empty = shrink_fault_events(&empty, |_| true);
        assert_eq!(rep_empty.original_len, 0);
        assert!(rep_empty.minimized.is_empty());

        let single = vec![FaultEvent {
            step: 0,
            kind: FaultKind::NodeCrash,
            node_id: 0,
            peer_node_id: None,
            skew_delta_ms: 0,
            delay_steps: 0,
        }];
        let rep_pass = shrink_fault_events(&single, |_| false);
        assert_eq!(rep_pass.minimized, single);
    }
}
