// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Standalone, pure safe Rust 2024 Gift v1.0 Bytecode Compiler & Fuel-Bounded
//! Deterministic Virtual Machine.
//!
//! Supports:
//!
//!   Mutable `var` local slots (`LoadLocal`, `StoreLocal`)
//!
//!   Bounded `for` loops with exact static `WCF_upper` worst-case fuel analysis
//!
//!   `if` / `else` structured branching (`Jump`, `JumpIfFalse`)
//!
//!   Deterministic `BTreeMap`-backed records (`MakeRecord`, `GetField`)
//!
//!   Tagged enums and tag dispatch (`MakeEnum`, `MatchTag`)
//!
//!   String values (`VmVal::Str`, `LoadStr`) and deterministic equality (`CmpEq`, `CmpNe`)
//!
//!   Boolean logic (`BoolNot`, `BoolAnd`, `BoolOr`)
//!
//!   Checked `i128` arithmetic traps (`CheckedAdd`, `CheckedSub`, `CheckedMul`, `CheckedDiv`, `CheckedMod`)
//!
//!   Deterministic algebraic effect execution (`PerformEffect` + `EffectHandlerTable`)
//!
//!   Strict fuel-bounded execution (`OutOfFuel` containment)

use std::collections::BTreeMap;
use std::fmt;

/// Runtime value in the Gift v1.0 deterministic virtual machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmVal {
    Int(i128),
    Bool(bool),
    Str(String),
    Record(BTreeMap<String, VmVal>),
    Enum { tag: u16, payload: i128 },
}

impl fmt::Display for VmVal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VmVal::Int(v) => write!(f, "{v}"),
            VmVal::Bool(b) => write!(f, "{b}"),
            VmVal::Str(s) => f.write_str(s),
            VmVal::Record(map) => {
                f.write_str("{ ")?;
                for (idx, (k, v)) in map.iter().enumerate() {
                    if idx > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{k}: {v}")?;
                }
                f.write_str(" }")
            }
            VmVal::Enum { tag, payload } => write!(f, "Enum#{tag}({payload})"),
        }
    }
}

/// Bytecode instruction set for the Gift v1.0 stack-based VM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmOp {
    PushInt(i128),
    PushBool(bool),
    LoadStr(String),
    LoadLocal(usize),
    StoreLocal(usize),
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
    CheckedMod,
    BoolNot,
    BoolAnd,
    BoolOr,
    CmpLt,
    CmpEq,
    CmpNe,
    Jump(usize),
    JumpIfFalse(usize),
    MakeRecord(Vec<String>),
    GetField(String),
    MakeEnum(u16),
    MatchTag(u16, usize),
    PerformEffect {
        effect: String,
        op: String,
        arity: usize,
    },
    CallStdIntrinsic {
        module: String,
        func: String,
        arity: usize,
    },
    Halt,
}

/// Append-only deterministic trace entry recorded each time `VmOp::PerformEffect` executes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectTraceEntry {
    pub effect: String,
    pub op: String,
    pub args: Vec<VmVal>,
    pub result: VmVal,
}

/// Deterministic, `#![forbid(unsafe_code)]` effect handler table for `gift-vm`.
///
/// Dispatches explicitly registered `(effect, op)` handlers and records successful
/// calls in order. Evidence tags are metadata and cannot service a runtime call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectHandlerTable {
    pub handlers: BTreeMap<(String, String), VmVal>,
    pub trace: Vec<EffectTraceEntry>,
}

impl EffectHandlerTable {
    /// Creates an empty handler table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a deterministic return value override for `(effect, op)`.
    pub fn register(
        &mut self,
        effect: impl Into<String>,
        op: impl Into<String>,
        return_value: VmVal,
    ) {
        self.handlers
            .insert((effect.into(), op.into()), return_value);
    }

    /// Executes a registered operation and records its arguments and result.
    pub fn invoke(&mut self, effect: &str, op: &str, args: Vec<VmVal>) -> Option<VmVal> {
        let key = (effect.to_owned(), op.to_owned());
        let result = self.handlers.get(&key)?.clone();
        self.trace.push(EffectTraceEntry {
            effect: key.0,
            op: key.1,
            args,
            result: result.clone(),
        });
        Some(result)
    }
}

/// Normalizes an effect name into its canonical `<PascalCase>Effect` trait name,
/// matching `spine_stage6_rust0::effect_trait_name` and
/// `spine_effect_evidence_verifier::expected_effect_trait_name`.
fn canonical_effect_trait_name(effect: &str) -> String {
    let mut pascal = String::with_capacity(effect.len());
    let mut cap_next = true;
    for ch in effect.trim().chars() {
        if ch == '_' || ch == '-' {
            cap_next = true;
        } else if cap_next {
            pascal.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            pascal.push(ch);
        }
    }
    if pascal.ends_with("Effect") {
        pascal
    } else {
        format!("{pascal}Effect")
    }
}

/// Deterministic static capability witness tag for an effect name, matching
/// `spine_effect_evidence_verifier::evidence_tag_for_trait` bit-for-bit.
pub fn default_effect_evidence_tag(effect: &str) -> u64 {
    let trait_name = canonical_effect_trait_name(effect);
    match trait_name.as_str() {
        "DbEffect" => 11,
        "AuditEffect" => 17,
        "NetEffect" => 23,
        "ClockEffect" => 29,
        "CacheEffect" => 31,
        _ => {
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for &b in trait_name.as_bytes() {
                hash ^= u64::from(b);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            (hash % 97) + 3
        }
    }
}

/// Compiled bytecode program with local slot count and exact static worst-case fuel bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledProgram {
    pub ops: Vec<VmOp>,
    pub num_locals: usize,
    pub wcf_upper: u64,
}

/// Deterministic execution result of the fuel-bounded VM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmExecResult {
    Ok { value: VmVal, fuel_used: u64 },
    OutOfFuel,
    ArithmeticOverflow,
    DivisionByZero,
    TypeTrap(String),
}

/// Static metadata for a bounded loop used by exact `WCF_upper` fuel analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BoundedLoopInfo {
    header_pc: usize,
    back_edge_pc: usize,
    exit_pc: usize,
    max_iters: u64,
}

/// Deterministic fuel cost per bytecode instruction.
///
/// Every instruction costs at least 1 fuel unit, guaranteeing strict progress
/// and deterministic termination under any finite `fuel_limit`.
pub fn op_fuel_cost(op: &VmOp) -> u64 {
    match op {
        VmOp::PushInt(_)
        | VmOp::PushBool(_)
        | VmOp::LoadStr(_)
        | VmOp::LoadLocal(_)
        | VmOp::StoreLocal(_)
        | VmOp::CheckedAdd
        | VmOp::CheckedSub
        | VmOp::BoolNot
        | VmOp::BoolAnd
        | VmOp::BoolOr
        | VmOp::CmpLt
        | VmOp::CmpEq
        | VmOp::CmpNe
        | VmOp::Jump(_)
        | VmOp::JumpIfFalse(_)
        | VmOp::MakeEnum(_)
        | VmOp::MatchTag(_, _)
        | VmOp::Halt => 1,
        VmOp::CheckedMul | VmOp::CheckedDiv | VmOp::CheckedMod | VmOp::GetField(_) => 2,
        VmOp::MakeRecord(fields) => 1_u64.saturating_add(fields.len() as u64),
        VmOp::PerformEffect { arity, .. } | VmOp::CallStdIntrinsic { arity, .. } => {
            2_u64.saturating_add(*arity as u64)
        }
    }
}

/// General-purpose bytecode emitter and static `WCF_upper` analyzer.
#[derive(Debug, Clone, Default)]
pub struct ProgramBuilder {
    ops: Vec<VmOp>,
    num_locals: usize,
    bounded_loops: BTreeMap<usize, BoundedLoopInfo>,
}

impl ProgramBuilder {
    /// Creates an empty bytecode program builder.
    pub fn new() -> Self {
        Self {
            ops: Vec::new(),
            num_locals: 0,
            bounded_loops: BTreeMap::new(),
        }
    }

    /// Allocates a new mutable `var` local slot and returns its index.
    pub fn alloc_local(&mut self) -> usize {
        let slot = self.num_locals;
        self.num_locals += 1;
        slot
    }

    /// Returns the instruction index that the next emitted op will occupy.
    pub fn current_pc(&self) -> usize {
        self.ops.len()
    }

    /// Emits a single bytecode instruction and returns its PC index.
    pub fn emit(&mut self, op: VmOp) -> usize {
        let pc = self.ops.len();
        self.ops.push(op);
        pc
    }

    /// Fallibly patches the jump target of an existing `Jump`, `JumpIfFalse`, or `MatchTag` instruction.
    pub fn try_patch_jump(&mut self, instr_idx: usize, target: usize) -> Result<(), String> {
        match self.ops.get_mut(instr_idx) {
            Some(VmOp::Jump(slot)) => {
                *slot = target;
                Ok(())
            }
            Some(VmOp::JumpIfFalse(slot)) => {
                *slot = target;
                Ok(())
            }
            Some(VmOp::MatchTag(_, slot)) => {
                *slot = target;
                Ok(())
            }
            _ => Err(format!(
                "E-VM-PATCH-JUMP: patch_jump called on non-jump instruction at pc {instr_idx}"
            )),
        }
    }

    /// Patches the jump target of an existing `Jump`, `JumpIfFalse`, or `MatchTag` instruction.
    pub fn patch_jump(&mut self, instr_idx: usize, target: usize) {
        let _ = self.try_patch_jump(instr_idx, target);
    }

    /// Registers static iteration bounds for a compiled bounded `for` loop so
    /// `compute_wcf_upper` calculates its exact worst-case fuel consumption.
    pub fn register_bounded_loop(
        &mut self,
        header_pc: usize,
        back_edge_pc: usize,
        exit_pc: usize,
        max_iters: u64,
    ) {
        self.bounded_loops.insert(
            header_pc,
            BoundedLoopInfo {
                header_pc,
                back_edge_pc,
                exit_pc,
                max_iters,
            },
        );
    }

    /// Computes the exact static worst-case fuel upper bound (`WCF_upper`) across
    /// all control-flow paths and registered bounded loops.
    pub fn compute_wcf_upper(&self) -> u64 {
        let mut memo = BTreeMap::new();
        wcf_to_halt(0, &self.ops, &self.bounded_loops, &mut memo)
    }

    /// Finalizes the builder into a `CompiledProgram` with its exact `wcf_upper`.
    pub fn build(self) -> CompiledProgram {
        let wcf_upper = self.compute_wcf_upper();
        CompiledProgram {
            ops: self.ops,
            num_locals: self.num_locals,
            wcf_upper,
        }
    }
}

