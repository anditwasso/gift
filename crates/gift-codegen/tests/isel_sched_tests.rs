// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `isel_sched`.

use gift_codegen::isel_sched::*;
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockSpan, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

fn push_op(arena: &mut UpqFunctionArena, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    arena.push_node(
        UpqNode::new(op, meta, NodeFlags::EMPTY, a, b, c),
        TypeId::UNIT,
        DebugSpan::default(),
    )
}

fn push_bin(arena: &mut UpqFunctionArena, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
    push_op(arena, op, a.raw(), b.raw(), 0)
}

fn push_params<const N: usize>(arena: &mut UpqFunctionArena) -> [NodeId; N] {
    std::array::from_fn(|i| push_op(arena, OpCode::Param, i as u32, 0, 0))
}

fn push_const_int(arena: &mut UpqFunctionArena, imm: u64) -> NodeId {
    let node = UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY,
        imm,
        0,
    );
    arena.push_node(node, TypeId::UNIT, DebugSpan::default())
}

fn seal_block(arena: &mut UpqFunctionArena) {
    arena.push_block(BlockSpan::new(0, arena.nodes.len() as u32));
}

fn mi(origin: u32, writes: bool, op: MachineOp) -> MachineInst {
    let id = NodeId(origin);
    MachineInst::new(id, writes.then_some(id), op)
}

fn pos_of(order: &[usize], idx: usize) -> usize {
    order.iter().position(|&x| x == idx).unwrap()
}

fn assert_lea_fusion(fn_id: u32, mid_op: OpCode, swap_add: bool, cases: &[(u64, u8)]) {
    for &(imm, scale) in cases {
        let mut arena = UpqFunctionArena::new(u64::from(fn_id), 1);
        let [x, y] = push_params(&mut arena);
        let k = push_const_int(&mut arena, imm);
        let mid = push_bin(&mut arena, mid_op, x, k);
        let add = if swap_add {
            push_bin(&mut arena, OpCode::IAdd, y, mid)
        } else {
            push_bin(&mut arena, OpCode::IAdd, mid, y)
        };
        push_op(&mut arena, OpCode::Return, add.raw(), 0, 0);
        seal_block(&mut arena);

        let plan = select_instructions(&arena);
        assert_eq!(
            (
                plan.fused_patterns,
                plan.lea_fusions,
                plan.madd_fusions,
                plan.blocks.len()
            ),
            (1, 1, 0, 1)
        );
        let insts = &plan.blocks[0].insts;
        let lea = insts
            .iter()
            .find(|i| matches!(i.op, MachineOp::LeaScaled { .. }))
            .expect("LeaScaled");
        assert_eq!((lea.origin, lea.latency), (add, 1));
        assert_eq!(
            lea.op,
            MachineOp::LeaScaled {
                base: y,
                index: x,
                scale
            }
        );
        assert!(!insts.iter().any(|i| matches!(
            i.op,
            MachineOp::Mul { .. } | MachineOp::Shl { .. } | MachineOp::ConstInt { .. }
        )));
    }
}

#[test]
fn fuses_imul_scale_2_4_8_into_lea_scaled() {
    assert_lea_fusion(1, OpCode::IMul, false, &[(2, 2), (4, 4), (8, 8)]);
}

#[test]
fn fuses_shl_1_2_3_into_lea_scaled() {
    assert_lea_fusion(2, OpCode::Shl, true, &[(1, 2), (2, 4), (3, 8)]);
}

#[test]
fn fuses_imul_add_into_madd_and_respects_single_use() {
    let mut arena = UpqFunctionArena::new(3, 1);
    let [a, b, c] = push_params(&mut arena);
    let mul = push_bin(&mut arena, OpCode::IMul, a, b);
    let add = push_bin(&mut arena, OpCode::IAdd, mul, c);
    push_op(&mut arena, OpCode::Return, add.raw(), 0, 0);
    seal_block(&mut arena);

    let plan = select_instructions(&arena);
    assert_eq!(
        (plan.fused_patterns, plan.madd_fusions, plan.lea_fusions),
        (1, 1, 0)
    );
    let insts = &plan.blocks[0].insts;
    let madd = insts
        .iter()
        .find(|i| matches!(i.op, MachineOp::Madd { .. }))
        .expect("Madd");
    assert_eq!((madd.latency, &madd.op), (3, &MachineOp::Madd { a, b, c }));
    assert!(!insts.iter().any(|i| matches!(i.op, MachineOp::Mul { .. })));

    let mut multi = UpqFunctionArena::new(4, 1);
    let [a2, b2, c2] = push_params(&mut multi);
    let mul2 = push_bin(&mut multi, OpCode::IMul, a2, b2);
    let add1 = push_bin(&mut multi, OpCode::IAdd, mul2, c2);
    let add2 = push_bin(&mut multi, OpCode::IAdd, add1, mul2);
    push_op(&mut multi, OpCode::Return, add2.raw(), 0, 0);
    seal_block(&mut multi);

    let multi_plan = select_instructions(&multi);
    assert_eq!(multi_plan.fused_patterns, 0);
    assert!(
        multi_plan.blocks[0]
            .insts
            .iter()
            .any(|i| matches!(i.op, MachineOp::Mul { .. }))
    );
}

