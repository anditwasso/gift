#![forbid(unsafe_code)]
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Zero-unsafe `#[repr(C)]` native host ABI bridge (`NativeHostAbi` / `NativeHostRuntime`).
//!
//! Exposes [`GenerationalArena`], [`OsIoHost`], and [`StructuredScheduler`] to native-compiled
//! Gift targets (Cranelift, Rust-0, and Wasm hosts) through fixed-layout `#[repr(C)]` call and
//! result frames with:
//! - compile-time layout assertions on every ABI frame and handle type;
//! - an outer `std::panic::catch_unwind` panic firewall on every host boundary entry point that
//!   converts any internal panic into [`HostStatus::InternalPanic`] and permanently poisons the
//!   runtime (`HostStatus::RuntimePoisoned`) rather than unwinding across an ABI boundary;
//! - a host-managed, unforgeable generational capability table (`CapHandle`) that never trusts
//!   caller-supplied raw capability bitmasks to grant authority; and
//! - fail-closed secret-allocation read guards (`HostStatus::SecretBoundaryViolation`).

use core::fmt;
use std::collections::BTreeSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use crate::arena::{AllocKind, ArenaError, ArenaHandle, GenerationalArena};
use crate::async_sched::{SchedulerConfig, StructuredScheduler};
use crate::os_runtime::{
    CAP_BIT_CLOCK_MONOTONIC, CAP_BIT_CLOCK_WALL, CAP_BIT_FS_READ, CAP_BIT_FS_WRITE,
    CAP_BIT_NET_LOOPBACK, OsCapabilities, OsIoError, OsIoHost,
};

/// Maximum number of capability slots maintained in a single [`NativeHostRuntime`] CSpace.
const MAX_CAP_SLOTS: usize = 4096;

/// ABI capability bit for loopback TCP network operations (mirrors [`CAP_BIT_NET_LOOPBACK`]).
pub const ABI_CAP_NET_LOOPBACK: u32 = CAP_BIT_NET_LOOPBACK as u32;
/// ABI capability bit for sandboxed filesystem reads (mirrors [`CAP_BIT_FS_READ`]).
pub const ABI_CAP_FS_READ: u32 = CAP_BIT_FS_READ as u32;
/// ABI capability bit for sandboxed atomic filesystem writes (mirrors [`CAP_BIT_FS_WRITE`]).
pub const ABI_CAP_FS_WRITE: u32 = CAP_BIT_FS_WRITE as u32;
/// ABI capability bit for monotonic clock queries (mirrors [`CAP_BIT_CLOCK_MONOTONIC`]).
pub const ABI_CAP_CLOCK_MONOTONIC: u32 = CAP_BIT_CLOCK_MONOTONIC as u32;
/// ABI capability bit for wall clock queries (mirrors [`CAP_BIT_CLOCK_WALL`]).
pub const ABI_CAP_CLOCK_WALL: u32 = CAP_BIT_CLOCK_WALL as u32;
/// ABI capability bit for generational heap arena operations.
pub const ABI_CAP_ARENA: u32 = 1 << 8;
/// ABI capability bit for structured cooperative scheduler stepping.
pub const ABI_CAP_SCHED: u32 = 1 << 9;
/// Convenience mask containing every native host ABI capability bit.
pub const ABI_CAP_ALL: u32 = ABI_CAP_NET_LOOPBACK
    | ABI_CAP_FS_READ
    | ABI_CAP_FS_WRITE
    | ABI_CAP_CLOCK_MONOTONIC
    | ABI_CAP_CLOCK_WALL
    | ABI_CAP_ARENA
    | ABI_CAP_SCHED;

/// Fixed-discriminant operation codes accepted by [`NativeHostRuntime::call_with_handle`].
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostOpCode {
    /// Allocate a buffer in [`GenerationalArena`].
    /// `arg0` = byte length, `arg1` = kind (`0` = Normal, `1` = Secret).
    /// Returns packed `(generation << 32) | slot` in `value` and allocated length in `bytes_len`.
    ArenaAlloc = 1,
    /// Deallocate a handle in [`GenerationalArena`].
    /// `arg0` = packed `(generation << 32) | slot`, `arg1` = allocation length (`u32`).
    ArenaFree = 2,
    /// Write a little-endian `i64` into a live [`GenerationalArena`] allocation.
    /// `arg0` = packed `(generation << 32) | slot`, `arg1` = packed `(len << 32) | offset`,
    /// `arg2` = `i64` bit pattern.
    ArenaWriteI64 = 3,
    /// Read a little-endian `i64` from a live non-secret [`GenerationalArena`] allocation.
    /// `arg0` = packed `(generation << 32) | slot`, `arg1` = packed `(len << 32) | offset`.
    /// Returns the read `i64` in `value`.
    ArenaReadI64 = 4,
    /// Query monotonic elapsed nanoseconds since host boot.
    /// Returns nanoseconds in `value` (saturated at `i64::MAX`).
    ClockMonoNs = 10,
    /// Query wall-clock nanoseconds elapsed since `UNIX_EPOCH`.
    /// Returns nanoseconds in `value` (saturated at `i64::MAX`).
    ClockWallNs = 11,
    /// Atomically write a file strictly inside `sandbox_root`.
    /// `arg0` = UTF-8 path byte length; `payload[..arg0]` = relative path, `payload[arg0..]` = data.
    /// Returns bytes written in `value`.
    FsWriteAtomic = 20,
    /// Read a file strictly inside `sandbox_root`.
    /// `payload` (or `payload[..arg0]` if `arg0 > 0`) = UTF-8 relative path.
    /// Returns file contents in the output `Vec<u8>`, byte count in `value` and `bytes_len`.
    FsRead = 21,
    /// Perform a bounded loopback TCP request/response exchange.
    /// `arg0` = TCP port (`u16`), `arg1` = optional big-endian IPv4 (`0` defaults to `127.0.0.1`),
    /// `payload` = request bytes. Returns response bytes in the output `Vec<u8>`.
    TcpLoopbackEcho = 30,
    /// Poll one ready task in [`StructuredScheduler`].
    /// Returns polled `TaskId` in `value`, or `0` when the ready queue is empty.
    SchedStep = 40,
}

impl HostOpCode {
    /// Decodes a raw `u32` opcode into a [`HostOpCode`].
    #[must_use]
    pub const fn from_u32(raw: u32) -> Option<Self> {
        match raw {
            1 => Some(Self::ArenaAlloc),
            2 => Some(Self::ArenaFree),
            3 => Some(Self::ArenaWriteI64),
            4 => Some(Self::ArenaReadI64),
            10 => Some(Self::ClockMonoNs),
            11 => Some(Self::ClockWallNs),
            20 => Some(Self::FsWriteAtomic),
            21 => Some(Self::FsRead),
            30 => Some(Self::TcpLoopbackEcho),
            40 => Some(Self::SchedStep),
            _ => None,
        }
    }

