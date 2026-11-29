//! @spec(SPEC-M4)
//! Unit tests for Stage 4 Single-Spine MIR lowering, optimization, CFG ownership, and Maranget patterns.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::mir_ssa_optimizer::{Operand, Rvalue, Terminator};
use crate::parse;

const ERR_E_MIR_DIV_ZERO: &str = "E-MIR-DIV-ZERO";
const ERR_E_MIR_OVERFLOW: &str = "E-MIR-OVERFLOW";
const ERR_E_MIR_ZONE_A_HEAP_ALLOC: &str = "E-MIR-ZONE-A-HEAP-ALLOC";

#[test]
fn mir_preserves_calls_effects_and_their_argument_dependencies() {
    let mut program =
        parse("fn sample(value: Int) -> Int { value }").expect("function should parse");
    let function = &mut program.functions[0];
    function.body.tail = Some(Box::new(crate::Expr::FieldAccess {
        target: Box::new(crate::Expr::RecordLit {
            type_name: "Envelope".to_owned(),
            fields: vec![
                (
                    "value".to_owned(),
                    crate::Expr::Call {
                        name: "transform".to_owned(),
                        args: vec![crate::Expr::Var("value".to_owned())],
                    },
                ),
                (
                    "audit".to_owned(),
                    crate::Expr::Perform {
                        effect_name: "Audit".to_owned(),
                        op: "write".to_owned(),
                        args: vec![crate::Expr::Var("value".to_owned())],
                    },
                ),
            ],
        }),
        field: "value".to_owned(),
    }));
    let mut mir = lower_fn_to_mir(function, &BTreeMap::new());
    run_worklist_sccp_and_dce(&mut mir).expect("SCCP should preserve observable operations");
    optimize_mir(&mut mir).expect("fixed-point optimization should succeed");
    let block = &mir.blocks[&mir.entry];
    assert_eq!(block.stmts.len(), 4);
    let call = &block.stmts[0];
    assert_eq!(
        call.rhs,
        Rvalue::Call {
            callee: "transform".to_owned(),
            args: vec![Operand::Local(LocalId(0))],
        }
    );
    let effect = &block.stmts[1];
    assert_eq!(
        effect.rhs,
        Rvalue::Perform {
            effect: "Audit".to_owned(),
            operation: "write".to_owned(),
            args: vec![Operand::Local(LocalId(0))],
        }
    );
    let construct = &block.stmts[2];
    assert_eq!(
        construct.rhs,
        Rvalue::Construct {
            type_name: "Envelope".to_owned(),
            fields: vec![
                ("value".to_owned(), Operand::Local(call.dst)),
                ("audit".to_owned(), Operand::Local(effect.dst)),
            ],
        }
    );
    assert_eq!(
        block.stmts[3].rhs,
        Rvalue::Project {
            target: Operand::Local(construct.dst),
            field: "value".to_owned(),
        }
    );
    assert_eq!(
        block.term,
        Terminator::Return(Operand::Local(block.stmts[3].dst))
    );
}

#[test]
fn mir_retains_unused_call_and_effect_but_removes_unused_pure_projection() {
    use crate::mir_ssa_optimizer::{BasicBlock, MirStmt};
    let entry = BlockId(0);
    let mut mir = MirFunction {
        name: "observe".to_owned(),
        entry,
        blocks: BTreeMap::from([(
            entry,
            BasicBlock {
                id: entry,
                stmts: vec![
                    MirStmt {
                        dst: LocalId(1),
                        rhs: Rvalue::Binary(
                            MirBinOp::Add,
                            Operand::Local(LocalId(0)),
                            Operand::ConstInt(1),
                        ),
                    },
                    MirStmt {
                        dst: LocalId(2),
                        rhs: Rvalue::Call {
                            callee: "external".to_owned(),
                            args: vec![Operand::Local(LocalId(1))],
                        },
                    },
                    MirStmt {
                        dst: LocalId(3),
                        rhs: Rvalue::Perform {
                            effect: "Log".to_owned(),
                            operation: "write".to_owned(),
                            args: vec![Operand::Local(LocalId(2))],
                        },
                    },
                    MirStmt {
                        dst: LocalId(4),
                        rhs: Rvalue::Project {
                            target: Operand::Local(LocalId(0)),
                            field: "unused".to_owned(),
                        },
                    },
                ],
                term: Terminator::Return(Operand::ConstInt(0)),
            },
        )]),
    };
    run_worklist_sccp_and_dce(&mut mir).expect("SCCP should preserve effect dependencies");
    optimize_mir(&mut mir).expect("optimizer should preserve effect dependencies");
    let statements = &mir.blocks[&entry].stmts;
    assert_eq!(statements.len(), 3);
    assert_eq!(
        statements.iter().map(|stmt| stmt.dst).collect::<Vec<_>>(),
        vec![LocalId(1), LocalId(2), LocalId(3)]
    );
}

