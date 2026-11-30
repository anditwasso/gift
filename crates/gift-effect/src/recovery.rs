//! Recovery Algebra static validator, 5-level `IdempotencyKind` lattice,
//! 8 Recovery Algebra Laws (`R1..=R8`), and canonical 6x6 recovery combinator
//! nesting matrix.
//!
//! Enforces compile-time safety for recovery combinators (`Retry`, `Timeout`,
//! `Compensate`, `Fallback`, `CircuitBreaker`, `Bulkhead`) over `Outcome4`
//! (`OK < FAIL < CANCEL < HALT`) with zero external dependencies and
//! `#![forbid(unsafe_code)]`.

use crate::Outcome4Tag;

/// Diagnostic code: retrying a non-idempotent or unkeyed operation (`R1`).
pub const ERR_RETRY_NON_IDEMPOTENT: &str = "E-REC-RETRY-NON-IDEMPOTENT";

/// Diagnostic code: compensating with a non-idempotent compensator or on a
/// non-compensatable action (`R2`).
pub const ERR_COMPENSATE_NON_IDEMPOTENT: &str = "E-REC-COMPENSATE-NON-IDEMPOTENT";

/// Diagnostic code: attempting to auto-retry or swallow `Cancel` / `Halt` (`R3`).
pub const ERR_FORBIDDEN_AUTO_RETRY: &str = "E-REC-FORBIDDEN-AUTO-RETRY";

/// Diagnostic code: inner timeout exceeds outer timeout or deadline is non-positive (`R4`).
pub const ERR_NON_MONOTONIC_DEADLINE: &str = "E-REC-NON-MONOTONIC-DEADLINE";

/// Diagnostic code: nesting `Compensate` inside `Compensate` (`R5`).
pub const ERR_NESTED_COMPENSATE: &str = "E-REC-NESTED-COMPENSATE";

/// Diagnostic code: forbidden combinator nesting in the 6x6 matrix (`R6`).
pub const ERR_INVALID_NESTING: &str = "E-REC-INVALID-NESTING";

/// Diagnostic code: unbounded retry attempts or backoff (`R7`).
pub const ERR_UNBOUNDED_RECURSION: &str = "E-REC-UNBOUNDED-RECURSION";

/// Diagnostic code: transactional/compensatable work in uncoordinated parallel
/// fan-out or `IdempotencyKey` tainted by `code_epoch` (`R8`).
pub const ERR_TX_IN_PARALLEL: &str = "E-REC-TX-IN-PARALLEL";

/// Diagnostic code: `IdempotencyKey` derives from `code_epoch` (`spec/07` §3.5, `R8`).
pub const ERR_IDEMPOTENCY_KEY_EPOCH: &str = "E-REC-IDEMPOTENCY-KEY-EPOCH";

/// Upper bound on static retry attempts enforced by `R7`.
pub const MAX_RETRY_ATTEMPTS: u32 = 1024;

/// 5-level totally ordered idempotency lattice:
/// `NonIdempotent < Compensatable < KeyedIdempotent < NaturallyIdempotent < Pure`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum IdempotencyKind {
    /// Side-effecting operation that cannot be safely retried or compensated.
    NonIdempotent = 0,
    /// Side-effecting operation that supports an explicit compensating rollback.
    Compensatable = 1,
    /// Idempotent when paired with an epoch-independent `IdempotencyKey`.
    KeyedIdempotent = 2,
    /// Naturally idempotent without an external deduplication key (e.g., `PUT` by value).
    NaturallyIdempotent = 3,
    /// Referentially transparent pure computation with zero side effects.
    Pure = 4,
}

impl IdempotencyKind {
    /// Lattice meet (greatest lower bound = `min`), used for sequential composition:
    /// composing `a; b` has idempotency `a.meet(b)`.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }

