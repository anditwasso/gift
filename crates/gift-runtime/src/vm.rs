// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! In-process deterministic `GPQ-SSA` virtual machine (`UpqVm`) executing
//! [`gift_ir::module::UpqModule`] directly with checked integer arithmetic,
//! step-budget metering, fail-closed capability gating, captured `stdout`,
//! and unified [`RuntimeHost`] integration over [`GenerationalArena`],
//! [`OsIoHost`], and [`StructuredScheduler`].

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::upq::{BlockId, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

use crate::arena::{AllocKind, ArenaError, ArenaHandle, GenerationalArena};
use crate::async_sched::{
    NurseryId, SchedError, SchedulerConfig, StepResult, StructuredScheduler, TaskId, TaskOutcome,
    TaskSpec,
};
use crate::os_runtime::{OsCapabilities, OsIoHost};
use crate::std_registry::{CapabilityGate, lookup_std_module};

/// Hard recursion-depth ceiling preventing host stack overflow on unbounded recursion.
const MAX_CALL_DEPTH: usize = 1024;

/// Default deterministic instruction step budget for [`UpqVm`].
pub const DEFAULT_MAX_STEPS: u64 = 1_000_000;

/// Default generational heap arena quota for [`RuntimeHost`] (16 MiB).
pub const DEFAULT_ARENA_MAX_BYTES: usize = 16 * 1024 * 1024;

type BinOpFn = fn(i64, i64) -> Result<i64, VmError>;

/// Table-driven dispatch for checked integer arithmetic and bitwise binary opcodes.
const BINOP_TABLE: &[(OpCode, BinOpFn)] = &[
    (OpCode::IAdd, |a, b| {
        a.checked_add(b).ok_or(VmError::IntOverflow)
    }),
    (OpCode::ISub, |a, b| {
        a.checked_sub(b).ok_or(VmError::IntOverflow)
    }),
    (OpCode::IMul, |a, b| {
        a.checked_mul(b).ok_or(VmError::IntOverflow)
    }),
    (OpCode::IDivS, |a, b| {
        if b == 0 {
            Err(VmError::DivByZero)
        } else {
            a.checked_div(b).ok_or(VmError::IntOverflow)
        }
    }),
    (OpCode::IDivU, |a, b| {
        (a as u64)
            .checked_div(b as u64)
            .map(|v| v as i64)
            .ok_or(VmError::DivByZero)
    }),
    (OpCode::IRemS, |a, b| {
        if b == 0 {
            Err(VmError::DivByZero)
        } else {
            a.checked_rem(b).ok_or(VmError::IntOverflow)
        }
    }),
    (OpCode::IRemU, |a, b| {
        (a as u64)
            .checked_rem(b as u64)
            .map(|v| v as i64)
            .ok_or(VmError::DivByZero)
    }),
    (OpCode::BitAnd, |a, b| Ok(a & b)),
    (OpCode::BitOr, |a, b| Ok(a | b)),
    (OpCode::BitXor, |a, b| Ok(a ^ b)),
    (OpCode::Shl, |a, b| Ok(a.wrapping_shl((b as u32) & 63))),
    (OpCode::ShrS, |a, b| Ok(a.wrapping_shr((b as u32) & 63))),
    (OpCode::ShrU, |a, b| {
        Ok(((a as u64).wrapping_shr((b as u32) & 63)) as i64)
    }),
];

/// Typed scalar and `.rodata` slice value representation for [`UpqVm`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VmTypedValue {
    /// Signed 8-bit integer.
    I8(i8),
    /// Signed 16-bit integer.
    I16(i16),
    /// Signed 32-bit integer.
    I32(i32),
    /// Signed 64-bit integer.
    I64(i64),
    /// Signed 128-bit integer.
    I128(i128),
    /// Unsigned 8-bit integer.
    U8(u8),
    /// Unsigned 16-bit integer.
    U16(u16),
    /// Unsigned 32-bit integer.
    U32(u32),
    /// Unsigned 64-bit integer.
    U64(u64),
    /// Unsigned 128-bit integer.
    U128(u128),
    /// IEEE 754-2019 binary32 floating-point scalar.
    F32(f32),
    /// IEEE 754-2019 binary64 floating-point scalar.
    F64(f64),
    /// Boolean scalar.
    Bool(bool),
    /// Read-only `.rodata` byte-slice descriptor (`offset..offset + len`).
    RodataSlice {
        /// Byte offset into the module's `.rodata` buffer.
        offset: u32,
        /// Byte length of the slice.
        len: u32,
    },
}

impl VmTypedValue {
    /// Canonical quiet NaN bit pattern for IEEE 754-2019 `F32`.
    pub const CANONICAL_QNAN_F32_BITS: u32 = 0x7FC0_0000;
    /// Canonical quiet NaN bit pattern for IEEE 754-2019 `F64`.
    pub const CANONICAL_QNAN_F64_BITS: u64 = 0x7FF8_0000_0000_0000;

    /// Constructs a [`Self::F32`], normalizing any NaN payload to canonical quiet NaN.
    #[must_use]
    pub fn canonical_f32(v: f32) -> Self {
        if v.is_nan() {
            Self::F32(f32::from_bits(Self::CANONICAL_QNAN_F32_BITS))
        } else {
            Self::F32(v)
        }
    }

    /// Constructs a [`Self::F64`], normalizing any NaN payload to canonical quiet NaN.
    #[must_use]
    pub fn canonical_f64(v: f64) -> Self {
        if v.is_nan() {
            Self::F64(f64::from_bits(Self::CANONICAL_QNAN_F64_BITS))
        } else {
            Self::F64(v)
        }
    }

    /// Converts an integer or boolean [`VmTypedValue`] losslessly into `i64`.
    ///
    /// # Errors
    /// Returns [`VmError::IntOverflow`] if an `I128`, `U64`, or `U128` value exceeds the
    /// signed `i64` range, or [`VmError::Trap`] if invoked on `F32`, `F64`, or `RodataSlice`.
    pub fn to_i64_checked(&self) -> Result<i64, VmError> {
        match *self {
            Self::I8(v) => Ok(i64::from(v)),
            Self::I16(v) => Ok(i64::from(v)),
            Self::I32(v) => Ok(i64::from(v)),
            Self::I64(v) => Ok(v),
            Self::I128(v) => i64::try_from(v).map_err(|_| VmError::IntOverflow),
            Self::U8(v) => Ok(i64::from(v)),
            Self::U16(v) => Ok(i64::from(v)),
            Self::U32(v) => Ok(i64::from(v)),
            Self::U64(v) => i64::try_from(v).map_err(|_| VmError::IntOverflow),
            Self::U128(v) => i64::try_from(v).map_err(|_| VmError::IntOverflow),
            Self::Bool(b) => Ok(i64::from(b)),
            Self::F32(_) | Self::F64(_) | Self::RodataSlice { .. } => Err(VmError::Trap(u16::MAX)),
        }
    }
}

/// Deterministic execution result returned by [`UpqVm::run_module`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmRunResult {
    /// Return value of the module entry function (or `0` for unit return).
    pub exit_value: i64,
    /// Captured deterministic standard output (e.g. from `print_i64`).
    pub stdout: String,
    /// Total number of `UpqNode` instructions executed.
    pub steps: u64,
}

/// Fail-closed runtime error returned by [`UpqVm`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmError {
    /// Entry point (`entry_fn_id` or `"main"`) or call target was not found.
    EntryNotFound,
    /// Signed or unsigned integer division/remainder by zero.
    DivByZero,
    /// Checked signed integer overflow (including `i64::MIN / -1` and `-i64::MIN`).
    IntOverflow,
    /// Deterministic instruction budget (`max_steps`) or call-depth limit exceeded.
    StepLimitExceeded,
    /// Runtime capability gate denied access to a gated `std.*` effect or module.
    CapabilityDenied(String),
    /// Encountered an unknown, reserved, or unimplemented `UpqNode` opcode.
    UnsupportedOp(u8),
    /// Deterministic runtime trap (explicit `Trap`, failed `Assert`, or `Unreachable`).
    Trap(u16),
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EntryNotFound => write!(f, "entry function or callee not found"),
            Self::DivByZero => write!(f, "integer division or remainder by zero"),
            Self::IntOverflow => write!(f, "signed integer overflow"),
            Self::StepLimitExceeded => write!(f, "deterministic step limit exceeded"),
            Self::CapabilityDenied(msg) => write!(f, "capability denied: {msg}"),
            Self::UnsupportedOp(op) => write!(f, "unsupported UPQ opcode 0x{op:02X}"),
            Self::Trap(code) => write!(f, "deterministic runtime trap (code {code})"),
        }
    }
}

impl std::error::Error for VmError {}

/// Unified production runtime host fusing [`GenerationalArena`], [`OsIoHost`],
/// [`StructuredScheduler`], and [`UpqVm`] under synchronized fail-closed capabilities.
pub struct RuntimeHost {
    /// Quota-bounded generational heap arena with explicit secret zeroization.
    pub arena: GenerationalArena,
    /// Capability-gated real OS I/O host with path sandboxing and structured audit log.
    pub os: OsIoHost,
    /// Deterministic structured-concurrency cooperative scheduler.
    pub scheduler: StructuredScheduler,
    /// In-process deterministic `UpqVm` sharing synchronized capability state.
    pub vm: UpqVm,
}

