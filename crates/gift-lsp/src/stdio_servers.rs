//! Stdio JSON-RPC 2.0 server loops for LSP 3.17 (`Content-Length` framed)
//! and MCP (newline-delimited) backed by [`WorkspaceIndex`].

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use gift_ir::span::LineIndex;
use gift_syntax::fmt::{FormatConfig, format_source};

use crate::json_rpc::{
    JsonVal, json_rpc_error, json_rpc_notification, json_rpc_result, parse_json, read_lsp_frame,
    write_lsp_frame,
};
use crate::mcp_bridge::{McpTool, handle_mcp_request};
use crate::workspace_index::{LspPosition, WorkspaceIndex};

const ERR_PARSE_ERROR: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;
const ERR_SERVER_NOT_INITIALIZED: i64 = -32002;

/// Runs a synchronous LSP 3.17 stdio server loop over `Content-Length` framed JSON-RPC 2.0.
///
/// Returns `0` after a clean `shutdown` -> `exit` sequence or EOF, and `1` if `exit`
/// is received without a prior `shutdown` or on unrecoverable I/O failure.
pub fn serve_lsp<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    index: &mut WorkspaceIndex,
) -> i32 {
    let mut initialized = false;
    let mut shutdown_requested = false;

    loop {
        let frame = match read_lsp_frame(&mut reader) {
            Ok(Some(payload)) => payload,
            Ok(None) => return 0,
            Err(_) => return 1,
        };

        let msg = match parse_json(&frame) {
            Ok(val) => val,
            Err(err) => {
                let resp =
                    json_rpc_error(JsonVal::Null, ERR_PARSE_ERROR, format!("Parse error: {err}"));
                if send_lsp(&mut writer, &resp).is_err() {
                    return 1;
                }
                continue;
            }
        };

        let id = msg.get("id").cloned();
        let Some(method) = msg.get("method").and_then(JsonVal::as_str) else {
            if let Some(req_id) = id {
                let resp = json_rpc_error(req_id, ERR_INVALID_REQUEST, "Invalid Request");
                if send_lsp(&mut writer, &resp).is_err() {
                    return 1;
                }
            }
            continue;
        };
        let params = msg.get("params");

        if method == "exit" {
            return if shutdown_requested { 0 } else { 1 };
        }

        if !initialized && method != "initialize" {
            if let Some(req_id) = id {
                let resp = json_rpc_error(
                    req_id,
                    ERR_SERVER_NOT_INITIALIZED,
                    "Server not initialized",
                );
                if send_lsp(&mut writer, &resp).is_err() {
                    return 1;
                }
            }
            continue;
        }

        match method {
            "initialize" => {
                initialized = true;
                if let Some(req_id) = id {
                    let capabilities = obj([
                        ("textDocumentSync", JsonVal::Int(1)),
                        ("hoverProvider", JsonVal::Bool(true)),
                        ("definitionProvider", JsonVal::Bool(true)),
                        ("documentFormattingProvider", JsonVal::Bool(true)),
                    ]);
                    let server_info = obj([
                        ("name", JsonVal::Str("gift-lsp".to_string())),
                        ("version", JsonVal::Str("0.2.0".to_string())),
                    ]);
                    let result = obj([
                        ("capabilities", capabilities),
                        ("serverInfo", server_info),
                    ]);
                    if send_lsp(&mut writer, &json_rpc_result(req_id, result)).is_err() {
                        return 1;
                    }
                }
            }
            "initialized" => {}
            "textDocument/didOpen" => {
                if let Some((uri, text)) = extract_did_open(params) {
                    index.update_document(uri, text);
                    if publish_diagnostics(&mut writer, index, uri).is_err() {
                        return 1;
                    }
                }
            }
            "textDocument/didChange" => {
                if let Some((uri, text)) = extract_did_change(params) {
                    index.update_document(uri, text);
                    if publish_diagnostics(&mut writer, index, uri).is_err() {
                        return 1;
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = extract_text_doc_uri(params) {
                    index.remove_document(uri);
                    if publish_diagnostics(&mut writer, index, uri).is_err() {
                        return 1;
                    }
                }
            }
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let result = match extract_text_doc_position(params) {
                        Some((uri, pos)) => index
                            .word_at_position(uri, &pos)
                            .and_then(|word| index.hover(&word))
                            .map_or(JsonVal::Null, |markdown| {
                                obj([(
                                    "contents",
                                    obj([
                                        ("kind", JsonVal::Str("markdown".to_string())),
                                        ("value", JsonVal::Str(markdown)),
                                    ]),
                                )])
                            }),
                        None => JsonVal::Null,
                    };
                    if send_lsp(&mut writer, &json_rpc_result(req_id, result)).is_err() {
                        return 1;
                    }
                }
            }
            "textDocument/definition" => {
                if let Some(req_id) = id {
                    let result = match extract_text_doc_position(params) {
                        Some((uri, pos)) => index
                            .word_at_position(uri, &pos)
                            .and_then(|word| index.goto_definition(&word))
                            .map_or(JsonVal::Null, |sym| {
                                let name_len = i64::try_from(sym.name.len()).unwrap_or(0);
                                obj([
                                    ("uri", JsonVal::Str(sym.uri.clone())),
                                    (
                                        "range",
                                        lsp_range(i64::from(sym.line), 0, i64::from(sym.line), name_len),
                                    ),
                                ])
                            }),
                        None => JsonVal::Null,
                    };
                    if send_lsp(&mut writer, &json_rpc_result(req_id, result)).is_err() {
                        return 1;
                    }
                }
            }
            "textDocument/formatting" => {
                if let Some(req_id) = id {
                    let edits = extract_text_doc_uri(params)
                        .and_then(|uri| index.document_text(uri))
                        .and_then(|src| {
                            format_source(src, &FormatConfig::default())
                                .ok()
                                .map(|formatted| {
                                    let end_byte = u32::try_from(src.len()).unwrap_or(u32::MAX);
                                    let end_lc = LineIndex::new(src).line_col(end_byte);
                                    let edit = obj([
                                        (
                                            "range",
                                            lsp_range(
                                                0,
                                                0,
                                                i64::from(end_lc.line),
                                                i64::from(end_lc.col_utf16),
                                            ),
                                        ),
                                        ("newText", JsonVal::Str(formatted)),
                                    ]);
                                    vec![edit]
                                })
                        })
                        .unwrap_or_default();
                    if send_lsp(&mut writer, &json_rpc_result(req_id, JsonVal::Array(edits)))
                        .is_err()
                    {
                        return 1;
                    }
                }
            }
            "shutdown" => {
                shutdown_requested = true;
                if let Some(req_id) = id
                    && send_lsp(&mut writer, &json_rpc_result(req_id, JsonVal::Null)).is_err()
                {
                    return 1;
                }
            }
            other => {
                if let Some(req_id) = id {
                    let resp = json_rpc_error(
                        req_id,
                        ERR_METHOD_NOT_FOUND,
                        format!("Method not found: {other}"),
                    );
                    if send_lsp(&mut writer, &resp).is_err() {
                        return 1;
                    }
                }
            }
        }
    }
}

