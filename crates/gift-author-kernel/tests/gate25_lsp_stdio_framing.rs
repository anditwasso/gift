#![forbid(unsafe_code)]

//! Gate 25: Real LSP 3.17 `Content-Length` JSON-RPC Framing, UTF-16 Coordinate Conversion,
//! DoS Guardrails, MCS Soft-Drop Versioned Code Actions, and End-to-End Session Loop.

use std::io::Cursor;

use gift_author_kernel::lsp_stdio::{
    LspSession, MAX_LSP_FRAME_BYTES, read_lsp_frame, run_lsp_loop, utf8_byte_col_to_utf16,
    write_lsp_frame,
};
use serde_json::{Value, json};

#[test]
fn gate25_framing_roundtrip_ascii_and_multibyte_utf8() -> Result<(), String> {
    let msg1 = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "processId": null, "rootUri": null }
    });
    let msg2 = json!({
        "jsonrpc": "2.0",
        "method": "window/logMessage",
        "params": { "type": 3, "message": "意图编译器就绪 🚀🦀" }
    });

    let mut wire = Vec::new();
    write_lsp_frame(&mut wire, &msg1)?;
    write_lsp_frame(&mut wire, &msg2)?;

    let wire_text = String::from_utf8(wire.clone())
        .map_err(|e| format!("expected valid UTF-8 wire bytes: {e}"))?;
    assert!(wire_text.starts_with("Content-Length: "));
    assert!(wire_text.contains("\r\n\r\n"));

    let mut cursor = Cursor::new(wire);
    let read1 = read_lsp_frame(&mut cursor)?;
    let read2 = read_lsp_frame(&mut cursor)?;
    let eof = read_lsp_frame(&mut cursor)?;

    assert_eq!(read1, Some(msg1));
    assert_eq!(read2, Some(msg2));
    assert_eq!(eof, None);
    Ok(())
}

#[test]
fn gate25_utf8_to_utf16_cjk_and_surrogate_pair_emoji() {
    // 'a' (1B, 1 UTF-16) + '中' (3B, 1 UTF-16) + '🚀' (4B, 2 UTF-16) + 'b' (1B, 1 UTF-16)
    let line = "a中🚀b";
    assert_eq!(utf8_byte_col_to_utf16(line, 0), 0);
    assert_eq!(utf8_byte_col_to_utf16(line, 1), 1); // after 'a'
    assert_eq!(utf8_byte_col_to_utf16(line, 4), 2); // after '中'
    assert_eq!(utf8_byte_col_to_utf16(line, 8), 4); // after '🚀' (surrogate pair = 2)
    assert_eq!(utf8_byte_col_to_utf16(line, 9), 5); // after 'b'
    assert_eq!(utf8_byte_col_to_utf16(line, 999), 5); // clamped past EOL

    // Mid-character UTF-8 byte offsets must never panic and must not overshoot.
    assert_eq!(utf8_byte_col_to_utf16(line, 2), 1); // inside '中'
    assert_eq!(utf8_byte_col_to_utf16(line, 6), 2); // inside '🚀'

    // Multiple CJK + emoji sequence
    let line2 = "规则：🦀✅完成";
    let crab_byte_offset = line2.find('🦀').unwrap_or(0);
    let check_byte_offset = line2.find('✅').unwrap_or(0);
    // "规则：" = 3 BMP chars = 3 UTF-16 units
    assert_eq!(utf8_byte_col_to_utf16(line2, crab_byte_offset), 3);
    // '🦀' is U+1F980 (surrogate pair = 2 UTF-16 units) -> 3 + 2 = 5
    assert_eq!(utf8_byte_col_to_utf16(line2, check_byte_offset), 5);
}

#[test]
fn gate25_oversized_and_negative_frame_dos_rejection() {
    let oversized_len = MAX_LSP_FRAME_BYTES + 1;
    let oversized_header = format!("Content-Length: {oversized_len}\r\n\r\n{{}}");
    let mut cursor = Cursor::new(oversized_header.as_bytes());
    let err = read_lsp_frame(&mut cursor);
    assert!(err.is_err(), "frames > 16 MiB must be rejected");

    let negative_header = b"Content-Length: -42\r\n\r\n{}";
    let mut neg_cursor = Cursor::new(&negative_header[..]);
    let neg_err = read_lsp_frame(&mut neg_cursor);
    assert!(neg_err.is_err(), "negative Content-Length must be rejected");

    let missing_header = b"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{}";
    let mut missing_cursor = Cursor::new(&missing_header[..]);
    let missing_err = read_lsp_frame(&mut missing_cursor);
    assert!(
        missing_err.is_err(),
        "missing Content-Length must be rejected"
    );
}

