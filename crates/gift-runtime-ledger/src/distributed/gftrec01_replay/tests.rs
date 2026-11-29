//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Comprehensive unit tests for `GFTREC01` flight recorder and time-travel replay engine.

use super::*;
use crate::zone_c_host_adapters::HostPortKind;
use std::collections::BTreeMap;

fn sample_payload(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert((*k).to_string(), (*v).to_string());
    }
    map
}

#[test]
fn sha256_matches_nist_test_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn recorder_redacts_all_sensitive_keys_and_inline_secrets_zero_leak() {
    let mut recorder = GftRec01Recorder::new(0xDEAD_BEEF_CAFE_0001);

    let raw_outbound = sample_payload(&[
        ("Authorization", "Bearer eyJhbGciOiJIUzI1NiJ9.supersecret"),
        ("client_secret", "sk_live_99999999"),
        ("access_token", "tok_live_abcdef"),
        ("db_password", "hunter2_ultra_secret"),
        ("order_id", "ord-42"),
        (
            "debug_note",
            "auth header Bearer topsecret_inline token=inline_tok_123",
        ),
    ]);

    recorder.record_outbound(
        10,
        HostPortKind::Http,
        "POST /v1/payments/charge",
        "corr-001",
        &raw_outbound,
        PortOutcome::Ok,
    );

    let raw_inbound = sample_payload(&[("status", "500")]);
    recorder.record_inbound(
        15,
        HostPortKind::Http,
        "POST /v1/payments/charge",
        "corr-001",
        &raw_inbound,
        PortOutcome::Err {
            code: "UPSTREAM_AUTH".to_string(),
            message: "rejected password=raw_pw_leak secret:raw_sec_leak".to_string(),
        },
    );

    let trace = recorder.trace();
    assert_eq!(trace.magic, GFTREC01_MAGIC);
    assert_eq!(trace.version, GFTREC01_VERSION);
    assert!(trace.verify_chain_integrity().is_ok());

    // Verify redacted payload values.
    let f0 = &trace.frames[0];
    assert_eq!(
        f0.payload.get("Authorization").map(String::as_str),
        Some(REDACTED_SENTINEL)
    );
    assert_eq!(
        f0.payload.get("client_secret").map(String::as_str),
        Some(REDACTED_SENTINEL)
    );
    assert_eq!(
        f0.payload.get("access_token").map(String::as_str),
        Some(REDACTED_SENTINEL)
    );
    assert_eq!(
        f0.payload.get("db_password").map(String::as_str),
        Some(REDACTED_SENTINEL)
    );
    assert_eq!(
        f0.payload.get("order_id").map(String::as_str),
        Some("ord-42")
    );
    assert!(f0.redacted_field_count >= 6);

    // Verify zero secret leakage in both serialized JSON and formatted audit logs.
    let serialized = trace.to_deterministic_json();
    let audit_logs = recorder.format_audit_log().join("\n");
    for leaked in [
        "eyJhbGciOiJIUzI1NiJ9.supersecret",
        "sk_live_99999999",
        "tok_live_abcdef",
        "hunter2_ultra_secret",
        "topsecret_inline",
        "inline_tok_123",
        "raw_pw_leak",
        "raw_sec_leak",
    ] {
        assert!(
            !serialized.contains(leaked),
            "trace JSON leaked secret material: {leaked}"
        );
        assert!(
            !audit_logs.contains(leaked),
            "audit log leaked secret material: {leaked}"
        );
    }
}

