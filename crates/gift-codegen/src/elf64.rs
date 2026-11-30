//! Linux x86-64 ELF64 executable emitter (`PT_LOAD` RX at `0x401000` + `PT_GNU_STACK` RW).
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use gift_ir::module::UpqModule;

use crate::x86_64::{CompiledX86Image, X86Abi, compile_upq_module_x86_64};

pub const ELF64_EHDR_SIZE: u16 = 64;
pub const ELF64_PHDR_SIZE: u16 = 56;
pub const ELF64_TEXT_VADDR: u64 = 0x0040_1000;
pub const ELF64_TEXT_FILE_OFFSET: u64 = 0x1000;
pub const ELF64_PAGE_ALIGN: u64 = 0x1000;

const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const ET_EXEC: u16 = 2;
const EM_X86_64: u16 = 62;
const EV_CURRENT: u32 = 1;

fn push_u16(out: &mut Vec<u8>, vals: &[u16]) {
    for &v in vals { out.extend_from_slice(&v.to_le_bytes()); }
}

fn push_u32(out: &mut Vec<u8>, vals: &[u32]) {
    for &v in vals { out.extend_from_slice(&v.to_le_bytes()); }
}

fn push_u64(out: &mut Vec<u8>, vals: &[u64]) {
    for &v in vals { out.extend_from_slice(&v.to_le_bytes()); }
}

fn push_phdr(out: &mut Vec<u8>, p_type: u32, p_flags: u32, fields: [u64; 6]) {
    push_u32(out, &[p_type, p_flags]);
    push_u64(out, &fields);
}

/// Emits a complete, directly runnable Linux x86-64 ELF64 executable from `image`.
#[must_use]
pub fn emit_elf64_from_image(image: &CompiledX86Image) -> Vec<u8> {
    let code_len = image.code.len() as u64;
    let entry_vaddr = ELF64_TEXT_VADDR + (image.entry_offset as u64);
    let mut out = Vec::with_capacity((ELF64_TEXT_FILE_OFFSET as usize) + image.code.len());

    // ELF64 Header (64B)
    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    push_u16(&mut out, &[ET_EXEC, EM_X86_64]);
    push_u32(&mut out, &[EV_CURRENT]);
    push_u64(&mut out, &[entry_vaddr, u64::from(ELF64_EHDR_SIZE), 0]);
    push_u32(&mut out, &[0]);
    push_u16(&mut out, &[ELF64_EHDR_SIZE, ELF64_PHDR_SIZE, 2, 0, 0, 0]);

    // Program Headers: PT_LOAD (RX) + PT_GNU_STACK (RW)
    push_phdr(
        &mut out,
        PT_LOAD,
        PF_R | PF_X,
        [ELF64_TEXT_FILE_OFFSET, ELF64_TEXT_VADDR, ELF64_TEXT_VADDR, code_len, code_len, ELF64_PAGE_ALIGN],
    );
    push_phdr(&mut out, PT_GNU_STACK, PF_R | PF_W, [0, 0, 0, 0, 0, 16]);

    out.resize(ELF64_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&image.code);
    out
}

