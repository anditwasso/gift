//! Canonical four-way structured-concurrency outcome (`Outcome4<T, E>`) and
//! strict linear resource (`Box1` / `LinearObligation`) LIFO unwind tracker.
//!
//! Aligns with:
//! - `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §4.2 (`Outcome4` lattice
//!   `OK(0) <= FAIL(1) <= CANCEL(2) <= HALT(3)` and `ArithFault 0x0010..=0x0015`).
//! - `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` §2.1 & §2.4
//!   (`Tier L-Strict` / `Tier L-Iso` / `Tier L-Adj` early-exit tiers,
//!   deterministic LIFO cleanup, and `SuppressedCleanupRing<4>`).
//! - `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` (`GFABI1` 24-byte `Outcome4` tags
//!   `0=OK, 1=FAIL, 2=CANCEL, 3=HALT`).

use crate::{Outcome4Tag, SuppressedCleanupEntry, SuppressedCleanupRing, merge_outcomes};
use gift_ir::wire::Outcome4 as WireOutcome4;

/// Diagnostic code emitted when an active `Box1` linear resource exits early
/// without explicit consumption or a valid cleanup handler.
pub const ERR_LINEAR_EARLY_EXIT: &str = "E-MEM-LINEAR-EARLY-EXIT";

/// Diagnostic code emitted when a `Box1` linear resource leaks at scope exit.
pub const ERR_LINEAR_LEAK: &str = "E-MEM-LINEAR-LEAK";

/// Diagnostic code emitted when a non-synchronous/non-total cleanup handler is
/// registered for a `Tier L-Iso` linear resource.
pub const ERR_LINEAR_ISO_CLEANUP: &str = "E-MEM-LINEAR-ISO-CLEANUP";

/// Frozen `ArithFault` trap codes (`spec/02` §4.2, `0x0010..=0x0015`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum ArithFaultCode {
    /// Bare `+`, `-`, `*` overflow (`0x0010`).
    Overflow = 0x0010,
    /// Bare `/` with zero divisor (`0x0011`).
    DivByZero = 0x0011,
    /// Bare `%` with zero divisor (`0x0012`).
    RemByZero = 0x0012,
    /// Signed minimum negation/division/remainder overflow (`0x0013`).
    SignedMinOverflow = 0x0013,
    /// Shift distance `k >= W` (`0x0014`).
    ShiftOutOfRange = 0x0014,
    /// Slice or array index out of bounds (`0x0015`).
    BoundsFault = 0x0015,
}

impl ArithFaultCode {
    /// Returns the frozen `GFABI1` metadata code (`0x0010..=0x0015`).
    #[must_use]
    pub const fn code(self) -> u64 {
        self as u64
    }
}

/// Cooperative structured-concurrency cancellation reason (`Outcome4::Cancel`, tag `2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelReason {
    /// Cancelled because the enclosing structured-concurrency scope exited.
    ParentScope,
    /// Cancelled because a monotonic deadline (`within`) expired.
    DeadlineExceeded,
    /// Cancelled because a sibling task in a `Fork-Join` group exited non-`Ok`.
    SiblingFailed,
    /// Cancelled explicitly by caller or user request.
    UserRequested,
    /// Cancelled due to graceful shutdown (`SIGTERM` / drain).
    Shutdown,
    /// Application-defined cancellation code.
    Custom(u32),
}

impl CancelReason {
    /// Returns a deterministic numeric code suitable for `GFABI1` `code_or_meta`.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::ParentScope => 1,
            Self::DeadlineExceeded => 2,
            Self::SiblingFailed => 3,
            Self::UserRequested => 4,
            Self::Shutdown => 5,
            Self::Custom(c) => 0x0001_0000 | (c as u64),
        }
    }
}

/// Unrecoverable terminal halt reason (`Outcome4::Halt`, tag `3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HaltReason {
    /// Deterministic arithmetic or bounds trap (`0x0010..=0x0015`).
    ArithFault(ArithFaultCode),
    /// Reference-count saturation (`RC_ATOMIC_SAT_LIMIT` or `I_MAX`).
    RcSaturation,
    /// `scoped_freeze_cnt` reached `u16::MAX`.
    FreezeCountSaturation,
    /// Malformed inbound `GFABI1` envelope (`tag >= 4` or non-zero `pad0`).
    MalformedAbi,
    /// Host panic intercepted by the Zone C FFI panic firewall.
    HostPanic,
    /// Unrecoverable runtime invariant violation with numeric code.
    InvariantViolation(u32),
}

