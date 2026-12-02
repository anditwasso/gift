// SPDX-License-Identifier: MPL-2.0
use super::*;
use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode,
    ZoneTag,
};

fn meta(enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    )
}

fn emit_pure(
    cfg: &mut CfgBuilder,
    op: OpCode,
    a: u32,
    b: u32,
    c: u32,
    ty: gift_ir::upq::TypeId,
) -> NodeId {
    let f = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    cfg.emit(
        UpqNode::new(op, meta(OperandEnc::Inline3), f, a, b, c),
        ty,
        DebugSpan::DUMMY,
    )
}

fn emit_term(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) {
    let f = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    cfg.emit(
        UpqNode::new(op, meta(OperandEnc::Inline3), f, a, b, c),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
}

fn emit_param(cfg: &mut CfgBuilder, idx: u32) -> NodeId {
    emit_pure(cfg, OpCode::Param, idx, 0, 0, TY_I64)
}
fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) {
    emit_term(cfg, OpCode::Return, val.raw(), 0, 0);
}
fn emit_jmp(cfg: &mut CfgBuilder, blk: BlockId) {
    emit_term(cfg, OpCode::Jump, blk.raw(), 0, 0);
}

fn emit_c64(cfg: &mut CfgBuilder, val: i64) -> NodeId {
    let node = UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val as u64,
        0,
    );
    cfg.emit(node, TY_I64, DebugSpan::DUMMY)
}

fn emit_phi(cfg: &mut CfgBuilder, pairs: &[u32]) -> NodeId {
    let (off, len) = cfg.push_ext_operands(pairs);
    let f = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    cfg.emit(
        UpqNode::new(OpCode::Phi, meta(OperandEnc::ExtSlice), f, off, len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn emit_call(cfg: &mut CfgBuilder, enc: OperandEnc, callee: u32, b: u32, c: u32) -> NodeId {
    cfg.emit(
        UpqNode::new(OpCode::Call, meta(enc), NodeFlags::EMPTY, callee, b, c),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn emit_agg(cfg: &mut CfgBuilder, op: OpCode, fields: &[u32]) -> NodeId {
    let (off, len) = cfg.push_ext_operands(fields);
    let f = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    cfg.emit(
        UpqNode::new(op, meta(OperandEnc::ExtSlice), f, off, len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn make_module(name: &str, sigs: &[(u64, &str, u32)], entry_id: u64) -> UpqModule {
    let mut module = UpqModule::new(name);
    module.intern_default_types();
    for &(fn_def_id, fn_name, param_count) in sigs {
        module.fn_sigs.push(IrFnSig {
            fn_def_id,
            name: String::from(fn_name),
            param_count,
            param_types: vec![TY_I64; param_count as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
    }
    module.entry_fn_id = Some(entry_id);
    module
}
#[cfg(feature = "wasm-wheels")]
fn push_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    encode_uleb128(
        u32::try_from(payload.len()).expect("Wasm payload exceeds u32"),
        out,
    );
    out.extend_from_slice(payload);
}

#[path = "wasm_emit_inline_part1_tests.rs"]
mod part1;
#[path = "wasm_emit_inline_part2_tests.rs"]
mod part2;
#[path = "wasm_emit_inline_part3_tests.rs"]
mod part3;
