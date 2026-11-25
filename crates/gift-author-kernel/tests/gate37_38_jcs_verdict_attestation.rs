#![forbid(unsafe_code)]
//! Gate 37–38 Integration Tests:
//! - RFC 8785 (JCS) deterministic canonical JSON key sorting & zero whitespace
//! - `HUMAN_ONLY` hole physical rejection lock
//! - Deterministic MUS oscillation loop detection
//! - Domain-separated keyed SHA-256 `VerdictAttestation` tamper rejection

use std::collections::{BTreeMap, BTreeSet};

use gift_author_kernel::ai_collab_envelope::{
    HoleAccess, TurnEnvelope, canonical_jcs_json, check_ai_hole_edit, compute_mus_fingerprint,
    detect_mus_oscillation, issue_verdict_attestation, verify_verdict_attestation,
};
use serde_json::json;

#[test]
fn gate37_canonical_jcs_sorts_keys_deterministically_with_zero_whitespace() {
    let val_a = json!({
        "z": 1,
        "a": {
            "d": true,
            "b": [3, 2, 1],
            "c": "hello\n\"world\"\t\u{0000}"
        },
        "m": null
    });
    let val_b: serde_json::Value = serde_json::from_str(
        r#"{
            "m": null,
            "a": {
                "c": "hello\n\"world\"\t\u0000",
                "b": [ 3, 2, 1 ],
                "d": true
            },
            "z": 1
        }"#,
    )
    .expect("valid JSON");

    let jcs_a = canonical_jcs_json(&val_a);
    let jcs_b = canonical_jcs_json(&val_b);

    assert_eq!(jcs_a, jcs_b);
    assert_eq!(
        jcs_a,
        r#"{"a":{"b":[3,2,1],"c":"hello\n\"world\"\t\u0000","d":true},"m":null,"z":1}"#
    );
}

#[test]
fn gate37_canonical_jcs_uses_rfc8785_utf16_key_ordering() {
    // In UTF-16 code units, U+1F600 (0xD83D 0xDE00) sorts BEFORE U+E000 (0xE000),
    // whereas in UTF-8 / Unicode scalar value order U+E000 sorts before U+1F600.
    let val = json!({
        "\u{E000}": "private-use",
        "\u{1F600}": "grinning"
    });
    let jcs = canonical_jcs_json(&val);
    assert_eq!(jcs, "{\"😀\":\"grinning\",\"\u{E000}\":\"private-use\"}");
}

#[test]
fn gate37_human_only_hole_physically_rejected() {
    let mut holes = BTreeMap::new();
    holes.insert("hole_policy_cap".to_string(), HoleAccess::HumanOnly);
    holes.insert("hole_helper_lemma".to_string(), HoleAccess::AiEditable);

    let env = TurnEnvelope {
        turn_id: 7,
        draft_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
            .to_string(),
        visited_mus_fingerprints: BTreeSet::new(),
        holes,
    };

    assert_eq!(check_ai_hole_edit(&env, "hole_helper_lemma"), Ok(()));
    assert_eq!(
        check_ai_hole_edit(&env, "hole_policy_cap"),
        Err("ForbiddenHumanOnlyHole".to_string())
    );
    assert!(check_ai_hole_edit(&env, "hole_undeclared").is_err());
}

#[test]
fn gate37_mus_oscillation_detected_order_independently() {
    let mus_turn_1 = vec![
        "constraint_balance_nonneg".to_string(),
        "constraint_fee_cap".to_string(),
        "constraint_conservation".to_string(),
    ];
    let mus_turn_2_permuted = vec![
        "constraint_conservation".to_string(),
        "constraint_balance_nonneg".to_string(),
        "constraint_fee_cap".to_string(),
    ];
    let mus_distinct = vec![
        "constraint_conservation".to_string(),
        "constraint_timeout_bound".to_string(),
    ];

    let mut env = TurnEnvelope {
        turn_id: 1,
        draft_sha256: "a".repeat(64),
        visited_mus_fingerprints: BTreeSet::new(),
        holes: BTreeMap::new(),
    };

    assert!(!detect_mus_oscillation(&env, &mus_turn_1));
    assert_eq!(
        compute_mus_fingerprint(&mus_turn_1),
        compute_mus_fingerprint(&mus_turn_2_permuted)
    );

    let was_seen = env.record_mus_fingerprint(&mus_turn_1);
    assert!(!was_seen);

    // Re-encountering the same MUS in any permutation must trigger oscillation detection.
    assert!(detect_mus_oscillation(&env, &mus_turn_1));
    assert!(detect_mus_oscillation(&env, &mus_turn_2_permuted));
    assert!(!detect_mus_oscillation(&env, &mus_distinct));
}

#[test]
fn gate38_verdict_attestation_verifies_and_rejects_any_tampering() {
    let mut holes = BTreeMap::new();
    holes.insert("hole_1".to_string(), HoleAccess::AiEditable);
    holes.insert("hole_2".to_string(), HoleAccess::HumanOnly);

    let env = TurnEnvelope {
        turn_id: 15,
        draft_sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            .to_string(),
        visited_mus_fingerprints: BTreeSet::from(["deadbeef".to_string()]),
        holes,
    };

    let envelope_jcs = env.to_canonical_jcs();
    let secret_key = b"gift-stage15-attestation-root-key-v1";
    let verdict = "VERDICT:PASS";

    let att = issue_verdict_attestation(secret_key, &envelope_jcs, verdict);
    assert!(verify_verdict_attestation(secret_key, &att));

    // Wrong key must fail.
    assert!(!verify_verdict_attestation(b"wrong-key", &att));

    // Tampering with any byte of verdict must fail.
    let mut tampered_verdict = att.clone();
    tampered_verdict.verdict = "VERDICT:FAIL".to_string();
    assert!(!verify_verdict_attestation(secret_key, &tampered_verdict));

    let mut tampered_verdict_byte = att.clone();
    tampered_verdict_byte.verdict.push(' ');
    assert!(!verify_verdict_attestation(secret_key, &tampered_verdict_byte));

    // Tampering with any byte of envelope_jcs must fail.
    let mut tampered_envelope = att.clone();
    tampered_envelope.envelope_jcs = tampered_envelope.envelope_jcs.replacen("15", "16", 1);
    assert!(!verify_verdict_attestation(secret_key, &tampered_envelope));

    // Tampering with domain or MAC must fail.
    let mut tampered_domain = att.clone();
    tampered_domain.domain = "GIFT-VERDICT-V2".to_string();
    assert!(!verify_verdict_attestation(secret_key, &tampered_domain));

    let mut tampered_mac = att.clone();
    let flipped = if tampered_mac.mac_sha256.starts_with('0') {
        "1"
    } else {
        "0"
    };
    tampered_mac.mac_sha256.replace_range(0..1, flipped);
    assert!(!verify_verdict_attestation(secret_key, &tampered_mac));
}
