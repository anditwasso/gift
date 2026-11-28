// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
//! Escrow Coordination-Free Bounded Counter, G-Counter / PN-Counter CRDTs,
//! and Sharded Ledger Global Conservation.
//!
//! 1:1 Rust kernel alignment with Lean 4 formalizations:
//! - `Gift29_EscrowCrdtZeroCoordSafety.lean` (Balegas Indigo Escrow Bounded Counter,
//!   Shapiro G-Counter / PN-Counter join-semilattice CRDTs, and unifying Escrow+CRDT
//!   merge safety)
//! - `Gift24_StreamingBackpressureAndCronTz.lean` Part 3 (Sharded Ledger Global
//!   Conservation under atomic cross-shard transfers and arbitrary transfer batches)
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, strictly `BTreeMap`, zero floats.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

// ============================================================================
// Errors
// ============================================================================

/// Error returned by `EscrowCluster`, `GCounter`, or `PNCounter` operations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EscrowError {
    /// Referenced replica ID does not exist in the cluster.
    UnknownReplica(String),
    /// Local spend or right transfer exceeded the replica's local unspent escrow rights.
    InsufficientLocalRights {
        replica: String,
        requested: u64,
        available: u64,
    },
    /// Exact integer addition or subtraction would overflow `u64`.
    ArithmeticOverflow,
    /// A CRDT spend view violated the per-replica escrow bound `spent[r] <= rights[r]`.
    EscrowBoundViolation {
        replica: String,
        spent: u64,
        rights: u64,
    },
}

impl fmt::Display for EscrowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownReplica(r) => write!(f, "unknown escrow replica: {r}"),
            Self::InsufficientLocalRights {
                replica,
                requested,
                available,
            } => write!(
                f,
                "insufficient local escrow rights on replica '{replica}': requested {requested}, available {available}"
            ),
            Self::ArithmeticOverflow => write!(f, "exact integer arithmetic overflow"),
            Self::EscrowBoundViolation {
                replica,
                spent,
                rights,
            } => write!(
                f,
                "escrow bound violated on replica '{replica}': spent {spent} > rights {rights}"
            ),
        }
    }
}

impl std::error::Error for EscrowError {}

/// Error returned by `ShardedLedger` operations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedgerError {
    /// Referenced shard ID does not exist in the ledger.
    UnknownShard(String),
    /// Non-negative transfer requested a negative amount.
    NegativeTransferAmount(i64),
    /// Non-negative transfer exceeded the source shard's balance.
    InsufficientShardBalance {
        shard: String,
        requested: i64,
        available: i64,
    },
    /// Exact integer addition or subtraction would overflow `i64`.
    ArithmeticOverflow,
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownShard(s) => write!(f, "unknown ledger shard: {s}"),
            Self::NegativeTransferAmount(amt) => {
                write!(f, "transfer amount must be non-negative, got {amt}")
            }
            Self::InsufficientShardBalance {
                shard,
                requested,
                available,
            } => write!(
                f,
                "insufficient balance on shard '{shard}': requested {requested}, available {available}"
            ),
            Self::ArithmeticOverflow => write!(f, "exact integer arithmetic overflow"),
        }
    }
}

impl std::error::Error for LedgerError {}

// ============================================================================
// Part 1: Escrow Coordination-Free Bounded Counter (Gift29 Section 2)
// ============================================================================

/// Operations in an asynchronous multi-replica Escrow execution trace
/// (1:1 with Lean `Gift29.EscrowOp`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EscrowOp {
    Spend {
        replica: String,
        amount: u64,
    },
    Deposit {
        replica: String,
        amount: u64,
    },
    Transfer {
        from: String,
        to: String,
        amount: u64,
    },
}

/// Distributed Escrow Bounded Counter across `N` named replicas
/// (1:1 with Lean `Gift29.EscrowState`).
///
/// Maintains the local per-replica invariant `∀ r, spent[r] <= rights[r]`
/// across all operations, which mathematically implies `global_balance() >= 0`
/// without any global distributed lock or consensus round-trip.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscrowCluster {
    rights: BTreeMap<String, u64>,
    spent: BTreeMap<String, u64>,
}

