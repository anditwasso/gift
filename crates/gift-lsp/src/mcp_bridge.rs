// SPDX-License-Identifier: MPL-2.0
//! AI-Native MCP (Model Context Protocol) JSON-RPC bridge for `giftc lsp` / `giftc mcp`.

use std::fmt::Write as _;

use crate::workspace_index::WorkspaceIndex;

/// Core MCP tools registered in `McpTool::ALL` for stdio server `tools/list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpTool {
    CheckDocument,
    HoverSymbol,
    GotoDefinition,
    Gfi2Summary,
}

impl McpTool {
    pub const ALL: [McpTool; 4] = [
        Self::CheckDocument,
        Self::HoverSymbol,
        Self::GotoDefinition,
        Self::Gfi2Summary,
    ];

    /// Returns the canonical `"gift.*"` MCP tool name for this variant.
    pub const fn name(self) -> &'static str {
        match self {
            Self::CheckDocument => "gift.check_document",
            Self::HoverSymbol => "gift.hover_symbol",
            Self::GotoDefinition => "gift.goto_definition",
            Self::Gfi2Summary => "gift.gfi2_summary",
        }
    }
}

/// Extended AI-native MCP tools for causal quadruple inspection and `decide` hole resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtendedMcpTool {
    InspectCausalQuadruple,
    ResolveDecideHole,
    InlayHints,
}

impl ExtendedMcpTool {
    pub const ALL: [ExtendedMcpTool; 3] = [
        Self::InspectCausalQuadruple,
        Self::ResolveDecideHole,
        Self::InlayHints,
    ];

    /// Returns the canonical `"gift.*"` MCP tool name for this extended variant.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::InspectCausalQuadruple => "gift.inspect_causal_quadruple",
            Self::ResolveDecideHole => "gift.resolve_decide_hole",
            Self::InlayHints => "gift.inlay_hints",
        }
    }
}

/// Dispatches any core or extended MCP tool by its canonical `"gift.*"` name.
#[must_use]
pub fn handle_mcp_tool_by_name(
    index: &WorkspaceIndex,
    tool_name: &str,
    arg: &str,
) -> Option<String> {
    match tool_name {
        "gift.check_document" => Some(handle_mcp_request(index, McpTool::CheckDocument, arg)),
        "gift.hover_symbol" => Some(handle_mcp_request(index, McpTool::HoverSymbol, arg)),
        "gift.goto_definition" => Some(handle_mcp_request(index, McpTool::GotoDefinition, arg)),
        "gift.gfi2_summary" => Some(handle_mcp_request(index, McpTool::Gfi2Summary, arg)),
        "gift.inspect_causal_quadruple" => Some(inspect_causal_quadruple(index, arg)),
        "gift.resolve_decide_hole" => Some(resolve_decide_hole(index, arg)),
        "gift.inlay_hints" => Some(build_inlay_hints_json(index, arg)),
        _ => None,
    }
}

/// Handles a core [`McpTool`] request and returns deterministic compact JSON feedback.
#[must_use]
pub fn handle_mcp_request(index: &WorkspaceIndex, tool: McpTool, arg: &str) -> String {
    let name = tool.name();
    let not_found = || format!("{{\"tool\":\"{name}\",\"found\":false}}");
    match tool {
        McpTool::CheckDocument => build_check_document_json(index, arg),
        McpTool::HoverSymbol => index.hover(arg).map_or_else(not_found, |h| {
            format!(
                "{{\"tool\":\"{name}\",\"found\":true,\"hover\":\"{}\"}}",
                escape_json(&h)
            )
        }),
        McpTool::GotoDefinition => index.goto_definition(arg).map_or_else(not_found, |sym| {
            format!(
                "{{\"tool\":\"{name}\",\"found\":true,\"uri\":\"{}\",\"line\":{}}}",
                escape_json(&sym.uri),
                sym.line
            )
        }),
        McpTool::Gfi2Summary => index.doc_digests(arg).map_or_else(not_found, |(g, _, rev)| {
            format!(
                "{{\"tool\":\"{name}\",\"revision\":{rev},\"gfi2_gua_prefix\":\"{:02x}{:02x}{:02x}{:02x}\"}}",
                g[0], g[1], g[2], g[3]
            )
        }),
    }
}

