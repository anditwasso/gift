#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Recovery Algebra static validator, 5-level `IdempotencyKind` lattice,
//! 8 Recovery Algebra Laws (`R1..=R8`), and canonical 6x6 recovery combinator nesting matrix.

use crate::Outcome4Tag;

pub const ERR_RETRY_NON_IDEMPOTENT: &str = "E-REC-RETRY-NON-IDEMPOTENT";
pub const ERR_COMPENSATE_NON_IDEMPOTENT: &str = "E-REC-COMPENSATE-NON-IDEMPOTENT";
pub const ERR_FORBIDDEN_AUTO_RETRY: &str = "E-REC-FORBIDDEN-AUTO-RETRY";
pub const ERR_NON_MONOTONIC_DEADLINE: &str = "E-REC-NON-MONOTONIC-DEADLINE";
pub const ERR_NESTED_COMPENSATE: &str = "E-REC-NESTED-COMPENSATE";
pub const ERR_INVALID_NESTING: &str = "E-REC-INVALID-NESTING";
pub const ERR_UNBOUNDED_RECURSION: &str = "E-REC-UNBOUNDED-RECURSION";
pub const ERR_TX_IN_PARALLEL: &str = "E-REC-TX-IN-PARALLEL";
pub const ERR_IDEMPOTENCY_KEY_EPOCH: &str = "E-REC-IDEMPOTENCY-KEY-EPOCH";
pub const MAX_RETRY_ATTEMPTS: u32 = 1024;

/// 5-level totally ordered idempotency lattice:
/// `NonIdempotent < Compensatable < KeyedIdempotent < NaturallyIdempotent < Pure`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum IdempotencyKind {
    NonIdempotent = 0,
    Compensatable = 1,
    KeyedIdempotent = 2,
    NaturallyIdempotent = 3,
    Pure = 4,
}

impl IdempotencyKind {
    /// Returns the lattice meet (greatest lower bound) of `self` and `other`.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }

    /// Returns the lattice join (least upper bound) of `self` and `other`.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        if (self as u8) >= (other as u8) {
            self
        } else {
            other
        }
    }

    /// Returns `true` if `self` is at least as strong as `required` in the idempotency lattice.
    #[must_use]
    pub const fn satisfies(self, required: Self) -> bool {
        (self as u8) >= (required as u8)
    }

    /// Returns `true` if an operation with this idempotency level can be safely retried.
    #[must_use]
    pub const fn is_retry_safe(self, has_idempotency_key: bool) -> bool {
        match self {
            Self::Pure | Self::NaturallyIdempotent => true,
            Self::KeyedIdempotent => has_idempotency_key,
            Self::Compensatable | Self::NonIdempotent => false,
        }
    }
}

/// The 8 static Recovery Algebra Laws (`R1..=R8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RecoveryLaw {
    R1RetryIdempotency = 1,
    R2CompensatorIdempotency = 2,
    R3CancelHaltAbsorption = 3,
    R4MonotonicDeadline = 4,
    R5NoNestedCompensate = 5,
    R6CombinatorNestingMatrix = 6,
    R7BoundedRecovery = 7,
    R8EpochPurityAndParallelTx = 8,
}

/// The 6 canonical recovery combinators forming the 6x6 nesting matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum RecoveryCombinator {
    Retry = 0,
    Timeout = 1,
    Compensate = 2,
    Fallback = 3,
    CircuitBreaker = 4,
    Bulkhead = 5,
}

impl RecoveryCombinator {
    pub const ALL: [Self; 6] = [
        Self::Retry,
        Self::Timeout,
        Self::Compensate,
        Self::Fallback,
        Self::CircuitBreaker,
        Self::Bulkhead,
    ];

    /// Returns the `0..6` row/column index of this combinator in [`NESTING_MATRIX`].
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Verdict for a single `(outer, inner)` cell in the 6x6 combinator nesting matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NestingVerdict {
    Allowed,
    Forbidden {
        law: RecoveryLaw,
        code: &'static str,
        reason: &'static str,
    },
}

impl NestingVerdict {
    /// Returns `true` if this nesting verdict permits the combinator composition.
    #[must_use]
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }
}

const A: NestingVerdict = NestingVerdict::Allowed;
const fn forbid(law: RecoveryLaw, code: &'static str, reason: &'static str) -> NestingVerdict {
    NestingVerdict::Forbidden { law, code, reason }
}
const fn r6(reason: &'static str) -> NestingVerdict {
    forbid(
        RecoveryLaw::R6CombinatorNestingMatrix,
        ERR_INVALID_NESTING,
        reason,
    )
}

