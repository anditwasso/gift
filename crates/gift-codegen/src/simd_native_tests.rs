// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `simd_native`.

use super::*;
use gift_ir::polyhedral_vec::plan_slp_vectorization;
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockSpan, MultGrade, NodeFlags, NodeMeta, OperandEnc, TypeId, UnwindTier, UpqFunctionArena,
    UpqNode, ZoneTag,
};

fn pure_node(op: OpCode, op0: u32, op1: u32) -> UpqNode {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    UpqNode::new(
        op,
        meta,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        op0,
        op1,
        NodeId::NONE.raw(),
    )
}

fn read_le_u32_words(bytes: &[u8]) -> Vec<u32> {
    let (chunks, rem) = bytes.as_chunks::<4>();
    assert!(rem.is_empty());
    chunks.iter().map(|&c| u32::from_le_bytes(c)).collect()
}

#[test]
fn test_x86_avx2_vex_2byte_and_3byte_exact_bytes() {
    type AvxCase = (
        fn(&mut X86SimdAsm, YmmReg, YmmReg, YmmReg),
        (u8, u8, u8),
        &'static [u8],
    );
    let cases: [AvxCase; 5] = [
        (X86SimdAsm::vpaddq, (0, 1, 2), &[0xC5, 0xF5, 0xD4, 0xC2]),
        (
            X86SimdAsm::vpaddq,
            (8, 9, 10),
            &[0xC4, 0x41, 0x35, 0xD4, 0xC2],
        ),
        (X86SimdAsm::vpsubq, (3, 4, 5), &[0xC5, 0xDD, 0xFB, 0xDD]),
        (X86SimdAsm::vpaddd, (0, 1, 2), &[0xC5, 0xF5, 0xFE, 0xC2]),
        (
            X86SimdAsm::vpmulld,
            (0, 1, 2),
            &[0xC4, 0xE2, 0x75, 0x40, 0xC2],
        ),
    ];
    for (emit, (d, s1, s2), want) in cases {
        let mut asm = X86SimdAsm::new();
        emit(&mut asm, YmmReg(d), YmmReg(s1), YmmReg(s2));
        assert_eq!(asm.as_bytes(), want);
    }
    let mut bit = X86SimdAsm::new();
    bit.vpand(YmmReg(0), YmmReg(1), YmmReg(2));
    bit.vpor(YmmReg(0), YmmReg(1), YmmReg(2));
    bit.vpxor(YmmReg(0), YmmReg(1), YmmReg(2));
    assert_eq!(
        bit.as_bytes(),
        &[
            0xC5, 0xF5, 0xDB, 0xC2, 0xC5, 0xF5, 0xEB, 0xC2, 0xC5, 0xF5, 0xEF, 0xC2
        ]
    );
}

#[test]
fn test_x86_avx2_vmovdqu_and_vzeroupper() {
    let mut asm = X86SimdAsm::new();
    asm.vmovdqu_load(YmmReg(0), Reg::Rdi, 0);
    asm.vmovdqu_load(YmmReg(1), Reg::Rsp, 32);
    asm.vmovdqu_store(Reg::Rdi, 0, YmmReg(0));
    asm.vzeroupper();
    assert_eq!(
        asm.as_bytes(),
        &[
            0xC5, 0xFE, 0x6F, 0x07, 0xC5, 0xFE, 0x6F, 0x4C, 0x24, 0x20, 0xC5, 0xFE, 0x7F, 0x07,
            0xC5, 0xF8, 0x77
        ]
    );
}

#[test]
fn test_x86_sse2_fallback_exact_bytes() {
    let mut asm = X86SimdAsm::new();
    asm.paddq(XmmReg(0), XmmReg(1));
    asm.paddq(XmmReg(8), XmmReg(9));
    asm.psubq(XmmReg(2), XmmReg(3));
    asm.pand(XmmReg(0), XmmReg(1));
    asm.por(XmmReg(0), XmmReg(1));
    asm.pxor(XmmReg(0), XmmReg(0));
    assert_eq!(
        asm.as_bytes(),
        &[
            0x66, 0x0F, 0xD4, 0xC1, 0x66, 0x45, 0x0F, 0xD4, 0xC1, 0x66, 0x0F, 0xFB, 0xD3, 0x66,
            0x0F, 0xDB, 0xC1, 0x66, 0x0F, 0xEB, 0xC1, 0x66, 0x0F, 0xEF, 0xC0,
        ]
    );
}

