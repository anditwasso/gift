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

enum RpcRead { Msg(JsonVal), Skip, IoErr }

/// Runs a synchronous LSP 3.17 stdio server loop over `Content-Length` framed JSON-RPC 2.0.
pub fn serve_lsp<R: BufRead, W: Write>(mut reader: R, mut writer: W, index: &mut WorkspaceIndex) -> i32 {
    let (mut initialized, mut shutdown_requested) = (false, false);
    loop {
        let frame = match read_lsp_frame(&mut reader) {
            Ok(Some(payload)) => payload,
            Ok(None) => return 0,
            Err(_) => return 1,
        };
        let msg = match parse_rpc_msg(&frame, &mut writer, send_lsp) {
            RpcRead::Msg(m) => m,
            RpcRead::Skip => continue,
            RpcRead::IoErr => return 1,
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(JsonVal::as_str).unwrap_or("");
        let params = msg.get("params");

        if method == "exit" {
            return i32::from(!shutdown_requested);
        }
        if !initialized && method != "initialize" {
            if let Some(req_id) = id
                && send_lsp(&mut writer, &json_rpc_error(req_id, ERR_SERVER_NOT_INITIALIZED, "Server not initialized")).is_err()
            {
                return 1;
            }
            continue;
        }

        let resp = match method {
            "initialize" => {
                initialized = true;
                id.map(|req_id| {
                    #[cfg(feature = "industrial-lsp")]
                    if let Ok(raw) = crate::json_rpc::build_initialize_result_json("gift-lsp", "0.2.0")
                        && let Ok(val) = parse_json(&raw)
                    {
                        return json_rpc_result(req_id, val);
                    }
                    let caps = obj([
                        ("textDocumentSync", JsonVal::Int(1)),
                        ("hoverProvider", JsonVal::Bool(true)),
                        ("definitionProvider", JsonVal::Bool(true)),
                        ("documentFormattingProvider", JsonVal::Bool(true)),
                    ]);
                    json_rpc_result(req_id, obj([
                        ("capabilities", caps),
                        ("serverInfo", obj([("name", s("gift-lsp")), ("version", s("0.2.0"))])),
                    ]))
                })
            }
            "initialized" => None,
            "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didClose" => {
                let diag_uri = match method {
                    "textDocument/didOpen" => extract_did_open(params).map(|(u, t)| { index.update_document(u, t); u }),
                    "textDocument/didChange" => extract_did_change(params).map(|(u, t)| { index.update_document(u, t); u }),
                    _ => extract_text_doc_uri(params).inspect(|u| { index.remove_document(u); }),
                };
                if let Some(uri) = diag_uri && publish_diagnostics(&mut writer, index, uri).is_err() {
                    return 1;
                }
                None
            }
            "textDocument/hover" => id.map(|req_id| {
                let res = word_at(index, params).and_then(|w| index.hover(&w)).map_or(JsonVal::Null, |md| {
                    obj([("contents", obj([("kind", s("markdown")), ("value", s(md))]))])
                });
                json_rpc_result(req_id, res)
            }),
            "textDocument/definition" => id.map(|req_id| {
                let res = word_at(index, params).and_then(|w| index.goto_definition(&w)).map_or(JsonVal::Null, |sym| {
                    let len = i64::try_from(sym.name.len()).unwrap_or(0);
                    obj([("uri", s(&sym.uri)), ("range", lsp_range(i64::from(sym.line), 0, i64::from(sym.line), len))])
                });
                json_rpc_result(req_id, res)
            }),
            "textDocument/formatting" => id.map(|req_id| {
                let edits = extract_text_doc_uri(params)
                    .and_then(|uri| index.document_text(uri))
                    .and_then(|src| format_source(src, &FormatConfig::default()).ok().map(|formatted| {
                        let lc = LineIndex::new(src).line_col(u32::try_from(src.len()).unwrap_or(u32::MAX));
                        vec![obj([("range", lsp_range(0, 0, i64::from(lc.line), i64::from(lc.col_utf16))), ("newText", s(formatted))])]
                    }))
                    .unwrap_or_default();
                json_rpc_result(req_id, JsonVal::Array(edits))
            }),
            "shutdown" => {
                shutdown_requested = true;
                id.map(|req_id| json_rpc_result(req_id, JsonVal::Null))
            }
            other => id.map(|req_id| json_rpc_error(req_id, ERR_METHOD_NOT_FOUND, format!("Method not found: {other}"))),
        };
        if let Some(msg) = resp && send_lsp(&mut writer, &msg).is_err() {
            return 1;
        }
    }
}

/// Runs a synchronous MCP stdio server loop over newline-delimited JSON-RPC 2.0.
pub fn serve_mcp<R: BufRead, W: Write>(mut reader: R, mut writer: W, index: &mut WorkspaceIndex) -> i32 {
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
        let msg = match parse_rpc_msg(trimmed, &mut writer, send_mcp) {
            RpcRead::Msg(m) => m,
            RpcRead::Skip => continue,
            RpcRead::IoErr => return 1,
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(JsonVal::as_str).unwrap_or("");
        let params = msg.get("params");

        let resp = match method {
            "initialize" => id.map(|req_id| json_rpc_result(req_id, obj([
                ("protocolVersion", s("2024-11-05")),
                ("capabilities", obj([("tools", obj([("listChanged", JsonVal::Bool(false))]))])),
                ("serverInfo", obj([("name", s("gift-mcp")), ("version", s("0.2.0"))])),
            ]))),
            "notifications/initialized" => None,
            "ping" => id.map(|req_id| json_rpc_result(req_id, obj([]))),
            "tools/list" => id.map(|req_id| {
                let tools = McpTool::ALL.iter().map(|&t| mcp_tool_schema(t)).collect();
                json_rpc_result(req_id, obj([("tools", JsonVal::Array(tools))]))
            }),
            "tools/call" => id.map(|req_id| handle_mcp_tool_call(req_id, params, index)),
            other => id.map(|req_id| json_rpc_error(req_id, ERR_METHOD_NOT_FOUND, format!("Method not found: {other}"))),
        };
        if let Some(msg) = resp && send_mcp(&mut writer, &msg).is_err() {
            return 1;
        }
    }
}

fn parse_rpc_msg<W: Write>(raw: &str, writer: &mut W, send: fn(&mut W, &JsonVal) -> std::io::Result<()>) -> RpcRead {
    let msg = match parse_json(raw) {
        Ok(v) => v,
        Err(err) => {
            return if send(writer, &json_rpc_error(JsonVal::Null, ERR_PARSE_ERROR, format!("Parse error: {err}"))).is_err() {
                RpcRead::IoErr
            } else {
                RpcRead::Skip
            };
        }
    };
    if msg.get("method").and_then(JsonVal::as_str).is_none() {
        if let Some(req_id) = msg.get("id").cloned()
            && send(writer, &json_rpc_error(req_id, ERR_INVALID_REQUEST, "Invalid Request")).is_err()
        {
            return RpcRead::IoErr;
        }
        return RpcRead::Skip;
    }
    RpcRead::Msg(msg)
}

fn handle_mcp_tool_call(req_id: JsonVal, params: Option<&JsonVal>, index: &mut WorkspaceIndex) -> JsonVal {
    let Some(tool_name) = params.and_then(|p| p.get("name")).and_then(JsonVal::as_str) else {
        return json_rpc_error(req_id, ERR_INVALID_PARAMS, "Missing tool name");
    };
    let args = params.and_then(|p| p.get("arguments"));
    let (tool, req_key) = match tool_name {
        "gift.check_document" => (McpTool::CheckDocument, "uri"),
        "gift.hover_symbol" => (McpTool::HoverSymbol, "symbol"),
        "gift.goto_definition" => (McpTool::GotoDefinition, "symbol"),
        "gift.gfi2_summary" => (McpTool::Gfi2Summary, "uri"),
        other => return json_rpc_error(req_id, ERR_INVALID_PARAMS, format!("Unknown tool: {other}")),
    };
    let Some(arg_val) = args.and_then(|a| a.get(req_key)).and_then(JsonVal::as_str) else {
        return json_rpc_error(req_id, ERR_INVALID_PARAMS, format!("Missing required argument: {req_key}"));
    };
    if matches!(tool, McpTool::CheckDocument)
        && let Some(text) = args.and_then(|a| a.get("text")).and_then(JsonVal::as_str)
    {
        index.update_document(arg_val, text);
    }
    let payload = handle_mcp_request(index, tool, arg_val);
    json_rpc_result(req_id, obj([
        ("content", JsonVal::Array(vec![obj([("type", s("text")), ("text", s(payload))])])),
        ("isError", JsonVal::Bool(false)),
    ]))
}

fn mcp_tool_schema(tool: McpTool) -> JsonVal {
    let (desc, req, opt_text) = match tool {
        McpTool::CheckDocument => ("Check a Gift document and report diagnostic count", "uri", true),
        McpTool::HoverSymbol => ("Return hover signature information for a Gift symbol", "symbol", false),
        McpTool::GotoDefinition => ("Locate the definition URI and line for a Gift symbol", "symbol", false),
        McpTool::Gfi2Summary => ("Return the GFI2-GUA digest prefix and revision for a document", "uri", false),
    };
    let mut props = BTreeMap::from([(req.to_string(), obj([("type", s("string"))]))]);
    if opt_text {
        props.insert("text".to_string(), obj([("type", s("string"))]));
    }
    let schema = obj([("type", s("object")), ("properties", JsonVal::Object(props)), ("required", JsonVal::Array(vec![s(req)]))]);
    obj([("name", s(tool.name())), ("description", s(desc)), ("inputSchema", schema)])
}

fn publish_diagnostics<W: Write>(writer: &mut W, index: &WorkspaceIndex, uri: &str) -> std::io::Result<()> {
    let items = index.diagnostics_for(uri).iter().map(|d| {
        #[cfg(feature = "industrial-lsp")]
        if let Ok(raw) = crate::json_rpc::encode_lsp_diagnostic_json(d.line, 0, &d.message, &d.code)
            && let Ok(val) = parse_json(&raw)
        {
            return val;
        }
        let line = i64::from(d.line);
        obj([
            ("range", lsp_range(line, 0, line, 1)),
            ("severity", JsonVal::Int(1)),
            ("code", s(&d.code)),
            ("source", s("gift-lsp")),
            ("message", s(&d.message)),
        ])
    }).collect();
    send_lsp(writer, &json_rpc_notification("textDocument/publishDiagnostics", obj([("uri", s(uri)), ("diagnostics", JsonVal::Array(items))])))
}

fn send_lsp<W: Write>(writer: &mut W, msg: &JsonVal) -> std::io::Result<()> {
    write_lsp_frame(writer, &msg.to_json_string())
}

fn send_mcp<W: Write>(writer: &mut W, msg: &JsonVal) -> std::io::Result<()> {
    writeln!(writer, "{}", msg.to_json_string())?;
    writer.flush()
}

fn word_at(index: &WorkspaceIndex, params: Option<&JsonVal>) -> Option<String> {
    let (uri, pos) = extract_text_doc_position(params)?;
    index.word_at_position(uri, &pos)
}

fn extract_text_doc_uri(params: Option<&JsonVal>) -> Option<&str> {
    params?.get("textDocument")?.get("uri")?.as_str()
}

fn extract_did_open(params: Option<&JsonVal>) -> Option<(&str, &str)> {
    let td = params?.get("textDocument")?;
    Some((td.get("uri")?.as_str()?, td.get("text")?.as_str()?))
}

fn extract_did_change(params: Option<&JsonVal>) -> Option<(&str, &str)> {
    Some((extract_text_doc_uri(params)?, params?.get("contentChanges")?.as_array()?.last()?.get("text")?.as_str()?))
}

fn extract_text_doc_position(params: Option<&JsonVal>) -> Option<(&str, LspPosition)> {
    let uri = extract_text_doc_uri(params)?;
    let pos = params?.get("position")?;
    Some((uri, LspPosition {
        line: u32::try_from(pos.get("line")?.as_i64()?).ok()?,
        character_utf16: u32::try_from(pos.get("character")?.as_i64()?).ok()?,
    }))
}

fn lsp_range(start_line: i64, start_char: i64, end_line: i64, end_char: i64) -> JsonVal {
    let pt = |l, c| obj([("line", JsonVal::Int(l)), ("character", JsonVal::Int(c))]);
    obj([("start", pt(start_line, start_char)), ("end", pt(end_line, end_char))])
}

fn s(v: impl Into<String>) -> JsonVal { JsonVal::Str(v.into()) }

fn obj<const N: usize>(entries: [(&'static str, JsonVal); N]) -> JsonVal {
    JsonVal::Object(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}