/// Inspects the cross-layer causal quadruple (`who`, `what`, `why`, `when_revision`) for `uri`.
#[must_use]
pub fn inspect_causal_quadruple(index: &WorkspaceIndex, uri: &str) -> String {
    let Some(text) = index.document_text(uri) else {
        return format!(
            "{{\"tool\":\"gift.inspect_causal_quadruple\",\"found\":false,\"uri\":\"{}\"}}",
            escape_json(uri)
        );
    };
    let symbols = index.symbols_for(uri);
    let diags = index.diagnostics_for(uri);
    let (gfi2_prefix, rev) = index.doc_digests(uri).map_or_else(
        || ("00000000".to_string(), 0),
        |(g, _, r)| {
            (
                format!("{:02x}{:02x}{:02x}{:02x}", g[0], g[1], g[2], g[3]),
                r,
            )
        },
    );
    let contract_count = count_contract_clauses(text);
    let hole_count = extract_decide_holes(text).len();

    let mut sym_json = String::from("[");
    for (idx, sym) in symbols.iter().enumerate() {
        if idx > 0 {
            sym_json.push(',');
        }
        let _ = write!(
            sym_json,
            "{{\"name\":\"{}\",\"kind\":\"{}\",\"line\":{}}}",
            escape_json(&sym.name),
            sym.kind,
            sym.line
        );
    }
    sym_json.push(']');

    let who = symbols
        .first()
        .map_or("anonymous_module", |s| s.name.as_str());
    let what = if diags.is_empty() {
        "clean_ast_and_contracts"
    } else {
        "diagnostics_detected"
    };
    let why = if contract_count > 0 {
        "explicit_contract_preservation"
    } else {
        "structural_type_check"
    };

    format!(
        "{{\"tool\":\"gift.inspect_causal_quadruple\",\"found\":true,\"uri\":\"{}\",\"revision\":{rev},\"gfi2_gua_prefix\":\"{gfi2_prefix}\",\"contract_count\":{contract_count},\"decide_hole_count\":{hole_count},\"error_count\":{},\"symbols\":{sym_json},\"causal_quadruple\":{{\"who\":\"{}\",\"what\":\"{what}\",\"why\":\"{why}\",\"when_revision\":{rev}}}}}",
        escape_json(uri),
        diags.len(),
        escape_json(who)
    )
}

/// Scans `uri` for typed `decide("reason")` proof holes and returns resolution candidates.
#[must_use]
pub fn resolve_decide_hole(index: &WorkspaceIndex, uri: &str) -> String {
    let Some(text) = index.document_text(uri) else {
        return format!(
            "{{\"tool\":\"gift.resolve_decide_hole\",\"found\":false,\"uri\":\"{}\",\"hole_count\":0,\"holes\":[]}}",
            escape_json(uri)
        );
    };
    let holes = extract_decide_holes(text);
    let mut holes_json = String::from("[");
    for (idx, (line, reason)) in holes.iter().enumerate() {
        if idx > 0 {
            holes_json.push(',');
        }
        let _ = write!(
            holes_json,
            "{{\"index\":{idx},\"line\":{line},\"reason\":\"{}\",\"status\":\"OpenHole\",\"suggested_resolution\":\"Replace decide(\\\"{}\\\") with an explicit always/keep predicate or verified witness\"}}",
            escape_json(reason),
            escape_json(reason)
        );
    }
    holes_json.push(']');

    format!(
        "{{\"tool\":\"gift.resolve_decide_hole\",\"found\":true,\"uri\":\"{}\",\"hole_count\":{},\"holes\":{holes_json}}}",
        escape_json(uri),
        holes.len()
    )
}

