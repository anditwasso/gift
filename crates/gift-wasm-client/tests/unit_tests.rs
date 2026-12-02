//! Integration tests for the `gift-wasm-client` WebWorker JSON bridge.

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
fn cmd_check_valid_source_returns_fail_closed_unlinked_response() {
    let req = r#"{"cmd":"check","source":"fn main() -> Int { 1 }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#));
    assert!(resp.contains(&format!(r#""proofTier":"{PROOF_TIER_LABEL}""#)));
    assert!(resp.contains(r#""cmd":"check""#));
    assert!(resp.contains(r#""sourceBytes":22"#));
    assert!(resp.contains(&format!(r#""fuelCap":{DEFAULT_WASM_FUEL_CAP}"#)));
    assert!(resp.contains(&format!(r#""maxPages":{WASM_PLAYGROUND_MAX_PAGES}"#)));
    assert!(resp.contains(r#""code":"E-WASM-UNLINKED""#));
}

#[test]
fn cmd_verify_run_valid_source_returns_fail_closed_unlinked_response() {
    let req = r#"{"cmd":"verify_run","source":"fn add(a: Int, b: Int) -> Int { a + b }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#));
    assert!(resp.contains(r#""cmd":"verify_run""#));
    assert!(resp.contains(r#""sourceBytes":39"#));
    assert!(resp.contains(r#""code":"E-WASM-UNLINKED""#));
}

#[test]
fn cmd_emit_rust0_valid_source_returns_fail_closed_unlinked_response() {
    let req = r#"{"cmd":"emit_rust0","source":"fn zero() -> Int { 0 }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#));
    assert!(resp.contains(r#""cmd":"emit_rust0""#));
    assert!(resp.contains(r#""sourceBytes":22"#));
    assert!(resp.contains(r#""code":"E-WASM-UNLINKED""#));
}

#[test]
fn cmd_verify_gfc3_raw_allows_empty_source() {
    let req = r#"{"cmd":"verify_gfc3_raw","certBytesHex":"deadbeef"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#));
    assert!(resp.contains(r#""cmd":"verify_gfc3_raw""#));
    assert!(resp.contains(r#""sourceBytes":0"#));
    assert!(resp.contains(r#""code":"E-WASM-UNLINKED""#));
    assert!(!resp.contains(r#""code":"E-SYN-EMPTY""#));
}

#[test]
fn empty_source_is_rejected_for_source_commands() {
    for cmd in ["check", "verify_run", "emit_rust0"] {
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
    let req = r#"{"cmd":"unknown_op","source":"fn main() -> Int { 1 }"}"#;
    let resp = check_and_compile_json(req);

    assert!(resp.contains(r#""ok":false"#));
    assert!(resp.contains(r#""code":"E-WASM-RPC""#));
    assert!(resp.contains(r#""severity":"error""#));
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
        PlaygroundCmd::from_wire("verify_gfc3_raw"),
        Some(PlaygroundCmd::VerifyGfc3Raw)
    );
    assert_eq!(PlaygroundCmd::from_wire("invalid"), None);
}