/// Canonical 6x6 recovery combinator nesting matrix indexed as `[outer][inner]`.
/// Order: `0=Retry, 1=Timeout, 2=Compensate, 3=Fallback, 4=CircuitBreaker, 5=Bulkhead`.
pub const NESTING_MATRIX: [[NestingVerdict; 6]; 6] = [
    [
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_UNBOUNDED_RECURSION,
            "nested Retry(Retry) causes multiplicative retry storms",
        ),
        A,
        A,
        r6("inner Fallback masks Fail from outer Retry; wrap Fallback outside Retry"),
        A,
        A,
    ],
    [A, A, A, A, A, A],
    [
        A,
        A,
        forbid(
            RecoveryLaw::R5NoNestedCompensate,
            ERR_NESTED_COMPENSATE,
            "nested Compensate(Compensate) violates flat LIFO saga rollback",
        ),
        A,
        A,
        A,
    ],
    [A, A, A, A, A, A],
    [
        r6(
            "inner Retry hides per-attempt failures from outer CircuitBreaker; wrap Retry outside CircuitBreaker",
        ),
        A,
        A,
        r6(
            "inner Fallback blinds outer CircuitBreaker from observing Fail; wrap Fallback outside CircuitBreaker",
        ),
        r6("nested CircuitBreaker(CircuitBreaker) creates split-brain trip states"),
        A,
    ],
    [
        r6(
            "Bulkhead(Retry) holds concurrency permits during retry backoff; wrap Retry outside Bulkhead",
        ),
        A,
        A,
        A,
        A,
        r6("nested Bulkhead(Bulkhead) on the same call path risks permit starvation/deadlock"),
    ],
];

/// Static validation error emitted when a recovery specification violates `R1..=R8`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecoveryError {
    pub law: RecoveryLaw,
    pub code: &'static str,
    pub message: String,
}

impl RecoveryError {
    /// Constructs a [`RecoveryError`] for `law`, diagnostic `code`, and `message`.
    #[must_use]
    pub fn new(law: RecoveryLaw, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            law,
            code,
            message: message.into(),
        }
    }
}

/// Static specification of a `Retry` combinator checked against `R1`, `R3`, `R7`, `R8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RetrySpec {
    pub idempotency: IdempotencyKind,
    pub has_idempotency_key: bool,
    pub key_uses_code_epoch: bool,
    pub max_attempts: u32,
    pub intercepts_cancel_or_halt: bool,
    pub target_tag: Outcome4Tag,
}

/// Static specification of a `Compensate` combinator checked against `R2`, `R8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompensateSpec {
    pub forward_idempotency: IdempotencyKind,
    pub compensator_idempotency: IdempotencyKind,
    pub compensator_has_key: bool,
    pub key_uses_code_epoch: bool,
    pub inside_parallel_fanout: bool,
}

/// Static specification of a `Timeout` combinator checked against `R4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimeoutSpec {
    pub duration_ms: u64,
    pub outer_deadline_ms: Option<u64>,
    pub is_monotonic_clock: bool,
}

fn ensure(
    cond: bool,
    law: RecoveryLaw,
    code: &'static str,
    msg: impl FnOnce() -> String,
) -> Result<(), RecoveryError> {
    if cond {
        Ok(())
    } else {
        Err(RecoveryError::new(law, code, msg()))
    }
}

fn check_epoch_purity(
    has_key: bool,
    uses_epoch: bool,
    msg: &'static str,
) -> Result<(), RecoveryError> {
    ensure(
        !(has_key && uses_epoch),
        RecoveryLaw::R8EpochPurityAndParallelTx,
        ERR_IDEMPOTENCY_KEY_EPOCH,
        || msg.to_owned(),
    )
}

/// Looks up the static 6x6 nesting verdict for `(outer, inner)`.
#[must_use]
pub const fn lookup_nesting(
    outer: RecoveryCombinator,
    inner: RecoveryCombinator,
) -> NestingVerdict {
    NESTING_MATRIX[outer.index()][inner.index()]
}

