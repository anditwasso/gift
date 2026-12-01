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
    pub fn run_module(&mut self, module: &UpqModule) -> Result<VmRunResult, VmError> {
        let vm = self.vm.clone();
        vm.run_module_with_host(module, self)
    }

    /// Executes an explicit `fn_def_id` in `module` with this host attached.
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
    pub fn read_i64(&self, handle: ArenaHandle) -> Result<i64, ArenaError> {
        self.arena.read_i64(handle, 0)
    }

    /// Executes `module` on this host and stores its `exit_value` in `self.arena`.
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
}

impl Default for UpqVm {
    fn default() -> Self {
        Self {
            gate: CapabilityGate::deny_all(),
            max_steps: DEFAULT_MAX_STEPS,
        }
    }
}

/// Mutable execution accumulator threaded across frames during a single run.
#[derive(Default)]
struct ExecState {
    stdout: String,
    steps: u64,
    aggregates: Vec<Vec<i64>>,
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

    /// Executes `module`'s entry function (`entry_fn_id`, falling back to `"main"`).
    pub fn run_module(&self, module: &UpqModule) -> Result<VmRunResult, VmError> {
        let entry = resolve_entry(module)?;
        self.run_arena(module, entry, &[], None)
    }

    /// Executes `module`'s entry function with a [`RuntimeHost`] attached for OS effect dispatch.
    pub fn run_module_with_host(
        &self,
        module: &UpqModule,
        host: &mut RuntimeHost,
    ) -> Result<VmRunResult, VmError> {
        let entry = resolve_entry(module)?;
        self.run_arena(module, entry, &[], Some(host))
    }