impl HaltReason {
    /// Returns the deterministic `GFABI1` `code_or_meta` value.
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::ArithFault(f) => f.code(),
            Self::RcSaturation => 0x0020,
            Self::FreezeCountSaturation => 0x0021,
            Self::MalformedAbi => WireOutcome4::HALT_CODE_MALFORMED_ABI,
            Self::HostPanic => 0x0022,
            Self::InvariantViolation(c) => 0x0002_0000 | (c as u64),
        }
    }
}

/// Canonical 4-way structured-concurrency outcome matching `GFABI1` discriminant tags:
/// - `Ok(T)` -> tag `0` (`OK`)
/// - `Fail(E)` -> tag `1` (`FAIL`)
/// - `Cancel(CancelReason)` -> tag `2` (`CANCEL`)
/// - `Halt(HaltReason)` -> tag `3` (`HALT`)
///
/// Follows the strict severity lattice `OK(0) <= FAIL(1) <= CANCEL(2) <= HALT(3)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Outcome4<T, E> {
    /// Normal completion (GFABI1 tag `0`).
    Ok(T) = 0,
    /// Recoverable domain failure (GFABI1 tag `1`).
    Fail(E) = 1,
    /// Cooperative structured cancellation (GFABI1 tag `2`).
    Cancel(CancelReason) = 2,
    /// Unrecoverable terminal halt (GFABI1 tag `3`).
    Halt(HaltReason) = 3,
}

/// Non-`Ok` exit payload enabling standard Rust `?` propagation over [`Outcome4`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Outcome4Exit<E> {
    /// Recoverable domain failure (`tag = 1`).
    Fail(E),
    /// Cooperative cancellation (`tag = 2`).
    Cancel(CancelReason),
    /// Unrecoverable terminal halt (`tag = 3`).
    Halt(HaltReason),
}

impl<E> Outcome4Exit<E> {
    /// Returns the corresponding [`Outcome4Tag`].
    #[must_use]
    pub const fn tag(&self) -> Outcome4Tag {
        match self {
            Self::Fail(_) => Outcome4Tag::Fail,
            Self::Cancel(_) => Outcome4Tag::Cancel,
            Self::Halt(_) => Outcome4Tag::Halt,
        }
    }

    /// Maps the recoverable failure payload while preserving `Cancel` and `Halt`.
    pub fn map_fail<E2, F: FnOnce(E) -> E2>(self, f: F) -> Outcome4Exit<E2> {
        match self {
            Self::Fail(e) => Outcome4Exit::Fail(f(e)),
            Self::Cancel(r) => Outcome4Exit::Cancel(r),
            Self::Halt(r) => Outcome4Exit::Halt(r),
        }
    }
}

impl<E> From<E> for Outcome4Exit<E> {
    fn from(err: E) -> Self {
        Self::Fail(err)
    }
}

impl<T, E> Outcome4<T, E> {
    /// Returns the [`Outcome4Tag`] for this outcome.
    #[must_use]
    pub const fn tag(&self) -> Outcome4Tag {
        match self {
            Self::Ok(_) => Outcome4Tag::Ok,
            Self::Fail(_) => Outcome4Tag::Fail,
            Self::Cancel(_) => Outcome4Tag::Cancel,
            Self::Halt(_) => Outcome4Tag::Halt,
        }
    }

    /// Returns the numeric `GFABI1` discriminant tag (`0=OK, 1=FAIL, 2=CANCEL, 3=HALT`).
    #[must_use]
    pub const fn abi_tag(&self) -> u8 {
        self.tag().rank()
    }

