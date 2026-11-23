//! Pure-Deterministic Host Runtime Glue Layer (`crates/gift-author-kernel/src/host_runtime.rs`).
//!
//! Bridges compiled `.gift` Rust business cores (`pub trait GiftCapabilities` and
//! single-use affine `<Name>Lease` tokens) to a production-grade, zero-external-network,
//! zero-AI host execution shell:
//!
//! 1. [`IdempotentTxStore`]: `BTreeMap`-backed idempotent transaction ledger keyed by `tx_id`,
//!    distinguishing first commit, same-payload idempotent replay (returning the original receipt
//!    without re-executing side effects), and tampered-payload conflict rejection.
//! 2. [`LinearGrantDispenser`]: Host-side one-shot authority lease issuance & consumption audit
//!    ledger obeying Axiom A4 (no self-authorization, no unauthorized authority minting,
//!    compile-time affine move + runtime replay interception).
//! 3. [`AuditedBitemporalRuntime`]: Directly reuses [`crate::bitemporal_chisholm::BitemporalFactLedger`]
//!    so every host state transition synchronously persists immutable 4D bitemporal records,
//!    enabling non-retroactive auditing at any `(fact_time, obs_time, norm_time, judge_time)` cut.
//!
//! Strictly obeys all iron laws:
//! - `zero_ai_inside_compiler: true`, Rust-Only M1+, M0 5-Primitive Core Closure intact.
//! - Pure deterministic `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`).
//! - Zero floating-point arithmetic (Axiom A1: exact integers only).
//! - Explicit bounded scan budget (Rule R6).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::bitemporal_chisholm::{
    BitemporalFactEntry, BitemporalFactLedger, DeonticVerdict, FactValue, FourDQueryResult,
    FourDTimeCut, NormPredicate, NormRuleVersion,
};

/// Default R6 bounded scan budget for 4D bitemporal audit queries.
pub const DEFAULT_HOST_AUDIT_SCAN_BUDGET: usize = 10_000;

/// Computes a deterministic SHA-256 digest over a sorted key-value map using length-prefixed
/// encoding to eliminate delimiter collision attacks.
pub fn canonical_payload_digest(fields: &BTreeMap<String, String>) -> String {
    let mut hasher = Sha256::new();
    for (k, v) in fields {
        hasher.update((k.len() as u64).to_be_bytes());
        hasher.update(k.as_bytes());
        hasher.update((v.len() as u64).to_be_bytes());
        hasher.update(v.as_bytes());
    }
    format!("sha256:{:x}", hasher.finalize())
}

/// Computes a deterministic SHA-256 digest over raw payload bytes.
pub fn payload_digest_bytes(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

/// Structured, deterministic errors surfaced by the Host Runtime glue layer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error_kind", rename_all = "snake_case")]
pub enum HostRuntimeError {
    EmptyTxId,
    IdempotencyPayloadConflict {
        tx_id: String,
        expected_digest: String,
        actual_digest: String,
    },
    UnauthorizedAuthority {
        authority: String,
    },
    UnissuedGrantForged {
        grant_id: String,
    },
    GrantAuthorityMismatch {
        grant_id: String,
        expected: String,
        actual: String,
    },
    GrantAlreadyConsumed {
        grant_id: String,
        consumed_by_tx: String,
        consumed_at: i64,
    },
    GrantRevoked {
        grant_id: String,
        reason: String,
    },
    BitemporalLedgerError(String),
    CausalViolation(String),
    DeonticBudgetHalted(DeonticVerdict),
    BusinessExecutionFailed {
        tx_id: String,
        reason: String,
    },
}

impl fmt::Display for HostRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTxId => write!(f, "tx_id must not be empty"),
            Self::IdempotencyPayloadConflict {
                tx_id,
                expected_digest,
                actual_digest,
            } => write!(
                f,
                "idempotency payload conflict for tx_id='{tx_id}': expected {expected_digest}, got {actual_digest}"
            ),
            Self::UnauthorizedAuthority { authority } => write!(
                f,
                "A4 violation: authority '{authority}' is not registered in host dispenser"
            ),
            Self::UnissuedGrantForged { grant_id } => write!(
                f,
                "A4 violation: grant_id '{grant_id}' was never issued by host dispenser"
            ),
            Self::GrantAuthorityMismatch {
                grant_id,
                expected,
                actual,
            } => write!(
                f,
                "grant '{grant_id}' authority mismatch: expected '{expected}', got '{actual}'"
            ),
            Self::GrantAlreadyConsumed {
                grant_id,
                consumed_by_tx,
                consumed_at,
            } => write!(
                f,
                "linear grant replay blocked: '{grant_id}' already consumed by tx '{consumed_by_tx}' at t={consumed_at}"
            ),
            Self::GrantRevoked { grant_id, reason } => {
                write!(f, "grant '{grant_id}' was revoked: {reason}")
            }
            Self::BitemporalLedgerError(msg) => write!(f, "bitemporal ledger error: {msg}"),
            Self::CausalViolation(msg) => write!(f, "causal time-cut violation: {msg}"),
            Self::DeonticBudgetHalted(verdict) => {
                write!(f, "R6 bitemporal audit budget halted: {verdict:?}")
            }
            Self::BusinessExecutionFailed { tx_id, reason } => {
                write!(f, "business execution failed for tx_id='{tx_id}': {reason}")
            }
        }
    }
}

