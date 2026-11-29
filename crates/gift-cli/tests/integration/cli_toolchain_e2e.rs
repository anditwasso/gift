// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

//! End-to-end integration tests for the Gift CLI toolchain subsystems.
//!
//! Exercises the real `giftc` CLI binary and all 11 newly wired toolchain subsystems:
//! 1. `giftc project` — one-command full engineering graph projection (Mermaid/DOT/JSON/HTML)
//! 2. `giftc workspace` — `gift.toml` multi-package workspace + deterministic lockfile
//! 3. `giftc fmt` — canonical formatting + comment preservation + idempotency
//! 4. `giftc doc` — deterministic Markdown + zero-CDN HTML API documentation
//! 5. `giftc test` — multi-seed Deterministic Simulation Testing (DST)
//! 6. `giftc repro` — deterministic `SOURCE_DATE_EPOCH` reproducible build attestation
//! 7. `giftc lsp` — live JSON-RPC 2.0 `Content-Length` stdio Language Server session
//! 8. 65-Code Diagnostic Constitution (8 prefixes + zero-jargon verification)
//! 9. Zone C FFI Zero-Contamination & Panic-Containment gate
//! 10. Zero-Downtime CPS/Schema Epoch Migration with conservation check
//! 11. `GFTSPAN1` / `GFI1` / `GFC1` canonical binary wire contracts

const ERR_E_COL_NONDETERMINISTIC: &str = "E-COL-NONDETERMINISTIC";
const ERR_E_SYN_NO_AT_ATTR: &str = "E-SYN-NO-AT-ATTR";

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn giftc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_giftc")
}

fn make_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gift_gate49_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn gate49_one_command_engineering_graph_projection_and_cli_suite() {
    let root = workspace_root();
    let demo_dir = root.join("examples/workspaces/vault_ledger");
    let demo_toml = demo_dir.join("gift.toml");
    let demo_vault = demo_dir.join("src/vault.gift");
    assert!(demo_toml.is_file(), "workspace demo gift.toml must exist");
    assert!(
        demo_vault.is_file(),
        "workspace demo src/vault.gift must exist"
    );

    // 1. One-command `giftc project` on the entire multi-file workspace
    let graph_out = make_temp_dir("graphs");
    let proj_out = Command::new(giftc_bin())
        .args([
            "project",
            demo_dir.to_str().unwrap(),
            "--out",
            graph_out.to_str().unwrap(),
        ])
        .output()
        .expect("run giftc project");
    assert!(
        proj_out.status.success(),
        "giftc project failed: {}",
        String::from_utf8_lossy(&proj_out.stderr)
    );
    let mmd = std::fs::read_to_string(graph_out.join("engineering_graphs.mmd")).unwrap();
    let dot = std::fs::read_to_string(graph_out.join("engineering_graphs.dot")).unwrap();
    let json = std::fs::read_to_string(graph_out.join("engineering_graphs.json")).unwrap();
    let html = std::fs::read_to_string(graph_out.join("engineering_graphs.html")).unwrap();
    assert!(mmd.contains("flowchart") || mmd.contains("graph"));
    assert!(mmd.contains("Vault"));
    assert!(dot.contains("digraph"));
    assert!(json.contains("\"files_scanned\": 3") || json.contains("\"files_scanned\":3"));
    assert!(html.contains("<!DOCTYPE html>") && html.contains("<svg") && !html.contains("<script"));

    // 2. `giftc workspace` multi-package validation + lockfile digest
    let ws_out = Command::new(giftc_bin())
        .args(["workspace", demo_toml.to_str().unwrap()])
        .output()
        .expect("run giftc workspace");
    assert!(
        ws_out.status.success(),
        "giftc workspace failed: {}",
        String::from_utf8_lossy(&ws_out.stderr)
    );
    let ws_stdout = String::from_utf8_lossy(&ws_out.stdout);
    assert!(ws_stdout.contains("\"files_locked\":4"));
    assert!(ws_stdout.contains("\"root_digest\":"));

    // 3. `giftc fmt` formatting + `--check` idempotency
    let fmt_dir = make_temp_dir("fmt");
    let messy = fmt_dir.join("messy.gift");
    // Canonical surface syntax: intentionally messy indentation; comments must be preserved verbatim.
    std::fs::write(
        &messy,
        "// comment preserved
unit Box(
v: Int,
)

decide main() -> Int {
b.v
}
",
    )
    .unwrap();
    let fmt_run = Command::new(giftc_bin())
        .args(["fmt", messy.to_str().unwrap()])
        .output()
        .expect("run giftc fmt");
    assert!(fmt_run.status.success());
    let fmt_check = Command::new(giftc_bin())
        .args(["fmt", messy.to_str().unwrap(), "--check"])
        .output()
        .expect("run giftc fmt --check");
    assert!(
        fmt_check.status.success(),
        "fmt --check failed after fmt: {}",
        String::from_utf8_lossy(&fmt_check.stderr)
    );
    let formatted_src = std::fs::read_to_string(&messy).unwrap();
    assert!(formatted_src.contains("// comment preserved"));

    // 4. `giftc doc` deterministic Markdown + HTML generation
    let doc_out = make_temp_dir("docs");
    let doc_run = Command::new(giftc_bin())
        .args([
            "doc",
            demo_vault.to_str().unwrap(),
            "--out",
            doc_out.to_str().unwrap(),
        ])
        .output()
        .expect("run giftc doc");
    assert!(doc_run.status.success());
    let find_doc_file = |suffix: &str| -> PathBuf {
        let preferred = doc_out.join(format!("vault{suffix}"));
        if preferred.is_file() {
            return preferred;
        }
        std::fs::read_dir(&doc_out)
            .expect("read doc_out dir")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(suffix))
            })
            .unwrap_or_else(|| panic!("expected a *{suffix} file in {}", doc_out.display()))
    };
    let md_doc = std::fs::read_to_string(find_doc_file(".md")).unwrap();
    let html_doc = std::fs::read_to_string(find_doc_file(".html")).unwrap();
    assert!(md_doc.contains("Vault"));
    assert!(html_doc.contains("<!DOCTYPE html>"));

    // 5. `giftc test` multi-seed DST execution
    //
    // DST targets the unified `spec`/`design` model, so the fixture uses unified surface syntax
    // rather than the retired 30-keyword legacy surface.
    let dst_fixture = make_temp_dir("dst").join("escrow3.gift");
    std::fs::write(
        &dst_fixture,
        "unit Escrow3 {
    buyer: Int = 100,
    seller: Int = 100,
}

