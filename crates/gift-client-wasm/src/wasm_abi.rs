// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M6)
//! Minimal zero-allocation Wasm C-ABI export layer (no `wasm-bindgen`, keeping artifacts < 16 KiB).
//!
//! # Target Soundness Gating & Linear Channel Hardening (RT-12)
//!
//! - Every linear I/O buffer is paired with an atomic [`LinearChannelGate`] state machine
//!   (`Empty -> Writing -> Ready -> Consuming -> Consumed`) backed by `core::sync::atomic`
//!   CAS transitions. This prevents re-entrant aliasing, concurrent data races, and
//!   double-consumption (`ChannelError::AlreadyConsumed`), while enforcing strict
//!   `<= IO_BUF_LEN` bounds before any slice view is formed.
//! - On single-threaded `wasm32` (`all(target_arch = "wasm32", not(target_feature = "atomics"))`),
//!   the static linear-memory I/O buffers and `extern "C"` exports are compiled with narrow
//!   item-level `#[expect(unsafe_code)]` overrides.
//! - On all non-`wasm32` targets (and `wasm32` builds with `target_feature = "atomics"`),
//!   every `unsafe impl Sync` and raw-pointer `extern "C"` path is compiled out and replaced
//!   by a 100% safe, zero-`unsafe` host-compatible implementation (`SafeAbiSession` plus safe
//!   validation/token helpers), eliminating native multi-threaded UB.

use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

/// Fixed byte capacity of the linear-memory / session I/O buffers.
pub const IO_BUF_LEN: usize = 2048;

/// Atomic lifecycle state of a single-shot linear ABI channel.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelState {
    Empty = 0,
    Writing = 1,
    Ready = 2,
    Consuming = 3,
    Consumed = 4,
}

impl ChannelState {
    #[inline]
    const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Empty,
            1 => Self::Writing,
            2 => Self::Ready,
            3 => Self::Consuming,
            _ => Self::Consumed,
        }
    }
}

/// Deterministic error codes for linear ABI channel state and bounds violations (RT-12).
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelError {
    /// Channel is busy or holds an unconsumed payload (blocks re-entrant or overlapping writes).
    Busy = 3001,
    /// Channel does not have a committed payload ready to consume.
    NotReady = 3002,
    /// Linear payload was already consumed (prevents double-consume).
    AlreadyConsumed = 3003,
    /// Payload length exceeds [`IO_BUF_LEN`] or violates declared slice bounds.
    OutOfBounds = 3004,
}

/// Lock-free atomic state gate guarding a linear I/O buffer against data races,
/// re-entrant aliasing, out-of-bounds lengths, and duplicate consumption.
#[derive(Debug)]
pub struct LinearChannelGate {
    state: AtomicU8,
    len: AtomicUsize,
}

impl Default for LinearChannelGate {
    fn default() -> Self {
        Self::new()
    }
}

impl LinearChannelGate {
    /// Creates an empty linear channel gate.
    pub const fn new() -> Self {
        Self {
            state: AtomicU8::new(ChannelState::Empty as u8),
            len: AtomicUsize::new(0),
        }
    }

    /// Reads the current channel state with acquire semantics.
    #[inline]
    pub fn state(&self) -> ChannelState {
        ChannelState::from_u8(self.state.load(Ordering::Acquire))
    }

    /// Reads the committed payload length with acquire semantics.
    #[inline]
    pub fn payload_len(&self) -> usize {
        self.len.load(Ordering::Acquire)
    }

