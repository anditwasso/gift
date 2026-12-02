// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `riscv64` (part 7).

use super::p1_tests::*;
use super::*;
use gift_ir::module::{CfgBuilder, TY_I64};

fn eval_auipc_addi_pair(pc_vaddr: u64, auipc_word: u32, addi_word: u32) -> u64 {
    assert_eq!(
        auipc_word & 0x7F,
        u32::from(OPCODE_AUIPC),
        "expected AUIPC opcode"
    );
    assert_eq!(
        addi_word & 0x7F,
        u32::from(OPCODE_OP_IMM),
        "expected ADDI opcode"
    );
    assert_eq!((addi_word >> 12) & 0x7, 0b000, "expected ADDI funct3");
    let rd = (auipc_word >> 7) & 0x1F;
    assert_eq!(
        ((addi_word >> 7) & 0x1F, (addi_word >> 15) & 0x1F),
        (rd, rd),
        "AUIPC/ADDI must share rd"
    );
    let hi_signed = ((auipc_word & 0xFFFF_F000) as i32) as i64;
    let lo_signed = ((addi_word as i32) >> 20) as i64;
    (pc_vaddr as i64)
        .wrapping_add(hi_signed)
        .wrapping_add(lo_signed) as u64
}

#[test]
fn rv64_auipc_addi_bss_relocation_math_and_no_slot_overwrite() {
    use Rv64Reg as R;
    let mut raw = Rv64Asm::new();
    raw.load_bss_addr(R::T1);
    assert_eq!(
        raw.offset(),
        8,
        "load_bss_addr must reserve 8 bytes for AUIPC + ADDI"
    );

    let pf = pure_flags();
    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    let (c1, c2) = (emit_const(&mut cfg, 111, pf), emit_const(&mut cfg, 222, pf));
    let st = emit_struct(&mut cfg, &[c1, c2]);
    let p = emit_pure(&mut cfg, OpCode::StructProj, st.raw(), 1, 0, TY_I64);
    emit_ret(&mut cfg, p);

    let img = compile_module_riscv64(&single_fn_module(
        "rv64_bss_reloc_check",
        0,
        cfg.finish(1, 1),
    ))
    .expect("compile");
    assert_eq!(img.bss_fixups.len(), 1);
    let elf = emit_elf64_riscv64_from_image(&img);
    let info = validate_elf64_riscv64(&elf).expect("validate");
    assert_eq!(info.phnum, 3);

    let bss_vaddr = read_u64_le(&elf, 64 + 56 + 16);
    let text_off = info.text_file_offset as usize;
    let fix_off = img.bss_fixups[0];
    let (auipc_w, addi_w, ld_w) = (
        read_u32_le(&elf, text_off + fix_off),
        read_u32_le(&elf, text_off + fix_off + 4),
        read_u32_le(&elf, text_off + fix_off + 8),
    );
    assert_eq!(
        eval_auipc_addi_pair(info.text_vaddr + fix_off as u64, auipc_w, addi_w),
        bss_vaddr
    );
    assert_eq!(ld_w, Rv64Asm::encode_i(OPCODE_LOAD, R::T2, 0b011, R::T1, 0));
}

#[test]
fn rv64_ct_select_branchless_sltu_encoding_and_abi_invariants() {
    use Rv64Reg as R;
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let cond = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let t_val = emit_pure(&mut cfg, OpCode::Param, 1, 0, 0, TY_I64);
    let f_val = emit_pure(&mut cfg, OpCode::Param, 2, 0, 0, TY_I64);
    let sel = emit_pure(
        &mut cfg,
        OpCode::CtSelect,
        cond.raw(),
        t_val.raw(),
        f_val.raw(),
        TY_I64,
    );
    emit_ret(&mut cfg, sel);

    let words = lower_single_fn("rv64_ct_select_test", 3, cfg.finish(1, 1));
    let expected_ct_seq = [
        Rv64Asm::encode_r(OPCODE_OP, R::T0, 0b011, R::ZERO, R::T0, 0x00), // sltu t0, zero, t0
        Rv64Asm::encode_r(OPCODE_OP, R::T0, 0b000, R::ZERO, R::T0, 0x20), // sub  t0, zero, t0
        Rv64Asm::encode_r(OPCODE_OP, R::T3, 0b100, R::T1, R::T2, 0x00),   // xor  t3, t1, t2
        Rv64Asm::encode_r(OPCODE_OP, R::T3, 0b111, R::T3, R::T0, 0x00),   // and  t3, t3, t0
        Rv64Asm::encode_r(OPCODE_OP, R::T0, 0b100, R::T2, R::T3, 0x00),   // xor  t0, t2, t3
    ];
    assert!(words.windows(5).any(|w| w == expected_ct_seq));
    assert!(
        words
            .iter()
            .all(|&w| (w & 0x7F) != u32::from(OPCODE_BRANCH))
    );
    for &w in &words {
        if !matches!((w & 0x7F) as u8, OPCODE_STORE | OPCODE_BRANCH) {
            let rd = (w >> 7) & 0x1F;
            assert!(
                !(rd == 8 || rd == 9 || (18..=27).contains(&rd)),
                "leaf CtSelect must not write x{rd}"
            );
        }
    }
}
