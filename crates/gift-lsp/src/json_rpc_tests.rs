// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `json_rpc` (JSON-RPC 2.0 framing, serialization, and error diagnostics).

use super::*;
use std::io::Cursor;

#[test]
fn json_parse_and_roundtrip() {
    let src = r#"{"arr":[1,-2,true,false,null],"emoji":"\uD83D\uDE00","text":"a\nb\"c"}"#;
    let parsed = parse_json(src).expect("valid json");
    assert_eq!(parsed.get("emoji").and_then(JsonVal::as_str), Some("😀"));
    assert_eq!(
        parsed.get("text").and_then(JsonVal::as_str),
        Some("a\nb\"c")
    );
    assert_eq!(
        parse_json(&parsed.to_json_string()).expect("roundtrip"),
        parsed
    );
}

#[test]
fn lsp_frame_roundtrip() {
    let mut buf = Vec::new();
    write_lsp_frame(&mut buf, "{\"jsonrpc\":\"2.0\"}").expect("write frame");
    let mut cursor = Cursor::new(buf);
    assert_eq!(
        read_lsp_frame(&mut cursor).expect("read frame").as_deref(),
        Some("{\"jsonrpc\":\"2.0\"}")
    );
    assert_eq!(read_lsp_frame(&mut cursor).expect("eof"), None);
}

#[cfg(feature = "industrial-lsp")]
#[test]
fn industrial_lsp_initialize_result_roundtrip() {
    use lsp_types::{InitializeResult, TextDocumentSyncCapability, TextDocumentSyncKind};

    let json =
        build_initialize_result_json("gift-lsp", "0.2.0").expect("serialize InitializeResult");
    let value = parse_jsonrpc_value(&json).expect("parse InitializeResult as serde_json::Value");
    assert_eq!(value["serverInfo"]["name"], "gift-lsp");
    assert_eq!(value["serverInfo"]["version"], "0.2.0");

    let decoded: InitializeResult =
        serde_json::from_str(&json).expect("deserialize InitializeResult");
    assert_eq!(
        decoded.capabilities.text_document_sync,
        Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
    );
    assert!(decoded.capabilities.completion_provider.is_some());
    assert!(decoded.capabilities.references_provider.is_some());
    assert!(decoded.capabilities.rename_provider.is_some());
    assert!(decoded.capabilities.code_action_provider.is_some());
    assert!(decoded.capabilities.semantic_tokens_provider.is_some());
    let info = decoded.server_info.expect("server_info present");
    assert_eq!(info.name, "gift-lsp");
    assert_eq!(info.version.as_deref(), Some("0.2.0"));
}

#[cfg(feature = "industrial-lsp")]
#[test]
fn industrial_lsp_diagnostic_roundtrip() {
    use lsp_types::{Diagnostic, DiagnosticSeverity, NumberOrString, Position, Range};

    let json = encode_lsp_diagnostic_json(12, 4, "type mismatch", "E-TYPE-001")
        .expect("serialize Diagnostic");
    let value = parse_jsonrpc_value(&json).expect("parse Diagnostic as serde_json::Value");
    assert_eq!(value["message"], "type mismatch");
    assert_eq!(value["code"], "E-TYPE-001");

    let decoded: Diagnostic = serde_json::from_str(&json).expect("deserialize Diagnostic");
    let expected_pos = Position::new(12, 4);
    assert_eq!(decoded.range, Range::new(expected_pos, expected_pos));
    assert_eq!(decoded.severity, Some(DiagnosticSeverity::ERROR));
    assert_eq!(
        decoded.code,
        Some(NumberOrString::String("E-TYPE-001".to_string()))
    );
    assert_eq!(decoded.source.as_deref(), Some("gift-lsp"));
    assert_eq!(decoded.message, "type mismatch");
}
