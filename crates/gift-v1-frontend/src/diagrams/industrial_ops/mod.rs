//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! `diagrams_industrial_ops`: Standalone deterministic Industrial MBSE, Automation,
//! Supply-Chain & Production Operations diagram and standard artifact projector
//! for Pure Unified Gift v1.0.
//!
//! Generates 4 world-standard engineering artifacts in a single deterministic pass
//! using pure Rust 2024 `std` (zero unsafe code, zero hash-randomized maps):
//!
//!   **SysML v2 Textual Model & Block/State Graph** (`sysml_v2_mbse`)
//!
//!   **PLCopen XML (IEC 61131-3 SFC & ST)** (`plcopen_iec61131_sfc`)
//!
//!   **CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph** (`cyclonedx_slsa_sbom`)
//!
//!   **Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology** (`prod_observability_sigterm`)


use std::collections::{BTreeMap, BTreeSet};

mod cyclonedx_slsa;
mod observability_sigterm;
mod parser;
mod plcopen_xml;
mod render_helpers;
mod sysml_v2;
#[cfg(test)]
mod tests;

/// A single deterministic Industrial MBSE / Automation / Supply-Chain / Ops artifact
/// containing structured graph data, Mermaid, Graphviz DOT, and a domain-standard
/// machine-readable export format (SysML v2, PLCopen XML, CycloneDX 1.5 JSON, or
/// OpenTelemetry/SIGTERM Runbook JSON).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndustrialOpsArtifact {
    pub id: String,
    pub title: String,
    pub purpose: String,
    /// `(node_id, label, category_or_stereotype, style_hint)`
    pub nodes: Vec<(String, String, String, String)>,
    /// `(from_id, to_id, edge_label, is_dashed)`
    pub edges: Vec<(String, String, String, bool)>,
    pub mermaid: String,
    pub dot: String,
    pub extra_format_name: String,
    pub extra_format_ext: String,
    pub extra_format_body: String,
}

#[derive(Debug, Clone)]
struct ParsedDesign {
    name: String,
    module_name: String,
    states: Vec<(String, String)>,
    events: Vec<ParsedEvent>,
    invariants: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedEvent {
    name: String,
    from_state: Option<String>,
    to_state: Option<String>,
    guard: Option<String>,
}

#[derive(Debug, Clone)]
struct ParsedFunction {
    name: String,
    module_name: String,
    zone: &'static str,
    effects: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedModule {
    name: String,
    path: String,
    sha256: String,
    imports: BTreeSet<String>,
    has_secret: bool,
}

#[derive(Debug, Clone)]
struct ParsedManifest {
    package_name: String,
    package_version: String,
    workspace_members: Vec<String>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct ParsedProject {
    project_name: String,
    manifest: ParsedManifest,
    modules: Vec<ParsedModule>,
    designs: Vec<ParsedDesign>,
    functions: Vec<ParsedFunction>,
    extern_adapters: BTreeSet<String>,
    all_secrets_present: bool,
}

/// Generates all 4 deterministic Industrial MBSE, Automation, Supply-Chain, and
/// Production Operations artifacts from a map of `(relative_path -> gift_source)`
/// and an optional `gift.toml` manifest string.
pub fn generate_industrial_ops_diagrams(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
) -> Vec<IndustrialOpsArtifact> {
    let parsed = parser::parse_project(project_name, gift_files, gift_toml);

    vec![
        sysml_v2::build_sysml_v2_artifact(&parsed),
        plcopen_xml::build_plcopen_xml_artifact(&parsed),
        cyclonedx_slsa::build_cyclonedx_slsa_artifact(&parsed),
        observability_sigterm::build_observability_sigterm_artifact(&parsed),
    ]
}
