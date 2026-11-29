// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-RULEBOOK-01, SPEC-M4)

//! Unified Single-Source Control Plane IR (`SystemSpecIR`) for Gift P-1.
//!
//! Ends the "10-Island Era" by compiling a single `.gift` system specification
//! (plus optional `gift.toml` workspace/deployment policy) into one deterministic
//! [`SystemSpecIr`] and driving all eight engineering verification engines from
//! that single source of truth:
//!
//!   `ifc_checker` — Mode 3 IFC / TINI non-interference verification
//!
//!   `recovery_algebra` — 6x6 recovery nesting matrix & algebraic law verification
//!
//!   `p1_resilience_runtime` — retry idempotency gate & Zone C resilience wrapper synthesis
//!
//!   `p1_debug_pgo_observability` — static metric cardinality proofs & W3C TraceContext validation
//!
//!   `cps_schema_migration` — monotonic epoch & tombstone-safe persistence schema evolution
//!
//!   `zone_c_ffi_gate` — Zone A/B zero-contamination, taint sanitization & panic containment
//!
//!   `p1_zero_ops_deploy_gen` — distroless Containerfile, K8s Deployment & Prometheus alerts
//!
//!   `p1_supply_chain_pqc` — dependency effect-budget sandbox & Zero-RCE build isolation audit

use crate::cps_schema_migration::{SchemaField, SchemaVersion, validate_schema_evolution};
use crate::debug_pgo_observability::{
    DEFAULT_MAX_SERIES_PER_METRIC, HARD_MAX_SERIES_PER_METRIC, MetricLabelType, MetricSchema,
    W3cTraceContext, check_metric_cardinality,
};
use crate::ifc_checker::{IfcStmt, SecLevel, check_ifc_stmts};
use crate::recovery_algebra::{
    IdempotencyLevel as AlgebraIdempotencyLevel, NestingDecision, RecoveryAlgebraVerifier,
    RecoveryConstruct, RecoveryExpr, RecoveryStaticChecker, Span as RecoverySpan,
    check_nesting_cell,
};
use crate::resilience_runtime::{
    CircuitBreakerConfig, HostPortKind, IdempotencyLevel as RuntimeIdempotencyLevel,
    PortResilienceSpec, PortZone, RetryGateRequest, TargetProfile, emit_port_resilience_wrapper,
    verify_retry_idempotency,
};
use crate::supply_chain_pqc::{
    BuildEnvironmentSnapshot, DepEffectAllowlist, DepEffectObservation,
    WorkspaceEffectSandboxPolicy, ZoneCBuildPolicy, audit_zero_rce_build_policy,
    parse_gift_toml_effect_allowlists, sha256_hex, verify_dependency_effect_budget,
};
use crate::zero_ops_deploy_gen::{ServiceDeploySpec, ZeroOpsBundle, synthesize_zero_ops_bundle};
use crate::zone_c_ffi_gate::{
    ExecutionZone, FfiParam, HostAdapterContract, TaintState, emit_panic_contained_rust_wrapper,
    scan_surface_source_for_zone_c_violations, verify_host_adapter,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const ERR_IR_EMPTY_SOURCE: &str = "E-IR-EMPTY-SOURCE";
const ERR_IR_TOML_ALLOWLIST: &str = "E-IR-TOML-ALLOWLIST";
const ERR_IR_TOML_SYNTAX: &str = "E-IR-TOML-SYNTAX";
#[cfg(test)]
use crate::diagnostic_catalog_ssot::{
    ERR_E_OBS_UNBOUNDED_CARDINALITY, ERR_E_REC_RETRY_NON_IDEMPOTENT,
};
#[cfg(test)]
const ERR_IFC_EXPLICIT_LEAK: &str = "E-IFC-EXPLICIT-LEAK";
#[cfg(test)]
const ERR_OBS_CARDINALITY_PRODUCT: &str = "E-OBS-CARDINALITY-PRODUCT";
#[cfg(test)]
const ERR_SEC_DEP_EFFECT_EXCEEDED: &str = "E-SEC-DEP-EFFECT-EXCEEDED";
#[cfg(test)]
const ERR_TCB_PANIC_UNCONTAINED: &str = "E-TCB-PANIC-UNCONTAINED";
#[cfg(test)]
const ERR_TYP_UNTRUSTED_BYPASS: &str = "E-TYP-UNTRUSTED-BYPASS";
#[cfg(test)]
const ERR_ZON_FFI_IN_ZONE_A: &str = "E-ZON-FFI-IN-ZONE-A";

/// Canonical diagnostic code for persistence schema evolution failures.
pub const ERR_SCHEMA_EVOLUTION: &str = "E-SCH-EVOLUTION-VIOLATION";
/// Canonical diagnostic code for deployment quota / zero-ops manifest failures.
pub const ERR_DEPLOY_QUOTA: &str = "E-OPS-DEPLOY-QUOTA";
/// Canonical diagnostic code for W3C trace context contract failures.
pub const ERR_OBS_TRACE_CONTRACT: &str = "E-OBS-TRACE-CONTRACT";
/// Canonical diagnostic code for recovery algebra law verification failures.
pub const ERR_RECOVERY_ALGEBRA_LAW: &str = "E-REC-ALGEBRA-LAW";

/// Zone A pure deterministic core summary extracted from P-1 source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneALogicSummary {
    pub type_names: Vec<String>,
    pub unit_names: Vec<String>,
    pub fn_names: Vec<String>,
    pub invariant_count: usize,
    pub has_zone_a_pure_core: bool,
    pub source_sha256: String,
}

/// Zone B typed `port` contract declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneBPortContract {
    pub port_name: String,
    pub port_kind: HostPortKind,
    pub operations: BTreeSet<String>,
    pub zone: PortZone,
}

/// Serializable schema field entry for persistence evolution checking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecSchemaField {
    pub tag: u32,
    pub name: String,
    pub ty: String,
    pub tombstoned: bool,
}

/// Persistence schema epoch & evolution policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistenceSchemaPolicy {
    pub current_epoch: u64,
    pub previous_epoch: Option<u64>,
    pub current_fields: BTreeMap<u32, SpecSchemaField>,
    pub previous_fields: BTreeMap<u32, SpecSchemaField>,
}

/// IFC security classification policy (Mode 3 TINI lattice).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IfcSecurityPolicy {
    pub var_levels: BTreeMap<String, SecLevel>,
    pub statements: Vec<IfcStmt>,
    pub initial_pc: SecLevel,
}

/// Retry policy bound to a specific operation and host port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicySpec {
    pub operation: String,
    pub port: HostPortKind,
    pub idempotency: RuntimeIdempotencyLevel,
    pub has_idempotency_key: bool,
    pub max_attempts: u32,
}

/// Serializable recovery nesting check pair `(outer, inner)` evaluated against
/// the 6x6 recovery algebra nesting matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryNestingRule {
    pub outer: String,
    pub inner: String,
}

/// Resilience retry, timeout, bulkhead, CoDel, and circuit-breaker budgets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResilienceBudgetSpec {
    pub retry_policies: Vec<RetryPolicySpec>,
    pub circuit_breaker: CircuitBreakerConfig,
    pub max_concurrent: u32,
    pub target_sojourn_ms: u64,
    pub codel_interval_ms: u64,
    pub retry_base_delay_ms: u64,
    pub retry_max_delay_ms: u64,
    pub retry_budget_ratio_bps: u32,
    pub recovery_nesting_checks: Vec<RecoveryNestingRule>,
}

/// Observability metric cardinality & trace contract specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservabilityContractSpec {
    pub metrics: Vec<MetricSchema>,
    pub w3c_trace_required: bool,
    pub default_series_cap: u64,
}

/// Deployment resource, port, drain, and SLO quotas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentQuotaSpec {
    pub http_port: u16,
    pub drain_deadline_secs: u32,
    pub max_memory_mib: u32,
    pub max_cpu_millicores: u32,
    pub slo_p99_ms: u64,
    pub target_profile: TargetProfile,
}

/// Serializable FFI parameter descriptor for Zone C host adapters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiBoundaryParam {
    pub name: String,
    pub ty: String,
    pub tainted_ingress: bool,
}

/// Declarative Zone C FFI boundary contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneCFfiBoundaryDecl {
    pub adapter_name: String,
    /// One of `"ZoneA"`, `"ZoneB"`, or `"ZoneC"`.
    pub caller_zone: String,
    pub extern_symbol: String,
    pub params: Vec<FfiBoundaryParam>,
    pub return_ty: String,
    pub has_sanitizer: bool,
    pub panic_contained: bool,
    pub uses_raw_ptr: bool,
}

