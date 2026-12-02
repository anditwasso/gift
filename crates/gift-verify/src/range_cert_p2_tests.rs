// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `range_cert`.

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_UNIT};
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
    fn jmp(&mut self, t: BlockId) {
        self.emit(OpCode::Jump, t.raw(), 0, 0, TY_UNIT, true);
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
fn fail_closed_on_division_by_zero_and_i64_min_div_neg_one() {
    let (mut ir, _) = TestIr::new();
    let (numer, p0, mask) = (ir.c64(100), ir.param(0), ir.c64(0x0F));
    let maybe_zero = ir.bin(OpCode::BitAnd, p0, mask);
    let div_zero = ir.bin(OpCode::IDivS, numer, maybe_zero);
    let (min_v, neg_one) = (ir.c64(i64::MIN), ir.c64(-1));
    let div_ovf = ir.bin(OpCode::IDivS, min_v, neg_one);
    ir.ret(div_ovf);
    let m = ir.finish_mod("unsafe_divs", 4, 1);
    assert!(derive_verified_ranges(&m).is_empty());
    assert_eq!(
        verify_range_bundle_soundness(&m, &forge_single(&m, "unsafe_divs", div_zero, 0, 100)),
        Err(RangeCertError::UnsafeDivision {
            func_name: String::from("unsafe_divs"),
            node_id: div_zero.raw()
        })
    );
}

#[test]
fn fail_closed_on_loop_widened_phi() {
    let (mut ir, entry) = TestIr::new();
    let hdr = ir.b.new_block();
    let (zero, one) = (ir.c64(0), ir.c64(1));
    ir.jmp(hdr);
    ir.b.switch_to_block(hdr);
    let phi = ir.bin(OpCode::Phi, zero, zero);
    let next = ir.bin(OpCode::IAdd, phi, one);
    ir.ret(next);
    ir.b.add_edge(entry, hdr);
    ir.b.add_edge(hdr, hdr);
    ir.b.set_loop_depth_and_flags(hdr, 1);
    verify_expected(&ir.finish_mod("loop_widen", 6, 0), "loop_widen", &[]);
}

#[test]
fn tamper_detection_rejects_modified_cert_hash_and_bounds() {
    let (mut ir, _) = TestIr::new();
    let (a, b) = (ir.c64(20), ir.c64(22));
    let sum = ir.bin(OpCode::IAdd, a, b);
    ir.ret(sum);
    let m = ir.finish_mod("const_add", 5, 0);
    let bundle = verify_expected(&m, "const_add", &[(sum, (42, 42))]);

    let mut bad_hash = bundle.clone();
    bad_hash.ranges[0].cert_hash[0] ^= 0x01;
    assert_eq!(
        verify_range_bundle_soundness(&m, &bad_hash),
        Err(RangeCertError::CertHashMismatch {
            func_name: String::from("const_add"),
            node_id: sum.raw()
        })
    );

    let mut bad_id = bundle;
    bad_id.ranges[0].proof_cert_id = String::from("GFC3-RNG-00000000000000000000000000000000");
    assert!(matches!(
        verify_range_bundle_soundness(&m, &bad_id),
        Err(RangeCertError::ProofCertIdMismatch { .. })
    ));

    assert_eq!(
        verify_range_bundle_soundness(&m, &forge_single(&m, "const_add", sum, 0, 41)),
        Err(RangeCertError::UnsoundInterval {
            func_name: String::from("const_add"),
            node_id: sum.raw(),
            claimed_min: 0,
            claimed_max: 41,
            derived_min: Some(42),
            derived_max: Some(42)
        })
    );
}
