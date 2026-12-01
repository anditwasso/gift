//! Tier-2 Deterministic Simulation Testing (`SimRuntime`) & `GFTREC01` flight recorder replay.

use std::collections::BTreeMap;

use crate::det_collections::DetRng;

pub const GFTREC01_MAGIC: [u8; 8] = *b"GFTREC01";

/// Deterministic virtual-time retry delay applied on `SimFault::DiskTimeout`.
pub const DISK_TIMEOUT_RETRY_NS: u64 = 1_000;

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

    pub fn virtual_now_ns(&self) -> u64 {
        self.virtual_now_ns
    }

    pub fn actor_state(&self, actor: &str) -> u64 {
        self.actor_state.get(actor).copied().unwrap_or(0)
    }

    pub fn trace(&self) -> &[TraceRecord] {
        &self.trace
    }

    pub fn schedule(&mut self, delay_ns: u64, actor: impl Into<String>, payload_tag: u32) -> u64 {
        let fault = match self.rng.next_range(100) {
            0..=4 => SimFault::NetworkDrop,
            5..=7 => SimFault::DiskTimeout,
            8 => SimFault::NodeRestart,
            _ => SimFault::None,
        };
        self.schedule_with_fault(delay_ns, actor, payload_tag, fault)
    }

    /// Schedule an event with an explicit [`SimFault`] at `virtual_now_ns + delay_ns`.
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

    /// Pop and execute the next scheduled event in deterministic `(timestamp, seq)` order,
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
                    self.virtual_now_ns.saturating_add(delta as u64)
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

    pub fn drain_all(&mut self) -> usize {
        std::iter::from_fn(|| self.step()).count()
    }

    /// Export flight-recorder trace in canonical `GFTREC01` wire format.
    pub fn export_gftrec01(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(20 + self.trace.len() * 48);
        out.extend_from_slice(&GFTREC01_MAGIC);
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&(self.trace.len() as u32).to_le_bytes());
        for rec in &self.trace {
            let (fault_tag, fault_arg) = fault_wire(rec.fault);
            out.extend_from_slice(&rec.seq.to_le_bytes());
            out.extend_from_slice(&rec.virtual_time_ns.to_le_bytes());
            out.extend_from_slice(&(rec.actor.len() as u32).to_le_bytes());
            out.extend_from_slice(rec.actor.as_bytes());
            out.extend_from_slice(&rec.payload_tag.to_le_bytes());
            out.push(fault_tag);
            out.extend_from_slice(&fault_arg.to_le_bytes());
            out.push(u8::from(rec.dropped));
            out.extend_from_slice(&rec.state_digest.to_le_bytes());
        }
        out
    }

    /// Verify that a recorded `GFTREC01` byte stream matches this runtime's trace bit-for-bit.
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
mod tests {
    use super::*;

    #[test]
    fn identical_seed_produces_bit_exact_gftrec01_trace() {
        let run = |seed| {
            let mut sim = SimRuntime::new(seed);
            for (d, actor, tag) in [(100, "ledger", 1), (50, "outbox", 2), (250, "cron", 3)] {
                sim.schedule(d, actor, tag);
            }
            assert!(sim.drain_all() >= 3);
            sim
        };
        let (s1, s2, s3) = (run(2026), run(2026), run(2027));
        let bytes = s1.export_gftrec01();
        assert!(s2.verify_replay_parity(&bytes).is_ok());
        assert!(s3.verify_replay_parity(&bytes).is_err());
    }

    #[test]
    fn step_honors_network_drop_disk_timeout_and_node_restart_faults() {
        let mut sim = SimRuntime::new(42);
        sim.schedule_with_fault(10, "ledger", 7, SimFault::None);
        sim.schedule_with_fault(20, "ledger", 8, SimFault::NetworkDrop);
        sim.schedule_with_fault(30, "ledger", 9, SimFault::DiskTimeout);
        sim.schedule_with_fault(40, "ledger", 10, SimFault::NodeRestart);

        // 1. Normal event advances actor state.
        let e0 = sim.step().unwrap();
        assert_eq!(e0.fault, SimFault::None);
        let state_after_first = sim.actor_state("ledger");
        assert_ne!(state_after_first, 0);

        // 2. NetworkDrop leaves actor state unchanged and records dropped=true.
        let e1 = sim.step().unwrap();
        assert_eq!(e1.fault, SimFault::NetworkDrop);
        assert_eq!(sim.actor_state("ledger"), state_after_first);
        assert!(sim.trace()[1].dropped);
        assert_eq!(sim.trace()[1].fault, SimFault::NetworkDrop);
        assert_eq!(sim.trace()[1].actor, "ledger");

        // 3. DiskTimeout reschedules event at t=30+DISK_TIMEOUT_RETRY_NS without advancing state yet.
        let e2 = sim.step().unwrap();
        assert_eq!(e2.fault, SimFault::DiskTimeout);
        assert_eq!(sim.actor_state("ledger"), state_after_first);

        // 4. NodeRestart at t=40 resets actor state to 0.
        let e3 = sim.step().unwrap();
        assert_eq!(e3.fault, SimFault::NodeRestart);
        assert_eq!(sim.actor_state("ledger"), 0);

        // 5. Rescheduled DiskTimeout retry executes at t=1030 with SimFault::None and advances state.
        let e4 = sim.step().unwrap();
        assert_eq!(e4.fault, SimFault::None);
        assert_eq!(e4.virtual_time_ns, 30 + DISK_TIMEOUT_RETRY_NS);
        assert_ne!(sim.actor_state("ledger"), 0);
        assert!(sim.step().is_none());
    }

    #[test]
    fn actor_and_fault_affect_state_digest_and_trace() {
        let mut a = SimRuntime::new(99);
        let mut b = SimRuntime::new(99);
        a.schedule_with_fault(10, "actor_a", 1, SimFault::None);
        b.schedule_with_fault(10, "actor_b", 1, SimFault::None);
        a.drain_all();
        b.drain_all();
        assert_ne!(a.trace()[0].state_digest, b.trace()[0].state_digest);
        assert!(b.verify_replay_parity(&a.export_gftrec01()).is_err());
    }
}
