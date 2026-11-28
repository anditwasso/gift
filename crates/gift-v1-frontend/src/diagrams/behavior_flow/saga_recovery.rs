//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::fmt::Write as _;

use super::helpers::{escape_dot, escape_mermaid, escape_puml};
use super::{BehaviorDiagramArtifact, BehaviorModel};

// ============================================================================
// Diagram 5: Saga & 4-Way Outcome Recovery Flow Diagram
// ============================================================================

pub(super) fn build_saga_outcome_recovery(
    project_name: &str,
    model: &BehaviorModel,
) -> BehaviorDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();

    // Collect forward saga steps from designs + effects/handlers
    let mut step_names: Vec<String> = Vec::new();
    for d in &model.designs {
        for tr in &d.transitions {
            step_names.push(format!("{}::{}", d.name, tr.cmd_name));
        }
    }
    for eff in &model.effects {
        step_names.push(format!("Effect::{}", eff.name));
    }
    for h in &model.handlers {
        let label = format!("Handle::{h}");
        if !step_names.iter().any(|s| s.ends_with(h)) {
            step_names.push(label);
        }
    }
    if step_names.is_empty() {
        step_names.push("ReserveLedgerState".to_string());
        step_names.push("ExecuteExternalEffect".to_string());
    }
    // Cap for visual clarity while remaining deterministic
    step_names.truncate(6);

    nodes.push((
        "saga_start".to_string(),
        format!("Saga Start ({project_name})"),
        "entry".to_string(),
        "Begin idempotent saga transaction".to_string(),
    ));

    let mut step_ids: Vec<(String, String)> = Vec::new();
    for (idx, sname) in step_names.iter().enumerate() {
        let sid = format!("saga_step_{}", idx + 1);
        nodes.push((
            sid.clone(),
            format!("Step {}: {sname}", idx + 1),
            "step".to_string(),
            "Forward saga activity".to_string(),
        ));
        step_ids.push((sid, sname.clone()));
    }

    nodes.push((
        "outcome_router".to_string(),
        "4-Way Outcome Router".to_string(),
        "decision".to_string(),
        "Ok | Fail | Cancel | Halt".to_string(),
    ));
    nodes.push((
        "outcome_ok".to_string(),
        "Outcome::Ok".to_string(),
        "outcome_ok".to_string(),
        "All invariants & effects succeeded".to_string(),
    ));
    nodes.push((
        "outcome_fail".to_string(),
        "Outcome::Fail".to_string(),
        "outcome_fail".to_string(),
        "Recoverable domain/effect error".to_string(),
    ));
    nodes.push((
        "outcome_cancel".to_string(),
        "Outcome::Cancel".to_string(),
        "outcome_cancel".to_string(),
        "Cooperative cancellation / timeout".to_string(),
    ));
    nodes.push((
        "outcome_halt".to_string(),
        "Outcome::Halt".to_string(),
        "outcome_halt".to_string(),
        "Invariant violation / fail-closed trap".to_string(),
    ));

    let mut comp_ids: Vec<(String, String)> = Vec::new();
    for (rev_idx, (_sid, sname)) in step_ids.iter().rev().enumerate() {
        let cid = format!("saga_comp_{}", rev_idx + 1);
        nodes.push((
            cid.clone(),
            format!("Compensate: {sname} (idempotent)"),
            "compensation".to_string(),
            "Reverse-order idempotent undo step".to_string(),
        ));
        comp_ids.push((cid, sname.clone()));
    }

    nodes.push((
        "idempotency_ledger".to_string(),
        "Idempotency Receipt Ledger".to_string(),
        "ledger".to_string(),
        "Deduplicates retried compensation steps".to_string(),
    ));
    nodes.push((
        "saga_committed".to_string(),
        "Saga Committed".to_string(),
        "terminal_ok".to_string(),
        "Durable commit complete".to_string(),
    ));
    nodes.push((
        "saga_compensated".to_string(),
        "Saga Compensated".to_string(),
        "terminal_comp".to_string(),
        "All forward effects rolled back idempotently".to_string(),
    ));
    nodes.push((
        "saga_halted".to_string(),
        "Saga Halted (Quarantined)".to_string(),
        "terminal_halt".to_string(),
        "Fail-closed; no silent continuation".to_string(),
    ));

    // Forward edges
    let mut prev = "saga_start".to_string();
    for (sid, _) in &step_ids {
        edges.push((prev, sid.clone(), "execute".to_string(), false));
        prev = sid.clone();
    }
    edges.push((
        prev,
        "outcome_router".to_string(),
        "evaluate outcome".to_string(),
        false,
    ));

    // 4-way outcome dispatch
    edges.push((
        "outcome_router".to_string(),
        "outcome_ok".to_string(),
        "Ok".to_string(),
        false,
    ));
    edges.push((
        "outcome_router".to_string(),
        "outcome_fail".to_string(),
        "Fail".to_string(),
        true,
    ));
    edges.push((
        "outcome_router".to_string(),
        "outcome_cancel".to_string(),
        "Cancel".to_string(),
        true,
    ));
    edges.push((
        "outcome_router".to_string(),
        "outcome_halt".to_string(),
        "Halt".to_string(),
        true,
    ));

    edges.push((
        "outcome_ok".to_string(),
        "saga_committed".to_string(),
        "commit".to_string(),
        false,
    ));
    edges.push((
        "outcome_halt".to_string(),
        "saga_halted".to_string(),
        "quarantine / fail-closed".to_string(),
        true,
    ));

    if let Some((first_comp, _)) = comp_ids.first() {
        edges.push((
            "outcome_fail".to_string(),
            first_comp.clone(),
            "begin rollback".to_string(),
            true,
        ));
        edges.push((
            "outcome_cancel".to_string(),
            first_comp.clone(),
            "drain & rollback".to_string(),
            true,
        ));
        for pair in comp_ids.windows(2) {
            edges.push((
                pair[0].0.clone(),
                pair[1].0.clone(),
                "next undo".to_string(),
                true,
            ));
        }
        if let Some((last_comp, _)) = comp_ids.last() {
            edges.push((
                last_comp.clone(),
                "idempotency_ledger".to_string(),
                "record receipt".to_string(),
                true,
            ));
        }
    }
    edges.push((
        "idempotency_ledger".to_string(),
        "idempotency_ledger".to_string(),
        "duplicate retry -> no-op".to_string(),
        true,
    ));
    edges.push((
        "idempotency_ledger".to_string(),
        "saga_compensated".to_string(),
        "compensation complete".to_string(),
        true,
    ));

    // Render Mermaid
    let mut mmd = String::new();
    let _ = writeln!(mmd, "flowchart TD");
    for (nid, label, cat, _) in &nodes {
        let shape = match cat.as_str() {
            "entry" | "terminal_ok" | "terminal_comp" | "terminal_halt" => {
                format!("{nid}([\"{}\"])", escape_mermaid(label))
            }
            "decision" => format!("{nid}{{\"{}\"}}", escape_mermaid(label)),
            "ledger" => format!("{nid}[(\"{}\")]", escape_mermaid(label)),
            _ => format!("{nid}[\"{}\"]", escape_mermaid(label)),
        };
        let _ = writeln!(mmd, "  {shape}");
    }
    for (from, to, label, is_dashed) in &edges {
        let arrow = if *is_dashed { "-.->" } else { "-->" };
        let _ = writeln!(mmd, "  {from} {arrow}|\"{}\"| {to}", escape_mermaid(label));
    }

    // Render DOT
    let mut dot = String::new();
    let _ = writeln!(
        dot,
        "digraph saga_outcome_recovery {{\n  rankdir=TB;\n  label=\"Saga & 4-Way Outcome Recovery Flow - {}\";\n  labelloc=t;",
        escape_dot(project_name)
    );
    for (nid, label, cat, _) in &nodes {
        let attrs = match cat.as_str() {
            "decision" => "shape=diamond, style=filled, fillcolor=\"#e2e8f0\"",
            "outcome_ok" | "terminal_ok" => {
                "shape=box, style=\"rounded,filled\", fillcolor=\"#d4edda\""
            }
            "outcome_fail" => "shape=box, style=\"rounded,filled\", fillcolor=\"#f8d7da\"",
            "outcome_cancel" => "shape=box, style=\"rounded,filled\", fillcolor=\"#fff3cd\"",
            "outcome_halt" | "terminal_halt" => {
                "shape=octagon, style=filled, fillcolor=\"#e2d9f3\""
            }
            "compensation" | "terminal_comp" => {
                "shape=box, style=\"dashed,filled\", fillcolor=\"#fde2e4\""
            }
            "ledger" => "shape=cylinder, style=filled, fillcolor=\"#cfe2ff\"",
            _ => "shape=box, style=rounded",
        };
        let _ = writeln!(dot, "  {nid} [{attrs}, label=\"{}\"];", escape_dot(label));
    }
    for (from, to, label, is_dashed) in &edges {
        let style = if *is_dashed {
            ", style=dashed, color=firebrick"
        } else {
            ""
        };
        let _ = writeln!(
            dot,
            "  {from} -> {to} [label=\"{}\"{style}];",
            escape_dot(label)
        );
    }
    let _ = writeln!(dot, "}}");

    // Render PlantUML
    let mut puml = String::new();
    let _ = writeln!(
        puml,
        "@startuml\ntitle Saga & 4-Way Outcome Recovery Flow - {}",
        escape_puml(project_name)
    );
    let _ = writeln!(puml, "start");
    for (_, sname) in &step_ids {
        let _ = writeln!(puml, ":Execute {};", escape_puml(sname));
    }
    let _ = writeln!(puml, "switch (4-Way Outcome)");
    let _ = writeln!(puml, "case (Ok)\n  :Commit Transaction;");
    let _ = writeln!(puml, "case (Fail)");
    for (_, sname) in &comp_ids {
        let _ = writeln!(puml, "  :Compensate {} (idempotent);", escape_puml(sname));
    }
    let _ = writeln!(puml, "  :Record Idempotency Receipt;");
    let _ = writeln!(puml, "case (Cancel)");
    for (_, sname) in &comp_ids {
        let _ = writeln!(
            puml,
            "  :Drain & Compensate {} (idempotent);",
            escape_puml(sname)
        );
    }
    let _ = writeln!(puml, "  :Record Idempotency Receipt;");
    let _ = writeln!(puml, "case (Halt)\n  :Quarantine & Fail-Closed;");
    let _ = writeln!(puml, "endswitch\nstop\n@enduml");

    BehaviorDiagramArtifact {
        id: "saga_outcome_recovery".to_string(),
        title: format!("Saga & 4-Way Outcome Recovery Flow — {project_name}"),
        purpose: "Visualizes Gift's 4-way outcome algebra (Ok / Fail / Cancel / Halt) and reverse-order idempotent compensation paths with receipt deduplication.".to_string(),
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
