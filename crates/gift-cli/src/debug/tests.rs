//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Framed Microsoft DAP 1.68 stdio transcript tests covering forward stepping,
//! breakpoints, `Secret<T>` redaction, `stepBack`, `reverseContinue`, `goto`,
//! and `GFTREC01` `TimeTravelReplayer` integration.

use std::collections::BTreeMap;
use std::io::Cursor;

use gift_runtime_ledger::gftrec01_replay::{
    GftRec01Recorder, PortDirection, PortEventInput, PortOutcome, REDACTED_SENTINEL,
    TimeTravelReplayer,
};
use gift_runtime_ledger::zone_c_host_adapters::HostPortKind;
use serde_json::{Value, json};

use super::dap_protocol::{
    DapFrameLimits, read_dap_frame, read_dap_frame_with_limits, write_dap_frame,
};
use super::dap_server::{DapServer, run_dap_stdio_loop};
use super::{DebugMode, parse_debug_args};

fn encode_transcript(requests: &[Value]) -> Vec<u8> {
    let mut wire = Vec::new();
    for req in requests {
        let payload = serde_json::to_string(req).expect("serialize DAP request");
        write_dap_frame(&mut wire, &payload).expect("frame DAP request");
    }
    wire
}

fn decode_transcript(bytes: &[u8]) -> Vec<Value> {
    let mut cursor = Cursor::new(bytes);
    let mut messages = Vec::new();
    while let Some(raw) = read_dap_frame(&mut cursor).expect("read DAP response frame") {
        let val: Value = serde_json::from_str(&raw).expect("parse DAP JSON");
        messages.push(val);
    }
    messages
}

#[test]
fn dap_168_full_framed_stdio_transcript_with_step_back_and_secret_redaction() {
    let gift_src = "\
fn settle() -> Int {
    bind amount = 100
    bind api_token = \"sk-live-9999\"
    bind fee = 5
    amount - fee
}
";

    let requests = vec![
        json!({ "seq": 1, "type": "request", "command": "initialize" }),
        json!({
            "seq": 2,
            "type": "request",
            "command": "launch",
            "arguments": {
                "program": "settle.gift",
                "inlineSource": gift_src
            }
        }),
        json!({ "seq": 3, "type": "request", "command": "configurationDone" }),
        json!({
            "seq": 4,
            "type": "request",
            "command": "setBreakpoints",
            "arguments": {
                "source": { "path": "settle.gift" },
                "breakpoints": [{ "line": 4 }]
            }
        }),
        json!({ "seq": 5, "type": "request", "command": "continue", "arguments": { "threadId": 1 } }),
        json!({ "seq": 6, "type": "request", "command": "stackTrace", "arguments": { "threadId": 1 } }),
        json!({ "seq": 7, "type": "request", "command": "variables", "arguments": { "variablesReference": 1 } }),
        json!({ "seq": 8, "type": "request", "command": "stepBack", "arguments": { "threadId": 1 } }),
        json!({ "seq": 9, "type": "request", "command": "stackTrace", "arguments": { "threadId": 1 } }),
        json!({ "seq": 10, "type": "request", "command": "reverseContinue", "arguments": { "threadId": 1 } }),
        json!({ "seq": 11, "type": "request", "command": "disconnect" }),
    ];

    let input_wire = encode_transcript(&requests);
    let mut output_wire = Vec::new();
    let mut server = DapServer::new();
    run_dap_stdio_loop(&mut server, Cursor::new(input_wire), &mut output_wire)
        .expect("DAP stdio loop must complete cleanly");
    assert!(server.should_disconnect());

    let msgs = decode_transcript(&output_wire);

    // 1. Initialize advertises stepBack, gotoTargets, and configurationDone
    let init_resp = msgs
        .iter()
        .find(|m| m.get("command").and_then(Value::as_str) == Some("initialize"))
        .expect("initialize response");
    assert_eq!(
        init_resp.get("success").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        init_resp
            .get("body")
            .and_then(|b| b.get("supportsStepBack"))
            .and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        init_resp
            .get("body")
            .and_then(|b| b.get("supportsGotoTargetsRequest"))
            .and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        init_resp
            .get("body")
            .and_then(|b| b.get("supportsConfigurationDoneRequest"))
            .and_then(Value::as_bool),
        Some(true)
    );

    let launch_resp = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(2))
        .expect("launch response");
    assert_eq!(
        launch_resp.get("success").and_then(Value::as_bool),
        Some(true),
        "{launch_resp}"
    );

    // 2. Continue stops on breakpoint line 4
    let stack_at_bp = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(6))
        .expect("stackTrace response at breakpoint");
    assert_eq!(
        stack_at_bp
            .get("body")
            .and_then(|b| b.get("stackFrames"))
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(|f| f.get("line"))
            .and_then(Value::as_u64),
        Some(4)
    );

    // 3. Variables redact the credential while preserving ordinary locals.
    let vars_resp = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(7))
        .expect("variables response");
    let vars = vars_resp
        .get("body")
        .and_then(|b| b.get("variables"))
        .and_then(Value::as_array)
        .expect("variables array");
    let secret_var = vars
        .iter()
        .find(|v| v.get("name").and_then(Value::as_str) == Some("api_token"))
        .expect("api_token variable");
    assert_eq!(
        secret_var.get("value").and_then(Value::as_str),
        Some(REDACTED_SENTINEL)
    );
    let amount_var = vars
        .iter()
        .find(|v| v.get("name").and_then(Value::as_str) == Some("amount"))
        .expect("amount variable");
    assert_eq!(amount_var.get("value").and_then(Value::as_str), Some("100"));

    // 4. stepBack moves line from 4 back to 3
    let stack_after_back = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(9))
        .expect("stackTrace after stepBack");
    assert_eq!(
        stack_after_back
            .get("body")
            .and_then(|b| b.get("stackFrames"))
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(|f| f.get("line"))
            .and_then(Value::as_u64),
        Some(3)
    );
}