    /// Lattice join (least upper bound = `max`).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        if (self as u8) >= (other as u8) {
            self
        } else {
            other
        }
    }

    /// Returns `true` iff `self` is at least as strong as `required`.
    #[must_use]
    pub const fn satisfies(self, required: Self) -> bool {
        (self as u8) >= (required as u8)
    }

    /// Returns `true` iff an operation of this idempotency level may be retried
    /// given whether a valid idempotency key is supplied.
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
    /// `R1`: Retry requires `NaturallyIdempotent`/`Pure` or keyed `KeyedIdempotent`.
    R1RetryIdempotency = 1,
    /// `R2`: Compensate requires compensatable forward action and idempotent compensator.
    R2CompensatorIdempotency = 2,
    /// `R3`: Recovery combinators only intercept `Fail`; `Cancel` and `Halt` are absorbed/propagated.
    R3CancelHaltAbsorption = 3,
    /// `R4`: Nested timeouts must be strictly positive and monotonically non-increasing.
    R4MonotonicDeadline = 4,
    /// `R5`: `Compensate` must not be directly nested inside `Compensate`.
    R5NoNestedCompensate = 5,
    /// `R6`: Combinator nesting must satisfy the 6x6 recovery nesting matrix.
    R6CombinatorNestingMatrix = 6,
    /// `R7`: Retry attempts and backoff must be statically bounded (`1..=MAX_RETRY_ATTEMPTS`).
    R7BoundedRecovery = 7,
    /// `R8`: `IdempotencyKey` must not depend on `code_epoch` and transactions must not
    /// execute in uncoordinated parallel fan-out.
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
    /// All 6 recovery combinators in canonical matrix index order.
    pub const ALL: [Self; 6] = [
        Self::Retry,
        Self::Timeout,
        Self::Compensate,
        Self::Fallback,
        Self::CircuitBreaker,
        Self::Bulkhead,
    ];

    /// Returns the 0..6 matrix index for this combinator.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Verdict for a single `(outer, inner)` cell in the 6x6 combinator nesting matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NestingVerdict {
    /// Nesting is statically valid (subject to parameter-level laws such as `R4`).
    Allowed,
    /// Nesting is statically rejected under `law` with diagnostic `code`.
    Forbidden {
        law: RecoveryLaw,
        code: &'static str,
        reason: &'static str,
    },
}

impl NestingVerdict {
    /// Returns `true` iff this matrix cell is allowed.
    #[must_use]
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }
}

const A: NestingVerdict = NestingVerdict::Allowed;

const fn forbid(law: RecoveryLaw, code: &'static str, reason: &'static str) -> NestingVerdict {
    NestingVerdict::Forbidden { law, code, reason }
}

