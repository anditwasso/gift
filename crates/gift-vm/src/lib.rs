#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! `gift-vm`: Register-based typed bytecode VM with weighted fuel metering,
//! checked integer arithmetic, and Path-C DDC expression compilation.
//!
//! 1:1 aligned with Lean 4 `Gift23_GiftVmBytecodeIsaAndFuel.lean` and Vol. 6 `GFVM1`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Vol. 6 `GFVM1` bytecode module wire-format magic header.
pub const GFVM1_MAGIC: &str = "GFVM1";

/// Register-based bytecode instructions for `gift-vm` (aligned with `Gift23.Instr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Instr {
    LoadImm { dst: u16, val: i128 },
    Mov { dst: u16, src: u16 },
    Add { dst: u16, r1: u16, r2: u16 },
    Sub { dst: u16, r1: u16, r2: u16 },
    Mul { dst: u16, r1: u16, r2: u16 },
    Jmp { target: usize },
    BrZero { reg: u16, target: usize },
    Ret { reg: u16 },
}

/// Positive weighted fuel cost per instruction (`>= 1` for every instruction;
/// `Mul` costs `2`, all other instructions cost `1`).
///
/// Aligned with `Gift23.fuelCost` and `Gift23.fuelCost_pos`.
pub const fn fuel_cost(i: &Instr) -> u64 {
    match i {
        Instr::LoadImm { .. } => 1,
        Instr::Mov { .. } => 1,
        Instr::Add { .. } => 1,
        Instr::Sub { .. } => 1,
        Instr::Mul { .. } => 2,
        Instr::Jmp { .. } => 1,
        Instr::BrZero { .. } => 1,
        Instr::Ret { .. } => 1,
    }
}

/// Terminal outcome of executing a `gift-vm` bytecode program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VmOutcome {
    Halted(i128),
    OutOfFuel,
    ArithmeticOverflow,
    PcOutOfBounds,
}

/// Serializable Vol. 6 `GFVM1` bytecode module container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gfvm1Module {
    pub magic: String,
    pub instructions: Vec<Instr>,
    pub wcf_upper_bound: Option<u64>,
}

impl Gfvm1Module {
    /// Construct a new `GFVM1` module envelope.
    pub fn new(instructions: Vec<Instr>, wcf_upper_bound: Option<u64>) -> Self {
        Self {
            magic: GFVM1_MAGIC.to_string(),
            instructions,
            wcf_upper_bound,
        }
    }
}