    /// Returns the required ABI capability bit for this opcode.
    #[must_use]
    pub const fn required_cap_bit(self) -> u32 {
        match self {
            Self::ArenaAlloc | Self::ArenaFree | Self::ArenaWriteI64 | Self::ArenaReadI64 => {
                ABI_CAP_ARENA
            }
            Self::ClockMonoNs => ABI_CAP_CLOCK_MONOTONIC,
            Self::ClockWallNs => ABI_CAP_CLOCK_WALL,
            Self::FsWriteAtomic => ABI_CAP_FS_WRITE,
            Self::FsRead => ABI_CAP_FS_READ,
            Self::TcpLoopbackEcho => ABI_CAP_NET_LOOPBACK,
            Self::SchedStep => ABI_CAP_SCHED,
        }
    }
}

impl TryFrom<u32> for HostOpCode {
    type Error = HostStatus;

    /// Converts a raw `u32` opcode into a [`HostOpCode`].
    ///
    /// # Errors
    ///
    /// Returns [`HostStatus::UnknownOpcode`] when `value` does not match any valid
    /// [`HostOpCode`] discriminant.
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::from_u32(value).ok_or(HostStatus::UnknownOpcode)
    }
}

/// Deterministic `i32` status codes returned in [`HostCallResult::status`].
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostStatus {
    /// Operation completed successfully.
    Ok = 0,
    /// Opcode is not recognized by this host ABI.
    UnknownOpcode = -1,
    /// Caller handle was missing, invalid, revoked, or lacked the required capability bit.
    CapabilityDenied = -2,
    /// One or more frame arguments or payload bytes were malformed.
    InvalidArg = -3,
    /// Host capability table reached its maximum slot capacity.
    CapabilityTableFull = -4,
    /// Arena memory quota exceeded.
    ArenaQuotaExceeded = -10,
    /// Arena handle was invalid or forged.
    ArenaInvalidHandle = -11,
    /// Arena handle referred to a freed or superseded allocation (UAF/ABA).
    ArenaUseAfterFree = -12,
    /// Arena read/write exceeded allocation bounds.
    ArenaOutOfBounds = -13,
    /// Arena rejected a zero-byte allocation.
    ArenaZeroSize = -14,
    /// Arena slot generation counter overflowed `u32::MAX`.
    ArenaGenerationOverflow = -15,
    /// Attempted to read raw bytes/words across the ABI boundary from a secret allocation.
    SecretBoundaryViolation = -16,
    /// Filesystem path attempted traversal or symlink escape outside `sandbox_root`.
    PathTraversal = -20,
    /// Network operation targeted a non-loopback address.
    NonLoopbackAddress = -21,
    /// File or network payload exceeded configured limits.
    PayloadTooLarge = -22,
    /// Underlying OS I/O error occurred.
    IoError = -23,
    /// An internal Rust panic was caught by the ABI panic firewall and converted deterministically.
    InternalPanic = -100,
    /// The host runtime was permanently poisoned by a prior caught panic and rejects all calls.
    RuntimePoisoned = -101,
}

/// Alias for [`HostStatus`] matching the RFC-003 ABI status naming convention.
pub type AbiStatus = HostStatus;

impl HostStatus {
    /// Returns the raw `i32` ABI status code.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }
}

impl From<ArenaError> for HostStatus {
    fn from(err: ArenaError) -> Self {
        match err {
            ArenaError::QuotaExceeded => Self::ArenaQuotaExceeded,
            ArenaError::InvalidHandle => Self::ArenaInvalidHandle,
            ArenaError::UseAfterFree => Self::ArenaUseAfterFree,
            ArenaError::OutOfBounds => Self::ArenaOutOfBounds,
            ArenaError::ZeroSizeAllocation => Self::ArenaZeroSize,
            ArenaError::GenerationOverflow => Self::ArenaGenerationOverflow,
        }
    }
}

impl From<&OsIoError> for HostStatus {
    fn from(err: &OsIoError) -> Self {
        match err {
            OsIoError::CapabilityDenied(_) => Self::CapabilityDenied,
            OsIoError::PathTraversal(_) => Self::PathTraversal,
            OsIoError::NonLoopbackAddress(_) => Self::NonLoopbackAddress,
            OsIoError::PayloadTooLarge { .. } => Self::PayloadTooLarge,
            OsIoError::Io(_) => Self::IoError,
        }
    }
}

/// Unforgeable host-issued generational capability handle (`#[repr(C)]`, 8 bytes).
///
/// Callers cannot mint or elevate authority by fabricating raw permission bitmasks.
/// Every [`CapHandle`] is allocated inside the host's private capability table and
/// validated by `(slot_idx, generation)` on every boundary call.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CapHandle {
    /// Zero-based index into the host runtime's private capability table.
    pub slot_idx: u32,
    /// Monotonic generation counter preventing use-after-revoke and ABA handle reuse.
    pub generation: u32,
}

impl CapHandle {
    /// Sentinel invalid capability handle (`generation == 0`) that is always rejected.
    pub const INVALID: Self = Self {
        slot_idx: u32::MAX,
        generation: 0,
    };

    /// Packs this handle into a 64-bit wire value `(generation << 32) | slot_idx`.
    #[must_use]
    pub const fn pack_u64(self) -> u64 {
        ((self.generation as u64) << 32) | (self.slot_idx as u64)
    }

    /// Unpacks a 64-bit wire value `(generation << 32) | slot_idx` into a [`CapHandle`].
    #[must_use]
    pub const fn unpack_u64(raw: u64) -> Self {
        Self {
            slot_idx: (raw & 0xFFFF_FFFF) as u32,
            generation: (raw >> 32) as u32,
        }
    }

    /// Returns `true` when `generation == 0`, indicating an unissued or sentinel handle.
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.generation == 0
    }
}

/// Fixed-layout C-ABI call frame passed from native Gift code into the host bridge.
///
/// The `cap_mask` field is retained strictly for `#[repr(C)]` wire compatibility and optional
/// monotonic narrowing; it is **never** trusted to grant authority without a valid host-issued
/// [`CapHandle`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostCallFrame {
    /// Encoded [`HostOpCode`] discriminant.
    pub opcode: u32,
    /// Optional caller-requested narrowing bitmask (`0` inherits the full handle mask;
    /// non-zero values are intersected with the host-issued handle mask and can never elevate).
    pub cap_mask: u32,
    /// First opcode-specific 64-bit argument.
    pub arg0: u64,
    /// Second opcode-specific 64-bit argument.
    pub arg1: u64,
    /// Third opcode-specific 64-bit argument.
    pub arg2: u64,
}

