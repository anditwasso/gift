// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `graph_projector`: Master One-Command 24-Diagram Engineering Atlas Projector for Gift v1.0.
//!
//! Unifies all 6 orthogonal engineering projection axes into a single deterministic command:
//!
//!   Architecture & Structure (4 diagrams: C4 Context/Container, Module DAG, Zone Topology, Domain Class Hierarchy)
//!
//!   Behavior, Protocol & Concurrency (5 diagrams: UML State Machine, Sequence, CFG, Petri Net/PNML, Saga 4-Way Recovery)
//!
//!   Data, Memory & Security (5 diagrams: ERD + Schema Evolution, IFC/STRIDE Threat Model, MVS-2A Borrow Lifetime, Wall 2 GFC1 Proof DAG, Target-Derived Stack Bound & Fuel Heatmap)
//!
//!   Industrial MBSE & Automation (2 diagrams: SysML v2 Model, IEC 61131-3 PLCopen XML SFC/ST)
//!
//!   Supply-Chain & Production Ops (2 diagrams: CycloneDX 1.5 SBOM + SLSA Provenance, Observability & SIGTERM Drain)
//!
//!   Classic Enterprise Engineering Views (6 diagrams: DFD Data Flow, BPMN 2.0 Swimlane, Call Graph, Fault Tree FTA, Event Storming, Component/Service Mesh)
//!
//! Wheel-First SVG Rendering:
//!
//!   Uses real Graphviz (`dot -Tsvg`) when installed on `PATH` for layered topologies
//!
//!   Uses built-in `#![forbid(unsafe_code)]` deterministic SVG renderer for Sequence diagrams,
//!   Target-Derived Stack Bound Heatmaps, and offline zero-dependency fallback.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

use crate::atlas_composer::{
    AtlasDiagramCard, compose_master_html_atlas, compose_master_json_index,
};
use crate::diagrams_arch_c4::generate_arch_diagrams;
use crate::diagrams_behavior_flow::generate_behavior_diagrams;
use crate::diagrams_data_security::{
    default_target_stack_budget, generate_data_security_diagrams_with_stack_budget,
};
use crate::diagrams_enterprise_extra::generate_enterprise_extra_diagrams;
use crate::diagrams_industrial_ops::generate_industrial_ops_diagrams;
use crate::svg_layout_engine::{
    SvgEdge, SvgNode, render_bar_heatmap_svg, render_layered_svg, render_sequence_svg,
};

/// A single node in a projected engineering graph (kept for backward compatibility).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub group: String,
}

/// A directed edge in a projected engineering graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub label: String,
}

/// A single named engineering diagram summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineeringDiagram {
    pub id: String,
    pub title: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

/// Complete multi-view engineering graph projection bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineeringGraphBundle {
    pub project_name: String,
    pub files_scanned: usize,
    pub diagrams: Vec<EngineeringDiagram>,
}

/// Deterministic projection output rendered into ALL 24 diagrams + multi-standard exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedArtifacts {
    pub bundle: EngineeringGraphBundle,
    pub cards: Vec<AtlasDiagramCard>,
    pub mermaid_bundle: String,
    pub dot_bundle: String,
    pub json_summary: String,
    pub html_atlas: String,
    pub extra_files: BTreeMap<String, String>,
    pub used_graphviz_wheel: bool,
}

fn try_render_graphviz_svg(dot_src: &str) -> Option<String> {
    let mut child = Command::new("dot")
        .arg("-Tsvg")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(stdin) = child.stdin.as_mut()
        && stdin.write_all(dot_src.as_bytes()).is_err()
    {
        return None;
    }
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8(output.stdout).ok()?;
    raw.find("<svg").map(|pos| raw[pos..].to_string())
}

fn tuples_to_svg_nodes(raw: &[(String, String, String, String)]) -> Vec<SvgNode> {
    raw.iter()
        .map(|(id, label, sublabel, group)| SvgNode {
            id: id.clone(),
            label: label.clone(),
            sublabel: sublabel.clone(),
            group: group.clone(),
        })
        .collect()
}

