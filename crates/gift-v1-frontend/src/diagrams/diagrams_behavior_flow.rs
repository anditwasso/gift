// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `diagrams_behavior_flow`: Pure-`std`, strictly deterministic generator for 5 world-standard
//! Behavioral, Protocol & Concurrency Engineering Diagrams from Gift v1.0 source files:
//!
//!
//!   **UML State Machine Diagram** (`uml_state_machine`) — States, Guards, Actions,
//!    Conservation Invariants, and Error/Halt transitions (Mermaid, Graphviz DOT, PlantUML).
//!
//!   **Sequence Diagram** (`sequence_diagram`) — `Client -> Entry fn -> Design State Machine
//!    -> Effect Handler -> Compensation/Return` (Mermaid, Graphviz DOT, PlantUML).
//!
//!   **Control Flow Graph (CFG) & Decision Tree** (`control_flow_graph`) —
//!    `Entry -> Branch/Match/Loop -> Exit` basic blocks & back-edges (Mermaid, Graphviz DOT, PlantUML).
//!
//!   **Petri Net Model** (`petri_net_model`) — Token conservation representation of `design`
//!    state machines (Mermaid, Graphviz DOT, ISO/IEC 15909-2 PNML XML).
//!
//!   **Saga & 4-Way Outcome Recovery Flow Diagram** (`saga_outcome_recovery`) —
//!    `Ok` / `Fail` / `Cancel` / `Halt` outcomes + reverse idempotent compensation paths
//!    (Mermaid, Graphviz DOT, PlantUML).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` only (zero external crate dependencies)
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` iteration
//!
//!   Rust 2024 edition compliant

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A single rendered behavioral, protocol, or concurrency engineering diagram artifact.
///
/// Tuple conventions:
///
///   `nodes`: `(node_id, label, category, detail)`
///
///   `edges`: `(from_id, to_id, label, is_error_or_dashed)`
///
///   `sequence_msgs`: `(from_actor, to_actor, message_label, is_return_or_compensation)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BehaviorDiagramArtifact {
    pub id: String,
    pub title: String,
    pub purpose: String,
    pub nodes: Vec<(String, String, String, String)>,
    pub edges: Vec<(String, String, String, bool)>,
    pub sequence_actors: Vec<String>,
    pub sequence_msgs: Vec<(String, String, String, bool)>,
    pub mermaid: String,
    pub dot: String,
    pub extra_format_name: String,
    pub extra_format_body: String,
}

// ============================================================================
// Internal Lightweight Gift v1.0 Behavioral Model
// ============================================================================

#[derive(Debug, Clone)]
struct ParsedStateVar {
    name: String,
    ty: String,
    init_value: i128,
}

#[derive(Debug, Clone)]
struct ParsedTransition {
    cmd_name: String,
    params: String,
    guard: Option<String>,
    updates: Vec<(String, String)>,
    debits: Vec<String>,
    credits: Vec<String>,
    uses_checked_math: bool,
    has_fail: bool,
}

