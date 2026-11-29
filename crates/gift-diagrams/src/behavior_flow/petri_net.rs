//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::helpers::{
    canonical_fallback_design, escape_dot, escape_mermaid, escape_xml, sanitize_id,
};
use super::{
    BehaviorDiagramArtifact, BehaviorModel, ParsedDesign, ParsedStateVar, ParsedTransition,
};

// ============================================================================
// Diagram 4: Petri Net Model (PNML XML + Place/Transition Graph)
// ============================================================================

pub(super) fn build_petri_net_model(
    project_name: &str,
    model: &BehaviorModel,
) -> BehaviorDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();

    let mut mmd = String::new();
    let mut dot = String::new();
    let mut pnml = String::new();

    let _ = writeln!(mmd, "flowchart LR");
    let _ = writeln!(
        dot,
        "digraph petri_net_model {{\n  rankdir=LR;\n  label=\"Petri Net Token Conservation Model - {}\";\n  labelloc=t;",
        escape_dot(project_name)
    );
    let _ = writeln!(pnml, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(
        pnml,
        "<pnml xmlns=\"http://www.pnml.org/version-2009/grammar/pnml\">"
    );
    let _ = writeln!(
        pnml,
        "  <net id=\"{}\" type=\"http://www.pnml.org/version-2009/grammar/ptnet\">",
        sanitize_id(project_name)
    );
    let _ = writeln!(
        pnml,
        "    <name><text>{} Token Conservation Petri Net</text></name>",
        escape_xml(project_name)
    );
    let _ = writeln!(pnml, "    <page id=\"page_main\">");

    let designs_to_render: Vec<ParsedDesign> = if model.designs.is_empty() {
        vec![canonical_fallback_design(project_name)]
    } else {
        model.designs.clone()
    };

    let mut arc_counter: usize = 0;

    for design in &designs_to_render {
        let d_id = sanitize_id(&design.name);
        let ready_place = format!("P_{d_id}_ready");
        let halted_place = format!("P_{d_id}_halted");

        // Control places
        nodes.push((
            ready_place.clone(),
            format!("{}::Ready (tokens=1)", design.name),
            "place".to_string(),
            "initial_marking=1".to_string(),
        ));
        nodes.push((
            halted_place.clone(),
            format!("{}::Halted (tokens=0)", design.name),
            "place".to_string(),
            "initial_marking=0".to_string(),
        ));

        let _ = writeln!(
            mmd,
            "  {ready_place}((\"{} Ready\\ntokens=1\"))",
            escape_mermaid(&design.name)
        );
        let _ = writeln!(
            mmd,
            "  {halted_place}((\"{} Halted\\ntokens=0\"))",
            escape_mermaid(&design.name)
        );
        let _ = writeln!(
            dot,
            "  {ready_place} [shape=circle, label=\"{}\\nReady\\n(1)\"];",
            escape_dot(&design.name)
        );
        let _ = writeln!(
            dot,
            "  {halted_place} [shape=doublecircle, label=\"{}\\nHalted\\n(0)\"];",
            escape_dot(&design.name)
        );
        emit_pnml_place(
            &mut pnml,
            &ready_place,
            &format!("{}::Ready", design.name),
            1,
        );
        emit_pnml_place(
            &mut pnml,
            &halted_place,
            &format!("{}::Halted", design.name),
            0,
        );

        // State places (token pools)
        let mut state_place_ids: BTreeMap<String, String> = BTreeMap::new();
        let states = if design.states.is_empty() {
            vec![
                ParsedStateVar {
                    name: "from_bal".to_string(),
                    ty: "Int".to_string(),
                    init_value: 1000,
                },
                ParsedStateVar {
                    name: "to_bal".to_string(),
                    ty: "Int".to_string(),
                    init_value: 0,
                },
            ]
        } else {
            design.states.clone()
        };

        for sv in &states {
            let p_id = sanitize_id(&format!("P_{d_id}_{}", sv.name));
            let marking: u128 = if sv.init_value < 0 {
                0
            } else {
                sv.init_value as u128
            };
            state_place_ids.insert(sv.name.clone(), p_id.clone());

            nodes.push((
                p_id.clone(),
                format!("{}::{} (tokens={marking})", design.name, sv.name),
                "place".to_string(),
                format!("initial_marking={marking}; type={}", sv.ty),
            ));
            let _ = writeln!(
                mmd,
                "  {p_id}((\"{}\\ntokens={marking}\"))",
                escape_mermaid(&sv.name)
            );
            let _ = writeln!(
                dot,
                "  {p_id} [shape=circle, label=\"{}\\n({marking})\"];",
                escape_dot(&sv.name)
            );
            emit_pnml_place(
                &mut pnml,
                &p_id,
                &format!("{}::{}", design.name, sv.name),
                marking,
            );
        }

        // Transitions
        let transitions = if design.transitions.is_empty() {
            vec![ParsedTransition {
                cmd_name: "Transfer".to_string(),
                params: "amount: Int".to_string(),
                guard: Some("amount > 0".to_string()),
                updates: vec![
                    ("from_bal".to_string(), "from_bal -? amount".to_string()),
                    ("to_bal".to_string(), "to_bal +? amount".to_string()),
                ],
                debits: vec!["from_bal".to_string()],
                credits: vec!["to_bal".to_string()],
                uses_checked_math: true,
                has_fail: false,
            }]
        } else {
            design.transitions.clone()
        };

        for tr in &transitions {
            let t_id = sanitize_id(&format!("T_{d_id}_{}", tr.cmd_name));
            let guard_note = tr.guard.as_deref().unwrap_or("true").to_string();

            nodes.push((
                t_id.clone(),
                format!("T: {}::{}", design.name, tr.cmd_name),
                "transition".to_string(),
                format!("guard={guard_note}"),
            ));
            let _ = writeln!(
                mmd,
                "  {t_id}[\"T: {} [{}]\"]",
                escape_mermaid(&tr.cmd_name),
                escape_mermaid(&guard_note)
            );
            let _ = writeln!(
                dot,
                "  {t_id} [shape=box, style=filled, fillcolor=\"#dbeafe\", label=\"T: {}\\n[{}]\"];",
                escape_dot(&tr.cmd_name),
                escape_dot(&guard_note)
            );
            emit_pnml_transition(
                &mut pnml,
                &t_id,
                &format!("{}::{} [{}]", design.name, tr.cmd_name, guard_note),
            );

            // Control token loop: Ready -> T -> Ready
            arc_counter += 1;
            add_petri_arc(
                &mut edges,
                &mut mmd,
                &mut dot,
                &mut pnml,
                arc_counter,
                &ready_place,
                &t_id,
                "1 (ctrl)",
                false,
            );
            arc_counter += 1;
            add_petri_arc(
                &mut edges,
                &mut mmd,
                &mut dot,
                &mut pnml,
                arc_counter,
                &t_id,
                &ready_place,
                "1 (ctrl)",
                false,
            );

            let mut connected_any_state = false;
            for debit in &tr.debits {
                if let Some(p_id) = state_place_ids.get(debit) {
                    arc_counter += 1;
                    add_petri_arc(
                        &mut edges,
                        &mut mmd,
                        &mut dot,
                        &mut pnml,
                        arc_counter,
                        p_id,
                        &t_id,
                        "debit(-?)",
                        false,
                    );
                    connected_any_state = true;
                }
            }
            for credit in &tr.credits {
                if let Some(p_id) = state_place_ids.get(credit) {
                    arc_counter += 1;
                    add_petri_arc(
                        &mut edges,
                        &mut mmd,
                        &mut dot,
                        &mut pnml,
                        arc_counter,
                        &t_id,
                        p_id,
                        "credit(+?)",
                        false,
                    );
                    connected_any_state = true;
                }
            }

            if !connected_any_state {
                for (var_name, _expr) in &tr.updates {
                    if let Some(p_id) = state_place_ids.get(var_name) {
                        arc_counter += 1;
                        add_petri_arc(
                            &mut edges,
                            &mut mmd,
                            &mut dot,
                            &mut pnml,
                            arc_counter,
                            p_id,
                            &t_id,
                            "read",
                            false,
                        );
                        arc_counter += 1;
                        add_petri_arc(
                            &mut edges,
                            &mut mmd,
                            &mut dot,
                            &mut pnml,
                            arc_counter,
                            &t_id,
                            p_id,
                            "write",
                            false,
                        );
                    }
                }
            }
        }

        // Fault/Halt transition
        let t_fault = format!("T_{d_id}_fault_halt");
        nodes.push((
            t_fault.clone(),
            format!("T: {}::InvariantFault", design.name),
            "transition_fault".to_string(),
            "Fires on conservation or checked-math violation".to_string(),
        ));
        let _ = writeln!(mmd, "  {t_fault}[\"T: Fault / Halt\"]");
        let _ = writeln!(
            dot,
            "  {t_fault} [shape=box, style=filled, fillcolor=\"#f8d7da\", label=\"T: Fault/Halt\"];"
        );
        emit_pnml_transition(
            &mut pnml,
            &t_fault,
            &format!("{}::InvariantFault", design.name),
        );

        arc_counter += 1;
        add_petri_arc(
            &mut edges,
            &mut mmd,
            &mut dot,
            &mut pnml,
            arc_counter,
            &ready_place,
            &t_fault,
            "violation",
            true,
        );
        arc_counter += 1;
        add_petri_arc(
            &mut edges,
            &mut mmd,
            &mut dot,
            &mut pnml,
            arc_counter,
            &t_fault,
            &halted_place,
            "halt_token",
            true,
        );
    }

    let _ = writeln!(dot, "}}");
    let _ = writeln!(pnml, "    </page>");
    let _ = writeln!(pnml, "  </net>");
    let _ = writeln!(pnml, "</pnml>");

    BehaviorDiagramArtifact {
        id: "petri_net_model".to_string(),
        title: format!("Petri Net Model (PNML) — {project_name}"),
        purpose: "Formal Place/Transition Petri Net modeling token conservation across design state pools, guarded transitions, and fail-closed halt sinks.".to_string(),
        nodes,
        edges,
        sequence_actors: Vec::new(),
        sequence_msgs: Vec::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "PNML XML".to_string(),
        extra_format_body: pnml,
    }
}

