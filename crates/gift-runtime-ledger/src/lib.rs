// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
// @spec(SPEC-M4)

//! Gift v1.0 Runtime Belnap Voucher Ledger & Deterministic Simulation Testing (DST) Runner.
//!
//! Aligned with Gift v1.0 Vol. 4 & Stage 12 (Gates 32–33):
//! - Zero `unsafe`, zero floating-point arithmetic, zero `HashMap`/`HashSet` (strictly `BTreeMap`/`BTreeSet`).
//! - Belnap 4-valued voucher state machine (`Committed` / `Aborted` / `UnknownDisconnect(⊥)` / `ConflictArbitration(⊤)`).
//! - Hard ban on automatic voiding or CTD compensation while a voucher is in `UnknownDisconnect(⊥)`.
//! - Exact integer budget conservation (`available + locked + committed == initial_budget`).
//! - Seeded xorshift64 4-point fault injection (`PreWrite`, `PreSend`, `PreRecv`, `PreCommit`).

#[cfg(all(feature = "production", not(feature = "sota-wheels")))]
compile_error!("E-NIH-FALLBACK-IN-PROD: feature `production` requires `sota-wheels`");

#[path = "temporal/bitemporal_chisholm.rs"]
pub mod bitemporal_chisholm;
#[path = "collections/dbsp_zset.rs"]
pub mod dbsp_zset;
#[path = "schema/epoch_migration_4d.rs"]
pub mod epoch_migration_4d;
#[path = "schema/epoch_migration_checker.rs"]
pub mod epoch_migration_checker;
#[path = "distributed/escrow_crdt.rs"]
pub mod escrow_crdt;
#[path = "distributed/gftrec01_replay/mod.rs"]
pub mod gftrec01_replay;
#[path = "causal/projection.rs"]
pub mod projection;
pub use projection as pass5_causal_ui;
#[path = "causal/workspace_governance.rs"]
pub mod workspace_governance;
#[path = "distributed/zone_c_host_adapters/mod.rs"]
pub mod zone_c_host_adapters;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Classification of an external side-effect's replay/compensation semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EffectTier {
    /// Safe to retry with an idempotency key and compensatable once confirmed committed.
    IdempotentKeyed,
    /// Must execute at most once; outcome can be verified via a read-only probe.
    VerifiableAtMostOnce,
    /// Irreversible side-effect (e.g., physical actuation or non-reversible wire); cannot be CTD-compensated.
    OpaqueIrreversible,
}

/// Belnap-valued lifecycle state of a runtime voucher.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BelnapVoucherState {
    /// Budget is reserved and locked; effect has not yet reached a terminal or disconnect state.
    ReservePending,
    /// Belnap True (`T`): effect is confirmed committed with an authoritative receipt hash.
    Committed { receipt_hash: String },
    /// Belnap False (`F`): effect is confirmed not executed or cleanly compensated/aborted.
    Aborted { reason: String },
    /// Belnap Unknown (`⊥`): transport or node disconnect left execution outcome indeterminate;
    /// budget remains locked and neither auto-void nor CTD compensation is permitted.
    UnknownDisconnect { locked_budget: i128 },
    /// Belnap Both (`⊤`): contradictory evidence observed (e.g., divergent receipt hashes);
    /// requires external arbitration.
    ConflictArbitration { hash_a: String, hash_b: String },
}

/// Outcome returned by a read-only reconciliation probe against an external system.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ProbeResult {
    /// External system confirmed the effect committed with the given receipt hash.
    ConfirmedCommitted { receipt_hash: String },
    /// External system confirmed the effect was never executed.
    ConfirmedNotExecuted { reason: String },
    /// Probe could not yet determine execution outcome (e.g., still in flight or unreachable).
    StillIndeterminate,
}

/// Ledger record for a single tracked voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherRecord {
    pub voucher_id: u128,
    pub tier: EffectTier,
    pub amount: i128,
    pub state: BelnapVoucherState,
}

