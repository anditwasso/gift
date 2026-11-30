//! In-process deterministic `GPQ-SSA` virtual machine (`UpqVm`) executing
//! [`gift_ir::module::UpqModule`] directly with checked integer arithmetic,
//! step-budget metering, fail-closed capability gating, and captured `stdout`.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::upq::{BlockId, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

use crate::std_registry::{CapabilityGate, lookup_std_module};

/// Hard recursion-depth ceiling preventing host stack overflow on unbounded recursion.
const MAX_CALL_DEPTH: usize = 1024;

/// Default deterministic instruction step budget for [`UpqVm`].
pub const DEFAULT_MAX_STEPS: u64 = 1_000_000;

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
struct ExecState {
    stdout: String,
    steps: u64,
    /// Arena of struct and tuple field vectors indexed by integer handles.
    aggregates: Vec<Vec<i64>>,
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
        let entry_arena = match module.entry_fn_id {
            Some(id) => module.find_fn_by_id(id),
            None => module.find_fn_by_name("main"),
        }
        .ok_or(VmError::EntryNotFound)?;

        let mut state = ExecState {
            stdout: String::new(),
            steps: 0,
            aggregates: Vec::new(),
        };
        let exit_value = self.exec_fn(module, entry_arena, &[], 0, &mut state)?;
        Ok(VmRunResult {
            exit_value,
            stdout: state.stdout,
            steps: state.steps,
        })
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