impl HostCallFrame {
    /// Constructs a raw [`HostCallFrame`] for `opcode` and optional narrowing `cap_mask`.
    #[must_use]
    pub const fn new(opcode: HostOpCode, cap_mask: u32, arg0: u64, arg1: u64, arg2: u64) -> Self {
        Self {
            opcode: opcode as u32,
            cap_mask,
            arg0,
            arg1,
            arg2,
        }
    }

    /// Helper frame for [`HostOpCode::ArenaAlloc`].
    #[must_use]
    pub const fn arena_alloc(cap_mask: u32, size: u64, kind: AllocKind) -> Self {
        let kind_code = match kind {
            AllocKind::Normal => 0,
            AllocKind::Secret => 1,
        };
        Self::new(HostOpCode::ArenaAlloc, cap_mask, size, kind_code, 0)
    }

    /// Helper frame for [`HostOpCode::ArenaFree`].
    #[must_use]
    pub const fn arena_free(cap_mask: u32, handle: ArenaHandle) -> Self {
        Self::new(
            HostOpCode::ArenaFree,
            cap_mask,
            pack_arena_handle_id(handle.slot, handle.generation),
            handle.len as u64,
            0,
        )
    }

    /// Helper frame for [`HostOpCode::ArenaWriteI64`].
    #[must_use]
    pub const fn arena_write_i64(
        cap_mask: u32,
        handle: ArenaHandle,
        offset: u32,
        val: i64,
    ) -> Self {
        Self::new(
            HostOpCode::ArenaWriteI64,
            cap_mask,
            pack_arena_handle_id(handle.slot, handle.generation),
            pack_len_offset(handle.len, offset),
            u64::from_le_bytes(val.to_le_bytes()),
        )
    }

    /// Helper frame for [`HostOpCode::ArenaReadI64`].
    #[must_use]
    pub const fn arena_read_i64(cap_mask: u32, handle: ArenaHandle, offset: u32) -> Self {
        Self::new(
            HostOpCode::ArenaReadI64,
            cap_mask,
            pack_arena_handle_id(handle.slot, handle.generation),
            pack_len_offset(handle.len, offset),
            0,
        )
    }

    /// Helper frame for [`HostOpCode::ClockMonoNs`].
    #[must_use]
    pub const fn clock_mono_ns(cap_mask: u32) -> Self {
        Self::new(HostOpCode::ClockMonoNs, cap_mask, 0, 0, 0)
    }

    /// Helper frame for [`HostOpCode::ClockWallNs`].
    #[must_use]
    pub const fn clock_wall_ns(cap_mask: u32) -> Self {
        Self::new(HostOpCode::ClockWallNs, cap_mask, 0, 0, 0)
    }

    /// Helper frame for [`HostOpCode::FsWriteAtomic`].
    #[must_use]
    pub const fn fs_write_atomic(cap_mask: u32, path_len: u64) -> Self {
        Self::new(HostOpCode::FsWriteAtomic, cap_mask, path_len, 0, 0)
    }

    /// Helper frame for [`HostOpCode::FsRead`].
    #[must_use]
    pub const fn fs_read(cap_mask: u32) -> Self {
        Self::new(HostOpCode::FsRead, cap_mask, 0, 0, 0)
    }

    /// Helper frame for [`HostOpCode::TcpLoopbackEcho`].
    #[must_use]
    pub const fn tcp_loopback_echo(cap_mask: u32, port: u16) -> Self {
        Self::new(HostOpCode::TcpLoopbackEcho, cap_mask, port as u64, 0, 0)
    }

    /// Helper frame for [`HostOpCode::SchedStep`].
    #[must_use]
    pub const fn sched_step(cap_mask: u32) -> Self {
        Self::new(HostOpCode::SchedStep, cap_mask, 0, 0, 0)
    }
}

/// Fixed-layout C-ABI result frame returned by [`NativeHostRuntime::call_with_handle`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostCallResult {
    /// Deterministic [`HostStatus`] code (`0` for success, negative for error).
    pub status: i32,
    /// Explicit zeroed alignment padding.
    pub _pad: u32,
    /// Primary 64-bit return value (or `0` on error).
    pub value: i64,
    /// Output byte length (or `0` when no output buffer is returned).
    pub bytes_len: u32,
    /// Explicit zeroed trailing alignment padding.
    pub _pad2: u32,
}

impl HostCallResult {
    /// Constructs a successful [`HostCallResult`] with zeroed padding fields.
    #[must_use]
    pub const fn ok(value: i64, bytes_len: u32) -> Self {
        Self {
            status: HostStatus::Ok.code(),
            _pad: 0,
            value,
            bytes_len,
            _pad2: 0,
        }
    }

    /// Constructs an error [`HostCallResult`] with zeroed value, length, and padding fields.
    #[must_use]
    pub const fn err(status: HostStatus) -> Self {
        Self {
            status: status.code(),
            _pad: 0,
            value: 0,
            bytes_len: 0,
            _pad2: 0,
        }
    }

    /// Returns `true` when `status == HostStatus::Ok as i32`.
    #[must_use]
    pub const fn is_ok(self) -> bool {
        self.status == HostStatus::Ok.code()
    }

    /// Decodes an [`ArenaHandle`] returned by [`HostOpCode::ArenaAlloc`].
    #[must_use]
    pub const fn as_arena_handle(self) -> Option<ArenaHandle> {
        if !self.is_ok() {
            return None;
        }
        let packed = u64::from_le_bytes(self.value.to_le_bytes());
        Some(unpack_arena_handle(packed, self.bytes_len))
    }
}

// Compile-time ABI layout locks (exact byte sizes and field offsets).
const _: () = assert!(core::mem::size_of::<HostOpCode>() == 4);
const _: () = assert!(core::mem::size_of::<HostStatus>() == 4);
const _: () = assert!(core::mem::size_of::<CapHandle>() == 8);
const _: () = assert!(core::mem::size_of::<HostCallFrame>() == 32);
const _: () = assert!(core::mem::size_of::<HostCallResult>() == 24);
const _: () = assert!(core::mem::offset_of!(CapHandle, slot_idx) == 0);
const _: () = assert!(core::mem::offset_of!(CapHandle, generation) == 4);
const _: () = assert!(core::mem::offset_of!(HostCallFrame, opcode) == 0);
const _: () = assert!(core::mem::offset_of!(HostCallFrame, cap_mask) == 4);
const _: () = assert!(core::mem::offset_of!(HostCallFrame, arg0) == 8);
const _: () = assert!(core::mem::offset_of!(HostCallFrame, arg1) == 16);
const _: () = assert!(core::mem::offset_of!(HostCallFrame, arg2) == 24);
const _: () = assert!(core::mem::offset_of!(HostCallResult, status) == 0);
const _: () = assert!(core::mem::offset_of!(HostCallResult, _pad) == 4);
const _: () = assert!(core::mem::offset_of!(HostCallResult, value) == 8);
const _: () = assert!(core::mem::offset_of!(HostCallResult, bytes_len) == 16);
const _: () = assert!(core::mem::offset_of!(HostCallResult, _pad2) == 20);

