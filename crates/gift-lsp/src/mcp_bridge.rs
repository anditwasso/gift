//! AI-Native MCP (Model Context Protocol) JSON-RPC bridge for `giftc lsp` / `giftc mcp`.

use crate::workspace_index::WorkspaceIndex;

/// Supported MCP tools exposed by the Gift compiler server.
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

    pub const fn name(self) -> &'static str {
        match self {
            Self::CheckDocument => "gift.check_document",
            Self::HoverSymbol => "gift.hover_symbol",
            Self::GotoDefinition => "gift.goto_definition",
            Self::Gfi2Summary => "gift.gfi2_summary",
        }
    }
}

/// Deterministic compact JSON response for AI-first compiler feedback.
pub fn handle_mcp_request(index: &WorkspaceIndex, tool: McpTool, arg: &str) -> String {
    let name = tool.name();
    let not_found = || format!("{{\"tool\":\"{name}\",\"found\":false}}");
    match tool {
        McpTool::CheckDocument => format!(
            "{{\"tool\":\"{name}\",\"uri\":\"{}\",\"error_count\":{}}}",
            escape_json(arg), index.diagnostics_for(arg).len()
        ),
        McpTool::HoverSymbol => index.hover(arg).map_or_else(not_found, |h| {
            format!("{{\"tool\":\"{name}\",\"found\":true,\"hover\":\"{}\"}}", escape_json(&h))
        }),
        McpTool::GotoDefinition => index.goto_definition(arg).map_or_else(not_found, |sym| {
            format!("{{\"tool\":\"{name}\",\"found\":true,\"uri\":\"{}\",\"line\":{}}}", escape_json(&sym.uri), sym.line)
        }),
        McpTool::Gfi2Summary => index.doc_digests(arg).map_or_else(not_found, |(g, _, rev)| {
            format!(
                "{{\"tool\":\"{name}\",\"revision\":{rev},\"gfi2_gua_prefix\":\"{:02x}{:02x}{:02x}{:02x}\"}}",
                g[0], g[1], g[2], g[3]
            )
        }),
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_bridge_returns_structured_hover_and_gfi2_summary() {
        let mut idx = WorkspaceIndex::new();
        idx.update_document("file:///ledger.gift", "type Account = { #1 id: I64 }\n");
        assert!(
            handle_mcp_request(&idx, McpTool::HoverSymbol, "Account").contains("\"found\":true")
        );
        assert!(
            handle_mcp_request(&idx, McpTool::Gfi2Summary, "file:///ledger.gift")
                .contains("gfi2_gua_prefix")
        );
    }
}