impl fmt::Debug for RuntimeHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RuntimeHost")
            .field("arena", &self.arena)
            .field("os", &self.os)
            .field("active_tasks", &self.scheduler.active_task_count())
            .field("virtual_now_ns", &self.scheduler.virtual_now_ns())
            .field("vm", &self.vm)
            .finish()
    }
}

impl RuntimeHost {
    /// Creates a new fail-closed [`RuntimeHost`] scoped to `sandbox_root`.
    #[must_use]
    pub fn new(sandbox_root: impl Into<PathBuf>) -> Self {
        Self {
            arena: GenerationalArena::new(DEFAULT_ARENA_MAX_BYTES),
            os: OsIoHost::new(sandbox_root),
            scheduler: StructuredScheduler::new(SchedulerConfig::default()),
            vm: UpqVm::new(),
        }
    }

    /// Configures a custom live-memory byte quota for the [`GenerationalArena`].
    #[must_use]
    pub fn with_arena_quota(mut self, max_bytes: usize) -> Self {
        self.arena = GenerationalArena::new(max_bytes);
        self
    }

    /// Configures explicit [`OsCapabilities`] and synchronizes `self.vm.gate`.
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: OsCapabilities) -> Self {
        self.os = self.os.with_capabilities(capabilities);
        self.vm.gate = capabilities.to_capability_gate();
        self
    }

    /// Configures a [`CapabilityGate`] and synchronizes `self.os` capabilities.
    #[must_use]
    pub fn with_capability_gate(mut self, gate: CapabilityGate) -> Self {
        self.os = self.os.with_capability_gate(&gate);
        self.vm.gate = gate;
        self
    }

    /// Configures a custom [`SchedulerConfig`] for the [`StructuredScheduler`].
    #[must_use]
    pub fn with_scheduler_config(mut self, config: SchedulerConfig) -> Self {
        self.scheduler = StructuredScheduler::new(config);
        self
    }

    /// Configures a custom deterministic step limit for `self.vm`.
    #[must_use]
    pub const fn with_max_steps(mut self, max_steps: u64) -> Self {
        self.vm.max_steps = max_steps;
        self
    }

    /// Executes `module`'s entry function with this host attached for OS effect dispatch.
    ///
    /// # Errors
    /// Returns [`VmError`] if the entry function is missing, a capability check fails,
    /// checked arithmetic overflows or divides by zero, the step budget is exceeded, or a
    /// runtime trap occurs.
    pub fn run_module(&mut self, module: &UpqModule) -> Result<VmRunResult, VmError> {
        let vm = self.vm.clone();
        vm.run_module_with_host(module, self)
    }

    /// Executes an explicit `fn_def_id` in `module` with this host attached.
    ///
    /// # Errors
    /// Returns [`VmError::EntryNotFound`] if `fn_def_id` is absent, or any [`VmError`]
    /// raised during execution.
    pub fn run_function(
        &mut self,
        module: &UpqModule,
        fn_def_id: u64,
        args: &[i64],
    ) -> Result<VmRunResult, VmError> {
        let vm = self.vm.clone();
        vm.run_function_with_host(module, fn_def_id, args, self)
    }

    /// Allocates an 8-byte slot in `self.arena` and stores `value` in little-endian form.
    ///
    /// # Errors
    /// Returns [`ArenaError`] if the arena byte quota is exceeded or the write fails.
    pub fn alloc_and_store_i64(
        &mut self,
        value: i64,
        kind: AllocKind,
    ) -> Result<ArenaHandle, ArenaError> {
        let handle = self.arena.alloc(8, kind)?;
        self.arena.write_i64(handle, 0, value)?;
        Ok(handle)
    }

    /// Reads an `i64` stored at offset `0` in `self.arena`.
    ///
    /// # Errors
    /// Returns [`ArenaError`] if `handle` is stale, invalid, or shorter than 8 bytes.
    pub fn read_i64(&self, handle: ArenaHandle) -> Result<i64, ArenaError> {
        self.arena.read_i64(handle, 0)
    }

    /// Executes `module` on this host and stores its `exit_value` in `self.arena`.
    ///
    /// # Errors
    /// Returns [`VmError`] if module execution fails, or [`VmError::Trap`] if storing the
    /// result into `self.arena` exceeds the arena quota.
    pub fn run_module_into_arena(
        &mut self,
        module: &UpqModule,
        kind: AllocKind,
    ) -> Result<(VmRunResult, ArenaHandle), VmError> {
        let res = self.run_module(module)?;
        let handle = self
            .alloc_and_store_i64(res.exit_value, kind)
            .map_err(|_| VmError::Trap(u16::MAX))?;
        Ok((res, handle))
    }

    /// Executes `module` on this host and atomically persists its output under `rel_path`
    /// inside `self.os`'s sandbox root.
    ///
    /// # Errors
    /// Returns [`VmError`] if module execution fails, filesystem capability is denied, or
    /// atomic persistence inside `self.os`'s sandbox fails.
    pub fn run_module_and_persist(
        &mut self,
        module: &UpqModule,
        rel_path: impl AsRef<Path>,
    ) -> Result<VmRunResult, VmError> {
        let res = self.run_module(module)?;
        let payload = if res.stdout.is_empty() {
            format!("{}\n", res.exit_value)
        } else {
            res.stdout.clone()
        };
        self.os
            .fs_write_file_atomic(rel_path, payload.as_bytes())
            .map_err(|e| e.to_vm_error())?;
        Ok(res)
    }

    /// Spawns a cooperative task in `self.scheduler` that executes `module` on `self.vm`.
    ///
    /// Consumes cooperative fuel proportional to executed VM instructions (`steps.max(1)`)
    /// and maps [`VmRunResult`] / [`VmError`] onto the 4-way [`TaskOutcome`] lattice.
    ///
    /// # Errors
    /// Returns [`SchedError`] if `nursery_id` is invalid, closed, or the scheduler task
    /// limit is exceeded.
    pub fn spawn_vm_task(
        &mut self,
        nursery_id: NurseryId,
        spec: TaskSpec,
        module: UpqModule,
        fn_def_id: Option<u64>,
        args: Vec<i64>,
    ) -> Result<TaskId, SchedError> {
        let vm = self.vm.clone();
        self.scheduler.spawn_task(nursery_id, spec, move |_ctx| {
            let run = match fn_def_id {
                Some(id) => vm.run_function(&module, id, &args),
                None => vm.run_module(&module),
            };
            match run {
                Ok(res) => StepResult::Complete {
                    outcome: TaskOutcome::Ok(res.exit_value),
                    fuel_used: res.steps.max(1),
                    elapsed_ns: res.steps,
                },
                Err(VmError::Trap(code)) => StepResult::Complete {
                    outcome: TaskOutcome::Fail(i64::from(code)),
                    fuel_used: 1,
                    elapsed_ns: 1,
                },
                Err(VmError::DivByZero) => StepResult::Complete {
                    outcome: TaskOutcome::Fail(-1),
                    fuel_used: 1,
                    elapsed_ns: 1,
                },
                Err(VmError::IntOverflow) => StepResult::Complete {
                    outcome: TaskOutcome::Fail(-2),
                    fuel_used: 1,
                    elapsed_ns: 1,
                },
                Err(VmError::StepLimitExceeded) => StepResult::FuelExhausted {
                    fuel_used: vm.max_steps.max(1),
                    elapsed_ns: vm.max_steps,
                },
                Err(err) => StepResult::Complete {
                    outcome: TaskOutcome::Halt(err.to_string()),
                    fuel_used: 1,
                    elapsed_ns: 1,
                },
            }
        })
    }
}

/// In-process deterministic interpreter for [`UpqModule`].
#[derive(Debug, Clone)]
pub struct UpqVm {
    /// Fail-closed capability gate checked against declared effects and `std.*` calls.
    pub gate: CapabilityGate,
    /// Deterministic maximum number of executed instructions before [`VmError::StepLimitExceeded`].
    pub max_steps: u64,
    /// Optional UTF-8 symbol/string table resolved by [`OpCode::ConstSym`] and
    /// [`BuiltinIntrinsic::WriteStdout`].
    pub sym_table: Vec<String>,
    /// Optional module `.rodata` byte buffer resolved by packed `(len << 32) | offset`
    /// descriptors in [`BuiltinIntrinsic::WriteStdout`].
    pub rodata: Vec<u8>,
}

impl Default for UpqVm {
    fn default() -> Self {
        Self {
            gate: CapabilityGate::deny_all(),
            max_steps: DEFAULT_MAX_STEPS,
            sym_table: Vec::new(),
            rodata: Vec::new(),
        }
    }
}

/// Active algebraic effect handler frame installed by [`OpCode::EffHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EffectHandlerFrame {
    effect_tag: u32,
    handler_fn_id: u32,
    abort_block: u32,
    frame_depth: usize,
    handle_node_idx: usize,
}

/// Pending structured unwind state installed by [`OpCode::EffAbort`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PendingAbort {
    target_depth: usize,
    handle_node_idx: usize,
    abort_block: u32,
    value: i64,
}