/// Convenience wrapper compiling `module` under System V AMD64 ABI into a Linux ELF64 executable.
pub fn compile_upq_to_linux_elf64(module: &UpqModule) -> Result<Vec<u8>, String> {
    Ok(emit_elf64_from_image(&compile_upq_module_x86_64(module, X86Abi::SysV)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{
        MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier, UpqNode,
        ZoneTag,
    };

    fn le_u16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes(b[o..o + 2].try_into().unwrap()) }
    fn le_u32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
    fn le_u64(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }

    fn const_i64(cfg: &mut CfgBuilder, flags: NodeFlags, val: i64) -> NodeId {
        cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind,
                MultGrade::Unrestricted, flags, val as u64, 0,
            ),
            TY_I64, DebugSpan::DUMMY,
        )
    }

    fn fn_sig(fn_def_id: u64, name: &str, param_types: Vec<TypeId>) -> IrFnSig {
        IrFnSig {
            fn_def_id, name: String::from(name), param_count: param_types.len() as u32,
            param_types, ret_type: TY_I64, zone: ZoneTag::ZoneA, forbid_cow_clone: true,
            declared_effects: Vec::new(), unwind_tier: UnwindTier::NoUnwind,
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
                NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Zero, OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                c42.raw(), 0, 0,
            ),
            TY_UNIT, DebugSpan::DUMMY,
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

    #[test]
    fn elf64_lowers_multi_block_arith_cmp_branch_and_call() {
        let mut module = UpqModule::new("multi_inst_test");
        module.intern_default_types();
        let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, OperandEnc::Inline3);
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR);

        let mut helper = CfgBuilder::new();
        let hb0 = helper.new_block();
        helper.switch_to_block(hb0);
        let p0 = helper.emit(UpqNode::new(OpCode::Param, meta, NodeFlags::EMPTY, 0, 0, 0), TY_I64, DebugSpan::DUMMY);
        let p1 = helper.emit(UpqNode::new(OpCode::Param, meta, NodeFlags::EMPTY, 1, 0, 0), TY_I64, DebugSpan::DUMMY);
        let sum = helper.emit(UpqNode::new(OpCode::IAdd, meta, NodeFlags::EMPTY, p0.raw(), p1.raw(), 0), TY_I64, DebugSpan::DUMMY);
        let two = const_i64(&mut helper, NodeFlags::EMPTY, 2);
        let prod = helper.emit(UpqNode::new(OpCode::IMul, meta, NodeFlags::EMPTY, sum.raw(), two.raw(), 0), TY_I64, DebugSpan::DUMMY);
        helper.emit(UpqNode::new(OpCode::Return, meta, term, prod.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);

        let mut main_cfg = CfgBuilder::new();
        let (mb0, mb_then, mb_else) = (main_cfg.new_block(), main_cfg.new_block(), main_cfg.new_block());
        main_cfg.switch_to_block(mb0);
        let c10 = const_i64(&mut main_cfg, NodeFlags::EMPTY, 10);
        let c11 = const_i64(&mut main_cfg, NodeFlags::EMPTY, 11);
        let (arg_off, arg_len) = main_cfg.push_ext_operands(&[c10.raw(), c11.raw()]);
        let ext_meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, OperandEnc::ExtSlice);
        let res = main_cfg.emit(UpqNode::new(OpCode::Call, ext_meta, NodeFlags::EMPTY, 2, arg_off, arg_len), TY_I64, DebugSpan::DUMMY);
        let c40 = const_i64(&mut main_cfg, NodeFlags::EMPTY, 40);
        let cmp = main_cfg.emit(UpqNode::new(OpCode::ICmp, meta, NodeFlags::EMPTY, res.raw(), c40.raw(), CmpPred::GtS.as_u32()), TY_BOOL, DebugSpan::DUMMY);
        main_cfg.emit(UpqNode::new(OpCode::Branch, meta, term, cmp.raw(), mb_then.raw(), mb_else.raw()), TY_UNIT, DebugSpan::DUMMY);

        for (blk, val) in [(mb_then, 1), (mb_else, 0)] {
            main_cfg.switch_to_block(blk);
            let c = const_i64(&mut main_cfg, NodeFlags::EMPTY, val);
            main_cfg.emit(UpqNode::new(OpCode::Return, meta, term, c.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        }

        module.fn_sigs.extend([fn_sig(2, "add_mul", vec![TY_I64, TY_I64]), fn_sig(1, "main", Vec::new())]);
        module.functions.extend([helper.finish(2, 1), main_cfg.finish(1, 1)]);
        module.entry_fn_id = Some(1);

        let elf = compile_upq_to_linux_elf64(&module).expect("multi-block ELF64 must compile");
        assert_eq!(&elf[0..4], &[0x7F, b'E', b'L', b'F']);
        assert!(elf.len() - (ELF64_TEXT_FILE_OFFSET as usize) >= 160);
    }
}
