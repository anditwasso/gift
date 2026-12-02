// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Round 7 Track D07 integration tests for `UpqVm` float/cast/enum/switch/`.rodata`,
//! `c_abi` buffer/zero-pad/secret boundary hardening, and `dst_runtime` frame export.

use gift_ir::module::{CmpPred, IrFnSig, TY_I64, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqFunctionArena,
    UpqNode, ZoneTag,
};

use gift_runtime::arena::AllocKind;
use gift_runtime::async_sched::SchedulerConfig;
use gift_runtime::c_abi::{
    ABI_CAP_ARENA, ABI_CAP_FS_WRITE, HostCallFrame, HostOpCode, HostStatus, MAX_ABI_BUFFER_BYTES,
    NativeHostRuntime, verify_zero_pad_result,
};
use gift_runtime::dst_runtime::{SimFault, SimRuntime};
use gift_runtime::os_runtime::OsCapabilities;
use gift_runtime::vm::{UpqVm, VmError, VmTypedValue};

#[path = "../../../tests/support/scratch.rs"]
mod scratch;

fn meta(enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    )
}

fn imm64_node(op: OpCode, bits: u64) -> UpqNode {
    UpqNode::new(
        op,
        meta(OperandEnc::Imm64),
        NodeFlags::EMPTY,
        bits as u32,
        (bits >> 32) as u32,
        0,
    )
}

fn inline_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
    UpqNode::new(op, meta(OperandEnc::Inline3), NodeFlags::EMPTY, a, b, c)
}

fn fn_sig(fn_def_id: u64, name: &str, param_count: u32) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count,
        param_types: vec![TY_I64; param_count as usize],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

fn make_single_fn_module(name: &str, nodes: Vec<UpqNode>) -> UpqModule {
    let mut module = UpqModule::new(name);
    let fn_id = 1u64;
    module.fn_sigs.push(fn_sig(fn_id, "main", 0));
    let mut arena = UpqFunctionArena::new(fn_id, 1);
    for node in nodes {
        let _ = arena.push_node(node, TY_I64, DebugSpan::DUMMY);
    }
    module.functions.push(arena);
    module.entry_fn_id = Some(fn_id);
    module
}

#[test]
fn vm_float_arithmetic_and_canonical_nan() {
    let module = make_single_fn_module(
        "float_add",
        vec![
            imm64_node(OpCode::ConstFloat, 1.5_f64.to_bits()),
            imm64_node(OpCode::ConstFloat, 2.5_f64.to_bits()),
            inline_node(OpCode::FAdd, 0, 1, 0),
            inline_node(OpCode::Return, 2, 0, 0),
        ],
    );
    let res = UpqVm::new().run_module(&module).expect("fadd succeeds");
    assert_eq!(res.exit_value as u64, 4.0_f64.to_bits());

    let nan_mod = make_single_fn_module(
        "float_nan",
        vec![
            imm64_node(OpCode::ConstFloat, 0.0_f64.to_bits()),
            imm64_node(OpCode::ConstFloat, 0.0_f64.to_bits()),
            inline_node(OpCode::FDiv, 0, 1, 0),
            inline_node(OpCode::Return, 2, 0, 0),
        ],
    );
    let nan_res = UpqVm::new()
        .run_module(&nan_mod)
        .expect("fdiv nan canonicalized");
    assert_eq!(
        nan_res.exit_value as u64,
        VmTypedValue::CANONICAL_QNAN_F64_BITS
    );

    let cmp_mod = make_single_fn_module(
        "float_cmp",
        vec![
            imm64_node(OpCode::ConstFloat, 1.5_f64.to_bits()),
            imm64_node(OpCode::ConstFloat, 2.5_f64.to_bits()),
            inline_node(OpCode::FCmp, 0, 1, CmpPred::LtS as u32),
            inline_node(OpCode::Return, 2, 0, 0),
        ],
    );
    let cmp_res = UpqVm::new().run_module(&cmp_mod).expect("fcmp succeeds");
    assert_eq!(cmp_res.exit_value, 1);
}

#[test]
fn vm_scalar_casts_and_float_to_int_nan_trap() {
    let sext_mod = make_single_fn_module(
        "sext8",
        vec![
            imm64_node(OpCode::ConstInt, 0xFF),
            inline_node(OpCode::SExt, 0, 8, 0),
            inline_node(OpCode::Return, 1, 0, 0),
        ],
    );
    assert_eq!(
        UpqVm::new().run_module(&sext_mod).expect("sext").exit_value,
        -1
    );

    let zext_mod = make_single_fn_module(
        "zext8",
        vec![
            imm64_node(OpCode::ConstInt, (-1i64) as u64),
            inline_node(OpCode::ZExt, 0, 8, 0),
            inline_node(OpCode::Return, 1, 0, 0),
        ],
    );
    assert_eq!(
        UpqVm::new().run_module(&zext_mod).expect("zext").exit_value,
        255
    );

    let trunc_mod = make_single_fn_module(
        "trunc8",
        vec![
            imm64_node(OpCode::ConstInt, 0x1234),
            inline_node(OpCode::Trunc, 0, 8, 0),
            inline_node(OpCode::Return, 1, 0, 0),
        ],
    );
    assert_eq!(
        UpqVm::new()
            .run_module(&trunc_mod)
            .expect("trunc")
            .exit_value,
        0x34
    );

    let roundtrip = make_single_fn_module(
        "int_float_roundtrip",
        vec![
            imm64_node(OpCode::ConstInt, 42),
            inline_node(OpCode::IntToFloat, 0, 0, 0),
            inline_node(OpCode::FloatToInt, 1, 0, 0),
            inline_node(OpCode::Return, 2, 0, 0),
        ],
    );
    assert_eq!(
        UpqVm::new()
            .run_module(&roundtrip)
            .expect("roundtrip")
            .exit_value,
        42
    );

    let nan_cast = make_single_fn_module(
        "float_to_int_nan",
        vec![
            imm64_node(OpCode::ConstFloat, VmTypedValue::CANONICAL_QNAN_F64_BITS),
            inline_node(OpCode::FloatToInt, 0, 0, 0),
            inline_node(OpCode::Return, 1, 0, 0),
        ],
    );
    assert_eq!(
        UpqVm::new().run_module(&nan_cast),
        Err(VmError::IntOverflow)
    );
}

