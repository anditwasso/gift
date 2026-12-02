// SPDX-License-Identifier: MPL-2.0
//! Integration tests for Round 8 LSP 3.17 upgrades:
//! - Non-zero UTF-16 diagnostic and go-to-definition columns
//! - `textDocument/documentSymbol` outline projection
//! - `textDocument/signatureHelp` with active parameter tracking

#![cfg(feature = "industrial-lsp")]

use std::io::Cursor;

use gift_lsp::ide_features::{document_symbols, signature_help};
use gift_lsp::json_rpc::{
    build_initialize_result_json, parse_json, read_lsp_frame, write_lsp_frame,
};
use gift_lsp::{LspPosition, WorkspaceIndex, serve_lsp};
use lsp_types::SymbolKind;

fn frame_req(buf: &mut Vec<u8>, json: &str) {
    write_lsp_frame(buf, json).expect("write LSP frame");
}

fn read_all_frames(raw: &[u8]) -> Vec<serde_json::Value> {
    let mut cur = Cursor::new(raw);
    let mut out = Vec::new();
    while let Ok(Some(payload)) = read_lsp_frame(&mut cur) {
        out.push(serde_json::from_str(&payload).expect("valid JSON frame"));
    }
    out
}

#[test]
fn diagnostics_and_definitions_carry_nonzero_utf16_columns() {
    let mut idx = WorkspaceIndex::new();
    let uri = "file:///ledger.gift";
    let src = "fn transfer(from: Int, amount: Int) -> Int {
  bind x = @bad
  from - amount
}
";
    idx.update_document(uri, src);

    let diags = idx.diagnostics_for(uri);
    assert!(!diags.is_empty(), "expected lexer diagnostic for `@`");
    let d = &diags[0];
    assert_eq!(d.line, 1);
    assert!(
        d.col_utf16 > 0,
        "expected non-zero UTF-16 column, got {}",
        d.col_utf16
    );
    assert!(d.end_col_utf16 > d.col_utf16);
    assert_eq!(d.severity, 1);

    let sym = idx
        .goto_definition("transfer")
        .expect("indexed fn transfer");
    assert_eq!(sym.line, 0);
    assert_eq!(sym.col_utf16, 3, "`transfer` starts after `fn ` at col 3");
    assert_eq!(sym.end_col_utf16, 11);
    assert_eq!(sym.range_start_line, 0);
    assert_eq!(sym.range_start_col, 0);
    assert!(sym.range_end_line >= 3);
}

#[test]
fn document_symbols_cover_fn_type_port_unit_with_contained_selection_ranges() {
    let mut idx = WorkspaceIndex::new();
    let uri = "file:///domain.gift";
    let src = concat!(
        "unit Usd
",
        "type Account { bal: Int }
",
        "port LedgerPort {
  fn post(a: Account) -> Int
}
",
        "fn settle(a: Account, amt: Int) -> Int = a.bal - amt
",
    );
    idx.update_document(uri, src);

    let syms = document_symbols(&idx, uri);
    assert_eq!(syms.len(), 4);
    assert_eq!(syms[0].name, "Usd");
    assert_eq!(syms[0].kind, SymbolKind::CONSTANT);
    assert_eq!(syms[1].name, "Account");
    assert_eq!(syms[1].kind, SymbolKind::STRUCT);
    assert_eq!(syms[2].name, "LedgerPort");
    assert_eq!(syms[2].kind, SymbolKind::INTERFACE);
    assert_eq!(syms[3].name, "settle");
    assert_eq!(syms[3].kind, SymbolKind::FUNCTION);

    for s in &syms {
        assert!(s.detail.is_some());
        assert!(s.range.start <= s.selection_range.start);
        assert!(s.range.end >= s.selection_range.end);
        assert!(s.selection_range.start.character > 0);
    }
}

#[test]
fn signature_help_tracks_active_parameter_across_nested_calls() {
    let mut idx = WorkspaceIndex::new();
    let uri = "file:///calls.gift";
    let src = concat!(
        "fn transfer(from: Int, to: Int, amount: Int) -> Int = from - amount
",
        "fn helper(x: Int, y: Int) -> Int = x + y
",
        "fn main() -> Int {
",
        "  transfer(helper(1, 2), 10, 50)
",
        "}
",
    );
    idx.update_document(uri, src);

    // Cursor inside `transfer(helper(1, 2), 10, |50)` -> 3rd parameter (index 2)
    let pos_third = LspPosition {
        line: 3,
        character_utf16: 29,
    };
    let help = signature_help(&idx, uri, &pos_third).expect("signatureHelp for transfer");
    assert_eq!(help.active_signature, Some(0));
    assert_eq!(help.active_parameter, Some(2));
    assert_eq!(help.signatures.len(), 1);
    let params = help.signatures[0].parameters.as_ref().expect("params");
    assert_eq!(params.len(), 3);

    // Cursor inside nested `helper(1, |2)` -> 2nd parameter of `helper` (index 1)
    let pos_nested = LspPosition {
        line: 3,
        character_utf16: 21,
    };
    let nested = signature_help(&idx, uri, &pos_nested).expect("signatureHelp for helper");
    assert_eq!(nested.active_parameter, Some(1));
    assert!(nested.signatures[0].label.contains("helper"));
}

#[test]
fn stdio_lsp_advertises_and_dispatches_document_symbol_signature_help_and_utf16_ranges() {
    let init_raw = build_initialize_result_json("gift-lsp", "0.2.0").expect("init json");
    let init_val = parse_json(&init_raw).expect("parse init json");
    let caps = init_val.get("capabilities").expect("capabilities");
    assert_eq!(
        caps.get("documentSymbolProvider").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert!(caps.get("signatureHelpProvider").is_some());

    let mut input = Vec::new();
    frame_req(
        &mut input,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    );
    frame_req(
        &mut input,
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///t.gift","languageId":"gift","version":1,"text":"fn add(a: Int, b: Int) -> Int = a + b\nfn main() -> Int = add(1, 2)\n"}}}"#,
    );
    frame_req(
        &mut input,
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///t.gift"}}}"#,
    );
    frame_req(
        &mut input,
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":"file:///t.gift"},"position":{"line":1,"character":26}}}"#,
    );
    frame_req(
        &mut input,
        r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///t.gift"},"position":{"line":1,"character":20}}}"#,
    );
    frame_req(
        &mut input,
        r#"{"jsonrpc":"2.0","id":5,"method":"shutdown","params":null}"#,
    );
    frame_req(&mut input, r#"{"jsonrpc":"2.0","method":"exit"}"#);

    let mut out = Vec::new();
    let mut idx = WorkspaceIndex::new();
    let rc = serve_lsp(Cursor::new(input), &mut out, &mut idx);
    assert_eq!(rc, 0);

    let frames = read_all_frames(&out);
    let doc_syms = frames
        .iter()
        .find(|f| f.get("id") == Some(&serde_json::json!(2)))
        .expect("docSymbol resp");
    assert_eq!(doc_syms["result"].as_array().map(Vec::len), Some(2));

    let sig_help = frames
        .iter()
        .find(|f| f.get("id") == Some(&serde_json::json!(3)))
        .expect("signatureHelp resp");
    assert_eq!(sig_help["result"]["activeParameter"], serde_json::json!(1));

    let def = frames
        .iter()
        .find(|f| f.get("id") == Some(&serde_json::json!(4)))
        .expect("definition resp");
    assert_eq!(
        def["result"]["range"]["start"]["character"],
        serde_json::json!(3)
    );
    assert_eq!(
        def["result"]["range"]["end"]["character"],
        serde_json::json!(6)
    );
}
