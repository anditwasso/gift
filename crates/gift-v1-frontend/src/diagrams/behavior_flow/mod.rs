//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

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


use std::collections::BTreeMap;

mod control_flow_graph;
mod extractor;
mod helpers;
mod petri_net;
mod saga_recovery;
mod sequence_diagram;
mod uml_state_machine;

#[cfg(test)]
mod tests;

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
    let model = extractor::extract_behavior_model(gift_files);

    vec![
        uml_state_machine::build_uml_state_machine(clean_project, &model),
        sequence_diagram::build_sequence_diagram(clean_project, &model),
        control_flow_graph::build_control_flow_graph(clean_project, &model),
        petri_net::build_petri_net_model(clean_project, &model),
        saga_recovery::build_saga_outcome_recovery(clean_project, &model),
    ]
}
