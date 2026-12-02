#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Canonical four-way structured-concurrency outcome (`Outcome4<T, E>`) and
//! strict linear resource (`Box1` / `LinearObligation`) LIFO unwind tracker.
//! Aligns with `spec/02` §4.2, `spec/03` §2.1 & §2.4, and `spec/07` (`GFABI1`).

use crate::{Outcome4Tag, SuppressedCleanupEntry, SuppressedCleanupRing, merge_outcomes};
use gift_ir::wire::Outcome4 as WireOutcome4;

pub const ERR_LINEAR_EARLY_EXIT: &str = "E-MEM-LINEAR-EARLY-EXIT";
pub const ERR_LINEAR_LEAK: &str = "E-MEM-LINEAR-LEAK";
pub const ERR_LINEAR_ISO_CLEANUP: &str = "E-MEM-LINEAR-ISO-CLEANUP";

/// Frozen `ArithFault` trap codes (`spec/02` §4.2, `0x0010..=0x0015`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum ArithFaultCode {
    Overflow = 0x0010,
    DivByZero = 0x0011,
    RemByZero = 0x0012,
    SignedMinOverflow = 0x0013,
    ShiftOutOfRange = 0x0014,
    BoundsFault = 0x0015,
}

impl ArithFaultCode {
    /// Returns the frozen numeric `ArithFault` code (`0x0010..=0x0015`).
    #[must_use]
    pub const fn code(self) -> u64 {
        self as u64
    }
}

/// Cooperative structured-concurrency cancellation reason (`Outcome4::Cancel`, tag `2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelReason {
    ParentScope,
    DeadlineExceeded,
    SiblingFailed,
    UserRequested,
    Shutdown,
    Custom(u32),
}

impl CancelReason {
    /// Returns the numeric wire code for this cancellation reason.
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
    ArithFault(ArithFaultCode),
    RcSaturation,
    FreezeCountSaturation,
    MalformedAbi,
    HostPanic,
    InvariantViolation(u32),
}

impl HaltReason {
    /// Returns the numeric wire code for this terminal halt reason.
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

/// Canonical 4-way outcome matching `GFABI1` tags (`OK(0) <= FAIL(1) <= CANCEL(2) <= HALT(3)`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Outcome4<T, E> {
    Ok(T) = 0,
    Fail(E) = 1,
    Cancel(CancelReason) = 2,
    Halt(HaltReason) = 3,
}

/// Non-`Ok` exit payload enabling standard Rust `?` propagation over [`Outcome4`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Outcome4Exit<E> {
    Fail(E),
    Cancel(CancelReason),
    Halt(HaltReason),
}

impl<E> Outcome4Exit<E> {
    /// Returns the non-`Ok` [`Outcome4Tag`] for this exit payload.
    #[must_use]
    pub const fn tag(&self) -> Outcome4Tag {
        match self {
            Self::Fail(_) => Outcome4Tag::Fail,
            Self::Cancel(_) => Outcome4Tag::Cancel,
            Self::Halt(_) => Outcome4Tag::Halt,
        }
    }

    /// Transforms the `Fail` error payload using `f`, leaving `Cancel` and `Halt` unchanged.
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
    /// Returns the four-way [`Outcome4Tag`] discriminant of this outcome.
    #[must_use]
    pub const fn tag(&self) -> Outcome4Tag {
        match self {
            Self::Ok(_) => Outcome4Tag::Ok,
            Self::Fail(_) => Outcome4Tag::Fail,
            Self::Cancel(_) => Outcome4Tag::Cancel,
            Self::Halt(_) => Outcome4Tag::Halt,
        }
    }

