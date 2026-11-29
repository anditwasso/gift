//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Unit tests for Stage 5 -> 6 `gift-vm` bridge and P-1 bytecode VM compiler/executor.

use std::collections::BTreeSet;

use super::*;

const ERR_E_SYN_P1_FORBIDDEN_SEMICOLON: &str = "E-SYN-P1-FORBIDDEN-SEMICOLON";
const ERR_E_VM_ARITH_OVERFLOW: &str = "E-VM-ARITH-OVERFLOW";
const ERR_E_VM_DIV_BY_ZERO: &str = "E-VM-DIV-BY-ZERO";
const ERR_E_VM_BREAK_OUTSIDE_LOOP: &str = "E-VM-BREAK-OUTSIDE-LOOP";
const ERR_E_VM_OUT_OF_FUEL: &str = "E-VM-OUT-OF-FUEL";
const ERR_E_VM_P1_BREAK_OUTSIDE_LOOP: &str = "E-VM-P1-BREAK-OUTSIDE-LOOP";
const ERR_E_VM_P1_OUT_OF_FUEL: &str = "E-VM-P1-OUT-OF-FUEL";
const ERR_E_VM_RECURSION_LIMIT: &str = "E-VM-RECURSION-LIMIT";
const ERR_E_VM_TYPE_TRAP: &str = "E-VM-TYPE-TRAP";
use crate::vm_full_compiler::VmOp;
use crate::{BinOp, Block, Expr, FnDecl, Stmt, parse};

#[test]
fn short_circuit_skips_faulting_right_operand_and_preserves_required_faults() {
    for (operator, left, expected) in [("&&", false, false), ("||", true, true)] {
        let source =
            format!("fn main() -> Bool {{ let left = {left}; left {operator} (1 /? 0 == 0) }}");
        let program = parse(&source).expect("short-circuit source must parse");
        let result = run_program_on_vm(&program, "main", None)
            .expect("skipped operand must not divide by zero");
        assert_eq!(result.value, VmVal::Bool(expected));
        assert!(result.fuel_used <= result.wcf_upper);
    }
    for (operator, left) in [("&&", true), ("||", false)] {
        let source =
            format!("fn main() -> Bool {{ let left = {left}; left {operator} (1 /? 0 == 0) }}");
        let program = parse(&source).expect("evaluated operand source must parse");
        let error = run_program_on_vm(&program, "main", None)
            .expect_err("required operand must preserve its arithmetic fault");
        assert!(error.starts_with(ERR_E_VM_DIV_BY_ZERO), "{error}");
    }
}

#[test]
fn short_circuit_preserves_boolean_truth_table_and_effect_order() {
    for left in [false, true] {
        for right in [false, true] {
            for (operator, expected) in [("&&", left && right), ("||", left || right)] {
                let source = format!(
                    "fn main() -> Bool {{ let left = {left}; let right = {right}; left {operator} right }}"
                );
                let program = parse(&source).expect("Boolean source must parse");
                let result = run_program_on_vm(&program, "main", None)
                    .expect("Boolean expression must execute");
                assert_eq!(result.value, VmVal::Bool(expected));
            }
        }
    }
    let source = r#"
        effect Console { fn write_line(msg: Str) -> Int; }
        fn main() -> Bool {
            let skipped_and = false && (Console.write_line("skipped and") == 0);
            let skipped_or = true || (Console.write_line("skipped or") == 0);
            let evaluated_and = true && (Console.write_line("and") == 0);
            let evaluated_or = false || (Console.write_line("or") == 0);
            skipped_or
        }
    "#;
    let program = parse(source).expect("short-circuit effect program must parse");
    let mut effects = EffectHandlerTable::new();
    effects.register("Console", "write_line", VmVal::Int(0));
    let result = run_program_on_vm_with_effects(&program, "main", None, &mut effects)
        .expect("short-circuit effect program must execute");
    assert_eq!(result.value, VmVal::Bool(true));
    assert_eq!(
        result.stdout_lines,
        vec!["and".to_string(), "or".to_string()]
    );
    assert!(result.fuel_used <= result.wcf_upper);
}

#[test]
fn short_circuit_preserves_early_return_from_evaluated_operand() {
    for (expression, expected) in [
        ("true && { return false; true }", false),
        ("false || { return true; false }", true),
        ("false && { return true; true }", false),
        ("true || { return false; false }", true),
        ("{ return true; false } && false", true),
    ] {
        let source = format!("fn main() -> Bool {{ {expression} }}");
        let program = parse(&source).expect("early-return operand must parse");
        let result =
            run_program_on_vm(&program, "main", None).expect("early-return operand must execute");
        assert_eq!(result.value, VmVal::Bool(expected), "{expression}");
        assert!(result.fuel_used <= result.wcf_upper);
    }
}