    /// Returns `true` iff this outcome is [`Outcome4::Ok`].
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }

    /// Returns `true` iff this outcome is [`Outcome4::Fail`].
    #[must_use]
    pub const fn is_fail(&self) -> bool {
        matches!(self, Self::Fail(_))
    }

    /// Returns `true` iff this outcome is [`Outcome4::Cancel`].
    #[must_use]
    pub const fn is_cancel(&self) -> bool {
        matches!(self, Self::Cancel(_))
    }

    /// Returns `true` iff this outcome is the terminal [`Outcome4::Halt`] state.
    #[must_use]
    pub const fn is_terminal_halt(&self) -> bool {
        matches!(self, Self::Halt(_))
    }

    /// Transforms the `Ok(T)` payload via `f`, preserving `Fail`, `Cancel`, and `Halt`.
    pub fn map<U, F: FnOnce(T) -> U>(self, f: F) -> Outcome4<U, E> {
        match self {
            Self::Ok(v) => Outcome4::Ok(f(v)),
            Self::Fail(e) => Outcome4::Fail(e),
            Self::Cancel(r) => Outcome4::Cancel(r),
            Self::Halt(r) => Outcome4::Halt(r),
        }
    }

    /// Transforms the `Fail(E)` payload via `f`, preserving `Ok`, `Cancel`, and `Halt`.
    pub fn map_err<E2, F: FnOnce(E) -> E2>(self, f: F) -> Outcome4<T, E2> {
        match self {
            Self::Ok(v) => Outcome4::Ok(v),
            Self::Fail(e) => Outcome4::Fail(f(e)),
            Self::Cancel(r) => Outcome4::Cancel(r),
            Self::Halt(r) => Outcome4::Halt(r),
        }
    }

    /// Monadic bind over `Ok(T)`, short-circuiting `Fail`, `Cancel`, and `Halt`.
    pub fn and_then<U, F: FnOnce(T) -> Outcome4<U, E>>(self, f: F) -> Outcome4<U, E> {
        match self {
            Self::Ok(v) => f(v),
            Self::Fail(e) => Outcome4::Fail(e),
            Self::Cancel(r) => Outcome4::Cancel(r),
            Self::Halt(r) => Outcome4::Halt(r),
        }
    }

    /// Recovers strictly from `Fail(E)` via `f`; `Cancel` and `Halt` are never
    /// intercepted and pass through unchanged.
    pub fn or_else<E2, F: FnOnce(E) -> Outcome4<T, E2>>(self, f: F) -> Outcome4<T, E2> {
        match self {
            Self::Ok(v) => Outcome4::Ok(v),
            Self::Fail(e) => f(e),
            Self::Cancel(r) => Outcome4::Cancel(r),
            Self::Halt(r) => Outcome4::Halt(r),
        }
    }

    /// Converts into `Result<T, Outcome4Exit<E>>` for ergonomic `?` propagation.
    pub fn into_result(self) -> Result<T, Outcome4Exit<E>> {
        match self {
            Self::Ok(v) => Ok(v),
            Self::Fail(e) => Err(Outcome4Exit::Fail(e)),
            Self::Cancel(r) => Err(Outcome4Exit::Cancel(r)),
            Self::Halt(r) => Err(Outcome4Exit::Halt(r)),
        }
    }

    /// Reconstructs an [`Outcome4`] from a `Result<T, Outcome4Exit<E>>`.
    #[must_use]
    pub fn from_result(res: Result<T, Outcome4Exit<E>>) -> Self {
        match res {
            Ok(v) => Self::Ok(v),
            Err(Outcome4Exit::Fail(e)) => Self::Fail(e),
            Err(Outcome4Exit::Cancel(r)) => Self::Cancel(r),
            Err(Outcome4Exit::Halt(r)) => Self::Halt(r),
        }
    }

    /// Projects this outcome to the frozen 24-byte `GFABI1` wire envelope.
    #[must_use]
    pub fn to_wire(&self, fail_code: u64, payload_or_ptr: u64) -> WireOutcome4 {
        match self {
            Self::Ok(_) => WireOutcome4::ok(payload_or_ptr),
            Self::Fail(_) => WireOutcome4::fail(fail_code, payload_or_ptr),
            Self::Cancel(reason) => WireOutcome4::cancel(reason.code()),
            Self::Halt(reason) => WireOutcome4::halt(reason.code()),
        }
    }
}

impl<T, E> From<Result<T, Outcome4Exit<E>>> for Outcome4<T, E> {
    fn from(res: Result<T, Outcome4Exit<E>>) -> Self {
        Self::from_result(res)
    }
}

impl<T, E> From<Outcome4<T, E>> for Result<T, Outcome4Exit<E>> {
    fn from(outcome: Outcome4<T, E>) -> Self {
        outcome.into_result()
    }
}

