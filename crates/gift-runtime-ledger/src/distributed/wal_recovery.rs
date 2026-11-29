// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Deterministic Write-Ahead Log (WAL) with Commit-Boundary Fault Injection & Prefix Recovery.
//!
//! Guarantees:
//! - Zero `unsafe`, zero floating-point arithmetic, zero `HashMap`/`HashSet` (strictly `BTreeMap`).
//! - Zero panics in library code (no `.unwrap()`, `.expect()`, `panic!()`, or unchecked indexing).
//! - Chained BLAKE3 per-record integrity over canonical little-endian binary frames (`GFTWAL01`).
//! - After any commit-boundary fault (mid-record truncation, dropped commit marker, corrupt tail
//!   byte, or torn trailing garbage), recovery deterministically reads back the exact committed
//!   prefix and discards any uncommitted or torn suffix.

use std::collections::BTreeMap;

/// 8-byte binary magic header for Gift deterministic WAL frames.
pub const WAL_MAGIC: [u8; 8] = *b"GFTWAL01";
/// Canonical WAL wire format version.
pub const WAL_VERSION: u16 = 1;
/// Keyed BLAKE3 derivation context for WAL record chaining.
const WAL_BLAKE3_CONTEXT: &str = "gift.runtime.wal.record.v1";
/// Header length: magic (8) + version (2) + lsn (8) + tx_id (8) + kind (1) + key_len (4) + val (16) + prev (32) = 79 bytes.
const WAL_FIXED_PREFIX_LEN: usize = 8 + 2 + 8 + 8 + 1 + 4 + 16 + 32;
/// Trailing BLAKE3 digest length in bytes.
const WAL_DIGEST_LEN: usize = 32;

/// Canonical WAL record kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum WalFrameKind {
    BeginTx = 1,
    PutOp = 2,
    CommitMarker = 3,
}

impl WalFrameKind {
    fn from_byte(b: u8) -> Option<Self> {
        match b {
            1 => Some(Self::BeginTx),
            2 => Some(Self::PutOp),
            3 => Some(Self::CommitMarker),
            _ => None,
        }
    }
}

/// Single chained WAL record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalRecord {
    pub lsn: u64,
    pub tx_id: u64,
    pub kind: WalFrameKind,
    pub key: String,
    pub value: i128,
    pub prev_blake3: [u8; 32],
    pub record_blake3: [u8; 32],
}

/// Fault injected at or near a WAL commit boundary to verify prefix recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitBoundaryFault {
    /// Truncate the WAL image to exact `keep_bytes` (simulating a torn write / power loss).
    TruncateToBytes { keep_bytes: usize },
    /// Drop the trailing bytes of the last record (e.g. losing a `CommitMarker` frame).
    DropTrailingBytes { drop_bytes: usize },
    /// Flip a byte at `offset_from_end` from the end of the WAL image.
    CorruptTailByte { offset_from_end: usize },
    /// Append torn garbage bytes after the last written frame.
    AppendTornGarbage { garbage: Vec<u8> },
}

/// Deterministic summary produced by WAL recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalRecoveryReport {
    pub committed_tx_ids: Vec<u64>,
    pub committed_state: BTreeMap<String, i128>,
    pub recovered_committed_lsn: u64,
    pub valid_records_parsed: usize,
    pub uncommitted_txs_discarded: usize,
    pub discarded_tail_bytes: usize,
}

/// Deterministic in-memory WAL image supporting chained encoding and fault-injection recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableWal {
    bytes: Vec<u8>,
    next_lsn: u64,
    tail_digest: [u8; 32],
    commit_offsets: Vec<(u64, usize)>,
}

impl Default for DurableWal {
    fn default() -> Self {
        Self::new()
    }
}

