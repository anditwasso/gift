// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use gift_vm::{
    ArithExpr, GFVM1_MAGIC, Gfvm1Module, Instr, VmOutcome, compile_expr, eval_expr, fuel_cost,
    vm_run, wcf_upper,
};

#[test]
fn gate36_infinite_loop_halts_with_out_of_fuel_within_exact_budget() {
    let prog = [Instr::Jmp { target: 0 }];
    assert_eq!(fuel_cost(&prog[0]), 1);

    for budget in [0_u64, 1, 7, 100, 10_000] {
        let (outcome, steps) = vm_run(&prog, budget);
        assert_eq!(outcome, VmOutcome::OutOfFuel);
        assert_eq!(steps, budget);
        assert!(steps <= budget);
    }

    // Determinism check: identical inputs always produce identical outcomes and step counts.
    let run1 = vm_run(&prog, 250);
    let run2 = vm_run(&prog, 250);
    assert_eq!(run1, run2);
}

#[test]
fn gate36_i128_max_plus_one_halts_with_arithmetic_overflow() {
    let prog_add = [
        Instr::LoadImm {
            dst: 0,
            val: i128::MAX,
        },
        Instr::LoadImm { dst: 1, val: 1 },
        Instr::Add {
            dst: 2,
            r1: 0,
            r2: 1,
        },
        Instr::Ret { reg: 2 },
    ];
    let (outcome, steps) = vm_run(&prog_add, 10);
    assert_eq!(outcome, VmOutcome::ArithmeticOverflow);
    assert_eq!(steps, 3);

    // Also verify checked_sub and checked_mul overflow traps cleanly.
    let prog_sub = [
        Instr::LoadImm {
            dst: 0,
            val: i128::MIN,
        },
        Instr::LoadImm { dst: 1, val: 1 },
        Instr::Sub {
            dst: 2,
            r1: 0,
            r2: 1,
        },
        Instr::Ret { reg: 2 },
    ];
    assert_eq!(vm_run(&prog_sub, 10), (VmOutcome::ArithmeticOverflow, 3));

    let prog_mul = [
        Instr::LoadImm {
            dst: 0,
            val: i128::MAX,
        },
        Instr::LoadImm { dst: 1, val: 2 },
        Instr::Mul {
            dst: 2,
            r1: 0,
            r2: 1,
        },
        Instr::Ret { reg: 2 },
    ];
    assert_eq!(vm_run(&prog_mul, 10), (VmOutcome::ArithmeticOverflow, 3));
}

#[test]
fn gate36_path_c_ddc_equivalence_complex_nested_expr() {
    // ((7 + (20 - 5)) * ((3 * -4) - (10 + -2))) + ((9 * 9) - (-15 * 2))
    let expr = ArithExpr::Add(
        Box::new(ArithExpr::Mul(
            Box::new(ArithExpr::Add(
                Box::new(ArithExpr::Lit(7)),
                Box::new(ArithExpr::Sub(
                    Box::new(ArithExpr::Lit(20)),
                    Box::new(ArithExpr::Lit(5)),
                )),
            )),
            Box::new(ArithExpr::Sub(
                Box::new(ArithExpr::Mul(
                    Box::new(ArithExpr::Lit(3)),
                    Box::new(ArithExpr::Lit(-4)),
                )),
                Box::new(ArithExpr::Add(
                    Box::new(ArithExpr::Lit(10)),
                    Box::new(ArithExpr::Lit(-2)),
                )),
            )),
        )),
        Box::new(ArithExpr::Sub(
            Box::new(ArithExpr::Mul(
                Box::new(ArithExpr::Lit(9)),
                Box::new(ArithExpr::Lit(9)),
            )),
            Box::new(ArithExpr::Mul(
                Box::new(ArithExpr::Lit(-15)),
                Box::new(ArithExpr::Lit(2)),
            )),
        )),
    );

    let expected = eval_expr(&expr).expect("eval_expr must succeed");
    assert_eq!(expected, -329);

    let mut prog = compile_expr(&expr, 0).expect("compile_expr must succeed");
    prog.push(Instr::Ret { reg: 0 });

    let wcf = wcf_upper(&expr).expect("wcf_upper must succeed");
    let budget = wcf + 1;
    let (outcome, steps) = vm_run(&prog, budget);
    assert_eq!(outcome, VmOutcome::Halted(expected));
    assert!(steps <= budget);

    // Tightness check: one fuel less than wcf_upper(e) + 1 runs out of fuel before Ret.
    let (tight_outcome, tight_steps) = vm_run(&prog, wcf);
    assert_eq!(tight_outcome, VmOutcome::OutOfFuel);
    assert!(tight_steps <= wcf);
}