    /// Atomically acquires exclusive producer ownership (`Empty -> Writing`).
    pub fn try_begin_write(&self) -> Result<(), ChannelError> {
        self.state
            .compare_exchange(
                ChannelState::Empty as u8,
                ChannelState::Writing as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .map(|_| ())
            .map_err(|_| ChannelError::Busy)
    }

    /// Commits a written payload length (`Writing -> Ready`), rejecting lengths `> IO_BUF_LEN`.
    pub fn commit_write(&self, len: usize) -> Result<(), ChannelError> {
        if len > IO_BUF_LEN {
            self.abort_write();
            return Err(ChannelError::OutOfBounds);
        }
        self.len.store(len, Ordering::Release);
        self.state
            .compare_exchange(
                ChannelState::Writing as u8,
                ChannelState::Ready as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .map(|_| ())
            .map_err(|_| ChannelError::Busy)
    }

    /// Rolls back an in-progress write (`Writing -> Empty`).
    pub fn abort_write(&self) {
        self.len.store(0, Ordering::Release);
        let _ = self.state.compare_exchange(
            ChannelState::Writing as u8,
            ChannelState::Empty as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    /// Atomically claims single-shot consumer ownership (`Ready -> Consuming`).
    ///
    /// Guarantees that at most one caller can ever consume a committed payload;
    /// any concurrent or subsequent caller receives [`ChannelError::AlreadyConsumed`].
    pub fn try_begin_consume(&self) -> Result<usize, ChannelError> {
        match self.state.compare_exchange(
            ChannelState::Ready as u8,
            ChannelState::Consuming as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                let len = self.len.load(Ordering::Acquire);
                if len > IO_BUF_LEN {
                    self.finish_consume();
                    return Err(ChannelError::OutOfBounds);
                }
                Ok(len)
            }
            Err(actual) => match ChannelState::from_u8(actual) {
                ChannelState::Consuming | ChannelState::Consumed => {
                    Err(ChannelError::AlreadyConsumed)
                }
                ChannelState::Empty | ChannelState::Writing => Err(ChannelError::NotReady),
                ChannelState::Ready => Err(ChannelError::Busy),
            },
        }
    }

    /// Atomically claims an `Empty` channel for a legacy direct-buffer consume (`Empty -> Consuming`).
    #[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
    fn try_claim_empty_for_consume(&self) -> Result<(), ChannelError> {
        self.state
            .compare_exchange(
                ChannelState::Empty as u8,
                ChannelState::Consuming as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .map(|_| ())
            .map_err(|_| ChannelError::Busy)
    }

    /// Marks consumption complete (`Consuming -> Consumed`) and clears the length.
    #[inline]
    pub fn finish_consume(&self) {
        self.len.store(0, Ordering::Release);
        self.state
            .store(ChannelState::Consumed as u8, Ordering::Release);
    }

    /// Resets a consumed (or already empty) channel back to `Empty`.
    /// Rejects resetting while a write, ready payload, or active consume is in flight.
    pub fn reset(&self) -> Result<(), ChannelError> {
        match self.state.compare_exchange(
            ChannelState::Consumed as u8,
            ChannelState::Empty as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                self.len.store(0, Ordering::Release);
                Ok(())
            }
            Err(actual) if actual == ChannelState::Empty as u8 => Ok(()),
            Err(_) => Err(ChannelError::Busy),
        }
    }
}

#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
mod wasm32_ffi {
    use core::cell::UnsafeCell;

    use crate::stale_view::IdempotencyToken;
    use crate::validator::{
        FieldRule, FieldValue, ValidationErrorCode, ValidationReport, validate_field,
        validate_le_invariant,
    };

    use super::{ChannelError, IO_BUF_LEN, LinearChannelGate};

    struct WasmLinearBuf(UnsafeCell<[u8; IO_BUF_LEN]>);

    // SAFETY: Compiled strictly under `#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]`.
    // In single-threaded `wasm32-unknown-unknown` without atomics, there are no OS threads or
    // shared-memory workers, and all access to `INPUT_BUF`/`OUTPUT_BUF` is serialized through
    // atomic `LinearChannelGate` CAS transitions (`INPUT_GATE`/`OUTPUT_GATE`) preventing
    // re-entrant aliasing or duplicate consumption. Wrapping in `UnsafeCell` also avoids
    // Rust 2024 `static_mut_refs` UB.
    #[expect(unsafe_code,
        reason = "single-threaded wasm32 without atomics; LinearChannelGate serializes all access"
    )]
    // SAFETY: WasmLinearBuf is only compiled on single-threaded wasm32 without atomics;
    // LinearChannelGate serializes all reads and writes exclusively.
    unsafe impl Sync for WasmLinearBuf {}

    static INPUT_BUF: WasmLinearBuf = WasmLinearBuf(UnsafeCell::new([0u8; IO_BUF_LEN]));
    static OUTPUT_BUF: WasmLinearBuf = WasmLinearBuf(UnsafeCell::new([0u8; IO_BUF_LEN]));
    static INPUT_GATE: LinearChannelGate = LinearChannelGate::new();
    static OUTPUT_GATE: LinearChannelGate = LinearChannelGate::new();

    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_input_ptr() -> *mut u8 {
        let _ = INPUT_GATE.reset();
        INPUT_BUF.0.get() as *mut u8
    }

    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_output_ptr() -> *const u8 {
        OUTPUT_BUF.0.get() as *const u8
    }

    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_buf_cap() -> usize {
        IO_BUF_LEN
    }

    /// Atomically commits `len` bytes written to `INPUT_BUF` (`Empty -> Writing -> Ready`).
    /// Returns `0` on success or a `ChannelError as u16` code on failure.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_input_commit(len: usize) -> u16 {
        if len > IO_BUF_LEN {
            return ChannelError::OutOfBounds as u16;
        }
        if let Err(err) = INPUT_GATE.try_begin_write() {
            return err as u16;
        }
        match INPUT_GATE.commit_write(len) {
            Ok(()) => 0,
            Err(err) => err as u16,
        }
    }

