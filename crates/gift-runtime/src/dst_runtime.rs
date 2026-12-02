// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Tier-2 Deterministic Simulation Testing (`SimRuntime`) & `GFTREC01` flight recorder replay.

use std::collections::BTreeMap;

use crate::det_collections::DetRng;

/// Canonical 8-byte `GFTREC01` flight-recorder wire magic header.
pub const GFTREC01_MAGIC: [u8; 8] = *b"GFTREC01";

/// Deterministic virtual-time retry delay applied on `SimFault::DiskTimeout`.
pub const DISK_TIMEOUT_RETRY_NS: u64 = 1_000;

/// Deterministic fault class injected into a scheduled simulation event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimFault {
    None,
    NetworkDrop,
    DiskTimeout,
    ClockSkewNs(i64),
    NodeRestart,
}

/// Queued virtual-time event dispatched by [`SimRuntime`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimEvent {
    pub seq: u64,
    pub virtual_time_ns: u64,
    pub actor: String,
    pub payload_tag: u32,
    pub fault: SimFault,
}

/// Executed event record committed to the `GFTREC01` flight recorder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRecord {
    pub seq: u64,
    pub virtual_time_ns: u64,
    pub actor: String,
    pub payload_tag: u32,
    pub fault: SimFault,
    pub dropped: bool,
    pub state_digest: u64,
}

/// Deterministic virtual-time simulation engine with `GFTREC01` flight-recorder export & replay.
pub struct SimRuntime {
    seed: u64,
    rng: DetRng,
    virtual_now_ns: u64,
    next_seq: u64,
    queue: BTreeMap<(u64, u64), SimEvent>,
    actor_state: BTreeMap<String, u64>,
    trace: Vec<TraceRecord>,
    state_acc: u64,
}

fn fault_wire(fault: SimFault) -> (u8, i64) {
    match fault {
        SimFault::None => (0, 0),
        SimFault::NetworkDrop => (1, 0),
        SimFault::DiskTimeout => (2, 0),
        SimFault::ClockSkewNs(delta) => (3, delta),
        SimFault::NodeRestart => (4, 0),
    }
}

fn fold_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc = (acc ^ u64::from(b)).wrapping_mul(0x1000_0000_01B3);
    }
    acc
}

