// SPDX-License-Identifier: MPL-2.0
//! Red-Team Integration Tests: RT-49 .. RT-52 (6-Lane Direct-IR, NaN, CT, GFABI1).

#![forbid(unsafe_code)]

use gift_codegen::abi_gfabi1::{
    AbiField, build_vwt, compute_struct_layout, outcome4_canonical_layout,
};
use gift_codegen::ct_closure::{CtFunction, CtOp, CtViolation, run_ct_closure_pass};
use gift_codegen::lanes::{BackendLane, CANONICAL_F64_NAN_BITS, TrapCode, canonicalize_f64_bits};
use gift_codegen::native_isa::{A64Encoder, Rv64Encoder, X86Encoder};
use gift_codegen::spirv_emit::{SPIRV_MAGIC, compile_module_spirv, validate_spirv_binary};
use gift_codegen::wasm_emit::{
    WASM_MAGIC, WASM_VERSION, compile_module_wasm32, validate_wasm_binary,
};
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

fn build_minimal_entry_module() -> UpqModule {
    const ENTRY_FN_ID: u64 = 1;

    let mut module = UpqModule::new("rt52_minimal");
    module.intern_default_types();
    module.fn_sigs.push(IrFnSig {
        fn_def_id: ENTRY_FN_ID,
        name: String::from("entry"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });

    let mut cfg = CfgBuilder::new();
    let entry_blk = cfg.new_block();
    cfg.switch_to_block(entry_blk);
    let zero = cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            0,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    cfg.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            zero.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    module.functions.push(cfg.finish(ENTRY_FN_ID, 0));
    module.entry_fn_id = Some(ENTRY_FN_ID);
    module
}

#[test]
fn rt_49_six_lane_zero_rustc_and_r02_nan_canonicalization() {
    for lane in BackendLane::ALL {
        assert!(!lane.capabilities().uses_rustc);
        assert!(lane.capabilities().deterministic_fp);
    }
    // Signaling NaN and negative payload NaN must collapse to exact canonical quiet NaN
    assert_eq!(
        canonicalize_f64_bits(0x7FF0_0000_0000_0001),
        CANONICAL_F64_NAN_BITS
    );
    assert_eq!(
        canonicalize_f64_bits(0xFFFF_FFFF_FFFF_FFFF),
        CANONICAL_F64_NAN_BITS
    );
    // R-03 BoundsFault trap code must exist at 0x0015
    assert_eq!(TrapCode::from_u16(0x0015), Some(TrapCode::BoundsFault));
}

#[test]
fn rt_50_ct_downward_closure_blocks_indirect_port_and_secret_branches() {
    let fns = vec![
        CtFunction {
            name: "ecdsa_sign".into(),
            is_ct_entry: true,
            ops: vec![CtOp::DirectCall {
                callee: "scalar_mul".into(),
            }],
        },
        CtFunction {
            name: "scalar_mul".into(),
            is_ct_entry: false,
            ops: vec![
                CtOp::Branch { cond_secret: true },
                CtOp::Load { index_secret: true },
                CtOp::DivRem {
                    operand_secret: true,
                },
                CtOp::IndirectPortCall {
                    port_name: "CurvePort".into(),
                },
            ],
        },
    ];
    let res = run_ct_closure_pass(&fns);
    assert!(res.ct_section_functions.contains("scalar_mul"));
    assert!(
        res.violations
            .iter()
            .any(|v| matches!(v, CtViolation::GCt1SecretBranch { .. }))
    );
    assert!(
        res.violations
            .iter()
            .any(|v| matches!(v, CtViolation::GCt2SecretMemIndex { .. }))
    );
    assert!(
        res.violations
            .iter()
            .any(|v| matches!(v, CtViolation::GCt3SecretVarLatencyDiv { .. }))
    );
    assert!(
        res.violations
            .iter()
            .any(|v| matches!(v, CtViolation::GCt4IndirectCallInCt { .. }))
    );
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
        AbiField {
            name: "flag".into(),
            size: 1,
            align: 1,
            is_zst: false,
        },
        AbiField {
            name: "val".into(),
            size: 8,
            align: 8,
            is_zst: false,
        },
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

    // Wasm-Det hardening: reject forbidden atomic opcode prefix 0xFE in code section
    let mut atomic_wasm = Vec::new();
    atomic_wasm.extend_from_slice(&WASM_MAGIC);
    atomic_wasm.extend_from_slice(&WASM_VERSION.to_le_bytes());
    atomic_wasm.extend_from_slice(&[0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7E]);
    atomic_wasm.extend_from_slice(&[0x03, 0x02, 0x01, 0x00]);
    atomic_wasm.extend_from_slice(&[0x0A, 0x06, 0x01, 0x04, 0x00, 0xFE, 0x00, 0x0B]);
    assert!(validate_wasm_binary(&atomic_wasm).is_err());

    let module = build_minimal_entry_module();
    let wasm = compile_module_wasm32(&module).expect("minimal Wasm-Det module must compile");
    assert_eq!(&wasm[..4], &WASM_MAGIC);
    let wasm_info = validate_wasm_binary(&wasm).expect("emitted Wasm binary must validate");
    assert_eq!(wasm_info.version, WASM_VERSION);
    assert!(wasm_info.within_client_budget);
    assert_eq!(wasm_info.exports, ["entry"]);

    let spv = compile_module_spirv(&module).expect("minimal SPIR-V compute kernel must compile");
    assert_eq!(
        u32::from_le_bytes([spv[0], spv[1], spv[2], spv[3]]),
        SPIRV_MAGIC
    );
    let spv_info = validate_spirv_binary(&spv).expect("emitted SPIR-V binary must validate");
    assert_eq!(spv_info.entry_point_count, 1);
}
