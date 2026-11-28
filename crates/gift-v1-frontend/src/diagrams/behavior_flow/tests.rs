//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use super::helpers::{escape_dot, escape_mermaid, escape_xml, sanitize_id};

fn sample_gift_project() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "src/ledger.gift".to_string(),
        r#"
module app.ledger;

effect AuditDb {
    fn append_entry(msg: Int) -> Int;
}

design Ledger {
    state from_bal: Int = 1000;
    state to_bal: Int = 0;

    on Transfer(amount: Int) when amount > 0 && from_bal >= amount {
        from_bal = from_bal -? amount;
        to_bal = to_bal +? amount;
    }

    on Freeze(code: Int) when code > 0 {
        fail code;
    }

    spec must from_bal >= 0;
    spec conserves from_bal + to_bal;
}

handle AuditDb {
    fn append_entry(msg: Int) -> Int {
        return msg;
    }
}

pub fn main(amount: Int) -> Int with AuditDb {
    if amount > 0 {
        while amount > 10 {
            let next = amount -? 1;
        }
    } else {
        fail 1;
    }
    match amount {
        0 => return 0,
        _ => return amount,
    }
}
"#
        .to_string(),
    );
    files
}

#[test]
fn returns_all_five_diagrams_for_rich_gift_project() {
    let files = sample_gift_project();
    let artifacts = generate_behavior_diagrams("treasury_core", &files);
    assert_eq!(artifacts.len(), 5);

    let ids: Vec<&str> = artifacts.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "uml_state_machine",
            "sequence_diagram",
            "control_flow_graph",
            "petri_net_model",
            "saga_outcome_recovery",
        ]
    );

    for art in &artifacts {
        assert!(!art.title.is_empty());
        assert!(!art.purpose.is_empty());
        assert!(!art.nodes.is_empty());
        assert!(!art.edges.is_empty());
        assert!(!art.mermaid.is_empty());
        assert!(art.dot.contains("digraph "));
        assert!(!art.extra_format_name.is_empty());
        assert!(!art.extra_format_body.is_empty());
    }
}

#[test]
fn uml_state_machine_extracts_states_guards_invariants_and_halt() {
    let files = sample_gift_project();
    let artifacts = generate_behavior_diagrams("treasury_core", &files);
    let uml = &artifacts[0];

    assert_eq!(uml.id, "uml_state_machine");
    assert!(uml.mermaid.starts_with("stateDiagram-v2"));
    assert_eq!(uml.extra_format_name, "PlantUML");
    assert!(uml.extra_format_body.contains("@startuml"));
    assert!(uml.extra_format_body.contains("@enduml"));
    assert!(uml.mermaid.contains("from_bal: Int = 1000"));
    assert!(uml.mermaid.contains("conserves from_bal + to_bal"));
    assert!(uml.mermaid.contains("on Transfer"));
    assert!(uml.nodes.iter().any(|(_, _, cat, _)| cat == "halt"));
    assert!(uml.nodes.iter().any(|(_, _, cat, _)| cat == "error"));
    assert!(uml.edges.iter().any(|(_, _, _, is_err)| *is_err));
}

#[test]
fn sequence_diagram_contains_canonical_actors_and_messages() {
    let files = sample_gift_project();
    let artifacts = generate_behavior_diagrams("treasury_core", &files);
    let seq = &artifacts[1];

    assert_eq!(seq.id, "sequence_diagram");
    assert_eq!(seq.sequence_actors.len(), 5);
    assert_eq!(seq.sequence_actors[0], "Client");
    assert!(seq.sequence_actors[1].contains("main"));
    assert!(seq.sequence_actors[2].contains("Ledger"));
    assert!(seq.sequence_actors[3].contains("AuditDb"));
    assert_eq!(seq.sequence_actors[4], "CompensationCoordinator");

    assert!(seq.sequence_msgs.len() >= 8);
    assert!(seq.sequence_msgs.iter().any(|(_, _, _, ret)| !*ret));
    assert!(seq.sequence_msgs.iter().any(|(_, _, _, ret)| *ret));
    assert!(seq.mermaid.starts_with("sequenceDiagram"));
    assert!(seq.mermaid.contains("alt Effect succeeds"));
    assert_eq!(seq.extra_format_name, "PlantUML");
    assert!(seq.extra_format_body.contains("actor Client"));
}

