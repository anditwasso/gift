// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![no_main]
// NOTE: `#![forbid(unsafe_code)]` is intentionally omitted here because
// `libfuzzer_sys::fuzz_target!` expands to an `extern "C"` C-ABI symbol
// (`#[export_name = "rust_fuzzer_test_input"]`) with internal `unsafe` glue.
// All harness logic below and the fuzzed `gift-codec` crate are 100% safe Rust.

//! libFuzzer target: arbitrary byte slices into `gift_codec::decode_gfcbor1`,
//! asserting zero panics, strict DoS memory bounds (`CodecLimits`), and
//! canonical deterministic round-trip encoding for every accepted payload.

use gift_codec::{CodecError, CodecLimits, decode_gfcbor1, encode_gfcbor1};
use libfuzzer_sys::fuzz_target;

/// Strict DoS bounds enforced on every fuzz input (32 nesting levels, 64 KiB cap).
const FUZZ_CODEC_LIMITS: CodecLimits = CodecLimits {
    max_depth: 32,
    max_bytes: 64 * 1024,
};

fuzz_target!(|data: &[u8]| {
    match decode_gfcbor1(data, &FUZZ_CODEC_LIMITS) {
        Ok(val) => {
            assert!(
                data.len() <= FUZZ_CODEC_LIMITS.max_bytes,
                "decoded payload exceeded max_bytes bound"
            );
            match encode_gfcbor1(&val, &FUZZ_CODEC_LIMITS) {
                Ok(reencoded) => {
                    assert!(
                        reencoded.len() <= FUZZ_CODEC_LIMITS.max_bytes,
                        "re-encoded payload exceeded max_bytes bound"
                    );
                    assert_eq!(
                        reencoded.as_slice(),
                        data,
                        "GFCBOR1 canonical round-trip mismatch"
                    );
                }
                Err(err) => {
                    panic!("canonical re-encode of accepted GFCBOR1 value failed: {err}");
                }
            }
        }
        Err(CodecError::MaxBytesExceeded { actual, max_bytes }) => {
            assert_eq!(max_bytes, FUZZ_CODEC_LIMITS.max_bytes);
            assert!(actual > max_bytes);
        }
        Err(_) => {}
    }
});