impl EscrowCluster {
    /// Creates an `EscrowCluster` from an initial rights allocation across replicas,
    /// with `spent[r] = 0` for every replica (1:1 with `EscrowState.init`).
    pub fn new(initial_rights: BTreeMap<String, u64>) -> Self {
        let spent = initial_rights.keys().map(|k| (k.clone(), 0u64)).collect();
        Self {
            rights: initial_rights,
            spent,
        }
    }

    /// Convenience constructor from an iterator of `(replica_id, initial_rights)` pairs.
    pub fn from_replicas<I, S>(replicas: I) -> Self
    where
        I: IntoIterator<Item = (S, u64)>,
        S: Into<String>,
    {
        let initial_rights: BTreeMap<String, u64> =
            replicas.into_iter().map(|(k, v)| (k.into(), v)).collect();
        Self::new(initial_rights)
    }

    /// Number of replicas `N` in the cluster.
    pub fn num_replicas(&self) -> usize {
        self.rights.len()
    }

    /// Escrow rights currently held by `replica` (0 if absent).
    pub fn rights_at(&self, replica: &str) -> u64 {
        self.rights.get(replica).copied().unwrap_or(0)
    }

    /// Cumulative amount locally spent at `replica` (0 if absent).
    pub fn spent_at(&self, replica: &str) -> u64 {
        self.spent.get(replica).copied().unwrap_or(0)
    }

    /// Unspent local escrow budget at `replica`: `rights[r] - spent[r]`.
    pub fn local_available(&self, replica: &str) -> u64 {
        self.rights_at(replica)
            .saturating_sub(self.spent_at(replica))
    }

    /// Global sum of all escrow rights across all replicas (`u128` avoids sum overflow).
    pub fn total_rights(&self) -> u128 {
        self.rights.values().map(|&v| u128::from(v)).sum()
    }

    /// Global sum of all local spends across all replicas (`u128` avoids sum overflow).
    pub fn total_spent(&self) -> u128 {
        self.spent.values().map(|&v| u128::from(v)).sum()
    }

    /// Signed global balance `total_rights() - total_spent()`.
    /// Guaranteed `>= 0` by `EscrowInv` (`∀ r, spent[r] <= rights[r]`).
    pub fn global_balance(&self) -> i128 {
        (self.total_rights() as i128) - (self.total_spent() as i128)
    }

    /// Read-only view of per-replica escrow rights.
    pub fn rights(&self) -> &BTreeMap<String, u64> {
        &self.rights
    }

    /// Read-only view of per-replica cumulative local spends.
    pub fn spent(&self) -> &BTreeMap<String, u64> {
        &self.spent
    }

    /// Verifies `EscrowInv` (`rights` and `spent` share identical replica keys and
    /// `∀ r, spent[r] <= rights[r]`) and `GlobalNonNeg` (`global_balance() >= 0`).
    pub fn check_invariant(&self) -> bool {
        if self.rights.len() != self.spent.len() {
            return false;
        }
        for (replica, &right) in &self.rights {
            match self.spent.get(replica) {
                Some(&sp) if sp <= right => {}
                _ => return false,
            }
        }
        self.total_spent() <= self.total_rights() && self.global_balance() >= 0
    }

    /// Coordination-free local decrement at `replica` by `amount`
    /// (1:1 with Lean `Gift29.localSpend`).
    ///
    /// Inspects ONLY `replica`'s own `spent[r]` and `rights[r]`: allowed iff
    /// `spent[r] + amount <= rights[r]`. Zero distributed locks or global coordination.
    /// Returns the replica's remaining local available budget on success.
    pub fn local_spend(&mut self, replica: &str, amount: u64) -> Result<u64, EscrowError> {
        let right = self
            .rights
            .get(replica)
            .copied()
            .ok_or_else(|| EscrowError::UnknownReplica(replica.to_string()))?;
        let sp = self
            .spent
            .get_mut(replica)
            .ok_or_else(|| EscrowError::UnknownReplica(replica.to_string()))?;
        let new_spent = sp
            .checked_add(amount)
            .ok_or(EscrowError::ArithmeticOverflow)?;
        if new_spent > right {
            return Err(EscrowError::InsufficientLocalRights {
                replica: replica.to_string(),
                requested: amount,
                available: right.saturating_sub(*sp),
            });
        }
        *sp = new_spent;
        Ok(right - new_spent)
    }

