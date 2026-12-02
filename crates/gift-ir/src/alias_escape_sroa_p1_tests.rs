// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `alias_escape_sroa` (part 1: Steensgaard & escape analysis).

use super::*;
use crate::module::{TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::upq::{MultGrade, NodeFlags, NodeMeta, OperandEnc, UnwindTier, ZoneTag};

pub(super) struct TestIr(pub(super) UpqFunctionArena);
impl TestIr {
    pub(super) fn new(fn_id: u32, params: u16) -> Self {
        Self(UpqFunctionArena::new(u64::from(fn_id), u64::from(params)))
    }
    fn meta(enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            enc,
        )
    }
    pub(super) fn op(&mut self, op: OpCode, a: u32, b: u32, c: u32, ty: TypeId) -> u32 {
        let flags = if op.is_pure() {
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
        } else {
            NodeFlags::EMPTY
        };
        self.0
            .push_node(
                UpqNode::new(op, Self::meta(OperandEnc::Inline3), flags, a, b, c),
                ty,
                DebugSpan::DUMMY,
            )
            .raw()
    }
    pub(super) fn param(&mut self, idx: u32, ty: TypeId) -> u32 {
        self.op(OpCode::Param, idx, 0, 0, ty)
    }
    pub(super) fn slot(&mut self, size: u32, ty: TypeId) -> u32 {
        self.op(OpCode::StackSlot, size, 8, 0, ty)
    }
    pub(super) fn field(&mut self, base: u32, offset: u32, ty: TypeId) -> u32 {
        self.op(OpCode::FieldAddr, base, offset, 0, ty)
    }
    pub(super) fn load(&mut self, ptr: u32, ty: TypeId) -> u32 {
        self.op(OpCode::Load, ptr, 0, 0, ty)
    }
    pub(super) fn store(&mut self, ptr: u32, val: u32) -> u32 {
        self.op(OpCode::Store, ptr, val, 0, TY_UNIT)
    }
    pub(super) fn const_int(&mut self, val: i64, ty: TypeId) -> u32 {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        );
        self.0.push_node(node, ty, DebugSpan::DUMMY).raw()
    }
    pub(super) fn call_ext(&mut self, callee: u32, args: &[u32]) -> u32 {
        let (off, len) = self.0.push_ext_operands(args);
        self.0
            .push_node(
                UpqNode::new(
                    OpCode::Call,
                    Self::meta(OperandEnc::ExtSlice),
                    NodeFlags::EMPTY,
                    callee,
                    off,
                    len,
                ),
                TY_UNIT,
                DebugSpan::DUMMY,
            )
            .raw()
    }
}

#[test]
fn steensgaard_no_alias_must_alias_and_may_alias() {
    let mut aa = SteensgaardAnalyzer::new();
    for c in [
        PointsToConstraint::AddrOf {
            dst: 1,
            target: 100,
        },
        PointsToConstraint::AddrOf {
            dst: 2,
            target: 200,
        },
        PointsToConstraint::Copy { dst: 3, src: 1 },
    ] {
        aa.add_constraint(c);
    }
    for (a, b, exp) in [
        (1, 2, AliasResult::NoAlias),
        (3, 2, AliasResult::NoAlias),
        (1, 3, AliasResult::MustAlias),
        (1, 1, AliasResult::MustAlias),
        (1, 999, AliasResult::MayAlias),
    ] {
        assert_eq!(aa.query_alias(a, b), exp);
    }
    aa.add_addr_of(2, 100);
    assert_eq!(
        (aa.query_alias(1, 2), aa.query_alias(2, 3)),
        (AliasResult::MayAlias, AliasResult::MayAlias)
    );
}

#[test]
fn steensgaard_load_store_and_order_independence() {
    let mut aa = SteensgaardAnalyzer::new();
    aa.add_copy(11, 10);
    for (d, t) in [(10, 500), (12, 600), (20, 700)] {
        aa.add_addr_of(d, t);
    }
    aa.add_store(20, 11);
    aa.add_load(13, 20);
    aa.mark_unknown(30);
    for (a, b, exp) in [
        (10, 11, AliasResult::MustAlias),
        (13, 10, AliasResult::MustAlias),
        (13, 12, AliasResult::NoAlias),
        (13, 30, AliasResult::MayAlias),
    ] {
        assert_eq!(aa.query_alias(a, b), exp);
    }
}

#[test]
fn steensgaard_from_arena_disjoint_slots_and_param() {
    let mut ir = TestIr::new(1, 1);
    let (param, slot_a, slot_b) = (
        ir.param(0, TY_I64),
        ir.slot(24, TY_I64),
        ir.slot(24, TY_I64),
    );
    let (field_a0, field_a1) = (ir.field(slot_a, 0, TY_I64), ir.field(slot_a, 1, TY_I64));
    let aa = SteensgaardAnalyzer::from_arena(&ir.0);
    for (a, b, exp) in [
        (slot_a, slot_b, AliasResult::NoAlias),
        (field_a0, slot_b, AliasResult::NoAlias),
        (field_a0, field_a1, AliasResult::MayAlias),
        (slot_a, param, AliasResult::MayAlias),
    ] {
        assert_eq!(aa.query_alias(a, b), exp);
    }
}

#[test]
fn escape_analysis_propagates_through_call_return_and_stores() {
    let mut ir = TestIr::new(2, 1);
    let (ext_param, c42) = (ir.param(0, TY_I64), ir.const_int(42, TY_I64));
    let (slot_local, slot_call, slot_transitive, slot_ext_store, slot_ret) = (
        ir.slot(16, TY_I64),
        ir.slot(16, TY_I64),
        ir.slot(8, TY_I64),
        ir.slot(8, TY_I64),
        ir.slot(8, TY_I64),
    );
    let f_local = ir.field(slot_local, 0, TY_I64);
    ir.store(f_local, c42);
    ir.load(f_local, TY_I64);
    let f_call = ir.field(slot_call, 0, TY_I64);
    ir.call_ext(99, &[f_call]);
    ir.store(slot_call, slot_transitive);
    ir.store(ext_param, slot_ext_store);
    ir.op(OpCode::Return, slot_ret, 0, 0, TY_UNIT);

    let report = analyze_escapes(&ir.0);
    assert!(report.is_non_escaping(slot_local) && report.non_escaping_slots == vec![slot_local]);
    for (slot, expected) in [
        (slot_local, EscapeState::NoEscape),
        (slot_call, EscapeState::ArgEscape),
        (slot_transitive, EscapeState::ArgEscape),
        (slot_ext_store, EscapeState::GlobalEscape),
        (slot_ret, EscapeState::GlobalEscape),
    ] {
        assert_eq!(report.state_of(slot), Some(expected));
    }
}
