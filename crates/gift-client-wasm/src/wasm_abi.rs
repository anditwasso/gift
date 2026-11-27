// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! Minimal zero-allocation Wasm C-ABI export layer (no `wasm-bindgen`, keeping artifacts < 16 KiB).
//!
//! Under crate-root `#![deny(unsafe_code)]`, all `unsafe` usage is isolated to
//! narrow item-level `#[allow(unsafe_code)]` overrides on the minimal linear-memory
//! FFI shims below.


use core::cell::UnsafeCell;


use crate::stale_view::IdempotencyToken;
use crate::validator::{
    FieldRule, FieldValue, ValidationReport, validate_field, validate_le_invariant,
};


const IO_BUF_LEN: usize = 2048;


struct WasmLinearBuf(UnsafeCell<[u8; IO_BUF_LEN]>);


// SAFETY: `WasmLinearBuf` backs static linear-memory I/O buffers for the single-threaded
// `wasm32-unknown-unknown` C-ABI exports below. Host calls into Wasm linear memory are
// non-reentrant and single-threaded, so concurrent cross-thread aliasing cannot occur.
// Wrapping in `UnsafeCell` also avoids Rust 2024 `static_mut_refs` UB.
#[allow(unsafe_code)]
unsafe impl Sync for WasmLinearBuf {}


static INPUT_BUF: WasmLinearBuf = WasmLinearBuf(UnsafeCell::new([0u8; IO_BUF_LEN]));
static OUTPUT_BUF: WasmLinearBuf = WasmLinearBuf(UnsafeCell::new([0u8; IO_BUF_LEN]));


// SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn gift_wasm_input_ptr() -> *mut u8 {
    INPUT_BUF.0.get() as *mut u8
}


// SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn gift_wasm_output_ptr() -> *const u8 {
    OUTPUT_BUF.0.get() as *const u8
}


// SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn gift_wasm_buf_cap() -> usize {
    IO_BUF_LEN
}


/// Returns `0` on success, or a deterministic `ValidationErrorCode as u16` on failure.
// SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn gift_wasm_validate_i64_range(field_tag: u32, val: i64, min: i64, max: i64) -> u16 {
    let mut report = ValidationReport::<1>::new();
    validate_field(field_tag, FieldValue::I64(val), FieldRule::IntRange { min, max }, &mut report);
    report.get(0).map_or(0, |e| e.code as u16)
}


/// Validates that the UTF-8 string in `INPUT_BUF[0..len]` satisfies the byte-length bounds.
// SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn gift_wasm_validate_str_len(field_tag: u32, len: usize, min: usize, max: usize) -> u16 {
    if len > IO_BUF_LEN {
        return crate::validator::ValidationErrorCode::StrTooLong as u16;
    }
    // SAFETY:
    // 1. `len <= IO_BUF_LEN` is enforced immediately above, so `[0..len]` is strictly in bounds.
    // 2. `INPUT_BUF` is a static, properly aligned, initialized `[u8; IO_BUF_LEN]`.
    // 3. Single-threaded, non-reentrant Wasm FFI execution guarantees no mutable reference
    //    aliases `INPUT_BUF` for the lifetime of `slice`.
    let slice = unsafe {
        core::slice::from_raw_parts(INPUT_BUF.0.get().cast::<u8>().cast_const(), len)
    };
    let Ok(s) = core::str::from_utf8(slice) else {
        return crate::validator::ValidationErrorCode::InvalidUtf8 as u16;
    };
    let mut report = ValidationReport::<1>::new();
    validate_field(field_tag, FieldValue::Str(s), FieldRule::StrByteLen { min, max }, &mut report);
    report.get(0).map_or(0, |e| e.code as u16)
}


/// Cross-field invariant check `lhs <= rhs`.
// SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn gift_wasm_validate_le(rhs_field_tag: u32, lhs: i64, rhs: i64) -> u16 {
    let mut report = ValidationReport::<1>::new();
    validate_le_invariant(rhs_field_tag, lhs, rhs, &mut report);
    report.get(0).map_or(0, |e| e.code as u16)
}


/// Derives a 32-byte lowercase hex idempotency token into `OUTPUT_BUF[0..32]` and returns the byte count (32).
// SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn gift_wasm_derive_idem_token(
    schema_fp: u64,
    entity_id: u64,
    base_version: u64,
    command_fp: u64,
    client_nonce: u64,
) -> usize {
    let token = IdempotencyToken::derive(schema_fp, entity_id, base_version, command_fp, client_nonce);
    let hex = token.to_hex_bytes();
    // SAFETY:
    // 1. `hex.len() == 32 <= IO_BUF_LEN` (2048), so `[0..hex.len()]` is strictly in bounds.
    // 2. `OUTPUT_BUF` is a static, properly aligned, initialized `[u8; IO_BUF_LEN]`.
    // 3. Single-threaded, non-reentrant Wasm FFI execution guarantees exclusive access to
    //    `OUTPUT_BUF` for the duration of this copy.
    unsafe {
        let out = core::slice::from_raw_parts_mut(OUTPUT_BUF.0.get().cast::<u8>(), hex.len());
        out.copy_from_slice(&hex);
    }
    32
}