// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `upq` (part 2: SoA arena construction and lookups).

use super::*;

#[test]
fn arena_soa_construction_and_roundtrip_lookups() {
    let mut arena = UpqFunctionArena::new(1001, 7);
    let mk = |op, mult, flags, a, b| {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                mult,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(flags),
            a,
            b,
            0,
        )
    };
    let sp = |a, b| DebugSpan::new(a, b).expect("valid span");

    let p0 = arena.push_node(
        mk(OpCode::Param, MultGrade::Linear, NodeFlags::IS_PURE, 0, 0),
        TypeId(1),
        sp(0, 5),
    );
    let c0 = arena.push_node(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            42,
            0,
        ),
        TypeId(1),
        sp(6, 8),
    );
    let add = arena.push_node(
        mk(
            OpCode::IAdd,
            MultGrade::Affine,
            NodeFlags::IS_PURE | NodeFlags::IS_COMMUTATIVE | NodeFlags::IS_ASSOCIATIVE,
            p0.raw(),
            c0.raw(),
        ),
        TypeId(1),
        sp(9, 15),
    );
    let (ext_off, ext_len) = arena.push_ext_operands(&[p0.raw(), c0.raw(), add.raw()]);
    assert_eq!(arena.ext_slice(ext_off, ext_len), Some(&[0, 1, 2][..]));

    let ret = arena.push_node(
        mk(
            OpCode::Return,
            MultGrade::Zero,
            NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED,
            add.raw(),
            0,
        ),
        TypeId::UNIT,
        sp(16, 24),
    );

    let b0 = arena.push_block(BlockSpan::new(0, 4));
    assert_eq!(b0, BlockId(0));
    assert_eq!(arena.block_nodes(b0).map(<[UpqNode]>::len), Some(4));
    assert_eq!(arena.node_type(add), Some(TypeId(1)));
    assert_eq!(arena.node_span(ret), DebugSpan::new(16, 24));
    assert_eq!(arena.span_by_id(SpanId(3)), DebugSpan::new(16, 24));

    assert!(arena.quant_weight(add).is_none());
    assert!(arena.res_cons(add).is_none());
    assert!(arena.proof_obl(add).is_none());
    assert!(arena.unwind_edge(ret).is_none());
    assert!(arena.cov_hook(ret).is_none());

    assert!(arena.attach_quant_weight(QuantWeight {
        node: add,
        latency_cycles: 1,
        code_size: 4,
        alloc_delta: 0
    }));
    assert!(arena.attach_res_cons(ResCons {
        node: add,
        frac_num: 1,
        frac_den: 2,
        potential_degree: 1,
        mult_budget: 1,
        cost_coeff: 3,
        flags: 0
    }));
    assert!(arena.attach_proof_obl(ProofObl {
        node: add,
        obl_kind: 2,
        zone: ZoneTag::ZoneA as u16,
        formula_hash: 0xDEAD_BEEF_CAFE_BABE,
        rlimit_budget: 10_000
    }));
    assert!(arena.attach_unwind_edge(UnwindEdge {
        node: ret,
        target_block: b0,
        handler_node: NodeId::NONE,
        tier_and_flags: UnwindTier::TypedErr as u32
    }));
    assert!(arena.attach_cov_hook(CovHook {
        node: ret,
        counter_id: 99,
        span_id: SpanId(3)
    }));

    assert_eq!(arena.quant_weight(add).map(|w| w.latency_cycles), Some(1));
    assert_eq!(
        arena.res_cons(add).map(|r| (r.frac_num, r.frac_den)),
        Some((1, 2))
    );
    assert_eq!(
        arena.proof_obl(add).map(|p| p.formula_hash),
        Some(0xDEAD_BEEF_CAFE_BABE)
    );
    assert_eq!(arena.unwind_edge(ret).map(|u| u.target_block), Some(b0));
    assert_eq!(arena.cov_hook(ret).map(|c| c.counter_id), Some(99));

    assert!(!arena.attach_quant_weight(QuantWeight {
        node: NodeId::NONE,
        ..QuantWeight::default()
    }));
    assert!(arena.node(NodeId::NONE).is_none());
    assert!(arena.validate());
    assert_eq!(arena.hot_working_set_bytes(), 124);
}
