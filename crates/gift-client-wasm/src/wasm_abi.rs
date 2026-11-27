// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! Minimal zero-allocation Wasm C-ABI export layer (no `wasm-bindgen`, keeping artifacts < 16 KiB).
//!
//! # Target Soundness Gating
//!
//! - On single-threaded `wasm32` (`all(target_arch = "wasm32", not(target_feature = "atomics"))`),
//!   the static linear-memory I/O buffers and `extern "C"` exports are compiled with narrow
//!   item-level `#[allow(unsafe_code)]` overrides.
//! - On all non-`wasm32` targets (and `wasm32` builds with `target_feature = "atomics"`),
//!   every `unsafe impl Sync` and raw-pointer `extern "C"` path is compiled out and replaced
//!   by a 100% safe, zero-`unsafe` host-compatible implementation (`SafeAbiSession` plus safe
//!   validation/token helpers), eliminating native multi-threaded UB.

/// Fixed byte capacity of the linear-memory / session I/O buffers.
pub const IO_BUF_LEN: usize = 2048;

#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
mod wasm32_ffi {
    use core::cell::UnsafeCell;

    use crate::stale_view::IdempotencyToken;
    use crate::validator::{
        FieldRule, FieldValue, ValidationErrorCode, ValidationReport, validate_field,
        validate_le_invariant,
    };

    use super::IO_BUF_LEN;

    struct WasmLinearBuf(UnsafeCell<[u8; IO_BUF_LEN]>);

    // SAFETY: Compiled strictly under `#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]`.
    // In single-threaded `wasm32-unknown-unknown` without atomics, there are no OS threads or
    // shared-memory workers, and host calls into Wasm linear memory are non-reentrant, so
    // concurrent cross-thread aliasing cannot occur. Wrapping in `UnsafeCell` also avoids
    // Rust 2024 `static_mut_refs` UB.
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
    pub extern "C" fn gift_wasm_validate_i64_range(
        field_tag: u32,
        val: i64,
        min: i64,
        max: i64,
    ) -> u16 {
        let mut report = ValidationReport::<1>::new();
        validate_field(
            field_tag,
            FieldValue::I64(val),
            FieldRule::IntRange { min, max },
            &mut report,
        );
        report.get(0).map_or(0, |e| e.code as u16)
    }

    /// Validates that the UTF-8 string in `INPUT_BUF[0..len]` satisfies the byte-length bounds.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[allow(unsafe_code)]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_validate_str_len(
        field_tag: u32,
        len: usize,
        min: usize,
        max: usize,
    ) -> u16 {
        if len > IO_BUF_LEN {
            return ValidationErrorCode::StrTooLong as u16;
        }
        // SAFETY:
        // 1. `len <= IO_BUF_LEN` is enforced immediately above, so `[0..len]` is strictly in bounds.
        // 2. `INPUT_BUF` is a static, properly aligned, initialized `[u8; IO_BUF_LEN]`.
        // 3. Single-threaded, non-reentrant `wasm32` (without `atomics`) execution guarantees no
        //    mutable reference aliases `INPUT_BUF` for the lifetime of `slice`.
        let slice = unsafe {
            core::slice::from_raw_parts(INPUT_BUF.0.get().cast::<u8>().cast_const(), len)
        };
        let Ok(s) = core::str::from_utf8(slice) else {
            return ValidationErrorCode::InvalidUtf8 as u16;
        };
        let mut report = ValidationReport::<1>::new();
        validate_field(
            field_tag,
            FieldValue::Str(s),
            FieldRule::StrByteLen { min, max },
            &mut report,
        );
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
        let token = IdempotencyToken::derive(
            schema_fp,
            entity_id,
            base_version,
            command_fp,
            client_nonce,
        );
        let hex = token.to_hex_bytes();
        // SAFETY:
        // 1. `hex.len() == 32 <= IO_BUF_LEN` (2048), so `[0..hex.len()]` is strictly in bounds.
        // 2. `OUTPUT_BUF` is a static, properly aligned, initialized `[u8; IO_BUF_LEN]`.
        // 3. Single-threaded, non-reentrant `wasm32` (without `atomics`) execution guarantees
        //    exclusive access to `OUTPUT_BUF` for the duration of this copy.
        unsafe {
            let out = core::slice::from_raw_parts_mut(OUTPUT_BUF.0.get().cast::<u8>(), hex.len());
            out.copy_from_slice(&hex);
        }
        32
    }
}

#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
pub use wasm32_ffi::*;

#[cfg(not(all(target_arch = "wasm32", not(target_feature = "atomics"))))]
mod safe_host_compat {
    use crate::stale_view::IdempotencyToken;
    use crate::validator::{
        FieldRule, FieldValue, ValidationErrorCode, ValidationReport, validate_field,
        validate_le_invariant,
    };

    use super::IO_BUF_LEN;

