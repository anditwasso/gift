// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![forbid(unsafe_code)]

use gift_client_wasm::stale_view::{IdempotencyToken, StaleView, TransitionError, ViewPhase};
use gift_client_wasm::validator::{
    FieldRule, FieldValue, ValidationErrorCode, ValidationReport, validate_field,
    validate_le_invariant,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct PaymentDraft {
    amount_cents: i64,
    memo_tag: u32,
}

#[test]
fn validator_multi_field_and_cross_field_le_invariant_accepts_valid_boundaries() {
    let mut report = ValidationReport::<8>::new();
    validate_field(
        10,
        FieldValue::I64(0),
        FieldRule::IntRange { min: 0, max: 100 },
        &mut report,
    );
    validate_field(
        11,
        FieldValue::I64(100),
        FieldRule::IntRange { min: 0, max: 100 },
        &mut report,
    );
    validate_field(
        12,
        FieldValue::Str("gift-v28"),
        FieldRule::StrByteLen { min: 4, max: 16 },
        &mut report,
    );
    validate_field(
        13,
        FieldValue::Str("  ok  "),
        FieldRule::NonEmptyTrimmed,
        &mut report,
    );
    validate_field(
        14,
        FieldValue::Str("ORD2026A9"),
        FieldRule::AsciiAlnum { min: 3, max: 12 },
        &mut report,
    );
    validate_field(
        15,
        FieldValue::ScaledI64(50_000),
        FieldRule::ScaledI64Bounds {
            min_scaled: 1,
            max_scaled: 50_000,
        },
        &mut report,
    );
    validate_le_invariant(20, 10_000, 25_000, &mut report);
    validate_le_invariant(21, 25_000, 25_000, &mut report);
    assert!(report.is_ok());
    assert!(report.is_empty());
    assert_eq!(report.len(), 0);
    assert!(!report.overflowed());
    assert!(report.get(0).is_none());
}

#[test]
fn validator_report_overflow_protection_preserves_prefix_and_fails_closed() {
    let mut report = ValidationReport::<2>::new();
    validate_field(
        101,
        FieldValue::Str("   "),
        FieldRule::NonEmptyTrimmed,
        &mut report,
    );
    validate_field(
        102,
        FieldValue::I64(999),
        FieldRule::IntRange { min: 0, max: 10 },
        &mut report,
    );
    validate_le_invariant(103, 200, 100, &mut report);
    assert!(report.overflowed());
    assert!(!report.is_ok());
    assert_eq!(report.len(), 2);
    assert_eq!(
        report.get(0).unwrap().code,
        ValidationErrorCode::EmptyAfterTrim
    );
    assert_eq!(report.get(1).unwrap().code, ValidationErrorCode::OutOfRange);
}

#[test]
fn idempotency_token_derive_is_deterministic_and_32_byte_lowercase_hex() {
    let tok = IdempotencyToken::derive(0x1122_3344_5566_7788, 42, 7, 0xdead_beef_cafe_babe, 99);
    let tok2 = IdempotencyToken::derive(0x1122_3344_5566_7788, 42, 7, 0xdead_beef_cafe_babe, 99);
    assert_eq!(tok, tok2);
    let hex = tok.to_hex_bytes();
    assert_eq!(hex.len(), 32);
    assert!(hex.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
}

#[test]
fn stale_view_full_four_phase_lifecycle_and_conflict_guards() {
    let initial = PaymentDraft {
        amount_cents: 10_000,
        memo_tag: 1,
    };
    let mut view = StaleView::new(77, 0xface_b00c, 3, initial);
    assert_eq!(view.phase(), ViewPhase::Fresh);

    let t1 = view.begin_submit(0xaaaa_0001, 10).expect("begin submit");
    assert_eq!(view.phase(), ViewPhase::Submitting);
    let t1_dup = view
        .begin_submit(0xaaaa_0001, 99)
        .expect("dup submit reuses token");
    assert!(t1_dup.reused);
    assert_eq!(t1_dup.token, t1.token);
    assert_eq!(
        view.begin_submit(0xbbbb_0002, 100),
        Err(TransitionError::InFlightDifferentCommand)
    );

    let server_v5 = PaymentDraft {
        amount_cents: 12_500,
        memo_tag: 1,
    };
    view.on_stale_conflict(5, server_v5).expect("conflict");
    assert_eq!(view.phase(), ViewPhase::StaleConflict);
    assert_eq!(
        view.begin_submit(0xaaaa_0001, 11),
        Err(TransitionError::MustRecoverBeforeSubmit)
    );

    view.recover_with(|local, server| PaymentDraft {
        amount_cents: server.amount_cents,
        memo_tag: local.memo_tag,
    })
    .expect("recover");
    assert_eq!(view.phase(), ViewPhase::Recovered);

    let t2 = view.begin_submit(0xaaaa_0001, 11).expect("resubmit");
    assert_ne!(t1.token, t2.token);
    assert_eq!(
        view.on_commit_ok(
            4,
            PaymentDraft {
                amount_cents: 12_500,
                memo_tag: 1
            }
        ),
        Err(TransitionError::NonMonotonicVersion)
    );
    view.on_commit_ok(
        6,
        PaymentDraft {
            amount_cents: 12_500,
            memo_tag: 1,
        },
    )
    .expect("commit ok");
    assert_eq!(view.phase(), ViewPhase::Fresh);
}
