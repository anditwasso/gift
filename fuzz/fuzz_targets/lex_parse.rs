// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
// @spec(SPEC-M2)
#![no_main]
// NOTE: `#![forbid(unsafe_code)]` is intentionally omitted here because
// `libfuzzer_sys::fuzz_target!` expands to an `extern "C"` C-ABI symbol
// (`#[export_name = "rust_fuzzer_test_input"]`) with internal `unsafe` glue.
// All harness logic below and the fuzzed `gift-v1-frontend` crate are 100% safe Rust.

//! libFuzzer target: arbitrary UTF-8 byte slices into the P-1 unified lexer
//! (`v27_unified_lexer::lex`) and true LL(1) CST parser (`v27_unified_cst::parse`),
//! asserting zero panics on all inputs.

use gift_v1_frontend::{v27_unified_cst, v27_unified_lexer};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };

    let lex_out = v27_unified_lexer::lex(source);
    let cst = v27_unified_cst::parse(&lex_out.tokens);

    let _ = (
        lex_out.tokens.len(),
        lex_out.diagnostics.len(),
        cst.items.len(),
        cst.diagnostics.len(),
    );
});
