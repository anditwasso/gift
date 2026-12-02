// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `persisted_cps_emit`.

use std::collections::BTreeSet;

use gift_codegen::persisted_cps_emit::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

fn emit_raw(
    b: &mut CfgBuilder,
    op: OpCode,
    enc: OperandEnc,
    flags: NodeFlags,
    args: [u32; 3],
    ty: TypeId,
) -> NodeId {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    );
    b.emit(
        UpqNode::new(op, meta, flags, args[0], args[1], args[2]),
        ty,
        DebugSpan::DUMMY,
    )
}

fn emit_n(b: &mut CfgBuilder, op: OpCode, args: [u32; 3], ty: TypeId) -> NodeId {
    emit_raw(b, op, OperandEnc::Inline3, NodeFlags::EMPTY, args, ty)
}

fn emit_imm(b: &mut CfgBuilder, op: OpCode, a: u32, ty: TypeId) -> NodeId {
    emit_raw(b, op, OperandEnc::Imm64, NodeFlags::EMPTY, [a, 0, 0], ty)
}

fn new_entry_builder() -> CfgBuilder {
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    b
}

fn build_minimization_arena() -> (UpqFunctionArena, NodeId, NodeId, NodeId, NodeId) {
    let mut b = new_entry_builder();
    let p0 = emit_n(&mut b, OpCode::Param, [0, 0, 0], TY_I64);
    let flag = emit_n(&mut b, OpCode::ConstBool, [1, 0, 0], TY_BOOL);
    let c10 = emit_imm(&mut b, OpCode::ConstInt, 10, TY_I64);
    let pre_sum = emit_n(&mut b, OpCode::IAdd, [p0.raw(), c10.raw(), 0], TY_I64);
    let eff = emit_n(
        &mut b,
        OpCode::EffPerform,
        [7, pre_sum.raw(), NodeId::NONE.raw()],
        TY_I64,
    );
    let after_add = emit_n(&mut b, OpCode::IAdd, [p0.raw(), eff.raw(), 0], TY_I64);
    let sel = emit_n(
        &mut b,
        OpCode::Select,
        [flag.raw(), after_add.raw(), p0.raw()],
        TY_I64,
    );
    let _ = emit_n(&mut b, OpCode::Return, [sel.raw(), 0, 0], TY_UNIT);
    (b.finish(100, 1), p0, flag, pre_sum, after_add)
}

#[test]
fn live_across_yield_minimizes_frame_and_elides_dead_temporaries() {
    let (arena, p0, flag, pre_sum, after_add) = build_minimization_arena();
    let frame = analyze_live_across_yield(&arena, &CpsEmitConfig::new("order_workflow", 1))
        .expect("analysis should succeed");
    assert!(frame.liveness_converged);
    assert_eq!(frame.suspension_points.len(), 1);
    assert_eq!(
        frame.suspension_points[0].kind,
        SuspensionKind::EffectPerform
    );

    let live_ids: BTreeSet<NodeId> = frame.live_fields.iter().map(|f| f.node_id).collect();
    assert!(live_ids.contains(&p0), "p0 must be live across EffPerform");
    assert!(
        live_ids.contains(&flag),
        "flag must be live across EffPerform"
    );
    assert!(
        !live_ids.contains(&pre_sum),
        "pre_sum dies at EffPerform and must be elided from frame"
    );
    assert!(
        !live_ids.contains(&after_add),
        "after_add is defined after EffPerform and must be elided"
    );
    assert_eq!(frame.live_fields.len(), 2);
    assert!(frame.elided_local_count >= 3);
    assert_eq!(frame.internal_padding_bytes, 0);
    assert_eq!(frame.struct_size_bytes & 7, 0);
}