impl std::error::Error for HostRuntimeError {}

// ============================================================================
// 1. IdempotentTxStore (Pure BTreeMap Idempotent Transaction Ledger)
// ============================================================================

/// Immutable committed transaction receipt stored in [`IdempotentTxStore`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TxRecord {
    pub tx_id: String,
    pub payload_digest: String,
    pub receipt: String,
    pub grant_id: Option<String>,
    pub committed_at: i64,
    pub seq: u64,
}

/// Result of pre-checking a `tx_id` against [`IdempotentTxStore`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TxLookupOutcome {
    NewTransaction,
    IdempotentReplay(TxRecord),
}

/// Outcome of committing or replaying a transaction in [`IdempotentTxStore`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TxCommitOutcome {
    Committed(TxRecord),
    IdempotentReplay(TxRecord),
}

impl TxCommitOutcome {
    pub fn record(&self) -> &TxRecord {
        match self {
            Self::Committed(rec) | Self::IdempotentReplay(rec) => rec,
        }
    }

    pub fn is_replay(&self) -> bool {
        matches!(self, Self::IdempotentReplay(_))
    }
}

/// Deterministic `BTreeMap`-based idempotent transaction store.
///
/// Guarantees:
/// - First commit for `tx_id` executes once and persists its canonical `payload_digest` & `receipt`.
/// - Subsequent retry with the same `tx_id` and identical `payload_digest` returns the original
///   `TxRecord` without re-executing side effects.
/// - Subsequent attempt with the same `tx_id` and a different `payload_digest` is strictly rejected
///   with [`HostRuntimeError::IdempotencyPayloadConflict`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IdempotentTxStore {
    next_seq: u64,
    records: BTreeMap<String, TxRecord>,
}

impl IdempotentTxStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn get(&self, tx_id: &str) -> Option<&TxRecord> {
        self.records.get(tx_id)
    }

    pub fn records(&self) -> &BTreeMap<String, TxRecord> {
        &self.records
    }

    /// Checks whether `tx_id` is new, an identical-payload idempotent replay, or a payload conflict.
    pub fn check(
        &self,
        tx_id: &str,
        payload_digest: &str,
    ) -> Result<TxLookupOutcome, HostRuntimeError> {
        if tx_id.trim().is_empty() {
            return Err(HostRuntimeError::EmptyTxId);
        }
        match self.records.get(tx_id) {
            None => Ok(TxLookupOutcome::NewTransaction),
            Some(existing) if existing.payload_digest == payload_digest => {
                Ok(TxLookupOutcome::IdempotentReplay(existing.clone()))
            }
            Some(existing) => Err(HostRuntimeError::IdempotencyPayloadConflict {
                tx_id: tx_id.to_owned(),
                expected_digest: existing.payload_digest.clone(),
                actual_digest: payload_digest.to_owned(),
            }),
        }
    }

    /// Commits a new transaction receipt or returns an idempotent replay if payload matches.
    pub fn commit_or_replay(
        &mut self,
        tx_id: impl Into<String>,
        payload_digest: impl Into<String>,
        receipt: impl Into<String>,
        grant_id: Option<String>,
        committed_at: i64,
    ) -> Result<TxCommitOutcome, HostRuntimeError> {
        let tx_id = tx_id.into();
        let payload_digest = payload_digest.into();
        match self.check(&tx_id, &payload_digest)? {
            TxLookupOutcome::IdempotentReplay(existing) => {
                Ok(TxCommitOutcome::IdempotentReplay(existing))
            }
            TxLookupOutcome::NewTransaction => {
                self.next_seq += 1;
                let record = TxRecord {
                    tx_id: tx_id.clone(),
                    payload_digest,
                    receipt: receipt.into(),
                    grant_id,
                    committed_at,
                    seq: self.next_seq,
                };
                self.records.insert(tx_id, record.clone());
                Ok(TxCommitOutcome::Committed(record))
            }
        }
    }

    /// Executes `exec_fn` at most once per `tx_id`, returning the original receipt on identical
    /// replay and rejecting tampered payloads before `exec_fn` is invoked.
    pub fn execute_once<F>(
        &mut self,
        tx_id: &str,
        payload_digest: &str,
        grant_id: Option<String>,
        committed_at: i64,
        exec_fn: F,
    ) -> Result<TxCommitOutcome, HostRuntimeError>
    where
        F: FnOnce() -> Result<String, String>,
    {
        match self.check(tx_id, payload_digest)? {
            TxLookupOutcome::IdempotentReplay(existing) => {
                Ok(TxCommitOutcome::IdempotentReplay(existing))
            }
            TxLookupOutcome::NewTransaction => {
                let receipt = exec_fn().map_err(|reason| {
                    HostRuntimeError::BusinessExecutionFailed {
                        tx_id: tx_id.to_owned(),
                        reason,
                    }
                })?;
                self.commit_or_replay(tx_id, payload_digest, receipt, grant_id, committed_at)
            }
        }
    }
}

