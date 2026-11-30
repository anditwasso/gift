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

    pub fn register_frame(&mut self) -> Result<(), &'static str> {
        if self.phase != CoordinatorPhase::Running {
            return Err("cannot accept new CausalFrame while shutting down");
        }
        self.in_flight_frames += 1;
        Ok(())
    }

    pub fn complete_frame(&mut self) {
        self.in_flight_frames = self.in_flight_frames.saturating_sub(1);
    }

    /// Execute the ordered coordinator shutdown sequence (outside any raw POSIX signal handler).
    pub fn handle_shutdown(
        &mut self,
        signal: ShutdownSignal,
        arena: &SecretArena,
    ) -> Result<ShutdownReport, SecretArenaError> {
        let mut trace = vec![self.phase];

        self.phase = CoordinatorPhase::DrainingFrames;
        trace.push(self.phase);
        let drained = self.in_flight_frames;
        self.in_flight_frames = 0;

        self.phase = CoordinatorPhase::QuiescingCt;
        trace.push(self.phase);
        if arena.active_readers() > 0 {
            return Err(SecretArenaError::ActiveCtReaders(arena.active_readers()));
        }

        self.phase = CoordinatorPhase::ZeroizingSecrets;
        trace.push(self.phase);
        let zeroed = arena.quiesce_and_zeroize_all()?;

        self.phase = CoordinatorPhase::Halted;
        trace.push(self.phase);

        Ok(ShutdownReport {
            trigger: signal,
            drained_frames: drained,
            zeroed_secret_bytes: zeroed,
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
        assert_eq!(report.drained_frames, 1);
        assert_eq!(report.zeroed_secret_bytes, 128);
        assert_eq!(coord.phase(), CoordinatorPhase::Halted);
        assert!(arena.all_bytes_zero());
        assert!(coord.register_frame().is_err());
    }
}
