// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Standalone, pure safe Rust 2024 Gift v1.0 Bytecode Compiler & Fuel-Bounded
//! Deterministic Virtual Machine.
//!
//! Supports:
//! - Mutable `var` local slots (`LoadLocal`, `StoreLocal`)
//! - Bounded `for` loops with exact static `WCF_upper` worst-case fuel analysis
//! - `if` / `else` structured branching (`Jump`, `JumpIfFalse`)
//! - Deterministic `BTreeMap`-backed records (`MakeRecord`, `GetField`)
//! - Tagged enums and tag dispatch (`MakeEnum`, `MatchTag`)
//! - String values (`VmVal::Str`, `LoadStr`) and deterministic equality (`CmpEq`, `CmpNe`)
//! - Boolean logic (`BoolNot`, `BoolAnd`, `BoolOr`)
//! - Checked `i128` arithmetic traps (`CheckedAdd`, `CheckedSub`, `CheckedMul`, `CheckedDiv`, `CheckedMod`)
//! - Deterministic algebraic effect execution (`PerformEffect` + `EffectHandlerTable`)
//! - Strict fuel-bounded execution (`OutOfFuel` containment)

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
/// Supports explicit per-`(effect, op)` return-value overrides stored in a deterministic
/// `BTreeMap`, falls back to [`default_effect_evidence_tag`] (bit-exact with Stage 6A
/// Rust-0 `StaticEvidence::evidence_tag`), and records every invocation in an append-only
/// `trace`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectHandlerTable {
    pub handlers: BTreeMap<(String, String), VmVal>,
    pub trace: Vec<EffectTraceEntry>,
}

impl EffectHandlerTable {
    /// Creates an empty handler table that uses deterministic default evidence tags.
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

    /// Invokes `(effect, op)` with `args` (in source argument order), records the
    /// invocation in `self.trace`, and returns the resulting `VmVal`.
    pub fn invoke(&mut self, effect: &str, op: &str, args: Vec<VmVal>) -> VmVal {
        let key = (effect.to_owned(), op.to_owned());
        let result = match self.handlers.get(&key) {
            Some(val) => val.clone(),
            None => VmVal::Int(i128::from(default_effect_evidence_tag(effect))),
        };
        self.trace.push(EffectTraceEntry {
            effect: key.0,
            op: key.1,
            args,
            result: result.clone(),
        });
        result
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
        VmOp::PerformEffect { arity, .. } => 2_u64.saturating_add(*arity as u64),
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
/// - Mutable `var` locals (`sum`, `i`, `summary_rec`)
/// - Bounded `for i in 0..n` loop accumulating `sum = sum + i`
/// - Record construction `{ total: sum, count: i }` and field access `.total`
/// - Exact static `wcf_upper` fuel bound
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
                stack.push(VmVal::Enum {
                    tag: *tag,
                    payload,
                });
                pc += 1;
            }
            VmOp::MatchTag(expected_tag, mismatch_target) => {
                match stack.last() {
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
                }
            }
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
                let res = effects.invoke(effect, eff_op, args);
                stack.push(res);
                pc += 1;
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
    fn test_perform_effect_default_parity_and_custom_handler_trace() {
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

        // Backwards-compatible exec_vm uses default evidence tags: 11 + 17 = 28.
        assert_eq!(
            exec_vm(&prog, prog.wcf_upper),
            VmExecResult::Ok {
                value: VmVal::Int(28),
                fuel_used: prog.wcf_upper,
            }
        );

        // Custom EffectHandlerTable overrides + records ordered args in trace.
        let mut table = EffectHandlerTable::new();
        table.register("Db", "query", VmVal::Int(40));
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
        assert_eq!(
            exec_vm(&prog, prog.wcf_upper - 1),
            VmExecResult::OutOfFuel
        );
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
}