// ============================================================================
// 2. LinearGrantDispenser (Axiom A4 One-Shot Authority Lease Audit Ledger)
// ============================================================================

/// Lifecycle state of a host-issued linear authority grant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GrantStatus {
    Issued,
    Consumed {
        consumed_at: i64,
        tx_id: String,
        effect_digest: String,
    },
    Revoked {
        revoked_at: i64,
        reason: String,
    },
}

/// Immutable-identity audit entry tracking a single linear authority grant on the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantAuditRecord {
    pub grant_id: String,
    pub authority: String,
    pub principal: String,
    pub purpose: String,
    pub issued_at: i64,
    pub seq: u64,
    pub status: GrantStatus,
}

/// Move-only affine ticket binding a host audit `grant_id` to a compiled `.gift` `<Name>Lease`.
///
/// Intentionally does NOT implement `Clone` or `Copy`. The wrapped `lease` field is private and
/// can only be unwrapped by [`LinearGrantDispenser::consume_ticket`], ensuring every lease
/// consumption is atomically recorded in the host audit ledger.
#[derive(Debug)]
pub struct HostGrantTicket<L> {
    grant_id: String,
    authority: String,
    lease: L,
}

impl<L> HostGrantTicket<L> {
    pub fn grant_id(&self) -> &str {
        &self.grant_id
    }

    pub fn authority(&self) -> &str {
        &self.authority
    }
}

/// Host-side one-shot authority lease dispenser and consumption audit ledger (Axiom A4).
///
/// Enforces:
/// - Only explicitly registered authorities may be issued (prevents unauthorized minting).
/// - Every issued lease receives a unique deterministic `grant_id` recorded in `BTreeMap`.
/// - Each `grant_id` may be consumed at most once; replays, revocations, cross-authority
///   substitutions, and forged/unissued `grant_id`s are deterministically rejected.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LinearGrantDispenser {
    next_seq: u64,
    allowed_authorities: BTreeSet<String>,
    grants: BTreeMap<String, GrantAuditRecord>,
}