/// Verifies the `GFABI1` `ZERO-PAD-INVARIANT` (`_pad == 0 && _pad2 == 0`) on a [`HostCallResult`].
#[must_use]
pub const fn verify_zero_pad_result(res: &HostCallResult) -> bool {
    res._pad == 0 && res._pad2 == 0
}

/// Packs `(slot, generation)` into a 64-bit ABI handle identifier.
#[must_use]
pub const fn pack_arena_handle_id(slot: u32, generation: u32) -> u64 {
    ((generation as u64) << 32) | (slot as u64)
}

/// Unpacks a 64-bit ABI handle identifier and 32-bit byte length into an [`ArenaHandle`].
#[must_use]
pub const fn unpack_arena_handle(handle_id: u64, len: u32) -> ArenaHandle {
    let slot = (handle_id & 0xFFFF_FFFF) as u32;
    let generation = (handle_id >> 32) as u32;
    ArenaHandle {
        slot,
        generation,
        len,
    }
}

/// Packs `(len, offset)` into a single 64-bit frame argument (`(len << 32) | offset`).
#[must_use]
pub const fn pack_len_offset(len: u32, offset: u32) -> u64 {
    ((len as u64) << 32) | (offset as u64)
}

/// Unpacks a 64-bit `(len << 32) | offset` frame argument into `(len, offset)`.
#[must_use]
pub const fn unpack_len_offset(packed: u64) -> (u32, u32) {
    let offset = (packed & 0xFFFF_FFFF) as u32;
    let len = (packed >> 32) as u32;
    (len, offset)
}

/// Maximum byte length permitted for NUL-terminated C-string ABI buffers (64 KiB).
pub const MAX_C_STR_BYTES: usize = 64 * 1024;

/// Maximum byte length permitted for bounded host ABI byte buffers (16 MiB).
pub const MAX_ABI_BUFFER_BYTES: usize = 16 * 1024 * 1024;

/// Executes `f` inside a `std::panic::catch_unwind` panic firewall, converting any host panic
/// into a fail-closed static error message rather than unwinding across an ABI boundary.
///
/// # Errors
///
/// Returns `Err("host panic caught by ABI panic firewall")` if `f` panics.
pub fn run_panic_firewall<T, F: FnOnce() -> T>(f: F) -> Result<T, &'static str> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| "host panic caught by ABI panic firewall")
}

/// Validates a bounded, NUL-terminated UTF-8 C-string byte slice without `unsafe`.
///
/// Requires `1 <= max_len <= MAX_C_STR_BYTES`, `buf.len() <= max_len`, a single trailing
/// NUL terminator (`0x00`), zero embedded interior NUL bytes, and valid UTF-8 content.
///
/// # Errors
///
/// Returns:
/// - [`HostStatus::InvalidArg`] if `max_len` is zero or exceeds [`MAX_C_STR_BYTES`], if `buf`
///   lacks a trailing NUL terminator, contains an interior NUL byte, or is not valid UTF-8;
/// - [`HostStatus::PayloadTooLarge`] if `buf.len() > max_len`.
pub fn validate_c_str_bytes(buf: &[u8], max_len: usize) -> Result<&str, HostStatus> {
    if max_len == 0 || max_len > MAX_C_STR_BYTES {
        return Err(HostStatus::InvalidArg);
    }
    if buf.len() > max_len {
        return Err(HostStatus::PayloadTooLarge);
    }
    let Some((&0, body)) = buf.split_last() else {
        return Err(HostStatus::InvalidArg);
    };
    if body.contains(&0) {
        return Err(HostStatus::InvalidArg);
    }
    core::str::from_utf8(body).map_err(|_| HostStatus::InvalidArg)
}

/// Validates that an ABI byte buffer satisfies `buf.len() <= max_len <= MAX_ABI_BUFFER_BYTES`.
///
/// # Errors
///
/// Returns:
/// - [`HostStatus::InvalidArg`] if `max_len > MAX_ABI_BUFFER_BYTES`;
/// - [`HostStatus::PayloadTooLarge`] if `buf.len() > max_len`.
pub fn validate_bounded_buffer(buf: &[u8], max_len: usize) -> Result<&[u8], HostStatus> {
    if max_len > MAX_ABI_BUFFER_BYTES {
        return Err(HostStatus::InvalidArg);
    }
    if buf.len() > max_len {
        return Err(HostStatus::PayloadTooLarge);
    }
    Ok(buf)
}

/// Validates a non-empty, NUL-free, length-bounded UTF-8 path slice for host filesystem ops.
///
/// # Errors
///
/// Returns:
/// - [`HostStatus::InvalidArg`] if `max_len` is zero or exceeds [`MAX_C_STR_BYTES`], or if
///   `path_bytes` is empty, contains a NUL byte, or is not valid UTF-8;
/// - [`HostStatus::PayloadTooLarge`] if `path_bytes.len() > max_len`.
pub fn validate_utf8_path_bytes(path_bytes: &[u8], max_len: usize) -> Result<&str, HostStatus> {
    if max_len == 0 || max_len > MAX_C_STR_BYTES || path_bytes.is_empty() {
        return Err(HostStatus::InvalidArg);
    }
    if path_bytes.len() > max_len {
        return Err(HostStatus::PayloadTooLarge);
    }
    if path_bytes.contains(&0) {
        return Err(HostStatus::InvalidArg);
    }
    core::str::from_utf8(path_bytes).map_err(|_| HostStatus::InvalidArg)
}

/// Trait implemented by zero-unsafe native host ABI dispatchers enforcing unforgeable
/// host-issued capability handles and panic containment across the ABI boundary.
pub trait NativeHostAbi {
    /// Issues a host-managed unforgeable [`CapHandle`] whose effective rights are strictly
    /// intersected with the host's active least-privilege capability mask.
    ///
    /// # Errors
    ///
    /// Returns [`HostStatus::RuntimePoisoned`] if the runtime is poisoned after a caught panic,
    /// [`HostStatus::CapabilityDenied`] if the attenuated mask is empty,
    /// [`HostStatus::CapabilityTableFull`] if the capability table has no free slots, or
    /// [`HostStatus::InternalPanic`] if an internal panic is caught.
    fn issue_capability(&mut self, requested_mask: u32) -> Result<CapHandle, HostStatus>;

