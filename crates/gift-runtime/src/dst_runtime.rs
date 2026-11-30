//! Tier-2 Deterministic Simulation Testing (`SimRuntime`) & `GFTREC01` flight recorder replay.

use std::collections::BTreeMap;

use crate::det_collections::DetRng;

pub const GFTREC01_MAGIC: [u8; 8] = *b"GFTREC01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimFault {
    None,
    NetworkDrop,
    DiskTimeout,
    ClockSkewNs(i64),
    NodeRestart,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimEvent {
    pub seq: u64,
    pub virtual_time_ns: u64,
    pub actor: String,
    pub payload_tag: u32,
    pub fault: SimFault,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRecord {
    pub seq: u64,
    pub virtual_time_ns: u64,
    pub payload_tag: u32,
    pub state_digest: u64,
}

/// Deterministic virtual-time simulation engine with `GFTREC01` flight-recorder export & replay.
pub struct SimRuntime {
    seed: u64,
    rng: DetRng,
    virtual_now_ns: u64,
    next_seq: u64,
    queue: BTreeMap<(u64, u64), SimEvent>,
    trace: Vec<TraceRecord>,
    state_acc: u64,
}

impl SimRuntime {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            rng: DetRng::from_seed(seed),
            virtual_now_ns: 0,
            next_seq: 0,
            queue: BTreeMap::new(),
            trace: Vec::new(),
            state_acc: seed ^ 0xCBF2_9CE4_8422_2325,
        }
    }

    pub fn virtual_now_ns(&self) -> u64 {
        self.virtual_now_ns
    }

    pub fn schedule(&mut self, delay_ns: u64, actor: impl Into<String>, payload_tag: u32) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        let ts = self.virtual_now_ns.saturating_add(delay_ns);
        let fault_roll = self.rng.next_range(100);
        let fault = match fault_roll {
            0..=4 => SimFault::NetworkDrop,
            5..=7 => SimFault::DiskTimeout,
            8 => SimFault::NodeRestart,
            _ => SimFault::None,
        };
        let ev = SimEvent {
            seq,
            virtual_time_ns: ts,
            actor: actor.into(),
            payload_tag,
            fault,
        };
        self.queue.insert((ts, seq), ev);
        seq
    }

    /// Pop and execute the next scheduled event in deterministic `(timestamp, seq)` order.
    pub fn step(&mut self) -> Option<SimEvent> {
        let first_key = *self.queue.keys().next()?;
        let ev = self.queue.remove(&first_key)?;
        self.virtual_now_ns = ev.virtual_time_ns;
        self.state_acc = self
            .state_acc
            .wrapping_mul(0x1000_0000_01B3)
            .wrapping_add(ev.virtual_time_ns ^ (ev.payload_tag as u64) ^ ev.seq);
        self.trace.push(TraceRecord {
            seq: ev.seq,
            virtual_time_ns: ev.virtual_time_ns,
            payload_tag: ev.payload_tag,
            state_digest: self.state_acc,
        });
        Some(ev)
    }

    pub fn drain_all(&mut self) -> usize {
        let mut count = 0;
        while self.step().is_some() {
            count += 1;
        }
        count
    }

    /// Export flight-recorder trace in canonical `GFTREC01` wire format.
    pub fn export_gftrec01(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(20 + self.trace.len() * 28);
        out.extend_from_slice(&GFTREC01_MAGIC);
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&(self.trace.len() as u32).to_le_bytes());
        for rec in &self.trace {
            out.extend_from_slice(&rec.seq.to_le_bytes());
            out.extend_from_slice(&rec.virtual_time_ns.to_le_bytes());
            out.extend_from_slice(&rec.payload_tag.to_le_bytes());
            out.extend_from_slice(&rec.state_digest.to_le_bytes());
        }
        out
    }

    /// Verify that a recorded `GFTREC01` byte stream matches this runtime's trace bit-for-bit.
    pub fn verify_replay_parity(&self, recorded_gftrec01: &[u8]) -> Result<(), &'static str> {
        if recorded_gftrec01.len() < 20 || recorded_gftrec01[..8] != GFTREC01_MAGIC {
            return Err("invalid GFTREC01 header");
        }
        let current = self.export_gftrec01();
        if current == recorded_gftrec01 {
            Ok(())
        } else {
            Err("GFTREC01 replay divergence detected")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_seed_produces_bit_exact_gftrec01_trace() {
        let run = |seed| {
            let mut sim = SimRuntime::new(seed);
            sim.schedule(100, "ledger", 1);
            sim.schedule(50, "outbox", 2);
            sim.schedule(250, "cron", 3);
            assert_eq!(sim.drain_all(), 3);
            sim
        };
        let s1 = run(2026);
        let s2 = run(2026);
        let bytes = s1.export_gftrec01();
        assert!(s2.verify_replay_parity(&bytes).is_ok());
        let s3 = run(2027);
        assert!(s3.verify_replay_parity(&bytes).is_err());
    }
}
