//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::fmt::Write as _;

use super::helpers::{escape_dot, escape_mermaid, escape_puml, sanitize_id};
use super::{BehaviorDiagramArtifact, BehaviorModel};

// ============================================================================
// Diagram 2: Sequence Diagram
// ============================================================================

pub(super) fn build_sequence_diagram(
    project_name: &str,
    model: &BehaviorModel,
) -> BehaviorDiagramArtifact {
    let entry_fn_name = model
        .functions
        .iter()
        .find(|f| f.name == "main")
        .or_else(|| model.functions.iter().find(|f| f.is_pub))
        .or_else(|| model.functions.first())
        .map(|f| f.name.clone())
        .unwrap_or_else(|| "main".to_string());

    let design_name = model
        .designs
        .first()
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "CoreDesign".to_string());

    let handler_name = model
        .handlers
        .first()
        .cloned()
        .or_else(|| model.effects.first().map(|e| e.name.clone()))
        .unwrap_or_else(|| "EffectRuntime".to_string());

    let actor_client = "Client".to_string();
    let actor_entry = format!("EntryFn_{}", sanitize_id(&entry_fn_name));
    let actor_design = format!("DesignSM_{}", sanitize_id(&design_name));
    let actor_effect = format!("EffectHandler_{}", sanitize_id(&handler_name));
    let actor_comp = "CompensationCoordinator".to_string();

    let sequence_actors = vec![
        actor_client.clone(),
        actor_entry.clone(),
        actor_design.clone(),
        actor_effect.clone(),
        actor_comp.clone(),
    ];

    let mut sequence_msgs: Vec<(String, String, String, bool)> = Vec::new();

    sequence_msgs.push((
        actor_client.clone(),
        actor_entry.clone(),
        format!("call {entry_fn_name}(request)"),
        false,
    ));

    let cmd_label = model
        .designs
        .first()
        .and_then(|d| d.transitions.first())
        .map(|t| {
            let g = t
                .guard
                .as_deref()
                .map(|x| format!(" when {x}"))
                .unwrap_or_default();
            format!("dispatch on {}({}){g}", t.cmd_name, t.params)
        })
        .unwrap_or_else(|| "dispatch on Transition(cmd)".to_string());

    sequence_msgs.push((actor_entry.clone(), actor_design.clone(), cmd_label, false));

    let inv_label = model
        .designs
        .first()
        .and_then(|d| d.conserves_invariants.first().cloned())
        .or_else(|| model.global_conserves.first().cloned())
        .unwrap_or_else(|| "conserves state_invariants".to_string());

    sequence_msgs.push((
        actor_design.clone(),
        actor_design.clone(),
        format!("verify {inv_label}"),
        false,
    ));

    let effect_op = model
        .effects
        .first()
        .and_then(|e| e.ops.first().cloned())
        .unwrap_or_else(|| "perform_effect".to_string());

    sequence_msgs.push((
        actor_design.clone(),
        actor_effect.clone(),
        format!("handle {handler_name}::{effect_op}()"),
        false,
    ));
    sequence_msgs.push((
        actor_effect.clone(),
        actor_design.clone(),
        "Ok(effect_result)".to_string(),
        true,
    ));
    sequence_msgs.push((
        actor_effect.clone(),
        actor_comp.clone(),
        "Fail | Cancel -> trigger compensation".to_string(),
        true,
    ));
    sequence_msgs.push((
        actor_comp.clone(),
        actor_effect.clone(),
        "compensate_idempotent(receipt_id)".to_string(),
        false,
    ));
    sequence_msgs.push((
        actor_comp.clone(),
        actor_design.clone(),
        "rollback_confirmed".to_string(),
        true,
    ));
    sequence_msgs.push((
        actor_design.clone(),
        actor_entry.clone(),
        "Outcome(Ok | Fail | Cancel | Halt)".to_string(),
        true,
    ));
    sequence_msgs.push((
        actor_entry.clone(),
        actor_client.clone(),
        "return verified_response".to_string(),
        true,
    ));

    let nodes: Vec<(String, String, String, String)> = sequence_actors
        .iter()
        .enumerate()
        .map(|(idx, actor)| {
            (
                sanitize_id(actor),
                actor.clone(),
                "actor".to_string(),
                format!("Lifeline #{}", idx + 1),
            )
        })
        .collect();

    let edges: Vec<(String, String, String, bool)> = sequence_msgs
        .iter()
        .enumerate()
        .map(|(idx, (from, to, msg, is_ret))| {
            (
                sanitize_id(from),
                sanitize_id(to),
                format!("{}. {msg}", idx + 1),
                *is_ret,
            )
        })
        .collect();

    let mut mmd = String::new();
    let _ = writeln!(mmd, "sequenceDiagram");
    let _ = writeln!(mmd, "  autonumber");
    for actor in &sequence_actors {
        let _ = writeln!(mmd, "  participant {}", sanitize_id(actor));
    }
    for (idx, (from, to, msg, is_ret)) in sequence_msgs.iter().enumerate() {
        if idx == 4 {
            let _ = writeln!(mmd, "  alt Effect succeeds (Ok)");
        } else if idx == 5 {
            let _ = writeln!(mmd, "  else Effect fails or cancels (Fail / Cancel)");
        }
        let arrow = if *is_ret { "-->>" } else { "->>" };
        let indent = if (4..=7).contains(&idx) { "    " } else { "  " };
        let _ = writeln!(
            mmd,
            "{indent}{}{arrow}{}: {}",
            sanitize_id(from),
            sanitize_id(to),
            escape_mermaid(msg)
        );
        if idx == 7 {
            let _ = writeln!(mmd, "  end");
        }
    }

    let mut dot = String::new();
    let _ = writeln!(
        dot,
        "digraph sequence_diagram {{\n  rankdir=LR;\n  label=\"Sequence Diagram - {}\";\n  labelloc=t;",
        escape_dot(project_name)
    );
    for (nid, label, _, _) in &nodes {
        let _ = writeln!(dot, "  {nid} [shape=box, label=\"{}\"];", escape_dot(label));
    }
    for (from, to, label, is_ret) in &edges {
        let style = if *is_ret { ", style=dashed" } else { "" };
        let _ = writeln!(
            dot,
            "  {from} -> {to} [label=\"{}\"{style}];",
            escape_dot(label)
        );
    }
    let _ = writeln!(dot, "}}");

    let mut puml = String::new();
    let _ = writeln!(
        puml,
        "@startuml\ntitle Sequence Diagram - {}\nautonumber",
        escape_puml(project_name)
    );
    let _ = writeln!(puml, "actor Client");
    for actor in sequence_actors.iter().skip(1) {
        let _ = writeln!(puml, "participant {}", sanitize_id(actor));
    }
    for (idx, (from, to, msg, is_ret)) in sequence_msgs.iter().enumerate() {
        if idx == 4 {
            let _ = writeln!(puml, "alt Ok");
        } else if idx == 5 {
            let _ = writeln!(puml, "else Fail / Cancel");
        }
        let arrow = if *is_ret { "-->" } else { "->" };
        let _ = writeln!(
            puml,
            "{} {arrow} {} : {}",
            sanitize_id(from),
            sanitize_id(to),
            escape_puml(msg)
        );
        if idx == 7 {
            let _ = writeln!(puml, "end");
        }
    }
    let _ = writeln!(puml, "@enduml");

    BehaviorDiagramArtifact {
        id: "sequence_diagram".to_string(),
        title: format!("Sequence Diagram — {project_name}"),
        purpose: "Traces end-to-end protocol choreography from Client through Entry fn, Design State Machine, Effect Handler, and Compensation/Return.".to_string(),
        nodes,
        edges,
        sequence_actors,
        sequence_msgs,
        mermaid: mmd,
        dot,
        extra_format_name: "PlantUML".to_string(),
        extra_format_body: puml,
    }
}
