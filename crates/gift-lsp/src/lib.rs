#![forbid(unsafe_code)]
//! 1M-LOC incremental LSP & AI-Native MCP server crate for Gift Clean Spec v1.0.

#[cfg(feature = "industrial-lsp")]
pub mod ide_features;
pub mod json_rpc;
pub mod mcp_bridge;
pub mod stdio_servers;
pub mod workspace_index;

pub use mcp_bridge::{McpTool, handle_mcp_request};
pub use stdio_servers::{serve_lsp, serve_mcp};
pub use workspace_index::{LspDiagnostic, LspPosition, SymbolEntry, WorkspaceIndex};
