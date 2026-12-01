#![forbid(unsafe_code)]
//! Zero-unsafe `#[repr(C)]` native host ABI bridge (`NativeHostAbi` / `NativeHostRuntime`).
//!
//! Exposes [`GenerationalArena`], [`OsIoHost`], and [`StructuredScheduler`] to native-compiled
//! Gift targets (Cranelift, Rust-0, and Wasm hosts) through fixed-layout `#[repr(C)]` call and
//! result frames with compile-time layout assertions and fail-closed capability gating on every
//! operation.

use core::fmt;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use crate::arena::{AllocKind, ArenaError, ArenaHandle, GenerationalArena};
use crate::async_sched::{SchedulerConfig, StructuredScheduler};
use crate::os_runtime::{
    CAP_BIT_CLOCK_MONOTONIC, CAP_BIT_CLOCK_WALL, CAP_BIT_FS_READ, CAP_BIT_FS_WRITE,
    CAP_BIT_NET_LOOPBACK, OsCapabilities, OsIoError, OsIoHost,
};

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

/// Fixed-discriminant operation codes accepted by [`NativeHostRuntime::call`].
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
    /// Read a little-endian `i64` from a live [`GenerationalArena`] allocation.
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
    /// Caller or host lacked the required capability bit (fail-closed).
    CapabilityDenied = -2,
    /// One or more frame arguments or payload bytes were malformed.
    InvalidArg = -3,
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
    /// Filesystem path attempted traversal or symlink escape outside `sandbox_root`.
    PathTraversal = -20,
    /// Network operation targeted a non-loopback address.
    NonLoopbackAddress = -21,
    /// File or network payload exceeded configured limits.
    PayloadTooLarge = -22,
    /// Underlying OS I/O error occurred.
    IoError = -23,
}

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

/// Fixed-layout C-ABI call frame passed from native Gift code into the host bridge.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostCallFrame {
    pub opcode: u32,
    pub cap_mask: u32,
    pub arg0: u64,
    pub arg1: u64,
    pub arg2: u64,
}

impl HostCallFrame {
    /// Constructs a raw [`HostCallFrame`] for `opcode` and `cap_mask`.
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

/// Fixed-layout C-ABI result frame returned by [`NativeHostRuntime::call`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostCallResult {
    pub status: i32,
    pub _pad: u32,
    pub value: i64,
    pub bytes_len: u32,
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
const _: () = assert!(core::mem::size_of::<HostCallFrame>() == 32);
const _: () = assert!(core::mem::size_of::<HostCallResult>() == 24);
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

/// Trait implemented by zero-unsafe native host ABI dispatchers.
pub trait NativeHostAbi {
    /// Dispatches a fixed-layout [`HostCallFrame`] and auxiliary byte payload.
    fn call(&mut self, frame: HostCallFrame, payload: &[u8]) -> (HostCallResult, Vec<u8>);
}

/// Capability-gated native host runtime bridging [`GenerationalArena`], [`OsIoHost`],
/// and [`StructuredScheduler`] through [`HostCallFrame`] / [`HostCallResult`].
pub struct NativeHostRuntime {
    arena: GenerationalArena,
    os_host: OsIoHost,
    scheduler: StructuredScheduler,
    capabilities: OsCapabilities,
    arena_enabled: bool,
    sched_enabled: bool,
}

impl fmt::Debug for NativeHostRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeHostRuntime")
            .field("arena_stats", &self.arena.stats())
            .field("os_capabilities", &self.capabilities)
            .field("sandbox_root", &self.os_host.sandbox_root())
            .field("active_tasks", &self.scheduler.active_task_count())
            .field("arena_enabled", &self.arena_enabled)
            .field("sched_enabled", &self.sched_enabled)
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