#[test]
fn control_flow_graph_models_branches_matches_loops_and_exits() {
    let files = sample_gift_project();
    let artifacts = generate_behavior_diagrams("treasury_core", &files);
    let cfg = &artifacts[2];

    assert_eq!(cfg.id, "control_flow_graph");
    assert!(cfg.mermaid.starts_with("flowchart TD"));
    assert!(cfg.nodes.iter().any(|(_, _, cat, _)| cat == "entry"));
    assert!(cfg.nodes.iter().any(|(_, _, cat, _)| cat == "branch"));
    assert!(cfg.nodes.iter().any(|(_, _, cat, _)| cat == "decision"));
    assert!(cfg.nodes.iter().any(|(_, _, cat, _)| cat == "loop_header"));
    assert!(cfg.nodes.iter().any(|(_, _, cat, _)| cat == "exit"));
    assert!(cfg.nodes.iter().any(|(_, _, cat, _)| cat == "error_exit"));
    assert!(
        cfg.edges
            .iter()
            .any(|(_, _, lbl, dashed)| lbl == "back-edge" && *dashed)
    );
    assert!(cfg.extra_format_body.contains("switch (match amount)"));
}

#[test]
fn petri_net_pnml_preserves_initial_markings_and_conservation_arcs() {
    let files = sample_gift_project();
    let artifacts = generate_behavior_diagrams("treasury_core", &files);
    let pn = &artifacts[3];

    assert_eq!(pn.id, "petri_net_model");
    assert_eq!(pn.extra_format_name, "PNML XML");
    assert!(
        pn.extra_format_body
            .contains("xmlns=\"http://www.pnml.org/version-2009/grammar/pnml\"")
    );
    assert!(
        pn.extra_format_body
            .contains("<initialMarking><text>1000</text></initialMarking>")
    );
    assert!(
        pn.extra_format_body
            .contains("<place id=\"P_Ledger_from_bal\">")
    );
    assert!(
        pn.extra_format_body
            .contains("<place id=\"P_Ledger_to_bal\">")
    );
    assert!(
        pn.extra_format_body
            .contains("<transition id=\"T_Ledger_Transfer\">")
    );
    assert!(pn.extra_format_body.contains("<arc id=\"arc_1\""));
    assert!(pn.edges.iter().any(|(_, _, lbl, _)| lbl == "debit(-?)"));
    assert!(pn.edges.iter().any(|(_, _, lbl, _)| lbl == "credit(+?)"));
}

#[test]
fn saga_outcome_recovery_covers_all_four_outcomes_and_idempotent_compensation() {
    let files = sample_gift_project();
    let artifacts = generate_behavior_diagrams("treasury_core", &files);
    let saga = &artifacts[4];

    assert_eq!(saga.id, "saga_outcome_recovery");
    assert!(saga.nodes.iter().any(|(id, _, _, _)| id == "outcome_ok"));
    assert!(saga.nodes.iter().any(|(id, _, _, _)| id == "outcome_fail"));
    assert!(
        saga.nodes
            .iter()
            .any(|(id, _, _, _)| id == "outcome_cancel")
    );
    assert!(saga.nodes.iter().any(|(id, _, _, _)| id == "outcome_halt"));
    assert!(
        saga.nodes
            .iter()
            .any(|(id, _, _, _)| id == "idempotency_ledger")
    );
    assert!(
        saga.nodes
            .iter()
            .any(|(_, _, cat, _)| cat == "compensation")
    );
    assert!(
        saga.edges
            .iter()
            .any(|(f, t, _, _)| f == "idempotency_ledger" && t == "idempotency_ledger")
    );
    assert!(saga.extra_format_body.contains("case (Halt)"));
}

#[test]
fn handles_empty_project_gracefully_with_canonical_fallbacks() {
    let empty: BTreeMap<String, String> = BTreeMap::new();
    let artifacts = generate_behavior_diagrams("empty_demo", &empty);
    assert_eq!(artifacts.len(), 5);
    for art in &artifacts {
        assert!(!art.nodes.is_empty());
        assert!(!art.edges.is_empty());
        assert!(!art.mermaid.is_empty());
        assert!(!art.dot.is_empty());
        assert!(!art.extra_format_body.is_empty());
    }
    assert!(artifacts[3].extra_format_body.contains("<pnml "));
}

#[test]
fn strict_determinism_across_repeated_invocations() {
    let files = sample_gift_project();
    let first = generate_behavior_diagrams("det_check", &files);
    let second = generate_behavior_diagrams("det_check", &files);
    assert_eq!(first, second);
}

#[test]
fn escaping_handles_special_xml_dot_and_mermaid_chars() {
    assert_eq!(
        escape_xml("a < b & c > \"d\""),
        "a &lt; b &amp; c &gt; &quot;d&quot;"
    );
    assert_eq!(escape_dot("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    assert_eq!(escape_mermaid("x < y && \"z\""), "x &lt; y && 'z'");
    assert_eq!(sanitize_id("123-abc.def"), "n_123_abc_def");
}
