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

enum RpcRead {
    Msg(JsonVal),
    Skip,
    IoErr,
}

/// Runs a synchronous LSP 3.17 stdio server loop over `Content-Length` framed JSON-RPC 2.0.
pub fn serve_lsp<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    index: &mut WorkspaceIndex,
) -> i32 {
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
                && send_lsp(
                    &mut writer,
                    &json_rpc_error(req_id, ERR_SERVER_NOT_INITIALIZED, "Server not initialized"),
                )
                .is_err()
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
                    if let Ok(raw) =
                        crate::json_rpc::build_initialize_result_json("gift-lsp", "0.2.0")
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
                    json_rpc_result(
                        req_id,
                        obj([
                            ("capabilities", caps),
                            (
                                "serverInfo",
                                obj([("name", s("gift-lsp")), ("version", s("0.2.0"))]),
                            ),
                        ]),
                    )
                })
            }
            "initialized" => None,
            "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didClose" => {
                let diag_uri = match method {
                    "textDocument/didOpen" => extract_did_open(params).map(|(u, t)| {
                        index.update_document(u, t);
                        u
                    }),
                    "textDocument/didChange" => extract_did_change(params).map(|(u, t)| {
                        index.update_document(u, t);
                        u
                    }),
                    _ => extract_text_doc_uri(params).inspect(|u| {
                        index.remove_document(u);
                    }),
                };
                if let Some(uri) = diag_uri
                    && publish_diagnostics(&mut writer, index, uri).is_err()
                {
                    return 1;
                }
                None
            }
            "textDocument/hover" => id.map(|req_id| {
                let res = word_at(index, params)
                    .and_then(|w| index.hover(&w))
                    .map_or(JsonVal::Null, |md| {
                        obj([("contents", obj([("kind", s("markdown")), ("value", s(md))]))])
                    });
                json_rpc_result(req_id, res)
            }),
            "textDocument/definition" => id.map(|req_id| {
                let res = word_at(index, params)
                    .and_then(|w| index.goto_definition(&w))
                    .map_or(JsonVal::Null, |sym| {
                        let len = i64::try_from(sym.name.len()).unwrap_or(0);
                        obj([
                            ("uri", s(&sym.uri)),
                            (
                                "range",
                                lsp_range(i64::from(sym.line), 0, i64::from(sym.line), len),
                            ),
                        ])
                    });
                json_rpc_result(req_id, res)
            }),
            "textDocument/formatting" => id.map(|req_id| {
                let edits = extract_text_doc_uri(params)
                    .and_then(|uri| index.document_text(uri))
                    .and_then(|src| {
                        format_source(src, &FormatConfig::default())
                            .ok()
                            .map(|formatted| {
                                let lc = LineIndex::new(src)
                                    .line_col(u32::try_from(src.len()).unwrap_or(u32::MAX));
                                vec![obj([
                                    (
                                        "range",
                                        lsp_range(
                                            0,
                                            0,
                                            i64::from(lc.line),
                                            i64::from(lc.col_utf16),
                                        ),
                                    ),
                                    ("newText", s(formatted)),
                                ])]
                            })
                    })
                    .unwrap_or_default();
                json_rpc_result(req_id, JsonVal::Array(edits))
            }),
            #[cfg(feature = "industrial-lsp")]
            "textDocument/completion" => {
                id.map(|req_id| dispatch_completion(req_id, index, params))
            }
            #[cfg(feature = "industrial-lsp")]
            "textDocument/references" => {
                id.map(|req_id| dispatch_references(req_id, index, params))
            }
            #[cfg(feature = "industrial-lsp")]
            "textDocument/prepareRename" => {
                id.map(|req_id| dispatch_prepare_rename(req_id, index, params))
            }
            #[cfg(feature = "industrial-lsp")]
            "textDocument/rename" => id.map(|req_id| dispatch_rename(req_id, index, params)),
            #[cfg(feature = "industrial-lsp")]
            "textDocument/codeAction" => {
                id.map(|req_id| dispatch_code_action(req_id, index, params))
            }
            #[cfg(feature = "industrial-lsp")]
            "textDocument/semanticTokens/full" => {
                id.map(|req_id| dispatch_semantic_tokens(req_id, index, params))
            }
            "shutdown" => {
                shutdown_requested = true;
                id.map(|req_id| json_rpc_result(req_id, JsonVal::Null))
            }
            other => id.map(|req_id| {
                json_rpc_error(
                    req_id,
                    ERR_METHOD_NOT_FOUND,
                    format!("Method not found: {other}"),
                )
            }),
        };
        if let Some(msg) = resp
            && send_lsp(&mut writer, &msg).is_err()
        {
            return 1;
        }
    }
}

