//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! `GftRec01Recorder` — redacting Zone C flight recorder.

use super::trace::{compute_frame_digests, compute_genesis_digests, FrameDigestInput};
use super::types::{
    GftRec01Trace, PortDirection, PortOutcome, RecordedPortFrame, RedactionPolicy,
};
use super::{GFTREC01_MAGIC, GFTREC01_VERSION};
use crate::zone_c_host_adapters::HostPortKind;
use std::collections::BTreeMap;

// ============================================================================
// 4. GftRec01Recorder — Redacting Zone C Flight Recorder
// ============================================================================

/// Input parameters for [`GftRec01Recorder::record_port_event`].
#[derive(Debug, Clone)]
pub struct PortEventInput<'a> {
    pub logical_clock: u64,
    pub prio: u8,
    pub node: u16,
    pub port: HostPortKind,
    pub operation: String,
    pub direction: PortDirection,
    pub correlation_id: String,
    pub payload: &'a BTreeMap<String, String>,
    pub outcome: PortOutcome,
}

/// Production Zone C flight recorder that captures inbound/outbound port events,
/// enforces monotonic logical clocks, scrubs secrets to `"[REDACTED]"`, and
/// maintains a live chained SHA-256 + FNV-1a integrity digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GftRec01Recorder {
    trace: GftRec01Trace,
    last_logical_clock: u64,
    total_redactions: u64,
}

impl GftRec01Recorder {
    /// Creates a new recorder with the default `RedactionPolicy`
    /// (`secret`, `token`, `password`, `authorization` -> `"[REDACTED]"`).
    pub fn new(seed: u64) -> Self {
        Self::with_policy(seed, RedactionPolicy::default())
    }

    /// Creates a new recorder with a custom `RedactionPolicy`.
    pub fn with_policy(seed: u64, redaction_policy: RedactionPolicy) -> Self {
        let (chain_sha256, chain_fnv1a) =
            compute_genesis_digests(GFTREC01_MAGIC, GFTREC01_VERSION, seed, &redaction_policy);
        Self {
            trace: GftRec01Trace {
                magic: GFTREC01_MAGIC.to_string(),
                version: GFTREC01_VERSION,
                seed,
                redaction_policy,
                frames: Vec::new(),
                chain_sha256,
                chain_fnv1a,
            },
            last_logical_clock: 0,
            total_redactions: 0,
        }
    }

    /// Records a Zone C inbound port event (e.g., HTTP response, DB row/error,
    /// event bus delivery, or transport fault).
    pub fn record_inbound(
        &mut self,
        logical_clock: u64,
        port: HostPortKind,
        operation: impl Into<String>,
        correlation_id: impl Into<String>,
        payload: &BTreeMap<String, String>,
        outcome: PortOutcome,
    ) -> &RecordedPortFrame {
        self.record_port_event(PortEventInput {
            logical_clock,
            prio: 0,
            node: 0,
            port,
            operation: operation.into(),
            direction: PortDirection::Inbound,
            correlation_id: correlation_id.into(),
            payload,
            outcome,
        })
    }

    /// Records a Zone C outbound port event (e.g., HTTP request, DB query,
    /// event publish).
    pub fn record_outbound(
        &mut self,
        logical_clock: u64,
        port: HostPortKind,
        operation: impl Into<String>,
        correlation_id: impl Into<String>,
        payload: &BTreeMap<String, String>,
        outcome: PortOutcome,
    ) -> &RecordedPortFrame {
        self.record_port_event(PortEventInput {
            logical_clock,
            prio: 0,
            node: 0,
            port,
            operation: operation.into(),
            direction: PortDirection::Outbound,
            correlation_id: correlation_id.into(),
            payload,
            outcome,
        })
    }

