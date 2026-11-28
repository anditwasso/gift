//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! `diagrams_data_security`: Standalone deterministic generator for 5 world-standard
//! Data, Memory, Security & Verification Engineering Diagrams for Pure Unified Gift v1.0:
//!
//!
//!   **Entity-Relationship Diagram (ERD) & Schema Epoch Evolution** (`erd_schema_epoch`)
//!
//!   **Information Flow & Threat Model Diagram (IFC / TINI / STRIDE)** (`ifc_tini_stride`)
//!
//!   **Ownership & MVS-2A Borrow Lifetime Graph** (`mvs2a_borrow_lifetime`)
//!
//!   **Wall 2 Formal Proof Dependency DAG (`GFC1`)** (`wall2_gfc1_proof_dag`)
//!
//!   **Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap** (`stack_redline_fuel_heatmap`)
//!
//! Pure Rust 2024 `std`-only module: zero `unsafe`, zero `HashMap`/`HashSet`,
//! deterministic `BTreeMap`/`BTreeSet` ordering across all platforms.

use std::collections::BTreeMap;

mod erd_schema_epoch;
mod ifc_tini_stride;
mod mvs2a_borrow_lifetime;
mod parser;
mod stack_redline_fuel_heatmap;
mod wall2_gfc1_proof_dag;

#[cfg(test)]
mod tests;

use erd_schema_epoch::build_erd_schema_epoch_diagram;
use ifc_tini_stride::build_ifc_tini_stride_diagram;
use mvs2a_borrow_lifetime::build_mvs2a_borrow_lifetime_diagram;
use parser::parse_gift_project;
use stack_redline_fuel_heatmap::build_stack_redline_fuel_heatmap_diagram;
use wall2_gfc1_proof_dag::build_wall2_gfc1_proof_dag_diagram;

/// Default embedded (`core_m0`) target-derived stack budget in bytes (`16_384` B = 16 KiB).
pub const DEFAULT_TARGET_STACK_BUDGET_BYTES: u64 = 16_384;

/// Returns the default target-derived stack budget (`16_384` B for embedded `core_m0` tier).
pub const fn default_target_stack_budget() -> u64 {
    DEFAULT_TARGET_STACK_BUDGET_BYTES
}

/// Backward-compatible alias for [`DEFAULT_TARGET_STACK_BUDGET_BYTES`].
pub const STACK_REDLINE_BYTES: u64 = DEFAULT_TARGET_STACK_BUDGET_BYTES;

/// A single generated Data, Memory, Security, or Verification diagram artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSecDiagramArtifact {
    pub id: String,
    pub title: String,
    pub purpose: String,
    /// `(node_id, display_label, category_group, detail_metadata)`
    pub nodes: Vec<(String, String, String, String)>,
    /// `(from_node_id, to_node_id, edge_label, is_critical_or_dashed)`
    pub edges: Vec<(String, String, String, bool)>,
    /// `(function_label, stack_bytes, fuel_cost)` — populated for the stack/fuel heatmap.
    pub heatmap_bars: Vec<(String, u64, u64)>,
    pub redline_val: u64,
    pub redline_label: String,
    pub mermaid: String,
    pub dot: String,
    pub extra_format_name: String,
    pub extra_format_body: String,
}

/// Generate all 5 deterministic Data, Memory, Security & Verification engineering diagrams
/// from a deterministic map of `(relative_path -> gift_source_text)`, using the default
/// embedded target-derived stack budget ([`default_target_stack_budget`]).
pub fn generate_data_security_diagrams(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
) -> Vec<DataSecDiagramArtifact> {
    generate_data_security_diagrams_with_stack_budget(
        project_name,
        gift_files,
        default_target_stack_budget(),
    )
}

/// Generate all 5 deterministic Data, Memory, Security & Verification engineering diagrams
/// with an explicit target-derived stack bound (`<= thread_stack/4`).
pub fn generate_data_security_diagrams_with_stack_budget(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    target_stack_budget: u64,
) -> Vec<DataSecDiagramArtifact> {
    let project_label = if project_name.trim().is_empty() {
        "gift_project"
    } else {
        project_name.trim()
    };
    let budget = if target_stack_budget == 0 {
        default_target_stack_budget()
    } else {
        target_stack_budget
    };
    let parsed = parse_gift_project(gift_files);

    vec![
        build_erd_schema_epoch_diagram(project_label, &parsed),
        build_ifc_tini_stride_diagram(project_label, &parsed),
        build_mvs2a_borrow_lifetime_diagram(project_label, &parsed),
        build_wall2_gfc1_proof_dag_diagram(project_label, &parsed),
        build_stack_redline_fuel_heatmap_diagram(project_label, &parsed, budget),
    ]
}

// ============================================================================
// Formatting & Sanitization Helpers
// ============================================================================

fn push_line(buf: &mut String, line: &str) {
    buf.push_str(line);
    buf.push('\n');
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "n_");
    }
    if matches!(
        out.as_str(),
        "end" | "graph" | "subgraph" | "node" | "edge" | "digraph" | "class" | "style"
    ) {
        out.push_str("_node");
    }
    out
}

fn sanitize_erd_type(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "any".to_string()
    } else {
        out
    }
}

fn escape_mermaid(raw: &str) -> String {
    raw.replace('\n', " ").replace('\r', "").replace('"', "'")
}

fn escape_dot(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}