impl DurableWal {
    /// Initializes an empty WAL with a zeroed genesis BLAKE3 chain anchor.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bytes: Vec::new(),
            next_lsn: 1,
            tail_digest: [0u8; 32],
            commit_offsets: Vec::new(),
        }
    }

    /// Returns the raw canonical WAL byte stream.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Returns `(tx_id, byte_offset_after_commit_marker)` for every committed transaction.
    #[must_use]
    pub fn commit_offsets(&self) -> &[(u64, usize)] {
        &self.commit_offsets
    }

    fn append_record(&mut self, tx_id: u64, kind: WalFrameKind, key: &str, value: i128) -> u64 {
        let lsn = self.next_lsn;
        self.next_lsn = self.next_lsn.saturating_add(1);
        let prev_blake3 = self.tail_digest;
        let key_bytes = key.as_bytes();
        let key_len = u32::try_from(key_bytes.len()).unwrap_or(u32::MAX);

        let mut frame = Vec::with_capacity(
            WAL_FIXED_PREFIX_LEN
                .saturating_add(key_bytes.len())
                .saturating_add(WAL_DIGEST_LEN),
        );
        frame.extend_from_slice(&WAL_MAGIC);
        frame.extend_from_slice(&WAL_VERSION.to_le_bytes());
        frame.extend_from_slice(&lsn.to_le_bytes());
        frame.extend_from_slice(&tx_id.to_le_bytes());
        frame.push(kind as u8);
        frame.extend_from_slice(&key_len.to_le_bytes());
        frame.extend_from_slice(&value.to_le_bytes());
        frame.extend_from_slice(&prev_blake3);
        frame.extend_from_slice(key_bytes);

        let digest = compute_record_blake3(&frame);
        frame.extend_from_slice(&digest);

        self.bytes.extend_from_slice(&frame);
        self.tail_digest = digest;
        lsn
    }

    /// Appends a complete committed transaction (`BeginTx`, `PutOp*`, `CommitMarker`)
    /// and returns `(commit_lsn, pre_commit_byte_offset, post_commit_byte_offset)`.
    pub fn append_committed_tx(&mut self, tx_id: u64, ops: &[(&str, i128)]) -> (u64, usize, usize) {
        self.append_record(tx_id, WalFrameKind::BeginTx, "", 0);
        for &(k, v) in ops {
            self.append_record(tx_id, WalFrameKind::PutOp, k, v);
        }
        let pre_commit_offset = self.bytes.len();
        let commit_lsn = self.append_record(tx_id, WalFrameKind::CommitMarker, "", 0);
        let post_commit_offset = self.bytes.len();
        self.commit_offsets.push((tx_id, post_commit_offset));
        (commit_lsn, pre_commit_offset, post_commit_offset)
    }

    /// Appends an uncommitted in-flight transaction (`BeginTx`, `PutOp*`) without a `CommitMarker`.
    pub fn append_uncommitted_tx(&mut self, tx_id: u64, ops: &[(&str, i128)]) {
        self.append_record(tx_id, WalFrameKind::BeginTx, "", 0);
        for &(k, v) in ops {
            self.append_record(tx_id, WalFrameKind::PutOp, k, v);
        }
    }

    /// Applies `fault` to a cloned WAL image and recovers the exact committed prefix.
    #[must_use]
    pub fn inject_fault_and_recover(&self, fault: CommitBoundaryFault) -> WalRecoveryReport {
        let mut image = self.bytes.clone();
        match fault {
            CommitBoundaryFault::TruncateToBytes { keep_bytes } => {
                image.truncate(keep_bytes.min(image.len()));
            }
            CommitBoundaryFault::DropTrailingBytes { drop_bytes } => {
                let keep = image.len().saturating_sub(drop_bytes);
                image.truncate(keep);
            }
            CommitBoundaryFault::CorruptTailByte { offset_from_end } => {
                let idx = image
                    .len()
                    .saturating_sub(offset_from_end.saturating_add(1));
                if let Some(byte) = image.get_mut(idx) {
                    *byte ^= 0xFF;
                }
            }
            CommitBoundaryFault::AppendTornGarbage { garbage } => {
                image.extend_from_slice(&garbage);
            }
        }
        recover_wal_prefix(&image)
    }
}

fn compute_record_blake3(frame_without_digest: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(WAL_BLAKE3_CONTEXT);
    hasher.update(frame_without_digest);
    *hasher.finalize().as_bytes()
}

fn read_u16_le(slice: &[u8], offset: usize) -> Option<u16> {
    let bytes = slice.get(offset..offset.checked_add(2)?)?;
    let arr: [u8; 2] = bytes.try_into().ok()?;
    Some(u16::from_le_bytes(arr))
}