#[test]
fn test_arithmetic_and_if_else() {
    let src = r#"
        fn main() -> Int {
            let a = 15;
            let b = -5;
            let c = a +? (b *? -3);
            if c > 25 {
                if c <= 30 {
                    c -? 4
                } else {
                    0
                }
            } else {
                -1
            }
        }
    "#;

    let prog = parse(src).expect("should parse arithmetic + if/else program");
    let run = run_program_on_vm(&prog, "main", None).expect("VM run should succeed");
    assert_eq!(run.entry_fn, "main");
    assert_eq!(run.value, VmVal::Int(26));
    assert!(run.fuel_used <= run.wcf_upper);
    assert!(run.fuel_used > 0);
}

#[test]
fn test_var_and_bounded_for_loop_sum_4950() {
    let src = r#"
        fn main() -> Int {
            var sum = 0;
            for i in 0..100 {
                sum = sum + i;
            }
            return sum;
        }
    "#;

    let prog = parse(src).expect("should parse bounded for loop program");
    let run = run_program_on_vm(&prog, "main", None).expect("VM loop run should succeed");
    assert_eq!(run.value, VmVal::Int(4950));
    assert_eq!(run.fuel_used, run.wcf_upper);

    let trap = run_program_on_vm(&prog, "main", Some(run.wcf_upper - 1));
    assert!(
        matches!(trap, Err(ref msg) if msg.contains(ERR_E_VM_OUT_OF_FUEL)),
        "expected OutOfFuel at wcf_upper - 1, got {trap:?}"
    );
}

#[test]
fn test_record_literal_and_field_access() {
    let src = r#"
        type Ledger = {
            from_bal: Int,
            to_bal: Int,
            fee: Int,
        };

        fn main() -> Int {
            let ledger = Ledger {
                from_bal: 1000,
                to_bal: 250,
                fee: 15,
            };
            let net_from = ledger.from_bal -? ledger.fee;
            return net_from +? ledger.to_bal;
        }
    "#;

    let prog = parse(src).expect("should parse record literal program");
    let run = run_program_on_vm(&prog, "main", None).expect("VM record run should succeed");
    assert_eq!(run.value, VmVal::Int(1235));
    assert!(run.fuel_used <= run.wcf_upper);
}

#[test]
fn test_enum_variant_and_match() {
    let src = r#"
        type TxKind = Transfer | Fee | Refund;

        fn score(kind: TxKind) -> Int {
            match kind {
                TxKind.Transfer => 100,
                TxKind.Fee => 25,
                TxKind.Refund => 50,
            }
        }

        fn main() -> Int {
            let a = score(TxKind.Fee);
            let b = score(TxKind.Refund);
            return a +? b;
        }
    "#;

    let prog = parse(src).expect("should parse enum + match program");
    let run = run_program_on_vm(&prog, "main", None).expect("VM match run should succeed");
    assert_eq!(run.value, VmVal::Int(75));
    assert!(run.fuel_used <= run.wcf_upper);
}

#[test]
fn test_pure_helper_function_call_inlining() {
    let src = r#"
        fn square(x: Int) -> Int {
            return x *? x;
        }

        fn sum_of_squares(a: Int, b: Int) -> Int {
            let sa = square(a);
            let sb = square(b);
            return sa +? sb;
        }

        fn main() -> Int {
            let base = 3;
            let piped = 4 |> square;
            return sum_of_squares(base, 4) +? piped;
        }
    "#;

    let prog = parse(src).expect("should parse helper call program");
    let run = run_program_on_vm(&prog, "main", None).expect("VM helper run should succeed");
    // sum_of_squares(3, 4) = 9 + 16 = 25; piped = 16; total = 41.
    assert_eq!(run.value, VmVal::Int(41));
    assert!(run.fuel_used <= run.wcf_upper);
}

#[test]
fn test_checked_overflow_and_fuel_exhaustion_traps() {
    let overflow_src = r#"
        fn main() -> Int {
            let max = 170141183460469231731687303715884105727;
            return max +? 1;
        }
    "#;

    let overflow_prog = parse(overflow_src).expect("should parse overflow program");
    let overflow_res = run_program_on_vm(&overflow_prog, "main", None);
    assert!(
        matches!(overflow_res, Err(ref msg) if msg.contains(ERR_E_VM_ARITH_OVERFLOW)),
        "expected checked overflow trap, got {overflow_res:?}"
    );

    let fuel_src = r#"
        fn main() -> Int {
            var acc = 1;
            for i in 0..20 {
                acc = acc +? i;
            }
            return acc;
        }
    "#;

    let fuel_prog = parse(fuel_src).expect("should parse fuel trap program");
    let fuel_res = run_program_on_vm(&fuel_prog, "main", Some(5));
    assert!(
        matches!(fuel_res, Err(ref msg) if msg.contains(ERR_E_VM_OUT_OF_FUEL)),
        "expected fuel exhaustion trap, got {fuel_res:?}"
    );
}

