// SPDX-License-Identifier: MPL-2.0
//! Stream-driven integration tests for `serve_lsp` and `serve_mcp`.

use std::io::Cursor;

use gift_lsp::json_rpc::{JsonVal, parse_json, read_lsp_frame, write_lsp_frame};
use gift_lsp::{WorkspaceIndex, serve_lsp, serve_mcp};

fn push_frame(buf: &mut Vec<u8>, json: &str) {
    write_lsp_frame(buf, json).expect("frame write");
}

fn read_all_lsp_frames(bytes: Vec<u8>) -> Vec<JsonVal> {
    let mut cursor = Cursor::new(bytes);
    let mut out = Vec::new();
    while let Some(raw) = read_lsp_frame(&mut cursor).expect("valid LSP frame") {
        out.push(parse_json(&raw).expect("valid JSON frame"));
    }
    out
}

#[test]
fn lsp_uninitialized_error_parse_error_and_abrupt_exit() {
    let mut input = Vec::new();
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":1,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///a.gift"},"position":{"line":0,"character":0}}}"#,
    );
    push_frame(&mut input, "{not valid json");
    push_frame(&mut input, r#"{"jsonrpc":"2.0","method":"exit"}"#);

    let mut output = Vec::new();
    let mut index = WorkspaceIndex::new();
    let exit_code = serve_lsp(Cursor::new(input), &mut output, &mut index);
    assert_eq!(exit_code, 1, "exit without shutdown must return code 1");

    let frames = read_all_lsp_frames(output);
    assert_eq!(frames.len(), 2);

    assert_eq!(frames[0].get("id").and_then(JsonVal::as_i64), Some(1));
    assert_eq!(
        frames[0]
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonVal::as_i64),
        Some(-32002)
    );

    assert_eq!(frames[1].get("id"), Some(&JsonVal::Null));
    assert_eq!(
        frames[1]
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonVal::as_i64),
        Some(-32700)
    );
}

#[test]
fn lsp_full_lifecycle_hover_definition_formatting_diagnostics_and_shutdown() {
    let mut input = Vec::new();
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///calc.gift","languageId":"gift","version":1,"text":"fn   add(a: I64,b: I64) -> I64 { a + b }\n"}}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///calc.gift"},"position":{"line":0,"character":6}}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///calc.gift"},"position":{"line":0,"character":6}}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///calc.gift"},"options":{"tabSize":2,"insertSpaces":true}}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///calc.gift","version":2},"contentChanges":[{"text":"fn __bad() -> I64 { 1 }\n"}]}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///calc.gift"}}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":5,"method":"workspace/doesNotExist","params":{}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":6,"method":"shutdown"}"#,
    );
    push_frame(&mut input, r#"{"jsonrpc":"2.0","method":"exit"}"#);

    let mut output = Vec::new();
    let mut index = WorkspaceIndex::new();
    let exit_code = serve_lsp(Cursor::new(input), &mut output, &mut index);
    assert_eq!(exit_code, 0);
    assert_eq!(index.doc_count(), 0);

    let frames = read_all_lsp_frames(output);
    assert_eq!(frames.len(), 9);

    // 0: initialize response
    assert_eq!(frames[0].get("id").and_then(JsonVal::as_i64), Some(1));
    assert_eq!(
        frames[0]
            .get("result")
            .and_then(|r| r.get("capabilities"))
            .and_then(|c| c.get("hoverProvider"))
            .and_then(JsonVal::as_bool),
        Some(true)
    );

    // 1: publishDiagnostics after didOpen (clean)
    assert_eq!(
        frames[1].get("method").and_then(JsonVal::as_str),
        Some("textDocument/publishDiagnostics")
    );
    assert_eq!(
        frames[1]
            .get("params")
            .and_then(|p| p.get("diagnostics"))
            .and_then(JsonVal::as_array)
            .map(<[JsonVal]>::len),
        Some(0)
    );

    // 2: hover response
    assert_eq!(frames[2].get("id").and_then(JsonVal::as_i64), Some(2));
    let hover_val = frames[2]
        .get("result")
        .and_then(|r| r.get("contents"))
        .and_then(|c| c.get("value"))
        .and_then(JsonVal::as_str)
        .expect("hover markdown");
    assert!(hover_val.contains("fn `add`"));

    // 3: definition response
    assert_eq!(frames[3].get("id").and_then(JsonVal::as_i64), Some(3));
    assert_eq!(
        frames[3]
            .get("result")
            .and_then(|r| r.get("uri"))
            .and_then(JsonVal::as_str),
        Some("file:///calc.gift")
    );

    // 4: formatting response
    assert_eq!(frames[4].get("id").and_then(JsonVal::as_i64), Some(4));
    let edits = frames[4]
        .get("result")
        .and_then(JsonVal::as_array)
        .expect("formatting edits");
    assert_eq!(edits.len(), 1);
    let formatted = edits[0]
        .get("newText")
        .and_then(JsonVal::as_str)
        .expect("formatted text");
    assert!(formatted.contains("fn add("));

    // 5: publishDiagnostics after didChange with `__bad` (error reported)
    assert_eq!(
        frames[5].get("method").and_then(JsonVal::as_str),
        Some("textDocument/publishDiagnostics")
    );
    let err_diags = frames[5]
        .get("params")
        .and_then(|p| p.get("diagnostics"))
        .and_then(JsonVal::as_array)
        .expect("diagnostics array");
    assert!(!err_diags.is_empty());

    // 6: publishDiagnostics after didClose (cleared)
    assert_eq!(
        frames[6].get("method").and_then(JsonVal::as_str),
        Some("textDocument/publishDiagnostics")
    );
    assert_eq!(
        frames[6]
            .get("params")
            .and_then(|p| p.get("diagnostics"))
            .and_then(JsonVal::as_array)
            .map(<[JsonVal]>::len),
        Some(0)
    );

    // 7: unknown method -> -32601
    assert_eq!(frames[7].get("id").and_then(JsonVal::as_i64), Some(5));
    assert_eq!(
        frames[7]
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonVal::as_i64),
        Some(-32601)
    );

    // 8: shutdown -> null
    assert_eq!(frames[8].get("id").and_then(JsonVal::as_i64), Some(6));
    assert_eq!(frames[8].get("result"), Some(&JsonVal::Null));
}

