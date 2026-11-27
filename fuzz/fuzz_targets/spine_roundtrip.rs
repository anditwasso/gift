// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
// @spec(SPEC-M2)
// @spec(SPEC-M4)
#![no_main]
// NOTE: `#![forbid(unsafe_code)]` is intentionally omitted here because
// `libfuzzer_sys::fuzz_target!` expands to an `extern "C"` C-ABI symbol
// (`#[export_name = "rust_fuzzer_test_input"]`) with internal `unsafe` glue.
// All harness logic below and the fuzzed `gift-v1-frontend` crate are 100% safe Rust.

//! libFuzzer target: arbitrary UTF-8 inputs through the canonical P-1 Single-Spine
//! end-to-end verification pipeline (`P1CanonicalFrontend::check_p1_end_to_end`),
//! asserting zero panics across lexing, CST parsing, lowering, and Stages 1-5 checks.

use gift_v1_frontend::p1_canonical::P1CanonicalFrontend;
use libfuzzer_sys::fuzz_target;

/// Bounded per-input cap to keep full-pipeline fuzz iterations responsive.
const MAX_SPINE_INPUT_BYTES: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_SPINE_INPUT_BYTES {
        return;
    }

    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };

    let frontend = P1CanonicalFrontend::new();
    let _ = frontend.check_p1_end_to_end("fuzz_module", source);
});