impl LinearGrantDispenser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an authority name permitted to be dispensed by this host runtime.
    pub fn register_authority(&mut self, authority: impl Into<String>) {
        self.allowed_authorities.insert(authority.into());
    }

    pub fn is_authority_registered(&self, authority: &str) -> bool {
        self.allowed_authorities.contains(authority)
    }

    /// Issues a single-use [`HostGrantTicket<L>`] for a registered authority, invoking the
    /// host-boundary lease constructor `mint_fn` (e.g. `WireSignGrantLease::mint_host_lease`)
    /// only after the host audit record is persisted.
    pub fn issue_lease<L, F>(
        &mut self,
        authority: &str,
        principal: &str,
        purpose: &str,
        issued_at: i64,
        mint_fn: F,
    ) -> Result<HostGrantTicket<L>, HostRuntimeError>
    where
        F: FnOnce() -> L,
    {
        if !self.allowed_authorities.contains(authority) {
            return Err(HostRuntimeError::UnauthorizedAuthority {
                authority: authority.to_owned(),
            });
        }
        self.next_seq += 1;
        let seq = self.next_seq;
        let grant_id = format!("grant:{authority}:{seq:06}");
        let record = GrantAuditRecord {
            grant_id: grant_id.clone(),
            authority: authority.to_owned(),
            principal: principal.to_owned(),
            purpose: purpose.to_owned(),
            issued_at,
            seq,
            status: GrantStatus::Issued,
        };
        self.grants.insert(grant_id.clone(), record);
        Ok(HostGrantTicket {
            grant_id,
            authority: authority.to_owned(),
            lease: mint_fn(),
        })
    }

    /// Atomically verifies and consumes a move-only [`HostGrantTicket<L>`], marking its
    /// `grant_id` as `Consumed` in the audit ledger and releasing the inner affine `<Name>Lease`
    /// by value to pass into `GiftCapabilities`.
    pub fn consume_ticket<L>(
        &mut self,
        ticket: HostGrantTicket<L>,
        expected_authority: &str,
        tx_id: &str,
        effect_digest: &str,
        consumed_at: i64,
    ) -> Result<(L, GrantAuditRecord), HostRuntimeError> {
        if ticket.authority != expected_authority {
            return Err(HostRuntimeError::GrantAuthorityMismatch {
                grant_id: ticket.grant_id,
                expected: expected_authority.to_owned(),
                actual: ticket.authority,
            });
        }
        let rec = self.consume_grant_id(
            &ticket.grant_id,
            expected_authority,
            tx_id,
            effect_digest,
            consumed_at,
        )?;
        Ok((ticket.lease, rec))
    }

    /// Verifies and marks an issued `grant_id` as consumed. Rejects forged IDs, mismatched
    /// authorities, revoked grants, and replay attempts.
    pub fn consume_grant_id(
        &mut self,
        grant_id: &str,
        expected_authority: &str,
        tx_id: &str,
        effect_digest: &str,
        consumed_at: i64,
    ) -> Result<GrantAuditRecord, HostRuntimeError> {
        let Some(rec) = self.grants.get_mut(grant_id) else {
            return Err(HostRuntimeError::UnissuedGrantForged {
                grant_id: grant_id.to_owned(),
            });
        };
        if rec.authority != expected_authority {
            return Err(HostRuntimeError::GrantAuthorityMismatch {
                grant_id: grant_id.to_owned(),
                expected: expected_authority.to_owned(),
                actual: rec.authority.clone(),
            });
        }
        match &rec.status {
            GrantStatus::Issued => {
                rec.status = GrantStatus::Consumed {
                    consumed_at,
                    tx_id: tx_id.to_owned(),
                    effect_digest: effect_digest.to_owned(),
                };
                Ok(rec.clone())
            }
            GrantStatus::Consumed {
                consumed_at: prev_at,
                tx_id: prev_tx,
                ..
            } => Err(HostRuntimeError::GrantAlreadyConsumed {
                grant_id: grant_id.to_owned(),
                consumed_by_tx: prev_tx.clone(),
                consumed_at: *prev_at,
            }),
            GrantStatus::Revoked { reason, .. } => Err(HostRuntimeError::GrantRevoked {
                grant_id: grant_id.to_owned(),
                reason: reason.clone(),
            }),
        }
    }

    /// Revokes an unconsumed grant so it can never be exercised.
    pub fn revoke_grant(
        &mut self,
        grant_id: &str,
        revoked_at: i64,
        reason: impl Into<String>,
    ) -> Result<GrantAuditRecord, HostRuntimeError> {
        let Some(rec) = self.grants.get_mut(grant_id) else {
            return Err(HostRuntimeError::UnissuedGrantForged {
                grant_id: grant_id.to_owned(),
            });
        };
        match &rec.status {
            GrantStatus::Issued => {
                rec.status = GrantStatus::Revoked {
                    revoked_at,
                    reason: reason.into(),
                };
                Ok(rec.clone())
            }
            GrantStatus::Consumed {
                consumed_at,
                tx_id,
                ..
            } => Err(HostRuntimeError::GrantAlreadyConsumed {
                grant_id: grant_id.to_owned(),
                consumed_by_tx: tx_id.clone(),
                consumed_at: *consumed_at,
            }),
            GrantStatus::Revoked { reason: prev, .. } => Err(HostRuntimeError::GrantRevoked {
                grant_id: grant_id.to_owned(),
                reason: prev.clone(),
            }),
        }
    }

    pub fn get(&self, grant_id: &str) -> Option<&GrantAuditRecord> {
        self.grants.get(grant_id)
    }

    pub fn all_records(&self) -> &BTreeMap<String, GrantAuditRecord> {
        &self.grants
    }

    pub fn issued_count(&self) -> usize {
        self.grants.len()
    }

    pub fn consumed_count(&self) -> usize {
        self.grants
            .values()
            .filter(|r| matches!(r.status, GrantStatus::Consumed { .. }))
            .count()
    }
}

