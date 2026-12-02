// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pe64` (part 1).

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

pub(super) fn le_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
pub(super) fn le_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
pub(super) fn le_i32(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
pub(super) fn le_u64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

pub(super) fn pure_meta() -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    )
}

pub(super) fn ext_meta() -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::ExtSlice,
    )
}

pub(super) fn term_meta() -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    )
}

pub(super) fn pure_flags() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
}
pub(super) fn term_flags() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
}

pub(super) fn emit_const(cfg: &mut CfgBuilder, val: i64) -> NodeId {
    cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            pure_flags(),
            val.cast_unsigned(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_param(cfg: &mut CfgBuilder, idx: u32) -> NodeId {
    cfg.emit(
        UpqNode::new(OpCode::Param, pure_meta(), pure_flags(), idx, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_bin(cfg: &mut CfgBuilder, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
    cfg.emit(
        UpqNode::new(op, pure_meta(), pure_flags(), a.raw(), b.raw(), 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) {
    cfg.emit(
        UpqNode::new(OpCode::Return, term_meta(), term_flags(), val.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
}

pub(super) fn emit_struct_new(cfg: &mut CfgBuilder, fields: &[NodeId]) -> NodeId {
    let raw: Vec<u32> = fields.iter().map(|id| id.raw()).collect();
    let (off, len) = cfg.push_ext_operands(&raw);
    cfg.emit(
        UpqNode::new(OpCode::StructNew, ext_meta(), pure_flags(), off, len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_struct_proj(cfg: &mut CfgBuilder, base: NodeId, field_idx: u32) -> NodeId {
    cfg.emit(
        UpqNode::new(
            OpCode::StructProj,
            pure_meta(),
            pure_flags(),
            base.raw(),
            field_idx,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_call_2(cfg: &mut CfgBuilder, fn_id: u32, a: NodeId, b: NodeId) -> NodeId {
    cfg.emit(
        UpqNode::new(
            OpCode::Call,
            pure_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
            fn_id,
            a.raw(),
            b.raw(),
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn make_sig(id: u64, name: &str, params: usize) -> IrFnSig {
    IrFnSig {
        fn_def_id: id,
        name: String::from(name),
        param_count: params as u32,
        param_types: vec![TY_I64; params],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

#[test]
fn pe64_emits_valid_headers_sections_and_kernel32_imports() {
    let image = CompiledX86Image {
        code: vec![0x48, 0x83, 0xEC, 0x28, 0x31, 0xC9, 0xFF, 0x15, 0, 0, 0, 0],
        entry_offset: 0,
        iat_fixups: vec![(8, IAT_SLOT_EXIT_PROCESS)],
        bss_fixups: Vec::new(),
    };
    let pe = emit_pe64_from_image(&image);
    assert_eq!(&pe[0..2], b"MZ");
    assert_eq!(le_u32(&pe, 0x3C), 0x80);
    assert_eq!(&pe[0x80..0x84], b"PE\0\0");
    assert_eq!(le_u16(&pe, 0x84), IMAGE_FILE_MACHINE_AMD64);
    assert_eq!(le_u16(&pe, 0x86), 2);
    assert_eq!(le_u16(&pe, 0x94), PE32PLUS_OPTIONAL_HEADER_SIZE);
    assert_eq!(le_u16(&pe, 0x96), IMAGE_FILE_CHARACTERISTICS_EXE);

    assert_eq!(le_u16(&pe, 0x98), PE32PLUS_MAGIC);
    assert_eq!(le_u32(&pe, 0x98 + 16), PE64_TEXT_RVA);
    assert_eq!(le_u64(&pe, 0x98 + 24), PE64_IMAGE_BASE);
    assert_eq!(le_u32(&pe, 0x98 + 32), PE64_SECTION_ALIGNMENT);
    assert_eq!(le_u32(&pe, 0x98 + 36), PE64_FILE_ALIGNMENT);
    assert_eq!(le_u16(&pe, 0x98 + 68), IMAGE_SUBSYSTEM_WINDOWS_CUI);
    assert_eq!(le_u16(&pe, 0x98 + 70), PE64_DLL_CHARACTERISTICS);

    let idata_rva = 0x2000u32;
    assert_eq!(le_u32(&pe, 0x110), idata_rva);
    assert_eq!(le_u32(&pe, 0x114), IDATA_IMPORT_DESC_SIZE);
    assert_eq!(le_u32(&pe, 0x168), idata_rva + IDATA_IAT_OFFSET);
    assert_eq!(le_u32(&pe, 0x16C), IDATA_IAT_SIZE);

    assert_eq!(&pe[0x188..0x190], b".text\0\0\0");
    assert_eq!(le_u32(&pe, 0x188 + 12), PE64_TEXT_RVA);
    assert_eq!(le_u32(&pe, 0x188 + 36), SCN_TEXT_RX);
    assert_eq!(&pe[0x1B0..0x1B8], b".idata\0\0");
    assert_eq!(le_u32(&pe, 0x1B0 + 12), idata_rva);
    assert_eq!(le_u32(&pe, 0x1B0 + 36), SCN_IDATA_RW);
    assert_eq!(le_i32(&pe, 0x208), 0x103C);

    let info = validate_pe64(&pe).expect("structural PE32+ validation should pass");
    assert_eq!(info.imports.len(), 1);
    assert_eq!(info.imports[0].dll_name, "kernel32.dll");
    assert_eq!(
        info.imports[0].symbols,
        vec!["ExitProcess", "GetStdHandle", "WriteFile"]
    );
}

#[test]
fn pe64_patches_all_three_iat_slots_and_nonzero_entry_offset() {
    let image = CompiledX86Image {
        code: vec![
            0xFF, 0x15, 0, 0, 0, 0, 0xFF, 0x15, 0, 0, 0, 0, 0xFF, 0x15, 0, 0, 0, 0,
        ],
        entry_offset: 6,
        iat_fixups: vec![
            (2, IAT_SLOT_GET_STD_HANDLE),
            (8, IAT_SLOT_WRITE_FILE),
            (14, IAT_SLOT_EXIT_PROCESS),
        ],
        bss_fixups: Vec::new(),
    };
    let pe = emit_pe64_from_image(&image);
    assert_eq!(le_u32(&pe, 0x98 + 16), 0x1006);
    assert_eq!(le_i32(&pe, 0x202), 0x2050 - 0x1006);
    assert_eq!(le_i32(&pe, 0x208), 0x2058 - 0x100C);
    assert_eq!(le_i32(&pe, 0x20E), 0x2048 - 0x1012);
    let info = validate_pe64(&pe).expect("non-zero entry offset PE32+ should validate");
    assert_eq!(info.address_of_entry_point, 0x1006);
}