#[cfg(feature = "industrial-lsp")]
fn to_json_val<T: serde::Serialize>(req_id: JsonVal, value: &T) -> JsonVal {
    match serde_json::to_string(value).and_then(|raw| {
        parse_json(&raw).map_err(|_| serde::ser::Error::custom("json roundtrip failed"))
    }) {
        Ok(val) => json_rpc_result(req_id, val),
        Err(err) => json_rpc_error(req_id, ERR_INVALID_PARAMS, err.to_string()),
    }
}

#[cfg(feature = "industrial-lsp")]
fn dispatch_completion(
    req_id: JsonVal,
    index: &WorkspaceIndex,
    params: Option<&JsonVal>,
) -> JsonVal {
    let Some((uri, pos)) = extract_text_doc_position(params) else {
        return json_rpc_error(
            req_id,
            ERR_INVALID_PARAMS,
            "Missing textDocument or position",
        );
    };
    let resp = crate::ide_features::completion(index, uri, &pos);
    to_json_val(req_id, &resp)
}

#[cfg(feature = "industrial-lsp")]
fn dispatch_references(
    req_id: JsonVal,
    index: &WorkspaceIndex,
    params: Option<&JsonVal>,
) -> JsonVal {
    let Some((uri, pos)) = extract_text_doc_position(params) else {
        return json_rpc_error(
            req_id,
            ERR_INVALID_PARAMS,
            "Missing textDocument or position",
        );
    };
    let include_decl = params
        .and_then(|p| p.get("context"))
        .and_then(|c| c.get("includeDeclaration"))
        .and_then(JsonVal::as_bool)
        .unwrap_or(true);
    let locs = crate::ide_features::references(index, uri, &pos, include_decl);
    to_json_val(req_id, &locs)
}

#[cfg(feature = "industrial-lsp")]
fn dispatch_prepare_rename(
    req_id: JsonVal,
    index: &WorkspaceIndex,
    params: Option<&JsonVal>,
) -> JsonVal {
    let Some((uri, pos)) = extract_text_doc_position(params) else {
        return json_rpc_error(
            req_id,
            ERR_INVALID_PARAMS,
            "Missing textDocument or position",
        );
    };
    match crate::ide_features::prepare_rename(index, uri, &pos) {
        Ok(Some(prepared)) => to_json_val(req_id, &prepared),
        Ok(None) => json_rpc_result(req_id, JsonVal::Null),
        Err((code, msg)) => json_rpc_error(req_id, code, msg),
    }
}

#[cfg(feature = "industrial-lsp")]
fn dispatch_rename(req_id: JsonVal, index: &WorkspaceIndex, params: Option<&JsonVal>) -> JsonVal {
    let Some((uri, pos)) = extract_text_doc_position(params) else {
        return json_rpc_error(
            req_id,
            ERR_INVALID_PARAMS,
            "Missing textDocument or position",
        );
    };
    let Some(new_name) = params
        .and_then(|p| p.get("newName"))
        .and_then(JsonVal::as_str)
    else {
        return json_rpc_error(req_id, ERR_INVALID_PARAMS, "Missing newName");
    };
    match crate::ide_features::rename(index, uri, &pos, new_name) {
        Ok(edit) => to_json_val(req_id, &edit),
        Err((code, msg)) => json_rpc_error(req_id, code, msg),
    }
}