// ============================================================================
// 3. AuditedBitemporalRuntime (Integrated Host Runtime + 4D Bitemporal Ledger)
// ============================================================================

/// A single bitemporal fact update emitted by a successful host state transition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateFactUpdate {
    pub fact_id: String,
    pub value: FactValue,
    pub valid_from: i64,
    pub valid_to: Option<i64>,
}

/// Receipt and state-fact updates returned by a business capability execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditedTransitionReceipt {
    pub receipt: String,
    pub fact_updates: Vec<StateFactUpdate>,
}

/// Append-only host runtime audit log event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeAuditEvent {
    pub seq: u64,
    pub tx_id: String,
    pub event_kind: String,
    pub grant_id: Option<String>,
    pub payload_digest: String,
    pub recorded_at: i64,
    pub fact_ids_written: Vec<String>,
}

/// Outcome of executing an audited, idempotent, linear-grant-guarded host transition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditedExecutionOutcome {
    Committed {
        tx_record: TxRecord,
        grant_record: GrantAuditRecord,
        bitemporal_entries: Vec<BitemporalFactEntry>,
    },
    IdempotentReplay {
        tx_record: TxRecord,
    },
}

impl AuditedExecutionOutcome {
    pub fn receipt(&self) -> &str {
        match self {
            Self::Committed { tx_record, .. } | Self::IdempotentReplay { tx_record } => {
                &tx_record.receipt
            }
        }
    }

    pub fn is_replay(&self) -> bool {
        matches!(self, Self::IdempotentReplay { .. })
    }
}

/// Unified pure-deterministic Host Runtime combining:
/// - [`IdempotentTxStore`] (idempotency & tampered-payload conflict rejection)
/// - [`LinearGrantDispenser`] (Axiom A4 one-shot authority lease issuance & consumption ledger)
/// - [`BitemporalFactLedger`] (synchronous 4D bitemporal persistence & non-retroactive auditing)
#[derive(Clone, Debug)]
pub struct AuditedBitemporalRuntime {
    ledger: BitemporalFactLedger,
    tx_store: IdempotentTxStore,
    grant_dispenser: LinearGrantDispenser,
    fact_generations: BTreeMap<String, i64>,
    audit_trail: Vec<RuntimeAuditEvent>,
    audit_seq: u64,
    default_scan_budget: usize,
}

impl Default for AuditedBitemporalRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl AuditedBitemporalRuntime {
    pub fn new() -> Self {
        Self::with_scan_budget(DEFAULT_HOST_AUDIT_SCAN_BUDGET)
    }

    pub fn with_scan_budget(scan_budget: usize) -> Self {
        Self {
            ledger: BitemporalFactLedger::new(),
            tx_store: IdempotentTxStore::new(),
            grant_dispenser: LinearGrantDispenser::new(),
            fact_generations: BTreeMap::new(),
            audit_trail: Vec::new(),
            audit_seq: 0,
            default_scan_budget: scan_budget,
        }
    }

    pub fn ledger(&self) -> &BitemporalFactLedger {
        &self.ledger
    }

    pub fn tx_store(&self) -> &IdempotentTxStore {
        &self.tx_store
    }

    pub fn grant_dispenser(&self) -> &LinearGrantDispenser {
        &self.grant_dispenser
    }

    pub fn grant_dispenser_mut(&mut self) -> &mut LinearGrantDispenser {
        &mut self.grant_dispenser
    }

    pub fn audit_trail(&self) -> &[RuntimeAuditEvent] {
        &self.audit_trail
    }

    /// Registers an authority name permitted to be dispensed by this host runtime.
    pub fn register_authority(&mut self, authority: impl Into<String>) {
        self.grant_dispenser.register_authority(authority);
    }

