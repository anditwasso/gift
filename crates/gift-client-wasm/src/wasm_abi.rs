// @spec(SPEC-M6)
//! Minimal zero-allocation Wasm C-ABI export layer (no `wasm-bindgen`, keeping artifacts < 16 KiB).


use core::cell::UnsafeCell;


use crate::stale_view::IdempotencyToken;
use crate::validator::{validate_field, validate_le_invariant, FieldRule, FieldValue, ValidationReport};


const IO_BUF_LEN: usize = 2048;


struct WasmLinearBuf(UnsafeCell<[u8; IO_BUF_LEN]>);


// Single-threaded linear memory on `wasm32-unknown-unknown`; safely wraps static buffers to avoid `static_mut_refs` warnings.
unsafe impl Sync for WasmLinearBuf {}


static INPUT_BUF: WasmLinearBuf = WasmLinearBuf(UnsafeCell::new([0u8; IO_BUF_LEN]));
static OUTPUT_BUF: WasmLinearBuf = WasmLinearBuf(UnsafeCell::new([0u8; IO_BUF_LEN]));


#[no_mangle]
pub extern "C" fn gift_wasm_input_ptr() -> *mut u8 {
    INPUT_BUF.0.get() as *mut u8
}


#[no_mangle]
pub extern "C" fn gift_wasm_output_ptr() -> *const u8 {
    OUTPUT_BUF.0.get() as *const u8
}


#[no_mangle]
pub extern "C" fn gift_wasm_buf_cap() -> usize {
    IO_BUF_LEN
}


/// Returns `0` on success, or a deterministic `ValidationErrorCode as u16` on failure.
#[no_mangle]
pub extern "C" fn gift_wasm_validate_i64_range(field_tag: u32, val: i64, min: i64, max: i64) -> u16 {
    let mut report = ValidationReport::<1>::new();
    validate_field(field_tag, FieldValue::I64(val), FieldRule::IntRange { min, max }, &mut report);
    report.get(0).map_or(0, |e| e.code as u16)
}


/// Validates that the UTF-8 string in `INPUT_BUF[0..len]` satisfies the byte-length bounds.
#[no_mangle]
pub extern "C" fn gift_wasm_validate_str_len(field_tag: u32, len: usize, min: usize, max: usize) -> u16 {
    if len > IO_BUF_LEN {
        return crate::validator::ValidationErrorCode::StrTooLong as u16;
    }
    let slice = unsafe { &(&*INPUT_BUF.0.get())[..len] };
    let Ok(s) = core::str::from_utf8(slice) else {
        return crate::validator::ValidationErrorCode::InvalidUtf8 as u16;
    };
    let mut report = ValidationReport::<1>::new();
    validate_field(field_tag, FieldValue::Str(s), FieldRule::StrByteLen { min, max }, &mut report);
    report.get(0).map_or(0, |e| e.code as u16)
}


/// Cross-field invariant check `lhs <= rhs`.
#[no_mangle]
pub extern "C" fn gift_wasm_validate_le(rhs_field_tag: u32, lhs: i64, rhs: i64) -> u16 {
    let mut report = ValidationReport::<1>::new();
    validate_le_invariant(rhs_field_tag, lhs, rhs, &mut report);
    report.get(0).map_or(0, |e| e.code as u16)
}


/// Derives a 32-byte lowercase hex idempotency token into `OUTPUT_BUF[0..32]` and returns the byte count (32).
#[no_mangle]
pub extern "C" fn gift_wasm_derive_idem_token(
    schema_fp: u64,
    entity_id: u64,
    base_version: u64,
    command_fp: u64,
    client_nonce: u64,
) -> usize {
    let token = IdempotencyToken::derive(schema_fp, entity_id, base_version, command_fp, client_nonce);
    let hex = token.to_hex_bytes();
    unsafe {
        let out = &mut *OUTPUT_BUF.0.get();
        out[..32].copy_from_slice(&hex);
    }
    32
}