        let mut state = ExecState {
            stdout: String::new(),
            steps: 0,
            aggregates: Vec::new(),
        };
        let exit_value = self.exec_fn(module, arena, args, 0, &mut state)?;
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
    ) -> Result<i64, VmError> {
        if depth >= MAX_CALL_DEPTH {
            return Err(VmError::StepLimitExceeded);
        }

        // Enforce fail-closed capability gate on any declared effects for this function.
        if let Some(sig) = module.find_sig_by_id(arena.fn_def_id) {
            for &eff_idx in &sig.declared_effects {
                if let Some(eff_name) = module.effect_names.get(eff_idx as usize) {
                    check_capability(&self.gate, eff_name)?;
                }
            }
        }

        if arena.nodes.is_empty() {
            return Ok(0);
        }

        let mut values = vec![0i64; arena.nodes.len()];
        let mut slots: BTreeMap<u32, i64> = BTreeMap::new();
        let mut cur_block = BlockId(0);
        let mut prev_block = BlockId::NONE;

        loop {
            let (node_start, node_end, preds) = if arena.block_spans.is_empty() {
                (0usize, arena.nodes.len(), None)
            } else {
                let blk = arena.block(cur_block).ok_or(VmError::Trap(u16::MAX))?;
                let start = blk.node_start as usize;
                let end = start
                    .checked_add(blk.node_len as usize)
                    .ok_or(VmError::Trap(u16::MAX))?;
                if end > arena.nodes.len() {
                    return Err(VmError::Trap(u16::MAX));
                }
                let pred_slice = if blk.pred_len == 0 {
                    None
                } else {
                    arena.ext_slice(blk.pred_start, blk.pred_len)
                };
                (start, end, pred_slice)
            };

            // Evaluate leading SSA Phi nodes in parallel before committing so
            // mutually-dependent loop-carried Phis observe previous-iteration values.
            let mut cursor = node_start;
            let mut phi_updates: Vec<(usize, i64)> = Vec::new();
            while cursor < node_end {
                let node = arena.nodes[cursor];
                if node.opcode() != Some(OpCode::Phi) {
                    break;
                }
                tick_step(state, self.max_steps)?;
                let phi_val = eval_phi(arena, &values, node, prev_block, preds)?;
                phi_updates.push((cursor, phi_val));
                cursor += 1;
            }
            for (idx, val) in phi_updates {
                values[idx] = val;
            }

            let mut branched = false;
            for idx in cursor..node_end {
                tick_step(state, self.max_steps)?;
                let node = arena.nodes[idx];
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
                    | OpCode::ZoneBridge => {
                        values[idx] = 0;
                    }
                    OpCode::ConstInt => {
                        let val = match node.meta_decoded().operand_enc() {
                            OperandEnc::Imm64 => node.imm64().unwrap_or(0) as i64,
                            _ => i64::from(node.a as i32),
                        };
                        values[idx] = val;
                    }
                    OpCode::ConstBool => {
                        values[idx] = i64::from(node.a != 0);
                    }
                    OpCode::Param => {
                        values[idx] = args.get(node.a as usize).copied().unwrap_or(0);
                    }
                    OpCode::Phi => {
                        values[idx] = eval_phi(arena, &values, node, prev_block, preds)?;
                    }
                    OpCode::IAdd => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs.checked_add(rhs).ok_or(VmError::IntOverflow)?;
                    }
                    OpCode::ISub => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs.checked_sub(rhs).ok_or(VmError::IntOverflow)?;
                    }
                    OpCode::IMul => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs.checked_mul(rhs).ok_or(VmError::IntOverflow)?;
                    }
                    OpCode::IDivS => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        if rhs == 0 {
                            return Err(VmError::DivByZero);
                        }
                        values[idx] = lhs.checked_div(rhs).ok_or(VmError::IntOverflow)?;
                    }
                    OpCode::IDivU => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        if rhs == 0 {
                            return Err(VmError::DivByZero);
                        }
                        values[idx] = ((lhs as u64) / (rhs as u64)) as i64;
                    }
                    OpCode::IRemS => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        if rhs == 0 {
                            return Err(VmError::DivByZero);
                        }
                        values[idx] = lhs.checked_rem(rhs).ok_or(VmError::IntOverflow)?;
                    }
                    OpCode::IRemU => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        if rhs == 0 {
                            return Err(VmError::DivByZero);
                        }
                        values[idx] = ((lhs as u64) % (rhs as u64)) as i64;
                    }
                    OpCode::INeg => {
                        let v = read_val(&values, node.a)?;
                        values[idx] = v.checked_neg().ok_or(VmError::IntOverflow)?;
                    }
                    OpCode::BitAnd => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs & rhs;
                    }
                    OpCode::BitOr => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs | rhs;
                    }
                    OpCode::BitXor => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs ^ rhs;
                    }
                    OpCode::BitNot => {
                        let v = read_val(&values, node.a)?;
                        values[idx] = !v;
                    }
                    OpCode::Shl => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs.wrapping_shl((rhs as u32) & 63);
                    }
                    OpCode::ShrS => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = lhs.wrapping_shr((rhs as u32) & 63);
                    }
                    OpCode::ShrU => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        values[idx] = ((lhs as u64).wrapping_shr((rhs as u32) & 63)) as i64;
                    }
                    OpCode::ICmp => {
                        let lhs = read_val(&values, node.a)?;
                        let rhs = read_val(&values, node.b)?;
                        let pred =
                            CmpPred::from_u32(node.c).ok_or(VmError::UnsupportedOp(node.op))?;
                        let matched = match pred {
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
                        };
                        values[idx] = i64::from(matched);
                    }
                    OpCode::Select | OpCode::CtSelect => {
                        let cond = read_val(&values, node.a)?;
                        let t_val = read_val(&values, node.b)?;
                        let f_val = read_val(&values, node.c)?;
                        values[idx] = if cond != 0 { t_val } else { f_val };
                    }
                    OpCode::StackSlot => {
                        let slot_id = u32::try_from(idx).unwrap_or(0);
                        slots.entry(slot_id).or_insert(0);
                        values[idx] = i64::from(slot_id);
                    }
                    OpCode::Load => {
                        let slot_id = read_val(&values, node.a)? as u32;
                        values[idx] = slots.get(&slot_id).copied().unwrap_or(0);
                    }
                    OpCode::Store => {
                        let slot_id = read_val(&values, node.a)? as u32;
                        let val = read_val(&values, node.b)?;
                        slots.insert(slot_id, val);
                        values[idx] = 0;
                    }
                    OpCode::TupleNew | OpCode::StructNew => {
                        let fields = decode_aggregate_fields(arena, &values, node)?;
                        let handle = i64::try_from(state.aggregates.len())
                            .map_err(|_| VmError::Trap(u16::MAX))?;
                        state.aggregates.push(fields);
                        values[idx] = handle;
                    }
                    OpCode::TupleProj | OpCode::StructProj => {
                        let handle = read_val(&values, node.a)?;
                        let field_idx = node.b as usize;
                        let handle_idx =
                            usize::try_from(handle).map_err(|_| VmError::Trap(u16::MAX))?;
                        let fields = state
                            .aggregates
                            .get(handle_idx)
                            .ok_or(VmError::Trap(u16::MAX))?;
                        values[idx] = fields.get(field_idx).copied().unwrap_or(0);
                    }
                    OpCode::Assert => {
                        let cond = read_val(&values, node.a)?;
                        if cond == 0 {
                            let trap_code = if node.b == 0 || node.b == NodeId::NONE.raw() {
                                1u16
                            } else {
                                (node.b & 0xFFFF) as u16
                            };
                            return Err(VmError::Trap(trap_code));
                        }
                        values[idx] = 0;
                    }
                    OpCode::Trap => {
                        return Err(VmError::Trap((node.a & 0xFFFF) as u16));
                    }
                    OpCode::Unreachable => {
                        return Err(VmError::Trap(u16::MAX));
                    }
                    OpCode::Jump => {
                        prev_block = cur_block;
                        cur_block = BlockId(node.a);
                        branched = true;
                        break;
                    }
                    OpCode::Branch => {
                        let cond = read_val(&values, node.a)?;
                        prev_block = cur_block;
                        cur_block = if cond != 0 {
                            BlockId(node.b)
                        } else {
                            BlockId(node.c)
                        };
                        branched = true;
                        break;
                    }
                    OpCode::Call | OpCode::TailCall => {
                        let (callee_id, call_args) = decode_call(arena, &values, node)?;
                        let ret = self.dispatch_call(module, callee_id, &call_args, depth, state)?;
                        values[idx] = ret;
                        if op == OpCode::TailCall {
                            return Ok(ret);
                        }
                    }
                    OpCode::Return => {
                        let ret = if node.a == NodeId::NONE.raw() {
                            0
                        } else {
                            read_val(&values, node.a)?
                        };
                        return Ok(ret);
                    }
                    _ => return Err(VmError::UnsupportedOp(node.op)),
                }
            }

            if !branched {
                // Fallthrough without explicit terminator returns the last computed value.
                return Ok(node_end
                    .checked_sub(1)
                    .and_then(|last| values.get(last).copied())
                    .unwrap_or(0));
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
    ) -> Result<i64, VmError> {
        if let Some(sig) = module.find_sig_by_id(callee_id) {
            if let Some(intrinsic) = BuiltinIntrinsic::from_name(&sig.name) {
                return exec_builtin(intrinsic, call_args, state);
            }
            if sig.name.starts_with("std.") {
                check_capability(&self.gate, &sig.name)?;
                if module.find_fn_by_id(callee_id).is_none() {
                    return Ok(0);
                }
            }
        }

        let callee_arena = module
            .find_fn_by_id(callee_id)
            .ok_or(VmError::EntryNotFound)?;
        self.exec_fn(module, callee_arena, call_args, depth + 1, state)
    }
}

