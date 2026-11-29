// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M6)
#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]
#![cfg_attr(target_arch = "wasm32", deny(unsafe_code))]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Zero-allocation `#![no_std]` WebAssembly client kernel for Gift.
//!
//! Provides deterministic client-side validation, 4-state `StaleView`
//! lifecycle management with idempotency token derivation, and a minimal
//! C-ABI export layer targeting single-threaded `wasm32-unknown-unknown`.
//!
//! # Safety Policy
//!
//! On all non-`wasm32` targets, the crate root enforces `#![forbid(unsafe_code)]`,
//! eliminating any possibility of native multi-threaded UB. On `wasm32`, the crate
//! root enforces `#![deny(unsafe_code)]`, and narrow `#[expect(unsafe_code)]`
//! overrides are strictly confined to the linear-memory C-ABI FFI shims in
//! [`wasm_abi`] gated behind `#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]`.
//! All validation and state-machine modules (`validator`, `stale_view`) are 100% safe Rust.

pub mod stale_view;
pub mod validator;
pub mod wasm_abi;

/// Compact `#![no_std]` FIPS 180-4 SHA-256 (zero external deps, < 1 KiB Wasm footprint)
/// for deterministic schema fingerprints and idempotency token derivation.
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Single-loop 16-word shift-register SHA-256 block compression.
/// Marked `#[inline(never)]` so multi-call sites in `sha256_nostd` share one
/// compact Wasm function body without duplicating compression code.
#[inline(never)]
const fn sha256_compress_block(state: [u32; 8], block: &[u8; 64]) -> [u32; 8] {
    let mut w = [0u32; 16];
    let [
        s0_init,
        s1_init,
        s2_init,
        s3_init,
        s4_init,
        s5_init,
        s6_init,
        s7_init,
    ] = state;
    let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
        s0_init, s1_init, s2_init, s3_init, s4_init, s5_init, s6_init, s7_init,
    );
    let mut block_rest: &[u8] = block;
    let mut k_rest: &[u32] = &SHA256_K;
    while let [k, k_tail @ ..] = k_rest {
        let [
            w0,
            w1,
            w2,
            w3,
            w4,
            w5,
            w6,
            w7,
            w8,
            w9,
            w10,
            w11,
            w12,
            w13,
            w14,
            w15,
        ] = w;
        let wi = if let [b0, b1, b2, b3, tail @ ..] = block_rest {
            block_rest = tail;
            u32::from_be_bytes([*b0, *b1, *b2, *b3])
        } else {
            let s0 = w1.rotate_right(7) ^ w1.rotate_right(18) ^ (w1 >> 3);
            let s1 = w14.rotate_right(17) ^ w14.rotate_right(19) ^ (w14 >> 10);
            w0.wrapping_add(s0).wrapping_add(w9).wrapping_add(s1)
        };
        w = [
            w1, w2, w3, w4, w5, w6, w7, w8, w9, w10, w11, w12, w13, w14, w15, wi,
        ];
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(*k)
            .wrapping_add(wi);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
        k_rest = k_tail;
    }
    [
        s0_init.wrapping_add(a),
        s1_init.wrapping_add(b),
        s2_init.wrapping_add(c),
        s3_init.wrapping_add(d),
        s4_init.wrapping_add(e),
        s5_init.wrapping_add(f),
        s6_init.wrapping_add(g),
        s7_init.wrapping_add(h),
    ]
}