#[test]
fn test_str_lit_comparison_and_effect_perform_lowering() {
    let str_src = r#"
        fn main() -> Int {
            let tag = "settlement_v1";
            if tag == "settlement_v1" {
                if tag != "other" {
                    1
                } else {
                    0
                }
            } else {
                0
            }
        }
    "#;

    let str_prog = parse(str_src).expect("should parse string literal program");
    let str_run = run_program_on_vm(&str_prog, "main", None).expect("str run should succeed");
    assert_eq!(str_run.value, VmVal::Int(1));

    let str_ret_src = r#"
        fn main() -> Str {
            return "vip";
        }
    "#;

    let str_ret_prog = parse(str_ret_src).expect("should parse string return program");
    let str_ret_run =
        run_program_on_vm(&str_ret_prog, "main", None).expect("str return run should succeed");
    assert_eq!(str_ret_run.value, VmVal::Str("vip".to_string()));

    let eff_src = r#"
        effect Audit {
            fn log(code: Int) -> Int;
        }

        fn main() -> Int {
            return Audit.log(7);
        }
    "#;

    let eff_prog = parse(eff_src).expect("should parse effect perform program");
    let eff_compiled =
        compile_program_to_vm(&eff_prog, "main").expect("effect perform should lower to VmOp");
    assert!(
        eff_compiled.ops.contains(&VmOp::PerformEffect {
            effect: "Audit".to_string(),
            op: "log".to_string(),
            arity: 1,
        }),
        "expected PerformEffect op in lowered bytecode, got {:?}",
        eff_compiled.ops
    );
}

#[test]
fn test_nested_helper_calls_f_g_h_and_recursion_limit() {
    let src = r#"
        type OpKind = Add | Boost;
        type Step = {
            base: Int,
            delta: Int,
        };

        fn h(x: Int, kind: OpKind) -> Int {
            if x < 0 {
                return -x;
            } else {
                match kind {
                    OpKind.Add => x +? 1,
                    OpKind.Boost => x *? 2,
                }
            }
        }

        fn g(limit: Int, kind: OpKind) -> Int {
            var acc = 0;
            for i in 0..limit {
                let step = Step {
                    base: i,
                    delta: h(i, kind),
                };
                acc = acc +? step.base +? step.delta;
            }
            return acc;
        }

        fn f(n: Int) -> Int {
            let a = g(n, OpKind.Add);
            let b = g(n, OpKind.Boost);
            let neg = -5;
            return a +? b +? neg;
        }

        fn main() -> Int {
            return f(4);
        }
    "#;

    let prog = parse(src).expect("should parse nested helper f -> g -> h program");
    let run = run_program_on_vm(&prog, "main", None).expect("nested helper run should succeed");
    // g(4, Add) = 16, g(4, Boost) = 18, neg = -5 => 29.
    assert_eq!(run.value, VmVal::Int(29));
    assert!(run.fuel_used <= run.wcf_upper);

    let cycle_src = r#"
        fn ping(x: Int) -> Int {
            return pong(x +? 1);
        }

        fn pong(x: Int) -> Int {
            return ping(x +? 1);
        }

        fn main() -> Int {
            return ping(0);
        }
    "#;

    let cycle_prog = parse(cycle_src).expect("should parse mutual recursion program");
    let cycle_res = compile_program_to_vm(&cycle_prog, "main");
    assert!(
        matches!(cycle_res, Err(ref msg) if msg.contains(ERR_E_VM_RECURSION_LIMIT)),
        "expected E-VM-RECURSION-LIMIT on mutual recursion cycle, got {cycle_res:?}"
    );
}

#[test]
fn test_for_loop_with_match_and_record_field_access() {
    let src = r#"
        type Mode = Credit | Debit | Fee;
        type Entry = {
            amount: Int,
            mode: Mode,
        };

        fn main() -> Int {
            var total = 0;
            for i in 0..4 {
                for j in 0..2 {
                    let mode = if j == 0 {
                        Mode.Credit
                    } else {
                        if i >= 2 {
                            Mode.Fee
                        } else {
                            Mode.Debit
                        }
                    };
                    let entry = Entry {
                        amount: (i +? 1) *? 10,
                        mode: mode,
                    };
                    let signed = match entry.mode {
                        Mode.Credit => entry.amount,
                        Mode.Debit => -entry.amount,
                        Mode.Fee => entry.amount -? 5,
                    };
                    if signed > 0 {
                        total = total +? signed;
                    } else {
                        total = total +? signed;
                    }
                }
            }
            return total;
        }
    "#;

    let prog = parse(src).expect("should parse nested for + match + record program");
    let run = run_program_on_vm(&prog, "main", None).expect("loop match record run should succeed");
    // (10 - 10) + (20 - 20) + (30 + 25) + (40 + 35) = 130.
    assert_eq!(run.value, VmVal::Int(130));
    assert!(run.fuel_used <= run.wcf_upper);
}