/// Runs a synchronous MCP stdio server loop over newline-delimited JSON-RPC 2.0.
pub fn serve_mcp<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    index: &mut WorkspaceIndex,
) -> i32 {
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return 0,
            Ok(_) => {}
            Err(_) => return 1,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let msg = match parse_json(trimmed) {
            Ok(val) => val,
            Err(err) => {
                let resp =
                    json_rpc_error(JsonVal::Null, ERR_PARSE_ERROR, format!("Parse error: {err}"));
                if send_mcp(&mut writer, &resp).is_err() {
                    return 1;
                }
                continue;
            }
        };

        let id = msg.get("id").cloned();
        let Some(method) = msg.get("method").and_then(JsonVal::as_str) else {
            if let Some(req_id) = id {
                let resp = json_rpc_error(req_id, ERR_INVALID_REQUEST, "Invalid Request");
                if send_mcp(&mut writer, &resp).is_err() {
                    return 1;
                }
            }
            continue;
        };
        let params = msg.get("params");

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    let result = obj([
                        ("protocolVersion", JsonVal::Str("2024-11-05".to_string())),
                        (
                            "capabilities",
                            obj([("tools", obj([("listChanged", JsonVal::Bool(false))]))]),
                        ),
                        (
                            "serverInfo",
                            obj([
                                ("name", JsonVal::Str("gift-mcp".to_string())),
                                ("version", JsonVal::Str("0.2.0".to_string())),
                            ]),
                        ),
                    ]);
                    if send_mcp(&mut writer, &json_rpc_result(req_id, result)).is_err() {
                        return 1;
                    }
                }
            }
            "notifications/initialized" => {}
            "ping" => {
                if let Some(req_id) = id
                    && send_mcp(&mut writer, &json_rpc_result(req_id, obj([]))).is_err()
                {
                    return 1;
                }
            }
            "tools/list" => {
                if let Some(req_id) = id {
                    let tools = McpTool::ALL.iter().map(|&t| mcp_tool_schema(t)).collect();
                    let result = obj([("tools", JsonVal::Array(tools))]);
                    if send_mcp(&mut writer, &json_rpc_result(req_id, result)).is_err() {
                        return 1;
                    }
                }
            }
            "tools/call" => {
                if let Some(req_id) = id {
                    let resp = handle_mcp_tool_call(req_id, params, index);
                    if send_mcp(&mut writer, &resp).is_err() {
                        return 1;
                    }
                }
            }
            other => {
                if let Some(req_id) = id {
                    let resp = json_rpc_error(
                        req_id,
                        ERR_METHOD_NOT_FOUND,
                        format!("Method not found: {other}"),
                    );
                    if send_mcp(&mut writer, &resp).is_err() {
                        return 1;
                    }
                }
            }
        }
    }
}