    /// Atomically consumes the ready output payload once (`Ready -> Consuming -> Consumed`),
    /// returning its byte length (`32`) on first call and `0` on any duplicate consume.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_output_consume_len() -> usize {
        let Ok(len) = OUTPUT_GATE.try_begin_consume() else {
            return 0;
        };
        OUTPUT_GATE.finish_consume();
        len
    }

    /// Resets consumed linear channels back to `Empty`. Returns `0` on success or `ChannelError::Busy as u16`.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_channel_reset() -> u16 {
        if let Err(err) = INPUT_GATE.reset() {
            return err as u16;
        }
        if let Err(err) = OUTPUT_GATE.reset() {
            return err as u16;
        }
        0
    }

    /// Returns `0` on success, or a deterministic `ValidationErrorCode as u16` on failure.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_validate_i64_range(
        field_tag: u32,
        val: i64,
        min: i64,
        max: i64,
    ) -> u16 {
        if min > max {
            return ValidationErrorCode::OutOfRange as u16;
        }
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
    /// Enforces atomic single-shot consumption via `INPUT_GATE` to block re-entrancy and double-consume.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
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
        if min > max {
            return ValidationErrorCode::OutOfRange as u16;
        }
        let effective_len = match INPUT_GATE.try_begin_consume() {
            Ok(committed_len) => {
                if len > committed_len || committed_len > IO_BUF_LEN {
                    INPUT_GATE.finish_consume();
                    return ChannelError::OutOfBounds as u16;
                }
                len
            }
            Err(ChannelError::NotReady) => {
                if INPUT_GATE.try_claim_empty_for_consume().is_err() {
                    return ChannelError::Busy as u16;
                }
                len
            }
            Err(err) => return err as u16,
        };
        let code = {
            // SAFETY:
            // 1. `effective_len <= IO_BUF_LEN` is enforced above, so `[0..effective_len]` is strictly in bounds.
            // 2. `INPUT_BUF` is a static, properly aligned, initialized `[u8; IO_BUF_LEN]`.
            // 3. `INPUT_GATE` is atomically in `ChannelState::Consuming` under single-threaded `wasm32`
            //    (without `atomics`), guaranteeing exclusive non-reentrant read access until `finish_consume`.
            let slice = unsafe {
                core::slice::from_raw_parts(
                    INPUT_BUF.0.get().cast::<u8>().cast_const(),
                    effective_len,
                )
            };
            match core::str::from_utf8(slice) {
                Ok(s) => {
                    let mut report = ValidationReport::<1>::new();
                    validate_field(
                        field_tag,
                        FieldValue::Str(s),
                        FieldRule::StrByteLen { min, max },
                        &mut report,
                    );
                    report.get(0).map_or(0, |e| e.code as u16)
                }
                Err(_) => ValidationErrorCode::InvalidUtf8 as u16,
            }
        };
        INPUT_GATE.finish_consume();
        code
    }

    /// Cross-field invariant check `lhs <= rhs`.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_validate_le(rhs_field_tag: u32, lhs: i64, rhs: i64) -> u16 {
        let mut report = ValidationReport::<1>::new();
        validate_le_invariant(rhs_field_tag, lhs, rhs, &mut report);
        report.get(0).map_or(0, |e| e.code as u16)
    }

    /// Derives a 32-byte lowercase hex idempotency token into `OUTPUT_BUF[0..32]` and returns the byte count (32),
    /// or `0` if `OUTPUT_GATE` is busy or holds an unconsumed payload.
    // SAFETY: Exported symbol name is unique within the `gift-client-wasm` C-ABI surface.
    #[expect(unsafe_code, reason = "WASM C-ABI linear-memory export boundary")]
    #[unsafe(no_mangle)]
    pub extern "C" fn gift_wasm_derive_idem_token(
        schema_fp: u64,
        entity_id: u64,
        base_version: u64,
        command_fp: u64,
        client_nonce: u64,
    ) -> usize {
        let _ = OUTPUT_GATE.reset();
        if OUTPUT_GATE.try_begin_write().is_err() {
            return 0;
        }
        let token =
            IdempotencyToken::derive(schema_fp, entity_id, base_version, command_fp, client_nonce);
        let hex = token.to_hex_bytes();
        // SAFETY:
        // 1. `hex.len() == 32 <= IO_BUF_LEN` (2048), so `[0..hex.len()]` is strictly in bounds.
        // 2. `OUTPUT_BUF` is a static, properly aligned, initialized `[u8; IO_BUF_LEN]`.
        // 3. `OUTPUT_GATE` holds exclusive `ChannelState::Writing` ownership under single-threaded
        //    `wasm32` (without `atomics`) for the duration of this copy.
        unsafe {
            let out = core::slice::from_raw_parts_mut(OUTPUT_BUF.0.get().cast::<u8>(), hex.len());
            out.copy_from_slice(&hex);
        }
        if OUTPUT_GATE.commit_write(hex.len()).is_err() {
            return 0;
        }
        hex.len()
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

    use super::{ChannelError, ChannelState, IO_BUF_LEN, LinearChannelGate};

    /// 100% safe, zero-`unsafe` host-compatible session owning private I/O buffers
    /// guarded by atomic [`LinearChannelGate`] state machines.
    ///
    /// Replaces static `UnsafeCell` linear-memory globals on native multi-threaded targets
    /// (and `wasm32` builds with `atomics`), guaranteeing freedom from data races,
    /// double-consumption, and UB.
    #[derive(Debug)]
    pub struct SafeAbiSession {
        input_buf: [u8; IO_BUF_LEN],
        output_buf: [u8; IO_BUF_LEN],
        input_gate: LinearChannelGate,
        output_gate: LinearChannelGate,
    }

    impl Default for SafeAbiSession {
        fn default() -> Self {
            Self::new()
        }
    }

    impl SafeAbiSession {
        /// Creates a zero-initialized safe ABI session with `Empty` linear channels.
        pub const fn new() -> Self {
            Self {
                input_buf: [0u8; IO_BUF_LEN],
                output_buf: [0u8; IO_BUF_LEN],
                input_gate: LinearChannelGate::new(),
                output_gate: LinearChannelGate::new(),
            }
        }

        /// Returns the fixed byte capacity of the session I/O buffers.
        pub const fn buf_cap(&self) -> usize {
            IO_BUF_LEN
        }

        /// Returns the current atomic state of the input linear channel.
        pub fn input_channel_state(&self) -> ChannelState {
            self.input_gate.state()
        }

        /// Returns the current atomic state of the output linear channel.
        pub fn output_channel_state(&self) -> ChannelState {
            self.output_gate.state()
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

        /// Writes `bytes` into the input channel with strict bounds checking and atomic
        /// `Empty -> Writing -> Ready` state transition.
        pub fn write_input(&mut self, bytes: &[u8]) -> Result<(), ChannelError> {
            if bytes.len() > IO_BUF_LEN {
                return Err(ChannelError::OutOfBounds);
            }
            self.input_gate.try_begin_write()?;
            let Some(dst) = self.input_buf.get_mut(..bytes.len()) else {
                return Err(ChannelError::OutOfBounds);
            };
            dst.copy_from_slice(bytes);
            self.input_gate.commit_write(bytes.len())
        }

        /// Atomically consumes the ready input payload (`Ready -> Consuming -> Consumed`)
        /// and validates UTF-8 and `[min, max]` byte-length bounds.
        ///
        /// A second call without resetting and writing fresh input returns
        /// `Err(ChannelError::AlreadyConsumed)`.
        pub fn consume_and_validate_str(
            &self,
            field_tag: u32,
            min: usize,
            max: usize,
        ) -> Result<u16, ChannelError> {
            let len = self.input_gate.try_begin_consume()?;
            let Some(slice) = self.input_buf.get(..len) else {
                self.input_gate.finish_consume();
                return Err(ChannelError::OutOfBounds);
            };
            let code = gift_wasm_validate_str_bytes(field_tag, slice, min, max);
            self.input_gate.finish_consume();
            Ok(code)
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

        /// Derives a 32-byte lowercase hex idempotency token into `self.output_buf[0..32]`
        /// through the atomic output linear channel (`Empty -> Writing -> Ready`).
        pub fn derive_idem_token_linear(
            &mut self,
            schema_fp: u64,
            entity_id: u64,
            base_version: u64,
            command_fp: u64,
            client_nonce: u64,
        ) -> Result<usize, ChannelError> {
            self.output_gate.try_begin_write()?;
            let hex = gift_wasm_derive_idem_token_bytes(
                schema_fp,
                entity_id,
                base_version,
                command_fp,
                client_nonce,
            );
            let Some(dst) = self.output_buf.get_mut(..hex.len()) else {
                return Err(ChannelError::OutOfBounds);
            };
            dst.copy_from_slice(&hex);
            self.output_gate.commit_write(hex.len())?;
            Ok(hex.len())
        }

        /// Atomically consumes the 32-byte output token once (`Ready -> Consuming -> Consumed`).
        /// Any duplicate consume attempt fails with `Err(ChannelError::AlreadyConsumed)`.
        pub fn consume_output_token(&self) -> Result<[u8; 32], ChannelError> {
            let len = self.output_gate.try_begin_consume()?;
            if len != 32 || len > IO_BUF_LEN {
                self.output_gate.finish_consume();
                return Err(ChannelError::OutOfBounds);
            }
            let Some(src) = self.output_buf.get(..32) else {
                self.output_gate.finish_consume();
                return Err(ChannelError::OutOfBounds);
            };
            let mut out = [0u8; 32];
            out.copy_from_slice(src);
            self.output_gate.finish_consume();
            Ok(out)
        }

        /// Resets consumed linear channels back to `Empty` for reuse.
        pub fn reset_channels(&self) -> Result<(), ChannelError> {
            self.input_gate.reset()?;
            self.output_gate.reset()?;
            Ok(())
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
            let _ = self.output_gate.reset();
            self.derive_idem_token_linear(
                schema_fp,
                entity_id,
                base_version,
                command_fp,
                client_nonce,
            )
            .unwrap_or_default()
        }
    }

    /// Returns the fixed byte capacity of the ABI I/O buffers.
    pub const fn gift_wasm_buf_cap() -> usize {
        IO_BUF_LEN
    }

    /// Safe native equivalent of `gift_wasm_validate_i64_range`.
    pub fn gift_wasm_validate_i64_range(field_tag: u32, val: i64, min: i64, max: i64) -> u16 {
        if min > max {
            return ValidationErrorCode::OutOfRange as u16;
        }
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
        if min > max {
            return ValidationErrorCode::OutOfRange as u16;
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
        IdempotencyToken::derive(schema_fp, entity_id, base_version, command_fp, client_nonce)
            .to_hex_bytes()
    }
}

#[cfg(not(all(target_arch = "wasm32", not(target_feature = "atomics"))))]
pub use safe_host_compat::*;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::validator::ValidationErrorCode;
    use std::sync::{Arc, Barrier};
    use std::thread;

    #[test]
    fn linear_channel_prevents_double_consume_and_enforces_bounds() {
        let mut session = SafeAbiSession::new();
        assert_eq!(session.input_channel_state(), ChannelState::Empty);
        assert_eq!(
            session.consume_and_validate_str(1, 1, 16),
            Err(ChannelError::NotReady)
        );

        // Oversized payload is rejected before state mutates.
        let oversized = [b'a'; IO_BUF_LEN + 1];
        assert_eq!(
            session.write_input(&oversized),
            Err(ChannelError::OutOfBounds)
        );
        assert_eq!(session.input_channel_state(), ChannelState::Empty);

        // Valid write transitions Empty -> Ready; second write while Ready is blocked.
        session.write_input(b"order-42").expect("write input");
        assert_eq!(session.input_channel_state(), ChannelState::Ready);
        assert_eq!(session.write_input(b"second"), Err(ChannelError::Busy));

        // First consume succeeds; second consume is rejected with AlreadyConsumed.
        assert_eq!(session.consume_and_validate_str(1, 1, 16), Ok(0));
        assert_eq!(session.input_channel_state(), ChannelState::Consumed);
        assert_eq!(
            session.consume_and_validate_str(1, 1, 16),
            Err(ChannelError::AlreadyConsumed)
        );

        // Output token linear channel enforces single-shot consume as well.
        assert_eq!(session.derive_idem_token_linear(1, 2, 3, 4, 5), Ok(32));
        assert_eq!(
            session.derive_idem_token_linear(1, 2, 3, 4, 6),
            Err(ChannelError::Busy)
        );
        let tok = session.consume_output_token().expect("first consume");
        assert_eq!(tok.len(), 32);
        assert_eq!(
            session.consume_output_token(),
            Err(ChannelError::AlreadyConsumed)
        );

        // Reset restores both channels to Empty.
        session.reset_channels().expect("reset consumed channels");
        assert_eq!(session.input_channel_state(), ChannelState::Empty);
        assert_eq!(session.output_channel_state(), ChannelState::Empty);

        // Inverted min > max bounds fail closed.
        assert_eq!(
            gift_wasm_validate_i64_range(1, 5, 10, 1),
            ValidationErrorCode::OutOfRange as u16
        );
        assert_eq!(
            gift_wasm_validate_str_bytes(1, b"abc", 10, 2),
            ValidationErrorCode::OutOfRange as u16
        );
    }

    #[test]
    fn linear_channel_gate_concurrent_consume_allows_exactly_one_winner() {
        let gate = Arc::new(LinearChannelGate::new());
        gate.try_begin_write().expect("begin write");
        gate.commit_write(32).expect("commit write");

        const THREADS: usize = 8;
        let barrier = Arc::new(Barrier::new(THREADS));
        let mut handles = Vec::with_capacity(THREADS);
        for _ in 0..THREADS {
            let g = Arc::clone(&gate);
            let b = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                b.wait();
                match g.try_begin_consume() {
                    Ok(len) => {
                        g.finish_consume();
                        Ok(len)
                    }
                    Err(err) => Err(err),
                }
            }));
        }

        let mut winners = 0usize;
        let mut rejected_double = 0usize;
        for h in handles {
            match h.join().expect("thread join") {
                Ok(len) => {
                    assert_eq!(len, 32);
                    winners += 1;
                }
                Err(ChannelError::AlreadyConsumed) => {
                    rejected_double += 1;
                }
                Err(other) => panic!("unexpected error from concurrent consume: {other:?}"),
            }
        }
        assert_eq!(winners, 1);
        assert_eq!(rejected_double, THREADS - 1);
        assert_eq!(gate.state(), ChannelState::Consumed);
    }
}