    /// Coordination-free local increment (deposit) at `replica` by `amount`
    /// (1:1 with Lean `Gift29.localDeposit`).
    ///
    /// Adds `amount` to `replica`'s escrow rights and returns its new local available budget.
    pub fn local_deposit(&mut self, replica: &str, amount: u64) -> Result<u64, EscrowError> {
        let sp = self
            .spent
            .get(replica)
            .copied()
            .ok_or_else(|| EscrowError::UnknownReplica(replica.to_string()))?;
        let right = self
            .rights
            .get_mut(replica)
            .ok_or_else(|| EscrowError::UnknownReplica(replica.to_string()))?;
        let new_right = right
            .checked_add(amount)
            .ok_or(EscrowError::ArithmeticOverflow)?;
        *right = new_right;
        Ok(new_right - sp)
    }

    /// Transfers `amount` unspent escrow rights from `from` to `to`
    /// (1:1 with Lean `Gift29.transferRight`).
    ///
    /// Allowed iff both replicas exist and `spent[from] + amount <= rights[from]`.
    /// Preserves `total_rights()`, `total_spent()`, `EscrowInv`, and `global_balance() >= 0`.
    pub fn transfer_right(&mut self, from: &str, to: &str, amount: u64) -> Result<(), EscrowError> {
        let from_right = self
            .rights
            .get(from)
            .copied()
            .ok_or_else(|| EscrowError::UnknownReplica(from.to_string()))?;
        let to_right = self
            .rights
            .get(to)
            .copied()
            .ok_or_else(|| EscrowError::UnknownReplica(to.to_string()))?;
        let from_spent = self
            .spent
            .get(from)
            .copied()
            .ok_or_else(|| EscrowError::UnknownReplica(from.to_string()))?;

        let required_rights = from_spent
            .checked_add(amount)
            .ok_or(EscrowError::ArithmeticOverflow)?;
        if required_rights > from_right {
            return Err(EscrowError::InsufficientLocalRights {
                replica: from.to_string(),
                requested: amount,
                available: from_right.saturating_sub(from_spent),
            });
        }

        if from == to {
            return Ok(());
        }

        let new_from_right = from_right - amount;
        let new_to_right = to_right
            .checked_add(amount)
            .ok_or(EscrowError::ArithmeticOverflow)?;

        self.rights.insert(from.to_string(), new_from_right);
        self.rights.insert(to.to_string(), new_to_right);
        Ok(())
    }

    /// Executes a single `EscrowOp` (1:1 with Lean `Gift29.stepEscrow`).
    pub fn exec_op(&mut self, op: &EscrowOp) -> Result<(), EscrowError> {
        match op {
            EscrowOp::Spend { replica, amount } => {
                self.local_spend(replica, *amount)?;
                Ok(())
            }
            EscrowOp::Deposit { replica, amount } => {
                self.local_deposit(replica, *amount)?;
                Ok(())
            }
            EscrowOp::Transfer { from, to, amount } => self.transfer_right(from, to, *amount),
        }
    }

    /// Executes an arbitrary sequence of interleaved operations across replicas
    /// (1:1 with Lean `Gift29.execTrace`).
    pub fn exec_trace(&mut self, ops: &[EscrowOp]) -> Result<(), EscrowError> {
        for op in ops {
            self.exec_op(op)?;
        }
        Ok(())
    }

    /// Exports the cluster's rights vector as a canonical `GCounter`.
    pub fn rights_gcounter(&self) -> GCounter {
        GCounter::from_counts(self.rights.clone())
    }