fn read_u32_le(slice: &[u8], offset: usize) -> Option<u32> {
    let bytes = slice.get(offset..offset.checked_add(4)?)?;
    let arr: [u8; 4] = bytes.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_u64_le(slice: &[u8], offset: usize) -> Option<u64> {
    let bytes = slice.get(offset..offset.checked_add(8)?)?;
    let arr: [u8; 8] = bytes.try_into().ok()?;
    Some(u64::from_le_bytes(arr))
}

fn read_i128_le(slice: &[u8], offset: usize) -> Option<i128> {
    let bytes = slice.get(offset..offset.checked_add(16)?)?;
    let arr: [u8; 16] = bytes.try_into().ok()?;
    Some(i128::from_le_bytes(arr))
}

fn read_arr32(slice: &[u8], offset: usize) -> Option<[u8; 32]> {
    let bytes = slice.get(offset..offset.checked_add(32)?)?;
    bytes.try_into().ok()
}

/// Deterministically scans a raw WAL byte stream, verifies chained BLAKE3 digests,
/// replays only fully committed transactions in LSN order, and discards torn or
/// uncommitted tail records without panicking.
#[must_use]
pub fn recover_wal_prefix(bytes: &[u8]) -> WalRecoveryReport {
    let mut offset: usize = 0;
    let mut expected_prev = [0u8; 32];
    let mut expected_lsn: u64 = 1;
    let mut valid_records_parsed: usize = 0;

    let mut staged: BTreeMap<u64, Vec<(String, i128)>> = BTreeMap::new();
    let mut committed_tx_ids: Vec<u64> = Vec::new();
    let mut committed_state: BTreeMap<String, i128> = BTreeMap::new();
    let mut recovered_committed_lsn: u64 = 0;

    while offset < bytes.len() {
        let Some(fixed_end) = offset.checked_add(WAL_FIXED_PREFIX_LEN) else {
            break;
        };
        if fixed_end > bytes.len() {
            break;
        }
        let Some(magic) = bytes.get(offset..offset + 8) else {
            break;
        };
        if magic != WAL_MAGIC {
            break;
        }
        let Some(version) = read_u16_le(bytes, offset + 8) else {
            break;
        };
        if version != WAL_VERSION {
            break;
        }
        let Some(lsn) = read_u64_le(bytes, offset + 10) else {
            break;
        };
        if lsn != expected_lsn {
            break;
        }
        let Some(tx_id) = read_u64_le(bytes, offset + 18) else {
            break;
        };
        let Some(&kind_byte) = bytes.get(offset + 26) else {
            break;
        };
        let Some(kind) = WalFrameKind::from_byte(kind_byte) else {
            break;
        };
        let Some(key_len_u32) = read_u32_le(bytes, offset + 27) else {
            break;
        };
        let Ok(key_len) = usize::try_from(key_len_u32) else {
            break;
        };
        let Some(value) = read_i128_le(bytes, offset + 31) else {
            break;
        };
        let Some(prev_blake3) = read_arr32(bytes, offset + 47) else {
            break;
        };
        if prev_blake3 != expected_prev {
            break;
        }

        let Some(body_end) = fixed_end.checked_add(key_len) else {
            break;
        };
        let Some(frame_end) = body_end.checked_add(WAL_DIGEST_LEN) else {
            break;
        };
        if frame_end > bytes.len() {
            break;
        }

        let Some(key_slice) = bytes.get(fixed_end..body_end) else {
            break;
        };
        let Ok(key_str) = core::str::from_utf8(key_slice) else {
            break;
        };
        let Some(frame_payload) = bytes.get(offset..body_end) else {
            break;
        };
        let Some(stored_digest) = read_arr32(bytes, body_end) else {
            break;
        };
        let computed_digest = compute_record_blake3(frame_payload);
        if stored_digest != computed_digest {
            break;
        }

        match kind {
            WalFrameKind::BeginTx => {
                staged.insert(tx_id, Vec::new());
            }
            WalFrameKind::PutOp => {
                staged
                    .entry(tx_id)
                    .or_default()
                    .push((key_str.to_owned(), value));
            }
            WalFrameKind::CommitMarker => {
                if let Some(ops) = staged.remove(&tx_id) {
                    for (k, v) in ops {
                        committed_state.insert(k, v);
                    }
                    committed_tx_ids.push(tx_id);
                    recovered_committed_lsn = lsn;
                }
            }
        }

        expected_prev = stored_digest;
        expected_lsn = expected_lsn.saturating_add(1);
        valid_records_parsed = valid_records_parsed.saturating_add(1);
        offset = frame_end;
    }

    WalRecoveryReport {
        committed_tx_ids,
        committed_state,
        recovered_committed_lsn,
        valid_records_parsed,
        uncommitted_txs_discarded: staged.len(),
        discarded_tail_bytes: bytes.len().saturating_sub(offset),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wal_commit_boundary_fault_injection_recovers_exact_committed_prefix() {
        let mut wal = DurableWal::new();
        let mut expected_snapshots: Vec<(Vec<u64>, BTreeMap<String, i128>, u64, usize, usize)> =
            Vec::new();
        let mut running_state: BTreeMap<String, i128> = BTreeMap::new();
        let mut running_txs: Vec<u64> = Vec::new();

        for tx in 1_u64..=5_u64 {
            let k1 = format!("acct_{tx}");
            let v1 = i128::from(tx) * 1_000;
            let k2 = "total_applied";
            let v2 = i128::from(tx);
            let (commit_lsn, pre_commit_off, post_commit_off) =
                wal.append_committed_tx(tx, &[(&k1, v1), (k2, v2)]);

            // Before commit marker finishes, only prior prefix (tx-1) is committed.
            let pre_fault = wal.inject_fault_and_recover(CommitBoundaryFault::TruncateToBytes {
                keep_bytes: pre_commit_off,
            });
            assert_eq!(pre_fault.committed_tx_ids, running_txs);
            assert_eq!(pre_fault.committed_state, running_state);
            assert_eq!(pre_fault.uncommitted_txs_discarded, 1);

            // Mid-commit-marker truncation at every byte offset inside the CommitMarker frame
            // must still recover strictly the previous committed prefix.
            for cut in (pre_commit_off + 1)..post_commit_off {
                let torn = wal.inject_fault_and_recover(CommitBoundaryFault::TruncateToBytes {
                    keep_bytes: cut,
                });
                assert_eq!(torn.committed_tx_ids, running_txs);
                assert_eq!(torn.committed_state, running_state);
                assert!(torn.discarded_tail_bytes > 0);
            }

            running_txs.push(tx);
            running_state.insert(k1, v1);
            running_state.insert(k2.to_owned(), v2);
            expected_snapshots.push((
                running_txs.clone(),
                running_state.clone(),
                commit_lsn,
                pre_commit_off,
                post_commit_off,
            ));

            // Immediately at post_commit_off, the newly committed tx is 100% durable.
            let post_ok = wal.inject_fault_and_recover(CommitBoundaryFault::TruncateToBytes {
                keep_bytes: post_commit_off,
            });
            assert_eq!(post_ok.committed_tx_ids, running_txs);
            assert_eq!(post_ok.committed_state, running_state);
            assert_eq!(post_ok.recovered_committed_lsn, commit_lsn);
            assert_eq!(post_ok.discarded_tail_bytes, 0);
            assert_eq!(post_ok.uncommitted_txs_discarded, 0);
        }

        // Append an uncommitted tx 6 and inject torn garbage + corrupt tail byte:
        // all 5 committed transactions must still read back intact.
        wal.append_uncommitted_tx(6, &[("acct_6", 99_999), ("total_applied", 999)]);

        let rep_uncommitted = recover_wal_prefix(wal.as_bytes());
        assert_eq!(rep_uncommitted.committed_tx_ids, running_txs);
        assert_eq!(rep_uncommitted.committed_state, running_state);
        assert_eq!(rep_uncommitted.uncommitted_txs_discarded, 1);

        let rep_corrupt = wal.inject_fault_and_recover(CommitBoundaryFault::CorruptTailByte {
            offset_from_end: 3,
        });
        assert_eq!(rep_corrupt.committed_tx_ids, running_txs);
        assert_eq!(rep_corrupt.committed_state, running_state);
        assert!(rep_corrupt.discarded_tail_bytes > 0);

        let rep_garbage = wal.inject_fault_and_recover(CommitBoundaryFault::AppendTornGarbage {
            garbage: vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x42],
        });
        assert_eq!(rep_garbage.committed_tx_ids, running_txs);
        assert_eq!(rep_garbage.committed_state, running_state);
        assert_eq!(rep_garbage.discarded_tail_bytes, 6);

        // Verify every historical commit boundary snapshot is still reproducibly readable.
        for (txs, state, lsn, _pre, post) in expected_snapshots {
            let rep = wal.inject_fault_and_recover(CommitBoundaryFault::TruncateToBytes {
                keep_bytes: post,
            });
            assert_eq!(rep.committed_tx_ids, txs);
            assert_eq!(rep.committed_state, state);
            assert_eq!(rep.recovered_committed_lsn, lsn);
        }
    }

    #[test]
    fn wal_drop_commit_marker_discards_only_last_tx_and_is_idempotent() {
        let mut wal = DurableWal::new();
        wal.append_committed_tx(10, &[("balance", 500)]);
        let (_lsn2, pre_off, post_off) = wal.append_committed_tx(20, &[("balance", 750)]);
        let marker_len = post_off - pre_off;

        let r1 = wal.inject_fault_and_recover(CommitBoundaryFault::DropTrailingBytes {
            drop_bytes: marker_len,
        });
        let r2 = wal.inject_fault_and_recover(CommitBoundaryFault::DropTrailingBytes {
            drop_bytes: marker_len,
        });
        assert_eq!(r1, r2);
        assert_eq!(r1.committed_tx_ids, vec![10]);
        assert_eq!(r1.committed_state.get("balance").copied(), Some(500));
        assert_eq!(r1.uncommitted_txs_discarded, 1);
    }
}
