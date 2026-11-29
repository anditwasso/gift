//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Steppable & Time-Travel `gift-vm` Debugger Engine (Wave 32 Track T2).
//!
//! Provides deterministic single-stepping, breakpoints, periodic checkpointing
//! (`CHECKPOINT_INTERVAL = 256`) for bit-exact `O(1)`-amortized reverse debugging
//! (`step_back`, `goto_step`, `reverse_continue`), and debug-symbol inspection
//! with mandatory `Secret` redaction (`"<redacted:Secret>"`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{Instr, MAX_VM_MEM_CELLS, VmOutcome, fuel_cost};

/// Number of executed VM steps between full state checkpoints for reverse debugging.
pub const CHECKPOINT_INTERVAL: u64 = 256;

/// Canonical redaction placeholder returned for `is_secret` local variables.
pub const SECRET_REDACTED_LABEL: &str = "<redacted:Secret>";

/// Maps a bytecode program counter (`pc`) to source location and IR node identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcSpanEntry {
    pub pc: u32,
    pub file_id: u32,
    pub line: u32,
    pub col: u32,
    pub ir_node_id: u64,
    pub is_stmt: bool,
}

/// Half-open PC range `[start_pc, end_pc)` describing an inlined or active call frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineFrameRange {
    pub fn_name: String,
    pub start_pc: u32,
    pub end_pc: u32,
    pub call_file_id: u32,
    pub call_line: u32,
    pub depth: u16,
}

/// Half-open PC range `[start_pc, end_pc)` describing a live local variable register binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalVarRange {
    pub name: String,
    pub reg: u16,
    pub start_pc: u32,
    pub end_pc: u32,
    pub type_name: String,
    pub frame_depth: u16,
    pub is_secret: bool,
}

/// Evaluated local variable entry produced by [`VmDebugTable::inspect_locals_at`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluatedLocal {
    pub name: String,
    pub reg: u16,
    pub type_name: String,
    pub frame_depth: u16,
    pub is_secret: bool,
    pub display_value: String,
}

/// Complete deterministic debug-symbol table for a `gift-vm` bytecode program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmDebugTable {
    pub files: Vec<String>,
    pub pc_spans: Vec<PcSpanEntry>,
    pub frames: Vec<InlineFrameRange>,
    pub locals: Vec<LocalVarRange>,
    pub fn_entries: BTreeMap<String, usize>,
}

impl VmDebugTable {
    /// Returns the source-span entry active at `pc` (exact match, or the nearest
    /// preceding entry with `entry.pc <= pc`, preferring `is_stmt` on ties).
    #[must_use]
    pub fn span_at(&self, pc: usize) -> Option<&PcSpanEntry> {
        let pc_u32 = u32::try_from(pc).ok()?;
        let mut best: Option<&PcSpanEntry> = None;
        for entry in &self.pc_spans {
            if entry.pc <= pc_u32 {
                let replace = match best {
                    None => true,
                    Some(cur) => {
                        entry.pc > cur.pc || (entry.pc == cur.pc && entry.is_stmt && !cur.is_stmt)
                    }
                };
                if replace {
                    best = Some(entry);
                }
            }
        }
        best
    }

    /// Returns the lowest bytecode `pc` mapped to `(file, line)`, preferring
    /// statement-boundary (`is_stmt`) entries when present.
    #[must_use]
    pub fn first_pc_for_line(&self, file: &str, line: u32) -> Option<usize> {
        let file_idx = self.files.iter().position(|f| f == file)?;
        let file_id = u32::try_from(file_idx).ok()?;

        let mut best_stmt: Option<u32> = None;
        let mut best_any: Option<u32> = None;
        for entry in &self.pc_spans {
            if entry.file_id == file_id && entry.line == line {
                best_any = Some(match best_any {
                    Some(cur) if cur <= entry.pc => cur,
                    _ => entry.pc,
                });
                if entry.is_stmt {
                    best_stmt = Some(match best_stmt {
                        Some(cur) if cur <= entry.pc => cur,
                        _ => entry.pc,
                    });
                }
            }
        }
        let chosen = best_stmt.or(best_any)?;
        usize::try_from(chosen).ok()
    }

