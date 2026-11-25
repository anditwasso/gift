#![forbid(unsafe_code)]
//! Stage 10: Zero-WASI Pure Component Policy Gate & `Wasmtime` 5-Cap Config Verifier.
//!
//! Aligned with Turn 21 Stage 10 & Vol. 6 §9:
//! - Enforces pure `wasm32-unknown-unknown` guest components with zero `wasi:*`
//!   ambient authority imports, zero floating-point operations, and zero SIMD.
//! - Verifies all 5 `Wasmtime` host hard resource caps (`max_memories == 1`,
//!   `max_tables == 1`, `max_instances == 1`, `consume_fuel == true`,
//!   `trap_on_grow_failure == true`) plus deterministic execution locks
//!   (`cranelift_nan_canonicalization == true`, `wasm_relaxed_simd == false`).
//!
//! Pure, deterministic, zero-float, `#![forbid(unsafe_code)]`, strictly
//! `BTreeMap`/`BTreeSet`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Required compilation target triple for Zero-WASI pure Gift components.
pub const REQUIRED_GUEST_TARGET_TRIPLE: &str = "wasm32-unknown-unknown";

/// Hard cap on linear memories per Wasmtime store/instance.
pub const REQUIRED_MAX_MEMORIES: u32 = 1;

/// Hard cap on tables per Wasmtime store/instance.
pub const REQUIRED_MAX_TABLES: u32 = 1;

/// Hard cap on instances per Wasmtime store.
pub const REQUIRED_MAX_INSTANCES: u32 = 1;

/// Static manifest describing a compiled WebAssembly guest component prior to
/// admission into the Stage 10 Zero-WASI host sandbox.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WasmGuestManifest {
    pub target_triple: String,
    pub imports: Vec<String>,
    pub uses_float_ops: bool,
    pub uses_simd_ops: bool,
}

impl WasmGuestManifest {
    /// Constructs a compliant Zero-WASI pure guest manifest for `wasm32-unknown-unknown`.
    pub fn pure_component(imports: Vec<String>) -> Self {
        Self {
            target_triple: REQUIRED_GUEST_TARGET_TRIPLE.to_owned(),
            imports,
            uses_float_ops: false,
            uses_simd_ops: false,
        }
    }
}

/// Host-side `Wasmtime` engine and `StoreLimits` configuration audited before
/// instantiating any untrusted or pure Gift WebAssembly component.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WasmHostConfig {
    pub cranelift_nan_canonicalization: bool,
    pub wasm_relaxed_simd: bool,
    pub consume_fuel: bool,
    pub max_memories: u32,
    pub max_tables: u32,
    pub max_instances: u32,
    pub trap_on_grow_failure: bool,
}

impl WasmHostConfig {
    /// Returns the Stage 10 locked `Wasmtime` configuration satisfying all 5
    /// hard resource caps and deterministic execution flags.
    pub fn locked_default() -> Self {
        Self {
            cranelift_nan_canonicalization: true,
            wasm_relaxed_simd: false,
            consume_fuel: true,
            max_memories: REQUIRED_MAX_MEMORIES,
            max_tables: REQUIRED_MAX_TABLES,
            max_instances: REQUIRED_MAX_INSTANCES,
            trap_on_grow_failure: true,
        }
    }
}

/// Deterministic summary produced by `audit_stage10_wasm_policy`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WasmPolicyAuditReport {
    pub guest_ok: bool,
    pub host_ok: bool,
    pub allowed_imports: BTreeSet<String>,
    pub violations: BTreeMap<String, Vec<String>>,
}

/// Returns `true` if the given import identifier references any WASI interface
/// (e.g., `wasi:*` Component Model packages or legacy `wasi_snapshot_preview*`
/// / `wasi_unstable` preview modules).
pub fn is_wasi_import(import_name: &str) -> bool {
    let normalized = import_name.trim().to_ascii_lowercase();
    normalized.starts_with("wasi:")
        || normalized.starts_with("wasi_")
        || normalized.starts_with("wasi/")
        || normalized == "wasi"
}

