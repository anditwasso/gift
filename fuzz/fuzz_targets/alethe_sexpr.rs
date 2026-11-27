// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
#![no_main]
// NOTE: `#![forbid(unsafe_code)]` is intentionally omitted here because
// `libfuzzer_sys::fuzz_target!` expands to an `extern "C"` C-ABI symbol
// (`#[export_name = "rust_fuzzer_test_input"]`) with internal `unsafe` glue.
// All harness logic below and the fuzzed `gift-verifier` crate are 100% safe Rust.

//! libFuzzer target: arbitrary byte slices and UTF-8 Alethe S-expression proofs into
//! `gift_verifier::alethe_to_gfc1` (`parse_alethe_proof`, `translate_alethe_steps`,
//! `translate_alethe_str`, `verify_gfc1_proof_frame`, and
//! `decode_and_verify_gfc1_proof_frame`), asserting zero panics and strict frame
//! encode/decode round-trip fidelity.

use gift_verifier::alethe_to_gfc1::{
    decode_and_verify_gfc1_proof_frame, parse_alethe_proof, translate_alethe_steps,
    translate_alethe_str, verify_gfc1_proof_frame,
};
use libfuzzer_sys::fuzz_target;

const MAX_ALETHE_INPUT_BYTES: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_ALETHE_INPUT_BYTES {
        return;
    }

    // 1. Binary GFC1 proof frame decoder & integrity verifier.
    for strict in [true, false] {
        if let Ok(frame) = decode_and_verify_gfc1_proof_frame(data, strict) {
            assert!(
                verify_gfc1_proof_frame(&frame, strict).is_ok(),
                "decoded GFC1 proof frame must pass verify_gfc1_proof_frame"
            );
            let encoded = frame
                .encode()
                .expect("verified GFC1 proof frame must re-encode");
            assert_eq!(
                encoded.as_slice(),
                data,
                "GFC1 proof frame canonical round-trip mismatch"
            );
        }
    }

    // 2. Textual Alethe S-expression parser and GFC1 translator.
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };

    if let Ok(steps) = parse_alethe_proof(source) {
        let _ = translate_alethe_steps(&steps, false);
        if let Ok(frame) = translate_alethe_steps(&steps, true) {
            assert!(
                verify_gfc1_proof_frame(&frame, true).is_ok(),
                "translated strict GFC1 proof frame must verify"
            );
        }
    }

    if let Ok(frame) = translate_alethe_str(source, true) {
        assert!(
            verify_gfc1_proof_frame(&frame, true).is_ok(),
            "translate_alethe_str strict output must pass verify_gfc1_proof_frame"
        );
        let encoded = frame
            .encode()
            .expect("translated GFC1 proof frame must encode");
        let decoded = decode_and_verify_gfc1_proof_frame(&encoded, true)
            .expect("encoded translated GFC1 proof frame must decode and verify");
        assert_eq!(decoded, frame, "translated GFC1 proof frame round-trip mismatch");
    }
});