/// Computes worst-case fuel from `pc` to `Halt` (longest weighted path over the
/// structured CFG with exact unrolling of registered bounded loops).
fn wcf_to_halt(
    pc: usize,
    ops: &[VmOp],
    loops: &BTreeMap<usize, BoundedLoopInfo>,
    memo: &mut BTreeMap<usize, u64>,
) -> u64 {
    if pc >= ops.len() {
        return 0;
    }
    if let Some(&cached) = memo.get(&pc) {
        return cached;
    }

    let total = if let Some(&loop_info) = loops.get(&pc) {
        let iter_cost = wcf_segment(
            loop_info.header_pc,
            loop_info.header_pc,
            loop_info.back_edge_pc,
            loop_info.exit_pc,
            ops,
            loops,
            &mut BTreeMap::new(),
        )
        .unwrap_or(0);
        let exit_check_cost = wcf_header_to_exit(
            loop_info.header_pc,
            loop_info.exit_pc,
            loop_info.back_edge_pc,
            ops,
            &mut BTreeMap::new(),
        )
        .unwrap_or(0);
        let after_cost = if loop_info.exit_pc > pc {
            wcf_to_halt(loop_info.exit_pc, ops, loops, memo)
        } else {
            0
        };
        loop_info
            .max_iters
            .saturating_mul(iter_cost)
            .saturating_add(exit_check_cost)
            .saturating_add(after_cost)
    } else {
        let cost = op_fuel_cost(&ops[pc]);
        match &ops[pc] {
            VmOp::Halt => cost,
            VmOp::Jump(target) => {
                if *target > pc {
                    cost.saturating_add(wcf_to_halt(*target, ops, loops, memo))
                } else {
                    cost
                }
            }
            VmOp::JumpIfFalse(target) | VmOp::MatchTag(_, target) => {
                let fallthrough = wcf_to_halt(pc + 1, ops, loops, memo);
                let taken = if *target > pc {
                    wcf_to_halt(*target, ops, loops, memo)
                } else {
                    0
                };
                cost.saturating_add(fallthrough.max(taken))
            }
            _ => cost.saturating_add(wcf_to_halt(pc + 1, ops, loops, memo)),
        }
    };

    memo.insert(pc, total);
    total
}

/// Computes worst-case fuel for one loop iteration from `pc` to `target_inclusive`,
/// excluding paths that leave the loop via `forbid_pc`.
fn wcf_segment(
    pc: usize,
    current_header_pc: usize,
    target_inclusive: usize,
    forbid_pc: usize,
    ops: &[VmOp],
    loops: &BTreeMap<usize, BoundedLoopInfo>,
    memo: &mut BTreeMap<usize, Option<u64>>,
) -> Option<u64> {
    if pc == forbid_pc || pc >= ops.len() {
        return None;
    }
    if pc == target_inclusive {
        return Some(op_fuel_cost(&ops[pc]));
    }
    if let Some(&cached) = memo.get(&pc) {
        return cached;
    }

    let result = if pc != current_header_pc {
        if let Some(&inner) = loops.get(&pc) {
            let inner_iter = wcf_segment(
                inner.header_pc,
                inner.header_pc,
                inner.back_edge_pc,
                inner.exit_pc,
                ops,
                loops,
                &mut BTreeMap::new(),
            )
            .unwrap_or(0);
            let inner_exit = wcf_header_to_exit(
                inner.header_pc,
                inner.exit_pc,
                inner.back_edge_pc,
                ops,
                &mut BTreeMap::new(),
            )
            .unwrap_or(0);
            let inner_total = inner
                .max_iters
                .saturating_mul(inner_iter)
                .saturating_add(inner_exit);
            if inner.exit_pc > pc {
                wcf_segment(
                    inner.exit_pc,
                    current_header_pc,
                    target_inclusive,
                    forbid_pc,
                    ops,
                    loops,
                    memo,
                )
                .map(|rest| inner_total.saturating_add(rest))
            } else {
                None
            }
        } else {
            wcf_segment_step(
                pc,
                current_header_pc,
                target_inclusive,
                forbid_pc,
                ops,
                loops,
                memo,
            )
        }
    } else {
        wcf_segment_step(
            pc,
            current_header_pc,
            target_inclusive,
            forbid_pc,
            ops,
            loops,
            memo,
        )
    };

    memo.insert(pc, result);
    result
}

fn wcf_segment_step(
    pc: usize,
    current_header_pc: usize,
    target_inclusive: usize,
    forbid_pc: usize,
    ops: &[VmOp],
    loops: &BTreeMap<usize, BoundedLoopInfo>,
    memo: &mut BTreeMap<usize, Option<u64>>,
) -> Option<u64> {
    let cost = op_fuel_cost(&ops[pc]);
    match &ops[pc] {
        VmOp::Halt => None,
        VmOp::Jump(target) => {
            if *target > pc {
                wcf_segment(
                    *target,
                    current_header_pc,
                    target_inclusive,
                    forbid_pc,
                    ops,
                    loops,
                    memo,
                )
                .map(|c| cost.saturating_add(c))
            } else {
                None
            }
        }
        VmOp::JumpIfFalse(target) | VmOp::MatchTag(_, target) => {
            let fallthrough = wcf_segment(
                pc + 1,
                current_header_pc,
                target_inclusive,
                forbid_pc,
                ops,
                loops,
                memo,
            );
            let taken = if *target > pc {
                wcf_segment(
                    *target,
                    current_header_pc,
                    target_inclusive,
                    forbid_pc,
                    ops,
                    loops,
                    memo,
                )
            } else {
                None
            };
            match (fallthrough, taken) {
                (Some(a), Some(b)) => Some(cost.saturating_add(a.max(b))),
                (Some(a), None) | (None, Some(a)) => Some(cost.saturating_add(a)),
                (None, None) => None,
            }
        }
        _ => wcf_segment(
            pc + 1,
            current_header_pc,
            target_inclusive,
            forbid_pc,
            ops,
            loops,
            memo,
        )
        .map(|c| cost.saturating_add(c)),
    }
}

/// Computes worst-case fuel for the final loop termination check from `header_pc`
/// to `exit_pc` (exclusive of `exit_pc`), avoiding `forbid_back_edge`.
fn wcf_header_to_exit(
    pc: usize,
    exit_pc: usize,
    forbid_back_edge: usize,
    ops: &[VmOp],
    memo: &mut BTreeMap<usize, Option<u64>>,
) -> Option<u64> {
    if pc == exit_pc {
        return Some(0);
    }
    if pc == forbid_back_edge || pc >= ops.len() {
        return None;
    }
    if let Some(&cached) = memo.get(&pc) {
        return cached;
    }

    let cost = op_fuel_cost(&ops[pc]);
    let result = match &ops[pc] {
        VmOp::Halt => None,
        VmOp::Jump(target) => {
            if *target > pc {
                wcf_header_to_exit(*target, exit_pc, forbid_back_edge, ops, memo)
                    .map(|c| cost.saturating_add(c))
            } else {
                None
            }
        }
        VmOp::JumpIfFalse(target) | VmOp::MatchTag(_, target) => {
            let fallthrough = wcf_header_to_exit(pc + 1, exit_pc, forbid_back_edge, ops, memo);
            let taken = if *target > pc {
                wcf_header_to_exit(*target, exit_pc, forbid_back_edge, ops, memo)
            } else {
                None
            };
            match (fallthrough, taken) {
                (Some(a), Some(b)) => Some(cost.saturating_add(a.max(b))),
                (Some(a), None) | (None, Some(a)) => Some(cost.saturating_add(a)),
                (None, None) => None,
            }
        }
        _ => wcf_header_to_exit(pc + 1, exit_pc, forbid_back_edge, ops, memo)
            .map(|c| cost.saturating_add(c)),
    };

    memo.insert(pc, result);
    result
}

/// Compiles a Gift v1.0 demonstration program combining:
///
///   Mutable `var` locals (`sum`, `i`, `summary_rec`)
///
///   Bounded `for i in 0..n` loop accumulating `sum = sum + i`
///
///   Record construction `{ total: sum, count: i }` and field access `.total`
///
///   Exact static `wcf_upper` fuel bound
pub fn compile_bounded_loop_and_records_demo(n: i128) -> CompiledProgram {
    let mut b = ProgramBuilder::new();
    let sum_slot = b.alloc_local();
    let i_slot = b.alloc_local();
    let rec_slot = b.alloc_local();

    // var sum = 0; var i = 0;
    b.emit(VmOp::PushInt(0));
    b.emit(VmOp::StoreLocal(sum_slot));
    b.emit(VmOp::PushInt(0));
    b.emit(VmOp::StoreLocal(i_slot));

    // for i in 0..n { sum = sum + i; }
    let header_pc = b.current_pc();
    b.emit(VmOp::LoadLocal(i_slot));
    b.emit(VmOp::PushInt(n));
    b.emit(VmOp::CmpLt);
    let exit_jump_pc = b.emit(VmOp::JumpIfFalse(0));

    b.emit(VmOp::LoadLocal(sum_slot));
    b.emit(VmOp::LoadLocal(i_slot));
    b.emit(VmOp::CheckedAdd);
    b.emit(VmOp::StoreLocal(sum_slot));

    b.emit(VmOp::LoadLocal(i_slot));
    b.emit(VmOp::PushInt(1));
    b.emit(VmOp::CheckedAdd);
    b.emit(VmOp::StoreLocal(i_slot));

    let back_edge_pc = b.emit(VmOp::Jump(header_pc));
    let exit_pc = b.current_pc();
    b.patch_jump(exit_jump_pc, exit_pc);

    let max_iters = if n > 0 {
        u64::try_from(n).unwrap_or(u64::MAX)
    } else {
        0
    };
    b.register_bounded_loop(header_pc, back_edge_pc, exit_pc, max_iters);

    // let summary_rec = { total: sum, count: i };
    // return summary_rec.total;
    b.emit(VmOp::LoadLocal(sum_slot));
    b.emit(VmOp::LoadLocal(i_slot));
    b.emit(VmOp::MakeRecord(vec![
        "total".to_string(),
        "count".to_string(),
    ]));
    b.emit(VmOp::StoreLocal(rec_slot));

    b.emit(VmOp::LoadLocal(rec_slot));
    b.emit(VmOp::GetField("total".to_string()));
    b.emit(VmOp::Halt);

    b.build()
}

fn pop_val(stack: &mut Vec<VmVal>, op_name: &str) -> Result<VmVal, VmExecResult> {
    stack
        .pop()
        .ok_or_else(|| VmExecResult::TypeTrap(format!("stack underflow on {op_name}")))
}