#[test]
fn test_stage4_constant_folding_and_dce() {
    let src = r#"
        fn compute() -> Int {
            let a = 10 + 20;
            let dead_val = 99 * 2;
            let b = a * 3;
            b - 15
        }
    "#;
    let program = parse(src).expect("valid Gift program should parse");
    let compiled = lower_and_optimize_mir(&program).expect("MIR optimization should succeed");

    assert!(compiled.total_constants_folded >= 3);
    assert!(compiled.total_dead_stmts_removed >= 4);

    let func = compiled
        .functions
        .get("compute")
        .expect("compute function should be present");
    let entry = func
        .mir
        .blocks
        .get(&func.mir.entry)
        .expect("entry block should exist");
    assert!(
        entry.stmts.is_empty(),
        "all dead statements should be eliminated"
    );
    assert_eq!(entry.term, Terminator::Return(Operand::ConstInt(75)));
    assert!(func.ownership.passed);
}

#[test]
fn test_stage4_exhaustive_match_compiles_cleanly() {
    let src = r#"
        type TxKind = Transfer | Fee | Refund;

        fn tx_weight(kind: TxKind) -> Int {
            match kind {
                TxKind.Transfer => 10,
                TxKind.Fee => 2,
                TxKind.Refund => 5
            }
        }
    "#;
    let program = parse(src).expect("valid Gift enum match program should parse");
    let compiled = lower_and_optimize_mir(&program).expect("exhaustive match should pass");

    let func = compiled
        .functions
        .get("tx_weight")
        .expect("tx_weight function should be present");
    assert_eq!(func.pattern_reports.len(), 1);
    let report = &func.pattern_reports[0];
    assert!(report.exhaustive);
    assert!(report.missing_witnesses.is_empty());
    assert!(report.unreachable_arms.is_empty());
    assert!(func.ownership.passed);
}

#[test]
fn test_stage4_non_exhaustive_match_reports_missing_witness() {
    let src = r#"
        type TxKind = Transfer | Fee | Refund;

        fn tx_weight_incomplete(kind: TxKind) -> Int {
            match kind {
                TxKind.Transfer => 10,
                TxKind.Fee => 2
            }
        }
    "#;
    let program = parse(src).expect("incomplete match program should parse");
    let errs = lower_and_optimize_mir(&program).expect_err("non-exhaustive match must be rejected");

    let pat_err = errs
        .iter()
        .find(|d| d.code == ERR_PAT_NON_EXHAUSTIVE)
        .expect("expected E-PAT-NON-EXHAUSTIVE diagnostic");
    assert_eq!(pat_err.function, "tx_weight_incomplete");
    assert_eq!(pat_err.witness.as_deref(), Some("Refund"));
    assert!(pat_err.message.contains("Refund"));
}

#[test]
fn test_stage4_loop_and_var_cfg_lowering() {
    let src = r#"
        fn sum_range(n: Int) -> Int {
            var acc: Int = 0;
            for i in 0..n {
                acc = acc + i;
            }
            acc
        }
    "#;
    let program = parse(src).expect("loop program should parse");
    let compiled = lower_and_optimize_mir(&program).expect("loop lowering should succeed");

    let func = compiled
        .functions
        .get("sum_range")
        .expect("sum_range function should be present");
    assert!(func.ownership.passed);
    assert!(func.ownership.diagnostics.is_empty());
    assert!(
        !func.ownership.last_use_move_eligible.is_empty(),
        "last-use move-eligible sites should be recorded"
    );
    assert!(
        func.mir.blocks.len() >= 3,
        "for-loop should lower into header, body, and exit MIR blocks"
    );
}

#[test]
fn test_stage4_compile_time_div_by_zero_rejected() {
    let src = r#"
        fn bad_div() -> Int {
            let x = div(42, 0);
            x
        }
    "#;
    let program = parse(src).expect("div-by-zero program should parse");
    let errs = lower_and_optimize_mir(&program)
        .expect_err("compile-time division by zero must be rejected");

    assert!(
        errs.iter()
            .any(|d| d.code == ERR_E_MIR_DIV_ZERO && d.function == "bad_div"),
        "expected E-MIR-DIV-ZERO diagnostic, got: {errs:?}"
    );
}