fn build_check_document_json(index: &WorkspaceIndex, uri: &str) -> String {
    let diags = index.diagnostics_for(uri);
    let doc_text = index.document_text(uri);
    let proof_tier = match doc_text {
        None => "L0_UNINDEXED",
        Some(_) if !diags.is_empty() => "L0_DIAGNOSTICS_PRESENT",
        Some(txt) if !extract_decide_holes(txt).is_empty() => "L1_PARTIAL_DECIDE_HOLE",
        Some(txt) if count_contract_clauses(txt) > 0 => "L2_CONTRACTS_DECLARED",
        Some(_) => "L1_SYNTAX_CLEAN",
    };

    let mut diags_json = String::from("[");
    let mut fixes_json = String::from("[");
    let mut fix_count = 0usize;

    for (idx, d) in diags.iter().enumerate() {
        if idx > 0 {
            diags_json.push(',');
        }
        let witness = format!("{}@line:{}", d.code, d.line);
        let _ = write!(
            diags_json,
            "{{\"code\":\"{}\",\"span\":{{\"uri\":\"{}\",\"line\":{},\"start_line\":{},\"end_line\":{}}},\"severity\":\"error\",\"message\":\"{}\",\"counterexample_witness\":{{\"summary\":\"{}\"}},\"marco_mus\":[\"{}\"]}}",
            escape_json(&d.code),
            escape_json(&d.uri),
            d.line,
            d.line,
            d.line,
            escape_json(&d.message),
            escape_json(&witness),
            escape_json(&witness)
        );

        if let Some(replacement) = d.machine_applicable_fix.as_deref() {
            if fix_count > 0 {
                fixes_json.push(',');
            }
            let _ = write!(
                fixes_json,
                "{{\"uri\":\"{}\",\"line\":{},\"code\":\"{}\",\"applicability\":\"MachineApplicable\",\"replacement\":\"{}\"}}",
                escape_json(&d.uri),
                d.line,
                escape_json(&d.code),
                escape_json(replacement)
            );
            fix_count += 1;
        }
    }
    diags_json.push(']');
    fixes_json.push(']');

    let gfi2_hex = index
        .doc_digests(uri)
        .map(|(g, _, _)| {
            let mut out = String::with_capacity(64);
            for b in g {
                let _ = write!(out, "{b:02x}");
            }
            out
        })
        .unwrap_or_default();
    format!(
        "{{\"tool\":\"gift.check_document\",\"uri\":\"{}\",\"gfi2_gua_sha256\":\"{gfi2_hex}\",\"error_count\":{},\"proof_tier\":\"{proof_tier}\",\"diagnostics\":{diags_json},\"fix_edits\":{fixes_json},\"machine_applicable_patches\":{fixes_json}}}",
        escape_json(uri),
        diags.len()
    )
}

fn count_contract_clauses(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("always ")
                || trimmed.starts_with("keep ")
                || trimmed.starts_with("never ")
        })
        .count()
}

fn extract_decide_holes(text: &str) -> Vec<(u32, String)> {
    let mut holes = Vec::new();
    for (line_idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("///") || trimmed.starts_with("//") {
            continue;
        }
        if let Some(pos) = line.find("decide(") {
            let after = &line[pos + "decide(".len()..];
            let reason = if let Some(rest) = after.strip_prefix('"') {
                rest.split('"').next().unwrap_or("unspecified").to_string()
            } else {
                "unspecified".to_string()
            };
            if let Ok(line_u32) = u32::try_from(line_idx) {
                holes.push((line_u32, reason));
            }
        }
    }
    holes
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
#[path = "mcp_bridge_tests.rs"]
mod tests;

fn build_inlay_hints_json(index: &WorkspaceIndex, uri: &str) -> String {
    let hints = index.inlay_hints(uri, None);
    let mut hints_json = String::from("[");
    for (idx, h) in hints.iter().enumerate() {
        if idx > 0 {
            hints_json.push(',');
        }
        let _ = write!(
            hints_json,
            "{{\"line\":{},\"character\":{},\"label\":\"{}\",\"tooltip\":\"{}\"}}",
            h.position.line,
            h.position.character_utf16,
            escape_json(&h.label),
            escape_json(&h.tooltip)
        );
    }
    hints_json.push(']');
    format!(
        "{{\"tool\":\"gift.inlay_hints\",\"uri\":\"{}\",\"hints\":{hints_json}}}",
        escape_json(uri)
    )
}
