//! Gate 14 Adversarial Test Suite:
//! Multi-File `.gift` Workspace Compilation, Cross-Module Dependency Graph,
//! Kahn Deterministic Topological Sort & Cycle Halting, R4 Transitive Invalidation,
//! Unified Architecture Graph Diff & Bit-Identical CLI `--compile-workspace` / `--diff-workspace`.
//!
//! Strictly uses `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`), real `rustc --edition 2024`
//! compilation checks, real `gift-author-kernel` CLI invocations, and `assert_zero_jargon_leak`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use gift_author_kernel::{
    blame::assert_zero_jargon_leak,
    rust_target::M0BoundaryVerdict,
    workspace_gift::{
        WorkspaceGiftInput, WorkspaceGraphBuildError, build_dependency_graph, compile_workspace,
        compute_transitive_invalidation, diff_workspace_graphs,
        project_workspace_architecture_graph,
    },
};
use serde_json::Value;
use sha2::{Digest, Sha256};

const BASE_TYPES_GIFT: &str = r#"
enum ClearingStage {
  Pending,
  Cleared,
  Rejected
}

record AccountQuota {
  limit_cents: Int;
  used_cents: Int;
  stage: ClearingStage;
}

export design BaseTypes(q: AccountQuota, delta: Int) {
  must NonNegativeLimit: q.limit_cents >= 0;
  must NonNegativeUsed: q.used_cents >= 0;

  transition ValidateQuota(cur: AccountQuota, req: Int) -> Bool {
    apply req > 0 && cur.used_cents + req <= cur.limit_cents;
  }
}
"#;

const BASE_TYPES_V2_GIFT: &str = r#"
enum ClearingStage {
  Pending,
  Cleared,
  Rejected
}

record AccountQuota {
  limit_cents: Int;
  used_cents: Int;
  stage: ClearingStage;
}

export design BaseTypes(q: AccountQuota, delta: Int) {
  must NonNegativeLimit: q.limit_cents >= 0;
  must NonNegativeUsed: q.used_cents >= 0;
  must MaxQuotaCap: q.limit_cents <= 10000000;

  transition ValidateQuota(cur: AccountQuota, req: Int) -> Bool {
    apply req > 0 && cur.used_cents + req <= cur.limit_cents;
  }
}
"#;

const DOMAIN_LEDGER_GIFT: &str = r#"
import "../base/types.gift" as base_types;

record LedgerEntry {
  balance_cents: Int;
  delta_cents: Int;
}

export design LedgerCore(entry: LedgerEntry) {
  use base_types.BaseTypes();

  must BalanceInvariant: entry.balance_cents >= 0;
  forbid ZeroDelta: entry.delta_cents == 0;

  transition PostEntry(cur: LedgerEntry, amount: Int) -> Result<LedgerEntry, Text> {
    when amount > 0 && cur.balance_cents >= amount;
    effect LedgerWrite;
    authority HostLedgerGrant;
    apply if amount > 0 && cur.balance_cents >= amount
      then Ok({
        balance_cents: cur.balance_cents - amount,
        delta_cents: amount
      })
      else Err("insufficient_balance");
  }
}
"#;

const APP_SETTLEMENT_GIFT: &str = r#"
import "../domain/ledger.gift" as ledger;
import "../base/types.gift" as base_types;

record SettlementBatch {
  batch_id: Text;
  total_cents: Int;
}

export design SettlementApp(batch: SettlementBatch) {
  use ledger.LedgerCore();
  use base_types.BaseTypes();

  forbid NonPositiveBatch: batch.total_cents <= 0;
  prefer FastSettlement weight 10: batch.total_cents <= 500000;

  extern capability DispatchWire(batch: SettlementBatch) -> Result<Text, Text>
    effect WireOut
    linear authority HostWireGrant;
}
"#;

const STANDALONE_AUDIT_GIFT: &str = r#"
record AuditEvent {
  event_code: Int;
  acknowledged: Bool;
}

export design StandaloneAudit(ev: AuditEvent) {
  must PositiveEventCode: ev.event_code > 0;

  transition CheckAudit(e: AuditEvent) -> Bool {
    apply e.event_code > 0 && e.acknowledged;
  }
}
"#;