/// Canonical 6x6 recovery combinator nesting matrix indexed as `[outer][inner]`.
///
/// Order: `0=Retry, 1=Timeout, 2=Compensate, 3=Fallback, 4=CircuitBreaker, 5=Bulkhead`.
pub const NESTING_MATRIX: [[NestingVerdict; 6]; 6] = [
    // Outer = Retry
    [
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_UNBOUNDED_RECURSION,
            "nested Retry(Retry) causes multiplicative retry storms",
        ),
        A, // Retry(Timeout): per-attempt timeout
        A, // Retry(Compensate): retry compensated step (subject to R1+R2)
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_INVALID_NESTING,
            "inner Fallback masks Fail from outer Retry; wrap Fallback outside Retry",
        ),
        A, // Retry(CircuitBreaker): fail fast when breaker opens
        A, // Retry(Bulkhead): release bulkhead permit between backoff sleeps
    ],
    // Outer = Timeout
    [
        A, // Timeout(Retry): total deadline across retries
        A, // Timeout(Timeout): allowed iff inner_ms <= outer_ms (R4)
        A, // Timeout(Compensate): timeout triggers Cancel and runs compensator
        A, // Timeout(Fallback): total deadline covering primary and fallback
        A, // Timeout(CircuitBreaker): deadline bounds breaker-guarded call
        A, // Timeout(Bulkhead): deadline bounds permit wait + execution
    ],
    // Outer = Compensate
    [
        A, // Compensate(Retry): exhaust retries before compensating
        A, // Compensate(Timeout): compensate if forward action times out
        forbid(
            RecoveryLaw::R5NoNestedCompensate,
            ERR_NESTED_COMPENSATE,
            "nested Compensate(Compensate) violates flat LIFO saga rollback",
        ),
        A, // Compensate(Fallback): try fallback before compensating
        A, // Compensate(CircuitBreaker): breaker-guarded compensatable step
        A, // Compensate(Bulkhead): concurrency-bounded compensatable step
    ],
    // Outer = Fallback
    [
        A, // Fallback(Retry): fall back after retries exhaust
        A, // Fallback(Timeout): fall back on timeout/Fail (never Cancel/Halt)
        A, // Fallback(Compensate): fall back after compensated failure
        A, // Fallback(Fallback): chained fallback tiers
        A, // Fallback(CircuitBreaker): degraded response when breaker is open
        A, // Fallback(Bulkhead): degraded response when bulkhead is saturated
    ],
    // Outer = CircuitBreaker
    [
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_INVALID_NESTING,
            "inner Retry hides per-attempt failures from outer CircuitBreaker; wrap Retry outside CircuitBreaker",
        ),
        A, // CircuitBreaker(Timeout): timed-out calls count toward breaker trip
        A, // CircuitBreaker(Compensate): breaker guards compensatable step
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_INVALID_NESTING,
            "inner Fallback blinds outer CircuitBreaker from observing Fail; wrap Fallback outside CircuitBreaker",
        ),
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_INVALID_NESTING,
            "nested CircuitBreaker(CircuitBreaker) creates split-brain trip states",
        ),
        A, // CircuitBreaker(Bulkhead): breaker observes bulkhead rejections
    ],
    // Outer = Bulkhead
    [
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_INVALID_NESTING,
            "Bulkhead(Retry) holds concurrency permits during retry backoff; wrap Retry outside Bulkhead",
        ),
        A, // Bulkhead(Timeout): bounds permit hold duration
        A, // Bulkhead(Compensate): concurrency-bounded compensatable step
        A, // Bulkhead(Fallback): concurrency-bounded primary + fallback
        A, // Bulkhead(CircuitBreaker): bulkhead bounds concurrency, breaker fast-fails
        forbid(
            RecoveryLaw::R6CombinatorNestingMatrix,
            ERR_INVALID_NESTING,
            "nested Bulkhead(Bulkhead) on the same call path risks permit starvation/deadlock",
        ),
    ],
];

/// Static validation error emitted when a recovery specification violates `R1..=R8`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecoveryError {
    /// Which of the 8 recovery algebra laws was violated.
    pub law: RecoveryLaw,
    /// Canonical diagnostic code (e.g. `E-REC-RETRY-NON-IDEMPOTENT`).
    pub code: &'static str,
    /// Human-readable diagnostic explanation.
    pub message: String,
}

impl RecoveryError {
    /// Constructs a new [`RecoveryError`].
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
    /// Idempotency classification of the retried operation.
    pub idempotency: IdempotencyKind,
    /// Whether an explicit `IdempotencyKey` is attached.
    pub has_idempotency_key: bool,
    /// Whether the `IdempotencyKey` depends on `code_epoch` (forbidden by `R8`).
    pub key_uses_code_epoch: bool,
    /// Maximum retry attempts (`1..=MAX_RETRY_ATTEMPTS`).
    pub max_attempts: u32,
    /// Whether the policy attempts to intercept `Cancel` or `Halt` (forbidden by `R3`).
    pub intercepts_cancel_or_halt: bool,
    /// Outcome tag targeted by retry (must be `Outcome4Tag::Fail`).
    pub target_tag: Outcome4Tag,
}

/// Static specification of a `Compensate` combinator checked against `R2`, `R8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompensateSpec {
    /// Idempotency classification of the forward action.
    pub forward_idempotency: IdempotencyKind,
    /// Idempotency classification of the compensating rollback handler.
    pub compensator_idempotency: IdempotencyKind,
    /// Whether the compensator carries an explicit `IdempotencyKey`.
    pub compensator_has_key: bool,
    /// Whether the compensator key depends on `code_epoch` (forbidden by `R8`).
    pub key_uses_code_epoch: bool,
    /// Whether this compensatable transaction is launched inside uncoordinated parallel fan-out.
    pub inside_parallel_fanout: bool,
}

