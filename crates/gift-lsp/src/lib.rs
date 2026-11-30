#![forbid(unsafe_code)]
//! 1M-LOC incremental LSP & AI-Native MCP server crate for Gift Clean Spec v1.0.

pub mod mcp_bridge;
pub mod workspace_index;

pub use mcp_bridge::{McpTool, handle_mcp_request};
pub use workspace_index::{LspDiagnostic, LspPosition, SymbolEntry, WorkspaceIndex};
