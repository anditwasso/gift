// SPDX-License-Identifier: MPL-2.0
//! Soundness tests for `gift-mem` (Track R6-T01):
//! definite assignment, structural `IrTypeInfo.is_linear` single-consumption,
//! Zone A 16 KiB stack bound, cross-block NLL `DropReuse -> CowFallback`,
//! and deterministic `check_upq_module_mem` ordering.

#![forbid(unsafe_code)]

use gift_ir::diag::{DiagCode, DiagSeverity};
use gift_ir::module::{CfgBuilder, IrFnSig, IrTypeInfo, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockSpan, MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};
use gift_mem::{
    PerceusReuseKind, ZONE_A_MAX_STACK_BYTES, check_upq_function_mem, check_upq_module_mem,
};

fn make_sig(id: u64, name: &str, zone: ZoneTag) -> IrFnSig {
    IrFnSig {
        fn_def_id: id,
        name: String::from(name),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_UNIT,
        zone,
        forbid_cow_clone: zone == ZoneTag::ZoneA,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

fn make_node(zone: ZoneTag, op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
    let meta = NodeMeta::pack(
        zone,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    UpqNode::new(op, meta, NodeFlags::EMPTY, a, b, c)
}

fn linear_type(id: u32, name: &str) -> IrTypeInfo {
    IrTypeInfo {
        id: TypeId(id),
        name: String::from(name),
        is_copy: false,
        is_linear: true,
        is_secret: false,
        field_count: 0,
        size_bytes: 8,
        align_bytes: 8,
    }
}

fn sized_type(id: u32, name: &str, size_bytes: u32) -> IrTypeInfo {
    IrTypeInfo {
        id: TypeId(id),
        name: String::from(name),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 0,
        size_bytes,
        align_bytes: 8,
    }
}

fn build_single_block(
    id: u64,
    zone: ZoneTag,
    ops: &[(OpCode, (u32, u32, u32), TypeId)],
) -> UpqFunctionArena {
    let mut arena = UpqFunctionArena::new(id, 1);
    for (idx, &(op, (a, b, c), ty)) in ops.iter().enumerate() {
        let off = (idx as u32) * 5;
        let span = DebugSpan::new(off, off + 4).unwrap_or(DebugSpan::DUMMY);
        arena.push_node(make_node(zone, op, a, b, c), ty, span);
    }
    arena.push_block(BlockSpan::new(0, ops.len() as u32));
    arena
}

#[test]
fn unassigned_stack_slot_read_before_store_fails_and_after_store_passes() {
    let mut module = UpqModule::new("unassigned_bind_mod");
    module.intern_default_types();

    // Read before Store -> EMemLinearSplitState
    let sig_bad = make_sig(1, "read_uninit", ZoneTag::ZoneA);
    let arena_bad = build_single_block(
        1,
        ZoneTag::ZoneA,
        &[
            (OpCode::StackSlot, (0, 0, 0), TY_I64),
            (OpCode::Load, (0, 0, 0), TY_I64),
        ],
    );
    let rep_bad = check_upq_function_mem(&arena_bad, &sig_bad, &module.types);
    assert!(!rep_bad.is_ok());
    assert!(
        rep_bad
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearSplitState && d.severity == DiagSeverity::Error)
    );

    // Store then Load -> Ok
    let sig_ok = make_sig(2, "read_after_store", ZoneTag::ZoneA);
    let arena_ok = build_single_block(
        2,
        ZoneTag::ZoneA,
        &[
            (OpCode::StackSlot, (0, 0, 0), TY_I64),
            (OpCode::ConstInt, (99, 0, 0), TY_I64),
            (OpCode::Store, (0, 1, 0), TY_UNIT),
            (OpCode::Load, (0, 0, 0), TY_I64),
        ],
    );
    let rep_ok = check_upq_function_mem(&arena_ok, &sig_ok, &module.types);
    assert!(
        rep_ok.is_ok(),
        "unexpected diagnostics: {:?}",
        rep_ok.diagnostics
    );
}

#[test]
fn structural_is_linear_enforces_single_consumption_overwrite_and_exit() {
    let mut module = UpqModule::new("linear_mod");
    module.intern_default_types();
    // Neutral name with zero string heuristics — linearity comes strictly from `is_linear: true`.
    let lin_ty = TypeId(6);
    module.types.push(linear_type(6, "OpaqueHandle"));

    // 1. Double-load of linear slot -> EMemLinearSplitState (UseAfterMove)
    let sig_double = make_sig(10, "double_load", ZoneTag::ZoneB);
    let arena_double = build_single_block(
        10,
        ZoneTag::ZoneB,
        &[
            (OpCode::StackSlot, (0, 0, 0), lin_ty),
            (OpCode::ConstInt, (1, 0, 0), lin_ty),
            (OpCode::Store, (0, 1, 0), TY_UNIT),
            (OpCode::Load, (0, 0, 0), lin_ty),
            (OpCode::Load, (0, 0, 0), lin_ty),
        ],
    );
    let rep_double = check_upq_function_mem(&arena_double, &sig_double, &module.types);
    assert!(!rep_double.is_ok());
    assert!(
        rep_double
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearSplitState)
    );

    // 2. Live overwrite of linear slot -> EMemLinearEarlyExit
    let sig_overwrite = make_sig(11, "live_overwrite", ZoneTag::ZoneB);
    let arena_overwrite = build_single_block(
        11,
        ZoneTag::ZoneB,
        &[
            (OpCode::StackSlot, (0, 0, 0), lin_ty),
            (OpCode::ConstInt, (1, 0, 0), lin_ty),
            (OpCode::Store, (0, 1, 0), TY_UNIT),
            (OpCode::Store, (0, 1, 0), TY_UNIT),
            (OpCode::Load, (0, 0, 0), lin_ty),
        ],
    );
    let rep_overwrite = check_upq_function_mem(&arena_overwrite, &sig_overwrite, &module.types);
    assert!(!rep_overwrite.is_ok());
    assert!(
        rep_overwrite
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearEarlyExit)
    );

    // 3. Unconsumed exit of linear slot -> EMemLinearEarlyExit
    let sig_leak = make_sig(12, "unconsumed_exit", ZoneTag::ZoneB);
    let arena_leak = build_single_block(
        12,
        ZoneTag::ZoneB,
        &[
            (OpCode::StackSlot, (0, 0, 0), lin_ty),
            (OpCode::ConstInt, (1, 0, 0), lin_ty),
            (OpCode::Store, (0, 1, 0), TY_UNIT),
        ],
    );
    let rep_leak = check_upq_function_mem(&arena_leak, &sig_leak, &module.types);
    assert!(!rep_leak.is_ok());
    assert!(
        rep_leak
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearEarlyExit)
    );
}

