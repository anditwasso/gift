// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M5)
#![no_main]
// NOTE: `#![forbid(unsafe_code)]` is intentionally omitted here because
// `libfuzzer_sys::fuzz_target!` expands to an `extern "C"` C-ABI symbol
// (`#[export_name = "rust_fuzzer_test_input"]`) with internal `unsafe` glue.
// All harness logic below and the fuzzed `gift-cli` crate are 100% safe Rust.

//! libFuzzer target: arbitrary byte streams into the `gift-cli` LSP stdio framing
//! parser (`read_lsp_frame`, `write_lsp_frame`) and JSON-RPC 2.0 dispatchers
//! (`LspServer::handle_message`, `handle_p1_jsonrpc_message`), asserting zero panics
//! and round-trip framing fidelity on all accepted frames.

use std::io::Cursor;

use gift_cli::server::{
    LspServer, handle_p1_jsonrpc_message, read_lsp_frame, write_lsp_frame,
};
use libfuzzer_sys::fuzz_target;

const MAX_LSP_FUZZ_BYTES: usize = 64 * 1024;
const MAX_FRAMES_PER_INPUT: usize = 16;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_LSP_FUZZ_BYTES {
        return;
    }

    // 1. Raw Content-Length LSP framing stream -> round-trip check + stateful server dispatch.
    let mut cursor = Cursor::new(data);
    let mut server = LspServer::new();
    for _ in 0..MAX_FRAMES_PER_INPUT {
        match read_lsp_frame(&mut cursor) {
            Ok(Some(payload)) => {
                let mut reencoded = Vec::new();
                write_lsp_frame(&mut reencoded, &payload)
                    .expect("write_lsp_frame into Vec<u8> must succeed");
                let mut roundtrip_cursor = Cursor::new(reencoded.as_slice());
                let decoded = read_lsp_frame(&mut roundtrip_cursor)
                    .expect("re-encoded LSP frame must parse cleanly");
                assert_eq!(
                    decoded.as_deref(),
                    Some(payload.as_str()),
                    "LSP frame write/read round-trip mismatch"
                );

                let _ = server.handle_message(&payload);
                let _ = handle_p1_jsonrpc_message(&payload);
            }
            Ok(None) | Err(_) => break,
        }
    }

    // 2. Direct UTF-8 JSON-RPC payload fuzzing (bypassing framing headers).
    if let Ok(raw_json) = std::str::from_utf8(data) {
        let mut direct_server = LspServer::new();
        let _ = direct_server.handle_message(raw_json);
        let _ = handle_p1_jsonrpc_message(raw_json);
    }
});