#[test]
fn time_travel_replayer_forward_backward_seek_and_run_until_fault_bit_exact() {
    let mut recorder = GftRec01Recorder::new(0x1234_5678_9ABC_DEF0);

    // seq 0: outbound DB write
    recorder.record_outbound(
        100,
        HostPortKind::Db,
        "db.tx.begin",
        "tx-1",
        &sample_payload(&[("shard", "s0")]),
        PortOutcome::Ok,
    );
    // seq 1: inbound DB ok
    recorder.record_inbound(
        105,
        HostPortKind::Db,
        "db.tx.begin",
        "tx-1",
        &sample_payload(&[("tx_id", "9001")]),
        PortOutcome::Ok,
    );
    // seq 2: outbound HTTP payment call
    recorder.record_outbound(
        110,
        HostPortKind::Http,
        "POST /v1/wire",
        "wire-7",
        &sample_payload(&[("amount", "5000")]),
        PortOutcome::Ok,
    );
    // seq 3: inbound Timeout fault
    recorder.record_inbound(
        140,
        HostPortKind::Http,
        "POST /v1/wire",
        "wire-7",
        &sample_payload(&[("elapsed_ms", "30000")]),
        PortOutcome::Fault(PortFaultKind::Timeout),
    );
    // seq 4: outbound EventBus publish
    recorder.record_outbound(
        145,
        HostPortKind::EventBus,
        "events.publish",
        "evt-9",
        &sample_payload(&[("topic", "settlement")]),
        PortOutcome::Ok,
    );
    // seq 5: inbound Disconnect fault
    recorder.record_inbound(
        150,
        HostPortKind::EventBus,
        "events.publish",
        "evt-9",
        &sample_payload(&[("broker", "b2")]),
        PortOutcome::Fault(PortFaultKind::Disconnect),
    );
    // seq 6: inbound OutOfOrder fault
    recorder.record_inbound(
        160,
        HostPortKind::EventBus,
        "events.consume",
        "evt-10",
        &sample_payload(&[("partition", "3")]),
        PortOutcome::Fault(PortFaultKind::OutOfOrder {
            expected_seq: 42,
            observed_seq: 44,
        }),
    );

    let trace = recorder.into_trace();
    let mut replayer = TimeTravelReplayer::new(trace).expect("valid trace must load");
    assert_eq!(replayer.cursor(), 0);
    assert_eq!(replayer.total_frames(), 7);

    // Run until first fault (Timeout at seq 3).
    let fault1 = replayer.run_until_fault().expect("must hit Timeout fault");
    assert_eq!(fault1.seq, 3);
    assert_eq!(fault1.fault_kind, PortFaultKind::Timeout);
    assert_eq!(replayer.cursor(), 4);
    let state_at_fault1 = replayer.current_state().clone();

    // Continue to second fault (Disconnect at seq 5).
    let fault2 = replayer
        .run_until_fault()
        .expect("must hit Disconnect fault");
    assert_eq!(fault2.seq, 5);
    assert_eq!(fault2.fault_kind, PortFaultKind::Disconnect);
    assert_eq!(replayer.cursor(), 6);

    // Continue to third fault (OutOfOrder at seq 6).
    let fault3 = replayer
        .run_until_fault()
        .expect("must hit OutOfOrder fault");
    assert_eq!(fault3.seq, 6);
    assert_eq!(
        fault3.fault_kind,
        PortFaultKind::OutOfOrder {
            expected_seq: 42,
            observed_seq: 44,
        }
    );
    assert_eq!(replayer.cursor(), 7);
    assert!(replayer.run_until_fault().is_none());

    // Step backward 3 times back to cursor 4 (seq 3) and assert 100% bit-exact state.
    let rewound_6 = replayer.step_backward().expect("rewind seq 6");
    assert_eq!(rewound_6.seq, 6);
    let rewound_5 = replayer.step_backward().expect("rewind seq 5");
    assert_eq!(rewound_5.seq, 5);
    let rewound_4 = replayer.step_backward().expect("rewind seq 4");
    assert_eq!(rewound_4.seq, 4);

    assert_eq!(replayer.cursor(), 4);
    assert_eq!(replayer.current_state(), &state_at_fault1);
    assert_eq!(
        replayer.current_state(),
        &replayer.recompute_state_from_scratch(4)
    );

    // Seek backward to seq 0, then forward to seq 2, verifying in-flight call tracking.
    let s0 = replayer.seek(0).expect("seek seq 0").clone();
    assert_eq!(s0.current_seq, Some(0));
    assert!(s0.in_flight_calls.contains_key("tx-1"));
    assert_eq!(s0, replayer.recompute_state_from_scratch(1));

    let s2 = replayer.seek(2).expect("seek seq 2").clone();
    assert_eq!(s2.current_seq, Some(2));
    assert!(!s2.in_flight_calls.contains_key("tx-1"));
    assert!(s2.in_flight_calls.contains_key("wire-7"));

    // Step forward one step from seq 2 -> seq 3 and confirm bit-exact equality with initial run.
    let stepped = replayer.step_forward().expect("step to seq 3");
    assert_eq!(stepped.seq, 3);
    assert_eq!(replayer.current_state(), &state_at_fault1);

    // Out-of-bounds seek must return SequenceOutOfBounds.
    assert_eq!(
        replayer.seek(99),
        Err(ReplayError::SequenceOutOfBounds {
            requested: 99,
            total_frames: 7,
        })
    );
}

