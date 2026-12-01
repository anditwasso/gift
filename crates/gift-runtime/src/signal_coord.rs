//! Dedicated `SignalCoordinator` state machine (modeling `pthread_sigmask` + `signalfd`
//! coordinator thread with zero async-signal-unsafe operations in raw signal handlers).

use crate::secret_arena::{SecretArena, SecretArenaError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownSignal {
    SigTerm,
    SigInt,
    ManualShutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinatorPhase {
    Running,
    DrainingFrames,
    QuiescingCt,
    ZeroizingSecrets,
    Halted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownReport {
    pub trigger: ShutdownSignal,
    pub drained_frames: usize,
    pub zeroed_secret_bytes: usize,
    pub phase_trace: Vec<CoordinatorPhase>,
}

/// Coordinates deterministic, deadlock-free shutdown:
/// `Running -> DrainingFrames -> QuiescingCt -> ZeroizingSecrets -> Halted`.
pub struct SignalCoordinator {
    phase: CoordinatorPhase,
    in_flight_frames: usize,
}

impl Default for SignalCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl SignalCoordinator {
    pub fn new() -> Self {
        Self {
            phase: CoordinatorPhase::Running,
            in_flight_frames: 0,
        }
    }
    pub fn phase(&self) -> CoordinatorPhase {
        self.phase
    }
    pub fn complete_frame(&mut self) {
        self.in_flight_frames = self.in_flight_frames.saturating_sub(1);
    }

    pub fn register_frame(&mut self) -> Result<(), &'static str> {
        if self.phase != CoordinatorPhase::Running {
            return Err("cannot accept new CausalFrame while shutting down");
        }
        self.in_flight_frames += 1;
        Ok(())
    }

    fn transition(&mut self, trace: &mut Vec<CoordinatorPhase>, next: CoordinatorPhase) {
        self.phase = next;
        trace.push(next);
    }

    /// Execute the ordered coordinator shutdown sequence (outside any raw POSIX signal handler).
    pub fn handle_shutdown(
        &mut self,
        signal: ShutdownSignal,
        arena: &SecretArena,
    ) -> Result<ShutdownReport, SecretArenaError> {
        let mut trace = vec![self.phase];
        self.transition(&mut trace, CoordinatorPhase::DrainingFrames);
        let drained_frames = std::mem::take(&mut self.in_flight_frames);

        self.transition(&mut trace, CoordinatorPhase::QuiescingCt);
        let readers = arena.active_readers();
        if readers > 0 {
            return Err(SecretArenaError::ActiveCtReaders(readers));
        }

        self.transition(&mut trace, CoordinatorPhase::ZeroizingSecrets);
        let zeroed_secret_bytes = arena.quiesce_and_zeroize_all()?;
        self.transition(&mut trace, CoordinatorPhase::Halted);
        Ok(ShutdownReport {
            trigger: signal,
            drained_frames,
            zeroed_secret_bytes,
            phase_trace: trace,
        })
    }
}

#[cfg(test)]
mod tests {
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
        assert!(arena.all_bytes_zero());
        assert!(coord.register_frame().is_err());
    }
}
