// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![forbid(unsafe_code)]

use gift_client_wasm::stale_view::{IdempotencyToken, StaleView, TransitionError, ViewPhase};
use gift_client_wasm::validator::{
    FieldRule, FieldValue, ValidationErrorCode, ValidationReport, validate_field,
    validate_le_invariant,
};
use gift_client_wasm::wasm_abi::{ChannelError, ChannelState, SafeAbiSession};

const MAX_IO_BYTES: usize = 2_048;
const OVERFLOW_IO_BYTES: usize = MAX_IO_BYTES + 1;
const TOKEN_HEX_LEN: usize = 32;
const FIELD_TAG_BOUNDARY: u32 = 1_001;
const FIELD_TAG_STRESS: u32 = 2_002;
const STRESS_ROUNDS: u64 = 16;
const STRESS_MIN_LEN: usize = 1;
const STRESS_MAX_LEN: usize = 64;
const SCHEMA_FP_A: u64 = 0x1122_3344_5566_7788;
const ENTITY_ID_A: u64 = 42;
const BASE_VERSION_A: u64 = 7;
const COMMAND_FP_A: u64 = 0xdead_beef_cafe_babe;
const CLIENT_NONCE_A: u64 = 99;
const CLIENT_NONCE_B: u64 = 100;
const STRESS_SCHEMA_FP: u64 = 0x51a0_0001_0002_0003;
const STRESS_ENTITY_ID: u64 = 9_001;
const STRESS_COMMAND_FP: u64 = 0xcafe_0000_0000_0001;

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

#[test]
fn safe_abi_session_empty_and_exact_max_buffer_boundaries() {
    let mut session = SafeAbiSession::new();
    assert_eq!(session.buf_cap(), MAX_IO_BYTES);
    assert_eq!(session.input_channel_state(), ChannelState::Empty);

    // Empty input succeeds when min == 0 and transitions through Ready -> Consumed -> Empty.
    assert_eq!(session.write_input(b""), Ok(()));
    assert_eq!(session.input_channel_state(), ChannelState::Ready);
    assert_eq!(
        session.consume_and_validate_str(FIELD_TAG_BOUNDARY, 0, MAX_IO_BYTES),
        Ok(0)
    );
    assert_eq!(session.input_channel_state(), ChannelState::Consumed);
    assert_eq!(session.reset_channels(), Ok(()));
    assert_eq!(session.input_channel_state(), ChannelState::Empty);

    // Exact 2048-byte buffer boundary succeeds.
    let max_payload = [b'a'; MAX_IO_BYTES];
    assert_eq!(session.write_input(&max_payload), Ok(()));
    assert_eq!(session.input_channel_state(), ChannelState::Ready);
    assert_eq!(
        session.consume_and_validate_str(FIELD_TAG_BOUNDARY, STRESS_MIN_LEN, MAX_IO_BYTES),
        Ok(0)
    );
    assert_eq!(session.input_channel_state(), ChannelState::Consumed);
    assert_eq!(session.reset_channels(), Ok(()));
    assert_eq!(session.input_channel_state(), ChannelState::Empty);

    // 2049-byte input fails closed with ChannelError::OutOfBounds and leaves channel Empty.
    let overflow_payload = [b'b'; OVERFLOW_IO_BYTES];
    assert_eq!(
        session.write_input(&overflow_payload),
        Err(ChannelError::OutOfBounds)
    );
    assert_eq!(session.input_channel_state(), ChannelState::Empty);
}

