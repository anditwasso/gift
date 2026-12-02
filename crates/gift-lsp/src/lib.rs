#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Incremental Language Server Protocol (LSP) & AI-Native MCP server (`gift-lsp`, `#![forbid(unsafe_code)]`).
//!
//! Implements JSON-RPC transport ([`json_rpc`]), incremental workspace symbol and
//! diagnostic indexing ([`workspace_index`]), stdio server loops ([`stdio_servers`]),
//! structured MCP tool dispatch ([`mcp_bridge`]), and optional IDE completions/hover
//! features (`ide_features` under `industrial-lsp`).

#[cfg(feature = "industrial-lsp")]
pub mod ide;
#[cfg(feature = "industrial-lsp")]
pub mod ide_features;
pub mod json_rpc;
pub mod mcp_bridge;
pub mod stdio_servers;
pub mod workspace_index;

pub use mcp_bridge::{McpTool, handle_mcp_request};
pub use stdio_servers::{serve_lsp, serve_mcp};
pub use workspace_index::{
    CompilerDecisionKind, CompilerInlayHint, LspDiagnostic, LspPosition, SymbolEntry,
    WorkspaceIndex,
};
