#![forbid(unsafe_code)]
//! Gate 28.5 Integration Tests:
//! - Stage 10 Zero-WASI Pure Component Policy Gate (`audit_zero_wasi_guest`)
//! - Stage 10 `Wasmtime` 5-Cap Config Verifier (`audit_wasmtime_host_hard_caps`)
//! - Combined deterministic audit report (`audit_stage10_wasm_policy`)

use std::collections::BTreeSet;

use gift_author_kernel::wasm_gate::{
    REQUIRED_GUEST_TARGET_TRIPLE, REQUIRED_MAX_INSTANCES, REQUIRED_MAX_MEMORIES,
    REQUIRED_MAX_TABLES, WasmGuestManifest, WasmHostConfig, audit_stage10_wasm_policy,
    audit_wasmtime_host_hard_caps, audit_zero_wasi_guest,
};

#[test]
fn gate28_5_valid_pure_component_and_locked_host_config_pass() {
    let guest = WasmGuestManifest {
        target_triple: REQUIRED_GUEST_TARGET_TRIPLE.to_owned(),
        imports: vec![
            "gift:host/step-scratch@1.0.0".to_owned(),
            "gift:host/deterministic-log@1.0.0".to_owned(),
        ],
        uses_float_ops: false,
        uses_simd_ops: false,
    };

    let host = WasmHostConfig {
        cranelift_nan_canonicalization: true,
        wasm_relaxed_simd: false,
        consume_fuel: true,
        max_memories: REQUIRED_MAX_MEMORIES,
        max_tables: REQUIRED_MAX_TABLES,
        max_instances: REQUIRED_MAX_INSTANCES,
        trap_on_grow_failure: true,
    };

    assert_eq!(host, WasmHostConfig::locked_default());
    assert_eq!(audit_zero_wasi_guest(&guest), Ok(()));
    assert_eq!(audit_wasmtime_host_hard_caps(&host), Ok(()));

    let report = audit_stage10_wasm_policy(&guest, &host)
        .expect("pure wasm32-unknown-unknown component and locked host config must pass");
    assert!(report.guest_ok);
    assert!(report.host_ok);
    assert!(report.violations.is_empty());
    assert_eq!(
        report.allowed_imports,
        BTreeSet::from([
            "gift:host/deterministic-log@1.0.0".to_owned(),
            "gift:host/step-scratch@1.0.0".to_owned(),
        ])
    );
}

#[test]
fn gate28_5_rejects_wasi_imports_and_impure_guest_capabilities() {
    let guest_with_wasi = WasmGuestManifest {
        target_triple: "wasm32-unknown-unknown".to_owned(),
        imports: vec![
            "wasi:filesystem/types@0.2.0".to_owned(),
            "gift:host/step-scratch@1.0.0".to_owned(),
            "wasi:cli/environment@0.2.0".to_owned(),
            "wasi_snapshot_preview1::fd_write".to_owned(),
        ],
        uses_float_ops: false,
        uses_simd_ops: false,
    };

    let err = audit_zero_wasi_guest(&guest_with_wasi)
        .expect_err("WASI imports must be rejected by the Zero-WASI gate");
    assert_eq!(err.len(), 3);
    assert!(err[0].contains("wasi:cli/environment@0.2.0"));
    assert!(err[1].contains("wasi:filesystem/types@0.2.0"));
    assert!(err[2].contains("wasi_snapshot_preview1::fd_write"));

    let impure_guest = WasmGuestManifest {
        target_triple: "wasm32-wasip2".to_owned(),
        imports: vec!["wasi:clocks/wall-clock@0.2.0".to_owned()],
        uses_float_ops: true,
        uses_simd_ops: true,
    };

    let impure_err = audit_zero_wasi_guest(&impure_guest)
        .expect_err("wrong target triple, WASI import, floats, and SIMD must all be rejected");
    assert_eq!(impure_err.len(), 4);
    assert!(impure_err.iter().any(|e| e.contains("TargetTripleViolation")));
    assert!(impure_err.iter().any(|e| e.contains("ForbiddenWasiImport")));
    assert!(impure_err.iter().any(|e| e.contains("ForbiddenFloatOps")));
    assert!(impure_err.iter().any(|e| e.contains("ForbiddenSimdOps")));
}

