// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `riscv64` (part 2).

use super::p1_tests::*;
use super::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::NodeFlags;

macro_rules! emit_n {
    ($cfg:expr, $op:ident, $m:expr, $f:expr, $a:expr, $b:expr, $c:expr, $ty:expr) => {
        $cfg.emit(
            UpqNode::new(OpCode::$op, $m, $f, $a, $b, $c),
            $ty,
            DebugSpan::DUMMY,
        )
    };
}

#[test]
fn rv64_li64_materializes_all_64bit_edge_cases() {
    const CASES: [u64; 15] = [
        0,
        1,
        u64::MAX,
        2047,
        2048,
        (-2048i64) as u64,
        (-2049i64) as u64,
        0x0000_0000_7FFF_F7FF,
        0x0000_0000_7FFF_F800,
        0x0000_0000_7FFF_FFFF,
        0x0000_0000_8000_0000,
        i64::MIN as u64,
        i64::MAX as u64,
        0x0123_4567_89AB_CDEF,
        0xDEAD_BEEF_CAFE_BABE,
    ];
    for val in CASES {
        let mut asm = Rv64Asm::new();
        asm.li64(Rv64Reg::T0, val);
        let img = asm.finish(0).expect("li64 has no unresolved fixups");
        assert_eq!(eval_li64_sequence(&img.code, Rv64Reg::T0.enc()), val);
    }
}

#[test]
fn rv64_elf64_emission_and_structural_validation() {
    let elf = emit_elf64_riscv64(&sample_const_module(42)).expect("RV64 ELF64 emission");
    let info = validate_elf64_riscv64(&elf).expect("RV64 ELF64 validation");
    assert_eq!(
        (
            info.e_machine,
            info.e_flags,
            info.entry_vaddr,
            info.phnum,
            info.text_file_offset,
            info.text_vaddr,
            info.text_size
        ),
        (
            EM_RISCV,
            EF_RISCV_FLOAT_ABI_SOFT,
            ELF64_RV64_TEXT_VADDR,
            2,
            ELF64_RV64_TEXT_FILE_OFFSET,
            ELF64_RV64_TEXT_VADDR,
            (elf.len() as u64) - ELF64_RV64_TEXT_FILE_OFFSET
        )
    );
    let words = decode_words(&elf[ELF64_RV64_TEXT_FILE_OFFSET as usize..]);
    for idx in [0, 2] {
        assert_eq!(
            (words[idx] & 0x7F, (words[idx] >> 7) & 0x1F),
            (u32::from(OPCODE_JAL), Rv64Reg::RA.enc())
        );
    }
    assert_eq!(&words[4..7], &[0x05E0_0893, 0x0000_0073, 0x0010_0073]);

    let mut bad = elf;
    bad[18..20].copy_from_slice(&62u16.to_le_bytes()); // EM_X86_64
    assert!(matches!(
        validate_elf64_riscv64(&bad),
        Err(Rv64Error::InvalidElf(_))
    ));
}

#[test]
fn rv64_compiles_multi_function_branch_loop_and_phi() {
    let mut m = UpqModule::new("rv64_loop_call_test");
    m.intern_default_types();
    let (mi, me, tf) = (inl(), ext(), term_flags());

    let mut cfg = CfgBuilder::new();
    let (b_entry, b_loop, b_body, b_exit) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );
    cfg.switch_to_block(b_entry);
    let n_param = emit_n!(cfg, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    let zero = emit_const(&mut cfg, 0, NodeFlags::EMPTY);
    let one = emit_const(&mut cfg, 1, NodeFlags::EMPTY);
    emit_n!(cfg, Jump, mi, tf, b_loop.0, 0, 0, TY_UNIT);

    cfg.switch_to_block(b_loop);
    let (pi_off, pi_len) = cfg.push_ext_operands(&[b_entry.0, zero.raw(), b_body.0, 8]);
    let phi_i = emit_n!(cfg, Phi, me, NodeFlags::EMPTY, pi_off, pi_len, 0, TY_I64);
    let (pa_off, pa_len) = cfg.push_ext_operands(&[b_entry.0, zero.raw(), b_body.0, 9]);
    let phi_acc = emit_n!(cfg, Phi, me, NodeFlags::EMPTY, pa_off, pa_len, 0, TY_I64);
    let cond = emit_n!(
        cfg,
        ICmp,
        mi,
        NodeFlags::EMPTY,
        phi_i.raw(),
        n_param.raw(),
        CmpPred::LtS as u32,
        TY_BOOL
    );
    emit_n!(cfg, Branch, mi, tf, cond.raw(), b_body.0, b_exit.0, TY_UNIT);

    cfg.switch_to_block(b_body);
    let next_i = emit_n!(
        cfg,
        IAdd,
        mi,
        NodeFlags::EMPTY,
        phi_i.raw(),
        one.raw(),
        0,
        TY_I64
    );
    let next_acc = emit_n!(
        cfg,
        IAdd,
        mi,
        NodeFlags::EMPTY,
        phi_acc.raw(),
        next_i.raw(),
        0,
        TY_I64
    );
    assert_eq!((next_i.raw(), next_acc.raw()), (8, 9));
    emit_n!(cfg, Jump, mi, tf, b_loop.0, 0, 0, TY_UNIT);

    cfg.switch_to_block(b_exit);
    emit_ret(&mut cfg, phi_acc);
    push_fn(&mut m, 2, "sum_to", 1, cfg.finish(2, 1));

    let mut cfg_main = CfgBuilder::new();
    let m_entry = cfg_main.new_block();
    cfg_main.switch_to_block(m_entry);
    let ten = emit_const(&mut cfg_main, 10, NodeFlags::EMPTY);
    let res = emit_n!(
        cfg_main,
        Call,
        mi,
        NodeFlags::EMPTY,
        2,
        ten.raw(),
        NodeId::NONE.raw(),
        TY_I64
    );
    emit_ret(&mut cfg_main, res);
    push_fn(&mut m, 1, "main", 0, cfg_main.finish(1, 1));
    m.entry_fn_id = Some(1);

    let compiled = compile_module_riscv64(&m).expect("RV64 multi-fn compilation");
    assert_eq!(compiled.entry_offset, 0);
    assert!(compiled.code.len().is_multiple_of(4));
    let info = validate_elf64_riscv64(&emit_elf64_riscv64(&m).expect("RV64 ELF64"))
        .expect("RV64 validation");
    assert_eq!(
        (info.e_machine, info.e_flags),
        (EM_RISCV, EF_RISCV_FLOAT_ABI_SOFT)
    );
    assert!(info.text_size >= compiled.code.len() as u64);
}
