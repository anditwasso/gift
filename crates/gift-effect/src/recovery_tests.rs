// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-effect::recovery`.

use super::*;

#[test]
fn idempotency_five_level_lattice_order_and_ops() {
    use IdempotencyKind::*;
    let chain = [
        NonIdempotent,
        Compensatable,
        KeyedIdempotent,
        NaturallyIdempotent,
        Pure,
    ];
    for w in chain.windows(2) {
        assert!(w[0] < w[1]);
    }
    assert_eq!(Pure.meet(KeyedIdempotent), KeyedIdempotent);
    assert_eq!(Compensatable.meet(NonIdempotent), NonIdempotent);
    assert_eq!(Compensatable.join(NaturallyIdempotent), NaturallyIdempotent);
    for (kind, has_key, ok) in [
        (Pure, false, true),
        (NaturallyIdempotent, false, true),
        (KeyedIdempotent, false, false),
        (KeyedIdempotent, true, true),
        (Compensatable, true, false),
        (NonIdempotent, true, false),
    ] {
        assert_eq!(kind.is_retry_safe(has_key), ok);
    }
}

#[test]
fn r1_r3_r7_r8_validate_retry() {
    let base = RetrySpec {
        idempotency: IdempotencyKind::Pure,
        has_idempotency_key: false,
        key_uses_code_epoch: false,
        max_attempts: 3,
        intercepts_cancel_or_halt: false,
        target_tag: Outcome4Tag::Fail,
    };
    assert!(validate_retry(base).is_ok());
    assert!(
        validate_retry(RetrySpec {
            idempotency: IdempotencyKind::KeyedIdempotent,
            has_idempotency_key: true,
            ..base
        })
        .is_ok()
    );

    for (spec, law, code) in [
        (
            RetrySpec {
                idempotency: IdempotencyKind::NonIdempotent,
                ..base
            },
            RecoveryLaw::R1RetryIdempotency,
            "E-REC-RETRY-NON-IDEMPOTENT",
        ),
        (
            RetrySpec {
                idempotency: IdempotencyKind::KeyedIdempotent,
                has_idempotency_key: false,
                ..base
            },
            RecoveryLaw::R1RetryIdempotency,
            "E-REC-RETRY-NON-IDEMPOTENT",
        ),
        (
            RetrySpec {
                target_tag: Outcome4Tag::Cancel,
                ..base
            },
            RecoveryLaw::R3CancelHaltAbsorption,
            "E-REC-FORBIDDEN-AUTO-RETRY",
        ),
        (
            RetrySpec {
                intercepts_cancel_or_halt: true,
                ..base
            },
            RecoveryLaw::R3CancelHaltAbsorption,
            "E-REC-FORBIDDEN-AUTO-RETRY",
        ),
        (
            RetrySpec {
                max_attempts: 0,
                ..base
            },
            RecoveryLaw::R7BoundedRecovery,
            "E-REC-UNBOUNDED-RECURSION",
        ),
        (
            RetrySpec {
                max_attempts: MAX_RETRY_ATTEMPTS + 1,
                ..base
            },
            RecoveryLaw::R7BoundedRecovery,
            "E-REC-UNBOUNDED-RECURSION",
        ),
        (
            RetrySpec {
                idempotency: IdempotencyKind::KeyedIdempotent,
                has_idempotency_key: true,
                key_uses_code_epoch: true,
                ..base
            },
            RecoveryLaw::R8EpochPurityAndParallelTx,
            "E-REC-IDEMPOTENCY-KEY-EPOCH",
        ),
    ] {
        let err = validate_retry(spec).expect_err("expected retry rejection");
        assert_eq!((err.law, err.code), (law, code));
    }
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
    for (spec, law, code) in [
        (
            CompensateSpec {
                compensator_idempotency: IdempotencyKind::NonIdempotent,
                ..valid
            },
            RecoveryLaw::R2CompensatorIdempotency,
            "E-REC-COMPENSATE-NON-IDEMPOTENT",
        ),
        (
            CompensateSpec {
                forward_idempotency: IdempotencyKind::NonIdempotent,
                ..valid
            },
            RecoveryLaw::R2CompensatorIdempotency,
            "E-REC-COMPENSATE-NON-IDEMPOTENT",
        ),
        (
            CompensateSpec {
                inside_parallel_fanout: true,
                ..valid
            },
            RecoveryLaw::R8EpochPurityAndParallelTx,
            "E-REC-TX-IN-PARALLEL",
        ),
    ] {
        let err = validate_compensate(spec).expect_err("expected compensate rejection");
        assert_eq!((err.law, err.code), (law, code));
    }
}

#[test]
fn r4_validate_timeout() {
    for (dur, outer) in [(500, Some(1_000)), (1_000, Some(1_000))] {
        assert!(
            validate_timeout(TimeoutSpec {
                duration_ms: dur,
                outer_deadline_ms: outer,
                is_monotonic_clock: true
            })
            .is_ok()
        );
    }
    for spec in [
        TimeoutSpec {
            duration_ms: 1_500,
            outer_deadline_ms: Some(1_000),
            is_monotonic_clock: true,
        },
        TimeoutSpec {
            duration_ms: 500,
            outer_deadline_ms: None,
            is_monotonic_clock: false,
        },
        TimeoutSpec {
            duration_ms: 0,
            outer_deadline_ms: None,
            is_monotonic_clock: true,
        },
    ] {
        let err = validate_timeout(spec).expect_err("expected timeout rejection");
        assert_eq!(
            (err.law, err.code),
            (
                RecoveryLaw::R4MonotonicDeadline,
                "E-REC-NON-MONOTONIC-DEADLINE"
            )
        );
    }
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
    let (mut allowed, mut forbidden) = (0usize, 0usize);
    for outer in RecoveryCombinator::ALL {
        for inner in RecoveryCombinator::ALL {
            let res = validate_nesting(outer, inner);
            if expected_forbidden.contains(&(outer, inner)) {
                let err = res.expect_err("expected forbidden nesting");
                if (outer, inner) == (Compensate, Compensate) {
                    assert_eq!(
                        (err.law, err.code),
                        (RecoveryLaw::R5NoNestedCompensate, "E-REC-NESTED-COMPENSATE")
                    );
                } else {
                    assert_eq!(err.law, RecoveryLaw::R6CombinatorNestingMatrix);
                }
                forbidden += 1;
            } else {
                assert!(
                    res.is_ok(),
                    "expected ({outer:?}, {inner:?}) to be allowed, got {res:?}"
                );
                allowed += 1;
            }
        }
    }
    assert_eq!(
        (allowed + forbidden, forbidden, allowed),
        (36, expected_forbidden.len(), 28)
    );
}