#[test]
fn dap_168_gftrec01_time_travel_replayer_step_back_restores_exact_digest() {
    let mut rec = GftRec01Recorder::new(42);
    let mut out_payload = BTreeMap::new();
    out_payload.insert(String::from("amount"), String::from("100"));
    let _ = rec.record_port_event(PortEventInput {
        logical_clock: 10,
        prio: 0,
        node: 1,
        port: HostPortKind::Db,
        direction: PortDirection::Outbound,
        operation: String::from("ledger.debit"),
        correlation_id: String::from("corr-1"),
        payload: &out_payload,
        outcome: PortOutcome::Ok,
    });
    let mut in_payload = BTreeMap::new();
    in_payload.insert(String::from("settled"), String::from("true"));
    let _ = rec.record_port_event(PortEventInput {
        logical_clock: 20,
        prio: 0,
        node: 1,
        port: HostPortKind::Db,
        direction: PortDirection::Inbound,
        operation: String::from("ledger.debit"),
        correlation_id: String::from("corr-1"),
        payload: &in_payload,
        outcome: PortOutcome::Ok,
    });

    let trace = rec.into_trace();
    let replayer = TimeTravelReplayer::new(trace).expect("verified replayer");
    let initial_digest = replayer.current_state().state_digest_sha256.clone();

    let mut server = DapServer::with_replay(replayer, "incident.gftrec01.json");
    let requests = vec![
        json!({ "seq": 1, "type": "request", "command": "initialize" }),
        json!({ "seq": 2, "type": "request", "command": "next", "arguments": { "threadId": 1 } }),
        json!({ "seq": 3, "type": "request", "command": "stepBack", "arguments": { "threadId": 1 } }),
        json!({
            "seq": 4,
            "type": "request",
            "command": "evaluate",
            "arguments": { "expression": "state_digest_sha256" }
        }),
        json!({ "seq": 5, "type": "request", "command": "disconnect" }),
    ];

    let input_wire = encode_transcript(&requests);
    let mut output_wire = Vec::new();
    run_dap_stdio_loop(&mut server, Cursor::new(input_wire), &mut output_wire)
        .expect("replay DAP loop must succeed");

    let msgs = decode_transcript(&output_wire);
    let eval_resp = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(4))
        .expect("evaluate response");
    assert_eq!(
        eval_resp
            .get("body")
            .and_then(|b| b.get("result"))
            .and_then(Value::as_str),
        Some(initial_digest.as_str())
    );
}

