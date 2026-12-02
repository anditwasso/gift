// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `x86_64` (part 2).

use super::p1_tests::*;
use super::*;
use gift_ir::module::CfgBuilder;

#[test]
fn leaf_regalloc_and_pettis_hansen_fallthrough_elision() {
    let mut arith_cfg = CfgBuilder::new();
    let entry = arith_cfg.new_block();
    arith_cfg.switch_to_block(entry);
    let (c1, c2) = (
        emit_const(&mut arith_cfg, 10),
        emit_const(&mut arith_cfg, 20),
    );
    let s1 = emit_pure(&mut arith_cfg, OpCode::IAdd, c1.raw(), c2.raw());
    let (c3, c4) = (
        emit_const(&mut arith_cfg, 30),
        emit_const(&mut arith_cfg, 5),
    );
    let s2 = emit_pure(&mut arith_cfg, OpCode::ISub, c3.raw(), c4.raw());
    let prod = emit_pure(&mut arith_cfg, OpCode::IMul, s1.raw(), s2.raw());
    let c5 = emit_const(&mut arith_cfg, 7);
    let total = emit_pure(&mut arith_cfg, OpCode::IAdd, prod.raw(), c5.raw());
    emit_term(&mut arith_cfg, OpCode::Return, total.raw(), 0, 0);
    let arith_arena = arith_cfg.finish(1, 1);

    let reg_plan = allocate_registers(&arith_arena);
    assert!(reg_plan.register_assigned > 0);
    assert_eq!(reg_plan.register_assigned, reg_plan.total_values);
    assert!(!reg_plan.used_callee_saved.is_empty());
    assert_eq!(reg_plan.spill_slots, 0);

    let arith_mod = make_module(
        "leaf_arith",
        1,
        vec![(make_sig(1, "main", 0), arith_arena.clone())],
    );
    let (_, arith_img) = lower_single_sysv(&arith_mod, &arith_arena);
    assert!(arith_img.code.contains(&0x53) && arith_img.code.contains(&0x5B));
    assert!(arith_img.code.len() < 160);

    // Pettis-Hansen layout: cold trap block (b1) sunk to tail; fall-through jumps elided.
    let mut cfg = CfgBuilder::new();
    let (b0, b1_cold, b2_hot, b3_exit) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );
    cfg.switch_to_block(b0);
    let cond = emit_const(&mut cfg, 1);
    emit_term(
        &mut cfg,
        OpCode::Branch,
        cond.raw(),
        b2_hot.raw(),
        b1_cold.raw(),
    );
    cfg.add_edge(b0, b1_cold);
    cfg.add_edge(b0, b2_hot);
    cfg.switch_to_block(b1_cold);
    emit_term(&mut cfg, OpCode::Trap, 0, 0, 0);
    cfg.switch_to_block(b2_hot);
    let val = emit_const(&mut cfg, 42);
    emit_term(&mut cfg, OpCode::Jump, b3_exit.raw(), 0, 0);
    cfg.add_edge(b2_hot, b3_exit);
    cfg.switch_to_block(b3_exit);
    emit_term(&mut cfg, OpCode::Return, val.raw(), 0, 0);

    let ph_arena = cfg.finish(2, 1);
    let layout = plan_pettis_hansen_layout(&ph_arena);
    assert_eq!(layout.cold_blocks, vec![b1_cold.raw()]);
    assert_eq!(
        layout.ordered_blocks,
        vec![b0.raw(), b2_hot.raw(), b3_exit.raw(), b1_cold.raw()]
    );
    assert!(layout.fallthrough_edges >= 2);

    let ph_mod = make_module(
        "pettis_hansen_demo",
        2,
        vec![(make_sig(2, "main", 0), ph_arena.clone())],
    );
    let (fixup_count, ph_img) = lower_single_sysv(&ph_mod, &ph_arena);
    assert_eq!(fixup_count, 1);
    let hot_ret_pos = ph_img
        .code
        .iter()
        .position(|&b| b == 0xC3)
        .expect("hot return");
    let cold_ud2_pos = ph_img
        .code
        .windows(2)
        .position(|w| w == [0x0F, 0x0B])
        .expect("cold trap ud2");
    assert!(cold_ud2_pos > hot_ret_pos);
}