/// Early-exit unwind tier for strict linear (`Box1`) resources (`spec/03` §2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnwindTier {
    /// `Tier L-Strict` (`NoUnwind`): forbids any early exit while unconsumed `Box1`
    /// resources remain active (`E-MEM-LINEAR-EARLY-EXIT`).
    Strict,
    /// `Tier L-Iso` (`TypedErr`): permits synchronous early exit iff every active
    /// `Box1` resource has a total, synchronous, zero-allocation cleanup handler.
    Iso,
    /// `Tier L-Adj` (`BoundedAbort`): permits asynchronous early exit and cancellation
    /// via deterministic LIFO compensating rollback handlers.
    Adj,
}

/// Categorization of a tracked `Box1` linear resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinearResourceKind {
    /// Zero-copy completion I/O buffer lease (`BufLease<S, N>`).
    BufLease,
    /// Database transaction handle (`Db.Tx`).
    DbTx,
    /// Zero-sized linear capability token (`ZstLinear`).
    ZstLinear,
    /// User-defined or domain-specific linear resource.
    Custom(&'static str),
}

/// Registered cleanup handler metadata for a `Box1` linear resource.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CleanupHandler {
    /// Stable numeric cleanup identifier (used for `SuppressedCleanupRing` reporting).
    pub cleanup_id: u32,
    /// Human-readable handler label (e.g., `"Db.Tx::rollback"` or `"BufLease::orphan_cancel"`).
    pub label: String,
    /// Whether the handler is total, synchronous, non-blocking, and zero-allocation
    /// (required by `Tier L-Iso`).
    pub is_sync_total: bool,
    /// Whether the handler performs asynchronous/external compensating rollback
    /// (permitted in `Tier L-Adj`).
    pub is_compensating: bool,
}

impl CleanupHandler {
    /// Creates a total, synchronous cleanup handler valid in both `Tier L-Iso` and `Tier L-Adj`.
    #[must_use]
    pub fn sync_total(cleanup_id: u32, label: impl Into<String>) -> Self {
        Self {
            cleanup_id,
            label: label.into(),
            is_sync_total: true,
            is_compensating: false,
        }
    }

    /// Creates a compensating rollback handler valid in `Tier L-Adj`.
    #[must_use]
    pub fn compensating(cleanup_id: u32, label: impl Into<String>) -> Self {
        Self {
            cleanup_id,
            label: label.into(),
            is_sync_total: false,
            is_compensating: true,
        }
    }
}

/// A tracked active strict linear (`Box1`) resource obligation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LinearObligation {
    /// Monotonically assigned acquisition identifier.
    pub id: u64,
    /// Symbolic binding name (e.g., `"lease"`, `"tx"`).
    pub name: String,
    /// Resource kind.
    pub kind: LinearResourceKind,
    /// Unwind tier governing early-exit legality.
    pub tier: UnwindTier,
    /// Explicit cleanup handler registered for `?` / `Fail` / `Cancel` unwind.
    pub cleanup: Option<CleanupHandler>,
    /// Whether this obligation has been explicitly consumed or cleaned up.
    pub consumed: bool,
}

/// A single scheduled step in a deterministic LIFO unwind plan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CleanupStep {
    /// The obligation being finalized.
    pub obligation_id: u64,
    /// Symbolic binding name.
    pub resource_name: String,
    /// Resource kind.
    pub kind: LinearResourceKind,
    /// Registered cleanup handler to execute.
    pub handler: CleanupHandler,
}

/// Error returned when a linear obligation invariant is violated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LinearUnwindError {
    /// Early exit (`?` / `Fail` / `Cancel`) attempted while an active `Box1`
    /// resource has no registered cleanup handler.
    MissingCleanupHandler {
        obligation_id: u64,
        resource_name: String,
        exit_tag: Outcome4Tag,
        code: &'static str,
    },
    /// Early exit attempted in `Tier L-Strict` while an unconsumed `Box1` resource
    /// is still live.
    StrictTierEarlyExit {
        obligation_id: u64,
        resource_name: String,
        exit_tag: Outcome4Tag,
        code: &'static str,
    },
    /// Non-total/asynchronous cleanup handler registered for a `Tier L-Iso` resource.
    InvalidIsoCleanup {
        obligation_id: u64,
        resource_name: String,
        code: &'static str,
    },
    /// Normal (`Ok`) scope exit attempted with an unconsumed `Box1` resource.
    UnconsumedResource {
        obligation_id: u64,
        resource_name: String,
        code: &'static str,
    },
    /// Referenced obligation identifier does not exist.
    UnknownObligation { obligation_id: u64 },
    /// Obligation was already consumed.
    AlreadyConsumed { obligation_id: u64 },
    /// Cleanup handler was already registered for this obligation.
    DuplicateCleanupHandler { obligation_id: u64 },
}

