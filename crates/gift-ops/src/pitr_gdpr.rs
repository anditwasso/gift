// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
use crate::{OpsError, OpsResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const DOMAIN_ENTRY: &[u8] = b"gift-ops:shred-tombstone:v1\0";
const DOMAIN_LEAF: &[u8] = b"gift-ops:merkle-leaf:v1\0";
const DOMAIN_NODE: &[u8] = b"gift-ops:merkle-node:v1\0";
const DOMAIN_EMPTY_ROOT: &[u8] = b"gift-ops:merkle-empty:v1\0";
const GENESIS_PREV_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

static EMPTY_TOMBSTONE: ShredTombstone = ShredTombstone {
    tombstone_id: String::new(),
    subject_id: String::new(),
    shredded_at_unix_ms: 0,
    reason: String::new(),
    prev_hash: String::new(),
    entry_hash: String::new(),
};

/// GDPR cryptographic/physical shred tombstone record.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShredTombstone {
    pub tombstone_id: String,
    pub subject_id: String,
    pub shredded_at_unix_ms: u64,
    pub reason: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

/// Immutable append-only Merkle shred ledger.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MerkleLedger {
    pub tombstones: Vec<ShredTombstone>,
}

impl MerkleLedger {
    pub fn new() -> Self {
        Self {
            tombstones: Vec::new(),
        }
    }

    /// Appends a new shred record chained to `prev_hash`.
    pub fn append_shred(
        &mut self,
        tombstone_id: impl Into<String>,
        subject_id: impl Into<String>,
        shredded_at_unix_ms: u64,
        reason: impl Into<String>,
    ) -> &ShredTombstone {
        let tombstone_id = tombstone_id.into();
        let subject_id = subject_id.into();
        let reason = reason.into();
        let prev_hash = self
            .tombstones
            .last()
            .map(|t| t.entry_hash.clone())
            .unwrap_or_else(|| GENESIS_PREV_HASH.to_string());

        let entry_hash = compute_tombstone_hash(
            &tombstone_id,
            &subject_id,
            shredded_at_unix_ms,
            &reason,
            &prev_hash,
        );

        self.tombstones.push(ShredTombstone {
            tombstone_id,
            subject_id,
            shredded_at_unix_ms,
            reason,
            prev_hash,
            entry_hash,
        });
        self.tombstones.last().unwrap_or(&EMPTY_TOMBSTONE)
    }

    /// Computes the binary BLAKE3 Merkle root of the current ledger.
    pub fn merkle_root(&self) -> String {
        let hashes: Vec<&str> = self
            .tombstones
            .iter()
            .map(|t| t.entry_hash.as_str())
            .collect();
        compute_merkle_root(&hashes)
    }
}

/// Historical point-in-time backup snapshot indexed by `subject_id`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PitrSnapshot {
    pub snapshot_id: String,
    pub captured_at_unix_ms: u64,
    pub records: BTreeMap<String, Vec<u8>>,
}

/// Report produced by a GDPR-safe PITR recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PitrRestoreReport {
    pub snapshot_id: String,
    pub target_time_unix_ms: u64,
    pub verified_merkle_root: String,
    pub tombstones_replayed: usize,
    pub purged_subjects: Vec<String>,
    pub restored_records: BTreeMap<String, Vec<u8>>,
    pub restored_state_blake3: String,
}

/// GDPR-safe point-in-time recovery (PITR) engine.
pub struct GdprPitrEngine;

