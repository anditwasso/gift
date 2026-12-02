// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `aarch64` (part 4: tail calls and leaf frame elision).

use super::*;
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
use gift_ir::upq::NodeFlags;
#[test]
fn a64_tail_call_lowers_to_epilogue_restore_and_unconditional_b() {
    let mut callee_cfg = CfgBuilder::new();
    let cb = callee_cfg.new_block();
    callee_cfg.switch_to_block(cb);
    let cp0 = emit_pure(&mut callee_cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let c1 = emit_const(&mut callee_cfg, 1, pure_f());
    let res = emit_pure(
        &mut callee_cfg,
        OpCode::IAdd,
        cp0.raw(),
        c1.raw(),
        0,
        TY_I64,
    );
    emit_ret(&mut callee_cfg, res);
    let callee_arena = callee_cfg.finish(2, 1);

    let mut caller_cfg = CfgBuilder::new();
    let ce = caller_cfg.new_block();
    caller_cfg.switch_to_block(ce);
    let p0 = emit_pure(&mut caller_cfg, OpCode::Param, 0, 0, 0, TY_I64);
    emit_op(
        &mut caller_cfg,
        OpCode::TailCall,
        meta_in(),
        term_f(),
        2,
        p0.raw(),
        NodeId::NONE.raw(),
        TY_I64,
    );
    let caller_arena = caller_cfg.finish(1, 1);

    let mut module = UpqModule::new("a64_tailcall_test");
    module.intern_default_types();
    module.fn_sigs.push(mk_sig(1, "main", vec![TY_I64], TY_I64));
    module.fn_sigs.push(mk_sig(2, "add1", vec![TY_I64], TY_I64));
    module.functions.push(caller_arena.clone());
    module.functions.push(callee_arena.clone());
    module.entry_fn_id = Some(1);

    let mut asm = A64Emitter::new();
    let (caller_lbl, callee_lbl, print_lbl, trap_lbl) = (
        asm.new_label(),
        asm.new_label(),
        asm.new_label(),
        asm.new_label(),
    );
    let fn_labels = BTreeMap::from([(1, caller_lbl), (2, callee_lbl)]);

    LowerCtx::new(
        &mut asm,
        &module,
        &caller_arena,
        &fn_labels,
        print_lbl,
        trap_lbl,
    )
    .lower_function(caller_lbl)
    .expect("caller lowering must succeed");
    let callee_byte_off = asm.offset();

    LowerCtx::new(
        &mut asm,
        &module,
        &callee_arena,
        &fn_labels,
        print_lbl,
        trap_lbl,
    )
    .lower_function(callee_lbl)
    .expect("callee lowering must succeed");

    asm.bind_label(print_lbl);
    asm.bind_label(trap_lbl);
    let img = asm
        .finish(0, A64TargetOs::Linux)
        .expect("tail-call fixups must resolve");
    let words = code_words(&img.code);
    let callee_word_off = callee_byte_off / 4;
    let caller_words = &words[..callee_word_off];

    assert!(
        caller_words.iter().all(|&w| (w >> 26) != 0b100101),
        "TailCall must not emit BL"
    );
    let b_pos = caller_words
        .iter()
        .position(|&w| (w >> 26) == 0b000101)
        .expect("TailCall must emit unconditional B");
    assert!(b_pos >= 2, "B must be preceded by epilogue restore");
    assert_eq!(
        caller_words[b_pos - 2],
        0x9100_03BF,
        "MOV SP, FP must precede LDP"
    );
    assert_eq!(
        caller_words[b_pos - 1],
        0xA8C1_7BFD,
        "LDP FP, LR, [SP], #16 must precede B"
    );

    let imm26 = (caller_words[b_pos] & 0x03FF_FFFF) as i32;
    assert_eq!(
        (b_pos as isize + ((imm26 << 6) >> 6) as isize) as usize,
        callee_word_off
    );
    assert_mk_mach_a64_clean(&words, true);
}

#[test]
fn a64_leaf_frame_elision_skips_stp_ldp_and_preserves_non_leaf_frame() {
    let mut leaf_cfg = CfgBuilder::new();
    let lb = leaf_cfg.new_block();
    leaf_cfg.switch_to_block(lb);
    let lp0 = emit_pure(&mut leaf_cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let lp1 = emit_pure(&mut leaf_cfg, OpCode::Param, 1, 0, 0, TY_I64);
    let sum = emit_pure(&mut leaf_cfg, OpCode::IAdd, lp0.raw(), lp1.raw(), 0, TY_I64);
    emit_ret(&mut leaf_cfg, sum);
    let leaf_words = lower_single_fn_words(leaf_cfg.finish(20, 1), vec![TY_I64, TY_I64]);

    for forbidden in [0xA9BF_7BFD, 0xA8C1_7BFD, 0x9100_03FD, 0x9100_03BF] {
        assert!(
            !leaf_words.contains(&forbidden),
            "leaf function must skip frame word {forbidden:#010x}"
        );
    }
    assert!(
        leaf_words.contains(&OP_RET),
        "leaf function must return directly via RET"
    );
    assert_mk_mach_a64_clean(&leaf_words, true);

    let mut spill_cfg = CfgBuilder::new();
    let sb = spill_cfg.new_block();
    spill_cfg.switch_to_block(sb);
    let sp0 = emit_pure(&mut spill_cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let slot = emit_op(
        &mut spill_cfg,
        OpCode::StackSlot,
        meta_in(),
        NodeFlags::EMPTY,
        0,
        0,
        0,
        TY_I64,
    );
    emit_op(
        &mut spill_cfg,
        OpCode::Store,
        meta_in(),
        NodeFlags::EMPTY,
        slot.raw(),
        sp0.raw(),
        0,
        TY_UNIT,
    );
    let loaded = emit_op(
        &mut spill_cfg,
        OpCode::Load,
        meta_in(),
        NodeFlags::EMPTY,
        slot.raw(),
        0,
        0,
        TY_I64,
    );
    emit_ret(&mut spill_cfg, loaded);
    let spill_words = lower_single_fn_words(spill_cfg.finish(21, 1), vec![TY_I64]);

    assert!(
        spill_words.contains(&0xA9BF_7BFD),
        "stack-using function must emit STP x29, x30"
    );
    assert!(
        spill_words.contains(&0xA8C1_7BFD),
        "stack-using function must emit LDP x29, x30"
    );
    assert_mk_mach_a64_clean(&spill_words, true);
}
