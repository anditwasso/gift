// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `module`.

use super::*;
use crate::upq::{MultGrade, NodeFlags, NodeMeta, OperandEnc};

fn const_i64(val: i64) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val as u64,
        0,
    )
}

fn term_node(op: OpCode, unwind: UnwindTier, a: u32, b: u32, c: u32) -> UpqNode {
    UpqNode::new(
        op,
        NodeMeta::pack(ZoneTag::ZoneA, unwind, MultGrade::Zero, OperandEnc::Inline3),
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
        a,
        b,
        c,
    )
}

#[test]
fn cmp_pred_roundtrip_and_invalid_rejected() {
    for (raw, pred) in CmpPred::ALL.iter().copied().enumerate() {
        let raw = raw as u32;
        assert_eq!(CmpPred::from_u32(raw), Some(pred));
        assert_eq!(pred.as_u32(), raw);
    }
    assert_eq!(CmpPred::from_u32(10), None);
    assert_eq!(CmpPred::from_u32(u32::MAX), None);
}

#[test]
fn builtin_intrinsic_symbols_roundtrip() {
    for intr in [
        BuiltinIntrinsic::PrintI64,
        BuiltinIntrinsic::WriteStdout,
        BuiltinIntrinsic::Trap,
    ] {
        assert_eq!(BuiltinIntrinsic::from_name(intr.symbol_name()), Some(intr));
    }
    assert_eq!(BuiltinIntrinsic::from_name("unknown_fn"), None);
}

#[test]
fn upq_module_default_types_and_function_lookup() {
    let mut module = UpqModule::new("demo");
    assert_eq!(module.name, "demo");
    assert!(module.types.is_empty());
    module.intern_default_types();
    module.intern_default_types();
    assert_eq!(module.types.len(), 6);
    for (id, name) in [
        (TY_UNIT, "Unit"),
        (TY_BOOL, "Bool"),
        (TY_I64, "I64"),
        (TY_U64, "U64"),
        (TY_F64, "F64"),
        (TY_STR, "Str"),
    ] {
        assert_eq!(module.type_by_id(id).map(|t| t.name.as_str()), Some(name));
    }

    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);
    let c0 = builder.emit(const_i64(42), TY_I64, DebugSpan::DUMMY);
    builder.emit(
        term_node(OpCode::Return, UnwindTier::NoUnwind, c0.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    let arena = builder.finish(7, 1);
    assert!(arena.validate());

    module.fn_sigs.push(IrFnSig {
        fn_def_id: 7,
        name: String::from("main"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(arena);
    module.entry_fn_id = Some(7);
    module.contracts.push(ContractDef {
        kind: String::from("ensures"),
        name: Some(String::from("main")),
        expr_src: String::from("result == 42"),
    });

    assert_eq!(
        module.find_fn_by_id(7).map(UpqFunctionArena::node_count),
        Some(2)
    );
    assert_eq!(module.find_fn_by_name("main").map(|f| f.fn_def_id), Some(7));
    assert!(module.find_fn_by_name("missing").is_none());
    assert!(module.find_fn_by_id(999).is_none());
    assert_eq!(
        module.find_sig_by_name("main").map(|s| s.ret_type),
        Some(TY_I64)
    );
    assert_eq!(
        module.find_sig_by_id(7).map(|s| s.name.as_str()),
        Some("main")
    );
    assert!(module.fn_param_names.is_empty());
    assert_eq!(module.param_name(7, 0), None);
    module
        .fn_param_names
        .insert(7, vec![String::from("lhs"), String::from("rhs")]);
    assert_eq!(module.param_name(7, 0), Some("lhs"));
    assert_eq!(module.param_name(7, 1), Some("rhs"));
    assert_eq!(module.param_name(7, 2), None);
}

#[test]
fn cfg_builder_produces_contiguous_blocks_edges_and_node_map() {
    let mut builder = CfgBuilder::new();
    let (b0, b1, b2) = (
        builder.new_block(),
        builder.new_block(),
        builder.new_block(),
    );
    let (ext_off, ext_len) = builder.push_ext_operands(&[10, 20]);

    builder.switch_to_block(b0);
    let cond = builder.emit(
        UpqNode::new(
            OpCode::ConstBool,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            1,
            0,
            0,
        ),
        TY_BOOL,
        DebugSpan::DUMMY,
    );
    builder.switch_to_block(b1);
    let v1 = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
    let ret1 = builder.emit(
        term_node(OpCode::Return, UnwindTier::NoUnwind, v1.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    assert!(builder.is_block_terminated(b1));
    assert!(!builder.is_block_terminated(b0));

    builder.switch_to_block(b0);
    let br0 = builder.emit(
        term_node(
            OpCode::Branch,
            UnwindTier::NoUnwind,
            cond.raw(),
            b1.raw(),
            b2.raw(),
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    assert!(builder.is_block_terminated(b0));

    builder.switch_to_block(b2);
    let trap2 = builder.emit(
        term_node(OpCode::Trap, UnwindTier::BoundedAbort, 0, 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    for (from, to) in [(b0, b1), (b0, b2), (b0, b1)] {
        builder.add_edge(from, to);
    }
    builder.set_idom(b1, b0);
    builder.set_idom(b2, b0);

    let (arena, node_map) = builder.finish_with_node_map(42, 3);
    assert!(arena.validate());
    assert_eq!(
        (
            arena.fn_def_id,
            arena.spine_epoch,
            arena.block_count(),
            arena.node_count()
        ),
        (42, 3, 3, 5)
    );
    assert_eq!(arena.ext_slice(ext_off, ext_len), Some(&[10, 20][..]));

    let (s0, s1, s2) = (
        arena.block(b0).expect("b0"),
        arena.block(b1).expect("b1"),
        arena.block(b2).expect("b2"),
    );
    assert_eq!((s0.node_start, s0.node_len), (0, 2));
    assert_eq!((s1.node_start, s1.node_len), (2, 2));
    assert_eq!((s2.node_start, s2.node_len), (4, 1));
    assert_eq!((s1.idom, s2.idom), (b0, b0));
    assert_eq!(
        arena.ext_slice(s0.succ_start, s0.succ_len),
        Some(&[b1.raw(), b2.raw()][..])
    );
    assert_eq!(
        arena.ext_slice(s1.pred_start, s1.pred_len),
        Some(&[b0.raw()][..])
    );
    assert_eq!(
        arena.ext_slice(s2.pred_start, s2.pred_len),
        Some(&[b0.raw()][..])
    );
    for (prov, expected) in [(cond, 0), (br0, 1), (v1, 2), (ret1, 3), (trap2, 4)] {
        assert_eq!(node_map[prov.index()], NodeId(expected));
    }
}