    /// Returns the frozen `GFABI1` numeric tag (`0=OK`, `1=FAIL`, `2=CANCEL`, `3=HALT`).
    #[must_use]
    pub const fn abi_tag(&self) -> u8 {
        self.tag().rank()
    }
    /// Returns `true` if this outcome is [`Outcome4::Ok`].
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }
    /// Returns `true` if this outcome is [`Outcome4::Fail`].
    #[must_use]
    pub const fn is_fail(&self) -> bool {
        matches!(self, Self::Fail(_))
    }
    /// Returns `true` if this outcome is [`Outcome4::Cancel`].
    #[must_use]
    pub const fn is_cancel(&self) -> bool {
        matches!(self, Self::Cancel(_))
    }
    /// Returns `true` if this outcome is [`Outcome4::Halt`].
    #[must_use]
    pub const fn is_terminal_halt(&self) -> bool {
        matches!(self, Self::Halt(_))
    }

    /// Maps an `Ok` value using `f`, preserving `Fail`, `Cancel`, and `Halt`.
    pub fn map<U, F: FnOnce(T) -> U>(self, f: F) -> Outcome4<U, E> {
        self.and_then(|v| Outcome4::Ok(f(v)))
    }

    /// Maps a `Fail` error using `f`, preserving `Ok`, `Cancel`, and `Halt`.
    pub fn map_err<E2, F: FnOnce(E) -> E2>(self, f: F) -> Outcome4<T, E2> {
        self.or_else(|e| Outcome4::Fail(f(e)))
    }

    /// Chains a fallible continuation `f` when `self` is `Ok`.
    pub fn and_then<U, F: FnOnce(T) -> Outcome4<U, E>>(self, f: F) -> Outcome4<U, E> {
        match self {
            Self::Ok(v) => f(v),
            Self::Fail(e) => Outcome4::Fail(e),
            Self::Cancel(r) => Outcome4::Cancel(r),
            Self::Halt(r) => Outcome4::Halt(r),
        }
    }

    /// Recovers strictly from `Fail(E)`; `Cancel` and `Halt` pass through unchanged.
    pub fn or_else<E2, F: FnOnce(E) -> Outcome4<T, E2>>(self, f: F) -> Outcome4<T, E2> {
        match self {
            Self::Ok(v) => Outcome4::Ok(v),
            Self::Fail(e) => f(e),
            Self::Cancel(r) => Outcome4::Cancel(r),
            Self::Halt(r) => Outcome4::Halt(r),
        }
    }

    /// Converts this outcome into a standard `Result` for `?` propagation.
    ///
    /// # Errors
    /// Returns [`Outcome4Exit::Fail`], [`Outcome4Exit::Cancel`], or
    /// [`Outcome4Exit::Halt`] when `self` is not [`Outcome4::Ok`].
    pub fn into_result(self) -> Result<T, Outcome4Exit<E>> {
        match self {
            Self::Ok(v) => Ok(v),
            Self::Fail(e) => Err(Outcome4Exit::Fail(e)),
            Self::Cancel(r) => Err(Outcome4Exit::Cancel(r)),
            Self::Halt(r) => Err(Outcome4Exit::Halt(r)),
        }
    }

    /// Reconstructs an [`Outcome4`] from a [`Result<T, Outcome4Exit<E>>`].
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
            Self::Cancel(r) => WireOutcome4::cancel(r.code()),
            Self::Halt(r) => WireOutcome4::halt(r.code()),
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
    Strict,
    Iso,
    Adj,
}

/// Categorization of a tracked `Box1` linear resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinearResourceKind {
    BufLease,
    DbTx,
    ZstLinear,
    Custom(&'static str),
}

/// Registered cleanup handler metadata for a `Box1` linear resource.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CleanupHandler {
    pub cleanup_id: u32,
    pub label: String,
    pub is_sync_total: bool,
    pub is_compensating: bool,
}

impl CleanupHandler {
    /// Constructs a synchronous, total, zero-alloc cleanup handler for `Tier L-Iso`/`L-Adj`.
    #[must_use]
    pub fn sync_total(cleanup_id: u32, label: impl Into<String>) -> Self {
        Self {
            cleanup_id,
            label: label.into(),
            is_sync_total: true,
            is_compensating: false,
        }
    }
    /// Constructs an asynchronous compensating cleanup handler for `Tier L-Adj`.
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
    pub id: u64,
    pub name: String,
    pub kind: LinearResourceKind,
    pub tier: UnwindTier,
    pub cleanup: Option<CleanupHandler>,
    pub consumed: bool,
}