#[test]
fn dap_framing_rejects_oversized_payload_and_parses_cli_args() {
    let oversized = b"Content-Length: 9999\r\n\r\n{}";
    let mut cursor = Cursor::new(&oversized[..]);
    let limits = DapFrameLimits {
        max_header_line_bytes: 256,
        max_header_count: 8,
        max_message_bytes: 128,
    };
    assert!(read_dap_frame_with_limits(&mut cursor, limits).is_err());

    let parsed_dap = parse_debug_args(&[String::from("--dap")])
        .expect("valid --dap")
        .expect("not help");
    assert!(parsed_dap.dap_stdio);
    assert!(parsed_dap.mode.is_none());

    let parsed_replay = parse_debug_args(&[
        String::from("--replay"),
        String::from("trace.gftrec01.json"),
    ])
    .expect("valid --replay")
    .expect("not help");
    assert!(matches!(
        parsed_replay.mode,
        Some(DebugMode::TimeTravelReplay(_))
    ));
}

#[test]
fn dap_168_real_gift_vm_bytecode_step_back_and_local_inspection() {
    let runnable_src = "\
fn main() -> Int {
    bind base = 40
    bind delta = 2
    bind total = base + delta
    total
}
";

    let requests = vec![
        json!({ "seq": 1, "type": "request", "command": "initialize" }),
        json!({
            "seq": 2,
            "type": "request",
            "command": "launch",
            "arguments": {
                "program": "calc.gift",
                "inlineSource": runnable_src
            }
        }),
        json!({ "seq": 3, "type": "request", "command": "configurationDone" }),
        json!({
            "seq": 4,
            "type": "request",
            "command": "evaluate",
            "arguments": { "expression": "vm_mode" }
        }),
        json!({ "seq": 5, "type": "request", "command": "next", "arguments": { "threadId": 1 } }),
        json!({ "seq": 6, "type": "request", "command": "stepIn", "arguments": { "threadId": 1 } }),
        json!({
            "seq": 7,
            "type": "request",
            "command": "evaluate",
            "arguments": { "expression": "steps" }
        }),
        json!({
            "seq": 8,
            "type": "request",
            "command": "variables",
            "arguments": { "variablesReference": 1 }
        }),
        json!({ "seq": 9, "type": "request", "command": "stepBack", "arguments": { "threadId": 1 } }),
        json!({
            "seq": 10,
            "type": "request",
            "command": "evaluate",
            "arguments": { "expression": "steps" }
        }),
        json!({ "seq": 11, "type": "request", "command": "continue", "arguments": { "threadId": 1 } }),
        json!({ "seq": 12, "type": "request", "command": "disconnect" }),
    ];

    let input_wire = encode_transcript(&requests);
    let mut output_wire = Vec::new();
    let mut server = DapServer::new();
    run_dap_stdio_loop(&mut server, Cursor::new(input_wire), &mut output_wire)
        .expect("real VM DAP stdio loop must succeed");
    assert!(server.should_disconnect());

    let msgs = decode_transcript(&output_wire);

    let mode_resp = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(4))
        .expect("vm_mode evaluate response");
    assert_eq!(
        mode_resp
            .get("body")
            .and_then(|b| b.get("result"))
            .and_then(Value::as_str),
        Some("real_gift_vm")
    );

    let steps_after_two = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(7))
        .expect("steps evaluate response after 2 steps");
    assert_eq!(
        steps_after_two
            .get("body")
            .and_then(|b| b.get("result"))
            .and_then(Value::as_str),
        Some("2")
    );

    let locals_resp = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(8))
        .expect("variables response from real VM");
    let locals = locals_resp
        .get("body")
        .and_then(|b| b.get("variables"))
        .and_then(Value::as_array)
        .expect("variables array");
    let base_var = locals
        .iter()
        .find(|v| v.get("name").and_then(Value::as_str) == Some("base"))
        .expect("base local variable in real VM");
    assert_eq!(base_var.get("value").and_then(Value::as_str), Some("40"));

    let steps_after_back = msgs
        .iter()
        .find(|m| m.get("request_seq").and_then(Value::as_u64) == Some(10))
        .expect("steps evaluate response after stepBack");
    assert_eq!(
        steps_after_back
            .get("body")
            .and_then(|b| b.get("result"))
            .and_then(Value::as_str),
        Some("1")
    );

    let terminated = msgs
        .iter()
        .any(|m| m.get("event").and_then(Value::as_str) == Some("terminated"));
    assert!(
        terminated,
        "continue must run real gift-vm bytecode to termination"
    );
}