#[test]
fn zone_a_stack_bound_enforced_at_16384_bytes() {
    assert_eq!(ZONE_A_MAX_STACK_BYTES, 16_384);
    let mut module = UpqModule::new("stack_bound_mod");
    module.intern_default_types();
    let exact_ty = TypeId(6);
    let over_ty = TypeId(7);
    module.types.push(sized_type(6, "Buf16KiB", 16_384));
    module.types.push(sized_type(7, "Buf16KiBPlus8", 16_392));

    // Exactly 16_384 B in Zone A -> passes
    let sig_ok = make_sig(20, "zone_a_exact_16k", ZoneTag::ZoneA);
    let arena_ok = build_single_block(
        20,
        ZoneTag::ZoneA,
        &[(OpCode::StackSlot, (0, 0, 0), exact_ty)],
    );
    let rep_ok = check_upq_function_mem(&arena_ok, &sig_ok, &module.types);
    assert!(
        rep_ok.is_ok(),
        "unexpected diagnostics: {:?}",
        rep_ok.diagnostics
    );
    assert_eq!(rep_ok.observability.total_stack_bytes_estimate, 16_384);

    // 16_392 B (> 16_384 B) in Zone A -> fails closed with EMemStackBound
    let sig_over = make_sig(21, "zone_a_overflow", ZoneTag::ZoneA);
    let arena_over = build_single_block(
        21,
        ZoneTag::ZoneA,
        &[(OpCode::StackSlot, (0, 0, 0), over_ty)],
    );
    let rep_over = check_upq_function_mem(&arena_over, &sig_over, &module.types);
    assert!(!rep_over.is_ok());
    assert!(
        rep_over
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemStackBound && d.severity == DiagSeverity::Error)
    );
}