#[cfg(feature = "industrial-lsp")]
fn dispatch_code_action(
    req_id: JsonVal,
    index: &WorkspaceIndex,
    params: Option<&JsonVal>,
) -> JsonVal {
    let Some(uri) = extract_text_doc_uri(params) else {
        return json_rpc_error(req_id, ERR_INVALID_PARAMS, "Missing textDocument.uri");
    };
    let range = extract_lsp_range(params).unwrap_or_else(|| {
        lsp_types::Range::new(
            lsp_types::Position::new(0, 0),
            lsp_types::Position::new(0, 0),
        )
    });
    let actions = crate::ide_features::code_actions(index, uri, range);
    to_json_val(req_id, &actions)
}

#[cfg(feature = "industrial-lsp")]
fn dispatch_semantic_tokens(
    req_id: JsonVal,
    index: &WorkspaceIndex,
    params: Option<&JsonVal>,
) -> JsonVal {
    let Some(uri) = extract_text_doc_uri(params) else {
        return json_rpc_error(req_id, ERR_INVALID_PARAMS, "Missing textDocument.uri");
    };
    let tokens = crate::ide_features::semantic_tokens_full(index, uri);
    to_json_val(req_id, &tokens)
}

#[cfg(feature = "industrial-lsp")]
fn extract_lsp_range(params: Option<&JsonVal>) -> Option<lsp_types::Range> {
    let range = params?.get("range")?;
    let start = range.get("start")?;
    let end = range.get("end")?;
    Some(lsp_types::Range::new(
        lsp_types::Position::new(
            u32::try_from(start.get("line")?.as_i64()?).ok()?,
            u32::try_from(start.get("character")?.as_i64()?).ok()?,
        ),
        lsp_types::Position::new(
            u32::try_from(end.get("line")?.as_i64()?).ok()?,
            u32::try_from(end.get("character")?.as_i64()?).ok()?,
        ),
    ))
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
        let msg = match parse_rpc_msg(trimmed, &mut writer, send_mcp) {
            RpcRead::Msg(m) => m,
            RpcRead::Skip => continue,
            RpcRead::IoErr => return 1,
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(JsonVal::as_str).unwrap_or("");
        let params = msg.get("params");

        let resp = match method {
            "initialize" => id.map(|req_id| {
                json_rpc_result(
                    req_id,
                    obj([
                        ("protocolVersion", s("2024-11-05")),
                        (
                            "capabilities",
                            obj([("tools", obj([("listChanged", JsonVal::Bool(false))]))]),
                        ),
                        (
                            "serverInfo",
                            obj([("name", s("gift-mcp")), ("version", s("0.2.0"))]),
                        ),
                    ]),
                )
            }),
            "notifications/initialized" => None,
            "ping" => id.map(|req_id| json_rpc_result(req_id, obj([]))),
            "tools/list" => id.map(|req_id| {
                let tools = McpTool::ALL.iter().map(|&t| mcp_tool_schema(t)).collect();
                json_rpc_result(req_id, obj([("tools", JsonVal::Array(tools))]))
            }),
            "tools/call" => id.map(|req_id| handle_mcp_tool_call(req_id, params, index)),
            other => id.map(|req_id| {
                json_rpc_error(
                    req_id,
                    ERR_METHOD_NOT_FOUND,
                    format!("Method not found: {other}"),
                )
            }),
        };
        if let Some(msg) = resp
            && send_mcp(&mut writer, &msg).is_err()
        {
            return 1;
        }
    }
}

