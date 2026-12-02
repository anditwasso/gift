// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `spirv_emit` (part 1: helpers, arithmetic, and validator checks).

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, TypeId, UnwindTier, UpqNode, ZoneTag};

pub(super) fn meta(enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    )
}

pub(super) fn single_block_cfg() -> CfgBuilder {
    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    cfg
}

pub(super) fn emit_i64(cfg: &mut CfgBuilder, val: i64) -> NodeId {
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

pub(super) fn emit_op(
    cfg: &mut CfgBuilder,
    op: OpCode,
    ty: TypeId,
    flags: NodeFlags,
    ops: [u32; 3],
) -> NodeId {
    cfg.emit(
        UpqNode::new(op, meta(OperandEnc::Inline3), flags, ops[0], ops[1], ops[2]),
        ty,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, ty: TypeId, ops: [u32; 3]) -> NodeId {
    emit_op(cfg, op, ty, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), ops)
}

pub(super) fn emit_term(cfg: &mut CfgBuilder, op: OpCode, ops: [u32; 3]) -> NodeId {
    emit_op(
        cfg,
        op,
        TY_UNIT,
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
        ops,
    )
}

pub(super) fn module_with_sigs(name: &str, entry_id: u64, sigs: &[(u64, &str, u32)]) -> UpqModule {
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

pub(super) fn decode_words(bytes: &[u8]) -> Vec<u32> {
    let (chunks, rem) = bytes.as_chunks::<4>();
    assert!(rem.is_empty());
    chunks.iter().map(|c| u32::from_le_bytes(*c)).collect()
}

pub(super) fn collect_opcodes(words: &[u32]) -> Vec<u16> {
    let (mut ops, mut pc) = (Vec::new(), 5usize);
    while pc < words.len() {
        ops.push((words[pc] & 0xFFFF) as u16);
        pc += (words[pc] >> 16) as usize;
    }
    ops
}

#[test]
fn compiles_arithmetic_bitwise_and_validates_roundtrip() {
    let fn_id = 1u64;
    let mut module = module_with_sigs("arith_spirv", fn_id, &[(fn_id, "main", 0)]);
    let mut cfg = single_block_cfg();
    let (c10, c3) = (emit_i64(&mut cfg, 10), emit_i64(&mut cfg, 3));
    let mut acc = c10;
    for (op, rhs) in [
        (OpCode::IAdd, c3),
        (OpCode::IMul, c3),
        (OpCode::Shl, c3),
        (OpCode::IDivS, c10),
        (OpCode::IRemS, c3),
        (OpCode::BitXor, c10),
    ] {
        acc = emit_pure(&mut cfg, op, TY_I64, [acc.raw(), rhs.raw(), 0]);
    }
    emit_term(&mut cfg, OpCode::Return, [acc.raw(), 0, 0]);
    module.functions.push(cfg.finish(fn_id, 1));

    let spv = compile_module_spirv(&module).expect("SPIR-V compile should succeed");
    let info = validate_spirv_binary(&spv).expect("SPIR-V validation should succeed");
    assert_eq!(info.version, SPIRV_VERSION_1_6);
    assert_eq!(info.generator_id, SPIRV_GENERATOR_GIFT);
    assert_eq!(info.entry_point_count, 1);
    assert_eq!(info.function_count, 2);
    assert_eq!(info.capabilities, vec![CAPABILITY_SHADER, CAPABILITY_INT64]);

    let words = decode_words(&spv);
    assert_eq!(
        words[..5],
        [
            SPIRV_MAGIC,
            SPIRV_VERSION_1_6,
            SPIRV_GENERATOR_GIFT,
            info.bound,
            0
        ]
    );
    let ops = collect_opcodes(&words);
    for expected in [
        OP_I_ADD,
        OP_I_MUL,
        OP_SHIFT_LEFT_LOGICAL,
        OP_S_DIV,
        OP_S_REM,
        OP_BITWISE_XOR,
        OP_RETURN_VALUE,
        OP_RETURN,
    ] {
        assert!(ops.contains(&expected));
    }
}

#[test]
fn validator_detects_tampered_magic_alignment_truncation_and_unbalanced_fn() {
    let fn_id = 1u64;
    let mut module = module_with_sigs("tamper_test", fn_id, &[(fn_id, "main", 0)]);
    let mut cfg = single_block_cfg();
    let c7 = emit_i64(&mut cfg, 7);
    emit_term(&mut cfg, OpCode::Return, [c7.raw(), 0, 0]);
    module.functions.push(cfg.finish(fn_id, 1));

    let valid = compile_module_spirv(&module).expect("baseline compile should succeed");
    assert!(validate_spirv_binary(&valid).is_ok());

    let mut bad_magic = valid.clone();
    bad_magic[0] ^= 0xFF;
    assert!(matches!(
        validate_spirv_binary(&bad_magic),
        Err(SpirvEmitError::InvalidMagic { .. })
    ));
    assert!(matches!(
        validate_spirv_binary(&valid[..valid.len() - 1]),
        Err(SpirvEmitError::UnalignedBinary { .. })
    ));
    assert!(matches!(
        validate_spirv_binary(&valid[..12]),
        Err(SpirvEmitError::TruncatedHeader { .. })
    ));
    assert!(matches!(
        validate_spirv_binary(&valid[..valid.len() - 8]),
        Err(SpirvEmitError::TruncatedInstruction { .. } | SpirvEmitError::UnbalancedFunction { .. })
    ));
    assert!(matches!(
        validate_spirv_binary(&valid[..valid.len() - 4]),
        Err(SpirvEmitError::UnbalancedFunction { .. })
    ));

    let mut inflated = valid.clone();
    let last_word_start = inflated.len() - 4;
    inflated[last_word_start..]
        .copy_from_slice(&((99u32 << 16) | u32::from(OP_FUNCTION_END)).to_le_bytes());
    assert!(matches!(
        validate_spirv_binary(&inflated),
        Err(SpirvEmitError::TruncatedInstruction { .. })
    ));
}