#[test]
fn non_leaf_irc_callee_saved_regalloc_and_stack_alignment() {
    let mut caller_cfg = CfgBuilder::new();
    let c_entry = caller_cfg.new_block();
    caller_cfg.switch_to_block(c_entry);
    let (p0, p1) = (
        emit_pure(&mut caller_cfg, OpCode::Param, 0, 0),
        emit_pure(&mut caller_cfg, OpCode::Param, 1, 0),
    );
    let call_res = emit_call(&mut caller_cfg, 2, p0.raw(), NodeId::NONE.raw());
    let sum1 = emit_pure(&mut caller_cfg, OpCode::IAdd, call_res.raw(), p0.raw());
    let sum2 = emit_pure(&mut caller_cfg, OpCode::IAdd, sum1.raw(), p1.raw());
    emit_term(&mut caller_cfg, OpCode::Return, sum2.raw(), 0, 0);
    let caller_arena = caller_cfg.finish(1, 1);

    let gcm_plan = run_gcm(&caller_arena);
    assert!(verify_gcm_dominance_soundness(&caller_arena, &gcm_plan));

    let module = make_module(
        "non_leaf_irc",
        1,
        vec![
            (make_sig(1, "main", 2), caller_arena.clone()),
            (make_sig(2, "helper", 1), build_inc_helper(2)),
        ],
    );

    for abi in [X86Abi::SysV, X86Abi::Win64] {
        let storage = FnStorage::build(&module, &caller_arena, abi).expect("non-leaf FnStorage");
        assert!(!storage.saved_regs.is_empty());
        assert!(storage.saved_regs.iter().all(|&r| is_callee_saved_reg(r)));
        for node_id in [p0, p1, call_res] {
            let reg = storage
                .reg_of(node_id.raw() as usize)
                .expect("live-across-call callee-saved reg");
            assert!(is_callee_saved_reg(reg));
        }
        let sub_rsp = usize::try_from(storage.sub_rsp_i32).expect("non-negative sub_rsp");
        assert_eq!((storage.saved_regs.len() * 8 + sub_rsp) % 16, 0);
        if abi == X86Abi::Win64 {
            assert!(sub_rsp >= 32);
        }
        let img = compile_upq_module_x86_64(&module, abi).expect("non-leaf module compilation");
        assert!(img.code.contains(&0x53) && img.code.contains(&0x5B));
    }
}

#[test]
fn short_imm_lea_and_peephole_mov_elision() {
    let code = asm_bytes(|asm| {
        asm.cmp_ri(Reg::Rbx, 1);
        asm.lea_base_disp(Reg::Rdi, Reg::Rbx, -1);
        asm.lea_base_disp(Reg::Rdi, Reg::R12, -2);
        asm.mov_rr(Reg::Rax, Reg::Rax); // elided self-copy
        asm.mov_rr(Reg::R12, Reg::Rax);
        asm.mov_rr(Reg::Rax, Reg::R12); // elided reverse copy
        let lbl = asm.new_label();
        asm.bind_label(lbl);
        asm.mov_rr(Reg::Rax, Reg::R12); // must NOT be elided across label
    });
    assert_eq!(&code[0..4], &[0x48, 0x83, 0xFB, 0x01]);
    assert_eq!(&code[4..8], &[0x48, 0x8D, 0x7B, 0xFF]);
    assert_eq!(&code[8..13], &[0x49, 0x8D, 0x7C, 0x24, 0xFE]);
    assert_eq!(&code[13..16], &[0x49, 0x89, 0xC4]);
    assert_eq!(&code[16..19], &[0x4C, 0x89, 0xE0]);
    assert_eq!(code.len(), 19);
}
