//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Microsoft DAP 1.68 server supporting both deterministic `GFTREC01`
//! [`TimeTravelReplayer`] sessions and deterministic live `.gift` VM stepping
//! sessions with forward/reverse execution and automatic `Secret<T>` redaction.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, Write};

use gift_runtime_ledger::gftrec01_replay::{GftRec01Trace, REDACTED_SENTINEL, TimeTravelReplayer};
use gift_v1_frontend::{VmDebugInfo, lower_main_to_vm_with_debug, parse as parse_gift_program};
use gift_vm::DEFAULT_VM_MEM_CELLS;
use gift_vm::debug::{
    InlineFrameRange, LocalVarRange, PcSpanEntry, SECRET_REDACTED_LABEL, StepStatus, VmDebugTable,
    VmSession,
};
use serde_json::{Value, json};

const DEBUG_VM_DEFAULT_FUEL: u64 = 100_000;

use super::dap_protocol::{DapEvent, DapRequest, DapResponse, read_dap_frame, write_dap_frame};

const MAIN_THREAD_ID: u64 = 1;
const FRAME_ID_TOP: u64 = 1;
const SCOPE_LOCALS_REF: u64 = 1;
const SCOPE_STATE_REF: u64 = 2;

const ERR_DAP_PARSE: &str = "E-DAP-PARSE";
const ERR_DAP_LAUNCH: &str = "E-DAP-LAUNCH";
const ERR_DAP_UNSUPPORTED: &str = "E-DAP-UNSUPPORTED";
const ERR_DAP_GOTO: &str = "E-DAP-GOTO";
const ERR_DAP_NO_SESSION: &str = "E-DAP-NO-SESSION";

/// Variable entry inspected via DAP `variables` / `evaluate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugVariable {
    pub name: String,
    pub value: String,
    pub type_name: String,
    pub is_secret: bool,
}

impl DebugVariable {
    /// Returns the display value, automatically redacting `Secret<T>` or sensitive names.
    #[must_use]
    pub fn safe_display_value(&self) -> &str {
        if self.is_secret || is_sensitive_var(&self.name, &self.type_name) {
            REDACTED_SENTINEL
        } else {
            &self.value
        }
    }
}

/// Returns `true` when a variable name or type carries `Secret<T>` or credential semantics.
#[must_use]
pub fn is_sensitive_var(name: &str, type_name: &str) -> bool {
    if type_name.contains("Secret<") || type_name == "Secret" {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.contains("secret")
        || lower.contains("token")
        || lower.contains("password")
        || lower.contains("api_key")
        || lower.contains("authorization")
}

/// Deterministic snapshot of a single live VM debug step for bit-exact time-travel stepping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmStepSnapshot {
    pub step_index: usize,
    pub line: u32,
    pub fn_name: String,
    pub locals: BTreeMap<String, DebugVariable>,
}

/// Real `gift-vm` bytecode stepping engine paired with its source debug-symbol table.
#[derive(Debug, Clone)]
pub struct RealVmState {
    pub vm: VmSession,
    pub debug_table: VmDebugTable,
    pub instr_count: usize,
}

fn build_vm_debug_table(source_path: &str, info: &VmDebugInfo) -> VmDebugTable {
    let mut table = VmDebugTable {
        files: vec![source_path.to_owned()],
        pc_spans: Vec::new(),
        frames: Vec::new(),
        locals: Vec::new(),
        fn_entries: BTreeMap::new(),
    };
    let mut ir_node_id: u64 = 1;
    for span in &info.pc_spans {
        let line = u32::try_from(span.line).unwrap_or(u32::MAX);
        let col = u32::try_from(span.col).unwrap_or(u32::MAX);
        if let Ok(pc_start) = u32::try_from(span.pc_start) {
            table.pc_spans.push(PcSpanEntry {
                pc: pc_start,
                file_id: 0,
                line,
                col,
                ir_node_id,
                is_stmt: true,
            });
            ir_node_id = ir_node_id.saturating_add(1);
        }
    }
    for frame in &info.inline_frames {
        let start_pc = u32::try_from(frame.pc_start).unwrap_or(u32::MAX);
        let end_pc = u32::try_from(frame.pc_end).unwrap_or(u32::MAX);
        let depth = u16::try_from(frame.call_depth).unwrap_or(u16::MAX);
        table
            .fn_entries
            .entry(frame.fn_name.clone())
            .or_insert(frame.pc_start);
        table.frames.push(InlineFrameRange {
            fn_name: frame.fn_name.clone(),
            start_pc,
            end_pc,
            call_file_id: 0,
            call_line: 1,
            depth,
        });
    }
    for local in &info.locals {
        let start_pc = u32::try_from(local.pc_start).unwrap_or(u32::MAX);
        let end_pc = u32::try_from(local.pc_end).unwrap_or(u32::MAX);
        let is_secret = is_sensitive_var(&local.name, "Int");
        table.locals.push(LocalVarRange {
            name: local.name.clone(),
            reg: local.reg,
            start_pc,
            end_pc,
            type_name: String::from("Int"),
            frame_depth: 0,
            is_secret,
        });
    }
    table
}