/// Supply-chain effect budget & Zero-RCE build isolation policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplyChainPolicySpec {
    pub workspace_name: String,
    pub fail_closed_on_undeclared_dep: bool,
    pub allowlists: BTreeMap<String, DepEffectAllowlist>,
    pub observations: BTreeMap<String, DepEffectObservation>,
    /// Whether an explicit `[supply_chain]` section in `gift.toml` attested the build environment.
    pub build_policy_configured: bool,
    pub offline_mode: bool,
    pub network_namespace_isolated: bool,
    pub readonly_source_mount: bool,
    pub deny_toml_present: bool,
    pub cargo_deny_passed: bool,
}

/// Unified Single-Source Control Plane IR (`SystemSpecIR`).
///
/// Captures Zone A logic, Zone B `port` contracts, persistence schema evolution,
/// IFC security classification, resilience budgets, observability cardinality bounds,
/// deployment resource/SLO quotas, Zone C FFI boundaries, and supply-chain policy
/// in one deterministic, serializable structure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemSpecIr {
    pub file_label: String,
    pub service_name: String,
    pub binary_name: String,
    pub zone_a: ZoneALogicSummary,
    pub zone_b_ports: Vec<ZoneBPortContract>,
    pub persistence: PersistenceSchemaPolicy,
    pub ifc: IfcSecurityPolicy,
    pub resilience: ResilienceBudgetSpec,
    pub observability: ObservabilityContractSpec,
    pub deployment: DeploymentQuotaSpec,
    pub zone_c_ffi: Vec<ZoneCFfiBoundaryDecl>,
    pub supply_chain: SupplyChainPolicySpec,
    /// Comment-stripped Zone A source scanned by `zone_c_ffi_gate`.
    pub zone_a_source_for_ffi_scan: String,
}

/// Structured diagnostic emitted by a single-source engineering gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SingleSourceDiagnostic {
    pub code: String,
    pub subsystem: String,
    pub message: String,
    pub remediation: String,
}

/// Companion observability contract artifact emitted by the gate runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservabilityGateArtifact {
    pub verified_metrics: BTreeMap<String, u64>,
    pub total_series_budget: u64,
    pub traceparent_sample: String,
}

/// Companion persistence schema migration check artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaMigrationGateArtifact {
    pub passed: bool,
    pub from_epoch: Option<u64>,
    pub to_epoch: u64,
    pub field_count: usize,
    pub detail: String,
}

/// Companion supply-chain & Zero-RCE build policy artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplyChainGateArtifact {
    pub passed: bool,
    pub verified_packages: usize,
    pub build_isolation_compliant: bool,
    pub report_digest_sha256: String,
    pub detail: String,
}

/// Deterministic pass/fail report with structured diagnostics and companion artifacts
/// emitted by [`verify_single_source_engineering_gates`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SingleSourceGateReport {
    pub passed: bool,
    pub service_name: String,
    pub gates_evaluated: usize,
    pub gates_passed: usize,
    pub diagnostics: Vec<SingleSourceDiagnostic>,
    pub deploy_manifest_plan: Option<ZeroOpsBundle>,
    pub observability_contract: ObservabilityGateArtifact,
    pub schema_migration_check: SchemaMigrationGateArtifact,
    pub supply_chain_policy_check: SupplyChainGateArtifact,
    pub resilience_wrappers: BTreeMap<String, String>,
    pub ffi_wrappers: BTreeMap<String, String>,
    pub report_digest_sha256: String,
}

// ============================================================================
// Deterministic Sanitizers & Parsers
// ============================================================================

/// Strips a trailing `//` line comment while respecting `"..."` string literals
/// and backslash escape sequences (`\"` / `\\`), preventing truncation of URLs
/// or string literals containing `//`.
fn strip_line_comment_quote_aware(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Strips a trailing `#` TOML comment while respecting `"..."` basic strings
/// (with backslash escapes) and `'...'` literal strings.
fn strip_toml_comment_quote_aware(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_double = true;
        } else if b == b'\'' {
            in_single = true;
        } else if b == b'#' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn strip_line_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let code_part = strip_line_comment_quote_aware(line);
        out.push_str(code_part);
        out.push('\n');
    }
    out
}

fn base_stem_from_label(file_label: &str) -> &str {
    let after_slash = file_label.rsplit('/').next().unwrap_or(file_label);
    let after_backslash = after_slash.rsplit('\\').next().unwrap_or(after_slash);
    after_backslash
        .strip_suffix(".gift")
        .unwrap_or(after_backslash)
}

fn sanitize_dns_service_name(file_label: &str) -> String {
    let stem = base_stem_from_label(file_label);
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in stem.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() > 63 {
        out.truncate(63);
        while out.ends_with('-') {
            out.pop();
        }
    }
    if out.is_empty() {
        "gift-service".to_owned()
    } else {
        out
    }
}

fn sanitize_binary_name(file_label: &str) -> String {
    let stem = base_stem_from_label(file_label);
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.len() > 64 {
        out.truncate(64);
    }
    if out.is_empty() {
        "gift_service".to_owned()
    } else {
        out
    }
}

fn extract_ident_after_keyword(line: &str, keyword: &str) -> Option<String> {
    let rest = line.strip_prefix(keyword)?;
    let ident: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if ident.is_empty() { None } else { Some(ident) }
}

fn infer_host_port_kind(port_name: &str) -> HostPortKind {
    let lower = port_name.to_ascii_lowercase();
    if lower.contains("db") || lower.contains("wal") || lower.contains("store") {
        HostPortKind::Db
    } else if lower.contains("event")
        || lower.contains("bus")
        || lower.contains("raft")
        || lower.contains("telemetry")
        || lower.contains("sensor")
    {
        HostPortKind::EventBus
    } else if lower.contains("clock") || lower.contains("time") {
        HostPortKind::MonotonicClock
    } else if lower.contains("crypto") || lower.contains("pqc") || lower.contains("sign") {
        HostPortKind::Crypto
    } else if lower.contains("auth") || lower.contains("token") {
        HostPortKind::Auth
    } else if lower.contains("decimal") {
        HostPortKind::Decimal
    } else {
        HostPortKind::Http
    }
}

fn strip_toml_quotes(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn parse_toml_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for part in inner.split(',') {
        let item = strip_toml_quotes(part);
        if !item.is_empty() {
            items.push(item);
        }
    }
    items
}

fn default_bounded_metric_schema(metric_name: String, cap: u64) -> MetricSchema {
    let mut labels = BTreeMap::new();
    let mut status_values = BTreeSet::new();
    status_values.insert("ok".to_owned());
    status_values.insert("err".to_owned());
    labels.insert(
        "status".to_owned(),
        MetricLabelType::StaticLiteralSet {
            values: status_values,
        },
    );
    MetricSchema {
        metric_name,
        labels,
        max_series_cap: Some(cap),
    }
}

fn extract_schema_fields_from_p1(source: &str) -> BTreeMap<u32, SpecSchemaField> {
    let mut fields = BTreeMap::new();
    let mut next_tag: u32 = 1;
    let mut in_unit = false;

    for raw_line in source.lines() {
        let line = strip_line_comment_quote_aware(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("type ") {
            if let (Some(open), Some(close)) = (line.find('('), line.rfind(')'))
                && close > open + 1
            {
                for part in line[open + 1..close].split(',') {
                    if let Some((fname, fty)) = part.split_once(':') {
                        let name = fname.trim();
                        let ty = fty.trim();
                        if !name.is_empty() && !ty.is_empty() {
                            fields.insert(
                                next_tag,
                                SpecSchemaField {
                                    tag: next_tag,
                                    name: name.to_owned(),
                                    ty: ty.to_owned(),
                                    tombstoned: false,
                                },
                            );
                            next_tag = next_tag.saturating_add(1);
                        }
                    }
                }
            }
        } else if line.starts_with("unit ") && line.contains('{') {
            in_unit = true;
        } else if in_unit {
            if line == "}" {
                in_unit = false;
                continue;
            }
            if line.starts_with("always ")
                || line.starts_with("keep ")
                || line.starts_with("never ")
                || line.starts_with("on ")
                || line.starts_with("fn ")
            {
                continue;
            }
            if let Some((fname, rest)) = line.split_once(':') {
                let name = fname.trim();
                let ty = rest.split('=').next().unwrap_or("").trim();
                if !name.is_empty()
                    && !ty.is_empty()
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    fields.insert(
                        next_tag,
                        SpecSchemaField {
                            tag: next_tag,
                            name: name.to_owned(),
                            ty: ty.to_owned(),
                            tombstoned: false,
                        },
                    );
                    next_tag = next_tag.saturating_add(1);
                }
            }
        }
    }

    fields
}

