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
    #[must_use]
    pub const fn tag(&self) -> Outcome4Tag {
        match self {
            Self::Fail(_) => Outcome4Tag::Fail,
            Self::Cancel(_) => Outcome4Tag::Cancel,
            Self::Halt(_) => Outcome4Tag::Halt,
        }
    }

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
    #[must_use]
    pub const fn tag(&self) -> Outcome4Tag {
        match self {
            Self::Ok(_) => Outcome4Tag::Ok,
            Self::Fail(_) => Outcome4Tag::Fail,
            Self::Cancel(_) => Outcome4Tag::Cancel,
            Self::Halt(_) => Outcome4Tag::Halt,
        }
    }

    #[must_use]
    pub const fn abi_tag(&self) -> u8 {
        self.tag().rank()
    }
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }
    #[must_use]
    pub const fn is_fail(&self) -> bool {
        matches!(self, Self::Fail(_))
    }
    #[must_use]
    pub const fn is_cancel(&self) -> bool {
        matches!(self, Self::Cancel(_))
    }
    #[must_use]
    pub const fn is_terminal_halt(&self) -> bool {
        matches!(self, Self::Halt(_))
    }

    pub fn map<U, F: FnOnce(T) -> U>(self, f: F) -> Outcome4<U, E> {
        self.and_then(|v| Outcome4::Ok(f(v)))
    }

    pub fn map_err<E2, F: FnOnce(E) -> E2>(self, f: F) -> Outcome4<T, E2> {
        self.or_else(|e| Outcome4::Fail(f(e)))
    }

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

    pub fn into_result(self) -> Result<T, Outcome4Exit<E>> {
        match self {
            Self::Ok(v) => Ok(v),
            Self::Fail(e) => Err(Outcome4Exit::Fail(e)),
            Self::Cancel(r) => Err(Outcome4Exit::Cancel(r)),
            Self::Halt(r) => Err(Outcome4Exit::Halt(r)),
        }
    }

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
    #[must_use]
    pub fn sync_total(cleanup_id: u32, label: impl Into<String>) -> Self {
        Self {
            cleanup_id,
            label: label.into(),
            is_sync_total: true,
            is_compensating: false,
        }
    }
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

    pub fn consume(&mut self, obligation_id: u64) -> Result<(), LinearUnwindError> {
        self.active_mut(obligation_id)?.consumed = true;
        Ok(())
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.obligations.iter().filter(|o| !o.consumed).count()
    }

    #[must_use]
    pub fn obligations(&self) -> &[LinearObligation] {
        &self.obligations
    }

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
mod tests {
    use super::*;

    fn acquire_lease_adj(tracker: &mut LinearUnwindTracker) -> u64 {
        let id = tracker.acquire("io_buf", LinearResourceKind::BufLease, UnwindTier::Adj);
        tracker
            .register_cleanup(
                id,
                CleanupHandler::compensating(101, "BufLease::orphan_cancel"),
            )
            .expect("register BufLease cleanup");
        id
    }