/// Self-contained deterministic VM debug session backed by a real `gift-vm`
/// [`VmSession`] (with `K=256` time-travel checkpoints) when the source compiles
/// with a runnable `fn main() -> Int`, falling back gracefully to source-line
/// stepping for library-only modules.
#[derive(Debug, Clone)]
pub struct VmDebugSession {
    pub source_path: String,
    pub snapshots: Vec<VmStepSnapshot>,
    pub cursor: usize,
    pub real_vm: Option<RealVmState>,
}

impl VmDebugSession {
    /// Builds a deterministic step session from `.gift` source text, compiling to
    /// real `gift-vm` bytecode + [`VmDebugTable`] when runnable.
    #[must_use]
    pub fn from_source(source_path: impl Into<String>, source_text: &str) -> Self {
        let path_str: String = source_path.into();
        let mut snapshots = Vec::new();
        let mut locals: BTreeMap<String, DebugVariable> = BTreeMap::new();
        let mut current_fn = String::from("main");

        for (idx, raw_line) in source_text.lines().enumerate() {
            let line_no = u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX);
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with("//") {
                continue;
            }
            if let Some(rest) = trimmed
                .strip_prefix("fn ")
                .or_else(|| trimmed.strip_prefix("decide "))
                && let Some((fname, _)) = rest.split_once('(')
            {
                let clean = fname.trim();
                if !clean.is_empty() {
                    current_fn = clean.to_owned();
                }
            }
            if let Some(rest) = trimmed.strip_prefix("bind ")
                && let Some((lhs, rhs)) = rest.split_once('=')
            {
                let (var_name, type_name) = match lhs.split_once(':') {
                    Some((n, t)) => (n.trim().to_owned(), t.trim().to_owned()),
                    None => (lhs.trim().to_owned(), String::from("Inferred")),
                };
                if !var_name.is_empty() {
                    let is_secret = is_sensitive_var(&var_name, &type_name);
                    locals.insert(
                        var_name.clone(),
                        DebugVariable {
                            name: var_name,
                            value: rhs.trim().to_owned(),
                            type_name,
                            is_secret,
                        },
                    );
                }
            }
            let step_index = snapshots.len();
            snapshots.push(VmStepSnapshot {
                step_index,
                line: line_no,
                fn_name: current_fn.clone(),
                locals: locals.clone(),
            });
        }

        if snapshots.is_empty() {
            snapshots.push(VmStepSnapshot {
                step_index: 0,
                line: 1,
                fn_name: String::from("main"),
                locals: BTreeMap::new(),
            });
        }

        let real_vm = parse_gift_program(source_text)
            .ok()
            .and_then(|prog| lower_main_to_vm_with_debug(&prog).ok())
            .map(|(code, dbg_info)| {
                let instr_count = code.len();
                let debug_table = build_vm_debug_table(&path_str, &dbg_info);
                let vm = VmSession::new(code, DEBUG_VM_DEFAULT_FUEL, DEFAULT_VM_MEM_CELLS);
                RealVmState {
                    vm,
                    debug_table,
                    instr_count,
                }
            });