#[test]
fn gate25_end_to_end_in_memory_session_and_mcs_code_actions() -> Result<(), String> {
    let doc_uri = "file:///workspace/orders.gift";
    let initial_source = "design Orders {\n  prefer fast_delivery\n  prefer low_cost\n}\n";

    let mut inbound = Vec::new();
    // 1. initialize
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "capabilities": {} }
        }),
    )?;
    // 2. initialized notification
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        }),
    )?;
    // 3. textDocument/didOpen
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": doc_uri,
                    "languageId": "gift",
                    "version": 3,
                    "text": initial_source
                }
            }
        }),
    )?;
    // 4. textDocument/codeAction with multiple MCS soft-drop candidates -> isPreferred MUST be false
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": doc_uri },
                "range": {
                    "start": { "line": 1, "character": 0 },
                    "end": { "line": 2, "character": 18 }
                },
                "context": {
                    "diagnostics": [
                        {
                            "range": {
                                "start": { "line": 1, "character": 2 },
                                "end": { "line": 1, "character": 22 }
                            },
                            "severity": 2,
                            "source": "gift",
                            "message": "Multiple soft preferences conflict",
                            "data": {
                                "mcs_drop_candidates": ["fast_delivery", "low_cost"]
                            }
                        }
                    ]
                }
            }
        }),
    )?;
    // 5. textDocument/didChange
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": doc_uri, "version": 4 },
                "contentChanges": [{ "text": "design Orders {\n  prefer fast_delivery\n}\n" }]
            }
        }),
    )?;
    // 6. textDocument/didClose
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {
                "textDocument": { "uri": doc_uri }
            }
        }),
    )?;
    // 7. shutdown
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "shutdown",
            "params": null
        }),
    )?;
    // 8. exit
    write_lsp_frame(
        &mut inbound,
        &json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": null
        }),
    )?;

    let mut reader = Cursor::new(inbound);
    let mut outbound = Vec::new();
    let mut session = LspSession::new();

    let exit_code = run_lsp_loop(&mut reader, &mut outbound, &mut session)?;
    assert_eq!(exit_code, 0);
    assert!(session.initialized);
    assert!(session.shutdown_requested);
    assert!(session.exited);
    assert!(session.documents.is_empty());

    // Decode all outgoing frames from the session.
    let mut out_reader = Cursor::new(outbound);
    let mut frames: Vec<Value> = Vec::new();
    while let Some(frame) = read_lsp_frame(&mut out_reader)? {
        frames.push(frame);
    }

    // Expected frames:
    // 0: initialize response (id=1)
    // 1: publishDiagnostics from didOpen (version=3)
    // 2: codeAction response (id=2) with 2 versioned WorkspaceEdits & isPreferred=false
    // 3: publishDiagnostics from didChange (version=4)
    // 4: publishDiagnostics from didClose (empty diagnostics)
    // 5: shutdown response (id=3, result=null)
    assert_eq!(frames.len(), 6);

    assert_eq!(frames[0]["id"], json!(1));
    assert_eq!(
        frames[0]["result"]["capabilities"]["positionEncoding"],
        json!("utf-16")
    );

    assert_eq!(frames[1]["method"], json!("textDocument/publishDiagnostics"));
    assert_eq!(frames[1]["params"]["uri"], json!(doc_uri));
    assert_eq!(frames[1]["params"]["version"], json!(3));

    assert_eq!(frames[2]["id"], json!(2));
    let actions = frames[2]["result"]
        .as_array()
        .ok_or_else(|| "codeAction result should be an array".to_owned())?;
    assert_eq!(actions.len(), 2);
    for action in actions {
        assert_eq!(action["kind"], json!("quickfix"));
        assert_eq!(
            action["isPreferred"],
            json!(false),
            "multi-candidate MCS soft-drop actions must set isPreferred: false"
        );
        assert_eq!(
            action["edit"]["documentChanges"][0]["textDocument"]["uri"],
            json!(doc_uri)
        );
        assert_eq!(
            action["edit"]["documentChanges"][0]["textDocument"]["version"],
            json!(3)
        );
    }

    assert_eq!(frames[3]["method"], json!("textDocument/publishDiagnostics"));
    assert_eq!(frames[3]["params"]["version"], json!(4));

    assert_eq!(frames[4]["method"], json!("textDocument/publishDiagnostics"));
    assert_eq!(frames[4]["params"]["diagnostics"], json!([]));

    assert_eq!(frames[5]["id"], json!(3));
    assert_eq!(frames[5]["result"], Value::Null);
    Ok(())
}