const VM_HANDLE_TAG_MASK: u64 = 0xF000_0000_0000_0000;
const VM_HANDLE_IDX_MASK: u64 = 0x0FFF_FFFF_FFFF_FFFF;
const VM_SLICE_TAG: u64 = 0x2000_0000_0000_0000;
const VM_ADDR_TAG: u64 = 0x3000_0000_0000_0000;
/// Frozen `ArithFault::BoundsFault` trap code.
const BOUNDS_FAULT: u16 = 0x0015;
/// Deterministic VM heap quota exhaustion trap code (`DEFAULT_ARENA_MAX_BYTES`).
const ARENA_QUOTA_FAULT: u16 = 0x0016;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VmAddrTarget {
    /// Buffer element address carrying parent slice upper bound and immutability flag.
    Buf {
        buf_id: usize,
        offset: usize,
        parent_end: usize,
        read_only: bool,
    },
    Agg(usize, usize),
}

/// Mutable execution accumulator threaded across frames during a single run.
#[derive(Default)]
struct ExecState {
    stdout: String,
    steps: u64,
    arena_bytes: usize,
    aggregates: Vec<Vec<i64>>,
    buffers: Vec<Vec<i64>>,
    str_buffers: BTreeMap<u32, usize>,
    slices: Vec<(usize, usize, usize, bool)>,
    addrs: Vec<VmAddrTarget>,
    vectors: Vec<[i64; 4]>,
    effect_handlers: Vec<EffectHandlerFrame>,
    pending_abort: Option<PendingAbort>,
    last_resume: Option<i64>,
}

impl ExecState {
    #[inline]
    fn charge_arena_words(&mut self, words: usize) -> Result<(), VmError> {
        let bytes = words
            .checked_mul(std::mem::size_of::<i64>())
            .ok_or(VmError::Trap(ARENA_QUOTA_FAULT))?;
        let next = self
            .arena_bytes
            .checked_add(bytes)
            .ok_or(VmError::Trap(ARENA_QUOTA_FAULT))?;
        if next > DEFAULT_ARENA_MAX_BYTES {
            return Err(VmError::Trap(ARENA_QUOTA_FAULT));
        }
        self.arena_bytes = next;
        Ok(())
    }

    fn intern_str_buffer(&mut self, sym_id: u32, text: &str) -> Result<usize, VmError> {
        if let Some(&buf_id) = self.str_buffers.get(&sym_id) {
            return Ok(buf_id);
        }
        self.charge_arena_words(text.len())?;
        let bytes: Vec<i64> = text.bytes().map(i64::from).collect();
        let buf_id = self.buffers.len();
        self.buffers.push(bytes);
        self.str_buffers.insert(sym_id, buf_id);
        Ok(buf_id)
    }

    #[inline]
    fn alloc_slice(&mut self, elements: Vec<i64>) -> Result<i64, VmError> {
        let len = elements.len();
        self.charge_arena_words(len)?;
        let buf_id = self.buffers.len();
        self.buffers.push(elements);
        let slice_id = self.slices.len();
        self.slices.push((buf_id, 0, len, false));
        let tagged = VM_SLICE_TAG | (slice_id as u64);
        Ok(i64::from_le_bytes(tagged.to_le_bytes()))
    }

    #[inline]
    fn alloc_subslice(
        &mut self,
        buf_id: usize,
        offset: usize,
        len: usize,
        parent_end: usize,
        read_only: bool,
    ) -> Result<i64, VmError> {
        let buf_len = self
            .buffers
            .get(buf_id)
            .ok_or(VmError::Trap(u16::MAX))?
            .len();
        let effective_end = parent_end.min(buf_len);
        if offset
            .checked_add(len)
            .is_none_or(|end| end > effective_end)
        {
            return Err(VmError::Trap(BOUNDS_FAULT));
        }
        let slice_id = self.slices.len();
        self.slices.push((buf_id, offset, len, read_only));
        let tagged = VM_SLICE_TAG | (slice_id as u64);
        Ok(i64::from_le_bytes(tagged.to_le_bytes()))
    }

    #[inline]
    fn alloc_addr(&mut self, target: VmAddrTarget) -> i64 {
        let id = self.addrs.len();
        self.addrs.push(target);
        let tagged = VM_ADDR_TAG | (id as u64);
        i64::from_le_bytes(tagged.to_le_bytes())
    }

    #[inline]
    fn decode_slice(&self, raw: i64) -> Option<(usize, usize, usize, bool)> {
        let u = u64::from_le_bytes(raw.to_le_bytes());
        if (u & VM_HANDLE_TAG_MASK) != VM_SLICE_TAG {
            return None;
        }
        let id = usize::try_from(u & VM_HANDLE_IDX_MASK).ok()?;
        self.slices.get(id).copied()
    }

    #[inline]
    fn decode_addr(&self, raw: i64) -> Option<VmAddrTarget> {
        let u = u64::from_le_bytes(raw.to_le_bytes());
        if (u & VM_HANDLE_TAG_MASK) != VM_ADDR_TAG {
            return None;
        }
        let id = usize::try_from(u & VM_HANDLE_IDX_MASK).ok()?;
        self.addrs.get(id).copied()
    }
}

impl ExecState {
    fn pop_handlers_for_depth(&mut self, depth: usize) {
        while self
            .effect_handlers
            .last()
            .is_some_and(|frame| frame.frame_depth >= depth)
        {
            self.effect_handlers.pop();
        }
    }
}

impl ExecState {
    #[inline]
    fn tick(&mut self, max_steps: u64) -> Result<(), VmError> {
        if self.steps >= max_steps {
            return Err(VmError::StepLimitExceeded);
        }
        self.steps += 1;
        Ok(())
    }
}

impl UpqVm {
    /// Creates a new [`UpqVm`] with `CapabilityGate::deny_all()` and [`DEFAULT_MAX_STEPS`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builder helper setting a custom deterministic step limit.
    #[must_use]
    pub const fn with_max_steps(mut self, max_steps: u64) -> Self {
        self.max_steps = max_steps;
        self
    }

    /// Builder helper setting a custom [`CapabilityGate`].
    #[must_use]
    pub fn with_gate(mut self, gate: CapabilityGate) -> Self {
        self.gate = gate;
        self
    }

    /// Builder helper attaching a UTF-8 symbol/string table for [`BuiltinIntrinsic::WriteStdout`].
    #[must_use]
    pub fn with_sym_table(mut self, sym_table: Vec<String>) -> Self {
        self.sym_table = sym_table;
        self
    }

    /// Returns the currently attached UTF-8 symbol/string table.
    #[must_use]
    pub fn sym_table(&self) -> &[String] {
        &self.sym_table
    }

    /// Builder helper attaching a module `.rodata` byte buffer for UTF-8 slice resolution.
    #[must_use]
    pub fn with_rodata(mut self, rodata: Vec<u8>) -> Self {
        self.rodata = rodata;
        self
    }

    /// Returns the currently attached module `.rodata` byte buffer.
    #[must_use]
    pub fn rodata(&self) -> &[u8] {
        &self.rodata
    }

    /// Executes `module`'s entry function (`entry_fn_id`, falling back to `"main"`).
    ///
    /// # Errors
    /// Returns [`VmError::EntryNotFound`] if no entry function exists, or any [`VmError`]
    /// encountered during execution.
    pub fn run_module(&self, module: &UpqModule) -> Result<VmRunResult, VmError> {
        let entry = resolve_entry(module)?;
        self.run_arena(module, entry, &[], None)
    }

    /// Executes `module`'s entry function with a [`RuntimeHost`] attached for OS effect dispatch.
    ///
    /// # Errors
    /// Returns [`VmError::EntryNotFound`] if no entry function exists, or any [`VmError`]
    /// encountered during host-attached execution.
    pub fn run_module_with_host(
        &self,
        module: &UpqModule,
        host: &mut RuntimeHost,
    ) -> Result<VmRunResult, VmError> {
        let entry = resolve_entry(module)?;
        self.run_arena(module, entry, &[], Some(host))
    }

    /// Executes an explicit function `fn_def_id` in `module` with `args`.
    ///
    /// # Errors
    /// Returns [`VmError::EntryNotFound`] if `fn_def_id` is not present in `module`, or
    /// any [`VmError`] encountered during execution.
    pub fn run_function(
        &self,
        module: &UpqModule,
        fn_def_id: u64,
        args: &[i64],
    ) -> Result<VmRunResult, VmError> {
        let arena = module
            .find_fn_by_id(fn_def_id)
            .ok_or(VmError::EntryNotFound)?;
        self.run_arena(module, arena, args, None)
    }

    /// Executes an explicit function `fn_def_id` in `module` with `args` and a [`RuntimeHost`].
    ///
    /// # Errors
    /// Returns [`VmError::EntryNotFound`] if `fn_def_id` is not present in `module`, or
    /// any [`VmError`] encountered during host-attached execution.
    pub fn run_function_with_host(
        &self,
        module: &UpqModule,
        fn_def_id: u64,
        args: &[i64],
        host: &mut RuntimeHost,
    ) -> Result<VmRunResult, VmError> {
        let arena = module
            .find_fn_by_id(fn_def_id)
            .ok_or(VmError::EntryNotFound)?;
        self.run_arena(module, arena, args, Some(host))
    }

