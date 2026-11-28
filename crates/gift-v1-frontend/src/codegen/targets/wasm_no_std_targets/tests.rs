//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;

fn sample_vault_files() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "src/vault.gift".to_owned(),
        r#"
module finance.vault;
use std.http;
use std.db;
use std.clock;

type TransferReceipt {
    tx_id: Int,
    amount: Int,
    ok: Bool,
}

design VaultLedger {
    var balance: Int = 100;
    var active: Bool = true;

    on Deposit(amount: Int) when amount > 0 {
        balance = balance +? amount;
    }

    on Withdraw(amount: Int) when amount > 0 {
        balance = balance -? amount;
    }

    must balance >= 0;
}

pub fn preview_fee(amount: Int) -> Int with Http, Clock {
    let fee = amount;
    return fee;
}
"#
        .to_owned(),
    );
    files
}

#[test]
fn emits_valid_wit_policy_and_no_std_for_design_project() {
    let files = sample_vault_files();
    let artifacts =
        emit_multi_target_artifacts("Vault_Edge_PLC", &files).expect("codegen should succeed");

    // 1. Validate WebAssembly Component Model WIT structure.
    assert!(
        artifacts
            .wasm_wit
            .contains("package gift:vault-edge-plc@1.0.0;")
    );
    assert!(artifacts.wasm_wit.contains("interface types {"));
    assert!(artifacts.wasm_wit.contains("record transfer-receipt {"));
    assert!(artifacts.wasm_wit.contains("record state-snapshot {"));
    assert!(artifacts.wasm_wit.contains("variant command {"));
    assert!(artifacts.wasm_wit.contains("deposit(s64),"));
    assert!(artifacts.wasm_wit.contains("withdraw(s64),"));
    assert!(artifacts.wasm_wit.contains("interface core-engine {"));
    assert!(
        artifacts
            .wasm_wit
            .contains("preview-fee: func(amount: s64) -> result<s64, core-error>;")
    );
    assert!(artifacts.wasm_wit.contains("world vault-edge-plc-edge {"));
    assert!(
        artifacts
            .wasm_wit
            .contains("import wasi:clocks/monotonic-clock@0.2.0;")
    );
    assert!(
        artifacts
            .wasm_wit
            .contains("import wasi:http/outgoing-handler@0.2.0;")
    );
    assert!(
        artifacts
            .wasm_wit
            .contains("import wasi:keyvalue/store@0.2.0;")
    );
    assert!(
        artifacts
            .wasm_wit
            .contains("export wasi:http/incoming-handler@0.2.0;")
    );

    // 2. Validate Zero-WASI 5-cap policy JSON.
    assert!(
        artifacts
            .wasm_policy_json
            .contains("\"target\": \"wasm32-wasip2\"")
    );
    assert!(
        artifacts
            .wasm_policy_json
            .contains("\"zero_wasi_default_deny\": true")
    );
    assert!(
        artifacts
            .wasm_policy_json
            .contains("\"max_capabilities\": 5")
    );
    assert!(
        artifacts
            .wasm_policy_json
            .contains("\"enabled_capability_count\": 5")
    );
    assert!(
        artifacts
            .wasm_policy_json
            .contains("wasi:filesystem/types@0.2.0")
    );
    assert!(artifacts.wasm_policy_json.contains("\"ptr_bytes\": 4"));
    assert!(
        artifacts
            .wasm_policy_json
            .contains("\"max_stack_bytes\": 16384")
    );

    // 3. Validate embedded #![no_std] Rust 2024 module.
    assert!(
        artifacts
            .embedded_no_std_rs
            .starts_with("#![no_std]\n#![forbid(unsafe_code)]")
    );
    assert!(
        artifacts
            .embedded_no_std_rs
            .contains("pub struct VaultLedgerState")
    );
    assert!(
        artifacts
            .embedded_no_std_rs
            .contains("pub enum VaultLedgerEvent")
    );
    assert!(
        artifacts
            .embedded_no_std_rs
            .contains("pub struct StaticStateHolder")
    );
    assert!(
        artifacts
            .embedded_no_std_rs
            .contains("pub fn step_in_place(")
    );
    assert!(artifacts.embedded_no_std_rs.contains("checked_add"));
    assert!(artifacts.embedded_no_std_rs.contains("checked_sub"));
    assert!(!artifacts.embedded_no_std_rs.contains("std::"));
    assert!(!artifacts.embedded_no_std_rs.contains("alloc::"));
    assert!(!artifacts.embedded_no_std_rs.contains("HashMap"));
    assert!(!artifacts.embedded_no_std_rs.contains("HashSet"));
    assert!(!artifacts.embedded_no_std_rs.contains("Vec<"));

    // 4. Validate PTR=4 stack budget proof.
    assert!(artifacts.ptr4_stack_bytes > 0);
    assert!(artifacts.ptr4_stack_bytes <= MAX_PTR4_STACK_BYTES);
    assert_eq!(artifacts.ptr4_stack_bytes % 16, 0);
}