#[test]
fn gate28_5_rejects_multi_memory_and_resource_hard_cap_violations() {
    let mut multi_mem_host = WasmHostConfig::locked_default();
    multi_mem_host.max_memories = 10_000;

    let err = audit_wasmtime_host_hard_caps(&multi_mem_host)
        .expect_err("multi-memory host config (max_memories: 10000) must be rejected");
    assert_eq!(err.len(), 1);
    assert!(err[0].contains("HardCapMaxMemoriesViolation"));
    assert!(err[0].contains("10000"));

    let mut uncapped_host = WasmHostConfig::locked_default();
    uncapped_host.max_memories = 10_000;
    uncapped_host.max_tables = 8;
    uncapped_host.max_instances = 16;
    uncapped_host.trap_on_grow_failure = false;

    let errs = audit_wasmtime_host_hard_caps(&uncapped_host)
        .expect_err("all violated resource hard caps must be reported");
    assert_eq!(errs.len(), 4);
    assert!(errs.iter().any(|e| e.contains("HardCapMaxMemoriesViolation")));
    assert!(errs.iter().any(|e| e.contains("HardCapMaxTablesViolation")));
    assert!(errs.iter().any(|e| e.contains("HardCapMaxInstancesViolation")));
    assert!(errs.iter().any(|e| e.contains("HardCapTrapOnGrowFailureViolation")));
}

#[test]
fn gate28_5_rejects_missing_fuel_metering_and_nondeterministic_flags() {
    let mut no_fuel_host = WasmHostConfig::locked_default();
    no_fuel_host.consume_fuel = false;

    let err = audit_wasmtime_host_hard_caps(&no_fuel_host)
        .expect_err("missing fuel metering must be rejected");
    assert_eq!(err.len(), 1);
    assert!(err[0].contains("HardCapConsumeFuelViolation"));

    let mut nondet_host = WasmHostConfig::locked_default();
    nondet_host.consume_fuel = false;
    nondet_host.cranelift_nan_canonicalization = false;
    nondet_host.wasm_relaxed_simd = true;

    let errs = audit_wasmtime_host_hard_caps(&nondet_host)
        .expect_err("missing fuel, disabled NaN canonicalization, and relaxed SIMD must all fail");
    assert_eq!(errs.len(), 3);
    assert!(errs.iter().any(|e| e.contains("HardCapConsumeFuelViolation")));
    assert!(errs.iter().any(|e| e.contains("DeterminismNanCanonicalizationViolation")));
    assert!(errs.iter().any(|e| e.contains("DeterminismRelaxedSimdViolation")));
}

#[test]
fn gate28_5_combined_policy_audit_reports_deterministic_guest_and_host_failures() {
    let bad_guest = WasmGuestManifest::pure_component(vec![
        "wasi:io/streams@0.2.0".to_owned(),
        "gift:host/pure-math@1.0.0".to_owned(),
    ]);
    let mut bad_host = WasmHostConfig::locked_default();
    bad_host.max_memories = 10_000;
    bad_host.consume_fuel = false;

    let report = audit_stage10_wasm_policy(&bad_guest, &bad_host)
        .expect_err("combined policy audit must fail when either guest or host violates Stage 10");
    assert!(!report.guest_ok);
    assert!(!report.host_ok);
    assert_eq!(
        report.allowed_imports,
        BTreeSet::from(["gift:host/pure-math@1.0.0".to_owned()])
    );
    assert_eq!(report.violations.get("guest").map(Vec::len), Some(1));
    assert_eq!(report.violations.get("host").map(Vec::len), Some(2));
}
