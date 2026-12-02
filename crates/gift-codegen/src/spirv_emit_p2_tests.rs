// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `spirv_emit` (part 2: branching, phi, calls, and constant deduplication).

use super::tests_p1::*;
use super::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_I64};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{NodeFlags, OperandEnc, UpqNode};

#[test]
fn compiles_branching_icmp_select_and_phi_cfg() {
    let fn_id = 10u64;
    let mut module = module_with_sigs("branch_phi", fn_id, &[(fn_id, "choose", 1)]);
    let mut cfg = CfgBuilder::new();
    let [b0, b1, b2, b3] = [
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    ];

    cfg.switch_to_block(b0);
    let p0 = emit_pure(&mut cfg, OpCode::Param, TY_I64, [0, 0, 0]);
    let c5 = emit_i64(&mut cfg, 5);
    let cmp = emit_pure(
        &mut cfg,
        OpCode::ICmp,
        TY_BOOL,
        [p0.raw(), c5.raw(), CmpPred::LtS.as_u32()],
    );
    emit_term(&mut cfg, OpCode::Branch, [cmp.raw(), b1.raw(), b2.raw()]);

    cfg.switch_to_block(b1);
    let v_then = emit_i64(&mut cfg, 100);
    emit_term(&mut cfg, OpCode::Jump, [b3.raw(), 0, 0]);

    cfg.switch_to_block(b2);
    let v_else = emit_i64(&mut cfg, 200);
    emit_term(&mut cfg, OpCode::Jump, [b3.raw(), 0, 0]);

    cfg.switch_to_block(b3);
    let (phi_off, phi_len) =
        cfg.push_ext_operands(&[b1.raw(), v_then.raw(), b2.raw(), v_else.raw()]);
    let phi = cfg.emit(
        UpqNode::new(
            OpCode::Phi,
            meta(OperandEnc::ExtSlice),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            phi_off,
            phi_len,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let sel = emit_pure(
        &mut cfg,
        OpCode::Select,
        TY_I64,
        [cmp.raw(), phi.raw(), c5.raw()],
    );
    emit_term(&mut cfg, OpCode::Return, [sel.raw(), 0, 0]);

    for (src, dst) in [(b0, b1), (b0, b2), (b1, b3), (b2, b3)] {
        cfg.add_edge(src, dst);
    }
    module.functions.push(cfg.finish(fn_id, 1));

    let spv = compile_module_spirv(&module).expect("branch/phi SPIR-V compile should succeed");
    let info = validate_spirv_binary(&spv).expect("branch/phi SPIR-V should validate");
    assert_eq!(info.function_count, 2);
    let ops = collect_opcodes(&decode_words(&spv));
    for expected in [
        OP_S_LESS_THAN,
        OP_BRANCH_CONDITIONAL,
        OP_BRANCH,
        OP_PHI,
        OP_SELECT,
        OP_FUNCTION_PARAMETER,
    ] {
        assert!(ops.contains(&expected));
    }
}

#[test]
fn compiles_function_calls_and_deduplicates_constants() {
    let (helper_id, main_id) = (1u64, 2u64);
    let mut module = module_with_sigs(
        "call_dedup",
        main_id,
        &[(helper_id, "add_forty_two", 1), (main_id, "main", 0)],
    );

    let mut helper_cfg = single_block_cfg();
    let hp0 = emit_pure(&mut helper_cfg, OpCode::Param, TY_I64, [0, 0, 0]);
    let h42 = emit_i64(&mut helper_cfg, 42);
    let hsum = emit_pure(
        &mut helper_cfg,
        OpCode::IAdd,
        TY_I64,
        [hp0.raw(), h42.raw(), 0],
    );
    emit_term(&mut helper_cfg, OpCode::Return, [hsum.raw(), 0, 0]);
    module.functions.push(helper_cfg.finish(helper_id, 1));

    let mut main_cfg = single_block_cfg();
    let (m42_a, m42_b) = (emit_i64(&mut main_cfg, 42), emit_i64(&mut main_cfg, 42));
    let call_res = emit_op(
        &mut main_cfg,
        OpCode::Call,
        TY_I64,
        NodeFlags::EMPTY,
        [helper_id as u32, m42_a.raw(), NodeId::NONE.raw()],
    );
    let total = emit_pure(
        &mut main_cfg,
        OpCode::IAdd,
        TY_I64,
        [call_res.raw(), m42_b.raw(), 0],
    );
    emit_term(&mut main_cfg, OpCode::Return, [total.raw(), 0, 0]);
    module.functions.push(main_cfg.finish(main_id, 1));

    let spv = compile_module_spirv(&module).expect("call/dedup SPIR-V compile should succeed");
    let info = validate_spirv_binary(&spv).expect("call/dedup SPIR-V should validate");
    assert_eq!(info.function_count, 3);
    assert_eq!(info.constant_count, 5);

    let words = decode_words(&spv);
    let (mut const_42_count, mut call_count, mut pc) = (0usize, 0usize, 5usize);
    while pc < words.len() {
        let (wc, op) = ((words[pc] >> 16) as usize, (words[pc] & 0xFFFF) as u16);
        if op == OP_CONSTANT && wc == 5 && words[pc + 3] == 42 && words[pc + 4] == 0 {
            const_42_count += 1;
        }
        if op == OP_FUNCTION_CALL {
            call_count += 1;
        }
        pc += wc;
    }
    assert_eq!(const_42_count, 1, "constant 42 must be deduplicated");
    assert_eq!(
        call_count, 2,
        "main calls helper and GLCompute wrapper calls main"
    );
}
