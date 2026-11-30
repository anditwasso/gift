//! Linux x86-64 ELF64 executable emitter (`PT_LOAD` RX at `0x401000` + `PT_GNU_STACK` RW).
//!
//! Emits standalone 0-`rustc` Linux ELF64 binaries directly from [`CompiledX86Image`]
//! or [`gift_ir::module::UpqModule`], ready for `chmod +x` and direct native execution.
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use gift_ir::module::UpqModule;

use crate::x86_64::{CompiledX86Image, X86Abi, compile_upq_module_x86_64};

/// ELF64 file header size (`64` bytes).
pub const ELF64_EHDR_SIZE: u16 = 64;
/// ELF64 program header entry size (`56` bytes).
pub const ELF64_PHDR_SIZE: u16 = 56;
/// Virtual load address of the executable `.text` segment (`0x0040_1000`).
pub const ELF64_TEXT_VADDR: u64 = 0x0040_1000;
/// File offset of the executable `.text` segment (page-aligned at `0x1000`).
pub const ELF64_TEXT_FILE_OFFSET: u64 = 0x1000;
/// Standard x86-64 page alignment (`4096` bytes).
pub const ELF64_PAGE_ALIGN: u64 = 0x1000;

const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const ET_EXEC: u16 = 2;
const EM_X86_64: u16 = 62;
const EV_CURRENT: u32 = 1;

/// Emits a complete, directly runnable Linux x86-64 ELF64 executable from `image`.
///
/// Layout:
/// - `0x0000..0x0040`: 64-byte ELF64 header (`ET_EXEC`, `EM_X86_64`, `e_phnum = 2`)
/// - `0x0040..0x00B0`: 2 × 56-byte program headers (`PT_LOAD` RX at `0x401000` + `PT_GNU_STACK` RW)
/// - `0x00B0..0x1000`: zero padding to page boundary
/// - `0x1000..`: `image.code` mapped RX at `0x401000`, `e_entry = 0x401000 + image.entry_offset`
#[must_use]
pub fn emit_elf64_from_image(image: &CompiledX86Image) -> Vec<u8> {
    let code_len = image.code.len() as u64;
    let entry_vaddr = ELF64_TEXT_VADDR + (image.entry_offset as u64);
    let total_size = (ELF64_TEXT_FILE_OFFSET as usize) + image.code.len();
    let mut out = Vec::with_capacity(total_size);

    // --- ELF64 Header (64 bytes) ---
    // e_ident: 0x7F "ELF", ELFCLASS64(2), ELFDATA2LSB(1), EV_CURRENT(1), SysV(0)
    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    out.extend_from_slice(&[0u8; 8]); // EI_PAD
    out.extend_from_slice(&ET_EXEC.to_le_bytes()); // e_type
    out.extend_from_slice(&EM_X86_64.to_le_bytes()); // e_machine
    out.extend_from_slice(&EV_CURRENT.to_le_bytes()); // e_version
    out.extend_from_slice(&entry_vaddr.to_le_bytes()); // e_entry
    out.extend_from_slice(&u64::from(ELF64_EHDR_SIZE).to_le_bytes()); // e_phoff
    out.extend_from_slice(&0u64.to_le_bytes()); // e_shoff
    out.extend_from_slice(&0u32.to_le_bytes()); // e_flags
    out.extend_from_slice(&ELF64_EHDR_SIZE.to_le_bytes()); // e_ehsize
    out.extend_from_slice(&ELF64_PHDR_SIZE.to_le_bytes()); // e_phentsize
    out.extend_from_slice(&2u16.to_le_bytes()); // e_phnum (PT_LOAD + PT_GNU_STACK)
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shentsize
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shnum
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shstrndx

    // --- Program Header 0: PT_LOAD (RX at 0x401000) ---
    out.extend_from_slice(&PT_LOAD.to_le_bytes()); // p_type
    out.extend_from_slice(&(PF_R | PF_X).to_le_bytes()); // p_flags
    out.extend_from_slice(&ELF64_TEXT_FILE_OFFSET.to_le_bytes()); // p_offset
    out.extend_from_slice(&ELF64_TEXT_VADDR.to_le_bytes()); // p_vaddr
    out.extend_from_slice(&ELF64_TEXT_VADDR.to_le_bytes()); // p_paddr
    out.extend_from_slice(&code_len.to_le_bytes()); // p_filesz
    out.extend_from_slice(&code_len.to_le_bytes()); // p_memsz
    out.extend_from_slice(&ELF64_PAGE_ALIGN.to_le_bytes()); // p_align

    // --- Program Header 1: PT_GNU_STACK (RW, non-executable stack) ---
    out.extend_from_slice(&PT_GNU_STACK.to_le_bytes()); // p_type
    out.extend_from_slice(&(PF_R | PF_W).to_le_bytes()); // p_flags
    out.extend_from_slice(&0u64.to_le_bytes()); // p_offset
    out.extend_from_slice(&0u64.to_le_bytes()); // p_vaddr
    out.extend_from_slice(&0u64.to_le_bytes()); // p_paddr
    out.extend_from_slice(&0u64.to_le_bytes()); // p_filesz
    out.extend_from_slice(&0u64.to_le_bytes()); // p_memsz
    out.extend_from_slice(&16u64.to_le_bytes()); // p_align

    // Zero-pad up to page-aligned code offset 0x1000.
    out.resize(ELF64_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&image.code);

    out
}

