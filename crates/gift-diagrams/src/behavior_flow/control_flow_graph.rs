//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::fmt::Write as _;

use super::helpers::{
    canonical_fallback_function, escape_dot, escape_mermaid, escape_puml, sanitize_id,
};
use super::{BehaviorDiagramArtifact, BehaviorModel, CfgStepKind, ParsedFunction};

// ============================================================================
// Diagram 3: Control Flow Graph (CFG) & Decision Tree
// ============================================================================

pub(super) fn build_control_flow_graph(
    project_name: &str,
    model: &BehaviorModel,
) -> BehaviorDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();

    let mut mmd = String::new();
    let mut dot = String::new();
    let mut puml = String::new();

    let _ = writeln!(mmd, "flowchart TD");
    let _ = writeln!(
        dot,
        "digraph control_flow_graph {{\n  rankdir=TB;\n  label=\"Control Flow Graph & Decision Tree - {}\";\n  labelloc=t;",
        escape_dot(project_name)
    );
    let _ = writeln!(
        puml,
        "@startuml\ntitle Control Flow Graph & Decision Tree - {}",
        escape_puml(project_name)
    );

    let funcs: Vec<ParsedFunction> = if model.functions.is_empty() {
        vec![canonical_fallback_function()]
    } else {
        model.functions.clone()
    };

    for func in &funcs {
        let fid = sanitize_id(&func.name);
        let entry_id = format!("cfg_{fid}_entry");
        let exit_id = format!("cfg_{fid}_exit");
        let err_id = format!("cfg_{fid}_err_exit");

        let eff_note = if func.effects.is_empty() {
            "pure (Zone A)".to_string()
        } else {
            format!("with {}", func.effects.join(", "))
        };

        nodes.push((
            entry_id.clone(),
            format!("Entry: fn {}", func.name),
            "entry".to_string(),
            eff_note.clone(),
        ));
        nodes.push((
            exit_id.clone(),
            format!("Exit: fn {}", func.name),
            "exit".to_string(),
            "Return block".to_string(),
        ));

        let _ = writeln!(
            mmd,
            "  subgraph cfg_{fid}[\"fn {} ({})\"]",
            escape_mermaid(&func.name),
            escape_mermaid(&eff_note)
        );
        let _ = writeln!(
            mmd,
            "    {entry_id}([\"Entry: {}\"])",
            escape_mermaid(&func.name)
        );
        let _ = writeln!(
            dot,
            "  subgraph cluster_{fid} {{\n    label=\"fn {} ({})\";",
            escape_dot(&func.name),
            escape_dot(&eff_note)
        );
        let _ = writeln!(
            dot,
            "    {entry_id} [shape=oval, style=filled, fillcolor=\"#d4edda\", label=\"Entry: {}\"];",
            escape_dot(&func.name)
        );
        let _ = writeln!(puml, "partition \"fn {}\" {{", escape_puml(&func.name));
        let _ = writeln!(puml, "  start");

        let mut prev_id = entry_id.clone();
        let mut has_error_exit = false;

        if func.steps.is_empty() {
            let body_id = format!("cfg_{fid}_bb0");
            nodes.push((
                body_id.clone(),
                format!("BB0: {} body", func.name),
                "block".to_string(),
                "Straight-line basic block".to_string(),
            ));
            edges.push((prev_id.clone(), body_id.clone(), "next".to_string(), false));
            let _ = writeln!(mmd, "    {body_id}[\"BB0: linear body\"]");
            let _ = writeln!(mmd, "    {prev_id} --> {body_id}");
            let _ = writeln!(
                dot,
                "    {body_id} [shape=box, label=\"BB0: linear body\"];"
            );
            let _ = writeln!(dot, "    {prev_id} -> {body_id};");
            let _ = writeln!(puml, "  :BB0 linear body;");
            prev_id = body_id;
        } else {
            for (s_idx, step) in func.steps.iter().enumerate() {
                match step {
                    CfgStepKind::Branch { cond, has_else } => {
                        let br_id = format!("cfg_{fid}_if_{s_idx}");
                        let then_id = format!("cfg_{fid}_then_{s_idx}");
                        let else_id = format!("cfg_{fid}_else_{s_idx}");
                        let join_id = format!("cfg_{fid}_join_{s_idx}");

                        nodes.push((
                            br_id.clone(),
                            format!("if {cond}"),
                            "branch".to_string(),
                            "Conditional branch".to_string(),
                        ));
                        nodes.push((
                            then_id.clone(),
                            format!("ThenBlock_{s_idx}"),
                            "block".to_string(),
                            "True branch".to_string(),
                        ));
                        nodes.push((
                            join_id.clone(),
                            format!("Merge_{s_idx}"),
                            "merge".to_string(),
                            "CFG phi / merge block".to_string(),
                        ));

                        edges.push((prev_id.clone(), br_id.clone(), "eval".to_string(), false));
                        edges.push((br_id.clone(), then_id.clone(), "true".to_string(), false));
                        edges.push((then_id.clone(), join_id.clone(), "merge".to_string(), false));

                        let _ = writeln!(
                            mmd,
                            "    {br_id}{{\"{}\"}}",
                            escape_mermaid(&format!("if {cond}"))
                        );
                        let _ = writeln!(mmd, "    {then_id}[\"Then #{s_idx}\"]");
                        let _ = writeln!(mmd, "    {join_id}((\"Merge #{s_idx}\"))");
                        let _ = writeln!(mmd, "    {prev_id} --> {br_id}");
                        let _ = writeln!(mmd, "    {br_id} -->|true| {then_id}");
                        let _ = writeln!(mmd, "    {then_id} --> {join_id}");

                        let _ = writeln!(
                            dot,
                            "    {br_id} [shape=diamond, label=\"if {}\"];",
                            escape_dot(cond)
                        );
                        let _ =
                            writeln!(dot, "    {then_id} [shape=box, label=\"Then #{s_idx}\"];");
                        let _ = writeln!(dot, "    {join_id} [shape=circle, label=\"M{s_idx}\"];");
                        let _ = writeln!(dot, "    {prev_id} -> {br_id};");
                        let _ = writeln!(dot, "    {br_id} -> {then_id} [label=\"true\"];");
                        let _ = writeln!(dot, "    {then_id} -> {join_id};");

                        let _ = writeln!(puml, "  if ({}) then (true)", escape_puml(cond));
                        let _ = writeln!(puml, "    :Then #{s_idx};");

                        if *has_else {
                            nodes.push((
                                else_id.clone(),
                                format!("ElseBlock_{s_idx}"),
                                "block".to_string(),
                                "False branch".to_string(),
                            ));
                            edges.push((
                                br_id.clone(),
                                else_id.clone(),
                                "false".to_string(),
                                false,
                            ));
                            edges.push((
                                else_id.clone(),
                                join_id.clone(),
                                "merge".to_string(),
                                false,
                            ));
                            let _ = writeln!(mmd, "    {else_id}[\"Else #{s_idx}\"]");
                            let _ = writeln!(mmd, "    {br_id} -->|false| {else_id}");
                            let _ = writeln!(mmd, "    {else_id} --> {join_id}");
                            let _ = writeln!(
                                dot,
                                "    {else_id} [shape=box, label=\"Else #{s_idx}\"];"
                            );
                            let _ = writeln!(dot, "    {br_id} -> {else_id} [label=\"false\"];");
                            let _ = writeln!(dot, "    {else_id} -> {join_id};");
                            let _ = writeln!(puml, "  else (false)");
                            let _ = writeln!(puml, "    :Else #{s_idx};");
                        } else {
                            edges.push((
                                br_id.clone(),
                                join_id.clone(),
                                "false".to_string(),
                                false,
                            ));
                            let _ = writeln!(mmd, "    {br_id} -->|false| {join_id}");
                            let _ = writeln!(dot, "    {br_id} -> {join_id} [label=\"false\"];");
                        }
                        let _ = writeln!(puml, "  endif");
                        prev_id = join_id;
                    }
                    CfgStepKind::Match { scrutinee, arms } => {
                        let m_id = format!("cfg_{fid}_match_{s_idx}");
                        let join_id = format!("cfg_{fid}_mjoin_{s_idx}");
                        nodes.push((
                            m_id.clone(),
                            format!("match {scrutinee}"),
                            "decision".to_string(),
                            format!("{} exhaustive arms", arms.len()),
                        ));
                        nodes.push((
                            join_id.clone(),
                            format!("MatchMerge_{s_idx}"),
                            "merge".to_string(),
                            "Decision tree join".to_string(),
                        ));
                        edges.push((prev_id.clone(), m_id.clone(), "dispatch".to_string(), false));

                        let _ = writeln!(
                            mmd,
                            "    {m_id}{{\"{}\"}}",
                            escape_mermaid(&format!("match {scrutinee}"))
                        );
                        let _ = writeln!(mmd, "    {join_id}((\"Join #{s_idx}\"))");
                        let _ = writeln!(mmd, "    {prev_id} --> {m_id}");
                        let _ = writeln!(
                            dot,
                            "    {m_id} [shape=diamond, label=\"match {}\"];",
                            escape_dot(scrutinee)
                        );
                        let _ = writeln!(dot, "    {join_id} [shape=circle, label=\"J{s_idx}\"];");
                        let _ = writeln!(dot, "    {prev_id} -> {m_id};");
                        let _ = writeln!(puml, "  switch (match {})", escape_puml(scrutinee));

                        for (a_idx, arm) in arms.iter().enumerate() {
                            let arm_id = format!("cfg_{fid}_arm_{s_idx}_{a_idx}");
                            nodes.push((
                                arm_id.clone(),
                                format!("Arm: {arm}"),
                                "block".to_string(),
                                "Match arm body".to_string(),
                            ));
                            edges.push((m_id.clone(), arm_id.clone(), arm.clone(), false));
                            edges.push((
                                arm_id.clone(),
                                join_id.clone(),
                                "join".to_string(),
                                false,
                            ));

                            let _ = writeln!(mmd, "    {arm_id}[\"Arm: {}\"]", escape_mermaid(arm));
                            let _ = writeln!(
                                mmd,
                                "    {m_id} -->|\"{}\"| {arm_id}",
                                escape_mermaid(arm)
                            );
                            let _ = writeln!(mmd, "    {arm_id} --> {join_id}");
                            let _ = writeln!(
                                dot,
                                "    {arm_id} [shape=box, label=\"{}\"];",
                                escape_dot(arm)
                            );
                            let _ = writeln!(
                                dot,
                                "    {m_id} -> {arm_id} [label=\"{}\"];",
                                escape_dot(arm)
                            );
                            let _ = writeln!(dot, "    {arm_id} -> {join_id};");
                            let _ = writeln!(puml, "  case ({})", escape_puml(arm));
                            let _ = writeln!(puml, "    :Arm {};", escape_puml(arm));
                        }
                        let _ = writeln!(puml, "  endswitch");
                        prev_id = join_id;
                    }
                    CfgStepKind::Loop { kind, cond } => {
                        let hdr_id = format!("cfg_{fid}_loop_{s_idx}");
                        let body_id = format!("cfg_{fid}_lbody_{s_idx}");
                        let after_id = format!("cfg_{fid}_lafter_{s_idx}");

                        nodes.push((
                            hdr_id.clone(),
                            format!("{kind} ({cond})"),
                            "loop_header".to_string(),
                            "Loop condition header".to_string(),
                        ));
                        nodes.push((
                            body_id.clone(),
                            format!("LoopBody_{s_idx}"),
                            "block".to_string(),
                            "Loop body block".to_string(),
                        ));
                        nodes.push((
                            after_id.clone(),
                            format!("LoopExit_{s_idx}"),
                            "block".to_string(),
                            "Post-loop block".to_string(),
                        ));

                        edges.push((
                            prev_id.clone(),
                            hdr_id.clone(),
                            "enter_loop".to_string(),
                            false,
                        ));
                        edges.push((
                            hdr_id.clone(),
                            body_id.clone(),
                            "continue".to_string(),
                            false,
                        ));
                        edges.push((
                            body_id.clone(),
                            hdr_id.clone(),
                            "back-edge".to_string(),
                            true,
                        ));
                        edges.push((
                            hdr_id.clone(),
                            after_id.clone(),
                            "break / done".to_string(),
                            false,
                        ));

                        let _ = writeln!(
                            mmd,
                            "    {hdr_id}{{\"{}\"}}",
                            escape_mermaid(&format!("{kind} {cond}"))
                        );
                        let _ = writeln!(mmd, "    {body_id}[\"Loop Body #{s_idx}\"]");
                        let _ = writeln!(mmd, "    {after_id}[\"After Loop #{s_idx}\"]");
                        let _ = writeln!(mmd, "    {prev_id} --> {hdr_id}");
                        let _ = writeln!(mmd, "    {hdr_id} -->|iterate| {body_id}");
                        let _ = writeln!(mmd, "    {body_id} -.->|back-edge| {hdr_id}");
                        let _ = writeln!(mmd, "    {hdr_id} -->|exit| {after_id}");

                        let _ = writeln!(
                            dot,
                            "    {hdr_id} [shape=diamond, label=\"{} {}\"];",
                            escape_dot(kind),
                            escape_dot(cond)
                        );
                        let _ = writeln!(
                            dot,
                            "    {body_id} [shape=box, label=\"Loop Body #{s_idx}\"];"
                        );
                        let _ = writeln!(
                            dot,
                            "    {after_id} [shape=box, label=\"After Loop #{s_idx}\"];"
                        );
                        let _ = writeln!(dot, "    {prev_id} -> {hdr_id};");
                        let _ = writeln!(dot, "    {hdr_id} -> {body_id} [label=\"iterate\"];");
                        let _ = writeln!(
                            dot,
                            "    {body_id} -> {hdr_id} [style=dashed, label=\"back-edge\"];"
                        );
                        let _ = writeln!(dot, "    {hdr_id} -> {after_id} [label=\"exit\"];");

                        let _ = writeln!(
                            puml,
                            "  while ({} {}) is (iterate)",
                            escape_puml(kind),
                            escape_puml(cond)
                        );
                        let _ = writeln!(puml, "    :Loop Body #{s_idx};");
                        let _ = writeln!(puml, "  endwhile (done)");
                        prev_id = after_id;
                    }
                    CfgStepKind::Fail { reason } => {
                        has_error_exit = true;
                        edges.push((prev_id.clone(), err_id.clone(), reason.clone(), true));
                        let _ = writeln!(
                            mmd,
                            "    {prev_id} -.->|\"{}\"| {err_id}",
                            escape_mermaid(reason)
                        );
                        let _ = writeln!(
                            dot,
                            "    {prev_id} -> {err_id} [style=dashed, color=red, label=\"{}\"];",
                            escape_dot(reason)
                        );
                        let _ = writeln!(puml, "  :{};", escape_puml(reason));
                    }
                    CfgStepKind::Call { target } => {
                        let call_id = format!("cfg_{fid}_call_{s_idx}");
                        nodes.push((
                            call_id.clone(),
                            target.clone(),
                            "call".to_string(),
                            "Effect / handler invocation".to_string(),
                        ));
                        edges.push((
                            prev_id.clone(),
                            call_id.clone(),
                            "invoke".to_string(),
                            false,
                        ));
                        let _ = writeln!(mmd, "    {call_id}[\"{}\"]", escape_mermaid(target));
                        let _ = writeln!(mmd, "    {prev_id} --> {call_id}");
                        let _ = writeln!(
                            dot,
                            "    {call_id} [shape=box, label=\"{}\"];",
                            escape_dot(target)
                        );
                        let _ = writeln!(dot, "    {prev_id} -> {call_id};");
                        let _ = writeln!(puml, "  :{};", escape_puml(target));
                        prev_id = call_id;
                    }
                }
            }
        }

        if func.uses_checked_math {
            has_error_exit = true;
            edges.push((
                prev_id.clone(),
                err_id.clone(),
                "checked_math_overflow -> Halt".to_string(),
                true,
            ));
            let _ = writeln!(mmd, "    {prev_id} -.->|overflow| {err_id}");
            let _ = writeln!(
                dot,
                "    {prev_id} -> {err_id} [style=dashed, color=red, label=\"overflow\"];"
            );
        }

        if has_error_exit {
            nodes.push((
                err_id.clone(),
                format!("ErrorExit: fn {}", func.name),
                "error_exit".to_string(),
                "Fail / Halt abnormal exit".to_string(),
            ));
            let _ = writeln!(mmd, "    {err_id}([\"Error/Halt Exit\"])");
            let _ = writeln!(
                dot,
                "    {err_id} [shape=oval, style=filled, fillcolor=\"#f8d7da\", label=\"Error/Halt Exit\"];"
            );
        }

        edges.push((
            prev_id.clone(),
            exit_id.clone(),
            "return".to_string(),
            false,
        ));
        let _ = writeln!(
            mmd,
            "    {exit_id}([\"Exit: {}\"])",
            escape_mermaid(&func.name)
        );
        let _ = writeln!(mmd, "    {prev_id} --> {exit_id}");
        let _ = writeln!(mmd, "  end");

        let _ = writeln!(
            dot,
            "    {exit_id} [shape=oval, style=filled, fillcolor=\"#cfe2ff\", label=\"Exit: {}\"];",
            escape_dot(&func.name)
        );
        let _ = writeln!(dot, "    {prev_id} -> {exit_id} [label=\"return\"];");
        let _ = writeln!(dot, "  }}");

        let _ = writeln!(puml, "  stop\n}}");
    }

    let _ = writeln!(dot, "}}");
    let _ = writeln!(puml, "@enduml");

    BehaviorDiagramArtifact {
        id: "control_flow_graph".to_string(),
        title: format!("Control Flow Graph (CFG) & Decision Tree — {project_name}"),
        purpose: "Maps intra-procedural basic blocks, conditional branches, exhaustive match decision trees, loop back-edges, and normal/error exits.".to_string(),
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
