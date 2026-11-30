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
        McpTool::CheckDocument,
        McpTool::HoverSymbol,
        McpTool::GotoDefinition,
        McpTool::Gfi2Summary,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            McpTool::CheckDocument => "gift.check_document",
            McpTool::HoverSymbol => "gift.hover_symbol",
            McpTool::GotoDefinition => "gift.goto_definition",
            McpTool::Gfi2Summary => "gift.gfi2_summary",
        }
    }
}

/// Deterministic compact JSON response for AI-first compiler feedback.
pub fn handle_mcp_request(index: &WorkspaceIndex, tool: McpTool, arg: &str) -> String {
    match tool {
        McpTool::CheckDocument => {
            let diags = index.diagnostics_for(arg);
            format!(
                "{{\"tool\":\"{}\",\"uri\":\"{}\",\"error_count\":{}}}",
                tool.name(),
                escape_json(arg),
                diags.len()
            )
        }
        McpTool::HoverSymbol => match index.hover(arg) {
            Some(h) => format!(
                "{{\"tool\":\"{}\",\"found\":true,\"hover\":\"{}\"}}",
                tool.name(),
                escape_json(&h)
            ),
            None => format!("{{\"tool\":\"{}\",\"found\":false}}", tool.name()),
        },
        McpTool::GotoDefinition => match index.goto_definition(arg) {
            Some(sym) => format!(
                "{{\"tool\":\"{}\",\"found\":true,\"uri\":\"{}\",\"line\":{}}}",
                tool.name(),
                escape_json(&sym.uri),
                sym.line
            ),
            None => format!("{{\"tool\":\"{}\",\"found\":false}}", tool.name()),
        },
        McpTool::Gfi2Summary => match index.doc_digests(arg) {
            Some((gua, _priv, rev)) => format!(
                "{{\"tool\":\"{}\",\"revision\":{},\"gfi2_gua_prefix\":\"{:02x}{:02x}{:02x}{:02x}\"}}",
                tool.name(),
                rev,
                gua[0],
                gua[1],
                gua[2],
                gua[3]
            ),
            None => format!("{{\"tool\":\"{}\",\"found\":false}}", tool.name()),
        },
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
        let hover = handle_mcp_request(&idx, McpTool::HoverSymbol, "Account");
        assert!(hover.contains("\"found\":true"));
        let gfi = handle_mcp_request(&idx, McpTool::Gfi2Summary, "file:///ledger.gift");
        assert!(gfi.contains("gfi2_gua_prefix"));
    }
}