#[test]
fn natural_alignment_descending_zero_internal_padding_layout() {
    let (ty_u16, ty_u32) = (TypeId(100), TypeId(101));
    let mut b = new_entry_builder();
    let v_bool = emit_n(&mut b, OpCode::Param, [0, 0, 0], TY_BOOL);
    let v_u16 = emit_n(&mut b, OpCode::Param, [1, 0, 0], ty_u16);
    let v_u32 = emit_n(&mut b, OpCode::Param, [2, 0, 0], ty_u32);
    let v_i64 = emit_n(&mut b, OpCode::Param, [3, 0, 0], TY_I64);
    let _ = emit_n(&mut b, OpCode::EpochBarrier, [0, 0, 0], TY_UNIT);
    let u1 = emit_n(
        &mut b,
        OpCode::Select,
        [v_bool.raw(), v_u16.raw(), v_u32.raw()],
        TY_I64,
    );
    let u2 = emit_n(&mut b, OpCode::IAdd, [u1.raw(), v_i64.raw(), 0], TY_I64);
    let _ = emit_n(&mut b, OpCode::Return, [u2.raw(), 0, 0], TY_UNIT);

    let mut cfg = CpsEmitConfig::new("align_check", 2);
    cfg.type_overrides.insert(ty_u16, CpsFieldType::U16);
    cfg.type_overrides.insert(ty_u32, CpsFieldType::U32);

    let artifact = emit_persisted_cps_rust(&b.finish(200, 1), &cfg).expect("emit should succeed");
    let aligns: Vec<u32> = artifact
        .frame
        .live_fields
        .iter()
        .map(|f| f.align_bytes)
        .collect();
    assert_eq!(aligns, vec![8, 4, 2, 1]);
    assert_eq!(artifact.frame.internal_padding_bytes, 0);
    assert_eq!(artifact.frame.struct_size_bytes, 32);
    assert_eq!(artifact.frame.explicit_tail_pad_bytes, 5);
    assert!(artifact.rust_source.contains("pub _pad: [u8; 5],"));
    assert!(
        artifact
            .rust_source
            .contains("assert!(core::mem::size_of::<AlignCheckCpsState>() == 32);")
    );
}

#[test]
fn detects_all_three_suspension_kinds_and_ignores_pure_calls() {
    let mut b = new_entry_builder();
    let p0 = emit_n(&mut b, OpCode::Param, [0, 0, 0], TY_I64);
    let sync_call = emit_raw(
        &mut b,
        OpCode::Call,
        OperandEnc::Inline3,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        [10, p0.raw(), NodeId::NONE.raw()],
        TY_I64,
    );
    let eff = emit_n(
        &mut b,
        OpCode::EffPerform,
        [1, sync_call.raw(), NodeId::NONE.raw()],
        TY_I64,
    );
    let _ = emit_n(&mut b, OpCode::EpochBarrier, [0, 0, 0], TY_UNIT);
    let async_call = emit_n(
        &mut b,
        OpCode::Call,
        [42, eff.raw(), NodeId::NONE.raw()],
        TY_I64,
    );
    let out = emit_n(
        &mut b,
        OpCode::IAdd,
        [p0.raw(), async_call.raw(), 0],
        TY_I64,
    );
    let _ = emit_n(&mut b, OpCode::Return, [out.raw(), 0, 0], TY_UNIT);

    let mut cfg = CpsEmitConfig::new("multi_yield_port", 3);
    cfg.effectful_call_targets.insert(42);
    let frame =
        analyze_live_across_yield(&b.finish(300, 1), &cfg).expect("analysis should succeed");
    assert_eq!(frame.suspension_points.len(), 3);
    assert_eq!(
        frame.suspension_points[0].kind,
        SuspensionKind::EffectPerform
    );
    assert_eq!(
        frame.suspension_points[1].kind,
        SuspensionKind::EpochBarrier
    );
    assert_eq!(
        frame.suspension_points[2].kind,
        SuspensionKind::EffectfulCall { target_sym: 42 }
    );
}