fn pop_int(stack: &mut Vec<VmVal>, op_name: &str) -> Result<i128, VmExecResult> {
    match pop_val(stack, op_name)? {
        VmVal::Int(v) => Ok(v),
        other => Err(VmExecResult::TypeTrap(format!(
            "expected Int on {op_name}, got {other:?}"
        ))),
    }
}

fn pop_bool(stack: &mut Vec<VmVal>, op_name: &str) -> Result<bool, VmExecResult> {
    match pop_val(stack, op_name)? {
        VmVal::Bool(b) => Ok(b),
        other => Err(VmExecResult::TypeTrap(format!(
            "expected Bool on {op_name}, got {other:?}"
        ))),
    }
}

fn vm_vals_equal(lhs: &VmVal, rhs: &VmVal, op_name: &str) -> Result<bool, VmExecResult> {
    match (lhs, rhs) {
        (VmVal::Int(a), VmVal::Int(b)) => Ok(a == b),
        (VmVal::Bool(a), VmVal::Bool(b)) => Ok(a == b),
        (VmVal::Str(a), VmVal::Str(b)) => Ok(a == b),
        (VmVal::Record(a), VmVal::Record(b)) => Ok(a == b),
        (
            VmVal::Enum {
                tag: ta,
                payload: pa,
            },
            VmVal::Enum {
                tag: tb,
                payload: pb,
            },
        ) => Ok(ta == tb && pa == pb),
        _ => Err(VmExecResult::TypeTrap(format!(
            "{op_name} type mismatch: {lhs:?} vs {rhs:?}"
        ))),
    }
}

/// Executes a compiled Gift v1.0 bytecode program under a strict deterministic `fuel_limit`
/// using the default deterministic [`EffectHandlerTable`].
pub fn exec_vm(prog: &CompiledProgram, fuel_limit: u64) -> VmExecResult {
    let mut effects = EffectHandlerTable::default();
    exec_vm_with_effects(prog, fuel_limit, &mut effects)
}

/// Executes a compiled Gift v1.0 bytecode program under a strict deterministic `fuel_limit`
/// with a caller-supplied [`EffectHandlerTable`] for deterministic effect handling and tracing.
pub fn exec_vm_with_effects(
    prog: &CompiledProgram,
    fuel_limit: u64,
    effects: &mut EffectHandlerTable,
) -> VmExecResult {
    let mut steps_executed = 0;
    exec_vm_with_effects_counted(prog, fuel_limit, effects, &mut steps_executed)
}

pub(crate) fn exec_vm_with_effects_counted(
    prog: &CompiledProgram,
    fuel_limit: u64,
    effects: &mut EffectHandlerTable,
    steps_executed: &mut u64,
) -> VmExecResult {
    let mut stack: Vec<VmVal> = Vec::new();
    let mut locals: Vec<VmVal> = vec![VmVal::Int(0); prog.num_locals];
    let mut pc: usize = 0;
    let mut fuel_used: u64 = 0;

    loop {
        let Some(op) = prog.ops.get(pc) else {
            return VmExecResult::TypeTrap(format!(
                "program counter {pc} out of bounds (ops.len() = {})",
                prog.ops.len()
            ));
        };

        let cost = op_fuel_cost(op);
        match fuel_used.checked_add(cost) {
            Some(next) if next <= fuel_limit => fuel_used = next,
            _ => return VmExecResult::OutOfFuel,
        }
        *steps_executed = steps_executed.saturating_add(1);

        match op {
            VmOp::PushInt(v) => {
                stack.push(VmVal::Int(*v));
                pc += 1;
            }
            VmOp::PushBool(b) => {
                stack.push(VmVal::Bool(*b));
                pc += 1;
            }
            VmOp::LoadStr(s) => {
                stack.push(VmVal::Str(s.clone()));
                pc += 1;
            }
            VmOp::LoadLocal(slot) => {
                let Some(val) = locals.get(*slot) else {
                    return VmExecResult::TypeTrap(format!(
                        "LoadLocal slot {slot} out of bounds (num_locals = {})",
                        locals.len()
                    ));
                };
                stack.push(val.clone());
                pc += 1;
            }
            VmOp::StoreLocal(slot) => {
                if *slot >= locals.len() {
                    return VmExecResult::TypeTrap(format!(
                        "StoreLocal slot {slot} out of bounds (num_locals = {})",
                        locals.len()
                    ));
                }
                let val = match pop_val(&mut stack, "StoreLocal") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                locals[*slot] = val;
                pc += 1;
            }
            VmOp::CheckedAdd => {
                let rhs = match pop_int(&mut stack, "CheckedAdd") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_int(&mut stack, "CheckedAdd") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                match lhs.checked_add(rhs) {
                    Some(res) => stack.push(VmVal::Int(res)),
                    None => return VmExecResult::ArithmeticOverflow,
                }
                pc += 1;
            }
            VmOp::CheckedSub => {
                let rhs = match pop_int(&mut stack, "CheckedSub") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_int(&mut stack, "CheckedSub") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                match lhs.checked_sub(rhs) {
                    Some(res) => stack.push(VmVal::Int(res)),
                    None => return VmExecResult::ArithmeticOverflow,
                }
                pc += 1;
            }
            VmOp::CheckedMul => {
                let rhs = match pop_int(&mut stack, "CheckedMul") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_int(&mut stack, "CheckedMul") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                match lhs.checked_mul(rhs) {
                    Some(res) => stack.push(VmVal::Int(res)),
                    None => return VmExecResult::ArithmeticOverflow,
                }
                pc += 1;
            }
            VmOp::CheckedDiv => {
                let rhs = match pop_int(&mut stack, "CheckedDiv") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_int(&mut stack, "CheckedDiv") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                if rhs == 0 {
                    return VmExecResult::DivisionByZero;
                }
                match lhs.checked_div(rhs) {
                    Some(res) => stack.push(VmVal::Int(res)),
                    None => return VmExecResult::ArithmeticOverflow,
                }
                pc += 1;
            }
            VmOp::CheckedMod => {
                let rhs = match pop_int(&mut stack, "CheckedMod") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_int(&mut stack, "CheckedMod") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                if rhs == 0 {
                    return VmExecResult::DivisionByZero;
                }
                match lhs.checked_rem(rhs) {
                    Some(res) => stack.push(VmVal::Int(res)),
                    None => return VmExecResult::ArithmeticOverflow,
                }
                pc += 1;
            }
            VmOp::BoolNot => {
                let val = match pop_bool(&mut stack, "BoolNot") {
                    Ok(b) => b,
                    Err(trap) => return trap,
                };
                stack.push(VmVal::Bool(!val));
                pc += 1;
            }
            VmOp::BoolAnd => {
                let rhs = match pop_bool(&mut stack, "BoolAnd") {
                    Ok(b) => b,
                    Err(trap) => return trap,
                };
                let lhs = match pop_bool(&mut stack, "BoolAnd") {
                    Ok(b) => b,
                    Err(trap) => return trap,
                };
                stack.push(VmVal::Bool(lhs && rhs));
                pc += 1;
            }
            VmOp::BoolOr => {
                let rhs = match pop_bool(&mut stack, "BoolOr") {
                    Ok(b) => b,
                    Err(trap) => return trap,
                };
                let lhs = match pop_bool(&mut stack, "BoolOr") {
                    Ok(b) => b,
                    Err(trap) => return trap,
                };
                stack.push(VmVal::Bool(lhs || rhs));
                pc += 1;
            }
            VmOp::CmpLt => {
                let rhs = match pop_int(&mut stack, "CmpLt") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_int(&mut stack, "CmpLt") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                stack.push(VmVal::Bool(lhs < rhs));
                pc += 1;
            }
            VmOp::CmpEq => {
                let rhs = match pop_val(&mut stack, "CmpEq") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_val(&mut stack, "CmpEq") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let eq = match vm_vals_equal(&lhs, &rhs, "CmpEq") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                stack.push(VmVal::Bool(eq));
                pc += 1;
            }
            VmOp::CmpNe => {
                let rhs = match pop_val(&mut stack, "CmpNe") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let lhs = match pop_val(&mut stack, "CmpNe") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                let eq = match vm_vals_equal(&lhs, &rhs, "CmpNe") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                stack.push(VmVal::Bool(!eq));
                pc += 1;
            }
            VmOp::Jump(target) => {
                pc = *target;
            }
            VmOp::JumpIfFalse(target) => {
                let cond = match pop_bool(&mut stack, "JumpIfFalse") {
                    Ok(b) => b,
                    Err(trap) => return trap,
                };
                if cond {
                    pc += 1;
                } else {
                    pc = *target;
                }
            }
            VmOp::MakeRecord(fields) => {
                let mut map = BTreeMap::new();
                for field_name in fields.iter().rev() {
                    let val = match pop_val(&mut stack, "MakeRecord") {
                        Ok(v) => v,
                        Err(trap) => return trap,
                    };
                    map.insert(field_name.clone(), val);
                }
                stack.push(VmVal::Record(map));
                pc += 1;
            }
            VmOp::GetField(field_name) => {
                let rec = match pop_val(&mut stack, "GetField") {
                    Ok(VmVal::Record(map)) => map,
                    Ok(other) => {
                        return VmExecResult::TypeTrap(format!(
                            "expected Record on GetField('{field_name}'), got {other:?}"
                        ));
                    }
                    Err(trap) => return trap,
                };
                match rec.get(field_name) {
                    Some(v) => stack.push(v.clone()),
                    None => {
                        return VmExecResult::TypeTrap(format!(
                            "missing record field '{field_name}'"
                        ));
                    }
                }
                pc += 1;
            }
            VmOp::MakeEnum(tag) => {
                let payload = match pop_int(&mut stack, "MakeEnum") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                stack.push(VmVal::Enum { tag: *tag, payload });
                pc += 1;
            }
            VmOp::MatchTag(expected_tag, mismatch_target) => match stack.last() {
                Some(VmVal::Enum { tag, payload }) if *tag == *expected_tag => {
                    let unpacked = *payload;
                    stack.pop();
                    stack.push(VmVal::Int(unpacked));
                    pc += 1;
                }
                Some(VmVal::Enum { .. }) => {
                    pc = *mismatch_target;
                }
                Some(other) => {
                    return VmExecResult::TypeTrap(format!(
                        "expected Enum on MatchTag({expected_tag}), got {other:?}"
                    ));
                }
                None => {
                    return VmExecResult::TypeTrap(format!(
                        "stack underflow on MatchTag({expected_tag})"
                    ));
                }
            },
            VmOp::PerformEffect {
                effect,
                op: eff_op,
                arity,
            } => {
                let mut args = Vec::with_capacity(*arity);
                for _ in 0..*arity {
                    match pop_val(&mut stack, "PerformEffect") {
                        Ok(v) => args.push(v),
                        Err(trap) => return trap,
                    }
                }
                args.reverse();
                let Some(res) = effects.invoke(effect, eff_op, args) else {
                    let code = crate::diagnostic_catalog_ssot::ERR_E_EFF_UNHANDLED_EFFECT;
                    return VmExecResult::TypeTrap(format!(
                        "{code}: no registered provider for `{effect}.{eff_op}`"
                    ));
                };
                stack.push(res);
                pc += 1;
            }
            VmOp::CallStdIntrinsic {
                module,
                func,
                arity,
            } => {
                let mut args = Vec::with_capacity(*arity);
                for _ in 0..*arity {
                    match pop_val(&mut stack, "CallStdIntrinsic") {
                        Ok(v) => args.push(v),
                        Err(trap) => return trap,
                    }
                }
                args.reverse();
                let var_fuel = std_intrinsic_var_fuel(module, func, &args);
                match fuel_used.checked_add(var_fuel) {
                    Some(next) if next <= fuel_limit => fuel_used = next,
                    _ => return VmExecResult::OutOfFuel,
                }
                match execute_std_intrinsic(module, func, &args) {
                    Ok(res) => {
                        stack.push(res);
                        pc += 1;
                    }
                    Err(err) => return VmExecResult::TypeTrap(err),
                }
            }
            VmOp::Halt => {
                let value = match pop_val(&mut stack, "Halt") {
                    Ok(v) => v,
                    Err(trap) => return trap,
                };
                return VmExecResult::Ok { value, fuel_used };
            }
        }
    }
}