    /// Looks up a bounds-checked byte slice `offset..offset + len` in a module `.rodata` table.
    ///
    /// # Errors
    /// Returns [`VmError::Trap`] with frozen `ArithFault::BoundsFault` (`0x0015`) if
    /// `offset + len` overflows `usize` or exceeds `rodata.len()`.
    pub fn lookup_rodata_bytes<'a>(
        &self,
        rodata: &'a [u8],
        offset: u32,
        len: u32,
    ) -> Result<&'a [u8], VmError> {
        const BOUNDS_FAULT: u16 = 0x0015;
        let start = usize::try_from(offset).map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
        let length = usize::try_from(len).map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
        let end = start
            .checked_add(length)
            .ok_or(VmError::Trap(BOUNDS_FAULT))?;
        rodata.get(start..end).ok_or(VmError::Trap(BOUNDS_FAULT))
    }

    /// Looks up and validates a UTF-8 string slice `offset..offset + len` in a `.rodata` table.
    ///
    /// # Errors
    /// Returns [`VmError::Trap`] with `0x0015` (`BoundsFault`) if out of bounds, or
    /// `u16::MAX` if the slice is not valid UTF-8.
    pub fn lookup_rodata_str<'a>(
        &self,
        rodata: &'a [u8],
        offset: u32,
        len: u32,
    ) -> Result<&'a str, VmError> {
        let bytes = self.lookup_rodata_bytes(rodata, offset, len)?;
        std::str::from_utf8(bytes).map_err(|_| VmError::Trap(u16::MAX))
    }

    /// Resolves a [`VmTypedValue::RodataSlice`] descriptor against `rodata` as a UTF-8 string.
    ///
    /// # Errors
    /// Returns [`VmError::Trap`] if `value` is not [`VmTypedValue::RodataSlice`], if the
    /// slice is out of bounds (`0x0015`), or if the bytes are not valid UTF-8.
    pub fn lookup_rodata_value<'a>(
        &self,
        rodata: &'a [u8],
        value: VmTypedValue,
    ) -> Result<&'a str, VmError> {
        match value {
            VmTypedValue::RodataSlice { offset, len } => {
                self.lookup_rodata_str(rodata, offset, len)
            }
            _ => Err(VmError::Trap(u16::MAX)),
        }
    }

    fn run_arena(
        &self,
        module: &UpqModule,
        arena: &UpqFunctionArena,
        args: &[i64],
        host: Option<&mut RuntimeHost>,
    ) -> Result<VmRunResult, VmError> {
        let mut state = ExecState::default();
        let exit_value = self.exec_fn(module, arena, args, 0, &mut state, host)?;
        Ok(VmRunResult {
            exit_value,
            stdout: state.stdout,
            steps: state.steps,
        })
    }

    fn exec_fn(
        &self,
        module: &UpqModule,
        arena: &UpqFunctionArena,
        args: &[i64],
        depth: usize,
        state: &mut ExecState,
        mut host: Option<&mut RuntimeHost>,
    ) -> Result<i64, VmError> {
        if depth >= MAX_CALL_DEPTH {
            return Err(VmError::StepLimitExceeded);
        }

        let mut cur_arena = arena;
        let mut cur_args: Cow<'_, [i64]> = Cow::Borrowed(args);

        'frame: loop {
            if let Some(sig) = module.find_sig_by_id(cur_arena.fn_def_id) {
                for &eff_idx in &sig.declared_effects {
                    if let Some(eff_name) = module.effect_names.get(eff_idx as usize) {
                        check_capability(&self.gate, eff_name)?;
                    }
                }
            }
            if cur_arena.nodes.is_empty() {
                return Ok(0);
            }

            let mut values = vec![0i64; cur_arena.nodes.len()];
            let mut slots: BTreeMap<u32, i64> = BTreeMap::new();
            let (mut cur_block, mut prev_block) = (BlockId(0), BlockId::NONE);

            loop {
                let (node_start, node_end, preds) = block_span(cur_arena, cur_block)?;

                // Evaluate leading SSA Phi nodes in parallel before committing so
                // mutually-dependent loop-carried Phis observe previous-iteration values.
                let mut cursor = node_start;
                let mut phi_updates = Vec::new();
                while cursor < node_end && cur_arena.nodes[cursor].opcode() == Some(OpCode::Phi) {
                    state.tick(self.max_steps)?;
                    phi_updates.push((
                        cursor,
                        eval_phi(
                            cur_arena,
                            &values,
                            cur_arena.nodes[cursor],
                            prev_block,
                            preds,
                        )?,
                    ));
                    cursor += 1;
                }
                for (idx, val) in phi_updates {
                    values[idx] = val;
                }

                let mut branched = false;
                for idx in cursor..node_end {
                    state.tick(self.max_steps)?;
                    let node = cur_arena.nodes[idx];
                    let op = node.opcode().ok_or(VmError::UnsupportedOp(node.op))?;

                    match op {
                        OpCode::Nop
                        | OpCode::ConstUnit
                        | OpCode::ZeroInit
                        | OpCode::Assume
                        | OpCode::ProofWitness
                        | OpCode::GhostEval
                        | OpCode::CostTick
                        | OpCode::PotentialShift
                        | OpCode::ZoneBridge => values[idx] = 0,
                        OpCode::ConstInt => {
                            values[idx] = match node.meta_decoded().operand_enc() {
                                OperandEnc::Imm64 => node.imm64().unwrap_or(0) as i64,
                                _ => i64::from(node.a as i32),
                            };
                        }
                        OpCode::ConstFloat => {
                            let raw_bits = match node.meta_decoded().operand_enc() {
                                OperandEnc::Imm64 => node.imm64().unwrap_or(0),
                                _ => (u64::from(node.b) << 32) | u64::from(node.a),
                            };
                            values[idx] = canonical_f64_bits(f64::from_bits(raw_bits));
                        }
                        OpCode::SExt => {
                            let v = read_val(&values, node.a)?;
                            values[idx] = match node.b {
                                8 => i64::from(v as i8),
                                16 => i64::from(v as i16),
                                32 => i64::from(v as i32),
                                _ => v,
                            };
                        }
                        OpCode::ZExt => {
                            let v = read_val(&values, node.a)?;
                            values[idx] = match node.b {
                                8 => i64::from(v as u8),
                                16 => i64::from(v as u16),
                                32 => i64::from(v as u32),
                                _ => v,
                            };
                        }
                        OpCode::Trunc => {
                            let v = read_val(&values, node.a)?;
                            values[idx] = match node.b {
                                8 => v & 0xFF,
                                16 => v & 0xFFFF,
                                32 => v & 0xFFFF_FFFF,
                                _ => v,
                            };
                        }
                        OpCode::BitCast => values[idx] = read_val(&values, node.a)?,
                        OpCode::IntToFloat => {
                            values[idx] = canonical_f64_bits(read_val(&values, node.a)? as f64);
                        }
                        OpCode::FloatToInt => {
                            let f = decode_f64(read_val(&values, node.a)?);
                            if !f.is_finite() || f < (i64::MIN as f64) || f >= ((1u64 << 63) as f64)
                            {
                                return Err(VmError::IntOverflow);
                            }
                            values[idx] = f as i64;
                        }
                        OpCode::FAdd
                        | OpCode::FSub
                        | OpCode::FMul
                        | OpCode::FDiv
                        | OpCode::FRem => {
                            let (lhs, rhs) = (
                                decode_f64(read_val(&values, node.a)?),
                                decode_f64(read_val(&values, node.b)?),
                            );
                            let res = match op {
                                OpCode::FAdd => lhs + rhs,
                                OpCode::FSub => lhs - rhs,
                                OpCode::FMul => lhs * rhs,
                                OpCode::FDiv => lhs / rhs,
                                _ => lhs % rhs,
                            };
                            values[idx] = canonical_f64_bits(res);
                        }
                        OpCode::FNeg => {
                            values[idx] =
                                canonical_f64_bits(-decode_f64(read_val(&values, node.a)?));
                        }
                        OpCode::FCmp => {
                            let (lhs, rhs) = (
                                decode_f64(read_val(&values, node.a)?),
                                decode_f64(read_val(&values, node.b)?),
                            );
                            let pred =
                                CmpPred::from_u32(node.c).ok_or(VmError::UnsupportedOp(node.op))?;
                            values[idx] = i64::from(eval_fcmp(pred, lhs, rhs));
                        }
                        OpCode::ConstBool => values[idx] = i64::from(node.a != 0),
                        OpCode::ConstSym => {
                            values[idx] = if node.b == 0 {
                                i64::from(node.a)
                            } else {
                                ((u64::from(node.b) << 32) | u64::from(node.a)) as i64
                            };
                        }
                        OpCode::Param => {
                            values[idx] = cur_args.get(node.a as usize).copied().unwrap_or(0);
                        }
                        OpCode::Phi => {
                            values[idx] = eval_phi(cur_arena, &values, node, prev_block, preds)?;
                        }
                        OpCode::INeg => {
                            values[idx] = read_val(&values, node.a)?
                                .checked_neg()
                                .ok_or(VmError::IntOverflow)?;
                        }
                        OpCode::BitNot => values[idx] = !read_val(&values, node.a)?,
                        OpCode::ICmp => {
                            let (lhs, rhs) =
                                (read_val(&values, node.a)?, read_val(&values, node.b)?);
                            let pred =
                                CmpPred::from_u32(node.c).ok_or(VmError::UnsupportedOp(node.op))?;
                            values[idx] = i64::from(eval_icmp(pred, lhs, rhs));
                        }
                        OpCode::Select | OpCode::CtSelect => {
                            let (c, t, f) = (
                                read_val(&values, node.a)?,
                                read_val(&values, node.b)?,
                                read_val(&values, node.c)?,
                            );
                            let mask = 0i64.wrapping_sub(i64::from(c != 0));
                            values[idx] = (t & mask) | (f & !mask);
                        }
                        OpCode::StackSlot => {
                            let slot_id = u32::try_from(idx).unwrap_or(0);
                            slots.entry(slot_id).or_insert(0);
                            values[idx] = i64::from(slot_id);
                        }
                        OpCode::Load => {
                            let raw_ptr = read_val(&values, node.a)?;
                            if let Some(target) = state.decode_addr(raw_ptr) {
                                values[idx] = match target {
                                    VmAddrTarget::Buf {
                                        buf_id,
                                        offset: off,
                                        parent_end,
                                        ..
                                    } => {
                                        if off >= parent_end {
                                            return Err(VmError::Trap(BOUNDS_FAULT));
                                        }
                                        state
                                            .buffers
                                            .get(buf_id)
                                            .and_then(|b| b.get(off))
                                            .copied()
                                            .ok_or(VmError::Trap(BOUNDS_FAULT))?
                                    }
                                    VmAddrTarget::Agg(agg_id, fidx) => state
                                        .aggregates
                                        .get(agg_id)
                                        .and_then(|a| a.get(fidx))
                                        .copied()
                                        .ok_or(VmError::Trap(BOUNDS_FAULT))?,
                                };
                            } else {
                                let slot_id =
                                    u32::try_from(raw_ptr).map_err(|_| VmError::Trap(u16::MAX))?;
                                values[idx] = slots
                                    .get(&slot_id)
                                    .copied()
                                    .ok_or(VmError::Trap(u16::MAX))?;
                            }
                        }
                        OpCode::Store => {
                            let raw_ptr = read_val(&values, node.a)?;
                            let val = read_val(&values, node.b)?;
                            if let Some(target) = state.decode_addr(raw_ptr) {
                                match target {
                                    VmAddrTarget::Buf {
                                        buf_id,
                                        offset: off,
                                        parent_end,
                                        read_only,
                                    } => {
                                        if read_only || off >= parent_end {
                                            return Err(VmError::Trap(BOUNDS_FAULT));
                                        }
                                        let slot = state
                                            .buffers
                                            .get_mut(buf_id)
                                            .and_then(|b| b.get_mut(off))
                                            .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                                        *slot = val;
                                    }
                                    VmAddrTarget::Agg(agg_id, fidx) => {
                                        let slot = state
                                            .aggregates
                                            .get_mut(agg_id)
                                            .and_then(|a| a.get_mut(fidx))
                                            .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                                        *slot = val;
                                    }
                                }
                            } else {
                                let slot_id =
                                    u32::try_from(raw_ptr).map_err(|_| VmError::Trap(u16::MAX))?;
                                slots.insert(slot_id, val);
                            }
                            values[idx] = 0;
                        }
                        OpCode::TupleNew | OpCode::StructNew => {
                            let fields = decode_operands(
                                cur_arena,
                                &values,
                                node,
                                node.a,
                                node.b,
                                &[node.a, node.b, node.c],
                            )?;
                            state.charge_arena_words(fields.len())?;
                            let h = i64::try_from(state.aggregates.len())
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            state.aggregates.push(fields);
                            values[idx] = h;
                        }
                        OpCode::TupleProj | OpCode::StructProj => {
                            let h = usize::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let fields = state.aggregates.get(h).ok_or(VmError::Trap(u16::MAX))?;
                            values[idx] = fields
                                .get(node.b as usize)
                                .copied()
                                .ok_or(VmError::Trap(u16::MAX))?;
                        }
                        OpCode::EnumNew => {
                            let mut payload = decode_operands(
                                cur_arena,
                                &values,
                                node,
                                node.b,
                                node.c,
                                &[node.b, node.c],
                            )?;
                            state.charge_arena_words(1usize.saturating_add(payload.len()))?;
                            let mut repr = Vec::with_capacity(1 + payload.len());
                            repr.push(i64::from(node.a));
                            repr.append(&mut payload);
                            let h = i64::try_from(state.aggregates.len())
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            state.aggregates.push(repr);
                            values[idx] = h;
                        }
                        OpCode::EnumTag => {
                            let h = usize::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let repr = state.aggregates.get(h).ok_or(VmError::Trap(u16::MAX))?;
                            values[idx] = repr.first().copied().ok_or(VmError::Trap(u16::MAX))?;
                        }
                        OpCode::EnumPayload => {
                            let h = usize::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let repr = state.aggregates.get(h).ok_or(VmError::Trap(u16::MAX))?;
                            let slot = 1usize
                                .checked_add(node.b as usize)
                                .ok_or(VmError::Trap(u16::MAX))?;
                            values[idx] = repr.get(slot).copied().ok_or(VmError::Trap(u16::MAX))?;
                        }
                        OpCode::Assert => {
                            if read_val(&values, node.a)? == 0 {
                                let code = if node.b == 0 || node.b == NodeId::NONE.raw() {
                                    1
                                } else {
                                    (node.b & 0xFFFF) as u16
                                };
                                return Err(VmError::Trap(code));
                            }
                            values[idx] = 0;
                        }
                        OpCode::Trap => return Err(VmError::Trap((node.a & 0xFFFF) as u16)),
                        OpCode::Unreachable => return Err(VmError::Trap(u16::MAX)),
                        OpCode::Jump => {
                            (prev_block, cur_block, branched) = (cur_block, BlockId(node.a), true);
                            break;
                        }
                        OpCode::Branch => {
                            let target = BlockId(if read_val(&values, node.a)? != 0 {
                                node.b
                            } else {
                                node.c
                            });
                            (prev_block, cur_block, branched) = (cur_block, target, true);
                            break;
                        }
                        OpCode::Switch => {
                            let scrut = read_val(&values, node.a)?;
                            let target = match node.meta_decoded().operand_enc() {
                                OperandEnc::ExtSlice => {
                                    let table = cur_arena
                                        .ext_slice(node.b, node.c)
                                        .ok_or(VmError::Trap(u16::MAX))?;
                                    let (default_blk, pairs) = if table.len() % 2 == 1 {
                                        (BlockId(table[0]), &table[1..])
                                    } else {
                                        (BlockId(0), table)
                                    };
                                    let mut matched = default_blk;
                                    for pair in pairs.as_chunks::<2>().0 {
                                        if i64::from(pair[0] as i32) == scrut {
                                            matched = BlockId(pair[1]);
                                            break;
                                        }
                                    }
                                    matched
                                }
                                _ => BlockId(if scrut == 0 { node.b } else { node.c }),
                            };
                            (prev_block, cur_block, branched) = (cur_block, target, true);
                            break;
                        }
                        OpCode::Call => {
                            let call_args = decode_operands(
                                cur_arena,
                                &values,
                                node,
                                node.b,
                                node.c,
                                &[node.b, node.c],
                            )?;
                            values[idx] = self.dispatch_call(
                                module,
                                u64::from(node.a),
                                &call_args,
                                depth,
                                state,
                                host.as_deref_mut(),
                            )?;
                            if let Some(ab) = state.pending_abort {
                                if ab.target_depth == depth {
                                    state.pending_abort = None;
                                    if ab.abort_block != 0
                                        && ab.abort_block != NodeId::NONE.raw()
                                        && cur_arena.block(BlockId(ab.abort_block)).is_some()
                                    {
                                        if let Some(slot) = values.get_mut(ab.handle_node_idx) {
                                            *slot = ab.value;
                                        }
                                        (prev_block, cur_block, branched) =
                                            (cur_block, BlockId(ab.abort_block), true);
                                        break;
                                    }
                                    state.pop_handlers_for_depth(depth);
                                    return Ok(ab.value);
                                }
                                state.pop_handlers_for_depth(depth);
                                return Ok(ab.value);
                            }
                        }
                        OpCode::TailCall => {
                            let call_args = decode_operands(
                                cur_arena,
                                &values,
                                node,
                                node.b,
                                node.c,
                                &[node.b, node.c],
                            )?;
                            let callee_id = u64::from(node.a);
                            if let Some(res) = try_exec_special_call(
                                &self.gate,
                                &self.sym_table,
                                &self.rodata,
                                module,
                                callee_id,
                                &call_args,
                                state,
                                host.as_deref_mut(),
                            )? {
                                return Ok(res);
                            }
                            cur_arena = module
                                .find_fn_by_id(callee_id)
                                .ok_or(VmError::EntryNotFound)?;
                            cur_args = Cow::Owned(call_args);
                            continue 'frame;
                        }
                        OpCode::Return => {
                            state.pop_handlers_for_depth(depth);
                            return if node.a == NodeId::NONE.raw() {
                                Ok(0)
                            } else {
                                read_val(&values, node.a)
                            };
                        }
                        OpCode::IAdd
                        | OpCode::ISub
                        | OpCode::IMul
                        | OpCode::IDivS
                        | OpCode::IDivU
                        | OpCode::IRemS
                        | OpCode::IRemU
                        | OpCode::BitAnd
                        | OpCode::BitOr
                        | OpCode::BitXor
                        | OpCode::Shl
                        | OpCode::ShrS
                        | OpCode::ShrU => {
                            let binop =
                                lookup_binop(op).ok_or(VmError::UnsupportedOp(op.as_u8()))?;
                            let (lhs, rhs) =
                                (read_val(&values, node.a)?, read_val(&values, node.b)?);
                            values[idx] = binop(lhs, rhs)?;
                        }
                        OpCode::EndLoan | OpCode::Drop | OpCode::EpochBarrier => {
                            values[idx] = 0;
                        }
                        OpCode::BorrowShared
                        | OpCode::BorrowMut
                        | OpCode::Dup
                        | OpCode::CtDeclassify => {
                            values[idx] = read_val(&values, node.a)?;
                        }
                        OpCode::CowCheck => {
                            values[idx] = 1;
                        }
                        // Explicitly unsupported hardware memory barrier (tested in `vm_p2_tests`).
                        OpCode::Fence => {
                            return Err(VmError::UnsupportedOp(op.as_u8()));
                        }
                        OpCode::EffHandle => {
                            state.effect_handlers.push(EffectHandlerFrame {
                                effect_tag: node.a,
                                handler_fn_id: node.b,
                                abort_block: node.c,
                                frame_depth: depth,
                                handle_node_idx: idx,
                            });
                            values[idx] = i64::from(node.a);
                        }
                        OpCode::EffPerform => {
                            let tag = node.a;
                            let frame = state
                                .effect_handlers
                                .iter()
                                .rev()
                                .find(|f| f.effect_tag == tag)
                                .copied()
                                .ok_or_else(|| {
                                    let code = if tag == 0 {
                                        0xEF01
                                    } else {
                                        (tag & 0xFFFF) as u16
                                    };
                                    VmError::Trap(code)
                                })?;
                            let payload = if node.b == NodeId::NONE.raw() {
                                0
                            } else {
                                read_val(&values, node.b)?
                            };
                            if frame.handler_fn_id != 0
                                && frame.handler_fn_id != NodeId::NONE.raw()
                                && module
                                    .find_fn_by_id(u64::from(frame.handler_fn_id))
                                    .is_some()
                            {
                                values[idx] = self.dispatch_call(
                                    module,
                                    u64::from(frame.handler_fn_id),
                                    &[payload],
                                    depth,
                                    state,
                                    host.as_deref_mut(),
                                )?;
                                if let Some(ab) = state.pending_abort {
                                    if ab.target_depth == depth {
                                        state.pending_abort = None;
                                        if ab.abort_block != 0
                                            && ab.abort_block != NodeId::NONE.raw()
                                            && cur_arena.block(BlockId(ab.abort_block)).is_some()
                                        {
                                            if let Some(slot) = values.get_mut(ab.handle_node_idx) {
                                                *slot = ab.value;
                                            }
                                            (prev_block, cur_block, branched) =
                                                (cur_block, BlockId(ab.abort_block), true);
                                            break;
                                        }
                                        state.pop_handlers_for_depth(depth);
                                        return Ok(ab.value);
                                    }
                                    state.pop_handlers_for_depth(depth);
                                    return Ok(ab.value);
                                }
                            } else {
                                values[idx] = state.last_resume.take().unwrap_or(payload);
                            }
                        }
                        OpCode::EffResume => {
                            let resumed = read_val(&values, node.a)?;
                            state.last_resume = Some(resumed);
                            values[idx] = resumed;
                        }
                        OpCode::EffAbort => {
                            let abort_val = read_val(&values, node.a)?;
                            let match_idx = if node.b != 0 && node.b != NodeId::NONE.raw() {
                                state
                                    .effect_handlers
                                    .iter()
                                    .rposition(|f| f.effect_tag == node.b)
                            } else {
                                state.effect_handlers.len().checked_sub(1)
                            };
                            let Some(h_idx) = match_idx else {
                                return Err(VmError::Trap(0xEF02));
                            };
                            let frame = state.effect_handlers[h_idx];
                            state.effect_handlers.truncate(h_idx);
                            if frame.frame_depth == depth {
                                if frame.abort_block != 0
                                    && frame.abort_block != NodeId::NONE.raw()
                                    && cur_arena.block(BlockId(frame.abort_block)).is_some()
                                {
                                    if let Some(slot) = values.get_mut(frame.handle_node_idx) {
                                        *slot = abort_val;
                                    }
                                    (prev_block, cur_block, branched) =
                                        (cur_block, BlockId(frame.abort_block), true);
                                    break;
                                }
                                state.pop_handlers_for_depth(depth);
                                return Ok(abort_val);
                            }
                            state.pending_abort = Some(PendingAbort {
                                target_depth: frame.frame_depth,
                                handle_node_idx: frame.handle_node_idx,
                                abort_block: frame.abort_block,
                                value: abort_val,
                            });
                            state.pop_handlers_for_depth(depth);
                            return Ok(abort_val);
                        }
                        // Explicitly unsupported evidence continuation ops.
                        OpCode::EvidenceGet | OpCode::EvidencePush | OpCode::EvidencePop => {
                            return Err(VmError::UnsupportedOp(op.as_u8()));
                        }
                        OpCode::VecSplat => {
                            let v = read_val(&values, node.a)?;
                            let h = i64::try_from(state.vectors.len())
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            state.vectors.push([v, v, v, v]);
                            values[idx] = h;
                        }
                        OpCode::VecLoad => {
                            let base = u32::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            if !slots.contains_key(&base) {
                                return Err(VmError::Trap(u16::MAX));
                            }
                            let mut lanes = [0i64; 4];
                            for (lane_i, slot_out) in lanes.iter_mut().enumerate() {
                                let off =
                                    u32::try_from(lane_i).map_err(|_| VmError::Trap(u16::MAX))?;
                                let addr = base.checked_add(off).ok_or(VmError::Trap(u16::MAX))?;
                                *slot_out = slots.get(&addr).copied().unwrap_or(0);
                            }
                            let h = i64::try_from(state.vectors.len())
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            state.vectors.push(lanes);
                            values[idx] = h;
                        }
                        OpCode::VecStore => {
                            let base = u32::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let vh = usize::try_from(read_val(&values, node.b)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let lanes = *state.vectors.get(vh).ok_or(VmError::Trap(u16::MAX))?;
                            for (lane_i, lane_val) in lanes.into_iter().enumerate() {
                                let off =
                                    u32::try_from(lane_i).map_err(|_| VmError::Trap(u16::MAX))?;
                                let addr = base.checked_add(off).ok_or(VmError::Trap(u16::MAX))?;
                                slots.insert(addr, lane_val);
                            }
                            values[idx] = 0;
                        }
                        OpCode::VecBinOp => {
                            let lh = usize::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let rh = usize::try_from(read_val(&values, node.b)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let lhs = *state.vectors.get(lh).ok_or(VmError::Trap(u16::MAX))?;
                            let rhs = *state.vectors.get(rh).ok_or(VmError::Trap(u16::MAX))?;
                            let mut out = [0i64; 4];
                            for i in 0..4 {
                                out[i] = match node.c {
                                    0 => lhs[i].checked_add(rhs[i]).ok_or(VmError::IntOverflow)?,
                                    1 => lhs[i].checked_sub(rhs[i]).ok_or(VmError::IntOverflow)?,
                                    2 => lhs[i].checked_mul(rhs[i]).ok_or(VmError::IntOverflow)?,
                                    3 => lhs[i] & rhs[i],
                                    4 => lhs[i] | rhs[i],
                                    5 => lhs[i] ^ rhs[i],
                                    _ => return Err(VmError::UnsupportedOp(op.as_u8())),
                                };
                            }
                            let h = i64::try_from(state.vectors.len())
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            state.vectors.push(out);
                            values[idx] = h;
                        }
                        OpCode::VecReduce => {
                            let vh = usize::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let v = *state.vectors.get(vh).ok_or(VmError::Trap(u16::MAX))?;
                            values[idx] = match node.c {
                                0 => v[0]
                                    .checked_add(v[1])
                                    .and_then(|s| s.checked_add(v[2]))
                                    .and_then(|s| s.checked_add(v[3]))
                                    .ok_or(VmError::IntOverflow)?,
                                1 => v[0].min(v[1]).min(v[2]).min(v[3]),
                                2 => v[0].max(v[1]).max(v[2]).max(v[3]),
                                3 => v[0] ^ v[1] ^ v[2] ^ v[3],
                                _ => return Err(VmError::UnsupportedOp(op.as_u8())),
                            };
                        }
                        OpCode::VecShuffle => {
                            let vh = usize::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            let v = *state.vectors.get(vh).ok_or(VmError::Trap(u16::MAX))?;
                            let mask = node.c;
                            let out = [
                                v[(mask & 0b11) as usize],
                                v[((mask >> 2) & 0b11) as usize],
                                v[((mask >> 4) & 0b11) as usize],
                                v[((mask >> 6) & 0b11) as usize],
                            ];
                            let h = i64::try_from(state.vectors.len())
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            state.vectors.push(out);
                            values[idx] = h;
                        }
                        OpCode::Alloc => {
                            let sz = usize::try_from(node.a.max(1))
                                .map_err(|_| VmError::Trap(ARENA_QUOTA_FAULT))?;
                            state.charge_arena_words(sz)?;
                            let h = i64::try_from(state.aggregates.len())
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            state.aggregates.push(vec![0; sz]);
                            values[idx] = h;
                        }
                        OpCode::FieldAddr => {
                            let agg_id = usize::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                            let fidx = node.b as usize;
                            let agg = state
                                .aggregates
                                .get(agg_id)
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            if fidx >= agg.len() {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                            values[idx] = state.alloc_addr(VmAddrTarget::Agg(agg_id, fidx));
                        }
                        OpCode::IndexAddr => {
                            let base_raw = read_val(&values, node.a)?;
                            let index = usize::try_from(read_val(&values, node.b)?)
                                .map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                            if let Some((buf_id, offset, len, read_only)) =
                                state.decode_slice(base_raw)
                            {
                                if index >= len {
                                    return Err(VmError::Trap(BOUNDS_FAULT));
                                }
                                let elem_off = offset
                                    .checked_add(index)
                                    .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                                let parent_end =
                                    offset.checked_add(len).ok_or(VmError::Trap(BOUNDS_FAULT))?;
                                values[idx] = state.alloc_addr(VmAddrTarget::Buf {
                                    buf_id,
                                    offset: elem_off,
                                    parent_end,
                                    read_only,
                                });
                            } else if let Some(s) = resolve_vm_str_opt(
                                cur_arena,
                                module,
                                &self.sym_table,
                                node.a,
                                base_raw,
                            ) {
                                if index >= s.len() {
                                    return Err(VmError::Trap(BOUNDS_FAULT));
                                }
                                let sym_id = u32::try_from(base_raw)
                                    .map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                                let buf_id = state.intern_str_buffer(sym_id, s)?;
                                values[idx] = state.alloc_addr(VmAddrTarget::Buf {
                                    buf_id,
                                    offset: index,
                                    parent_end: s.len(),
                                    read_only: true,
                                });
                            } else {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                        }
                        OpCode::ArrayNew => {
                            let elems = decode_operands(
                                cur_arena,
                                &values,
                                node,
                                node.a,
                                node.b,
                                &[node.a, node.b, node.c],
                            )?;
                            values[idx] = state.alloc_slice(elems)?;
                        }
                        OpCode::SliceNew => {
                            let base_raw = read_val(&values, node.a)?;
                            let slice_len = usize::try_from(read_val(&values, node.b)?)
                                .map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                            if let Some(VmAddrTarget::Buf {
                                buf_id,
                                offset: off,
                                parent_end,
                                read_only,
                            }) = state.decode_addr(base_raw)
                            {
                                values[idx] = state.alloc_subslice(
                                    buf_id, off, slice_len, parent_end, read_only,
                                )?;
                            } else if let Some((buf_id, off, len, read_only)) =
                                state.decode_slice(base_raw)
                            {
                                let parent_end =
                                    off.checked_add(len).ok_or(VmError::Trap(BOUNDS_FAULT))?;
                                values[idx] = state.alloc_subslice(
                                    buf_id, off, slice_len, parent_end, read_only,
                                )?;
                            } else {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                        }
                        OpCode::SliceLen => {
                            let base_raw = read_val(&values, node.a)?;
                            if let Some((_, _, len, _)) = state.decode_slice(base_raw) {
                                values[idx] =
                                    i64::try_from(len).map_err(|_| VmError::Trap(u16::MAX))?;
                            } else if let Some(s) = resolve_vm_str_opt(
                                cur_arena,
                                module,
                                &self.sym_table,
                                node.a,
                                base_raw,
                            ) {
                                values[idx] =
                                    i64::try_from(s.len()).map_err(|_| VmError::Trap(u16::MAX))?;
                            } else {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                        }
                        OpCode::SliceGet => {
                            let base_raw = read_val(&values, node.a)?;
                            let elem_idx = usize::try_from(read_val(&values, node.b)?)
                                .map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                            if let Some((buf_id, off, len, _)) = state.decode_slice(base_raw) {
                                if elem_idx >= len {
                                    return Err(VmError::Trap(BOUNDS_FAULT));
                                }
                                let pos = off
                                    .checked_add(elem_idx)
                                    .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                                values[idx] = state
                                    .buffers
                                    .get(buf_id)
                                    .and_then(|b| b.get(pos))
                                    .copied()
                                    .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            } else if let Some(s) = resolve_vm_str_opt(
                                cur_arena,
                                module,
                                &self.sym_table,
                                node.a,
                                base_raw,
                            ) {
                                let b = *s
                                    .as_bytes()
                                    .get(elem_idx)
                                    .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                                values[idx] = i64::from(b);
                            } else {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                        }
                        OpCode::SliceSet => {
                            let base_raw = read_val(&values, node.a)?;
                            let elem_idx = usize::try_from(read_val(&values, node.b)?)
                                .map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                            let new_val = read_val(&values, node.c)?;
                            let (buf_id, off, len, read_only) = state
                                .decode_slice(base_raw)
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            if read_only || elem_idx >= len {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                            let pos = off
                                .checked_add(elem_idx)
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            let slot = state
                                .buffers
                                .get_mut(buf_id)
                                .and_then(|b| b.get_mut(pos))
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            *slot = new_val;
                            values[idx] = 0;
                        }
                        OpCode::MemCopy => {
                            let dst_raw = read_val(&values, node.a)?;
                            let src_raw = read_val(&values, node.b)?;
                            let (d_id, d_off, d_len, d_ro) = state
                                .decode_slice(dst_raw)
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            let (s_id, s_off, s_len, _) = state
                                .decode_slice(src_raw)
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            if d_ro {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                            let count = if node.c == 0 || node.c == NodeId::NONE.raw() {
                                d_len.min(s_len)
                            } else {
                                usize::try_from(read_val(&values, node.c)?)
                                    .map_err(|_| VmError::Trap(BOUNDS_FAULT))?
                            };
                            if count > d_len || count > s_len {
                                return Err(VmError::Trap(BOUNDS_FAULT));
                            }
                            let s_end = s_off
                                .checked_add(count)
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            let d_end = d_off
                                .checked_add(count)
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            let copied = state
                                .buffers
                                .get(s_id)
                                .and_then(|b| b.get(s_off..s_end))
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?
                                .to_vec();
                            let dst_slice = state
                                .buffers
                                .get_mut(d_id)
                                .and_then(|b| b.get_mut(d_off..d_end))
                                .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                            dst_slice.copy_from_slice(&copied);
                            values[idx] = 0;
                        }
                        // Explicitly unsupported low-level closure/reuse/indirect-call ops.
                        OpCode::CallIndirect
                        | OpCode::DropReuse
                        | OpCode::ReuseConstruct
                        | OpCode::ClosureNew
                        | OpCode::ClosureEnv => {
                            return Err(VmError::UnsupportedOp(op.as_u8()));
                        }
                    }
                }

                if !branched {
                    // Fallthrough without explicit terminator returns the last computed value.
                    state.pop_handlers_for_depth(depth);
                    return Ok(node_end
                        .checked_sub(1)
                        .and_then(|i| values.get(i).copied())
                        .unwrap_or(0));
                }
            }
        }
    }

    fn dispatch_call(
        &self,
        module: &UpqModule,
        callee_id: u64,
        call_args: &[i64],
        depth: usize,
        state: &mut ExecState,
        mut host: Option<&mut RuntimeHost>,
    ) -> Result<i64, VmError> {
        if let Some(res) = try_exec_special_call(
            &self.gate,
            &self.sym_table,
            &self.rodata,
            module,
            callee_id,
            call_args,
            state,
            host.as_deref_mut(),
        )? {
            return Ok(res);
        }
        let callee_arena = module
            .find_fn_by_id(callee_id)
            .ok_or(VmError::EntryNotFound)?;
        self.exec_fn(module, callee_arena, call_args, depth + 1, state, host)
    }
}

fn resolve_entry(module: &UpqModule) -> Result<&UpqFunctionArena, VmError> {
    match module.entry_fn_id {
        Some(id) => module.find_fn_by_id(id),
        None => module.find_fn_by_name("main"),
    }
    .ok_or(VmError::EntryNotFound)
}

#[inline]
fn lookup_binop(op: OpCode) -> Option<BinOpFn> {
    BINOP_TABLE
        .iter()
        .find_map(|&(code, f)| (code == op).then_some(f))
}

fn try_exec_special_call(
    gate: &CapabilityGate,
    sym_table: &[String],
    rodata: &[u8],
    module: &UpqModule,
    callee_id: u64,
    call_args: &[i64],
    state: &mut ExecState,
    host: Option<&mut RuntimeHost>,
) -> Result<Option<i64>, VmError> {
    if let Some(sig) = module.find_sig_by_id(callee_id) {
        if let Some(intrinsic) = BuiltinIntrinsic::from_name(&sig.name) {
            return exec_builtin(intrinsic, call_args, module, sym_table, rodata, state).map(Some);
        }
        if sig.name.starts_with("std.") {
            check_capability(gate, &sig.name)?;
            if module.find_fn_by_id(callee_id).is_none() {
                return exec_std_host_call(&sig.name, host).map(Some);
            }
        }
    }
    Ok(None)
}

fn exec_std_host_call(name: &str, host: Option<&mut RuntimeHost>) -> Result<i64, VmError> {
    // P0-06 fail-closed: never silently return Ok(0) when no RuntimeHost is attached
    // or when the requested `std.*` host call is unregistered/unauthorized.
    let Some(host) = host else {
        return Err(VmError::CapabilityDenied(format!(
            "host runtime required for std host call `{name}`"
        )));
    };
    match name {
        "std.time.monotonic_ns" | "std.time.now" => {
            let elapsed = host
                .os
                .clock_monotonic_elapsed()
                .map_err(|e| e.to_vm_error())?;
            Ok(i64::try_from(elapsed.as_nanos()).unwrap_or(i64::MAX))
        }
        "std.time.wall_ns" => {
            let nanos = host
                .os
                .clock_wall_unix_nanos()
                .map_err(|e| e.to_vm_error())?;
            Ok(i64::try_from(nanos).unwrap_or(i64::MAX))
        }
        _ => Err(VmError::CapabilityDenied(format!(
            "unregistered or unauthorized std host call `{name}`"
        ))),
    }
}

fn block_span(
    arena: &UpqFunctionArena,
    cur_block: BlockId,
) -> Result<(usize, usize, Option<&[u32]>), VmError> {
    if arena.block_spans.is_empty() {
        return Ok((0, arena.nodes.len(), None));
    }
    let blk = arena.block(cur_block).ok_or(VmError::Trap(u16::MAX))?;
    let start = blk.node_start as usize;
    let end = start
        .checked_add(blk.node_len as usize)
        .filter(|&e| e <= arena.nodes.len())
        .ok_or(VmError::Trap(u16::MAX))?;
    let preds = (blk.pred_len != 0)
        .then(|| arena.ext_slice(blk.pred_start, blk.pred_len))
        .flatten();
    Ok((start, end, preds))
}

#[inline]
fn read_val(values: &[i64], raw_node_id: u32) -> Result<i64, VmError> {
    let id = NodeId(raw_node_id);
    if id.is_none() {
        return Ok(0);
    }
    values
        .get(id.index())
        .copied()
        .ok_or(VmError::Trap(u16::MAX))
}

#[inline]
fn canonical_f64_bits(v: f64) -> i64 {
    let bits = if v.is_nan() {
        VmTypedValue::CANONICAL_QNAN_F64_BITS
    } else {
        v.to_bits()
    };
    i64::from_le_bytes(bits.to_le_bytes())
}

#[inline]
fn decode_f64(raw: i64) -> f64 {
    f64::from_bits(u64::from_le_bytes(raw.to_le_bytes()))
}

fn eval_fcmp(pred: CmpPred, lhs: f64, rhs: f64) -> bool {
    match pred {
        CmpPred::Eq => lhs == rhs,
        CmpPred::Ne => lhs != rhs,
        CmpPred::LtS | CmpPred::LtU => lhs < rhs,
        CmpPred::LeS | CmpPred::LeU => lhs <= rhs,
        CmpPred::GtS | CmpPred::GtU => lhs > rhs,
        CmpPred::GeS | CmpPred::GeU => lhs >= rhs,
    }
}

fn eval_icmp(pred: CmpPred, lhs: i64, rhs: i64) -> bool {
    match pred {
        CmpPred::Eq => lhs == rhs,
        CmpPred::Ne => lhs != rhs,
        CmpPred::LtS => lhs < rhs,
        CmpPred::LeS => lhs <= rhs,
        CmpPred::GtS => lhs > rhs,
        CmpPred::GeS => lhs >= rhs,
        CmpPred::LtU => (lhs as u64) < (rhs as u64),
        CmpPred::LeU => (lhs as u64) <= (rhs as u64),
        CmpPred::GtU => (lhs as u64) > (rhs as u64),
        CmpPred::GeU => (lhs as u64) >= (rhs as u64),
    }
}

fn eval_phi(
    arena: &UpqFunctionArena,
    values: &[i64],
    node: UpqNode,
    prev_block: BlockId,
    preds: Option<&[u32]>,
) -> Result<i64, VmError> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            let slice = arena
                .ext_slice(node.a, node.b)
                .ok_or(VmError::Trap(u16::MAX))?;
            if !slice.len().is_multiple_of(2) {
                return Err(VmError::Trap(u16::MAX));
            }
            let prev_raw = prev_block.raw();
            for pair in slice.as_chunks::<2>().0 {
                if pair[0] == prev_raw {
                    return read_val(values, pair[1]);
                }
            }
            slice
                .get(1)
                .map_or(Ok(0), |&first_val| read_val(values, first_val))
        }
        _ => {
            let inline_slots = [node.a, node.b, node.c];
            if let Some(pred_list) = preds
                && let Some(pos) = pred_list.iter().position(|&p| p == prev_block.raw())
                && let Some(&val_node) = inline_slots.get(pos)
            {
                return read_val(values, val_node);
            }
            let selected = if prev_block.is_none() || prev_block.raw() == 0 {
                node.a
            } else {
                node.b
            };
            read_val(values, selected)
        }
    }
}

fn decode_operands(
    arena: &UpqFunctionArena,
    values: &[i64],
    node: UpqNode,
    ext_off: u32,
    ext_len: u32,
    inline: &[u32],
) -> Result<Vec<i64>, VmError> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice if ext_len == 0 => Ok(Vec::new()),
        OperandEnc::ExtSlice => arena
            .ext_slice(ext_off, ext_len)
            .ok_or(VmError::Trap(u16::MAX))?
            .iter()
            .map(|&id| read_val(values, id))
            .collect(),
        _ => inline
            .iter()
            .copied()
            .filter(|&id| id != NodeId::NONE.raw())
            .map(|id| read_val(values, id))
            .collect(),
    }
}

fn resolve_vm_str_opt<'a>(
    arena: &UpqFunctionArena,
    module: &'a UpqModule,
    sym_table: &'a [String],
    raw_node: u32,
    raw_val: i64,
) -> Option<&'a str> {
    let ty = NodeId(raw_node);
    let is_str = !ty.is_none()
        && arena
            .types
            .get(ty.index())
            .is_some_and(|&t| t == gift_ir::module::TY_STR);
    if !is_str {
        return None;
    }
    let sym_id = u32::try_from(raw_val).ok()?;
    module
        .resolve_str_lit(sym_id)
        .or_else(|| sym_table.get(sym_id as usize).map(String::as_str))
}

