#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

//! Wall 1 Layer 2 effect and structured-concurrency analyzer (`gift-effect`, `#![forbid(unsafe_code)]`).
//!
//! Strictly orthogonal to `gift-mem` and `gift-verify`, depending only on `gift-ir`.
//! Provides:
//! - [`Outcome4Tag`] and [`merge_outcomes`] enforcing `HALT > CANCEL > FAIL > OK`.
//! - [`SuppressedCleanupRing`]: fixed-capacity ring buffer (default `N = 4`) recording
//!   suppressed cleanup outcomes without heap allocation.
//! - [`BufLeaseState`]: linear one-shot I/O buffer lease state machine.
//!
//! Emits canonical `E-EFF-*` diagnostics.

pub mod buf_lease;
pub mod driver;
pub mod outcome4;
pub mod persisted_cps;
pub mod recovery;
pub mod row_effects;

pub use driver::{
    EffectCheckReport, FunctionEffectSummary, RecoveryPolicySpec, check_recovery_and_idempotency,
    check_recovery_unwind_seam, check_upq_function_effects, check_upq_module_effects,
};
pub use outcome4::{LinearUnwindError, LinearUnwindTracker, UnwindTier};

/// Four-level structured-concurrency outcome tag with strict severity precedence:
/// `Halt > Cancel > Fail > Ok`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Outcome4Tag {
    /// Normal completion (lowest precedence).
    Ok = 0,
    /// Recoverable domain failure.
    Fail = 1,
    /// Cooperative structured cancellation.
    Cancel = 2,
    /// Unrecoverable halt / panic containment (highest precedence).
    Halt = 3,
}

impl Outcome4Tag {
    /// Returns the numeric severity rank (`Ok = 0`, `Fail = 1`, `Cancel = 2`, `Halt = 3`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }
}

/// Merges two outcomes under the strict order `HALT > CANCEL > FAIL > OK`.
#[must_use]
pub const fn merge_outcomes(lhs: Outcome4Tag, rhs: Outcome4Tag) -> Outcome4Tag {
    if lhs.rank() >= rhs.rank() { lhs } else { rhs }
}

/// Folds a slice of outcomes under [`merge_outcomes`], defaulting to [`Outcome4Tag::Ok`] if empty.
#[must_use]
pub fn merge_all_outcomes(outcomes: &[Outcome4Tag]) -> Outcome4Tag {
    let mut acc = Outcome4Tag::Ok;
    for &tag in outcomes {
        acc = merge_outcomes(acc, tag);
    }
    acc
}

/// A suppressed cleanup event captured while unwinding or finalizing a scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SuppressedCleanupEntry {
    pub tag: Outcome4Tag,
    pub cleanup_id: u32,
    pub code: u32,
}

/// Fixed-capacity ring buffer for suppressed cleanup outcomes (default capacity `4`).
///
/// When more than `N` cleanup failures occur, the oldest entry is overwritten while
/// `total_recorded` and `highest_suppressed` remain monotonically accurate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuppressedCleanupRing<const N: usize = 4> {
    slots: [Option<SuppressedCleanupEntry>; N],
    write_idx: usize,
    len: usize,
    total_recorded: u64,
    highest_suppressed: Outcome4Tag,
}

