// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `riscv64` (part 1).

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, TypeId, UnwindTier, ZoneTag};

macro_rules! emit_n {
    ($cfg:expr, $op:ident, $m:expr, $f:expr, $a:expr, $b:expr, $c:expr, $ty:expr) => {
        $cfg.emit(
            UpqNode::new(OpCode::$op, $m, $f, $a, $b, $c),
            $ty,
            DebugSpan::DUMMY,
        )
    };
}

pub(super) fn decode_words(code: &[u8]) -> Vec<u32> {
    code.as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}

pub(super) fn meta(grade: MultGrade, enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, grade, enc)
}

pub(super) fn inl() -> NodeMeta {
    meta(MultGrade::Unrestricted, OperandEnc::Inline3)
}
pub(super) fn ext() -> NodeMeta {
    meta(MultGrade::Unrestricted, OperandEnc::ExtSlice)
}
pub(super) fn pure_flags() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
}
pub(super) fn term_flags() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
}

pub(super) fn emit_const(cfg: &mut CfgBuilder, val: u64, flags: NodeFlags) -> NodeId {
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

pub(super) fn emit_pure(
    cfg: &mut CfgBuilder,
    op: OpCode,
    a: u32,
    b: u32,
    c: u32,
    ty: TypeId,
) -> NodeId {
    cfg.emit(
        UpqNode::new(op, inl(), pure_flags(), a, b, c),
        ty,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) -> NodeId {
    cfg.emit(
        UpqNode::new(OpCode::Return, inl(), term_flags(), val.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_struct(cfg: &mut CfgBuilder, fields: &[NodeId]) -> NodeId {
    let raw: Vec<u32> = fields.iter().map(|id| id.raw()).collect();
    let (off, len) = cfg.push_ext_operands(&raw);
    cfg.emit(
        UpqNode::new(OpCode::StructNew, ext(), pure_flags(), off, len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn push_fn(
    m: &mut UpqModule,
    id: u64,
    name: &str,
    params: usize,
    arena: UpqFunctionArena,
) {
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

pub(super) fn single_fn_module(name: &str, params: usize, arena: UpqFunctionArena) -> UpqModule {
    let mut m = UpqModule::new(name);
    m.intern_default_types();
    push_fn(&mut m, 1, "main", params, arena);
    m.entry_fn_id = Some(1);
    m
}

pub(super) fn lower_single_fn(name: &str, params: usize, arena: UpqFunctionArena) -> Vec<u32> {
    let m = single_fn_module(name, params, arena.clone());
    let mut asm = Rv64Asm::new();
    let (fl, pl, tl) = (asm.new_label(), asm.new_label(), asm.new_label());
    let fls = BTreeMap::from([(1, fl)]);
    LowerCtx::new(&mut asm, &m, &arena, &fls, pl, tl)
        .lower_function(fl)
        .expect("RV64 lowering");
    asm.bind_label(pl);
    asm.bind_label(tl);
    decode_words(&asm.finish(0).expect("RV64 fixups").code)
}

/// Minimal RV64I interpreter for `ADDI`, `LUI`, and `SLLI` to verify `li64` across edge cases.
pub(super) fn eval_li64_sequence(code: &[u8], expected_rd: u32) -> u64 {
    let mut regs = [0u64; 32];
    for word in decode_words(code) {
        let (op, rd, f3, rs1) = (
            (word & 0x7F) as u8,
            ((word >> 7) & 0x1F) as usize,
            (word >> 12) & 0x7,
            ((word >> 15) & 0x1F) as usize,
        );
        let val = match (op, f3) {
            (OPCODE_LUI, _) => (word & 0xFFFF_F000) as i32 as i64 as u64,
            (OPCODE_OP_IMM, 0b000) => regs[rs1].wrapping_add(((word as i32) >> 20) as i64 as u64),
            (OPCODE_OP_IMM, 0b001) => regs[rs1].wrapping_shl((word >> 20) & 0x3F),
            _ => panic!("unexpected word {word:#010x} in li64 sequence"),
        };
        if rd != 0 {
            regs[rd] = val;
        }
    }
    regs[expected_rd as usize]
}

pub(super) fn sample_const_module(val: u64) -> UpqModule {
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let c = emit_const(&mut cfg, val, pure_flags());
    emit_n!(
        cfg,
        Return,
        meta(MultGrade::Zero, OperandEnc::Inline3),
        term_flags(),
        c.raw(),
        0,
        0,
        TY_UNIT
    );
    single_fn_module("rv64_const_test", 0, cfg.finish(1, 1))
}

#[test]
fn rv64_asm_exact_instruction_word_encodings() {
    use Rv64Reg as R;
    let mut asm = Rv64Asm::new();
    let (fwd_jal, fwd_beq) = (asm.new_label(), asm.new_label());
    asm.addi(R::A0, R::ZERO, 42);
    asm.addi(R::SP, R::SP, -16);
    asm.lui(R::A0, 0x12345);
    asm.auipc(R::A0, 1);
    asm.add(R::A0, R::A1, R::A2);
    asm.sub(R::A0, R::A1, R::A2);
    asm.mul(R::A0, R::A1, R::A2);
    asm.div(R::A0, R::A1, R::A2);
    asm.rem(R::A0, R::A1, R::A2);
    asm.and(R::A0, R::A1, R::A2);
    asm.or(R::A0, R::A1, R::A2);
    asm.xor(R::A0, R::A1, R::A2);
    asm.sll(R::A0, R::A1, R::A2);
    asm.srl(R::A0, R::A1, R::A2);
    asm.sra(R::A0, R::A1, R::A2);
    asm.slt(R::A0, R::A1, R::A2);
    asm.sltu(R::A0, R::A1, R::A2);
    asm.sltiu(R::A0, R::A1, 1);
    asm.ld(R::RA, R::SP, 8);
    asm.sd(R::RA, R::SP, 8);
    asm.jal(R::RA, fwd_jal);
    asm.beq(R::A0, R::A1, fwd_beq);
    asm.ecall();
    asm.ebreak();
    asm.bind_label(fwd_jal);
    asm.bind_label(fwd_beq);
    asm.jalr(R::ZERO, R::RA, 0);

    const EXPECTED: [u32; 25] = [
        0x02A0_0513,
        0xFF01_0113,
        0x1234_5537,
        0x0000_1517,
        0x00C5_8533,
        0x40C5_8533,
        0x02C5_8533,
        0x02C5_C533,
        0x02C5_E533,
        0x00C5_F533,
        0x00C5_E533,
        0x00C5_C533,
        0x00C5_9533,
        0x00C5_D533,
        0x40C5_D533,
        0x00C5_A533,
        0x00C5_B533,
        0x0015_B513,
        0x0081_3083,
        0x0011_3423,
        0x0100_00EF,
        0x00B5_0663,
        0x0000_0073,
        0x0010_0073,
        0x0000_8067,
    ];
    assert_eq!(
        decode_words(&asm.finish(0).expect("RV64 fixups").code),
        EXPECTED
    );
}