    /// Returns all active frames covering `pc` (`start_pc <= pc < end_pc`),
    /// deterministically ordered from outermost (`depth = 0`) to innermost.
    #[must_use]
    pub fn frames_at(&self, pc: usize) -> Vec<&InlineFrameRange> {
        let Ok(pc_u32) = u32::try_from(pc) else {
            return Vec::new();
        };
        let mut active: Vec<&InlineFrameRange> = self
            .frames
            .iter()
            .filter(|f| f.start_pc <= pc_u32 && pc_u32 < f.end_pc)
            .collect();
        active.sort_by_key(|f| (f.depth, f.start_pc));
        active
    }

    /// Returns all live local variable ranges at `pc` (`start_pc <= pc < end_pc`),
    /// deterministically ordered by `(frame_depth, reg, name)`.
    #[must_use]
    pub fn locals_at(&self, pc: usize) -> Vec<&LocalVarRange> {
        let Ok(pc_u32) = u32::try_from(pc) else {
            return Vec::new();
        };
        let mut live: Vec<&LocalVarRange> = self
            .locals
            .iter()
            .filter(|l| l.start_pc <= pc_u32 && pc_u32 < l.end_pc)
            .collect();
        live.sort_by(|a, b| {
            (a.frame_depth, a.reg, a.name.as_str()).cmp(&(b.frame_depth, b.reg, b.name.as_str()))
        });
        live
    }

    /// Evaluates all live locals at `pc` against `session`, unconditionally redacting
    /// any `is_secret == true` local as [`SECRET_REDACTED_LABEL`] (`"<redacted:Secret>"`).
    #[must_use]
    pub fn inspect_locals_at(&self, pc: usize, session: &VmSession) -> Vec<EvaluatedLocal> {
        self.locals_at(pc)
            .into_iter()
            .map(|local| {
                let display_value = Self::format_local_value(local, session.read_reg(local.reg));
                EvaluatedLocal {
                    name: local.name.clone(),
                    reg: local.reg,
                    type_name: local.type_name.clone(),
                    frame_depth: local.frame_depth,
                    is_secret: local.is_secret,
                    display_value,
                }
            })
            .collect()
    }

    /// Formats a local variable's register value, enforcing strict `Secret` redaction.
    #[must_use]
    pub fn format_local_value(local: &LocalVarRange, raw_val: Option<i128>) -> String {
        if local.is_secret {
            return SECRET_REDACTED_LABEL.to_owned();
        }
        match raw_val {
            Some(v) => v.to_string(),
            None => String::from("<uninitialized>"),
        }
    }
}

/// Complete bit-exact snapshot of a [`VmSession`] at a specific step index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmSnapshot {
    pub pc: usize,
    pub regs: Vec<Option<i128>>,
    pub mem: Vec<i128>,
    pub fuel_remaining: u64,
    pub steps: u64,
}

/// Outcome returned by single-step, forward-continue, or reverse-continue operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStatus {
    /// Executed one or more steps without halting or hitting a breakpoint.
    Stepped,
    /// Execution paused at a registered breakpoint `pc`.
    BreakpointHit { pc: usize },
    /// Execution reached a terminal [`VmOutcome`] (normal halt or trap).
    Halted(VmOutcome),
}

/// Stateful, steppable, time-travel `gift-vm` debugger session with periodic
/// checkpointing (`CHECKPOINT_INTERVAL = 256`) for bit-exact reverse execution.
#[derive(Debug, Clone)]
pub struct VmSession {
    program: Vec<Instr>,
    pc: usize,
    regs: Vec<Option<i128>>,
    mem: Vec<i128>,
    fuel_remaining: u64,
    steps: u64,
    halted: Option<VmOutcome>,
    breakpoints: BTreeSet<usize>,
    checkpoints: BTreeMap<u64, VmSnapshot>,
}

