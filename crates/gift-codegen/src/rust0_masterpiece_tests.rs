// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `rust0_masterpiece`.

use super::*;
use crate::rust0::{I64_MAX_128, I64_MIN_128, RUST_2024_KEYWORDS, sanitize_param_ident};
use gift_ir::module::{
    CfgBuilder, CmpPred, IrFnSig, IrTypeInfo, TY_BOOL, TY_I64, TY_UNIT, UpqModule,
};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};
use std::collections::{BTreeMap, BTreeSet};

const PURE: NodeFlags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
const TERM: NodeFlags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

fn new_module(name: &str) -> UpqModule {
    let mut m = UpqModule::new(name);
    m.intern_default_types();
    m
}
fn meta(enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    )
}
fn emit_i64(b: &mut CfgBuilder, v: u64) -> NodeId {
    b.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            PURE,
            v,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}
fn emit_inline(
    b: &mut CfgBuilder,
    op: OpCode,
    flags: NodeFlags,
    a: u32,
    x: u32,
    c: u32,
    ty: TypeId,
) -> NodeId {
    b.emit(
        UpqNode::new(op, meta(OperandEnc::Inline3), flags, a, x, c),
        ty,
        DebugSpan::DUMMY,
    )
}
fn emit_ext(
    b: &mut CfgBuilder,
    op: OpCode,
    flags: NodeFlags,
    a: u32,
    elems: &[u32],
    ty: TypeId,
) -> NodeId {
    let (off, len) = b.push_ext_operands(elems);
    b.emit(
        UpqNode::new(op, meta(OperandEnc::ExtSlice), flags, a, off, len),
        ty,
        DebugSpan::DUMMY,
    )
}
fn cert(id: NodeId, min: i128, max: i128, tag: &str) -> VerifiedRangeCert {
    VerifiedRangeCert {
        node_id: id.raw(),
        min,
        max,
        proof_cert_id: String::from(tag),
    }
}
fn assert_has(src: &str, needles: &[&str]) {
    for n in needles {
        assert!(src.contains(n), "missing: {n}");
    }
}
fn assert_lacks(src: &str, needles: &[&str]) {
    for n in needles {
        assert!(!src.contains(n), "unexpected: {n}");
    }
}

fn assert_masterpiece(src: &str) {
    let r = audit_rust0_masterpiece(src);
    assert!(r.violations.is_empty(), "{:?}", r.violations);
    assert_eq!(
        (r.rules_passed, r.score_bps),
        (MASTERPIECE_RULE_COUNT, MASTERPIECE_MAX_BPS)
    );
    assert!(r.is_masterpiece());
}

fn assert_ws_masterpiece(ws: &EjectedWorkspace) {
    assert!(verify_three_zone_acyclic_deps(ws));
    for rs in [
        "core_domain/src/lib.rs",
        "app_workflow/src/lib.rs",
        "host_runtime/src/main.rs",
    ] {
        assert_masterpiece(&ws.files[rs]);
    }
}

fn push_i64_fn(module: &mut UpqModule, name: &str, param_count: u16, arena: UpqFunctionArena) {
    assert!(arena.validate());
    module.fn_sigs.push(IrFnSig {
        fn_def_id: 1,
        name: String::from(name),
        param_count: u32::from(param_count),
        param_types: vec![TY_I64; usize::from(param_count)],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(arena);
    module.entry_fn_id = Some(1);
}

fn sample_module_with_add() -> (UpqModule, Vec<VerifiedRangeCert>) {
    let mut module = new_module("clearing_ledger");
    for (id, name, field_count, size_bytes, align_bytes) in [
        (10, "CentsUnit", 1, 8, 8),
        (11, "LedgerEntry", 4, 24, 8),
        (12, "LedgerDesign", 2, 64, 64),
    ] {
        module.types.push(IrTypeInfo {
            id: TypeId(id),
            name: String::from(name),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count,
            size_bytes,
            align_bytes,
        });
    }
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    let (c0, c1) = (emit_i64(&mut b, 100), emit_i64(&mut b, 250));
    let sum = emit_inline(&mut b, OpCode::IAdd, PURE, c0.raw(), c1.raw(), 0, TY_I64);
    b.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            TERM,
            sum.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    push_i64_fn(&mut module, "settle_pair", 0, b.finish(1, 1));
    (
        module,
        vec![
            cert(c0, 0, 1_000_000, "W2-ADD-001"),
            cert(c1, 0, 1_000_000, "W2-ADD-001"),
        ],
    )
}

#[path = "rust0_masterpiece_part1_tests.rs"]
mod part1;
#[path = "rust0_masterpiece_part2_tests.rs"]
mod part2;
#[path = "rust0_masterpiece_part3_tests.rs"]
mod part3;
