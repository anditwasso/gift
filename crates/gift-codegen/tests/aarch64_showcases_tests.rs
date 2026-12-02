// SPDX-License-Identifier: MPL-2.0
//! Integration showcase tests for `gift_codegen::aarch64`.

use gift_codegen::aarch64::{
    A64TargetOs, ELF64_A64_TEXT_FILE_OFFSET, ELF64_A64_TEXT_VADDR, EM_AARCH64,
    compile_module_aarch64, emit_elf64_aarch64_from_image,
};
use gift_ir::module::CmpPred;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier, UpqNode,
    ZoneTag,
};

const ET_EXEC: u16 = 2;

fn read_u16_le(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}
fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().expect("4-byte slice"))
}
fn read_u64_le(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(buf[off..off + 8].try_into().expect("8-byte slice"))
}
fn code_words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}
fn mk_meta(grade: MultGrade) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        grade,
        OperandEnc::Inline3,
    )
}
fn meta_in() -> NodeMeta {
    mk_meta(MultGrade::Unrestricted)
}
fn meta_ext() -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::ExtSlice,
    )
}
fn pure_f() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
}
fn term_f() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
}

fn mk_sig(fn_def_id: u64, name: &str, param_types: Vec<TypeId>, ret_type: TypeId) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count: param_types.len() as u32,
        param_types,
        ret_type,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

fn emit_const(cfg: &mut CfgBuilder, val: u64, flags: NodeFlags) -> NodeId {
    let node = UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        flags,
        val,
        0,
    );
    cfg.emit(node, TY_I64, DebugSpan::DUMMY)
}

fn emit_op(
    cfg: &mut CfgBuilder,
    op: OpCode,
    meta: NodeMeta,
    flags: NodeFlags,
    a: u32,
    b: u32,
    c: u32,
    ty: TypeId,
) -> NodeId {
    cfg.emit(UpqNode::new(op, meta, flags, a, b, c), ty, DebugSpan::DUMMY)
}

fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32, ty: TypeId) -> NodeId {
    emit_op(cfg, op, meta_in(), pure_f(), a, b, c, ty)
}

fn emit_struct_new(cfg: &mut CfgBuilder, fields: &[u32]) -> NodeId {
    let (off, len) = cfg.push_ext_operands(fields);
    emit_op(
        cfg,
        OpCode::StructNew,
        meta_ext(),
        pure_f(),
        off,
        len,
        0,
        TY_I64,
    )
}

fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) {
    emit_op(
        cfg,
        OpCode::Return,
        meta_in(),
        term_f(),
        val.raw(),
        0,
        0,
        TY_UNIT,
    );
}

fn push_fn(
    m: &mut UpqModule,
    id: u64,
    name: &str,
    params: Vec<TypeId>,
    ret: TypeId,
    cfg: CfgBuilder,
) {
    m.fn_sigs.push(mk_sig(id, name, params, ret));
    m.functions.push(cfg.finish(id, 1));
}
fn decode_adrp_page_delta(word: u32) -> i64 {
    let immlo = ((word >> 29) & 0x3) as i64;
    let immhi = ((word >> 5) & 0x7_FFFF) as i64;
    (((immhi << 2) | immlo) << 43) >> 43
}