#[test]
fn test_stage4_compile_time_overflow_rejected() {
    let src = r#"
        fn bad_overflow() -> Int {
            let x = 9223372036854775807 +? 1;
            x
        }
    "#;
    let program = parse(src).expect("overflow program should parse");
    let errs =
        lower_and_optimize_mir(&program).expect_err("compile-time i64 overflow must be rejected");

    assert!(
        errs.iter()
            .any(|d| d.code == ERR_E_MIR_OVERFLOW && d.function == "bad_overflow"),
        "expected E-MIR-OVERFLOW diagnostic, got: {errs:?}"
    );
}

#[test]
fn test_stage4_match_nested_inside_for_loop() {
    let src = r#"
        type StepKind = AddOne | AddTwo | Skip;

        fn accumulate_steps(n: Int, kind: StepKind) -> Int {
            var total: Int = 0;
            for i in 0..n {
                let delta = match kind {
                    StepKind.AddOne => 1,
                    StepKind.AddTwo => 2,
                    StepKind.Skip => 0
                };
                total = total + delta + i;
            }
            total
        }
    "#;
    let program = parse(src).expect("match inside for-loop should parse");
    let compiled =
        lower_and_optimize_mir(&program).expect("exhaustive match inside loop should pass");

    let func = compiled
        .functions
        .get("accumulate_steps")
        .expect("accumulate_steps function should be present");
    assert_eq!(func.pattern_reports.len(), 1);
    assert!(func.pattern_reports[0].exhaustive);
    assert!(func.pattern_reports[0].missing_witnesses.is_empty());
    assert!(func.pattern_reports[0].unreachable_arms.is_empty());
    assert!(func.ownership.passed);
    assert!(func.ownership.diagnostics.is_empty());
    assert!(
        func.mir.blocks.len() >= 4,
        "for-loop containing match should lower into loop + match CFG blocks"
    );
}

#[test]
fn test_stage4_non_exhaustive_match_nested_inside_if_branch() {
    let src = r#"
        type Mode = Fast | Safe | Audit;

        fn mode_score(flag: Bool, mode: Mode) -> Int {
            if flag {
                match mode {
                    Mode.Fast => 10,
                    Mode.Safe => 20
                }
            } else {
                0
            }
        }
    "#;
    let program = parse(src).expect("nested non-exhaustive match should parse");
    let errs = lower_and_optimize_mir(&program)
        .expect_err("non-exhaustive match inside if-branch must be rejected");

    let pat_err = errs
        .iter()
        .find(|d| d.code == ERR_PAT_NON_EXHAUSTIVE && d.function == "mode_score")
        .expect("expected E-PAT-NON-EXHAUSTIVE diagnostic for mode_score");
    assert_eq!(pat_err.witness.as_deref(), Some("Audit"));
    assert!(pat_err.message.contains("Audit"));
}

#[test]
fn test_stage4_constant_overflow_witness_reporting_nested() {
    let src = r#"
        fn nested_const_hazards(flag: Bool) -> Int {
            if flag {
                let big = 170141183460469231731687303715884105727;
                big + 1
            } else {
                div(100, 0)
            }
        }
    "#;
    let program = parse(src).expect("nested const overflow/div-zero program should parse");
    let errs = lower_and_optimize_mir(&program)
        .expect_err("nested constant overflow and div-by-zero must be rejected");

    let overflow_err = errs
        .iter()
        .find(|d| d.code == ERR_MIR_CONST_OVERFLOW && d.function == "nested_const_hazards")
        .expect("expected E-MIR-CONST-OVERFLOW diagnostic");
    assert_eq!(
        overflow_err.witness.as_deref(),
        Some("170141183460469231731687303715884105727 + 1")
    );

    let div_err = errs
        .iter()
        .find(|d| d.code == ERR_MIR_CONST_DIV_ZERO && d.function == "nested_const_hazards")
        .expect("expected E-MIR-CONST-DIV-ZERO diagnostic");
    assert_eq!(div_err.witness.as_deref(), Some("100 / 0"));
}

#[test]
fn test_stage4_mutable_var_loop_accumulation_across_branches() {
    let src = r#"
        fn branch_loop_accumulate(flag: Bool, n: Int) -> Int {
            var acc: Int = 1;
            if flag {
                for i in 0..n {
                    acc = acc + i;
                }
                acc
            } else {
                for j in 0..n {
                    acc = acc + 2;
                }
                acc
            }
        }
    "#;
    let program = parse(src).expect("nested for-loops inside if/else should parse");
    let compiled = lower_and_optimize_mir(&program)
        .expect("mutable var loop accumulation across branches should succeed");

    let func = compiled
        .functions
        .get("branch_loop_accumulate")
        .expect("branch_loop_accumulate function should be present");
    assert!(func.ownership.passed);
    assert!(func.ownership.diagnostics.is_empty());
    assert!(
        func.mir.blocks.len() >= 6,
        "if/else with nested for-loops should preserve multi-block CFG structure"
    );
}

