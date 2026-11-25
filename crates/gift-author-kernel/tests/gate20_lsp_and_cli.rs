//! Gate 20: Standard LSP 3.17 JSON-RPC Diagnostics/Symbols/Hover/Mermaid Engine
//! & Real CLI `--verify-report` / `--lsp-diagnostics` End-to-End Verification.

use std::fs;
use std::process::Command;

use gift_author_kernel::{
    lsp_bridge::LspServerState,
    rust_target::compile_gift_request_json,
};
use serde_json::{Value, json};

const VALID_GIFT: &str = r#"
record PaymentOrder {
  amount_cents: Int;
  approved: Bool;
}

export design PaymentCheck(order: PaymentOrder) {
  must PositiveAmount: order.amount_cents > 0;
  must MaxCap: order.amount_cents <= 100000;
}
"#;

const HOLE_GIFT: &str = r#"
record PaymentOrder {
  amount_cents: Int;
}

export design PaymentCheck(order: PaymentOrder) {
  must PositiveAmount: order.amount_cents > 0;
  decide RiskThreshold: Int options [5000, 10000] because "风险阈值待定";
}
"#;

#[test]
fn gate20_lsp_317_lifecycle_diagnostics_symbols_hover_and_mermaid() {
    let mut server = LspServerState::new();

    // 1. initialize
    let init_res = server.handle_json_rpc(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {}
    }));
    assert_eq!(init_res.len(), 1);
    assert_eq!(init_res[0]["result"]["capabilities"]["documentSymbolProvider"], true);
    assert_eq!(init_res[0]["result"]["capabilities"]["hoverProvider"], true);
    assert!(server.initialized);

    // 2. didOpen valid document -> 0 diagnostics
    let uri = "file:///workspace/payment.gift";
    let open_res = server.handle_json_rpc(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": uri,
                "languageId": "gift",
                "version": 1,
                "text": VALID_GIFT
            }
        }
    }));
    assert_eq!(open_res.len(), 1);
    assert_eq!(open_res[0]["method"], "textDocument/publishDiagnostics");
    assert_eq!(open_res[0]["params"]["diagnostics"].as_array().unwrap().len(), 0);

    // 3. documentSymbol
    let sym_res = server.handle_json_rpc(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "textDocument/documentSymbol",
        "params": { "textDocument": { "uri": uri } }
    }));
    let symbols = sym_res[0]["result"].as_array().unwrap();
    assert!(!symbols.is_empty());

    // 4. hover on line 1 (0-based line 1 = 1-based line 2: `record PaymentOrder`)
    let hover_res = server.handle_json_rpc(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "textDocument/hover",
        "params": {
            "textDocument": { "uri": uri },
            "position": { "line": 1, "character": 7 }
        }
    }));
    assert!(hover_res[0]["result"]["contents"]["value"].as_str().unwrap().contains("PaymentOrder"));

    // 5. gift/architectureMermaid
    let mer_res = server.handle_json_rpc(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "gift/architectureMermaid",
        "params": { "textDocument": { "uri": uri } }
    }));
    let mermaid = mer_res[0]["result"]["mermaid"].as_str().unwrap();
    assert!(mermaid.contains("flowchart TD"));

    // 6. didChange introducing an unresolved hole -> 0-based diagnostic with zero jargon
    let change_res = server.handle_json_rpc(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": HOLE_GIFT }]
        }
    }));
    let diags = change_res[0]["params"]["diagnostics"].as_array().unwrap();
    assert!(!diags.is_empty());
    // Line 8 in 1-based HOLE_GIFT -> 0-based line 7
    assert_eq!(diags[0]["range"]["start"]["line"].as_u64().unwrap(), 7);
    assert_eq!(diags[0]["source"], "gift");
}

#[test]
fn gate20_cli_verify_report_and_lsp_diagnostics_real_binary() {
    let bin = env!("CARGO_BIN_EXE_gift-author-kernel");
    let tmp = std::env::temp_dir().join("gift_gate20_cli_test");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // Compile a real report JSON
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "payment.gift",
        "crate_name": "payment_check",
        "source": VALID_GIFT,
    });
    let report_bytes = compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
    let valid_report_path = tmp.join("valid_report.json");
    fs::write(&valid_report_path, &report_bytes).unwrap();

    // 1. CLI --verify-report on valid report -> exit 0 + verified verdict
    let out_ok = Command::new(bin)
        .arg("--verify-report")
        .arg(&valid_report_path)
        .output()
        .expect("CLI must execute");
    assert!(
        out_ok.status.success(),
        "valid report failed --verify-report: {}",
        String::from_utf8_lossy(&out_ok.stdout)
    );
    let verdict_json: Value = serde_json::from_slice(&out_ok.stdout).unwrap();
    assert_eq!(verdict_json["schema"], "gift.kernel-checker-verdict/1");
    assert_eq!(verdict_json["r6_budget_verified"], true);

    // 2. CLI --verify-report on tampered report -> exit 1
    let mut tampered: Value = serde_json::from_slice(&report_bytes).unwrap();
    tampered["dlf_certificate"]["invariants"]["a1_discrete_exact_carrier"] = Value::Bool(false);
    let tampered_path = tmp.join("tampered_report.json");
    fs::write(&tampered_path, serde_json::to_vec(&tampered).unwrap()).unwrap();
    let out_bad = Command::new(bin)
        .arg("--verify-report")
        .arg(&tampered_path)
        .output()
        .expect("CLI must execute");
    assert!(!out_bad.status.success(), "tampered report must be rejected");

    // 3. CLI --lsp-diagnostics on .gift file with hole -> exit 0 + LSP publishDiagnostics JSON
    let hole_path = tmp.join("hole.gift");
    fs::write(&hole_path, HOLE_GIFT).unwrap();
    let out_lsp = Command::new(bin)
        .arg("--lsp-diagnostics")
        .arg(&hole_path)
        .output()
        .expect("CLI must execute");
    assert!(out_lsp.status.success());
    let lsp_json: Value = serde_json::from_slice(&out_lsp.stdout).unwrap();
    assert_eq!(lsp_json["method"], "textDocument/publishDiagnostics");
    assert!(!lsp_json["params"]["diagnostics"].as_array().unwrap().is_empty());

    let _ = fs::remove_dir_all(&tmp);
}
