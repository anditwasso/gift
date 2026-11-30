//! Wave 4 Red-Team Integration Tests: RT-49 .. RT-52 (6-Lane Direct-IR, NaN, CT, GFABI1).

use gift_codegen::abi_gfabi1::{AbiField, build_vwt, compute_struct_layout, outcome4_canonical_layout};
use gift_codegen::ct_closure::{CtFunction, CtOp, CtViolation, run_ct_closure_pass};
use gift_codegen::lanes::{
    BackendLane, CANONICAL_F64_NAN_BITS, TrapCode, canonicalize_f64_bits,
};
use gift_codegen::native_isa::{A64Encoder, Rv64Encoder, X86Encoder};
use gift_codegen::wasm_spirv::{SpirvEmitter, WasmDetEmitter};

#[test]
fn rt_49_six_lane_zero_rustc_and_r02_nan_canonicalization() {
    for lane in BackendLane::ALL {
        assert!(!lane.capabilities().uses_rustc);
        assert!(lane.capabilities().deterministic_fp);
    }
    // Signaling NaN and negative payload NaN must collapse to exact canonical quiet NaN
    assert_eq!(canonicalize_f64_bits(0x7FF0_0000_0000_0001), CANONICAL_F64_NAN_BITS);
    assert_eq!(canonicalize_f64_bits(0xFFFF_FFFF_FFFF_FFFF), CANONICAL_F64_NAN_BITS);
    // R-03 BoundsFault trap code must exist at 0x0015
    assert_eq!(TrapCode::from_u16(0x0015), Some(TrapCode::BoundsFault));
}

#[test]
fn rt_50_ct_downward_closure_blocks_indirect_port_and_secret_branches() {
    let fns = vec![
        CtFunction {
            name: "ecdsa_sign".into(),
            is_ct_entry: true,
            ops: vec![CtOp::DirectCall { callee: "scalar_mul".into() }],
        },
        CtFunction {
            name: "scalar_mul".into(),
            is_ct_entry: false,
            ops: vec![
                CtOp::Branch { cond_secret: true },
                CtOp::Load { index_secret: true },
                CtOp::DivRem { operand_secret: true },
                CtOp::IndirectPortCall { port_name: "CurvePort".into() },
            ],
        },
    ];
    let res = run_ct_closure_pass(&fns);
    assert!(res.ct_section_functions.contains("scalar_mul"));
    assert!(res.violations.iter().any(|v| matches!(v, CtViolation::GCt1SecretBranch { .. })));
    assert!(res.violations.iter().any(|v| matches!(v, CtViolation::GCt2SecretMemIndex { .. })));
    assert!(res.violations.iter().any(|v| matches!(v, CtViolation::GCt3SecretVarLatencyDiv { .. })));
    assert!(res.violations.iter().any(|v| matches!(v, CtViolation::GCt4IndirectCallInCt { .. })));
}

#[test]
fn rt_51_gfabi1_24b_outcome4_zero_pad_and_zst_sentinel() {
    let o4 = outcome4_canonical_layout();
    assert_eq!(o4.total_size, 24);
    assert_eq!(o4.zero_pad_ranges, vec![(1, 8)]);

    let zst = compute_struct_layout(&[]);
    assert_eq!(zst.total_size, 1);
    assert!(zst.is_zst_sentinel);
    assert!(build_vwt("Marker", &zst).is_noop_zst);

    let rec = compute_struct_layout(&[
        AbiField { name: "flag".into(), size: 1, align: 1, is_zst: false },
        AbiField { name: "val".into(), size: 8, align: 8, is_zst: false },
    ]);
    assert_eq!(rec.field_offsets[0].1, 0);
    assert_eq!(rec.field_offsets[1].1, 8);
    assert_eq!(rec.zero_pad_ranges, vec![(1, 8)]);
}

#[test]
fn rt_52_direct_native_wasm_and_spirv_emitters_enforce_hardening() {
    let mut x86 = X86Encoder::new();
    x86.endbr64();
    x86.cmovne_rax_rsi();
    x86.ret();
    assert_eq!(&x86.finish()[..4], &X86Encoder::ENDBR64);

    let mut a64 = A64Encoder::new();
    a64.bti_c();
    a64.csel_x(0, 1, 2, 0);
    a64.ret();
    assert_eq!(&a64.finish()[..4], &A64Encoder::BTI_C.to_le_bytes());

    let mut rv = Rv64Encoder::new();
    rv.xor(10, 10, 11);
    rv.ret();
    assert_eq!(rv.finish().len(), 8);

    let mut wasm = WasmDetEmitter::new("entry", 32);
    assert!(wasm.set_body_ops(vec![0xFE, 0x00, 0x0B]).is_err());
    assert_eq!(&wasm.emit()[..4], b"\0asm");

    let spv = SpirvEmitter::emit_minimal_compute_kernel();
    assert_eq!(spv[0], SpirvEmitter::MAGIC);
}
