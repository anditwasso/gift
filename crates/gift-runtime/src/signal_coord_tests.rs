// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `signal_coord`.

use super::*;

#[test]
fn sigterm_coordinator_drains_quiesces_and_zeroizes_in_order() {
    let arena = SecretArena::new(2, 64);
    let _slot = arena.alloc_secret(b"session-key").unwrap();
    let mut coord = SignalCoordinator::new();
    coord.register_frame().unwrap();
    coord.register_frame().unwrap();
    coord.complete_frame();
    let report = coord
        .handle_shutdown(ShutdownSignal::SigTerm, &arena)
        .unwrap();
    assert_eq!(
        (
            report.drained_frames,
            report.zeroed_secret_bytes,
            coord.phase()
        ),
        (1, 128, CoordinatorPhase::Halted)
    );
    assert_eq!(
        report.phase_trace,
        vec![
            CoordinatorPhase::Running,
            CoordinatorPhase::DrainingFrames,
            CoordinatorPhase::QuiescingCt,
            CoordinatorPhase::ZeroizingSecrets,
            CoordinatorPhase::Halted,
        ]
    );
    assert!(arena.all_bytes_zero());
    assert!(coord.register_frame().is_err());

    // Subsequent shutdown calls are idempotent and never regress phase.
    let idempotent = coord
        .handle_shutdown(ShutdownSignal::SigTerm, &arena)
        .unwrap();
    assert_eq!(idempotent.drained_frames, 0);
    assert_eq!(idempotent.zeroed_secret_bytes, 0);
    assert_eq!(idempotent.phase_trace, vec![CoordinatorPhase::Halted]);
    assert_eq!(coord.phase(), CoordinatorPhase::Halted);
}

#[test]
fn shutdown_resumes_monotonically_after_ct_reader_exits() {
    let arena = SecretArena::new(2, 32);
    let slot = arena.alloc_secret(b"ct-secret").unwrap();
    let mut coord = SignalCoordinator::new();
    coord.register_frame().unwrap();

    let guard = arena.enter_ct_read(slot).unwrap();
    assert_eq!(
        coord.handle_shutdown(ShutdownSignal::SigInt, &arena),
        Err(SecretArenaError::ActiveCtReaders(1))
    );
    assert_eq!(coord.phase(), CoordinatorPhase::QuiescingCt);
    drop(guard);

    let report = coord
        .handle_shutdown(ShutdownSignal::SigInt, &arena)
        .unwrap();
    assert_eq!(report.drained_frames, 1);
    assert_eq!(report.zeroed_secret_bytes, 64);
    assert_eq!(
        report.phase_trace,
        vec![
            CoordinatorPhase::QuiescingCt,
            CoordinatorPhase::ZeroizingSecrets,
            CoordinatorPhase::Halted,
        ]
    );
    assert_eq!(coord.phase(), CoordinatorPhase::Halted);
    assert!(arena.all_bytes_zero());
}
