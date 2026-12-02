#![allow(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
#![deny(unsafe_op_in_unsafe_fn)]

//! Quarantined Wasm32 linear-memory C-ABI shim for the Gift G1 browser Playground.
//!
//! Compiled exclusively on `target_arch = "wasm32"`. Exposes five `u32`-only
//! `extern "C"` symbols (`gift_abi_version`, `gift_alloc`, `gift_dealloc`,
//! `gift_eval_json`, `gift_out_ptr`) so vanilla browser WebWorkers can invoke
//! [`crate::check_and_compile_json`] without `wasm-bindgen` or `BigInt`.

use std::cell::RefCell;

use crate::PROOF_TIER_LABEL;

/// Hard upper bound on a single JSON request payload crossing the Wasm32 boundary (`4 MiB`).
const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;

thread_local! {
    /// Single-threaded Wasm32 WebWorker response buffer retained until the next `gift_eval_json`.
    static LAST_OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn store_output(json: String) -> u32 {
    let bytes = json.into_bytes();
    let len = u32::try_from(bytes.len()).unwrap_or(0);
    LAST_OUT.with(|cell| {
        *cell.borrow_mut() = bytes;
    });
    len
}

fn structured_error_json(code: &str, message: &str) -> String {
    format!(
        "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
         \"diagnostics\":[{{\"code\":\"{code}\",\"severity\":\"error\",\
         \"line\":1,\"col\":1,\"message\":\"{message}\"}}]}}"
    )
}

/// Returns the frozen Playground Wasm32 C-ABI version (`1`).
#[unsafe(no_mangle)]
pub extern "C" fn gift_abi_version() -> u32 {
    crate::wasm_abi_version()
}

/// Allocates a zeroed linear-memory buffer of `len` bytes and returns its non-zero pointer.
///
/// Returns `0` when `len == 0` or `len > MAX_REQUEST_BYTES`.
#[unsafe(no_mangle)]
pub extern "C" fn gift_alloc(len: u32) -> u32 {
    let size = len as usize;
    if size == 0 || size > MAX_REQUEST_BYTES {
        return 0;
    }
    let buf: Box<[u8]> = vec![0u8; size].into_boxed_slice();
    let raw = Box::into_raw(buf).cast::<u8>() as usize;
    u32::try_from(raw).unwrap_or(0)
}

/// Frees a linear-memory buffer previously returned by [`gift_alloc`].
///
/// No-op when `ptr == 0`, `len == 0`, or `len > MAX_REQUEST_BYTES`.
#[unsafe(no_mangle)]
pub extern "C" fn gift_dealloc(ptr: u32, len: u32) {
    let size = len as usize;
    if ptr == 0 || size == 0 || size > MAX_REQUEST_BYTES {
        return;
    }
    let raw_slice = std::ptr::slice_from_raw_parts_mut(ptr as usize as *mut u8, size);
    // SAFETY: `ptr` and `len` must match a live allocation created by `gift_alloc(len)`
    // that has not yet been freed. Zero/oversized values are rejected above.
    unsafe {
        drop(Box::from_raw(raw_slice));
    }
}

/// Evaluates a UTF-8 JSON request at `(in_ptr, in_len)` via [`crate::check_and_compile_json`].
///
/// Stores the UTF-8 JSON response in the internal output buffer (retrievable via
/// [`gift_out_ptr`]) and returns its byte length. Invalid bounds or non-UTF-8
/// payloads return structured `E-WASM-BOUNDS` / `E-WASM-UTF8` JSON errors without panicking.
#[unsafe(no_mangle)]
pub extern "C" fn gift_eval_json(in_ptr: u32, in_len: u32) -> u32 {
    let size = in_len as usize;
    if in_ptr == 0 || size == 0 || size > MAX_REQUEST_BYTES {
        return store_output(structured_error_json(
            "E-WASM-BOUNDS",
            "invalid Wasm32 input buffer pointer or length",
        ));
    }
    // SAFETY: Caller allocated `[in_ptr .. in_ptr + in_len]` via `gift_alloc(in_len)`
    // and populated it prior to calling `gift_eval_json`. Non-null and `<= MAX_REQUEST_BYTES`
    // are checked above.
    let input_bytes = unsafe { core::slice::from_raw_parts(in_ptr as usize as *const u8, size) };
    let Ok(req_str) = core::str::from_utf8(input_bytes) else {
        return store_output(structured_error_json(
            "E-WASM-UTF8",
            "input request buffer is not valid UTF-8",
        ));
    };
    let response = crate::check_and_compile_json(req_str);
    store_output(response)
}

/// Returns the linear-memory pointer to the most recent [`gift_eval_json`] response buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gift_out_ptr() -> u32 {
    LAST_OUT.with(|cell| {
        let buf = cell.borrow();
        if buf.is_empty() {
            0
        } else {
            u32::try_from(buf.as_ptr() as usize).unwrap_or(0)
        }
    })
}