fn handle_mcp_tool_call(
    req_id: JsonVal,
    params: Option<&JsonVal>,
    index: &mut WorkspaceIndex,
) -> JsonVal {
    let Some(tool_name) = params.and_then(|p| p.get("name")).and_then(JsonVal::as_str) else {
        return json_rpc_error(req_id, ERR_INVALID_PARAMS, "Missing tool name");
    };
    let args = params.and_then(|p| p.get("arguments"));

    let payload = match tool_name {
        "gift.check_document" => {
            let Some(uri) = args.and_then(|a| a.get("uri")).and_then(JsonVal::as_str) else {
                return json_rpc_error(req_id, ERR_INVALID_PARAMS, "Missing required argument: uri");
            };
            if let Some(text) = args.and_then(|a| a.get("text")).and_then(JsonVal::as_str) {
                index.update_document(uri, text);
            }
            handle_mcp_request(index, McpTool::CheckDocument, uri)
        }
        "gift.hover_symbol" => {
            let Some(symbol) = args.and_then(|a| a.get("symbol")).and_then(JsonVal::as_str) else {
                return json_rpc_error(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "Missing required argument: symbol",
                );
            };
            handle_mcp_request(index, McpTool::HoverSymbol, symbol)
        }
        "gift.goto_definition" => {
            let Some(symbol) = args.and_then(|a| a.get("symbol")).and_then(JsonVal::as_str) else {
                return json_rpc_error(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "Missing required argument: symbol",
                );
            };
            handle_mcp_request(index, McpTool::GotoDefinition, symbol)
        }
        "gift.gfi2_summary" => {
            let Some(uri) = args.and_then(|a| a.get("uri")).and_then(JsonVal::as_str) else {
                return json_rpc_error(req_id, ERR_INVALID_PARAMS, "Missing required argument: uri");
            };
            handle_mcp_request(index, McpTool::Gfi2Summary, uri)
        }
        other => {
            return json_rpc_error(req_id, ERR_INVALID_PARAMS, format!("Unknown tool: {other}"));
        }
    };

    let content_item = obj([
        ("type", JsonVal::Str("text".to_string())),
        ("text", JsonVal::Str(payload)),
    ]);
    let result = obj([
        ("content", JsonVal::Array(vec![content_item])),
        ("isError", JsonVal::Bool(false)),
    ]);
    json_rpc_result(req_id, result)
}

