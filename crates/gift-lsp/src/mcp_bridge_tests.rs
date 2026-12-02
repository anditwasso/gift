// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `mcp_bridge`.

use super::*;

#[test]
fn mcp_bridge_returns_structured_hover_and_gfi2_summary() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document("file:///ledger.gift", "type Account {\n  #1 id: I64\n}\n");
    assert!(handle_mcp_request(&idx, McpTool::HoverSymbol, "Account").contains("\"found\":true"));
    assert!(
        handle_mcp_request(&idx, McpTool::Gfi2Summary, "file:///ledger.gift")
            .contains("gfi2_gua_prefix")
    );
}

#[test]
fn check_document_returns_full_diagnostics_fix_edits_and_proof_tier() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document(
        "file:///bad.gift",
        "fn broken() -> I64 {\n  let x = 1;\n  x\n}\n",
    );
    let resp = handle_mcp_request(&idx, McpTool::CheckDocument, "file:///bad.gift");
    assert!(resp.contains("\"error_count\":"));
    assert!(resp.contains("\"proof_tier\":\"L0_DIAGNOSTICS_PRESENT\""));
    assert!(resp.contains("\"diagnostics\":[{"));
    assert!(resp.contains("\"code\":"));
    assert!(resp.contains("\"span\":{"));
    assert!(resp.contains("\"severity\":\"error\""));
    assert!(resp.contains("\"counterexample_witness\":"));
    assert!(resp.contains("\"marco_mus\":["));
    assert!(resp.contains("\"fix_edits\":["));

    idx.update_document(
        "file:///good.gift",
        "fn add(a: I64, b: I64) -> I64 {\n  always non_neg: a >= 0\n  a + b\n}\n",
    );
    let clean = handle_mcp_request(&idx, McpTool::CheckDocument, "file:///good.gift");
    assert!(clean.contains("\"error_count\":0"));
    assert!(clean.contains("\"proof_tier\":\"L2_CONTRACTS_DECLARED\""));
    assert!(clean.contains("\"diagnostics\":[]"));
    assert!(clean.contains("\"fix_edits\":[]"));
}

#[test]
fn extended_mcp_tools_inspect_causal_quadruple_and_resolve_decide_hole() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document(
        "file:///escrow.gift",
        "fn settle(amt: I64) -> I64 {\n  always pos: amt > 0\n  decide(\"prove overflow bound\")\n}\n",
    );

    let causal =
        handle_mcp_tool_by_name(&idx, "gift.inspect_causal_quadruple", "file:///escrow.gift")
            .expect("inspect_causal_quadruple should dispatch");
    assert!(causal.contains("\"found\":true"));
    assert!(causal.contains("\"causal_quadruple\":{"));
    assert!(causal.contains("\"who\":\"settle\""));
    assert!(causal.contains("\"contract_count\":1"));
    assert!(causal.contains("\"decide_hole_count\":1"));

    let holes = handle_mcp_tool_by_name(&idx, "gift.resolve_decide_hole", "file:///escrow.gift")
        .expect("resolve_decide_hole should dispatch");
    assert!(holes.contains("\"found\":true"));
    assert!(holes.contains("\"hole_count\":1"));
    assert!(holes.contains("\"reason\":\"prove overflow bound\""));
    assert!(holes.contains("\"status\":\"OpenHole\""));

    assert_eq!(ExtendedMcpTool::ALL.len(), 3);
    assert!(handle_mcp_tool_by_name(&idx, "gift.unknown_tool", "x").is_none());
}

#[test]
fn check_document_emits_non_null_witness_and_inlay_hints_mcp_tool() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document("file:///semi.gift", "fn bad() -> I64 { let x = 1; x }\n");
    let resp = handle_mcp_request(&idx, McpTool::CheckDocument, "file:///semi.gift");
    assert!(resp.contains("\"gfi2_gua_sha256\":\""));
    assert!(resp.contains("\"counterexample_witness\":{\"summary\":"));
    assert!(!resp.contains("\"counterexample_witness\":null"));
    assert!(resp.contains("\"machine_applicable_patches\":["));
    assert!(resp.contains("\"applicability\":\"MachineApplicable\""));

    let hints = handle_mcp_tool_by_name(&idx, "gift.inlay_hints", "file:///semi.gift")
        .expect("gift.inlay_hints should dispatch");
    assert!(hints.contains("\"tool\":\"gift.inlay_hints\""));
    assert!(hints.contains("\"hints\":["));
}
