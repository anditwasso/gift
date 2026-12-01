//! Linux x86-64 ELF64 executable emitter (`PT_LOAD` RX at `0x401000` + `PT_GNU_STACK` RW).
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use gift_ir::module::UpqModule;

use crate::backend_common::{align_up_u64, align_up_usize};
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
const ELF64_BSS_ARENA_SIZE: u64 = 0x1_0000;

trait LeBytes: Copy {
    fn push_le(self, out: &mut Vec<u8>);
}
impl LeBytes for u16 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl LeBytes for u32 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl LeBytes for u64 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

fn push_le<T: LeBytes>(out: &mut Vec<u8>, vals: &[T]) {
    for &v in vals {
        v.push_le(out);
    }
}

/// Emits a complete, directly runnable Linux x86-64 ELF64 executable from `image`.
#[must_use]
pub fn emit_elf64_from_image(image: &CompiledX86Image) -> Vec<u8> {
    let mut code = image.code.clone();
    let code_len = code.len() as u64;
    let has_bss = !image.bss_fixups.is_empty();
    let bss_vaddr = align_up_u64(ELF64_TEXT_VADDR + code_len.max(1), ELF64_PAGE_ALIGN);
    for &patch_offset in &image.bss_fixups {
        if let Some(slot) = code.get_mut(patch_offset..patch_offset + 4) {
            let next_rip = ELF64_TEXT_VADDR + (patch_offset as u64) + 4;
            let disp32 = (bss_vaddr as i64 - next_rip as i64) as i32;
            slot.copy_from_slice(&disp32.to_le_bytes());
        }
    }

    let phdrs: [(bool, u32, u32, [u64; 6]); 3] = [
        (
            true,
            PT_LOAD,
            PF_R | PF_X,
            [
                ELF64_TEXT_FILE_OFFSET,
                ELF64_TEXT_VADDR,
                ELF64_TEXT_VADDR,
                code_len,
                code_len,
                ELF64_PAGE_ALIGN,
            ],
        ),
        (
            has_bss,
            PT_LOAD,
            PF_R | PF_W,
            [
                0,
                bss_vaddr,
                bss_vaddr,
                0,
                ELF64_BSS_ARENA_SIZE,
                ELF64_PAGE_ALIGN,
            ],
        ),
        (true, PT_GNU_STACK, PF_R | PF_W, [0, 0, 0, 0, 0, 16]),
    ];
    let phnum = phdrs.iter().filter(|p| p.0).count() as u16;
    let entry_vaddr = ELF64_TEXT_VADDR + (image.entry_offset as u64);
    let mut out = Vec::with_capacity((ELF64_TEXT_FILE_OFFSET as usize) + code.len());

    // ELF64 Header (64B)
    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    push_le(&mut out, &[ET_EXEC, EM_X86_64]);
    push_le(&mut out, &[EV_CURRENT]);
    push_le(&mut out, &[entry_vaddr, u64::from(ELF64_EHDR_SIZE), 0]);
    push_le(&mut out, &[0u32]);
    push_le(
        &mut out,
        &[ELF64_EHDR_SIZE, ELF64_PHDR_SIZE, phnum, 0, 0, 0],
    );

    // Program Headers: PT_LOAD (RX) + optional PT_LOAD (RW BSS) + PT_GNU_STACK (RW)
    for (emit, p_type, p_flags, fields) in phdrs {
        if emit {
            push_le(&mut out, &[p_type, p_flags]);
            push_le(&mut out, &fields);
        }
    }

    out.resize(align_up_usize(out.len(), ELF64_PAGE_ALIGN as usize), 0);
    debug_assert_eq!(out.len(), ELF64_TEXT_FILE_OFFSET as usize);
    out.extend_from_slice(&code);
    out
}