    /// Derives a monotonically attenuated child [`CapHandle`] from `parent` by intersecting
    /// `parent`'s rights with `sub_mask` and the host's active capability mask.
    ///
    /// # Errors
    ///
    /// Returns [`HostStatus::RuntimePoisoned`] if the runtime is poisoned,
    /// [`HostStatus::CapabilityDenied`] if `parent` is invalid/revoked or the resulting mask is
    /// empty, [`HostStatus::CapabilityTableFull`] if the capability table is full, or
    /// [`HostStatus::InternalPanic`] if an internal panic is caught.
    fn attenuate_capability(
        &mut self,
        parent: CapHandle,
        sub_mask: u32,
    ) -> Result<CapHandle, HostStatus>;

    /// Revokes a previously issued [`CapHandle`], permanently invalidating it.
    ///
    /// # Errors
    ///
    /// Returns [`HostStatus::RuntimePoisoned`] if the runtime is poisoned,
    /// [`HostStatus::CapabilityDenied`] if `handle` is invalid or already revoked, or
    /// [`HostStatus::InternalPanic`] if an internal panic is caught.
    fn revoke_capability(&mut self, handle: CapHandle) -> Result<(), HostStatus>;

    /// Dispatches a fixed-layout [`HostCallFrame`] and auxiliary byte payload authorized
    /// exclusively by a host-issued [`CapHandle`] behind a panic firewall.
    fn call_with_handle(
        &mut self,
        handle: CapHandle,
        frame: HostCallFrame,
        payload: &[u8],
    ) -> (HostCallResult, Vec<u8>);

    /// Legacy handle-less dispatch entry point retained for source compatibility.
    ///
    /// Always fails closed with [`HostStatus::CapabilityDenied`] (or
    /// [`HostStatus::RuntimePoisoned`] if poisoned) because caller-supplied `frame.cap_mask`
    /// bitmasks are never trusted without a host-issued [`CapHandle`].
    fn call(&mut self, frame: HostCallFrame, payload: &[u8]) -> (HostCallResult, Vec<u8>);
}

/// Internal entry in [`NativeHostRuntime`]'s private capability table (`cspace`).
#[derive(Debug, Clone, Copy)]
struct CapSlot {
    generation: u32,
    granted_mask: u32,
    active: bool,
}

/// Capability-gated native host runtime bridging [`GenerationalArena`], [`OsIoHost`],
/// and [`StructuredScheduler`] through [`HostCallFrame`] / [`HostCallResult`] behind an
/// unforgeable capability table and `catch_unwind` panic firewall.
pub struct NativeHostRuntime {
    arena: GenerationalArena,
    os_host: OsIoHost,
    scheduler: StructuredScheduler,
    capabilities: OsCapabilities,
    arena_enabled: bool,
    sched_enabled: bool,
    cap_table: Vec<CapSlot>,
    secret_handles: BTreeSet<u64>,
    poisoned: bool,
}

impl fmt::Debug for NativeHostRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let active_caps = self.cap_table.iter().filter(|slot| slot.active).count();
        f.debug_struct("NativeHostRuntime")
            .field("arena_stats", &self.arena.stats())
            .field("os_capabilities", &self.capabilities)
            .field("sandbox_root", &self.os_host.sandbox_root())
            .field("active_tasks", &self.scheduler.active_task_count())
            .field("arena_enabled", &self.arena_enabled)
            .field("sched_enabled", &self.sched_enabled)
            .field("active_capabilities", &active_caps)
            .field("poisoned", &self.poisoned)
            .finish()
    }
}

impl NativeHostRuntime {
    /// Creates a new [`NativeHostRuntime`] from explicit runtime components and active
    /// [`OsCapabilities`].
    #[must_use]
    pub const fn new(
        arena: GenerationalArena,
        os_host: OsIoHost,
        scheduler: StructuredScheduler,
        capabilities: OsCapabilities,
    ) -> Self {
        Self {
            arena,
            os_host,
            scheduler,
            capabilities,
            arena_enabled: true,
            sched_enabled: true,
            cap_table: Vec::new(),
            secret_handles: BTreeSet::new(),
            poisoned: false,
        }
    }

    /// Convenience constructor building a [`NativeHostRuntime`] with a fresh arena,
    /// sandboxed [`OsIoHost`] synced to `capabilities`, and [`StructuredScheduler`].
    #[must_use]
    pub fn with_sandbox(
        max_arena_bytes: usize,
        sandbox_root: impl Into<PathBuf>,
        sched_config: SchedulerConfig,
        capabilities: OsCapabilities,
    ) -> Self {
        let arena = GenerationalArena::new(max_arena_bytes);
        let os_host = OsIoHost::new(sandbox_root).with_capabilities(capabilities);
        let scheduler = StructuredScheduler::new(sched_config);
        Self::new(arena, os_host, scheduler, capabilities)
    }

    /// Enables or disables arena opcodes at the host level (fail-closed when `false`).
    #[must_use]
    pub const fn with_arena_enabled(mut self, enabled: bool) -> Self {
        self.arena_enabled = enabled;
        self
    }

    /// Enables or disables scheduler opcodes at the host level (fail-closed when `false`).
    #[must_use]
    pub const fn with_sched_enabled(mut self, enabled: bool) -> Self {
        self.sched_enabled = enabled;
        self
    }

    /// Returns the active [`OsCapabilities`] enforced by this host runtime.
    #[must_use]
    pub const fn capabilities(&self) -> OsCapabilities {
        self.capabilities
    }

    /// Returns `true` if a panic was caught at the ABI boundary and this runtime is permanently
    /// locked out (`HostStatus::RuntimePoisoned`).
    #[must_use]
    pub const fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    /// Returns the full active ABI capability mask (OS capabilities intersected with host flags).
    ///
    /// Type-pins `OsCapabilities::to_bits()` to `u8` so any future widening beyond 32 bits
    /// fails to compile rather than silently truncating capability bits.
    #[must_use]
    pub const fn effective_cap_mask(&self) -> u32 {
        let os_bits: u8 = self.capabilities.to_bits();
        let mut mask = os_bits as u32;
        if self.arena_enabled {
            mask |= ABI_CAP_ARENA;
        }
        if self.sched_enabled {
            mask |= ABI_CAP_SCHED;
        }
        mask
    }

    /// Checked variant of [`Self::effective_cap_mask`] returning `None` if the runtime is poisoned
    /// or OS capability bits cannot widen losslessly into `u32`.
    #[must_use]
    pub fn checked_effective_cap_mask(&self) -> Option<u32> {
        if self.poisoned {
            return None;
        }
        let mut mask = u32::from(self.capabilities.to_bits());
        if self.arena_enabled {
            mask |= ABI_CAP_ARENA;
        }
        if self.sched_enabled {
            mask |= ABI_CAP_SCHED;
        }
        Some(mask)
    }