/// A single scheduled step in a deterministic LIFO unwind plan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CleanupStep {
    pub obligation_id: u64,
    pub resource_name: String,
    pub kind: LinearResourceKind,
    pub handler: CleanupHandler,
}

/// Error returned when a linear obligation invariant is violated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LinearUnwindError {
    MissingCleanupHandler {
        obligation_id: u64,
        resource_name: String,
        exit_tag: Outcome4Tag,
        code: &'static str,
    },
    StrictTierEarlyExit {
        obligation_id: u64,
        resource_name: String,
        exit_tag: Outcome4Tag,
        code: &'static str,
    },
    InvalidIsoCleanup {
        obligation_id: u64,
        resource_name: String,
        code: &'static str,
    },
    UnconsumedResource {
        obligation_id: u64,
        resource_name: String,
        code: &'static str,
    },
    UnknownObligation {
        obligation_id: u64,
    },
    AlreadyConsumed {
        obligation_id: u64,
    },
    DuplicateCleanupHandler {
        obligation_id: u64,
    },
}

impl LinearUnwindError {
    /// Returns the canonical `E-MEM-*` diagnostic code associated with this error, if any.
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
    pub primary_tag: Outcome4Tag,
    pub effective_tag: Outcome4Tag,
    pub executed_lifo: Vec<CleanupStep>,
    pub suppressed: SuppressedCleanupRing<4>,
}

/// Tracks active `Box1` linear obligations and executes deterministic LIFO unwinds.
#[derive(Debug, Clone, Default)]
pub struct LinearUnwindTracker {
    next_id: u64,
    obligations: Vec<LinearObligation>,
}