        Self {
            source_path: path_str,
            snapshots,
            cursor: 0,
            real_vm,
        }
    }

    /// Returns `true` when this session is backed by a live `gift-vm` [`VmSession`].
    #[must_use]
    pub const fn is_real_vm(&self) -> bool {
        self.real_vm.is_some()
    }

    /// Synchronizes source line breakpoints onto the underlying `gift-vm` PC breakpoint set.
    pub fn sync_pc_breakpoints(&mut self, lines: &BTreeSet<u32>) {
        if let Some(real) = &mut self.real_vm {
            real.vm.clear_breakpoints();
            for &line in lines {
                if let Some(pc) = real.debug_table.first_pc_for_line(&self.source_path, line) {
                    real.vm.set_breakpoint(pc);
                }
            }
        }
    }

    /// Returns the active snapshot at `cursor`.
    #[must_use]
    pub fn current(&self) -> Option<&VmStepSnapshot> {
        self.snapshots.get(self.cursor)
    }

    /// Advances one step forward; returns `false` if already at the final step.
    pub fn step_forward(&mut self) -> bool {
        if self.cursor.saturating_add(1) < self.snapshots.len() {
            self.cursor = self.cursor.saturating_add(1);
            true
        } else {
            false
        }
    }

    /// Rewinds one step backward; returns `false` if already at step `0`.
    pub fn step_backward(&mut self) -> bool {
        if let Some(prev) = self.cursor.checked_sub(1) {
            self.cursor = prev;
            true
        } else {
            false
        }
    }

    /// Jumps directly to `target_step` if within bounds.
    pub fn goto_step(&mut self, target_step: usize) -> bool {
        if target_step < self.snapshots.len() {
            self.cursor = target_step;
            true
        } else {
            false
        }
    }
}

/// Active debug execution backend held by [`DapServer`].
#[derive(Debug, Clone)]
enum DebugBackend {
    None,
    LiveVm(VmDebugSession),
    TimeTravel {
        source_path: String,
        replayer: TimeTravelReplayer,
    },
}

/// Stateful Microsoft DAP 1.68 debug adapter server.
#[derive(Debug, Clone)]
pub struct DapServer {
    next_seq: u64,
    initialized: bool,
    configured: bool,
    disconnected: bool,
    breakpoints: BTreeMap<String, BTreeSet<u32>>,
    backend: DebugBackend,
}

impl Default for DapServer {
    fn default() -> Self {
        Self::new()
    }
}