    /// Returns the currently effective capability bitmask for a host-issued [`CapHandle`],
    /// intersected with [`Self::effective_cap_mask`], or `None` if the handle is invalid,
    /// revoked, or the runtime is poisoned.
    #[must_use]
    pub fn capability_mask(&self, handle: CapHandle) -> Option<u32> {
        if self.poisoned || handle.generation == 0 {
            return None;
        }
        let idx = usize::try_from(handle.slot_idx).ok()?;
        let slot = self.cap_table.get(idx)?;
        if !slot.active || slot.generation != handle.generation {
            return None;
        }
        Some(slot.granted_mask & self.effective_cap_mask())
    }

    /// Issues a host-managed unforgeable [`CapHandle`] whose granted rights are strictly
    /// intersected with [`Self::effective_cap_mask`] (least-privilege enforcement).
    ///
    /// Wrapped in a `catch_unwind` panic firewall so panics never unwind across the boundary.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`HostStatus::RuntimePoisoned`] if the runtime was poisoned by a prior panic;
    /// - [`HostStatus::CapabilityDenied`] if `requested_mask & effective_cap_mask() == 0`;
    /// - [`HostStatus::CapabilityTableFull`] if all capability slots are occupied or retired;
    /// - [`HostStatus::InternalPanic`] if an unexpected internal panic is caught.
    pub fn issue_capability(&mut self, requested_mask: u32) -> Result<CapHandle, HostStatus> {
        if self.poisoned {
            return Err(HostStatus::RuntimePoisoned);
        }
        match run_panic_firewall(|| self.issue_capability_inner(requested_mask)) {
            Ok(result) => result,
            Err(_) => {
                self.poisoned = true;
                Err(HostStatus::InternalPanic)
            }
        }
    }

    /// Derives a monotonically attenuated child [`CapHandle`] from `parent`, intersecting
    /// `parent`'s rights with `sub_mask` and [`Self::effective_cap_mask`].
    ///
    /// Wrapped in a `catch_unwind` panic firewall so panics never unwind across the boundary.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`HostStatus::RuntimePoisoned`] if the runtime is poisoned;
    /// - [`HostStatus::CapabilityDenied`] if `parent` is invalid/revoked or the intersection
    ///   with `sub_mask` is empty;
    /// - [`HostStatus::CapabilityTableFull`] if the capability table has no available slots;
    /// - [`HostStatus::InternalPanic`] if an unexpected internal panic is caught.
    pub fn attenuate_capability(
        &mut self,
        parent: CapHandle,
        sub_mask: u32,
    ) -> Result<CapHandle, HostStatus> {
        if self.poisoned {
            return Err(HostStatus::RuntimePoisoned);
        }
        match run_panic_firewall(|| {
            let Some(parent_mask) = self.capability_mask(parent) else {
                return Err(HostStatus::CapabilityDenied);
            };
            let attenuated = parent_mask & sub_mask;
            if attenuated == 0 {
                return Err(HostStatus::CapabilityDenied);
            }
            self.issue_capability_inner(attenuated)
        }) {
            Ok(result) => result,
            Err(_) => {
                self.poisoned = true;
                Err(HostStatus::InternalPanic)
            }
        }
    }

    /// Revokes a host-issued [`CapHandle`], permanently invalidating future boundary calls
    /// presenting that handle.
    ///
    /// Wrapped in a `catch_unwind` panic firewall so panics never unwind across the boundary.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`HostStatus::RuntimePoisoned`] if the runtime is poisoned;
    /// - [`HostStatus::CapabilityDenied`] if `handle` is invalid or already revoked;
    /// - [`HostStatus::InternalPanic`] if an unexpected internal panic is caught.
    pub fn revoke_capability(&mut self, handle: CapHandle) -> Result<(), HostStatus> {
        if self.poisoned {
            return Err(HostStatus::RuntimePoisoned);
        }
        match run_panic_firewall(|| self.revoke_capability_inner(handle)) {
            Ok(result) => result,
            Err(_) => {
                self.poisoned = true;
                Err(HostStatus::InternalPanic)
            }
        }
    }

    /// Returns a shared reference to the underlying [`GenerationalArena`].
    #[must_use]
    pub const fn arena(&self) -> &GenerationalArena {
        &self.arena
    }

    /// Returns a mutable reference to the underlying [`GenerationalArena`].
    pub const fn arena_mut(&mut self) -> &mut GenerationalArena {
        &mut self.arena
    }

    /// Returns a read-only reference to the underlying [`OsIoHost`].
    ///
    /// Mutable direct access (`os_host_mut`) is intentionally prohibited to prevent bypassing
    /// host capability enforcement and audit logging.
    #[must_use]
    pub const fn os_host(&self) -> &OsIoHost {
        &self.os_host
    }

    /// Returns a shared reference to the underlying [`StructuredScheduler`].
    #[must_use]
    pub const fn scheduler(&self) -> &StructuredScheduler {
        &self.scheduler
    }

    /// Returns a mutable reference to the underlying [`StructuredScheduler`].
    pub const fn scheduler_mut(&mut self) -> &mut StructuredScheduler {
        &mut self.scheduler
    }

    /// Dispatches a [`HostCallFrame`] and payload authorized exclusively by a host-issued
    /// [`CapHandle`] inside a `catch_unwind` panic firewall.
    ///
    /// Caller-supplied `frame.cap_mask` values can only narrow (never expand) the rights
    /// recorded for `handle` in the host's private capability table. Any internal panic is
    /// caught, sets [`Self::is_poisoned`], and returns [`HostStatus::InternalPanic`].
    pub fn call_with_handle(
        &mut self,
        handle: CapHandle,
        frame: HostCallFrame,
        payload: &[u8],
    ) -> (HostCallResult, Vec<u8>) {
        if self.poisoned {
            return (HostCallResult::err(HostStatus::RuntimePoisoned), Vec::new());
        }
        match run_panic_firewall(|| self.dispatch_with_handle(handle, frame, payload)) {
            Ok(result) => result,
            Err(_) => {
                self.poisoned = true;
                (HostCallResult::err(HostStatus::InternalPanic), Vec::new())
            }
        }
    }

    /// Legacy handle-less dispatch entry point retained strictly for source compatibility.
    ///
    /// Always fails closed with [`HostStatus::CapabilityDenied`] (or
    /// [`HostStatus::RuntimePoisoned`] if poisoned) behind a `catch_unwind` panic firewall,
    /// because caller-supplied `frame.cap_mask` bitmasks are never trusted without a
    /// host-issued [`CapHandle`]. Use [`Self::call_with_handle`] with a handle minted via
    /// [`Self::issue_capability`].
    pub fn call(&mut self, frame: HostCallFrame, payload: &[u8]) -> (HostCallResult, Vec<u8>) {
        if self.poisoned {
            return (HostCallResult::err(HostStatus::RuntimePoisoned), Vec::new());
        }
        match run_panic_firewall(|| {
            let _ = (frame, payload);
            (
                HostCallResult::err(HostStatus::CapabilityDenied),
                Vec::new(),
            )
        }) {
            Ok(result) => result,
            Err(_) => {
                self.poisoned = true;
                (HostCallResult::err(HostStatus::InternalPanic), Vec::new())
            }
        }
    }

