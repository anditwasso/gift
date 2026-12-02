// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use gift_ir::module::{CfgBuilder, TY_I64};
use gift_ir::opt::optimize_function;
use gift_ir::sccp_gvn_licm::GvnKey;
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

#[test]
fn dce_and_gvn_preserve_bounded_abort_nodes_even_if_marked_pure() {
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);

    let span = DebugSpan::DUMMY;
    let pure_meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let abort_meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::BoundedAbort,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

    let ptr = cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            pure_flags,
            0,
            0,
        ),
        TY_I64,
        span,
    );
    let len = cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            pure_flags,
            4,
            0,
        ),
        TY_I64,
        span,
    );
    // Unused SliceNew marked both IS_PURE and BoundedAbort must NOT be eliminated by DCE.
    let slice_node = UpqNode::new(
        OpCode::SliceNew,
        abort_meta,
        pure_flags,
        ptr.raw(),
        len.raw(),
        0,
    );
    assert!(
        GvnKey::from_node(&slice_node, TY_I64, &[]).is_none(),
        "GVN must reject UnwindTier::BoundedAbort nodes even when IS_PURE is set"
    );
    let _unused_slice = cfg.emit(slice_node, TY_I64, span);

    let ret_val = cfg.emit(
        UpqNode::new(OpCode::IAdd, pure_meta, pure_flags, ptr.raw(), len.raw(), 0),
        TY_I64,
        span,
    );
    let _ret = cfg.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            term_flags,
            ret_val.raw(),
            0,
            0,
        ),
        TY_I64,
        span,
    );

    let mut arena = cfg.finish(1, 1);
    let _stats = optimize_function(&mut arena);
    assert!(
        arena
            .nodes
            .iter()
            .any(|n| n.opcode() == Some(OpCode::SliceNew)),
        "DCE must preserve trapping BoundedAbort SliceNew node"
    );
}
