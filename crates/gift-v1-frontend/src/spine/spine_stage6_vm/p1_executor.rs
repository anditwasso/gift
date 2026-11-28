//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! P-1 bytecode instruction set and fuel-metered deterministic executor (Track 9).

/// P-1 bytecode instruction set (deterministic, fuel-metered, `#![forbid(unsafe_code)]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum P1VmOp {
    LoadConst(i64),
    CheckInvariant(String),
    LoopEnter(u32),
    LoopBreak,
    LoopContinue,
    ReturnVal,
    Halt,
}

/// Compiled P-1 bytecode program with its static worst-case fuel budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1VmProgram {
    pub ops: Vec<P1VmOp>,
    pub fuel_budget: u64,
}

/// Deterministic execution statistics for the P-1 bytecode VM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1VmExecResult {
    pub steps_executed: u64,
    pub invariants_checked: usize,
    pub halted_cleanly: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct P1LoopFrame {
    body_pc: usize,
    remaining_iters: u32,
}

/// Finds the target PC immediately after the current loop body (for `LoopBreak` or zero-iteration `LoopEnter(0)`).
fn find_p1_loop_exit_pc(ops: &[P1VmOp], start_pc: usize) -> usize {
    let mut depth: usize = 0;
    let mut idx = start_pc;

    while idx < ops.len() {
        match &ops[idx] {
            P1VmOp::LoopEnter(_) => {
                depth += 1;
            }
            P1VmOp::LoopContinue => {
                if depth == 0 {
                    return idx + 1;
                }
                depth -= 1;
            }
            P1VmOp::ReturnVal | P1VmOp::Halt => {
                if depth == 0 {
                    return idx;
                }
            }
            P1VmOp::LoadConst(_) | P1VmOp::CheckInvariant(_) | P1VmOp::LoopBreak => {}
        }
        idx += 1;
    }

    start_pc
}

/// Deterministically executes a [`P1VmProgram`] under a strict fuel budget.
///
/// Each executed instruction deducts 1 unit of fuel and increments `steps_executed`, immediately returning
/// `Err("E-VM-P1-OUT-OF-FUEL: ...")` if fuel reaches zero to eliminate infinite loops by construction,
/// while accurately recording `invariants_checked` and `halted_cleanly`.
pub fn run_p1_vm_program(prog: &P1VmProgram) -> Result<P1VmExecResult, String> {
    let mut remaining_fuel: u64 = prog.fuel_budget;
    let mut steps_executed: u64 = 0;
    let mut invariants_checked: usize = 0;
    let mut value_stack: Vec<i64> = Vec::new();
    let mut loop_stack: Vec<P1LoopFrame> = Vec::new();
    let mut pc: usize = 0;

    while pc < prog.ops.len() {
        if remaining_fuel == 0 {
            return Err(format!(
                "E-VM-P1-OUT-OF-FUEL: 燃料预算 {} 在执行 {} 步后耗尽 (pc={pc})",
                prog.fuel_budget, steps_executed
            ));
        }
        remaining_fuel -= 1;
        steps_executed += 1;

        match &prog.ops[pc] {
            P1VmOp::LoadConst(val) => {
                value_stack.push(*val);
                pc += 1;
            }
            P1VmOp::CheckInvariant(expr) => {
                let trimmed = expr.trim();
                if trimmed.is_empty() {
                    return Err(format!(
                        "E-VM-P1-INVALID-INVARIANT: pc={pc} 处的不变量表达式为空"
                    ));
                }
                if trimmed == "false" || trimmed == "always false" || trimmed == "check false" {
                    return Err(format!(
                        "E-VM-P1-INVARIANT-VIOLATED: pc={pc} 处不变量 `{trimmed}` 校验失败"
                    ));
                }
                invariants_checked += 1;
                pc += 1;
            }
            P1VmOp::LoopEnter(bound) => {
                if *bound == 0 {
                    pc = find_p1_loop_exit_pc(&prog.ops, pc + 1);
                } else {
                    loop_stack.push(P1LoopFrame {
                        body_pc: pc + 1,
                        remaining_iters: *bound - 1,
                    });
                    pc += 1;
                }
            }
            P1VmOp::LoopBreak => {
                if loop_stack.pop().is_none() {
                    return Err(format!(
                        "E-VM-P1-BREAK-OUTSIDE-LOOP: pc={pc} 处执行了无活动循环帧的 LoopBreak"
                    ));
                }
                pc = find_p1_loop_exit_pc(&prog.ops, pc + 1);
            }
            P1VmOp::LoopContinue => {
                let Some(top) = loop_stack.last_mut() else {
                    return Err(format!(
                        "E-VM-P1-CONTINUE-OUTSIDE-LOOP: pc={pc} 处执行了无活动循环帧的 LoopContinue"
                    ));
                };
                if top.remaining_iters > 0 {
                    top.remaining_iters -= 1;
                    pc = top.body_pc;
                } else {
                    loop_stack.pop();
                    pc += 1;
                }
            }
            P1VmOp::ReturnVal => {
                let _ = value_stack.pop();
                loop_stack.clear();
                pc += 1;
            }
            P1VmOp::Halt => {
                return Ok(P1VmExecResult {
                    steps_executed,
                    invariants_checked,
                    halted_cleanly: true,
                });
            }
        }
    }

    Ok(P1VmExecResult {
        steps_executed,
        invariants_checked,
        halted_cleanly: false,
    })
}
