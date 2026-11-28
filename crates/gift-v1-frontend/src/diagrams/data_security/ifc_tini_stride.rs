//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use super::parser::ParsedProject;
use super::{DataSecDiagramArtifact, escape_dot, escape_mermaid, push_line, sanitize_id};

// ============================================================================
// Diagram 2: Information Flow & Threat Model Diagram (IFC / TINI / STRIDE)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IfcClass {
    HighSecret,
    IngressTaint,
    SanitizerGate,
    LowPublic,
}

fn classify_ifc_symbol(name: &str, text: &str) -> IfcClass {
    let combined = format!("{} {}", name, text).to_ascii_lowercase();
    if combined.contains("secret")
        || combined.contains("private")
        || combined.contains("password")
        || combined.contains("credential")
        || combined.contains("token")
        || combined.contains("signing_key")
        || combined.contains("high_label")
    {
        IfcClass::HighSecret
    } else if combined.contains("sanitize")
        || combined.contains("validate")
        || combined.contains("redact")
        || combined.contains("declassify")
        || combined.contains("verify")
        || combined.contains("guard")
        || combined.contains("check")
    {
        IfcClass::SanitizerGate
    } else if combined.contains("taint")
        || combined.contains("ingress")
        || combined.contains("ffi")
        || combined.contains("host")
        || combined.contains("untrusted")
        || combined.contains("request")
        || combined.contains("net")
        || combined.contains("http")
        || combined.contains("input")
    {
        IfcClass::IngressTaint
    } else {
        IfcClass::LowPublic
    }
}

