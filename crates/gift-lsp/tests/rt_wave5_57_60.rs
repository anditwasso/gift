// SPDX-License-Identifier: MPL-2.0
//! Red-Team Integration Tests: RT-57 .. RT-60 (1M-LOC LSP, MCP, Bootstrap Self-Hosting).

use gift_lsp::{McpTool, WorkspaceIndex, handle_mcp_request};

#[test]
fn rt_57_lsp_gfi2_gua_early_cutoff_scales_across_edits() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document("file:///mod0.gift", "fn compute(x: I64) -> I64 { x + 1 }\n");
    for i in 2..=100 {
        let changed = idx.update_document(
            "file:///mod0.gift",
            format!("fn compute(x: I64) -> I64 {{ x + {i} }}\n"),
        );
        assert!(
            !changed,
            "private body edit {i} must trigger GFI2-GUA early cutoff"
        );
    }
    assert_eq!(idx.early_cutoff_hits(), 99);
}

#[test]
fn rt_58_lsp_utf16_surrogate_pair_position_accuracy() {
    let mut idx = WorkspaceIndex::new();
    // Emoji 😀 is 4 UTF-8 bytes and 2 UTF-16 code units
    idx.update_document("file:///emoji.gift", "// 😀\nfn ok() -> Bool { true }\n");
    let pos = idx.byte_to_lsp_position("file:///emoji.gift", 7).unwrap();
    assert_eq!(pos.line, 0);
    assert_eq!(pos.character_utf16, 5);
}

#[test]
fn rt_59_ai_native_mcp_json_rpc_bridge_exposes_all_four_tools() {
    assert_eq!(McpTool::ALL.len(), 4);
    let mut idx = WorkspaceIndex::new();
    idx.update_document(
        "file:///app.gift",
        "port LedgerPort { fn post() -> Bool }\n",
    );
    let hover = handle_mcp_request(&idx, McpTool::HoverSymbol, "LedgerPort");
    assert!(hover.contains("\"found\":true"));
    let def = handle_mcp_request(&idx, McpTool::GotoDefinition, "LedgerPort");
    assert!(def.contains("file:///app.gift"));
    let check = handle_mcp_request(&idx, McpTool::CheckDocument, "file:///app.gift");
    assert!(check.contains("\"error_count\":0"));
}

#[test]
fn rt_60_nine_bootstrap_compiler_files_lex_clean_under_21word_spec() {
    let bootstrap_files = [
        "compiler/zone_a/lexer.gift",
        "compiler/zone_a/parser.gift",
        "compiler/zone_a/tcb_check.gift",
        "compiler/zone_b/typeck.gift",
        "compiler/zone_b/memir.gift",
        "compiler/zone_b/effect.gift",
        "compiler/zone_c/codegen.gift",
        "compiler/zone_c/runtime.gift",
        "compiler/zone_c/ops.gift",
    ];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let mut idx = WorkspaceIndex::new();
    for rel in bootstrap_files {
        let full = root.join(rel);
        let src = std::fs::read_to_string(&full)
            .unwrap_or_else(|e| panic!("missing bootstrap file {}: {e}", full.display()));
        idx.update_document(rel, src);
        assert!(
            idx.diagnostics_for(rel).is_empty(),
            "bootstrap file {rel} had lexer errors: {:?}",
            idx.diagnostics_for(rel)
        );
    }
    assert_eq!(idx.doc_count(), 9);
}
