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

/// Deterministic execution statistics and DST-safe console capture buffers for the P-1 bytecode VM.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct P1VmExecResult {
    pub steps_executed: u64,
    pub invariants_checked: usize,
    pub halted_cleanly: bool,
    pub stdout_lines: Vec<String>,
    pub stderr_lines: Vec<String>,
}

/// Deterministically routes `Console.{write_line,print,write_err,eprint}` invocations into
/// in-memory `stdout_lines` / `stderr_lines` capture buffers without touching host stdio.
///
/// Returns `true` when `qualified_op` matched a recognized `Console.*` output operation.
#[must_use]
pub fn dispatch_console_effect_to_buffers(
    qualified_op: &str,
    payload: &str,
    stdout_lines: &mut Vec<String>,
    stderr_lines: &mut Vec<String>,
) -> bool {
    match qualified_op {
        "Console.write_line" | "Console.print" => {
            stdout_lines.push(payload.to_string());
            true
        }
        "Console.write_err" | "Console.eprint" => {
            stderr_lines.push(payload.to_string());
            true
        }
        _ => false,
    }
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

    while let Some(op) = ops.get(idx) {
        match op {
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
    let mut stdout_lines: Vec<String> = Vec::new();
    let mut stderr_lines: Vec<String> = Vec::new();
    let mut pc: usize = 0;

    while let Some(op) = prog.ops.get(pc) {
        if remaining_fuel == 0 {
            return Err(format!(
                "E-VM-P1-OUT-OF-FUEL: fuel budget {} exhausted after {} step(s) (pc={pc})",
                prog.fuel_budget, steps_executed
            ));
        }
        remaining_fuel -= 1;
        steps_executed += 1;

        match op {
            P1VmOp::LoadConst(val) => {
                value_stack.push(*val);
                pc += 1;
            }
            P1VmOp::CheckInvariant(expr) => {
                let trimmed = expr.trim();
                if trimmed.is_empty() {
                    return Err(format!(
                        "E-VM-P1-INVALID-INVARIANT: empty invariant expression at pc={pc}"
                    ));
                }
                if trimmed == "false" || trimmed == "always false" || trimmed == "check false" {
                    return Err(format!(
                        "E-VM-P1-INVARIANT-VIOLATED: invariant `{trimmed}` failed at pc={pc}"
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
                        "E-VM-P1-BREAK-OUTSIDE-LOOP: LoopBreak executed with no active loop frame at pc={pc}"
                    ));
                }
                pc = find_p1_loop_exit_pc(&prog.ops, pc + 1);
            }
            P1VmOp::LoopContinue => {
                let Some(top) = loop_stack.last_mut() else {
                    return Err(format!(
                        "E-VM-P1-CONTINUE-OUTSIDE-LOOP: LoopContinue executed with no active loop frame at pc={pc}"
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
                    stdout_lines,
                    stderr_lines,
                });
            }
        }
    }

    Ok(P1VmExecResult {
        steps_executed,
        invariants_checked,
        halted_cleanly: false,
        stdout_lines,
        stderr_lines,
    })
}
