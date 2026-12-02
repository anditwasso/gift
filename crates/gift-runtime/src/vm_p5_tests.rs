// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `vm` (part 5).

use super::tests_p1::{Tb, sig, temp_sandbox_dir};
use super::*;

#[test]
fn std_host_calls_fail_closed_without_host_or_when_unregistered() {
    const FN_MAIN: u64 = 1;
    const FN_HOST: u64 = 2;

    let build_host_call_mod = |callee: &str| {
        let (mut b, _) = Tb::entry();
        let v = b.call_ext(FN_HOST, &[], false);
        b.ret(v.raw());
        let mut m = UpqModule::new("host_call_fail_closed");
        m.effect_names.push(String::from("std.time"));
        let mut main_sig = sig(FN_MAIN, "main", 0);
        main_sig.declared_effects.push(0);
        m.fn_sigs.extend([main_sig, sig(FN_HOST, callee, 0)]);
        m.functions.push(b.0.finish(FN_MAIN, 1));
        m.entry_fn_id = Some(FN_MAIN);
        m
    };

    // 1. Missing RuntimeHost (host.is_none()) MUST fail closed even with allow_all gate.
    let clock_mod = build_host_call_mod("std.time.monotonic_ns");
    assert!(matches!(
        UpqVm::new()
            .with_gate(CapabilityGate::allow_all())
            .run_module(&clock_mod),
        Err(VmError::CapabilityDenied(_))
    ));

    // 2. Unregistered std.* host call MUST fail closed even with a live RuntimeHost.
    let sandbox = temp_sandbox_dir("unregistered_host_call");
    let caps = OsCapabilities::deny_all().with_clock_monotonic(true);
    let mut host = RuntimeHost::new(&sandbox).with_capabilities(caps);
    let unknown_mod = build_host_call_mod("std.time.unregistered_op");
    assert!(matches!(
        host.run_module(&unknown_mod),
        Err(VmError::CapabilityDenied(_))
    ));
    let _ = std::fs::remove_dir_all(&sandbox);
}

#[test]
fn vm_typed_value_variants_and_canonical_nan() {
    let cases = [
        (VmTypedValue::I8(-8), Ok(-8)),
        (VmTypedValue::I16(-16), Ok(-16)),
        (VmTypedValue::I32(-32), Ok(-32)),
        (VmTypedValue::I64(64), Ok(64)),
        (VmTypedValue::I128(128), Ok(128)),
        (VmTypedValue::U8(8), Ok(8)),
        (VmTypedValue::U16(16), Ok(16)),
        (VmTypedValue::U32(32), Ok(32)),
        (VmTypedValue::U64(64), Ok(64)),
        (VmTypedValue::U128(128), Ok(128)),
        (VmTypedValue::Bool(true), Ok(1)),
        (VmTypedValue::Bool(false), Ok(0)),
        (VmTypedValue::U64(u64::MAX), Err(VmError::IntOverflow)),
        (VmTypedValue::I128(i128::MAX), Err(VmError::IntOverflow)),
        (VmTypedValue::U128(u128::MAX), Err(VmError::IntOverflow)),
        (VmTypedValue::F32(1.5), Err(VmError::Trap(u16::MAX))),
        (VmTypedValue::F64(2.5), Err(VmError::Trap(u16::MAX))),
        (
            VmTypedValue::RodataSlice { offset: 0, len: 4 },
            Err(VmError::Trap(u16::MAX)),
        ),
    ];
    for (val, expected) in cases {
        assert_eq!(val.to_i64_checked(), expected);
    }

    let qnan32 = VmTypedValue::canonical_f32(f32::from_bits(0x7FC0_1234));
    match qnan32 {
        VmTypedValue::F32(f) => assert_eq!(f.to_bits(), VmTypedValue::CANONICAL_QNAN_F32_BITS),
        other => panic!("expected F32, got {other:?}"),
    }
    let qnan64 = VmTypedValue::canonical_f64(f64::from_bits(0x7FF8_0000_0000_1234));
    match qnan64 {
        VmTypedValue::F64(f) => assert_eq!(f.to_bits(), VmTypedValue::CANONICAL_QNAN_F64_BITS),
        other => panic!("expected F64, got {other:?}"),
    }
}

#[test]
fn upq_vm_rodata_string_table_lookup_and_fail_closed_bounds() {
    let vm = UpqVm::new();
    let mut rodata = Vec::new();
    rodata.extend_from_slice(b"hello, gift");
    rodata.extend_from_slice(&[0xFF, 0xFE]); // invalid UTF-8 tail

    assert_eq!(
        vm.lookup_rodata_str(&rodata, 0, 11)
            .expect("valid rodata str"),
        "hello, gift"
    );
    assert_eq!(
        vm.lookup_rodata_str(&rodata, 7, 4).expect("valid subslice"),
        "gift"
    );
    assert_eq!(
        vm.lookup_rodata_str(&rodata, 0, 0).expect("empty slice"),
        ""
    );
    assert_eq!(
        vm.lookup_rodata_value(&rodata, VmTypedValue::RodataSlice { offset: 0, len: 5 })
            .expect("resolve RodataSlice"),
        "hello"
    );

    // Out-of-bounds and overflow fail closed with ArithFault::BoundsFault (0x0015).
    assert_eq!(
        vm.lookup_rodata_str(&rodata, 0, 99),
        Err(VmError::Trap(0x0015))
    );
    assert_eq!(
        vm.lookup_rodata_bytes(&rodata, u32::MAX, 2),
        Err(VmError::Trap(0x0015))
    );

    // Invalid UTF-8 and non-slice descriptors fail closed.
    assert_eq!(
        vm.lookup_rodata_str(&rodata, 11, 2),
        Err(VmError::Trap(u16::MAX))
    );
    assert_eq!(
        vm.lookup_rodata_value(&rodata, VmTypedValue::I64(42)),
        Err(VmError::Trap(u16::MAX))
    );
}