impl LinearUnwindError {
    /// Returns the canonical diagnostic code if this error corresponds to a
    /// compile-time/static verification rejection.
    #[must_use]
    pub const fn diagnostic_code(&self) -> Option<&'static str> {
        match self {
            Self::MissingCleanupHandler { code, .. }
            | Self::StrictTierEarlyExit { code, .. }
            | Self::InvalidIsoCleanup { code, .. }
            | Self::UnconsumedResource { code, .. } => Some(code),
            Self::UnknownObligation { .. }
            | Self::AlreadyConsumed { .. }
            | Self::DuplicateCleanupHandler { .. } => None,
        }
    }
}

/// Summary produced after executing a deterministic LIFO unwind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnwindReport {
    /// Primary exit tag that triggered the unwind.
    pub primary_tag: Outcome4Tag,
    /// Effective merged tag (`HALT > CANCEL > FAIL > OK`).
    pub effective_tag: Outcome4Tag,
    /// Cleanup steps executed, in exact LIFO execution order.
    pub executed_lifo: Vec<CleanupStep>,
    /// Secondary cleanup errors captured without overwriting the primary exit.
    pub suppressed: SuppressedCleanupRing<4>,
}

/// Static & runtime-model tracker verifying that every active `Box1` linear
/// resource has an explicit cleanup handler registered before `?` / `Fail` /
/// `Cancel` exit, and executing cleanups in strict LIFO order.
#[derive(Debug, Clone, Default)]
pub struct LinearUnwindTracker {
    next_id: u64,
    obligations: Vec<LinearObligation>,
}