    fn issue_capability_inner(&mut self, requested_mask: u32) -> Result<CapHandle, HostStatus> {
        let granted_mask = requested_mask & self.effective_cap_mask();
        if granted_mask == 0 {
            return Err(HostStatus::CapabilityDenied);
        }
        for (idx, slot) in self.cap_table.iter_mut().enumerate() {
            if !slot.active && slot.generation < u32::MAX {
                slot.generation = slot.generation.saturating_add(1);
                slot.granted_mask = granted_mask;
                slot.active = true;
                let slot_idx = u32::try_from(idx).map_err(|_| HostStatus::CapabilityTableFull)?;
                return Ok(CapHandle {
                    slot_idx,
                    generation: slot.generation,
                });
            }
        }
        if self.cap_table.len() >= MAX_CAP_SLOTS {
            return Err(HostStatus::CapabilityTableFull);
        }
        let slot_idx =
            u32::try_from(self.cap_table.len()).map_err(|_| HostStatus::CapabilityTableFull)?;
        self.cap_table.push(CapSlot {
            generation: 1,
            granted_mask,
            active: true,
        });
        Ok(CapHandle {
            slot_idx,
            generation: 1,
        })
    }

    fn revoke_capability_inner(&mut self, handle: CapHandle) -> Result<(), HostStatus> {
        if handle.generation == 0 {
            return Err(HostStatus::CapabilityDenied);
        }
        let idx = usize::try_from(handle.slot_idx).map_err(|_| HostStatus::CapabilityDenied)?;
        let Some(slot) = self.cap_table.get_mut(idx) else {
            return Err(HostStatus::CapabilityDenied);
        };
        if !slot.active || slot.generation != handle.generation {
            return Err(HostStatus::CapabilityDenied);
        }
        slot.active = false;
        slot.granted_mask = 0;
        Ok(())
    }

    /// Authorizes `op` strictly against the host-issued `handle` intersected with the host's
    /// active capabilities. Any non-zero `frame_cap_mask` can only narrow (never elevate) rights.
    fn authorize_handle(&self, handle: CapHandle, op: HostOpCode, frame_cap_mask: u32) -> bool {
        let Some(host_granted) = self.capability_mask(handle) else {
            return false;
        };
        let effective = if frame_cap_mask == 0 {
            host_granted
        } else {
            host_granted & frame_cap_mask
        };
        (effective & op.required_cap_bit()) != 0
    }

    fn dispatch_with_handle(
        &mut self,
        handle: CapHandle,
        frame: HostCallFrame,
        payload: &[u8],
    ) -> (HostCallResult, Vec<u8>) {
        let Ok(op) = HostOpCode::try_from(frame.opcode) else {
            return (HostCallResult::err(HostStatus::UnknownOpcode), Vec::new());
        };

        if !self.authorize_handle(handle, op, frame.cap_mask) {
            return (
                HostCallResult::err(HostStatus::CapabilityDenied),
                Vec::new(),
            );
        }

        match op {
            HostOpCode::ArenaAlloc => (self.handle_arena_alloc(frame), Vec::new()),
            HostOpCode::ArenaFree => (self.handle_arena_free(frame), Vec::new()),
            HostOpCode::ArenaWriteI64 => (self.handle_arena_write_i64(frame), Vec::new()),
            HostOpCode::ArenaReadI64 => (self.handle_arena_read_i64(frame), Vec::new()),
            HostOpCode::ClockMonoNs => (self.handle_clock_mono(), Vec::new()),
            HostOpCode::ClockWallNs => (self.handle_clock_wall(), Vec::new()),
            HostOpCode::FsWriteAtomic => (self.handle_fs_write_atomic(frame, payload), Vec::new()),
            HostOpCode::FsRead => self.handle_fs_read(frame, payload),
            HostOpCode::TcpLoopbackEcho => self.handle_tcp_loopback_echo(frame, payload),
            HostOpCode::SchedStep => (self.handle_sched_step(), Vec::new()),
        }
    }

    fn handle_arena_alloc(&mut self, frame: HostCallFrame) -> HostCallResult {
        let Ok(size) = usize::try_from(frame.arg0) else {
            return HostCallResult::err(HostStatus::ArenaQuotaExceeded);
        };
        let kind = match frame.arg1 {
            0 => AllocKind::Normal,
            1 => AllocKind::Secret,
            _ => return HostCallResult::err(HostStatus::InvalidArg),
        };
        match self.arena.alloc(size, kind) {
            Ok(handle) => {
                let packed = pack_arena_handle_id(handle.slot, handle.generation);
                if matches!(kind, AllocKind::Secret) {
                    self.secret_handles.insert(packed);
                }
                HostCallResult::ok(i64::from_le_bytes(packed.to_le_bytes()), handle.len)
            }
            Err(err) => HostCallResult::err(HostStatus::from(err)),
        }
    }

    fn handle_arena_free(&mut self, frame: HostCallFrame) -> HostCallResult {
        let Ok(len) = u32::try_from(frame.arg1) else {
            return HostCallResult::err(HostStatus::ArenaInvalidHandle);
        };
        let handle = unpack_arena_handle(frame.arg0, len);
        match self.arena.dealloc(handle) {
            Ok(()) => {
                self.secret_handles.remove(&frame.arg0);
                HostCallResult::ok(0, 0)
            }
            Err(err) => HostCallResult::err(HostStatus::from(err)),
        }
    }

    fn handle_arena_write_i64(&mut self, frame: HostCallFrame) -> HostCallResult {
        let (len, offset) = unpack_len_offset(frame.arg1);
        let handle = unpack_arena_handle(frame.arg0, len);
        let val = i64::from_le_bytes(frame.arg2.to_le_bytes());
        match self.arena.write_i64(handle, offset as usize, val) {
            Ok(()) => HostCallResult::ok(0, 0),
            Err(err) => HostCallResult::err(HostStatus::from(err)),
        }
    }

    fn handle_arena_read_i64(&self, frame: HostCallFrame) -> HostCallResult {
        let (len, offset) = unpack_len_offset(frame.arg1);
        let handle = unpack_arena_handle(frame.arg0, len);
        if self.secret_handles.contains(&frame.arg0) || self.arena.is_secret(handle) {
            return HostCallResult::err(HostStatus::SecretBoundaryViolation);
        }
        match self.arena.read_i64(handle, offset as usize) {
            Ok(val) => HostCallResult::ok(val, 0),
            Err(err) => HostCallResult::err(HostStatus::from(err)),
        }
    }