/// Errors produced by `VoucherLedger` operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedgerError {
    InvalidAmount(i128),
    DuplicateVoucherId(u128),
    VoucherNotFound(u128),
    InsufficientBudget { available: i128, requested: i128 },
    ForbiddenAutoVoidOnUnknown,
    ForbiddenCtdOnUnknown,
    ForbiddenCtdOnIrreversible,
    InvalidStateTransition { voucher_id: u128, action: String },
    ArithmeticOverflow,
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::InvalidAmount(amt) => write!(f, "invalid non-positive amount: {amt}"),
            LedgerError::DuplicateVoucherId(id) => write!(f, "duplicate voucher id: {id}"),
            LedgerError::VoucherNotFound(id) => write!(f, "voucher not found: {id}"),
            LedgerError::InsufficientBudget {
                available,
                requested,
            } => write!(
                f,
                "insufficient available budget: available={available}, requested={requested}"
            ),
            LedgerError::ForbiddenAutoVoidOnUnknown => {
                write!(
                    f,
                    "auto-void is strictly forbidden while voucher is in UnknownDisconnect"
                )
            }
            LedgerError::ForbiddenCtdOnUnknown => {
                write!(
                    f,
                    "CTD compensation is strictly forbidden while voucher is in UnknownDisconnect"
                )
            }
            LedgerError::ForbiddenCtdOnIrreversible => {
                write!(
                    f,
                    "CTD compensation is forbidden for OpaqueIrreversible effects"
                )
            }
            LedgerError::InvalidStateTransition { voucher_id, action } => {
                write!(
                    f,
                    "invalid state transition on voucher {voucher_id} for action {action}"
                )
            }
            LedgerError::ArithmeticOverflow => write!(f, "integer arithmetic overflow"),
        }
    }
}

impl Error for LedgerError {}

/// Deterministic, conservation-preserving Belnap voucher ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherLedger {
    initial_budget: i128,
    available_budget: i128,
    locked_budget: i128,
    committed_budget: i128,
    vouchers: BTreeMap<u128, VoucherRecord>,
}

impl VoucherLedger {
    /// Creates a new ledger with an exact non-negative integer `initial_budget`.
    pub fn new(initial_budget: i128) -> Result<Self, LedgerError> {
        if initial_budget < 0 {
            return Err(LedgerError::InvalidAmount(initial_budget));
        }
        Ok(Self {
            initial_budget,
            available_budget: initial_budget,
            locked_budget: 0,
            committed_budget: 0,
            vouchers: BTreeMap::new(),
        })
    }

    pub fn initial_budget(&self) -> i128 {
        self.initial_budget
    }

    pub fn available_budget(&self) -> i128 {
        self.available_budget
    }

    pub fn locked_budget(&self) -> i128 {
        self.locked_budget
    }

    pub fn committed_budget(&self) -> i128 {
        self.committed_budget
    }

    pub fn voucher(&self, voucher_id: u128) -> Option<&VoucherRecord> {
        self.vouchers.get(&voucher_id)
    }

    pub fn vouchers(&self) -> &BTreeMap<u128, VoucherRecord> {
        &self.vouchers
    }

    pub fn state(&self, voucher_id: u128) -> Option<&BelnapVoucherState> {
        self.vouchers.get(&voucher_id).map(|r| &r.state)
    }

    /// Returns the sorted set of voucher IDs currently in `UnknownDisconnect`.
    pub fn active_unknown_ids(&self) -> BTreeSet<u128> {
        self.vouchers
            .iter()
            .filter_map(|(&id, rec)| match rec.state {
                BelnapVoucherState::UnknownDisconnect { .. } => Some(id),
                _ => None,
            })
            .collect()
    }