#[test]
fn test_decimal_and_duration_lit_evaluation() {
    let src = r#"
        fn main() -> Int {
            let price = 12.50d;
            let fee = 0.75d;
            let timeout = 2s;
            let grace = 500ms;
            let total_cents = price +? fee;
            let total_ms = timeout +? grace;
            return total_cents +? total_ms;
        }
    "#;

    let prog = parse(src).expect("should parse decimal + duration program");
    let run = run_program_on_vm(&prog, "main", None).expect("decimal/duration run should succeed");
    // 1250 + 75 + 2000 + 500 = 3825.
    assert_eq!(run.value, VmVal::Int(3825));
    assert!(run.fuel_used <= run.wcf_upper);
}

#[test]
fn test_comparison_operator_parity() {
    let src = r#"
        fn cmp_mask(a: Int, b: Int) -> Int {
            let b0 = if a == b { 1 } else { 0 };
            let b1 = if a != b { 2 } else { 0 };
            let b2 = if a < b { 4 } else { 0 };
            let b3 = if a <= b { 8 } else { 0 };
            let b4 = if a > b { 16 } else { 0 };
            let b5 = if a >= b { 32 } else { 0 };
            return b0 +? b1 +? b2 +? b3 +? b4 +? b5;
        }

        fn main() -> Int {
            let m_lt = cmp_mask(-10, 5);
            let m_eq = cmp_mask(7, 7);
            let m_gt = cmp_mask(9, -3);
            return (m_lt *? 10000) +? (m_eq *? 100) +? m_gt;
        }
    "#;

    let prog = parse(src).expect("should parse comparison parity program");
    let run = run_program_on_vm(&prog, "main", None).expect("comparison parity run should succeed");
    // m_lt = 2 + 4 + 8 = 14, m_eq = 1 + 8 + 32 = 41, m_gt = 2 + 16 + 32 = 50 => 144150.
    assert_eq!(run.value, VmVal::Int(144150));
    assert!(run.fuel_used <= run.wcf_upper);
}

#[test]
fn test_p1_compile_and_run_deterministic_invariants_and_bounded_loop() {
    let src = r#"
        decide settle(amount: Int) -> Int {
            always amount >= 0
            bind fee = 5
            for i in 0..4 {
                check i < 4
                bind step = 1
            }
            amount
        }
    "#;

    let prog = compile_p1_source_to_vm(src).expect("valid P-1 source should compile to VM ops");
    assert!(prog.ops.contains(&P1VmOp::LoopEnter(4)));
    assert!(prog.ops.contains(&P1VmOp::LoadConst(5)));
    assert!(prog.ops.contains(&P1VmOp::LoadConst(1)));
    assert!(prog.ops.contains(&P1VmOp::ReturnVal));
    assert_eq!(prog.ops.last(), Some(&P1VmOp::Halt));
    assert!(prog.fuel_budget >= prog.ops.len() as u64);

    let res = run_p1_vm_program(&prog).expect("fuel-metered execution should halt cleanly");
    assert!(res.halted_cleanly);
    // 1 outer `always` + 4 iterations * 1 inner `check` = 5 invariants checked.
    assert_eq!(res.invariants_checked, 5);
    // 1 CheckInvariant + 1 LoadConst(5) + 1 LoopEnter(4) + 4*(CheckInvariant + LoadConst(1) + LoopContinue) + 1 ReturnVal + 1 Halt = 17.
    assert_eq!(res.steps_executed, 17);
    assert_eq!(res.steps_executed, prog.fuel_budget);
}

#[test]
fn test_p1_compile_within_loop_and_early_break() {
    let src = r#"
        fn bounded_scan() -> Int {
            for item in items within 10 {
                keep item >= 0
                break
            }
            0
        }
    "#;

    let prog = compile_p1_source_to_vm(src).expect("within + break P-1 source should compile");
    assert!(prog.ops.contains(&P1VmOp::LoopEnter(10)));
    assert!(prog.ops.contains(&P1VmOp::LoopBreak));

    let res = run_p1_vm_program(&prog).expect("early break should halt cleanly");
    assert!(res.halted_cleanly);
    assert_eq!(res.invariants_checked, 1);
    // LoopEnter(10) + CheckInvariant + LoopBreak + LoadConst(0) + ReturnVal + Halt = 6.
    assert_eq!(res.steps_executed, 6);
    assert!(res.steps_executed < prog.fuel_budget);
}