/// Static specification of a `Timeout` combinator checked against `R4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimeoutSpec {
    /// Inner timeout duration in milliseconds (must be `> 0`).
    pub duration_ms: u64,
    /// Optional enclosing outer timeout duration in milliseconds (`duration_ms <= outer`).
    pub outer_deadline_ms: Option<u64>,
    /// Whether the deadline uses a monotonic clock (wall-clock `UtcInstant` is forbidden).
    pub is_monotonic_clock: bool,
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
pub fn validate_retry(spec: RetrySpec) -> Result<(), RecoveryError> {
    // R3: Never intercept Cancel or Halt; only Fail is retryable.
    if spec.intercepts_cancel_or_halt || spec.target_tag != Outcome4Tag::Fail {
        return Err(RecoveryError::new(
            RecoveryLaw::R3CancelHaltAbsorption,
            ERR_FORBIDDEN_AUTO_RETRY,
            "Retry may only recover Outcome4::Fail and must never intercept Cancel or Halt",
        ));
    }

    // R7: Retry attempts must be strictly positive and statically bounded.
    if spec.max_attempts == 0 || spec.max_attempts > MAX_RETRY_ATTEMPTS {
        return Err(RecoveryError::new(
            RecoveryLaw::R7BoundedRecovery,
            ERR_UNBOUNDED_RECURSION,
            format!(
                "Retry max_attempts ({}) must be in 1..={MAX_RETRY_ATTEMPTS}",
                spec.max_attempts
            ),
        ));
    }

    // R1: Retry requires NaturallyIdempotent/Pure or keyed KeyedIdempotent.
    if !spec.idempotency.is_retry_safe(spec.has_idempotency_key) {
        return Err(RecoveryError::new(
            RecoveryLaw::R1RetryIdempotency,
            ERR_RETRY_NON_IDEMPOTENT,
            format!(
                "cannot retry operation with idempotency {:?} (has_key={})",
                spec.idempotency, spec.has_idempotency_key
            ),
        ));
    }

    // R8: IdempotencyKey must not depend on code_epoch.
    if spec.has_idempotency_key && spec.key_uses_code_epoch {
        return Err(RecoveryError::new(
            RecoveryLaw::R8EpochPurityAndParallelTx,
            ERR_IDEMPOTENCY_KEY_EPOCH,
            "IdempotencyKey must not derive from code_epoch across rolling upgrades",
        ));
    }

    Ok(())
}

/// Validates a `Compensate` combinator against laws `R2` and `R8`.
pub fn validate_compensate(spec: CompensateSpec) -> Result<(), RecoveryError> {
    // R2: Forward action must be at least Compensatable.
    if !spec
        .forward_idempotency
        .satisfies(IdempotencyKind::Compensatable)
    {
        return Err(RecoveryError::new(
            RecoveryLaw::R2CompensatorIdempotency,
            ERR_COMPENSATE_NON_IDEMPOTENT,
            format!(
                "forward action with idempotency {:?} cannot be compensated",
                spec.forward_idempotency
            ),
        ));
    }

    // R2: Compensator itself must be retry-safe idempotent (replayable after crash).
    if !spec
        .compensator_idempotency
        .is_retry_safe(spec.compensator_has_key)
    {
        return Err(RecoveryError::new(
            RecoveryLaw::R2CompensatorIdempotency,
            ERR_COMPENSATE_NON_IDEMPOTENT,
            format!(
                "compensator with idempotency {:?} (has_key={}) is not idempotent",
                spec.compensator_idempotency, spec.compensator_has_key
            ),
        ));
    }

    // R8: IdempotencyKey must not depend on code_epoch.
    if spec.compensator_has_key && spec.key_uses_code_epoch {
        return Err(RecoveryError::new(
            RecoveryLaw::R8EpochPurityAndParallelTx,
            ERR_IDEMPOTENCY_KEY_EPOCH,
            "compensator IdempotencyKey must not derive from code_epoch",
        ));
    }

    // R8: Transactional/compensatable actions forbidden inside uncoordinated parallel fan-out.
    if spec.inside_parallel_fanout {
        return Err(RecoveryError::new(
            RecoveryLaw::R8EpochPurityAndParallelTx,
            ERR_TX_IN_PARALLEL,
            "compensatable transaction cannot execute inside uncoordinated parallel fan-out",
        ));
    }

    Ok(())
}