/// Execute a bytecode program under a strict weighted fuel budget.
///
/// Returns `(outcome, steps_executed)`.
///
/// Guarantees:
/// - Zero silent integer overflow (`checked_add`, `checked_sub`, `checked_mul`).
/// - Strict fuel decrement (`>= 1`) on every executed instruction.
/// - Guaranteed deterministic termination in `<= init_fuel` executed steps.
pub fn vm_run(prog: &[Instr], init_fuel: u64) -> (VmOutcome, u64) {
    let mut pc: usize = 0;
    let mut regs: BTreeMap<u16, i128> = BTreeMap::new();
    let mut fuel: u64 = init_fuel;
    let mut steps: u64 = 0;

    loop {
        let Some(instr) = prog.get(pc) else {
            return (VmOutcome::PcOutOfBounds, steps);
        };

        let cost = fuel_cost(instr);
        if fuel < cost {
            return (VmOutcome::OutOfFuel, steps);
        }

        fuel -= cost;
        steps += 1;

        match *instr {
            Instr::LoadImm { dst, val } => {
                regs.insert(dst, val);
                pc += 1;
            }
            Instr::Mov { dst, src } => {
                let v = regs.get(&src).copied().unwrap_or(0);
                regs.insert(dst, v);
                pc += 1;
            }
            Instr::Add { dst, r1, r2 } => {
                let a = regs.get(&r1).copied().unwrap_or(0);
                let b = regs.get(&r2).copied().unwrap_or(0);
                let Some(res) = a.checked_add(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                regs.insert(dst, res);
                pc += 1;
            }
            Instr::Sub { dst, r1, r2 } => {
                let a = regs.get(&r1).copied().unwrap_or(0);
                let b = regs.get(&r2).copied().unwrap_or(0);
                let Some(res) = a.checked_sub(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                regs.insert(dst, res);
                pc += 1;
            }
            Instr::Mul { dst, r1, r2 } => {
                let a = regs.get(&r1).copied().unwrap_or(0);
                let b = regs.get(&r2).copied().unwrap_or(0);
                let Some(res) = a.checked_mul(b) else {
                    return (VmOutcome::ArithmeticOverflow, steps);
                };
                regs.insert(dst, res);
                pc += 1;
            }
            Instr::Jmp { target } => {
                pc = target;
            }
            Instr::BrZero { reg, target } => {
                let v = regs.get(&reg).copied().unwrap_or(0);
                if v == 0 {
                    pc = target;
                } else {
                    pc += 1;
                }
            }
            Instr::Ret { reg } => {
                let v = regs.get(&reg).copied().unwrap_or(0);
                return (VmOutcome::Halted(v), steps);
            }
        }
    }
}

/// Arithmetic expression AST for Path-C DDC compiler-to-VM semantic equivalence
/// (aligned with `Gift23.ArithExpr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArithExpr {
    Lit(i128),
    Add(Box<ArithExpr>, Box<ArithExpr>),
    Sub(Box<ArithExpr>, Box<ArithExpr>),
    Mul(Box<ArithExpr>, Box<ArithExpr>),
}

/// Checked reference evaluator for `ArithExpr` returning `None` on `i128` overflow.
pub fn eval_expr_checked(e: &ArithExpr) -> Option<i128> {
    match e {
        ArithExpr::Lit(v) => Some(*v),
        ArithExpr::Add(e1, e2) => eval_expr_checked(e1)?.checked_add(eval_expr_checked(e2)?),
        ArithExpr::Sub(e1, e2) => eval_expr_checked(e1)?.checked_sub(eval_expr_checked(e2)?),
        ArithExpr::Mul(e1, e2) => eval_expr_checked(e1)?.checked_mul(eval_expr_checked(e2)?),
    }
}

/// Reference evaluator for `ArithExpr` (aligned with `Gift23.evalExpr`).
///
/// Uses checked arithmetic internally and panics if the expression overflows `i128`.
pub fn eval_expr(e: &ArithExpr) -> i128 {
    eval_expr_checked(e).expect("ArithExpr evaluation overflowed i128")
}

/// Static worst-case fuel upper bound `WCF_upper` for straight-line expression code
/// (aligned with `Gift23.wcfUpper`).
pub fn wcf_upper(e: &ArithExpr) -> u64 {
    match e {
        ArithExpr::Lit(_) => 1,
        ArithExpr::Add(e1, e2) => wcf_upper(e1)
            .saturating_add(wcf_upper(e2))
            .saturating_add(1),
        ArithExpr::Sub(e1, e2) => wcf_upper(e1)
            .saturating_add(wcf_upper(e2))
            .saturating_add(1),
        ArithExpr::Mul(e1, e2) => wcf_upper(e1)
            .saturating_add(wcf_upper(e2))
            .saturating_add(2),
    }
}

/// Compile an `ArithExpr` to straight-line register bytecode placing its result in `dst`,
/// using only registers `>= dst` (aligned with `Gift23.compileExpr` and `Gift23.compileExpr_sound`).
pub fn compile_expr(e: &ArithExpr, dst: u16) -> Vec<Instr> {
    let mut out = Vec::new();
    compile_expr_into(e, dst, &mut out);
    out
}

fn compile_expr_into(e: &ArithExpr, dst: u16, out: &mut Vec<Instr>) {
    match e {
        ArithExpr::Lit(v) => {
            out.push(Instr::LoadImm { dst, val: *v });
        }
        ArithExpr::Add(e1, e2) => {
            let tmp = dst
                .checked_add(1)
                .expect("register allocation exceeded u16::MAX");
            compile_expr_into(e1, dst, out);
            compile_expr_into(e2, tmp, out);
            out.push(Instr::Add {
                dst,
                r1: dst,
                r2: tmp,
            });
        }
        ArithExpr::Sub(e1, e2) => {
            let tmp = dst
                .checked_add(1)
                .expect("register allocation exceeded u16::MAX");
            compile_expr_into(e1, dst, out);
            compile_expr_into(e2, tmp, out);
            out.push(Instr::Sub {
                dst,
                r1: dst,
                r2: tmp,
            });
        }
        ArithExpr::Mul(e1, e2) => {
            let tmp = dst
                .checked_add(1)
                .expect("register allocation exceeded u16::MAX");
            compile_expr_into(e1, dst, out);
            compile_expr_into(e2, tmp, out);
            out.push(Instr::Mul {
                dst,
                r1: dst,
                r2: tmp,
            });
        }
    }
}
