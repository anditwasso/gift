// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
// Adversarial tests for the diagnostic code implemented/declared/registered three-way binding gate (D1-D5) and scanner boundaries.
#![cfg(test)]

use gift_v1_frontend::diagnostic_catalog_ssot::{ERR_E_M6_WASM_BUDGET, ERR_E_SYN_BLOCK_BRACE_ONLY};

const ERR_E_SYN_FABRICATED: &str = "E-SYN-FABRICATED";
const ERR_E_SYN_REAL: &str = "E-SYN-REAL";
const ERR_E_W2_HEAP_ALLOC: &str = "E-W2-HEAP-ALLOC";

use super::*;

#[test]
fn scanner_rejects_adr_identifier_false_positive() {
    // Real false-positive regression: `id: ADR-LINEAGE-MASTER-001-065` was once misparsed by a naive regex as `E-MASTER-001-065`.
    let found = scan_diagnostic_codes("id: ADR-LINEAGE-MASTER-001-065\n- [x](./ADR-001.md)");
    assert!(
        found.is_empty(),
        "ADR identifier must not be parsed as a diagnostic code: {found:?}"
    );
}

#[test]
fn scanner_accepts_canonical_diagnostic_shapes() {
    let text = format!(
        "`{ERR_E_SYN_BLOCK_BRACE_ONLY}` and {ERR_E_M6_WASM_BUDGET}, plus {ERR_E_W2_HEAP_ALLOC}."
    );
    let found = scan_diagnostic_codes(&text);
    let expected: BTreeSet<String> = [
        ERR_E_SYN_BLOCK_BRACE_ONLY,
        ERR_E_M6_WASM_BUDGET,
        ERR_E_W2_HEAP_ALLOC,
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(found, expected);
}

#[test]
fn scanner_rejects_degenerate_tokens() {
    for text in ["E-SYN", "E-01", "E--SYN", "E-SYN-", "xE-SYN-A"] {
        let found = scan_diagnostic_codes(text);
        assert!(
            found.is_empty(),
            "`{text}` must not be recognized as a diagnostic code: {found:?}"
        );
    }
}

#[test]
fn implemented_scan_counts_quoted_literals_only() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let implemented =
        collect_implemented_diagnostic_codes(repo_root).expect("failed to scan crates/");
    assert!(
        implemented.contains(ERR_E_SYN_BLOCK_BRACE_ONLY),
        "`{ERR_E_SYN_BLOCK_BRACE_ONLY}` is a landed diagnostic and must be detected as implemented"
    );
    assert!(
        implemented.len() >= 300,
        "only {} implemented diagnostic codes detected, below historical baseline 300; scanner may have regressed",
        implemented.len()
    );

    // Standalone fixture check: only double-quoted string literals count as implemented; backticked/bare codes in comments are excluded.
    let dir = std::env::temp_dir().join(format!(
        "gift_diag_scan_only_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("crates/demo/src")).unwrap();
    let fixture_quoted = concat!("E-SYN-", "FIXTURE-QUOTED");
    let fixture_comment = concat!("E-SYN-", "FIXTURE-COMMENT");
    fs::write(
        dir.join("crates/demo/src/lib.rs"),
        format!(
            "/// Doc comment only mentions `{fixture_comment}`, not an implementation witness.\n\
             // Line comment mentions {fixture_comment}\n\
             pub fn emit() -> &'static str {{ \"{fixture_quoted}\" }}\n"
        ),
    )
    .unwrap();
    let scanned =
        collect_implemented_diagnostic_codes(&dir).expect("failed to scan fixture crates/");
    assert!(
        scanned.contains(fixture_quoted),
        "double-quoted literal `{fixture_quoted}` must be detected as implemented: {scanned:?}"
    );
    assert!(
        !scanned.contains(fixture_comment),
        "commented code `{fixture_comment}` must not be detected as implemented: {scanned:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn real_repo_diagnostic_bindings_are_consistent() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    assert!(
        repo_root.join(DIAGNOSTICS_REL).is_file(),
        "`{DIAGNOSTICS_REL}` is a managed reference artifact and must exist (also enforced by verify_spec_ref_artifacts)"
    );
    let errors = verify_diagnostic_bindings(repo_root);
    assert!(
        errors.is_empty(),
        "real repository diagnostic three-way bindings must be consistent: {errors:#?}"
    );
}

fn write_ledger(dir: &Path, entries: &[(&str, &str, &str)]) {
    let value = serde_json::json!({
        "schema": "gift.diagnostics/1",
        "version": "0.1.0",
        "total": entries.len(),
        "codes": entries
            .iter()
            .map(|(code, owner, declared_in)| serde_json::json!({
                "code": code,
                "status": "pending",
                "owner_spec": owner,
                "declared_in": [declared_in],
                "reason": "test fixture: planned",
            }))
            .collect::<Vec<_>>(),
    });
    fs::write(
        dir.join(DIAGNOSTICS_REL),
        serde_json::to_string_pretty(&value).expect("failed to serialize fixture ledger") + "\n",
    )
    .expect("failed to write fixture ledger");
}

#[test]
fn diagnostic_bindings_gate_detects_fabricated_code() {
    // End-to-end negative test: declare a code in Layer 1 docs that is neither implemented nor registered; D3 must fire.
    let dir = std::env::temp_dir().join(format!(
        "gift_diag_gate_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("docs/spec/ref")).unwrap();
    fs::create_dir_all(dir.join("crates/demo/src")).unwrap();
    fs::write(
        dir.join("docs/spec/M1_TEST.md"),
        format!("---\nid: SPEC-M1\nstatus: frozen\ncell: c\ndiscipline: d\naxis: a\nowns_goals: []\ncovers_goals: []\n---\n# T\n\nThis spec references `{ERR_E_SYN_REAL}` and `{ERR_E_SYN_FABRICATED}`.\n\n## 1\n"),
    )
    .unwrap();
    fs::write(
        dir.join("crates/demo/src/lib.rs"),
        format!("pub fn f() -> &'static str {{ \"{ERR_E_SYN_REAL}\" }}\n"),
    )
    .unwrap();
    write_ledger(&dir, &[]);

    let errors = verify_diagnostic_bindings(&dir);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("[D3]") && e.contains(ERR_E_SYN_FABRICATED)),
        "fabricated diagnostic code must be flagged by D3: {errors:#?}"
    );
    assert!(
        !errors.iter().any(|e| e.contains(ERR_E_SYN_REAL)),
        "implemented diagnostic code must not be falsely flagged: {errors:#?}"
    );

    // Once registered in the ledger, D3 clears; once implemented in source, D2 must immediately flag stale pending status.
    write_ledger(
        &dir,
        &[(ERR_E_SYN_FABRICATED, "SPEC-M1", "docs/spec/M1_TEST.md")],
    );
    let after_ledger = verify_diagnostic_bindings(&dir);
    assert!(
        !after_ledger.iter().any(|e| e.starts_with("[D3]")),
        "D3 must clear after registration in ledger: {after_ledger:#?}"
    );

    fs::write(
        dir.join("crates/demo/src/lib.rs"),
        format!("pub fn f() -> &'static str {{ \"{ERR_E_SYN_REAL}\" }}\npub fn g() -> &'static str {{ \"{ERR_E_SYN_FABRICATED}\" }}\n"),
    )
    .unwrap();
    let after_impl = verify_diagnostic_bindings(&dir);
    assert!(
        after_impl
            .iter()
            .any(|e| e.starts_with("[D2]") && e.contains(ERR_E_SYN_FABRICATED)),
        "stale pending ledger entry must be flagged by D2 after implementation: {after_impl:#?}"
    );

    let _ = fs::remove_dir_all(&dir);
}
