// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `aarch64`.

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, TypeId, UnwindTier, UpqNode, ZoneTag};

#[path = "aarch64_p1_tests.rs"]
mod p1;
#[path = "aarch64_p2_tests.rs"]
mod p2;
#[path = "aarch64_p3_tests.rs"]
mod p3;
#[path = "aarch64_p4_tests.rs"]
mod p4;
#[path = "aarch64_p5_tests.rs"]
mod p5;

pub(super) fn read_u16_le(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}
pub(super) fn read_u64_le(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(buf[off..off + 8].try_into().expect("8-byte slice"))
}
pub(super) fn code_words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}

pub(super) fn mk_meta(grade: MultGrade) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        grade,
        OperandEnc::Inline3,
    )
}
pub(super) fn meta_in() -> NodeMeta {
    mk_meta(MultGrade::Unrestricted)
}
pub(super) fn meta_ext() -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::ExtSlice,
    )
}
pub(super) fn pure_f() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
}
pub(super) fn term_f() -> NodeFlags {
    NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
}

pub(super) fn mk_sig(
    fn_def_id: u64,
    name: &str,
    param_types: Vec<TypeId>,
    ret_type: TypeId,
) -> IrFnSig {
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

pub(super) fn emit_const(cfg: &mut CfgBuilder, val: u64, flags: NodeFlags) -> NodeId {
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

pub(super) fn emit_op(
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

pub(super) fn emit_pure(
    cfg: &mut CfgBuilder,
    op: OpCode,
    a: u32,
    b: u32,
    c: u32,
    ty: TypeId,
) -> NodeId {
    emit_op(cfg, op, meta_in(), pure_f(), a, b, c, ty)
}

pub(super) fn emit_struct_new(cfg: &mut CfgBuilder, fields: &[u32]) -> NodeId {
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

pub(super) fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) {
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

pub(super) fn push_fn(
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

pub(super) fn sample_const_module(val: u64) -> UpqModule {
    let mut module = UpqModule::new("a64_const_test");
    module.intern_default_types();
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let c = emit_const(&mut cfg, val, pure_f());
    emit_op(
        &mut cfg,
        OpCode::Return,
        mk_meta(MultGrade::Zero),
        term_f(),
        c.raw(),
        0,
        0,
        TY_UNIT,
    );
    push_fn(&mut module, 1, "main", Vec::new(), TY_I64, cfg);
    module.entry_fn_id = Some(1);
    module
}

pub(super) fn lower_single_fn_words(arena: UpqFunctionArena, param_types: Vec<TypeId>) -> Vec<u32> {
    let fn_id = arena.fn_def_id;
    let mut module = UpqModule::new("a64_opt_test");
    module.intern_default_types();
    module
        .fn_sigs
        .push(mk_sig(fn_id, "main", param_types, TY_I64));
    module.functions.push(arena.clone());
    module.entry_fn_id = Some(fn_id);

    let mut asm = A64Emitter::new();
    let (fn_lbl, print_lbl, trap_lbl) = (asm.new_label(), asm.new_label(), asm.new_label());
    let fn_labels = BTreeMap::from([(fn_id, fn_lbl)]);
    LowerCtx::new(&mut asm, &module, &arena, &fn_labels, print_lbl, trap_lbl)
        .lower_function(fn_lbl)
        .expect("AArch64 lowering must succeed");
    asm.bind_label(print_lbl);
    asm.bind_label(trap_lbl);
    code_words(
        &asm.finish(0, A64TargetOs::Linux)
            .expect("AArch64 fixups must resolve")
            .code,
    )
}

/// Mirrors `gift-mk-mach-a64::verify_a64_stream` instruction invariants
/// (non-empty, non-zero encodings, no supervisor/debug traps, and optional CT div ban).
pub(super) fn assert_mk_mach_a64_clean(words: &[u32], ct_mode: bool) {
    const EXC_MASK: u32 = 0xFFE0_001F;
    const EXC_TRAPS: [u32; 5] = [
        0xD400_0001,
        0xD400_0002,
        0xD400_0003,
        0xD420_0000,
        0xD440_0000,
    ];
    const DIV_MASK: u32 = 0x7FE0_F800;
    const DIV_PATTERN: u32 = 0x1AC0_0800;

    assert!(
        !words.is_empty(),
        "AArch64 instruction stream must be non-empty"
    );
    for (idx, &word) in words.iter().enumerate() {
        assert_ne!(word, 0, "illegal zero UDF word at instruction {idx}");
        assert!(
            !EXC_TRAPS.contains(&(word & EXC_MASK)),
            "forbidden supervisor/debug trap {word:#010x} at instruction {idx}"
        );
        if ct_mode {
            assert_ne!(
                word & DIV_MASK,
                DIV_PATTERN,
                "forbidden variable-latency div {word:#010x} at instruction {idx}"
            );
        }
    }
}

pub(super) fn decode_adrp_page_delta(word: u32) -> i64 {
    let immlo = ((word >> 29) & 0x3) as i64;
    let immhi = ((word >> 5) & 0x7_FFFF) as i64;
    (((immhi << 2) | immlo) << 43) >> 43
}
