// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `x86_64` (part 4).

use super::p1_tests::*;
use super::*;
use gift_ir::module::{CfgBuilder, CmpPred};

#[test]
fn tail_call_elimination_self_recursive_and_sibcall() {
    // 1. Self-recursive tail call: `sum_down(n, acc)` loops via `jmp body_label` with zero `call`.
    let mut self_cfg = CfgBuilder::new();
    let (b_entry, b_base, b_rec) = (
        self_cfg.new_block(),
        self_cfg.new_block(),
        self_cfg.new_block(),
    );
    self_cfg.switch_to_block(b_entry);
    let n = emit_pure(&mut self_cfg, OpCode::Param, 0, 0);
    let acc = emit_pure(&mut self_cfg, OpCode::Param, 1, 0);
    let c0 = emit_const(&mut self_cfg, 0);
    let cmp = emit_pure3(
        &mut self_cfg,
        OpCode::ICmp,
        n.raw(),
        c0.raw(),
        CmpPred::Eq as u32,
    );
    emit_branch(&mut self_cfg, b_entry, cmp, b_base, b_rec);
    self_cfg.switch_to_block(b_base);
    emit_term(&mut self_cfg, OpCode::Return, acc.raw(), 0, 0);
    self_cfg.switch_to_block(b_rec);
    let c1 = emit_const(&mut self_cfg, 1);
    let n1 = emit_pure(&mut self_cfg, OpCode::ISub, n.raw(), c1.raw());
    let acc1 = emit_pure(&mut self_cfg, OpCode::IAdd, acc.raw(), n.raw());
    emit_term(&mut self_cfg, OpCode::TailCall, 1, n1.raw(), acc1.raw());
    let self_arena = self_cfg.finish(1, 1);
    let self_mod = make_module(
        "tco_self",
        1,
        vec![(make_sig(1, "sum_down", 2), self_arena.clone())],
    );

    let mut asm = X86Asm::new();
    let (fn_lbl, print_lbl, trap_lbl) = (asm.new_label(), asm.new_label(), asm.new_label());
    let fn_labels = BTreeMap::from([(1u64, fn_lbl)]);
    lower_function(
        &mut asm,
        &self_mod,
        &self_arena,
        X86Abi::SysV,
        fn_lbl,
        &fn_labels,
        print_lbl,
        trap_lbl,
    )
    .expect("self tail-call lowering");
    assert_eq!(
        asm.fixups
            .iter()
            .filter(|f| asm.code[f.patch_offset - 1] == 0xE8)
            .count(),
        0
    );
    let jmp_fixups: Vec<Rel32Fixup> = asm
        .fixups
        .iter()
        .copied()
        .filter(|f| asm.code[f.patch_offset - 1] == 0xE9)
        .collect();
    assert_eq!(jmp_fixups.len(), 1);
    assert!(asm.labels[jmp_fixups[0].target.0 as usize].expect("bound body_label") > 4);
    asm.bind_label(print_lbl);
    asm.bind_label(trap_lbl);
    assert_eq!(
        &asm.finish(0).expect("self tco fixups").code[0..4],
        &[0xF3, 0x0F, 0x1E, 0xFA]
    );

    // 2. Sibling tail call (sibcall): `wrapper(x)` tears down its frame and `jmp`s to `helper`.
    let mut wrap_cfg = CfgBuilder::new();
    let wb0 = wrap_cfg.new_block();
    wrap_cfg.switch_to_block(wb0);
    let wx = emit_pure(&mut wrap_cfg, OpCode::Param, 0, 0);
    emit_term(
        &mut wrap_cfg,
        OpCode::TailCall,
        2,
        wx.raw(),
        NodeId::NONE.raw(),
    );
    let wrap_arena = wrap_cfg.finish(1, 1);
    let sib_mod = make_module(
        "tco_sibcall",
        1,
        vec![
            (make_sig(1, "wrapper", 1), wrap_arena.clone()),
            (make_sig(2, "helper", 1), build_inc_helper(2)),
        ],
    );

    let mut sib_asm = X86Asm::new();
    let (wrap_lbl, help_lbl, s_print, s_trap) = (
        sib_asm.new_label(),
        sib_asm.new_label(),
        sib_asm.new_label(),
        sib_asm.new_label(),
    );
    let sib_labels = BTreeMap::from([(1u64, wrap_lbl), (2u64, help_lbl)]);
    lower_function(
        &mut sib_asm,
        &sib_mod,
        &wrap_arena,
        X86Abi::SysV,
        wrap_lbl,
        &sib_labels,
        s_print,
        s_trap,
    )
    .expect("sibcall lowering");
    assert!(
        sib_asm
            .fixups
            .iter()
            .all(|f| sib_asm.code[f.patch_offset - 1] != 0xE8)
    );
    assert_eq!(sib_asm.fixups.len(), 1);
    let sib_fix = sib_asm.fixups[0];
    assert_eq!(sib_asm.code[sib_fix.patch_offset - 1], 0xE9);
    assert_eq!(sib_fix.target, help_lbl);
    assert_eq!(sib_asm.code[sib_fix.patch_offset - 2], 0x5D);
    for lbl in [help_lbl, s_print, s_trap] {
        sib_asm.bind_label(lbl);
    }
    let _ = sib_asm.finish(0).expect("sibcall fixups");

    for abi in [X86Abi::SysV, X86Abi::Win64] {
        let full = compile_upq_module_x86_64(&sib_mod, abi).expect("full sibcall module");
        assert_eq!(&full.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
    }
}
