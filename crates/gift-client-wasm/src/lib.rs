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


/// Deterministic 64-bit FNV-1a hash shared across client and server for `schema_fp` and idempotency token derivation.
pub const FNV1A64_OFFSET: u64 = 0xcbf29ce484222325;
pub const FNV1A64_PRIME: u64 = 0x00000100000001b3;


#[inline]
pub const fn fnv1a64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(FNV1A64_PRIME);
        i += 1;
    }
    hash
}


#[inline]
pub const fn fnv1a64_u64(hash: u64, val: u64) -> u64 {
    fnv1a64_update(hash, &val.to_le_bytes())
}


#[cfg(all(target_arch = "wasm32", not(test)))]
#[panic_handler]
fn wasm_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    // Maps directly to the Wasm `unreachable` instruction under `panic = "abort"` with zero format-string bloat.
    core::arch::wasm32::unreachable()
}