#[test]
fn mcp_full_stdio_lifecycle_initialize_ping_tools_list_and_call() {
    let lines = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"gift.check_document","arguments":{"uri":"file:///ledger.gift","text":"type Account {\n  #1 id: I64\n}\n"}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"gift.hover_symbol","arguments":{"symbol":"Account"}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"gift.goto_definition","arguments":{"symbol":"Account"}}}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"gift.gfi2_summary","arguments":{"uri":"file:///ledger.gift"}}}"#,
        r#"{"jsonrpc":"2.0","id":8,"method":"unknown/method"}"#,
        "{bad json",
    ];
    let payload = format!("{}\n", lines.join("\n"));

    let mut output = Vec::new();
    let mut index = WorkspaceIndex::new();
    let exit_code = serve_mcp(Cursor::new(payload.into_bytes()), &mut output, &mut index);
    assert_eq!(exit_code, 0);

    let out_str = String::from_utf8(output).expect("valid utf-8");
    let responses: Vec<JsonVal> = out_str
        .lines()
        .map(|l| parse_json(l).expect("valid json line"))
        .collect();
    assert_eq!(responses.len(), 9);

    // 0: initialize
    assert_eq!(responses[0].get("id").and_then(JsonVal::as_i64), Some(1));
    assert_eq!(
        responses[0]
            .get("result")
            .and_then(|r| r.get("serverInfo"))
            .and_then(|s| s.get("name"))
            .and_then(JsonVal::as_str),
        Some("gift-mcp")
    );

    // 1: ping
    assert_eq!(responses[1].get("id").and_then(JsonVal::as_i64), Some(2));
    assert!(
        responses[1]
            .get("result")
            .and_then(JsonVal::as_object)
            .is_some()
    );

    // 2: tools/list
    assert_eq!(responses[2].get("id").and_then(JsonVal::as_i64), Some(3));
    let tools = responses[2]
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(JsonVal::as_array)
        .expect("tools array");
    assert_eq!(tools.len(), 4);

    // 3: gift.check_document
    let check_text = responses[3]
        .get("result")
        .and_then(|r| r.get("content"))
        .and_then(JsonVal::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("text"))
        .and_then(JsonVal::as_str)
        .expect("check_document text");
    assert!(check_text.contains("\"error_count\":0"));

    // 4: gift.hover_symbol
    let hover_text = responses[4]
        .get("result")
        .and_then(|r| r.get("content"))
        .and_then(JsonVal::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("text"))
        .and_then(JsonVal::as_str)
        .expect("hover text");
    assert!(hover_text.contains("\"found\":true"));

    // 5: gift.goto_definition
    let def_text = responses[5]
        .get("result")
        .and_then(|r| r.get("content"))
        .and_then(JsonVal::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("text"))
        .and_then(JsonVal::as_str)
        .expect("goto_definition text");
    assert!(def_text.contains("file:///ledger.gift"));

    // 6: gift.gfi2_summary
    let gfi_text = responses[6]
        .get("result")
        .and_then(|r| r.get("content"))
        .and_then(JsonVal::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("text"))
        .and_then(JsonVal::as_str)
        .expect("gfi2_summary text");
    assert!(gfi_text.contains("gfi2_gua_prefix"));

    // 7: unknown method -> -32601
    assert_eq!(
        responses[7]
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonVal::as_i64),
        Some(-32601)
    );

    // 8: parse error -> -32700
    assert_eq!(
        responses[8]
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonVal::as_i64),
        Some(-32700)
    );
}