impl LinearUnwindTracker {
    /// Creates an empty tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_id: 1,
            obligations: Vec::new(),
        }
    }

    /// Acquires a new active `Box1` linear obligation and returns its unique ID.
    pub fn acquire(
        &mut self,
        name: impl Into<String>,
        kind: LinearResourceKind,
        tier: UnwindTier,
    ) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.obligations.push(LinearObligation {
            id,
            name: name.into(),
            kind,
            tier,
            cleanup: None,
            consumed: false,
        });
        id
    }

    /// Registers an explicit cleanup handler for an active linear obligation.
    pub fn register_cleanup(
        &mut self,
        obligation_id: u64,
        handler: CleanupHandler,
    ) -> Result<(), LinearUnwindError> {
        let ob = self
            .obligations
            .iter_mut()
            .find(|o| o.id == obligation_id)
            .ok_or(LinearUnwindError::UnknownObligation { obligation_id })?;
        if ob.consumed {
            return Err(LinearUnwindError::AlreadyConsumed { obligation_id });
        }
        if ob.cleanup.is_some() {
            return Err(LinearUnwindError::DuplicateCleanupHandler { obligation_id });
        }
        if ob.tier == UnwindTier::Iso && !handler.is_sync_total {
            return Err(LinearUnwindError::InvalidIsoCleanup {
                obligation_id,
                resource_name: ob.name.clone(),
                code: ERR_LINEAR_ISO_CLEANUP,
            });
        }
        ob.cleanup = Some(handler);
        Ok(())
    }

    /// Explicitly consumes (discharges) an active linear obligation on the normal path.
    pub fn consume(&mut self, obligation_id: u64) -> Result<(), LinearUnwindError> {
        let ob = self
            .obligations
            .iter_mut()
            .find(|o| o.id == obligation_id)
            .ok_or(LinearUnwindError::UnknownObligation { obligation_id })?;
        if ob.consumed {
            return Err(LinearUnwindError::AlreadyConsumed { obligation_id });
        }
        ob.consumed = true;
        Ok(())
    }

    /// Returns the number of currently active (unconsumed) linear obligations.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.obligations.iter().filter(|o| !o.consumed).count()
    }

    /// Returns a read-only view of all tracked obligations in acquisition order.
    #[must_use]
    pub fn obligations(&self) -> &[LinearObligation] {
        &self.obligations
    }

    /// Verifies that no active `Box1` linear obligations remain unconsumed on a normal `Ok` exit.
    pub fn verify_normal_exit(&self) -> Result<(), LinearUnwindError> {
        for ob in self.obligations.iter().rev() {
            if !ob.consumed {
                return Err(LinearUnwindError::UnconsumedResource {
                    obligation_id: ob.id,
                    resource_name: ob.name.clone(),
                    code: ERR_LINEAR_LEAK,
                });
            }
        }
        Ok(())
    }

    /// Verifies that an early exit (`?` / `Fail` / `Cancel`) is legal for all active
    /// `Box1` linear resources and returns the deterministic LIFO cleanup plan.
    ///
    /// Rejects any active resource lacking a registered cleanup handler, and rejects
    /// any active `Tier L-Strict` resource on early exit with `E-MEM-LINEAR-EARLY-EXIT`.
    pub fn verify_early_exit(
        &self,
        exit_tag: Outcome4Tag,
    ) -> Result<Vec<CleanupStep>, LinearUnwindError> {
        let mut plan = Vec::new();
        for ob in self.obligations.iter().rev() {
            if ob.consumed {
                continue;
            }
            if ob.tier == UnwindTier::Strict {
                return Err(LinearUnwindError::StrictTierEarlyExit {
                    obligation_id: ob.id,
                    resource_name: ob.name.clone(),
                    exit_tag,
                    code: ERR_LINEAR_EARLY_EXIT,
                });
            }
            let Some(handler) = &ob.cleanup else {
                return Err(LinearUnwindError::MissingCleanupHandler {
                    obligation_id: ob.id,
                    resource_name: ob.name.clone(),
                    exit_tag,
                    code: ERR_LINEAR_EARLY_EXIT,
                });
            };
            if ob.tier == UnwindTier::Iso && !handler.is_sync_total {
                return Err(LinearUnwindError::InvalidIsoCleanup {
                    obligation_id: ob.id,
                    resource_name: ob.name.clone(),
                    code: ERR_LINEAR_ISO_CLEANUP,
                });
            }
            plan.push(CleanupStep {
                obligation_id: ob.id,
                resource_name: ob.name.clone(),
                kind: ob.kind,
                handler: handler.clone(),
            });
        }
        Ok(plan)
    }

    /// Verifies early-exit legality, executes all active cleanups in strict LIFO order,
    /// records secondary cleanup errors in [`SuppressedCleanupRing<4>`], and marks
    /// cleaned-up obligations as consumed.
    pub fn unwind_on_exit<F>(
        &mut self,
        exit_tag: Outcome4Tag,
        mut run_cleanup: F,
    ) -> Result<UnwindReport, LinearUnwindError>
    where
        F: FnMut(&CleanupStep) -> (Outcome4Tag, u32),
    {
        let plan = self.verify_early_exit(exit_tag)?;
        let mut suppressed = SuppressedCleanupRing::<4>::new();
        let mut effective_tag = exit_tag;

        for step in &plan {
            let (cleanup_tag, cleanup_code) = run_cleanup(step);
            if cleanup_tag != Outcome4Tag::Ok {
                suppressed.push(SuppressedCleanupEntry {
                    tag: cleanup_tag,
                    cleanup_id: step.handler.cleanup_id,
                    code: cleanup_code,
                });
                // Primary Fail/Cancel is never overwritten by a lower/equal cleanup failure,
                // while a terminal Halt escalates the effective lattice tag.
                if cleanup_tag == Outcome4Tag::Halt {
                    effective_tag = merge_outcomes(effective_tag, cleanup_tag);
                }
            }
            if let Some(ob) = self
                .obligations
                .iter_mut()
                .find(|o| o.id == step.obligation_id)
            {
                ob.consumed = true;
            }
        }

        Ok(UnwindReport {
            primary_tag: exit_tag,
            effective_tag,
            executed_lifo: plan,
            suppressed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome4_all_four_tags_match_gfabi1_and_combinators() {
        let ok: Outcome4<u32, &str> = Outcome4::Ok(21);
        let fail: Outcome4<u32, &str> = Outcome4::Fail("bad_input");
        let cancel: Outcome4<u32, &str> = Outcome4::Cancel(CancelReason::DeadlineExceeded);
        let halt: Outcome4<u32, &str> =
            Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::DivByZero));

        assert_eq!(ok.abi_tag(), WireOutcome4::TAG_OK);
        assert_eq!(fail.abi_tag(), WireOutcome4::TAG_FAIL);
        assert_eq!(cancel.abi_tag(), WireOutcome4::TAG_CANCEL);
        assert_eq!(halt.abi_tag(), WireOutcome4::TAG_HALT);

        assert!(ok.is_ok());
        assert!(!ok.is_terminal_halt());
        assert!(fail.is_fail());
        assert!(!fail.is_terminal_halt());
        assert!(cancel.is_cancel());
        assert!(!cancel.is_terminal_halt());
        assert!(halt.is_terminal_halt());

        // map / and_then
        assert_eq!(ok.clone().map(|x| x * 2), Outcome4::Ok(42));
        assert_eq!(fail.clone().map(|x| x * 2), Outcome4::Fail("bad_input"));
        assert_eq!(
            cancel.clone().map(|x| x * 2),
            Outcome4::Cancel(CancelReason::DeadlineExceeded)
        );
        assert_eq!(
            halt.clone().map(|x| x * 2),
            Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::DivByZero))
        );

        assert_eq!(
            ok.and_then(|x| Outcome4::Ok(x + 1)),
            Outcome4::Ok(22)
        );
        assert_eq!(
            fail.clone().and_then(|x| Outcome4::Ok(x + 1)),
            Outcome4::Fail("bad_input")
        );
        assert_eq!(
            cancel.clone().and_then(|x| Outcome4::Ok(x + 1)),
            Outcome4::Cancel(CancelReason::DeadlineExceeded)
        );
        assert_eq!(
            halt.clone().and_then(|x| Outcome4::Ok(x + 1)),
            Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::DivByZero))
        );

        // or_else recovers Fail only, never Cancel or Halt
        assert_eq!(fail.or_else(|_| Outcome4::<u32, &str>::Ok(99)), Outcome4::Ok(99));
        assert_eq!(
            cancel.or_else(|_| Outcome4::<u32, &str>::Ok(99)),
            Outcome4::Cancel(CancelReason::DeadlineExceeded)
        );
        assert_eq!(
            halt.clone().or_else(|_| Outcome4::<u32, &str>::Ok(99)),
            Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::DivByZero))
        );

        // Wire projection preserves GFABI1 tag and frozen ArithFault code
        let wire_halt = halt.to_wire(0, 0);
        assert_eq!(wire_halt.tag, 3);
        assert_eq!(wire_halt.code_or_meta, 0x0011);
        assert_eq!(wire_halt.pad0, [0u8; 7]);
    }

    #[test]
    fn outcome4_question_mark_propagation() {
        fn pipeline(
            step1: Outcome4<u32, &'static str>,
            step2: Outcome4<u32, &'static str>,
        ) -> Outcome4<u32, &'static str> {
            Outcome4::from_result((|| {
                let a = step1.into_result()?;
                let b = step2.into_result()?;
                Ok(a + b)
            })())
        }

        assert_eq!(pipeline(Outcome4::Ok(10), Outcome4::Ok(32)), Outcome4::Ok(42));
        assert_eq!(
            pipeline(Outcome4::Fail("step1_err"), Outcome4::Ok(32)),
            Outcome4::Fail("step1_err")
        );
        assert_eq!(
            pipeline(Outcome4::Ok(10), Outcome4::Cancel(CancelReason::ParentScope)),
            Outcome4::Cancel(CancelReason::ParentScope)
        );
        assert_eq!(
            pipeline(
                Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::Overflow)),
                Outcome4::Fail("unreachable"),
            ),
            Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::Overflow))
        );
    }

    #[test]
    fn dual_linear_resources_buf_lease_and_db_tx_lifo_cleanup_on_fail_and_cancel() {
        for exit_tag in [Outcome4Tag::Fail, Outcome4Tag::Cancel] {
            let mut tracker = LinearUnwindTracker::new();

            // Acquire BufLease first, then Db.Tx.
            let lease_id = tracker.acquire("io_buf", LinearResourceKind::BufLease, UnwindTier::Adj);
            tracker
                .register_cleanup(
                    lease_id,
                    CleanupHandler::compensating(101, "BufLease::orphan_cancel"),
                )
                .expect("register BufLease cleanup");

            let tx_id = tracker.acquire("db_tx", LinearResourceKind::DbTx, UnwindTier::Adj);
            tracker
                .register_cleanup(tx_id, CleanupHandler::compensating(102, "Db.Tx::rollback"))
                .expect("register Db.Tx cleanup");

            assert_eq!(tracker.active_count(), 2);

            let mut order = Vec::new();
            let report = tracker
                .unwind_on_exit(exit_tag, |step| {
                    order.push((step.obligation_id, step.kind, step.handler.label.clone()));
                    if step.kind == LinearResourceKind::DbTx {
                        // Simulate a secondary cleanup failure on Db.Tx rollback.
                        (Outcome4Tag::Fail, 500)
                    } else {
                        (Outcome4Tag::Ok, 0)
                    }
                })
                .expect("unwind succeeds");

            // Strict LIFO: Db.Tx (acquired second) MUST clean up before BufLease (acquired first).
            assert_eq!(
                order,
                vec![
                    (tx_id, LinearResourceKind::DbTx, "Db.Tx::rollback".to_string()),
                    (
                        lease_id,
                        LinearResourceKind::BufLease,
                        "BufLease::orphan_cancel".to_string()
                    ),
                ]
            );
            assert_eq!(report.primary_tag, exit_tag);
            assert_eq!(report.effective_tag, exit_tag);
            assert_eq!(report.suppressed.len(), 1);
            assert_eq!(report.suppressed.highest_suppressed(), Outcome4Tag::Fail);
            assert_eq!(tracker.active_count(), 0);
            assert!(tracker.verify_normal_exit().is_ok());
        }
    }

    #[test]
    fn rejects_leaked_linear_resource_without_cleanup_on_early_exit() {
        let mut tracker = LinearUnwindTracker::new();
        let lease_id = tracker.acquire("io_buf", LinearResourceKind::BufLease, UnwindTier::Adj);
        tracker
            .register_cleanup(
                lease_id,
                CleanupHandler::compensating(101, "BufLease::orphan_cancel"),
            )
            .expect("register BufLease cleanup");

        // Acquire Db.Tx WITHOUT registering a cleanup handler.
        let tx_id = tracker.acquire("db_tx", LinearResourceKind::DbTx, UnwindTier::Adj);

        let err = tracker
            .verify_early_exit(Outcome4Tag::Fail)
            .expect_err("must reject leaked Db.Tx on Fail");
        assert_eq!(
            err,
            LinearUnwindError::MissingCleanupHandler {
                obligation_id: tx_id,
                resource_name: "db_tx".to_string(),
                exit_tag: Outcome4Tag::Fail,
                code: ERR_LINEAR_EARLY_EXIT,
            }
        );
        assert_eq!(err.diagnostic_code(), Some("E-MEM-LINEAR-EARLY-EXIT"));

        // Also reject on Cancel.
        let cancel_err = tracker
            .verify_early_exit(Outcome4Tag::Cancel)
            .expect_err("must reject leaked Db.Tx on Cancel");
        assert_eq!(cancel_err.diagnostic_code(), Some("E-MEM-LINEAR-EARLY-EXIT"));

        // Also reject unconsumed resources on normal Ok exit.
        let normal_err = tracker
            .verify_normal_exit()
            .expect_err("must reject unconsumed resources on normal exit");
        assert_eq!(normal_err.diagnostic_code(), Some("E-MEM-LINEAR-LEAK"));
    }

    #[test]
    fn enforces_tier_strict_and_tier_iso_rules() {
        // Tier L-Strict forbids early exit while any Box1 resource is active.
        let mut strict_tracker = LinearUnwindTracker::new();
        let tok_id =
            strict_tracker.acquire("lock_tok", LinearResourceKind::ZstLinear, UnwindTier::Strict);
        strict_tracker
            .register_cleanup(tok_id, CleanupHandler::sync_total(1, "ZstLinear::release"))
            .expect("handler registration allowed");
        let err = strict_tracker
            .verify_early_exit(Outcome4Tag::Fail)
            .expect_err("Tier L-Strict must reject early exit");
        assert_eq!(err.diagnostic_code(), Some("E-MEM-LINEAR-EARLY-EXIT"));

        // Explicit consumption satisfies Tier L-Strict.
        strict_tracker.consume(tok_id).expect("consume token");
        assert!(strict_tracker.verify_early_exit(Outcome4Tag::Fail).is_ok());

        // Tier L-Iso rejects non-sync compensating cleanup handlers.
        let mut iso_tracker = LinearUnwindTracker::new();
        let buf_id = iso_tracker.acquire("iso_buf", LinearResourceKind::BufLease, UnwindTier::Iso);
        let iso_err = iso_tracker
            .register_cleanup(buf_id, CleanupHandler::compensating(2, "async_cleanup"))
            .expect_err("Tier L-Iso must reject async compensating cleanup");
        assert_eq!(iso_err.diagnostic_code(), Some("E-MEM-LINEAR-ISO-CLEANUP"));
    }
}
