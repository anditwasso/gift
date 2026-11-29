//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

use super::*;

fn sample_flagship_files() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "src/ledger.gift".to_string(),
        r#"
module app.ledger;

type TxKind = Deposit | Withdraw | Transfer;
type Account = {
    owner_id: U64,
    balance: Int,
    kind: TxKind,
    legacy_iban_tombstone: String
};

spec conserves total_vault_supply(a: Int, b: Int, amt: Int);
requires amt > 0;

fn parse_ingress_request(raw_input: String) -> Int {
    let parsed = raw_input;
    return 100;
}

fn sanitize_amount(tainted_amt: Int) -> Int {
    let clean = tainted_amt +? 0;
    return clean;
}

fn read_secret_key(secret_token: String) -> Int {
    let k = secret_token;
    return 42;
}

fn apply_transfer(acc: Account, amt: Int) -> Account {
    let cur = acc.balance;
    let next_bal = cur +? amt;
    let updated = Account { owner_id: acc.owner_id, balance: next_bal, kind: acc.kind, legacy_iban_tombstone: acc.legacy_iban_tombstone };
    return updated;
}

fn public_audit_log(x: Int) -> Int {
    let s = sanitize_amount(x);
    let leak_check = read_secret_key("k");
    return s +? leak_check;
}

design VaultEngine {
    state balance: Int = 1000;
    on Deposit(amt: Int, kind: TxKind) when amt > 0 {
        balance = balance +? amt;
    }
    spec conserves balance;
}
"#
        .to_string(),
    );
    files
}

#[test]
fn generates_all_five_diagrams_in_canonical_order() {
    let files = sample_flagship_files();
    let artifacts = generate_data_security_diagrams("VaultPlatform", &files);

    assert_eq!(artifacts.len(), 5);
    let ids: Vec<&str> = artifacts.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "erd_schema_epoch",
            "ifc_tini_stride",
            "mvs2a_borrow_lifetime",
            "wall2_gfc1_proof_dag",
            "stack_redline_fuel_heatmap",
        ]
    );

    for art in &artifacts {
        assert!(!art.title.is_empty(), "title missing for {}", art.id);
        assert!(!art.purpose.is_empty(), "purpose missing for {}", art.id);
        assert!(!art.nodes.is_empty(), "nodes missing for {}", art.id);
        assert!(!art.edges.is_empty(), "edges missing for {}", art.id);
        assert!(!art.mermaid.is_empty(), "mermaid missing for {}", art.id);
        assert!(!art.dot.is_empty(), "dot missing for {}", art.id);
        assert!(!art.extra_format_name.is_empty());
        assert!(!art.extra_format_body.is_empty());
    }
}

#[test]
fn deterministic_bit_exact_across_runs() {
    let files_a = sample_flagship_files();
    let mut files_b = BTreeMap::new();
    for (k, v) in files_a.iter().rev() {
        files_b.insert(k.clone(), v.clone());
    }

    let run1 = generate_data_security_diagrams("DeterminismCheck", &files_a);
    let run2 = generate_data_security_diagrams("DeterminismCheck", &files_b);
    assert_eq!(run1, run2);
}

#[test]
fn diagram1_erd_extracts_entities_epochs_and_tombstones() {
    let files = sample_flagship_files();
    let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
    let erd = &artifacts[0];

    assert_eq!(erd.id, "erd_schema_epoch");
    assert!(erd.mermaid.starts_with("erDiagram\n"));
    assert!(erd.mermaid.contains("ent_Account_v1"));
    assert!(erd.mermaid.contains("ent_Account_v2"));
    assert!(erd.mermaid.contains("tomb_Account"));
    assert!(erd.mermaid.contains("enum_TxKind"));
    assert!(erd.mermaid.contains("design_VaultEngine_v1"));
    assert!(erd.mermaid.contains("design_VaultEngine_v2"));
    assert!(erd.dot.contains("digraph erd_schema_epoch_VaultPlatform"));
    assert_eq!(erd.extra_format_name, "dbml");
    assert!(erd.extra_format_body.contains("Table Account_v1"));
    assert!(erd.extra_format_body.contains("Table Account_v2"));
    assert!(
        erd.extra_format_body
            .contains("legacy_iban_tombstone tombstone")
    );
}

#[test]
fn diagram2_ifc_models_lattice_taint_sanitizer_and_stride() {
    let files = sample_flagship_files();
    let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
    let ifc = &artifacts[1];

    assert_eq!(ifc.id, "ifc_tini_stride");
    assert!(ifc.mermaid.contains("High / Secret Lattice"));
    assert!(ifc.mermaid.contains("Ingress Taint Boundary"));
    assert!(ifc.mermaid.contains("Sanitizer & Declassify Gate"));
    assert!(ifc.mermaid.contains("Low / Public Clean Boundary"));
    assert!(
        ifc.nodes
            .iter()
            .any(|(_, l, g, _)| g == "high_secret" && l.contains("read_secret_key"))
    );
    assert!(
        ifc.nodes
            .iter()
            .any(|(_, l, g, _)| g == "ingress_taint" && l.contains("parse_ingress_request"))
    );
    assert!(
        ifc.nodes
            .iter()
            .any(|(_, l, g, _)| g == "sanitizer" && l.contains("sanitize_amount"))
    );
    assert_eq!(ifc.extra_format_name, "stride_matrix_md");
    assert!(ifc.extra_format_body.contains("STRIDE Threat Surface"));
}

