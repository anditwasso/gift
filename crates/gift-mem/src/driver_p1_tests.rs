// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `gift-mem::driver`.

use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT, UpqModule};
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

    fn check(mut self) -> MemCheckReport {
        let mut module = UpqModule::new("test_mod");
        module.intern_default_types();
        self.arena.push_block(BlockSpan::new(0, self.next_span));
        check_upq_function_mem(&self.arena, &self.sig, &module.types)
    }
}

#[test]
fn clean_function_passes_and_computes_lifo_drops() {
    let mut f = TestFn::new(1, "clean_fn", ZoneTag::ZoneA, true);
    let slot = f.op(OpCode::StackSlot, (0, 0, 0), TY_I64);
    let val = f.op(OpCode::ConstInt, (42, 0, 0), TY_I64);
    f.op(OpCode::Store, (slot, val, 0), TY_UNIT);
    let loan = f.op(OpCode::BorrowShared, (slot, 0, 0), TY_I64);
    f.op(OpCode::Load, (slot, 0, 0), TY_I64);
    f.op(OpCode::EndLoan, (loan, 0, 0), TY_UNIT);
    f.op(OpCode::CowCheck, (slot, 1, 0), TY_UNIT);

    let report = f.check();
    assert!(
        report.is_ok(),
        "unexpected diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.checked_nodes, 7);
    assert_eq!(report.lifo_drop_slots, 1);
}

#[test]
fn use_before_init_emits_diagnostic() {
    let mut f = TestFn::new(2, "uninit_fn", ZoneTag::ZoneA, true);
    let slot = f.op(OpCode::StackSlot, (0, 0, 0), TY_I64);
    f.op(OpCode::Load, (slot, 0, 0), TY_I64);

    let report = f.check();
    assert!(!report.is_ok());
    assert_eq!(report.checked_nodes, 2);
    assert_eq!(report.lifo_drop_slots, 0);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemLinearSplitState
                && d.message.contains("use before initialization")),
        "expected use-before-init diagnostic, got {:?}",
        report.diagnostics
    );
}

#[test]
fn forbid_cow_clone_rejects_shared_cow_check() {
    let mut f = TestFn::new(3, "forbid_cow_fn", ZoneTag::ZoneB, true);
    let buf = f.op(OpCode::Alloc, (0, 0, 0), TY_I64);
    f.op(OpCode::Dup, (buf, 0, 0), TY_I64);
    f.op(OpCode::CowCheck, (buf, 0, 0), TY_UNIT);

    let report = f.check();
    assert!(!report.is_ok());
    assert_eq!(report.checked_nodes, 3);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemPromoteForbidden),
        "expected E-MEM-PROMOTE-FORBIDDEN diagnostic, got {:?}",
        report.diagnostics
    );
}

#[test]
fn borrow_conflict_and_store_while_borrowed_emit_diagnostics() {
    let mut f = TestFn::new(4, "borrow_conflict_fn", ZoneTag::ZoneB, false);
    let slot = f.op(OpCode::StackSlot, (0, 0, 0), TY_I64);
    let val = f.op(OpCode::ConstInt, (7, 0, 0), TY_I64);
    f.op(OpCode::Store, (slot, val, 0), TY_UNIT);
    f.op(OpCode::BorrowMut, (slot, 0, 0), TY_I64);
    f.op(OpCode::Store, (slot, val, 0), TY_UNIT);

    let report = f.check();
    assert!(!report.is_ok());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemMoveWhileBorrowed),
        "expected E-MEM-MOVE-WHILE-BORROWED diagnostic, got {:?}",
        report.diagnostics
    );
}

#[test]
fn cross_block_loan_holder_use_catches_mutation_while_borrowed() {
    let mut b = CfgBuilder::new();
    let b0 = b.new_block();
    let b1 = b.new_block();
    let meta = NodeMeta::pack(
        ZoneTag::ZoneB,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let term_meta = NodeMeta::pack(
        ZoneTag::ZoneB,
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    );
    let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

    b.switch_to_block(b0);
    let slot = b.emit(
        UpqNode::new(OpCode::StackSlot, meta, NodeFlags::EMPTY, 0, 0, 0),
        TY_I64,
        DebugSpan::new(0, 4).unwrap(),
    );
    let val = b.emit(
        UpqNode::new(OpCode::ConstInt, meta, NodeFlags::EMPTY, 1, 0, 0),
        TY_I64,
        DebugSpan::new(5, 9).unwrap(),
    );
    b.emit(
        UpqNode::new(
            OpCode::Store,
            meta,
            NodeFlags::EMPTY,
            slot.raw(),
            val.raw(),
            0,
        ),
        TY_UNIT,
        DebugSpan::new(10, 14).unwrap(),
    );
    let loan = b.emit(
        UpqNode::new(OpCode::BorrowMut, meta, NodeFlags::EMPTY, slot.raw(), 0, 0),
        TY_I64,
        DebugSpan::new(15, 19).unwrap(),
    );
    b.emit(
        UpqNode::new(OpCode::Jump, term_meta, term_flags, b1.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::new(20, 24).unwrap(),
    );
    b.add_edge(b0, b1);

    b.switch_to_block(b1);
    b.emit(
        UpqNode::new(
            OpCode::Store,
            meta,
            NodeFlags::EMPTY,
            slot.raw(),
            val.raw(),
            0,
        ),
        TY_UNIT,
        DebugSpan::new(25, 29).unwrap(),
    );
    b.emit(
        UpqNode::new(OpCode::Load, meta, NodeFlags::EMPTY, loan.raw(), 0, 0),
        TY_I64,
        DebugSpan::new(30, 34).unwrap(),
    );

    let arena = b.finish(10, 1);
    let sig = IrFnSig {
        fn_def_id: 10,
        name: String::from("cross_block_borrow"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_UNIT,
        zone: ZoneTag::ZoneB,
        forbid_cow_clone: false,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    };
    let mut module = UpqModule::new("nll_mod");
    module.intern_default_types();
    let report = check_upq_function_mem(&arena, &sig, &module.types);
    assert!(!report.is_ok(), "expected cross-block NLL borrow error");
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EMemMoveWhileBorrowed && d.message.contains("while loan")),
        "expected NLL cross-block MutWhileBorrowed diagnostic, got {:?}",
        report.diagnostics
    );
}
