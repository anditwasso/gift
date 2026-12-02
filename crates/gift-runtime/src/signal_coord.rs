// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Dedicated `SignalCoordinator` state machine (modeling `pthread_sigmask` + `signalfd`
//! coordinator thread with zero async-signal-unsafe operations in raw signal handlers).
//!
//! Enforces a strictly monotonic, leak-free shutdown state machine with zero `std::mem::forget`
//! resource leaks: `Running -> DrainingFrames -> QuiescingCt -> ZeroizingSecrets -> Halted`.

use crate::secret_arena::{SecretArena, SecretArenaError};

/// Trigger source that initiated coordinated runtime shutdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownSignal {
    /// POSIX `SIGTERM` graceful termination request.
    SigTerm,
    /// POSIX `SIGINT` interactive interrupt request.
    SigInt,
    /// Explicit programmatic shutdown request.
    ManualShutdown,
}

/// Strictly monotonic lifecycle phase of [`SignalCoordinator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinatorPhase {
    /// Normal execution accepting new `CausalFrame` registrations.
    Running,
    /// Draining in-flight `CausalFrame` executions after rejecting new arrivals.
    DrainingFrames,
    /// Waiting for active constant-time secret readers to reach zero.
    QuiescingCt,
    /// Zeroizing all live secret memory regions in [`SecretArena`].
    ZeroizingSecrets,
    /// Terminal halted state after leak-free drain and zeroization.
    Halted,
}

/// Deterministic summary returned upon completion of [`SignalCoordinator::handle_shutdown`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownReport {
    /// Signal or manual trigger that initiated shutdown.
    pub trigger: ShutdownSignal,
    /// Number of in-flight `CausalFrame` executions drained before halting.
    pub drained_frames: usize,
    /// Total secret bytes zeroized in [`SecretArena`].
    pub zeroed_secret_bytes: usize,
    /// Monotonic sequence of [`CoordinatorPhase`] transitions observed during this call.
    pub phase_trace: Vec<CoordinatorPhase>,
}

/// Coordinates deterministic, deadlock-free, leak-free shutdown:
/// `Running -> DrainingFrames -> QuiescingCt -> ZeroizingSecrets -> Halted`.
pub struct SignalCoordinator {
    phase: CoordinatorPhase,
    in_flight_frames: usize,
    pending_drained_frames: usize,
}

impl Default for SignalCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SignalCoordinator {
    fn drop(&mut self) {
        // Deterministically finalize state on drop with zero leaked frame counts.
        self.in_flight_frames = 0;
        self.pending_drained_frames = 0;
        self.phase = CoordinatorPhase::Halted;
    }
}

impl SignalCoordinator {
    /// Creates a new [`SignalCoordinator`] in [`CoordinatorPhase::Running`].
    pub fn new() -> Self {
        Self {
            phase: CoordinatorPhase::Running,
            in_flight_frames: 0,
            pending_drained_frames: 0,
        }
    }

    /// Returns the current monotonic [`CoordinatorPhase`].
    pub fn phase(&self) -> CoordinatorPhase {
        self.phase
    }

    /// Returns the number of active in-flight `CausalFrame` executions.
    pub fn in_flight_frames(&self) -> usize {
        self.in_flight_frames
    }

    /// Decrements the in-flight `CausalFrame` count upon frame completion.
    pub fn complete_frame(&mut self) {
        self.in_flight_frames = self.in_flight_frames.saturating_sub(1);
    }

    /// Registers a new in-flight `CausalFrame` while the coordinator is running.
    ///
    /// # Errors
    /// Returns `Err` if the coordinator has already left [`CoordinatorPhase::Running`]
    /// to begin shutdown.
    pub fn register_frame(&mut self) -> Result<(), &'static str> {
        if self.phase != CoordinatorPhase::Running {
            return Err("cannot accept new CausalFrame while shutting down");
        }
        self.in_flight_frames = self.in_flight_frames.saturating_add(1);
        Ok(())
    }

    fn transition(&mut self, trace: &mut Vec<CoordinatorPhase>, next: CoordinatorPhase) {
        if self.phase != next {
            self.phase = next;
            trace.push(next);
        }
    }

    /// Executes the ordered, monotonic coordinator shutdown sequence (outside any raw POSIX
    /// signal handler).
    ///
    /// - If already `Halted`, returns an idempotent `ShutdownReport` without phase regression.
    /// - If blocked by active CT readers in `QuiescingCt`, preserves drained frame accounting
    ///   and resumes monotonically from `QuiescingCt` on subsequent calls.
    ///
    /// # Errors
    /// Returns [`SecretArenaError::ActiveCtReaders`] if constant-time readers are still
    /// active in `arena` during `QuiescingCt`, or propagates any [`SecretArenaError`]
    /// from [`SecretArena::quiesce_and_zeroize_all`].
    pub fn handle_shutdown(
        &mut self,
        signal: ShutdownSignal,
        arena: &SecretArena,
    ) -> Result<ShutdownReport, SecretArenaError> {
        let mut trace = vec![self.phase];

        if self.phase == CoordinatorPhase::Halted {
            return Ok(ShutdownReport {
                trigger: signal,
                drained_frames: 0,
                zeroed_secret_bytes: 0,
                phase_trace: trace,
            });
        }

        if self.phase == CoordinatorPhase::Running {
            self.transition(&mut trace, CoordinatorPhase::DrainingFrames);
        }

        if self.phase == CoordinatorPhase::DrainingFrames {
            let drained_now = std::mem::take(&mut self.in_flight_frames);
            self.pending_drained_frames = self.pending_drained_frames.saturating_add(drained_now);
            self.transition(&mut trace, CoordinatorPhase::QuiescingCt);
        }

        if self.phase == CoordinatorPhase::QuiescingCt {
            let readers = arena.active_readers();
            if readers > 0 {
                return Err(SecretArenaError::ActiveCtReaders(readers));
            }
            self.transition(&mut trace, CoordinatorPhase::ZeroizingSecrets);
        }

        let zeroed_secret_bytes = arena.quiesce_and_zeroize_all()?;
        let drained_frames = std::mem::take(&mut self.pending_drained_frames);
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
#[path = "signal_coord_tests.rs"]
mod tests;