#[test]
fn diagram3_mvs2a_tracks_owner_borrow_move_and_release() {
    let files = sample_flagship_files();
    let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
    let mvs = &artifacts[2];

    assert_eq!(mvs.id, "mvs2a_borrow_lifetime");
    assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "owner"));
    assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "borrow"));
    assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "move"));
    assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "release"));
    assert!(mvs.edges.iter().any(|(_, _, lbl, _)| lbl == "borrow"));
    assert!(mvs.edges.iter().any(|(_, _, lbl, _)| lbl == "move"));
    assert!(mvs.edges.iter().any(|(_, _, lbl, _)| lbl == "release"));
    assert_eq!(mvs.extra_format_name, "mvs2a_trace");
    assert!(mvs.extra_format_body.contains("fn_apply_transfer"));
}

#[test]
fn diagram4_wall2_gfc1_links_axioms_rules_and_invariants() {
    let files = sample_flagship_files();
    let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
    let gfc1 = &artifacts[3];

    assert_eq!(gfc1.id, "wall2_gfc1_proof_dag");
    assert!(gfc1.nodes.iter().any(|(_, _, g, _)| g == "axiom"));
    assert!(gfc1.nodes.iter().any(|(_, _, g, _)| g == "checked_rule"));
    assert!(gfc1.nodes.iter().any(|(_, _, g, _)| g == "invariant"));
    assert!(
        gfc1.nodes
            .iter()
            .any(|(id, _, _, _)| id == "gfc1_certificate_root")
    );
    assert!(
        gfc1.edges
            .iter()
            .any(|(_, _, lbl, _)| lbl == "entails_precondition")
    );
    assert!(
        gfc1.edges
            .iter()
            .any(|(_, _, lbl, crit)| lbl == "discharges_invariant" && *crit)
    );
    assert_eq!(gfc1.extra_format_name, "gfc1_certificate");
    assert!(gfc1.extra_format_body.contains("GFC1_PROOF_DAG_V1"));
    assert!(gfc1.extra_format_body.contains("STATUS=VERIFIED_ACYCLIC"));
}

#[test]
fn diagram5_stack_redline_and_fuel_heatmap_metrics_and_breach_detection() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/heavy.gift".to_string(),
        r#"
fn leaf(x: Int) -> Int {
    return x +? 1;
}

fn heavy_stack(x: Int) -> Int {
    let buf_a = 16384;
    let y = leaf(x);
    return y +? buf_a;
}

fn recursive_fn(n: Int) -> Int {
    return recursive_fn(n -? 1);
}
"#
        .to_string(),
    );

    let artifacts = generate_data_security_diagrams("HeavyProj", &files);
    let hm = &artifacts[4];

    assert_eq!(hm.id, "stack_redline_fuel_heatmap");
    assert_eq!(hm.redline_val, default_target_stack_budget());
    assert!(hm.redline_label.contains("Target-Derived Stack Bound"));

    let custom = generate_data_security_diagrams_with_stack_budget("HeavyProj", &files, 65_536);
    assert_eq!(custom[4].redline_val, 65_536);
    assert_eq!(hm.heatmap_bars.len(), 3);
    assert!(hm.mermaid.starts_with("xychart-beta\n"));
    assert!(hm.mermaid.contains("16384"));
    assert_eq!(hm.extra_format_name, "flame_metrics_csv");
    assert!(hm.extra_format_body.contains("REDLINE_EXCEEDED"));
    assert!(
        hm.edges
            .iter()
            .any(|(_, _, lbl, crit)| *crit && lbl.contains("EXCEEDS"))
    );
}

#[test]
fn empty_project_produces_valid_baseline_diagrams_without_panic() {
    let empty: BTreeMap<String, String> = BTreeMap::new();
    let artifacts = generate_data_security_diagrams("", &empty);

    assert_eq!(artifacts.len(), 5);
    for art in &artifacts {
        assert!(!art.nodes.is_empty());
        assert!(!art.edges.is_empty());
        assert!(!art.mermaid.is_empty());
        assert!(!art.dot.is_empty());
    }
    assert_eq!(artifacts[4].redline_val, default_target_stack_budget());
    assert_eq!(artifacts[4].heatmap_bars.len(), 1);
}

#[test]
fn special_characters_are_sanitized_in_ids_and_labels() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/a.gift".to_string(),
        "fn end(x: Int) -> Int { return x; }\n".to_string(),
    );
    let artifacts = generate_data_security_diagrams("Proj \"Alpha\" / v1", &files);

    for art in &artifacts {
        assert!(!art.dot.contains("Proj \"Alpha\""));
    }
    assert_eq!(sanitize_id("end"), "end_node");
    assert_eq!(sanitize_id("123abc"), "n_123abc");
}