#[test]
fn pure_project_enables_minimal_wasi_capabilities() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/pure_sensor.gift".to_owned(),
        r#"
module plc.sensor;

pub fn clamp_reading(val: Int) -> Int {
    return val;
}
"#
        .to_owned(),
    );

    let artifacts =
        emit_multi_target_artifacts("plc_sensor", &files).expect("pure project should succeed");
    // Only monotonic clock is enabled when no HTTP/KV/WallClock effects or designs are present.
    assert!(
        artifacts
            .wasm_policy_json
            .contains("\"enabled_capability_count\": 1")
    );
    assert!(
        artifacts
            .wasm_wit
            .contains("import wasi:clocks/monotonic-clock@0.2.0;")
    );
    assert!(
        !artifacts
            .wasm_wit
            .contains("import wasi:http/outgoing-handler@0.2.0;")
    );
    assert!(
        !artifacts
            .wasm_wit
            .contains("import wasi:keyvalue/store@0.2.0;")
    );
    assert!(artifacts.ptr4_stack_bytes <= MAX_PTR4_STACK_BYTES);
}

#[test]
fn rejects_empty_project_name_and_empty_files() {
    let files = sample_vault_files();
    let err_proj =
        emit_multi_target_artifacts("   ", &files).expect_err("blank project name must fail");
    assert!(err_proj.contains(ERR_TARGET_INVALID_PROJECT));

    let empty_files = BTreeMap::new();
    let err_files = emit_multi_target_artifacts("demo", &empty_files)
        .expect_err("empty file map must fail");
    assert!(err_files.contains(ERR_TARGET_EMPTY_FILES));
}

#[test]
fn rejects_at_attribute_in_gift_source() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/bad.gift".to_owned(),
        "@inline\nfn foo() -> Int { return 1; }\n".to_owned(),
    );
    let err = emit_multi_target_artifacts("bad_attr", &files)
        .expect_err("at-sign attribute must be rejected");
    assert!(err.contains(ERR_SYN_NO_AT_ATTR));
}

#[test]
fn ignores_at_sign_inside_comments_and_strings() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/comment_at.gift".to_owned(),
        "// contact ops@example.com\n/* block @ comment */\npub fn ok() -> Int { return 1; }\n"
            .to_owned(),
    );
    let artifacts = emit_multi_target_artifacts("comment_ok", &files)
        .expect("@ inside comments must be allowed");
    assert!(
        artifacts
            .wasm_wit
            .contains("package gift:comment-ok@1.0.0;")
    );
}

#[test]
fn rejects_ptr4_stack_overflow_above_16384_bytes() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/huge_state.gift".to_owned(),
        r#"
design OversizedPlc {
    var ring_buffer: [u8; 20000] = 0;
    on Push(sample: Int) {
        ring_buffer = sample;
    }
}
"#
        .to_owned(),
    );
    let err = emit_multi_target_artifacts("oversized_plc", &files)
        .expect_err("state exceeding 16384-byte PTR=4 stack budget must fail");
    assert!(err.contains(ERR_MEM_STACK_EXCEEDED));
}

#[test]
fn rejects_direct_and_mutual_recursion_for_stack_bound() {
    let mut direct_files = BTreeMap::new();
    direct_files.insert(
        "src/rec.gift".to_owned(),
        "fn spin(n: Int) -> Int { return spin(n); }\n".to_owned(),
    );
    let err_direct = emit_multi_target_artifacts("rec_direct", &direct_files)
        .expect_err("direct recursion must be rejected");
    assert!(err_direct.contains(ERR_MEM_STACK_CYCLE));

    let mut mutual_files = BTreeMap::new();
    mutual_files.insert(
        "src/mutual.gift".to_owned(),
        "fn ping(n: Int) -> Int { return pong(n); }\nfn pong(n: Int) -> Int { return ping(n); }\n"
            .to_owned(),
    );
    let err_mutual = emit_multi_target_artifacts("rec_mutual", &mutual_files)
        .expect_err("mutual recursion must be rejected");
    assert!(err_mutual.contains(ERR_MEM_STACK_CYCLE));
}

#[test]
fn output_is_byte_for_byte_deterministic_and_sanitizes_keywords() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/kw.gift".to_owned(),
        r#"
design Record {
    var type: Int = 7;
    var gen: Int = 3;
    on Match(world: Int) {
        type = type +? world;
    }
}
"#
        .to_owned(),
    );

    let first = emit_multi_target_artifacts("123_MyApp", &files).expect("first emit ok");
    let second = emit_multi_target_artifacts("123_MyApp", &files).expect("second emit ok");
    assert_eq!(first, second);

    // Numeric prefix & WIT/Rust-2024 keyword sanitization.
    assert!(first.wasm_wit.contains("package gift:p-123-my-app@1.0.0;"));
    assert!(first.wasm_wit.contains("type-item: s64,"));
    assert!(first.embedded_no_std_rs.contains("pub type_val: i64,"));
    assert!(first.embedded_no_std_rs.contains("pub gen_val: i64,"));
}