impl VmSession {
    /// Creates a new steppable VM session at `pc = 0`, `steps = 0`, matching
    /// [`crate::vm_run_with_mem`] register and memory initialization bit-for-bit.
    #[must_use]
    pub fn new(program: Vec<Instr>, fuel: u64, mem_size: usize) -> Self {
        let (max_reg, uses_mem) = scan_debug_program_resources(&program);
        let reg_file_len = max_reg.map_or(0, |r| usize::from(r) + 1);
        let regs = vec![None; reg_file_len];
        let mem = if uses_mem {
            vec![0_i128; mem_size.min(MAX_VM_MEM_CELLS)]
        } else {
            Vec::new()
        };

        let initial_snapshot = VmSnapshot {
            pc: 0,
            regs: regs.clone(),
            mem: mem.clone(),
            fuel_remaining: fuel,
            steps: 0,
        };
        let mut checkpoints = BTreeMap::new();
        checkpoints.insert(0, initial_snapshot);

        Self {
            program,
            pc: 0,
            regs,
            mem,
            fuel_remaining: fuel,
            steps: 0,
            halted: None,
            breakpoints: BTreeSet::new(),
            checkpoints,
        }
    }

    /// Registers a breakpoint at bytecode instruction index `pc`.
    pub fn set_breakpoint(&mut self, pc: usize) {
        self.breakpoints.insert(pc);
    }

    /// Removes a previously registered breakpoint at `pc`.
    pub fn remove_breakpoint(&mut self, pc: usize) {
        self.breakpoints.remove(&pc);
    }

    /// Clears all registered breakpoints.
    pub fn clear_breakpoints(&mut self) {
        self.breakpoints.clear();
    }

    /// Returns the set of currently registered breakpoint PCs.
    #[must_use]
    pub const fn breakpoints(&self) -> &BTreeSet<usize> {
        &self.breakpoints
    }

    /// Returns the current program counter.
    #[must_use]
    pub const fn pc(&self) -> usize {
        self.pc
    }

    /// Returns the number of executed steps so far.
    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Returns the remaining fuel budget.
    #[must_use]
    pub const fn fuel_remaining(&self) -> u64 {
        self.fuel_remaining
    }

    /// Returns the terminal outcome if the session has halted.
    #[must_use]
    pub const fn outcome(&self) -> Option<&VmOutcome> {
        self.halted.as_ref()
    }

    /// Returns a full snapshot of the current VM state.
    #[must_use]
    pub fn snapshot(&self) -> VmSnapshot {
        VmSnapshot {
            pc: self.pc,
            regs: self.regs.clone(),
            mem: self.mem.clone(),
            fuel_remaining: self.fuel_remaining,
            steps: self.steps,
        }
    }

    /// Reads register `reg`, returning `None` if out of range or uninitialized.
    #[must_use]
    pub fn read_reg(&self, reg: u16) -> Option<i128> {
        self.regs.get(usize::from(reg)).copied().flatten()
    }

    /// Executes exactly one instruction, preserving bit-exact parity with
    /// [`crate::vm_run_with_mem`], and records periodic checkpoints every
    /// [`CHECKPOINT_INTERVAL`] steps.
    pub fn step_one(&mut self) -> StepStatus {
        if let Some(outcome) = self.halted.clone() {
            return StepStatus::Halted(outcome);
        }

        let Some(instr) = self.program.get(self.pc).cloned() else {
            let outcome = VmOutcome::PcOutOfBounds;
            self.halted = Some(outcome.clone());
            return StepStatus::Halted(outcome);
        };

        let cost = fuel_cost(&instr);
        if self.fuel_remaining < cost {
            let outcome = VmOutcome::OutOfFuel;
            self.halted = Some(outcome.clone());
            return StepStatus::Halted(outcome);
        }

        self.fuel_remaining -= cost;
        self.steps = self.steps.saturating_add(1);

        let trap_or_halt = self.execute_instr(&instr);
        if self.steps.is_multiple_of(CHECKPOINT_INTERVAL)
            && !self.checkpoints.contains_key(&self.steps)
        {
            self.checkpoints.insert(self.steps, self.snapshot());
        }

        if let Some(outcome) = trap_or_halt {
            self.halted = Some(outcome.clone());
            StepStatus::Halted(outcome)
        } else {
            StepStatus::Stepped
        }
    }

    /// Continues execution until either a registered breakpoint `pc` is reached
    /// (after executing at least one step) or the VM halts/traps.
    pub fn continue_run(&mut self) -> StepStatus {
        if let Some(outcome) = self.halted.clone() {
            return StepStatus::Halted(outcome);
        }

        loop {
            match self.step_one() {
                StepStatus::Halted(outcome) => return StepStatus::Halted(outcome),
                StepStatus::Stepped | StepStatus::BreakpointHit { .. } => {
                    if self.breakpoints.contains(&self.pc) {
                        return StepStatus::BreakpointHit { pc: self.pc };
                    }
                }
            }
        }
    }