fn make_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "gift_gate14_{}_{}_{}",
        label,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock")
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("create temp workspace dir");
    dir
}

fn write_workspace_files(root: &Path, files: &BTreeMap<String, String>) {
    for (rel, content) in files {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&full, content).expect("write .gift file");
    }
}

fn three_file_workspace_map() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert("app/settlement.gift".to_owned(), APP_SETTLEMENT_GIFT.to_owned());
    files.insert("domain/ledger.gift".to_owned(), DOMAIN_LEDGER_GIFT.to_owned());
    files.insert("base/types.gift".to_owned(), BASE_TYPES_GIFT.to_owned());
    files
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn compile_with_rustc_edition_2024(dir: &Path, entry_rs: &Path, crate_name: &str) {
    let out_rlib = dir.join(format!("lib{crate_name}.rlib"));
    let output = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("lib")
        .arg("--crate-name")
        .arg(crate_name)
        .arg(entry_rs)
        .arg("-o")
        .arg(&out_rlib)
        .output()
        .expect("invoke real rustc --edition 2024");
    assert!(
        output.status.success(),
        "rustc --edition 2024 failed for {}:\nstdout:\n{}\nstderr:\n{}",
        entry_rs.display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn gate14_three_file_workspace_topo_compile_and_rustc_edition_2024() {
    let input = WorkspaceGiftInput::from_memory(three_file_workspace_map())
        .expect("valid 3-file workspace");
    let report = compile_workspace(&input).expect("compile_workspace must succeed");

    assert_eq!(report.schema, "gift.workspace-rust-compile/1");
    assert_eq!(report.verdict, M0BoundaryVerdict::Complete);
    assert!(report.cycle_error.is_none());
    assert!(report.diagnostics.is_empty());

    // Kahn deterministic bottom-up topological order: base -> domain -> app.
    assert_eq!(
        report.topo_order,
        vec![
            "base/types.gift".to_owned(),
            "domain/ledger.gift".to_owned(),
            "app/settlement.gift".to_owned(),
        ]
    );

    assert_eq!(report.modules.len(), 3);
    for file in &report.topo_order {
        let m = report.modules.get(file).expect("compiled module entry");
        assert_eq!(m.verdict, M0BoundaryVerdict::Complete, "module {file} must complete");
        assert!(
            m.artifacts.iter().any(|a| a.path == "lib.rs"),
            "module {file} must emit lib.rs"
        );
    }

    let arch = report
        .architecture_graph
        .as_ref()
        .expect("unified workspace architecture graph must be present");
    assert_eq!(arch.schema, "gift.workspace-architecture-graph/1");
    assert!(arch.unified_mermaid.starts_with("flowchart TD"));
    assert!(arch.workspace_calm_summary.all_coordination_points_authorized);
    assert_eq!(arch.dependency_graph.edges.len(), 3);

    // Real `rustc --edition 2024` verification of BOTH individual modules and unified workspace crate!
    let rustc_dir = make_temp_dir("rustc_verify");
    for (file, m) in &report.modules {
        let lib_art = m
            .artifacts
            .iter()
            .find(|a| a.path == "lib.rs")
            .expect("module lib.rs");
        let mod_file = rustc_dir.join(format!("single_{}.rs", m.rust_module_ident));
        fs::write(&mod_file, &lib_art.content).expect("write single module rs");
        compile_with_rustc_edition_2024(&rustc_dir, &mod_file, &m.rust_module_ident);
        assert!(!lib_art.content.is_empty(), "empty generated rust for {file}");
    }

    // Write unified multi-module workspace artifacts (`lib.rs` + per-module `.rs`) and compile as one crate.
    let ws_crate_dir = rustc_dir.join("unified_ws");
    fs::create_dir_all(&ws_crate_dir).expect("create unified_ws dir");
    for art in &report.workspace_artifacts {
        fs::write(ws_crate_dir.join(&art.path), &art.content).expect("write workspace artifact");
    }
    compile_with_rustc_edition_2024(&ws_crate_dir, &ws_crate_dir.join("lib.rs"), "gift_ws_e2e");

    // Also verify CLI `--compile-workspace <dir>` determinism on disk.
    let disk_ws = make_temp_dir("cli_compile_ws");
    write_workspace_files(&disk_ws, &three_file_workspace_map());
    let bin = env!("CARGO_BIN_EXE_gift-author-kernel");
    let run1 = Command::new(bin)
        .arg("--compile-workspace")
        .arg(&disk_ws)
        .output()
        .expect("run --compile-workspace #1");
    let run2 = Command::new(bin)
        .arg("--compile-workspace")
        .arg(&disk_ws)
        .output()
        .expect("run --compile-workspace #2");
    assert!(
        run1.status.success(),
        "--compile-workspace #1 failed: {}",
        String::from_utf8_lossy(&run1.stderr)
    );
    assert!(run2.status.success());
    assert_eq!(
        sha256_hex(&run1.stdout),
        sha256_hex(&run2.stdout),
        "CLI --compile-workspace output must be bit-identical across runs"
    );
    let parsed: Value = serde_json::from_slice(&run1.stdout).expect("valid JSON");
    assert_eq!(parsed["verdict"]["tag"], "complete");
    assert_eq!(
        parsed["topo_order"],
        serde_json::json!(["base/types.gift", "domain/ledger.gift", "app/settlement.gift"])
    );

    let _ = fs::remove_dir_all(&rustc_dir);
    let _ = fs::remove_dir_all(&disk_ws);
}

#[test]
fn gate14_cyclic_import_honest_halt_with_chinese_path() {
    // 3-node cycle: a.gift -> b.gift -> c.gift -> a.gift
    let mut cyclic = BTreeMap::new();
    cyclic.insert(
        "a.gift".to_owned(),
        "import \"./b.gift\" as mod_b;\nexport design A {\n  must OkA: true;\n}\n".to_owned(),
    );
    cyclic.insert(
        "b.gift".to_owned(),
        "import \"./c.gift\" as mod_c;\nexport design B {\n  must OkB: true;\n}\n".to_owned(),
    );
    cyclic.insert(
        "c.gift".to_owned(),
        "import \"./a.gift\" as mod_a;\nexport design C {\n  must OkC: true;\n}\n".to_owned(),
    );

    let input = WorkspaceGiftInput::from_memory(cyclic.clone()).expect("load cyclic workspace");
    let err = build_dependency_graph(&input).expect_err("cycle must be rejected");
    let WorkspaceGraphBuildError::Cycle(cycle_err) = err else {
        panic!("expected WorkspaceGraphBuildError::Cycle");
    };
    assert_eq!(
        cycle_err.cycle_path,
        vec![
            "a.gift".to_owned(),
            "b.gift".to_owned(),
            "c.gift".to_owned(),
            "a.gift".to_owned(),
        ]
    );
    assert!(
        cycle_err.message.contains("循环依赖") && cycle_err.message.contains("a.gift -> b.gift -> c.gift -> a.gift"),
        "cycle message must contain clear Chinese cycle path, got: {}",
        cycle_err.message
    );

    // Honest halt through compile_workspace + zero-jargon firewall verification.
    let report = compile_workspace(&input).expect("compile_workspace halts honestly with report");
    assert!(matches!(report.verdict, M0BoundaryVerdict::Halted { .. }));
    assert!(report.workspace_artifacts.is_empty());
    assert!(report.cycle_error.is_some());
    assert_eq!(report.diagnostics.len(), 1);
    assert!(report.diagnostics[0].summary.contains("a.gift -> b.gift -> c.gift -> a.gift"));
    assert_zero_jargon_leak(&report.diagnostics)
        .expect("cycle halt diagnostic must pass physical zero-jargon firewall");

    // Self-import cycle check: self_loop.gift -> self_loop.gift
    let mut self_loop = BTreeMap::new();
    self_loop.insert(
        "self_loop.gift".to_owned(),
        "import \"./self_loop.gift\" as me;\nexport design SelfLoop {\n  must OkS: true;\n}\n"
            .to_owned(),
    );
    let self_input = WorkspaceGiftInput::from_memory(self_loop).expect("load self-loop workspace");
    let self_report = compile_workspace(&self_input).expect("self-loop honest halt");
    assert!(matches!(self_report.verdict, M0BoundaryVerdict::Halted { .. }));
    let self_cycle = self_report.cycle_error.expect("self cycle error");
    assert_eq!(
        self_cycle.cycle_path,
        vec!["self_loop.gift".to_owned(), "self_loop.gift".to_owned()]
    );

    // CLI `--compile-workspace` on cyclic dir must also halt honestly.
    let cyc_dir = make_temp_dir("cli_cycle_ws");
    write_workspace_files(&cyc_dir, &cyclic);
    let bin = env!("CARGO_BIN_EXE_gift-author-kernel");
    let cli_out = Command::new(bin)
        .arg("--compile-workspace")
        .arg(&cyc_dir)
        .output()
        .expect("run --compile-workspace on cyclic dir");
    assert!(cli_out.status.success());
    let parsed: Value = serde_json::from_slice(&cli_out.stdout).expect("valid JSON");
    assert_eq!(parsed["verdict"]["tag"], "halted");
    assert!(
        parsed["cycle_error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("a.gift -> b.gift -> c.gift -> a.gift")
    );
    let _ = fs::remove_dir_all(&cyc_dir);
}

#[test]
fn gate14_r4_transitive_invalidation_excludes_unrelated_modules() {
    let mut files = three_file_workspace_map();
    files.insert(
        "ops/standalone_audit.gift".to_owned(),
        STANDALONE_AUDIT_GIFT.to_owned(),
    );
    let input = WorkspaceGiftInput::from_memory(files).expect("load 4-file workspace");
    let dep_graph = build_dependency_graph(&input).expect("acyclic dependency graph");

    // 1. Modify bottom module `base/types.gift` -> invalidates ledger & settlement, skips standalone_audit.
    let changed_base = BTreeSet::from(["base/types.gift".to_owned()]);
    let plan_base = compute_transitive_invalidation(&dep_graph, &changed_base);
    assert_eq!(
        plan_base.direct_changed,
        BTreeSet::from(["base/types.gift".to_owned()])
    );
    assert_eq!(
        plan_base.downstream_affected,
        BTreeSet::from([
            "domain/ledger.gift".to_owned(),
            "app/settlement.gift".to_owned(),
        ])
    );
    assert_eq!(
        plan_base.unaffected_files,
        BTreeSet::from(["ops/standalone_audit.gift".to_owned()])
    );
    assert_eq!(
        plan_base.recompile_order,
        vec![
            "base/types.gift".to_owned(),
            "domain/ledger.gift".to_owned(),
            "app/settlement.gift".to_owned(),
        ]
    );
    assert!(plan_base.avoided_full_rebuild);
    assert_eq!(
        plan_base
            .invalidation_paths
            .get("domain/ledger.gift")
            .cloned(),
        Some(vec![
            "base/types.gift".to_owned(),
            "domain/ledger.gift".to_owned(),
        ])
    );

    // 2. Modify middle module `domain/ledger.gift` -> invalidates only ledger & settlement;
    //    both upstream `base/types.gift` and unrelated `ops/standalone_audit.gift` stay unaffected.
    let changed_ledger = BTreeSet::from(["domain/ledger.gift".to_owned()]);
    let plan_ledger = compute_transitive_invalidation(&dep_graph, &changed_ledger);
    assert_eq!(
        plan_ledger.downstream_affected,
        BTreeSet::from(["app/settlement.gift".to_owned()])
    );
    assert_eq!(
        plan_ledger.unaffected_files,
        BTreeSet::from([
            "base/types.gift".to_owned(),
            "ops/standalone_audit.gift".to_owned(),
        ])
    );
    assert_eq!(
        plan_ledger.recompile_order,
        vec![
            "domain/ledger.gift".to_owned(),
            "app/settlement.gift".to_owned(),
        ]
    );
    assert!(plan_ledger.avoided_full_rebuild);

    // 3. Modify unrelated leaf `ops/standalone_audit.gift` -> zero downstream propagation.
    let changed_audit = BTreeSet::from(["ops/standalone_audit.gift".to_owned()]);
    let plan_audit = compute_transitive_invalidation(&dep_graph, &changed_audit);
    assert!(plan_audit.downstream_affected.is_empty());
    assert_eq!(plan_audit.unaffected_files.len(), 3);
    assert_eq!(
        plan_audit.recompile_order,
        vec!["ops/standalone_audit.gift".to_owned()]
    );
}

#[test]
fn gate14_cli_diff_workspace_bit_identical_sha256() {
    let mut old_files = three_file_workspace_map();
    old_files.insert(
        "ops/standalone_audit.gift".to_owned(),
        STANDALONE_AUDIT_GIFT.to_owned(),
    );

    let mut new_files = old_files.clone();
    new_files.insert("base/types.gift".to_owned(), BASE_TYPES_V2_GIFT.to_owned());

    // Library-level diff check
    let old_graph = project_workspace_architecture_graph(
        &WorkspaceGiftInput::from_memory(old_files.clone()).unwrap(),
    )
    .expect("project old workspace");
    let new_graph = project_workspace_architecture_graph(
        &WorkspaceGiftInput::from_memory(new_files.clone()).unwrap(),
    )
    .expect("project new workspace");
    let lib_diff = diff_workspace_graphs(&old_graph, &new_graph);
    assert!(!lib_diff.is_empty);
    assert_eq!(lib_diff.modified_files, vec!["base/types.gift".to_owned()]);
    assert!(lib_diff.per_module_diffs.contains_key("base/types.gift"));
    assert_eq!(
        lib_diff.transitive_invalidation.unaffected_files,
        BTreeSet::from(["ops/standalone_audit.gift".to_owned()])
    );

    // CLI `--diff-workspace <old_dir> <new_dir>` run twice -> bit-identical SHA-256
    let root = make_temp_dir("cli_diff_ws");
    let old_dir = root.join("old");
    let new_dir = root.join("new");
    write_workspace_files(&old_dir, &old_files);
    write_workspace_files(&new_dir, &new_files);

    let bin = env!("CARGO_BIN_EXE_gift-author-kernel");
    let run1 = Command::new(bin)
        .arg("--diff-workspace")
        .arg(&old_dir)
        .arg(&new_dir)
        .output()
        .expect("run --diff-workspace #1");
    let run2 = Command::new(bin)
        .arg("--diff-workspace")
        .arg(&old_dir)
        .arg(&new_dir)
        .output()
        .expect("run --diff-workspace #2");

    assert!(
        run1.status.success(),
        "--diff-workspace #1 failed: {}",
        String::from_utf8_lossy(&run1.stderr)
    );
    assert!(
        run2.status.success(),
        "--diff-workspace #2 failed: {}",
        String::from_utf8_lossy(&run2.stderr)
    );

    let sha1 = sha256_hex(&run1.stdout);
    let sha2 = sha256_hex(&run2.stdout);
    assert_eq!(
        sha1, sha2,
        "CLI --diff-workspace SHA-256 MUST be bit-identical across runs"
    );
    assert_eq!(run1.stdout, run2.stdout);

    let parsed: Value = serde_json::from_slice(&run1.stdout).expect("parse diff JSON");
    assert_eq!(parsed["schema"], "gift.workspace-architecture-graph-diff/1");
    assert_eq!(parsed["is_empty"], false);
    assert_eq!(parsed["modified_files"], serde_json::json!(["base/types.gift"]));
    assert_eq!(
        parsed["transitive_invalidation"]["downstream_affected"],
        serde_json::json!(["app/settlement.gift", "domain/ledger.gift"])
    );
    assert_eq!(
        parsed["transitive_invalidation"]["unaffected_files"],
        serde_json::json!(["ops/standalone_audit.gift"])
    );
    assert_eq!(
        parsed["transitive_invalidation"]["recompile_order"],
        serde_json::json!([
            "base/types.gift",
            "domain/ledger.gift",
            "app/settlement.gift"
        ])
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn gate14_determinism_and_a1_hygiene_audit() {
    let ws_src = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/workspace_gift.rs"
    ))
    .expect("read workspace_gift.rs");
    assert!(
        !ws_src.contains("std::collections::HashMap")
            && !ws_src.contains("std::collections::HashSet")
            && !ws_src.contains("HashMap<")
            && !ws_src.contains("HashSet<"),
        "workspace_gift.rs must use strictly BTreeMap/BTreeSet (zero HashMap/HashSet)"
    );
    assert!(
        !ws_src.contains("f32") && !ws_src.contains("f64"),
        "workspace_gift.rs must obey Axiom A1 (zero floating-point types)"
    );
}