    /// 100% safe, zero-`unsafe` host-compatible session owning private I/O buffers.
    ///
    /// Replaces static `UnsafeCell` linear-memory globals on native multi-threaded targets
    /// (and `wasm32` builds with `atomics`), guaranteeing freedom from data races and UB.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SafeAbiSession {
        input_buf: [u8; IO_BUF_LEN],
        output_buf: [u8; IO_BUF_LEN],
    }

    impl Default for SafeAbiSession {
        fn default() -> Self {
            Self::new()
        }
    }

    impl SafeAbiSession {
        /// Creates a zero-initialized safe ABI session.
        pub const fn new() -> Self {
            Self {
                input_buf: [0u8; IO_BUF_LEN],
                output_buf: [0u8; IO_BUF_LEN],
            }
        }

        /// Returns the fixed byte capacity of the session I/O buffers.
        pub const fn buf_cap(&self) -> usize {
            IO_BUF_LEN
        }

        /// Borrows the session input buffer.
        pub fn input_buf(&self) -> &[u8; IO_BUF_LEN] {
            &self.input_buf
        }

        /// Mutably borrows the session input buffer.
        pub fn input_buf_mut(&mut self) -> &mut [u8; IO_BUF_LEN] {
            &mut self.input_buf
        }

        /// Borrows the session output buffer.
        pub fn output_buf(&self) -> &[u8; IO_BUF_LEN] {
            &self.output_buf
        }

        /// Validates an `i64` field against `[min, max]`, returning `0` on success or error code.
        pub fn validate_i64_range(&self, field_tag: u32, val: i64, min: i64, max: i64) -> u16 {
            gift_wasm_validate_i64_range(field_tag, val, min, max)
        }

        /// Validates that `self.input_buf[0..len]` is valid UTF-8 within `[min, max]` bytes.
        pub fn validate_str_len(&self, field_tag: u32, len: usize, min: usize, max: usize) -> u16 {
            let Some(slice) = self.input_buf.get(..len) else {
                return ValidationErrorCode::StrTooLong as u16;
            };
            gift_wasm_validate_str_bytes(field_tag, slice, min, max)
        }

        /// Cross-field invariant check `lhs <= rhs`.
        pub fn validate_le(&self, rhs_field_tag: u32, lhs: i64, rhs: i64) -> u16 {
            gift_wasm_validate_le(rhs_field_tag, lhs, rhs)
        }

        /// Derives a 32-byte lowercase hex idempotency token into `self.output_buf[0..32]`.
        pub fn derive_idem_token(
            &mut self,
            schema_fp: u64,
            entity_id: u64,
            base_version: u64,
            command_fp: u64,
            client_nonce: u64,
        ) -> usize {
            let hex = gift_wasm_derive_idem_token_bytes(
                schema_fp,
                entity_id,
                base_version,
                command_fp,
                client_nonce,
            );
            self.output_buf[..hex.len()].copy_from_slice(&hex);
            hex.len()
        }
    }

    /// Returns the fixed byte capacity of the ABI I/O buffers.
    pub const fn gift_wasm_buf_cap() -> usize {
        IO_BUF_LEN
    }

    /// Safe native equivalent of `gift_wasm_validate_i64_range`.
    pub fn gift_wasm_validate_i64_range(field_tag: u32, val: i64, min: i64, max: i64) -> u16 {
        let mut report = ValidationReport::<1>::new();
        validate_field(
            field_tag,
            FieldValue::I64(val),
            FieldRule::IntRange { min, max },
            &mut report,
        );
        report.get(0).map_or(0, |e| e.code as u16)
    }

    /// Safe native slice-based equivalent of `gift_wasm_validate_str_len`.
    pub fn gift_wasm_validate_str_bytes(
        field_tag: u32,
        input: &[u8],
        min: usize,
        max: usize,
    ) -> u16 {
        if input.len() > IO_BUF_LEN {
            return ValidationErrorCode::StrTooLong as u16;
        }
        let Ok(s) = core::str::from_utf8(input) else {
            return ValidationErrorCode::InvalidUtf8 as u16;
        };
        let mut report = ValidationReport::<1>::new();
        validate_field(
            field_tag,
            FieldValue::Str(s),
            FieldRule::StrByteLen { min, max },
            &mut report,
        );
        report.get(0).map_or(0, |e| e.code as u16)
    }

    /// Safe native equivalent of `gift_wasm_validate_le`.
    pub fn gift_wasm_validate_le(rhs_field_tag: u32, lhs: i64, rhs: i64) -> u16 {
        let mut report = ValidationReport::<1>::new();
        validate_le_invariant(rhs_field_tag, lhs, rhs, &mut report);
        report.get(0).map_or(0, |e| e.code as u16)
    }

    /// Safe native equivalent of `gift_wasm_derive_idem_token`, returning the 32-byte lowercase hex token directly.
    pub fn gift_wasm_derive_idem_token_bytes(
        schema_fp: u64,
        entity_id: u64,
        base_version: u64,
        command_fp: u64,
        client_nonce: u64,
    ) -> [u8; 32] {
        IdempotencyToken::derive(
            schema_fp,
            entity_id,
            base_version,
            command_fp,
            client_nonce,
        )
        .to_hex_bytes()
    }
}

#[cfg(not(all(target_arch = "wasm32", not(target_feature = "atomics"))))]
pub use safe_host_compat::*;