fn mcp_tool_schema(tool: McpTool) -> JsonVal {
    let (description, required_field, include_optional_text) = match tool {
        McpTool::CheckDocument => (
            "Check a Gift document and report diagnostic count",
            "uri",
            true,
        ),
        McpTool::HoverSymbol => (
            "Return hover signature information for a Gift symbol",
            "symbol",
            false,
        ),
        McpTool::GotoDefinition => (
            "Locate the definition URI and line for a Gift symbol",
            "symbol",
            false,
        ),
        McpTool::Gfi2Summary => (
            "Return the GFI2-GUA digest prefix and revision for a document",
            "uri",
            false,
        ),
    };

    let mut props = BTreeMap::new();
    props.insert(
        required_field.to_string(),
        obj([("type", JsonVal::Str("string".to_string()))]),
    );
    if include_optional_text {
        props.insert(
            "text".to_string(),
            obj([("type", JsonVal::Str("string".to_string()))]),
        );
    }

    let input_schema = obj([
        ("type", JsonVal::Str("object".to_string())),
        ("properties", JsonVal::Object(props)),
        (
            "required",
            JsonVal::Array(vec![JsonVal::Str(required_field.to_string())]),
        ),
    ]);

    obj([
        ("name", JsonVal::Str(tool.name().to_string())),
        ("description", JsonVal::Str(description.to_string())),
        ("inputSchema", input_schema),
    ])
}

fn publish_diagnostics<W: Write>(
    writer: &mut W,
    index: &WorkspaceIndex,
    uri: &str,
) -> std::io::Result<()> {
    let items: Vec<JsonVal> = index
        .diagnostics_for(uri)
        .iter()
        .map(|d| {
            let line = i64::from(d.line);
            obj([
                ("range", lsp_range(line, 0, line, 1)),
                ("severity", JsonVal::Int(1)),
                ("code", JsonVal::Str(d.code.clone())),
                ("source", JsonVal::Str("gift-lsp".to_string())),
                ("message", JsonVal::Str(d.message.clone())),
            ])
        })
        .collect();
    let params = obj([
        ("uri", JsonVal::Str(uri.to_string())),
        ("diagnostics", JsonVal::Array(items)),
    ]);
    let notif = json_rpc_notification("textDocument/publishDiagnostics", params);
    send_lsp(writer, &notif)
}

fn send_lsp<W: Write>(writer: &mut W, msg: &JsonVal) -> std::io::Result<()> {
    write_lsp_frame(writer, &msg.to_json_string())
}

fn send_mcp<W: Write>(writer: &mut W, msg: &JsonVal) -> std::io::Result<()> {
    writeln!(writer, "{}", msg.to_json_string())?;
    writer.flush()
}

fn extract_text_doc_uri(params: Option<&JsonVal>) -> Option<&str> {
    params?
        .get("textDocument")?
        .get("uri")?
        .as_str()
}

fn extract_did_open(params: Option<&JsonVal>) -> Option<(&str, &str)> {
    let td = params?.get("textDocument")?;
    let uri = td.get("uri")?.as_str()?;
    let text = td.get("text")?.as_str()?;
    Some((uri, text))
}

fn extract_did_change(params: Option<&JsonVal>) -> Option<(&str, &str)> {
    let uri = extract_text_doc_uri(params)?;
    let changes = params?.get("contentChanges")?.as_array()?;
    let text = changes.last()?.get("text")?.as_str()?;
    Some((uri, text))
}

fn extract_text_doc_position(params: Option<&JsonVal>) -> Option<(&str, LspPosition)> {
    let uri = extract_text_doc_uri(params)?;
    let pos = params?.get("position")?;
    let line = u32::try_from(pos.get("line")?.as_i64()?).ok()?;
    let character_utf16 = u32::try_from(pos.get("character")?.as_i64()?).ok()?;
    Some((
        uri,
        LspPosition {
            line,
            character_utf16,
        },
    ))
}

fn lsp_range(start_line: i64, start_char: i64, end_line: i64, end_char: i64) -> JsonVal {
    obj([
        (
            "start",
            obj([
                ("line", JsonVal::Int(start_line)),
                ("character", JsonVal::Int(start_char)),
            ]),
        ),
        (
            "end",
            obj([
                ("line", JsonVal::Int(end_line)),
                ("character", JsonVal::Int(end_char)),
            ]),
        ),
    ])
}

fn obj<const N: usize>(entries: [(&'static str, JsonVal); N]) -> JsonVal {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert(k.to_string(), v);
    }
    JsonVal::Object(map)
}
