//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! `TimeTravelReplayer` — single-threaded bit-exact deterministic replay engine.

use super::crypto::{fnv1a_64, sha256_hex, FNV1A_OFFSET_BASIS};
use super::trace::{encode_len_prefixed_str, encode_port_kind};
use super::types::{
    GftRec01Trace, PortDirection, PortFaultKind, PortOutcome, RecordedPortFrame, ReplayError,
};
use crate::zone_c_host_adapters::HostPortKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 5. TimeTravelReplayer — Single-Threaded Bit-Exact Deterministic Replay
// ============================================================================

/// Summary of a distributed fault reproduced during replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayedFault {
    pub seq: u64,
    pub logical_clock: u64,
    pub port: HostPortKind,
    pub operation: String,
    pub correlation_id: String,
    pub fault_kind: PortFaultKind,
}

/// Bit-exact deterministic runtime state snapshot at a given replay cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayStateSnapshot {
    /// Number of frames applied (`0` = initial state before any frame).
    pub cursor: usize,
    /// Sequence number of the most recently applied frame (`None` at `cursor == 0`).
    pub current_seq: Option<u64>,
    /// Current logical clock tick.
    pub logical_clock: u64,
    /// Active outbound calls awaiting an inbound completion, keyed by `correlation_id`.
    pub in_flight_calls: BTreeMap<String, RecordedPortFrame>,
    /// Total completed inbound responses observed so far.
    pub completed_calls: u64,
    /// Per-port event counts observed so far.
    pub port_event_counts: BTreeMap<HostPortKind, u64>,
    /// Chronological list of distributed faults reproduced up to `cursor`.
    pub reproduced_faults: Vec<ReplayedFault>,
    /// Outcome of the most recently applied frame.
    pub last_outcome: Option<PortOutcome>,
    /// Bit-exact SHA-256 digest of this deterministic state snapshot.
    pub state_digest_sha256: String,
    /// Bit-exact 64-bit FNV-1a digest of this deterministic state snapshot.
    pub state_digest_fnv1a: u64,
}

impl ReplayStateSnapshot {
    fn initial(seed: u64) -> Self {
        let mut snap = Self {
            cursor: 0,
            current_seq: None,
            logical_clock: 0,
            in_flight_calls: BTreeMap::new(),
            completed_calls: 0,
            port_event_counts: BTreeMap::new(),
            reproduced_faults: Vec::new(),
            last_outcome: None,
            state_digest_sha256: String::new(),
            state_digest_fnv1a: FNV1A_OFFSET_BASIS,
        };
        snap.recompute_state_digests(seed);
        snap
    }

    fn apply_frame(&self, seed: u64, frame: &RecordedPortFrame) -> Self {
        let mut next = self.clone();
        next.cursor = self.cursor + 1;
        next.current_seq = Some(frame.seq);
        next.logical_clock = frame.logical_clock;
        *next.port_event_counts.entry(frame.port).or_insert(0) += 1;

        match frame.direction {
            PortDirection::Outbound => {
                next.in_flight_calls
                    .insert(frame.correlation_id.clone(), frame.clone());
            }
            PortDirection::Inbound => {
                next.in_flight_calls.remove(&frame.correlation_id);
                next.completed_calls = next.completed_calls.saturating_add(1);
            }
        }

        if let Some(fault_kind) = frame.outcome.fault_kind() {
            next.reproduced_faults.push(ReplayedFault {
                seq: frame.seq,
                logical_clock: frame.logical_clock,
                port: frame.port,
                operation: frame.operation.clone(),
                correlation_id: frame.correlation_id.clone(),
                fault_kind,
            });
        }

        next.last_outcome = Some(frame.outcome.clone());
        next.recompute_state_digests(seed);
        next
    }

    fn recompute_state_digests(&mut self, seed: u64) {
        let mut buf = Vec::new();
        buf.extend_from_slice(&seed.to_be_bytes());
        buf.extend_from_slice(&(self.cursor as u64).to_be_bytes());
        match self.current_seq {
            Some(seq) => {
                buf.push(1);
                buf.extend_from_slice(&seq.to_be_bytes());
            }
            None => buf.push(0),
        }
        buf.extend_from_slice(&self.logical_clock.to_be_bytes());
        buf.extend_from_slice(&self.completed_calls.to_be_bytes());

        buf.extend_from_slice(&(self.in_flight_calls.len() as u64).to_be_bytes());
        for (corr_id, frame) in &self.in_flight_calls {
            encode_len_prefixed_str(&mut buf, corr_id);
            buf.extend_from_slice(&frame.seq.to_be_bytes());
            encode_len_prefixed_str(&mut buf, &frame.frame_sha256);
        }

        buf.extend_from_slice(&(self.port_event_counts.len() as u64).to_be_bytes());
        for (&port, &count) in &self.port_event_counts {
            encode_len_prefixed_str(&mut buf, encode_port_kind(port));
            buf.extend_from_slice(&count.to_be_bytes());
        }

        buf.extend_from_slice(&(self.reproduced_faults.len() as u64).to_be_bytes());
        for fault in &self.reproduced_faults {
            buf.extend_from_slice(&fault.seq.to_be_bytes());
            buf.extend_from_slice(&fault.logical_clock.to_be_bytes());
            encode_len_prefixed_str(&mut buf, encode_port_kind(fault.port));
            encode_len_prefixed_str(&mut buf, &fault.operation);
            encode_len_prefixed_str(&mut buf, &fault.correlation_id);
            match fault.fault_kind {
                PortFaultKind::Timeout => buf.push(0),
                PortFaultKind::Disconnect => buf.push(1),
                PortFaultKind::OutOfOrder {
                    expected_seq,
                    observed_seq,
                } => {
                    buf.push(2);
                    buf.extend_from_slice(&expected_seq.to_be_bytes());
                    buf.extend_from_slice(&observed_seq.to_be_bytes());
                }
                PortFaultKind::HostPanic => buf.push(3),
                PortFaultKind::CorruptPayload => buf.push(4),
            }
        }

        self.state_digest_sha256 = sha256_hex(&buf);
        self.state_digest_fnv1a = fnv1a_64(&buf);
    }
}