fn parse_rpc_msg<W: Write>(
    raw: &str,
    writer: &mut W,
    send: fn(&mut W, &JsonVal) -> std::io::Result<()>,
) -> RpcRead {
    let msg = match parse_json(raw) {
        Ok(v) => v,
        Err(err) => {
            return if send(
                writer,
                &json_rpc_error(
                    JsonVal::Null,
                    ERR_PARSE_ERROR,
                    format!("Parse error: {err}"),
                ),
            )
            .is_err()
            {
                RpcRead::IoErr
            } else {
                RpcRead::Skip
            };
        }
    };
    if msg.get("method").and_then(JsonVal::as_str).is_none() {
        if let Some(req_id) = msg.get("id").cloned()
            && send(
                writer,
                &json_rpc_error(req_id, ERR_INVALID_REQUEST, "Invalid Request"),
            )
            .is_err()
        {
            return RpcRead::IoErr;
        }
        return RpcRead::Skip;
    }
    RpcRead::Msg(msg)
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
    let (tool, req_key) = match tool_name {
        "gift.check_document" => (McpTool::CheckDocument, "uri"),
        "gift.hover_symbol" => (McpTool::HoverSymbol, "symbol"),
        "gift.goto_definition" => (McpTool::GotoDefinition, "symbol"),
        "gift.gfi2_summary" => (McpTool::Gfi2Summary, "uri"),
        other => {
            return json_rpc_error(req_id, ERR_INVALID_PARAMS, format!("Unknown tool: {other}"));
        }
    };
    let Some(arg_val) = args.and_then(|a| a.get(req_key)).and_then(JsonVal::as_str) else {
        return json_rpc_error(
            req_id,
            ERR_INVALID_PARAMS,
            format!("Missing required argument: {req_key}"),
        );
    };
    if matches!(tool, McpTool::CheckDocument)
        && let Some(text) = args.and_then(|a| a.get("text")).and_then(JsonVal::as_str)
    {
        index.update_document(arg_val, text);
    }
    let payload = handle_mcp_request(index, tool, arg_val);
    json_rpc_result(
        req_id,
        obj([
            (
                "content",
                JsonVal::Array(vec![obj([("type", s("text")), ("text", s(payload))])]),
            ),
            ("isError", JsonVal::Bool(false)),
        ]),
    )
}

