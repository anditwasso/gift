// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `diff_oracle`.

use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT, UpqModule};
use gift_ir::opt::optimize_module;
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

use super::{
    OracleOutcome, compare_outcomes, ddmin_minimize, ddmin_minimize_bounded, run_vm_differential,
};
use crate::vm::VmError;

fn meta(enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    )
}

fn inline_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
    let flags = if matches!(op, OpCode::Return | OpCode::Call) {
        NodeFlags::EMPTY
    } else {
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
    };
    UpqNode::new(op, meta(OperandEnc::Inline3), flags, a, b, c)
}

fn const_i64(val: i64) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        u64::from_ne_bytes(val.to_ne_bytes()),
        0,
    )
}

fn make_sig(fn_def_id: u64, name: &str, param_count: u32) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count,
        param_types: vec![TY_I64; param_count as usize],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

fn build_sample_module() -> UpqModule {
    const FN_COMPUTE: u64 = 1;
    const FN_PRINT: u64 = 2;
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    let emit_i = |b: &mut CfgBuilder, n: UpqNode| b.emit(n, TY_I64, DebugSpan::DUMMY).raw();

    let px = emit_i(&mut b, inline_node(OpCode::Param, 0, 0, 0));
    let [c0, c1, c10, c25, c5, c99] = [0, 1, 10, 25, 5, 99].map(|v| emit_i(&mut b, const_i64(v)));
    let _dead = emit_i(&mut b, inline_node(OpCode::IMul, c99, c5, 0));
    let x_plus_0 = emit_i(&mut b, inline_node(OpCode::IAdd, px, c0, 0));
    let x_mul_1 = emit_i(&mut b, inline_node(OpCode::IMul, x_plus_0, c1, 0));
    let folded_add = emit_i(&mut b, inline_node(OpCode::IAdd, c10, c25, 0));
    let folded_sub = emit_i(&mut b, inline_node(OpCode::ISub, folded_add, c5, 0));
    let result = emit_i(&mut b, inline_node(OpCode::IAdd, x_mul_1, folded_sub, 0));

    let (pr_off, pr_len) = b.push_ext_operands(&[result]);
    b.emit(
        UpqNode::new(
            OpCode::Call,
            meta(OperandEnc::ExtSlice),
            NodeFlags::EMPTY,
            2,
            pr_off,
            pr_len,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    b.emit(
        inline_node(OpCode::Return, result, 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    let mut module = UpqModule::new("diff_oracle_sample");
    module.fn_sigs.extend([
        make_sig(FN_COMPUTE, "compute", 1),
        make_sig(FN_PRINT, "print_i64", 1),
    ]);
    module.functions.push(b.finish(FN_COMPUTE, 1));
    module.entry_fn_id = Some(FN_COMPUTE);
    module
}

#[test]
fn compare_outcomes_two_way_and_three_way_bit_exact_match() {
    let (unopt, opt, ext) = (
        OracleOutcome::new(42, "hello\n42\n", 120),
        OracleOutcome::new(42, "hello\n42\n", 37),
        OracleOutcome::new(42, "hello\n42\n", 0),
    );
    let two_way = compare_outcomes(&unopt, &opt, None);
    assert!(
        two_way.bit_exact_match && two_way.mismatch_reason.is_none() && two_way.external.is_none()
    );
    assert!(two_way.unopt.bit_exact_eq(&two_way.opt));
    let three_way = compare_outcomes(&unopt, &opt, Some(&ext));
    assert!(three_way.bit_exact_match && three_way.mismatch_reason.is_none());
    assert_eq!(three_way.external, Some(ext));
}

#[test]
fn compare_outcomes_detects_two_way_and_three_way_divergences() {
    let unopt = OracleOutcome::new(42, "42\n", 50);
    let r1 = compare_outcomes(&unopt, &OracleOutcome::new(43, "42\n", 20), None);
    assert!(
        !r1.bit_exact_match
            && r1
                .mismatch_reason
                .as_deref()
                .unwrap_or("")
                .contains("unopt vs opt exit_code mismatch")
    );
    let r2 = compare_outcomes(&unopt, &OracleOutcome::new(42, "43\n", 20), None);
    assert!(
        !r2.bit_exact_match
            && r2
                .mismatch_reason
                .as_deref()
                .unwrap_or("")
                .contains("unopt vs opt stdout mismatch")
    );
    let r3 = compare_outcomes(
        &unopt,
        &OracleOutcome::new(42, "42\n", 18),
        Some(&OracleOutcome::new(99, "99\n", 0)),
    );
    assert!(!r3.bit_exact_match);
    let reason3 = r3.mismatch_reason.as_deref().unwrap_or("");
    assert!(
        reason3.contains("unopt vs external exit_code mismatch")
            && reason3.contains("unopt vs external stdout mismatch")
    );
}

#[test]
fn run_vm_differential_bit_exact_match_with_gift_ir_optimizer() {
    let report = run_vm_differential(
        &build_sample_module(),
        |m| {
            let _ = optimize_module(m);
        },
        "compute",
        &[12],
        10_000,
    )
    .expect("differential VM run failed");
    assert!(report.bit_exact_match && report.mismatch_reason.is_none());
    assert_eq!((report.unopt.exit_code, report.opt.exit_code), (42, 42));
    assert_eq!(
        (report.unopt.stdout.as_str(), report.opt.stdout.as_str()),
        ("42\n", "42\n")
    );
    assert!(report.unopt.step_count > 0 && report.opt.step_count > 0);
}

#[test]
fn run_vm_differential_detects_intentional_miscompilation() {
    let report = run_vm_differential(
        &build_sample_module(),
        |m| {
            if let Some(func) = m.functions.first_mut() {
                for node in &mut func.nodes {
                    if node.opcode() == Some(OpCode::ConstInt) && node.imm64() == Some(25) {
                        *node = const_i64(26);
                    }
                }
            }
        },
        "compute",
        &[12],
        10_000,
    )
    .expect("differential VM run with injected bug failed");
    assert!(!report.bit_exact_match);
    assert_eq!((report.unopt.exit_code, report.opt.exit_code), (42, 43));
    assert_eq!(
        (report.unopt.stdout.as_str(), report.opt.stdout.as_str()),
        ("42\n", "43\n")
    );
    let reason = report.mismatch_reason.as_deref().unwrap_or("");
    assert!(reason.contains("exit_code mismatch") && reason.contains("stdout mismatch"));
}

#[test]
fn run_vm_differential_reports_missing_entry() {
    assert_eq!(
        run_vm_differential(&build_sample_module(), |_| {}, "does_not_exist", &[], 1_000),
        Err(VmError::EntryNotFound)
    );
}

#[test]
fn ddmin_minimize_shrinks_32_element_witness_to_minimal_2_elements() {
    let input: Vec<usize> = (0..32).collect();
    let min_pair = ddmin_minimize(&input, |s| s.contains(&5) && s.contains(&27));
    assert_eq!(min_pair, vec![5, 27]);
    assert_eq!(
        ddmin_minimize(&input, |s| s.contains(&14) && s.contains(&15)),
        vec![14, 15]
    );
    assert_eq!(
        ddmin_minimize(&input, |s| s.contains(&0) && s.contains(&31)),
        vec![0, 31]
    );
    assert_eq!(
        min_pair,
        ddmin_minimize(&input, |s| s.contains(&5) && s.contains(&27))
    );
}

#[test]
fn ddmin_minimize_handles_edge_cases_and_iteration_cap() {
    assert_eq!(
        ddmin_minimize(&Vec::<u32>::new(), |_| true),
        Vec::<u32>::new()
    );
    let input: Vec<usize> = (0..16).collect();
    assert_eq!(ddmin_minimize(&input, |_| false), input);
    assert_eq!(ddmin_minimize(&input, |_| true), Vec::<usize>::new());
    assert_eq!(ddmin_minimize(&[7usize], |s| s.contains(&7)), vec![7usize]);
    let bounded = ddmin_minimize_bounded(&input, |s| s.contains(&3) && s.contains(&12), 1);
    assert!(bounded.contains(&3) && bounded.contains(&12) && bounded.len() <= input.len());
}