fn exec_builtin(
    intrinsic: BuiltinIntrinsic,
    args: &[i64],
    module: &UpqModule,
    sym_table: &[String],
    rodata: &[u8],
    state: &mut ExecState,
) -> Result<i64, VmError> {
    let val = args.first().copied().unwrap_or(0);
    match intrinsic {
        BuiltinIntrinsic::PrintI64 => {
            let _ = writeln!(state.stdout, "{val}");
            Ok(0)
        }
        BuiltinIntrinsic::WriteStdout => {
            let raw = u64::from_le_bytes(val.to_le_bytes());
            let offset = (raw & 0xFFFF_FFFF) as u32;
            let len = (raw >> 32) as u32;
            if !rodata.is_empty() && len > 0 {
                const BOUNDS_FAULT: u16 = 0x0015;
                let start = usize::try_from(offset).map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                let length = usize::try_from(len).map_err(|_| VmError::Trap(BOUNDS_FAULT))?;
                let end = start
                    .checked_add(length)
                    .ok_or(VmError::Trap(BOUNDS_FAULT))?;
                let slice = rodata.get(start..end).ok_or(VmError::Trap(BOUNDS_FAULT))?;
                let text = std::str::from_utf8(slice).map_err(|_| VmError::Trap(u16::MAX))?;
                let _ = writeln!(state.stdout, "{text}");
            } else if let Some(text) = u32::try_from(val)
                .ok()
                .and_then(|sid| module.resolve_str_lit(sid))
            {
                let _ = writeln!(state.stdout, "{text}");
            } else if let Some(text) = usize::try_from(val).ok().and_then(|idx| sym_table.get(idx))
            {
                let _ = writeln!(state.stdout, "{text}");
            } else {
                let _ = write!(state.stdout, "{val}");
            }
            Ok(0)
        }
        BuiltinIntrinsic::Trap => Err(VmError::Trap((val & 0xFFFF) as u16)),
    }
}