impl LinearUnwindTracker {
    /// Creates an empty [`LinearUnwindTracker`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_id: 1,
            obligations: Vec::new(),
        }
    }

    fn active_mut(
        &mut self,
        obligation_id: u64,
    ) -> Result<&mut LinearObligation, LinearUnwindError> {
        let ob = self
            .obligations
            .iter_mut()
            .find(|o| o.id == obligation_id)
            .ok_or(LinearUnwindError::UnknownObligation { obligation_id })?;
        if ob.consumed {
            return Err(LinearUnwindError::AlreadyConsumed { obligation_id });
        }
        Ok(ob)
    }

    /// Registers a newly acquired linear (`Box1`) resource and returns its obligation ID.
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

    /// Attaches a deterministic cleanup handler to an active linear obligation.
    ///
    /// # Errors
    /// Returns [`LinearUnwindError::UnknownObligation`] if `obligation_id` is absent,
    /// [`LinearUnwindError::AlreadyConsumed`] if already consumed,
    /// [`LinearUnwindError::DuplicateCleanupHandler`] if a handler is already registered,
    /// or [`LinearUnwindError::InvalidIsoCleanup`] if a `Tier L-Iso` resource registers a
    /// non-total/non-synchronous handler.
    pub fn register_cleanup(
        &mut self,
        obligation_id: u64,
        handler: CleanupHandler,
    ) -> Result<(), LinearUnwindError> {
        let ob = self.active_mut(obligation_id)?;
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

    /// Marks `obligation_id` as explicitly consumed along the normal execution path.
    ///
    /// # Errors
    /// Returns [`LinearUnwindError::UnknownObligation`] if `obligation_id` is absent or
    /// [`LinearUnwindError::AlreadyConsumed`] if it was already consumed.
    pub fn consume(&mut self, obligation_id: u64) -> Result<(), LinearUnwindError> {
        self.active_mut(obligation_id)?.consumed = true;
        Ok(())
    }

    /// Returns the number of currently unconsumed linear obligations.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.obligations.iter().filter(|o| !o.consumed).count()
    }

    /// Returns all tracked linear obligations in acquisition order.
    #[must_use]
    pub fn obligations(&self) -> &[LinearObligation] {
        &self.obligations
    }

    /// Verifies linear-obligation soundness for any recovery-boundary exit outcome (`Ok`, `Fail`, `Cancel`, `Halt`).
    ///
    /// On [`Outcome4Tag::Ok`] this delegates to [`Self::verify_normal_exit`]; on early-exit
    /// outcomes (`Fail`, `Cancel`, `Halt`) this delegates to [`Self::verify_early_exit`] so
    /// Recovery Algebra `R1..=R8` cannot unwind past an unconsumed `Tier L-Strict` obligation
    /// or an `L-Iso`/`L-Adj` obligation lacking a valid cleanup handler.
    ///
    /// # Errors
    /// Returns [`LinearUnwindError`] if any active linear obligation violates normal or early-exit rules.
    pub fn verify_recovery_exit(&self, exit_tag: Outcome4Tag) -> Result<(), LinearUnwindError> {
        match exit_tag {
            Outcome4Tag::Ok => self.verify_normal_exit(),
            Outcome4Tag::Fail | Outcome4Tag::Cancel | Outcome4Tag::Halt => {
                let _ = self.verify_early_exit(exit_tag)?;
                Ok(())
            }
        }
    }

    /// Verifies that a sequence of static LIFO drop root IDs matches the active linear obligations tracked for an [`UnwindTier`].
    ///
    /// Under [`UnwindTier::Strict`], active linear obligations must appear in exact
    /// reverse-acquisition (LIFO) order in `static_lifo_roots` with zero leaked or omitted
    /// handles. Under [`UnwindTier::Adj`], every active linear obligation must be covered by
    /// `static_lifo_roots` (rejecting leaked linear handles) and carry a cleanup handler.
    /// Under [`UnwindTier::Iso`], every active obligation must carry a synchronous, total
    /// cleanup handler (`is_sync_total == true`).
    ///
    /// # Errors
    /// Returns:
    /// - [`LinearUnwindError::UnknownObligation`] if `static_lifo_roots` references an ID that
    ///   is not a currently active linear obligation;
    /// - [`LinearUnwindError::UnconsumedResource`] if any active linear obligation is omitted
    ///   from `static_lifo_roots` on a non-[`UnwindTier::Iso`] unwind path;
    /// - [`LinearUnwindError::StrictTierEarlyExit`] if `tier == UnwindTier::Strict` and
    ///   `static_lifo_roots` violates exact reverse-acquisition LIFO order;
    /// - [`LinearUnwindError::MissingCleanupHandler`] if an active `Adj`/`Iso` obligation
    ///   lacks a registered cleanup handler;
    /// - [`LinearUnwindError::InvalidIsoCleanup`] if an active `Iso` obligation's cleanup
    ///   handler is not synchronous and total.
    pub fn verify_static_lifo_alignment(
        &self,
        static_lifo_roots: &[u32],
        tier: UnwindTier,
    ) -> Result<(), LinearUnwindError> {
        let active_lifo: Vec<&LinearObligation> = self
            .obligations
            .iter()
            .rev()
            .filter(|o| !o.consumed)
            .collect();

        for &root_id in static_lifo_roots {
            let oid = u64::from(root_id);
            if !active_lifo.iter().any(|o| o.id == oid) {
                return Err(LinearUnwindError::UnknownObligation { obligation_id: oid });
            }
        }

        match tier {
            UnwindTier::Strict => {
                for ob in &active_lifo {
                    if !static_lifo_roots.iter().any(|&r| u64::from(r) == ob.id) {
                        return Err(LinearUnwindError::UnconsumedResource {
                            obligation_id: ob.id,
                            resource_name: ob.name.clone(),
                            code: ERR_LINEAR_LEAK,
                        });
                    }
                }
                if static_lifo_roots.len() != active_lifo.len()
                    && let Some(first_ob) = active_lifo.first()
                {
                    return Err(LinearUnwindError::StrictTierEarlyExit {
                        obligation_id: first_ob.id,
                        resource_name: first_ob.name.clone(),
                        exit_tag: Outcome4Tag::Cancel,
                        code: ERR_LINEAR_EARLY_EXIT,
                    });
                }
                for (ob, &root_id) in active_lifo.iter().zip(static_lifo_roots.iter()) {
                    if ob.id != u64::from(root_id) {
                        return Err(LinearUnwindError::StrictTierEarlyExit {
                            obligation_id: ob.id,
                            resource_name: ob.name.clone(),
                            exit_tag: Outcome4Tag::Cancel,
                            code: ERR_LINEAR_EARLY_EXIT,
                        });
                    }
                }
                Ok(())
            }
            UnwindTier::Adj => {
                for ob in &active_lifo {
                    if !static_lifo_roots.iter().any(|&r| u64::from(r) == ob.id) {
                        return Err(LinearUnwindError::UnconsumedResource {
                            obligation_id: ob.id,
                            resource_name: ob.name.clone(),
                            code: ERR_LINEAR_LEAK,
                        });
                    }
                    if ob.cleanup.is_none() {
                        return Err(LinearUnwindError::MissingCleanupHandler {
                            obligation_id: ob.id,
                            resource_name: ob.name.clone(),
                            exit_tag: Outcome4Tag::Cancel,
                            code: ERR_LINEAR_EARLY_EXIT,
                        });
                    }
                }
                Ok(())
            }
            UnwindTier::Iso => {
                for ob in &active_lifo {
                    let Some(handler) = &ob.cleanup else {
                        return Err(LinearUnwindError::MissingCleanupHandler {
                            obligation_id: ob.id,
                            resource_name: ob.name.clone(),
                            exit_tag: Outcome4Tag::Cancel,
                            code: ERR_LINEAR_EARLY_EXIT,
                        });
                    };
                    if !handler.is_sync_total {
                        return Err(LinearUnwindError::InvalidIsoCleanup {
                            obligation_id: ob.id,
                            resource_name: ob.name.clone(),
                            code: ERR_LINEAR_ISO_CLEANUP,
                        });
                    }
                }
                Ok(())
            }
        }
    }

    /// Verifies that all tracked linear obligations have been consumed before normal exit.
    ///
    /// # Errors
    /// Returns [`LinearUnwindError::UnconsumedResource`] if any obligation remains unconsumed.
    pub fn verify_normal_exit(&self) -> Result<(), LinearUnwindError> {
        if let Some(ob) = self.obligations.iter().rev().find(|o| !o.consumed) {
            return Err(LinearUnwindError::UnconsumedResource {
                obligation_id: ob.id,
                resource_name: ob.name.clone(),
                code: ERR_LINEAR_LEAK,
            });
        }
        Ok(())
    }

    /// Builds the LIFO cleanup plan required for an early exit with `exit_tag`.
    ///
    /// # Errors
    /// Returns [`LinearUnwindError::StrictTierEarlyExit`] if any live obligation is in
    /// `Tier L-Strict`, [`LinearUnwindError::MissingCleanupHandler`] if a `Tier L-Iso`/`L-Adj`
    /// obligation lacks a handler, or [`LinearUnwindError::InvalidIsoCleanup`] if a
    /// `Tier L-Iso` handler is not synchronous and total.
    pub fn verify_early_exit(
        &self,
        exit_tag: Outcome4Tag,
    ) -> Result<Vec<CleanupStep>, LinearUnwindError> {
        let mut plan = Vec::new();
        for ob in self.obligations.iter().rev().filter(|o| !o.consumed) {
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

    /// Executes the verified LIFO cleanup plan for an early exit, recording secondary
    /// cleanup failures into `SuppressedCleanupRing<4>` without overwriting `exit_tag`.
    ///
    /// # Errors
    /// Propagates any [`LinearUnwindError`] from [`Self::verify_early_exit`].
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
            let (tag, code) = run_cleanup(step);
            if tag != Outcome4Tag::Ok {
                suppressed.push(SuppressedCleanupEntry {
                    tag,
                    cleanup_id: step.handler.cleanup_id,
                    code,
                });
                if tag == Outcome4Tag::Halt {
                    effective_tag = merge_outcomes(effective_tag, tag);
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
#[path = "outcome4_tests.rs"]
mod tests;