#[test]
fn deterministic_json_roundtrip_and_serde_interop() {
    let mut recorder = GftRec01Recorder::new(777);
    recorder.record_outbound(
        1,
        HostPortKind::Auth,
        "auth.verify",
        "auth-1",
        &sample_payload(&[
            ("authorization", "Bearer secret-jwt"),
            ("tenant", "acme\"corp\\01\nline2"),
        ]),
        PortOutcome::Ok,
    );
    recorder.record_inbound(
        2,
        HostPortKind::Auth,
        "auth.verify",
        "auth-1",
        &sample_payload(&[("subject", "user-7")]),
        PortOutcome::Fault(PortFaultKind::OutOfOrder {
            expected_seq: 1,
            observed_seq: 3,
        }),
    );

    let trace = recorder.into_trace();
    let json_a = trace.to_deterministic_json();
    let json_b = trace.to_deterministic_json();
    assert_eq!(json_a, json_b, "deterministic JSON must be byte-identical");

    let parsed = GftRec01Trace::from_deterministic_json_verified(&json_a)
        .expect("verified JSON round-trip must succeed");
    assert_eq!(parsed, trace);

    // Verify 100% interoperability with serde_json.
    let serde_parsed: GftRec01Trace =
        serde_json::from_str(&json_a).expect("serde_json must parse deterministic JSON");
    assert_eq!(serde_parsed, trace);
}

#[test]
fn verify_chain_integrity_detects_tampering_and_clock_regression() {
    let mut recorder = GftRec01Recorder::new(42);
    recorder.record_outbound(
        10,
        HostPortKind::Http,
        "GET /health",
        "c-1",
        &sample_payload(&[("host", "api.internal")]),
        PortOutcome::Ok,
    );
    recorder.record_inbound(
        20,
        HostPortKind::Http,
        "GET /health",
        "c-1",
        &sample_payload(&[("status", "200")]),
        PortOutcome::Ok,
    );

    let valid_trace = recorder.into_trace();
    assert!(valid_trace.verify_chain_integrity().is_ok());

    // 1. Tamper with magic header.
    let mut bad_magic = valid_trace.clone();
    bad_magic.magic = "TAMPERED".to_string();
    assert!(matches!(
        bad_magic.verify_chain_integrity(),
        Err(ReplayError::InvalidMagic { .. })
    ));

    // 2. Tamper with payload inside frame 0.
    let mut bad_payload = valid_trace.clone();
    bad_payload.frames[0]
        .payload
        .insert("host".to_string(), "evil.example".to_string());
    assert!(matches!(
        bad_payload.verify_chain_integrity(),
        Err(ReplayError::FrameSha256Mismatch { seq: 0, .. })
    ));
    assert!(TimeTravelReplayer::new(bad_payload).is_err());

    // 3. Tamper with logical clock monotonicity.
    let mut bad_clock = valid_trace.clone();
    bad_clock.frames[1].logical_clock = 5;
    assert!(matches!(
        bad_clock.verify_chain_integrity(),
        Err(ReplayError::NonMonotonicLogicalClock {
            seq: 1,
            previous_clock: 10,
            observed_clock: 5,
        })
    ));

    // 4. Tamper with final FNV-1a chain digest.
    let mut bad_fnv = valid_trace;
    bad_fnv.chain_fnv1a ^= 1;
    assert!(matches!(
        bad_fnv.verify_chain_integrity(),
        Err(ReplayError::TraceChainFnv1aMismatch { .. })
    ));
}

#[test]
fn recorder_clamps_regressing_logical_clocks_monotonically() {
    let mut recorder = GftRec01Recorder::new(99);
    recorder.record_outbound(
        50,
        HostPortKind::MonotonicClock,
        "time.now",
        "clk-1",
        &BTreeMap::new(),
        PortOutcome::Ok,
    );
    recorder.record_inbound(
        30, // regressing clock must be clamped to 50
        HostPortKind::MonotonicClock,
        "time.now",
        "clk-1",
        &BTreeMap::new(),
        PortOutcome::Ok,
    );

    let trace = recorder.into_trace();
    assert_eq!(trace.frames[0].logical_clock, 50);
    assert_eq!(trace.frames[1].logical_clock, 50);
    assert!(trace.verify_chain_integrity().is_ok());
}