#[test]
fn gate36_branch_mov_pc_oob_and_gfvm1_serde() {
    // Sum 1..=5 using BrZero + Mov + Add + Sub + Jmp.
    // r0 = counter (5), r1 = acc (0), r2 = 1
    let prog = vec![
        Instr::LoadImm { dst: 0, val: 5 },
        Instr::LoadImm { dst: 1, val: 0 },
        Instr::LoadImm { dst: 2, val: 1 },
        // pc = 3: loop header
        Instr::BrZero { reg: 0, target: 7 },
        Instr::Add {
            dst: 1,
            r1: 1,
            r2: 0,
        },
        Instr::Sub {
            dst: 0,
            r1: 0,
            r2: 2,
        },
        Instr::Jmp { target: 3 },
        // pc = 7: exit
        Instr::Mov { dst: 3, src: 1 },
        Instr::Ret { reg: 3 },
    ];

    let (outcome, steps) = vm_run(&prog, 100);
    assert_eq!(outcome, VmOutcome::Halted(15));
    assert!(steps <= 100);

    // PC out of bounds when falling off the end without Ret.
    let (oob_outcome, oob_steps) = vm_run(&[Instr::LoadImm { dst: 0, val: 42 }], 10);
    assert_eq!(oob_outcome, VmOutcome::PcOutOfBounds);
    assert_eq!(oob_steps, 1);

    // GFVM1 JSON round-trip check.
    let module = Gfvm1Module::new(prog, Some(100));
    assert_eq!(module.magic, GFVM1_MAGIC);
    let json = serde_json::to_string(&module).expect("serialize GFVM1 module");
    let decoded: Gfvm1Module = serde_json::from_str(&json).expect("deserialize GFVM1 module");
    assert_eq!(decoded, module);
}


#[test]
fn property_500_vm_eval_equivalence_and_fuel_monotonicity() {
    let mut state: u64 = 0xD1B5_4A32_D192_ED03;
    let next_i128 = |s: &mut u64| -> i128 {
        let mut x = *s;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *s = x;
        ((x % 2001) as i128) - 1000
    };
    for _ in 0..500 {
        let a = next_i128(&mut state);
        let b = next_i128(&mut state);
        let c = next_i128(&mut state);
        let expr = ArithExpr::Add(
            Box::new(ArithExpr::Mul(
                Box::new(ArithExpr::Lit(a)),
                Box::new(ArithExpr::Lit(b)),
            )),
            Box::new(ArithExpr::Lit(c)),
        );
        let expected = a * b + c;
        let mut code = compile_expr(&expr, 0).expect("compile_expr must succeed");
        code.push(Instr::Ret { reg: 0 });
        let budget = wcf_upper(&expr)
            .expect("wcf_upper must succeed")
            .saturating_add(1);
        let (outcome, steps) = vm_run(&code, budget);
        assert_eq!(outcome, VmOutcome::Halted(expected));
        assert!(steps <= budget);
        if steps > 1 {
            let (oof, _) = vm_run(&code, steps - 1);
            assert_eq!(oof, VmOutcome::OutOfFuel);
        }
    }
}
