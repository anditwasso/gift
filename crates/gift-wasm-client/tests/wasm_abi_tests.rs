// SPDX-License-Identifier: MPL-2.0
//! Host-side integration tests for `gift-wasm-client` Playground RPC and ABI invariants.

use gift_wasm_client::{
    PROOF_TIER_LABEL, WASM_ABI_VERSION, check_and_compile_json, wasm_abi_version,
};

#[test]
fn wasm_abi_version_is_one() {
    assert_eq!(WASM_ABI_VERSION, 1);
    assert_eq!(wasm_abi_version(), 1);
}

#[test]
fn check_and_verify_run_accept_valid_gift_source() {
    let sample = "fn add(a: I64, b: I64) -> I64 { a + b }";
    for cmd in ["check", "verify_run"] {
        let req = format!(r#"{{"cmd":"{cmd}","source":"{sample}"}}"#);
        let resp = check_and_compile_json(&req);
        assert!(
            resp.contains(r#""ok":true"#),
            "expected ok=true for `{cmd}`, got: {resp}"
        );
        assert!(
            resp.contains(PROOF_TIER_LABEL),
            "expected proofTier `{PROOF_TIER_LABEL}`, got: {resp}"
        );
        assert!(
            resp.contains(r#""diagnostics":[]"#),
            "expected empty diagnostics for `{cmd}`, got: {resp}"
        );
    }
}

#[test]
fn format_and_emit_rust0_return_canonical_output() {
    let sample = "fn id(x: I64) -> I64 { x }";
    for cmd in ["format", "emit_rust0"] {
        let req = format!(r#"{{"cmd":"{cmd}","source":"{sample}"}}"#);
        let resp = check_and_compile_json(&req);
        assert!(
            resp.contains(r#""ok":true"#),
            "expected ok=true for `{cmd}`, got: {resp}"
        );
        assert!(
            resp.contains("fn id(x: I64) -> I64"),
            "expected formatted output for `{cmd}`, got: {resp}"
        );
    }
}

#[test]
fn verify_gfc3_raw_rejects_malformed_inputs_fail_closed() {
    let missing_field_resp = check_and_compile_json(r#"{"cmd":"verify_gfc3_raw","source":"fn main() -> I64 { 0 }"}"#);
    assert!(missing_field_resp.contains(r#""ok":false"#), "got: {missing_field_resp}");
    assert!(missing_field_resp.contains(r#""verdict":"REJECTED""#), "got: {missing_field_resp}");

    let bad_hex = check_and_compile_json(
        r#"{"cmd":"verify_gfc3_raw","source":"fn main() -> I64 { 0 }","certBytesHex":"ZZZZ"}"#,
    );
    assert!(bad_hex.contains(r#""ok":false"#), "got: {bad_hex}");
    assert!(bad_hex.contains(r#""verdict":"REJECTED""#), "got: {bad_hex}");

    let short_hex_resp = check_and_compile_json(
        r#"{"cmd":"verify_gfc3_raw","source":"fn main() -> I64 { 0 }","certBytesHex":"deadbeef"}"#,
    );
    assert!(short_hex_resp.contains(r#""ok":false"#), "got: {short_hex_resp}");
    assert!(short_hex_resp.contains(r#""verdict":"REJECTED""#), "got: {short_hex_resp}");
}

#[test]
fn empty_source_and_unknown_commands_fail_closed() {
    let empty_src = check_and_compile_json(r#"{"cmd":"check","source":"   "}"#);
    assert!(empty_src.contains(r#""ok":false"#), "got: {empty_src}");
    assert!(empty_src.contains("E-SYN-EMPTY"), "got: {empty_src}");

    let unknown_cmd = check_and_compile_json(r#"{"cmd":"unknown_op","source":"fn f() -> I64 { 1 }"}"#);
    assert!(unknown_cmd.contains(r#""ok":false"#), "got: {unknown_cmd}");
    assert!(unknown_cmd.contains("E-WASM-RPC"), "got: {unknown_cmd}");

    let malformed_json = check_and_compile_json("{not valid json");
    assert!(malformed_json.contains(r#""ok":false"#), "got: {malformed_json}");
    assert!(malformed_json.contains("E-SYN-EMPTY"), "got: {malformed_json}");
}