/// Validates a `Timeout` combinator against law `R4`.
pub fn validate_timeout(spec: TimeoutSpec) -> Result<(), RecoveryError> {
    if !spec.is_monotonic_clock {
        return Err(RecoveryError::new(
            RecoveryLaw::R4MonotonicDeadline,
            ERR_NON_MONOTONIC_DEADLINE,
            "Timeout deadline must use a monotonic clock, not wall-clock time",
        ));
    }
    if spec.duration_ms == 0 {
        return Err(RecoveryError::new(
            RecoveryLaw::R4MonotonicDeadline,
            ERR_NON_MONOTONIC_DEADLINE,
            "Timeout duration_ms must be strictly positive",
        ));
    }
    if let Some(outer) = spec.outer_deadline_ms
        && spec.duration_ms > outer
    {
        return Err(RecoveryError::new(
            RecoveryLaw::R4MonotonicDeadline,
            ERR_NON_MONOTONIC_DEADLINE,
            format!(
                "inner timeout ({} ms) exceeds enclosing outer deadline ({outer} ms)",
                spec.duration_ms
            ),
        ));
    }
    Ok(())
}

/// Validates nesting `outer(inner)` against the canonical 6x6 matrix (`R5` and `R6`).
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
mod tests {
    use super::*;

    #[test]
    fn idempotency_five_level_lattice_order_and_ops() {
        assert!(IdempotencyKind::NonIdempotent < IdempotencyKind::Compensatable);
        assert!(IdempotencyKind::Compensatable < IdempotencyKind::KeyedIdempotent);
        assert!(IdempotencyKind::KeyedIdempotent < IdempotencyKind::NaturallyIdempotent);
        assert!(IdempotencyKind::NaturallyIdempotent < IdempotencyKind::Pure);

        // Composition meet = min; join = max.
        assert_eq!(
            IdempotencyKind::Pure.meet(IdempotencyKind::KeyedIdempotent),
            IdempotencyKind::KeyedIdempotent
        );
        assert_eq!(
            IdempotencyKind::Compensatable.meet(IdempotencyKind::NonIdempotent),
            IdempotencyKind::NonIdempotent
        );
        assert_eq!(
            IdempotencyKind::Compensatable.join(IdempotencyKind::NaturallyIdempotent),
            IdempotencyKind::NaturallyIdempotent
        );

        assert!(IdempotencyKind::Pure.is_retry_safe(false));
        assert!(IdempotencyKind::NaturallyIdempotent.is_retry_safe(false));
        assert!(!IdempotencyKind::KeyedIdempotent.is_retry_safe(false));
        assert!(IdempotencyKind::KeyedIdempotent.is_retry_safe(true));
        assert!(!IdempotencyKind::Compensatable.is_retry_safe(true));
        assert!(!IdempotencyKind::NonIdempotent.is_retry_safe(true));
    }