#[inline]
fn tick_step(state: &mut ExecState, max_steps: u64) -> Result<(), VmError> {
    if state.steps >= max_steps {
        return Err(VmError::StepLimitExceeded);
    }
    state.steps += 1;
    Ok(())
}

#[inline]
fn read_val(values: &[i64], raw_node_id: u32) -> Result<i64, VmError> {
    let id = NodeId(raw_node_id);
    if id.is_none() {
        return Ok(0);
    }
    values.get(id.index()).copied().ok_or(VmError::Trap(u16::MAX))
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
            // Fallback to first incoming edge if entry predecessor is unspecified.
            if let Some(&first_val) = slice.get(1) {
                read_val(values, first_val)
            } else {
                Ok(0)
            }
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

fn decode_aggregate_fields(
    arena: &UpqFunctionArena,
    values: &[i64],
    node: UpqNode,
) -> Result<Vec<i64>, VmError> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            if node.b == 0 {
                return Ok(Vec::new());
            }
            let raw_fields = arena
                .ext_slice(node.a, node.b)
                .ok_or(VmError::Trap(u16::MAX))?;
            let mut fields = Vec::with_capacity(raw_fields.len());
            for &field_node in raw_fields {
                fields.push(read_val(values, field_node)?);
            }
            Ok(fields)
        }
        _ => {
            let mut fields = Vec::new();
            for raw in [node.a, node.b, node.c] {
                if raw != NodeId::NONE.raw() {
                    fields.push(read_val(values, raw)?);
                }
            }
            Ok(fields)
        }
    }
}

fn decode_call(
    arena: &UpqFunctionArena,
    values: &[i64],
    node: UpqNode,
) -> Result<(u64, Vec<i64>), VmError> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            let callee_id = u64::from(node.a);
            if node.c == 0 {
                return Ok((callee_id, Vec::new()));
            }
            let raw_args = arena
                .ext_slice(node.b, node.c)
                .ok_or(VmError::Trap(u16::MAX))?;
            let mut args = Vec::with_capacity(raw_args.len());
            for &arg_node in raw_args {
                args.push(read_val(values, arg_node)?);
            }
            Ok((callee_id, args))
        }
        _ => {
            let callee_id = u64::from(node.a);
            let mut args = Vec::new();
            if node.b != NodeId::NONE.raw() {
                args.push(read_val(values, node.b)?);
            }
            if node.c != NodeId::NONE.raw() {
                args.push(read_val(values, node.c)?);
            }
            Ok((callee_id, args))
        }
    }
}

