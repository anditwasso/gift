// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![cfg_attr(all(target_arch = "wasm32", not(test)), no_std)]
#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]
#![cfg_attr(target_arch = "wasm32", deny(unsafe_code))]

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
//! root enforces `#![deny(unsafe_code)]`, and narrow `#[allow(unsafe_code)]`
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

/// Single-loop 16-word circular-schedule SHA-256 block compression.
/// Marked `#[inline(never)]` so multi-call sites in `sha256_nostd` share one
/// compact Wasm function body without duplicating compression code.
#[inline(never)]
const fn sha256_compress_at(state: [u32; 8], data: &[u8], offset: usize) -> [u32; 8] {
    if offset > data.len() || data.len() - offset < 64 {
        return state;
    }
    let mut w = [0u32; 16];
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
    let mut i = 0;
    while i < 64 {
        let wi = if i < 16 {
            let j = offset + i * 4;
            let v = u32::from_be_bytes([data[j], data[j + 1], data[j + 2], data[j + 3]]);
            w[i] = v;
            v
        } else {
            let idx = i & 15;
            let w15 = w[(idx + 1) & 15];
            let w2 = w[(idx + 14) & 15];
            let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
            let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
            let v = w[idx]
                .wrapping_add(s0)
                .wrapping_add(w[(idx + 9) & 15])
                .wrapping_add(s1);
            w[idx] = v;
            v
        };
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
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
        i += 1;
    }
    [
        state[0].wrapping_add(a),
        state[1].wrapping_add(b),
        state[2].wrapping_add(c),
        state[3].wrapping_add(d),
        state[4].wrapping_add(e),
        state[5].wrapping_add(f),
        state[6].wrapping_add(g),
        state[7].wrapping_add(h),
    ]
}

pub const fn sha256_nostd(bytes: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut idx = 0usize;
    while bytes.len() - idx >= 64 {
        state = sha256_compress_at(state, bytes, idx);
        idx += 64;
    }
    let mut blk = [0u8; 64];
    let rem = bytes.len() - idx;
    let mut j = 0;
    while j < rem {
        blk[j] = bytes[idx + j];
        j += 1;
    }
    blk[rem] = 0x80;
    if rem >= 56 {
        state = sha256_compress_at(state, &blk, 0);
        blk = [0u8; 64];
    }
    let bit_len_bytes = ((bytes.len() as u64).wrapping_mul(8)).to_be_bytes();
    let mut j = 0;
    while j < 8 {
        blk[56 + j] = bit_len_bytes[j];
        j += 1;
    }
    state = sha256_compress_at(state, &blk, 0);
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 8 {
        let wb = state[i].to_be_bytes();
        out[i * 4] = wb[0];
        out[i * 4 + 1] = wb[1];
        out[i * 4 + 2] = wb[2];
        out[i * 4 + 3] = wb[3];
        i += 1;
    }
    out
}


#[cfg(all(target_arch = "wasm32", not(test)))]
#[panic_handler]
fn wasm_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    // Maps directly to the Wasm `unreachable` instruction under `panic = "abort"` with zero format-string bloat.
    core::arch::wasm32::unreachable()
}