    #[test]
    fn r1_r3_r7_r8_validate_retry() {
        let ok_pure = RetrySpec {
            idempotency: IdempotencyKind::Pure,
            has_idempotency_key: false,
            key_uses_code_epoch: false,
            max_attempts: 3,
            intercepts_cancel_or_halt: false,
            target_tag: Outcome4Tag::Fail,
        };
        assert!(validate_retry(ok_pure).is_ok());

        let ok_keyed = RetrySpec {
            idempotency: IdempotencyKind::KeyedIdempotent,
            has_idempotency_key: true,
            ..ok_pure
        };
        assert!(validate_retry(ok_keyed).is_ok());

        // R1 rejection: NonIdempotent
        let err_non_idem = validate_retry(RetrySpec {
            idempotency: IdempotencyKind::NonIdempotent,
            ..ok_pure
        })
        .expect_err("must reject NonIdempotent retry");
        assert_eq!(err_non_idem.law, RecoveryLaw::R1RetryIdempotency);
        assert_eq!(err_non_idem.code, "E-REC-RETRY-NON-IDEMPOTENT");

        // R1 rejection: KeyedIdempotent without key
        let err_unkeyed = validate_retry(RetrySpec {
            idempotency: IdempotencyKind::KeyedIdempotent,
            has_idempotency_key: false,
            ..ok_pure
        })
        .expect_err("must reject unkeyed KeyedIdempotent retry");
        assert_eq!(err_unkeyed.code, "E-REC-RETRY-NON-IDEMPOTENT");

        // R3 rejection: attempting to retry Cancel or Halt
        let err_cancel = validate_retry(RetrySpec {
            target_tag: Outcome4Tag::Cancel,
            ..ok_pure
        })
        .expect_err("must reject retrying Cancel");
        assert_eq!(err_cancel.law, RecoveryLaw::R3CancelHaltAbsorption);
        assert_eq!(err_cancel.code, "E-REC-FORBIDDEN-AUTO-RETRY");

        let err_halt = validate_retry(RetrySpec {
            intercepts_cancel_or_halt: true,
            ..ok_pure
        })
        .expect_err("must reject intercepting Halt");
        assert_eq!(err_halt.law, RecoveryLaw::R3CancelHaltAbsorption);
        assert_eq!(err_halt.code, "E-REC-FORBIDDEN-AUTO-RETRY");

        // R7 rejection: zero or exceeding MAX_RETRY_ATTEMPTS
        let err_zero = validate_retry(RetrySpec {
            max_attempts: 0,
            ..ok_pure
        })
        .expect_err("must reject 0 attempts");
        assert_eq!(err_zero.law, RecoveryLaw::R7BoundedRecovery);
        assert_eq!(err_zero.code, "E-REC-UNBOUNDED-RECURSION");

        let err_unbounded = validate_retry(RetrySpec {
            max_attempts: MAX_RETRY_ATTEMPTS + 1,
            ..ok_pure
        })
        .expect_err("must reject excessive attempts");
        assert_eq!(err_unbounded.law, RecoveryLaw::R7BoundedRecovery);
        assert_eq!(err_unbounded.code, "E-REC-UNBOUNDED-RECURSION");

        // R8 rejection: IdempotencyKey derived from code_epoch
        let err_epoch = validate_retry(RetrySpec {
            idempotency: IdempotencyKind::KeyedIdempotent,
            has_idempotency_key: true,
            key_uses_code_epoch: true,
            ..ok_pure
        })
        .expect_err("must reject code_epoch in IdempotencyKey");
        assert_eq!(err_epoch.law, RecoveryLaw::R8EpochPurityAndParallelTx);
        assert_eq!(err_epoch.code, "E-REC-IDEMPOTENCY-KEY-EPOCH");
    }

    #[test]
    fn r2_r8_validate_compensate() {
        let valid = CompensateSpec {
            forward_idempotency: IdempotencyKind::Compensatable,
            compensator_idempotency: IdempotencyKind::NaturallyIdempotent,
            compensator_has_key: false,
            key_uses_code_epoch: false,
            inside_parallel_fanout: false,
        };
        assert!(validate_compensate(valid).is_ok());

        // R2 rejection: non-idempotent compensator
        let err_comp = validate_compensate(CompensateSpec {
            compensator_idempotency: IdempotencyKind::NonIdempotent,
            ..valid
        })
        .expect_err("must reject NonIdempotent compensator");
        assert_eq!(err_comp.law, RecoveryLaw::R2CompensatorIdempotency);
        assert_eq!(err_comp.code, "E-REC-COMPENSATE-NON-IDEMPOTENT");

        // R2 rejection: non-compensatable forward action
        let err_fwd = validate_compensate(CompensateSpec {
            forward_idempotency: IdempotencyKind::NonIdempotent,
            ..valid
        })
        .expect_err("must reject NonIdempotent forward action");
        assert_eq!(err_fwd.law, RecoveryLaw::R2CompensatorIdempotency);
        assert_eq!(err_fwd.code, "E-REC-COMPENSATE-NON-IDEMPOTENT");

        // R8 rejection: transaction inside uncoordinated parallel fan-out
        let err_par = validate_compensate(CompensateSpec {
            inside_parallel_fanout: true,
            ..valid
        })
        .expect_err("must reject tx in parallel");
        assert_eq!(err_par.law, RecoveryLaw::R8EpochPurityAndParallelTx);
        assert_eq!(err_par.code, "E-REC-TX-IN-PARALLEL");
    }