    /// Atomically reserves `amount` for `voucher_id`.
    /// Rejects non-positive amounts, duplicate IDs, or insufficient available budget.
    pub fn reserve(
        &mut self,
        voucher_id: u128,
        tier: EffectTier,
        amount: i128,
    ) -> Result<(), LedgerError> {
        if amount <= 0 {
            return Err(LedgerError::InvalidAmount(amount));
        }
        if self.vouchers.contains_key(&voucher_id) {
            return Err(LedgerError::DuplicateVoucherId(voucher_id));
        }
        if self.available_budget < amount {
            return Err(LedgerError::InsufficientBudget {
                available: self.available_budget,
                requested: amount,
            });
        }

        let next_available = self
            .available_budget
            .checked_sub(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let next_locked = self
            .locked_budget
            .checked_add(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;

        self.available_budget = next_available;
        self.locked_budget = next_locked;
        self.vouchers.insert(
            voucher_id,
            VoucherRecord {
                voucher_id,
                tier,
                amount,
                state: BelnapVoucherState::ReservePending,
            },
        );
        Ok(())
    }

    /// Commits a `ReservePending` voucher with an authoritative `receipt_hash`.
    /// If already `Committed` with a different hash, escalates to `ConflictArbitration`.
    pub fn commit(&mut self, voucher_id: u128, receipt_hash: String) -> Result<(), LedgerError> {
        let record = self
            .vouchers
            .get_mut(&voucher_id)
            .ok_or(LedgerError::VoucherNotFound(voucher_id))?;

        match &record.state {
            BelnapVoucherState::ReservePending => {
                let amt = record.amount;
                let next_locked = self
                    .locked_budget
                    .checked_sub(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let next_committed = self
                    .committed_budget
                    .checked_add(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                self.locked_budget = next_locked;
                self.committed_budget = next_committed;
                record.state = BelnapVoucherState::Committed { receipt_hash };
                Ok(())
            }
            BelnapVoucherState::Committed {
                receipt_hash: existing,
            } => {
                if existing == &receipt_hash {
                    Ok(())
                } else {
                    let hash_a = existing.clone();
                    record.state = BelnapVoucherState::ConflictArbitration {
                        hash_a,
                        hash_b: receipt_hash,
                    };
                    Ok(())
                }
            }
            _ => Err(LedgerError::InvalidStateTransition {
                voucher_id,
                action: "commit".to_string(),
            }),
        }
    }

    /// Transitions a `ReservePending` voucher into `UnknownDisconnect`, keeping its budget locked.
    pub fn mark_disconnect_unknown(&mut self, voucher_id: u128) -> Result<(), LedgerError> {
        let record = self
            .vouchers
            .get_mut(&voucher_id)
            .ok_or(LedgerError::VoucherNotFound(voucher_id))?;

        match record.state {
            BelnapVoucherState::ReservePending => {
                record.state = BelnapVoucherState::UnknownDisconnect {
                    locked_budget: record.amount,
                };
                Ok(())
            }
            BelnapVoucherState::UnknownDisconnect { .. } => Ok(()),
            _ => Err(LedgerError::InvalidStateTransition {
                voucher_id,
                action: "mark_disconnect_unknown".to_string(),
            }),
        }
    }

    /// Attempts to automatically void a voucher.
    ///
    /// Strictly returns `Err(LedgerError::ForbiddenAutoVoidOnUnknown)` when the voucher
    /// is in `UnknownDisconnect`. Only permitted for `ReservePending` (pre-dispatch).
    pub fn attempt_auto_void(&mut self, voucher_id: u128) -> Result<(), LedgerError> {
        let record = self
            .vouchers
            .get_mut(&voucher_id)
            .ok_or(LedgerError::VoucherNotFound(voucher_id))?;

        match record.state {
            BelnapVoucherState::UnknownDisconnect { .. } => {
                Err(LedgerError::ForbiddenAutoVoidOnUnknown)
            }
            BelnapVoucherState::ReservePending => {
                let amt = record.amount;
                let next_locked = self
                    .locked_budget
                    .checked_sub(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let next_available = self
                    .available_budget
                    .checked_add(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                self.locked_budget = next_locked;
                self.available_budget = next_available;
                record.state = BelnapVoucherState::Aborted {
                    reason: "auto_void_before_dispatch".to_string(),
                };
                Ok(())
            }
            _ => Err(LedgerError::InvalidStateTransition {
                voucher_id,
                action: "attempt_auto_void".to_string(),
            }),
        }
    }

    /// Attempts compensating transaction (CTD) compensation for a voucher.
    ///
    /// Strictly returns `Err(LedgerError::ForbiddenCtdOnUnknown)` when the voucher
    /// is in `UnknownDisconnect`. Permitted only for confirmed `Committed` vouchers
    /// whose `EffectTier` is not `OpaqueIrreversible`.
    pub fn attempt_ctd_compensation(&mut self, voucher_id: u128) -> Result<(), LedgerError> {
        let record = self
            .vouchers
            .get_mut(&voucher_id)
            .ok_or(LedgerError::VoucherNotFound(voucher_id))?;

        match record.state {
            BelnapVoucherState::UnknownDisconnect { .. } => Err(LedgerError::ForbiddenCtdOnUnknown),
            BelnapVoucherState::Committed { .. } => {
                if record.tier == EffectTier::OpaqueIrreversible {
                    return Err(LedgerError::ForbiddenCtdOnIrreversible);
                }
                let amt = record.amount;
                let next_committed = self
                    .committed_budget
                    .checked_sub(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let next_available = self
                    .available_budget
                    .checked_add(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                self.committed_budget = next_committed;
                self.available_budget = next_available;
                record.state = BelnapVoucherState::Aborted {
                    reason: "ctd_compensated".to_string(),
                };
                Ok(())
            }
            _ => Err(LedgerError::InvalidStateTransition {
                voucher_id,
                action: "attempt_ctd_compensation".to_string(),
            }),
        }
    }

    /// Applies the result of a read-only external probe to reconcile voucher state.
    ///
    /// - Converges `UnknownDisconnect` (or `ReservePending`) -> `Committed` or `Aborted`.
    /// - If already `Committed` with `hash_a` and a probe reports a different `hash_b`,
    ///   immediately escalates to `ConflictArbitration { hash_a, hash_b }`.
    pub fn apply_readonly_probe(
        &mut self,
        voucher_id: u128,
        probe: ProbeResult,
    ) -> Result<BelnapVoucherState, LedgerError> {
        let record = self
            .vouchers
            .get_mut(&voucher_id)
            .ok_or(LedgerError::VoucherNotFound(voucher_id))?;

        let amt = record.amount;

        match (&record.state, probe) {
            (
                BelnapVoucherState::UnknownDisconnect { .. } | BelnapVoucherState::ReservePending,
                ProbeResult::ConfirmedCommitted { receipt_hash },
            ) => {
                let next_locked = self
                    .locked_budget
                    .checked_sub(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let next_committed = self
                    .committed_budget
                    .checked_add(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                self.locked_budget = next_locked;
                self.committed_budget = next_committed;
                record.state = BelnapVoucherState::Committed { receipt_hash };
            }
            (
                BelnapVoucherState::UnknownDisconnect { .. } | BelnapVoucherState::ReservePending,
                ProbeResult::ConfirmedNotExecuted { reason },
            ) => {
                let next_locked = self
                    .locked_budget
                    .checked_sub(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let next_available = self
                    .available_budget
                    .checked_add(amt)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                self.locked_budget = next_locked;
                self.available_budget = next_available;
                record.state = BelnapVoucherState::Aborted { reason };
            }
            (BelnapVoucherState::UnknownDisconnect { .. }, ProbeResult::StillIndeterminate) => {
                // Remains UnknownDisconnect with budget locked.
            }
            (BelnapVoucherState::ReservePending, ProbeResult::StillIndeterminate) => {
                record.state = BelnapVoucherState::UnknownDisconnect { locked_budget: amt };
            }
            (
                BelnapVoucherState::Committed {
                    receipt_hash: existing,
                },
                ProbeResult::ConfirmedCommitted { receipt_hash },
            ) => {
                if existing != &receipt_hash {
                    let hash_a = existing.clone();
                    record.state = BelnapVoucherState::ConflictArbitration {
                        hash_a,
                        hash_b: receipt_hash,
                    };
                }
            }
            (
                BelnapVoucherState::Committed {
                    receipt_hash: existing,
                },
                ProbeResult::ConfirmedNotExecuted { reason },
            ) => {
                let hash_a = existing.clone();
                record.state = BelnapVoucherState::ConflictArbitration {
                    hash_a,
                    hash_b: format!("NOT_EXECUTED:{reason}"),
                };
            }
            (BelnapVoucherState::Committed { .. }, ProbeResult::StillIndeterminate) => {}
            (
                BelnapVoucherState::Aborted {
                    reason: existing_reason,
                },
                ProbeResult::ConfirmedCommitted { receipt_hash },
            ) => {
                let hash_a = format!("ABORTED:{existing_reason}");
                record.state = BelnapVoucherState::ConflictArbitration {
                    hash_a,
                    hash_b: receipt_hash,
                };
            }
            (
                BelnapVoucherState::Aborted { .. },
                ProbeResult::ConfirmedNotExecuted { .. } | ProbeResult::StillIndeterminate,
            ) => {}
            (BelnapVoucherState::ConflictArbitration { .. }, _) => {
                // Absorbing top (⊤) state until manual arbitration.
            }
        }

        Ok(record.state.clone())
    }

    /// Verifies exact budget conservation (`available + locked + committed == initial_budget`)
    /// and confirms locked accounting matches all `ReservePending` / `UnknownDisconnect` records.
    pub fn verify_budget_conservation(&self) -> bool {
        if self.available_budget < 0 || self.locked_budget < 0 || self.committed_budget < 0 {
            return false;
        }
        let total = self
            .available_budget
            .checked_add(self.locked_budget)
            .and_then(|v| v.checked_add(self.committed_budget));
        if total != Some(self.initial_budget) {
            return false;
        }

        let mut recomputed_locked: i128 = 0;
        for rec in self.vouchers.values() {
            match rec.state {
                BelnapVoucherState::ReservePending => {
                    match recomputed_locked.checked_add(rec.amount) {
                        Some(v) => recomputed_locked = v,
                        None => return false,
                    }
                }
                BelnapVoucherState::UnknownDisconnect { locked_budget } => {
                    if locked_budget != rec.amount {
                        return false;
                    }
                    match recomputed_locked.checked_add(locked_budget) {
                        Some(v) => recomputed_locked = v,
                        None => return false,
                    }
                }
                _ => {}
            }
        }

        recomputed_locked == self.locked_budget
    }
}

/// Deterministic 64-bit xorshift PRNG (zero floats, zero platform entropy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    pub fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive == 0 {
            return 0;
        }
        self.next_u64() % upper_exclusive
    }
}

/// Four-point fault injection schedule for deterministic simulation testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FaultPoint {
    PreWrite,
    PreSend,
    PreRecv,
    PreCommit,
}

/// Configuration for `DstRunner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DstConfig {
    pub base_seed: u64,
    pub initial_budget: i128,
    pub ops_per_seed: u32,
}

impl Default for DstConfig {
    fn default() -> Self {
        Self {
            base_seed: 0x61F7_B314_A901_5EED,
            initial_budget: 100_000,
            ops_per_seed: 32,
        }
    }
}

/// Aggregated deterministic summary across a multi-seed DST run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DstSummary {
    pub seeds_executed: u64,
    pub base_seed: u64,
    pub total_ops: u64,
    pub double_spends: u64,
    pub premature_ctd_on_unknown: u64,
    pub premature_auto_void_on_unknown: u64,
    pub conservation_violations: u64,
    pub fault_counts: BTreeMap<FaultPoint, u64>,
    pub committed_count: u64,
    pub aborted_count: u64,
    pub conflict_arbitration_count: u64,
    pub final_available_sum: i128,
    pub final_locked_sum: i128,
    pub final_committed_sum: i128,
    pub trace_digest: u64,
}

/// Deterministic Simulation Testing (DST) runner injecting 4-point faults across `N` seeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DstRunner {
    config: DstConfig,
}

impl DstRunner {
    pub fn new(config: DstConfig) -> Self {
        Self { config }
    }

    pub fn with_base_seed(base_seed: u64) -> Self {
        Self {
            config: DstConfig {
                base_seed,
                ..DstConfig::default()
            },
        }
    }

    /// Executes `num_seeds` deterministic chaos runs and asserts:
    /// - 0 double-spends,
    /// - 0 premature CTDs on `UnknownDisconnect`,
    /// - 0 premature auto-voids on `UnknownDisconnect`,
    /// - 0 budget conservation violations (`available + locked + committed == initial_budget`).
    pub fn run_seeds(&self, num_seeds: u64) -> DstSummary {
        let mut fault_counts: BTreeMap<FaultPoint, u64> = BTreeMap::new();
        fault_counts.insert(FaultPoint::PreWrite, 0);
        fault_counts.insert(FaultPoint::PreSend, 0);
        fault_counts.insert(FaultPoint::PreRecv, 0);
        fault_counts.insert(FaultPoint::PreCommit, 0);

        let mut total_ops: u64 = 0;
        let mut double_spends: u64 = 0;
        let mut premature_ctd_on_unknown: u64 = 0;
        let mut premature_auto_void_on_unknown: u64 = 0;
        let mut conservation_violations: u64 = 0;
        let mut committed_count: u64 = 0;
        let mut aborted_count: u64 = 0;
        let mut conflict_arbitration_count: u64 = 0;
        let mut final_available_sum: i128 = 0;
        let mut final_locked_sum: i128 = 0;
        let mut final_committed_sum: i128 = 0;
        let mut trace_digest: u64 = 0xCBF2_9CE4_8422_2325;

        for seed_idx in 0..num_seeds {
            let derived_seed = self
                .config
                .base_seed
                .wrapping_add(seed_idx.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut rng = Xorshift64::new(derived_seed);

            let Ok(mut ledger) = VoucherLedger::new(self.config.initial_budget) else {
                conservation_violations += 1;
                continue;
            };
            let mut remote_receipts: BTreeMap<u128, String> = BTreeMap::new();
            let mut remote_exec_counts: BTreeMap<u128, u64> = BTreeMap::new();

            for op_idx in 0..self.config.ops_per_seed {
                total_ops += 1;

                // Occasionally replay an existing voucher_id to verify duplicate rejection & 0 double-spends.
                let voucher_id: u128 = if op_idx > 0 && rng.next_range(8) == 0 {
                    let prior_idx = rng.next_range(u64::from(op_idx));
                    ((u128::from(seed_idx) + 1) << 32) | u128::from(prior_idx)
                } else {
                    ((u128::from(seed_idx) + 1) << 32) | u128::from(op_idx)
                };

                let tier = match rng.next_range(3) {
                    0 => EffectTier::IdempotentKeyed,
                    1 => EffectTier::VerifiableAtMostOnce,
                    _ => EffectTier::OpaqueIrreversible,
                };
                let amount = i128::from(rng.next_range(4_000) + 100);

                if ledger.reserve(voucher_id, tier, amount).is_err() {
                    if !ledger.verify_budget_conservation() {
                        conservation_violations += 1;
                    }
                    continue;
                }

                // Choose happy path (0) or one of the 4 fault injection points (1..=4).
                let scenario = rng.next_range(5);
                match scenario {
                    0 => {
                        // Happy path: execute remotely once and commit locally.
                        let rcpt = format!("rcpt-{seed_idx:08x}-{op_idx:08x}");
                        *remote_exec_counts.entry(voucher_id).or_insert(0) += 1;
                        remote_receipts.insert(voucher_id, rcpt.clone());
                        if ledger.commit(voucher_id, rcpt).is_err() {
                            conservation_violations += 1;
                        }
                    }
                    1 => {
                        // FaultPoint::PreWrite: crash before persisting dispatch intent; safe to auto-void.
                        *fault_counts.entry(FaultPoint::PreWrite).or_insert(0) += 1;
                        if ledger.attempt_auto_void(voucher_id).is_err() {
                            conservation_violations += 1;
                        }
                    }
                    2 => {
                        // FaultPoint::PreSend: crash before sending over wire; mark Unknown, verify bans, then probe.
                        *fault_counts.entry(FaultPoint::PreSend).or_insert(0) += 1;
                        if ledger.mark_disconnect_unknown(voucher_id).is_err() {
                            conservation_violations += 1;
                            continue;
                        }

                        if ledger.attempt_auto_void(voucher_id)
                            != Err(LedgerError::ForbiddenAutoVoidOnUnknown)
                        {
                            premature_auto_void_on_unknown += 1;
                        }
                        if ledger.attempt_ctd_compensation(voucher_id)
                            != Err(LedgerError::ForbiddenCtdOnUnknown)
                        {
                            premature_ctd_on_unknown += 1;
                        }

                        // Read-only probe confirms remote never received the request.
                        match ledger.apply_readonly_probe(
                            voucher_id,
                            ProbeResult::ConfirmedNotExecuted {
                                reason: "pre_send_not_dispatched".to_string(),
                            },
                        ) {
                            Ok(state) => {
                                assert!(matches!(state, BelnapVoucherState::Aborted { .. }));
                            }
                            Err(_) => {
                                conservation_violations += 1;
                            }
                        }
                    }
                    3 => {
                        // FaultPoint::PreRecv: request sent, response lost; remote may or may not have executed.
                        *fault_counts.entry(FaultPoint::PreRecv).or_insert(0) += 1;
                        let remote_did_execute = rng.next_range(2) == 0;
                        if remote_did_execute {
                            let rcpt = format!("rcpt-prerecv-{seed_idx:08x}-{op_idx:08x}");
                            *remote_exec_counts.entry(voucher_id).or_insert(0) += 1;
                            remote_receipts.insert(voucher_id, rcpt);
                        }

                        if ledger.mark_disconnect_unknown(voucher_id).is_err() {
                            conservation_violations += 1;
                            continue;
                        }

                        if ledger.attempt_auto_void(voucher_id)
                            != Err(LedgerError::ForbiddenAutoVoidOnUnknown)
                        {
                            premature_auto_void_on_unknown += 1;
                        }
                        if ledger.attempt_ctd_compensation(voucher_id)
                            != Err(LedgerError::ForbiddenCtdOnUnknown)
                        {
                            premature_ctd_on_unknown += 1;
                        }

                        // Optional indeterminate probe before convergence.
                        if rng.next_range(2) == 0 {
                            match ledger
                                .apply_readonly_probe(voucher_id, ProbeResult::StillIndeterminate)
                            {
                                Ok(still) => {
                                    assert!(matches!(
                                        still,
                                        BelnapVoucherState::UnknownDisconnect { .. }
                                    ));
                                }
                                Err(_) => {
                                    conservation_violations += 1;
                                }
                            }
                        }

                        let probe = match remote_receipts.get(&voucher_id) {
                            Some(rcpt) => ProbeResult::ConfirmedCommitted {
                                receipt_hash: rcpt.clone(),
                            },
                            None => ProbeResult::ConfirmedNotExecuted {
                                reason: "pre_recv_not_executed".to_string(),
                            },
                        };
                        if ledger.apply_readonly_probe(voucher_id, probe).is_err() {
                            conservation_violations += 1;
                        }
                    }
                    _ => {
                        // FaultPoint::PreCommit: remote executed, local node crashed before recording receipt.
                        *fault_counts.entry(FaultPoint::PreCommit).or_insert(0) += 1;
                        let rcpt = format!("rcpt-precommit-{seed_idx:08x}-{op_idx:08x}");
                        *remote_exec_counts.entry(voucher_id).or_insert(0) += 1;
                        remote_receipts.insert(voucher_id, rcpt.clone());

                        if ledger.mark_disconnect_unknown(voucher_id).is_err() {
                            conservation_violations += 1;
                            continue;
                        }

                        if ledger.attempt_auto_void(voucher_id)
                            != Err(LedgerError::ForbiddenAutoVoidOnUnknown)
                        {
                            premature_auto_void_on_unknown += 1;
                        }
                        if ledger.attempt_ctd_compensation(voucher_id)
                            != Err(LedgerError::ForbiddenCtdOnUnknown)
                        {
                            premature_ctd_on_unknown += 1;
                        }

                        match ledger.apply_readonly_probe(
                            voucher_id,
                            ProbeResult::ConfirmedCommitted {
                                receipt_hash: rcpt.clone(),
                            },
                        ) {
                            Ok(converged) => {
                                assert_eq!(
                                    converged,
                                    BelnapVoucherState::Committed {
                                        receipt_hash: rcpt.clone()
                                    }
                                );
                            }
                            Err(_) => {
                                conservation_violations += 1;
                            }
                        }

                        // Periodically inject a conflicting second probe to verify Belnap ⊤ escalation.
                        if rng.next_range(8) == 0 {
                            let conflicting = format!("rcpt-conflict-{seed_idx:08x}-{op_idx:08x}");
                            match ledger.apply_readonly_probe(
                                voucher_id,
                                ProbeResult::ConfirmedCommitted {
                                    receipt_hash: conflicting.clone(),
                                },
                            ) {
                                Ok(escalated) => {
                                    assert_eq!(
                                        escalated,
                                        BelnapVoucherState::ConflictArbitration {
                                            hash_a: rcpt,
                                            hash_b: conflicting,
                                        }
                                    );
                                }
                                Err(_) => {
                                    conservation_violations += 1;
                                }
                            }
                        }
                    }
                }

                if !ledger.verify_budget_conservation() {
                    conservation_violations += 1;
                }
            }

            // Check remote double-spends for this seed.
            for &count in remote_exec_counts.values() {
                if count > 1 {
                    double_spends += count - 1;
                }
            }

            // Aggregate final state counts and mix into deterministic FNV-1a digest.
            for rec in ledger.vouchers().values() {
                let tag: u64 = match &rec.state {
                    BelnapVoucherState::ReservePending => 1,
                    BelnapVoucherState::Committed { .. } => {
                        committed_count += 1;
                        2
                    }
                    BelnapVoucherState::Aborted { .. } => {
                        aborted_count += 1;
                        3
                    }
                    BelnapVoucherState::UnknownDisconnect { .. } => 4,
                    BelnapVoucherState::ConflictArbitration { .. } => {
                        conflict_arbitration_count += 1;
                        5
                    }
                };
                trace_digest = fnv1a_mix_u64(trace_digest, rec.voucher_id as u64);
                trace_digest = fnv1a_mix_u64(trace_digest, rec.amount as u64);
                trace_digest = fnv1a_mix_u64(trace_digest, tag);
            }

            final_available_sum += ledger.available_budget();
            final_locked_sum += ledger.locked_budget();
            final_committed_sum += ledger.committed_budget();

            trace_digest = fnv1a_mix_u64(trace_digest, ledger.available_budget() as u64);
            trace_digest = fnv1a_mix_u64(trace_digest, ledger.locked_budget() as u64);
            trace_digest = fnv1a_mix_u64(trace_digest, ledger.committed_budget() as u64);
        }

        let summary = DstSummary {
            seeds_executed: num_seeds,
            base_seed: self.config.base_seed,
            total_ops,
            double_spends,
            premature_ctd_on_unknown,
            premature_auto_void_on_unknown,
            conservation_violations,
            fault_counts,
            committed_count,
            aborted_count,
            conflict_arbitration_count,
            final_available_sum,
            final_locked_sum,
            final_committed_sum,
            trace_digest,
        };

        assert_eq!(summary.double_spends, 0, "DST detected double-spend");
        assert_eq!(
            summary.premature_ctd_on_unknown, 0,
            "DST detected premature CTD compensation on UnknownDisconnect"
        );
        assert_eq!(
            summary.premature_auto_void_on_unknown, 0,
            "DST detected premature auto-void on UnknownDisconnect"
        );
        assert_eq!(
            summary.conservation_violations, 0,
            "DST detected budget conservation violation"
        );

        summary
    }
}

/// Convenience entry point for running `num_seeds` deterministic DST chaos simulations.
pub fn dst_run(num_seeds: u64) -> DstSummary {
    DstRunner::new(DstConfig::default()).run_seeds(num_seeds)
}

fn fnv1a_mix_u64(mut hash: u64, value: u64) -> u64 {
    for byte in value.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

// Integrated runtime ledger modules
#[path = "temporal/bitemporal_audit.rs"]
pub mod bitemporal_audit;
#[path = "distributed/cps_async_bridge.rs"]
pub mod cps_async_bridge;
#[path = "collections/det_collections.rs"]
pub mod det_collections;
#[path = "collections/slice_ref.rs"]
pub mod slice_ref;
pub use bitemporal_audit as bitemporal_chisholm_v27;
#[path = "temporal/calm_epoch.rs"]
pub mod calm_epoch;
#[path = "schema/schema_lens.rs"]
pub mod schema_lens;

// E-09 / SPEC-M5 1,000-seed deterministic simulation testing (DST) harness
#[path = "distributed/dst_1000_harness.rs"]
pub mod dst_1000_harness;
#[path = "distributed/wal_recovery.rs"]
pub mod wal_recovery;
