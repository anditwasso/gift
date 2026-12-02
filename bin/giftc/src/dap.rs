// SPDX-License-Identifier: MPL-2.0
//! Debug Adapter Protocol (DAP) stdio server for `giftc debug --dap`.
//!
//! Uses strict CRLF `Content-Length: N\r\n\r\n` framing, structured JSON parsing
//! via [`gift_lsp::json_rpc::parse_json`], deterministic `BTreeMap`/`BTreeSet`
//! state, bounded step-history ring, and automatic `Secret<T>` variable redaction.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::Path;

use gift_ir::module::UpqModule;
use gift_ir::span::LineIndex;
use gift_ir::upq::NodeId;
use gift_lsp::json_rpc::{JsonVal, parse_json};

const DAP_MAX_FRAME_BYTES: usize = 1024 * 1024;
const DAP_HISTORY_CAP: usize = 256;

#[derive(Debug, Clone)]
struct LocalVar {
    name: String,
    value: String,
    ty_name: String,
    is_secret: bool,
}

#[derive(Debug, Clone)]
struct StepFrame {
    fn_name: String,
    line: u32,
    column: u32,
    locals: Vec<LocalVar>,
}

/// Stateful DAP debugging session over a single Gift program.
struct DapSession {
    next_seq: u64,
    program_path: String,
    program_loaded: bool,
    stop_on_entry: bool,
    frames: Vec<StepFrame>,
    pc: usize,
    breakpoints: BTreeMap<String, BTreeSet<u32>>,
    history: VecDeque<usize>,
}

impl DapSession {
    fn new(program: Option<&str>) -> Self {
        Self {
            next_seq: 1,
            program_path: program.unwrap_or("").to_owned(),
            program_loaded: false,
            stop_on_entry: true,
            frames: Vec::new(),
            pc: 0,
            breakpoints: BTreeMap::new(),
            history: VecDeque::with_capacity(DAP_HISTORY_CAP),
        }
    }