    /// Records a Zone C port event, clamping `logical_clock` so frames remain
    /// monotonically non-decreasing, scrubbing all sensitive payload keys and
    /// inline credential fragments, and extending the chained SHA-256/FNV-1a digest.
    pub fn record_port_event(&mut self, input: PortEventInput<'_>) -> &RecordedPortFrame {
        let monotonic_clock = if input.logical_clock < self.last_logical_clock {
            self.last_logical_clock
        } else {
            input.logical_clock
        };
        self.last_logical_clock = monotonic_clock;

        let seq = self.trace.frames.len() as u64;
        let (scrubbed_payload, payload_hits) =
            self.trace.redaction_policy.scrub_payload(input.payload);
        let (scrubbed_outcome, outcome_hits) =
            self.trace.redaction_policy.scrub_outcome(input.outcome);
        let redacted_field_count = payload_hits.saturating_add(outcome_hits);
        self.total_redactions = self.total_redactions.saturating_add(redacted_field_count);

        let prev_chain_sha256 = self.trace.chain_sha256.clone();
        let prev_fnv1a = self.trace.chain_fnv1a;

        let (frame_sha256, frame_fnv1a) = compute_frame_digests(&FrameDigestInput {
            prev_sha256: &prev_chain_sha256,
            prev_fnv1a,
            seq,
            logical_clock: monotonic_clock,
            prio: input.prio,
            node: input.node,
            port: input.port,
            operation: &input.operation,
            direction: input.direction,
            correlation_id: &input.correlation_id,
            payload: &scrubbed_payload,
            outcome: &scrubbed_outcome,
            redacted_field_count,
        });

        let frame = RecordedPortFrame {
            seq,
            logical_clock: monotonic_clock,
            prio: input.prio,
            node: input.node,
            port: input.port,
            operation: input.operation,
            direction: input.direction,
            correlation_id: input.correlation_id,
            payload: scrubbed_payload,
            outcome: scrubbed_outcome,
            redacted_field_count,
            prev_chain_sha256,
            frame_sha256: frame_sha256.clone(),
            frame_fnv1a,
        };

        static EMPTY_FRAME: RecordedPortFrame = RecordedPortFrame {
            seq: 0,
            logical_clock: 0,
            prio: 0,
            node: 0,
            port: HostPortKind::Http,
            operation: String::new(),
            direction: PortDirection::Inbound,
            correlation_id: String::new(),
            payload: BTreeMap::new(),
            outcome: PortOutcome::Ok,
            redacted_field_count: 0,
            prev_chain_sha256: String::new(),
            frame_sha256: String::new(),
            frame_fnv1a: 0,
        };
        self.trace.chain_sha256 = frame_sha256;
        self.trace.chain_fnv1a = frame_fnv1a;
        self.trace.frames.push(frame);
        self.trace.frames.last().unwrap_or(&EMPTY_FRAME)
    }

    /// Returns a read-only reference to the accumulated `GftRec01Trace`.
    pub fn trace(&self) -> &GftRec01Trace {
        &self.trace
    }

    /// Consumes the recorder and returns the finalized `GftRec01Trace`.
    pub fn into_trace(self) -> GftRec01Trace {
        self.trace
    }

    /// Total number of sensitive keys/fragments redacted across all frames.
    pub fn total_redactions(&self) -> u64 {
        self.total_redactions
    }

    /// Produces deterministic, secret-free audit log lines for all recorded frames.
    pub fn format_audit_log(&self) -> Vec<String> {
        self.trace
            .frames
            .iter()
            .map(|frame| {
                let mut kv_parts = Vec::with_capacity(frame.payload.len());
                for (k, v) in &frame.payload {
                    kv_parts.push(format!("{k}={v}"));
                }
                let payload_summary = kv_parts.join(",");
                format!(
                    "seq={} tick={} dir={} port={} op={} corr={} outcome={:?} redacted={} payload={{{}}}",
                    frame.seq,
                    frame.logical_clock,
                    frame.direction,
                    frame.port,
                    frame.operation,
                    frame.correlation_id,
                    frame.outcome,
                    frame.redacted_field_count,
                    payload_summary
                )
            })
            .collect()
    }
}