#[test]
fn a64_four_showcases_elf64_headers_relocations_and_ct_select() {
    // Showcase 01: Payment Ledger (StructNew + StructProj + Assert + Call).
    let s01 = {
        let mut m = UpqModule::new("01_payment_ledger");
        m.intern_default_types();
        let mut tcfg = CfgBuilder::new();
        let tb = tcfg.new_block();
        tcfg.switch_to_block(tb);
        let (led, amt) = (
            emit_pure(&mut tcfg, OpCode::Param, 0, 0, 0, TY_I64),
            emit_pure(&mut tcfg, OpCode::Param, 1, 0, 0, TY_I64),
        );
        let from_bal = emit_pure(&mut tcfg, OpCode::StructProj, led.raw(), 0, 0, TY_I64);
        let to_bal = emit_pure(&mut tcfg, OpCode::StructProj, led.raw(), 1, 0, TY_I64);
        let tot = emit_pure(&mut tcfg, OpCode::StructProj, led.raw(), 2, 0, TY_I64);
        let ok = emit_pure(
            &mut tcfg,
            OpCode::ICmp,
            from_bal.raw(),
            amt.raw(),
            CmpPred::GeS as u32,
            TY_BOOL,
        );
        emit_op(
            &mut tcfg,
            OpCode::Assert,
            meta_in(),
            NodeFlags::EMPTY,
            ok.raw(),
            0,
            0,
            TY_UNIT,
        );
        let nf = emit_pure(
            &mut tcfg,
            OpCode::ISub,
            from_bal.raw(),
            amt.raw(),
            0,
            TY_I64,
        );
        let nt = emit_pure(&mut tcfg, OpCode::IAdd, to_bal.raw(), amt.raw(), 0, TY_I64);
        let next = emit_struct_new(&mut tcfg, &[nf.raw(), nt.raw(), tot.raw()]);
        emit_ret(&mut tcfg, next);
        push_fn(&mut m, 2, "transfer", vec![TY_I64, TY_I64], TY_I64, tcfg);

        let mut mcfg = CfgBuilder::new();
        let mb = mcfg.new_block();
        mcfg.switch_to_block(mb);
        let (c1000, c250, c1250) = (
            emit_const(&mut mcfg, 1000, pure_f()),
            emit_const(&mut mcfg, 250, pure_f()),
            emit_const(&mut mcfg, 1250, pure_f()),
        );
        let init = emit_struct_new(&mut mcfg, &[c1000.raw(), c250.raw(), c1250.raw()]);
        let c150 = emit_const(&mut mcfg, 150, pure_f());
        let settled = emit_op(
            &mut mcfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            2,
            init.raw(),
            c150.raw(),
            TY_I64,
        );
        let out = emit_pure(&mut mcfg, OpCode::StructProj, settled.raw(), 1, 0, TY_I64);
        emit_ret(&mut mcfg, out);
        push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
        m.entry_fn_id = Some(1);
        m
    };

    // Showcase 02: Fib Compute (recursion + Branch + print_i64).
    let s02 = {
        let mut m = UpqModule::new("02_fib_compute");
        m.intern_default_types();
        m.fn_sigs
            .push(mk_sig(100, "print_i64", vec![TY_I64], TY_UNIT));
        let mut fcfg = CfgBuilder::new();
        let (b0, b_base, b_rec) = (fcfg.new_block(), fcfg.new_block(), fcfg.new_block());
        for d in [b_base, b_rec] {
            fcfg.add_edge(b0, d);
        }
        fcfg.switch_to_block(b0);
        let n = emit_pure(&mut fcfg, OpCode::Param, 0, 0, 0, TY_I64);
        let c1 = emit_const(&mut fcfg, 1, pure_f());
        let cmp = emit_pure(
            &mut fcfg,
            OpCode::ICmp,
            n.raw(),
            c1.raw(),
            CmpPred::LeS as u32,
            TY_BOOL,
        );
        emit_op(
            &mut fcfg,
            OpCode::Branch,
            meta_in(),
            term_f(),
            cmp.raw(),
            b_base.raw(),
            b_rec.raw(),
            TY_UNIT,
        );
        fcfg.switch_to_block(b_base);
        emit_ret(&mut fcfg, n);
        fcfg.switch_to_block(b_rec);
        let c2 = emit_const(&mut fcfg, 2, pure_f());
        let n1 = emit_pure(&mut fcfg, OpCode::ISub, n.raw(), c1.raw(), 0, TY_I64);
        let n2 = emit_pure(&mut fcfg, OpCode::ISub, n.raw(), c2.raw(), 0, TY_I64);
        let r1 = emit_op(
            &mut fcfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            2,
            n1.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        );
        let r2 = emit_op(
            &mut fcfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            2,
            n2.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        );
        let sum = emit_pure(&mut fcfg, OpCode::IAdd, r1.raw(), r2.raw(), 0, TY_I64);
        emit_ret(&mut fcfg, sum);
        push_fn(&mut m, 2, "fib", vec![TY_I64], TY_I64, fcfg);

        let mut mcfg = CfgBuilder::new();
        let mb = mcfg.new_block();
        mcfg.switch_to_block(mb);
        let c8 = emit_const(&mut mcfg, 8, pure_f());
        let half = emit_op(
            &mut mcfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            2,
            c8.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        );
        let ans = emit_pure(&mut mcfg, OpCode::IAdd, half.raw(), half.raw(), 0, TY_I64);
        emit_op(
            &mut mcfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            100,
            ans.raw(),
            NodeId::NONE.raw(),
            TY_UNIT,
        );
        emit_ret(&mut mcfg, ans);
        push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
        m.entry_fn_id = Some(1);
        m
    };

    // Showcase 03: Outcome4 Async (branchless arithmetic + ShrS + Assert).
    let s03 = {
        let mut m = UpqModule::new("03_outcome4_async");
        m.intern_default_types();
        let mut dcfg = CfgBuilder::new();
        let db = dcfg.new_block();
        dcfg.switch_to_block(db);
        let (len, epoch) = (
            emit_pure(&mut dcfg, OpCode::Param, 0, 0, 0, TY_I64),
            emit_pure(&mut dcfg, OpCode::Param, 1, 0, 0, TY_I64),
        );
        let (c0, c63) = (
            emit_const(&mut dcfg, 0, pure_f()),
            emit_const(&mut dcfg, 63, pure_f()),
        );
        let pos = emit_pure(
            &mut dcfg,
            OpCode::ICmp,
            epoch.raw(),
            c0.raw(),
            CmpPred::GtS as u32,
            TY_BOOL,
        );
        emit_op(
            &mut dcfg,
            OpCode::Assert,
            meta_in(),
            NodeFlags::EMPTY,
            pos.raw(),
            0,
            0,
            TY_UNIT,
        );
        let neg_len = emit_pure(&mut dcfg, OpCode::ISub, c0.raw(), len.raw(), 0, TY_I64);
        let sign = emit_pure(&mut dcfg, OpCode::ShrS, neg_len.raw(), c63.raw(), 0, TY_I64);
        let is_ok = emit_pure(&mut dcfg, OpCode::ISub, c0.raw(), sign.raw(), 0, TY_I64);
        let code = emit_pure(&mut dcfg, OpCode::IMul, is_ok.raw(), len.raw(), 0, TY_I64);
        emit_ret(&mut dcfg, code);
        push_fn(
            &mut m,
            2,
            "dispatch_frame",
            vec![TY_I64, TY_I64],
            TY_I64,
            dcfg,
        );

        let mut mcfg = CfgBuilder::new();
        let mb = mcfg.new_block();
        mcfg.switch_to_block(mb);
        let (c64, c1) = (
            emit_const(&mut mcfg, 64, pure_f()),
            emit_const(&mut mcfg, 1, pure_f()),
        );
        let res = emit_op(
            &mut mcfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            2,
            c64.raw(),
            c1.raw(),
            TY_I64,
        );
        emit_ret(&mut mcfg, res);
        push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
        m.entry_fn_id = Some(1);
        m
    };

    // Showcase 04: CT MAC (StructNew + StructProj + BitXor + BitOr + CtSelect).
    let s04 = {
        let mut m = UpqModule::new("04_ct_mac");
        m.intern_default_types();
        let mut vcfg = CfgBuilder::new();
        let vb = vcfg.new_block();
        vcfg.switch_to_block(vb);
        let (exp, act) = (
            emit_pure(&mut vcfg, OpCode::Param, 0, 0, 0, TY_I64),
            emit_pure(&mut vcfg, OpCode::Param, 1, 0, 0, TY_I64),
        );
        let e0 = emit_pure(&mut vcfg, OpCode::StructProj, exp.raw(), 0, 0, TY_I64);
        let a0 = emit_pure(&mut vcfg, OpCode::StructProj, act.raw(), 0, 0, TY_I64);
        let e1 = emit_pure(&mut vcfg, OpCode::StructProj, exp.raw(), 1, 0, TY_I64);
        let a1 = emit_pure(&mut vcfg, OpCode::StructProj, act.raw(), 1, 0, TY_I64);
        let d0 = emit_pure(&mut vcfg, OpCode::BitXor, e0.raw(), a0.raw(), 0, TY_I64);
        let d1 = emit_pure(&mut vcfg, OpCode::BitXor, e1.raw(), a1.raw(), 0, TY_I64);
        let diff = emit_pure(&mut vcfg, OpCode::BitOr, d0.raw(), d1.raw(), 0, TY_I64);
        let (c0, c1) = (
            emit_const(&mut vcfg, 0, pure_f()),
            emit_const(&mut vcfg, 1, pure_f()),
        );
        let sel = emit_pure(
            &mut vcfg,
            OpCode::CtSelect,
            diff.raw(),
            c0.raw(),
            c1.raw(),
            TY_I64,
        );
        emit_ret(&mut vcfg, sel);
        push_fn(
            &mut m,
            2,
            "ct_verify_mac",
            vec![TY_I64, TY_I64],
            TY_I64,
            vcfg,
        );

        let mut mcfg = CfgBuilder::new();
        let mb = mcfg.new_block();
        mcfg.switch_to_block(mb);
        let (w0, w1) = (
            emit_const(&mut mcfg, 101, pure_f()),
            emit_const(&mut mcfg, 202, pure_f()),
        );
        let t_exp = emit_struct_new(&mut mcfg, &[w0.raw(), w1.raw()]);
        let t_act = emit_struct_new(&mut mcfg, &[w0.raw(), w1.raw()]);
        let ok = emit_op(
            &mut mcfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            2,
            t_exp.raw(),
            t_act.raw(),
            TY_I64,
        );
        emit_ret(&mut mcfg, ok);
        push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
        m.entry_fn_id = Some(1);
        m
    };

    for (name, module, expect_bss, expect_csel) in [
        ("01_payment_ledger", s01, true, false),
        ("02_fib_compute", s02, false, false),
        ("03_outcome4_async", s03, false, false),
        ("04_ct_mac", s04, true, true),
    ] {
        let img = compile_module_aarch64(&module, A64TargetOs::Linux)
            .unwrap_or_else(|e| panic!("AArch64 compile failed for {name}: {e}"));
        let elf = emit_elf64_aarch64_from_image(&img);
        let text_off = ELF64_A64_TEXT_FILE_OFFSET as usize;
        assert_eq!(&elf[0..4], b"\x7FELF", "{name}: ELF magic");
        assert_eq!(read_u16_le(&elf, 16), ET_EXEC, "{name}: ET_EXEC");
        assert_eq!(read_u16_le(&elf, 18), EM_AARCH64, "{name}: EM_AARCH64");
        assert_eq!(
            read_u64_le(&elf, 24),
            ELF64_A64_TEXT_VADDR,
            "{name}: e_entry"
        );
        assert_eq!(
            read_u16_le(&elf, 56),
            if expect_bss { 3 } else { 2 },
            "{name}: e_phnum"
        );
        assert_eq!(
            read_u32_le(&elf, text_off + 4),
            0xD280_0BC8,
            "{name}: SYS_exit_group=94"
        );
        assert_eq!(
            read_u32_le(&elf, text_off + 8),
            0xD400_0001,
            "{name}: SVC #0"
        );

        let words = code_words(&elf[text_off..]);
        if expect_bss {
            assert!(
                !img.bss_fixups.is_empty(),
                "{name}: expected BSS ADRP fixups"
            );
            let bss_vaddr = read_u64_le(&elf, 64 + 56 + 16);
            for &fix_off in &img.bss_fixups {
                let pc_vaddr = ELF64_A64_TEXT_VADDR + (fix_off as u64);
                let resolved = ((pc_vaddr & !0xFFF) as i64)
                    + (decode_adrp_page_delta(read_u32_le(&elf, text_off + fix_off)) << 12);
                assert_eq!(
                    resolved as u64, bss_vaddr,
                    "{name}: ADRP relocation must target bss_vaddr"
                );
            }
        }
        if expect_csel {
            assert!(
                words.contains(&0x9A8B_1149),
                "{name}: expected branchless CSEL X9, X10, X11, NE"
            );
        }
    }
}