/// Convenience wrapper compiling `module` under System V AMD64 ABI into a Linux ELF64 executable.
pub fn compile_upq_to_linux_elf64(module: &UpqModule) -> Result<Vec<u8>, String> {
    let image = compile_upq_module_x86_64(module, X86Abi::SysV)?;
    Ok(emit_elf64_from_image(&image))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag};

    fn read_u16_le(buf: &[u8], off: usize) -> u16 {
        u16::from_le_bytes([buf[off], buf[off + 1]])
    }

    fn read_u32_le(buf: &[u8], off: usize) -> u32 {
        u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    fn read_u64_le(buf: &[u8], off: usize) -> u64 {
        u64::from_le_bytes([
            buf[off],
            buf[off + 1],
            buf[off + 2],
            buf[off + 3],
            buf[off + 4],
            buf[off + 5],
            buf[off + 6],
            buf[off + 7],
        ])
    }

    #[test]
    fn elf64_header_program_headers_and_entry_point_are_valid() {
        let mut module = UpqModule::new("elf_header_test");
        module.intern_default_types();

        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let c42 = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                42,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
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

        let arena = cfg.finish(1, 1);
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module.entry_fn_id = Some(1);

        let elf = compile_upq_to_linux_elf64(&module).expect("ELF64 compilation must succeed");
        assert!(elf.len() > ELF64_TEXT_FILE_OFFSET as usize);

        // Verify ELF64 magic, class, endianness, type, machine, entry, and program headers.
        assert_eq!(&elf[0..4], &[0x7F, b'E', b'L', b'F']);
        assert_eq!(elf[4], 2); // ELFCLASS64
        assert_eq!(elf[5], 1); // ELFDATA2LSB
        assert_eq!(read_u16_le(&elf, 16), ET_EXEC);
        assert_eq!(read_u16_le(&elf, 18), EM_X86_64);
        assert_eq!(read_u64_le(&elf, 24), ELF64_TEXT_VADDR); // e_entry == 0x401000
        assert_eq!(read_u64_le(&elf, 32), 64); // e_phoff
        assert_eq!(read_u16_le(&elf, 52), ELF64_EHDR_SIZE);
        assert_eq!(read_u16_le(&elf, 54), ELF64_PHDR_SIZE);
        assert_eq!(read_u16_le(&elf, 56), 2); // e_phnum

        // PT_LOAD at offset 64
        assert_eq!(read_u32_le(&elf, 64), PT_LOAD);
        assert_eq!(read_u32_le(&elf, 68), PF_R | PF_X);
        assert_eq!(read_u64_le(&elf, 72), ELF64_TEXT_FILE_OFFSET);
        assert_eq!(read_u64_le(&elf, 80), ELF64_TEXT_VADDR);
        let code_len = (elf.len() as u64) - ELF64_TEXT_FILE_OFFSET;
        assert_eq!(read_u64_le(&elf, 96), code_len);
        assert_eq!(read_u64_le(&elf, 104), code_len);

        // PT_GNU_STACK at offset 120
        assert_eq!(read_u32_le(&elf, 120), PT_GNU_STACK);
        assert_eq!(read_u32_le(&elf, 124), PF_R | PF_W);

        // Code at 0x1000 begins with CET endbr64
        let code_off = ELF64_TEXT_FILE_OFFSET as usize;
        assert_eq!(&elf[code_off..code_off + 4], &[0xF3, 0x0F, 0x1E, 0xFA]);
    }

    #[test]
    fn elf64_lowers_multi_block_arith_cmp_branch_and_call() {
        let mut module = UpqModule::new("multi_inst_test");
        module.intern_default_types();

        // Helper fn `add_mul(a, b) -> (a + b) * 2` (fn_def_id = 2)
        let mut helper = CfgBuilder::new();
        let hb0 = helper.new_block();
        helper.switch_to_block(hb0);
        let inline_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let p0 = helper.emit(
            UpqNode::new(OpCode::Param, inline_meta, NodeFlags::EMPTY, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p1 = helper.emit(
            UpqNode::new(OpCode::Param, inline_meta, NodeFlags::EMPTY, 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum = helper.emit(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta,
                NodeFlags::EMPTY,
                p0.raw(),
                p1.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let two = helper.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                2,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let prod = helper.emit(
            UpqNode::new(
                OpCode::IMul,
                inline_meta,
                NodeFlags::EMPTY,
                sum.raw(),
                two.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        helper.emit(
            UpqNode::new(
                OpCode::Return,
                inline_meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
                prod.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let helper_arena = helper.finish(2, 1);

        // Main fn: calls `add_mul(10, 11)`, compares `> 40`, branches to return 1 or 0
        let mut main_cfg = CfgBuilder::new();
        let mb0 = main_cfg.new_block();
        let mb_then = main_cfg.new_block();
        let mb_else = main_cfg.new_block();
        main_cfg.switch_to_block(mb0);
        let c10 = main_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                10,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c11 = main_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                11,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (arg_off, arg_len) = main_cfg.push_ext_operands(&[c10.raw(), c11.raw()]);
        let ext_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let res = main_cfg.emit(
            UpqNode::new(OpCode::Call, ext_meta, NodeFlags::EMPTY, 2, arg_off, arg_len),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c40 = main_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                40,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cmp = main_cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                inline_meta,
                NodeFlags::EMPTY,
                res.raw(),
                c40.raw(),
                CmpPred::GtS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        main_cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                inline_meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
                cmp.raw(),
                mb_then.raw(),
                mb_else.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        main_cfg.switch_to_block(mb_then);
        let one = main_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        main_cfg.emit(
            UpqNode::new(
                OpCode::Return,
                inline_meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
                one.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        main_cfg.switch_to_block(mb_else);
        let zero = main_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        main_cfg.emit(
            UpqNode::new(
                OpCode::Return,
                inline_meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
                zero.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let main_arena = main_cfg.finish(1, 1);

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("add_mul"),
            param_count: 2,
            param_types: vec![TY_I64, TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(helper_arena);
        module.functions.push(main_arena);
        module.entry_fn_id = Some(1);

        let elf = compile_upq_to_linux_elf64(&module).expect("multi-block ELF64 must compile");
        assert_eq!(&elf[0..4], &[0x7F, b'E', b'L', b'F']);
        let code_len = elf.len() - (ELF64_TEXT_FILE_OFFSET as usize);
        // Should contain _start + __gift_trap + __gift_print_i64 + add_mul + main.
        assert!(code_len >= 160);
    }
}