    /// Exports the cluster's cumulative local spends as a canonical `GCounter`.
    pub fn spent_gcounter(&self) -> GCounter {
        GCounter::from_counts(self.spent.clone())
    }

    /// Asynchronously merges an external `GCounter` of replica spends into this cluster
    /// (1:1 with Lean `Gift29.escrow_crdt_merge_preserves_nonneg`).
    ///
    /// Validates that every non-zero entry in `remote_spent` belongs to a known replica
    /// and obeys `remote_spent[r] <= rights[r]` before atomically applying the pointwise
    /// maximum merge. Guarantees `EscrowInv` and `global_balance() >= 0`.
    pub fn merge_spent_crdt(&mut self, remote_spent: &GCounter) -> Result<(), EscrowError> {
        for (replica, &sp) in remote_spent.counts() {
            let right = self
                .rights
                .get(replica)
                .copied()
                .ok_or_else(|| EscrowError::UnknownReplica(replica.clone()))?;
            if sp > right {
                return Err(EscrowError::EscrowBoundViolation {
                    replica: replica.clone(),
                    spent: sp,
                    rights: right,
                });
            }
        }
        for (replica, &sp) in remote_spent.counts() {
            if let Some(local_sp) = self.spent.get_mut(replica)
                && sp > *local_sp
            {
                *local_sp = sp;
            }
        }
        Ok(())
    }
}

// ============================================================================
// Part 2: G-Counter & PN-Counter CRDTs (Gift29 Section 3 & Section 4)
// ============================================================================

/// Grow-Only Counter CRDT mapping replica ID to its monotonic local count
/// (1:1 with Lean `Gift29.GCounter`).
///
/// Canonical invariant: zero-valued entries are omitted from `counts` so that
/// structural equality (`PartialEq`) matches extensional function equality
/// `∀ r, a.get(r) == b.get(r)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GCounter {
    counts: BTreeMap<String, u64>,
}

impl GCounter {
    /// Creates an initial all-zero G-Counter (1:1 with `GCounter.zero`).
    pub fn new() -> Self {
        Self {
            counts: BTreeMap::new(),
        }
    }

    /// Alias for `GCounter::new()` matching Lean `GCounter.zero`.
    pub fn zero() -> Self {
        Self::new()
    }

    /// Constructs a canonical `GCounter` from raw per-replica counts (omitting zeros).
    pub fn from_counts(counts: BTreeMap<String, u64>) -> Self {
        let canonical = counts.into_iter().filter(|(_, v)| *v > 0).collect();
        Self { counts: canonical }
    }

    /// Monotonic local increment at `replica` by `amount` (1:1 with `GCounter.inc`).
    /// Returns the replica's updated local count.
    pub fn inc(&mut self, replica: &str, amount: u64) -> Result<u64, EscrowError> {
        let current = self.get(replica);
        if amount == 0 {
            return Ok(current);
        }
        let next = current
            .checked_add(amount)
            .ok_or(EscrowError::ArithmeticOverflow)?;
        self.counts.insert(replica.to_string(), next);
        Ok(next)
    }

    /// Pointwise maximum join (merge) of two G-Counters (1:1 with `GCounter.merge`).
    ///
    /// Satisfies all join-semilattice laws (Strong Eventual Consistency):
    /// - Commutativity: `a.merge(&b) == b.merge(&a)`
    /// - Associativity: `a.merge(&b).merge(&c) == a.merge(&b.merge(&c))`
    /// - Idempotence: `a.merge(&a) == a`
    pub fn merge(&self, other: &Self) -> Self {
        let mut merged = self.counts.clone();
        for (replica, &other_val) in &other.counts {
            if other_val == 0 {
                continue;
            }
            merged
                .entry(replica.clone())
                .and_modify(|v| {
                    if other_val > *v {
                        *v = other_val;
                    }
                })
                .or_insert(other_val);
        }
        Self::from_counts(merged)
    }

    /// In-place pointwise maximum join (merge).
    pub fn merge_in_place(&mut self, other: &Self) {
        *self = self.merge(other);
    }