fn extract_ifc_policy_from_p1(source: &str) -> IfcSecurityPolicy {
    let mut var_levels: BTreeMap<String, SecLevel> = BTreeMap::new();
    let mut statements: Vec<IfcStmt> = Vec::new();

    for raw_line in source.lines() {
        let line = strip_line_comment_quote_aware(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        // Track declarations carrying `Secret<...>` or `secret_` naming convention.
        if let Some((lhs_raw, rhs_raw)) = line.split_once(':') {
            let lhs = lhs_raw
                .trim()
                .trim_start_matches("bind ")
                .trim_start_matches("let ")
                .trim();
            if !lhs.is_empty() && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                if rhs_raw.contains("Secret<") || lhs.starts_with("secret_") {
                    var_levels.insert(lhs.to_owned(), SecLevel::High);
                } else if lhs.starts_with("public_") || lhs.starts_with("telemetry_") {
                    var_levels.insert(lhs.to_owned(), SecLevel::Low);
                }
            }
        }

        // Detect `bind target = expr` or `target = expr` assignments between tracked IFC vars.
        let assign_candidate = line
            .strip_prefix("bind ")
            .or_else(|| line.strip_prefix("let "))
            .unwrap_or(line);
        if let Some((lhs_raw, rhs_raw)) = assign_candidate.split_once('=') {
            if rhs_raw.starts_with('=')
                || lhs_raw.ends_with('!')
                || lhs_raw.ends_with('<')
                || lhs_raw.ends_with('>')
            {
                continue;
            }
            let target = lhs_raw.split(':').next().unwrap_or("").trim();
            let rhs = rhs_raw.trim();
            if target.is_empty()
                || !target
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                continue;
            }
            if target.starts_with("secret_") {
                var_levels
                    .entry(target.to_owned())
                    .or_insert(SecLevel::High);
            } else if target.starts_with("public_") || target.starts_with("telemetry_") {
                var_levels.entry(target.to_owned()).or_insert(SecLevel::Low);
            }
            if var_levels.contains_key(target) {
                let mut expr_level = SecLevel::Low;
                for (var_name, &lvl) in &var_levels {
                    if lvl == SecLevel::High && contains_identifier(rhs, var_name) {
                        expr_level = SecLevel::High;
                        break;
                    }
                }
                if rhs.contains("Secret<") {
                    expr_level = SecLevel::High;
                }
                statements.push(IfcStmt::Assign {
                    target: target.to_owned(),
                    expr_level,
                });
            }
        }
    }

    IfcSecurityPolicy {
        var_levels,
        statements,
        initial_pc: SecLevel::Low,
    }
}

fn contains_identifier(haystack: &str, ident: &str) -> bool {
    if ident.is_empty() {
        return false;
    }
    let hb = haystack.as_bytes();
    let mut start = 0usize;
    while let Some(pos) = haystack[start..].find(ident) {
        let abs = start + pos;
        let left_ok = abs == 0 || !(hb[abs - 1].is_ascii_alphanumeric() || hb[abs - 1] == b'_');
        let end = abs + ident.len();
        let right_ok = end == hb.len() || !(hb[end].is_ascii_alphanumeric() || hb[end] == b'_');
        if left_ok && right_ok {
            return true;
        }
        start = abs + ident.len();
    }
    false
}