#[derive(Debug, Clone)]
struct ParsedDesign {
    name: String,
    states: Vec<ParsedStateVar>,
    transitions: Vec<ParsedTransition>,
    must_invariants: Vec<String>,
    conserves_invariants: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedEffect {
    name: String,
    ops: Vec<String>,
}

#[derive(Debug, Clone)]
enum CfgStepKind {
    Branch {
        cond: String,
        has_else: bool,
    },
    Match {
        scrutinee: String,
        arms: Vec<String>,
    },
    Loop {
        kind: String,
        cond: String,
    },
    Fail {
        reason: String,
    },
    Call {
        target: String,
    },
}

#[derive(Debug, Clone)]
struct ParsedFunction {
    name: String,
    is_pub: bool,
    effects: Vec<String>,
    steps: Vec<CfgStepKind>,
    uses_checked_math: bool,
}

#[derive(Debug, Clone)]
struct BehaviorModel {
    designs: Vec<ParsedDesign>,
    effects: Vec<ParsedEffect>,
    handlers: Vec<String>,
    functions: Vec<ParsedFunction>,
    global_conserves: Vec<String>,
}

// ============================================================================
// Public Entry Point
// ============================================================================

/// Deterministically generates all 5 behavioral, protocol, and concurrency engineering
/// diagrams for a Gift v1.0 project.
pub fn generate_behavior_diagrams(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
) -> Vec<BehaviorDiagramArtifact> {
    let clean_project = if project_name.trim().is_empty() {
        "gift_project"
    } else {
        project_name.trim()
    };
    let model = extract_behavior_model(gift_files);

    vec![
        build_uml_state_machine(clean_project, &model),
        build_sequence_diagram(clean_project, &model),
        build_control_flow_graph(clean_project, &model),
        build_petri_net_model(clean_project, &model),
        build_saga_outcome_recovery(clean_project, &model),
    ]
}

// ============================================================================
// Deterministic Source Extractor (Pure std)
// ============================================================================

fn extract_behavior_model(gift_files: &BTreeMap<String, String>) -> BehaviorModel {
    let mut designs: BTreeMap<String, ParsedDesign> = BTreeMap::new();
    let mut effects: BTreeMap<String, ParsedEffect> = BTreeMap::new();
    let mut handlers: BTreeSet<String> = BTreeSet::new();
    let mut functions: BTreeMap<String, ParsedFunction> = BTreeMap::new();
    let mut global_conserves: BTreeSet<String> = BTreeSet::new();

    for src in gift_files.values() {
        let lines: Vec<&str> = src.lines().collect();
        let mut idx: usize = 0;

        while idx < lines.len() {
            let line = strip_line_comment(lines[idx]).trim();
            if line.is_empty() {
                idx += 1;
                continue;
            }

            if let Some(rest) = line.strip_prefix("spec conserves ") {
                let expr = rest.trim_end_matches(';').trim();
                if !expr.is_empty() {
                    global_conserves.insert(expr.to_string());
                }
                idx += 1;
                continue;
            }

            if let Some(rest) = line.strip_prefix("design ") {
                let name = take_ident(rest).unwrap_or_else(|| "Design".to_string());
                let (block_lines, next_idx) = collect_braced_block(&lines, idx);
                let parsed = parse_design_block(&name, &block_lines);
                designs.insert(name, parsed);
                idx = next_idx;
                continue;
            }

            if let Some(rest) = line.strip_prefix("effect ") {
                let name = take_ident(rest).unwrap_or_else(|| "Effect".to_string());
                let (block_lines, next_idx) = collect_braced_block(&lines, idx);
                let parsed = parse_effect_block(&name, &block_lines);
                effects.insert(name, parsed);
                idx = next_idx;
                continue;
            }

            if let Some(rest) = line.strip_prefix("handle ") {
                let target = take_ident(rest).unwrap_or_else(|| "EffectHandler".to_string());
                handlers.insert(target);
                let (_block_lines, next_idx) = collect_braced_block(&lines, idx);
                idx = next_idx;
                continue;
            }

            let (is_pub, fn_rest_opt) = if let Some(rest) = line.strip_prefix("pub fn ") {
                (true, Some(rest))
            } else if let Some(rest) = line.strip_prefix("fn ") {
                (false, Some(rest))
            } else {
                (false, None)
            };

            if let Some(fn_rest) = fn_rest_opt {
                let fn_name = take_ident(fn_rest).unwrap_or_else(|| "entry".to_string());
                let fn_effects = extract_with_effects(line);
                let (block_lines, next_idx) = collect_braced_block(&lines, idx);
                let parsed_fn = parse_function_block(&fn_name, is_pub, fn_effects, &block_lines);
                for step in &parsed_fn.steps {
                    if let CfgStepKind::Call { target } = step
                        && target.starts_with("handle ")
                        && let Some(h) = target.strip_prefix("handle ")
                    {
                        handlers.insert(h.to_string());
                    }
                }
                functions.insert(fn_name, parsed_fn);
                idx = next_idx;
                continue;
            }

            idx += 1;
        }
    }

    BehaviorModel {
        designs: designs.into_values().collect(),
        effects: effects.into_values().collect(),
        handlers: handlers.into_iter().collect(),
        functions: functions.into_values().collect(),
        global_conserves: global_conserves.into_iter().collect(),
    }
}

fn parse_design_block(name: &str, block_lines: &[String]) -> ParsedDesign {
    let mut states = Vec::new();
    let mut transitions = Vec::new();
    let mut must_invariants = Vec::new();
    let mut conserves_invariants = Vec::new();

    let mut i: usize = 0;
    while i < block_lines.len() {
        let line = strip_line_comment(&block_lines[i]).trim();
        if line.is_empty() {
            i += 1;
            continue;
        }

        if let Some(rest) = line
            .strip_prefix("state ")
            .or_else(|| line.strip_prefix("var "))
        {
            if let Some(sv) = parse_state_var(rest) {
                states.push(sv);
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("spec ") {
            let trimmed = rest.trim().trim_end_matches(';').trim();
            if let Some(m) = trimmed.strip_prefix("must ") {
                must_invariants.push(m.trim().to_string());
            } else if let Some(c) = trimmed.strip_prefix("conserves ") {
                conserves_invariants.push(c.trim().to_string());
            } else if let Some(f) = trimmed.strip_prefix("forbid ") {
                must_invariants.push(format!("forbid {}", f.trim()));
            } else if !trimmed.is_empty() {
                must_invariants.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("conserves ") {
            let trimmed = rest.trim().trim_end_matches(';').trim();
            if !trimmed.is_empty() {
                conserves_invariants.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("must ") {
            let trimmed = rest.trim().trim_end_matches(';').trim();
            if !trimmed.is_empty() {
                must_invariants.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }

        if let Some(rest) = line.strip_prefix("on ") {
            let cmd_name = take_ident(rest).unwrap_or_else(|| "Command".to_string());
            let params = extract_between_parens(rest).unwrap_or_default();
            let guard = extract_when_guard(rest);
            let (on_body, next_i) = collect_braced_strings(block_lines, i);
            let mut updates = Vec::new();
            let mut debits = Vec::new();
            let mut credits = Vec::new();
            let mut uses_checked_math = false;
            let mut has_fail = false;

            for body_raw in &on_body {
                let bline = strip_line_comment(body_raw).trim();
                if bline.is_empty() || bline == "{" || bline == "}" {
                    continue;
                }
                if bline.contains("+?") || bline.contains("-?") || bline.contains("*?") {
                    uses_checked_math = true;
                }
                if bline.starts_with("fail ") || bline == "fail;" || bline.contains("fail(") {
                    has_fail = true;
                }
                if let Some((lhs, rhs)) = split_assignment(bline) {
                    let lhs_clean = lhs.trim().to_string();
                    let rhs_clean = rhs.trim().trim_end_matches(';').trim().to_string();
                    if rhs_clean.contains("-?") || rhs_clean.contains(" - ") {
                        debits.push(lhs_clean.clone());
                    } else if rhs_clean.contains("+?") || rhs_clean.contains(" + ") {
                        credits.push(lhs_clean.clone());
                    }
                    updates.push((lhs_clean, rhs_clean));
                }
            }

            transitions.push(ParsedTransition {
                cmd_name,
                params,
                guard,
                updates,
                debits,
                credits,
                uses_checked_math,
                has_fail,
            });
            i = next_i;
            continue;
        }

        i += 1;
    }

    ParsedDesign {
        name: name.to_string(),
        states,
        transitions,
        must_invariants,
        conserves_invariants,
    }
}

fn parse_state_var(rest: &str) -> Option<ParsedStateVar> {
    let cleaned = rest.trim().trim_end_matches(';').trim();
    let (lhs, init_str) = match cleaned.split_once('=') {
        Some((l, r)) => (l.trim(), Some(r.trim())),
        None => (cleaned, None),
    };
    let (name_part, ty_part) = match lhs.split_once(':') {
        Some((n, t)) => (n.trim(), t.trim()),
        None => (lhs.trim(), "Int"),
    };
    let name = take_ident(name_part)?;
    let init_value = init_str
        .and_then(|s| s.replace('_', "").parse::<i128>().ok())
        .unwrap_or(0);
    Some(ParsedStateVar {
        name,
        ty: ty_part.to_string(),
        init_value,
    })
}

fn parse_effect_block(name: &str, block_lines: &[String]) -> ParsedEffect {
    let mut ops = Vec::new();
    for raw in block_lines {
        let line = strip_line_comment(raw).trim();
        if let Some(rest) = line
            .strip_prefix("fn ")
            .or_else(|| line.strip_prefix("pub fn "))
            && let Some(op_name) = take_ident(rest)
        {
            ops.push(op_name);
        }
    }
    ParsedEffect {
        name: name.to_string(),
        ops,
    }
}

fn parse_function_block(
    name: &str,
    is_pub: bool,
    effects: Vec<String>,
    block_lines: &[String],
) -> ParsedFunction {
    let mut steps = Vec::new();
    let mut uses_checked_math = false;

    let mut i: usize = 0;
    while i < block_lines.len() {
        let line = strip_line_comment(&block_lines[i]).trim();
        if line.is_empty() {
            i += 1;
            continue;
        }
        if line.contains("+?") || line.contains("-?") || line.contains("*?") {
            uses_checked_math = true;
        }

        if let Some(rest) = line.strip_prefix("if ") {
            let cond = rest.split('{').next().unwrap_or("cond").trim().to_string();
            let mut has_else = line.contains("else");
            let mut scan = i + 1;
            let limit = (i + 12).min(block_lines.len());
            while scan < limit {
                let sline = strip_line_comment(&block_lines[scan]).trim();
                if sline.starts_with("else") || sline.starts_with("} else") {
                    has_else = true;
                    break;
                }
                scan += 1;
            }
            steps.push(CfgStepKind::Branch { cond, has_else });
        } else if let Some(rest) = line.strip_prefix("match ") {
            let scrutinee = rest.split('{').next().unwrap_or("value").trim().to_string();
            let (match_lines, next_i) = collect_braced_strings(block_lines, i);
            let mut arms = Vec::new();
            for ml in &match_lines {
                let trimmed = strip_line_comment(ml).trim();
                if let Some((pat, _)) = trimmed.split_once("=>") {
                    let p = pat.trim();
                    if !p.is_empty() {
                        arms.push(p.to_string());
                    }
                }
            }
            if arms.is_empty() {
                arms.push("Ok(_)".to_string());
                arms.push("Fail(_)".to_string());
            }
            steps.push(CfgStepKind::Match { scrutinee, arms });
            i = next_i;
            continue;
        } else if let Some(rest) = line.strip_prefix("while ") {
            let cond = rest.split('{').next().unwrap_or("cond").trim().to_string();
            steps.push(CfgStepKind::Loop {
                kind: "while".to_string(),
                cond,
            });
        } else if let Some(rest) = line.strip_prefix("for ") {
            let cond = rest
                .split('{')
                .next()
                .unwrap_or("item in iter")
                .trim()
                .to_string();
            steps.push(CfgStepKind::Loop {
                kind: "for".to_string(),
                cond,
            });
        } else if line.starts_with("loop ") || line == "loop {" {
            steps.push(CfgStepKind::Loop {
                kind: "loop".to_string(),
                cond: "unbounded_guard".to_string(),
            });
        } else if line.starts_with("fail ") || line == "fail;" || line.contains("fail(") {
            let reason = line.trim_end_matches(';').to_string();
            steps.push(CfgStepKind::Fail { reason });
        } else if let Some(rest) = line.strip_prefix("handle ") {
            let target = take_ident(rest).unwrap_or_else(|| "Effect".to_string());
            steps.push(CfgStepKind::Call {
                target: format!("handle {target}"),
            });
        }

        i += 1;
    }

    ParsedFunction {
        name: name.to_string(),
        is_pub,
        effects,
        steps,
        uses_checked_math,
    }
}

// ============================================================================
// Diagram 1: UML State Machine Diagram
// ============================================================================

fn build_uml_state_machine(project_name: &str, model: &BehaviorModel) -> BehaviorDiagramArtifact {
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

// ============================================================================
// Diagram 2: Sequence Diagram
// ============================================================================

fn build_sequence_diagram(project_name: &str, model: &BehaviorModel) -> BehaviorDiagramArtifact {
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

// ============================================================================
// Diagram 3: Control Flow Graph (CFG) & Decision Tree
// ============================================================================

fn build_control_flow_graph(project_name: &str, model: &BehaviorModel) -> BehaviorDiagramArtifact {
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

// ============================================================================
// Diagram 4: Petri Net Model (PNML XML + Place/Transition Graph)
// ============================================================================

fn build_petri_net_model(project_name: &str, model: &BehaviorModel) -> BehaviorDiagramArtifact {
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

// ============================================================================
// Diagram 5: Saga & 4-Way Outcome Recovery Flow Diagram
// ============================================================================

fn build_saga_outcome_recovery(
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

// ============================================================================
// Canonical Fallbacks & Parsing/Escaping Helpers
// ============================================================================

fn canonical_fallback_design(project_name: &str) -> ParsedDesign {
    ParsedDesign {
        name: format!("{}_SM", sanitize_id(project_name)),
        states: vec![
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
        ],
        transitions: vec![ParsedTransition {
            cmd_name: "Transfer".to_string(),
            params: "amount: Int".to_string(),
            guard: Some("amount > 0 && from_bal >= amount".to_string()),
            updates: vec![
                ("from_bal".to_string(), "from_bal -? amount".to_string()),
                ("to_bal".to_string(), "to_bal +? amount".to_string()),
            ],
            debits: vec!["from_bal".to_string()],
            credits: vec!["to_bal".to_string()],
            uses_checked_math: true,
            has_fail: false,
        }],
        must_invariants: vec!["from_bal >= 0".to_string(), "to_bal >= 0".to_string()],
        conserves_invariants: vec!["from_bal + to_bal".to_string()],
    }
}

fn canonical_fallback_function() -> ParsedFunction {
    ParsedFunction {
        name: "main".to_string(),
        is_pub: true,
        effects: Vec::new(),
        steps: vec![
            CfgStepKind::Branch {
                cond: "valid_input".to_string(),
                has_else: true,
            },
            CfgStepKind::Match {
                scrutinee: "outcome".to_string(),
                arms: vec![
                    "Ok(v)".to_string(),
                    "Fail(e)".to_string(),
                    "Cancel".to_string(),
                    "Halt".to_string(),
                ],
            },
        ],
        uses_checked_math: true,
    }
}

fn strip_line_comment(line: &str) -> &str {
    match line.split_once("//") {
        Some((before, _)) => before,
        None => line,
    }
}

fn take_ident(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    let ident: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if ident.is_empty() { None } else { Some(ident) }
}

fn extract_between_parens(s: &str) -> Option<String> {
    let start = s.find('(')?;
    let rest = &s[start + 1..];
    let end = rest.find(')')?;
    Some(rest[..end].trim().to_string())
}

fn extract_when_guard(s: &str) -> Option<String> {
    let pos = s.find("when ")?;
    let after = &s[pos + 5..];
    let guard = after.split('{').next()?.trim();
    if guard.is_empty() {
        None
    } else {
        Some(guard.to_string())
    }
}

fn extract_with_effects(line: &str) -> Vec<String> {
    let Some(pos) = line.find(" with ") else {
        return Vec::new();
    };
    let after = &line[pos + 6..];
    let head = after.split('{').next().unwrap_or("").trim();
    let cleaned = head.trim_matches(|c| c == '(' || c == ')');
    cleaned
        .split(',')
        .filter_map(|part| take_ident(part.trim()))
        .collect()
}

fn split_assignment(line: &str) -> Option<(&str, &str)> {
    // Avoid matching `==`, `!=`, `<=`, `>=`, `=>`
    let bytes = line.as_bytes();
    for idx in 0..bytes.len() {
        if bytes[idx] == b'=' {
            let prev = if idx > 0 { bytes[idx - 1] } else { b' ' };
            let next = if idx + 1 < bytes.len() {
                bytes[idx + 1]
            } else {
                b' '
            };
            if prev != b'='
                && prev != b'!'
                && prev != b'<'
                && prev != b'>'
                && next != b'='
                && next != b'>'
            {
                return Some((&line[..idx], &line[idx + 1..]));
            }
        }
    }
    None
}

fn count_brace_delta(s: &str) -> i32 {
    let mut delta: i32 = 0;
    for ch in s.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

fn collect_braced_block(lines: &[&str], start_idx: usize) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut i = start_idx;

    while i < lines.len() {
        let stripped = strip_line_comment(lines[i]);
        let d = count_brace_delta(stripped);
        if stripped.contains('{') {
            opened = true;
        }
        depth += d;
        if i > start_idx {
            out.push(lines[i].to_string());
        }
        i += 1;
        if opened && depth <= 0 {
            break;
        }
    }
    (out, i)
}

fn collect_braced_strings(lines: &[String], start_idx: usize) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut i = start_idx;

    while i < lines.len() {
        let stripped = strip_line_comment(&lines[i]);
        let d = count_brace_delta(stripped);
        if stripped.contains('{') {
            opened = true;
        }
        depth += d;
        if i > start_idx {
            out.push(lines[i].clone());
        }
        i += 1;
        if opened && depth <= 0 {
            break;
        }
    }
    (out, i)
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        return "node".to_string();
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "n_");
    }
    out
}

fn escape_mermaid(s: &str) -> String {
    s.replace('"', "'")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "")
        .replace('\n', " ")
}

fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn escape_puml(s: &str) -> String {
    s.replace('"', "'").replace('\r', "").replace('\n', " ")
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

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
}
