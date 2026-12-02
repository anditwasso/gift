// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `x86_64` (part 3).

use super::p1_tests::*;
use super::*;
use gift_ir::module::{CfgBuilder, CmpPred};

#[test]
fn fib_compare_branch_fusion_lea_and_zero_dead_epilogue() {
    let mut cfg = CfgBuilder::new();
    let (b_entry, b_base, b_rec) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
    cfg.switch_to_block(b_entry);
    let n = emit_pure(&mut cfg, OpCode::Param, 0, 0);
    let c1_cmp = emit_const(&mut cfg, 1);
    let cmp = emit_pure3(
        &mut cfg,
        OpCode::ICmp,
        n.raw(),
        c1_cmp.raw(),
        CmpPred::LeS as u32,
    );
    emit_branch(&mut cfg, b_entry, cmp, b_base, b_rec);

    cfg.switch_to_block(b_base);
    emit_term(&mut cfg, OpCode::Return, n.raw(), 0, 0);

    cfg.switch_to_block(b_rec);
    let c1 = emit_const(&mut cfg, 1);
    let n_m1 = emit_pure(&mut cfg, OpCode::ISub, n.raw(), c1.raw());
    let f1 = emit_call(&mut cfg, 1, n_m1.raw(), NodeId::NONE.raw());
    let c2 = emit_const(&mut cfg, 2);
    let n_m2 = emit_pure(&mut cfg, OpCode::ISub, n.raw(), c2.raw());
    let f2 = emit_call(&mut cfg, 1, n_m2.raw(), NodeId::NONE.raw());
    let sum = emit_pure(&mut cfg, OpCode::IAdd, f1.raw(), f2.raw());
    emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);

    let fib_arena = cfg.finish(1, 1);
    let module = make_module(
        "fib_opt",
        1,
        vec![(make_sig(1, "fib", 1), fib_arena.clone())],
    );
    let storage = FnStorage::build(&module, &fib_arena, X86Abi::SysV).expect("fib storage");
    assert!(!storage.saved_regs.contains(&Reg::R13));

    let n_reg = storage
        .reg_of(n.raw() as usize)
        .expect("n must be in a callee-saved reg");
    let (_, img) = lower_single_sysv(&module, &fib_arena);

    for needle in [
        asm_bytes(|a| a.cmp_ri(n_reg, 1)),
        asm_bytes(|a| a.lea_base_disp(Reg::Rdi, n_reg, -1)),
        asm_bytes(|a| a.lea_base_disp(Reg::Rdi, n_reg, -2)),
    ] {
        assert!(
            img.code
                .windows(needle.len())
                .any(|w| w == needle.as_slice())
        );
    }
    assert!(!img.code.windows(4).any(|w| w == [0x48, 0x0F, 0xB6, 0xC0]));
    // No push r13 (`41 55`) / pop r13 (`41 5D`) and no dead trailing xor eax, eax epilogue.
    for forbidden in [[0x41, 0x55], [0x41, 0x5D], [0x31, 0xC0]] {
        assert!(!img.code.windows(2).any(|w| w == forbidden));
    }
    assert_eq!(*img.code.last().expect("non-empty code"), 0xC3);
}

#[test]
fn branchless_select_emits_cmovne_without_jumps() {
    let enc = asm_bytes(|a| {
        a.cmovne_rr(Reg::Rax, Reg::Rcx);
        a.cmovne_rr(Reg::R8, Reg::R9);
    });
    assert_eq!(&enc[0..4], &[0x48, 0x0F, 0x45, 0xC1]);
    assert_eq!(&enc[4..8], &[0x4D, 0x0F, 0x45, 0xC1]);

    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let cond = emit_pure(&mut cfg, OpCode::Param, 0, 0);
    let t_val = emit_pure(&mut cfg, OpCode::Param, 1, 0);
    let f_val = emit_pure(&mut cfg, OpCode::Param, 2, 0);
    let sel = emit_pure3(
        &mut cfg,
        OpCode::Select,
        cond.raw(),
        t_val.raw(),
        f_val.raw(),
    );
    emit_term(&mut cfg, OpCode::Return, sel.raw(), 0, 0);

    let arena = cfg.finish(1, 1);
    let module = make_module(
        "select_cmovne",
        1,
        vec![(make_sig(1, "sel", 3), arena.clone())],
    );
    let (fixup_count, img) = lower_single_sysv(&module, &arena);

    assert_eq!(
        fixup_count, 0,
        "Select must lower branchlessly with zero jumps"
    );
    assert!(
        img.code.windows(2).any(|w| w == [0x0F, 0x45]),
        "must emit CMOVNE (0F 45)"
    );
    assert!(
        !img.code
            .windows(2)
            .any(|w| w == [0x0F, 0x84] || w == [0x0F, 0x85])
    );
    assert_eq!(&img.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
    assert_eq!(*img.code.last().expect("non-empty code"), 0xC3);
}

#[test]
fn leaf_function_omits_frame_pointer_prologue_and_epilogue() {
    let mut const_cfg = CfgBuilder::new();
    let cb0 = const_cfg.new_block();
    const_cfg.switch_to_block(cb0);
    let c42 = emit_const(&mut const_cfg, 42);
    emit_term(&mut const_cfg, OpCode::Return, c42.raw(), 0, 0);
    let const_arena = const_cfg.finish(1, 1);
    let const_mod = make_module(
        "leaf_const",
        1,
        vec![(make_sig(1, "const42", 0), const_arena.clone())],
    );

    for abi in [X86Abi::SysV, X86Abi::Win64] {
        let st = FnStorage::build(&const_mod, &const_arena, abi).expect("leaf storage");
        assert!(st.omit_fp && st.sub_rsp_i32 == 0 && st.saved_regs.is_empty());
    }
    let (_, const_img) = lower_single_sysv(&const_mod, &const_arena);
    // Exact minimal leaf sequence: `endbr64; mov eax, 42; ret` (10 bytes, zero RBP traffic).
    assert_eq!(
        const_img.code,
        vec![0xF3, 0x0F, 0x1E, 0xFA, 0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3]
    );

    let mut add_cfg = CfgBuilder::new();
    let ab0 = add_cfg.new_block();
    add_cfg.switch_to_block(ab0);
    let pa = emit_pure(&mut add_cfg, OpCode::Param, 0, 0);
    let pb = emit_pure(&mut add_cfg, OpCode::Param, 1, 0);
    let sum = emit_pure(&mut add_cfg, OpCode::IAdd, pa.raw(), pb.raw());
    emit_term(&mut add_cfg, OpCode::Return, sum.raw(), 0, 0);
    let add_arena = add_cfg.finish(2, 1);
    let add_mod = make_module(
        "leaf_add",
        2,
        vec![(make_sig(2, "add_pair", 2), add_arena.clone())],
    );

    let add_st = FnStorage::build(&add_mod, &add_arena, X86Abi::SysV).expect("add storage");
    assert!(add_st.omit_fp && add_st.sub_rsp_i32 == 0);
    let (_, add_img) = lower_single_sysv(&add_mod, &add_arena);
    assert_eq!(&add_img.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
    assert!(
        !add_img
            .code
            .windows(4)
            .any(|w| w == [0x55, 0x48, 0x89, 0xE5])
    );
    assert!(!add_img.code.contains(&0x55) && !add_img.code.contains(&0x5D));
    assert_eq!(*add_img.code.last().expect("non-empty code"), 0xC3);
}