/// Compiles a P-1 `.gift` source file and optional `gift.toml` manifest into a
/// unified, deterministic [`SystemSpecIr`].
pub fn compile_system_spec_ir(
    file_label: &str,
    p1_source: &str,
    gift_toml: Option<&str>,
) -> Result<SystemSpecIr, Vec<String>> {
    let mut errors = Vec::new();
    if p1_source.trim().is_empty() {
        errors.push(format!(
            "{ERR_IR_EMPTY_SOURCE}: cannot compile empty P-1 source into SystemSpecIr"
        ));
        return Err(errors);
    }

    let mut service_name = sanitize_dns_service_name(file_label);
    let mut binary_name = sanitize_binary_name(file_label);

    let mut type_names = Vec::new();
    let mut unit_names = Vec::new();
    let mut fn_names = Vec::new();
    let mut invariant_count = 0usize;
    let mut zone_b_ports: Vec<ZoneBPortContract> = Vec::new();

    let mut current_port_idx: Option<usize> = None;

    for raw_line in p1_source.lines() {
        let line = strip_line_comment_quote_aware(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = extract_ident_after_keyword(line, "type ") {
            type_names.push(name);
        } else if let Some(name) = extract_ident_after_keyword(line, "unit ") {
            unit_names.push(name);
        } else if let Some(name) = extract_ident_after_keyword(line, "port ") {
            let port_kind = infer_host_port_kind(&name);
            zone_b_ports.push(ZoneBPortContract {
                port_name: name,
                port_kind,
                operations: BTreeSet::new(),
                zone: PortZone::ZoneB,
            });
            current_port_idx = Some(zone_b_ports.len() - 1);
        } else if let Some(name) = extract_ident_after_keyword(line, "fn ") {
            if let Some(idx) = current_port_idx {
                zone_b_ports[idx].operations.insert(name);
            } else {
                fn_names.push(name);
            }
        } else if line == "}" && current_port_idx.is_some() {
            current_port_idx = None;
        }
        if line.starts_with("always ") || line.starts_with("keep ") || line.starts_with("never ") {
            invariant_count = invariant_count.saturating_add(1);
        }
    }

    let current_fields = extract_schema_fields_from_p1(p1_source);
    let ifc = extract_ifc_policy_from_p1(p1_source);

    let mut persistence = PersistenceSchemaPolicy {
        current_epoch: 1,
        previous_epoch: None,
        current_fields,
        previous_fields: BTreeMap::new(),
    };

    let mut deployment = DeploymentQuotaSpec {
        http_port: 8080,
        drain_deadline_secs: 30,
        max_memory_mib: 256,
        max_cpu_millicores: 500,
        slo_p99_ms: 50,
        target_profile: TargetProfile::Server,
    };

    let mut resilience = ResilienceBudgetSpec {
        retry_policies: Vec::new(),
        circuit_breaker: CircuitBreakerConfig::default(),
        max_concurrent: 64,
        target_sojourn_ms: 10,
        codel_interval_ms: 100,
        retry_base_delay_ms: 25,
        retry_max_delay_ms: 1_000,
        retry_budget_ratio_bps: 2_000,
        recovery_nesting_checks: Vec::new(),
    };

    let mut default_series_cap = DEFAULT_MAX_SERIES_PER_METRIC;
    let mut configured_metrics: Vec<MetricSchema> = Vec::new();

    let mut supply_chain = SupplyChainPolicySpec {
        workspace_name: service_name.clone(),
        fail_closed_on_undeclared_dep: true,
        allowlists: BTreeMap::new(),
        observations: BTreeMap::new(),
        build_policy_configured: false,
        offline_mode: false,
        network_namespace_isolated: false,
        readonly_source_mount: false,
        deny_toml_present: false,
        cargo_deny_passed: false,
    };

    if let Some(toml_src) = gift_toml {
        match parse_gift_toml_effect_allowlists(toml_src) {
            Ok(parsed_allowlists) => {
                supply_chain.allowlists = parsed_allowlists;
            }
            Err(err) => {
                errors.push(format!("{ERR_IR_TOML_ALLOWLIST}: {err}"));
            }
        }

        let mut section = String::new();
        for (line_no, raw_line) in toml_src.lines().enumerate() {
            let line = strip_toml_comment_quote_aware(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_owned();
                if section == "supply_chain" {
                    supply_chain.build_policy_configured = true;
                }
                continue;
            }
            if section.starts_with("dependencies.") && section.ends_with(".effects") {
                continue;
            }
            let Some((k_raw, v_raw)) = line.split_once('=') else {
                errors.push(format!(
                    "{ERR_IR_TOML_SYNTAX}: line {} expected `key = value`",
                    line_no + 1
                ));
                continue;
            };
            let key = k_raw.trim();
            let val = v_raw.trim();

            match section.as_str() {
                "service" | "deploy" => match key {
                    "service_name" => service_name = strip_toml_quotes(val),
                    "binary_name" => binary_name = strip_toml_quotes(val),
                    "http_port" => {
                        if let Ok(p) = val.parse::<u16>() {
                            deployment.http_port = p;
                        }
                    }
                    "drain_deadline_secs" => {
                        if let Ok(d) = val.parse::<u32>() {
                            deployment.drain_deadline_secs = d;
                        }
                    }
                    "max_memory_mib" => {
                        if let Ok(m) = val.parse::<u32>() {
                            deployment.max_memory_mib = m;
                        }
                    }
                    "max_cpu_millicores" => {
                        if let Ok(c) = val.parse::<u32>() {
                            deployment.max_cpu_millicores = c;
                        }
                    }
                    "slo_p99_ms" => {
                        if let Ok(s) = val.parse::<u64>() {
                            deployment.slo_p99_ms = s;
                        }
                    }
                    "profile" => {
                        let p = strip_toml_quotes(val);
                        deployment.target_profile = match p.as_str() {
                            "wasm" => TargetProfile::Wasm,
                            "embedded" => TargetProfile::Embedded,
                            "dst" => TargetProfile::Dst,
                            _ => TargetProfile::Server,
                        };
                    }
                    _ => {}
                },
                "schema" => match key {
                    "epoch" => {
                        if let Ok(e) = val.parse::<u64>() {
                            persistence.current_epoch = e;
                        }
                    }
                    "previous_epoch" => {
                        if let Ok(e) = val.parse::<u64>() {
                            persistence.previous_epoch = Some(e);
                        }
                    }
                    _ => {}
                },
                "resilience" => match key {
                    "max_concurrent" => {
                        if let Ok(v) = val.parse::<u32>() {
                            resilience.max_concurrent = v;
                        }
                    }
                    "target_sojourn_ms" => {
                        if let Ok(v) = val.parse::<u64>() {
                            resilience.target_sojourn_ms = v;
                        }
                    }
                    "codel_interval_ms" => {
                        if let Ok(v) = val.parse::<u64>() {
                            resilience.codel_interval_ms = v;
                        }
                    }
                    "failure_threshold_bps" => {
                        if let Ok(v) = val.parse::<u32>() {
                            resilience.circuit_breaker.failure_threshold_bps = v;
                        }
                    }
                    "open_cooldown_ms" => {
                        if let Ok(v) = val.parse::<u64>() {
                            resilience.circuit_breaker.open_cooldown_ms = v;
                        }
                    }
                    "retry_base_delay_ms" => {
                        if let Ok(v) = val.parse::<u64>() {
                            resilience.retry_base_delay_ms = v;
                        }
                    }
                    "retry_max_delay_ms" => {
                        if let Ok(v) = val.parse::<u64>() {
                            resilience.retry_max_delay_ms = v;
                        }
                    }
                    "retry_budget_ratio_bps" => {
                        if let Ok(v) = val.parse::<u32>() {
                            resilience.retry_budget_ratio_bps = v;
                        }
                    }
                    _ => {}
                },
                "observability" => match key {
                    "max_series_cap" => {
                        if let Ok(v) = val.parse::<u64>() {
                            default_series_cap = v.min(HARD_MAX_SERIES_PER_METRIC);
                        }
                    }
                    "metrics" => {
                        for m in parse_toml_string_array(val) {
                            configured_metrics
                                .push(default_bounded_metric_schema(m, default_series_cap));
                        }
                    }
                    _ => {}
                },
                "supply_chain" => match key {
                    "offline_mode" => supply_chain.offline_mode = val == "true",
                    "network_namespace_isolated" => {
                        supply_chain.network_namespace_isolated = val == "true";
                    }
                    "readonly_source_mount" => supply_chain.readonly_source_mount = val == "true",
                    "deny_toml_present" => supply_chain.deny_toml_present = val == "true",
                    "cargo_deny_passed" => supply_chain.cargo_deny_passed = val == "true",
                    "fail_closed_on_undeclared_dep" => {
                        supply_chain.fail_closed_on_undeclared_dep = val == "true";
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    if configured_metrics.is_empty() {
        configured_metrics.push(default_bounded_metric_schema(
            "gift_service_requests_total".to_owned(),
            default_series_cap,
        ));
    }

    supply_chain.workspace_name = service_name.clone();

    let zone_a = ZoneALogicSummary {
        has_zone_a_pure_core: !unit_names.is_empty() || !fn_names.is_empty(),
        type_names,
        unit_names,
        fn_names,
        invariant_count,
        source_sha256: sha256_hex(p1_source.as_bytes()),
    };

    Ok(SystemSpecIr {
        file_label: file_label.to_owned(),
        service_name,
        binary_name,
        zone_a,
        zone_b_ports,
        persistence,
        ifc,
        resilience,
        observability: ObservabilityContractSpec {
            metrics: configured_metrics,
            w3c_trace_required: true,
            default_series_cap,
        },
        deployment,
        zone_c_ffi: Vec::new(),
        supply_chain,
        zone_a_source_for_ffi_scan: strip_line_comments(p1_source),
    })
}

// ============================================================================
// Unified Single-Source Engineering Gate Orchestrator (All 8 Engines)
// ============================================================================

fn map_runtime_to_algebra_idempotency(
    level: RuntimeIdempotencyLevel,
    has_key: bool,
) -> AlgebraIdempotencyLevel {
    match level {
        RuntimeIdempotencyLevel::L0NonIdempotent => AlgebraIdempotencyLevel::L0NonIdempotent,
        RuntimeIdempotencyLevel::L1AtMostOnceKeyed => {
            if has_key {
                AlgebraIdempotencyLevel::L1KeyedIdempotent
            } else {
                AlgebraIdempotencyLevel::L0NonIdempotent
            }
        }
        RuntimeIdempotencyLevel::L2NaturallyIdempotent => {
            AlgebraIdempotencyLevel::L3NaturallyIdempotent
        }
    }
}

fn parse_recovery_construct(name: &str) -> Option<RecoveryConstruct> {
    match name {
        "TxSync" => Some(RecoveryConstruct::TxSync),
        "Retry" => Some(RecoveryConstruct::Retry),
        "Compensate" => Some(RecoveryConstruct::Compensate),
        "Within" => Some(RecoveryConstruct::Within),
        "Parallel" => Some(RecoveryConstruct::Parallel),
        "Fallback" => Some(RecoveryConstruct::Fallback),
        _ => None,
    }
}

fn parse_execution_zone(tag: &str) -> ExecutionZone {
    match tag {
        "ZoneA" | "ZoneACoreM0" => ExecutionZone::ZoneACoreM0,
        "ZoneB" | "ZoneBDistM2" => ExecutionZone::ZoneBDistM2,
        _ => ExecutionZone::ZoneCFfiHost,
    }
}

fn to_schema_version(epoch: u64, fields: &BTreeMap<u32, SpecSchemaField>) -> SchemaVersion {
    let mut converted = BTreeMap::new();
    for (&tag, f) in fields {
        converted.insert(
            tag,
            SchemaField {
                tag: f.tag,
                name: f.name.clone(),
                ty: f.ty.clone(),
                tombstoned: f.tombstoned,
            },
        );
    }
    SchemaVersion {
        epoch,
        fields: converted,
    }
}

/// Evaluates all 8 single-source engineering gates directly against [`SystemSpecIr`]
/// by invoking the underlying subsystem verification engines and emitting companion
/// deployment, observability, resilience, FFI, schema, and supply-chain artifacts.
pub fn verify_single_source_engineering_gates(ir: &SystemSpecIr) -> SingleSourceGateReport {
    let mut diagnostics: Vec<SingleSourceDiagnostic> = Vec::new();
    let mut failed_gates: BTreeSet<&'static str> = BTreeSet::new();

    // ------------------------------------------------------------------------
    // Gate 1: Mode 3 IFC / TINI Security Gate (`ifc_checker`)
    // ------------------------------------------------------------------------
    if let Err(ifc_diag) =
        check_ifc_stmts(&ir.ifc.var_levels, ir.ifc.initial_pc, &ir.ifc.statements)
    {
        failed_gates.insert("ifc_checker");
        diagnostics.push(SingleSourceDiagnostic {
            code: ifc_diag.code,
            subsystem: "ifc_checker".to_owned(),
            message: ifc_diag.message,
            remediation: "keep High/Secret values isolated from Low sinks or use an explicit audited declassification boundary".to_owned(),
        });
    }

    // ------------------------------------------------------------------------
    // Gate 2: Recovery Algebra Laws, Retry & 6x6 Nesting Matrix (`recovery_algebra`)
    // ------------------------------------------------------------------------
    if let Err(law_err) = RecoveryAlgebraVerifier::verify_all_laws() {
        failed_gates.insert("recovery_algebra");
        diagnostics.push(SingleSourceDiagnostic {
            code: ERR_RECOVERY_ALGEBRA_LAW.to_owned(),
            subsystem: "recovery_algebra".to_owned(),
            message: law_err.to_owned(),
            remediation: "restore recovery algebra semilattice and nesting laws".to_owned(),
        });
    }

    for (idx, retry_pol) in ir.resilience.retry_policies.iter().enumerate() {
        let alg_idem = map_runtime_to_algebra_idempotency(
            retry_pol.idempotency,
            retry_pol.has_idempotency_key,
        );
        let span = RecoverySpan {
            line: (idx as u32).saturating_add(1),
            col: 1,
        };
        let expr = RecoveryExpr::Retry {
            max_attempts: retry_pol.max_attempts,
            body: Box::new(RecoveryExpr::Op {
                name: retry_pol.operation.clone(),
                idempotency: alg_idem,
                span,
            }),
            span,
        };
        for rec_diag in RecoveryStaticChecker::check(&expr) {
            failed_gates.insert("recovery_algebra");
            diagnostics.push(SingleSourceDiagnostic {
                code: rec_diag.code.to_owned(),
                subsystem: "recovery_algebra".to_owned(),
                message: rec_diag.message,
                remediation: "mark the retried operation as keyed/naturally idempotent or set max_attempts <= 1".to_owned(),
            });
        }
    }

    for rule in &ir.resilience.recovery_nesting_checks {
        if let (Some(outer), Some(inner)) = (
            parse_recovery_construct(&rule.outer),
            parse_recovery_construct(&rule.inner),
        ) && let NestingDecision::Deny(code) = check_nesting_cell(outer, inner)
        {
            failed_gates.insert("recovery_algebra");
            diagnostics.push(SingleSourceDiagnostic {
                code: code.to_owned(),
                subsystem: "recovery_algebra".to_owned(),
                message: format!(
                    "forbidden recovery nesting: `{}` inside `{}`",
                    rule.inner, rule.outer
                ),
                remediation:
                    "restructure recovery combinators to comply with the 6x6 nesting matrix"
                        .to_owned(),
            });
        }
    }

    // ------------------------------------------------------------------------
    // Gate 3: Resilience Runtime Retry Gate & Port Wrapper Emission (`p1_resilience_runtime`)
    // ------------------------------------------------------------------------
    for retry_pol in &ir.resilience.retry_policies {
        let req = RetryGateRequest {
            operation: retry_pol.operation.clone(),
            port: retry_pol.port,
            idempotency: retry_pol.idempotency,
            has_idempotency_key: retry_pol.has_idempotency_key,
            max_attempts: retry_pol.max_attempts,
        };
        if let Err(retry_diag) = verify_retry_idempotency(&req) {
            failed_gates.insert("p1_resilience_runtime");
            diagnostics.push(SingleSourceDiagnostic {
                code: retry_diag.code,
                subsystem: "p1_resilience_runtime".to_owned(),
                message: retry_diag.message,
                remediation: "supply a deterministic idempotency key or restrict retries to naturally idempotent ports".to_owned(),
            });
        }
    }

    let mut resilience_wrappers: BTreeMap<String, String> = BTreeMap::new();
    for port in &ir.zone_b_ports {
        let spec = PortResilienceSpec {
            port: port.port_kind,
            adapter_name: port.port_name.clone(),
            profile: ir.deployment.target_profile,
            zone: port.zone,
            idempotency: RuntimeIdempotencyLevel::L1AtMostOnceKeyed,
            max_concurrent: ir.resilience.max_concurrent,
            target_sojourn_ms: ir.resilience.target_sojourn_ms,
            codel_interval_ms: ir.resilience.codel_interval_ms,
            failure_threshold_bps: ir.resilience.circuit_breaker.failure_threshold_bps,
            open_cooldown_ms: ir.resilience.circuit_breaker.open_cooldown_ms,
            retry_base_delay_ms: ir.resilience.retry_base_delay_ms,
            retry_max_delay_ms: ir.resilience.retry_max_delay_ms,
            retry_budget_ratio_bps: ir.resilience.retry_budget_ratio_bps,
        };
        let wrapper_src = emit_port_resilience_wrapper(&spec);
        resilience_wrappers.insert(port.port_name.clone(), wrapper_src);
    }

    // ------------------------------------------------------------------------
    // Gate 4: Observability Cardinality Proofs & W3C TraceContext (`p1_debug_pgo_observability`)
    // ------------------------------------------------------------------------
    let mut verified_metrics: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_series_budget: u64 = 0;

    for metric in &ir.observability.metrics {
        match check_metric_cardinality(metric) {
            Ok(proof) => {
                verified_metrics.insert(proof.metric_name, proof.total_series);
                total_series_budget = total_series_budget.saturating_add(proof.total_series);
            }
            Err(violation) => {
                failed_gates.insert("p1_debug_pgo_observability");
                diagnostics.push(SingleSourceDiagnostic {
                    code: violation.code,
                    subsystem: "p1_debug_pgo_observability".to_owned(),
                    message: format!("{}: {}", violation.metric_name, violation.message),
                    remediation: violation.remediation,
                });
            }
        }
    }

    let trace_ctx = W3cTraceContext::new(
        [
            0x4b, 0xf9, 0x2f, 0x35, 0x77, 0xb3, 0x4d, 0xa6, 0xa3, 0xce, 0x92, 0x9d, 0x0e, 0x0e,
            0x47, 0x36,
        ],
        [0x00, 0xf0, 0x67, 0xaa, 0x0b, 0xa9, 0x02, 0xb7],
        0x01,
    );
    let traceparent_sample = match trace_ctx {
        Ok(ctx) => match ctx.validate() {
            Ok(()) => ctx.to_traceparent(),
            Err(err) => {
                failed_gates.insert("p1_debug_pgo_observability");
                diagnostics.push(SingleSourceDiagnostic {
                    code: ERR_OBS_TRACE_CONTRACT.to_owned(),
                    subsystem: "p1_debug_pgo_observability".to_owned(),
                    message: err.to_string(),
                    remediation: "ensure W3C trace_id and span_id are non-zero".to_owned(),
                });
                String::new()
            }
        },
        Err(err) => {
            failed_gates.insert("p1_debug_pgo_observability");
            diagnostics.push(SingleSourceDiagnostic {
                code: ERR_OBS_TRACE_CONTRACT.to_owned(),
                subsystem: "p1_debug_pgo_observability".to_owned(),
                message: err.to_string(),
                remediation: "ensure W3C trace_id and span_id are non-zero".to_owned(),
            });
            String::new()
        }
    };

    let observability_contract = ObservabilityGateArtifact {
        verified_metrics,
        total_series_budget,
        traceparent_sample,
    };

    // ------------------------------------------------------------------------
    // Gate 5: Persistence & CPS Schema Evolution (`cps_schema_migration`)
    // ------------------------------------------------------------------------
    let schema_migration_check = if let Some(prev_epoch) = ir.persistence.previous_epoch {
        let old_schema = to_schema_version(prev_epoch, &ir.persistence.previous_fields);
        let new_schema =
            to_schema_version(ir.persistence.current_epoch, &ir.persistence.current_fields);
        match validate_schema_evolution(&old_schema, &new_schema) {
            Ok(()) => SchemaMigrationGateArtifact {
                passed: true,
                from_epoch: Some(prev_epoch),
                to_epoch: ir.persistence.current_epoch,
                field_count: ir.persistence.current_fields.len(),
                detail: format!(
                    "verified monotonic schema evolution epoch {} -> {}",
                    prev_epoch, ir.persistence.current_epoch
                ),
            },
            Err(err) => {
                failed_gates.insert("cps_schema_migration");
                let msg = err.to_string();
                diagnostics.push(SingleSourceDiagnostic {
                    code: ERR_SCHEMA_EVOLUTION.to_owned(),
                    subsystem: "cps_schema_migration".to_owned(),
                    message: msg.clone(),
                    remediation: "increment epoch monotonically and never reuse or resurrect tombstoned field tags".to_owned(),
                });
                SchemaMigrationGateArtifact {
                    passed: false,
                    from_epoch: Some(prev_epoch),
                    to_epoch: ir.persistence.current_epoch,
                    field_count: ir.persistence.current_fields.len(),
                    detail: msg,
                }
            }
        }
    } else if ir.persistence.current_epoch == 0 {
        failed_gates.insert("cps_schema_migration");
        let msg = "initial persistence schema epoch must be >= 1".to_owned();
        diagnostics.push(SingleSourceDiagnostic {
            code: ERR_SCHEMA_EVOLUTION.to_owned(),
            subsystem: "cps_schema_migration".to_owned(),
            message: msg.clone(),
            remediation: "set schema.epoch >= 1 in SystemSpecIr / gift.toml".to_owned(),
        });
        SchemaMigrationGateArtifact {
            passed: false,
            from_epoch: None,
            to_epoch: 0,
            field_count: ir.persistence.current_fields.len(),
            detail: msg,
        }
    } else {
        SchemaMigrationGateArtifact {
            passed: true,
            from_epoch: None,
            to_epoch: ir.persistence.current_epoch,
            field_count: ir.persistence.current_fields.len(),
            detail: format!(
                "initial schema epoch {} verified",
                ir.persistence.current_epoch
            ),
        }
    };

    // ------------------------------------------------------------------------
    // Gate 6: Zone C FFI Zero-Contamination & Panic Containment (`zone_c_ffi_gate`)
    // ------------------------------------------------------------------------
    let surface_ffi_violations = scan_surface_source_for_zone_c_violations(
        ExecutionZone::ZoneACoreM0,
        &ir.zone_a_source_for_ffi_scan,
    );
    for v in surface_ffi_violations {
        failed_gates.insert("zone_c_ffi_gate");
        diagnostics.push(SingleSourceDiagnostic {
            code: v.diagnostic_code().to_owned(),
            subsystem: "zone_c_ffi_gate".to_owned(),
            message: v.to_string(),
            remediation:
                "isolate all FFI calls behind a sanitized, panic-contained Zone C host adapter"
                    .to_owned(),
        });
    }

    let mut ffi_wrappers: BTreeMap<String, String> = BTreeMap::new();
    for ffi_decl in &ir.zone_c_ffi {
        let params: Vec<FfiParam> = ffi_decl
            .params
            .iter()
            .map(|p| FfiParam {
                name: p.name.clone(),
                ty: p.ty.clone(),
                taint: if p.tainted_ingress {
                    TaintState::TaintedIngress
                } else {
                    TaintState::Clean
                },
            })
            .collect();
        let contract = HostAdapterContract {
            name: ffi_decl.adapter_name.clone(),
            caller_zone: parse_execution_zone(&ffi_decl.caller_zone),
            extern_symbol: ffi_decl.extern_symbol.clone(),
            params,
            return_ty: ffi_decl.return_ty.clone(),
            has_sanitizer: ffi_decl.has_sanitizer,
            panic_contained: ffi_decl.panic_contained,
            uses_raw_ptr: ffi_decl.uses_raw_ptr,
        };
        match verify_host_adapter(&contract) {
            Ok(verified) => {
                let wrapper = emit_panic_contained_rust_wrapper(&verified);
                ffi_wrappers.insert(ffi_decl.adapter_name.clone(), wrapper);
            }
            Err(violations) => {
                failed_gates.insert("zone_c_ffi_gate");
                for v in violations {
                    diagnostics.push(SingleSourceDiagnostic {
                        code: v.diagnostic_code().to_owned(),
                        subsystem: "zone_c_ffi_gate".to_owned(),
                        message: format!("adapter `{}`: {}", ffi_decl.adapter_name, v),
                        remediation: "route FFI calls through ZoneC with sanitizer and catch_unwind panic containment".to_owned(),
                    });
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Gate 7: Zero-Ops Deployment Quotas & Manifest Synthesis (`p1_zero_ops_deploy_gen`)
    // ------------------------------------------------------------------------
    let bounded_metrics: Vec<String> = ir
        .observability
        .metrics
        .iter()
        .map(|m| m.metric_name.clone())
        .collect();
    let deploy_spec = ServiceDeploySpec {
        service_name: ir.service_name.clone(),
        binary_name: ir.binary_name.clone(),
        http_port: ir.deployment.http_port,
        drain_deadline_secs: ir.deployment.drain_deadline_secs,
        max_memory_mib: ir.deployment.max_memory_mib,
        max_cpu_millicores: ir.deployment.max_cpu_millicores,
        bounded_metrics,
    };
    let deploy_manifest_plan = match synthesize_zero_ops_bundle(&deploy_spec) {
        Ok(bundle) => Some(bundle),
        Err(msg) => {
            failed_gates.insert("p1_zero_ops_deploy_gen");
            diagnostics.push(SingleSourceDiagnostic {
                code: ERR_DEPLOY_QUOTA.to_owned(),
                subsystem: "p1_zero_ops_deploy_gen".to_owned(),
                message: msg,
                remediation: "fix non-root port (>=1024), CPU/memory quotas, drain deadline, or bounded metric names".to_owned(),
            });
            None
        }
    };

    // ------------------------------------------------------------------------
    // Gate 8: Supply-Chain Effect Budget & Zero-RCE Build Isolation (`p1_supply_chain_pqc`)
    // ------------------------------------------------------------------------
    let sandbox_policy = WorkspaceEffectSandboxPolicy {
        workspace_name: ir.supply_chain.workspace_name.clone(),
        fail_closed_on_undeclared_dep: ir.supply_chain.fail_closed_on_undeclared_dep,
        allowlists: ir.supply_chain.allowlists.clone(),
    };
    let mut supply_ok = true;
    let mut verified_packages = 0usize;
    let mut supply_digest = String::new();
    let mut supply_notes: Vec<String> = Vec::new();

    match verify_dependency_effect_budget(&sandbox_policy, &ir.supply_chain.observations) {
        Ok(rep) => {
            verified_packages = rep.verified_packages;
            supply_digest = rep.report_digest_sha256;
            supply_notes.push(format!("effect-budget verified ({verified_packages} deps)"));
        }
        Err(violations) => {
            supply_ok = false;
            failed_gates.insert("p1_supply_chain_pqc");
            for v in violations {
                supply_notes.push(format!("{} ({})", v.code, v.package_name));
                diagnostics.push(SingleSourceDiagnostic {
                    code: v.code,
                    subsystem: "p1_supply_chain_pqc".to_owned(),
                    message: v.detail,
                    remediation: "declare explicit non-ambient effect allowlists in gift.toml [dependencies.<pkg>.effects]".to_owned(),
                });
            }
        }
    }

    let build_policy = ZoneCBuildPolicy {
        require_offline_mode: true,
        require_network_namespace_isolation: true,
        require_readonly_source_mount: true,
        require_cargo_deny_pass: true,
        require_cargo_vet_certified: true,
        approved_build_scripts: BTreeMap::new(),
        approved_proc_macros: BTreeMap::new(),
    };
    let build_snapshot = BuildEnvironmentSnapshot {
        offline_mode: ir.supply_chain.offline_mode,
        network_namespace_isolated: ir.supply_chain.network_namespace_isolated,
        readonly_source_mount: ir.supply_chain.readonly_source_mount,
        deny_toml_present: ir.supply_chain.deny_toml_present,
        cargo_deny_passed: ir.supply_chain.cargo_deny_passed,
        cargo_deny_advisories: 0,
        cargo_deny_banned_crates: 0,
        crates: BTreeMap::new(),
    };
    let build_audit = audit_zero_rce_build_policy(&build_policy, &build_snapshot);
    if !build_audit.compliant {
        if ir.supply_chain.build_policy_configured {
            supply_ok = false;
            failed_gates.insert("p1_supply_chain_pqc");
            for v in &build_audit.violations {
                supply_notes.push(format!("{} ({})", v.code, v.subject));
                diagnostics.push(SingleSourceDiagnostic {
                    code: v.code.clone(),
                    subsystem: "p1_supply_chain_pqc".to_owned(),
                    message: v.detail.clone(),
                    remediation:
                        "enforce offline, network-isolated, read-only Zone C builds with cargo-deny"
                            .to_owned(),
                });
            }
        } else {
            supply_notes.push("build-isolation unattested (no [supply_chain] manifest)".to_owned());
        }
    }
    if supply_digest.is_empty() {
        supply_digest = build_audit.policy_digest_sha256.clone();
    }

    let supply_chain_policy_check = SupplyChainGateArtifact {
        passed: supply_ok,
        verified_packages,
        build_isolation_compliant: build_audit.compliant,
        report_digest_sha256: supply_digest,
        detail: supply_notes.join("; "),
    };

    // ------------------------------------------------------------------------
    // Deterministic Report Assembly
    // ------------------------------------------------------------------------
    let gates_evaluated = 8usize;
    let gates_passed = gates_evaluated.saturating_sub(failed_gates.len());
    let passed = diagnostics.is_empty();

    let mut digest_input = String::new();
    digest_input.push_str(&ir.service_name);
    digest_input.push('|');
    digest_input.push_str(&ir.zone_a.source_sha256);
    digest_input.push('|');
    digest_input.push_str(if passed { "PASS" } else { "FAIL" });
    digest_input.push('|');
    for d in &diagnostics {
        digest_input.push_str(&d.code);
        digest_input.push(':');
        digest_input.push_str(&d.subsystem);
        digest_input.push(';');
    }
    let report_digest_sha256 = sha256_hex(digest_input.as_bytes());

    SingleSourceGateReport {
        passed,
        service_name: ir.service_name.clone(),
        gates_evaluated,
        gates_passed,
        diagnostics,
        deploy_manifest_plan,
        observability_contract,
        schema_migration_check,
        supply_chain_policy_check,
        resilience_wrappers,
        ffi_wrappers,
        report_digest_sha256,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supply_chain_pqc::TransitiveEffectPolicy;

    const RAFT_CLUSTER_P1: &str = r#"
type AppendEntriesReq(term: Int, leader_id: Int, prev_log_index: Int)

unit RaftNode {
    current_term: Int = 1
    commit_index: Int = 0
    always current_term >= 1
    keep current_term >= old(current_term)
    never commit_index < 0
}

port RaftWalStore {
    fn append_entry(term: Int, idx: Int) -> Int
}

fn advance_commit(req: AppendEntriesReq) -> Int {
    when req.term >= 1 {
        req.prev_log_index + 1
    } else {
        0
    }
}
"#;

    const RAFT_GIFT_TOML: &str = r#"
[service]
service_name = "raft-consensus-node"
binary_name = "raft_node"
http_port = 9080
drain_deadline_secs = 20
max_memory_mib = 512
max_cpu_millicores = 1000
slo_p99_ms = 15
profile = "server"

[schema]
epoch = 2
previous_epoch = 1

[observability]
max_series_cap = 256
metrics = ["raft_append_entries_total", "raft_election_timeout_errors_total"]

[supply_chain]
offline_mode = true
network_namespace_isolated = true
readonly_source_mount = true
deny_toml_present = true
cargo_deny_passed = true

[dependencies.wal_codec.effects]
version = "1.0"
allow = ["std.db"]
deny_ambient_authority = true
transitive_policy = "strict"
"#;

    const DRONE_CONTROLLER_P1: &str = r#"
type ImuSample(pitch_mdeg: Int, roll_mdeg: Int, altitude_cm: Int)

unit FlightStabilizer {
    max_tilt_mdeg: Int = 45000
    throttle_pct: Int = 0
    always throttle_pct >= 0
    never throttle_pct > 100
}

port TelemetryRadio {
    fn broadcast_attitude(pitch_mdeg: Int, roll_mdeg: Int) -> Int
}

fn stabilize(s: ImuSample) -> Int {
    bind public_pitch = s.pitch_mdeg
    public_pitch
}
"#;

    const HTTP_GATEWAY_P1: &str = r#"
type HttpRoute(status_code: Int, upstream_id: Int)

unit EdgeRouter {
    active_conns: Int = 0
    always active_conns >= 0
}

port UpstreamHttp {
    fn forward_request(upstream_id: Int) -> Int
}

fn route_status(r: HttpRoute) -> Int {
    r.status_code
}
"#;

    #[test]
    fn raft_cluster_clean_single_source_passes_all_8_gates() {
        let mut ir =
            compile_system_spec_ir("raft_node.gift", RAFT_CLUSTER_P1, Some(RAFT_GIFT_TOML))
                .expect("Raft SystemSpecIr must compile");

        // Populate epoch 1 -> 2 backward-compatible schema snapshot.
        ir.persistence.previous_fields = ir.persistence.current_fields.clone();
        ir.persistence.current_fields.insert(
            10,
            SpecSchemaField {
                tag: 10,
                name: "voted_for".to_owned(),
                ty: "Int".to_owned(),
                tombstoned: false,
            },
        );

        // Add keyed-idempotent WAL retry policy.
        ir.resilience.retry_policies.push(RetryPolicySpec {
            operation: "append_entry".to_owned(),
            port: HostPortKind::Db,
            idempotency: RuntimeIdempotencyLevel::L1AtMostOnceKeyed,
            has_idempotency_key: true,
            max_attempts: 3,
        });

        // Observe compliant dependency effect usage.
        let mut wal_ports = BTreeSet::new();
        wal_ports.insert("std.db".to_owned());
        ir.supply_chain.observations.insert(
            "wal_codec".to_owned(),
            DepEffectObservation {
                package_name: "wal_codec".to_owned(),
                direct_ports: wal_ports,
                dependencies: BTreeSet::new(),
            },
        );

        let report = verify_single_source_engineering_gates(&ir);
        assert!(
            report.passed,
            "clean Raft cluster must pass all 8 gates, got: {:?}",
            report.diagnostics
        );
        assert_eq!(report.gates_evaluated, 8);
        assert_eq!(report.gates_passed, 8);
        assert!(report.deploy_manifest_plan.is_some());
        assert!(report.schema_migration_check.passed);
        assert!(report.supply_chain_policy_check.passed);
        assert_eq!(report.supply_chain_policy_check.verified_packages, 1);
        assert!(report.resilience_wrappers.contains_key("RaftWalStore"));
        assert_eq!(report.observability_contract.verified_metrics.len(), 2);
        assert!(!report.observability_contract.traceparent_sample.is_empty());
    }

    #[test]
    fn drone_flight_controller_catches_ifc_secret_leak() {
        let leaky_drone_src = r#"
type CommandPacket(altitude_cm: Int)

fn process_command() -> Int {
    bind secret_nav_key: Secret<Int> = 9991
    bind public_telemetry: Int = 0
    public_telemetry = secret_nav_key
    public_telemetry
}
"#;
        let ir = compile_system_spec_ir("drone_fc.gift", leaky_drone_src, None)
            .expect("drone source must compile to SystemSpecIr");
        let report = verify_single_source_engineering_gates(&ir);
        assert!(!report.passed);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_IFC_EXPLICIT_LEAK && d.subsystem == "ifc_checker"),
            "expected {ERR_IFC_EXPLICIT_LEAK} from ifc_checker, got: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn http_gateway_catches_non_idempotent_retry() {
        let mut ir = compile_system_spec_ir("http_gateway.gift", HTTP_GATEWAY_P1, None)
            .expect("HTTP gateway must compile to SystemSpecIr");
        ir.resilience.retry_policies.push(RetryPolicySpec {
            operation: "dispatch_non_idempotent_webhook".to_owned(),
            port: HostPortKind::Http,
            idempotency: RuntimeIdempotencyLevel::L0NonIdempotent,
            has_idempotency_key: false,
            max_attempts: 4,
        });

        let report = verify_single_source_engineering_gates(&ir);
        assert!(!report.passed);
        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == ERR_E_REC_RETRY_NON_IDEMPOTENT && d.subsystem == "p1_resilience_runtime"
            }),
            "expected p1_resilience_runtime {ERR_E_REC_RETRY_NON_IDEMPOTENT}, got: {:?}",
            report.diagnostics
        );
        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == ERR_E_REC_RETRY_NON_IDEMPOTENT && d.subsystem == "recovery_algebra"
            }),
            "expected recovery_algebra {ERR_E_REC_RETRY_NON_IDEMPOTENT}, got: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn http_gateway_catches_excessive_metric_cardinality_and_unbounded_labels() {
        let mut ir = compile_system_spec_ir("http_gateway.gift", HTTP_GATEWAY_P1, None)
            .expect("HTTP gateway must compile to SystemSpecIr");

        // 1. Unbounded text label (`raw_uri`) -> E-OBS-UNBOUNDED-CARDINALITY
        let mut unbounded_labels = BTreeMap::new();
        unbounded_labels.insert("raw_uri".to_owned(), MetricLabelType::UnboundedText);
        ir.observability.metrics.push(MetricSchema {
            metric_name: "gateway_http_requests_total".to_owned(),
            labels: unbounded_labels,
            max_series_cap: Some(128),
        });

        // 2. Finite Cartesian product 50 * 50 = 2500 > cap 128 -> E-OBS-CARDINALITY-PRODUCT
        let mut high_prod_labels = BTreeMap::new();
        high_prod_labels.insert(
            "upstream_shard".to_owned(),
            MetricLabelType::BoundedIntRange { min: 1, max: 50 },
        );
        high_prod_labels.insert(
            "edge_pop".to_owned(),
            MetricLabelType::BoundedIntRange { min: 1, max: 50 },
        );
        ir.observability.metrics.push(MetricSchema {
            metric_name: "gateway_edge_latency_bucket".to_owned(),
            labels: high_prod_labels,
            max_series_cap: Some(128),
        });

        let report = verify_single_source_engineering_gates(&ir);
        assert!(!report.passed);
        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == ERR_E_OBS_UNBOUNDED_CARDINALITY
                    && d.subsystem == "p1_debug_pgo_observability"
            }),
            "expected {ERR_E_OBS_UNBOUNDED_CARDINALITY}, got: {:?}",
            report.diagnostics
        );
        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == ERR_OBS_CARDINALITY_PRODUCT && d.subsystem == "p1_debug_pgo_observability"
            }),
            "expected {ERR_OBS_CARDINALITY_PRODUCT}, got: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn raft_cluster_catches_invalid_deployment_quotas() {
        let bad_quota_toml = r#"
[service]
service_name = "raft-consensus-node"
binary_name = "raft_node"
http_port = 80
drain_deadline_secs = 30
max_memory_mib = 8
max_cpu_millicores = 500
"#;
        let ir = compile_system_spec_ir("raft_node.gift", RAFT_CLUSTER_P1, Some(bad_quota_toml))
            .expect("IR compilation must succeed before gate evaluation");
        let report = verify_single_source_engineering_gates(&ir);
        assert!(!report.passed);
        assert!(report.deploy_manifest_plan.is_none());
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_DEPLOY_QUOTA && d.subsystem == "p1_zero_ops_deploy_gen"),
            "expected {ERR_DEPLOY_QUOTA}, got: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn drone_controller_enforces_zone_c_ffi_gate_and_emits_panic_wrapper() {
        let mut bad_ir = compile_system_spec_ir("drone_fc.gift", DRONE_CONTROLLER_P1, None)
            .expect("drone IR must compile");
        bad_ir.zone_c_ffi.push(ZoneCFfiBoundaryDecl {
            adapter_name: "read_imu_spi".to_owned(),
            caller_zone: "ZoneA".to_owned(),
            extern_symbol: "imu_spi_read_raw".to_owned(),
            params: vec![FfiBoundaryParam {
                name: "raw_frame".to_owned(),
                ty: "Vec<u8>".to_owned(),
                tainted_ingress: true,
            }],
            return_ty: "i64".to_owned(),
            has_sanitizer: false,
            panic_contained: false,
            uses_raw_ptr: false,
        });

        let bad_report = verify_single_source_engineering_gates(&bad_ir);
        assert!(!bad_report.passed);
        assert!(
            bad_report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_ZON_FFI_IN_ZONE_A)
        );
        assert!(
            bad_report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_TYP_UNTRUSTED_BYPASS)
        );
        assert!(
            bad_report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_TCB_PANIC_UNCONTAINED)
        );

        let mut good_ir = compile_system_spec_ir("drone_fc.gift", DRONE_CONTROLLER_P1, None)
            .expect("drone IR must compile");
        good_ir.zone_c_ffi.push(ZoneCFfiBoundaryDecl {
            adapter_name: "read_imu_spi".to_owned(),
            caller_zone: "ZoneC".to_owned(),
            extern_symbol: "imu_spi_read_safe".to_owned(),
            params: vec![FfiBoundaryParam {
                name: "raw_frame".to_owned(),
                ty: "Vec<u8>".to_owned(),
                tainted_ingress: true,
            }],
            return_ty: "i64".to_owned(),
            has_sanitizer: true,
            panic_contained: true,
            uses_raw_ptr: false,
        });

        let good_report = verify_single_source_engineering_gates(&good_ir);
        assert!(
            good_report.passed,
            "sanitized ZoneC IMU adapter must pass: {:?}",
            good_report.diagnostics
        );
        let wrapper = good_report
            .ffi_wrappers
            .get("read_imu_spi")
            .expect("verified Zone C adapter must emit panic-contained wrapper");
        assert!(wrapper.contains("catch_unwind"));
    }

    #[test]
    fn raft_cluster_catches_schema_tombstone_resurrection_and_supply_chain_escape() {
        let mut ir = compile_system_spec_ir("raft_node.gift", RAFT_CLUSTER_P1, None)
            .expect("Raft IR must compile");

        // Tombstone resurrection: tag 1 tombstoned in epoch 1, resurrected in epoch 2.
        ir.persistence.previous_epoch = Some(1);
        ir.persistence.current_epoch = 2;
        ir.persistence.previous_fields.clear();
        ir.persistence.previous_fields.insert(
            1,
            SpecSchemaField {
                tag: 1,
                name: "legacy_term".to_owned(),
                ty: "Int".to_owned(),
                tombstoned: true,
            },
        );
        ir.persistence.current_fields.clear();
        ir.persistence.current_fields.insert(
            1,
            SpecSchemaField {
                tag: 1,
                name: "legacy_term".to_owned(),
                ty: "Int".to_owned(),
                tombstoned: false,
            },
        );

        // Supply-chain escape: dependency uses `std.http` when only `std.db` is allowed.
        let mut allowed = BTreeSet::new();
        allowed.insert("std.db".to_owned());
        ir.supply_chain.allowlists.insert(
            "rogue_wal".to_owned(),
            DepEffectAllowlist {
                package_name: "rogue_wal".to_owned(),
                version_req: "0.1".to_owned(),
                allowed_ports: allowed,
                deny_ambient_authority: true,
                transitive_policy: TransitiveEffectPolicy::StrictTransitiveCap,
            },
        );
        let mut observed = BTreeSet::new();
        observed.insert("std.http".to_owned());
        ir.supply_chain.observations.insert(
            "rogue_wal".to_owned(),
            DepEffectObservation {
                package_name: "rogue_wal".to_owned(),
                direct_ports: observed,
                dependencies: BTreeSet::new(),
            },
        );

        let report = verify_single_source_engineering_gates(&ir);
        assert!(!report.passed);
        assert!(!report.schema_migration_check.passed);
        assert!(!report.supply_chain_policy_check.passed);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_SCHEMA_EVOLUTION && d.subsystem == "cps_schema_migration"),
            "expected schema evolution violation, got: {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_SEC_DEP_EFFECT_EXCEEDED
                    && d.subsystem == "p1_supply_chain_pqc"),
            "expected {ERR_SEC_DEP_EFFECT_EXCEEDED}, got: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn deterministic_ir_and_gate_report_roundtrip_via_serde() {
        let ir_a = compile_system_spec_ir("drone_fc.gift", DRONE_CONTROLLER_P1, None)
            .expect("first compile must succeed");
        let ir_b = compile_system_spec_ir("drone_fc.gift", DRONE_CONTROLLER_P1, None)
            .expect("second compile must succeed");
        assert_eq!(ir_a, ir_b);

        let rep_a = verify_single_source_engineering_gates(&ir_a);
        let rep_b = verify_single_source_engineering_gates(&ir_b);
        assert_eq!(rep_a, rep_b);
        assert_eq!(rep_a.report_digest_sha256, rep_b.report_digest_sha256);

        let json = serde_json::to_string(&rep_a).expect("report must serialize to JSON");
        let back: SingleSourceGateReport =
            serde_json::from_str(&json).expect("report must deserialize from JSON");
        assert_eq!(back, rep_a);
    }

    #[test]
    fn quote_aware_comment_stripping_preserves_urls_and_escaped_quotes() {
        let src = r#"
fn endpoint() -> Str {
    bind url = "https://api.example.com/v1//status" // trailing comment
    bind escaped = "quote \" // still inside string" // real comment
    url
}
"#;
        let stripped = strip_line_comments(src);
        assert!(
            stripped.contains(r#""https://api.example.com/v1//status""#),
            "URL with // inside string literal must not be truncated: {stripped}"
        );
        assert!(
            stripped.contains(r#""quote \" // still inside string""#),
            "escaped quote followed by // inside string must not be truncated: {stripped}"
        );
        assert!(
            !stripped.contains("trailing comment") && !stripped.contains("real comment"),
            "actual trailing // comments must be stripped: {stripped}"
        );
    }

    #[test]
    fn missing_gift_toml_records_false_supply_chain_flags_and_explicit_policy_enforces_audit() {
        let ir = compile_system_spec_ir("drone_fc.gift", DRONE_CONTROLLER_P1, None)
            .expect("standalone .gift source must compile to SystemSpecIr");
        assert!(!ir.supply_chain.build_policy_configured);
        assert!(!ir.supply_chain.offline_mode);
        assert!(!ir.supply_chain.network_namespace_isolated);
        assert!(!ir.supply_chain.readonly_source_mount);
        assert!(!ir.supply_chain.deny_toml_present);
        assert!(!ir.supply_chain.cargo_deny_passed);

        let standalone_rep = verify_single_source_engineering_gates(&ir);
        assert!(standalone_rep.passed);
        assert!(
            !standalone_rep
                .supply_chain_policy_check
                .build_isolation_compliant
        );

        let insecure_toml = r#"
[supply_chain]
offline_mode = false
network_namespace_isolated = true
readonly_source_mount = true
deny_toml_present = true
cargo_deny_passed = true
"#;
        let insecure_ir =
            compile_system_spec_ir("drone_fc.gift", DRONE_CONTROLLER_P1, Some(insecure_toml))
                .expect("explicit supply_chain manifest must parse");
        assert!(insecure_ir.supply_chain.build_policy_configured);
        assert!(!insecure_ir.supply_chain.offline_mode);
        let insecure_rep = verify_single_source_engineering_gates(&insecure_ir);
        assert!(!insecure_rep.passed);
        assert!(!insecure_rep.supply_chain_policy_check.passed);
        assert!(
            !insecure_rep
                .supply_chain_policy_check
                .build_isolation_compliant
        );
    }
}
