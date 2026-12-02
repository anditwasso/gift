// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `dst_runtime`.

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
