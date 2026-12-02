// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `aarch64` (part 5: parallel phi, ABI invariants, ADRP BSS math).

use super::*;
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
use gift_ir::upq::NodeFlags;
#[test]
fn a64_parallel_phi_swap_and_struct_bss_emit_cleanly() {
    let mut m = UpqModule::new("a64_phi_struct");
    m.intern_default_types();

    let mut cfg = CfgBuilder::new();
    let (b0, b1, b2) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
    for (s, d) in [(b0, b1), (b1, b1), (b1, b2)] {
        cfg.add_edge(s, d);
    }
    cfg.switch_to_block(b0);
    let (c1, c2, c0) = (
        emit_const(&mut cfg, 10, pure_f()),
        emit_const(&mut cfg, 20, pure_f()),
        emit_const(&mut cfg, 0, pure_f()),
    );
    emit_op(
        &mut cfg,
        OpCode::Jump,
        meta_in(),
        term_f(),
        b1.raw(),
        0,
        0,
        TY_UNIT,
    );

    cfg.switch_to_block(b1);
    let (o1, l1) = cfg.push_ext_operands(&[b0.raw(), c1.raw(), b1.raw(), 5]); // swapped phi_b
    let phi_a = emit_op(
        &mut cfg,
        OpCode::Phi,
        meta_ext(),
        pure_f(),
        o1,
        l1,
        0,
        TY_I64,
    );
    let (o2, l2) = cfg.push_ext_operands(&[b0.raw(), c2.raw(), b1.raw(), phi_a.raw()]);
    let phi_b = emit_op(
        &mut cfg,
        OpCode::Phi,
        meta_ext(),
        pure_f(),
        o2,
        l2,
        0,
        TY_I64,
    );
    emit_op(
        &mut cfg,
        OpCode::Branch,
        meta_in(),
        term_f(),
        c0.raw(),
        b1.raw(),
        b2.raw(),
        TY_UNIT,
    );

    cfg.switch_to_block(b2);
    let st = emit_struct_new(&mut cfg, &[phi_a.raw(), phi_b.raw()]);
    let p = emit_pure(&mut cfg, OpCode::StructProj, st.raw(), 1, 0, TY_I64);
    emit_ret(&mut cfg, p);

    push_fn(&mut m, 1, "main", Vec::new(), TY_I64, cfg);
    m.entry_fn_id = Some(1);

    let img = compile_module_aarch64(&m, A64TargetOs::Linux).expect("a64 compile");
    assert_eq!(img.bss_fixups.len(), 1);
    let elf = emit_elf64_aarch64_from_image(&img);
    assert_eq!(
        read_u16_le(&elf, 56),
        3,
        "a64 ELF64 with StructNew must emit 3 phdrs"
    );
}

#[test]
fn a64_abi_sp_alignment_exit_group_and_callee_saved_invariants() {
    let mut callee_cfg = CfgBuilder::new();
    let cb = callee_cfg.new_block();
    callee_cfg.switch_to_block(cb);
    let p0 = emit_pure(&mut callee_cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let p8 = emit_pure(&mut callee_cfg, OpCode::Param, 8, 0, 0, TY_I64);
    let sum = emit_pure(&mut callee_cfg, OpCode::IAdd, p0.raw(), p8.raw(), 0, TY_I64);
    emit_ret(&mut callee_cfg, sum);

    let mut main_cfg = CfgBuilder::new();
    let mb = main_cfg.new_block();
    main_cfg.switch_to_block(mb);
    let arg_ids: Vec<u32> = (1..=9u64)
        .map(|i| emit_const(&mut main_cfg, i, pure_f()).raw())
        .collect();
    let (ao, al) = main_cfg.push_ext_operands(&arg_ids);
    let call = emit_op(
        &mut main_cfg,
        OpCode::Call,
        meta_ext(),
        NodeFlags::EMPTY,
        2,
        ao,
        al,
        TY_I64,
    );
    emit_ret(&mut main_cfg, call);

    let mut m = UpqModule::new("a64_abi_invariants");
    m.intern_default_types();
    push_fn(&mut m, 1, "main", Vec::new(), TY_I64, main_cfg);
    push_fn(&mut m, 2, "sum9", vec![TY_I64; 9], TY_I64, callee_cfg);
    m.entry_fn_id = Some(1);

    let elf = emit_elf64_aarch64(&m).expect("AArch64 ABI ELF64 emission");
    let words = code_words(&elf[ELF64_A64_TEXT_FILE_OFFSET as usize..]);

    assert_eq!(
        words[1], 0xD280_0BC8,
        "_start must load LINUX_A64_SYS_EXIT_GROUP (94) into X8"
    );
    assert_eq!(words[2], 0xD400_0001, "_start must execute SVC #0");

    for &w in &words {
        if (w & 0xFFC0_03FF) == 0xD100_03FF {
            let imm12 = (w >> 10) & 0xFFF;
            assert_eq!(
                imm12 % 16,
                0,
                "SUB SP, SP, #{imm12} violates 16-byte SP alignment"
            );
        }
        let rd = w & 0x1F;
        let is_branch_or_sys = matches!(w >> 26, 0b000101 | 0b100101)
            || matches!(w >> 24, 0x54 | 0xB4 | 0xB5 | 0xD4 | 0xD6)
            || matches!(w & 0xFFC0_0000, 0xF900_0000 | 0x3900_0000 | 0xA980_0000)
            || (w & 0xFFE0_0C00) == 0xF800_0000;
        if !is_branch_or_sys {
            assert!(
                !(18..=28).contains(&rd),
                "word {w:#010x} writes callee-saved/platform register X{rd}"
            );
        }
    }
    let stp_count = words.iter().filter(|&&w| w == 0xA9BF_7BFD).count();
    let ldp_count = words.iter().filter(|&&w| w == 0xA8C1_7BFD).count();
    assert!(
        stp_count >= 2 && ldp_count >= stp_count,
        "STP/LDP FP,LR prologue/epilogue mismatch"
    );
}

#[test]
fn a64_adrp_add_bss_relocation_math_exact() {
    for &(pc_vaddr, bss_vaddr) in &[
        (0x0040_1040u64, 0x0040_2000u64),
        (0x0040_1FFCu64, 0x0040_2000u64),
        (0x0040_1000u64, 0x0040_5000u64),
        (0x0040_1234u64, 0x0050_0000u64),
    ] {
        let mut buf = (0x9000_0000u32 | A64Reg::X11.enc()).to_le_bytes();
        patch_adrp_bss(&mut buf, 0, pc_vaddr, bss_vaddr);
        let patched = u32::from_le_bytes(buf);
        assert_eq!(patched & 0x9F00_001F, 0x9000_0000 | A64Reg::X11.enc());
        let resolved = ((pc_vaddr & !0xFFF) as i64) + (decode_adrp_page_delta(patched) << 12);
        assert_eq!(
            resolved as u64, bss_vaddr,
            "ADRP relocation mismatch for pc={pc_vaddr:#x} bss={bss_vaddr:#x}"
        );
    }
}