    #[test]
    fn outcome4_all_four_tags_match_gfabi1_and_combinators() {
        let ok: Outcome4<u32, &str> = Outcome4::Ok(21);
        let fail: Outcome4<u32, &str> = Outcome4::Fail("bad_input");
        let cancel: Outcome4<u32, &str> = Outcome4::Cancel(CancelReason::DeadlineExceeded);
        let halt: Outcome4<u32, &str> =
            Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::DivByZero));

        for (out, tag, is_halt) in [
            (&ok, WireOutcome4::TAG_OK, false),
            (&fail, WireOutcome4::TAG_FAIL, false),
            (&cancel, WireOutcome4::TAG_CANCEL, false),
            (&halt, WireOutcome4::TAG_HALT, true),
        ] {
            assert_eq!((out.abi_tag(), out.is_terminal_halt()), (tag, is_halt));
        }
        assert!(ok.is_ok() && fail.is_fail() && cancel.is_cancel());

        assert_eq!(ok.clone().map(|x| x * 2), Outcome4::Ok(42));
        assert_eq!(ok.and_then(|x| Outcome4::Ok(x + 1)), Outcome4::Ok(22));
        for non_ok in [&fail, &cancel, &halt] {
            assert_eq!(non_ok.clone().map(|x| x * 2), *non_ok);
            assert_eq!(non_ok.clone().and_then(|x| Outcome4::Ok(x + 1)), *non_ok);
        }
        assert_eq!(
            fail.or_else(|_| Outcome4::<u32, &str>::Ok(99)),
            Outcome4::Ok(99)
        );
        for unrec in [&cancel, &halt] {
            assert_eq!(
                unrec.clone().or_else(|_| Outcome4::<u32, &str>::Ok(99)),
                *unrec
            );
        }
        let wire_halt = halt.to_wire(0, 0);
        assert_eq!(
            (wire_halt.tag, wire_halt.code_or_meta, wire_halt.pad0),
            (3, 0x0011, [0u8; 7])
        );
    }

    #[test]
    fn outcome4_question_mark_propagation() {
        let pipeline = |s1: Outcome4<u32, &'static str>, s2: Outcome4<u32, &'static str>| {
            Outcome4::from_result((|| Ok(s1.into_result()? + s2.into_result()?))())
        };
        let halt = Outcome4::Halt(HaltReason::ArithFault(ArithFaultCode::Overflow));
        for (a, b, expected) in [
            (Outcome4::Ok(10), Outcome4::Ok(32), Outcome4::Ok(42)),
            (
                Outcome4::Fail("step1_err"),
                Outcome4::Ok(32),
                Outcome4::Fail("step1_err"),
            ),
            (
                Outcome4::Ok(10),
                Outcome4::Cancel(CancelReason::ParentScope),
                Outcome4::Cancel(CancelReason::ParentScope),
            ),
            (halt.clone(), Outcome4::Fail("unreachable"), halt),
        ] {
            assert_eq!(pipeline(a, b), expected);
        }
    }

    #[test]
    fn dual_linear_resources_buf_lease_and_db_tx_lifo_cleanup_on_fail_and_cancel() {
        for exit_tag in [Outcome4Tag::Fail, Outcome4Tag::Cancel] {
            let mut tracker = LinearUnwindTracker::new();
            let lease_id = acquire_lease_adj(&mut tracker);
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
                        (Outcome4Tag::Fail, 500)
                    } else {
                        (Outcome4Tag::Ok, 0)
                    }
                })
                .expect("unwind succeeds");

            assert_eq!(
                order,
                vec![
                    (
                        tx_id,
                        LinearResourceKind::DbTx,
                        "Db.Tx::rollback".to_string()
                    ),
                    (
                        lease_id,
                        LinearResourceKind::BufLease,
                        "BufLease::orphan_cancel".to_string()
                    ),
                ]
            );
            assert_eq!(
                (report.primary_tag, report.effective_tag),
                (exit_tag, exit_tag)
            );
            assert_eq!(
                (
                    report.suppressed.len(),
                    report.suppressed.highest_suppressed()
                ),
                (1, Outcome4Tag::Fail)
            );
            assert_eq!(tracker.active_count(), 0);
            assert!(tracker.verify_normal_exit().is_ok());
        }
    }

    #[test]
    fn rejects_leaked_linear_resource_without_cleanup_on_early_exit() {
        let mut tracker = LinearUnwindTracker::new();
        let _ = acquire_lease_adj(&mut tracker);
        let tx_id = tracker.acquire("db_tx", LinearResourceKind::DbTx, UnwindTier::Adj);

        let err = tracker
            .verify_early_exit(Outcome4Tag::Fail)
            .expect_err("reject leaked Db.Tx");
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
        assert_eq!(
            tracker
                .verify_early_exit(Outcome4Tag::Cancel)
                .expect_err("reject Cancel")
                .diagnostic_code(),
            Some("E-MEM-LINEAR-EARLY-EXIT")
        );
        assert_eq!(
            tracker
                .verify_normal_exit()
                .expect_err("reject normal leak")
                .diagnostic_code(),
            Some("E-MEM-LINEAR-LEAK")
        );
    }

    #[test]
    fn enforces_tier_strict_and_tier_iso_rules() {
        let mut strict = LinearUnwindTracker::new();
        let tok_id = strict.acquire(
            "lock_tok",
            LinearResourceKind::ZstLinear,
            UnwindTier::Strict,
        );
        strict
            .register_cleanup(tok_id, CleanupHandler::sync_total(1, "ZstLinear::release"))
            .expect("handler allowed");
        assert_eq!(
            strict
                .verify_early_exit(Outcome4Tag::Fail)
                .expect_err("Strict rejects")
                .diagnostic_code(),
            Some("E-MEM-LINEAR-EARLY-EXIT")
        );
        strict.consume(tok_id).expect("consume token");
        assert!(strict.verify_early_exit(Outcome4Tag::Fail).is_ok());

        let mut iso = LinearUnwindTracker::new();
        let buf_id = iso.acquire("iso_buf", LinearResourceKind::BufLease, UnwindTier::Iso);
        assert_eq!(
            iso.register_cleanup(buf_id, CleanupHandler::compensating(2, "async_cleanup"))
                .expect_err("Iso rejects")
                .diagnostic_code(),
            Some("E-MEM-LINEAR-ISO-CLEANUP")
        );
    }
}
