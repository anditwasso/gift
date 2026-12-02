// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pass_manager` (part 1: helpers, config defaults & empty module).

use super::*;
use crate::module::{CmpPred, IrFnSig, TY_I64};
use crate::upq::ZoneTag;

pub(super) fn pure_const(val: i64) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val.cast_unsigned(),
        0,
    )
}

fn inline_node(op: OpCode, mult: MultGrade, flags: NodeFlags, a: u32, b: u32, c: u32) -> UpqNode {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        mult,
        OperandEnc::Inline3,
    );
    UpqNode::new(op, meta, flags, a, b, c)
}

pub(super) fn pure_binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
    inline_node(
        op,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        lhs.raw(),
        rhs.raw(),
        0,
    )
}

pub(super) fn pure_icmp(pred: CmpPred, lhs: NodeId, rhs: NodeId) -> UpqNode {
    inline_node(
        OpCode::ICmp,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        lhs.raw(),
        rhs.raw(),
        pred.as_u32(),
    )
}

pub(super) fn param_node(index: u32) -> UpqNode {
    inline_node(
        OpCode::Param,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        index,
        0,
        0,
    )
}

pub(super) fn call_unary(callee_id: u32, arg: NodeId) -> UpqNode {
    inline_node(
        OpCode::Call,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY,
        callee_id,
        arg.raw(),
        NodeId::NONE.raw(),
    )
}

pub(super) fn ret_node(val: NodeId) -> UpqNode {
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    inline_node(OpCode::Return, MultGrade::Zero, flags, val.raw(), 0, 0)
}

pub(super) fn jump_node(target: BlockId) -> UpqNode {
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    inline_node(OpCode::Jump, MultGrade::Zero, flags, target.raw(), 0, 0)
}

pub(super) fn branch_node(cond: NodeId, then_blk: BlockId, else_blk: BlockId) -> UpqNode {
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    inline_node(
        OpCode::Branch,
        MultGrade::Zero,
        flags,
        cond.raw(),
        then_blk.raw(),
        else_blk.raw(),
    )
}

pub(super) fn fn_sig(id: u64, name: &str, params: usize) -> IrFnSig {
    IrFnSig {
        fn_def_id: id,
        name: String::from(name),
        param_count: u32::try_from(params).unwrap_or(0),
        param_types: vec![TY_I64; params],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

#[test]
fn config_default_and_o3_enable_all_passes() {
    let o3 = PassPipelineConfig::o3();
    assert_eq!(PassPipelineConfig::default(), o3);
    assert!(o3.enable_ipo);
    assert!(o3.enable_sccp_gvn);
    assert!(o3.enable_egraph);
    assert!(o3.enable_loop_opt);
    assert!(o3.enable_alias_sroa);
    assert!(o3.enable_gcm);
    assert!(o3.enable_slp);
    assert!(o3.enable_dce);

    let none = PassPipelineConfig::none();
    assert!(!none.enable_ipo);
    assert!(!none.enable_sccp_gvn);
    assert!(!none.enable_egraph);
    assert!(!none.enable_loop_opt);
    assert!(!none.enable_alias_sroa);
    assert!(!none.enable_gcm);
    assert!(!none.enable_slp);
    assert!(!none.enable_dce);

    assert_eq!(PassManager::o3().config(), o3);
    assert_eq!(PassManager::default().config(), o3);
}

#[test]
fn empty_module_is_noop() {
    let mut module = UpqModule::new("empty");
    let report = run_unified_pipeline(&mut module, PassPipelineConfig::o3());
    assert_eq!(report, PassPipelineReport::default());
    assert_eq!(report.total_mutations(), 0);
}