    /// Steps backward by exactly one instruction (`steps - 1`), returning `false`
    /// if the session is already at step `0`.
    pub fn step_back(&mut self) -> bool {
        if self.steps == 0 {
            return false;
        }
        self.goto_step(self.steps.saturating_sub(1))
    }

    /// Seeks deterministically to `target_step` using the nearest preceding
    /// checkpoint (`O(1)` amortized reverse replay within [`CHECKPOINT_INTERVAL`]).
    /// Returns `true` iff the session reached `target_step`.
    pub fn goto_step(&mut self, target_step: u64) -> bool {
        if target_step == self.steps {
            return true;
        }

        if target_step < self.steps {
            let Some((&_cp_step, cp_snap)) = self.checkpoints.range(..=target_step).next_back()
            else {
                return false;
            };
            self.restore_snapshot(cp_snap.clone());
        }

        while self.steps < target_step {
            match self.step_one() {
                StepStatus::Halted(_) => break,
                StepStatus::Stepped | StepStatus::BreakpointHit { .. } => {}
            }
        }

        self.steps == target_step
    }

    /// Reverses execution to the most recent prior step (`< current steps`) whose
    /// `pc` matches a registered breakpoint, scanning checkpoint windows backward
    /// in linear time. If no prior breakpoint exists, rewinds to step `0` and
    /// returns [`StepStatus::Stepped`].
    pub fn reverse_continue(&mut self) -> StepStatus {
        let start_step = self.steps;
        if start_step == 0 {
            return StepStatus::Stepped;
        }

        if self.breakpoints.is_empty() {
            let _ = self.goto_step(0);
            return StepStatus::Stepped;
        }

        let cp_steps: Vec<u64> = self
            .checkpoints
            .range(..start_step)
            .map(|(&s, _)| s)
            .collect();

        let mut window_end = start_step.saturating_sub(1);
        for &cp_step in cp_steps.iter().rev() {
            let Some(cp_snap) = self.checkpoints.get(&cp_step).cloned() else {
                continue;
            };
            self.restore_snapshot(cp_snap);

            let mut last_hit: Option<u64> = None;
            if self.steps <= window_end && self.breakpoints.contains(&self.pc) {
                last_hit = Some(self.steps);
            }
            while self.steps < window_end {
                match self.step_one() {
                    StepStatus::Halted(_) => break,
                    StepStatus::Stepped | StepStatus::BreakpointHit { .. } => {
                        if self.breakpoints.contains(&self.pc) {
                            last_hit = Some(self.steps);
                        }
                    }
                }
            }

            if let Some(hit_step) = last_hit {
                let _ = self.goto_step(hit_step);
                return StepStatus::BreakpointHit { pc: self.pc };
            }

            if cp_step == 0 {
                break;
            }
            window_end = cp_step.saturating_sub(1);
        }

        let _ = self.goto_step(0);
        StepStatus::Stepped
    }

    fn restore_snapshot(&mut self, snap: VmSnapshot) {
        self.pc = snap.pc;
        self.regs = snap.regs;
        self.mem = snap.mem;
        self.fuel_remaining = snap.fuel_remaining;
        self.steps = snap.steps;
        self.halted = None;
    }

    #[inline]
    fn read_reg_checked(&self, reg: u16) -> Result<i128, VmOutcome> {
        self.regs
            .get(usize::from(reg))
            .copied()
            .flatten()
            .ok_or(VmOutcome::UninitializedRegister(reg))
    }

    #[inline]
    fn write_reg_checked(&mut self, dst: u16, val: i128) {
        if let Some(slot) = self.regs.get_mut(usize::from(dst)) {
            *slot = Some(val);
        }
    }