#[test]
fn emitted_rust_is_no_std_safe_balanced_and_free_of_forbidden_tokens() {
    let (arena, _, _, _, _) = build_minimization_arena();
    let artifact = emit_persisted_cps_rust(&arena, &CpsEmitConfig::new("payment_saga", 7))
        .expect("emit should succeed");
    let src = &artifact.rust_source;

    assert_eq!(artifact.struct_name, "PaymentSagaCpsState");
    assert!(src.starts_with("#![no_std]\n#![forbid(unsafe_code)]\n"));
    for needle in [
        "#[repr(C)]",
        "pub struct PaymentSagaCpsState",
        "b\"GFCPS1\\0\\0\"",
        "pub const CPS_SCHEMA_EPOCH: u64 = 7;",
        "pub fn encode_checkpoint(&self, out: &mut [u8]) -> Result<usize, CpsCodecError>",
        "pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, CpsCodecError>",
        "pub fn migrate_epoch_v1_to_v2(old: &Self, target_epoch: u64) -> Result<Self, CpsCodecError>",
        "pub fn step(&mut self, resume_input: i64) -> CpsStepOutcome",
        "CpsStepOutcome::Yielded",
        "CpsStepOutcome::Completed",
        "CpsStepOutcome::Faulted",
    ] {
        assert!(src.contains(needle), "missing expected token: {needle}");
    }
    assert!(
        check_balanced_delimiters(src),
        "emitted Rust source must have strictly balanced delimiters"
    );

    let body = src.replace("#![forbid(unsafe_code)]", "");
    for forbidden in [
        "unsafe",
        "HashMap",
        "HashSet",
        "RandomState",
        concat!("#[", "allow("),
        concat!("#![", "allow("),
    ] {
        assert!(!body.contains(forbidden), "forbidden token: {forbidden}");
    }
}

#[test]
fn emitted_checkpoint_format_is_strictly_deterministic() {
    let (arena, _, _, _, _) = build_minimization_arena();
    let cfg = CpsEmitConfig::new("deterministic_actor", 11);
    let a1 = emit_persisted_cps_rust(&arena, &cfg).expect("first emit should succeed");
    let a2 = emit_persisted_cps_rust(&arena, &cfg).expect("second emit should succeed");
    assert_eq!(a1.frame, a2.frame);
    assert_eq!(a1.rust_source, a2.rust_source);
    assert_eq!(a1.wire_checksum_spec, "CRC32-IEEE-0xEDB88320");
}

#[test]
fn crc32_ieee_matches_standard_check_vector() {
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32_ieee(b""), 0x0000_0000);
}

#[test]
fn zero_suspension_and_fail_closed_error_paths() {
    let empty = UpqFunctionArena::new(1, 1);
    assert_eq!(
        emit_persisted_cps_rust(&empty, &CpsEmitConfig::new("valid_fn", 1)),
        Err(PersistedCpsEmitError::EmptyArena)
    );

    let mut b = new_entry_builder();
    let c = emit_imm(&mut b, OpCode::ConstInt, 5, TY_I64);
    let _ = emit_n(&mut b, OpCode::Return, [c.raw(), 0, 0], TY_UNIT);
    let pure_arena = b.finish(400, 1);

    assert_eq!(
        emit_persisted_cps_rust(&pure_arena, &CpsEmitConfig::new("___", 1)),
        Err(PersistedCpsEmitError::EmptyFunctionName)
    );

    let artifact = emit_persisted_cps_rust(&pure_arena, &CpsEmitConfig::new("gen", 1))
        .expect("emit should succeed");
    assert_eq!(artifact.struct_name, "GenFnCpsState");
    assert!(artifact.frame.suspension_points.is_empty());
    assert!(artifact.frame.live_fields.is_empty());
    assert_eq!(artifact.frame.struct_size_bytes, 16);
    assert_eq!(
        artifact.frame.wire_size_bytes,
        CPS_HEADER_BYTES + CPS_CHECKSUM_BYTES
    );
    assert!(check_balanced_delimiters(&artifact.rust_source));
}