fn check_capability(gate: &CapabilityGate, name: &str) -> Result<(), VmError> {
    const ALIASES: &[(&[&str], &str)] = &[
        (
            &["net", "Net", "http", "Http", "tls", "Tls", "sql", "Sql"],
            "std.net",
        ),
        (&["fs", "Fs", "io", "Io"], "std.fs"),
        (&["env", "Env"], "std.env"),
        (&["clock", "Clock", "time", "Time"], "std.time"),
        (&["ai", "Ai"], "std.ai"),
        (&["ffi", "Ffi", "mmio", "Mmio"], "std.mmio"),
        (&["process", "Process", "subproc", "Subproc"], "std.process"),
    ];
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("pure") {
        return Ok(());
    }
    let target: Option<Cow<'_, str>> = if let Some(rest) = trimmed.strip_prefix("std.") {
        Some(format!("std.{}", rest.split('.').next().unwrap_or(rest)).into())
    } else if lookup_std_module(trimmed).is_some() {
        Some(trimmed.into())
    } else {
        ALIASES
            .iter()
            .find_map(|&(names, std_mod)| names.contains(&trimmed).then_some(std_mod.into()))
    };
    match target {
        Some(std_mod) => gate
            .check_module_access(&std_mod)
            .map(|_| ())
            .map_err(VmError::CapabilityDenied),
        None if gate.is_allow_all() => Ok(()),
        None => Err(VmError::CapabilityDenied(format!(
            "unrecognized effect `{trimmed}`"
        ))),
    }
}

#[cfg(test)]
#[path = "vm_p1_tests.rs"]
mod tests_p1;
#[cfg(test)]
#[path = "vm_p2_tests.rs"]
mod tests_p2;
#[cfg(test)]
#[path = "vm_p3_tests.rs"]
mod tests_p3;
#[cfg(test)]
#[path = "vm_p4_tests.rs"]
mod tests_p4;
#[cfg(test)]
#[path = "vm_p5_tests.rs"]
mod tests_p5;