    fn alloc_seq(&mut self) -> i64 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        i64::try_from(s).unwrap_or(i64::MAX)
    }

    fn load_program(&mut self, path: &str, stop_on_entry: bool) {
        self.program_path = path.to_owned();
        self.stop_on_entry = stop_on_entry;
        self.pc = 0;
        self.history.clear();
        self.frames.clear();
        self.program_loaded = false;

        if !path.is_empty()
            && Path::new(path).is_file()
            && let Ok((source, front)) = crate::load_and_compile(path)
        {
            self.frames = build_step_frames(&source, &front.module);
            self.program_loaded = true;
        }
        if self.frames.is_empty() {
            self.frames.push(StepFrame {
                fn_name: String::from("main"),
                line: 1,
                column: 1,
                locals: Vec::new(),
            });
        }
    }

    fn current_frame(&self) -> &StepFrame {
        let idx = self.pc.min(self.frames.len().saturating_sub(1));
        &self.frames[idx]
    }

    fn push_history(&mut self, pc: usize) {
        if self.history.len() >= DAP_HISTORY_CAP {
            let _ = self.history.pop_front();
        }
        self.history.push_back(pc);
    }

    fn has_breakpoint_at(&self, line: u32) -> bool {
        if let Some(lines) = self.breakpoints.get(&self.program_path)
            && lines.contains(&line)
        {
            return true;
        }
        let target_name = Path::new(&self.program_path).file_name();
        self.breakpoints.iter().any(|(bp_path, lines)| {
            lines.contains(&line)
                && (bp_path.is_empty()
                    || (target_name.is_some() && Path::new(bp_path).file_name() == target_name))
        })
    }

    fn emit_response<W: io::Write>(
        &mut self,
        writer: &mut W,
        req_seq: i64,
        command: &str,
        success: bool,
        body: Option<JsonVal>,
        message: Option<&str>,
    ) -> Result<(), String> {
        let mut fields = BTreeMap::new();
        fields.insert(String::from("seq"), JsonVal::Int(self.alloc_seq()));
        fields.insert(String::from("type"), JsonVal::Str(String::from("response")));
        fields.insert(String::from("request_seq"), JsonVal::Int(req_seq));
        fields.insert(String::from("success"), JsonVal::Bool(success));
        fields.insert(String::from("command"), JsonVal::Str(command.to_owned()));
        if let Some(b) = body {
            fields.insert(String::from("body"), b);
        }
        if let Some(msg) = message {
            fields.insert(String::from("message"), JsonVal::Str(msg.to_owned()));
        }
        write_dap_frame(writer, &JsonVal::Object(fields).to_json_string())
    }

    fn emit_event<W: io::Write>(
        &mut self,
        writer: &mut W,
        event: &str,
        body: Option<JsonVal>,
    ) -> Result<(), String> {
        let mut fields = BTreeMap::new();
        fields.insert(String::from("seq"), JsonVal::Int(self.alloc_seq()));
        fields.insert(String::from("type"), JsonVal::Str(String::from("event")));
        fields.insert(String::from("event"), JsonVal::Str(event.to_owned()));
        if let Some(b) = body {
            fields.insert(String::from("body"), b);
        }
        write_dap_frame(writer, &JsonVal::Object(fields).to_json_string())
    }

    fn emit_stopped<W: io::Write>(&mut self, writer: &mut W, reason: &str) -> Result<(), String> {
        let body = json_obj(&[
            ("reason", JsonVal::Str(reason.to_owned())),
            ("threadId", JsonVal::Int(1)),
            ("allThreadsStopped", JsonVal::Bool(true)),
        ]);
        self.emit_event(writer, "stopped", Some(body))
    }

    fn emit_exited_and_terminated<W: io::Write>(&mut self, writer: &mut W) -> Result<(), String> {
        let exit_body = json_obj(&[("exitCode", JsonVal::Int(0))]);
        self.emit_event(writer, "exited", Some(exit_body))?;
        self.emit_event(writer, "terminated", None)
    }

    fn handle_request<W: io::Write>(
        &mut self,
        writer: &mut W,
        req: &JsonVal,
    ) -> Result<bool, String> {
        let req_seq = req.get("seq").and_then(JsonVal::as_i64).unwrap_or(0);
        let cmd = req.get("command").and_then(JsonVal::as_str).unwrap_or("");
        let args = req.get("arguments");

        match cmd {
            "initialize" => {
                let body = json_obj(&[
                    ("supportsConfigurationDoneRequest", JsonVal::Bool(true)),
                    ("supportsTerminateRequest", JsonVal::Bool(true)),
                    ("supportsStepBack", JsonVal::Bool(true)),
                    ("supportsEvaluateForHovers", JsonVal::Bool(true)),
                    ("supportsGotoTargetsRequest", JsonVal::Bool(true)),
                    ("supportsSingleThreadExecutionRequests", JsonVal::Bool(true)),
                ]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
                self.emit_event(writer, "initialized", None)?;
            }
            "launch" => {
                let prog = args
                    .and_then(|a| a.get("program"))
                    .and_then(JsonVal::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.program_path.clone());
                let stop_on_entry = args
                    .and_then(|a| a.get("stopOnEntry"))
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(true);
                self.load_program(&prog, stop_on_entry);
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
            }
            "setBreakpoints" => {
                let path = args
                    .and_then(|a| a.get("source"))
                    .and_then(|s| s.get("path"))
                    .and_then(JsonVal::as_str)
                    .unwrap_or("")
                    .to_owned();
                let mut lines = BTreeSet::new();
                if let Some(bps) = args
                    .and_then(|a| a.get("breakpoints"))
                    .and_then(JsonVal::as_array)
                {
                    for bp in bps {
                        if let Some(line) = bp.get("line").and_then(JsonVal::as_i64)
                            && let Ok(line_u32) = u32::try_from(line)
                            && line_u32 > 0
                        {
                            lines.insert(line_u32);
                        }
                    }
                }
                let verified_bps: Vec<JsonVal> = lines
                    .iter()
                    .map(|&line| {
                        json_obj(&[
                            ("verified", JsonVal::Bool(true)),
                            ("line", JsonVal::Int(i64::from(line))),
                        ])
                    })
                    .collect();
                self.breakpoints.insert(path, lines);
                let body = json_obj(&[("breakpoints", JsonVal::Array(verified_bps))]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
            }
            "configurationDone" => {
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
                if self.stop_on_entry && self.program_loaded {
                    self.emit_stopped(writer, "entry")?;
                }
            }
            "threads" => {
                let body = json_obj(&[(
                    "threads",
                    JsonVal::Array(vec![json_obj(&[
                        ("id", JsonVal::Int(1)),
                        ("name", JsonVal::Str(String::from("gift-main"))),
                    ])]),
                )]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
            }
            "stackTrace" => {
                let frame = self.current_frame().clone();
                let source = json_obj(&[("path", JsonVal::Str(self.program_path.clone()))]);
                let sf = json_obj(&[
                    ("id", JsonVal::Int(1)),
                    ("name", JsonVal::Str(frame.fn_name)),
                    ("source", source),
                    ("line", JsonVal::Int(i64::from(frame.line))),
                    ("column", JsonVal::Int(i64::from(frame.column))),
                ]);
                let body = json_obj(&[
                    ("stackFrames", JsonVal::Array(vec![sf])),
                    ("totalFrames", JsonVal::Int(1)),
                ]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
            }
            "scopes" => {
                let locals_scope = json_obj(&[
                    ("name", JsonVal::Str(String::from("Locals"))),
                    ("variablesReference", JsonVal::Int(1)),
                    ("expensive", JsonVal::Bool(false)),
                ]);
                let body = json_obj(&[("scopes", JsonVal::Array(vec![locals_scope]))]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
            }
            "variables" => {
                let vars: Vec<JsonVal> = self
                    .current_frame()
                    .locals
                    .iter()
                    .map(|v| {
                        let rendered_val = if v.is_secret || is_secret_type_name(&v.ty_name) {
                            String::from("<REDACTED:Secret>")
                        } else {
                            v.value.clone()
                        };
                        json_obj(&[
                            ("name", JsonVal::Str(v.name.clone())),
                            ("value", JsonVal::Str(rendered_val)),
                            ("type", JsonVal::Str(v.ty_name.clone())),
                            ("variablesReference", JsonVal::Int(0)),
                        ])
                    })
                    .collect();
                let body = json_obj(&[("variables", JsonVal::Array(vars))]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
            }
            "continue" => {
                let body = json_obj(&[("allThreadsContinued", JsonVal::Bool(true))]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
                let mut hit_bp = false;
                while self.pc + 1 < self.frames.len() {
                    let prev = self.pc;
                    self.push_history(prev);
                    self.pc += 1;
                    if self.has_breakpoint_at(self.frames[self.pc].line) {
                        hit_bp = true;
                        break;
                    }
                }
                if hit_bp {
                    self.emit_stopped(writer, "breakpoint")?;
                } else {
                    self.pc = self.frames.len().saturating_sub(1);
                    self.emit_exited_and_terminated(writer)?;
                }
            }
            "next" | "stepIn" => {
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
                let prev = self.pc;
                self.push_history(prev);
                if self.pc + 1 < self.frames.len() {
                    self.pc += 1;
                }
                self.emit_stopped(writer, "step")?;
            }
            "stepOut" => {
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
                let prev = self.pc;
                self.push_history(prev);
                let cur_fn = self.current_frame().fn_name.clone();
                if let Some(next_idx) = ((self.pc + 1)..self.frames.len())
                    .find(|&idx| self.frames[idx].fn_name != cur_fn)
                {
                    self.pc = next_idx;
                } else {
                    self.pc = self.frames.len().saturating_sub(1);
                }
                self.emit_stopped(writer, "step")?;
            }
            "pause" => {
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
                self.emit_stopped(writer, "pause")?;
            }
            "stepBack" => {
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
                if let Some(prev) = self.history.pop_back() {
                    self.pc = prev;
                }
                self.emit_stopped(writer, "step")?;
            }
            "reverseContinue" => {
                let body = json_obj(&[("allThreadsContinued", JsonVal::Bool(true))]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
                let mut hit_bp = false;
                while let Some(prev) = self.history.pop_back() {
                    self.pc = prev;
                    if self.has_breakpoint_at(self.frames[self.pc].line) {
                        hit_bp = true;
                        break;
                    }
                }
                if hit_bp {
                    self.emit_stopped(writer, "breakpoint")?;
                } else {
                    self.pc = 0;
                    self.emit_stopped(writer, "entry")?;
                }
            }
            "gotoTargets" => {
                let target_line = args
                    .and_then(|a| a.get("line"))
                    .and_then(JsonVal::as_i64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let targets: Vec<JsonVal> = self
                    .frames
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.line == target_line)
                    .map(|(idx, f)| {
                        json_obj(&[
                            (
                                "id",
                                JsonVal::Int(i64::try_from(idx + 1).unwrap_or(i64::MAX)),
                            ),
                            ("label", JsonVal::Str(format!("{}:{}", f.fn_name, f.line))),
                            ("line", JsonVal::Int(i64::from(f.line))),
                            ("column", JsonVal::Int(i64::from(f.column))),
                        ])
                    })
                    .collect();
                let body = json_obj(&[("targets", JsonVal::Array(targets))]);
                self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
            }
            "evaluate" => {
                let expr = args
                    .and_then(|a| a.get("expression"))
                    .and_then(JsonVal::as_str)
                    .unwrap_or("")
                    .trim();
                if expr.is_empty() {
                    self.emit_response(
                        writer,
                        req_seq,
                        cmd,
                        false,
                        None,
                        Some("empty evaluate expression"),
                    )?;
                } else if let Some(local) = self
                    .current_frame()
                    .locals
                    .iter()
                    .find(|v| v.name == expr)
                    .cloned()
                {
                    let rendered = if local.is_secret || is_secret_type_name(&local.ty_name) {
                        String::from("<REDACTED:Secret>")
                    } else {
                        local.value
                    };
                    let body = json_obj(&[
                        ("result", JsonVal::Str(rendered)),
                        ("type", JsonVal::Str(local.ty_name)),
                        ("variablesReference", JsonVal::Int(0)),
                    ]);
                    self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
                } else if is_secret_type_name(expr) || expr.to_ascii_lowercase().contains("secret")
                {
                    let body = json_obj(&[
                        ("result", JsonVal::Str(String::from("<REDACTED:Secret>"))),
                        ("type", JsonVal::Str(String::from("Secret"))),
                        ("variablesReference", JsonVal::Int(0)),
                    ]);
                    self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
                } else {
                    let body = json_obj(&[
                        ("result", JsonVal::Str(format!("<unevaluated:{expr}>"))),
                        ("type", JsonVal::Str(String::from("Unknown"))),
                        ("variablesReference", JsonVal::Int(0)),
                    ]);
                    self.emit_response(writer, req_seq, cmd, true, Some(body), None)?;
                }
            }
            "terminate" => {
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
                self.emit_exited_and_terminated(writer)?;
                return Ok(false);
            }
            "disconnect" => {
                self.emit_response(writer, req_seq, cmd, true, None, None)?;
                self.emit_event(writer, "terminated", None)?;
                return Ok(false);
            }
            _ => {
                self.emit_response(
                    writer,
                    req_seq,
                    cmd,
                    false,
                    None,
                    Some("unsupported DAP command"),
                )?;
            }
        }
        Ok(true)
    }
}

fn json_obj(entries: &[(&str, JsonVal)]) -> JsonVal {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert((*k).to_owned(), v.clone());
    }
    JsonVal::Object(map)
}

fn is_secret_type_name(ty_name: &str) -> bool {
    ty_name == "Secret" || ty_name.starts_with("Secret<") || ty_name.contains("Secret")
}

fn build_step_frames(source: &str, module: &UpqModule) -> Vec<StepFrame> {
    let line_index = LineIndex::new(source);
    let sig_names: BTreeMap<u64, String> = module
        .fn_sigs
        .iter()
        .map(|s| (s.fn_def_id, s.name.clone()))
        .collect();
    let type_info_by_id: BTreeMap<u32, (&str, bool)> = module
        .types
        .iter()
        .map(|t| (t.id.raw(), (t.name.as_str(), t.is_secret)))
        .collect();

    // Place entry function (`main`) first for intuitive step-on-entry experience.
    let mut arenas: Vec<_> = module.functions.iter().collect();
    if let Some(entry_id) = module.entry_fn_id {
        arenas.sort_by_key(|a| usize::from(a.fn_def_id != entry_id));
    }

    let mut frames = Vec::new();
    for arena in arenas {
        let fn_name = sig_names
            .get(&arena.fn_def_id)
            .cloned()
            .unwrap_or_else(|| format!("fn_{}", arena.fn_def_id));

        // Collect all locals declared in this function sorted by node id.
        let mut locals = Vec::new();
        let mut seen_names = BTreeSet::new();
        if let Some(local_map) = module.fn_local_names.get(&arena.fn_def_id) {
            for (&node_raw, var_name) in local_map {
                if !seen_names.insert(var_name.clone()) {
                    continue;
                }
                let ty_id = arena.types.get(node_raw as usize).map_or(0, |t| t.raw());
                let (ty_name, ty_is_secret) = type_info_by_id
                    .get(&ty_id)
                    .copied()
                    .unwrap_or(("Int", false));
                let is_secret = ty_is_secret
                    || is_secret_type_name(ty_name)
                    || var_name.to_ascii_lowercase().contains("secret");
                let value = if is_secret {
                    String::from("<REDACTED:Secret>")
                } else {
                    format!("<{ty_name}>")
                };
                locals.push(LocalVar {
                    name: var_name.clone(),
                    value,
                    ty_name: ty_name.to_owned(),
                    is_secret,
                });
            }
        }
        if let Some(param_names) = module.fn_param_names.get(&arena.fn_def_id) {
            let param_types = module
                .fn_sigs
                .iter()
                .find(|s| s.fn_def_id == arena.fn_def_id)
                .map(|s| s.param_types.as_slice())
                .unwrap_or(&[]);
            for (idx, pname) in param_names.iter().enumerate() {
                if !seen_names.insert(pname.clone()) {
                    continue;
                }
                let ty_id = param_types.get(idx).map_or(0, |t| t.raw());
                let (ty_name, ty_is_secret) = type_info_by_id
                    .get(&ty_id)
                    .copied()
                    .unwrap_or(("Int", false));
                let is_secret = ty_is_secret
                    || is_secret_type_name(ty_name)
                    || pname.to_ascii_lowercase().contains("secret");
                let value = if is_secret {
                    String::from("<REDACTED:Secret>")
                } else {
                    format!("<{ty_name}>")
                };
                locals.push(LocalVar {
                    name: pname.clone(),
                    value,
                    ty_name: ty_name.to_owned(),
                    is_secret,
                });
            }
        }

        // Collect distinct 1-based lines in source order from node debug spans.
        let mut line_cols: BTreeMap<u32, u32> = BTreeMap::new();
        for idx in 0..arena.nodes.len() {
            if let Ok(raw) = u32::try_from(idx)
                && let Some(span) = arena.node_span(NodeId(raw))
                && span.end > span.start
            {
                let lc = line_index.line_col(span.start);
                let line = lc.line.saturating_add(1);
                let col = lc.col_utf16.saturating_add(1);
                line_cols.entry(line).or_insert(col);
            }
        }
        if line_cols.is_empty() {
            line_cols.insert(1, 1);
        }
        for (line, column) in line_cols {
            frames.push(StepFrame {
                fn_name: fn_name.clone(),
                line,
                column,
                locals: locals.clone(),
            });
        }
    }
    frames
}

/// Writes a DAP message with strict CRLF `Content-Length: N\r\n\r\n` framing.
///
/// # Errors
///
/// Returns an error string if writing or flushing `writer` fails.
pub fn write_dap_frame<W: io::Write>(writer: &mut W, payload: &str) -> Result<(), String> {
    let header = format!("Content-Length: {}\r\n\r\n", payload.len());
    writer
        .write_all(header.as_bytes())
        .and_then(|()| writer.write_all(payload.as_bytes()))
        .and_then(|()| writer.flush())
        .map_err(|e| format!("dap write error: {e}"))
}

/// Reads a single DAP `Content-Length`-framed UTF-8 JSON payload.
///
/// # Errors
///
/// Returns an error string on I/O error, invalid/oversized `Content-Length`, or non-UTF-8 body.
pub fn read_dap_frame<R: io::BufRead>(reader: &mut R) -> Result<Option<String>, String> {
    let mut content_len: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("dap read error: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if content_len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case("Content-Length")
        {
            let parsed = v
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("invalid DAP Content-Length: {}", v.trim()))?;
            if parsed > DAP_MAX_FRAME_BYTES {
                return Err(format!("DAP frame exceeds {DAP_MAX_FRAME_BYTES} bytes"));
            }
            content_len = Some(parsed);
        }
    }
    let len = content_len.ok_or_else(|| String::from("missing DAP Content-Length header"))?;
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("dap body read error: {e}"))?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|e| format!("invalid UTF-8 DAP body: {e}"))
}

/// Runs the DAP session loop over `reader` and `writer`, returning the count of handled requests.
///
/// # Errors
///
/// Returns an error string on transport I/O, framing, or malformed JSON errors.
pub fn run_dap_server<R: io::BufRead, W: io::Write>(
    reader: &mut R,
    writer: &mut W,
    program: Option<&str>,
) -> Result<usize, String> {
    let mut session = DapSession::new(program);
    let mut handled: usize = 0;
    while let Some(body) = read_dap_frame(reader)? {
        let req = parse_json(&body).map_err(|e| format!("invalid DAP JSON request: {e}"))?;
        handled += 1;
        if !session.handle_request(writer, &req)? {
            break;
        }
    }
    Ok(handled)
}

/// Runs the built-in 5-request DAP self-test for `giftc debug --dap --self-test`.
///
/// # Errors
///
/// Returns an error string if framing, JSON dispatch, or response verification fails.
pub fn run_dap_self_test(program: Option<&str>) -> Result<String, String> {
    let prog = program.unwrap_or("examples/v1_showcase/01_payment_ledger.gift");
    let requests = [
        r#"{"seq":1,"type":"request","command":"initialize","arguments":{"adapterID":"gift"}}"#
            .to_owned(),
        format!(
            r#"{{"seq":2,"type":"request","command":"launch","arguments":{{"program":"{prog}"}}}}"#
        ),
        r#"{"seq":3,"type":"request","command":"configurationDone"}"#.to_owned(),
        r#"{"seq":4,"type":"request","command":"threads"}"#.to_owned(),
        r#"{"seq":5,"type":"request","command":"disconnect"}"#.to_owned(),
    ];
    let mut input = Vec::new();
    for req in &requests {
        write_dap_frame(&mut input, req)?;
    }
    let mut cursor = io::Cursor::new(input);
    let mut out = Vec::new();
    let handled = run_dap_server(&mut cursor, &mut out, Some(prog))?;
    let rendered = String::from_utf8(out).map_err(|e| format!("dap output utf8 error: {e}"))?;
    if !rendered.contains("\r\n\r\n") {
        return Err(String::from(
            "dap self-test missing CRLF Content-Length framing",
        ));
    }
    for expected in [
        r#""command":"initialize""#,
        r#""event":"initialized""#,
        r#""command":"launch""#,
        r#""command":"configurationDone""#,
        r#""command":"threads""#,
        r#""name":"gift-main""#,
        r#""command":"disconnect""#,
        r#""event":"terminated""#,
    ] {
        if !rendered.contains(expected) {
            return Err(format!("dap self-test missing expected token {expected}"));
        }
    }
    Ok(format!(
        "giftc debug --dap --self-test OK ({handled} DAP requests verified: initialize, launch, configurationDone, threads, disconnect)"
    ))
}