#[test]
fn test_a64_neon_exact_32bit_instruction_words() {
    let mut asm = A64NeonAsm::new();
    asm.add_2d(VReg(0), VReg(0), VReg(0));
    asm.add_2d(VReg(2), VReg(1), VReg(3));
    asm.sub_2d(VReg(0), VReg(0), VReg(0));
    asm.add_4s(VReg(0), VReg(0), VReg(0));
    asm.sub_4s(VReg(0), VReg(0), VReg(0));
    asm.mul_4s(VReg(4), VReg(5), VReg(6));
    asm.and_16b(VReg(0), VReg(0), VReg(0));
    asm.orr_16b(VReg(0), VReg(0), VReg(0));
    asm.eor_16b(VReg(0), VReg(0), VReg(0));
    asm.ld1_2d(VReg(7), 1);
    asm.st1_2d(VReg(7), 2);
    assert_eq!(
        read_le_u32_words(asm.as_bytes()),
        vec![
            0x4EE0_8400,
            0x4EE3_8422,
            0x6EE0_8400,
            0x4EA0_8400,
            0x6EA0_8400,
            0x4EA6_9CA4,
            0x4E20_1C00,
            0x4EA0_1C00,
            0x6E20_1C00,
            0x4C40_7C27,
            0x4C00_7C47,
        ]
    );
}

#[test]
fn test_end_to_end_slp_vectorization_to_avx2_and_neon() {
    let mut arena = UpqFunctionArena::new(42, 1);
    let (ty, span) = (TypeId(1), DebugSpan::default());
    let a: Vec<NodeId> = (0..4u32)
        .map(|i| arena.push_node(pure_node(OpCode::Param, i, NodeId::NONE.raw()), ty, span))
        .collect();
    let b: Vec<NodeId> = (4..8u32)
        .map(|i| arena.push_node(pure_node(OpCode::Param, i, NodeId::NONE.raw()), ty, span))
        .collect();
    let sums: Vec<NodeId> = (0..4)
        .map(|k| arena.push_node(pure_node(OpCode::IAdd, a[k].raw(), b[k].raw()), ty, span))
        .collect();
    for (&s, &av) in sums.iter().zip(&a) {
        arena.push_node(pure_node(OpCode::IMul, s.raw(), av.raw()), ty, span);
    }
    arena.push_block(BlockSpan::new(
        0,
        u32::try_from(arena.node_count()).expect("fits in u32"),
    ));

    let packs = plan_slp_vectorization(&arena);
    assert_eq!(packs.len(), 2);
    assert_eq!(
        (packs[0].scalar_op, packs[0].width),
        (OpCode::IAdd, SlpWidth::W4)
    );
    assert_eq!(
        (packs[1].scalar_op, packs[1].width),
        (OpCode::IMul, SlpWidth::W4)
    );

    let x86 = emit_slp_packs_x86_avx2(&packs);
    assert_eq!(
        (x86.len(), x86[0], x86[2], x86[4], x86[7]),
        (12, 0xC5, 0xD4, 0xC4, 0x40)
    );
    assert_eq!(&x86[9..12], &[0xC5, 0xF8, 0x77]);

    let neon = emit_slp_packs_a64_neon(&packs);
    assert_eq!(
        read_le_u32_words(&neon),
        vec![
            0x4EE0_8400 | (2 << 16) | 4,
            0x4EE0_8400 | (3 << 16) | (1 << 5) | 5,
            0x4EA0_9C00 | (4 << 5) | 6,
            0x4EA0_9C00 | (1 << 16) | (5 << 5) | 7,
        ]
    );
    assert_eq!(x86, emit_slp_packs_x86_avx2(&packs));
    assert_eq!(neon, emit_slp_packs_a64_neon(&packs));
}

#[test]
fn test_end_to_end_slp_width_two_lowering() {
    let mut arena = UpqFunctionArena::new(43, 1);
    let (ty, span) = (TypeId(1), DebugSpan::default());
    let p: Vec<NodeId> = (0..4u32)
        .map(|i| arena.push_node(pure_node(OpCode::Param, i, NodeId::NONE.raw()), ty, span))
        .collect();
    arena.push_node(pure_node(OpCode::IMul, p[0].raw(), p[2].raw()), ty, span);
    arena.push_node(pure_node(OpCode::IMul, p[1].raw(), p[3].raw()), ty, span);
    arena.push_block(BlockSpan::new(
        0,
        u32::try_from(arena.node_count()).expect("fits in u32"),
    ));

    let packs = plan_slp_vectorization(&arena);
    assert_eq!(
        (packs.len(), packs[0].width, packs[0].scalar_op),
        (1, SlpWidth::W2, OpCode::IMul)
    );
    assert_eq!(
        emit_slp_packs_x86_avx2(&packs),
        &[0x66, 0x0F, 0x38, 0x40, 0xD1]
    );
    assert_eq!(
        read_le_u32_words(&emit_slp_packs_a64_neon(&packs)),
        vec![0x4EA0_9C00 | (1 << 16) | 2]
    );
}