#[test]
fn test_p1_vm_fuel_exhaustion_prevents_infinite_loop() {
    let runaway = P1VmProgram {
        ops: vec![
            P1VmOp::LoopEnter(100_000),
            P1VmOp::CheckInvariant("keep true".to_string()),
            P1VmOp::LoopContinue,
            P1VmOp::Halt,
        ],
        fuel_budget: 7,
    };

    let err = run_p1_vm_program(&runaway).expect_err("tight fuel budget must trap");
    assert!(err.contains(ERR_E_VM_P1_OUT_OF_FUEL));

    let zero_fuel = P1VmProgram {
        ops: vec![P1VmOp::Halt],
        fuel_budget: 0,
    };
    let err_zero = run_p1_vm_program(&zero_fuel).expect_err("zero fuel must trap immediately");
    assert!(err_zero.contains(ERR_E_VM_P1_OUT_OF_FUEL));
}

#[test]
fn test_p1_vm_zero_iteration_loop_and_surface_rejection() {
    let zero_iter_prog = P1VmProgram {
        ops: vec![
            P1VmOp::LoopEnter(0),
            P1VmOp::CheckInvariant("check skipped".to_string()),
            P1VmOp::LoopContinue,
            P1VmOp::Halt,
        ],
        fuel_budget: 4,
    };
    let res = run_p1_vm_program(&zero_iter_prog).expect("zero-iteration loop should skip body");
    assert!(res.halted_cleanly);
    assert_eq!(res.invariants_checked, 0);
    assert_eq!(res.steps_executed, 2);

    let invalid_semicolon = "fn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
    let errs =
        compile_p1_source_to_vm(invalid_semicolon).expect_err("P-1 surface must reject semicolons");
    assert!(
        errs.iter()
            .any(|e| e.contains(ERR_E_SYN_P1_FORBIDDEN_SEMICOLON))
    );

    let invalid_break = "fn bad() -> Int {\n    break\n}\n";
    let break_errs = compile_p1_source_to_vm(invalid_break)
        .expect_err("break outside loop must fail compilation");
    assert!(
        break_errs
            .iter()
            .any(|e| e.contains(ERR_E_VM_P1_BREAK_OUTSIDE_LOOP))
    );
}

