// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Red-Team Integration Tests: RT-53 .. RT-56 (SecretArena, SIGTERM, DetMap, DST, 58 std.*).

use gift_runtime::det_collections::{DetMap, DetRng};
use gift_runtime::dst_runtime::SimRuntime;
use gift_runtime::secret_arena::{SecretArena, SecretArenaError};
use gift_runtime::signal_coord::{CoordinatorPhase, ShutdownSignal, SignalCoordinator};
use gift_runtime::std_registry::{CapFlag, CapabilityGate, STD_MODULES, StdZone};

#[test]
fn rt_53_secret_arena_quiesce_barrier_blocks_race_zero_during_sigterm() {
    let arena = SecretArena::new(4, 32);
    let slot = arena.alloc_secret(b"ed25519-private-seed-0000").unwrap();
    let mut coord = SignalCoordinator::new();
    coord.register_frame().unwrap();

    // Active CT reader holds guard -> SIGTERM coordinator MUST NOT race-zero
    let guard = arena.enter_ct_read(slot).unwrap();
    assert_eq!(
        coord.handle_shutdown(ShutdownSignal::SigTerm, &arena),
        Err(SecretArenaError::ActiveCtReaders(1))
    );
    drop(guard);

    // Once CT reader exits, shutdown completes and wipes every secret byte
    let report = coord
        .handle_shutdown(ShutdownSignal::SigTerm, &arena)
        .unwrap();
    assert_eq!(coord.phase(), CoordinatorPhase::Halted);
    assert_eq!(report.zeroed_secret_bytes, 128);
    assert!(arena.all_bytes_zero());
}

#[test]
fn rt_54_det_collections_and_prng_eliminate_gap_p0_2_nondeterminism() {
    let mut a = DetMap::new();
    let mut b = DetMap::new();
    for (k, v) in [(30, "c"), (10, "a"), (20, "b")] {
        a.insert(k, v);
    }
    for (k, v) in [(20, "b"), (30, "c"), (10, "a")] {
        b.insert(k, v);
    }
    let ka: Vec<_> = a.iter().map(|(&k, &v)| (k, v)).collect();
    let kb: Vec<_> = b.iter().map(|(&k, &v)| (k, v)).collect();
    assert_eq!(ka, kb);

    let mut r1 = DetRng::from_seed(0xDEAD_BEEF);
    let mut r2 = DetRng::from_seed(0xDEAD_BEEF);
    for _ in 0..64 {
        assert_eq!(r1.next_u64(), r2.next_u64());
    }
}

#[test]
fn rt_55_gftrec01_flight_recorder_replay_detects_divergence() {
    let build = |seed| {
        let mut sim = SimRuntime::new(seed);
        for i in 0..16u32 {
            sim.schedule((i as u64 + 1) * 10, "worker", i);
        }
        sim.drain_all();
        sim
    };
    let s1 = build(777);
    let s2 = build(777);
    let trace = s1.export_gftrec01();
    assert!(s2.verify_replay_parity(&trace).is_ok());

    let mut tampered = trace.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xFF;
    assert!(s2.verify_replay_parity(&tampered).is_err());
}

#[test]
fn rt_56_58_std_modules_and_fail_closed_capability_gate() {
    assert_eq!(STD_MODULES.len(), 63);
    let gate = CapabilityGate::deny_all();
    for spec in &STD_MODULES {
        if spec.zone == StdZone::ZoneA {
            assert!(gate.check_module_access(spec.name).is_ok());
        } else if spec.required_cap != CapFlag::None {
            assert!(gate.check_module_access(spec.name).is_err());
        }
    }
}
