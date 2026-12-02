// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `aarch64` (part 2: Pettis-Hansen layout and peephole passes).

use super::*;
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
use gift_ir::upq::MultGrade;
#[test]
fn a64_pettis_hansen_cold_block_sinking_and_fallthrough_elision() {
    let term_meta = mk_meta(MultGrade::Zero);
    let mut cfg = CfgBuilder::new();
    let (b0, b1_cold, b2_hot, b3_exit) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );

    cfg.switch_to_block(b0);
    let cond = emit_const(&mut cfg, 1, pure_f());
    emit_op(
        &mut cfg,
        OpCode::Branch,
        term_meta,
        term_f(),
        cond.raw(),
        b2_hot.raw(),
        b1_cold.raw(),
        TY_UNIT,
    );
    cfg.add_edge(b0, b1_cold);
    cfg.add_edge(b0, b2_hot);

    cfg.switch_to_block(b1_cold);
    emit_op(
        &mut cfg,
        OpCode::Trap,
        term_meta,
        term_f(),
        0,
        0,
        0,
        TY_UNIT,
    );

    cfg.switch_to_block(b2_hot);
    let val = emit_const(&mut cfg, 42, pure_f());
    emit_op(
        &mut cfg,
        OpCode::Jump,
        term_meta,
        term_f(),
        b3_exit.raw(),
        0,
        0,
        TY_UNIT,
    );
    cfg.add_edge(b2_hot, b3_exit);

    cfg.switch_to_block(b3_exit);
    emit_op(
        &mut cfg,
        OpCode::Return,
        term_meta,
        term_f(),
        val.raw(),
        0,
        0,
        TY_UNIT,
    );

    let ph_arena = cfg.finish(2, 1);
    let layout = plan_pettis_hansen_layout(&ph_arena);
    assert_eq!(layout.cold_blocks, vec![b1_cold.raw()]);
    assert_eq!(
        layout.ordered_blocks,
        vec![b0.raw(), b2_hot.raw(), b3_exit.raw(), b1_cold.raw()]
    );
    assert!(layout.fallthrough_edges >= 2);

    let mut ph_mod = UpqModule::new("a64_pettis_hansen_demo");
    ph_mod.intern_default_types();
    ph_mod.fn_sigs.push(mk_sig(2, "main", Vec::new(), TY_I64));
    ph_mod.functions.push(ph_arena.clone());
    ph_mod.entry_fn_id = Some(2);

    let mut ph_asm = A64Emitter::new();
    let (ph_fn_lbl, ph_print_lbl, ph_trap_lbl) =
        (ph_asm.new_label(), ph_asm.new_label(), ph_asm.new_label());
    let ph_fn_labels = BTreeMap::from([(2, ph_fn_lbl)]);
    LowerCtx::new(
        &mut ph_asm,
        &ph_mod,
        &ph_arena,
        &ph_fn_labels,
        ph_print_lbl,
        ph_trap_lbl,
    )
    .lower_function(ph_fn_lbl)
    .expect("AArch64 Pettis-Hansen lowering must succeed");

    assert_eq!(ph_asm.fixups.len(), 1);
    assert_eq!(ph_asm.fixups[0].kind, BranchFixupKind::Imm19);
    ph_asm.bind_label(ph_print_lbl);
    ph_asm.bind_label(ph_trap_lbl);
    let ph_img = ph_asm
        .finish(0, A64TargetOs::Linux)
        .expect("AArch64 fixups must resolve");
    let words = code_words(&ph_img.code);

    assert!(
        words.iter().all(|&w| (w >> 26) != 0b000101),
        "redundant unconditional B jumps must be elided"
    );
    let hot_ret_pos = words
        .iter()
        .position(|&w| w == OP_RET)
        .expect("hot RET must be emitted");
    let cold_brk_pos = words
        .iter()
        .position(|&w| w == 0xD420_0020)
        .expect("cold BRK #1 must be emitted");
    assert!(cold_brk_pos > hot_ret_pos);
}

#[test]
fn a64_peephole_skips_self_move_and_fallthrough_branch() {
    use A64Reg as R;
    let mut asm = A64Emitter::new();
    let next = asm.new_label();

    asm.mov_rr(R::X9, R::X9);
    asm.mov_sp(R::SP, R::SP);
    asm.mov_rr(R::X0, R::X1);
    asm.b(next);
    asm.bind_label(next);
    asm.ret();

    let img = asm
        .finish(0, A64TargetOs::Linux)
        .expect("peephole finish must succeed");
    assert_eq!(code_words(&img.code), [0xAA01_03E0, OP_RET]);
}
