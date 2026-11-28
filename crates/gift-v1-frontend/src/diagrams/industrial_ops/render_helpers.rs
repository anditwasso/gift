//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use sha2::Digest as _;

// ---------------------------------------------------------------------------
// Deterministic Graph Renderers (Mermaid & Graphviz DOT)
// ---------------------------------------------------------------------------

pub(super) fn map_to_node_vec(
    nodes: &BTreeMap<String, (String, String, String)>,
) -> Vec<(String, String, String, String)> {
    nodes
        .iter()
        .map(|(id, (label, cat, style))| (id.clone(), label.clone(), cat.clone(), style.clone()))
        .collect()
}

pub(super) fn render_mermaid(
    direction: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "flowchart {direction}");
    for (id, label, cat, _style) in nodes {
        let escaped = escape_mermaid(label);
        match cat.as_str() {
            "requirement_def" | "constraint_def" | "constraint" => {
                let _ = writeln!(out, "    {id}{{\"{escaped}\"}}");
            }
            "state" | "initial_step" | "step" | "drain_state" | "drain_exit_ok" => {
                let _ = writeln!(out, "    {id}([\"{escaped}\"])");
            }
            "telemetry" | "slsa_attestation" => {
                let _ = writeln!(out, "    {id}[(\"{escaped}\")]");
            }
            _ => {
                let _ = writeln!(out, "    {id}[\"{escaped}\"]");
            }
        }
    }
    for (from, to, label, is_dashed) in edges {
        let escaped = escape_mermaid(label);
        if *is_dashed {
            let _ = writeln!(out, "    {from} -. \"{escaped}\" .-> {to}");
        } else {
            let _ = writeln!(out, "    {from} -- \"{escaped}\" --> {to}");
        }
    }
    out
}

pub(super) fn render_dot(
    graph_name: &str,
    rankdir: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "digraph {graph_name} {{");
    let _ = writeln!(out, "  rankdir={rankdir};");
    let _ = writeln!(out, "  node [fontname=\"Helvetica\", fontsize=10];");
    let _ = writeln!(out, "  edge [fontname=\"Helvetica\", fontsize=9];");
    for (id, label, cat, _style) in nodes {
        let shape = match cat.as_str() {
            "requirement_def" | "constraint_def" | "constraint" => "note",
            "state" | "initial_step" | "step" | "drain_state" => "Mrecord",
            "transition" | "drain_signal" => "diamond",
            "telemetry" | "slsa_attestation" => "cylinder",
            _ => "box",
        };
        let _ = writeln!(
            out,
            "  {id} [label=\"{}\", shape={shape}];",
            escape_dot(label)
        );
    }
    for (from, to, label, is_dashed) in edges {
        let style = if *is_dashed { "dashed" } else { "solid" };
        let _ = writeln!(
            out,
            "  {from} -> {to} [label=\"{}\", style={style}];",
            escape_dot(label)
        );
    }
    let _ = writeln!(out, "}}");
    out
}

// ---------------------------------------------------------------------------
// Language & Format Helpers
// ---------------------------------------------------------------------------

pub(super) fn sanitize_sysml_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "Item".to_string()
    } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("N_{trimmed}")
    } else {
        trimmed
    }
}

pub(super) fn sanitize_purl_segment(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() {
        "unknown".to_string()
    } else {
        out
    }
}

pub(super) fn map_gift_type_to_sysml(gift_ty: &str) -> &'static str {
    let t = gift_ty.trim();
    if t.starts_with("bool") || t == "Bool" {
        "Boolean"
    } else if t.starts_with('f') || t.contains("Decimal") || t.contains("Real") {
        "Real"
    } else if t.contains("Str") || t.contains("String") {
        "String"
    } else {
        "Integer"
    }
}

pub(super) fn map_gift_type_to_iec(gift_ty: &str) -> &'static str {
    let t = gift_ty.trim();
    if t.starts_with("bool") || t == "Bool" {
        "BOOL"
    } else if t == "i64" || t == "u64" {
        "LINT"
    } else if t.starts_with('f') || t.contains("Decimal") || t.contains("Real") {
        "LREAL"
    } else if t.contains("Str") || t.contains("String") {
        "STRING"
    } else {
        "DINT"
    }
}

pub(super) fn translate_guard_to_st(guard: &str) -> String {
    // Converts Gift boolean/comparison operators to IEC 61131-3 Structured Text
    let mut st = guard.trim().to_string();
    st = st.replace("&&", " AND ");
    st = st.replace("||", " OR ");
    st = st.replace("!=", " <> ");
    st = st.replace("==", " = ");
    // Convert unary `!ident` to `NOT ident` while avoiding `<>`
    let mut result = String::with_capacity(st.len() + 8);
    let chars: Vec<char> = st.chars().collect();
    let mut idx = 0;
    while idx < chars.len() {
        if chars[idx] == '!' {
            result.push_str("NOT ");
        } else {
            result.push(chars[idx]);
        }
        idx += 1;
    }
    // Collapse redundant spaces deterministically
    result.split_whitespace().collect::<Vec<&str>>().join(" ")
}

pub(super) fn truncate_label(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

pub(super) fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn escape_mermaid(s: &str) -> String {
    s.replace('"', "'").replace('\n', " ")
}

fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

// ---------------------------------------------------------------------------
// Pure-std FIPS 180-4 SHA-256 & Deterministic UUID Formatting
// ---------------------------------------------------------------------------

pub(super) fn sha256_hex(input: &[u8]) -> String {
    let digest = sha2::Sha256::digest(input);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

pub(super) fn format_deterministic_uuid(sha_hex: &str) -> String {
    // Format first 32 hex chars as an RFC 4122 v5-shaped UUID
    let h = if sha_hex.len() >= 32 {
        sha_hex
    } else {
        "00000000000000000000000000000000"
    };
    format!(
        "{}-{}-5{}-8{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