impl GdprPitrEngine {
    /// Merkle `verify-ledger` precondition gate:
    /// 1. Verify `prev_hash` chain continuity for every record
    /// 2. Recompute and compare each record's `entry_hash`
    /// 3. Recompute the full BLAKE3 Merkle root and compare in constant time against the trusted anchor root
    pub fn verify_ledger(ledger: &MerkleLedger, expected_merkle_root: &str) -> OpsResult<()> {
        let mut expected_prev = GENESIS_PREV_HASH.to_string();

        for (idx, item) in ledger.tombstones.iter().enumerate() {
            if item.prev_hash != expected_prev {
                return Err(OpsError::LedgerVerificationFailed(format!(
                    "tombstone #{idx} ({}) prev_hash chain break: expected={expected_prev}, actual={}",
                    item.tombstone_id, item.prev_hash
                )));
            }

            let recomputed = compute_tombstone_hash(
                &item.tombstone_id,
                &item.subject_id,
                item.shredded_at_unix_ms,
                &item.reason,
                &item.prev_hash,
            );
            if recomputed != item.entry_hash {
                return Err(OpsError::LedgerVerificationFailed(format!(
                    "tombstone #{idx} ({}) entry_hash tampered",
                    item.tombstone_id
                )));
            }
            expected_prev = item.entry_hash.clone();
        }

        let actual_root = ledger.merkle_root();
        let expected_hash = blake3::Hash::from_hex(expected_merkle_root).map_err(|_| {
            OpsError::LedgerVerificationFailed(format!(
                "invalid expected Merkle root format: {expected_merkle_root}"
            ))
        })?;
        let actual_hash = blake3::Hash::from_hex(&actual_root).map_err(|_| {
            OpsError::LedgerVerificationFailed(format!(
                "invalid computed Merkle root: {actual_root}"
            ))
        })?;

        if expected_hash != actual_hash {
            return Err(OpsError::LedgerVerificationFailed(format!(
                "Merkle root mismatch: expected={expected_merkle_root}, actual={actual_root}"
            )));
        }

        Ok(())
    }

    /// Executes a GDPR-safe PITR recovery:
    /// - Enforces the `verify_ledger` gate first; rejects recovery on failure
    /// - Replays all `shred_tombstones` **regardless of the PITR target timestamp** to prevent deleted personal data from resurrecting via an older snapshot
    /// - Performs a zero-residue post-recovery audit and emits a deterministic BLAKE3 state digest
    pub fn restore_point_in_time(
        snapshot: &PitrSnapshot,
        ledger: &MerkleLedger,
        expected_merkle_root: &str,
        target_time_unix_ms: u64,
    ) -> OpsResult<PitrRestoreReport> {
        Self::verify_ledger(ledger, expected_merkle_root)?;

        if snapshot.captured_at_unix_ms > target_time_unix_ms {
            return Err(OpsError::InvalidPitrWindow {
                snapshot_ms: snapshot.captured_at_unix_ms,
                target_ms: target_time_unix_ms,
            });
        }

        let shredded_subjects: BTreeSet<String> = ledger
            .tombstones
            .iter()
            .map(|t| t.subject_id.clone())
            .collect();

        let mut restored_records = BTreeMap::new();
        let mut purged_subjects = Vec::new();

        for (subject_id, payload) in &snapshot.records {
            if shredded_subjects.contains(subject_id) {
                purged_subjects.push(subject_id.clone());
            } else {
                restored_records.insert(subject_id.clone(), payload.clone());
            }
        }

        // Anti-resurrection secondary gate audit.
        let leaked: Vec<String> = restored_records
            .keys()
            .filter(|k| shredded_subjects.contains(*k))
            .cloned()
            .collect();
        if !leaked.is_empty() {
            return Err(OpsError::GdprResurrectionDetected(leaked));
        }

        let mut state_hasher = blake3::Hasher::new();
        for (subject_id, payload) in &restored_records {
            state_hasher.update(&(subject_id.len() as u64).to_le_bytes());
            state_hasher.update(subject_id.as_bytes());
            state_hasher.update(&(payload.len() as u64).to_le_bytes());
            state_hasher.update(payload);
        }

        Ok(PitrRestoreReport {
            snapshot_id: snapshot.snapshot_id.clone(),
            target_time_unix_ms,
            verified_merkle_root: expected_merkle_root.to_string(),
            tombstones_replayed: ledger.tombstones.len(),
            purged_subjects,
            restored_records,
            restored_state_blake3: state_hasher.finalize().to_hex().to_string(),
        })
    }
}