fn main() -> Int {
    0
}
",
    )
    .unwrap();
    let test_run = Command::new(giftc_bin())
        .args(["test", dst_fixture.to_str().unwrap(), "--seeds", "50"])
        .output()
        .expect("run giftc test");
    assert!(
        test_run.status.success(),
        "giftc test failed: {}",
        String::from_utf8_lossy(&test_run.stderr)
    );
    let test_json = String::from_utf8_lossy(&test_run.stdout);
    // Unified DST reports `{"ok":true,...,"summary":"... 0 failed"}`, so assert both fields.
    assert!(
        test_json.contains("\"ok\":true"),
        "DST report must mark ok=true: {test_json}"
    );
    assert!(
        test_json.contains("0 failed"),
        "DST report must explicitly report zero failures: {test_json}"
    );

    // 6. `giftc repro` deterministic reproducible build attestation
    let r1 = Command::new(giftc_bin())
        .args(["repro", demo_dir.to_str().unwrap(), "--epoch", "1764000000"])
        .output()
        .expect("run giftc repro 1");
    let r2 = Command::new(giftc_bin())
        .args(["repro", demo_dir.to_str().unwrap(), "--epoch", "1764000000"])
        .output()
        .expect("run giftc repro 2");
    assert!(r1.status.success() && r2.status.success());
    assert_eq!(
        r1.stdout, r2.stdout,
        "repro attestation must be bit-identical"
    );

    // 7. Live `giftc lsp` JSON-RPC 2.0 stdio session
    let mut child = Command::new(giftc_bin())
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn giftc lsp");
    {
        let stdin = child.stdin.as_mut().expect("lsp stdin");
        let msgs = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///vault.gift","text":"@bad\nfn main() -> Int { return 1; }\n"}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":null}"#,
            r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
        ];
        for m in msgs {
            write!(stdin, "Content-Length: {}\r\n\r\n{}", m.len(), m).unwrap();
        }
        stdin.flush().unwrap();
    }
    let lsp_out = child.wait_with_output().expect("wait giftc lsp");
    assert!(lsp_out.status.success());
    let lsp_stdout = String::from_utf8_lossy(&lsp_out.stdout);
    assert!(lsp_stdout.contains("hoverProvider"));
    assert!(lsp_stdout.contains(ERR_E_SYN_NO_AT_ATTR));

    let _ = std::fs::remove_dir_all(&graph_out);
    let _ = std::fs::remove_dir_all(&fmt_dir);
    let _ = std::fs::remove_dir_all(&doc_out);
}