fn emit_pnml_place(out: &mut String, id: &str, name: &str, marking: u128) {
    let _ = writeln!(out, "      <place id=\"{}\">", escape_xml(id));
    let _ = writeln!(
        out,
        "        <name><text>{}</text></name>",
        escape_xml(name)
    );
    let _ = writeln!(
        out,
        "        <initialMarking><text>{marking}</text></initialMarking>"
    );
    let _ = writeln!(out, "      </place>");
}

fn emit_pnml_transition(out: &mut String, id: &str, name: &str) {
    let _ = writeln!(out, "      <transition id=\"{}\">", escape_xml(id));
    let _ = writeln!(
        out,
        "        <name><text>{}</text></name>",
        escape_xml(name)
    );
    let _ = writeln!(out, "      </transition>");
}

fn add_petri_arc(
    edges: &mut Vec<(String, String, String, bool)>,
    mmd: &mut String,
    dot: &mut String,
    pnml: &mut String,
    arc_num: usize,
    source: &str,
    target: &str,
    label: &str,
    is_fault: bool,
) {
    edges.push((
        source.to_string(),
        target.to_string(),
        label.to_string(),
        is_fault,
    ));
    if is_fault {
        let _ = writeln!(
            mmd,
            "  {source} -.->|\"{}\"| {target}",
            escape_mermaid(label)
        );
        let _ = writeln!(
            dot,
            "  {source} -> {target} [style=dashed, color=red, label=\"{}\"];",
            escape_dot(label)
        );
    } else {
        let _ = writeln!(
            mmd,
            "  {source} -->|\"{}\"| {target}",
            escape_mermaid(label)
        );
        let _ = writeln!(
            dot,
            "  {source} -> {target} [label=\"{}\"];",
            escape_dot(label)
        );
    }
    let _ = writeln!(
        pnml,
        "      <arc id=\"arc_{arc_num}\" source=\"{}\" target=\"{}\">",
        escape_xml(source),
        escape_xml(target)
    );
    let _ = writeln!(pnml, "        <inscription><text>1</text></inscription>");
    let _ = writeln!(
        pnml,
        "        <name><text>{}</text></name>",
        escape_xml(label)
    );
    let _ = writeln!(pnml, "      </arc>");
}