fn tuples_to_svg_edges(raw: &[(String, String, String, bool)]) -> Vec<SvgEdge> {
    raw.iter()
        .map(|(from, to, label, dashed)| SvgEdge {
            from: from.clone(),
            to: to.clone(),
            label: label.clone(),
            dashed: *dashed,
        })
        .collect()
}

fn render_graph_svg_wheel_first(
    title: &str,
    dot_src: &str,
    raw_nodes: &[(String, String, String, String)],
    raw_edges: &[(String, String, String, bool)],
    used_graphviz: &mut bool,
) -> String {
    if let Some(svg) = try_render_graphviz_svg(dot_src) {
        *used_graphviz = true;
        return svg;
    }
    let nodes = tuples_to_svg_nodes(raw_nodes);
    let edges = tuples_to_svg_edges(raw_edges);
    render_layered_svg(title, &nodes, &edges)
}

/// Project ALL 24 professional engineering diagrams across all 6 orthogonal axes
/// using the default embedded target-derived stack budget ([`default_target_stack_budget`]).
pub fn project_all_engineering_graphs(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
) -> ProjectedArtifacts {
    project_all_engineering_graphs_with_stack_budget(
        project_name,
        gift_files,
        gift_toml,
        default_target_stack_budget(),
    )
}

/// Project ALL 24 professional engineering diagrams across all 6 orthogonal axes
/// using an explicit target-derived stack bound (`<= thread_stack/4`).
pub fn project_all_engineering_graphs_with_stack_budget(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
    target_stack_budget: u64,
) -> ProjectedArtifacts {
    let mut cards: Vec<AtlasDiagramCard> = Vec::with_capacity(24);
    let mut diagrams: Vec<EngineeringDiagram> = Vec::with_capacity(24);
    let mut extra_files: BTreeMap<String, String> = BTreeMap::new();
    let mut used_graphviz_wheel = false;

    // 1. Architecture & Structure (4 diagrams)
    for d in generate_arch_diagrams(project_name, gift_files, gift_toml) {
        let svg = render_graph_svg_wheel_first(
            &d.title,
            &d.dot,
            &d.nodes,
            &d.edges,
            &mut used_graphviz_wheel,
        );
        if let Some(dsl) = &d.structurizr_dsl {
            extra_files.insert("c4_workspace.dsl".to_string(), dsl.clone());
        }
        diagrams.push(EngineeringDiagram {
            id: d.id.clone(),
            title: d.title.clone(),
            nodes: d
                .nodes
                .iter()
                .map(|(id, label, _, group)| GraphNode {
                    id: id.clone(),
                    label: label.clone(),
                    group: group.clone(),
                })
                .collect(),
            edges: d
                .edges
                .iter()
                .map(|(from, to, label, _)| GraphEdge {
                    from: from.clone(),
                    to: to.clone(),
                    label: label.clone(),
                })
                .collect(),
        });
        cards.push(AtlasDiagramCard {
            id: d.id,
            category: "1. Architecture & Structure".to_string(),
            title: d.title,
            purpose: d.purpose,
            node_count: d.nodes.len(),
            edge_count: d.edges.len(),
            svg,
            mermaid: d.mermaid,
            dot: d.dot,
            extra_format_name: if d.structurizr_dsl.is_some() {
                "Structurizr C4 DSL".to_string()
            } else {
                "PlantUML".to_string()
            },
            extra_format_body: d.structurizr_dsl.unwrap_or(d.plantuml),
        });
    }

    // 2. Behavior, Protocol & Concurrency (5 diagrams)
    for d in generate_behavior_diagrams(project_name, gift_files) {
        let svg = if !d.sequence_actors.is_empty() {
            render_sequence_svg(&d.title, &d.sequence_actors, &d.sequence_msgs)
        } else {
            render_graph_svg_wheel_first(
                &d.title,
                &d.dot,
                &d.nodes,
                &d.edges,
                &mut used_graphviz_wheel,
            )
        };
        if d.extra_format_name.to_ascii_lowercase().contains("pnml") {
            extra_files.insert("petri_net.pnml".to_string(), d.extra_format_body.clone());
        }
        diagrams.push(EngineeringDiagram {
            id: d.id.clone(),
            title: d.title.clone(),
            nodes: d
                .nodes
                .iter()
                .map(|(id, label, _, group)| GraphNode {
                    id: id.clone(),
                    label: label.clone(),
                    group: group.clone(),
                })
                .collect(),
            edges: d
                .edges
                .iter()
                .map(|(from, to, label, _)| GraphEdge {
                    from: from.clone(),
                    to: to.clone(),
                    label: label.clone(),
                })
                .collect(),
        });
        cards.push(AtlasDiagramCard {
            id: d.id,
            category: "2. Behavior, Protocol & Concurrency".to_string(),
            title: d.title,
            purpose: d.purpose,
            node_count: d.nodes.len(),
            edge_count: d.edges.len(),
            svg,
            mermaid: d.mermaid,
            dot: d.dot,
            extra_format_name: d.extra_format_name,
            extra_format_body: d.extra_format_body,
        });
    }

    // 3. Data, Memory, Security & Verification (5 diagrams)
    for d in generate_data_security_diagrams_with_stack_budget(
        project_name,
        gift_files,
        target_stack_budget,
    ) {
        let svg = if !d.heatmap_bars.is_empty() {
            render_bar_heatmap_svg(&d.title, &d.heatmap_bars, &d.redline_label, d.redline_val)
        } else {
            render_graph_svg_wheel_first(
                &d.title,
                &d.dot,
                &d.nodes,
                &d.edges,
                &mut used_graphviz_wheel,
            )
        };
        diagrams.push(EngineeringDiagram {
            id: d.id.clone(),
            title: d.title.clone(),
            nodes: d
                .nodes
                .iter()
                .map(|(id, label, _, group)| GraphNode {
                    id: id.clone(),
                    label: label.clone(),
                    group: group.clone(),
                })
                .collect(),
            edges: d
                .edges
                .iter()
                .map(|(from, to, label, _)| GraphEdge {
                    from: from.clone(),
                    to: to.clone(),
                    label: label.clone(),
                })
                .collect(),
        });
        cards.push(AtlasDiagramCard {
            id: d.id,
            category: "3. Data, Memory & Security".to_string(),
            title: d.title,
            purpose: d.purpose,
            node_count: d.nodes.len(),
            edge_count: d.edges.len(),
            svg,
            mermaid: d.mermaid,
            dot: d.dot,
            extra_format_name: d.extra_format_name,
            extra_format_body: d.extra_format_body,
        });
    }

    // 4 & 5. Industrial MBSE / Automation & Supply-Chain / Ops (4 diagrams)
    for d in generate_industrial_ops_diagrams(project_name, gift_files, gift_toml) {
        let svg = render_graph_svg_wheel_first(
            &d.title,
            &d.dot,
            &d.nodes,
            &d.edges,
            &mut used_graphviz_wheel,
        );
        let filename = format!("{}.{}", d.id, d.extra_format_ext.trim_start_matches('.'));
        extra_files.insert(filename, d.extra_format_body.clone());
        let category = if d.id.contains("sysml") || d.id.contains("plcopen") {
            "4. Industrial MBSE & Automation".to_string()
        } else {
            "5. Supply-Chain & Production Ops".to_string()
        };
        diagrams.push(EngineeringDiagram {
            id: d.id.clone(),
            title: d.title.clone(),
            nodes: d
                .nodes
                .iter()
                .map(|(id, label, _, group)| GraphNode {
                    id: id.clone(),
                    label: label.clone(),
                    group: group.clone(),
                })
                .collect(),
            edges: d
                .edges
                .iter()
                .map(|(from, to, label, _)| GraphEdge {
                    from: from.clone(),
                    to: to.clone(),
                    label: label.clone(),
                })
                .collect(),
        });
        cards.push(AtlasDiagramCard {
            id: d.id,
            category,
            title: d.title,
            purpose: d.purpose,
            node_count: d.nodes.len(),
            edge_count: d.edges.len(),
            svg,
            mermaid: d.mermaid,
            dot: d.dot,
            extra_format_name: d.extra_format_name,
            extra_format_body: d.extra_format_body,
        });
    }

    // 6. Classic Enterprise Engineering Views (6 diagrams: DFD, BPMN Swimlane, Call Graph, FTA, Event Storming, Component Mesh)
    for d in generate_enterprise_extra_diagrams(project_name, gift_files) {
        let svg = render_graph_svg_wheel_first(
            &d.title,
            &d.dot,
            &d.nodes,
            &d.edges,
            &mut used_graphviz_wheel,
        );
        diagrams.push(EngineeringDiagram {
            id: d.id.clone(),
            title: d.title.clone(),
            nodes: d
                .nodes
                .iter()
                .map(|(id, label, _, group)| GraphNode {
                    id: id.clone(),
                    label: label.clone(),
                    group: group.clone(),
                })
                .collect(),
            edges: d
                .edges
                .iter()
                .map(|(from, to, label, _)| GraphEdge {
                    from: from.clone(),
                    to: to.clone(),
                    label: label.clone(),
                })
                .collect(),
        });
        cards.push(AtlasDiagramCard {
            id: d.id,
            category: "6. Enterprise Flows, Swimlanes & FTA".to_string(),
            title: d.title,
            purpose: d.purpose,
            node_count: d.nodes.len(),
            edge_count: d.edges.len(),
            svg,
            mermaid: d.mermaid,
            dot: d.dot,
            extra_format_name: d.extra_format_name,
            extra_format_body: d.extra_format_body,
        });
    }

    let mut mermaid_bundle =
        format!("# Gift v1.0 24-Diagram Engineering Atlas — {project_name}\n\n");
    let mut dot_bundle = String::new();
    for c in &cards {
        mermaid_bundle.push_str(&format!(
            "## {} (`{}`)\n\n```mermaid\n{}\n```\n\n",
            c.title,
            c.id,
            c.mermaid.trim()
        ));
        dot_bundle.push_str(c.dot.trim());
        dot_bundle.push_str("\n\n");
    }

    let html_atlas = compose_master_html_atlas(project_name, gift_files.len(), &cards);
    let json_summary = compose_master_json_index(project_name, gift_files.len(), &cards);

    let bundle = EngineeringGraphBundle {
        project_name: project_name.to_string(),
        files_scanned: gift_files.len(),
        diagrams,
    };

    ProjectedArtifacts {
        bundle,
        cards,
        mermaid_bundle,
        dot_bundle,
        json_summary,
        html_atlas,
        extra_files,
        used_graphviz_wheel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_all_24_engineering_diagrams_with_native_svg() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/vault.gift".to_string(),
            "module vault;\nuse std.collections;\ndesign Vault {\n    state balance: i64;\n    on Deposit(amt: i64) when amt > 0 { balance = balance + amt; }\n    spec conserves balance >= 0;\n}\nfn compute(x: i64) -> i64 { return x + 1; }\n".to_string(),
        );
        let toml = "[package]\nname = \"demo\"\nversion = \"1.0.0\"\n\n[workspace]\nmembers = [\"vault\"]\n";

        let proj = project_all_engineering_graphs("demo", &files, Some(toml));
        assert_eq!(proj.cards.len(), 24);
        assert!(proj.html_atlas.contains("<svg"));
        assert!(!proj.html_atlas.contains("<script"));
        assert!(proj.mermaid_bundle.contains("graph"));
        assert!(proj.dot_bundle.contains("digraph"));
    }
}