pub const fn sha256_nostd(bytes: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut rest = bytes;
    while let [
        b0,
        b1,
        b2,
        b3,
        b4,
        b5,
        b6,
        b7,
        b8,
        b9,
        b10,
        b11,
        b12,
        b13,
        b14,
        b15,
        b16,
        b17,
        b18,
        b19,
        b20,
        b21,
        b22,
        b23,
        b24,
        b25,
        b26,
        b27,
        b28,
        b29,
        b30,
        b31,
        b32,
        b33,
        b34,
        b35,
        b36,
        b37,
        b38,
        b39,
        b40,
        b41,
        b42,
        b43,
        b44,
        b45,
        b46,
        b47,
        b48,
        b49,
        b50,
        b51,
        b52,
        b53,
        b54,
        b55,
        b56,
        b57,
        b58,
        b59,
        b60,
        b61,
        b62,
        b63,
        tail @ ..,
    ] = rest
    {
        let block = [
            *b0, *b1, *b2, *b3, *b4, *b5, *b6, *b7, *b8, *b9, *b10, *b11, *b12, *b13, *b14, *b15,
            *b16, *b17, *b18, *b19, *b20, *b21, *b22, *b23, *b24, *b25, *b26, *b27, *b28, *b29,
            *b30, *b31, *b32, *b33, *b34, *b35, *b36, *b37, *b38, *b39, *b40, *b41, *b42, *b43,
            *b44, *b45, *b46, *b47, *b48, *b49, *b50, *b51, *b52, *b53, *b54, *b55, *b56, *b57,
            *b58, *b59, *b60, *b61, *b62, *b63,
        ];
        state = sha256_compress_block(state, &block);
        rest = tail;
    }
    let rem = rest.len();
    let mut blk = [0u8; 64];
    let mut dst: &mut [u8] = &mut blk;
    loop {
        match rest {
            [src_b, src_tail @ ..] => {
                if let [dst_b, dst_tail @ ..] = dst {
                    *dst_b = *src_b;
                    rest = src_tail;
                    dst = dst_tail;
                } else {
                    break;
                }
            }
            [] => {
                if let [pad, ..] = dst {
                    *pad = 0x80;
                }
                break;
            }
        }
    }
    if rem >= 56 {
        state = sha256_compress_block(state, &blk);
        blk = [0u8; 64];
    }
    let [l0, l1, l2, l3, l4, l5, l6, l7] = ((bytes.len() as u64).wrapping_mul(8)).to_be_bytes();
    let [.., p0, p1, p2, p3, p4, p5, p6, p7] = &mut blk;
    *p0 = l0;
    *p1 = l1;
    *p2 = l2;
    *p3 = l3;
    *p4 = l4;
    *p5 = l5;
    *p6 = l6;
    *p7 = l7;
    state = sha256_compress_block(state, &blk);
    let [s0, s1, s2, s3, s4, s5, s6, s7] = state;
    let [a0, a1, a2, a3] = s0.to_be_bytes();
    let [b0, b1, b2, b3] = s1.to_be_bytes();
    let [c0, c1, c2, c3] = s2.to_be_bytes();
    let [d0, d1, d2, d3] = s3.to_be_bytes();
    let [e0, e1, e2, e3] = s4.to_be_bytes();
    let [f0, f1, f2, f3] = s5.to_be_bytes();
    let [g0, g1, g2, g3] = s6.to_be_bytes();
    let [h0, h1, h2, h3] = s7.to_be_bytes();
    [
        a0, a1, a2, a3, b0, b1, b2, b3, c0, c1, c2, c3, d0, d1, d2, d3, e0, e1, e2, e3, f0, f1, f2,
        f3, g0, g1, g2, g3, h0, h1, h2, h3,
    ]
}

#[cfg(all(target_arch = "wasm32", not(test)))]
#[panic_handler]
fn wasm_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    // Maps directly to the Wasm `unreachable` instruction under `panic = "abort"` with zero format-string bloat.
    core::arch::wasm32::unreachable()
}

#[cfg(test)]
mod target_compliance_tests {
    use super::sha256_nostd;

    fn prod_source_slice(src: &str) -> &str {
        let cut_test = src.find("\n#[cfg(test)]");
        let cut_all_test = src.find("\n#[cfg(all(test,");
        match (cut_test, cut_all_test) {
            (Some(a), Some(b)) => src.get(..a.min(b)).unwrap_or(src),
            (Some(a), None) => src.get(..a).unwrap_or(src),
            (None, Some(b)) => src.get(..b).unwrap_or(src),
            (None, None) => src,
        }
    }

    #[test]
    fn sha256_nostd_matches_fips_180_4_vectors() {
        let empty_expected: [u8; 32] = [
            0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
            0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
            0x78, 0x52, 0xb8, 0x55,
        ];
        assert_eq!(sha256_nostd(b""), empty_expected);

        let abc_expected: [u8; 32] = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(sha256_nostd(b"abc"), abc_expected);
    }

    #[test]
    fn wasm_client_sources_enforce_strict_no_std_zero_allow_and_rust2024_c_abi() {
        let lib_src = prod_source_slice(include_str!("lib.rs"));
        let stale_src = prod_source_slice(include_str!("stale_view.rs"));
        let val_src = prod_source_slice(include_str!("validator.rs"));
        let abi_src = prod_source_slice(include_str!("wasm_abi.rs"));

        assert!(
            lib_src.contains("#![cfg_attr(not(test), no_std)]"),
            "gift-client-wasm must enforce #![no_std] across all non-test targets"
        );

        for (name, src) in [
            ("lib.rs", lib_src),
            ("stale_view.rs", stale_src),
            ("validator.rs", val_src),
            ("wasm_abi.rs", abi_src),
        ] {
            for raw_line in src.lines() {
                let code = raw_line.split("//").next().unwrap_or("");
                assert!(
                    !code.contains("std::") && !code.contains("extern crate std"),
                    "`{name}` must not reference std in non-test code: {raw_line}"
                );
                assert!(
                    !code.contains("#[allow("),
                    "`{name}` must not use #[allow(...)]: {raw_line}"
                );
                assert!(
                    !code.contains("#[no_mangle]"),
                    "`{name}` must use Rust 2024 #[unsafe(no_mangle)] instead of legacy #[no_mangle]"
                );
            }
        }

        assert!(
            abi_src.contains("#[unsafe(no_mangle)]") && abi_src.contains("pub extern \"C\""),
            "wasm_abi.rs must export Wasm C-ABI functions with #[unsafe(no_mangle)] pub extern \"C\""
        );
    }
}