fn mcp_tool_schema(tool: McpTool) -> JsonVal {
    let (desc, req, opt_text) = match tool {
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
    let mut props = BTreeMap::from([(req.to_string(), obj([("type", s("string"))]))]);
    if opt_text {
        props.insert("text".to_string(), obj([("type", s("string"))]));
    }
    let schema = obj([
        ("type", s("object")),
        ("properties", JsonVal::Object(props)),
        ("required", JsonVal::Array(vec![s(req)])),
    ]);
    obj([
        ("name", s(tool.name())),
        ("description", s(desc)),
        ("inputSchema", schema),
    ])
}

fn publish_diagnostics<W: Write>(
    writer: &mut W,
    index: &WorkspaceIndex,
    uri: &str,
) -> std::io::Result<()> {
    let items = index
        .diagnostics_for(uri)
        .iter()
        .map(|d| {
            #[cfg(feature = "industrial-lsp")]
            if let Ok(raw) =
                crate::json_rpc::encode_lsp_diagnostic_json(d.line, 0, &d.message, &d.code)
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
        })
        .collect();
    send_lsp(
        writer,
        &json_rpc_notification(
            "textDocument/publishDiagnostics",
            obj([("uri", s(uri)), ("diagnostics", JsonVal::Array(items))]),
        ),
    )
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
    Some((
        extract_text_doc_uri(params)?,
        params?
            .get("contentChanges")?
            .as_array()?
            .last()?
            .get("text")?
            .as_str()?,
    ))
}

fn extract_text_doc_position(params: Option<&JsonVal>) -> Option<(&str, LspPosition)> {
    let uri = extract_text_doc_uri(params)?;
    let pos = params?.get("position")?;
    Some((
        uri,
        LspPosition {
            line: u32::try_from(pos.get("line")?.as_i64()?).ok()?,
            character_utf16: u32::try_from(pos.get("character")?.as_i64()?).ok()?,
        },
    ))
}

fn lsp_range(start_line: i64, start_char: i64, end_line: i64, end_char: i64) -> JsonVal {
    let pt = |l, c| obj([("line", JsonVal::Int(l)), ("character", JsonVal::Int(c))]);
    obj([
        ("start", pt(start_line, start_char)),
        ("end", pt(end_line, end_char)),
    ])
}

fn s(v: impl Into<String>) -> JsonVal {
    JsonVal::Str(v.into())
}

fn obj<const N: usize>(entries: [(&'static str, JsonVal); N]) -> JsonVal {
    JsonVal::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

#[cfg(all(test, feature = "industrial-lsp"))]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn push_frame(buf: &mut Vec<u8>, payload: &str) {
        write_lsp_frame(buf, payload).expect("write LSP frame");
    }

    fn read_frames(bytes: Vec<u8>) -> Vec<serde_json::Value> {
        let mut cursor = Cursor::new(bytes);
        let mut out = Vec::new();
        while let Some(raw) = read_lsp_frame(&mut cursor).expect("read LSP frame") {
            out.push(serde_json::from_str(&raw).expect("valid JSON-RPC frame"));
        }
        out
    }

    fn frame_by_id(frames: &[serde_json::Value], id: i64) -> &serde_json::Value {
        frames
            .iter()
            .find(|f| f.get("id").and_then(serde_json::Value::as_i64) == Some(id))
            .expect("response frame with matching id")
    }

    #[test]
    fn lsp_e2e_stdio_ide_features_roundtrip() {
        let doc_a = concat!(
            "type Account = {\n",
            "  #1 balance: I64\n",
            "  #2 owner: String\n",
            "}\n",
            "fn deposit(acc: Account, unused_fee: I64) -> I64 {\n",
            "  acc.balance\n",
            "}\n",
            "use std.\n",
        );
        let doc_b = concat!(
            "fn main(acct: Account) -> I64 {\n",
            "  deposit(acct, 10)\n",
            "}\n",
        );

        let mut input = Vec::new();
        // 1: initialize
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#,
        );
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
        );

        // didOpen doc_a & doc_b
        let open_a = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace/account.gift",
                    "languageId": "gift",
                    "version": 1,
                    "text": doc_a,
                }
            }
        });
        let open_b = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace/main.gift",
                    "languageId": "gift",
                    "version": 1,
                    "text": doc_b,
                }
            }
        });
        push_frame(&mut input, &open_a.to_string());
        push_frame(&mut input, &open_b.to_string());

        // 2: completion after `use std.` (line 7, char 8)
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":7,"character":8}}}"#,
        );
        // 3: completion for struct fields after `acc.` (line 5, char 6 -> right after dot)
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":5,"character":6}}}"#,
        );
        // 4: completion for general context (keywords + in-scope params + functions) at line 5, char 2
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":5,"character":2}}}"#,
        );
        // 5: references for `deposit` with includeDeclaration = true (line 4, char 4)
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/references","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4},"context":{"includeDeclaration":true}}}"#,
        );
        // 6: references for `deposit` with includeDeclaration = false
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/references","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4},"context":{"includeDeclaration":false}}}"#,
        );
        // 7: prepareRename on valid identifier `deposit`
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4}}}"#,
        );
        // 8: prepareRename on Gift keyword `fn` (line 4, char 0) -> must reject cleanly
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":0}}}"#,
        );
        // 9: rename `deposit` -> `credit` across both workspace documents
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/rename","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4},"newName":"credit"}}"#,
        );
        // 10: codeAction on `unused_fee` (line 4, char 28)
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/codeAction","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"range":{"start":{"line":4,"character":28},"end":{"line":4,"character":38}},"context":{"diagnostics":[]}}}"#,
        );
        // 11: semanticTokens/full on `main.gift`
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":"file:///workspace/main.gift"}}}"#,
        );
        // 12: shutdown + exit
        push_frame(
            &mut input,
            r#"{"jsonrpc":"2.0","id":12,"method":"shutdown"}"#,
        );
        push_frame(&mut input, r#"{"jsonrpc":"2.0","method":"exit"}"#);

        let mut output = Vec::new();
        let mut index = WorkspaceIndex::new();
        let exit_code = serve_lsp(Cursor::new(input), &mut output, &mut index);
        assert_eq!(exit_code, 0);

        let frames = read_frames(output);

        // Verify initialize capabilities
        let init_caps = &frame_by_id(&frames, 1)["result"]["capabilities"];
        assert!(init_caps["completionProvider"].is_object());
        assert_eq!(init_caps["referencesProvider"], serde_json::json!(true));
        assert_eq!(
            init_caps["renameProvider"]["prepareProvider"],
            serde_json::json!(true)
        );
        assert!(init_caps["codeActionProvider"].is_object());
        let legend = &init_caps["semanticTokensProvider"]["legend"];
        assert!(
            legend["tokenTypes"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        );
        assert!(
            legend["tokenModifiers"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        );

        // Verify `use std.` completions
        let std_items = frame_by_id(&frames, 2)["result"]
            .as_array()
            .expect("std completion array");
        let std_labels: Vec<&str> = std_items
            .iter()
            .filter_map(|i| i["label"].as_str())
            .collect();
        assert!(std_labels.contains(&"io"));
        assert!(std_labels.contains(&"ledger"));
        assert!(std_labels.contains(&"math"));

        // Verify struct field completions after `acc.`
        let field_items = frame_by_id(&frames, 3)["result"]
            .as_array()
            .expect("field completion array");
        let field_labels: Vec<&str> = field_items
            .iter()
            .filter_map(|i| i["label"].as_str())
            .collect();
        assert!(field_labels.contains(&"balance"));
        assert!(field_labels.contains(&"owner"));

        // Verify general completions (keywords + in-scope params + functions)
        let gen_items = frame_by_id(&frames, 4)["result"]
            .as_array()
            .expect("general completion array");
        let gen_labels: Vec<&str> = gen_items
            .iter()
            .filter_map(|i| i["label"].as_str())
            .collect();
        assert!(gen_labels.contains(&"fn"));
        assert!(gen_labels.contains(&"keep"));
        assert!(gen_labels.contains(&"acc"));
        assert!(gen_labels.contains(&"deposit"));

        // Verify workspace references (includeDeclaration = true -> 2 hits across 2 files)
        let refs_all = frame_by_id(&frames, 5)["result"]
            .as_array()
            .expect("references array");
        assert_eq!(refs_all.len(), 2);
        // includeDeclaration = false -> only call site in main.gift
        let refs_no_decl = frame_by_id(&frames, 6)["result"]
            .as_array()
            .expect("references no decl");
        assert_eq!(refs_no_decl.len(), 1);
        assert_eq!(refs_no_decl[0]["uri"], "file:///workspace/main.gift");

        // Verify prepareRename on valid identifier vs keyword
        let prep_ok = &frame_by_id(&frames, 7)["result"];
        assert_eq!(prep_ok["placeholder"], "deposit");
        assert!(prep_ok["range"].is_object());

        let prep_kw = &frame_by_id(&frames, 8)["error"];
        assert_eq!(prep_kw["code"], ERR_INVALID_PARAMS);

        // Verify rename WorkspaceEdit updates both documents
        let changes = frame_by_id(&frames, 9)["result"]["changes"]
            .as_object()
            .expect("changes map");
        assert_eq!(changes.len(), 2);
        assert_eq!(
            changes["file:///workspace/account.gift"][0]["newText"],
            "credit"
        );
        assert_eq!(
            changes["file:///workspace/main.gift"][0]["newText"],
            "credit"
        );

        // Verify codeAction returns all 3 action categories
        let actions = frame_by_id(&frames, 10)["result"]
            .as_array()
            .expect("codeAction array");
        let titles: Vec<&str> = actions.iter().filter_map(|a| a["title"].as_str()).collect();
        assert!(
            titles
                .iter()
                .any(|t| t.contains("Prefix unused identifier `unused_fee` with `_`"))
        );
        assert!(titles.iter().any(|t| t.contains("Format Gift document")));
        assert!(titles.iter().any(|t| t.contains("Insert contract clause")));

        // Verify semanticTokens/full produces valid 5-tuple delta-encoded stream
        let sem_data = frame_by_id(&frames, 11)["result"]["data"]
            .as_array()
            .expect("semanticTokens data array");
        assert!(!sem_data.is_empty());
        assert_eq!(sem_data.len() % 5, 0);
        // First token in main.gift is `fn` at (0, 0), len 2, tokenType 0 (keyword), mod 0
        assert_eq!(sem_data[0], 0);
        assert_eq!(sem_data[1], 0);
        assert_eq!(sem_data[2], 2);
        assert_eq!(sem_data[3], 0);
        assert_eq!(sem_data[4], 0);
        // Second token is `main` on same line (deltaLine=0, deltaStart=3, len=4, tokenType=2 function, mod=1 declaration)
        assert_eq!(sem_data[5], 0);
        assert_eq!(sem_data[6], 3);
        assert_eq!(sem_data[7], 4);
        assert_eq!(sem_data[8], 2);
        assert_eq!(sem_data[9], 1);
    }
}
