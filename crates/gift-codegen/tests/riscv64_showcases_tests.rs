// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `riscv64` four-showcase ELF64 emission.

use gift_codegen::riscv64::{
    EF_RISCV_FLOAT_ABI_SOFT, EM_RISCV, Rv64Reg, compile_module_riscv64,
    emit_elf64_riscv64_from_image, validate_elf64_riscv64,
};
use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::UpqFunctionArena;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier, UpqNode,
    ZoneTag,
};

const OPCODE_OP_IMM: u8 = 0x13;
const OPCODE_AUIPC: u8 = 0x17;
const OPCODE_OP: u8 = 0x33;

fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

fn read_u64_le(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(buf[off..off + 8].try_into().unwrap())
}

fn encode_r(op: u8, rd: Rv64Reg, f3: u8, rs1: Rv64Reg, rs2: Rv64Reg, f7: u8) -> u32 {
    (u32::from(f7) << 25)
        | (rs2.enc() << 20)
        | (rs1.enc() << 15)
        | (u32::from(f3) << 12)
        | (rd.enc() << 7)
        | u32::from(op)
}

macro_rules! emit_n {
    ($cfg:expr, $op:ident, $m:expr, $f:expr, $a:expr, $b:expr, $c:expr, $ty:expr) => {
        $cfg.emit(
            UpqNode::new(OpCode::$op, $m, $f, $a, $b, $c),
            $ty,
            DebugSpan::DUMMY,
        )
    };
}

fn decode_words(code: &[u8]) -> Vec<u32> {
    code.as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}

fn meta(grade: MultGrade, enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, grade, enc)
}

fn inl() -> NodeMeta {
    meta(MultGrade::Unrestricted, OperandEnc::Inline3)
}
fn ext() -> NodeMeta {
    meta(MultGrade::Unrestricted, OperandEnc::ExtSlice)
}
fn pure_flags() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
}
fn term_flags() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
}

fn emit_const(cfg: &mut CfgBuilder, val: u64, flags: NodeFlags) -> NodeId {
    cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            flags,
            val,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32, ty: TypeId) -> NodeId {
    cfg.emit(
        UpqNode::new(op, inl(), pure_flags(), a, b, c),
        ty,
        DebugSpan::DUMMY,
    )
}

fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) -> NodeId {
    cfg.emit(
        UpqNode::new(OpCode::Return, inl(), term_flags(), val.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    )
}

fn emit_struct(cfg: &mut CfgBuilder, fields: &[NodeId]) -> NodeId {
    let raw: Vec<u32> = fields.iter().map(|id| id.raw()).collect();
    let (off, len) = cfg.push_ext_operands(&raw);
    cfg.emit(
        UpqNode::new(OpCode::StructNew, ext(), pure_flags(), off, len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn push_fn(m: &mut UpqModule, id: u64, name: &str, params: usize, arena: UpqFunctionArena) {
    m.fn_sigs.push(IrFnSig {
        fn_def_id: id,
        name: String::from(name),
        param_count: params as u32,
        param_types: vec![TY_I64; params],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    m.functions.push(arena);
}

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
fn rv64_four_showcases_elf64_headers_relocations_and_sp_alignment() {
    use Rv64Reg as R;
    let (mi, pf, tf) = (inl(), pure_flags(), term_flags());

    let mk_mod = |name: &str,
                  f2: (&str, usize, UpqFunctionArena),
                  main_arena: UpqFunctionArena,
                  add_print: bool| {
        let mut m = UpqModule::new(name);
        m.intern_default_types();
        if add_print {
            m.fn_sigs.push(IrFnSig {
                fn_def_id: 100,
                name: String::from("print_i64"),
                param_count: 1,
                param_types: vec![TY_I64],
                ret_type: TY_UNIT,
                zone: ZoneTag::ZoneA,
                forbid_cow_clone: true,
                declared_effects: Vec::new(),
                unwind_tier: UnwindTier::NoUnwind,
            });
        }
        push_fn(&mut m, 2, f2.0, f2.1, f2.2);
        push_fn(&mut m, 1, "main", 0, main_arena);
        m.entry_fn_id = Some(1);
        m
    };

    // Showcase 01: Payment Ledger (StructNew + StructProj + Assert + Call).
    let s01 = {
        let mut c = CfgBuilder::new();
        let b = c.new_block();
        c.switch_to_block(b);
        let (led, amt) = (
            emit_pure(&mut c, OpCode::Param, 0, 0, 0, TY_I64),
            emit_pure(&mut c, OpCode::Param, 1, 0, 0, TY_I64),
        );
        let (fb, tb, tot) = (
            emit_pure(&mut c, OpCode::StructProj, led.raw(), 0, 0, TY_I64),
            emit_pure(&mut c, OpCode::StructProj, led.raw(), 1, 0, TY_I64),
            emit_pure(&mut c, OpCode::StructProj, led.raw(), 2, 0, TY_I64),
        );
        let ok = emit_pure(
            &mut c,
            OpCode::ICmp,
            fb.raw(),
            amt.raw(),
            CmpPred::GeS as u32,
            TY_BOOL,
        );
        emit_n!(c, Assert, mi, NodeFlags::EMPTY, ok.raw(), 0, 0, TY_UNIT);
        let nf = emit_pure(&mut c, OpCode::ISub, fb.raw(), amt.raw(), 0, TY_I64);
        let nt = emit_pure(&mut c, OpCode::IAdd, tb.raw(), amt.raw(), 0, TY_I64);
        let next = emit_struct(&mut c, &[nf, nt, tot]);
        emit_ret(&mut c, next);

        let mut mc = CfgBuilder::new();
        let mb = mc.new_block();
        mc.switch_to_block(mb);
        let (c1000, c250, c1250) = (
            emit_const(&mut mc, 1000, pf),
            emit_const(&mut mc, 250, pf),
            emit_const(&mut mc, 1250, pf),
        );
        let init = emit_struct(&mut mc, &[c1000, c250, c1250]);
        let c150 = emit_const(&mut mc, 150, pf);
        let settled = emit_n!(
            mc,
            Call,
            mi,
            NodeFlags::EMPTY,
            2,
            init.raw(),
            c150.raw(),
            TY_I64
        );
        let out = emit_pure(&mut mc, OpCode::StructProj, settled.raw(), 1, 0, TY_I64);
        emit_ret(&mut mc, out);
        mk_mod(
            "01_payment_ledger",
            ("transfer", 2, c.finish(2, 1)),
            mc.finish(1, 1),
            false,
        )
    };

    // Showcase 02: Fib Compute (recursion + Branch + print_i64).
    let s02 = {
        let mut c = CfgBuilder::new();
        let (b0, b_base, b_rec) = (c.new_block(), c.new_block(), c.new_block());
        for d in [b_base, b_rec] {
            c.add_edge(b0, d);
        }
        c.switch_to_block(b0);
        let (n, c1) = (
            emit_pure(&mut c, OpCode::Param, 0, 0, 0, TY_I64),
            emit_const(&mut c, 1, pf),
        );
        let cmp = emit_pure(
            &mut c,
            OpCode::ICmp,
            n.raw(),
            c1.raw(),
            CmpPred::LeS as u32,
            TY_BOOL,
        );
        emit_n!(
            c,
            Branch,
            mi,
            tf,
            cmp.raw(),
            b_base.raw(),
            b_rec.raw(),
            TY_UNIT
        );
        c.switch_to_block(b_base);
        emit_ret(&mut c, n);
        c.switch_to_block(b_rec);
        let c2 = emit_const(&mut c, 2, pf);
        let (n1, n2) = (
            emit_pure(&mut c, OpCode::ISub, n.raw(), c1.raw(), 0, TY_I64),
            emit_pure(&mut c, OpCode::ISub, n.raw(), c2.raw(), 0, TY_I64),
        );
        let r1 = emit_n!(
            c,
            Call,
            mi,
            NodeFlags::EMPTY,
            2,
            n1.raw(),
            NodeId::NONE.raw(),
            TY_I64
        );
        let r2 = emit_n!(
            c,
            Call,
            mi,
            NodeFlags::EMPTY,
            2,
            n2.raw(),
            NodeId::NONE.raw(),
            TY_I64
        );
        let sum = emit_pure(&mut c, OpCode::IAdd, r1.raw(), r2.raw(), 0, TY_I64);
        emit_ret(&mut c, sum);

        let mut mc = CfgBuilder::new();
        let mb = mc.new_block();
        mc.switch_to_block(mb);
        let c8 = emit_const(&mut mc, 8, pf);
        let half = emit_n!(
            mc,
            Call,
            mi,
            NodeFlags::EMPTY,
            2,
            c8.raw(),
            NodeId::NONE.raw(),
            TY_I64
        );
        let ans = emit_pure(&mut mc, OpCode::IAdd, half.raw(), half.raw(), 0, TY_I64);
        emit_n!(
            mc,
            Call,
            mi,
            NodeFlags::EMPTY,
            100,
            ans.raw(),
            NodeId::NONE.raw(),
            TY_UNIT
        );
        emit_ret(&mut mc, ans);
        mk_mod(
            "02_fib_compute",
            ("fib", 1, c.finish(2, 1)),
            mc.finish(1, 1),
            true,
        )
    };

    // Showcase 03: Outcome4 Async (branchless arithmetic + ShrS + Assert).
    let s03 = {
        let mut c = CfgBuilder::new();
        let b = c.new_block();
        c.switch_to_block(b);
        let (len, epoch) = (
            emit_pure(&mut c, OpCode::Param, 0, 0, 0, TY_I64),
            emit_pure(&mut c, OpCode::Param, 1, 0, 0, TY_I64),
        );
        let (c0, c63) = (emit_const(&mut c, 0, pf), emit_const(&mut c, 63, pf));
        let pos = emit_pure(
            &mut c,
            OpCode::ICmp,
            epoch.raw(),
            c0.raw(),
            CmpPred::GtS as u32,
            TY_BOOL,
        );
        emit_n!(c, Assert, mi, NodeFlags::EMPTY, pos.raw(), 0, 0, TY_UNIT);
        let neg_len = emit_pure(&mut c, OpCode::ISub, c0.raw(), len.raw(), 0, TY_I64);
        let sign = emit_pure(&mut c, OpCode::ShrS, neg_len.raw(), c63.raw(), 0, TY_I64);
        let is_ok = emit_pure(&mut c, OpCode::ISub, c0.raw(), sign.raw(), 0, TY_I64);
        let code = emit_pure(&mut c, OpCode::IMul, is_ok.raw(), len.raw(), 0, TY_I64);
        emit_ret(&mut c, code);

        let mut mc = CfgBuilder::new();
        let mb = mc.new_block();
        mc.switch_to_block(mb);
        let (c64, c1) = (emit_const(&mut mc, 64, pf), emit_const(&mut mc, 1, pf));
        let res = emit_n!(
            mc,
            Call,
            mi,
            NodeFlags::EMPTY,
            2,
            c64.raw(),
            c1.raw(),
            TY_I64
        );
        emit_ret(&mut mc, res);
        mk_mod(
            "03_outcome4_async",
            ("dispatch_frame", 2, c.finish(2, 1)),
            mc.finish(1, 1),
            false,
        )
    };

    // Showcase 04: CT MAC (StructNew + StructProj + BitXor + BitOr + CtSelect).
    let s04 = {
        let mut c = CfgBuilder::new();
        let b = c.new_block();
        c.switch_to_block(b);
        let (exp, act) = (
            emit_pure(&mut c, OpCode::Param, 0, 0, 0, TY_I64),
            emit_pure(&mut c, OpCode::Param, 1, 0, 0, TY_I64),
        );
        let (e0, a0) = (
            emit_pure(&mut c, OpCode::StructProj, exp.raw(), 0, 0, TY_I64),
            emit_pure(&mut c, OpCode::StructProj, act.raw(), 0, 0, TY_I64),
        );
        let (e1, a1) = (
            emit_pure(&mut c, OpCode::StructProj, exp.raw(), 1, 0, TY_I64),
            emit_pure(&mut c, OpCode::StructProj, act.raw(), 1, 0, TY_I64),
        );
        let d0 = emit_pure(&mut c, OpCode::BitXor, e0.raw(), a0.raw(), 0, TY_I64);
        let d1 = emit_pure(&mut c, OpCode::BitXor, e1.raw(), a1.raw(), 0, TY_I64);
        let diff = emit_pure(&mut c, OpCode::BitOr, d0.raw(), d1.raw(), 0, TY_I64);
        let (c0, c1) = (emit_const(&mut c, 0, pf), emit_const(&mut c, 1, pf));
        let sel = emit_pure(
            &mut c,
            OpCode::CtSelect,
            diff.raw(),
            c0.raw(),
            c1.raw(),
            TY_I64,
        );
        emit_ret(&mut c, sel);

        let mut mc = CfgBuilder::new();
        let mb = mc.new_block();
        mc.switch_to_block(mb);
        let (w0, w1) = (emit_const(&mut mc, 101, pf), emit_const(&mut mc, 202, pf));
        let (t_exp, t_act) = (
            emit_struct(&mut mc, &[w0, w1]),
            emit_struct(&mut mc, &[w0, w1]),
        );
        let ok = emit_n!(
            mc,
            Call,
            mi,
            NodeFlags::EMPTY,
            2,
            t_exp.raw(),
            t_act.raw(),
            TY_I64
        );
        emit_ret(&mut mc, ok);
        mk_mod(
            "04_ct_mac",
            ("ct_verify_mac", 2, c.finish(2, 1)),
            mc.finish(1, 1),
            false,
        )
    };

    for (name, module, expect_bss, expect_sltu) in [
        ("01_payment_ledger", s01, true, false),
        ("02_fib_compute", s02, false, false),
        ("03_outcome4_async", s03, false, false),
        ("04_ct_mac", s04, true, true),
    ] {
        let img = compile_module_riscv64(&module)
            .unwrap_or_else(|e| panic!("RV64 compile failed for {name}: {e}"));
        let elf = emit_elf64_riscv64_from_image(&img);
        let info = validate_elf64_riscv64(&elf)
            .unwrap_or_else(|e| panic!("RV64 validate failed for {name}: {e}"));
        assert_eq!(
            (info.e_machine, info.e_flags, info.phnum),
            (
                EM_RISCV,
                EF_RISCV_FLOAT_ABI_SOFT,
                if expect_bss { 3 } else { 2 }
            ),
            "{name}"
        );

        let text_off = info.text_file_offset as usize;
        let words = decode_words(&elf[text_off..]);
        assert_eq!(
            &words[4..7],
            &[0x05E0_0893, 0x0000_0073, 0x0010_0073],
            "{name}: SYS_exit_group=94"
        );

        for &w in &words {
            if (w & 0x7F) == u32::from(OPCODE_OP_IMM)
                && ((w >> 12) & 0x7) == 0b000
                && ((w >> 7) & 0x1F) == R::SP.enc()
                && ((w >> 15) & 0x1F) == R::SP.enc()
            {
                assert_eq!(((w as i32) >> 20) % 16, 0, "{name}: SP alignment");
            }
        }
        if expect_bss {
            assert!(!img.bss_fixups.is_empty(), "{name}: expected BSS fixups");
            let bss_vaddr = read_u64_le(&elf, 64 + 56 + 16);
            for &fix_off in &img.bss_fixups {
                assert_eq!(
                    eval_auipc_addi_pair(
                        info.text_vaddr + fix_off as u64,
                        read_u32_le(&elf, text_off + fix_off),
                        read_u32_le(&elf, text_off + fix_off + 4)
                    ),
                    bss_vaddr,
                    "{name}: AUIPC+ADDI relocation",
                );
            }
        }
        if expect_sltu {
            assert!(
                words.contains(&encode_r(OPCODE_OP, R::T0, 0b011, R::ZERO, R::T0, 0x00)),
                "{name}: expected SLTU"
            );
        }
    }
}
