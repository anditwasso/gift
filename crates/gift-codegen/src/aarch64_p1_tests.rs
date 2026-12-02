// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `aarch64` (part 1: emitter encodings, ELF64 header, macOS lowering).

use super::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
use gift_ir::upq::NodeFlags;
#[test]
fn a64_emitter_exact_instruction_word_encodings() {
    use A64Reg as R;
    let mut asm = A64Emitter::new();
    let lbl = asm.new_label();

    asm.stp_pre(R::FP, R::LR, R::SP, -2);
    asm.mov_sp(R::FP, R::SP);
    asm.movz(R::X8, 93, 0);
    asm.movk(R::X0, 0x1234, 1);
    for f in [
        A64Emitter::add,
        A64Emitter::sub,
        A64Emitter::mul,
        A64Emitter::sdiv,
    ] {
        f(&mut asm, R::X0, R::X1, R::X2);
    }
    asm.msub(R::X3, R::X0, R::X2, R::X1);
    for f in [
        A64Emitter::and,
        A64Emitter::orr,
        A64Emitter::eor,
        A64Emitter::lslv,
        A64Emitter::lsrv,
        A64Emitter::asrv,
    ] {
        f(&mut asm, R::X0, R::X1, R::X2);
    }
    asm.cmp(R::X1, R::X2);
    asm.cset(R::X0, A64Cond::Eq);
    asm.cset(R::X0, A64Cond::Lt);
    asm.cbz(R::X0, lbl);
    asm.svc(0);
    asm.svc(0x80);
    asm.ldp_post(R::FP, R::LR, R::SP, 2);
    asm.bind_label(lbl);
    asm.ret();

    let img = asm
        .finish(0, A64TargetOs::Linux)
        .expect("branch fixups must resolve");
    const EXPECTED: [u32; 23] = [
        0xA9BF_7BFD,
        0x9100_03FD,
        0xD280_0BA8,
        0xF2A2_4680,
        0x8B02_0020,
        0xCB02_0020,
        0x9B02_7C20,
        0x9AC2_0C20,
        0x9B02_8403,
        0x8A02_0020,
        0xAA02_0020,
        0xCA02_0020,
        0x9AC2_2020,
        0x9AC2_2420,
        0x9AC2_2820,
        0xEB02_003F,
        0x9A9F_17E0,
        0x9A9F_A7E0,
        0xB400_0080,
        0xD400_0001,
        0xD400_1001,
        0xA8C1_7BFD,
        0xD65F_03C0,
    ];
    assert_eq!(code_words(&img.code), EXPECTED);
}

#[test]
fn elf64_aarch64_header_and_segments_are_valid() {
    let elf =
        emit_elf64_aarch64(&sample_const_module(42)).expect("AArch64 ELF64 emission must succeed");
    let text_off = ELF64_A64_TEXT_FILE_OFFSET as usize;
    assert!(elf.len() > text_off && (elf.len() - text_off).is_multiple_of(4));
    assert_eq!(&elf[0..6], &[0x7F, b'E', b'L', b'F', 2, 1]);

    for (off, exp) in [
        (16, ET_EXEC),
        (18, EM_AARCH64),
        (52, ELF64_A64_EHDR_SIZE),
        (54, ELF64_A64_PHDR_SIZE),
        (56, 2),
    ] {
        assert_eq!(read_u16_le(&elf, off), exp);
    }
    let code_len = (elf.len() as u64) - ELF64_A64_TEXT_FILE_OFFSET;
    for (off, exp) in [(64, PT_LOAD), (68, PF_R | PF_X)] {
        assert_eq!(read_u32_le(&elf, off), exp);
    }
    for (off, exp) in [
        (24, ELF64_A64_TEXT_VADDR),
        (32, 64),
        (72, ELF64_A64_TEXT_FILE_OFFSET),
        (80, ELF64_A64_TEXT_VADDR),
        (96, code_len),
        (104, code_len),
    ] {
        assert_eq!(read_u64_le(&elf, off), exp);
    }
    assert_eq!(read_u32_le(&elf, text_off) >> 26, 0b100101);
    assert_eq!(read_u32_le(&elf, text_off + 4), 0xD280_0BC8);
    assert_eq!(read_u32_le(&elf, text_off + 8), 0xD400_0001);
}

#[test]
fn compile_module_aarch64_handles_macos_syscalls_arith_cmp_branch_and_print() {
    let mut module = UpqModule::new("a64_full_test");
    module.intern_default_types();
    module
        .fn_sigs
        .push(mk_sig(100, "print_i64", vec![TY_I64], TY_UNIT));

    let mut cfg = CfgBuilder::new();
    let (b0, b_then, b_else) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
    cfg.switch_to_block(b0);
    let (a, b) = (
        emit_const(&mut cfg, 100, NodeFlags::EMPTY),
        emit_const(&mut cfg, 7, NodeFlags::EMPTY),
    );
    let rem = emit_op(
        &mut cfg,
        OpCode::IRemS,
        meta_in(),
        NodeFlags::EMPTY,
        a.raw(),
        b.raw(),
        0,
        TY_I64,
    );
    let cmp = emit_op(
        &mut cfg,
        OpCode::ICmp,
        meta_in(),
        NodeFlags::EMPTY,
        rem.raw(),
        b.raw(),
        CmpPred::LtS as u32,
        TY_BOOL,
    );
    emit_op(
        &mut cfg,
        OpCode::Branch,
        meta_in(),
        term_f(),
        cmp.raw(),
        b_then.0,
        b_else.0,
        TY_UNIT,
    );

    cfg.switch_to_block(b_then);
    emit_op(
        &mut cfg,
        OpCode::Call,
        meta_in(),
        NodeFlags::EMPTY,
        100,
        rem.raw(),
        NodeId::NONE.raw(),
        TY_UNIT,
    );
    emit_ret(&mut cfg, rem);
    cfg.switch_to_block(b_else);
    emit_ret(&mut cfg, b);

    push_fn(&mut module, 1, "main", Vec::new(), TY_I64, cfg);
    module.entry_fn_id = Some(1);

    let compiled =
        compile_module_aarch64(&module, A64TargetOs::MacOs).expect("macOS ARM64 compilation");
    assert_eq!(compiled.entry_offset, 0);
    assert_eq!(compiled.os, A64TargetOs::MacOs);
    assert!(compiled.code.len().is_multiple_of(4));
    assert_eq!(read_u32_le(&compiled.code, 0) >> 26, 0b100101);
    assert_eq!(read_u32_le(&compiled.code, 4), 0xD280_0030);
    assert_eq!(read_u32_le(&compiled.code, 8), 0xD400_1001);
}