#[test]
fn test_p1_compile_and_run_directly_from_program_ir() {
    let ir_program = crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: vec![crate::DesignDecl {
            name: "Vault".to_owned(),
            states: vec![crate::DesignStateDecl {
                name: "balance".to_owned(),
                ty: crate::Type::Int,
                init: 0,
                span: crate::Span::zero(),
            }],
            transitions: Vec::new(),
            specs: vec![crate::DesignSpecItem::Must(Expr::BinOp {
                op: BinOp::Ge,
                lhs: Box::new(Expr::Var("balance".to_owned())),
                rhs: Box::new(Expr::IntLit(0)),
            })],
            span: crate::Span::zero(),
        }],
        functions: vec![FnDecl {
            name: "settle".to_owned(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: crate::Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: vec![
                    Stmt::Let {
                        name: "fee".to_owned(),
                        ty: Some(crate::Type::Int),
                        value: Expr::IntLit(5),
                        span: crate::Span::zero(),
                    },
                    Stmt::For {
                        var: "i".to_owned(),
                        start: Expr::IntLit(0),
                        end: Expr::IntLit(4),
                        body: Block {
                            stmts: vec![
                                Stmt::Expr {
                                    expr: Expr::Call {
                                        name: "check".to_owned(),
                                        args: vec![Expr::BinOp {
                                            op: BinOp::Lt,
                                            lhs: Box::new(Expr::Var("i".to_owned())),
                                            rhs: Box::new(Expr::IntLit(4)),
                                        }],
                                    },
                                    span: crate::Span::zero(),
                                },
                                Stmt::Let {
                                    name: "step".to_owned(),
                                    ty: None,
                                    value: Expr::IntLit(1),
                                    span: crate::Span::zero(),
                                },
                            ],
                            tail: None,
                            span: crate::Span::zero(),
                        },
                        span: crate::Span::zero(),
                    },
                ],
                tail: Some(Box::new(Expr::IntLit(10))),
                span: crate::Span::zero(),
            },
            span: crate::Span::zero(),
        }],
    };

    let vm_prog = compile_p1_program_to_vm(&ir_program, "")
        .expect("IR-based P-1 VM compilation should succeed");
    assert!(vm_prog.ops.contains(&P1VmOp::LoopEnter(4)));
    assert!(vm_prog.ops.contains(&P1VmOp::LoadConst(5)));
    assert!(vm_prog.ops.contains(&P1VmOp::LoadConst(1)));
    assert_eq!(vm_prog.ops.last(), Some(&P1VmOp::Halt));

    let res = run_p1_vm_program(&vm_prog).expect("IR-compiled VM program should execute cleanly");
    assert!(res.halted_cleanly);
    assert_eq!(res.invariants_checked, 5);
    assert!(res.steps_executed <= vm_prog.fuel_budget);
}
#[test]
fn test_vm_list_index_get_and_index_set_bounds_checked() {
    use crate::{BinOp, Block, Expr, FnDecl, Program, Span, Stmt, Type};

    let span = Span::zero();
    let idx_expr = |i: i128, intrinsic: &str| Expr::Call {
        name: intrinsic.to_string(),
        args: vec![Expr::Var("xs".to_string()), Expr::IntLit(i)],
    };

    let prog = Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        specs: Vec::new(),
        functions: vec![FnDecl {
            name: "main".to_string(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Int,
            effects: std::collections::BTreeSet::new(),
            body: Block {
                stmts: vec![
                    Stmt::Var {
                        name: "xs".to_string(),
                        ty: None,
                        value: Expr::Call {
                            name: "__list".to_string(),
                            args: vec![Expr::IntLit(10), Expr::IntLit(20), Expr::IntLit(30)],
                        },
                        span,
                    },
                    Stmt::Expr {
                        expr: Expr::Call {
                            name: "__index_set".to_string(),
                            args: vec![
                                idx_expr(1, "__index"),
                                Expr::IntLit(5),
                                Expr::StrLit("+=".to_string()),
                            ],
                        },
                        span,
                    },
                    Stmt::Expr {
                        expr: Expr::Call {
                            name: "__index_set".to_string(),
                            args: vec![idx_expr(2, "__index"), Expr::IntLit(99)],
                        },
                        span,
                    },
                ],
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedAdd,
                    lhs: Box::new(Expr::BinOp {
                        op: BinOp::CheckedAdd,
                        lhs: Box::new(idx_expr(0, "__index_get")),
                        rhs: Box::new(idx_expr(1, "__index")),
                    }),
                    rhs: Box::new(idx_expr(2, "__index")),
                })),
                span,
            },
            span,
        }],
    };

    let run = run_program_on_vm(&prog, "main", None).expect("list get/set must run cleanly");
    assert_eq!(run.value, VmVal::Int(134));
    assert!(run.fuel_used <= run.wcf_upper);

    // Out-of-bounds index must trap cleanly (zero panic).
    let oob_prog = Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        specs: Vec::new(),
        functions: vec![FnDecl {
            name: "main".to_string(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Int,
            effects: std::collections::BTreeSet::new(),
            body: Block {
                stmts: vec![Stmt::Let {
                    name: "xs".to_string(),
                    ty: None,
                    value: Expr::Call {
                        name: "__list".to_string(),
                        args: vec![Expr::IntLit(1), Expr::IntLit(2)],
                    },
                    span,
                }],
                tail: Some(Box::new(idx_expr(5, "__index"))),
                span,
            },
            span,
        }],
    };
    let oob_err =
        run_program_on_vm(&oob_prog, "main", None).expect_err("out-of-bounds list index must trap");
    assert!(oob_err.contains(ERR_E_VM_TYPE_TRAP), "got: {oob_err}");
}

#[test]
fn test_vm_map_and_set_collections() {
    use crate::{Block, Expr, FnDecl, Program, Span, Stmt, Type};

    let span = Span::zero();
    let prog = Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        specs: Vec::new(),
        functions: vec![FnDecl {
            name: "main".to_string(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Int,
            effects: std::collections::BTreeSet::new(),
            body: Block {
                stmts: vec![
                    Stmt::Var {
                        name: "m".to_string(),
                        ty: None,
                        value: Expr::Call {
                            name: "__map".to_string(),
                            args: vec![
                                Expr::IntLit(1),
                                Expr::IntLit(100),
                                Expr::IntLit(2),
                                Expr::IntLit(200),
                            ],
                        },
                        span,
                    },
                    Stmt::Expr {
                        expr: Expr::Call {
                            name: "__index_set".to_string(),
                            args: vec![
                                Expr::Call {
                                    name: "__index".to_string(),
                                    args: vec![Expr::Var("m".to_string()), Expr::IntLit(1)],
                                },
                                Expr::IntLit(777),
                            ],
                        },
                        span,
                    },
                    Stmt::Let {
                        name: "s".to_string(),
                        ty: None,
                        value: Expr::Call {
                            name: "__set".to_string(),
                            args: vec![Expr::IntLit(10), Expr::IntLit(20)],
                        },
                        span,
                    },
                ],
                tail: Some(Box::new(Expr::If {
                    cond: Box::new(Expr::Call {
                        name: "__index".to_string(),
                        args: vec![Expr::Var("s".to_string()), Expr::IntLit(20)],
                    }),
                    then_expr: Box::new(Expr::Call {
                        name: "__index".to_string(),
                        args: vec![Expr::Var("m".to_string()), Expr::IntLit(1)],
                    }),
                    else_expr: Box::new(Expr::IntLit(0)),
                })),
                span,
            },
            span,
        }],
    };

    let run = run_program_on_vm(&prog, "main", None).expect("map/set execution must succeed");
    assert_eq!(run.value, VmVal::Int(777));
    assert!(run.fuel_used <= run.wcf_upper);
}