    /// Registers an immutable versioned normative rule in the underlying 4D bitemporal ledger.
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
    ) -> Result<NormRuleVersion, HostRuntimeError> {
        self.ledger
            .register_norm(
                norm_id,
                version,
                effective_from,
                effective_to,
                recorded_at,
                predicate,
                hard,
                description,
            )
            .map_err(HostRuntimeError::BitemporalLedgerError)
    }

    /// Issues an audited move-only [`HostGrantTicket<L>`] for a registered authority.
    pub fn issue_lease<L, F>(
        &mut self,
        authority: &str,
        principal: &str,
        purpose: &str,
        issued_at: i64,
        mint_fn: F,
    ) -> Result<HostGrantTicket<L>, HostRuntimeError>
    where
        F: FnOnce() -> L,
    {
        self.grant_dispenser
            .issue_lease(authority, principal, purpose, issued_at, mint_fn)
    }

    /// Synchronously appends a state transition fact to `BitemporalFactLedger` with a strictly
    /// monotonic per-fact generation number (Rule R4, zero silent history overwrite).
    pub fn record_fact_transition(
        &mut self,
        fact_id: impl Into<String>,
        value: FactValue,
        valid_from: i64,
        valid_to: Option<i64>,
        recorded_at: i64,
    ) -> Result<BitemporalFactEntry, HostRuntimeError> {
        let fact_id = fact_id.into();
        let next_gen = self.fact_generations.get(&fact_id).copied().unwrap_or(0) + 1;
        let entry = self
            .ledger
            .append_fact(
                fact_id.clone(),
                Some(value),
                valid_from,
                valid_to,
                recorded_at,
                next_gen,
                false,
            )
            .map_err(HostRuntimeError::BitemporalLedgerError)?;
        self.fact_generations.insert(fact_id, next_gen);
        Ok(entry)
    }

    /// Appends a monotonic tombstone entry for `fact_id` (Rule R4).
    pub fn tombstone_fact(
        &mut self,
        fact_id: impl Into<String>,
        valid_from: i64,
        valid_to: Option<i64>,
        recorded_at: i64,
    ) -> Result<BitemporalFactEntry, HostRuntimeError> {
        let fact_id = fact_id.into();
        let next_gen = self.fact_generations.get(&fact_id).copied().unwrap_or(0) + 1;
        let entry = self
            .ledger
            .append_fact(
                fact_id.clone(),
                None,
                valid_from,
                valid_to,
                recorded_at,
                next_gen,
                true,
            )
            .map_err(HostRuntimeError::BitemporalLedgerError)?;
        self.fact_generations.insert(fact_id, next_gen);
        Ok(entry)
    }

    /// Executes an idempotent, linear-lease-guarded host transition and synchronously persists
    /// all resulting state facts to the 4D bitemporal ledger:
    ///
    /// - If `tx_id` was already committed with the same `payload_digest`: returns
    ///   [`AuditedExecutionOutcome::IdempotentReplay`] with the original receipt without
    ///   consuming a lease or re-invoking `exec_fn`.
    /// - If `tx_id` was already committed with a different `payload_digest`: logs
    ///   `CONFLICT_REJECTED` and returns [`HostRuntimeError::IdempotencyPayloadConflict`].
    /// - If `tx_id` is new: requires `Some(ticket)`, consumes the linear grant in
    ///   [`LinearGrantDispenser`], passes the affine lease `L` by value into `exec_fn`,
    ///   commits the receipt in [`IdempotentTxStore`], and writes all `fact_updates` into
    ///   [`BitemporalFactLedger`].
    pub fn execute_audited_tx<L, F>(
        &mut self,
        tx_id: &str,
        payload_digest: &str,
        expected_authority: &str,
        ticket: Option<HostGrantTicket<L>>,
        recorded_at: i64,
        exec_fn: F,
    ) -> Result<AuditedExecutionOutcome, HostRuntimeError>
    where
        F: FnOnce(L) -> Result<AuditedTransitionReceipt, String>,
    {
        match self.tx_store.check(tx_id, payload_digest) {
            Err(err) => {
                self.push_audit_event(
                    tx_id,
                    "CONFLICT_REJECTED",
                    None,
                    payload_digest,
                    recorded_at,
                    Vec::new(),
                );
                return Err(err);
            }
            Ok(TxLookupOutcome::IdempotentReplay(existing)) => {
                self.push_audit_event(
                    tx_id,
                    "IDEMPOTENT_REPLAY",
                    existing.grant_id.clone(),
                    payload_digest,
                    recorded_at,
                    Vec::new(),
                );
                return Ok(AuditedExecutionOutcome::IdempotentReplay {
                    tx_record: existing,
                });
            }
            Ok(TxLookupOutcome::NewTransaction) => {}
        }

        let ticket = ticket.ok_or_else(|| HostRuntimeError::UnissuedGrantForged {
            grant_id: "<missing_grant_ticket>".to_owned(),
        })?;

        let (lease, grant_record) = self.grant_dispenser.consume_ticket(
            ticket,
            expected_authority,
            tx_id,
            payload_digest,
            recorded_at,
        )?;

        let transition = exec_fn(lease).map_err(|reason| {
            self.push_audit_event(
                tx_id,
                "EXECUTION_FAILED",
                Some(grant_record.grant_id.clone()),
                payload_digest,
                recorded_at,
                Vec::new(),
            );
            HostRuntimeError::BusinessExecutionFailed {
                tx_id: tx_id.to_owned(),
                reason,
            }
        })?;

        let commit_outcome = self.tx_store.commit_or_replay(
            tx_id,
            payload_digest,
            transition.receipt,
            Some(grant_record.grant_id.clone()),
            recorded_at,
        )?;
        let tx_record = commit_outcome.record().clone();

        let mut bitemporal_entries = Vec::with_capacity(transition.fact_updates.len());
        let mut fact_ids_written = Vec::with_capacity(transition.fact_updates.len());
        for update in transition.fact_updates {
            let entry = self.record_fact_transition(
                update.fact_id.clone(),
                update.value,
                update.valid_from,
                update.valid_to,
                recorded_at,
            )?;
            fact_ids_written.push(update.fact_id);
            bitemporal_entries.push(entry);
        }

        self.push_audit_event(
            tx_id,
            "TX_COMMITTED",
            Some(grant_record.grant_id.clone()),
            payload_digest,
            recorded_at,
            fact_ids_written,
        );

        Ok(AuditedExecutionOutcome::Committed {
            tx_record,
            grant_record,
            bitemporal_entries,
        })
    }

    /// Evaluates a non-retroactive 4D bitemporal audit query at any valid `FourDTimeCut`
    /// under the configured R6 scan budget.
    pub fn audit_at(
        &self,
        cut: FourDTimeCut,
        fact_id: &str,
        norm_id: Option<&str>,
    ) -> Result<FourDQueryResult, HostRuntimeError> {
        self.ledger
            .query_at(cut, fact_id, norm_id, self.default_scan_budget)
            .map_err(HostRuntimeError::DeonticBudgetHalted)
    }

    /// Convenience helper constructing a causally validated `FourDTimeCut` and auditing `fact_id`.
    pub fn audit_at_times(
        &self,
        fact_time: i64,
        obs_time: i64,
        norm_time: i64,
        judge_time: i64,
        fact_id: &str,
        norm_id: Option<&str>,
    ) -> Result<FourDQueryResult, HostRuntimeError> {
        let cut = FourDTimeCut::new(fact_time, obs_time, norm_time, judge_time)
            .map_err(HostRuntimeError::CausalViolation)?;
        self.audit_at(cut, fact_id, norm_id)
    }

    fn push_audit_event(
        &mut self,
        tx_id: &str,
        event_kind: &str,
        grant_id: Option<String>,
        payload_digest: &str,
        recorded_at: i64,
        fact_ids_written: Vec<String>,
    ) {
        self.audit_seq += 1;
        self.audit_trail.push(RuntimeAuditEvent {
            seq: self.audit_seq,
            tx_id: tx_id.to_owned(),
            event_kind: event_kind.to_owned(),
            grant_id,
            payload_digest: payload_digest.to_owned(),
            recorded_at,
            fact_ids_written,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitemporal_chisholm::{EvidenceBit, NormTemporalStatus};

    #[derive(Debug)]
    struct DummyLease;

    #[test]
    fn idempotent_tx_store_distinguishes_commit_replay_and_conflict() {
        let mut store = IdempotentTxStore::new();
        let mut p1 = BTreeMap::new();
        p1.insert("account".to_owned(), "acct_001".to_owned());
        p1.insert("amount_cents".to_owned(), "50000".to_owned());
        let d1 = canonical_payload_digest(&p1);

        let mut p_tampered = p1.clone();
        p_tampered.insert("amount_cents".to_owned(), "999999".to_owned());
        let d_tampered = canonical_payload_digest(&p_tampered);

        let mut exec_count = 0usize;
        let first = store
            .execute_once("tx-001", &d1, Some("grant:Wire:000001".to_owned()), 100, || {
                exec_count += 1;
                Ok("receipt-001".to_owned())
            })
            .unwrap();
        assert!(!first.is_replay());
        assert_eq!(first.record().receipt, "receipt-001");
        assert_eq!(exec_count, 1);

        let replay = store
            .execute_once("tx-001", &d1, None, 105, || {
                exec_count += 1;
                Ok("should-not-run".to_owned())
            })
            .unwrap();
        assert!(replay.is_replay());
        assert_eq!(replay.record().receipt, "receipt-001");
        assert_eq!(exec_count, 1);

        let conflict = store
            .execute_once("tx-001", &d_tampered, None, 110, || {
                exec_count += 1;
                Ok("tampered".to_owned())
            })
            .unwrap_err();
        assert!(matches!(
            conflict,
            HostRuntimeError::IdempotencyPayloadConflict { .. }
        ));
        assert_eq!(exec_count, 1);
    }

    #[test]
    fn linear_grant_dispenser_enforces_a4_and_blocks_replay_and_forgery() {
        let mut dispenser = LinearGrantDispenser::new();

        // Unregistered authority rejected (A4)
        let unauth = dispenser
            .issue_lease("RogueGrant", "alice", "wire", 10, || DummyLease)
            .unwrap_err();
        assert!(matches!(unauth, HostRuntimeError::UnauthorizedAuthority { .. }));

        dispenser.register_authority("WireSignGrant");
        let ticket = dispenser
            .issue_lease("WireSignGrant", "treasury_ops", "wire_tx_1", 10, || DummyLease)
            .unwrap();
        let gid = ticket.grant_id().to_owned();

        // Forged grant_id rejected
        let forged = dispenser
            .consume_grant_id("grant:WireSignGrant:999999", "WireSignGrant", "tx-x", "d", 11)
            .unwrap_err();
        assert!(matches!(forged, HostRuntimeError::UnissuedGrantForged { .. }));

        // Legitimate consumption succeeds
        let (_lease, rec) = dispenser
            .consume_ticket(ticket, "WireSignGrant", "tx-1", "sha256:abc", 12)
            .unwrap();
        assert_eq!(rec.grant_id, gid);
        assert_eq!(dispenser.consumed_count(), 1);

        // Runtime replay of same grant_id blocked
        let replay = dispenser
            .consume_grant_id(&gid, "WireSignGrant", "tx-2", "sha256:def", 13)
            .unwrap_err();
        assert!(matches!(replay, HostRuntimeError::GrantAlreadyConsumed { .. }));
    }

    #[test]
    fn audited_bitemporal_runtime_preserves_non_retroactive_legality() {
        let mut rt = AuditedBitemporalRuntime::new();
        rt.register_authority("WireSignGrant");

        // v1 norm effective [0, 200): wire amount <= 100_000 cents
        rt.register_norm(
            "wire_limit",
            1,
            0,
            Some(200),
            0,
            NormPredicate::IntLe(100_000),
            true,
            "v1 max wire 1000.00",
        )
        .unwrap();

        let mut fields = BTreeMap::new();
        fields.insert("account".to_owned(), "acct_001".to_owned());
        fields.insert("amount_cents".to_owned(), "80000".to_owned());
        let digest = canonical_payload_digest(&fields);

        let ticket = rt
            .issue_lease("WireSignGrant", "treasury", "wire_800", 100, || DummyLease)
            .unwrap();

        let outcome = rt
            .execute_audited_tx(
                "tx-wire-800",
                &digest,
                "WireSignGrant",
                Some(ticket),
                100,
                |_lease| {
                    Ok(AuditedTransitionReceipt {
                        receipt: "wire-ok-80000".to_owned(),
                        fact_updates: vec![StateFactUpdate {
                            fact_id: "tx:tx-wire-800:amount_cents".to_owned(),
                            value: FactValue::Int(80_000),
                            valid_from: 100,
                            valid_to: None,
                        }],
                    })
                },
            )
            .unwrap();
        assert!(!outcome.is_replay());

        // Post-hoc stricter v2 norm effective [200, inf): wire amount <= 50_000 cents
        rt.register_norm(
            "wire_limit",
            2,
            200,
            None,
            200,
            NormPredicate::IntLe(50_000),
            true,
            "v2 tightened max wire 500.00",
        )
        .unwrap();

        // Audit at judge_time=300, norm_time=250 for fact_time=100:
        // Retroactive drift is detected, yet primary_verdict remains SUPPORT (legal when occurred!)
        let audit = rt
            .audit_at_times(100, 300, 250, 300, "tx:tx-wire-800:amount_cents", Some("wire_limit"))
            .unwrap();
        assert_eq!(audit.compliant_at_fact_time, EvidenceBit::Support);
        assert_eq!(audit.compliant_at_norm_time, EvidenceBit::Refute);
        assert!(audit.retroactive_norm_detected);
        assert_eq!(audit.norm_temporal_status, NormTemporalStatus::RetroactiveNormDrift);
        assert_eq!(audit.primary_verdict, EvidenceBit::Support);
    }
}