    #[test]
    fn r4_validate_timeout() {
        assert!(
            validate_timeout(TimeoutSpec {
                duration_ms: 500,
                outer_deadline_ms: Some(1_000),
                is_monotonic_clock: true,
            })
            .is_ok()
        );

        // Equal inner == outer is monotonic non-increasing -> allowed.
        assert!(
            validate_timeout(TimeoutSpec {
                duration_ms: 1_000,
                outer_deadline_ms: Some(1_000),
                is_monotonic_clock: true,
            })
            .is_ok()
        );

        // Inner > outer -> rejected.
        let err_exceed = validate_timeout(TimeoutSpec {
            duration_ms: 1_500,
            outer_deadline_ms: Some(1_000),
            is_monotonic_clock: true,
        })
        .expect_err("must reject non-monotonic deadline");
        assert_eq!(err_exceed.law, RecoveryLaw::R4MonotonicDeadline);
        assert_eq!(err_exceed.code, "E-REC-NON-MONOTONIC-DEADLINE");

        // Wall-clock deadline -> rejected.
        let err_wall = validate_timeout(TimeoutSpec {
            duration_ms: 500,
            outer_deadline_ms: None,
            is_monotonic_clock: false,
        })
        .expect_err("must reject wall-clock deadline");
        assert_eq!(err_wall.code, "E-REC-NON-MONOTONIC-DEADLINE");

        // Zero duration -> rejected.
        let err_zero = validate_timeout(TimeoutSpec {
            duration_ms: 0,
            outer_deadline_ms: None,
            is_monotonic_clock: true,
        })
        .expect_err("must reject zero timeout");
        assert_eq!(err_zero.code, "E-REC-NON-MONOTONIC-DEADLINE");
    }

    #[test]
    fn full_6x6_combinator_nesting_matrix_r5_r6() {
        use RecoveryCombinator::*;

        let expected_forbidden = [
            (Retry, Retry),
            (Retry, Fallback),
            (Compensate, Compensate),
            (CircuitBreaker, Retry),
            (CircuitBreaker, Fallback),
            (CircuitBreaker, CircuitBreaker),
            (Bulkhead, Retry),
            (Bulkhead, Bulkhead),
        ];

        let mut allowed_count = 0usize;
        let mut forbidden_count = 0usize;

        for outer in RecoveryCombinator::ALL {
            for inner in RecoveryCombinator::ALL {
                let res = validate_nesting(outer, inner);
                let should_forbid = expected_forbidden.contains(&(outer, inner));
                if should_forbid {
                    let err = res.expect_err("expected forbidden nesting");
                    if (outer, inner) == (Compensate, Compensate) {
                        assert_eq!(err.law, RecoveryLaw::R5NoNestedCompensate);
                        assert_eq!(err.code, "E-REC-NESTED-COMPENSATE");
                    } else {
                        assert_eq!(err.law, RecoveryLaw::R6CombinatorNestingMatrix);
                    }
                    forbidden_count += 1;
                } else {
                    assert!(
                        res.is_ok(),
                        "expected ({outer:?}, {inner:?}) to be allowed, got {res:?}"
                    );
                    allowed_count += 1;
                }
            }
        }

        assert_eq!(allowed_count + forbidden_count, 36);
        assert_eq!(forbidden_count, expected_forbidden.len());
        assert_eq!(allowed_count, 28);
    }
}
