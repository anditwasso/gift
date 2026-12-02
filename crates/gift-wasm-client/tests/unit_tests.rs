// SPDX-License-Identifier: MPL-2.0
//! Integration tests for the `gift-wasm-client` WebWorker JSON bridge
//! wired to `gift-syntax` and `gift-tcb-core`.

use gift_wasm_client::{
    DEFAULT_WASM_FUEL_CAP, PROOF_TIER_LABEL, PlaygroundCmd, WASM_ABI_VERSION,
    WASM_PLAYGROUND_MAX_PAGES, check_and_compile_json, wasm_abi_version,
};

#[test]
fn abi_version_matches_constant() {
    assert_eq!(wasm_abi_version(), WASM_ABI_VERSION);
    assert!(wasm_abi_version() >= 1);
}

#[test]
fn cmd_check_valid_gift_function_succeeds_with_real_counts() {
    let req = r#"{"cmd":"check","source":"fn add(a: I64, b: I64) -> I64 { a + b }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":true"#), "resp={resp}");
    assert!(resp.contains(&format!(r#""proofTier":"{PROOF_TIER_LABEL}""#)));
    assert!(resp.contains(r#""cmd":"check""#));
    assert!(resp.contains(&format!(r#""fuelCap":{DEFAULT_WASM_FUEL_CAP}"#)));
    assert!(resp.contains(&format!(r#""maxPages":{WASM_PLAYGROUND_MAX_PAGES}"#)));
    assert!(resp.contains(r#""fnCount":1"#), "resp={resp}");
    assert!(resp.contains(r#""diagnostics":[]"#), "resp={resp}");
}

#[test]
fn cmd_verify_run_valid_gift_function_succeeds() {
    let req = r#"{"cmd":"verify_run","source":"fn add(a: I64, b: I64) -> I64 { a + b }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":true"#), "resp={resp}");
    assert!(resp.contains(r#""cmd":"verify_run""#));
    assert!(resp.contains(r#""fnCount":1"#), "resp={resp}");
    assert!(resp.contains(r#""diagnostics":[]"#), "resp={resp}");
}

#[test]
fn cmd_check_invalid_gift_syntax_fails_with_real_diagnostics() {
    let req = r#"{"cmd":"check","source":"fn broken(a: I64 { ; @bad }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#), "resp={resp}");
    assert!(resp.contains(r#""cmd":"check""#));
    assert!(!resp.contains(r#""diagnostics":[]"#), "resp={resp}");
    assert!(resp.contains(r#""severity":"error""#), "resp={resp}");
}

#[test]
fn cmd_emit_rust0_and_format_return_canonically_formatted_source() {
    for cmd in ["emit_rust0", "format"] {
        let req = format!(r#"{{"cmd":"{cmd}","source":"fn add(a: I64, b: I64) -> I64 {{ a + b }}"}}"#);
        let resp = check_and_compile_json(&req);

        assert!(resp.contains(r#""ok":true"#), "cmd={cmd} resp={resp}");
        assert!(resp.contains(r#""formatted":"#), "cmd={cmd} resp={resp}");
        assert!(resp.contains(r#""diagnostics":[]"#), "cmd={cmd} resp={resp}");
    }
}

#[test]
fn cmd_verify_gfc3_raw_rejects_tampered_certificate_via_wall2() {
    // 48-byte garbage header: valid hex, invalid GFC3RAW magic -> rejected by gift_tcb_core::gfc3::verify_gfc3.
    let tampered_hex = "deadbeef".repeat(12);
    let req = format!(
        r#"{{"cmd":"verify_gfc3_raw","certBytesHex":"{tampered_hex}","artifactHex":"616263"}}"#
    );
    let resp = check_and_compile_json(&req);

    assert!(resp.contains(r#""ok":false"#), "resp={resp}");
    assert!(resp.contains(r#""verdict":"REJECTED""#), "resp={resp}");
    assert!(resp.contains(r#""steps":0"#), "resp={resp}");
    assert!(resp.contains(r#""attestation":"""#), "resp={resp}");
    assert!(resp.contains(r#""code":"E-GFC3-VERIFY""#), "resp={resp}");
    assert!(resp.contains("InvalidMagic"), "resp={resp}");
}

#[test]
fn cmd_verify_gfc3_raw_rejects_malformed_hex_fail_closed() {
    let req = r#"{"cmd":"verify_gfc3_raw","certBytesHex":"not-valid-hex!"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#), "resp={resp}");
    assert!(resp.contains(r#""verdict":"REJECTED""#), "resp={resp}");
    assert!(resp.contains(r#""code":"E-GFC3-HEX""#), "resp={resp}");
}

#[test]
fn empty_source_is_rejected_for_source_commands() {
    for cmd in ["check", "verify_run", "emit_rust0", "format"] {
        for empty_src in ["", "   "] {
            let req = format!(r#"{{"cmd":"{cmd}","source":"{empty_src}"}}"#);
            let resp = check_and_compile_json(&req);

            assert!(resp.contains(r#""ok":false"#), "cmd={cmd} resp={resp}");
            assert!(
                resp.contains(r#""code":"E-SYN-EMPTY""#),
                "cmd={cmd} resp={resp}"
            );
            assert!(
                resp.contains(r#""severity":"error""#),
                "cmd={cmd} resp={resp}"
            );
            assert!(
                resp.contains("empty Gift source buffer"),
                "cmd={cmd} resp={resp}"
            );
        }
    }
}

#[test]
fn unsupported_command_is_rejected_with_rpc_error() {
    let req = r#"{"cmd":"unknown_op","source":"fn add(a: I64, b: I64) -> I64 { a + b }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#), "resp={resp}");
    assert!(resp.contains(r#""code":"E-WASM-RPC""#), "resp={resp}");
    assert!(resp.contains(r#""severity":"error""#), "resp={resp}");
    assert!(resp.contains("unsupported playground cmd: unknown_op"));
}

#[test]
fn playground_cmd_from_wire_parses_all_supported_variants() {
    assert_eq!(PlaygroundCmd::from_wire("check"), Some(PlaygroundCmd::Check));
    assert_eq!(
        PlaygroundCmd::from_wire("verify_run"),
        Some(PlaygroundCmd::VerifyRun)
    );
    assert_eq!(
        PlaygroundCmd::from_wire("emit_rust0"),
        Some(PlaygroundCmd::EmitRust0)
    );
    assert_eq!(
        PlaygroundCmd::from_wire("format"),
        Some(PlaygroundCmd::Format)
    );
    assert_eq!(
        PlaygroundCmd::from_wire("verify_gfc3_raw"),
        Some(PlaygroundCmd::VerifyGfc3Raw)
    );
    assert_eq!(PlaygroundCmd::from_wire("invalid"), None);
}
