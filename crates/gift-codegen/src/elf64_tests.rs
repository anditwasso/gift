// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `elf64`.

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier, UpqNode,
    ZoneTag,
};

fn le_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
fn le_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn le_u64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn const_i64(cfg: &mut CfgBuilder, flags: NodeFlags, val: i64) -> NodeId {
    cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            flags,
            val as u64,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn fn_sig(fn_def_id: u64, name: &str, param_types: Vec<TypeId>) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count: param_types.len() as u32,
        param_types,
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

#[test]
fn elf64_header_program_headers_and_entry_point_are_valid() {
    let mut module = UpqModule::new("elf_header_test");
    module.intern_default_types();
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let c42 = const_i64(&mut cfg, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), 42);
    cfg.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            c42.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    module.fn_sigs.push(fn_sig(1, "main", Vec::new()));
    module.functions.push(cfg.finish(1, 1));
    module.entry_fn_id = Some(1);

    let elf = compile_upq_to_linux_elf64(&module).expect("ELF64 compilation must succeed");
    assert!(elf.len() > ELF64_TEXT_FILE_OFFSET as usize);
    assert_eq!(&elf[0..4], &[0x7F, b'E', b'L', b'F']);
    assert_eq!((elf[4], elf[5]), (2, 1));
    assert_eq!(le_u16(&elf, 16), ET_EXEC);
    assert_eq!(le_u16(&elf, 18), EM_X86_64);
    assert_eq!(le_u64(&elf, 24), ELF64_TEXT_VADDR);
    assert_eq!(le_u64(&elf, 32), 64);
    assert_eq!(le_u16(&elf, 52), ELF64_EHDR_SIZE);
    assert_eq!(le_u16(&elf, 54), ELF64_PHDR_SIZE);
    assert_eq!(le_u16(&elf, 56), 2);

    let code_len = (elf.len() as u64) - ELF64_TEXT_FILE_OFFSET;
    assert_eq!(le_u32(&elf, 64), PT_LOAD);
    assert_eq!(le_u32(&elf, 68), PF_R | PF_X);
    assert_eq!(le_u64(&elf, 72), ELF64_TEXT_FILE_OFFSET);
    assert_eq!(le_u64(&elf, 80), ELF64_TEXT_VADDR);
    assert_eq!(le_u64(&elf, 96), code_len);
    assert_eq!(le_u64(&elf, 104), code_len);
    assert_eq!(le_u32(&elf, 120), PT_GNU_STACK);
    assert_eq!(le_u32(&elf, 124), PF_R | PF_W);

    let code_off = ELF64_TEXT_FILE_OFFSET as usize;
    assert_eq!(&elf[code_off..code_off + 4], &[0xF3, 0x0F, 0x1E, 0xFA]);
}