/// Convenience wrapper compiling `module` under System V AMD64 ABI into a Linux ELF64 executable.
pub fn compile_upq_to_linux_elf64(module: &UpqModule) -> Result<Vec<u8>, String> {
    Ok(emit_elf64_from_image(&compile_upq_module_x86_64(
        module,
        X86Abi::SysV,
    )?))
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

    #[test]
    fn elf64_lowers_multi_block_arith_cmp_branch_and_call() {
        let mut module = UpqModule::new("multi_inst_test");
        module.intern_default_types();
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR);

        let mut helper = CfgBuilder::new();
        let hb0 = helper.new_block();
        helper.switch_to_block(hb0);
        let p0 = helper.emit(
            UpqNode::new(OpCode::Param, meta, NodeFlags::EMPTY, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p1 = helper.emit(
            UpqNode::new(OpCode::Param, meta, NodeFlags::EMPTY, 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum = helper.emit(
            UpqNode::new(OpCode::IAdd, meta, NodeFlags::EMPTY, p0.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let two = const_i64(&mut helper, NodeFlags::EMPTY, 2);
        let prod = helper.emit(
            UpqNode::new(
                OpCode::IMul,
                meta,
                NodeFlags::EMPTY,
                sum.raw(),
                two.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        helper.emit(
            UpqNode::new(OpCode::Return, meta, term, prod.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut main_cfg = CfgBuilder::new();
        let (mb0, mb_then, mb_else) = (
            main_cfg.new_block(),
            main_cfg.new_block(),
            main_cfg.new_block(),
        );
        main_cfg.switch_to_block(mb0);
        let c10 = const_i64(&mut main_cfg, NodeFlags::EMPTY, 10);
        let c11 = const_i64(&mut main_cfg, NodeFlags::EMPTY, 11);
        let (arg_off, arg_len) = main_cfg.push_ext_operands(&[c10.raw(), c11.raw()]);
        let ext_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let res = main_cfg.emit(
            UpqNode::new(
                OpCode::Call,
                ext_meta,
                NodeFlags::EMPTY,
                2,
                arg_off,
                arg_len,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c40 = const_i64(&mut main_cfg, NodeFlags::EMPTY, 40);
        let cmp = main_cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                meta,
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
                meta,
                term,
                cmp.raw(),
                mb_then.raw(),
                mb_else.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        for (blk, val) in [(mb_then, 1), (mb_else, 0)] {
            main_cfg.switch_to_block(blk);
            let c = const_i64(&mut main_cfg, NodeFlags::EMPTY, val);
            main_cfg.emit(
                UpqNode::new(OpCode::Return, meta, term, c.raw(), 0, 0),
                TY_UNIT,
                DebugSpan::DUMMY,
            );
        }

        module.fn_sigs.extend([
            fn_sig(2, "add_mul", vec![TY_I64, TY_I64]),
            fn_sig(1, "main", Vec::new()),
        ]);
        module
            .functions
            .extend([helper.finish(2, 1), main_cfg.finish(1, 1)]);
        module.entry_fn_id = Some(1);

        let elf = compile_upq_to_linux_elf64(&module).expect("multi-block ELF64 must compile");
        assert_eq!(&elf[0..4], &[0x7F, b'E', b'L', b'F']);
        assert!(elf.len() - (ELF64_TEXT_FILE_OFFSET as usize) >= 160);
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn run_elf64_binary(elf: &[u8], tag: &str) -> (i32, String) {
        use std::os::unix::fs::PermissionsExt;
        let path = std::path::PathBuf::from(format!(
            "/var/tmp/gift_test_{tag}_{}.elf64",
            std::process::id()
        ));
        std::fs::write(&path, elf).expect("write ELF64");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let output = std::process::Command::new(&path)
            .output()
            .expect("exec ELF64");
        let _ = std::fs::remove_file(&path);
        let code = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        (code, stdout)
    }

    #[test]
    fn elf64_executes_payment_ledger_struct_return_and_ct_mac_end_to_end() {
        let pure = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let ext = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        let pf = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);

        // 1. Payment ledger: transfer(ledger, 150) -> Ledger; main() prints & returns settled.to_bal (400)
        let mut m1 = UpqModule::new("ledger_e2e");
        m1.intern_default_types();
        let mut tr = CfgBuilder::new();
        let tb0 = tr.new_block();
        tr.switch_to_block(tb0);
        let p_led = tr.emit(
            UpqNode::new(OpCode::Param, pure, pf, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p_amt = tr.emit(
            UpqNode::new(OpCode::Param, pure, pf, 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f0 = tr.emit(
            UpqNode::new(OpCode::StructProj, pure, pf, p_led.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f1 = tr.emit(
            UpqNode::new(OpCode::StructProj, pure, pf, p_led.raw(), 1, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f2 = tr.emit(
            UpqNode::new(OpCode::StructProj, pure, pf, p_led.raw(), 2, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let nf0 = tr.emit(
            UpqNode::new(OpCode::ISub, pure, pf, f0.raw(), p_amt.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let nf1 = tr.emit(
            UpqNode::new(OpCode::IAdd, pure, pf, f1.raw(), p_amt.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (off, len) = tr.push_ext_operands(&[nf0.raw(), nf1.raw(), f2.raw()]);
        let next = tr.emit(
            UpqNode::new(OpCode::StructNew, ext, pf, off, len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        tr.emit(
            UpqNode::new(OpCode::Return, pure, term, next.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut main_cfg = CfgBuilder::new();
        let mb0 = main_cfg.new_block();
        main_cfg.switch_to_block(mb0);
        let c1000 = const_i64(&mut main_cfg, pf, 1000);
        let c250 = const_i64(&mut main_cfg, pf, 250);
        let c1250 = const_i64(&mut main_cfg, pf, 1250);
        let c150 = const_i64(&mut main_cfg, pf, 150);
        let (ioff, ilen) = main_cfg.push_ext_operands(&[c1000.raw(), c250.raw(), c1250.raw()]);
        let init = main_cfg.emit(
            UpqNode::new(OpCode::StructNew, ext, pf, ioff, ilen, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (aoff, alen) = main_cfg.push_ext_operands(&[init.raw(), c150.raw()]);
        let settled = main_cfg.emit(
            UpqNode::new(OpCode::Call, ext, NodeFlags::EMPTY, 2, aoff, alen),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let to_bal = main_cfg.emit(
            UpqNode::new(OpCode::StructProj, pure, pf, settled.raw(), 1, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (poff, plen) = main_cfg.push_ext_operands(&[to_bal.raw()]);
        main_cfg.emit(
            UpqNode::new(OpCode::Call, ext, NodeFlags::EMPTY, 99, poff, plen),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        main_cfg.emit(
            UpqNode::new(OpCode::Return, pure, term, to_bal.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        m1.fn_sigs.extend([
            fn_sig(2, "transfer", vec![TY_I64, TY_I64]),
            fn_sig(1, "main", Vec::new()),
            fn_sig(99, "print_i64", vec![TY_I64]),
        ]);
        m1.functions
            .extend([tr.finish(2, 1), main_cfg.finish(1, 1)]);
        m1.entry_fn_id = Some(1);

        let elf1 = compile_upq_to_linux_elf64(&m1).expect("ledger ELF64 compile");
        assert_eq!(
            le_u16(&elf1, 56),
            3,
            "aggregate binary must emit 3 phdrs incl. RW BSS"
        );
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let (rc, stdout) = run_elf64_binary(&elf1, "ledger_400");
            assert_eq!(stdout.trim(), "400");
            assert_eq!(rc, 400 & 0xFF);
        }

        // 2. CT MAC: pass two 4-word MacTags through ct_verify_mac -> ct_tag_diff, returning 1
        let mut m2 = UpqModule::new("ct_mac_e2e");
        m2.intern_default_types();
        let mut diff_cfg = CfgBuilder::new();
        let db0 = diff_cfg.new_block();
        diff_cfg.switch_to_block(db0);
        let e = diff_cfg.emit(
            UpqNode::new(OpCode::Param, pure, pf, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let a = diff_cfg.emit(
            UpqNode::new(OpCode::Param, pure, pf, 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let mut acc: Option<NodeId> = None;
        for i in 0..4u32 {
            let ew = diff_cfg.emit(
                UpqNode::new(OpCode::StructProj, pure, pf, e.raw(), i, 0),
                TY_I64,
                DebugSpan::DUMMY,
            );
            let aw = diff_cfg.emit(
                UpqNode::new(OpCode::StructProj, pure, pf, a.raw(), i, 0),
                TY_I64,
                DebugSpan::DUMMY,
            );
            let x = diff_cfg.emit(
                UpqNode::new(OpCode::BitXor, pure, pf, ew.raw(), aw.raw(), 0),
                TY_I64,
                DebugSpan::DUMMY,
            );
            acc = Some(match acc {
                None => x,
                Some(prev) => diff_cfg.emit(
                    UpqNode::new(OpCode::BitOr, pure, pf, prev.raw(), x.raw(), 0),
                    TY_I64,
                    DebugSpan::DUMMY,
                ),
            });
        }
        diff_cfg.emit(
            UpqNode::new(OpCode::Return, pure, term, acc.unwrap().raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut ver_cfg = CfgBuilder::new();
        let vb0 = ver_cfg.new_block();
        ver_cfg.switch_to_block(vb0);
        let ve = ver_cfg.emit(
            UpqNode::new(OpCode::Param, pure, pf, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let va = ver_cfg.emit(
            UpqNode::new(OpCode::Param, pure, pf, 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (voff, vlen) = ver_cfg.push_ext_operands(&[ve.raw(), va.raw()]);
        let d = ver_cfg.emit(
            UpqNode::new(OpCode::Call, ext, NodeFlags::EMPTY, 3, voff, vlen),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let z = const_i64(&mut ver_cfg, pf, 0);
        let c63 = const_i64(&mut ver_cfg, pf, 63);
        let c1 = const_i64(&mut ver_cfg, pf, 1);
        let neg_d = ver_cfg.emit(
            UpqNode::new(OpCode::ISub, pure, pf, z.raw(), d.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let or_d = ver_cfg.emit(
            UpqNode::new(OpCode::BitOr, pure, pf, d.raw(), neg_d.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let folded = ver_cfg.emit(
            UpqNode::new(OpCode::ShrS, pure, pf, or_d.raw(), c63.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let res = ver_cfg.emit(
            UpqNode::new(OpCode::IAdd, pure, pf, c1.raw(), folded.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        ver_cfg.emit(
            UpqNode::new(OpCode::Return, pure, term, res.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let mut mm = CfgBuilder::new();
        let mm0 = mm.new_block();
        mm.switch_to_block(mm0);
        let ws1: Vec<u32> = [101, 202, 303, 404]
            .map(|v| const_i64(&mut mm, pf, v).raw())
            .to_vec();
        let ws2: Vec<u32> = [101, 202, 303, 404]
            .map(|v| const_i64(&mut mm, pf, v).raw())
            .to_vec();
        let (o1, l1) = mm.push_ext_operands(&ws1);
        let t1 = mm.emit(
            UpqNode::new(OpCode::StructNew, ext, pf, o1, l1, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (o2, l2) = mm.push_ext_operands(&ws2);
        let t2 = mm.emit(
            UpqNode::new(OpCode::StructNew, ext, pf, o2, l2, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (co, cl) = mm.push_ext_operands(&[t1.raw(), t2.raw()]);
        let ok = mm.emit(
            UpqNode::new(OpCode::Call, ext, NodeFlags::EMPTY, 2, co, cl),
            TY_I64,
            DebugSpan::DUMMY,
        );
        mm.emit(
            UpqNode::new(OpCode::Return, pure, term, ok.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        m2.fn_sigs.extend([
            fn_sig(3, "ct_tag_diff", vec![TY_I64, TY_I64]),
            fn_sig(2, "ct_verify_mac", vec![TY_I64, TY_I64]),
            fn_sig(1, "main", Vec::new()),
        ]);
        m2.functions
            .extend([diff_cfg.finish(3, 1), ver_cfg.finish(2, 1), mm.finish(1, 1)]);
        m2.entry_fn_id = Some(1);

        let elf2 = compile_upq_to_linux_elf64(&m2).expect("ct_mac ELF64 compile");
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let (rc, _) = run_elf64_binary(&elf2, "ct_mac_1");
            assert_eq!(rc, 1);
        }
    }
}