impl DapServer {
    /// Creates an idle DAP 1.68 server awaiting `initialize` and `launch`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_seq: 1,
            initialized: false,
            configured: false,
            disconnected: false,
            breakpoints: BTreeMap::new(),
            backend: DebugBackend::None,
        }
    }

    /// Creates a DAP 1.68 server pre-loaded with a verified `GFTREC01` [`TimeTravelReplayer`].
    #[must_use]
    pub fn with_replay(replayer: TimeTravelReplayer, source_path: impl Into<String>) -> Self {
        let mut server = Self::new();
        server.backend = DebugBackend::TimeTravel {
            source_path: source_path.into(),
            replayer,
        };
        server
    }

    /// Creates a DAP 1.68 server pre-loaded with a `.gift` source file for live VM stepping.
    #[must_use]
    pub fn with_live_source(source_path: impl Into<String>, source_text: &str) -> Self {
        let mut server = Self::new();
        server.backend =
            DebugBackend::LiveVm(VmDebugSession::from_source(source_path, source_text));
        server
    }

    /// Returns `true` once `disconnect` has been processed.
    #[must_use]
    pub const fn should_disconnect(&self) -> bool {
        self.disconnected
    }

    fn alloc_seq(&mut self) -> u64 {
        let current = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        current
    }

    fn push_response(&mut self, out: &mut Vec<String>, resp: &DapResponse) {
        if let Ok(json_str) = serde_json::to_string(resp) {
            out.push(json_str);
        }
    }

    fn push_event(&mut self, out: &mut Vec<String>, event_name: &str, body: Option<Value>) {
        let seq = self.alloc_seq();
        let ev = DapEvent::new(seq, event_name, body);
        if let Ok(json_str) = serde_json::to_string(&ev) {
            out.push(json_str);
        }
    }

    /// Processes a single incoming DAP 1.68 JSON request and returns 0 or more
    /// serialized JSON responses/events to write back over stdio.
    pub fn handle_message(&mut self, raw_json: &str) -> Vec<String> {
        let mut out = Vec::new();
        let req: DapRequest = match serde_json::from_str(raw_json) {
            Ok(parsed) => parsed,
            Err(err) => {
                let seq = self.alloc_seq();
                let resp = DapResponse::err(
                    seq,
                    0,
                    "unknown",
                    format!("{}: invalid DAP request JSON: {err}", ERR_DAP_PARSE),
                );
                self.push_response(&mut out, &resp);
                return out;
            }
        };

        match req.command.as_str() {
            "initialize" => self.handle_initialize(&req, &mut out),
            "launch" => self.handle_launch(&req, &mut out),
            "configurationDone" => self.handle_configuration_done(&req, &mut out),
            "setBreakpoints" => self.handle_set_breakpoints(&req, &mut out),
            "threads" => self.handle_threads(&req, &mut out),
            "stackTrace" => self.handle_stack_trace(&req, &mut out),
            "scopes" => self.handle_scopes(&req, &mut out),
            "variables" => self.handle_variables(&req, &mut out),
            "evaluate" => self.handle_evaluate(&req, &mut out),
            "next" | "stepIn" | "stepOut" => self.handle_step_forward(&req, &mut out),
            "continue" => self.handle_continue(&req, &mut out),
            "stepBack" => self.handle_step_back(&req, &mut out),
            "reverseContinue" => self.handle_reverse_continue(&req, &mut out),
            "gotoTargets" => self.handle_goto_targets(&req, &mut out),
            "goto" => self.handle_goto(&req, &mut out),
            "pause" => self.handle_pause(&req, &mut out),
            "disconnect" | "terminate" => self.handle_disconnect(&req, &mut out),
            other => {
                let seq = self.alloc_seq();
                let resp = DapResponse::err(
                    seq,
                    req.seq,
                    other,
                    format!("{}: unsupported DAP command `{other}`", ERR_DAP_UNSUPPORTED),
                );
                self.push_response(&mut out, &resp);
            }
        }
        out
    }

    fn handle_initialize(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.initialized = true;
        let seq = self.alloc_seq();
        let caps = json!({
            "supportsConfigurationDoneRequest": true,
            "supportsStepBack": true,
            "supportsGotoTargetsRequest": true,
            "supportsEvaluateForHovers": true,
            "supportsTerminateRequest": true,
            "supportsSteppingGranularity": true
        });
        let resp = DapResponse::ok(seq, req.seq, &req.command, Some(caps));
        self.push_response(out, &resp);
        self.push_event(out, "initialized", None);
    }

    fn handle_launch(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let args = req.arguments.as_ref();
        let replay_path = args
            .and_then(|v| v.get("replayTrace"))
            .and_then(Value::as_str);
        let program_path = args.and_then(|v| v.get("program")).and_then(Value::as_str);
        let inline_src = args
            .and_then(|v| v.get("inlineSource"))
            .and_then(Value::as_str);

        if let Some(trace_path) = replay_path {
            match fs::read_to_string(trace_path)
                .map_err(|e| format!("{}: failed to read `{trace_path}`: {e}", ERR_DAP_LAUNCH))
                .and_then(|raw| {
                    GftRec01Trace::from_deterministic_json(&raw)
                        .map_err(|e| format!("{}: invalid GFTREC01 trace: {e}", ERR_DAP_LAUNCH))
                })
                .and_then(|trace| {
                    TimeTravelReplayer::new(trace)
                        .map_err(|e| format!("{}: trace integrity failure: {e}", ERR_DAP_LAUNCH))
                }) {
                Ok(replayer) => {
                    self.backend = DebugBackend::TimeTravel {
                        source_path: trace_path.to_owned(),
                        replayer,
                    };
                }
                Err(msg) => {
                    let seq = self.alloc_seq();
                    let resp = DapResponse::err(seq, req.seq, &req.command, msg);
                    self.push_response(out, &resp);
                    return;
                }
            }
        } else if let Some(src) = inline_src {
            let path_label = program_path.unwrap_or("inline.gift");
            self.backend = DebugBackend::LiveVm(VmDebugSession::from_source(path_label, src));
        } else if let Some(path) = program_path {
            if matches!(self.backend, DebugBackend::None) {
                match fs::read_to_string(path) {
                    Ok(src) => {
                        self.backend =
                            DebugBackend::LiveVm(VmDebugSession::from_source(path, &src));
                    }
                    Err(err) => {
                        let seq = self.alloc_seq();
                        let resp = DapResponse::err(
                            seq,
                            req.seq,
                            &req.command,
                            format!("{}: failed to read `{path}`: {err}", ERR_DAP_LAUNCH),
                        );
                        self.push_response(out, &resp);
                        return;
                    }
                }
            }
        } else if matches!(self.backend, DebugBackend::None) {
            let seq = self.alloc_seq();
            let resp = DapResponse::err(
                seq,
                req.seq,
                &req.command,
                format!(
                    "{}: launch requires `program`, `inlineSource`, or `replayTrace`",
                    ERR_DAP_LAUNCH
                ),
            );
            self.push_response(out, &resp);
            return;
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": "entry",
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn handle_configuration_done(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.configured = true;
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
    }

    fn handle_set_breakpoints(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let source_path = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("source"))
            .and_then(|s| s.get("path"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        let mut lines = BTreeSet::new();
        let mut verified_bps = Vec::new();
        if let Some(arr) = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("breakpoints"))
            .and_then(Value::as_array)
        {
            for bp in arr {
                if let Some(line_u64) = bp.get("line").and_then(Value::as_u64)
                    && let Ok(line_u32) = u32::try_from(line_u64)
                {
                    lines.insert(line_u32);
                    verified_bps.push(json!({
                        "verified": true,
                        "line": line_u32
                    }));
                }
            }
        }
        self.breakpoints.insert(source_path.clone(), lines.clone());
        if let DebugBackend::LiveVm(session) = &mut self.backend
            && (source_path.is_empty() || source_path == session.source_path)
        {
            session.sync_pc_breakpoints(&lines);
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "breakpoints": verified_bps })),
        );
        self.push_response(out, &resp);
    }

    fn handle_threads(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let thread_name = match &self.backend {
            DebugBackend::TimeTravel { .. } => "gftrec01-replay",
            DebugBackend::LiveVm(_) => "gift-vm-main",
            DebugBackend::None => "idle",
        };
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "threads": [{ "id": MAIN_THREAD_ID, "name": thread_name }]
            })),
        );
        self.push_response(out, &resp);
    }

    fn handle_stack_trace(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let frame = match &self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &session.real_vm {
                    let pc = real.vm.pc();
                    let (line, col) = real
                        .debug_table
                        .span_at(pc)
                        .map_or((1u32, 1u32), |s| (s.line, s.col));
                    let fn_name = real
                        .debug_table
                        .frames_at(pc)
                        .last()
                        .map_or("main", |f| f.fn_name.as_str());
                    json!({
                        "id": FRAME_ID_TOP,
                        "name": fn_name,
                        "source": { "path": session.source_path },
                        "line": line,
                        "column": col
                    })
                } else {
                    let (fn_name, line) = session
                        .current()
                        .map_or(("main", 1u32), |snap| (snap.fn_name.as_str(), snap.line));
                    json!({
                        "id": FRAME_ID_TOP,
                        "name": fn_name,
                        "source": { "path": session.source_path },
                        "line": line,
                        "column": 1
                    })
                }
            }
            DebugBackend::TimeTravel {
                source_path,
                replayer,
            } => {
                let cursor = replayer.cursor();
                let line = u32::try_from(cursor.saturating_add(1)).unwrap_or(u32::MAX);
                let frame_name = replayer.current_state().current_seq.map_or_else(
                    || String::from("replay@init"),
                    |s| format!("replay@seq:{s}"),
                );
                json!({
                    "id": FRAME_ID_TOP,
                    "name": frame_name,
                    "source": { "path": source_path },
                    "line": line,
                    "column": 1
                })
            }
            DebugBackend::None => {
                let seq = self.alloc_seq();
                let resp = DapResponse::err(
                    seq,
                    req.seq,
                    &req.command,
                    format!("{}: no active debug session", ERR_DAP_NO_SESSION),
                );
                self.push_response(out, &resp);
                return;
            }
        };

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "stackFrames": [frame],
                "totalFrames": 1
            })),
        );
        self.push_response(out, &resp);
    }

    fn handle_scopes(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "scopes": [
                    {
                        "name": "Locals",
                        "variablesReference": SCOPE_LOCALS_REF,
                        "expensive": false
                    },
                    {
                        "name": "SessionState",
                        "variablesReference": SCOPE_STATE_REF,
                        "expensive": false
                    }
                ]
            })),
        );
        self.push_response(out, &resp);
    }

    fn handle_variables(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let var_ref = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("variablesReference"))
            .and_then(Value::as_u64)
            .unwrap_or(SCOPE_LOCALS_REF);

        let mut vars = Vec::new();
        match &self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &session.real_vm {
                    if var_ref == SCOPE_LOCALS_REF {
                        for local in real.debug_table.inspect_locals_at(real.vm.pc(), &real.vm) {
                            vars.push(json!({
                                "name": local.name,
                                "value": local.display_value,
                                "type": local.type_name,
                                "variablesReference": 0
                            }));
                        }
                    } else {
                        vars.push(json!({
                            "name": "vm_mode",
                            "value": "real_gift_vm",
                            "type": "String",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "pc",
                            "value": real.vm.pc().to_string(),
                            "type": "usize",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "steps",
                            "value": real.vm.steps().to_string(),
                            "type": "u64",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "fuel_remaining",
                            "value": real.vm.fuel_remaining().to_string(),
                            "type": "u64",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "instr_count",
                            "value": real.instr_count.to_string(),
                            "type": "usize",
                            "variablesReference": 0
                        }));
                    }
                } else if var_ref == SCOPE_LOCALS_REF {
                    if let Some(snap) = session.current() {
                        for var in snap.locals.values() {
                            vars.push(json!({
                                "name": var.name,
                                "value": var.safe_display_value(),
                                "type": var.type_name,
                                "variablesReference": 0
                            }));
                        }
                    }
                } else {
                    vars.push(json!({
                        "name": "step_cursor",
                        "value": session.cursor.to_string(),
                        "type": "usize",
                        "variablesReference": 0
                    }));
                    vars.push(json!({
                        "name": "total_steps",
                        "value": session.snapshots.len().to_string(),
                        "type": "usize",
                        "variablesReference": 0
                    }));
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => {
                let state = replayer.current_state();
                vars.push(json!({
                    "name": "cursor",
                    "value": state.cursor.to_string(),
                    "type": "usize",
                    "variablesReference": 0
                }));
                vars.push(json!({
                    "name": "logical_clock",
                    "value": state.logical_clock.to_string(),
                    "type": "u64",
                    "variablesReference": 0
                }));
                vars.push(json!({
                    "name": "completed_calls",
                    "value": state.completed_calls.to_string(),
                    "type": "u64",
                    "variablesReference": 0
                }));
                vars.push(json!({
                    "name": "in_flight_calls",
                    "value": state.in_flight_calls.len().to_string(),
                    "type": "usize",
                    "variablesReference": 0
                }));
                vars.push(json!({
                    "name": "reproduced_faults",
                    "value": state.reproduced_faults.len().to_string(),
                    "type": "usize",
                    "variablesReference": 0
                }));
                vars.push(json!({
                    "name": "state_digest_sha256",
                    "value": state.state_digest_sha256,
                    "type": "String",
                    "variablesReference": 0
                }));
            }
            DebugBackend::None => {}
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "variables": vars })),
        );
        self.push_response(out, &resp);
    }

    fn handle_evaluate(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let expr = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("expression"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();

        let (result, ty) = match &self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &session.real_vm {
                    let evaluated = real.debug_table.inspect_locals_at(real.vm.pc(), &real.vm);
                    if let Some(local) = evaluated.into_iter().find(|l| l.name == expr) {
                        (local.display_value, local.type_name)
                    } else if expr == "vm_mode" {
                        (String::from("real_gift_vm"), String::from("String"))
                    } else if expr == "pc" {
                        (real.vm.pc().to_string(), String::from("usize"))
                    } else if expr == "steps" {
                        (real.vm.steps().to_string(), String::from("u64"))
                    } else if expr == "fuel_remaining" {
                        (real.vm.fuel_remaining().to_string(), String::from("u64"))
                    } else if let Some(reg_num) = expr
                        .strip_prefix('r')
                        .and_then(|digits| digits.parse::<u16>().ok())
                    {
                        let is_secret_reg = real
                            .debug_table
                            .locals_at(real.vm.pc())
                            .into_iter()
                            .any(|l| l.reg == reg_num && l.is_secret);
                        if is_secret_reg {
                            (SECRET_REDACTED_LABEL.to_owned(), String::from("Secret"))
                        } else {
                            let val = real
                                .vm
                                .read_reg(reg_num)
                                .map_or_else(|| String::from("<uninitialized>"), |v| v.to_string());
                            (val, String::from("i128"))
                        }
                    } else {
                        (format!("<unresolved:{expr}>"), String::from("Unknown"))
                    }
                } else if let Some(snap) = session.current()
                    && let Some(var) = snap.locals.get(expr)
                {
                    (var.safe_display_value().to_owned(), var.type_name.clone())
                } else if expr == "cursor" {
                    (session.cursor.to_string(), String::from("usize"))
                } else {
                    (format!("<unresolved:{expr}>"), String::from("Unknown"))
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => {
                let state = replayer.current_state();
                match expr {
                    "cursor" => (state.cursor.to_string(), String::from("usize")),
                    "logical_clock" => (state.logical_clock.to_string(), String::from("u64")),
                    "state_digest_sha256" => {
                        (state.state_digest_sha256.clone(), String::from("String"))
                    }
                    other => (format!("<replay:{other}>"), String::from("Unknown")),
                }
            }
            DebugBackend::None => (String::from("<no-session>"), String::from("Unknown")),
        };

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "result": result,
                "type": ty,
                "variablesReference": 0
            })),
        );
        self.push_response(out, &resp);
    }

    fn handle_step_forward(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let advanced = match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &mut session.real_vm {
                    !matches!(real.vm.step_one(), StepStatus::Halted(_))
                } else {
                    session.step_forward()
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => replayer.step_forward().is_some(),
            DebugBackend::None => false,
        };
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        if advanced {
            self.push_event(
                out,
                "stopped",
                Some(json!({
                    "reason": "step",
                    "threadId": MAIN_THREAD_ID,
                    "allThreadsStopped": true
                })),
            );
        } else {
            self.push_event(out, "terminated", None);
        }
    }

    fn handle_step_back(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let rewound = match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &mut session.real_vm {
                    real.vm.step_back()
                } else {
                    session.step_backward()
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => replayer.step_backward().is_some(),
            DebugBackend::None => false,
        };
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "rewound": rewound })),
        );
        self.push_response(out, &resp);
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": "step",
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn has_breakpoint_at(&self, source_path: &str, line: u32) -> bool {
        self.breakpoints
            .get(source_path)
            .is_some_and(|set| set.contains(&line))
            || self
                .breakpoints
                .get("")
                .is_some_and(|set| set.contains(&line))
    }

    fn handle_continue(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let bp_copy = self.breakpoints.clone();
        let mut hit_bp = false;
        let mut hit_fault = false;

        match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &mut session.real_vm {
                    if matches!(real.vm.continue_run(), StepStatus::BreakpointHit { .. }) {
                        hit_bp = true;
                    }
                } else {
                    let path = session.source_path.clone();
                    while session.step_forward() {
                        if let Some(snap) = session.current() {
                            let matched = bp_copy
                                .get(&path)
                                .is_some_and(|set| set.contains(&snap.line))
                                || bp_copy.get("").is_some_and(|set| set.contains(&snap.line));
                            if matched {
                                hit_bp = true;
                                break;
                            }
                        }
                    }
                }
            }
            DebugBackend::TimeTravel {
                source_path,
                replayer,
            } => {
                let path = source_path.clone();
                while let Some(frame) = replayer.step_forward() {
                    let has_fault = frame.outcome.fault_kind().is_some();
                    let line =
                        u32::try_from(replayer.cursor().saturating_add(1)).unwrap_or(u32::MAX);
                    if has_fault {
                        hit_fault = true;
                        break;
                    }
                    let matched = bp_copy.get(&path).is_some_and(|set| set.contains(&line))
                        || bp_copy.get("").is_some_and(|set| set.contains(&line));
                    if matched {
                        hit_bp = true;
                        break;
                    }
                }
            }
            DebugBackend::None => {}
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "allThreadsContinued": true })),
        );
        self.push_response(out, &resp);

        if hit_bp {
            self.push_event(
                out,
                "stopped",
                Some(json!({
                    "reason": "breakpoint",
                    "threadId": MAIN_THREAD_ID,
                    "allThreadsStopped": true
                })),
            );
        } else if hit_fault {
            self.push_event(
                out,
                "stopped",
                Some(json!({
                    "reason": "exception",
                    "threadId": MAIN_THREAD_ID,
                    "allThreadsStopped": true
                })),
            );
        } else {
            self.push_event(out, "terminated", None);
        }
    }

    fn handle_reverse_continue(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let mut hit_bp = false;
        let path_opt = match &self.backend {
            DebugBackend::LiveVm(s) => Some(s.source_path.clone()),
            DebugBackend::TimeTravel { source_path, .. } => Some(source_path.clone()),
            DebugBackend::None => None,
        };
        let bp_copy = self.breakpoints.clone();

        match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &mut session.real_vm {
                    if matches!(real.vm.reverse_continue(), StepStatus::BreakpointHit { .. }) {
                        hit_bp = true;
                    }
                } else {
                    let path = path_opt.unwrap_or_default();
                    while session.step_backward() {
                        if let Some(snap) = session.current() {
                            let matched = bp_copy
                                .get(&path)
                                .is_some_and(|set| set.contains(&snap.line))
                                || bp_copy.get("").is_some_and(|set| set.contains(&snap.line));
                            if matched {
                                hit_bp = true;
                                break;
                            }
                        }
                    }
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => {
                let path = path_opt.unwrap_or_default();
                while replayer.step_backward().is_some() {
                    let line =
                        u32::try_from(replayer.cursor().saturating_add(1)).unwrap_or(u32::MAX);
                    let matched = bp_copy.get(&path).is_some_and(|set| set.contains(&line))
                        || bp_copy.get("").is_some_and(|set| set.contains(&line));
                    if matched {
                        hit_bp = true;
                        break;
                    }
                }
            }
            DebugBackend::None => {}
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        let reason = if hit_bp { "breakpoint" } else { "entry" };
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": reason,
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn handle_goto_targets(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let requested_line = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("line"))
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());

        let mut targets = Vec::new();
        match &self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &session.real_vm {
                    for entry in &real.debug_table.pc_spans {
                        if requested_line.is_none_or(|l| l == entry.line) {
                            targets.push(json!({
                                "id": entry.pc,
                                "label": format!("pc#{} (line {})", entry.pc, entry.line),
                                "line": entry.line
                            }));
                        }
                    }
                } else {
                    for snap in &session.snapshots {
                        if requested_line.is_none_or(|l| l == snap.line) {
                            targets.push(json!({
                                "id": snap.step_index,
                                "label": format!("step#{} ({})", snap.step_index, snap.fn_name),
                                "line": snap.line
                            }));
                        }
                    }
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => {
                for frame in &replayer.trace().frames {
                    let line = u32::try_from(frame.seq.saturating_add(2)).unwrap_or(u32::MAX);
                    if requested_line.is_none_or(|l| l == line) {
                        targets.push(json!({
                            "id": frame.seq,
                            "label": format!("frame#{} ({})", frame.seq, frame.operation),
                            "line": line
                        }));
                    }
                }
            }
            DebugBackend::None => {}
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "targets": targets })),
        );
        self.push_response(out, &resp);
    }

    fn handle_goto(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let Some(target_id) = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("targetId"))
            .and_then(Value::as_u64)
        else {
            let seq = self.alloc_seq();
            let resp = DapResponse::err(
                seq,
                req.seq,
                &req.command,
                format!("{}: goto requires numeric `targetId`", ERR_DAP_GOTO),
            );
            self.push_response(out, &resp);
            return;
        };

        let result: Result<(), String> = match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &mut session.real_vm {
                    if real.vm.goto_step(target_id) {
                        Ok(())
                    } else {
                        Err(format!(
                            "{}: vm step target {target_id} out of bounds",
                            ERR_DAP_GOTO
                        ))
                    }
                } else {
                    let idx = usize::try_from(target_id).unwrap_or(usize::MAX);
                    if session.goto_step(idx) {
                        Ok(())
                    } else {
                        Err(format!(
                            "{}: step target {target_id} out of bounds",
                            ERR_DAP_GOTO
                        ))
                    }
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => replayer
                .seek(target_id)
                .map(|_| ())
                .map_err(|e| format!("{}: {e}", ERR_DAP_GOTO)),
            DebugBackend::None => Err(format!("{}: no active debug session", ERR_DAP_NO_SESSION)),
        };

        match result {
            Ok(()) => {
                let seq = self.alloc_seq();
                let resp = DapResponse::ok(seq, req.seq, &req.command, None);
                self.push_response(out, &resp);
                self.push_event(
                    out,
                    "stopped",
                    Some(json!({
                        "reason": "goto",
                        "threadId": MAIN_THREAD_ID,
                        "allThreadsStopped": true
                    })),
                );
            }
            Err(msg) => {
                let seq = self.alloc_seq();
                let resp = DapResponse::err(seq, req.seq, &req.command, msg);
                self.push_response(out, &resp);
            }
        }
    }

    fn handle_pause(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let _ = self.has_breakpoint_at("", 0);
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": "pause",
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn handle_disconnect(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.disconnected = true;
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
    }
}

/// Runs the DAP 1.68 `Content-Length` framed stdio loop until `disconnect` or EOF.
///
/// # Errors
/// Returns `io::Error` on transport framing or write failure.
pub fn run_dap_stdio_loop<R: BufRead, W: Write>(
    server: &mut DapServer,
    mut reader: R,
    mut writer: W,
) -> io::Result<()> {
    while !server.should_disconnect() {
        let Some(payload) = read_dap_frame(&mut reader)? else {
            break;
        };
        let outgoing = server.handle_message(&payload);
        for msg in outgoing {
            write_dap_frame(&mut writer, &msg)?;
        }
        writer.flush()?;
    }
    Ok(())
}