#[test]
fn critical_path_scheduler_hoists_high_latency_load_and_mul() {
    let (r0, r1, r2, r3) = (NodeId(0), NodeId(1), NodeId(2), NodeId(3));
    let (r10, r11, r12, r13) = (NodeId(10), NodeId(11), NodeId(12), NodeId(13));
    let insts = vec![
        mi(10, true, MachineOp::Add { lhs: r0, rhs: r1 }),
        mi(
            11,
            true,
            MachineOp::Load {
                addr: r2,
                offset: 0,
            },
        ),
        mi(12, true, MachineOp::Mul { lhs: r11, rhs: r3 }),
        mi(13, true, MachineOp::Add { lhs: r10, rhs: r12 }),
        mi(14, false, MachineOp::Return { value: Some(r13) }),
    ];

    let res = schedule_block_list(&insts);
    assert!(res.soundness_verified && verify_schedule_soundness(&insts, &res.order));
    assert_eq!(
        (res.heights, res.critical_path_cycles),
        (vec![3, 9, 5, 2, 1], 9)
    );
    assert_eq!((res.order[0], pos_of(&res.order, 4)), (1, 4));
    assert!(
        pos_of(&res.order, 1) < pos_of(&res.order, 2)
            && pos_of(&res.order, 2) < pos_of(&res.order, 3)
    );
    assert!(res.scheduled_cycles < res.original_cycles);
}

#[test]
fn scheduler_preserves_memory_raw_war_waw_and_detects_violations() {
    let (addr, v1, v2) = (NodeId(0), NodeId(1), NodeId(2));
    let insts = vec![
        mi(
            20,
            false,
            MachineOp::Store {
                addr,
                val: v1,
                offset: 0,
            },
        ),
        mi(10, true, MachineOp::Load { addr, offset: 0 }),
        mi(
            21,
            false,
            MachineOp::Store {
                addr,
                val: v2,
                offset: 0,
            },
        ),
        mi(12, true, MachineOp::Load { addr, offset: 0 }),
        mi(
            11,
            true,
            MachineOp::Div {
                lhs: v1,
                rhs: v2,
                signed: true,
            },
        ),
    ];

    let res = schedule_block_list(&insts);
    assert!(res.soundness_verified && verify_schedule_soundness(&insts, &res.order));
    assert_eq!(res.order[0], 4);
    assert!(pos_of(&res.order, 0) < pos_of(&res.order, 1));
    assert!(pos_of(&res.order, 1) < pos_of(&res.order, 2));
    assert!(pos_of(&res.order, 2) < pos_of(&res.order, 3));
    assert!(!verify_schedule_soundness(&insts, &[4, 1, 0, 2, 3]));
}

#[test]
fn end_to_end_select_and_schedule_deterministic() {
    let mut arena = UpqFunctionArena::new(42, 1);
    let [p0, p1, p2] = push_params(&mut arena);
    let c8 = push_const_int(&mut arena, 8);
    let scaled = push_bin(&mut arena, OpCode::IMul, p1, c8);
    let addr = push_bin(&mut arena, OpCode::IAdd, scaled, p0);
    let loaded = push_op(&mut arena, OpCode::Load, addr.raw(), 0, 0);
    let prod = push_bin(&mut arena, OpCode::IMul, loaded, p2);
    let res_val = push_bin(&mut arena, OpCode::IAdd, prod, p1);
    push_op(&mut arena, OpCode::Return, res_val.raw(), 0, 0);
    seal_block(&mut arena);

    let (plan_a, sched_a) = select_and_schedule(&arena);
    let (plan_b, sched_b) = select_and_schedule(&arena);
    assert_eq!((&plan_a, &sched_a), (&plan_b, &sched_b));
    assert_eq!(
        (
            plan_a.lea_fusions,
            plan_a.madd_fusions,
            plan_a.fused_patterns
        ),
        (1, 1, 2)
    );
    assert_eq!(sched_a.len(), 1);
    assert!(sched_a[0].soundness_verified);
}