fn exec_builtin(
    intrinsic: BuiltinIntrinsic,
    call_args: &[i64],
    state: &mut ExecState,
) -> Result<i64, VmError> {
    match intrinsic {
        BuiltinIntrinsic::PrintI64 => {
            let val = call_args.first().copied().unwrap_or(0);
            let _ = writeln!(state.stdout, "{val}");
            Ok(0)
        }
        BuiltinIntrinsic::WriteStdout => {
            let val = call_args.first().copied().unwrap_or(0);
            let _ = write!(state.stdout, "{val}");
            Ok(0)
        }
        BuiltinIntrinsic::Trap => {
            let code = (call_args.first().copied().unwrap_or(0) & 0xFFFF) as u16;
            Err(VmError::Trap(code))
        }
    }
}

fn check_capability(gate: &CapabilityGate, name: &str) -> Result<(), VmError> {
    if let Some(rest) = name.strip_prefix("std.") {
        let mod_segment = rest.split('.').next().unwrap_or(rest);
        let std_mod = format!("std.{mod_segment}");
        gate.check_module_access(&std_mod)
            .map(|_| ())
            .map_err(VmError::CapabilityDenied)
    } else if lookup_std_module(name).is_some() {
        gate.check_module_access(name)
            .map(|_| ())
            .map_err(VmError::CapabilityDenied)
    } else {
        let mapped = match name {
            "net" | "Net" | "http" | "Http" | "tls" | "Tls" | "sql" | "Sql" => Some("std.net"),
            "fs" | "Fs" | "io" | "Io" => Some("std.fs"),
            "env" | "Env" => Some("std.env"),
            "clock" | "Clock" | "time" | "Time" => Some("std.time"),
            "ai" | "Ai" => Some("std.ai"),
            "ffi" | "Ffi" | "mmio" | "Mmio" => Some("std.mmio"),
            "process" | "Process" | "subproc" | "Subproc" => Some("std.process"),
            _ => None,
        };
        if let Some(std_mod) = mapped {
            gate.check_module_access(std_mod)
                .map(|_| ())
                .map_err(VmError::CapabilityDenied)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::std_registry::CapFlag;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

    fn inline_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
        let flags = if op.is_terminator() {
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
        } else {
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
        };
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            flags,
            a,
            b,
            c,
        )
    }

    fn ext_node(op: OpCode, offset: u32, len: u32, aux_c: u32) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::ExtSlice,
            ),
            NodeFlags::EMPTY,
            offset,
            len,
            aux_c,
        )
    }

    fn const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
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

    #[test]
    fn executes_arithmetic_and_bitwise_operations() {
        // Compute: (((10 + 25) - 5) * 4 / 3 % 11) negated, then bitwise ops:
        // ((35 - 5) * 4) = 120; 120 / 3 = 40; 40 % 11 = 7; -7 = -7;
        // ((-7 & 0xFF) | 0x100) ^ 0x05 = (249 | 256) ^ 5 = 505 ^ 5 = 508
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let c10 = b.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let c25 = b.emit(const_i64(25), TY_I64, DebugSpan::DUMMY);
        let c5 = b.emit(const_i64(5), TY_I64, DebugSpan::DUMMY);
        let c4 = b.emit(const_i64(4), TY_I64, DebugSpan::DUMMY);
        let c3 = b.emit(const_i64(3), TY_I64, DebugSpan::DUMMY);
        let c11 = b.emit(const_i64(11), TY_I64, DebugSpan::DUMMY);
        let cmask = b.emit(const_i64(0xFF), TY_I64, DebugSpan::DUMMY);
        let cbit = b.emit(const_i64(0x100), TY_I64, DebugSpan::DUMMY);
        let cxor = b.emit(const_i64(0x05), TY_I64, DebugSpan::DUMMY);

        let add = b.emit(
            inline_node(OpCode::IAdd, c10.raw(), c25.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sub = b.emit(
            inline_node(OpCode::ISub, add.raw(), c5.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let mul = b.emit(
            inline_node(OpCode::IMul, sub.raw(), c4.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let div = b.emit(
            inline_node(OpCode::IDivS, mul.raw(), c3.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let rem = b.emit(
            inline_node(OpCode::IRemS, div.raw(), c11.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let neg = b.emit(
            inline_node(OpCode::INeg, rem.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let band = b.emit(
            inline_node(OpCode::BitAnd, neg.raw(), cmask.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let bor = b.emit(
            inline_node(OpCode::BitOr, band.raw(), cbit.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let bxor = b.emit(
            inline_node(OpCode::BitXor, bor.raw(), cxor.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(
            inline_node(OpCode::Return, bxor.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut module = UpqModule::new("arith_test");
        module.intern_default_types();
        module.fn_sigs.push(sig(1, "main", 0));
        module.functions.push(b.finish(1, 1));
        module.entry_fn_id = Some(1);

        let res = UpqVm::new().run_module(&module).expect("arith run failed");
        assert_eq!(res.exit_value, 508);
        assert!(res.stdout.is_empty());
        assert_eq!(res.steps, 19);
    }

    #[test]
    fn detects_div_by_zero_and_checked_overflow() {
        let vm = UpqVm::new();

        // 1. Division by zero
        let mut b = CfgBuilder::new();
        let bb = b.new_block();
        b.switch_to_block(bb);
        let a = b.emit(const_i64(42), TY_I64, DebugSpan::DUMMY);
        let z = b.emit(const_i64(0), TY_I64, DebugSpan::DUMMY);
        let d = b.emit(
            inline_node(OpCode::IDivS, a.raw(), z.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(inline_node(OpCode::Return, d.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m = UpqModule::new("div0");
        m.fn_sigs.push(sig(1, "main", 0));
        m.functions.push(b.finish(1, 1));
        assert_eq!(vm.run_module(&m), Err(VmError::DivByZero));

        // 2. Signed addition overflow (i64::MAX + 1)
        let mut b2 = CfgBuilder::new();
        let bb2 = b2.new_block();
        b2.switch_to_block(bb2);
        let max = b2.emit(const_i64(i64::MAX), TY_I64, DebugSpan::DUMMY);
        let one = b2.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let ov = b2.emit(
            inline_node(OpCode::IAdd, max.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b2.emit(inline_node(OpCode::Return, ov.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m2 = UpqModule::new("ovf_add");
        m2.fn_sigs.push(sig(1, "main", 0));
        m2.functions.push(b2.finish(1, 1));
        assert_eq!(vm.run_module(&m2), Err(VmError::IntOverflow));

        // 3. Signed division overflow (i64::MIN / -1)
        let mut b3 = CfgBuilder::new();
        let bb3 = b3.new_block();
        b3.switch_to_block(bb3);
        let min = b3.emit(const_i64(i64::MIN), TY_I64, DebugSpan::DUMMY);
        let neg1 = b3.emit(const_i64(-1), TY_I64, DebugSpan::DUMMY);
        let ov3 = b3.emit(
            inline_node(OpCode::IDivS, min.raw(), neg1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b3.emit(inline_node(OpCode::Return, ov3.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m3 = UpqModule::new("ovf_div");
        m3.fn_sigs.push(sig(1, "main", 0));
        m3.functions.push(b3.finish(1, 1));
        assert_eq!(vm.run_module(&m3), Err(VmError::IntOverflow));

        // 4. Signed negation overflow (-i64::MIN)
        let mut b4 = CfgBuilder::new();
        let bb4 = b4.new_block();
        b4.switch_to_block(bb4);
        let min4 = b4.emit(const_i64(i64::MIN), TY_I64, DebugSpan::DUMMY);
        let ov4 = b4.emit(
            inline_node(OpCode::INeg, min4.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b4.emit(inline_node(OpCode::Return, ov4.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m4 = UpqModule::new("ovf_neg");
        m4.fn_sigs.push(sig(1, "main", 0));
        m4.functions.push(b4.finish(1, 1));
        assert_eq!(vm.run_module(&m4), Err(VmError::IntOverflow));
    }

    #[test]
    fn executes_branching_and_icmp() {
        // if (7 < 12) then 100 else 200
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let then_bb = b.new_block();
        let else_bb = b.new_block();

        b.switch_to_block(entry);
        let lhs = b.emit(const_i64(7), TY_I64, DebugSpan::DUMMY);
        let rhs = b.emit(const_i64(12), TY_I64, DebugSpan::DUMMY);
        let cmp = b.emit(
            inline_node(OpCode::ICmp, lhs.raw(), rhs.raw(), CmpPred::LtS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(
            inline_node(OpCode::Branch, cmp.raw(), then_bb.raw(), else_bb.raw()),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        b.switch_to_block(then_bb);
        let v_then = b.emit(const_i64(100), TY_I64, DebugSpan::DUMMY);
        b.emit(
            inline_node(OpCode::Return, v_then.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        b.switch_to_block(else_bb);
        let v_else = b.emit(const_i64(200), TY_I64, DebugSpan::DUMMY);
        b.emit(
            inline_node(OpCode::Return, v_else.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        b.add_edge(entry, then_bb);
        b.add_edge(entry, else_bb);

        let mut module = UpqModule::new("branch_test");
        module.fn_sigs.push(sig(1, "main", 0));
        module.functions.push(b.finish(1, 1));
        module.entry_fn_id = Some(1);

        let res = UpqVm::new().run_module(&module).expect("branch run failed");
        assert_eq!(res.exit_value, 100);
    }

    #[test]
    fn executes_counted_loop_sum_1_to_10() {
        // Sum 1..=10 == 55 using entry -> header -> body -> header, header -> exit.
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let header = b.new_block();
        let body = b.new_block();
        let exit = b.new_block();

        // entry: i0 = 1, acc0 = 0, limit = 10, one = 1, jump header
        b.switch_to_block(entry);
        let i0 = b.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let acc0 = b.emit(const_i64(0), TY_I64, DebugSpan::DUMMY);
        let limit = b.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let one = b.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        b.emit(
            inline_node(OpCode::Jump, header.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        // Pre-compute final node IDs in sequential emission order:
        // entry has 5 nodes (0..5), header has 4 nodes (5..9), body has 3 nodes (9..12).
        // body: acc_next = 9, i_next = 10, jump = 11.
        let acc_next_id = NodeId(9);
        let i_next_id = NodeId(10);

        let (phi_i_off, phi_i_len) =
            b.push_ext_operands(&[entry.raw(), i0.raw(), body.raw(), i_next_id.raw()]);
        let (phi_acc_off, phi_acc_len) =
            b.push_ext_operands(&[entry.raw(), acc0.raw(), body.raw(), acc_next_id.raw()]);

        b.switch_to_block(header);
        let i_phi = b.emit(
            ext_node(OpCode::Phi, phi_i_off, phi_i_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let acc_phi = b.emit(
            ext_node(OpCode::Phi, phi_acc_off, phi_acc_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = b.emit(
            inline_node(OpCode::ICmp, i_phi.raw(), limit.raw(), CmpPred::LeS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(
            inline_node(OpCode::Branch, cond.raw(), body.raw(), exit.raw()),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        b.switch_to_block(body);
        let acc_next = b.emit(
            inline_node(OpCode::IAdd, acc_phi.raw(), i_phi.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let i_next = b.emit(
            inline_node(OpCode::IAdd, i_phi.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        assert_eq!(acc_next, acc_next_id);
        assert_eq!(i_next, i_next_id);
        b.emit(
            inline_node(OpCode::Jump, header.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        b.switch_to_block(exit);
        b.emit(
            inline_node(OpCode::Return, acc_phi.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        b.add_edge(entry, header);
        b.add_edge(header, body);
        b.add_edge(header, exit);
        b.add_edge(body, header);

        let mut module = UpqModule::new("loop_sum");
        module.fn_sigs.push(sig(1, "main", 0));
        module.functions.push(b.finish(1, 1));
        module.entry_fn_id = Some(1);

        let res = UpqVm::new().run_module(&module).expect("loop run failed");
        assert_eq!(res.exit_value, 55);
        assert!(res.steps > 50);
    }

    #[test]
    fn executes_recursive_factorial_and_captures_print_i64() {
        const FN_MAIN: u64 = 1;
        const FN_FACT: u64 = 2;
        const FN_PRINT: u64 = 3;

        // fact(n): if n <= 1 { 1 } else { n * fact(n - 1) }
        let mut fb = CfgBuilder::new();
        let f_entry = fb.new_block();
        let f_base = fb.new_block();
        let f_rec = fb.new_block();

        fb.switch_to_block(f_entry);
        let n = fb.emit(inline_node(OpCode::Param, 0, 0, 0), TY_I64, DebugSpan::DUMMY);
        let one = fb.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let cmp = fb.emit(
            inline_node(OpCode::ICmp, n.raw(), one.raw(), CmpPred::LeS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        fb.emit(
            inline_node(OpCode::Branch, cmp.raw(), f_base.raw(), f_rec.raw()),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        fb.switch_to_block(f_base);
        fb.emit(inline_node(OpCode::Return, one.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);

        fb.switch_to_block(f_rec);
        let n_minus_1 = fb.emit(
            inline_node(OpCode::ISub, n.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sub_res = fb.emit(
            inline_node(OpCode::Call, FN_FACT as u32, n_minus_1.raw(), NodeId::NONE.raw()),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let prod = fb.emit(
            inline_node(OpCode::IMul, n.raw(), sub_res.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        fb.emit(inline_node(OpCode::Return, prod.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);

        // main(): r = fact(6); print_i64(r); return r
        let mut mb = CfgBuilder::new();
        let m_entry = mb.new_block();
        mb.switch_to_block(m_entry);
        let c6 = mb.emit(const_i64(6), TY_I64, DebugSpan::DUMMY);
        let (call_off, call_len) = mb.push_ext_operands(&[c6.raw()]);
        let fact6 = mb.emit(
            ext_node(OpCode::Call, FN_FACT as u32, call_off, call_len),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (pr_off, pr_len) = mb.push_ext_operands(&[fact6.raw()]);
        mb.emit(
            ext_node(OpCode::Call, FN_PRINT as u32, pr_off, pr_len),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        mb.emit(inline_node(OpCode::Return, fact6.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);

        let mut module = UpqModule::new("recursive_fact");
        module.fn_sigs.push(sig(FN_MAIN, "main", 0));
        module.fn_sigs.push(sig(FN_FACT, "fact", 1));
        module.fn_sigs.push(sig(FN_PRINT, "print_i64", 1));
        module.functions.push(mb.finish(FN_MAIN, 1));
        module.functions.push(fb.finish(FN_FACT, 1));
        // Deliberately leave entry_fn_id = None to test fallback to "main".

        let res = UpqVm::new().run_module(&module).expect("recursive run failed");
        assert_eq!(res.exit_value, 720);
        assert_eq!(res.stdout, "720\n");
        assert!(res.steps > 20);
    }

    #[test]
    fn enforces_assert_trap_step_limit_and_capability_gate() {
        // 1. Assert failure traps with code 7.
        let mut b = CfgBuilder::new();
        let bb = b.new_block();
        b.switch_to_block(bb);
        let fls = b.emit(inline_node(OpCode::ConstBool, 0, 0, 0), TY_BOOL, DebugSpan::DUMMY);
        b.emit(inline_node(OpCode::Assert, fls.raw(), 7, 0), TY_UNIT, DebugSpan::DUMMY);
        b.emit(inline_node(OpCode::Return, NodeId::NONE.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m = UpqModule::new("assert_fail");
        m.fn_sigs.push(sig(1, "main", 0));
        m.functions.push(b.finish(1, 1));
        assert_eq!(UpqVm::new().run_module(&m), Err(VmError::Trap(7)));

        // 2. Explicit Trap(42).
        let mut b2 = CfgBuilder::new();
        let bb2 = b2.new_block();
        b2.switch_to_block(bb2);
        b2.emit(inline_node(OpCode::Trap, 42, 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m2 = UpqModule::new("trap42");
        m2.fn_sigs.push(sig(1, "main", 0));
        m2.functions.push(b2.finish(1, 1));
        assert_eq!(UpqVm::new().run_module(&m2), Err(VmError::Trap(42)));

        // 3. Infinite loop trips StepLimitExceeded.
        let mut b3 = CfgBuilder::new();
        let bb3 = b3.new_block();
        b3.switch_to_block(bb3);
        b3.emit(inline_node(OpCode::Jump, bb3.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m3 = UpqModule::new("inf_loop");
        m3.fn_sigs.push(sig(1, "main", 0));
        m3.functions.push(b3.finish(1, 1));
        assert_eq!(
            UpqVm::new().with_max_steps(32).run_module(&m3),
            Err(VmError::StepLimitExceeded)
        );

        // 4. Missing entry function returns EntryNotFound.
        let empty = UpqModule::new("empty");
        assert_eq!(UpqVm::new().run_module(&empty), Err(VmError::EntryNotFound));

        // 5. CapabilityGate fails closed on std.net effect and succeeds when granted.
        let mut b5 = CfgBuilder::new();
        let bb5 = b5.new_block();
        b5.switch_to_block(bb5);
        let ok_val = b5.emit(const_i64(9), TY_I64, DebugSpan::DUMMY);
        b5.emit(inline_node(OpCode::Return, ok_val.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let mut m5 = UpqModule::new("net_gated");
        m5.effect_names.push(String::from("std.net"));
        let mut s5 = sig(1, "main", 0);
        s5.declared_effects.push(0);
        m5.fn_sigs.push(s5);
        m5.functions.push(b5.finish(1, 1));

        let denied = UpqVm::new().run_module(&m5);
        assert!(matches!(denied, Err(VmError::CapabilityDenied(_))));

        let mut gate = CapabilityGate::deny_all();
        gate.grant(CapFlag::AllowNet);
        let allowed = UpqVm::new()
            .with_gate(gate)
            .run_module(&m5)
            .expect("granted net run failed");
        assert_eq!(allowed.exit_value, 9);

        // 6. Unsupported opcode returns UnsupportedOp(op).
        let mut b6 = CfgBuilder::new();
        let bb6 = b6.new_block();
        b6.switch_to_block(bb6);
        b6.emit(inline_node(OpCode::FAdd, 0, 0, 0), TY_I64, DebugSpan::DUMMY);
        let mut m6 = UpqModule::new("unsupported");
        m6.fn_sigs.push(sig(1, "main", 0));
        m6.functions.push(b6.finish(1, 1));
        assert_eq!(
            UpqVm::new().run_module(&m6),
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
        let mut tb = CfgBuilder::new();
        let t_entry = tb.new_block();
        tb.switch_to_block(t_entry);
        let p_ledger = tb.emit(inline_node(OpCode::Param, 0, 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let p_amt = tb.emit(inline_node(OpCode::Param, 1, 0, 0), TY_I64, DebugSpan::DUMMY);
        let f_from = tb.emit(
            inline_node(OpCode::StructProj, p_ledger.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f_to = tb.emit(
            inline_node(OpCode::StructProj, p_ledger.raw(), 1, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f_tot = tb.emit(
            inline_node(OpCode::StructProj, p_ledger.raw(), 2, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let next_from = tb.emit(
            inline_node(OpCode::ISub, f_from.raw(), p_amt.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let next_to = tb.emit(
            inline_node(OpCode::IAdd, f_to.raw(), p_amt.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (st_off, st_len) =
            tb.push_ext_operands(&[next_from.raw(), next_to.raw(), f_tot.raw()]);
        let next_struct = tb.emit(
            ext_node(OpCode::StructNew, st_off, st_len, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        tb.emit(
            inline_node(OpCode::Return, next_struct.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        // main(): initial = StructNew(1000, 250, 1250); settled = transfer(initial, 150);
        // pair = TupleNew(settled.0, settled.1); print_i64(pair.0); __gift_print_i64(pair.1); return pair.1
        let mut mb = CfgBuilder::new();
        let m_entry = mb.new_block();
        mb.switch_to_block(m_entry);
        let c1000 = mb.emit(const_i64(1000), TY_I64, DebugSpan::DUMMY);
        let c250 = mb.emit(const_i64(250), TY_I64, DebugSpan::DUMMY);
        let c1250 = mb.emit(const_i64(1250), TY_I64, DebugSpan::DUMMY);
        let c150 = mb.emit(const_i64(150), TY_I64, DebugSpan::DUMMY);
        let (init_off, init_len) = mb.push_ext_operands(&[c1000.raw(), c250.raw(), c1250.raw()]);
        let initial = mb.emit(
            ext_node(OpCode::StructNew, init_off, init_len, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let (tr_off, tr_len) = mb.push_ext_operands(&[initial.raw(), c150.raw()]);
        let settled = mb.emit(
            ext_node(OpCode::Call, FN_TRANSFER as u32, tr_off, tr_len),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let s_from = mb.emit(
            inline_node(OpCode::StructProj, settled.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let s_to = mb.emit(
            inline_node(OpCode::StructProj, settled.raw(), 1, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (tup_off, tup_len) = mb.push_ext_operands(&[s_from.raw(), s_to.raw()]);
        let pair = mb.emit(
            ext_node(OpCode::TupleNew, tup_off, tup_len, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let p0 = mb.emit(
            inline_node(OpCode::TupleProj, pair.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p1 = mb.emit(
            inline_node(OpCode::TupleProj, pair.raw(), 1, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (pr0_off, pr0_len) = mb.push_ext_operands(&[p0.raw()]);
        mb.emit(
            ext_node(OpCode::Call, FN_PRINT_SHORT as u32, pr0_off, pr0_len),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let (pr1_off, pr1_len) = mb.push_ext_operands(&[p1.raw()]);
        mb.emit(
            ext_node(OpCode::Call, FN_PRINT_CANON as u32, pr1_off, pr1_len),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        mb.emit(
            inline_node(OpCode::Return, p1.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut module = UpqModule::new("aggregates_and_print");
        module.fn_sigs.push(sig(FN_MAIN, "main", 0));
        module.fn_sigs.push(sig(FN_TRANSFER, "transfer", 2));
        module.fn_sigs.push(sig(FN_PRINT_SHORT, "print_i64", 1));
        module.fn_sigs.push(sig(FN_PRINT_CANON, "__gift_print_i64", 1));
        module.functions.push(mb.finish(FN_MAIN, 1));
        module.functions.push(tb.finish(FN_TRANSFER, 1));
        module.entry_fn_id = Some(FN_MAIN);

        let res = UpqVm::new()
            .run_module(&module)
            .expect("struct/tuple run failed");
        assert_eq!(res.exit_value, 400);
        assert_eq!(res.stdout, "850\n400\n");
    }
}