#[test]
fn test_stage4_cfg_catches_use_after_move_on_non_copy_call_and_record() {
    let src = r#"
        type Packet = { label: Str, seq: Int };

        fn sink(s: Str) -> Int {
            let pkt: Packet = Packet { label: s, seq: 1 };
            pkt.seq
        }

        fn bad_double_call(s: Str) -> Int {
            let a: Int = sink(s);
            let b: Int = sink(s);
            a + b
        }

        fn bad_record_move(tag: Str) -> Int {
            let p1: Packet = Packet { label: tag, seq: 1 };
            let p2: Packet = Packet { label: tag, seq: 2 };
            p1.seq + p2.seq
        }
    "#;
    let program = parse(src).expect("use-after-move program should parse");
    let errs = lower_and_optimize_mir(&program)
        .expect_err("use-after-move on non-Copy Str must be rejected");

    assert!(
        errs.iter()
            .any(|d| d.code == ERR_OWN_USE_AFTER_MOVE && d.function == "bad_double_call"),
        "expected E-OWN-USE-AFTER-MOVE in bad_double_call, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|d| d.code == ERR_OWN_USE_AFTER_MOVE && d.function == "bad_record_move"),
        "expected E-OWN-USE-AFTER-MOVE in bad_record_move, got: {errs:?}"
    );
}

#[test]
fn test_stage4_zone_a_zero_alloc_check_wired_in_lower_and_optimize_mir() {
    let src = r#"
        fn bad_heap_call(n: Int) -> Int {
            malloc(n)
        }
    "#;
    let program = parse(src).expect("zone-a heap call program should parse");
    let errs = lower_and_optimize_mir(&program)
        .expect_err("raw heap allocator call must be rejected by Zone A check");

    assert!(
        errs.iter().any(|d| d.code == ERR_E_MIR_ZONE_A_HEAP_ALLOC),
        "expected E-MIR-ZONE-A-HEAP-ALLOC diagnostic, got: {errs:?}"
    );
}

#[test]
fn test_stage4_worklist_sccp_constant_propagation_and_unreachable_branch_pruning() {
    use crate::mir_ssa_optimizer::{
        BasicBlock, BinOp as MirBinOp, BlockId, LocalId, MirStmt, Rvalue,
    };
    use std::collections::BTreeMap;

    // bb0:
    //   _0 = 6 * 7       -> 42
    //   _1 = _0 == 42    -> true
    //   _2 = 999 + 1     (dead assignment)
    //   branch _1 ? bb1 : bb2
    // bb1 (reachable):
    //   _3 = _0 + 8      -> 50
    //   return _3        -> return 50
    // bb2 (unreachable dead branch):
    //   _4 = 1234
    //   return _4
    let mut blocks = BTreeMap::new();
    blocks.insert(
        BlockId(0),
        BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Binary(MirBinOp::Mul, Operand::ConstInt(6), Operand::ConstInt(7)),
                },
                MirStmt {
                    dst: LocalId(1),
                    rhs: Rvalue::Binary(
                        MirBinOp::Eq,
                        Operand::Local(LocalId(0)),
                        Operand::ConstInt(42),
                    ),
                },
                MirStmt {
                    dst: LocalId(2),
                    rhs: Rvalue::Binary(
                        MirBinOp::Add,
                        Operand::ConstInt(999),
                        Operand::ConstInt(1),
                    ),
                },
            ],
            term: Terminator::Branch {
                cond: Operand::Local(LocalId(1)),
                then_bb: BlockId(1),
                else_bb: BlockId(2),
            },
        },
    );
    blocks.insert(
        BlockId(1),
        BasicBlock {
            id: BlockId(1),
            stmts: vec![MirStmt {
                dst: LocalId(3),
                rhs: Rvalue::Binary(
                    MirBinOp::Add,
                    Operand::Local(LocalId(0)),
                    Operand::ConstInt(8),
                ),
            }],
            term: Terminator::Return(Operand::Local(LocalId(3))),
        },
    );
    blocks.insert(
        BlockId(2),
        BasicBlock {
            id: BlockId(2),
            stmts: vec![MirStmt {
                dst: LocalId(4),
                rhs: Rvalue::Use(Operand::ConstInt(1234)),
            }],
            term: Terminator::Return(Operand::Local(LocalId(4))),
        },
    );

    let mut mir = MirFunction {
        name: String::from("sccp_branch_prune"),
        blocks,
        entry: BlockId(0),
    };

    let stats = run_worklist_sccp_and_dce(&mut mir).expect("worklist SCCP + DCE should succeed");
    assert_eq!(stats.unreachable_blocks_removed, 1);
    assert!(stats.constants_folded >= 4);
    assert!(stats.dead_stmts_removed >= 4);
    assert!(!mir.blocks.contains_key(&BlockId(2)));
    assert!(
        stats
            .warnings
            .iter()
            .any(|w| w.contains("W-DEAD-CODE") && w.contains("bb2"))
    );

    let bb0 = mir.blocks.get(&BlockId(0)).expect("bb0 must remain");
    assert!(bb0.stmts.is_empty());
    assert_eq!(bb0.term, Terminator::Goto(BlockId(1)));

    let bb1 = mir.blocks.get(&BlockId(1)).expect("bb1 must remain");
    assert!(bb1.stmts.is_empty());
    assert_eq!(bb1.term, Terminator::Return(Operand::ConstInt(50)));
}

