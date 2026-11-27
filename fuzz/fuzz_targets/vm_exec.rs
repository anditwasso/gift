// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
#![no_main]
// NOTE: `#![forbid(unsafe_code)]` is intentionally omitted here because
// `libfuzzer_sys::fuzz_target!` expands to an `extern "C"` C-ABI symbol
// (`#[export_name = "rust_fuzzer_test_input"]`) with internal `unsafe` glue.
// All harness logic below and the fuzzed `gift-vm` crate are 100% safe Rust.

//! libFuzzer target: arbitrary bytecode streams and arithmetic expression ASTs into
//! `gift_vm` (`vm_run`, `fuel_cost`, `compile_expr`, `eval_expr_checked`, `wcf_upper`),
//! asserting zero panics, strict weighted fuel termination (`steps <= init_fuel`),
//! checked `i128` overflow trapping, and Path-C DDC compiler-to-VM equivalence.

use gift_vm::{
    ArithExpr, Instr, VmOutcome, compile_expr, eval_expr_checked, fuel_cost, vm_run, wcf_upper,
};
use libfuzzer_sys::fuzz_target;

const MAX_VM_INPUT_BYTES: usize = 16 * 1024;
const MAX_INSTRUCTIONS: usize = 256;
const MAX_FUZZ_FUEL: u64 = 4_096;
const MAX_EXPR_DEPTH: usize = 12;

struct ByteCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ByteCursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn next_u8(&mut self) -> u8 {
        if self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            b
        } else {
            0
        }
    }

    fn next_u16(&mut self) -> u16 {
        u16::from_le_bytes([self.next_u8(), self.next_u8()])
    }

    fn next_i128(&mut self) -> i128 {
        // Mix small values and extreme boundary values to hit checked_add/sub/mul edges.
        match self.next_u8() % 8 {
            0 => i128::MAX,
            1 => i128::MIN,
            2 => 0,
            3 => -1,
            4 => 1,
            5 => 2,
            _ => {
                let mut buf = [0u8; 16];
                for slot in &mut buf {
                    *slot = self.next_u8();
                }
                i128::from_le_bytes(buf)
            }
        }
    }
}

fn decode_expr(cur: &mut ByteCursor<'_>, depth: usize) -> ArithExpr {
    if depth == 0 || cur.remaining() == 0 {
        return ArithExpr::Lit(cur.next_i128());
    }
    match cur.next_u8() % 4 {
        0 => ArithExpr::Lit(cur.next_i128()),
        1 => ArithExpr::Add(
            Box::new(decode_expr(cur, depth - 1)),
            Box::new(decode_expr(cur, depth - 1)),
        ),
        2 => ArithExpr::Sub(
            Box::new(decode_expr(cur, depth - 1)),
            Box::new(decode_expr(cur, depth - 1)),
        ),
        _ => ArithExpr::Mul(
            Box::new(decode_expr(cur, depth - 1)),
            Box::new(decode_expr(cur, depth - 1)),
        ),
    }
}

fuzz_target!(|data: &[u8]| {
    if data.is_empty() || data.len() > MAX_VM_INPUT_BYTES {
        return;
    }

    // 1. Arbitrary register bytecode stream under bounded weighted fuel.
    let mut cur = ByteCursor::new(data);
    let init_fuel = (cur.next_u16() as u64) % (MAX_FUZZ_FUEL + 1);
    let instr_count = ((cur.next_u8() as usize) % MAX_INSTRUCTIONS).max(1);
    let mut prog = Vec::with_capacity(instr_count);
    for _ in 0..instr_count {
        if cur.remaining() == 0 {
            break;
        }
        let instr = match cur.next_u8() % 8 {
            0 => Instr::LoadImm {
                dst: cur.next_u8() as u16,
                val: cur.next_i128(),
            },
            1 => Instr::Mov {
                dst: cur.next_u8() as u16,
                src: cur.next_u8() as u16,
            },
            2 => Instr::Add {
                dst: cur.next_u8() as u16,
                r1: cur.next_u8() as u16,
                r2: cur.next_u8() as u16,
            },
            3 => Instr::Sub {
                dst: cur.next_u8() as u16,
                r1: cur.next_u8() as u16,
                r2: cur.next_u8() as u16,
            },
            4 => Instr::Mul {
                dst: cur.next_u8() as u16,
                r1: cur.next_u8() as u16,
                r2: cur.next_u8() as u16,
            },
            5 => Instr::Jmp {
                target: ((cur.next_u16() as usize) % (instr_count + 4)) as u32,
            },
            6 => Instr::BrZero {
                reg: cur.next_u8() as u16,
                target: ((cur.next_u16() as usize) % (instr_count + 4)) as u32,
            },
            _ => Instr::Ret {
                reg: cur.next_u8() as u16,
            },
        };
        assert!(fuel_cost(&instr) >= 1, "fuel_cost must be strictly positive");
        prog.push(instr);
    }

    let (outcome, steps) = vm_run(&prog, init_fuel);
    assert!(
        steps <= init_fuel,
        "VM executed more steps ({steps}) than initial fuel ({init_fuel})"
    );
    if init_fuel == 0 && !prog.is_empty() {
        assert_eq!(outcome, VmOutcome::OutOfFuel);
        assert_eq!(steps, 0);
    }

    // 2. Differential Path-C DDC check: `compile_expr` + `wcf_upper` vs `eval_expr_checked`.
    let mut expr_cur = ByteCursor::new(data);
    let expr = decode_expr(&mut expr_cur, MAX_EXPR_DEPTH);
    let Ok(mut compiled) = compile_expr(&expr, 0) else {
        return;
    };
    compiled.push(Instr::Ret { reg: 0 });
    let Ok(wcf) = wcf_upper(&expr) else {
        return;
    };
    let budget = wcf.saturating_add(1);
    let (expr_outcome, expr_steps) = vm_run(&compiled, budget);
    assert!(
        expr_steps <= budget,
        "compiled expression exceeded static WCF_upper + 1 fuel bound"
    );
    match eval_expr_checked(&expr) {
        Ok(expected) => {
            assert_eq!(
                expr_outcome,
                VmOutcome::Halted(expected),
                "Path-C DDC compiler-to-VM semantic mismatch"
            );
        }
        Err(_) => {
            assert_eq!(
                expr_outcome,
                VmOutcome::ArithmeticOverflow,
                "overflowing ArithExpr must trap with ArithmeticOverflow in gift-vm"
            );
        }
    }
});