#[test]
fn safe_abi_session_deterministic_idempotency_token_parity() {
    let mut session_a = SafeAbiSession::new();
    let mut session_b = SafeAbiSession::new();

    assert_eq!(
        session_a.derive_idem_token_linear(
            SCHEMA_FP_A,
            ENTITY_ID_A,
            BASE_VERSION_A,
            COMMAND_FP_A,
            CLIENT_NONCE_A,
        ),
        Ok(TOKEN_HEX_LEN)
    );
    assert_eq!(
        session_b.derive_idem_token_linear(
            SCHEMA_FP_A,
            ENTITY_ID_A,
            BASE_VERSION_A,
            COMMAND_FP_A,
            CLIENT_NONCE_A,
        ),
        Ok(TOKEN_HEX_LEN)
    );

    let tok_a_res = session_a.consume_output_token();
    let tok_b_res = session_b.consume_output_token();
    assert!(tok_a_res.is_ok());
    assert!(tok_b_res.is_ok());

    if let (Ok(tok_a), Ok(tok_b)) = (tok_a_res, tok_b_res) {
        assert_eq!(tok_a, tok_b);
        assert_eq!(tok_a.len(), TOKEN_HEX_LEN);
        assert!(tok_a.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));

        let expected = IdempotencyToken::derive(
            SCHEMA_FP_A,
            ENTITY_ID_A,
            BASE_VERSION_A,
            COMMAND_FP_A,
            CLIENT_NONCE_A,
        )
        .to_hex_bytes();
        assert_eq!(tok_a, expected);

        // Distinct tuple produces a distinct token on a fresh session.
        let mut session_c = SafeAbiSession::new();
        assert_eq!(
            session_c.derive_idem_token_linear(
                SCHEMA_FP_A,
                ENTITY_ID_A,
                BASE_VERSION_A,
                COMMAND_FP_A,
                CLIENT_NONCE_B,
            ),
            Ok(TOKEN_HEX_LEN)
        );
        let tok_c_res = session_c.consume_output_token();
        assert!(tok_c_res.is_ok());
        if let Ok(tok_c) = tok_c_res {
            assert_ne!(tok_a, tok_c);
        }
    }
}

#[test]
fn safe_abi_session_full_lifecycle_16_round_stress() {
    let mut session = SafeAbiSession::new();
    let mut prev_token: Option<[u8; TOKEN_HEX_LEN]> = None;

    for round in 0..STRESS_ROUNDS {
        // Start of round: both channels Empty.
        assert_eq!(session.input_channel_state(), ChannelState::Empty);
        assert_eq!(session.output_channel_state(), ChannelState::Empty);
        assert_eq!(
            session.consume_and_validate_str(FIELD_TAG_STRESS, STRESS_MIN_LEN, STRESS_MAX_LEN),
            Err(ChannelError::NotReady)
        );
        assert_eq!(session.consume_output_token(), Err(ChannelError::NotReady));

        // Input: Empty -> Ready, rejecting overlapping write.
        assert_eq!(session.write_input(b"gift-lifecycle-round"), Ok(()));
        assert_eq!(session.input_channel_state(), ChannelState::Ready);
        assert_eq!(session.write_input(b"overlap"), Err(ChannelError::Busy));

        // Input: Ready -> Consuming -> Consumed, rejecting double consume.
        assert_eq!(
            session.consume_and_validate_str(FIELD_TAG_STRESS, STRESS_MIN_LEN, STRESS_MAX_LEN),
            Ok(0)
        );
        assert_eq!(session.input_channel_state(), ChannelState::Consumed);
        assert_eq!(
            session.consume_and_validate_str(FIELD_TAG_STRESS, STRESS_MIN_LEN, STRESS_MAX_LEN),
            Err(ChannelError::AlreadyConsumed)
        );

        // Output: Empty -> Writing -> Ready -> Consuming -> Consumed.
        assert_eq!(
            session.derive_idem_token_linear(
                STRESS_SCHEMA_FP,
                STRESS_ENTITY_ID,
                round,
                STRESS_COMMAND_FP,
                round,
            ),
            Ok(TOKEN_HEX_LEN)
        );
        assert_eq!(session.output_channel_state(), ChannelState::Ready);
        let tok_res = session.consume_output_token();
        assert!(tok_res.is_ok());
        assert_eq!(session.output_channel_state(), ChannelState::Consumed);
        assert_eq!(
            session.consume_output_token(),
            Err(ChannelError::AlreadyConsumed)
        );

        if let Ok(tok) = tok_res {
            if let Some(prev) = prev_token {
                assert_ne!(prev, tok);
            }
            prev_token = Some(tok);
        }

        // Reset both consumed channels back to Empty for next round.
        assert_eq!(session.reset_channels(), Ok(()));
        assert_eq!(session.input_channel_state(), ChannelState::Empty);
        assert_eq!(session.output_channel_state(), ChannelState::Empty);
    }

    assert!(prev_token.is_some());
}