    /// Returns the full active ABI capability mask (OS capabilities intersected with host flags).
    #[must_use]
    pub const fn effective_cap_mask(&self) -> u32 {
        let mut mask = self.capabilities.to_bits() as u32;
        if self.arena_enabled {
            mask |= ABI_CAP_ARENA;
        }
        if self.sched_enabled {
            mask |= ABI_CAP_SCHED;
        }
        mask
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

    /// Returns a shared reference to the underlying [`OsIoHost`].
    #[must_use]
    pub const fn os_host(&self) -> &OsIoHost {
        &self.os_host
    }

    /// Returns a mutable reference to the underlying [`OsIoHost`].
    pub const fn os_host_mut(&mut self) -> &mut OsIoHost {
        &mut self.os_host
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

    /// Verifies that both the caller's `frame.cap_mask` and this host's active capabilities
    /// authorize `op` (strict fail-closed check).
    const fn authorize(&self, op: HostOpCode, caller_cap_mask: u32) -> bool {
        let required = op.required_cap_bit();
        (caller_cap_mask & required) != 0 && (self.effective_cap_mask() & required) != 0
    }

    /// Dispatches a [`HostCallFrame`] and payload with fail-closed capability enforcement on
    /// every operation.
    pub fn call(&mut self, frame: HostCallFrame, payload: &[u8]) -> (HostCallResult, Vec<u8>) {
        let Ok(op) = HostOpCode::try_from(frame.opcode) else {
            return (HostCallResult::err(HostStatus::UnknownOpcode), Vec::new());
        };

        if !self.authorize(op, frame.cap_mask) {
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
            Ok(()) => HostCallResult::ok(0, 0),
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
        let Ok(path_len) = usize::try_from(frame.arg0) else {
            return HostCallResult::err(HostStatus::InvalidArg);
        };
        if path_len == 0 || path_len > payload.len() {
            return HostCallResult::err(HostStatus::InvalidArg);
        }
        let Ok(rel_path) = core::str::from_utf8(&payload[..path_len]) else {
            return HostCallResult::err(HostStatus::InvalidArg);
        };
        let data = &payload[path_len..];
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
            if path_len > payload.len() {
                return (HostCallResult::err(HostStatus::InvalidArg), Vec::new());
            }
            &payload[..path_len]
        };
        if path_bytes.is_empty() {
            return (HostCallResult::err(HostStatus::InvalidArg), Vec::new());
        }
        let Ok(rel_path) = core::str::from_utf8(path_bytes) else {
            return (HostCallResult::err(HostStatus::InvalidArg), Vec::new());
        };
        match self.os_host.fs_read_file(rel_path) {
            Ok(bytes) => {
                let len_i64 = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
                let len_u32 = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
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
                let len_i64 = i64::try_from(resp.len()).unwrap_or(i64::MAX);
                let len_u32 = u32::try_from(resp.len()).unwrap_or(u32::MAX);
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
    fn call(&mut self, frame: HostCallFrame, payload: &[u8]) -> (HostCallResult, Vec<u8>) {
        Self::call(self, frame, payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::async_sched::{NurseryPolicy, StepResult, TaskOutcome, TaskSpec};
    use std::fs;
    use std::io::{Read, Write};
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    static TEST_SANDBOX_COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TempSandbox {
        dir: PathBuf,
    }

    impl TempSandbox {
        fn new(label: &str) -> Self {
            let seq = TEST_SANDBOX_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "gift_c_abi_{}_{}_{}",
                label,
                std::process::id(),
                seq
            ));
            fs::create_dir_all(&dir).expect("create temp sandbox dir");
            Self { dir }
        }

        fn path(&self) -> &Path {
            &self.dir
        }
    }

    impl Drop for TempSandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn encode_write_payload(rel_path: &str, data: &[u8]) -> (u64, Vec<u8>) {
        let mut buf = Vec::with_capacity(rel_path.len() + data.len());
        buf.extend_from_slice(rel_path.as_bytes());
        buf.extend_from_slice(data);
        (rel_path.len() as u64, buf)
    }

    #[test]
    fn deterministic_c_abi_layout_sizes_and_offsets() {
        assert_eq!(core::mem::size_of::<HostOpCode>(), 4);
        assert_eq!(core::mem::size_of::<HostStatus>(), 4);
        assert_eq!(core::mem::size_of::<HostCallFrame>(), 32);
        assert_eq!(core::mem::size_of::<HostCallResult>(), 24);

        assert_eq!(core::mem::offset_of!(HostCallFrame, opcode), 0);
        assert_eq!(core::mem::offset_of!(HostCallFrame, cap_mask), 4);
        assert_eq!(core::mem::offset_of!(HostCallFrame, arg0), 8);
        assert_eq!(core::mem::offset_of!(HostCallFrame, arg1), 16);
        assert_eq!(core::mem::offset_of!(HostCallFrame, arg2), 24);

        assert_eq!(core::mem::offset_of!(HostCallResult, status), 0);
        assert_eq!(core::mem::offset_of!(HostCallResult, _pad), 4);
        assert_eq!(core::mem::offset_of!(HostCallResult, value), 8);
        assert_eq!(core::mem::offset_of!(HostCallResult, bytes_len), 16);
        assert_eq!(core::mem::offset_of!(HostCallResult, _pad2), 20);

        assert_eq!(HostOpCode::ArenaAlloc as u32, 1);
        assert_eq!(HostOpCode::ArenaFree as u32, 2);
        assert_eq!(HostOpCode::ArenaWriteI64 as u32, 3);
        assert_eq!(HostOpCode::ArenaReadI64 as u32, 4);
        assert_eq!(HostOpCode::ClockMonoNs as u32, 10);
        assert_eq!(HostOpCode::ClockWallNs as u32, 11);
        assert_eq!(HostOpCode::FsWriteAtomic as u32, 20);
        assert_eq!(HostOpCode::FsRead as u32, 21);
        assert_eq!(HostOpCode::TcpLoopbackEcho as u32, 30);
        assert_eq!(HostOpCode::SchedStep as u32, 40);
    }

    #[test]
    fn arena_alloc_write_read_free_and_uaf_via_abi_frames() {
        let sandbox = TempSandbox::new("arena_abi");
        let mut rt = NativeHostRuntime::with_sandbox(
            256,
            sandbox.path(),
            SchedulerConfig::default(),
            OsCapabilities::deny_all(),
        );

        // Allocate 16 bytes (Normal).
        let (alloc_res, out) = rt.call(
            HostCallFrame::arena_alloc(ABI_CAP_ARENA, 16, AllocKind::Normal),
            &[],
        );
        assert!(out.is_empty());
        assert_eq!(alloc_res.status, HostStatus::Ok.code());
        assert_eq!(alloc_res.bytes_len, 16);
        let handle = alloc_res.as_arena_handle().expect("valid arena handle");
        assert_eq!(handle.slot, 0);
        assert_eq!(handle.generation, 1);
        assert_eq!(handle.len, 16);

        // Write negative i64 at offset 8 and read it back.
        let sentinel: i64 = -0x0123_4567_89ab_cdef;
        let (w_res, _) = rt.call(
            HostCallFrame::arena_write_i64(ABI_CAP_ARENA, handle, 8, sentinel),
            &[],
        );
        assert_eq!(w_res.status, HostStatus::Ok.code());

        let (r_res, _) = rt.call(HostCallFrame::arena_read_i64(ABI_CAP_ARENA, handle, 8), &[]);
        assert_eq!(r_res.status, HostStatus::Ok.code());
        assert_eq!(r_res.value, sentinel);

        // Out-of-bounds write is rejected cleanly.
        let (oob_res, _) = rt.call(
            HostCallFrame::arena_write_i64(ABI_CAP_ARENA, handle, 12, 7),
            &[],
        );
        assert_eq!(oob_res.status, HostStatus::ArenaOutOfBounds.code());

        // Free the handle.
        let (free_res, _) = rt.call(HostCallFrame::arena_free(ABI_CAP_ARENA, handle), &[]);
        assert_eq!(free_res.status, HostStatus::Ok.code());

        // Subsequent read, write, and double-free fail with ArenaUseAfterFree.
        let (uaf_read, _) = rt.call(HostCallFrame::arena_read_i64(ABI_CAP_ARENA, handle, 0), &[]);
        assert_eq!(uaf_read.status, HostStatus::ArenaUseAfterFree.code());

        let (uaf_write, _) = rt.call(
            HostCallFrame::arena_write_i64(ABI_CAP_ARENA, handle, 0, 99),
            &[],
        );
        assert_eq!(uaf_write.status, HostStatus::ArenaUseAfterFree.code());

        let (uaf_free, _) = rt.call(HostCallFrame::arena_free(ABI_CAP_ARENA, handle), &[]);
        assert_eq!(uaf_free.status, HostStatus::ArenaUseAfterFree.code());

        // Secret allocation zeroizes on free via ABI.
        let (sec_res, _) = rt.call(
            HostCallFrame::arena_alloc(ABI_CAP_ARENA, 16, AllocKind::Secret),
            &[],
        );
        let sec_handle = sec_res.as_arena_handle().expect("valid secret handle");
        assert_eq!(sec_handle.slot, 0);
        assert_eq!(sec_handle.generation, 2);
        let (sec_free, _) = rt.call(HostCallFrame::arena_free(ABI_CAP_ARENA, sec_handle), &[]);
        assert_eq!(sec_free.status, HostStatus::Ok.code());
        assert_eq!(rt.arena().stats().secret_zeroizations, 1);

        // Zero-size and quota-exceeded errors surface with exact status codes.
        let (zero_res, _) = rt.call(
            HostCallFrame::arena_alloc(ABI_CAP_ARENA, 0, AllocKind::Normal),
            &[],
        );
        assert_eq!(zero_res.status, HostStatus::ArenaZeroSize.code());

        let (quota_res, _) = rt.call(
            HostCallFrame::arena_alloc(ABI_CAP_ARENA, 1024, AllocKind::Normal),
            &[],
        );
        assert_eq!(quota_res.status, HostStatus::ArenaQuotaExceeded.code());
    }

    #[test]
    fn monotonic_and_wall_clock_via_abi() {
        let sandbox = TempSandbox::new("clocks");
        let caps = OsCapabilities::deny_all()
            .with_clock_monotonic(true)
            .with_clock_wall(true);
        let mut rt =
            NativeHostRuntime::with_sandbox(64, sandbox.path(), SchedulerConfig::default(), caps);

        let (m1, _) = rt.call(HostCallFrame::clock_mono_ns(ABI_CAP_CLOCK_MONOTONIC), &[]);
        let (m2, _) = rt.call(HostCallFrame::clock_mono_ns(ABI_CAP_CLOCK_MONOTONIC), &[]);
        assert_eq!(m1.status, HostStatus::Ok.code());
        assert_eq!(m2.status, HostStatus::Ok.code());
        assert!(m1.value >= 0);
        assert!(m2.value >= m1.value);

        let (w1, _) = rt.call(HostCallFrame::clock_wall_ns(ABI_CAP_CLOCK_WALL), &[]);
        assert_eq!(w1.status, HostStatus::Ok.code());
        assert!(w1.value > 0);
    }

    #[test]
    fn sandboxed_file_write_read_and_traversal_denial() {
        let sandbox = TempSandbox::new("fs_sandbox");
        let caps = OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true);
        let mut rt =
            NativeHostRuntime::with_sandbox(64, sandbox.path(), SchedulerConfig::default(), caps);

        let body = b"hello from native gift abi";
        let (path_len, payload) = encode_write_payload("nested/msg.txt", body);
        let (w_res, w_out) = rt.call(
            HostCallFrame::fs_write_atomic(ABI_CAP_FS_WRITE, path_len),
            &payload,
        );
        assert!(w_out.is_empty());
        assert_eq!(w_res.status, HostStatus::Ok.code());
        assert_eq!(w_res.value, body.len() as i64);

        let (r_res, r_out) = rt.call(HostCallFrame::fs_read(ABI_CAP_FS_READ), b"nested/msg.txt");
        assert_eq!(r_res.status, HostStatus::Ok.code());
        assert_eq!(r_res.value, body.len() as i64);
        assert_eq!(r_res.bytes_len, body.len() as u32);
        assert_eq!(r_out, body);

        // Parent directory traversal and absolute paths are denied.
        let (trav_len, trav_payload) = encode_write_payload("../escape.txt", b"bad");
        let (trav_w, _) = rt.call(
            HostCallFrame::fs_write_atomic(ABI_CAP_FS_WRITE, trav_len),
            &trav_payload,
        );
        assert_eq!(trav_w.status, HostStatus::PathTraversal.code());

        let (trav_r, trav_out) = rt.call(HostCallFrame::fs_read(ABI_CAP_FS_READ), b"../escape.txt");
        assert_eq!(trav_r.status, HostStatus::PathTraversal.code());
        assert!(trav_out.is_empty());

        let (abs_r, abs_out) = rt.call(HostCallFrame::fs_read(ABI_CAP_FS_READ), b"/etc/passwd");
        assert_eq!(abs_r.status, HostStatus::PathTraversal.code());
        assert!(abs_out.is_empty());
    }

    #[test]
    fn capability_denied_rejection_fail_closed() {
        let sandbox = TempSandbox::new("cap_denied");
        let mut denied_rt = NativeHostRuntime::with_sandbox(
            128,
            sandbox.path(),
            SchedulerConfig::default(),
            OsCapabilities::deny_all(),
        );

        // Caller passing cap_mask = 0 is denied on every op (including arena & scheduler).
        let (r_arena, _) = denied_rt.call(HostCallFrame::arena_alloc(0, 8, AllocKind::Normal), &[]);
        assert_eq!(r_arena.status, HostStatus::CapabilityDenied.code());

        let (r_sched, _) = denied_rt.call(HostCallFrame::sched_step(0), &[]);
        assert_eq!(r_sched.status, HostStatus::CapabilityDenied.code());

        // Caller claiming OS capability bits is still denied when host OsCapabilities is deny_all.
        let (r_mono, _) = denied_rt.call(HostCallFrame::clock_mono_ns(ABI_CAP_ALL), &[]);
        assert_eq!(r_mono.status, HostStatus::CapabilityDenied.code());

        let (r_wall, _) = denied_rt.call(HostCallFrame::clock_wall_ns(ABI_CAP_ALL), &[]);
        assert_eq!(r_wall.status, HostStatus::CapabilityDenied.code());

        let (path_len, payload) = encode_write_payload("denied.txt", b"nope");
        let (r_fsw, _) = denied_rt.call(
            HostCallFrame::fs_write_atomic(ABI_CAP_ALL, path_len),
            &payload,
        );
        assert_eq!(r_fsw.status, HostStatus::CapabilityDenied.code());

        let (r_fsr, _) = denied_rt.call(HostCallFrame::fs_read(ABI_CAP_ALL), b"denied.txt");
        assert_eq!(r_fsr.status, HostStatus::CapabilityDenied.code());

        let (r_tcp, _) = denied_rt.call(HostCallFrame::tcp_loopback_echo(ABI_CAP_ALL, 9), b"hi");
        assert_eq!(r_tcp.status, HostStatus::CapabilityDenied.code());

        // Even when host grants all OS caps, caller omitting the specific bit is denied.
        let mut allowed_rt = NativeHostRuntime::with_sandbox(
            128,
            sandbox.path(),
            SchedulerConfig::default(),
            OsCapabilities::allow_all(),
        )
        .with_arena_enabled(false)
        .with_sched_enabled(false);

        let (r_no_caller_bit, _) =
            allowed_rt.call(HostCallFrame::clock_mono_ns(ABI_CAP_FS_READ), &[]);
        assert_eq!(r_no_caller_bit.status, HostStatus::CapabilityDenied.code());

        let (r_host_arena_off, _) = allowed_rt.call(
            HostCallFrame::arena_alloc(ABI_CAP_ARENA, 8, AllocKind::Normal),
            &[],
        );
        assert_eq!(r_host_arena_off.status, HostStatus::CapabilityDenied.code());

        let (r_host_sched_off, _) = allowed_rt.call(HostCallFrame::sched_step(ABI_CAP_SCHED), &[]);
        assert_eq!(r_host_sched_off.status, HostStatus::CapabilityDenied.code());
    }

    #[test]
    fn tcp_loopback_echo_and_non_loopback_rejection() {
        let sandbox = TempSandbox::new("tcp_echo");
        let caps = OsCapabilities::deny_all().with_net_loopback(true);
        let mut rt =
            NativeHostRuntime::with_sandbox(64, sandbox.path(), SchedulerConfig::default(), caps);

        let listener = rt
            .os_host_mut()
            .tcp_bind_loopback(0)
            .expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept client");
            let mut req = Vec::new();
            stream.read_to_end(&mut req).expect("read request");
            stream.write_all(&req).expect("write echo");
            stream.flush().expect("flush echo");
        });

        let msg = b"ping-via-c-abi";
        let (res, echoed) = rt.call(
            HostCallFrame::tcp_loopback_echo(ABI_CAP_NET_LOOPBACK, port),
            msg,
        );
        server.join().expect("server thread joined");

        assert_eq!(res.status, HostStatus::Ok.code());
        assert_eq!(res.value, msg.len() as i64);
        assert_eq!(res.bytes_len, msg.len() as u32);
        assert_eq!(echoed, msg);

        // Non-loopback IPv4 (8.8.8.8) passed in arg1 must be rejected.
        let non_loopback_ip = u32::from(Ipv4Addr::new(8, 8, 8, 8));
        let bad_frame = HostCallFrame::new(
            HostOpCode::TcpLoopbackEcho,
            ABI_CAP_NET_LOOPBACK,
            port as u64,
            non_loopback_ip as u64,
            0,
        );
        let (bad_res, bad_out) = rt.call(bad_frame, b"blocked");
        assert_eq!(bad_res.status, HostStatus::NonLoopbackAddress.code());
        assert!(bad_out.is_empty());
    }

    #[test]
    fn scheduler_step_and_unknown_opcode_via_trait() {
        let sandbox = TempSandbox::new("sched_abi");
        let mut rt = NativeHostRuntime::with_sandbox(
            64,
            sandbox.path(),
            SchedulerConfig::default(),
            OsCapabilities::deny_all(),
        );

        let nursery = rt
            .scheduler_mut()
            .open_nursery(None, "abi-root", NurseryPolicy::FailFast, None)
            .expect("open nursery");
        let task_id = rt
            .scheduler_mut()
            .spawn_task(nursery, TaskSpec::new("worker"), |_ctx| {
                StepResult::Complete {
                    outcome: TaskOutcome::Ok(42),
                    fuel_used: 1,
                    elapsed_ns: 10,
                }
            })
            .expect("spawn task");

        let abi: &mut dyn NativeHostAbi = &mut rt;

        // First step polls the spawned task and returns its TaskId.
        let (step1, _) = abi.call(HostCallFrame::sched_step(ABI_CAP_SCHED), &[]);
        assert_eq!(step1.status, HostStatus::Ok.code());
        assert_eq!(step1.value, task_id.0 as i64);

        // Second step observes an empty ready queue and returns 0.
        let (step2, _) = abi.call(HostCallFrame::sched_step(ABI_CAP_SCHED), &[]);
        assert_eq!(step2.status, HostStatus::Ok.code());
        assert_eq!(step2.value, 0);

        // Unknown opcode returns UnknownOpcode.
        let unknown = HostCallFrame {
            opcode: 999,
            cap_mask: ABI_CAP_ALL,
            arg0: 0,
            arg1: 0,
            arg2: 0,
        };
        let (unk_res, _) = abi.call(unknown, &[]);
        assert_eq!(unk_res.status, HostStatus::UnknownOpcode.code());

        // Invalid AllocKind returns InvalidArg.
        let bad_kind = HostCallFrame::new(HostOpCode::ArenaAlloc, ABI_CAP_ARENA, 8, 99, 0);
        let (bad_res, _) = abi.call(bad_kind, &[]);
        assert_eq!(bad_res.status, HostStatus::InvalidArg.code());

        assert_eq!(
            rt.scheduler().task_outcome(task_id),
            Some(&TaskOutcome::Ok(42))
        );
    }
}
