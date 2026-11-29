//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::fmt::Write as _;

use super::helpers::{
    canonical_fallback_design, escape_dot, escape_mermaid, escape_puml, sanitize_id,
};
use super::{BehaviorDiagramArtifact, BehaviorModel, ParsedDesign, ParsedTransition};

// ============================================================================
// Diagram 1: UML State Machine Diagram
// ============================================================================

pub(super) fn build_uml_state_machine(
    project_name: &str,
    model: &BehaviorModel,
) -> BehaviorDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();

    let mut mmd = String::new();
    let mut dot = String::new();
    let mut puml = String::new();

    let _ = writeln!(mmd, "stateDiagram-v2");
    let _ = writeln!(
        dot,
        "digraph uml_state_machine {{\n  rankdir=TB;\n  label=\"UML State Machine - {}\";\n  labelloc=t;",
        escape_dot(project_name)
    );
    let _ = writeln!(
        puml,
        "@startuml\ntitle UML State Machine - {}",
        escape_puml(project_name)
    );

    let designs_to_render: Vec<ParsedDesign> = if model.designs.is_empty() {
        vec![canonical_fallback_design(project_name)]
    } else {
        model.designs.clone()
    };

    for design in &designs_to_render {
        let d_id = sanitize_id(&design.name);
        let init_id = format!("{d_id}_init");
        let ready_id = format!("{d_id}_ready");
        let check_id = format!("{d_id}_invariant_check");
        let fail_id = format!("{d_id}_fail");
        let halt_id = format!("{d_id}_halt");
        let final_id = format!("{d_id}_final");

        let state_summary = if design.states.is_empty() {
            "state: Int = 0".to_string()
        } else {
            design
                .states
                .iter()
                .map(|s| format!("{}: {} = {}", s.name, s.ty, s.init_value))
                .collect::<Vec<_>>()
                .join(", ")
        };

        let mut inv_parts = Vec::new();
        for c in &design.conserves_invariants {
            inv_parts.push(format!("conserves {c}"));
        }
        for m in &design.must_invariants {
            inv_parts.push(format!("must {m}"));
        }
        for gc in &model.global_conserves {
            inv_parts.push(format!("conserves {gc}"));
        }
        if inv_parts.is_empty() {
            inv_parts.push("conserves total_balance".to_string());
        }
        let inv_text = inv_parts.join("; ");

        nodes.push((
            init_id.clone(),
            format!("Initial ({})", design.name),
            "initial".to_string(),
            "Entry pseudo-state".to_string(),
        ));
        nodes.push((
            ready_id.clone(),
            format!("{}::Ready", design.name),
            "state".to_string(),
            state_summary.clone(),
        ));
        nodes.push((
            check_id.clone(),
            format!("{}::InvariantGate", design.name),
            "invariant".to_string(),
            inv_text.clone(),
        ));
        nodes.push((
            fail_id.clone(),
            format!("{}::Fail", design.name),
            "error".to_string(),
            "Typed domain failure / guard rejected".to_string(),
        ));
        nodes.push((
            halt_id.clone(),
            format!("{}::Halt", design.name),
            "halt".to_string(),
            "Checked arithmetic overflow or invariant violation".to_string(),
        ));
        nodes.push((
            final_id.clone(),
            format!("{}::Committed", design.name),
            "final".to_string(),
            "Terminal steady state".to_string(),
        ));

        edges.push((
            init_id.clone(),
            ready_id.clone(),
            format!("init [{state_summary}]"),
            false,
        ));
        edges.push((
            check_id.clone(),
            ready_id.clone(),
            "invariants_ok / commit".to_string(),
            false,
        ));
        edges.push((
            check_id.clone(),
            halt_id.clone(),
            "invariant_violated / Halt".to_string(),
            true,
        ));
        edges.push((
            ready_id.clone(),
            final_id.clone(),
            "shutdown / finalize".to_string(),
            false,
        ));

        // Mermaid declarations
        let _ = writeln!(mmd, "  [*] --> {ready_id} : init");
        let _ = writeln!(
            mmd,
            "  {ready_id} : {} [{}]",
            escape_mermaid(&design.name),
            escape_mermaid(&state_summary)
        );
        let _ = writeln!(
            mmd,
            "  {check_id} : Invariant Gate [{}]",
            escape_mermaid(&inv_text)
        );
        let _ = writeln!(mmd, "  {fail_id} : Fail (Recoverable)");
        let _ = writeln!(mmd, "  {halt_id} : Halt (Fail-Closed Trap)");
        let _ = writeln!(mmd, "  {check_id} --> {ready_id} : conserves OK / commit");
        let _ = writeln!(
            mmd,
            "  {check_id} --> {halt_id} : invariant violated / Halt"
        );
        let _ = writeln!(mmd, "  {ready_id} --> [*] : finalize");

        // DOT declarations
        let _ = writeln!(
            dot,
            "  subgraph cluster_{d_id} {{\n    label=\"design {}\";",
            escape_dot(&design.name)
        );
        let _ = writeln!(dot, "    {init_id} [shape=point, width=0.25];");
        let _ = writeln!(
            dot,
            "    {ready_id} [shape=Mrecord, label=\"{{{}::Ready|{}}}\"];",
            escape_dot(&design.name),
            escape_dot(&state_summary)
        );
        let _ = writeln!(
            dot,
            "    {check_id} [shape=diamond, label=\"InvariantGate\\n{}\"];",
            escape_dot(&inv_text)
        );
        let _ = writeln!(
            dot,
            "    {fail_id} [shape=box, style=\"rounded,filled\", fillcolor=\"#f8d7da\", label=\"{}::Fail\"];",
            escape_dot(&design.name)
        );
        let _ = writeln!(
            dot,
            "    {halt_id} [shape=octagon, style=filled, fillcolor=\"#e2d9f3\", label=\"{}::Halt\"];",
            escape_dot(&design.name)
        );
        let _ = writeln!(dot, "    {final_id} [shape=doublecircle, label=\"\"];");
        let _ = writeln!(dot, "    {init_id} -> {ready_id} [label=\"init\"];");
        let _ = writeln!(
            dot,
            "    {check_id} -> {ready_id} [label=\"conserves OK\"];"
        );
        let _ = writeln!(
            dot,
            "    {check_id} -> {halt_id} [style=dashed, color=red, label=\"invariant violated\"];"
        );
        let _ = writeln!(dot, "    {ready_id} -> {final_id} [label=\"finalize\"];");

        // PlantUML declarations
        let _ = writeln!(
            puml,
            "state \"{}\" as {ready_id} : {}",
            escape_puml(&design.name),
            escape_puml(&state_summary)
        );
        let _ = writeln!(
            puml,
            "state \"InvariantGate\" as {check_id} : {}",
            escape_puml(&inv_text)
        );
        let _ = writeln!(puml, "state \"Fail\" as {fail_id} #F8D7DA");
        let _ = writeln!(puml, "state \"Halt\" as {halt_id} #E2D9F3");
        let _ = writeln!(puml, "[*] --> {ready_id} : init");
        let _ = writeln!(puml, "{check_id} --> {ready_id} : conserves OK / commit");
        let _ = writeln!(puml, "{check_id} --> {halt_id} : invariant violated / Halt");
        let _ = writeln!(puml, "{ready_id} --> [*] : finalize");

        let transitions: Vec<ParsedTransition> = if design.transitions.is_empty() {
            vec![ParsedTransition {
                cmd_name: "Step".to_string(),
                params: "delta: Int".to_string(),
                guard: Some("delta > 0".to_string()),
                updates: vec![("state".to_string(), "state +? delta".to_string())],
                debits: Vec::new(),
                credits: vec!["state".to_string()],
                uses_checked_math: true,
                has_fail: false,
            }]
        } else {
            design.transitions.clone()
        };

        for tr in &transitions {
            let act_id = sanitize_id(&format!("{d_id}_on_{}", tr.cmd_name));
            let guard_str = tr
                .guard
                .as_deref()
                .map(|g| format!("[{g}]"))
                .unwrap_or_else(|| "[unconditional]".to_string());
            let action_str = if tr.updates.is_empty() {
                "apply_step".to_string()
            } else {
                tr.updates
                    .iter()
                    .map(|(k, v)| format!("{k} = {v}"))
                    .collect::<Vec<_>>()
                    .join("; ")
            };

            nodes.push((
                act_id.clone(),
                format!("on {}({})", tr.cmd_name, tr.params),
                "action".to_string(),
                format!("{guard_str} / {action_str}"),
            ));

            let tr_label = format!("on {} {}", tr.cmd_name, guard_str);
            edges.push((ready_id.clone(), act_id.clone(), tr_label.clone(), false));
            edges.push((
                act_id.clone(),
                check_id.clone(),
                format!("do / {action_str}"),
                false,
            ));
            edges.push((
                act_id.clone(),
                fail_id.clone(),
                if tr.has_fail {
                    "fail / guard_false".to_string()
                } else {
                    "guard_false -> Fail".to_string()
                },
                true,
            ));
            if tr.uses_checked_math {
                edges.push((
                    act_id.clone(),
                    halt_id.clone(),
                    "checked_overflow -> Halt".to_string(),
                    true,
                ));
            }

            let _ = writeln!(
                mmd,
                "  {act_id} : on {} / {}",
                escape_mermaid(&tr.cmd_name),
                escape_mermaid(&action_str)
            );
            let _ = writeln!(
                mmd,
                "  {ready_id} --> {act_id} : {}",
                escape_mermaid(&tr_label)
            );
            let _ = writeln!(mmd, "  {act_id} --> {check_id} : verify invariants");
            let _ = writeln!(mmd, "  {act_id} --> {fail_id} : guard rejected / Fail");
            if tr.uses_checked_math {
                let _ = writeln!(mmd, "  {act_id} --> {halt_id} : checked arithmetic trap");
            }

            let _ = writeln!(
                dot,
                "    {act_id} [shape=box, style=rounded, label=\"on {}\\n{}\"];",
                escape_dot(&tr.cmd_name),
                escape_dot(&action_str)
            );
            let _ = writeln!(
                dot,
                "    {ready_id} -> {act_id} [label=\"{}\"];",
                escape_dot(&tr_label)
            );
            let _ = writeln!(dot, "    {act_id} -> {check_id} [label=\"verify\"];");
            let _ = writeln!(
                dot,
                "    {act_id} -> {fail_id} [style=dashed, color=orange, label=\"guard/fail\"];"
            );
            if tr.uses_checked_math {
                let _ = writeln!(
                    dot,
                    "    {act_id} -> {halt_id} [style=dashed, color=red, label=\"overflow\"];"
                );
            }

            let _ = writeln!(
                puml,
                "state \"on {}\" as {act_id} : {}",
                escape_puml(&tr.cmd_name),
                escape_puml(&action_str)
            );
            let _ = writeln!(puml, "{ready_id} --> {act_id} : {}", escape_puml(&tr_label));
            let _ = writeln!(puml, "{act_id} --> {check_id} : verify invariants");
            let _ = writeln!(puml, "{act_id} --> {fail_id} : guard_false / Fail");
            if tr.uses_checked_math {
                let _ = writeln!(puml, "{act_id} --> {halt_id} : checked_overflow / Halt");
            }
        }

        let _ = writeln!(dot, "  }}");
    }

    let _ = writeln!(dot, "}}");
    let _ = writeln!(puml, "@enduml");

    BehaviorDiagramArtifact {
        id: "uml_state_machine".to_string(),
        title: format!("UML State Machine Diagram — {project_name}"),
        purpose: "Models design state machines with states, guards, actions, conservation invariants, and Error/Halt transitions.".to_string(),
        nodes,
        edges,
        sequence_actors: Vec::new(),
        sequence_msgs: Vec::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "PlantUML".to_string(),
        extra_format_body: puml,
    }
}