/// Single-threaded, 100% bit-exact deterministic time-travel replay engine.
///
/// Validates trace chain integrity on construction and pre-computes deterministic
/// state checkpoints so `step_forward()`, `step_backward()`, `seek(seq)`, and
/// `run_until_fault()` are bit-identical across arbitrary forward/rewind traversals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeTravelReplayer {
    trace: GftRec01Trace,
    initial_snapshot: ReplayStateSnapshot,
    snapshots: Vec<ReplayStateSnapshot>,
    cursor: usize,
}

impl TimeTravelReplayer {
    /// Constructs a new `TimeTravelReplayer` after verifying the trace's full
    /// cryptographic and logical-clock chain integrity.
    pub fn new(trace: GftRec01Trace) -> Result<Self, ReplayError> {
        trace.verify_chain_integrity()?;

        let mut snapshots = Vec::with_capacity(trace.frames.len() + 1);
        let initial_snapshot = ReplayStateSnapshot::initial(trace.seed);
        let mut state = initial_snapshot.clone();
        snapshots.push(state.clone());

        for frame in &trace.frames {
            state = state.apply_frame(trace.seed, frame);
            snapshots.push(state.clone());
        }

        Ok(Self {
            trace,
            initial_snapshot,
            snapshots,
            cursor: 0,
        })
    }

    /// Advances replay by one frame and returns the newly applied frame, or
    /// `None` if already at the end of the trace.
    pub fn step_forward(&mut self) -> Option<&RecordedPortFrame> {
        let frame = self.trace.frames.get(self.cursor)?;
        self.cursor += 1;
        Some(frame)
    }

    /// Rewinds replay by one frame, restoring the exact bit-identical state
    /// prior to that frame, and returns the rewound frame (or `None` at `cursor == 0`).
    pub fn step_backward(&mut self) -> Option<&RecordedPortFrame> {
        let prev = self.cursor.checked_sub(1)?;
        let frame = self.trace.frames.get(prev)?;
        self.cursor = prev;
        Some(frame)
    }

    /// Seeks directly (forward or backward) so that frame `seq` is the most
    /// recently applied frame (`current_state().current_seq == Some(seq)`).
    pub fn seek(&mut self, seq: u64) -> Result<&ReplayStateSnapshot, ReplayError> {
        let total = self.trace.frames.len();
        let target_idx = match usize::try_from(seq) {
            Ok(idx) if idx < total => idx,
            _ => {
                return Err(ReplayError::SequenceOutOfBounds {
                    requested: seq,
                    total_frames: total,
                });
            }
        };
        let target_cursor = target_idx + 1;
        let snap = self
            .snapshots
            .get(target_cursor)
            .ok_or(ReplayError::SequenceOutOfBounds {
                requested: seq,
                total_frames: total,
            })?;
        self.cursor = target_cursor;
        Ok(snap)
    }

    /// Resets replay cursor back to the initial pre-frame state (`cursor == 0`).
    pub fn reset(&mut self) {
        self.cursor = 0;
    }

    /// Steps forward deterministically until the next distributed fault frame
    /// (`Timeout`, `Disconnect`, `OutOfOrder`, `HostPanic`, or `CorruptPayload`)
    /// is encountered, pausing at that frame and returning its `ReplayedFault`.
    /// Returns `None` if the end of the trace is reached without hitting a fault.
    pub fn run_until_fault(&mut self) -> Option<ReplayedFault> {
        while let Some(frame) = self.trace.frames.get(self.cursor) {
            self.cursor += 1;
            if let Some(fault_kind) = frame.outcome.fault_kind() {
                return Some(ReplayedFault {
                    seq: frame.seq,
                    logical_clock: frame.logical_clock,
                    port: frame.port,
                    operation: frame.operation.clone(),
                    correlation_id: frame.correlation_id.clone(),
                    fault_kind,
                });
            }
        }
        None
    }

    /// Returns the deterministic state snapshot at the current cursor.
    pub fn current_state(&self) -> &ReplayStateSnapshot {
        self.snapshots
            .get(self.cursor)
            .unwrap_or(&self.initial_snapshot)
    }

    /// Returns the current cursor (`0..=total_frames()`).
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Returns total number of recorded frames in the trace.
    pub fn total_frames(&self) -> usize {
        self.trace.frames.len()
    }

    /// Returns a read-only reference to the verified trace.
    pub fn trace(&self) -> &GftRec01Trace {
        &self.trace
    }

    /// Recomputes state strictly from scratch up to `target_cursor` (clamped to
    /// `total_frames()`) for independent bit-exact equivalence verification.
    pub fn recompute_state_from_scratch(&self, target_cursor: usize) -> ReplayStateSnapshot {
        let limit = target_cursor.min(self.trace.frames.len());
        let mut state = ReplayStateSnapshot::initial(self.trace.seed);
        for frame in self.trace.frames.iter().take(limit) {
            state = state.apply_frame(self.trace.seed, frame);
        }
        state
    }
}