    fn handle_clock_mono(&mut self) -> HostCallResult {
        match self.os_host.clock_monotonic_elapsed() {
            Ok(dur) => {
                let ns = i64::try_from(dur.as_nanos()).unwrap_or(i64::MAX);
                HostCallResult::ok(ns, 0)
            }
            Err(ref err) => HostCallResult::err(HostStatus::from(err)),
        }
    }

    fn handle_clock_wall(&mut self) -> HostCallResult {
        match self.os_host.clock_wall_unix_nanos() {
            Ok(ns_u128) => {
                let ns = i64::try_from(ns_u128).unwrap_or(i64::MAX);
                HostCallResult::ok(ns, 0)
            }
            Err(ref err) => HostCallResult::err(HostStatus::from(err)),
        }
    }

    fn handle_fs_write_atomic(&mut self, frame: HostCallFrame, payload: &[u8]) -> HostCallResult {
        if let Err(status) = validate_bounded_buffer(payload, MAX_ABI_BUFFER_BYTES) {
            return HostCallResult::err(status);
        }
        let Ok(path_len) = usize::try_from(frame.arg0) else {
            return HostCallResult::err(HostStatus::InvalidArg);
        };
        if path_len == 0 {
            return HostCallResult::err(HostStatus::InvalidArg);
        }
        let Some((path_bytes, data)) = payload.split_at_checked(path_len) else {
            return HostCallResult::err(HostStatus::InvalidArg);
        };
        let rel_path = match validate_utf8_path_bytes(path_bytes, MAX_C_STR_BYTES) {
            Ok(path) => path,
            Err(status) => return HostCallResult::err(status),
        };
        match self.os_host.fs_write_file_atomic(rel_path, data) {
            Ok(written) => {
                let written_i64 = i64::try_from(written).unwrap_or(i64::MAX);
                HostCallResult::ok(written_i64, 0)
            }
            Err(ref err) => HostCallResult::err(HostStatus::from(err)),
        }
    }

    fn handle_fs_read(
        &mut self,
        frame: HostCallFrame,
        payload: &[u8],
    ) -> (HostCallResult, Vec<u8>) {
        let path_bytes = if frame.arg0 == 0 {
            payload
        } else {
            let Ok(path_len) = usize::try_from(frame.arg0) else {
                return (HostCallResult::err(HostStatus::InvalidArg), Vec::new());
            };
            let Some(slice) = payload.get(..path_len) else {
                return (HostCallResult::err(HostStatus::InvalidArg), Vec::new());
            };
            slice
        };
        let rel_path = match validate_utf8_path_bytes(path_bytes, MAX_C_STR_BYTES) {
            Ok(path) => path,
            Err(status) => return (HostCallResult::err(status), Vec::new()),
        };
        match self.os_host.fs_read_file(rel_path) {
            Ok(bytes) => {
                if let Err(status) = validate_bounded_buffer(&bytes, MAX_ABI_BUFFER_BYTES) {
                    return (HostCallResult::err(status), Vec::new());
                }
                let Ok(len_u32) = u32::try_from(bytes.len()) else {
                    return (HostCallResult::err(HostStatus::PayloadTooLarge), Vec::new());
                };
                let len_i64 = i64::from(len_u32);
                (HostCallResult::ok(len_i64, len_u32), bytes)
            }
            Err(ref err) => (HostCallResult::err(HostStatus::from(err)), Vec::new()),
        }
    }

    fn handle_tcp_loopback_echo(
        &mut self,
        frame: HostCallFrame,
        payload: &[u8],
    ) -> (HostCallResult, Vec<u8>) {
        if let Err(status) = validate_bounded_buffer(payload, MAX_ABI_BUFFER_BYTES) {
            return (HostCallResult::err(status), Vec::new());
        }
        let Ok(port) = u16::try_from(frame.arg0) else {
            return (HostCallResult::err(HostStatus::InvalidArg), Vec::new());
        };
        let ip = if frame.arg1 == 0 {
            Ipv4Addr::LOCALHOST
        } else {
            let Ok(raw_ip) = u32::try_from(frame.arg1) else {
                return (HostCallResult::err(HostStatus::InvalidArg), Vec::new());
            };
            Ipv4Addr::from(raw_ip)
        };
        let addr = SocketAddr::from((ip, port));
        match self.os_host.tcp_exchange(addr, payload) {
            Ok(resp) => {
                if let Err(status) = validate_bounded_buffer(&resp, MAX_ABI_BUFFER_BYTES) {
                    return (HostCallResult::err(status), Vec::new());
                }
                let Ok(len_u32) = u32::try_from(resp.len()) else {
                    return (HostCallResult::err(HostStatus::PayloadTooLarge), Vec::new());
                };
                let len_i64 = i64::from(len_u32);
                (HostCallResult::ok(len_i64, len_u32), resp)
            }
            Err(ref err) => (HostCallResult::err(HostStatus::from(err)), Vec::new()),
        }
    }

    fn handle_sched_step(&mut self) -> HostCallResult {
        match self.scheduler.step() {
            Some(task_id) => {
                let id_i64 = i64::from_le_bytes(task_id.0.to_le_bytes());
                HostCallResult::ok(id_i64, 0)
            }
            None => HostCallResult::ok(0, 0),
        }
    }
}

impl NativeHostAbi for NativeHostRuntime {
    fn issue_capability(&mut self, requested_mask: u32) -> Result<CapHandle, HostStatus> {
        Self::issue_capability(self, requested_mask)
    }

    fn attenuate_capability(
        &mut self,
        parent: CapHandle,
        sub_mask: u32,
    ) -> Result<CapHandle, HostStatus> {
        Self::attenuate_capability(self, parent, sub_mask)
    }

    fn revoke_capability(&mut self, handle: CapHandle) -> Result<(), HostStatus> {
        Self::revoke_capability(self, handle)
    }

    fn call_with_handle(
        &mut self,
        handle: CapHandle,
        frame: HostCallFrame,
        payload: &[u8],
    ) -> (HostCallResult, Vec<u8>) {
        Self::call_with_handle(self, handle, frame, payload)
    }

    fn call(&mut self, frame: HostCallFrame, payload: &[u8]) -> (HostCallResult, Vec<u8>) {
        Self::call(self, frame, payload)
    }
}

#[cfg(test)]
#[path = "c_abi_p1_tests.rs"]
mod tests_p1;
#[cfg(test)]
#[path = "c_abi_p2_tests.rs"]
mod tests_p2;
#[cfg(test)]
#[path = "c_abi_p3_tests.rs"]
mod tests_p3;
#[cfg(test)]
#[path = "c_abi_p4_tests.rs"]
mod tests_p4;