/// Validates a `Retry` combinator against laws `R1`, `R3`, `R7`, and `R8`.
///
/// # Errors
///
/// Returns [`RecoveryError`] if the retry intercepts `Cancel` or `Halt` (`R3`), has
/// `max_attempts` outside `1..=MAX_RETRY_ATTEMPTS` (`R7`), targets a non-idempotent
/// operation (`R1`), or derives its idempotency key from `code_epoch` (`R8`).
pub fn validate_retry(spec: RetrySpec) -> Result<(), RecoveryError> {
    ensure(
        !spec.intercepts_cancel_or_halt && spec.target_tag == Outcome4Tag::Fail,
        RecoveryLaw::R3CancelHaltAbsorption,
        ERR_FORBIDDEN_AUTO_RETRY,
        || {
            "Retry may only recover Outcome4::Fail and must never intercept Cancel or Halt"
                .to_owned()
        },
    )?;
    ensure(
        (1..=MAX_RETRY_ATTEMPTS).contains(&spec.max_attempts),
        RecoveryLaw::R7BoundedRecovery,
        ERR_UNBOUNDED_RECURSION,
        || {
            format!(
                "Retry max_attempts ({}) must be in 1..={MAX_RETRY_ATTEMPTS}",
                spec.max_attempts
            )
        },
    )?;
    ensure(
        spec.idempotency.is_retry_safe(spec.has_idempotency_key),
        RecoveryLaw::R1RetryIdempotency,
        ERR_RETRY_NON_IDEMPOTENT,
        || {
            format!(
                "cannot retry operation with idempotency {:?} (has_key={})",
                spec.idempotency, spec.has_idempotency_key
            )
        },
    )?;
    check_epoch_purity(
        spec.has_idempotency_key,
        spec.key_uses_code_epoch,
        "IdempotencyKey must not derive from code_epoch across rolling upgrades",
    )
}

/// Validates a `Compensate` combinator against laws `R2` and `R8`.
///
/// # Errors
///
/// Returns [`RecoveryError`] if the forward action is not compensatable or the compensator is
/// not retry-safe (`R2`), if the compensator idempotency key depends on `code_epoch` (`R8`),
/// or if compensation is scheduled inside an uncoordinated parallel fan-out (`R8`).
pub fn validate_compensate(spec: CompensateSpec) -> Result<(), RecoveryError> {
    ensure(
        spec.forward_idempotency
            .satisfies(IdempotencyKind::Compensatable),
        RecoveryLaw::R2CompensatorIdempotency,
        ERR_COMPENSATE_NON_IDEMPOTENT,
        || {
            format!(
                "forward action with idempotency {:?} cannot be compensated",
                spec.forward_idempotency
            )
        },
    )?;
    ensure(
        spec.compensator_idempotency
            .is_retry_safe(spec.compensator_has_key),
        RecoveryLaw::R2CompensatorIdempotency,
        ERR_COMPENSATE_NON_IDEMPOTENT,
        || {
            format!(
                "compensator with idempotency {:?} (has_key={}) is not idempotent",
                spec.compensator_idempotency, spec.compensator_has_key
            )
        },
    )?;
    check_epoch_purity(
        spec.compensator_has_key,
        spec.key_uses_code_epoch,
        "compensator IdempotencyKey must not derive from code_epoch",
    )?;
    ensure(
        !spec.inside_parallel_fanout,
        RecoveryLaw::R8EpochPurityAndParallelTx,
        ERR_TX_IN_PARALLEL,
        || {
            "compensatable transaction cannot execute inside uncoordinated parallel fan-out"
                .to_owned()
        },
    )
}

/// Validates a `Timeout` combinator against law `R4`.
///
/// # Errors
///
/// Returns [`RecoveryError`] if the timeout does not use a monotonic clock, has a zero
/// `duration_ms`, or exceeds `outer_deadline_ms`.
pub fn validate_timeout(spec: TimeoutSpec) -> Result<(), RecoveryError> {
    let law = RecoveryLaw::R4MonotonicDeadline;
    ensure(
        spec.is_monotonic_clock,
        law,
        ERR_NON_MONOTONIC_DEADLINE,
        || "Timeout deadline must use a monotonic clock, not wall-clock time".to_owned(),
    )?;
    ensure(
        spec.duration_ms > 0,
        law,
        ERR_NON_MONOTONIC_DEADLINE,
        || "Timeout duration_ms must be strictly positive".to_owned(),
    )?;
    if let Some(outer) = spec.outer_deadline_ms {
        ensure(
            spec.duration_ms <= outer,
            law,
            ERR_NON_MONOTONIC_DEADLINE,
            || {
                format!(
                    "inner timeout ({} ms) exceeds enclosing outer deadline ({outer} ms)",
                    spec.duration_ms
                )
            },
        )?;
    }
    Ok(())
}

/// Validates nesting `outer(inner)` against the canonical 6x6 matrix (`R5` and `R6`).
///
/// # Errors
///
/// Returns [`RecoveryError`] if `(outer, inner)` is forbidden by [`NESTING_MATRIX`].
pub fn validate_nesting(
    outer: RecoveryCombinator,
    inner: RecoveryCombinator,
) -> Result<(), RecoveryError> {
    match lookup_nesting(outer, inner) {
        NestingVerdict::Allowed => Ok(()),
        NestingVerdict::Forbidden { law, code, reason } => {
            Err(RecoveryError::new(law, code, reason))
        }
    }
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
