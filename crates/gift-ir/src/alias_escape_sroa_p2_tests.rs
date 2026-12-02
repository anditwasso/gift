// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `alias_escape_sroa` (part 2: SROA planning).

use super::tests_p1::TestIr;
use super::*;
use crate::module::{TY_BOOL, TY_I64, TY_U64, TY_UNIT};

#[test]
fn sroa_scalarizes_non_escaping_three_field_record() {
    let mut ir = TestIr::new(3, 1);
    let record = ir.slot(24, TY_I64);
    let (v0, v1_a, v1_b, v2) = (
        ir.const_int(10, TY_I64),
        ir.const_int(20, TY_U64),
        ir.const_int(30, TY_U64),
        ir.op(OpCode::ConstBool, 1, 0, 0, TY_BOOL),
    );
    let (f0, f1, f2) = (
        ir.field(record, 0, TY_I64),
        ir.field(record, 1, TY_U64),
        ir.field(record, 2, TY_BOOL),
    );
    ir.store(f0, v0);
    let (l0_a, l0_b) = (ir.load(f0, TY_I64), ir.load(f0, TY_I64));
    ir.store(f1, v1_a);
    ir.store(f1, v1_b);
    ir.load(f1, TY_U64);
    ir.store(f2, v2);
    ir.load(f2, TY_BOOL);
    let sum = ir.op(OpCode::IAdd, l0_a, l0_b, 0, TY_I64);
    ir.op(OpCode::Return, sum, 0, 0, TY_UNIT);

    let plan = plan_sroa(&ir.0);
    assert!(
        plan.rejected_slots.is_empty()
            && plan.replacements.len() == 1
            && plan.is_promotable(record)
    );
    assert_eq!(
        (plan.total_loads_promoted, plan.total_stores_promoted),
        (4, 4)
    );
    let rep = plan
        .replacement_for(record)
        .expect("3-field record must be scalarized");
    assert_eq!(
        (
            rep.slot_node,
            rep.loads_promoted,
            rep.stores_promoted,
            rep.scalar_fields.len()
        ),
        (record, 4, 4, 3)
    );
    for (f, (off, ty, l, s)) in
        rep.scalar_fields
            .iter()
            .zip([(0, TY_I64, 2, 1), (1, TY_U64, 1, 2), (2, TY_BOOL, 1, 1)])
    {
        assert_eq!(
            (
                f.field_offset,
                f.field_type,
                f.loads_promoted,
                f.stores_promoted
            ),
            (off, ty, l, s)
        );
    }
}

#[test]
fn sroa_rejects_dynamic_index_escape_memcopy_and_address_taken() {
    let mut ir = TestIr::new(4, 1);
    let (idx_param, c1, len) = (
        ir.param(0, TY_I64),
        ir.const_int(1, TY_I64),
        ir.const_int(16, TY_I64),
    );
    let (slot_dyn, slot_esc, slot_mc_dst, slot_mc_src, slot_direct, slot_addr, slot_holder) = (
        ir.slot(32, TY_I64),
        ir.slot(16, TY_I64),
        ir.slot(16, TY_I64),
        ir.slot(16, TY_I64),
        ir.slot(8, TY_I64),
        ir.slot(16, TY_I64),
        ir.slot(8, TY_I64),
    );
    let elem_ptr = ir.op(OpCode::IndexAddr, slot_dyn, idx_param, 0, TY_I64);
    ir.store(elem_ptr, c1);
    ir.call_ext(5, &[slot_esc]);
    ir.op(OpCode::MemCopy, slot_mc_dst, slot_mc_src, len, TY_UNIT);
    ir.load(slot_direct, TY_I64);
    let f_addr = ir.field(slot_addr, 0, TY_I64);
    ir.store(slot_holder, f_addr);

    let plan = plan_sroa(&ir.0);
    assert!(plan.replacements.is_empty());
    let reasons: BTreeMap<u32, SroaRejectReason> = plan
        .rejected_slots
        .iter()
        .map(|r| (r.slot_node, r.reason))
        .collect();
    for (slot, expected) in [
        (slot_dyn, SroaRejectReason::DynamicIndexAddr),
        (slot_esc, SroaRejectReason::Escaped(EscapeState::ArgEscape)),
        (slot_mc_dst, SroaRejectReason::MemCopyUsed),
        (slot_mc_src, SroaRejectReason::MemCopyUsed),
        (slot_direct, SroaRejectReason::DirectAggregateAccess),
        (slot_addr, SroaRejectReason::AddressTakenOrAliased),
        (slot_holder, SroaRejectReason::DirectAggregateAccess),
    ] {
        assert_eq!(reasons.get(&slot), Some(&expected));
    }
}
