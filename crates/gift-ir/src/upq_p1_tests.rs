// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `upq` (part 1: opcodes, meta, flags, vec desc, node roundtrip).

use super::*;

#[test]
fn all_101_opcodes_roundtrip_names_and_properties() {
    let mut count = 0usize;
    for raw in 0u8..=UPQ_OP_MAX_VALID {
        let op = OpCode::from_u8(raw).expect("frozen opcode must decode");
        assert_eq!(op.as_u8(), raw);
        assert!(!op.name().is_empty());
        assert!(!op.family_name().is_empty());
        if op.is_terminator() {
            assert!(
                !op.is_pure(),
                "terminator opcode {} must not be pure",
                op.name()
            );
        }
        count += 1;
    }
    assert_eq!(count, OpCode::COUNT);
    assert_eq!(count, 101);
    for raw in (UPQ_OP_MAX_VALID + 1)..=u8::MAX {
        assert!(
            OpCode::from_u8(raw).is_none(),
            "reserved opcode {raw:#04x} must fail closed"
        );
    }

    assert_eq!(OpCode::Nop.name(), "Nop");
    assert_eq!(OpCode::VecShuffle.name(), "VecShuffle");
    assert_eq!(OpCode::VecShuffle.as_u8(), 0x64);

    for op in [
        OpCode::Jump,
        OpCode::Branch,
        OpCode::Switch,
        OpCode::Return,
        OpCode::TailCall,
        OpCode::Trap,
        OpCode::Unreachable,
        OpCode::EffAbort,
    ] {
        assert!(op.is_terminator());
    }
    for op in [OpCode::Call, OpCode::IAdd] {
        assert!(!op.is_terminator());
    }
    for op in [
        OpCode::IAdd,
        OpCode::ConstInt,
        OpCode::Select,
        OpCode::VecBinOp,
    ] {
        assert!(op.is_pure());
    }
    for op in [
        OpCode::IDivS,
        OpCode::Store,
        OpCode::Load,
        OpCode::EffPerform,
        OpCode::Assert,
    ] {
        assert!(!op.is_pure());
    }
}

#[test]
fn node_meta_full_256_bijection() {
    for raw in 0u8..=u8::MAX {
        let (zone, unwind, mult, enc) = NodeMeta::from_raw(raw).unpack();
        assert_eq!(
            NodeMeta::pack(zone, unwind, mult, enc).raw(),
            raw,
            "meta bijection failed at {raw:#04x}"
        );
    }
}

#[test]
fn node_flags_masks_and_reserved_zero() {
    let all_15 = NodeFlags::IS_PURE
        | NodeFlags::IS_COMMUTATIVE
        | NodeFlags::IS_ASSOCIATIVE
        | NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::IS_CT_SECRET
        | NodeFlags::IS_REUSE_CANDIDATE
        | NodeFlags::IS_ZERO_ALLOC
        | NodeFlags::IS_LOOP_INVARIANT
        | NodeFlags::IS_DEAD_OR_ERASED
        | NodeFlags::HAS_PROOF_OBL
        | NodeFlags::HAS_QUANT_WEIGHT
        | NodeFlags::HAS_RES_CONS
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    assert_eq!(all_15, NodeFlags::VALID_MASK);
    assert_eq!(all_15 & NodeFlags::RESERVED_ZERO, 0);
    assert_eq!(all_15 | NodeFlags::RESERVED_ZERO, u16::MAX);
    assert!(NodeFlags::from_raw(NodeFlags::IS_CFG_PINNED).is_some());
    assert!(NodeFlags::from_raw(NodeFlags::VALID_MASK).is_some());
    assert!(NodeFlags::from_raw(NodeFlags::RESERVED_ZERO).is_none());
    assert!(NodeFlags::from_raw(NodeFlags::IS_PURE | NodeFlags::RESERVED_ZERO).is_none());
}

#[test]
fn vec_desc_pack_unpack_bijection_and_overflow() {
    for (e, w, m, t, d) in [
        (0u8, 0u8, 0u8, 0u8, 0u16),
        (15, 3, 15, 63, 0xFFFF),
        (7, 2, 9, 42, 0x1234),
        (1, 1, 0, 5, 0x00FF),
    ] {
        let desc = VecDesc::pack(e, w, m, t, d).expect("in-range VecDesc fields must pack");
        assert_eq!(desc.unpack(), (e, w, m, t, d));
        assert_eq!(desc.has_mask_overflow(), d == VecDesc::MASK_DELTA_OVERFLOW);
    }
    for (e, w, m, t) in [(16, 0, 0, 0), (0, 4, 0, 0), (0, 0, 16, 0), (0, 0, 0, 64)] {
        assert!(VecDesc::pack(e, w, m, t, 0).is_none());
    }
}

#[test]
fn upq_node_16b_and_imm64_roundtrip() {
    assert_eq!(size_of::<UpqNode>(), 16);
    assert_eq!(align_of::<UpqNode>(), 16);
    assert_eq!(size_of::<UpqSliceRef>(), 16);
    assert_eq!(size_of::<UpqViewV1>(), 208);

    let node = UpqNode::with_imm64(
        UpqOp::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        0x0123_4567_89AB_CDEF,
        7,
    );
    assert!(node.is_valid_header());
    assert_eq!(node.opcode(), Some(OpCode::ConstInt));
    assert_eq!(node.imm64(), Some(0x0123_4567_89AB_CDEF));
    assert_eq!(node.c, 7);

    let mut view = UpqViewV1::empty(1, 42);
    assert!(view.validate_header());
    view.reserved_ext[15] = 1;
    assert!(!view.validate_header());
}