fn expect_int_arg(args: &[VmVal], idx: usize, ctx: &str) -> Result<i128, String> {
    match args.get(idx) {
        Some(VmVal::Int(v)) => Ok(*v),
        Some(other) => Err(format!(
            "std intrinsic `{ctx}` expected Int at arg {idx}, got {other:?}"
        )),
        None => Err(format!(
            "std intrinsic `{ctx}` missing Int argument at index {idx}"
        )),
    }
}

fn expect_str_arg<'a>(args: &'a [VmVal], idx: usize, ctx: &str) -> Result<&'a str, String> {
    match args.get(idx) {
        Some(VmVal::Str(s)) => Ok(s.as_str()),
        Some(other) => Err(format!(
            "std intrinsic `{ctx}` expected Str at arg {idx}, got {other:?}"
        )),
        None => Err(format!(
            "std intrinsic `{ctx}` missing Str argument at index {idx}"
        )),
    }
}

fn expect_record_int_field(
    map: &BTreeMap<String, VmVal>,
    field: &str,
    ctx: &str,
) -> Result<i128, String> {
    match map.get(field) {
        Some(VmVal::Int(v)) => Ok(*v),
        Some(other) => Err(format!(
            "std intrinsic `{ctx}` expected Int field `{field}`, got {other:?}"
        )),
        None => Err(format!("std intrinsic `{ctx}` missing Int field `{field}`")),
    }
}

fn expect_interval_bounds(val: Option<&VmVal>, ctx: &str) -> Result<(i128, i128), String> {
    match val {
        Some(VmVal::Record(map)) => {
            let lo = expect_record_int_field(map, "lo", ctx)?;
            let hi = expect_record_int_field(map, "hi", ctx)?;
            if lo > hi {
                return Err(format!(
                    "std intrinsic `{ctx}` inverted interval [{lo}, {hi}]"
                ));
            }
            Ok((lo, hi))
        }
        Some(other) => Err(format!(
            "std intrinsic `{ctx}` expected Interval record, got {other:?}"
        )),
        None => Err(format!("std intrinsic `{ctx}` missing Interval argument")),
    }
}

fn make_interval_record(lo: i128, hi: i128) -> VmVal {
    let mut map = BTreeMap::new();
    map.insert("lo".to_string(), VmVal::Int(lo));
    map.insert("hi".to_string(), VmVal::Int(hi));
    VmVal::Record(map)
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn normalize_rational_record(num: i128, den: i128, ctx: &str) -> Result<VmVal, String> {
    if den == 0 {
        return Err(format!(
            "std intrinsic `{ctx}` division by zero denominator"
        ));
    }
    let (n, d) = if den < 0 {
        let neg_n = num
            .checked_neg()
            .ok_or_else(|| format!("std intrinsic `{ctx}` numerator overflow"))?;
        let neg_d = den
            .checked_neg()
            .ok_or_else(|| format!("std intrinsic `{ctx}` denominator overflow"))?;
        (neg_n, neg_d)
    } else {
        (num, den)
    };
    let g = gcd_u128(n.unsigned_abs(), d.unsigned_abs());
    let g_i128 = i128::try_from(g).unwrap_or(1).max(1);
    let mut map = BTreeMap::new();
    map.insert("num".to_string(), VmVal::Int(n / g_i128));
    map.insert("den".to_string(), VmVal::Int(d / g_i128));
    Ok(VmVal::Record(map))
}

fn is_leap_year_pure(year: i128) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month_pure(year: i128, month: i128) -> Result<i128, String> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Ok(31),
        4 | 6 | 9 | 11 => Ok(30),
        2 => Ok(if is_leap_year_pure(year) { 29 } else { 28 }),
        _ => Err(format!("std.datetime.days_in_month: invalid month {month}")),
    }
}