#[test]
fn vm_enum_and_rodata_write_stdout_with_fail_closed_traps() {
    let enum_mod = make_single_fn_module(
        "enum_ops",
        vec![
            imm64_node(OpCode::ConstInt, 99),
            inline_node(OpCode::EnumNew, 3, 0, NodeId::NONE.raw()),
            inline_node(OpCode::EnumTag, 1, 0, 0),
            inline_node(OpCode::EnumPayload, 1, 0, 0),
            inline_node(OpCode::IAdd, 2, 3, 0),
            inline_node(OpCode::Return, 4, 0, 0),
        ],
    );
    assert_eq!(
        UpqVm::new().run_module(&enum_mod).expect("enum").exit_value,
        102
    );

    let mut ro_mod = UpqModule::new("rodata_stdout");
    ro_mod.fn_sigs.push(fn_sig(1, "main", 0));
    ro_mod.fn_sigs.push(fn_sig(2, "__gift_write_stdout", 1));
    let mut arena = UpqFunctionArena::new(1, 1);
    let sym = arena.push_node(
        inline_node(OpCode::ConstSym, 0, 5, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let _call = arena.push_node(
        inline_node(OpCode::Call, 2, sym.raw(), NodeId::NONE.raw()),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let zero = arena.push_node(imm64_node(OpCode::ConstInt, 0), TY_I64, DebugSpan::DUMMY);
    let _ret = arena.push_node(
        inline_node(OpCode::Return, zero.raw(), 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    ro_mod.functions.push(arena);
    ro_mod.entry_fn_id = Some(1);

    let vm_ok = UpqVm::new().with_rodata(b"hello world".to_vec());
    assert_eq!(vm_ok.rodata(), b"hello world");
    let run = vm_ok.run_module(&ro_mod).expect("rodata stdout succeeds");
    assert_eq!(run.stdout, "hello\n");

    let vm_oob = UpqVm::new().with_rodata(b"hi".to_vec());
    assert_eq!(vm_oob.run_module(&ro_mod), Err(VmError::Trap(0x0015)));

    let vm_bad_utf8 = UpqVm::new().with_rodata(vec![0xFF, 0xFE, 0xFD, 0xFC, 0xFB]);
    assert_eq!(
        vm_bad_utf8.run_module(&ro_mod),
        Err(VmError::Trap(u16::MAX))
    );
}

#[test]
fn c_abi_enforces_zero_pad_secret_guard_and_max_buffer_bytes() {
    let sandbox = scratch::ScratchDir::new("r7_vm_abi").expect("create C ABI test sandbox");
    let mut rt = NativeHostRuntime::with_sandbox(
        256,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::allow_all(),
    );
    let cap = rt
        .issue_capability(ABI_CAP_ARENA | ABI_CAP_FS_WRITE)
        .expect("mint cap");

    // Secret allocated directly via arena_mut() must still fail closed with SecretBoundaryViolation (-16).
    let secret_handle = rt
        .arena_mut()
        .alloc(8, AllocKind::Secret)
        .expect("secret alloc");
    assert!(rt.arena().is_secret(secret_handle));
    let (res, _) =
        rt.call_with_handle(cap, HostCallFrame::arena_read_i64(0, secret_handle, 0), &[]);
    assert_eq!(res.status, HostStatus::SecretBoundaryViolation.code());
    assert!(verify_zero_pad_result(&res));

    // Oversized FS write payload (> MAX_ABI_BUFFER_BYTES) must fail closed with PayloadTooLarge.
    let huge = vec![b'a'; MAX_ABI_BUFFER_BYTES + 1];
    let write_frame = HostCallFrame::new(HostOpCode::FsWriteAtomic, ABI_CAP_FS_WRITE, 5, 0, 0);
    let (res_huge, _) = rt.call_with_handle(cap, write_frame, &huge);
    assert_eq!(res_huge.status, HostStatus::PayloadTooLarge.code());
    assert!(verify_zero_pad_result(&res_huge));
}

#[test]
fn dst_runtime_exports_gftrec01_frames() {
    let mut sim = SimRuntime::new(0x1234);
    sim.schedule_with_fault(10, "node_a", 7, SimFault::None);
    sim.schedule_with_fault(20, "node_b", 9, SimFault::NetworkDrop);
    assert_eq!(sim.drain_all(), 2);

    let frames = sim.export_gftrec01_frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].0, 0);
    assert_eq!(frames[0].1, 10);
    assert!(!frames[0].2.is_empty());
    assert_eq!(frames[1].0, 1);
    assert_eq!(frames[1].1, 20);
}
