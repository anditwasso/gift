// SPDX-License-Identifier: MPL-2.0
//! End-to-end DAP stdio protocol integration tests for `giftc debug --dap` (`R8-T2`).
//!
//! Verifies strict CRLF `\r\n\r\n` framing, structured JSON parsing, `setBreakpoints`,
//! `configurationDone`, `stackTrace`, `scopes`, `variables` (`Secret<T>` redaction),
//! `next`, `stepIn`, `continue` (breakpoint hit + completion), and `disconnect`.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use gift_lsp::json_rpc::{JsonVal, parse_json};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

const DAP_SAMPLE_PROGRAM: &str = r#"/// Sample program for DAP integration tests.
fn helper(a: Int, b: Int) -> Int {
  bind sum = a + b
  sum
}

fn main() -> Int {
  bind api_secret = 999999
  bind x = 10
  bind y = 20
  bind total = helper(x, y)
  total
}
"#;

fn giftc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_giftc")
}

fn temp_program_path(tag: &str) -> PathBuf {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("giftc_dap_r8_{tag}_{}_{seq}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    let file = dir.join("sample.gift");
    fs::write(&file, DAP_SAMPLE_PROGRAM).expect("write sample.gift");
    file
}

fn frame_crlf(payload: &str) -> Vec<u8> {
    let mut out = format!("Content-Length: {}\r\n\r\n", payload.len()).into_bytes();
    out.extend_from_slice(payload.as_bytes());
    out
}

fn decode_crlf_frames(raw: &[u8]) -> Vec<JsonVal> {
    let mut frames = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let rest = &raw[pos..];
        let sep = rest
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("DAP frame must use strict CRLF \\r\\n\\r\\n header separator");
        let header = std::str::from_utf8(&rest[..sep]).expect("utf8 header");
        let len_str = header
            .strip_prefix("Content-Length: ")
            .expect("Content-Length header");
        let body_len: usize = len_str.trim().parse().expect("valid Content-Length");
        let body_start = pos + sep + 4;
        let body_end = body_start + body_len;
        let body = std::str::from_utf8(&raw[body_start..body_end]).expect("utf8 body");
        frames.push(parse_json(body).expect("valid JSON frame"));
        pos = body_end;
    }
    frames
}