#[test]
fn gate49_diagnostics_zone_c_cps_migration_and_wire_contracts() {
    // 8. 65-Code Diagnostic Constitution + Zero-Jargon Guarantee
    let count = gift_v1_frontend::diagnostics_constitution::validate_zero_jargon_catalog()
        .expect("catalog must be zero-jargon");
    assert_eq!(count, 65);
    assert!(
        gift_v1_frontend::diagnostics_constitution::lookup_code(ERR_E_SYN_NO_AT_ATTR).is_some()
    );
    assert!(
        gift_v1_frontend::diagnostics_constitution::lookup_code(ERR_E_COL_NONDETERMINISTIC)
            .is_some()
    );

    // 9. Zone C FFI Zero-Contamination Gate
    use gift_v1_frontend::zone_c_ffi_gate::{
        ExecutionZone, FfiParam, HostAdapterContract, TaintState, verify_host_adapter,
    };
    let bad_zone_a = HostAdapterContract {
        name: "bad_call".into(),
        caller_zone: ExecutionZone::ZoneACoreM0,
        extern_symbol: "c_rand".into(),
        params: vec![FfiParam {
            name: "x".into(),
            ty: "i64".into(),
            taint: TaintState::TaintedIngress,
        }],
        return_ty: "i64".into(),
        has_sanitizer: false,
        panic_contained: false,
        uses_raw_ptr: false,
    };
    assert!(verify_host_adapter(&bad_zone_a).is_err());

    let clean_zone_c = HostAdapterContract {
        name: "safe_bridge".into(),
        caller_zone: ExecutionZone::ZoneCFfiHost,
        extern_symbol: "crypto_hash".into(),
        params: vec![FfiParam {
            name: "len".into(),
            ty: "u64".into(),
            taint: TaintState::Clean,
        }],
        return_ty: "u64".into(),
        has_sanitizer: true,
        panic_contained: true,
        uses_raw_ptr: false,
    };
    assert!(verify_host_adapter(&clean_zone_c).is_ok());

    // 10. Zero-Downtime CPS/Schema Epoch Migration with Conservation Proof
    use gift_v1_frontend::cps_schema_migration::{
        MigrationRule, PersistedCpsFrame, migrate_cps_frame,
    };
    let frame = PersistedCpsFrame {
        frame_id: "cps-001".into(),
        epoch: 1,
        typestate: "PendingV1".into(),
        payload: BTreeMap::from([(1, 700), (2, 300)]),
        conserved_total: 1000,
    };
    let rule = MigrationRule {
        from_epoch: 1,
        to_epoch: 2,
        state_remap: BTreeMap::from([("PendingV1".into(), "PendingV2".into())]),
        field_defaults: BTreeMap::from([(3, 0)]),
        dropped_tags: BTreeSet::new(),
    };
    let migrated =
        migrate_cps_frame(&frame, &rule, &[1, 2, 3]).expect("migration must preserve conservation");
    assert_eq!(migrated.epoch, 2);
    assert_eq!(migrated.typestate, "PendingV2");
    assert_eq!(migrated.conserved_total, 1000);

    // 11. GFTSPAN1 / GFI1 / GFC1 Canonical Wire Contracts
    use gift_v1_frontend::wire_contracts::{
        GiftInterfaceTuple, SpanRecord, SpanTable, can_early_cutoff, decode_gfi1, decode_gftspan1,
    };
    let table = SpanTable {
        version: 1,
        entries: vec![SpanRecord {
            file_id: 1,
            start_byte: 0,
            end_byte: 42,
            line: 1,
            col: 1,
        }],
    };
    let encoded_spans = table.encode_gftspan1().expect("GFTSPAN1 encode");
    let decoded = decode_gftspan1(&encoded_spans).expect("GFTSPAN1 roundtrip");
    assert_eq!(decoded, table);

    let iface_a = GiftInterfaceTuple {
        module_name: "vault".into(),
        ast_hash: 111,
        sig_hash: 222,
        effect_hash: 333,
        proof_hash: 444,
    };
    let iface_b = GiftInterfaceTuple {
        ast_hash: 999,
        ..iface_a.clone()
    };
    let encoded_iface = iface_a.encode_gfi1().expect("GFI1 encode");
    assert_eq!(decode_gfi1(&encoded_iface).unwrap(), iface_a);
    assert!(can_early_cutoff(&iface_a, &iface_b));
}
