// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `gift-mem::driver`.

use gift_ir::module::{TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{BlockSpan, NodeMeta, OperandEnc, UnwindTier, UpqNode};

use super::*;

struct TestFn {
    arena: UpqFunctionArena,
    sig: IrFnSig,
    zone: ZoneTag,
    next_span: u32,
}

impl TestFn {
    fn new(id: u64, name: &str, zone: ZoneTag, forbid_cow_clone: bool) -> Self {
        Self {
            arena: UpqFunctionArena::new(id, 1),
            sig: IrFnSig {
                fn_def_id: id,
                name: String::from(name),
                param_count: 0,
                param_types: Vec::new(),
                ret_type: TY_UNIT,
                zone,
                forbid_cow_clone,
                declared_effects: Vec::new(),
                unwind_tier: UnwindTier::NoUnwind,
            },
            zone,
            next_span: 0,
        }
    }

    fn op(&mut self, op: OpCode, args: (u32, u32, u32), ty: TypeId) -> u32 {
        let meta = NodeMeta::pack(
            self.zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let node = UpqNode::new(op, meta, NodeFlags::EMPTY, args.0, args.1, args.2);
        let span =
            DebugSpan::new(self.next_span * 5, self.next_span * 5 + 4).unwrap_or(DebugSpan::DUMMY);
        self.next_span += 1;
        self.arena.push_node(node, ty, span).raw()
    }
}

fn linear_lease_type() -> IrTypeInfo {
    IrTypeInfo {
        id: TypeId(6),
        name: String::from("BufLease"),
        is_copy: false,
        is_linear: true,
        is_secret: false,
        field_count: 0,
        size_bytes: 8,
        align_bytes: 8,
    }
}

#[test]
fn store_overwrite_on_live_linear_slot_and_double_drop_emit_diagnostics() {
    let mut module = UpqModule::new("linear_slot_mod");
    module.intern_default_types();
    let lease_ty = linear_lease_type();
    let lease_id = lease_ty.id;
    module.types.push(lease_ty);

    let mut f = TestFn::new(
        11,
        "linear_overwrite_and_double_drop",
        ZoneTag::ZoneB,
        false,
    );
    let slot = f.op(OpCode::StackSlot, (0, 0, 0), lease_id);
    let v1 = f.op(OpCode::Alloc, (0, 0, 0), lease_id);
    let v2 = f.op(OpCode::Alloc, (0, 0, 0), lease_id);
    f.op(OpCode::Store, (slot, v1, 0), TY_UNIT);
    f.op(OpCode::Store, (slot, v2, 0), TY_UNIT);
    f.op(OpCode::Drop, (slot, 0, 0), TY_UNIT);
    f.op(OpCode::Drop, (slot, 0, 0), TY_UNIT);

    f.arena.push_block(BlockSpan::new(0, f.next_span));
    let report = check_upq_function_mem(&f.arena, &f.sig, &module.types);
    assert!(!report.is_ok());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearEarlyExit
                && d.message
                    .contains("cannot overwrite live unconsumed linear")),
        "expected linear overwrite diagnostic, got {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearSplitState
                && d.message.contains("use after move")),
        "expected double-drop use-after-move diagnostic, got {:?}",
        report.diagnostics
    );
}

#[test]
fn linear_param_must_be_consumed_before_return() {
    let mut module = UpqModule::new("linear_param_mod");
    module.intern_default_types();
    let lease_ty = linear_lease_type();
    let lease_id = lease_ty.id;
    module.types.push(lease_ty);

    let mut f_bad = TestFn::new(12, "leak_param", ZoneTag::ZoneB, false);
    f_bad.sig.param_count = 1;
    f_bad.sig.param_types = vec![lease_id];
    let _p = f_bad.op(OpCode::Param, (0, 0, 0), lease_id);
    let c = f_bad.op(OpCode::ConstInt, (0, 0, 0), TY_I64);
    f_bad.op(OpCode::Return, (c, 0, 0), TY_UNIT);
    f_bad.arena.push_block(BlockSpan::new(0, f_bad.next_span));
    let bad_report = check_upq_function_mem(&f_bad.arena, &f_bad.sig, &module.types);
    assert!(!bad_report.is_ok());
    assert!(
        bad_report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearEarlyExit
                && d.message.contains("linear parameter")),
        "expected unconsumed linear param diagnostic, got {:?}",
        bad_report.diagnostics
    );

    let mut f_ok = TestFn::new(13, "consume_param", ZoneTag::ZoneB, false);
    f_ok.sig.param_count = 1;
    f_ok.sig.param_types = vec![lease_id];
    f_ok.sig.ret_type = lease_id;
    let p = f_ok.op(OpCode::Param, (0, 0, 0), lease_id);
    f_ok.op(OpCode::Return, (p, 0, 0), TY_UNIT);
    f_ok.arena.push_block(BlockSpan::new(0, f_ok.next_span));
    let ok_report = check_upq_function_mem(&f_ok.arena, &f_ok.sig, &module.types);
    assert!(
        ok_report.is_ok(),
        "unexpected diagnostics: {:?}",
        ok_report.diagnostics
    );
}

#[test]
fn observability_projection_records_in_place_reuse_cow_fallback_and_stack_bounds() {
    let module = UpqModule::new("obs_test");
    let mut f = TestFn::new(20, "reuse_proj", ZoneTag::ZoneB, false);
    let slot = f.op(OpCode::StackSlot, (0, 0, 0), TY_I64);
    let val = f.op(OpCode::ConstInt, (7, 0, 0), TY_I64);
    f.op(OpCode::Store, (slot, val, 0), TY_UNIT);
    // Unique CowCheck -> InPlaceReuse
    f.op(OpCode::CowCheck, (slot, 0, 0), TY_UNIT);
    // Shared CowCheck (c = 1) -> CowFallback
    f.op(OpCode::CowCheck, (slot, 0, 1), TY_UNIT);
    // Unique DropReuse -> InPlaceReuse
    f.op(OpCode::DropReuse, (slot, 0, 0), TY_UNIT);
    f.op(OpCode::Return, (0, 0, 0), TY_UNIT);
    f.arena.push_block(BlockSpan::new(0, f.next_span));

    let report = check_upq_function_mem(&f.arena, &f.sig, &module.types);
    assert!(
        report.is_ok(),
        "unexpected errors: {:?}",
        report.diagnostics
    );
    assert_eq!(report.observability.stack_bounds.len(), 1);
    assert_eq!(report.observability.total_stack_bytes_estimate, 8);
    assert_eq!(report.observability.reuse_decisions.len(), 3);
    assert_eq!(
        report.observability.reuse_decisions[0].kind,
        crate::driver::PerceusReuseKind::InPlaceReuse
    );
    assert_eq!(
        report.observability.reuse_decisions[1].kind,
        crate::driver::PerceusReuseKind::CowFallback
    );
    assert_eq!(
        report.observability.reuse_decisions[2].kind,
        crate::driver::PerceusReuseKind::InPlaceReuse
    );
    assert!(
        report
            .observability
            .to_summary_line()
            .contains("InPlaceReuse:2")
    );
    assert!(
        report
            .observability
            .to_json_summary()
            .contains("CowFallback")
    );
}