#[test]
fn detects_compare_branch_fusion_deterministically() {
    let mut arena = UpqFunctionArena::new(100, 1);
    let [x, y] = push_params(&mut arena);
    let cmp = push_bin(&mut arena, OpCode::ICmp, x, y);
    let br = push_op(&mut arena, OpCode::Branch, cmp.raw(), 1, 2);
    seal_block(&mut arena);

    let first = detect_fusion_patterns(&arena);
    assert_eq!(first, detect_fusion_patterns(&arena));
    assert_eq!(first, vec![(cmp, br, FusionPattern::CompareBranch)]);

    let mut shared = UpqFunctionArena::new(101, 1);
    let [sx, sy] = push_params(&mut shared);
    let scmp = push_bin(&mut shared, OpCode::ICmp, sx, sy);
    let _sel = push_op(&mut shared, OpCode::Select, scmp.raw(), sx.raw(), sy.raw());
    let _sbr = push_op(&mut shared, OpCode::Branch, scmp.raw(), 1, 2);
    seal_block(&mut shared);
    assert!(detect_fusion_patterns(&shared).is_empty());
}

#[test]
fn detects_lea_add_imm_shift_add_and_mul_add_deterministically() {
    let mut arena = UpqFunctionArena::new(102, 1);
    let [x, y] = push_params(&mut arena);
    let c16 = push_const_int(&mut arena, 16);
    let c2 = push_const_int(&mut arena, 2);
    let add_imm = push_bin(&mut arena, OpCode::IAdd, x, c16);
    let sub_imm = push_bin(&mut arena, OpCode::ISub, add_imm, c16);
    let shl = push_bin(&mut arena, OpCode::Shl, y, c2);
    let shift_add = push_bin(&mut arena, OpCode::IAdd, sub_imm, shl);
    let mul = push_bin(&mut arena, OpCode::IMul, x, y);
    let mul_add = push_bin(&mut arena, OpCode::IAdd, mul, shift_add);
    push_op(&mut arena, OpCode::Return, mul_add.raw(), 0, 0);
    seal_block(&mut arena);

    let first = detect_fusion_patterns(&arena);
    assert_eq!(first, detect_fusion_patterns(&arena));
    assert_eq!(
        first,
        vec![
            (c16, add_imm, FusionPattern::LeaAddImm),
            (c16, sub_imm, FusionPattern::LeaAddImm),
            (shl, shift_add, FusionPattern::ShiftAdd),
            (mul, mul_add, FusionPattern::MulAdd),
        ]
    );
}

#[test]
fn target_latency_profiles_tune_critical_path_scheduler() {
    assert_eq!(
        TargetProfile::from_arch_name("x86_64"),
        Some(TargetProfile::X86_64)
    );
    assert_eq!(
        TargetProfile::from_arch_name("aarch64"),
        Some(TargetProfile::AArch64)
    );
    assert_eq!(
        TargetProfile::from_arch_name("riscv64"),
        Some(TargetProfile::RiscV64)
    );
    assert_eq!(TargetProfile::from_arch_name("unknown"), None);

    let (r0, r1, r2, r10, r11) = (NodeId(0), NodeId(1), NodeId(2), NodeId(10), NodeId(11));
    let insts = vec![
        mi(
            10,
            true,
            MachineOp::Madd {
                a: r0,
                b: r1,
                c: r2,
            },
        ),
        mi(
            11,
            true,
            MachineOp::Div {
                lhs: r10,
                rhs: r1,
                signed: true,
            },
        ),
        mi(
            12,
            true,
            MachineOp::Load {
                addr: r2,
                offset: 0,
            },
        ),
        mi(13, false, MachineOp::Return { value: Some(r11) }),
    ];

    let dag = build_dependency_dag(&insts);
    for (target, expected_h, expected_cp) in [
        (TargetProfile::AArch64, vec![14, 11, 5, 1], 14),
        (TargetProfile::X86_64, vec![19, 15, 5, 1], 19),
        (TargetProfile::RiscV64, vec![26, 21, 6, 1], 26),
    ] {
        assert_eq!(
            compute_critical_path_heights_for_target(&insts, &dag, target),
            expected_h
        );
        let res = schedule_block_list_for_target(&insts, target);
        assert!(res.soundness_verified && verify_schedule_soundness(&insts, &res.order));
        assert_eq!(res.critical_path_cycles, expected_cp);
    }

    let mut arena = UpqFunctionArena::new(103, 1);
    let [p0, p1] = push_params(&mut arena);
    let div = push_bin(&mut arena, OpCode::IDivS, p0, p1);
    push_op(&mut arena, OpCode::Return, div.raw(), 0, 0);
    seal_block(&mut arena);
    let (_plan, rv_sched) = select_and_schedule_for_target(&arena, TargetProfile::RiscV64);
    assert_eq!(rv_sched.len(), 1);
    assert!(rv_sched[0].soundness_verified);
    assert_eq!(rv_sched[0].critical_path_cycles, 23);
}