impl SimRuntime {
    /// Creates a new deterministic simulation runtime seeded with `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            rng: DetRng::from_seed(seed),
            virtual_now_ns: 0,
            next_seq: 0,
            queue: BTreeMap::new(),
            actor_state: BTreeMap::new(),
            trace: Vec::new(),
            state_acc: seed ^ 0xCBF2_9CE4_8422_2325,
        }
    }

    /// Returns the current virtual simulation timestamp in nanoseconds.
    pub fn virtual_now_ns(&self) -> u64 {
        self.virtual_now_ns
    }

    /// Returns the deterministic state accumulator for `actor` (defaulting to `0`).
    pub fn actor_state(&self, actor: &str) -> u64 {
        self.actor_state.get(actor).copied().unwrap_or(0)
    }

    /// Returns the ordered slice of recorded [`TraceRecord`] entries.
    pub fn trace(&self) -> &[TraceRecord] {
        &self.trace
    }

    /// Schedules an event for `actor` at `virtual_now_ns + delay_ns` with RNG-sampled fault injection.
    pub fn schedule(&mut self, delay_ns: u64, actor: impl Into<String>, payload_tag: u32) -> u64 {
        let fault = match self.rng.next_range(100) {
            0..=4 => SimFault::NetworkDrop,
            5..=7 => SimFault::DiskTimeout,
            8 => SimFault::NodeRestart,
            9.. => SimFault::None,
        };
        self.schedule_with_fault(delay_ns, actor, payload_tag, fault)
    }

    /// Schedules an event with an explicit [`SimFault`] at `virtual_now_ns + delay_ns`.
    pub fn schedule_with_fault(
        &mut self,
        delay_ns: u64,
        actor: impl Into<String>,
        payload_tag: u32,
        fault: SimFault,
    ) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        let ts = self.virtual_now_ns.saturating_add(delay_ns);
        self.queue.insert(
            (ts, seq),
            SimEvent {
                seq,
                virtual_time_ns: ts,
                actor: actor.into(),
                payload_tag,
                fault,
            },
        );
        seq
    }

    /// Pops and executes the next scheduled event in deterministic `(timestamp, seq)` order,
    /// honoring `ev.fault` (`NetworkDrop`, `DiskTimeout`, `ClockSkewNs`, `NodeRestart`).
    pub fn step(&mut self) -> Option<SimEvent> {
        let (_, ev) = self.queue.pop_first()?;
        self.virtual_now_ns = ev.virtual_time_ns;

        let mut dropped = false;
        match ev.fault {
            SimFault::None => {
                let st = self.actor_state.entry(ev.actor.clone()).or_insert(0);
                *st = st
                    .wrapping_mul(0x1000_0000_01B3)
                    .wrapping_add(u64::from(ev.payload_tag).wrapping_add(1));
            }
            SimFault::ClockSkewNs(delta) => {
                self.virtual_now_ns = if delta >= 0 {
                    self.virtual_now_ns.saturating_add(delta.unsigned_abs())
                } else {
                    self.virtual_now_ns.saturating_sub(delta.unsigned_abs())
                };
                let st = self.actor_state.entry(ev.actor.clone()).or_insert(0);
                *st = st
                    .wrapping_mul(0x1000_0000_01B3)
                    .wrapping_add(u64::from(ev.payload_tag).wrapping_add(1));
            }
            SimFault::NetworkDrop => {
                dropped = true;
            }
            SimFault::DiskTimeout => {
                let retry_seq = self.next_seq;
                self.next_seq += 1;
                let retry_ts = self.virtual_now_ns.saturating_add(DISK_TIMEOUT_RETRY_NS);
                self.queue.insert(
                    (retry_ts, retry_seq),
                    SimEvent {
                        seq: retry_seq,
                        virtual_time_ns: retry_ts,
                        actor: ev.actor.clone(),
                        payload_tag: ev.payload_tag,
                        fault: SimFault::None,
                    },
                );
            }
            SimFault::NodeRestart => {
                self.actor_state.insert(ev.actor.clone(), 0);
            }
        }

        let (fault_tag, fault_arg) = fault_wire(ev.fault);
        let cur_actor_state = self.actor_state(&ev.actor);
        let mut acc = self
            .state_acc
            .wrapping_mul(0x1000_0000_01B3)
            .wrapping_add(self.virtual_now_ns ^ u64::from(ev.payload_tag) ^ ev.seq);
        acc = fold_bytes(acc, ev.actor.as_bytes());
        acc = (acc
            ^ u64::from(fault_tag)
            ^ (fault_arg as u64)
            ^ u64::from(dropped)
            ^ cur_actor_state)
            .wrapping_mul(0x1000_0000_01B3);
        self.state_acc = acc;

        self.trace.push(TraceRecord {
            seq: ev.seq,
            virtual_time_ns: self.virtual_now_ns,
            actor: ev.actor.clone(),
            payload_tag: ev.payload_tag,
            fault: ev.fault,
            dropped,
            state_digest: self.state_acc,
        });
        Some(ev)
    }

    /// Steps all queued events to completion and returns the number of executed steps.
    pub fn drain_all(&mut self) -> usize {
        std::iter::from_fn(|| self.step()).count()
    }

    /// Exports the flight-recorder trace in canonical `GFTREC01` wire format,
    /// failing closed if the trace or any actor name exceeds `u32::MAX` bytes.
    ///
    /// # Errors
    ///
    /// Returns an error if `self.trace.len()` or any `rec.actor.len()` exceeds `u32::MAX`.
    pub fn try_export_gftrec01(&self) -> Result<Vec<u8>, &'static str> {
        let trace_len = u32::try_from(self.trace.len())
            .map_err(|_| "GFTREC01 trace length exceeds u32::MAX")?;
        let mut out = Vec::with_capacity(20 + self.trace.len().saturating_mul(48));
        out.extend_from_slice(&GFTREC01_MAGIC);
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&trace_len.to_le_bytes());
        for rec in &self.trace {
            let actor_len = u32::try_from(rec.actor.len())
                .map_err(|_| "GFTREC01 actor name length exceeds u32::MAX")?;
            let (fault_tag, fault_arg) = fault_wire(rec.fault);
            out.extend_from_slice(&rec.seq.to_le_bytes());
            out.extend_from_slice(&rec.virtual_time_ns.to_le_bytes());
            out.extend_from_slice(&actor_len.to_le_bytes());
            out.extend_from_slice(rec.actor.as_bytes());
            out.extend_from_slice(&rec.payload_tag.to_le_bytes());
            out.push(fault_tag);
            out.extend_from_slice(&fault_arg.to_le_bytes());
            out.push(u8::from(rec.dropped));
            out.extend_from_slice(&rec.state_digest.to_le_bytes());
        }
        Ok(out)
    }

    /// Exports the flight-recorder trace in canonical `GFTREC01` wire format
    /// (saturating lengths at `u32::MAX`; prefer [`Self::try_export_gftrec01`] for fallible export).
    #[must_use]
    pub fn export_gftrec01(&self) -> Vec<u8> {
        if let Ok(buf) = self.try_export_gftrec01() {
            return buf;
        }
        let trace_len = u32::try_from(self.trace.len()).unwrap_or(u32::MAX);
        let mut out = Vec::with_capacity(20 + self.trace.len().saturating_mul(48));
        out.extend_from_slice(&GFTREC01_MAGIC);
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&trace_len.to_le_bytes());
        for rec in &self.trace {
            let actor_len = u32::try_from(rec.actor.len()).unwrap_or(u32::MAX);
            let (fault_tag, fault_arg) = fault_wire(rec.fault);
            out.extend_from_slice(&rec.seq.to_le_bytes());
            out.extend_from_slice(&rec.virtual_time_ns.to_le_bytes());
            out.extend_from_slice(&actor_len.to_le_bytes());
            out.extend_from_slice(rec.actor.as_bytes());
            out.extend_from_slice(&rec.payload_tag.to_le_bytes());
            out.push(fault_tag);
            out.extend_from_slice(&fault_arg.to_le_bytes());
            out.push(u8::from(rec.dropped));
            out.extend_from_slice(&rec.state_digest.to_le_bytes());
        }
        out
    }

    /// Exports each recorded [`TraceRecord`] as a `(seq, virtual_time_ns, canonical_payload)`
    /// frame tuple for ingestion by `gift_ops_core::flight_recorder::FlightRecorderBuilder`.
    #[must_use]
    pub fn export_gftrec01_frames(&self) -> Vec<(u64, u64, Vec<u8>)> {
        let mut frames = Vec::with_capacity(self.trace.len());
        for rec in &self.trace {
            let actor_len = u32::try_from(rec.actor.len()).unwrap_or(u32::MAX);
            let (fault_tag, fault_arg) = fault_wire(rec.fault);
            let mut payload = Vec::with_capacity(26 + rec.actor.len());
            payload.extend_from_slice(&actor_len.to_le_bytes());
            payload.extend_from_slice(rec.actor.as_bytes());
            payload.extend_from_slice(&rec.payload_tag.to_le_bytes());
            payload.push(fault_tag);
            payload.extend_from_slice(&fault_arg.to_le_bytes());
            payload.push(u8::from(rec.dropped));
            payload.extend_from_slice(&rec.state_digest.to_le_bytes());
            frames.push((rec.seq, rec.virtual_time_ns, payload));
        }
        frames
    }

    /// Verifies that a recorded `GFTREC01` byte stream matches this runtime's trace bit-for-bit.
    ///
    /// # Errors
    /// Returns an error if `recorded_gftrec01` has a malformed `GFTREC01` header or
    /// diverges from [`Self::export_gftrec01`].
    pub fn verify_replay_parity(&self, recorded_gftrec01: &[u8]) -> Result<(), &'static str> {
        if recorded_gftrec01.len() < 20 || recorded_gftrec01[..8] != GFTREC01_MAGIC {
            return Err("invalid GFTREC01 header");
        }
        (self.export_gftrec01() == recorded_gftrec01)
            .then_some(())
            .ok_or("GFTREC01 replay divergence detected")
    }
}

#[cfg(test)]
#[path = "dst_runtime_tests.rs"]
mod tests;
