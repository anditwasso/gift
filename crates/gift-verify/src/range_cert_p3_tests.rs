// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 3) for `range_cert`.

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
    fn cbool(&mut self, v: bool) -> NodeId {
        self.emit(OpCode::ConstBool, u32::from(v), 0, 0, TY_BOOL, false)
    }
    fn icmp(&mut self, l: NodeId, r: NodeId, p: CmpPred) -> NodeId {
        self.emit(OpCode::ICmp, l.raw(), r.raw(), p.as_u32(), TY_BOOL, false)
    }
    fn br(&mut self, c: NodeId, t: BlockId, e: BlockId) {
        self.emit(OpCode::Branch, c.raw(), t.raw(), e.raw(), TY_UNIT, true);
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
fn fib_branch_guard_proves_n_ge_2_and_rejects_unproven_add() {
    let (mut ir, entry) = TestIr::new();
    let (base, rec) = (ir.b.new_block(), ir.b.new_block());
    let (n, one) = (ir.param(0), ir.c64(1));
    let le_one = ir.icmp(n, one, CmpPred::LeS);
    ir.br(le_one, base, rec);
    ir.b.switch_to_block(base);
    ir.ret(n);
    ir.b.switch_to_block(rec);
    let two = ir.c64(2);
    let (n_m1, n_m2, n_p1) = (
        ir.bin(OpCode::ISub, n, one),
        ir.bin(OpCode::ISub, n, two),
        ir.bin(OpCode::IAdd, n, one),
    );
    ir.ret(n_p1);
    ir.b.add_edge(entry, base);
    ir.b.add_edge(entry, rec);
    let b = verify_expected(
        &ir.finish_mod("fib", 7, 1),
        "fib",
        &[(n_m1, (1, I64_MAX_I128 - 1)), (n_m2, (0, I64_MAX_I128 - 2))],
    );
    assert!(b.find("fib", n_p1.raw()).is_none());
}

#[test]
fn assert_and_never_contracts_tighten_intervals_and_certify_arith() {
    let (mut ir, _) = TestIr::new();
    let (x, y) = (ir.param(0), ir.param(1));
    let (one, two, five, twenty, cf) =
        (ir.c64(1), ir.c64(2), ir.c64(5), ir.c64(20), ir.cbool(false));
    let (c1, c2, y_le_1) = (
        ir.icmp(x, five, CmpPred::GeS),
        ir.icmp(x, twenty, CmpPred::LtS),
        ir.icmp(y, one, CmpPred::LeS),
    );
    let not_y = ir.icmp(y_le_1, cf, CmpPred::Eq);
    for c in [c1, c2, not_y] {
        ir.assume(c);
    }
    let (x_p1, y_m2, y_p1) = (
        ir.bin(OpCode::IAdd, x, one),
        ir.bin(OpCode::ISub, y, two),
        ir.bin(OpCode::IAdd, y, one),
    );
    ir.ret(y_p1);
    let b = verify_expected(
        &ir.finish_mod("contract_tighten", 8, 2),
        "contract_tighten",
        &[(x_p1, (6, 20)), (y_m2, (0, I64_MAX_I128 - 2))],
    );
    assert!(b.find("contract_tighten", y_p1.raw()).is_none());
}

#[test]
fn cegar_octagon_discharges_relational_diff_and_nonzero_div() {
    let (mut ir, _) = TestIr::new();
    let (i, n) = (ir.param(0), ir.param(1));
    let (zero, hi, numer) = (ir.c64(0), ir.c64(1000), ir.c64(10_000));
    ir.assume_cmps(&[
        (i, zero, CmpPred::GeS),
        (n, hi, CmpPred::LeS),
        (i, n, CmpPred::LtS),
    ]);
    let rem = ir.bin(OpCode::ISub, n, i);
    let quot = ir.bin(OpCode::IDivS, numer, rem);
    ir.ret(quot);
    verify_expected(
        &ir.finish_mod("cegar_rel_div", 9, 2),
        "cegar_rel_div",
        &[(rem, (1, 1000)), (quot, (10, 10_000))],
    );
}