/// Audits a `WasmGuestManifest` against the Stage 10 Zero-WASI Pure Component
/// Policy Gate:
/// 1. `target_triple` must be exactly `"wasm32-unknown-unknown"`.
/// 2. Zero `wasi:*` (or legacy `wasi_*`) imports are permitted.
/// 3. `uses_float_ops` must be `false`.
/// 4. `uses_simd_ops` must be `false`.
///
/// Returns `Ok(())` when all checks pass, or `Err(violations)` containing
/// deterministic, human-readable diagnostic messages for every violation.
pub fn audit_zero_wasi_guest(m: &WasmGuestManifest) -> Result<(), Vec<String>> {
    let mut violations = Vec::new();

    if m.target_triple != REQUIRED_GUEST_TARGET_TRIPLE {
        violations.push(format!(
            "TargetTripleViolation: expected `{REQUIRED_GUEST_TARGET_TRIPLE}`, found `{}`",
            m.target_triple
        ));
    }

    let forbidden_wasi_imports: BTreeSet<String> = m
        .imports
        .iter()
        .filter(|imp| is_wasi_import(imp))
        .map(|imp| imp.trim().to_owned())
        .collect();

    for imp in forbidden_wasi_imports {
        violations.push(format!(
            "ForbiddenWasiImport: zero-WASI pure component cannot import `{imp}`"
        ));
    }

    if m.uses_float_ops {
        violations.push(
            "ForbiddenFloatOps: zero-WASI pure component must not use floating-point operations"
                .to_owned(),
        );
    }

    if m.uses_simd_ops {
        violations.push(
            "ForbiddenSimdOps: zero-WASI pure component must not use WebAssembly SIMD operations"
                .to_owned(),
        );
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Audits a `WasmHostConfig` against the Stage 10 `Wasmtime` 5-Cap Config
/// Verifier and determinism locks:
/// 1. `max_memories == 1`
/// 2. `max_tables == 1`
/// 3. `max_instances == 1`
/// 4. `consume_fuel == true`
/// 5. `trap_on_grow_failure == true`
/// 6. `cranelift_nan_canonicalization == true`
/// 7. `wasm_relaxed_simd == false`
///
/// Returns `Ok(())` when all hard caps and determinism locks hold, or
/// `Err(violations)` listing every unmet requirement in deterministic order.
pub fn audit_wasmtime_host_hard_caps(cfg: &WasmHostConfig) -> Result<(), Vec<String>> {
    let mut violations = Vec::new();

    if cfg.max_memories != REQUIRED_MAX_MEMORIES {
        violations.push(format!(
            "HardCapMaxMemoriesViolation: expected `max_memories == {REQUIRED_MAX_MEMORIES}`, found `{}`",
            cfg.max_memories
        ));
    }

    if cfg.max_tables != REQUIRED_MAX_TABLES {
        violations.push(format!(
            "HardCapMaxTablesViolation: expected `max_tables == {REQUIRED_MAX_TABLES}`, found `{}`",
            cfg.max_tables
        ));
    }

    if cfg.max_instances != REQUIRED_MAX_INSTANCES {
        violations.push(format!(
            "HardCapMaxInstancesViolation: expected `max_instances == {REQUIRED_MAX_INSTANCES}`, found `{}`",
            cfg.max_instances
        ));
    }

    if !cfg.consume_fuel {
        violations.push(
            "HardCapConsumeFuelViolation: `consume_fuel` must be `true` to enforce bounded execution"
                .to_owned(),
        );
    }

    if !cfg.trap_on_grow_failure {
        violations.push(
            "HardCapTrapOnGrowFailureViolation: `trap_on_grow_failure` must be `true` to prevent unchecked OOM continuation"
                .to_owned(),
        );
    }

    if !cfg.cranelift_nan_canonicalization {
        violations.push(
            "DeterminismNanCanonicalizationViolation: `cranelift_nan_canonicalization` must be `true`"
                .to_owned(),
        );
    }

    if cfg.wasm_relaxed_simd {
        violations.push(
            "DeterminismRelaxedSimdViolation: `wasm_relaxed_simd` must be `false`"
                .to_owned(),
        );
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Runs both the Zero-WASI guest audit and the `Wasmtime` 5-cap host audit,
/// returning a deterministic `WasmPolicyAuditReport` keyed by `"guest"` and `"host"`.
pub fn audit_stage10_wasm_policy(
    guest: &WasmGuestManifest,
    host: &WasmHostConfig,
) -> Result<WasmPolicyAuditReport, WasmPolicyAuditReport> {
    let mut violations: BTreeMap<String, Vec<String>> = BTreeMap::new();

    let guest_ok = match audit_zero_wasi_guest(guest) {
        Ok(()) => true,
        Err(errs) => {
            violations.insert("guest".to_owned(), errs);
            false
        }
    };

    let host_ok = match audit_wasmtime_host_hard_caps(host) {
        Ok(()) => true,
        Err(errs) => {
            violations.insert("host".to_owned(), errs);
            false
        }
    };

    let allowed_imports: BTreeSet<String> = guest
        .imports
        .iter()
        .filter(|imp| !is_wasi_import(imp))
        .map(|imp| imp.trim().to_owned())
        .collect();

    let report = WasmPolicyAuditReport {
        guest_ok,
        host_ok,
        allowed_imports,
        violations,
    };

    if report.guest_ok && report.host_ok {
        Ok(report)
    } else {
        Err(report)
    }
}
