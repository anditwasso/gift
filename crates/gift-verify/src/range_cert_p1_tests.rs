// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `range_cert`.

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
    fn br(&mut self, c: NodeId, t: BlockId, e: BlockId) {
        self.emit(OpCode::Branch, c.raw(), t.raw(), e.raw(), TY_UNIT, true);
    }
}

fn forge_single(m: &UpqModule, func: &str, nid: NodeId, min: i128, max: i128) -> RangeCertBundle {
    let a = &m.functions[0];
    let hash = compute_range_cert_hash(
        &m.name,
        func,
        a.fn_def_id,
        nid.raw(),
        a.nodes[nid.index()],
        min,
        max,
    );
    RangeCertBundle {
        module_name: m.name.clone(),
        ranges: vec![VerifiedRange {
            func_name: String::from(func),
            node_id: nid.raw(),
            min,
            max,
            proof_cert_id: format_proof_cert_id(&hash),
            cert_hash: hash,
        }],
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
fn provable_constant_and_bitmask_arithmetic_erasure() {
    let (mut ir, _) = TestIr::new();
    let (p0, mask, ten) = (ir.param(0), ir.c64(0xFF), ir.c64(10));
    let masked = ir.bin(OpCode::BitAnd, p0, mask);
    let sum = ir.bin(OpCode::IAdd, masked, ten);
    let prod = ir.bin(OpCode::IMul, sum, ten);
    let diff = ir.bin(OpCode::ISub, prod, mask);
    let quot = ir.bin(OpCode::IDivS, diff, ten);
    ir.ret(quot);
    verify_expected(
        &ir.finish_mod("masked_math", 1, 1),
        "masked_math",
        &[
            (sum, (10, 265)),
            (prod, (100, 2650)),
            (diff, (-155, 2395)),
            (quot, (-15, 239)),
        ],
    );
}

#[test]
fn branch_guard_refinement_certifies_bounded_param_and_nonzero_div() {
    let (mut ir, b0) = TestIr::new();
    let (b1, b2, b_exit) = (ir.b.new_block(), ir.b.new_block(), ir.b.new_block());
    let (x, zero) = (ir.param(0), ir.c64(0));
    let ge0 = ir.icmp(x, zero, CmpPred::GeS);
    ir.br(ge0, b1, b_exit);
    ir.b.switch_to_block(b1);
    let hi_lim = ir.c64(1000);
    let le_hi = ir.icmp(x, hi_lim, CmpPred::LeS);
    ir.br(le_hi, b2, b_exit);
    ir.b.switch_to_block(b2);
    let (one, numer) = (ir.c64(1), ir.c64(10_000));
    let denom = ir.bin(OpCode::IAdd, x, one);
    let quot = ir.bin(OpCode::IDivS, numer, denom);
    ir.ret(quot);
    ir.b.switch_to_block(b_exit);
    ir.ret(zero);
    for (u, v) in [(b0, b1), (b0, b_exit), (b1, b2), (b1, b_exit)] {
        ir.b.add_edge(u, v);
    }
    verify_expected(
        &ir.finish_mod("guarded_div", 2, 1),
        "guarded_div",
        &[(denom, (1, 1001)), (quot, (9, 10_000))],
    );
}

#[test]
fn fail_closed_on_overflow_and_unbounded_param() {
    let (mut ir, _) = TestIr::new();
    let (max_v, one, p0) = (ir.c64(i64::MAX), ir.c64(1), ir.param(0));
    let ovf = ir.bin(OpCode::IAdd, max_v, one);
    let unk = ir.bin(OpCode::IAdd, p0, one);
    let sum = ir.bin(OpCode::IAdd, ovf, unk);
    ir.ret(sum);
    let m = ir.finish_mod("overflow_and_unknown", 3, 1);
    verify_expected(&m, "overflow_and_unknown", &[]);
    assert!(matches!(
        verify_range_bundle_soundness(&m, &forge_single(&m, "overflow_and_unknown", ovf, 0, 10)),
        Err(RangeCertError::UnsoundInterval { .. })
    ));
}