    /// Executes an explicit function `fn_def_id` in `module` with `args`.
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
                        OpCode::ConstBool => values[idx] = i64::from(node.a != 0),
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
                            let slot_id = u32::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            values[idx] = slots
                                .get(&slot_id)
                                .copied()
                                .ok_or(VmError::Trap(u16::MAX))?;
                        }
                        OpCode::Store => {
                            let slot_id = u32::try_from(read_val(&values, node.a)?)
                                .map_err(|_| VmError::Trap(u16::MAX))?;
                            slots.insert(slot_id, read_val(&values, node.b)?);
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
                            return if node.a == NodeId::NONE.raw() {
                                Ok(0)
                            } else {
                                read_val(&values, node.a)
                            };
                        }
                        other => {
                            let binop =
                                lookup_binop(other).ok_or(VmError::UnsupportedOp(node.op))?;
                            let (lhs, rhs) =
                                (read_val(&values, node.a)?, read_val(&values, node.b)?);
                            values[idx] = binop(lhs, rhs)?;
                        }
                    }
                }

                if !branched {
                    // Fallthrough without explicit terminator returns the last computed value.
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
    module: &UpqModule,
    callee_id: u64,
    call_args: &[i64],
    state: &mut ExecState,
    host: Option<&mut RuntimeHost>,
) -> Result<Option<i64>, VmError> {
    if let Some(sig) = module.find_sig_by_id(callee_id) {
        if let Some(intrinsic) = BuiltinIntrinsic::from_name(&sig.name) {
            return exec_builtin(intrinsic, call_args, state).map(Some);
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
    let Some(host) = host else {
        return Ok(0);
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
        _ => Ok(0),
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

fn exec_builtin(
    intrinsic: BuiltinIntrinsic,
    args: &[i64],
    state: &mut ExecState,
) -> Result<i64, VmError> {
    let val = args.first().copied().unwrap_or(0);
    match intrinsic {
        BuiltinIntrinsic::PrintI64 => {
            let _ = writeln!(state.stdout, "{val}");
            Ok(0)
        }
        BuiltinIntrinsic::WriteStdout => {
            let _ = write!(state.stdout, "{val}");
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
mod tests {
    use super::*;
    use crate::arena::ArenaError;
    use crate::async_sched::{CancelReason, NurseryPolicy, SchedulingMode};
    use crate::os_runtime::{AuditDecision, OsEffectKind};
    use crate::std_registry::CapFlag;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};
    use std::sync::atomic::{AtomicU64, Ordering};

    static SANDBOX_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_sandbox_dir(tag: &str) -> PathBuf {
        let id = SANDBOX_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gift_runtime_host_test_{}_{}_{}",
            tag,
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&dir).expect("create temp sandbox dir");
        dir
    }

    fn meta(enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            enc,
        )
    }

    fn inline_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
        let flags = if op.is_terminator() {
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
        } else {
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
        };
        UpqNode::new(op, meta(OperandEnc::Inline3), flags, a, b, c)
    }

    fn ext_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
        UpqNode::new(op, meta(OperandEnc::ExtSlice), NodeFlags::EMPTY, a, b, c)
    }

    fn sig(fn_def_id: u64, name: &str, param_count: u32) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count,
            param_types: vec![TY_I64; param_count as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    struct Tb(CfgBuilder);

    impl Tb {
        fn new() -> Self {
            Self(CfgBuilder::new())
        }
        fn entry() -> (Self, BlockId) {
            let mut t = Self::new();
            let bb = t.0.new_block();
            t.0.switch_to_block(bb);
            (t, bb)
        }
        fn c(&mut self, val: i64) -> NodeId {
            let n = UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                val as u64,
                0,
            );
            self.0.emit(n, TY_I64, DebugSpan::DUMMY)
        }
        fn i64(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
            self.0
                .emit(inline_node(op, a, b, c), TY_I64, DebugSpan::DUMMY)
        }
        fn bool(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
            self.0
                .emit(inline_node(op, a, b, c), TY_BOOL, DebugSpan::DUMMY)
        }
        fn unit(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
            self.0
                .emit(inline_node(op, a, b, c), TY_UNIT, DebugSpan::DUMMY)
        }
        fn ret(&mut self, raw: u32) {
            self.unit(OpCode::Return, raw, 0, 0);
        }
        fn call_ext(&mut self, fn_id: u64, args: &[u32], is_unit: bool) -> NodeId {
            let (off, len) = self.0.push_ext_operands(args);
            let ty = if is_unit { TY_UNIT } else { TY_I64 };
            self.0.emit(
                ext_node(OpCode::Call, fn_id as u32, off, len),
                ty,
                DebugSpan::DUMMY,
            )
        }
        fn agg(&mut self, op: OpCode, fields: &[u32]) -> NodeId {
            let (off, len) = self.0.push_ext_operands(fields);
            self.0
                .emit(ext_node(op, off, len, 0), TY_UNIT, DebugSpan::DUMMY)
        }
        fn single_mod(self, name: &str, set_entry: bool) -> UpqModule {
            let mut m = UpqModule::new(name);
            m.fn_sigs.push(sig(1, "main", 0));
            m.functions.push(self.0.finish(1, 1));
            if set_entry {
                m.entry_fn_id = Some(1);
            }
            m
        }
    }

    fn one_bb_mod(name: &str, build: impl FnOnce(&mut Tb, BlockId)) -> UpqModule {
        let (mut t, bb) = Tb::entry();
        build(&mut t, bb);
        t.single_mod(name, false)
    }

    #[test]
    fn executes_arithmetic_and_bitwise_operations() {
        // (((10 + 25) - 5) * 4 / 3 % 11) negated, then ((-7 & 0xFF) | 0x100) ^ 0x05 == 508
        let (mut t, _) = Tb::entry();
        let [c10, c25, c5, c4, c3, c11, cmask, cbit, cxor] =
            [10, 25, 5, 4, 3, 11, 0xFF, 0x100, 0x05].map(|v| t.c(v));
        let v = t.i64(OpCode::IAdd, c10.raw(), c25.raw(), 0);
        let v = t.i64(OpCode::ISub, v.raw(), c5.raw(), 0);
        let v = t.i64(OpCode::IMul, v.raw(), c4.raw(), 0);
        let v = t.i64(OpCode::IDivS, v.raw(), c3.raw(), 0);
        let v = t.i64(OpCode::IRemS, v.raw(), c11.raw(), 0);
        let v = t.i64(OpCode::INeg, v.raw(), 0, 0);
        let v = t.i64(OpCode::BitAnd, v.raw(), cmask.raw(), 0);
        let v = t.i64(OpCode::BitOr, v.raw(), cbit.raw(), 0);
        let v = t.i64(OpCode::BitXor, v.raw(), cxor.raw(), 0);
        t.ret(v.raw());

        let mut module = t.single_mod("arith_test", true);
        module.intern_default_types();
        let res = UpqVm::new().run_module(&module).expect("arith run failed");
        assert_eq!(res.exit_value, 508);
        assert!(res.stdout.is_empty());
        assert_eq!(res.steps, 19);
    }

    #[test]
    fn detects_div_by_zero_and_checked_overflow() {
        let vm = UpqVm::new();
        for (name, op, lhs_v, rhs_opt, expected) in [
            ("div0", OpCode::IDivS, 42, Some(0), VmError::DivByZero),
            (
                "ovf_add",
                OpCode::IAdd,
                i64::MAX,
                Some(1),
                VmError::IntOverflow,
            ),
            (
                "ovf_div",
                OpCode::IDivS,
                i64::MIN,
                Some(-1),
                VmError::IntOverflow,
            ),
            (
                "ovf_neg",
                OpCode::INeg,
                i64::MIN,
                None,
                VmError::IntOverflow,
            ),
        ] {
            let m = one_bb_mod(name, |t, _| {
                let lhs = t.c(lhs_v);
                let rhs_raw = rhs_opt.map_or(0, |r| t.c(r).raw());
                let out = t.i64(op, lhs.raw(), rhs_raw, 0);
                t.ret(out.raw());
            });
            assert_eq!(vm.run_module(&m), Err(expected));
        }
    }

    #[test]
    fn executes_branching_and_icmp() {
        // if (7 < 12) then 100 else 200
        let mut t = Tb::new();
        let (entry, then_bb, else_bb) = (t.0.new_block(), t.0.new_block(), t.0.new_block());
        t.0.switch_to_block(entry);
        let (lhs, rhs) = (t.c(7), t.c(12));
        let cmp = t.bool(OpCode::ICmp, lhs.raw(), rhs.raw(), CmpPred::LtS.as_u32());
        t.unit(OpCode::Branch, cmp.raw(), then_bb.raw(), else_bb.raw());
        for (bb, val) in [(then_bb, 100), (else_bb, 200)] {
            t.0.switch_to_block(bb);
            let v = t.c(val);
            t.ret(v.raw());
            t.0.add_edge(entry, bb);
        }
        let res = UpqVm::new()
            .run_module(&t.single_mod("branch_test", true))
            .expect("branch run failed");
        assert_eq!(res.exit_value, 100);
    }

    #[test]
    fn executes_counted_loop_sum_1_to_10() {
        // Sum 1..=10 == 55 using entry -> header -> body -> header, header -> exit.
        let mut t = Tb::new();
        let (entry, header, body, exit) = (
            t.0.new_block(),
            t.0.new_block(),
            t.0.new_block(),
            t.0.new_block(),
        );
        t.0.switch_to_block(entry);
        let [i0, acc0, limit, one] = [1, 0, 10, 1].map(|v| t.c(v));
        t.unit(OpCode::Jump, header.raw(), 0, 0);

        // Pre-computed sequential node IDs: entry (0..5), header (5..9), body (9..12).
        let (acc_next_id, i_next_id) = (NodeId(9), NodeId(10));
        let (pi_off, pi_len) =
            t.0.push_ext_operands(&[entry.raw(), i0.raw(), body.raw(), i_next_id.raw()]);
        let (pa_off, pa_len) =
            t.0.push_ext_operands(&[entry.raw(), acc0.raw(), body.raw(), acc_next_id.raw()]);

        t.0.switch_to_block(header);
        let i_phi = t.0.emit(
            ext_node(OpCode::Phi, pi_off, pi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let acc_phi = t.0.emit(
            ext_node(OpCode::Phi, pa_off, pa_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = t.bool(
            OpCode::ICmp,
            i_phi.raw(),
            limit.raw(),
            CmpPred::LeS.as_u32(),
        );
        t.unit(OpCode::Branch, cond.raw(), body.raw(), exit.raw());

        t.0.switch_to_block(body);
        let acc_next = t.i64(OpCode::IAdd, acc_phi.raw(), i_phi.raw(), 0);
        let i_next = t.i64(OpCode::IAdd, i_phi.raw(), one.raw(), 0);
        assert_eq!(acc_next, acc_next_id);
        assert_eq!(i_next, i_next_id);
        t.unit(OpCode::Jump, header.raw(), 0, 0);

        t.0.switch_to_block(exit);
        t.ret(acc_phi.raw());
        for (from, to) in [
            (entry, header),
            (header, body),
            (header, exit),
            (body, header),
        ] {
            t.0.add_edge(from, to);
        }

        let res = UpqVm::new()
            .run_module(&t.single_mod("loop_sum", true))
            .expect("loop run failed");
        assert_eq!(res.exit_value, 55);
        assert!(res.steps > 50);
    }

    #[test]
    fn executes_recursive_factorial_and_captures_print_i64() {
        const FN_MAIN: u64 = 1;
        const FN_FACT: u64 = 2;
        const FN_PRINT: u64 = 3;

        // fact(n): if n <= 1 { 1 } else { n * fact(n - 1) }
        let mut f = Tb::new();
        let (f_entry, f_base, f_rec) = (f.0.new_block(), f.0.new_block(), f.0.new_block());
        f.0.switch_to_block(f_entry);
        let n = f.i64(OpCode::Param, 0, 0, 0);
        let one = f.c(1);
        let cmp = f.bool(OpCode::ICmp, n.raw(), one.raw(), CmpPred::LeS.as_u32());
        f.unit(OpCode::Branch, cmp.raw(), f_base.raw(), f_rec.raw());
        f.0.switch_to_block(f_base);
        f.ret(one.raw());
        f.0.switch_to_block(f_rec);
        let n_minus_1 = f.i64(OpCode::ISub, n.raw(), one.raw(), 0);
        let sub_res = f.i64(
            OpCode::Call,
            FN_FACT as u32,
            n_minus_1.raw(),
            NodeId::NONE.raw(),
        );
        let prod = f.i64(OpCode::IMul, n.raw(), sub_res.raw(), 0);
        f.ret(prod.raw());

        // main(): r = fact(6); print_i64(r); return r
        let (mut m, _) = Tb::entry();
        let c6 = m.c(6);
        let fact6 = m.call_ext(FN_FACT, &[c6.raw()], false);
        m.call_ext(FN_PRINT, &[fact6.raw()], true);
        m.ret(fact6.raw());

        let mut module = UpqModule::new("recursive_fact");
        module.fn_sigs.extend([
            sig(FN_MAIN, "main", 0),
            sig(FN_FACT, "fact", 1),
            sig(FN_PRINT, "print_i64", 1),
        ]);
        module
            .functions
            .extend([m.0.finish(FN_MAIN, 1), f.0.finish(FN_FACT, 1)]);
        // Deliberately leave entry_fn_id = None to test fallback to "main".
        let res = UpqVm::new()
            .run_module(&module)
            .expect("recursive run failed");
        assert_eq!(res.exit_value, 720);
        assert_eq!(res.stdout, "720\n");
        assert!(res.steps > 20);
    }

    #[test]
    fn enforces_assert_trap_step_limit_and_capability_gate() {
        let vm = UpqVm::new();
        assert_eq!(
            vm.run_module(&one_bb_mod("assert_fail", |t, _| {
                let fls = t.bool(OpCode::ConstBool, 0, 0, 0);
                t.unit(OpCode::Assert, fls.raw(), 7, 0);
                t.ret(NodeId::NONE.raw());
            })),
            Err(VmError::Trap(7))
        );
        assert_eq!(
            vm.run_module(&one_bb_mod("trap42", |t, _| {
                t.unit(OpCode::Trap, 42, 0, 0);
            })),
            Err(VmError::Trap(42))
        );
        assert_eq!(
            UpqVm::new()
                .with_max_steps(32)
                .run_module(&one_bb_mod("inf_loop", |t, bb| {
                    t.unit(OpCode::Jump, bb.raw(), 0, 0);
                })),
            Err(VmError::StepLimitExceeded)
        );
        assert_eq!(
            vm.run_module(&UpqModule::new("empty")),
            Err(VmError::EntryNotFound)
        );

        let mut m5 = one_bb_mod("net_gated", |t, _| {
            let v = t.c(9);
            t.ret(v.raw());
        });
        m5.effect_names.push(String::from("std.net"));
        m5.fn_sigs[0].declared_effects.push(0);
        assert!(matches!(
            vm.run_module(&m5),
            Err(VmError::CapabilityDenied(_))
        ));
        let mut gate = CapabilityGate::deny_all();
        gate.grant(CapFlag::AllowNet);
        assert_eq!(
            UpqVm::new()
                .with_gate(gate)
                .run_module(&m5)
                .expect("granted net run failed")
                .exit_value,
            9
        );

        assert_eq!(
            vm.run_module(&one_bb_mod("unsupported", |t, _| {
                t.i64(OpCode::FAdd, 0, 0, 0);
            })),
            Err(VmError::UnsupportedOp(OpCode::FAdd.as_u8()))
        );
    }

    #[test]
    fn executes_struct_tuple_aggregates_and_both_print_intrinsics() {
        const FN_MAIN: u64 = 1;
        const FN_TRANSFER: u64 = 2;
        const FN_PRINT_SHORT: u64 = 3;
        const FN_PRINT_CANON: u64 = 4;

        // transfer(ledger, amount) -> StructNew(ledger.0 - amount, ledger.1 + amount, ledger.2)
        let (mut tr, _) = Tb::entry();
        let p_ledger = tr.unit(OpCode::Param, 0, 0, 0);
        let p_amt = tr.i64(OpCode::Param, 1, 0, 0);
        let [f_from, f_to, f_tot] =
            [0, 1, 2].map(|i| tr.i64(OpCode::StructProj, p_ledger.raw(), i, 0));
        let next_from = tr.i64(OpCode::ISub, f_from.raw(), p_amt.raw(), 0);
        let next_to = tr.i64(OpCode::IAdd, f_to.raw(), p_amt.raw(), 0);
        let next_struct = tr.agg(
            OpCode::StructNew,
            &[next_from.raw(), next_to.raw(), f_tot.raw()],
        );
        tr.ret(next_struct.raw());

        // main(): initial = StructNew(1000, 250, 1250); settled = transfer(initial, 150);
        // pair = TupleNew(settled.0, settled.1); print_i64(pair.0); __gift_print_i64(pair.1); return pair.1
        let (mut m, _) = Tb::entry();
        let [c1000, c250, c1250, c150] = [1000, 250, 1250, 150].map(|v| m.c(v));
        let initial = m.agg(OpCode::StructNew, &[c1000.raw(), c250.raw(), c1250.raw()]);
        let settled = m.call_ext(FN_TRANSFER, &[initial.raw(), c150.raw()], true);
        let [s_from, s_to] = [0, 1].map(|i| m.i64(OpCode::StructProj, settled.raw(), i, 0));
        let pair = m.agg(OpCode::TupleNew, &[s_from.raw(), s_to.raw()]);
        let [p0, p1] = [0, 1].map(|i| m.i64(OpCode::TupleProj, pair.raw(), i, 0));
        m.call_ext(FN_PRINT_SHORT, &[p0.raw()], true);
        m.call_ext(FN_PRINT_CANON, &[p1.raw()], true);
        m.ret(p1.raw());

        let mut module = UpqModule::new("aggregates_and_print");
        module.fn_sigs.extend([
            sig(FN_MAIN, "main", 0),
            sig(FN_TRANSFER, "transfer", 2),
            sig(FN_PRINT_SHORT, "print_i64", 1),
            sig(FN_PRINT_CANON, "__gift_print_i64", 1),
        ]);
        module
            .functions
            .extend([m.0.finish(FN_MAIN, 1), tr.0.finish(FN_TRANSFER, 1)]);
        module.entry_fn_id = Some(FN_MAIN);

        let res = UpqVm::new()
            .run_module(&module)
            .expect("struct/tuple run failed");
        assert_eq!(res.exit_value, 400);
        assert_eq!(res.stdout, "850\n400\n");
    }

    #[test]
    fn capability_gate_fails_closed_on_unrecognized_effects_and_allows_pure() {
        let vm_deny = UpqVm::new();
        let vm_allow = UpqVm::new().with_gate(CapabilityGate::allow_all());

        // Unrecognized non-empty effect fails closed under deny_all, allowed under allow_all.
        let mut m_unknown = one_bb_mod("unknown_eff", |t, _| {
            let v = t.c(7);
            t.ret(v.raw());
        });
        m_unknown
            .effect_names
            .push(String::from("CustomVaultEffect"));
        m_unknown.fn_sigs[0].declared_effects.push(0);
        assert!(matches!(
            vm_deny.run_module(&m_unknown),
            Err(VmError::CapabilityDenied(_))
        ));
        assert_eq!(vm_allow.run_module(&m_unknown).unwrap().exit_value, 7);

        // Pure and empty effect names are always allowed.
        for eff in ["", "pure", "Pure"] {
            let mut m_pure = one_bb_mod("pure_eff", |t, _| {
                let v = t.c(11);
                t.ret(v.raw());
            });
            m_pure.effect_names.push(String::from(eff));
            m_pure.fn_sigs[0].declared_effects.push(0);
            assert_eq!(vm_deny.run_module(&m_pure).unwrap().exit_value, 11);
        }
    }

    #[test]
    fn tail_call_tco_runs_deep_recursion_in_constant_stack() {
        const FN_MAIN: u64 = 1;
        const FN_SUM_TAIL: u64 = 2;

        // sum_tail(n, acc): if n <= 0 { acc } else { tailcall sum_tail(n - 1, acc + n) }
        let mut f = Tb::new();
        let (entry, base, rec) = (f.0.new_block(), f.0.new_block(), f.0.new_block());
        f.0.switch_to_block(entry);
        let n = f.i64(OpCode::Param, 0, 0, 0);
        let acc = f.i64(OpCode::Param, 1, 0, 0);
        let zero = f.c(0);
        let one = f.c(1);
        let cmp = f.bool(OpCode::ICmp, n.raw(), zero.raw(), CmpPred::LeS.as_u32());
        f.unit(OpCode::Branch, cmp.raw(), base.raw(), rec.raw());
        f.0.switch_to_block(base);
        f.ret(acc.raw());
        f.0.switch_to_block(rec);
        let n_next = f.i64(OpCode::ISub, n.raw(), one.raw(), 0);
        let acc_next = f.i64(OpCode::IAdd, acc.raw(), n.raw(), 0);
        let (off, len) = f.0.push_ext_operands(&[n_next.raw(), acc_next.raw()]);
        f.0.emit(
            ext_node(OpCode::TailCall, FN_SUM_TAIL as u32, off, len),
            TY_I64,
            DebugSpan::DUMMY,
        );

        // main(): sum_tail(2000, 0) -> 2000 * 2001 / 2 = 2_001_000 (depth > MAX_CALL_DEPTH = 1024)
        let (mut m, _) = Tb::entry();
        let c2000 = m.c(2000);
        let c0 = m.c(0);
        let r = m.call_ext(FN_SUM_TAIL, &[c2000.raw(), c0.raw()], false);
        m.ret(r.raw());

        let mut module = UpqModule::new("tco_deep");
        module
            .fn_sigs
            .extend([sig(FN_MAIN, "main", 0), sig(FN_SUM_TAIL, "sum_tail", 2)]);
        module
            .functions
            .extend([m.0.finish(FN_MAIN, 1), f.0.finish(FN_SUM_TAIL, 1)]);
        module.entry_fn_id = Some(FN_MAIN);

        let res = UpqVm::new()
            .run_module(&module)
            .expect("deep tail call failed");
        assert_eq!(res.exit_value, 2_001_000);
    }

    #[test]
    fn ct_select_and_oob_projection_and_invalid_load_trap() {
        let vm = UpqVm::new();

        // Branchless CtSelect for true/false and extreme values.
        for (cond, t_v, f_v, expected) in [
            (1, i64::MIN, i64::MAX, i64::MIN),
            (0, i64::MIN, i64::MAX, i64::MAX),
            (-42, 123, 456, 123),
        ] {
            let m = one_bb_mod("ct_select", |t, _| {
                let c = t.c(cond);
                let tv = t.c(t_v);
                let fv = t.c(f_v);
                let out = t.i64(OpCode::CtSelect, c.raw(), tv.raw(), fv.raw());
                t.ret(out.raw());
            });
            assert_eq!(vm.run_module(&m).unwrap().exit_value, expected);
        }

        // OOB StructProj traps instead of silently returning 0.
        let m_oob_struct = one_bb_mod("oob_struct", |t, _| {
            let v1 = t.c(10);
            let s = t.agg(OpCode::StructNew, &[v1.raw()]);
            let bad = t.i64(OpCode::StructProj, s.raw(), 1, 0);
            t.ret(bad.raw());
        });
        assert_eq!(vm.run_module(&m_oob_struct), Err(VmError::Trap(u16::MAX)));

        // OOB TupleProj traps instead of silently returning 0.
        let m_oob_tuple = one_bb_mod("oob_tuple", |t, _| {
            let v1 = t.c(10);
            let tup = t.agg(OpCode::TupleNew, &[v1.raw()]);
            let bad = t.i64(OpCode::TupleProj, tup.raw(), 5, 0);
            t.ret(bad.raw());
        });
        assert_eq!(vm.run_module(&m_oob_tuple), Err(VmError::Trap(u16::MAX)));

        // Invalid Load on unallocated stack slot traps instead of returning 0.
        let m_bad_load = one_bb_mod("bad_load", |t, _| {
            let bogus_slot = t.c(999);
            let val = t.i64(OpCode::Load, bogus_slot.raw(), 0, 0);
            t.ret(val.raw());
        });
        assert_eq!(vm.run_module(&m_bad_load), Err(VmError::Trap(u16::MAX)));
    }

    #[test]
    fn runtime_host_e2e_fuses_vm_arena_os_io_and_scheduler() {
        const FN_MAIN: u64 = 1;
        const FN_CLOCK: u64 = 2;
        const FN_PRINT: u64 = 3;

        let sandbox = temp_sandbox_dir("e2e");

        // Build a module that queries `std.time.monotonic_ns`, adds 42, prints, and returns it.
        let (mut clk_b, _) = Tb::entry();
        let now_ns = clk_b.call_ext(FN_CLOCK, &[], false);
        let c42 = clk_b.c(42);
        let sum = clk_b.i64(OpCode::IAdd, now_ns.raw(), c42.raw(), 0);
        clk_b.call_ext(FN_PRINT, &[sum.raw()], true);
        clk_b.ret(sum.raw());

        let mut clock_mod = UpqModule::new("clock_bridge");
        clock_mod.effect_names.push(String::from("std.time"));
        let mut main_sig = sig(FN_MAIN, "main", 0);
        main_sig.declared_effects.push(0);
        clock_mod.fn_sigs.extend([
            main_sig,
            sig(FN_CLOCK, "std.time.monotonic_ns", 0),
            sig(FN_PRINT, "print_i64", 1),
        ]);
        clock_mod.functions.push(clk_b.0.finish(FN_MAIN, 1));
        clock_mod.entry_fn_id = Some(FN_MAIN);

        // 1. Fail-closed by default: both VM clock effect and OS fs write are denied.
        let mut denied_host = RuntimeHost::new(&sandbox);
        assert!(matches!(
            denied_host.run_module(&clock_mod),
            Err(VmError::CapabilityDenied(_))
        ));
        let pure_mod = one_bb_mod("pure_val", |t, _| {
            let [a, b] = [19, 23].map(|v| t.c(v));
            let res = t.i64(OpCode::IMul, a.raw(), b.raw(), 0);
            t.ret(res.raw());
        });
        assert!(matches!(
            denied_host.run_module_and_persist(&pure_mod, "blocked.txt"),
            Err(VmError::CapabilityDenied(_))
        ));

        // 2. Grant synchronized capabilities across UpqVm and OsIoHost.
        let caps = OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true)
            .with_clock_monotonic(true);
        let mut host = RuntimeHost::new(&sandbox)
            .with_arena_quota(4096)
            .with_capabilities(caps)
            .with_scheduler_config(SchedulerConfig {
                max_tasks: 16,
                default_fuel_budget: 500,
                scheduling_mode: SchedulingMode::PriorityFifo,
            });

        // 3. Execute UpqVm + OsIoHost bridge and verify audit trail + persisted file.
        let clk_res = host
            .run_module_and_persist(&clock_mod, "reports/clock_run.txt")
            .expect("host clock + persist run failed");
        assert!(clk_res.exit_value >= 42);
        assert_eq!(clk_res.stdout, format!("{}\n", clk_res.exit_value));
        let persisted = host
            .os
            .fs_read_file("reports/clock_run.txt")
            .expect("sandbox read failed");
        assert_eq!(persisted, clk_res.stdout.as_bytes());
        assert!(host.os.audit_log().iter().any(|e| {
            e.effect == OsEffectKind::ClockMonotonic && e.decision == AuditDecision::Allowed
        }));
        assert!(host.os.audit_log().iter().any(|e| {
            e.effect == OsEffectKind::FsWriteFileAtomic && e.decision == AuditDecision::Allowed
        }));

        // 4. Execute UpqVm into GenerationalArena (Secret slot), verify read + zeroize + UAF guard.
        let (arena_res, secret_handle) = host
            .run_module_into_arena(&pure_mod, AllocKind::Secret)
            .expect("run_module_into_arena failed");
        assert_eq!(arena_res.exit_value, 437);
        assert!(host.arena.is_live(secret_handle));
        assert_eq!(host.read_i64(secret_handle), Ok(437));
        host.arena
            .dealloc(secret_handle)
            .expect("secret dealloc failed");
        assert_eq!(host.arena.stats().secret_zeroizations, 1);
        assert_eq!(host.read_i64(secret_handle), Err(ArenaError::UseAfterFree));

        // 5. Execute multiple UpqVm modules inside StructuredScheduler nursery.
        let nursery = host
            .scheduler
            .open_nursery(
                None,
                "wave26_vm_nursery",
                NurseryPolicy::FailFast,
                Some(10_000),
            )
            .expect("open nursery");

        let shift_mod = one_bb_mod("shift_calc", |t, _| {
            let [a, b] = [7, 4].map(|v| t.c(v));
            let s = t.i64(OpCode::Shl, a.raw(), b.raw(), 0);
            t.ret(s.raw());
        });

        let t1 = host
            .spawn_vm_task(
                nursery,
                TaskSpec::new("vm_mul").with_priority(10).with_fuel(200),
                pure_mod,
                None,
                Vec::new(),
            )
            .expect("spawn t1");
        let t2 = host
            .spawn_vm_task(
                nursery,
                TaskSpec::new("vm_shift").with_priority(5).with_fuel(200),
                shift_mod,
                None,
                Vec::new(),
            )
            .expect("spawn t2");

        let nursery_outcome = host.scheduler.join_nursery(nursery).expect("join nursery");
        assert_eq!(nursery_outcome, TaskOutcome::Ok(437));
        assert_eq!(host.scheduler.task_outcome(t1), Some(&TaskOutcome::Ok(437)));
        assert_eq!(host.scheduler.task_outcome(t2), Some(&TaskOutcome::Ok(112)));
        assert_eq!(host.scheduler.active_task_count(), 0);
        assert_ne!(host.scheduler.trace_digest(), 0);

        let _ = std::fs::remove_dir_all(&sandbox);
    }

    #[test]
    fn runtime_host_scheduler_fail_fast_cascades_on_vm_trap() {
        let sandbox = temp_sandbox_dir("fail_fast");
        let mut gate = CapabilityGate::deny_all();
        gate.grant(CapFlag::AllowFs);
        let mut host = RuntimeHost::new(&sandbox).with_capability_gate(gate);
        assert!(host.os.capabilities().fs_read);
        assert!(host.os.capabilities().fs_write);
        assert!(!host.os.capabilities().net_loopback);

        let nursery = host
            .scheduler
            .open_nursery(None, "fail_fast_vm", NurseryPolicy::FailFast, None)
            .expect("open nursery");

        let trap_mod = one_bb_mod("trap_worker", |t, _| {
            t.unit(OpCode::Trap, 99, 0, 0);
        });
        let ok_mod = one_bb_mod("ok_worker", |t, _| {
            let v = t.c(123);
            t.ret(v.raw());
        });

        let t_fail = host
            .spawn_vm_task(
                nursery,
                TaskSpec::new("high_prio_trap").with_priority(20),
                trap_mod,
                None,
                Vec::new(),
            )
            .expect("spawn trap task");
        let t_sibling = host
            .spawn_vm_task(
                nursery,
                TaskSpec::new("low_prio_sibling").with_priority(1),
                ok_mod,
                None,
                Vec::new(),
            )
            .expect("spawn sibling task");

        let outcome = host.scheduler.join_nursery(nursery).expect("join nursery");
        assert_eq!(
            host.scheduler.task_outcome(t_fail),
            Some(&TaskOutcome::Fail(99))
        );
        assert_eq!(
            host.scheduler.task_outcome(t_sibling),
            Some(&TaskOutcome::Cancel(CancelReason::SiblingFailed {
                nursery,
                source: t_fail,
            }))
        );
        assert!(outcome.is_cancel());

        let _ = std::fs::remove_dir_all(&sandbox);
    }
}