#[test]
fn test_stage4_worklist_sccp_preserves_parameter_and_eliminates_dead_stores() {
    let src = r#"
        fn keep_param_prune_dead(x: Int) -> Int {
            let dead_a = x + 10;
            let dead_b = dead_a * 2;
            if 1 == 1 {
                x + 5
            } else {
                dead_b
            }
        }
    "#;
    let program = parse(src).expect("valid Gift program should parse");
    let compiled = lower_and_optimize_mir(&program).expect("Stage 4 MIR pipeline should succeed");
    let func = compiled
        .functions
        .get("keep_param_prune_dead")
        .expect("function should be present");

    assert!(func.opt_stats.unreachable_blocks_removed >= 1);
    assert!(func.opt_stats.dead_stmts_removed >= 2);
    assert!(func.ownership.passed);
}

#[test]
fn test_stage4_threads_type_obligations_methods_and_construction_hooks() {
    let ir_src = r#"
        type Counter = { value: Int };

        fn make_counter() -> Counter {
            Counter { value: 42 }
        }
    "#;
    let p1_src = r#"
type Counter {
    value: Int = 0
    always value >= 0
    keep value >= old.value
    never value < 0
    fn increment(self: Counter, by: Int) -> Counter { Counter(value: self.value + by) }
}
"#;
    let program = parse(ir_src).expect("valid record program should parse");
    let thir = crate::spine_stage3_thir::check_program_to_thir_with_source(&program, p1_src)
        .expect("Stage 3 THIR with type members should succeed");
    let mir_prog = lower_and_optimize_mir_with_thir(&program, &thir)
        .expect("Stage 4 MIR pass-through should succeed");

    let mir_obs = mir_prog
        .type_obligations
        .get("Counter")
        .expect("Counter obligations must propagate losslessly into MirProgram");
    assert_eq!(mir_obs.len(), 3);
    assert_eq!(mir_obs[0].check_fn_name, "Counter::__check_invariants");
    assert_eq!(mir_obs[1].check_fn_name, "Counter::__check_keep");
    assert_eq!(mir_obs[2].check_fn_name, "Counter::__check_invariants");

    let mir_method = mir_prog
        .type_methods
        .get(&("Counter".to_string(), "increment".to_string()))
        .expect("Counter::increment must propagate into MirProgram.type_methods");
    assert_eq!(mir_method.mangled_name, "Counter__increment");
    assert!(mir_method.compiled_body.is_some());
    assert!(
        !mir_method.invariant_check_hooks.is_empty(),
        "method body constructing Counter must carry construction-site invariant check hook"
    );

    assert!(
        mir_prog
            .construction_invariant_hooks
            .iter()
            .any(|h| h.caller_fn == "make_counter"
                && h.type_name == "Counter"
                && h.check_fn_name == "Counter::__check_invariants"
                && h.obligation_count == 2),
        "make_counter construction site must inject Counter::__check_invariants hook"
    );

    let make_mir = &mir_prog
        .functions
        .get("make_counter")
        .expect("make_counter MIR must exist")
        .mir;
    let has_injected_call = make_mir.blocks.values().any(|bb| {
        bb.stmts.iter().any(|stmt| {
            matches!(
                &stmt.rhs,
                Rvalue::Call { callee, .. } if callee == "Counter::__check_invariants"
            )
        })
    });
    assert!(
        has_injected_call,
        "MIR basic blocks must contain injected Rvalue::Call to Counter::__check_invariants"
    );
}