fn is_bidi_control_scalar_pure(cp: i128) -> bool {
    matches!(
        cp,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

fn is_rfc9839_assignable_scalar_pure(cp: i128) -> bool {
    if !(0..=0x10_FFFF).contains(&cp) {
        return false;
    }
    if (0xD800..=0xDFFF).contains(&cp) {
        return false;
    }
    if cp < 0x20 && !matches!(cp, 0x09 | 0x0A | 0x0D) {
        return false;
    }
    if cp == 0x7F || (0x80..=0x9F).contains(&cp) {
        return false;
    }
    if (0xFDD0..=0xFDEF).contains(&cp) {
        return false;
    }
    let low16 = cp & 0xFFFF;
    low16 != 0xFFFE && low16 != 0xFFFF
}

/// Executes a pure, deterministic `std.<mod>.<fn>` intrinsic in the Gift VM.
///
/// Fuel is accounted for by the VM loop via [`op_fuel_cost`] before invocation.
fn vm_val_to_std_val(val: &VmVal) -> gift_vm::stdlib::StdVal {
    match val {
        VmVal::Int(v) => gift_vm::stdlib::StdVal::Int(*v),
        VmVal::Bool(b) => gift_vm::stdlib::StdVal::Bool(*b),
        VmVal::Str(s) => gift_vm::stdlib::StdVal::Str(s.clone()),
        VmVal::Record(map) => gift_vm::stdlib::StdVal::Record(
            map.iter()
                .map(|(k, v)| (k.clone(), vm_val_to_std_val(v)))
                .collect(),
        ),
        VmVal::Enum { tag, payload } => gift_vm::stdlib::StdVal::Enum {
            tag: *tag,
            payload: *payload,
        },
    }
}

fn std_val_to_vm_val(val: gift_vm::stdlib::StdVal) -> VmVal {
    match val {
        gift_vm::stdlib::StdVal::Int(v) => VmVal::Int(v),
        gift_vm::stdlib::StdVal::Bool(b) => VmVal::Bool(b),
        gift_vm::stdlib::StdVal::Str(s) => VmVal::Str(s),
        gift_vm::stdlib::StdVal::Record(map) => VmVal::Record(
            map.into_iter()
                .map(|(k, v)| (k, std_val_to_vm_val(v)))
                .collect(),
        ),
        gift_vm::stdlib::StdVal::Enum { tag, payload } => VmVal::Enum { tag, payload },
    }
}

/// Computes variable-length fuel (`var_fuel`) for a `std.<module>.<func>` call,
/// complementing the fixed `base_fuel = 2 + arity` charged by [`op_fuel_cost`].
pub fn std_intrinsic_var_fuel(module: &str, func: &str, args: &[VmVal]) -> u64 {
    if !gift_vm::stdlib::is_implemented_std_module(module) {
        return 0;
    }
    let std_args: Vec<gift_vm::stdlib::StdVal> = args.iter().map(vm_val_to_std_val).collect();
    gift_vm::stdlib::std_var_fuel(module, func, &std_args)
}

pub fn execute_std_intrinsic(module: &str, func: &str, args: &[VmVal]) -> Result<VmVal, String> {
    match (module, func) {
        // ---- std.datetime ----
        ("std.datetime", "is_leap_year") => {
            let year = expect_int_arg(args, 0, "std.datetime.is_leap_year")?;
            Ok(VmVal::Bool(is_leap_year_pure(year)))
        }
        ("std.datetime", "days_in_month") => {
            let year = expect_int_arg(args, 0, "std.datetime.days_in_month")?;
            let month = expect_int_arg(args, 1, "std.datetime.days_in_month")?;
            Ok(VmVal::Int(days_in_month_pure(year, month)?))
        }
        ("std.datetime", "rfc3339_utc") => {
            let year = expect_int_arg(args, 0, "std.datetime.rfc3339_utc")?;
            let month = expect_int_arg(args, 1, "std.datetime.rfc3339_utc")?;
            let day = expect_int_arg(args, 2, "std.datetime.rfc3339_utc")?;
            let hour = expect_int_arg(args, 3, "std.datetime.rfc3339_utc")?;
            let minute = expect_int_arg(args, 4, "std.datetime.rfc3339_utc")?;
            let second = expect_int_arg(args, 5, "std.datetime.rfc3339_utc")?;
            let nanos = expect_int_arg(args, 6, "std.datetime.rfc3339_utc")?;
            let max_day = days_in_month_pure(year, month)?;
            if !(0..=9999).contains(&year)
                || !(1..=max_day).contains(&day)
                || !(0..=23).contains(&hour)
                || !(0..=59).contains(&minute)
                || !(0..=59).contains(&second)
                || !(0..=999_999_999).contains(&nanos)
            {
                return Err("std.datetime.rfc3339_utc: date/time field out of range".to_string());
            }
            let mut rec = BTreeMap::new();
            rec.insert("year".to_string(), VmVal::Int(year));
            rec.insert("month".to_string(), VmVal::Int(month));
            rec.insert("day".to_string(), VmVal::Int(day));
            rec.insert("hour".to_string(), VmVal::Int(hour));
            rec.insert("minute".to_string(), VmVal::Int(minute));
            rec.insert("second".to_string(), VmVal::Int(second));
            rec.insert("nanos".to_string(), VmVal::Int(nanos));
            Ok(VmVal::Record(rec))
        }

        // ---- std.interval ----
        ("std.interval", "interval_min") => {
            let a = expect_int_arg(args, 0, "std.interval.interval_min")?;
            let b = expect_int_arg(args, 1, "std.interval.interval_min")?;
            Ok(VmVal::Int(a.min(b)))
        }
        ("std.interval", "interval_max") => {
            let a = expect_int_arg(args, 0, "std.interval.interval_max")?;
            let b = expect_int_arg(args, 1, "std.interval.interval_max")?;
            Ok(VmVal::Int(a.max(b)))
        }
        ("std.interval", "interval_singleton") => {
            let v = expect_int_arg(args, 0, "std.interval.interval_singleton")?;
            Ok(make_interval_record(v, v))
        }
        ("std.interval", "interval_new") => {
            let lo = expect_int_arg(args, 0, "std.interval.interval_new")?;
            let hi = expect_int_arg(args, 1, "std.interval.interval_new")?;
            if lo > hi {
                return Err(format!(
                    "std.interval.interval_new: inverted bounds [{lo}, {hi}]"
                ));
            }
            Ok(make_interval_record(lo, hi))
        }
        ("std.interval", "interval_contains") => {
            if args.len() == 3 {
                let lo = expect_int_arg(args, 0, "std.interval.interval_contains")?;
                let hi = expect_int_arg(args, 1, "std.interval.interval_contains")?;
                let val = expect_int_arg(args, 2, "std.interval.interval_contains")?;
                if lo > hi {
                    return Err(format!(
                        "std.interval.interval_contains: inverted bounds [{lo}, {hi}]"
                    ));
                }
                Ok(VmVal::Bool(val >= lo && val <= hi))
            } else {
                let (lo, hi) =
                    expect_interval_bounds(args.first(), "std.interval.interval_contains")?;
                let val = expect_int_arg(args, 1, "std.interval.interval_contains")?;
                Ok(VmVal::Bool(val >= lo && val <= hi))
            }
        }
        ("std.interval", "interval_add") => {
            let (a_lo, a_hi) = expect_interval_bounds(args.first(), "std.interval.interval_add")?;
            let (b_lo, b_hi) = expect_interval_bounds(args.get(1), "std.interval.interval_add")?;
            let lo = a_lo
                .checked_add(b_lo)
                .ok_or_else(|| "std.interval.interval_add: lower bound overflow".to_string())?;
            let hi = a_hi
                .checked_add(b_hi)
                .ok_or_else(|| "std.interval.interval_add: upper bound overflow".to_string())?;
            Ok(make_interval_record(lo, hi))
        }
        ("std.interval", "interval_sub") => {
            let (a_lo, a_hi) = expect_interval_bounds(args.first(), "std.interval.interval_sub")?;
            let (b_lo, b_hi) = expect_interval_bounds(args.get(1), "std.interval.interval_sub")?;
            let lo = a_lo
                .checked_sub(b_hi)
                .ok_or_else(|| "std.interval.interval_sub: lower bound overflow".to_string())?;
            let hi = a_hi
                .checked_sub(b_lo)
                .ok_or_else(|| "std.interval.interval_sub: upper bound overflow".to_string())?;
            Ok(make_interval_record(lo, hi))
        }
        ("std.interval", "interval_hull") => {
            let (a_lo, a_hi) = expect_interval_bounds(args.first(), "std.interval.interval_hull")?;
            let (b_lo, b_hi) = expect_interval_bounds(args.get(1), "std.interval.interval_hull")?;
            Ok(make_interval_record(a_lo.min(b_lo), a_hi.max(b_hi)))
        }
        ("std.interval", "interval_intersect") => {
            let (a_lo, a_hi) =
                expect_interval_bounds(args.first(), "std.interval.interval_intersect")?;
            let (b_lo, b_hi) =
                expect_interval_bounds(args.get(1), "std.interval.interval_intersect")?;
            let lo = a_lo.max(b_lo);
            let hi = a_hi.min(b_hi);
            if lo > hi {
                return Err("std.interval.interval_intersect: disjoint intervals".to_string());
            }
            Ok(make_interval_record(lo, hi))
        }

        // ---- std.uri ----
        ("std.uri", "is_valid_uri_port") => {
            let port = expect_int_arg(args, 0, "std.uri.is_valid_uri_port")?;
            Ok(VmVal::Bool((1..=65_535).contains(&port)))
        }
        ("std.uri", "is_https") => {
            let scheme = expect_str_arg(args, 0, "std.uri.is_https")?;
            Ok(VmVal::Bool(scheme.eq_ignore_ascii_case("https")))
        }

        // ---- std.unicode_guard ----
        ("std.unicode_guard", "is_bidi_control_scalar") => {
            let cp = expect_int_arg(args, 0, "std.unicode_guard.is_bidi_control_scalar")?;
            Ok(VmVal::Bool(is_bidi_control_scalar_pure(cp)))
        }
        ("std.unicode_guard", "is_rfc9839_assignable_scalar") => {
            let cp = expect_int_arg(args, 0, "std.unicode_guard.is_rfc9839_assignable_scalar")?;
            Ok(VmVal::Bool(is_rfc9839_assignable_scalar_pure(cp)))
        }
        ("std.unicode_guard", "validate_safe_scalar") => {
            let cp = expect_int_arg(args, 0, "std.unicode_guard.validate_safe_scalar")?;
            if is_bidi_control_scalar_pure(cp) || !is_rfc9839_assignable_scalar_pure(cp) {
                return Err(format!(
                    "std.unicode_guard.validate_safe_scalar: rejected code point U+{cp:04X}"
                ));
            }
            Ok(VmVal::Int(cp))
        }

        // ---- std.csv ----
        ("std.csv", "default_csv_budget") => {
            let mut rec = BTreeMap::new();
            rec.insert("max_columns".to_string(), VmVal::Int(1024));
            rec.insert("max_field_bytes".to_string(), VmVal::Int(1 << 16));
            rec.insert("max_rows".to_string(), VmVal::Int(100_000));
            Ok(VmVal::Record(rec))
        }
        ("std.csv", "validate_csv_columns") => {
            let expected = expect_int_arg(args, 0, "std.csv.validate_csv_columns")?;
            let actual = expect_int_arg(args, 1, "std.csv.validate_csv_columns")?;
            let max_cols = if args.len() >= 3 {
                expect_int_arg(args, 2, "std.csv.validate_csv_columns")?
            } else {
                1024
            };
            Ok(VmVal::Bool(
                expected > 0 && actual == expected && actual <= max_cols,
            ))
        }

        // ---- std.json_patch ----
        ("std.json_patch", "is_valid_pointer_depth") => {
            let depth = expect_int_arg(args, 0, "std.json_patch.is_valid_pointer_depth")?;
            let max_depth = expect_int_arg(args, 1, "std.json_patch.is_valid_pointer_depth")?;
            Ok(VmVal::Bool(
                depth >= 0 && max_depth > 0 && depth <= max_depth,
            ))
        }
        ("std.json_patch", "check_pointer_depth") => {
            let depth = expect_int_arg(args, 0, "std.json_patch.check_pointer_depth")?;
            let max_depth = expect_int_arg(args, 1, "std.json_patch.check_pointer_depth")?;
            if depth >= 0 && max_depth > 0 && depth <= max_depth {
                Ok(VmVal::Int(depth))
            } else {
                Err(format!(
                    "std.json_patch.check_pointer_depth: depth {depth} exceeds max {max_depth}"
                ))
            }
        }

        // ---- std.trace ----
        ("std.trace", "is_sampled_flag") => {
            let flags = expect_int_arg(args, 0, "std.trace.is_sampled_flag")?;
            Ok(VmVal::Bool((0..=255).contains(&flags) && (flags & 1) == 1))
        }

        // ---- std.http_link ----
        ("std.http_link", "is_valid_template_depth") => {
            let depth = expect_int_arg(args, 0, "std.http_link.is_valid_template_depth")?;
            let max_depth = expect_int_arg(args, 1, "std.http_link.is_valid_template_depth")?;
            Ok(VmVal::Bool(
                depth >= 0 && max_depth > 0 && depth <= max_depth,
            ))
        }

        // ---- std.cloudevents ----
        ("std.cloudevents", "is_supported_specversion") => {
            let ver = expect_str_arg(args, 0, "std.cloudevents.is_supported_specversion")?;
            Ok(VmVal::Bool(ver == "1.0"))
        }

        // ---- std.money ----
        ("std.money", "currency_minor_unit_exponent") => {
            let code = expect_str_arg(args, 0, "std.money.currency_minor_unit_exponent")?;
            let exp = match code {
                "JPY" => 0,
                "KWD" | "BHD" => 3,
                "USD" | "EUR" | "GBP" | "CNY" | "CHF" | "SGD" | "HKD" | "CAD" | "AUD" => 2,
                _ => {
                    return Err(format!(
                        "std.money.currency_minor_unit_exponent: unsupported currency `{code}`"
                    ));
                }
            };
            Ok(VmVal::Int(exp))
        }
        ("std.money", "money_add") => {
            let (Some(VmVal::Record(lhs)), Some(VmVal::Record(rhs))) = (args.first(), args.get(1))
            else {
                return Err("std.money.money_add: expected two Money records".to_string());
            };
            if lhs.get("currency") != rhs.get("currency") {
                return Err("std.money.money_add: currency mismatch".to_string());
            }
            let a = expect_record_int_field(lhs, "amount_minor", "std.money.money_add")?;
            let b = expect_record_int_field(rhs, "amount_minor", "std.money.money_add")?;
            let sum = a
                .checked_add(b)
                .ok_or_else(|| "std.money.money_add: integer overflow".to_string())?;
            let mut out = lhs.clone();
            out.insert("amount_minor".to_string(), VmVal::Int(sum));
            Ok(VmVal::Record(out))
        }

        // ---- std.rational ----
        ("std.rational", "rational_new") => {
            let num = expect_int_arg(args, 0, "std.rational.rational_new")?;
            let den = expect_int_arg(args, 1, "std.rational.rational_new")?;
            normalize_rational_record(num, den, "std.rational.rational_new")
        }
        ("std.rational", "rational_add") => {
            let (Some(VmVal::Record(a)), Some(VmVal::Record(b))) = (args.first(), args.get(1))
            else {
                return Err("std.rational.rational_add: expected two Rational records".to_string());
            };
            let an = expect_record_int_field(a, "num", "std.rational.rational_add")?;
            let ad = expect_record_int_field(a, "den", "std.rational.rational_add")?;
            let bn = expect_record_int_field(b, "num", "std.rational.rational_add")?;
            let bd = expect_record_int_field(b, "den", "std.rational.rational_add")?;
            let lhs = an
                .checked_mul(bd)
                .ok_or_else(|| "std.rational.rational_add: overflow".to_string())?;
            let rhs = bn
                .checked_mul(ad)
                .ok_or_else(|| "std.rational.rational_add: overflow".to_string())?;
            let num = lhs
                .checked_add(rhs)
                .ok_or_else(|| "std.rational.rational_add: overflow".to_string())?;
            let den = ad
                .checked_mul(bd)
                .ok_or_else(|| "std.rational.rational_add: overflow".to_string())?;
            normalize_rational_record(num, den, "std.rational.rational_add")
        }
        ("std.rational", "rational_mul") => {
            let (Some(VmVal::Record(a)), Some(VmVal::Record(b))) = (args.first(), args.get(1))
            else {
                return Err("std.rational.rational_mul: expected two Rational records".to_string());
            };
            let an = expect_record_int_field(a, "num", "std.rational.rational_mul")?;
            let ad = expect_record_int_field(a, "den", "std.rational.rational_mul")?;
            let bn = expect_record_int_field(b, "num", "std.rational.rational_mul")?;
            let bd = expect_record_int_field(b, "den", "std.rational.rational_mul")?;
            let num = an
                .checked_mul(bn)
                .ok_or_else(|| "std.rational.rational_mul: overflow".to_string())?;
            let den = ad
                .checked_mul(bd)
                .ok_or_else(|| "std.rational.rational_mul: overflow".to_string())?;
            normalize_rational_record(num, den, "std.rational.rational_mul")
        }

        // ---- std.semver ----
        ("std.semver", "is_stable") => {
            let major = match args.first() {
                Some(VmVal::Int(m)) => *m,
                Some(VmVal::Record(rec)) => {
                    expect_record_int_field(rec, "major", "std.semver.is_stable")?
                }
                _ => {
                    return Err("std.semver.is_stable: expected Int or SemVer record".to_string());
                }
            };
            Ok(VmVal::Bool(major >= 1))
        }
        ("std.semver", "compare_core") => {
            let (Some(VmVal::Record(l)), Some(VmVal::Record(r))) = (args.first(), args.get(1))
            else {
                return Err("std.semver.compare_core: expected two SemVer records".to_string());
            };
            let lt = (
                expect_record_int_field(l, "major", "std.semver.compare_core")?,
                expect_record_int_field(l, "minor", "std.semver.compare_core")?,
                expect_record_int_field(l, "patch", "std.semver.compare_core")?,
            );
            let rt = (
                expect_record_int_field(r, "major", "std.semver.compare_core")?,
                expect_record_int_field(r, "minor", "std.semver.compare_core")?,
                expect_record_int_field(r, "patch", "std.semver.compare_core")?,
            );
            let ord = match lt.cmp(&rt) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            };
            Ok(VmVal::Int(ord))
        }
        ("std.semver", "satisfies_caret") => {
            let (c_maj, c_min, c_pat, r_maj, r_min, r_pat) = if args.len() == 6 {
                (
                    expect_int_arg(args, 0, "std.semver.satisfies_caret")?,
                    expect_int_arg(args, 1, "std.semver.satisfies_caret")?,
                    expect_int_arg(args, 2, "std.semver.satisfies_caret")?,
                    expect_int_arg(args, 3, "std.semver.satisfies_caret")?,
                    expect_int_arg(args, 4, "std.semver.satisfies_caret")?,
                    expect_int_arg(args, 5, "std.semver.satisfies_caret")?,
                )
            } else if let (Some(VmVal::Record(c)), Some(VmVal::Record(r))) =
                (args.first(), args.get(1))
            {
                (
                    expect_record_int_field(c, "major", "std.semver.satisfies_caret")?,
                    expect_record_int_field(c, "minor", "std.semver.satisfies_caret")?,
                    expect_record_int_field(c, "patch", "std.semver.satisfies_caret")?,
                    expect_record_int_field(r, "major", "std.semver.satisfies_caret")?,
                    expect_record_int_field(r, "minor", "std.semver.satisfies_caret")?,
                    expect_record_int_field(r, "patch", "std.semver.satisfies_caret")?,
                )
            } else {
                return Err(
                    "std.semver.satisfies_caret: expected two SemVer records or 6 Ints".to_string(),
                );
            };
            let ge = (c_maj, c_min, c_pat) >= (r_maj, r_min, r_pat);
            let upper = if r_maj > 0 {
                (c_maj, c_min, c_pat) < (r_maj.saturating_add(1), 0, 0)
            } else if r_min > 0 {
                (c_maj, c_min, c_pat) < (0, r_min.saturating_add(1), 0)
            } else {
                (c_maj, c_min, c_pat) < (0, 0, r_pat.saturating_add(1))
            };
            Ok(VmVal::Bool(ge && upper))
        }

        // ---- std.encoding ----
        ("std.encoding", "base64_encoded_len") => {
            let n = expect_int_arg(args, 0, "std.encoding.base64_encoded_len")?;
            if n < 0 {
                return Err("std.encoding.base64_encoded_len: negative byte length".to_string());
            }
            Ok(VmVal::Int(((n + 2) / 3) * 4))
        }
        ("std.encoding", "base64url_nopad_encoded_len") => {
            let n = expect_int_arg(args, 0, "std.encoding.base64url_nopad_encoded_len")?;
            if n < 0 {
                return Err(
                    "std.encoding.base64url_nopad_encoded_len: negative byte length".to_string(),
                );
            }
            let rem = match n % 3 {
                0 => 0,
                1 => 2,
                _ => 3,
            };
            Ok(VmVal::Int((n / 3) * 4 + rem))
        }
        ("std.encoding", "hex_encoded_len") => {
            let n = expect_int_arg(args, 0, "std.encoding.hex_encoded_len")?;
            if n < 0 {
                return Err("std.encoding.hex_encoded_len: negative byte length".to_string());
            }
            let res = n
                .checked_mul(2)
                .ok_or_else(|| "std.encoding.hex_encoded_len: overflow".to_string())?;
            Ok(VmVal::Int(res))
        }
        ("std.encoding", "validate_base64_len") => {
            let n = expect_int_arg(args, 0, "std.encoding.validate_base64_len")?;
            if n >= 0 && n % 4 == 0 {
                Ok(VmVal::Int(n))
            } else {
                Err(format!(
                    "std.encoding.validate_base64_len: length {n} is not a non-negative multiple of 4"
                ))
            }
        }
        ("std.encoding", "validate_hex_len") => {
            let n = expect_int_arg(args, 0, "std.encoding.validate_hex_len")?;
            if n >= 0 && n % 2 == 0 {
                Ok(VmVal::Int(n))
            } else {
                Err(format!(
                    "std.encoding.validate_hex_len: length {n} is not a non-negative multiple of 2"
                ))
            }
        }

        // ---- std.ulid & std.uuid ----
        ("std.ulid", "ulid_from_ms") => {
            let ts_ms = expect_int_arg(args, 0, "std.ulid.ulid_from_ms")?;
            if !(0..(1_i128 << 48)).contains(&ts_ms) {
                return Err(format!(
                    "std.ulid.ulid_from_ms: timestamp_ms {ts_ms} out of 48-bit range"
                ));
            }
            let mut rec = BTreeMap::new();
            rec.insert("timestamp_ms".to_string(), VmVal::Int(ts_ms));
            Ok(VmVal::Record(rec))
        }
        ("std.uuid", "uuid_v7_from_ms") => {
            let ts_ms = expect_int_arg(args, 0, "std.uuid.uuid_v7_from_ms")?;
            if !(0..(1_i128 << 48)).contains(&ts_ms) {
                return Err(format!(
                    "std.uuid.uuid_v7_from_ms: timestamp_ms {ts_ms} out of 48-bit range"
                ));
            }
            let mut rec = BTreeMap::new();
            rec.insert("timestamp_ms".to_string(), VmVal::Int(ts_ms));
            rec.insert("version".to_string(), VmVal::Int(7));
            Ok(VmVal::Record(rec))
        }

        // ---- Unified gift_vm::stdlib StdBinding table (19 RustCrateIntrinsic modules) ----
        _ => {
            if gift_vm::stdlib::is_implemented_std_module(module) {
                let std_args: Vec<gift_vm::stdlib::StdVal> =
                    args.iter().map(vm_val_to_std_val).collect();
                match gift_vm::stdlib::execute_std_binding(module, func, &std_args) {
                    Ok((val, _fuel)) => return Ok(std_val_to_vm_val(val)),
                    Err(gift_vm::stdlib::StdError::Unimplemented { .. }) => {
                        return Err(format!(
                            "{}: `{module}.{func}` is registered as a RustCrateIntrinsic but has no verified Gift VM implementation",
                            crate::diagnostic_catalog_ssot::ERR_E_VM_STD_UNIMPLEMENTED
                        ));
                    }
                    Err(err) => return Err(err.to_string()),
                }
            }
            if let Some(binding) =
                crate::std_prelude_registry::std_bindings::lookup_std_binding(module)
                && binding.kind
                    == crate::std_prelude_registry::std_bindings::StdBindingKind::RustCrateIntrinsic
            {
                return Err(format!(
                    "{}: `{module}.{func}` is registered as a RustCrateIntrinsic but has no verified Gift VM implementation",
                    crate::diagnostic_catalog_ssot::ERR_E_VM_STD_UNIMPLEMENTED
                ));
            }
            Err(format!("unknown std intrinsic `{module}.{func}`"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bounded_loop_sum_0_to_100_and_exact_wcf() {
        let prog = compile_bounded_loop_and_records_demo(100);
        let res = exec_vm(&prog, prog.wcf_upper);
        assert_eq!(
            res,
            VmExecResult::Ok {
                value: VmVal::Int(4950),
                fuel_used: prog.wcf_upper,
            }
        );

        let zero_prog = compile_bounded_loop_and_records_demo(0);
        let zero_res = exec_vm(&zero_prog, zero_prog.wcf_upper);
        assert_eq!(
            zero_res,
            VmExecResult::Ok {
                value: VmVal::Int(0),
                fuel_used: zero_prog.wcf_upper,
            }
        );
    }

    #[test]
    fn test_if_else_branch_and_static_wcf_upper() {
        let build_branch = |cond: bool| {
            let mut b = ProgramBuilder::new();
            b.emit(VmOp::PushBool(cond));
            let jump_else = b.emit(VmOp::JumpIfFalse(0));

            // Heavier then-branch: (10 * 5) - 8 = 42
            b.emit(VmOp::PushInt(10));
            b.emit(VmOp::PushInt(5));
            b.emit(VmOp::CheckedMul);
            b.emit(VmOp::PushInt(8));
            b.emit(VmOp::CheckedSub);
            let jump_end = b.emit(VmOp::Jump(0));

            // Lighter else-branch: 7
            let else_pc = b.current_pc();
            b.patch_jump(jump_else, else_pc);
            b.emit(VmOp::PushInt(7));

            let end_pc = b.current_pc();
            b.patch_jump(jump_end, end_pc);
            b.emit(VmOp::Halt);
            b.build()
        };

        let then_prog = build_branch(true);
        let else_prog = build_branch(false);
        assert_eq!(then_prog.wcf_upper, else_prog.wcf_upper);

        match exec_vm(&then_prog, then_prog.wcf_upper) {
            VmExecResult::Ok { value, fuel_used } => {
                assert_eq!(value, VmVal::Int(42));
                assert_eq!(fuel_used, then_prog.wcf_upper);
            }
            other => panic!("unexpected then result: {other:?}"),
        }

        match exec_vm(&else_prog, else_prog.wcf_upper) {
            VmExecResult::Ok { value, fuel_used } => {
                assert_eq!(value, VmVal::Int(7));
                assert!(fuel_used < else_prog.wcf_upper);
            }
            other => panic!("unexpected else result: {other:?}"),
        }
    }

    #[test]
    fn test_record_field_access_and_missing_field_trap() {
        let mut b = ProgramBuilder::new();
        let rec_slot = b.alloc_local();

        b.emit(VmOp::PushInt(1000));
        b.emit(VmOp::PushInt(25));
        b.emit(VmOp::PushInt(7));
        b.emit(VmOp::MakeRecord(vec![
            "balance".to_string(),
            "fee".to_string(),
            "nonce".to_string(),
        ]));
        b.emit(VmOp::StoreLocal(rec_slot));

        // Compute balance - fee
        b.emit(VmOp::LoadLocal(rec_slot));
        b.emit(VmOp::GetField("balance".to_string()));
        b.emit(VmOp::LoadLocal(rec_slot));
        b.emit(VmOp::GetField("fee".to_string()));
        b.emit(VmOp::CheckedSub);
        b.emit(VmOp::Halt);

        let prog = b.build();
        assert_eq!(
            exec_vm(&prog, prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Int(975),
                fuel_used: prog.wcf_upper,
            }
        );

        // Missing field must produce TypeTrap
        let mut bad = ProgramBuilder::new();
        bad.emit(VmOp::PushInt(1));
        bad.emit(VmOp::MakeRecord(vec!["x".to_string()]));
        bad.emit(VmOp::GetField("missing".to_string()));
        bad.emit(VmOp::Halt);
        let bad_prog = bad.build();
        assert!(matches!(
            exec_vm(&bad_prog, bad_prog.wcf_upper),
            VmExecResult::TypeTrap(_)
        ));
    }

    #[test]
    fn test_enum_tag_dispatch() {
        let build_dispatch = |tag: u16, payload: i128| {
            let mut b = ProgramBuilder::new();
            b.emit(VmOp::PushInt(payload));
            b.emit(VmOp::MakeEnum(tag));

            // Arm 0: tag == 0 => payload + 10
            let check_arm1 = b.emit(VmOp::MatchTag(0, 0));
            b.emit(VmOp::PushInt(10));
            b.emit(VmOp::CheckedAdd);
            let end_from_0 = b.emit(VmOp::Jump(0));

            // Arm 1: tag == 1 => payload * 3
            let arm1_pc = b.current_pc();
            b.patch_jump(check_arm1, arm1_pc);
            let check_default = b.emit(VmOp::MatchTag(1, 0));
            b.emit(VmOp::PushInt(3));
            b.emit(VmOp::CheckedMul);
            let end_from_1 = b.emit(VmOp::Jump(0));

            // Default arm: ignore enum, return -1
            let default_pc = b.current_pc();
            b.patch_jump(check_default, default_pc);
            b.emit(VmOp::PushInt(-1));

            let end_pc = b.current_pc();
            b.patch_jump(end_from_0, end_pc);
            b.patch_jump(end_from_1, end_pc);
            b.emit(VmOp::Halt);
            b.build()
        };

        let p0 = build_dispatch(0, 32);
        assert!(matches!(
            exec_vm(&p0, p0.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Int(42),
                fuel_used,
            } if fuel_used <= p0.wcf_upper
        ));

        let p1 = build_dispatch(1, 14);
        assert!(matches!(
            exec_vm(&p1, p1.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Int(42),
                fuel_used,
            } if fuel_used <= p1.wcf_upper
        ));

        let p_other = build_dispatch(99, 100);
        assert!(matches!(
            exec_vm(&p_other, p_other.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Int(-1),
                fuel_used,
            } if fuel_used <= p_other.wcf_upper
        ));
    }

    #[test]
    fn test_checked_arithmetic_overflow_traps() {
        let cases = [
            (i128::MAX, 1_i128, VmOp::CheckedAdd),
            (i128::MIN, 1_i128, VmOp::CheckedSub),
            (i128::MAX, 2_i128, VmOp::CheckedMul),
            (i128::MIN, -1_i128, VmOp::CheckedDiv),
            (i128::MIN, -1_i128, VmOp::CheckedMod),
        ];

        for (lhs, rhs, op) in cases {
            let mut b = ProgramBuilder::new();
            b.emit(VmOp::PushInt(lhs));
            b.emit(VmOp::PushInt(rhs));
            b.emit(op);
            b.emit(VmOp::Halt);
            let prog = b.build();
            assert_eq!(
                exec_vm(&prog, prog.wcf_upper),
                VmExecResult::ArithmeticOverflow
            );
        }
    }

    #[test]
    fn test_division_and_modulo_by_zero_trap() {
        for op in [VmOp::CheckedDiv, VmOp::CheckedMod] {
            let mut b = ProgramBuilder::new();
            b.emit(VmOp::PushInt(42));
            b.emit(VmOp::PushInt(0));
            b.emit(op);
            b.emit(VmOp::Halt);
            let prog = b.build();

            assert_eq!(exec_vm(&prog, prog.wcf_upper), VmExecResult::DivisionByZero);
        }
    }

    #[test]
    fn test_checked_mod_semantics() {
        let mut b = ProgramBuilder::new();
        b.emit(VmOp::PushInt(47));
        b.emit(VmOp::PushInt(5));
        b.emit(VmOp::CheckedMod);
        b.emit(VmOp::Halt);
        let prog = b.build();

        assert_eq!(
            exec_vm(&prog, prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Int(2),
                fuel_used: prog.wcf_upper,
            }
        );
    }

    #[test]
    fn test_str_val_load_display_and_eq_ne() {
        assert_eq!(VmVal::Str("gift".to_owned()).to_string(), "gift");

        let mut eq_b = ProgramBuilder::new();
        eq_b.emit(VmOp::LoadStr("alpha".to_owned()));
        eq_b.emit(VmOp::LoadStr("alpha".to_owned()));
        eq_b.emit(VmOp::CmpEq);
        eq_b.emit(VmOp::Halt);
        let eq_prog = eq_b.build();
        assert_eq!(
            exec_vm(&eq_prog, eq_prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: eq_prog.wcf_upper,
            }
        );

        let mut ne_b = ProgramBuilder::new();
        ne_b.emit(VmOp::LoadStr("alpha".to_owned()));
        ne_b.emit(VmOp::LoadStr("beta".to_owned()));
        ne_b.emit(VmOp::CmpNe);
        ne_b.emit(VmOp::Halt);
        let ne_prog = ne_b.build();
        assert_eq!(
            exec_vm(&ne_prog, ne_prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: ne_prog.wcf_upper,
            }
        );

        let mut trap_b = ProgramBuilder::new();
        trap_b.emit(VmOp::LoadStr("alpha".to_owned()));
        trap_b.emit(VmOp::PushInt(1));
        trap_b.emit(VmOp::CmpNe);
        trap_b.emit(VmOp::Halt);
        let trap_prog = trap_b.build();
        assert!(matches!(
            exec_vm(&trap_prog, trap_prog.wcf_upper),
            VmExecResult::TypeTrap(_)
        ));
    }

    #[test]
    fn test_bool_logic_ops() {
        let mut b = ProgramBuilder::new();
        b.emit(VmOp::PushBool(true));
        b.emit(VmOp::BoolNot); // false
        b.emit(VmOp::PushBool(true));
        b.emit(VmOp::BoolOr); // true
        b.emit(VmOp::PushBool(true));
        b.emit(VmOp::BoolAnd); // true
        b.emit(VmOp::Halt);
        let prog = b.build();

        assert_eq!(
            exec_vm(&prog, prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: prog.wcf_upper,
            }
        );

        let mut bad = ProgramBuilder::new();
        bad.emit(VmOp::PushInt(1));
        bad.emit(VmOp::BoolNot);
        bad.emit(VmOp::Halt);
        let bad_prog = bad.build();
        assert!(matches!(
            exec_vm(&bad_prog, bad_prog.wcf_upper),
            VmExecResult::TypeTrap(_)
        ));
    }

    #[test]
    fn test_perform_effect_requires_registration_and_records_handler_trace() {
        // Default tags match spine_effect_evidence_verifier::EFFECT_CATALOG bit-for-bit.
        assert_eq!(default_effect_evidence_tag("Db"), 11);
        assert_eq!(default_effect_evidence_tag("Audit"), 17);
        assert_eq!(default_effect_evidence_tag("Net"), 23);
        assert_eq!(default_effect_evidence_tag("Clock"), 29);
        assert_eq!(default_effect_evidence_tag("Cache"), 31);

        let mut b = ProgramBuilder::new();
        b.emit(VmOp::PushInt(100));
        b.emit(VmOp::LoadStr("acct_1".to_owned()));
        b.emit(VmOp::PerformEffect {
            effect: "Db".to_owned(),
            op: "query".to_owned(),
            arity: 2,
        });
        b.emit(VmOp::PushInt(5));
        b.emit(VmOp::PerformEffect {
            effect: "Audit".to_owned(),
            op: "record".to_owned(),
            arity: 1,
        });
        b.emit(VmOp::CheckedAdd);
        b.emit(VmOp::Halt);
        let prog = b.build();

        let mut table = EffectHandlerTable::new();
        assert!(
            matches!(exec_vm_with_effects(&prog, prog.wcf_upper, &mut table),
                VmExecResult::TypeTrap(ref detail)
                if detail.contains(crate::diagnostic_catalog_ssot::ERR_E_EFF_UNHANDLED_EFFECT)
                    && detail.contains("Db.query"))
        );
        assert!(table.trace.is_empty());

        table.register("Db", "query", VmVal::Int(40));
        table.register("Audit", "record", VmVal::Int(17));
        assert_eq!(
            exec_vm_with_effects(&prog, prog.wcf_upper, &mut table),
            VmExecResult::Ok {
                value: VmVal::Int(57),
                fuel_used: prog.wcf_upper,
            }
        );
        assert_eq!(table.trace.len(), 2);
        assert_eq!(table.trace[0].effect, "Db");
        assert_eq!(table.trace[0].op, "query");
        assert_eq!(
            table.trace[0].args,
            vec![VmVal::Int(100), VmVal::Str("acct_1".to_owned())]
        );
        assert_eq!(table.trace[0].result, VmVal::Int(40));
        assert_eq!(table.trace[1].effect, "Audit");
        assert_eq!(table.trace[1].op, "record");
        assert_eq!(table.trace[1].args, vec![VmVal::Int(5)]);
        assert_eq!(table.trace[1].result, VmVal::Int(17));
    }

    #[test]
    fn test_out_of_fuel_containment() {
        let prog = compile_bounded_loop_and_records_demo(100);
        assert_eq!(exec_vm(&prog, 0), VmExecResult::OutOfFuel);
        assert_eq!(exec_vm(&prog, 50), VmExecResult::OutOfFuel);
        assert_eq!(exec_vm(&prog, prog.wcf_upper - 1), VmExecResult::OutOfFuel);
        assert_eq!(
            exec_vm(&prog, prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Int(4950),
                fuel_used: prog.wcf_upper,
            }
        );
    }

    #[test]
    fn test_cmp_eq_and_type_trap() {
        let mut ok_b = ProgramBuilder::new();
        ok_b.emit(VmOp::PushInt(7));
        ok_b.emit(VmOp::PushInt(7));
        ok_b.emit(VmOp::CmpEq);
        ok_b.emit(VmOp::Halt);
        let ok_prog = ok_b.build();
        assert_eq!(
            exec_vm(&ok_prog, ok_prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: ok_prog.wcf_upper,
            }
        );

        let mut mismatch_b = ProgramBuilder::new();
        mismatch_b.emit(VmOp::PushInt(7));
        mismatch_b.emit(VmOp::PushBool(true));
        mismatch_b.emit(VmOp::CmpEq);
        mismatch_b.emit(VmOp::Halt);
        let mismatch_prog = mismatch_b.build();
        assert!(matches!(
            exec_vm(&mismatch_prog, mismatch_prog.wcf_upper),
            VmExecResult::TypeTrap(_)
        ));
    }

    #[test]
    fn test_call_std_intrinsic_executes_pure_std_functions_with_fuel_accounting() {
        // 1. std.datetime.is_leap_year(2024) == true, 1900 == false
        let mut leap_b = ProgramBuilder::new();
        leap_b.emit(VmOp::PushInt(2024));
        leap_b.emit(VmOp::CallStdIntrinsic {
            module: "std.datetime".to_string(),
            func: "is_leap_year".to_string(),
            arity: 1,
        });
        leap_b.emit(VmOp::Halt);
        let leap_prog = leap_b.build();
        // PushInt(1) + CallStdIntrinsic(2 + 1) + Halt(1) = 5 fuel
        assert_eq!(leap_prog.wcf_upper, 5);
        assert_eq!(
            exec_vm(&leap_prog, leap_prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: 5,
            }
        );
        assert_eq!(
            execute_std_intrinsic("std.datetime", "is_leap_year", &[VmVal::Int(1900)]),
            Ok(VmVal::Bool(false))
        );
        assert_eq!(
            execute_std_intrinsic(
                "std.datetime",
                "days_in_month",
                &[VmVal::Int(2024), VmVal::Int(2)]
            ),
            Ok(VmVal::Int(29))
        );

        // 2. std.uri.is_valid_uri_port(443) == true, 70000 == false
        let mut port_b = ProgramBuilder::new();
        port_b.emit(VmOp::PushInt(443));
        port_b.emit(VmOp::CallStdIntrinsic {
            module: "std.uri".to_string(),
            func: "is_valid_uri_port".to_string(),
            arity: 1,
        });
        port_b.emit(VmOp::Halt);
        let port_prog = port_b.build();
        assert_eq!(
            exec_vm(&port_prog, port_prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: 5,
            }
        );
        assert_eq!(
            execute_std_intrinsic("std.uri", "is_valid_uri_port", &[VmVal::Int(70_000)]),
            Ok(VmVal::Bool(false))
        );

        // 3. std.unicode_guard.is_bidi_control_scalar(0x202E) == true, 0x0041 == false
        let mut bidi_b = ProgramBuilder::new();
        bidi_b.emit(VmOp::PushInt(0x202E));
        bidi_b.emit(VmOp::CallStdIntrinsic {
            module: "std.unicode_guard".to_string(),
            func: "is_bidi_control_scalar".to_string(),
            arity: 1,
        });
        bidi_b.emit(VmOp::Halt);
        let bidi_prog = bidi_b.build();
        assert_eq!(
            exec_vm(&bidi_prog, bidi_prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: 5,
            }
        );
        assert_eq!(
            execute_std_intrinsic(
                "std.unicode_guard",
                "is_rfc9839_assignable_scalar",
                &[VmVal::Int(0x0041)]
            ),
            Ok(VmVal::Bool(true))
        );

        // 4. std.interval.interval_contains (both 3-arg scalar and 2-arg record forms)
        let mut iv_b = ProgramBuilder::new();
        iv_b.emit(VmOp::PushInt(10));
        iv_b.emit(VmOp::PushInt(20));
        iv_b.emit(VmOp::CallStdIntrinsic {
            module: "std.interval".to_string(),
            func: "interval_new".to_string(),
            arity: 2,
        });
        iv_b.emit(VmOp::PushInt(15));
        iv_b.emit(VmOp::CallStdIntrinsic {
            module: "std.interval".to_string(),
            func: "interval_contains".to_string(),
            arity: 2,
        });
        iv_b.emit(VmOp::Halt);
        let iv_prog = iv_b.build();
        // PushInt(1) + PushInt(1) + CallStdIntrinsic(4) + PushInt(1) + CallStdIntrinsic(4) + Halt(1) = 12
        assert_eq!(iv_prog.wcf_upper, 12);
        assert_eq!(
            exec_vm(&iv_prog, iv_prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Bool(true),
                fuel_used: 12,
            }
        );
        assert_eq!(
            execute_std_intrinsic(
                "std.interval",
                "interval_contains",
                &[VmVal::Int(10), VmVal::Int(20), VmVal::Int(25)]
            ),
            Ok(VmVal::Bool(false))
        );

        // 5. Registered intrinsics without a VM implementation fail closed.
        assert_eq!(
            execute_std_intrinsic("std.encoding", "base64_encoded_len", &[VmVal::Int(5)]),
            Ok(VmVal::Int(8))
        );
        assert_eq!(
            execute_std_intrinsic(
                "std.money",
                "currency_minor_unit_exponent",
                &[VmVal::Str("JPY".to_string())]
            ),
            Ok(VmVal::Int(0))
        );
        assert_eq!(
            execute_std_intrinsic("std.trace", "is_sampled_flag", &[VmVal::Int(1)]),
            Ok(VmVal::Bool(true))
        );
        assert_eq!(
            execute_std_intrinsic(
                "std.csv",
                "validate_csv_columns",
                &[VmVal::Int(4), VmVal::Int(4)]
            ),
            Ok(VmVal::Bool(true))
        );
        assert_eq!(
            execute_std_intrinsic(
                "std.json_patch",
                "is_valid_pointer_depth",
                &[VmVal::Int(3), VmVal::Int(16)]
            ),
            Ok(VmVal::Bool(true))
        );
        assert_eq!(
            execute_std_intrinsic(
                "std.http_link",
                "is_valid_template_depth",
                &[VmVal::Int(2), VmVal::Int(8)]
            ),
            Ok(VmVal::Bool(true))
        );
        let unimplemented =
            execute_std_intrinsic("std.codec", "canonical_hash_stub", &[VmVal::Int(42)])
                .expect_err("unimplemented registered intrinsics must fail closed");
        assert!(
            unimplemented.starts_with(crate::diagnostic_catalog_ssot::ERR_E_VM_STD_UNIMPLEMENTED)
        );
        assert!(execute_std_intrinsic("std.nonexistent", "foo", &[]).is_err());
    }

    #[test]
    fn test_vm_full_compiler_delegates_19_std_modules_with_var_fuel() {
        let payload = r#"{"b":2,"a":1}"#;
        let mut b = ProgramBuilder::new();
        b.emit(VmOp::LoadStr(payload.to_string()));
        b.emit(VmOp::CallStdIntrinsic {
            module: "std.json".to_string(),
            func: "canonicalize".to_string(),
            arity: 1,
        });
        b.emit(VmOp::Halt);
        let prog = b.build();
        let var_fuel = std_intrinsic_var_fuel(
            "std.json",
            "canonicalize",
            &[VmVal::Str(payload.to_string())],
        );
        assert!(var_fuel >= 1);
        assert_eq!(exec_vm(&prog, prog.wcf_upper), VmExecResult::OutOfFuel);
        assert_eq!(
            exec_vm(&prog, prog.wcf_upper + var_fuel),
            VmExecResult::Ok {
                value: VmVal::Str(r#"{"a":1,"b":2}"#.to_string()),
                fuel_used: prog.wcf_upper + var_fuel,
            }
        );

        assert_eq!(
            execute_std_intrinsic(
                "std.float",
                "canonicalize_bits",
                &[VmVal::Int(i128::from(0xfff8_0000_0000_0042_u64))]
            ),
            Ok(VmVal::Int(i128::from(gift_vm::stdlib::CANONICAL_NAN_BITS)))
        );
        assert_eq!(
            execute_std_intrinsic("std.decimal", "_pow10", &[VmVal::Int(4)]),
            Ok(VmVal::Int(10_000))
        );
        assert!(
            execute_std_intrinsic(
                "std.path",
                "normalize_path",
                &[VmVal::Str("a/../secret".to_string())]
            )
            .is_err()
        );
        let host_err = execute_std_intrinsic("std.cps", "persist_verified_cps", &[])
            .expect_err("host capability must fail closed");
        assert!(host_err.starts_with(gift_vm::stdlib::ERR_E_VM_STD_HOST_CAPABILITY_DENIED));
    }
}