#[test]
fn binary_frame_codec_roundtrip_preserves_prio_node_and_detects_blake3_tampering() {
    let mut recorder = GftRec01Recorder::new(0x55AA_1234);
    let payload = sample_payload(&[("order_id", "ord-99"), ("token", "secret-val")]);
    recorder.record_port_event(PortEventInput {
        logical_clock: 100,
        prio: 3,
        node: 7,
        port: HostPortKind::Http,
        operation: "POST /v1/settle".to_string(),
        direction: PortDirection::Outbound,
        correlation_id: "corr-bin-1".to_string(),
        payload: &payload,
        outcome: PortOutcome::Ok,
    });
    recorder.record_port_event(PortEventInput {
        logical_clock: 120,
        prio: 1,
        node: 12,
        port: HostPortKind::EventBus,
        operation: "events.consume".to_string(),
        direction: PortDirection::Inbound,
        correlation_id: "corr-bin-1".to_string(),
        payload: &sample_payload(&[("partition", "2")]),
        outcome: PortOutcome::Fault(PortFaultKind::OutOfOrder {
            expected_seq: 10,
            observed_seq: 11,
        }),
    });

    let trace = recorder.into_trace();
    let bin = trace.to_binary_bytes();
    assert_eq!(&bin[..8], &GFTREC01_BINARY_MAGIC);

    let decoded = GftRec01Trace::from_binary_bytes_verified(&bin)
        .expect("binary GFTREC01 round-trip must succeed");
    assert_eq!(decoded, trace);
    assert_eq!(decoded.frames[0].prio, 3);
    assert_eq!(decoded.frames[0].node, 7);
    assert_eq!(decoded.frames[1].prio, 1);
    assert_eq!(decoded.frames[1].node, 12);

    // Standalone binary frame round-trip
    let prev = [0xABu8; 32];
    let enc_frame = encode_binary_frame(&trace.frames[0], &prev);
    let dec_frame = decode_binary_frame(&enc_frame.wire_bytes, &prev)
        .expect("standalone frame decode must succeed");
    assert_eq!(dec_frame.frame, trace.frames[0]);
    assert_eq!(dec_frame.frame_blake3, enc_frame.frame_blake3);

    // Tamper with a byte -> BLAKE3 mismatch
    let mut tampered = bin.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 0xFF;
    assert!(matches!(
        GftRec01Trace::from_binary_bytes(&tampered),
        Err(ReplayError::Blake3DigestMismatch { .. })
    ));

    // Truncated input -> clean BinaryDecodeError (never panics)
    assert!(matches!(
        GftRec01Trace::from_binary_bytes(&bin[..16]),
        Err(ReplayError::BinaryDecodeError { .. })
    ));
}

#[test]
fn same_seed_deterministic_replay_produces_bit_identical_trace_and_states() {
    let build_trace = |seed: u64| -> GftRec01Trace {
        let mut recorder = GftRec01Recorder::new(seed);
        let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
        for step in 0_u64..8_u64 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let clock = (step + 1) * 10;
            let corr = format!("seed-{seed:016x}-step-{step}");
            let amount_s = (state % 10_000).to_string();
            let payload = sample_payload(&[("amount", &amount_s), ("token", "secret_val")]);
            recorder.record_outbound(
                clock,
                HostPortKind::Http,
                "POST /v1/settle",
                &corr,
                &payload,
                PortOutcome::Ok,
            );
            let outcome = if state % 3 == 0 {
                PortOutcome::Fault(PortFaultKind::Timeout)
            } else {
                PortOutcome::Ok
            };
            recorder.record_inbound(
                clock + 5,
                HostPortKind::Http,
                "POST /v1/settle",
                &corr,
                &sample_payload(&[("status", "done")]),
                outcome,
            );
        }
        recorder.into_trace()
    };

    let seed_a: u64 = 0x61F7_2026_0000_0042;
    let seed_b: u64 = 0x61F7_2026_0000_0043;

    let trace_a1 = build_trace(seed_a);
    let trace_a2 = build_trace(seed_a);
    let trace_b = build_trace(seed_b);

    assert_eq!(trace_a1, trace_a2, "same seed must yield identical GFTREC01 trace");
    assert_eq!(trace_a1.to_deterministic_json(), trace_a2.to_deterministic_json());
    assert_eq!(trace_a1.to_binary_bytes(), trace_a2.to_binary_bytes());
    assert_ne!(trace_a1.chain_sha256, trace_b.chain_sha256);

    let bin_a1 = trace_a1.to_binary_bytes();
    let decoded_a1 = GftRec01Trace::from_binary_bytes_verified(&bin_a1)
        .expect("verified binary decode must succeed");
    let mut rep_1 = TimeTravelReplayer::new(trace_a1).expect("replayer 1 init");
    let mut rep_2 = TimeTravelReplayer::new(decoded_a1).expect("replayer 2 init");

    assert_eq!(rep_1.total_frames(), rep_2.total_frames());
    for seq in 0..rep_1.total_frames() {
        let f1 = rep_1.step_forward().expect("rep_1 step_forward");
        let f2 = rep_2.step_forward().expect("rep_2 step_forward");
        assert_eq!(f1, f2, "frame {seq} diverged on same-seed replay");
        assert_eq!(
            rep_1.current_state(),
            rep_2.current_state(),
            "replay state diverged at cursor {}",
            seq + 1
        );
    }
}