impl<const N: usize> Default for SuppressedCleanupRing<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SuppressedCleanupRing<N> {
    /// Creates an empty ring buffer with compile-time capacity `N`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [None; N],
            write_idx: 0,
            len: 0,
            total_recorded: 0,
            highest_suppressed: Outcome4Tag::Ok,
        }
    }

    /// Returns the fixed capacity `N`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the number of currently retained entries (`<= N`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if no entries have been stored.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the total number of entries pushed, including those later overwritten.
    #[must_use]
    pub const fn total_recorded(&self) -> u64 {
        self.total_recorded
    }

    /// Returns how many oldest entries were evicted due to ring wrap-around.
    #[must_use]
    pub const fn overflow_count(&self) -> u64 {
        self.total_recorded.saturating_sub(self.len as u64)
    }

    /// Returns the highest-severity [`Outcome4Tag`] ever recorded in this ring.
    #[must_use]
    pub const fn highest_suppressed(&self) -> Outcome4Tag {
        self.highest_suppressed
    }

    /// Pushes a suppressed cleanup entry, overwriting the oldest entry when full.
    pub fn push(&mut self, entry: SuppressedCleanupEntry) {
        self.total_recorded = self.total_recorded.saturating_add(1);
        self.highest_suppressed = merge_outcomes(self.highest_suppressed, entry.tag);
        if N == 0 {
            return;
        }
        self.slots[self.write_idx] = Some(entry);
        self.write_idx = (self.write_idx + 1) % N;
        if self.len < N {
            self.len += 1;
        }
    }

    /// Collects the currently retained entries in deterministic oldest-to-newest order.
    #[must_use]
    pub fn entries_oldest_first(&self) -> Vec<SuppressedCleanupEntry> {
        let mut out = Vec::with_capacity(self.len);
        if N == 0 || self.len == 0 {
            return out;
        }
        let start = if self.len < N { 0 } else { self.write_idx };
        for offset in 0..self.len {
            let idx = (start + offset) % N;
            if let Some(entry) = self.slots[idx] {
                out.push(entry);
            }
        }
        out
    }
}

/// Linear buffer lease state machine for asynchronous / zero-copy I/O ownership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BufLeaseState {
    /// Buffer is exclusively owned by user-space task code.
    Owned,
    /// Buffer is leased to the kernel/driver for an in-flight operation.
    InFlight { op_id: u64 },
    /// Kernel/driver has returned the buffer; awaiting explicit reclamation to `Owned`.
    Returned,
    /// Buffer was cancelled or faulted while in-flight and cannot be accessed safely.
    Poisoned,
}

/// Error returned on an illegal [`BufLeaseState`] transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BufLeaseError {
    /// Transition is not permitted from the current state.
    InvalidTransition {
        from: BufLeaseState,
        action: &'static str,
    },
    /// Completion `op_id` did not match the in-flight operation identifier.
    OpIdMismatch { expected: u64, got: u64 },
}

impl BufLeaseState {
    /// Transitions `Owned -> InFlight { op_id }`.
    ///
    /// # Errors
    /// Returns [`BufLeaseError::InvalidTransition`] if `self` is not [`BufLeaseState::Owned`].
    pub const fn submit(self, op_id: u64) -> Result<Self, BufLeaseError> {
        match self {
            Self::Owned => Ok(Self::InFlight { op_id }),
            other => Err(BufLeaseError::InvalidTransition {
                from: other,
                action: "submit",
            }),
        }
    }

    /// Transitions `InFlight { op_id } -> Returned` if `op_id` matches.
    ///
    /// # Errors
    /// Returns [`BufLeaseError::OpIdMismatch`] if `self` is `InFlight` with a different `op_id`,
    /// or [`BufLeaseError::InvalidTransition`] if `self` is not [`BufLeaseState::InFlight`].
    pub const fn complete(self, op_id: u64) -> Result<Self, BufLeaseError> {
        match self {
            Self::InFlight { op_id: expected } if expected == op_id => Ok(Self::Returned),
            Self::InFlight { op_id: expected } => Err(BufLeaseError::OpIdMismatch {
                expected,
                got: op_id,
            }),
            other => Err(BufLeaseError::InvalidTransition {
                from: other,
                action: "complete",
            }),
        }
    }

    /// Transitions `Returned -> Owned`.
    ///
    /// # Errors
    /// Returns [`BufLeaseError::InvalidTransition`] if `self` is not [`BufLeaseState::Returned`].
    pub const fn reclaim(self) -> Result<Self, BufLeaseError> {
        match self {
            Self::Returned => Ok(Self::Owned),
            other => Err(BufLeaseError::InvalidTransition {
                from: other,
                action: "reclaim",
            }),
        }
    }

    /// Transitions any state into `Poisoned` (e.g., on cancellation/fault while in-flight).
    #[must_use]
    pub const fn poison(self) -> Self {
        Self::Poisoned
    }

    /// Returns `true` iff user-space code may safely read/write the buffer.
    #[must_use]
    pub const fn is_accessible(self) -> bool {
        matches!(self, Self::Owned | Self::Returned)
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