#[test]
fn test_vm_for_loop_break_and_continue_with_wcf() {
    use crate::{BinOp, Block, Expr, FnDecl, Program, Span, Stmt, Type};

    let span = Span::zero();
    // var acc = 0;
    // for i in 0..10 {
    //   if i == 2 { continue } else { 0 };
    //   if i == 5 { break } else { 0 };
    //   acc = acc + i;
    // }
    // acc => 0 + 1 + 3 + 4 = 8
    let prog = Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        specs: Vec::new(),
        functions: vec![FnDecl {
            name: "main".to_string(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Int,
            effects: std::collections::BTreeSet::new(),
            body: Block {
                stmts: vec![
                    Stmt::Var {
                        name: "acc".to_string(),
                        ty: None,
                        value: Expr::IntLit(0),
                        span,
                    },
                    Stmt::For {
                        var: "i".to_string(),
                        start: Expr::IntLit(0),
                        end: Expr::IntLit(10),
                        body: Block {
                            stmts: vec![
                                Stmt::Expr {
                                    expr: Expr::If {
                                        cond: Box::new(Expr::BinOp {
                                            op: BinOp::Eq,
                                            lhs: Box::new(Expr::Var("i".to_string())),
                                            rhs: Box::new(Expr::IntLit(2)),
                                        }),
                                        then_expr: Box::new(Expr::Call {
                                            name: "continue".to_string(),
                                            args: Vec::new(),
                                        }),
                                        else_expr: Box::new(Expr::IntLit(0)),
                                    },
                                    span,
                                },
                                Stmt::Expr {
                                    expr: Expr::If {
                                        cond: Box::new(Expr::BinOp {
                                            op: BinOp::Eq,
                                            lhs: Box::new(Expr::Var("i".to_string())),
                                            rhs: Box::new(Expr::IntLit(5)),
                                        }),
                                        then_expr: Box::new(Expr::Call {
                                            name: "break".to_string(),
                                            args: Vec::new(),
                                        }),
                                        else_expr: Box::new(Expr::IntLit(0)),
                                    },
                                    span,
                                },
                                Stmt::Assign {
                                    name: "acc".to_string(),
                                    value: Expr::BinOp {
                                        op: BinOp::CheckedAdd,
                                        lhs: Box::new(Expr::Var("acc".to_string())),
                                        rhs: Box::new(Expr::Var("i".to_string())),
                                    },
                                    span,
                                },
                            ],
                            tail: None,
                            span,
                        },
                        span,
                    },
                ],
                tail: Some(Box::new(Expr::Var("acc".to_string()))),
                span,
            },
            span,
        }],
    };

    let run = run_program_on_vm(&prog, "main", None).expect("break/continue loop must run");
    assert_eq!(run.value, VmVal::Int(8));
    assert!(run.fuel_used <= run.wcf_upper);

    // `break` outside a loop must fail closed.
    let bad_break = Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        specs: Vec::new(),
        functions: vec![FnDecl {
            name: "main".to_string(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Int,
            effects: std::collections::BTreeSet::new(),
            body: Block {
                stmts: vec![Stmt::Expr {
                    expr: Expr::Call {
                        name: "break".to_string(),
                        args: Vec::new(),
                    },
                    span,
                }],
                tail: Some(Box::new(Expr::IntLit(0))),
                span,
            },
            span,
        }],
    };
    let err = run_program_on_vm(&bad_break, "main", None)
        .expect_err("break outside loop must fail compilation");
    assert!(err.contains(ERR_E_VM_BREAK_OUTSIDE_LOOP), "got: {err}");
}