fn compute_tombstone_hash(
    tombstone_id: &str,
    subject_id: &str,
    shredded_at_unix_ms: u64,
    reason: &str,
    prev_hash: &str,
) -> String {
    let mut h = blake3::Hasher::new();
    h.update(DOMAIN_ENTRY);
    h.update(&(tombstone_id.len() as u64).to_le_bytes());
    h.update(tombstone_id.as_bytes());
    h.update(&(subject_id.len() as u64).to_le_bytes());
    h.update(subject_id.as_bytes());
    h.update(&shredded_at_unix_ms.to_le_bytes());
    h.update(&(reason.len() as u64).to_le_bytes());
    h.update(reason.as_bytes());
    h.update(prev_hash.as_bytes());
    h.finalize().to_hex().to_string()
}

fn compute_merkle_root(entry_hashes: &[&str]) -> String {
    if entry_hashes.is_empty() {
        return blake3::hash(DOMAIN_EMPTY_ROOT).to_hex().to_string();
    }

    let mut level: Vec<blake3::Hash> = entry_hashes
        .iter()
        .map(|eh| {
            let mut h = blake3::Hasher::new();
            h.update(DOMAIN_LEAF);
            h.update(eh.as_bytes());
            h.finalize()
        })
        .collect();

    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            let Some(&left) = pair.first() else {
                continue;
            };
            let right = pair.get(1).copied().unwrap_or(left);
            let mut h = blake3::Hasher::new();
            h.update(DOMAIN_NODE);
            h.update(left.as_bytes());
            h.update(right.as_bytes());
            next.push(h.finalize());
        }
        level = next;
    }

    level
        .first()
        .map(|h| h.to_hex().to_string())
        .unwrap_or_else(|| blake3::hash(DOMAIN_EMPTY_ROOT).to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitr_replays_future_shred_tombstones_to_prevent_gdpr_resurrection() {
        // Historical snapshot taken at t=1000 when both alice and bob existed.
        let snapshot = PitrSnapshot {
            snapshot_id: "snap-1000".to_string(),
            captured_at_unix_ms: 1_000,
            records: BTreeMap::from([
                ("user:alice".to_string(), b"alice-pii".to_vec()),
                ("user:bob".to_string(), b"bob-pii".to_vec()),
            ]),
        };

        // alice submits a GDPR deletion request at t=5000 (after both snapshot time and target recovery time t=2000).
        let mut ledger = MerkleLedger::new();
        ledger.append_shred("tomb-1", "user:alice", 5_000, "GDPR Art.17 erasure");
        let trusted_root = ledger.merkle_root();

        let report =
            GdprPitrEngine::restore_point_in_time(&snapshot, &ledger, &trusted_root, 2_000)
                .expect("gdpr-safe pitr ok");

        assert_eq!(report.purged_subjects, vec!["user:alice".to_string()]);
        assert!(!report.restored_records.contains_key("user:alice"));
        assert_eq!(
            report.restored_records.get("user:bob"),
            Some(&b"bob-pii".to_vec())
        );
    }

    #[test]
    fn tampered_ledger_fails_closed_before_restore() {
        let snapshot = PitrSnapshot {
            snapshot_id: "snap-1000".to_string(),
            captured_at_unix_ms: 1_000,
            records: BTreeMap::from([("user:alice".to_string(), b"alice-pii".to_vec())]),
        };

        let mut ledger = MerkleLedger::new();
        ledger.append_shred("tomb-1", "user:alice", 5_000, "GDPR Art.17");
        let trusted_root = ledger.merkle_root();

        // Tamper with `subject_id` in the ledger to attempt bypassing shredding.
        ledger.tombstones[0].subject_id = "user:nobody".to_string();

        let err = GdprPitrEngine::restore_point_in_time(&snapshot, &ledger, &trusted_root, 2_000)
            .unwrap_err();
        assert!(matches!(err, OpsError::LedgerVerificationFailed(_)));
    }
}
