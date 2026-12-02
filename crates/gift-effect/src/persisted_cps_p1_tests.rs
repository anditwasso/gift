// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `gift-effect::persisted_cps`.

use super::*;

fn sample_v1_schema() -> StateMachineSchema {
    let s0 = StateSchema::new(
        0,
        "AwaitPayment",
        vec![
            FieldSchema::required(1, "order_id", "U64"),
            FieldSchema::required(2, "amount_cents", "U64"),
        ],
    )
    .with_tombstone(99);
    let s1 = StateSchema::new(
        1,
        "Settled",
        vec![FieldSchema::required(1, "receipt_id", "Bytes")],
    );
    StateMachineSchema::new("PaymentFlow", 1, vec![s0, s1]).with_tombstoned_state(9)
}

fn frame(e: u64, f: u64, h: [u8; 32], t: u32, fields: Vec<(u32, Vec<u8>)>) -> PersistedFrame {
    PersistedFrame::new(e, f, h, t, fields)
}

fn assert_epoch_err(schema: &IdempotencyKeySchema, label: &str) {
    assert_eq!(
        IdempotencyKey::validate_schema(schema)
            .unwrap_err()
            .diag_code(),
        Some(DiagCode::EUpgIdempotencyEpoch),
        "expected rejection for `{label}`"
    );
}

#[test]
fn persisted_frame_roundtrip_and_validation() {
    let hash = sample_v1_schema().fingerprint();
    let unsorted = frame(
        1,
        10,
        hash,
        0,
        vec![(20, vec![0xAA, 0xBB]), (2, vec![1, 2, 3, 4]), (7, vec![])],
    );
    let sorted = frame(
        1,
        10,
        hash,
        0,
        vec![(2, vec![1, 2, 3, 4]), (7, vec![]), (20, vec![0xAA, 0xBB])],
    );
    let enc = unsorted.encode().expect("encode unsorted");
    assert_eq!(enc, sorted.encode().expect("encode sorted"));
    assert_eq!(PersistedFrame::decode(&enc).expect("decode"), sorted);
    let snap = sorted.to_gsp2_snapshot([0x42; 32]).expect("to snapshot");
    assert_eq!(
        PersistedFrame::from_gsp2_snapshot(&snap).expect("from snapshot"),
        sorted
    );

    assert_eq!(
        frame(1, 1, [0x11; 32], 0, vec![(3, vec![1]), (3, vec![2])]).encode(),
        Err(PersistedCpsError::DuplicateFieldTag { tag: 3 })
    );
    let mut raw = Vec::new();
    for w in [2u32, 5, 1] {
        raw.extend_from_slice(&w.to_le_bytes());
    }
    raw.push(0xFF);
    for w in [2u32, 1] {
        raw.extend_from_slice(&w.to_le_bytes());
    }
    raw.push(0x00);
    assert_eq!(
        PersistedFrame::decode_payload(&raw),
        Err(PersistedCpsError::NonCanonicalFieldOrder {
            prev_tag: 5,
            tag: 2
        })
    );

    let mut trailing = frame(1, 1, [0x11; 32], 0, vec![(1, vec![9])])
        .encode()
        .expect("encode");
    trailing.push(0x00);
    assert!(matches!(
        PersistedFrame::decode(&trailing),
        Err(PersistedCpsError::Wire(WireError::TrailingBytes { .. }))
    ));
}

#[test]
fn fence_token_monotonicity_and_cas_commits() {
    let hash = [0x22; 32];
    let (f1, f2, f3) = (
        frame(1, 100, hash, 0, vec![]),
        frame(1, 101, hash, 1, vec![]),
        frame(2, 102, hash, 1, vec![]),
    );
    assert!(f1.validate_advance(&f2).is_ok());
    assert_eq!(
        f1.validate_advance(&frame(1, 100, hash, 1, vec![])),
        Err(PersistedCpsError::StaleFenceToken {
            previous: 100,
            observed: 100
        })
    );
    assert_eq!(
        f1.validate_advance(&frame(1, 99, hash, 1, vec![])),
        Err(PersistedCpsError::StaleFenceToken {
            previous: 100,
            observed: 99
        })
    );
    assert_eq!(
        f1.validate_advance(&frame(0, 102, hash, 1, vec![])),
        Err(PersistedCpsError::EpochRegression {
            previous: 1,
            observed: 0
        })
    );

    let mut auth = FenceTokenAuthority::new(1, 100);
    assert!(auth.commit_cas(1, 100, &f2).is_ok());
    assert!(matches!(
        auth.commit_cas(1, 100, &f3),
        Err(PersistedCpsError::CasMismatch { .. })
    ));
    assert!(auth.commit_cas(1, 101, &f3).is_ok());
    assert_eq!((auth.current_epoch(), auth.current_fence()), (2, 102));
}

#[test]
fn idempotency_key_hygiene_rejects_epoch_and_build_version() {
    let valid = IdempotencyKeySchema::new(vec![
        IdempotencyKeyComponent::new("tenant_id", IdempotencyComponentKind::TenantId),
        IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
        IdempotencyKeyComponent::new("client_nonce", IdempotencyComponentKind::ClientNonce),
    ]);
    assert_eq!(
        IdempotencyKey::build(&valid, &["t1", "ord-42", "n-99"])
            .expect("valid")
            .as_str(),
        "tenant_id=t1:order_id=ord-42:client_nonce=n-99"
    );
    for (label, comp) in [
        (
            "CodeEpoch",
            IdempotencyKeyComponent::new("v", IdempotencyComponentKind::CodeEpoch),
        ),
        (
            "BuildVersion",
            IdempotencyKeyComponent::new("ver", IdempotencyComponentKind::BuildVersion),
        ),
        (
            "tainted",
            IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId)
                .with_epoch_taint(true),
        ),
    ] {
        assert_epoch_err(&IdempotencyKeySchema::new(vec![comp]), label);
    }
    for bad in ["code_epoch", "build-version", "release_version", "git_sha"] {
        assert_epoch_err(
            &IdempotencyKeySchema::new(vec![IdempotencyKeyComponent::new(
                bad,
                IdempotencyComponentKind::Custom("tag".to_owned()),
            )]),
            bad,
        );
    }
}