    /// Returns the monotonic count for `replica` (0 if absent).
    pub fn get(&self, replica: &str) -> u64 {
        self.counts.get(replica).copied().unwrap_or(0)
    }

    /// Global sum of counts across all replicas (`u128` avoids sum overflow).
    pub fn value(&self) -> u128 {
        self.counts.values().map(|&v| u128::from(v)).sum()
    }

    /// Pointwise partial order `∀ r, self.get(r) <= other.get(r)`
    /// (1:1 with Lean `Gift29.GCounter.le`).
    pub fn le(&self, other: &Self) -> bool {
        self.counts
            .iter()
            .all(|(replica, &v)| v <= other.get(replica))
    }

    /// Read-only view of the canonical non-zero per-replica counts map.
    pub fn counts(&self) -> &BTreeMap<String, u64> {
        &self.counts
    }
}

/// Positive-Negative Counter CRDT backed by a pair of `GCounter`s (`pos` and `neg`)
/// (1:1 with Lean `Gift29.PNCounter`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PNCounter {
    pos: GCounter,
    neg: GCounter,
}

impl PNCounter {
    /// Initial all-zero PN-Counter (1:1 with `PNCounter.zero`).
    pub fn new() -> Self {
        Self {
            pos: GCounter::zero(),
            neg: GCounter::zero(),
        }
    }

    /// Local increment at `replica` by `amount` (1:1 with `PNCounter.inc`).
    pub fn inc(&mut self, replica: &str, amount: u64) -> Result<u64, EscrowError> {
        self.pos.inc(replica, amount)
    }

    /// Local decrement at `replica` by `amount` (1:1 with `PNCounter.dec`).
    pub fn dec(&mut self, replica: &str, amount: u64) -> Result<u64, EscrowError> {
        self.neg.inc(replica, amount)
    }

    /// Componentwise join (merge) of two PN-Counters (1:1 with `PNCounter.merge`).
    pub fn merge(&self, other: &Self) -> Self {
        Self {
            pos: self.pos.merge(&other.pos),
            neg: self.neg.merge(&other.neg),
        }
    }

    /// Signed global value `pos.value() - neg.value()` (1:1 with `PNCounter.value`).
    pub fn value(&self) -> i128 {
        (self.pos.value() as i128) - (self.neg.value() as i128)
    }

    /// True iff `∀ r, neg[r] <= pos[r]` (per-replica escrow non-negativity).
    pub fn is_locally_nonneg(&self) -> bool {
        self.neg.le(&self.pos)
    }

    /// Read-only reference to the positive `GCounter`.
    pub fn pos(&self) -> &GCounter {
        &self.pos
    }

    /// Read-only reference to the negative `GCounter`.
    pub fn neg(&self) -> &GCounter {
        &self.neg
    }
}

/// Unifying Escrow + CRDT merge safety check
/// (1:1 with Lean `Gift29.escrow_crdt_merge_preserves_nonneg`).
///
/// Given a `rights` bound and two divergent spend views `spent_a` and `spent_b`
/// that each satisfy `spent <= rights` pointwise, returns their CRDT merge
/// `spent_a.merge(spent_b)`, which is guaranteed to satisfy `merged <= rights`
/// and `(rights.value() as i128) - (merged.value() as i128) >= 0`.
pub fn escrow_crdt_merge(
    rights: &GCounter,
    spent_a: &GCounter,
    spent_b: &GCounter,
) -> Result<GCounter, EscrowError> {
    for (replica, &sp) in spent_a.counts() {
        let r = rights.get(replica);
        if sp > r {
            return Err(EscrowError::EscrowBoundViolation {
                replica: replica.clone(),
                spent: sp,
                rights: r,
            });
        }
    }
    for (replica, &sp) in spent_b.counts() {
        let r = rights.get(replica);
        if sp > r {
            return Err(EscrowError::EscrowBoundViolation {
                replica: replica.clone(),
                spent: sp,
                rights: r,
            });
        }
    }
    Ok(spent_a.merge(spent_b))
}