#[test]
fn test_vm_deterministic_console_stdout_and_stderr_capture() {
    let src = r#"
        effect Console {
            fn write_line(msg: Str) -> Int;
            fn print(msg: Str) -> Int;
            fn write_err(msg: Str) -> Int;
            fn eprint(msg: Str) -> Int;
        }

        fn main() -> Int {
            let a = Console.write_line("hello stdout");
            let b = Console.print("more stdout");
            let c = Console.write_err("warn stderr");
            let d = Console.eprint("fatal stderr");
            return 0;
        }
    "#;

    let prog = parse(src).expect("should parse Console stdout/stderr effect program");
    let capture_handlers = || {
        let mut handlers = EffectHandlerTable::new();
        for op in ["write_line", "print", "write_err", "eprint"] {
            handlers.register("Console", op, VmVal::Int(0));
        }
        handlers
    };

    // 1. Capture via explicit EffectHandlerTable (DST replay path)
    let mut effects_a = capture_handlers();
    let run_a = run_program_on_vm_with_effects(&prog, "main", None, &mut effects_a)
        .expect("Console VM run with effects should succeed");
    assert_eq!(run_a.value, VmVal::Int(0));
    assert_eq!(
        run_a.stdout_lines,
        vec!["hello stdout".to_string(), "more stdout".to_string()]
    );
    assert_eq!(
        run_a.stderr_lines,
        vec!["warn stderr".to_string(), "fatal stderr".to_string()]
    );

    // 2. Deterministic replay yields bit-identical stream separation
    let mut effects_b = capture_handlers();
    let run_b = run_program_on_vm_with_effects(&prog, "main", None, &mut effects_b)
        .expect("second Console VM run should succeed");
    assert_eq!(run_a.stdout_lines, run_b.stdout_lines);
    assert_eq!(run_a.stderr_lines, run_b.stderr_lines);

    // 3. Without a provider there is no successful console operation.
    let err =
        run_program_on_vm(&prog, "main", None).expect_err("an unbound console operation must fail");
    assert!(err.contains(crate::diagnostic_catalog_ssot::ERR_E_EFF_UNHANDLED_EFFECT));
    assert!(err.contains("Console.write_line"));

    // 4. Default impls initialize empty capture buffers
    let empty_run = SpineVmRun::default();
    assert!(empty_run.stdout_lines.is_empty());
    assert!(empty_run.stderr_lines.is_empty());
    let empty_p1 = P1VmExecResult::default();
    assert!(empty_p1.stdout_lines.is_empty());
    assert!(empty_p1.stderr_lines.is_empty());
}

#[test]
fn spine_vm_lowers_and_executes_std_intrinsics_with_fuel_accounting() {
    let make_call_prog = |callee: &str, args: Vec<Expr>| {
        let span = crate::Span::new(0, 0, 1, 1);
        Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: vec![FnDecl {
                name: "main".to_string(),
                type_params: Vec::new(),
                params: Vec::new(),
                ret_ty: crate::Type::Bool,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(Expr::Call {
                        name: callee.to_string(),
                        args,
                    })),
                    span,
                },
                span,
            }],
        }
    };

    // 1. std.datetime.is_leap_year(2024) -> true
    let leap_prog = make_call_prog("std.datetime.is_leap_year", vec![Expr::IntLit(2024)]);
    let leap_compiled =
        compile_program_to_vm(&leap_prog, "main").expect("compile std.datetime.is_leap_year");
    assert!(leap_compiled.ops.contains(&VmOp::CallStdIntrinsic {
        module: "std.datetime".to_string(),
        func: "is_leap_year".to_string(),
        arity: 1,
    }));
    let leap_run =
        run_program_on_vm(&leap_prog, "main", None).expect("execute std.datetime.is_leap_year");
    assert_eq!(leap_run.value, VmVal::Bool(true));
    assert!(leap_run.fuel_used > 0);

    // 2. std.uri.is_valid_uri_port(443) -> true
    let uri_prog = make_call_prog("std.uri.is_valid_uri_port", vec![Expr::IntLit(443)]);
    let uri_run =
        run_program_on_vm(&uri_prog, "main", None).expect("execute std.uri.is_valid_uri_port");
    assert_eq!(uri_run.value, VmVal::Bool(true));
    assert!(uri_run.fuel_used > 0);

    // 3. std.unicode_guard.is_bidi_control_scalar(0x202E) -> true
    let bidi_prog = make_call_prog(
        "std.unicode_guard.is_bidi_control_scalar",
        vec![Expr::IntLit(0x202E)],
    );
    let bidi_run = run_program_on_vm(&bidi_prog, "main", None)
        .expect("execute std.unicode_guard.is_bidi_control_scalar");
    assert_eq!(bidi_run.value, VmVal::Bool(true));
    assert!(bidi_run.fuel_used > 0);

    // 4. std.interval.interval_contains(10, 20, 15) -> true
    let iv_prog = make_call_prog(
        "std.interval.interval_contains",
        vec![Expr::IntLit(10), Expr::IntLit(20), Expr::IntLit(15)],
    );
    let iv_run =
        run_program_on_vm(&iv_prog, "main", None).expect("execute std.interval.interval_contains");
    assert_eq!(iv_run.value, VmVal::Bool(true));
    assert!(iv_run.fuel_used > 0);
}
