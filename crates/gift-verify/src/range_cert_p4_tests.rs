// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 4) for `range_cert`.

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

struct TestIr {
    b: CfgBuilder,
}

impl TestIr {
    fn new() -> (Self, BlockId) {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        (Self { b }, entry)
    }
    fn emit(
        &mut self,
        op: OpCode,
        a: u32,
        b: u32,
        c: u32,
        ty: gift_ir::upq::TypeId,
        is_term: bool,
    ) -> NodeId {
        let (mult, flags) = if is_term {
            (
                MultGrade::Zero,
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            )
        } else {
            (
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            )
        };
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            mult,
            OperandEnc::Inline3,
        );
        self.b
            .emit(UpqNode::new(op, meta, flags, a, b, c), ty, DebugSpan::DUMMY)
    }
    fn param(&mut self, idx: u32) -> NodeId {
        self.emit(OpCode::Param, idx, 0, 0, TY_I64, false)
    }
    fn bin(&mut self, op: OpCode, l: NodeId, r: NodeId) -> NodeId {
        self.emit(op, l.raw(), r.raw(), 0, TY_I64, false)
    }
    fn ret(&mut self, v: NodeId) {
        self.emit(OpCode::Return, v.raw(), 0, 0, TY_UNIT, true);
    }
    fn c64(&mut self, val: i64) -> NodeId {
        let n = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        );
        self.b.emit(n, TY_I64, DebugSpan::DUMMY)
    }
    fn finish_mod(self, name: &str, fn_id: u64, params: u32) -> UpqModule {
        let mut m = UpqModule::new("range_cert_test_mod");
        m.intern_default_types();
        m.fn_sigs.push(IrFnSig {
            fn_def_id: fn_id,
            name: String::from(name),
            param_count: params,
            param_types: vec![TY_I64; params as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        m.functions.push(self.b.finish(fn_id, 1));
        m
    }
    fn icmp(&mut self, l: NodeId, r: NodeId, p: CmpPred) -> NodeId {
        self.emit(OpCode::ICmp, l.raw(), r.raw(), p.as_u32(), TY_BOOL, false)
    }
    fn guard(&mut self, op: OpCode, tier: UnwindTier, cond: NodeId) {
        let meta = NodeMeta::pack(ZoneTag::ZoneA, tier, MultGrade::Zero, OperandEnc::Inline3);
        self.b.emit(
            UpqNode::new(
                op,
                meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
                cond.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
    }
    fn assert(&mut self, cond: NodeId) {
        self.guard(OpCode::Assert, UnwindTier::BoundedAbort, cond);
    }
    fn assume(&mut self, cond: NodeId) {
        self.guard(OpCode::Assume, UnwindTier::NoUnwind, cond);
    }
    fn assume_cmps(&mut self, cmps: &[(NodeId, NodeId, CmpPred)]) {
        for &(l, r, p) in cmps {
            let c = self.icmp(l, r, p);
            self.assume(c);
        }
    }
}

fn verify_expected(
    m: &UpqModule,
    func: &str,
    expected: &[(NodeId, (i128, i128))],
) -> RangeCertBundle {
    let b = derive_verified_ranges(m);
    assert_eq!(b.len(), expected.len());
    for &(node, exp) in expected {
        let c = b.find(func, node.raw()).expect("certified");
        assert_eq!((c.min, c.max), exp);
        assert!(c.proof_cert_id.starts_with("GFC3-RNG-"));
    }
    assert_eq!(verify_range_bundle_soundness(m, &b), Ok(expected.len()));
    b
}

#[test]
fn cegar_octagon_discharges_le_nonneg_transitive_chain_and_sum_bounds() {
    let (mut ir, _) = TestIr::new();
    let (x, y) = (ir.param(0), ir.param(1));
    let (zero, five_h) = (ir.c64(0), ir.c64(500));
    ir.assume_cmps(&[
        (x, zero, CmpPred::GeS),
        (y, five_h, CmpPred::LeS),
        (x, y, CmpPred::LeS),
    ]);
    let diff = ir.bin(OpCode::ISub, y, x);
    ir.ret(diff);
    verify_expected(
        &ir.finish_mod("cegar_le", 10, 2),
        "cegar_le",
        &[(diff, (0, 500))],
    );

    let bounds = [
        (0, Some(0), Some(100)),
        (1, Some(0), Some(100)),
        (2, Some(0), Some(100)),
    ];
    let rels = [(0, 1, CmpPred::LeS), (1, 2, CmpPred::LtS)];
    assert_eq!(
        lift_cegar_octagon_refinement(2, 0, OpCode::ISub, &bounds, &rels, DEFAULT_OCTAGON_FUEL),
        Some((Some(1), Some(100)))
    );

    let mut zone = OctagonZone::new(&[0, 1]);
    zone.add_interval(0, Some(0), Some(100));
    zone.add_interval(1, Some(0), Some(100));
    zone.add_sum_le(0, 1, 40);
    zone.add_neg_sum_le(0, 1, -10);
    assert_eq!(zone.var_count(), 2);
    assert!(zone.close(DEFAULT_OCTAGON_FUEL));
    assert!(!zone.is_unsat());
    assert_eq!(zone.query_sum(0, 1), (Some(10), Some(40)));
    assert_eq!(zone.query_interval(0), (Some(0), Some(40)));

    let mut unsat = OctagonZone::new(&[0]);
    unsat.add_cmp(0, 0, CmpPred::LtS);
    assert!(unsat.close(DEFAULT_OCTAGON_FUEL));
    assert!(unsat.is_unsat());
}

#[test]
fn cegar_octagon_respects_fuel_cap_and_remains_sound() {
    let mut zone = OctagonZone::new(&[0, 1, 2]);
    zone.add_interval(0, Some(0), Some(50));
    zone.add_interval(2, Some(0), Some(50));
    zone.add_cmp(0, 1, CmpPred::LtS);
    zone.add_cmp(1, 2, CmpPred::LtS);
    assert!(!zone.close(4));
    assert_eq!(zone.fuel_used(), 4);
    assert!(!zone.is_unsat());
}

#[test]
fn unproved_assert_does_not_refine_ranges() {
    let (mut ir, _) = TestIr::new();
    let (x, zero, hundred, one) = (ir.param(0), ir.c64(0), ir.c64(100), ir.c64(1));
    for c in [
        ir.icmp(x, zero, CmpPred::GeS),
        ir.icmp(x, hundred, CmpPred::LeS),
    ] {
        ir.assert(c);
    }
    let x_p1 = ir.bin(OpCode::IAdd, x, one);
    ir.ret(x_p1);
    let b = derive_verified_ranges(&ir.finish_mod("unproved_assert_mod", 11, 1));
    assert!(
        b.find("unproved_assert_mod", x_p1.raw()).is_none(),
        "unproved Assert must not certify x + 1"
    );
}