#[test]
fn cross_block_live_loan_forces_drop_reuse_to_cow_fallback() {
    let mut module = UpqModule::new("cross_block_reuse_mod");
    module.intern_default_types();

    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    let b1 = cfg.new_block();
    cfg.add_edge(b0, b1);

    cfg.switch_to_block(b0);
    let slot = cfg.emit(
        make_node(ZoneTag::ZoneB, OpCode::StackSlot, 0, 0, 0),
        TY_I64,
        DebugSpan::new(0, 4).unwrap_or(DebugSpan::DUMMY),
    );
    let val = cfg.emit(
        make_node(ZoneTag::ZoneB, OpCode::ConstInt, 7, 0, 0),
        TY_I64,
        DebugSpan::new(5, 9).unwrap_or(DebugSpan::DUMMY),
    );
    cfg.emit(
        make_node(ZoneTag::ZoneB, OpCode::Store, slot.raw(), val.raw(), 0),
        TY_UNIT,
        DebugSpan::new(10, 14).unwrap_or(DebugSpan::DUMMY),
    );
    let loan = cfg.emit(
        make_node(ZoneTag::ZoneB, OpCode::BorrowShared, slot.raw(), 0, 0),
        TY_I64,
        DebugSpan::new(15, 19).unwrap_or(DebugSpan::DUMMY),
    );
    cfg.emit(
        make_node(ZoneTag::ZoneB, OpCode::Jump, b1.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::new(20, 24).unwrap_or(DebugSpan::DUMMY),
    );

    cfg.switch_to_block(b1);
    cfg.emit(
        make_node(ZoneTag::ZoneB, OpCode::DropReuse, slot.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::new(25, 29).unwrap_or(DebugSpan::DUMMY),
    );
    // Returning `loan` keeps the Block-0 borrow live across the Block-1 DropReuse point.
    cfg.emit(
        make_node(ZoneTag::ZoneB, OpCode::Return, loan.raw(), 0, 0),
        TY_I64,
        DebugSpan::new(30, 34).unwrap_or(DebugSpan::DUMMY),
    );

    let arena = cfg.finish(30, 1);
    let sig = make_sig(30, "cross_block_drop_reuse", ZoneTag::ZoneB);
    let report = check_upq_function_mem(&arena, &sig, &module.types);

    assert_eq!(report.observability.reuse_decisions.len(), 1);
    assert_eq!(
        report.observability.reuse_decisions[0].kind,
        PerceusReuseKind::CowFallback
    );
    let json = report.observability.to_json_summary();
    assert!(
        json.contains("\"kind\":\"CowFallback\""),
        "expected CowFallback in observability JSON: {json}"
    );
}

#[test]
fn check_upq_module_mem_orders_reports_by_fn_def_id() {
    let mut module = UpqModule::new("ordered_mod");
    module.intern_default_types();

    // Insert fn_def_id 20 before fn_def_id 5 to prove deterministic ascending ordering.
    module
        .fn_sigs
        .push(make_sig(20, "second_fn", ZoneTag::ZoneA));
    module.fn_sigs.push(make_sig(5, "first_fn", ZoneTag::ZoneA));
    module.functions.push(build_single_block(
        20,
        ZoneTag::ZoneA,
        &[(OpCode::StackSlot, (0, 0, 0), TY_I64)],
    ));
    module.functions.push(build_single_block(
        5,
        ZoneTag::ZoneA,
        &[(OpCode::StackSlot, (0, 0, 0), TY_I64)],
    ));

    let reports = check_upq_module_mem(&module);
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].observability.fn_name, "first_fn");
    assert_eq!(reports[1].observability.fn_name, "second_fn");
}