// ============================================================================
// Part 3: Sharded Ledger Global Conservation (Gift24 Part 3)
// ============================================================================

/// Atomic cross-shard transfer instruction (1:1 with Lean `Gift24.applyTransfers` tuple).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardTransfer {
    pub from: String,
    pub to: String,
    pub amount: i64,
}

/// Multi-shard ledger enforcing exact global supply conservation across all
/// cross-shard transfers (1:1 with Lean `Gift24.ShardedLedger`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardedLedger {
    shards: BTreeMap<String, i64>,
}

impl ShardedLedger {
    /// Creates a `ShardedLedger` from an initial mapping of shard IDs to exact integer balances.
    pub fn new(shards: BTreeMap<String, i64>) -> Self {
        Self { shards }
    }

    /// Convenience constructor from an iterator of `(shard_id, initial_balance)` pairs.
    pub fn from_shards<I, S>(shards: I) -> Self
    where
        I: IntoIterator<Item = (S, i64)>,
        S: Into<String>,
    {
        Self {
            shards: shards.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        }
    }

    /// Exact global supply across all shards (`i128` cannot overflow when summing `i64` balances).
    pub fn total_supply(&self) -> i128 {
        self.shards.values().map(|&v| i128::from(v)).sum()
    }

    /// Returns the balance of `shard`, if present.
    pub fn balance(&self, shard: &str) -> Option<i64> {
        self.shards.get(shard).copied()
    }

    /// Number of shards in the ledger.
    pub fn shard_count(&self) -> usize {
        self.shards.len()
    }

    /// Read-only view of all shard balances.
    pub fn shards(&self) -> &BTreeMap<String, i64> {
        &self.shards
    }

    /// Atomic cross-shard transfer deducting `amount` from `from` and crediting `amount`
    /// to `to` (1:1 with Lean `Gift24.transferShard`).
    ///
    /// Strictly conserves `self.total_supply()` across both distinct shards and
    /// self-transfers (`from == to`), and leaves the ledger unchanged on any error.
    pub fn transfer_shard(&mut self, from: &str, to: &str, amount: i64) -> Result<(), LedgerError> {
        let from_bal = self
            .shards
            .get(from)
            .copied()
            .ok_or_else(|| LedgerError::UnknownShard(from.to_string()))?;
        let to_bal = self
            .shards
            .get(to)
            .copied()
            .ok_or_else(|| LedgerError::UnknownShard(to.to_string()))?;

        if from == to {
            return Ok(());
        }

        let new_from = from_bal
            .checked_sub(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let new_to = to_bal
            .checked_add(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;

        self.shards.insert(from.to_string(), new_from);
        self.shards.insert(to.to_string(), new_to);
        Ok(())
    }

    /// Non-negative overdraft-protected cross-shard transfer: requires `amount >= 0`
    /// and `balance(from) >= amount`, while conserving `total_supply()`.
    pub fn transfer_shard_nonneg(
        &mut self,
        from: &str,
        to: &str,
        amount: i64,
    ) -> Result<(), LedgerError> {
        if amount < 0 {
            return Err(LedgerError::NegativeTransferAmount(amount));
        }
        let from_bal = self
            .shards
            .get(from)
            .copied()
            .ok_or_else(|| LedgerError::UnknownShard(from.to_string()))?;
        if from_bal < amount {
            return Err(LedgerError::InsufficientShardBalance {
                shard: from.to_string(),
                requested: amount,
                available: from_bal,
            });
        }
        self.transfer_shard(from, to, amount)
    }

    /// Applies an arbitrary batch of cross-shard transfers sequentially
    /// (1:1 with Lean `Gift24.applyTransfers`).
    ///
    /// Each transfer conserves `total_supply()`; on error, returns the error while
    /// keeping `total_supply()` conserved at every prior committed step.
    pub fn apply_transfers(&mut self, txs: &[ShardTransfer]) -> Result<(), LedgerError> {
        for tx in txs {
            self.transfer_shard(&tx.from, &tx.to, tx.amount)?;
        }
        Ok(())
    }
}