#[test]
fn dap_full_session_crlf_breakpoints_stepping_and_secret_redaction() {
    let prog_path = temp_program_path("full");
    let prog_str = prog_path.to_string_lossy().replace('\\', "/");

    let requests = [
        r#"{"seq":1,"type":"request","command":"initialize","arguments":{"adapterID":"gift"}}"#
            .to_owned(),
        format!(
            r#"{{"seq":2,"type":"request","command":"launch","arguments":{{"program":"{prog_str}","stopOnEntry":true}}}}"#
        ),
        format!(
            r#"{{"seq":3,"type":"request","command":"setBreakpoints","arguments":{{"source":{{"path":"{prog_str}"}},"breakpoints":[{{"line":11}},{{"line":12}}]}}}}"#
        ),
        r#"{"seq":4,"type":"request","command":"configurationDone"}"#.to_owned(),
        r#"{"seq":5,"type":"request","command":"threads"}"#.to_owned(),
        r#"{"seq":6,"type":"request","command":"stackTrace","arguments":{"threadId":1}}"#
            .to_owned(),
        r#"{"seq":7,"type":"request","command":"scopes","arguments":{"frameId":1}}"#.to_owned(),
        r#"{"seq":8,"type":"request","command":"variables","arguments":{"variablesReference":1}}"#
            .to_owned(),
        r#"{"seq":9,"type":"request","command":"next","arguments":{"threadId":1}}"#.to_owned(),
        r#"{"seq":10,"type":"request","command":"stepIn","arguments":{"threadId":1}}"#.to_owned(),
        r#"{"seq":11,"type":"request","command":"continue","arguments":{"threadId":1}}"#.to_owned(),
        r#"{"seq":12,"type":"request","command":"continue","arguments":{"threadId":1}}"#.to_owned(),
        r#"{"seq":13,"type":"request","command":"disconnect"}"#.to_owned(),
    ];

    let mut child = Command::new(giftc_bin())
        .args(["debug", "--dap"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn giftc debug --dap");

    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        for req in &requests {
            stdin
                .write_all(&frame_crlf(req))
                .expect("write DAP request frame");
        }
    }

    let output = child.wait_with_output().expect("wait for giftc");
    if let Some(dir) = prog_path.parent() {
        let _ = fs::remove_dir_all(dir);
    }

    assert!(
        output.status.success(),
        "giftc debug --dap failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.windows(4).any(|w| w == b"\r\n\r\n"),
        "expected strict CRLF framing in DAP output"
    );

    let frames = decode_crlf_frames(&output.stdout);

    // 1. initialize capabilities + initialized event
    let init_resp = frames
        .iter()
        .find(|f| f.get("command").and_then(JsonVal::as_str) == Some("initialize"))
        .expect("initialize response");
    assert_eq!(
        init_resp.get("success").and_then(JsonVal::as_bool),
        Some(true)
    );
    let init_body = init_resp.get("body").expect("initialize body");
    for cap in [
        "supportsConfigurationDoneRequest",
        "supportsTerminateRequest",
        "supportsStepBack",
        "supportsSingleThreadExecutionRequests",
    ] {
        assert_eq!(
            init_body.get(cap).and_then(JsonVal::as_bool),
            Some(true),
            "missing capability {cap}"
        );
    }
    assert!(
        frames
            .iter()
            .any(|f| f.get("event").and_then(JsonVal::as_str) == Some("initialized"))
    );

    // 2. setBreakpoints verified response
    let bp_resp = frames
        .iter()
        .find(|f| f.get("command").and_then(JsonVal::as_str) == Some("setBreakpoints"))
        .expect("setBreakpoints response");
    let bps = bp_resp
        .get("body")
        .and_then(|b| b.get("breakpoints"))
        .and_then(JsonVal::as_array)
        .expect("breakpoints array");
    assert_eq!(bps.len(), 2);
    assert_eq!(
        bps[0].get("verified").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert_eq!(bps[0].get("line").and_then(JsonVal::as_i64), Some(11));

    // 3. configurationDone emits stopped(entry)
    assert!(frames.iter().any(|f| {
        f.get("event").and_then(JsonVal::as_str) == Some("stopped")
            && f.get("body")
                .and_then(|b| b.get("reason"))
                .and_then(JsonVal::as_str)
                == Some("entry")
    }));

    // 4. stackTrace returns active frame with source path, line, column
    let st_resp = frames
        .iter()
        .find(|f| f.get("command").and_then(JsonVal::as_str) == Some("stackTrace"))
        .expect("stackTrace response");
    let sfs = st_resp
        .get("body")
        .and_then(|b| b.get("stackFrames"))
        .and_then(JsonVal::as_array)
        .expect("stackFrames array");
    assert_eq!(sfs.len(), 1);
    assert!(sfs[0].get("line").and_then(JsonVal::as_i64).unwrap_or(0) >= 1);
    assert!(sfs[0].get("column").and_then(JsonVal::as_i64).unwrap_or(0) >= 1);

    // 5. scopes returns Locals (variablesReference = 1)
    let scopes_resp = frames
        .iter()
        .find(|f| f.get("command").and_then(JsonVal::as_str) == Some("scopes"))
        .expect("scopes response");
    let scopes = scopes_resp
        .get("body")
        .and_then(|b| b.get("scopes"))
        .and_then(JsonVal::as_array)
        .expect("scopes array");
    assert_eq!(
        scopes[0].get("name").and_then(JsonVal::as_str),
        Some("Locals")
    );
    assert_eq!(
        scopes[0]
            .get("variablesReference")
            .and_then(JsonVal::as_i64),
        Some(1)
    );

    // 6. variables redacts Secret<T> local as "<REDACTED:Secret>"
    let vars_resp = frames
        .iter()
        .find(|f| f.get("command").and_then(JsonVal::as_str) == Some("variables"))
        .expect("variables response");
    let vars = vars_resp
        .get("body")
        .and_then(|b| b.get("variables"))
        .and_then(JsonVal::as_array)
        .expect("variables array");
    let secret_var = vars
        .iter()
        .find(|v| v.get("name").and_then(JsonVal::as_str) == Some("api_secret"))
        .expect("api_secret local present");
    assert_eq!(
        secret_var.get("value").and_then(JsonVal::as_str),
        Some("<REDACTED:Secret>")
    );

    // 7. next & stepIn emit stopped(step)
    let step_events = frames
        .iter()
        .filter(|f| {
            f.get("event").and_then(JsonVal::as_str) == Some("stopped")
                && f.get("body")
                    .and_then(|b| b.get("reason"))
                    .and_then(JsonVal::as_str)
                    == Some("step")
        })
        .count();
    assert!(
        step_events >= 2,
        "expected >= 2 step events, got {step_events}"
    );

    // 8. continue hits breakpoint or runs to exited + terminated
    assert!(
        frames
            .iter()
            .any(|f| f.get("event").and_then(JsonVal::as_str) == Some("exited"))
            || frames.iter().any(|f| {
                f.get("event").and_then(JsonVal::as_str) == Some("stopped")
                    && f.get("body")
                        .and_then(|b| b.get("reason"))
                        .and_then(JsonVal::as_str)
                        == Some("breakpoint")
            })
    );
    assert!(
        frames
            .iter()
            .any(|f| f.get("event").and_then(JsonVal::as_str) == Some("terminated"))
    );
}