    fn execute_instr(&mut self, instr: &Instr) -> Option<VmOutcome> {
        match *instr {
            Instr::LoadImm { dst, val } => {
                self.write_reg_checked(dst, val);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::Mov { dst, src } => {
                let v = match self.read_reg_checked(src) {
                    Ok(v) => v,
                    Err(trap) => return Some(trap),
                };
                self.write_reg_checked(dst, v);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::Add { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                let Some(res) = a.checked_add(b) else {
                    return Some(VmOutcome::ArithmeticOverflow);
                };
                self.write_reg_checked(dst, res);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::Sub { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                let Some(res) = a.checked_sub(b) else {
                    return Some(VmOutcome::ArithmeticOverflow);
                };
                self.write_reg_checked(dst, res);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::Mul { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                let Some(res) = a.checked_mul(b) else {
                    return Some(VmOutcome::ArithmeticOverflow);
                };
                self.write_reg_checked(dst, res);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::Div { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                if b == 0 {
                    return Some(VmOutcome::DivisionByZero);
                }
                let Some(res) = a.checked_div(b) else {
                    return Some(VmOutcome::ArithmeticOverflow);
                };
                self.write_reg_checked(dst, res);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::Mod { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                if b == 0 {
                    return Some(VmOutcome::DivisionByZero);
                }
                let Some(res) = a.checked_rem(b) else {
                    return Some(VmOutcome::ArithmeticOverflow);
                };
                self.write_reg_checked(dst, res);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::CmpLt { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                self.write_reg_checked(dst, i128::from(a < b));
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::CmpEq { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                self.write_reg_checked(dst, i128::from(a == b));
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::BitAnd { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                self.write_reg_checked(dst, a & b);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::BitOr { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                self.write_reg_checked(dst, a | b);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::BitXor { dst, r1, r2 } => {
                let (a, b) = match self.read_pair(r1, r2) {
                    Ok(p) => p,
                    Err(trap) => return Some(trap),
                };
                self.write_reg_checked(dst, a ^ b);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::LoadMem { dst, addr_reg } => {
                let addr = match self.read_reg_checked(addr_reg) {
                    Ok(v) => v,
                    Err(trap) => return Some(trap),
                };
                let Ok(idx) = usize::try_from(addr) else {
                    return Some(VmOutcome::MemoryOutOfBounds);
                };
                let Some(&val) = self.mem.get(idx) else {
                    return Some(VmOutcome::MemoryOutOfBounds);
                };
                self.write_reg_checked(dst, val);
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::StoreMem { addr_reg, src } => {
                let addr = match self.read_reg_checked(addr_reg) {
                    Ok(v) => v,
                    Err(trap) => return Some(trap),
                };
                let val = match self.read_reg_checked(src) {
                    Ok(v) => v,
                    Err(trap) => return Some(trap),
                };
                let Ok(idx) = usize::try_from(addr) else {
                    return Some(VmOutcome::MemoryOutOfBounds);
                };
                let Some(cell) = self.mem.get_mut(idx) else {
                    return Some(VmOutcome::MemoryOutOfBounds);
                };
                *cell = val;
                self.pc = self.pc.saturating_add(1);
                None
            }
            Instr::Jmp { target } => {
                let Ok(next_pc) = usize::try_from(target) else {
                    return Some(VmOutcome::PcOutOfBounds);
                };
                self.pc = next_pc;
                None
            }
            Instr::BrZero { reg, target } => {
                let v = match self.read_reg_checked(reg) {
                    Ok(v) => v,
                    Err(trap) => return Some(trap),
                };
                if v == 0 {
                    let Ok(next_pc) = usize::try_from(target) else {
                        return Some(VmOutcome::PcOutOfBounds);
                    };
                    self.pc = next_pc;
                } else {
                    self.pc = self.pc.saturating_add(1);
                }
                None
            }
            Instr::Ret { reg } => match self.read_reg_checked(reg) {
                Ok(v) => Some(VmOutcome::Halted(v)),
                Err(trap) => Some(trap),
            },
        }
    }

    #[inline]
    fn read_pair(&self, r1: u16, r2: u16) -> Result<(i128, i128), VmOutcome> {
        let a = self.read_reg_checked(r1)?;
        let b = self.read_reg_checked(r2)?;
        Ok((a, b))
    }
}

fn scan_debug_program_resources(prog: &[Instr]) -> (Option<u16>, bool) {
    let mut max_reg: Option<u16> = None;
    let mut uses_mem = false;
    let mut record = |r: u16| {
        max_reg = Some(match max_reg {
            Some(cur) if cur >= r => cur,
            _ => r,
        });
    };
    for instr in prog {
        match *instr {
            Instr::LoadImm { dst, .. } => record(dst),
            Instr::Mov { dst, src } => {
                record(dst);
                record(src);
            }
            Instr::Add { dst, r1, r2 }
            | Instr::Sub { dst, r1, r2 }
            | Instr::Mul { dst, r1, r2 }
            | Instr::Div { dst, r1, r2 }
            | Instr::Mod { dst, r1, r2 }
            | Instr::CmpLt { dst, r1, r2 }
            | Instr::CmpEq { dst, r1, r2 }
            | Instr::BitAnd { dst, r1, r2 }
            | Instr::BitOr { dst, r1, r2 }
            | Instr::BitXor { dst, r1, r2 } => {
                record(dst);
                record(r1);
                record(r2);
            }
            Instr::LoadMem { dst, addr_reg } => {
                uses_mem = true;
                record(dst);
                record(addr_reg);
            }
            Instr::StoreMem { addr_reg, src } => {
                uses_mem = true;
                record(addr_reg);
                record(src);
            }
            Instr::Jmp { .. } => {}
            Instr::BrZero { reg, .. } | Instr::Ret { reg } => record(reg),
        }
    }
    (max_reg, uses_mem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm_run_with_mem;

    /// Sum integers `1..=n` in a loop (touches registers, branches, arithmetic, and memory).
    fn sum_loop_program(n: i128) -> Vec<Instr> {
        vec![
            // pc 0: r0 = 0 (acc)
            Instr::LoadImm { dst: 0, val: 0 },
            // pc 1: r1 = 1 (i)
            Instr::LoadImm { dst: 1, val: 1 },
            // pc 2: r2 = n + 1 (limit)
            Instr::LoadImm { dst: 2, val: n + 1 },
            // pc 3: r3 = 1 (const 1)
            Instr::LoadImm { dst: 3, val: 1 },
            // pc 4: r4 = 0 (mem addr 0)
            Instr::LoadImm { dst: 4, val: 0 },
            // pc 5: loop header: r5 = (r1 < r2)
            Instr::CmpLt {
                dst: 5,
                r1: 1,
                r2: 2,
            },
            // pc 6: if r5 == 0 goto 11
            Instr::BrZero { reg: 5, target: 11 },
            // pc 7: r0 = r0 + r1
            Instr::Add {
                dst: 0,
                r1: 0,
                r2: 1,
            },
            // pc 8: mem[0] = r0
            Instr::StoreMem {
                addr_reg: 4,
                src: 0,
            },
            // pc 9: r1 = r1 + r3
            Instr::Add {
                dst: 1,
                r1: 1,
                r2: 3,
            },
            // pc 10: goto 5
            Instr::Jmp { target: 5 },
            // pc 11: r6 = mem[0]
            Instr::LoadMem {
                dst: 6,
                addr_reg: 4,
            },
            // pc 12: ret r6
            Instr::Ret { reg: 6 },
        ]
    }

    #[test]
    fn step_one_matches_vm_run_with_mem_bit_for_bit() {
        let prog = sum_loop_program(80);
        let (expected_outcome, expected_steps) = vm_run_with_mem(&prog, 50_000, 16);

        let mut session = VmSession::new(prog, 50_000, 16);
        let final_outcome = loop {
            match session.step_one() {
                StepStatus::Stepped | StepStatus::BreakpointHit { .. } => {}
                StepStatus::Halted(outcome) => break outcome,
            }
        };

        assert_eq!(final_outcome, expected_outcome);
        assert_eq!(session.steps(), expected_steps);
        assert_eq!(final_outcome, VmOutcome::Halted(80 * 81 / 2));
    }

    #[test]
    fn breakpoints_step_back_goto_step_and_reverse_continue_across_checkpoints() {
        // 80 iterations * 6 instructions/iter > CHECKPOINT_INTERVAL (256), exercising multi-checkpoint rewind.
        let prog = sum_loop_program(80);
        let mut session = VmSession::new(prog, 50_000, 16);

        // Break at pc 7 (accumulator add inside loop)
        session.set_breakpoint(7);

        let st1 = session.continue_run();
        assert_eq!(st1, StepStatus::BreakpointHit { pc: 7 });
        let hit1_step = session.steps();
        let hit1_snap = session.snapshot();
        assert_eq!(session.read_reg(1), Some(1));

        // Continue to 50th iteration (> 256 steps)
        let mut last_hit_step = hit1_step;
        for _ in 0..55 {
            assert_eq!(session.continue_run(), StepStatus::BreakpointHit { pc: 7 });
            last_hit_step = session.steps();
        }
        assert!(last_hit_step > CHECKPOINT_INTERVAL);
        let mid_snap = session.snapshot();

        // Step one forward then step_back must restore mid_snap bit-for-bit
        assert_eq!(session.step_one(), StepStatus::Stepped);
        assert_eq!(session.steps(), last_hit_step + 1);
        assert!(session.step_back());
        assert_eq!(session.snapshot(), mid_snap);

        // reverse_continue must land on the immediately preceding hit at pc 7
        let rev = session.reverse_continue();
        assert_eq!(rev, StepStatus::BreakpointHit { pc: 7 });
        assert!(session.steps() < last_hit_step);
        assert_eq!(session.read_reg(1), mid_snap.regs[1].map(|v| v - 1));

        // goto_step back to hit1_step must reproduce hit1_snap bit-for-bit
        assert!(session.goto_step(hit1_step));
        assert_eq!(session.snapshot(), hit1_snap);

        // Clear breakpoints and finish to Halt
        session.clear_breakpoints();
        assert_eq!(
            session.continue_run(),
            StepStatus::Halted(VmOutcome::Halted(80 * 81 / 2))
        );
    }

    #[test]
    fn debug_table_queries_and_secret_redaction() {
        let mut fn_entries = BTreeMap::new();
        fn_entries.insert(String::from("transfer"), 0);

        let table = VmDebugTable {
            files: vec![String::from("src/ledger.gift")],
            pc_spans: vec![
                PcSpanEntry {
                    pc: 0,
                    file_id: 0,
                    line: 10,
                    col: 5,
                    ir_node_id: 101,
                    is_stmt: true,
                },
                PcSpanEntry {
                    pc: 1,
                    file_id: 0,
                    line: 11,
                    col: 5,
                    ir_node_id: 102,
                    is_stmt: true,
                },
            ],
            frames: vec![
                InlineFrameRange {
                    fn_name: String::from("transfer"),
                    start_pc: 0,
                    end_pc: 3,
                    call_file_id: 0,
                    call_line: 1,
                    depth: 0,
                },
                InlineFrameRange {
                    fn_name: String::from("authorize"),
                    start_pc: 1,
                    end_pc: 3,
                    call_file_id: 0,
                    call_line: 11,
                    depth: 1,
                },
            ],
            locals: vec![
                LocalVarRange {
                    name: String::from("amount"),
                    reg: 0,
                    start_pc: 0,
                    end_pc: 3,
                    type_name: String::from("Int"),
                    frame_depth: 0,
                    is_secret: false,
                },
                LocalVarRange {
                    name: String::from("api_key"),
                    reg: 1,
                    start_pc: 0,
                    end_pc: 3,
                    type_name: String::from("Secret<Int>"),
                    frame_depth: 1,
                    is_secret: true,
                },
            ],
            fn_entries,
        };

        assert_eq!(table.first_pc_for_line("src/ledger.gift", 11), Some(1));
        assert_eq!(table.span_at(1).map(|s| s.line), Some(11));
        let frames = table.frames_at(1);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].fn_name, "transfer");
        assert_eq!(frames[1].fn_name, "authorize");

        let prog = vec![
            Instr::LoadImm { dst: 0, val: 500 },
            Instr::LoadImm {
                dst: 1,
                val: 999_999,
            },
            Instr::Ret { reg: 0 },
        ];
        let mut session = VmSession::new(prog, 100, 0);
        assert_eq!(session.step_one(), StepStatus::Stepped);
        assert_eq!(session.step_one(), StepStatus::Stepped);

        let inspected = table.inspect_locals_at(2, &session);
        assert_eq!(inspected.len(), 2);
        assert_eq!(inspected[0].name, "amount");
        assert_eq!(inspected[0].display_value, "500");
        assert_eq!(inspected[1].name, "api_key");
        assert_eq!(inspected[1].display_value, "<redacted:Secret>");
        assert!(!inspected[1].display_value.contains("999999"));
    }
}