pub(super) fn build_ifc_tini_stride_diagram(
    project_name: &str,
    parsed: &ParsedProject,
) -> DataSecDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();

    // Canonical lattice & boundary anchor nodes
    let anchor_defs = [
        (
            "lattice_high",
            "High / Secret Lattice",
            "high_secret",
            "TINI=Confidential; STRIDE=Information Disclosure",
        ),
        (
            "ingress_taint",
            "Ingress Taint Boundary (Zone C)",
            "ingress_taint",
            "TINI=Untrusted; STRIDE=Spoofing/Tampering",
        ),
        (
            "sanitizer_gate",
            "Typed Sanitizer & Declassify Gate",
            "sanitizer",
            "TINI=Endorsement/Redaction; STRIDE=Elevation Control",
        ),
        (
            "lattice_low",
            "Low / Public Clean Boundary (Zone A)",
            "low_public",
            "TINI=Observable; STRIDE=Repudiation/DoS Checked",
        ),
    ];

    for (id, label, group, meta) in anchor_defs {
        nodes.push((
            id.to_string(),
            label.to_string(),
            group.to_string(),
            meta.to_string(),
        ));
    }

    // Canonical safe flow edges
    edges.push((
        "ingress_taint".to_string(),
        "sanitizer_gate".to_string(),
        "tainted_ingress [T]".to_string(),
        true,
    ));
    edges.push((
        "sanitizer_gate".to_string(),
        "lattice_low".to_string(),
        "clean_endorsed [Low]".to_string(),
        false,
    ));
    edges.push((
        "lattice_high".to_string(),
        "sanitizer_gate".to_string(),
        "explicit_redact_gate [High->Clean]".to_string(),
        true,
    ));

    let mut fn_classes: BTreeMap<String, IfcClass> = BTreeMap::new();
    let mut stride_rows: Vec<(String, String, String, String)> = Vec::new();

    for func in &parsed.functions {
        let body_joined = func.body_lines.join(" ");
        let param_joined = func
            .params
            .iter()
            .map(|(p, t)| format!("{p}:{t}"))
            .collect::<Vec<_>>()
            .join(" ");
        let cls = classify_ifc_symbol(&func.name, &format!("{param_joined} {body_joined}"));
        fn_classes.insert(func.name.clone(), cls);

        let fid = sanitize_id(&format!("ifc_fn_{}", func.name));
        let (group, lattice_tag, stride_cat, anchor, critical) = match cls {
            IfcClass::HighSecret => (
                "high_secret",
                "High/Secret",
                "I: Information Disclosure",
                "lattice_high",
                true,
            ),
            IfcClass::IngressTaint => (
                "ingress_taint",
                "Ingress/Tainted",
                "S/T: Spoofing & Tampering",
                "ingress_taint",
                true,
            ),
            IfcClass::SanitizerGate => (
                "sanitizer",
                "Sanitizer/Gate",
                "E: Elevation & Endorsement Gate",
                "sanitizer_gate",
                false,
            ),
            IfcClass::LowPublic => (
                "low_public",
                "Low/Public",
                "R/D: Audit & Resource Bounded",
                "lattice_low",
                false,
            ),
        };

        nodes.push((
            fid.clone(),
            format!("fn {} [{}]", func.name, lattice_tag),
            group.to_string(),
            format!("file={}; stride={}", func.file, stride_cat),
        ));
        edges.push((
            anchor.to_string(),
            fid.clone(),
            format!("member ({lattice_tag})"),
            critical,
        ));
        stride_rows.push((
            func.name.clone(),
            lattice_tag.to_string(),
            stride_cat.to_string(),
            if critical {
                "GUARDED_BOUNDARY"
            } else {
                "CLEAN_FLOW"
            }
            .to_string(),
        ));
    }

    // Model inter-function IFC flows and flag TINI violations (High -> Low or Taint -> Low without sanitizer).
    for func in &parsed.functions {
        let src_id = sanitize_id(&format!("ifc_fn_{}", func.name));
        let src_cls = fn_classes
            .get(&func.name)
            .copied()
            .unwrap_or(IfcClass::LowPublic);

        for callee in &func.calls {
            if callee == &func.name {
                continue;
            }
            let dst_id = sanitize_id(&format!("ifc_fn_{callee}"));
            let dst_cls = fn_classes
                .get(callee)
                .copied()
                .unwrap_or(IfcClass::LowPublic);

            let (label, is_alert) = match (src_cls, dst_cls) {
                (IfcClass::HighSecret, IfcClass::LowPublic) => {
                    ("TINI_ALERT: High->Low (requires redact)", true)
                }
                (IfcClass::IngressTaint, IfcClass::LowPublic) => {
                    ("TAINT_ALERT: Unsanitized->Clean", true)
                }
                (IfcClass::IngressTaint, IfcClass::SanitizerGate) => ("taint->sanitize", false),
                (IfcClass::SanitizerGate, IfcClass::LowPublic) => ("sanitized->clean", false),
                (IfcClass::HighSecret, IfcClass::SanitizerGate) => ("secret->declassify", false),
                _ => ("lattice_flow", false),
            };
            edges.push((src_id.clone(), dst_id, label.to_string(), is_alert));
        }
    }

    // Render Mermaid flowchart
    let mut mmd = String::new();
    push_line(&mut mmd, "flowchart LR");
    push_line(
        &mut mmd,
        "    subgraph HIGH[\"High / Secret Lattice (TINI)\"]",
    );
    for (id, label, group, _) in &nodes {
        if group == "high_secret" {
            push_line(
                &mut mmd,
                &format!("        {id}[\"{}\"]", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    push_line(&mut mmd, "    subgraph TAINT[\"Ingress Taint Boundary\"]");
    for (id, label, group, _) in &nodes {
        if group == "ingress_taint" {
            push_line(
                &mut mmd,
                &format!("        {id}[\"{}\"]", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    push_line(
        &mut mmd,
        "    subgraph SANITIZE[\"Sanitizer & Declassify Gate\"]",
    );
    for (id, label, group, _) in &nodes {
        if group == "sanitizer" {
            push_line(
                &mut mmd,
                &format!("        {id}{{\"{}\"}}", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    push_line(
        &mut mmd,
        "    subgraph LOW[\"Low / Public Clean Boundary\"]",
    );
    for (id, label, group, _) in &nodes {
        if group == "low_public" {
            push_line(
                &mut mmd,
                &format!("        {id}[\"{}\"]", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    for (from, to, label, critical) in &edges {
        let arrow = if *critical { "-.->" } else { "-->" };
        push_line(
            &mut mmd,
            &format!("    {from} {arrow}|\"{}\"| {to}", escape_mermaid(label)),
        );
    }

    // Render Graphviz DOT
    let mut dot = String::new();
    push_line(
        &mut dot,
        &format!("digraph ifc_tini_stride_{} {{", sanitize_id(project_name)),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(
        &mut dot,
        "  node [shape=box, style=filled, fontname=\"Helvetica\"];",
    );
    for (id, label, group, _) in &nodes {
        let fill = match group.as_str() {
            "high_secret" => "#fdecec",
            "ingress_taint" => "#fff4e5",
            "sanitizer" => "#e8f4fd",
            _ => "#e8f8ee",
        };
        push_line(
            &mut dot,
            &format!(
                "  {id} [label=\"{}\", fillcolor=\"{fill}\"];",
                escape_dot(label)
            ),
        );
    }
    for (from, to, label, critical) in &edges {
        let style = if *critical {
            ", style=dashed, color=\"#cf222e\""
        } else {
            ", color=\"#1a7f37\""
        };
        push_line(
            &mut dot,
            &format!("  {from} -> {to} [label=\"{}\"{style}];", escape_dot(label)),
        );
    }
    push_line(&mut dot, "}");

    // Render STRIDE / TINI Matrix Markdown
    let mut matrix = String::new();
    push_line(
        &mut matrix,
        &format!("# IFC / TINI / STRIDE Threat Matrix — {project_name}"),
    );
    push_line(
        &mut matrix,
        "| Symbol | Lattice Level | STRIDE Threat Surface | Status |",
    );
    push_line(&mut matrix, "| :--- | :--- | :--- | :--- |");
    if stride_rows.is_empty() {
        push_line(
            &mut matrix,
            "| core_boundary | Low/Public | TINI Non-Interference Baseline | CLEAN_FLOW |",
        );
    } else {
        for (sym, lat, stride, status) in &stride_rows {
            push_line(
                &mut matrix,
                &format!("| {sym} | {lat} | {stride} | {status} |"),
            );
        }
    }

    DataSecDiagramArtifact {
        id: "ifc_tini_stride".to_string(),
        title: format!("Information Flow & Threat Model Diagram (IFC / TINI / STRIDE) — {project_name}"),
        purpose: "Enforces High/Secret vs Low/Public non-interference (TINI), tracks Ingress Taint -> Sanitizer -> Clean boundaries, and maps STRIDE threat surfaces.".to_string(),
        nodes,
        edges,
        heatmap_bars: Vec::new(),
        redline_val: 0,
        redline_label: String::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "stride_matrix_md".to_string(),
        extra_format_body: matrix,
    }
}

