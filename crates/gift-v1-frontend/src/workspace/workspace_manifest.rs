// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Gift v1.0 multi-file workspace manifest (`gift.toml`), dependency DAG resolution,
//! and offline lockfile (`gift.lock`) verification.
//!
//! Pure `std` implementation with deterministic `BTreeMap`/`BTreeSet` ordering and
//! FIPS 180-4 SHA-256 content digests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code for malformed `gift.toml` or `gift.lock` syntax and schema violations.
pub const ERR_PKG_PARSE: &str = "E-PKG-PARSE";
/// Error code for cyclic package dependencies in a workspace DAG.
pub const ERR_PKG_CYCLE: &str = "E-PKG-CYCLE";
/// Error code for missing workspace members or unresolved local path dependencies.
pub const ERR_PKG_MISSING_MEMBER: &str = "E-PKG-MISSING-MEMBER";
/// Error code for lockfile digest, file-set, or root-hash drift.
pub const ERR_PKG_LOCK_DRIFT: &str = "E-PKG-LOCK-DRIFT";
/// Error code for Class 1 cross-table limit law violations in `gift.toml [limits.*]`.
pub const ERR_LIMIT_CLASS1_VIOLATION: &str = "E-LIMIT-CLASS1-VIOLATION";
/// Error code for Class 1 target-derived stack law violations (`effective_step_stack_bytes <= thread_stack_bytes / 4`).
pub const ERR_LIMIT_STACK_LAW: &str = "E-LIMIT-STACK-LAW";

/// Structured diagnostic error for manifest parsing, DAG resolution, and lockfile checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub code: &'static str,
    pub line: Option<usize>,
    pub message: String,
}

impl ManifestError {
    pub fn parse(line: usize, message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_PARSE,
            line: Some(line),
            message: message.into(),
        }
    }

    pub fn parse_global(message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_PARSE,
            line: None,
            message: message.into(),
        }
    }

    pub fn cycle(cycle_nodes: &[String]) -> Self {
        Self {
            code: ERR_PKG_CYCLE,
            line: None,
            message: format!("cyclic dependency detected: {}", cycle_nodes.join(" -> ")),
        }
    }

    pub fn missing_member(member: impl AsRef<str>, detail: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_MISSING_MEMBER,
            line: None,
            message: format!(
                "missing workspace member '{}': {}",
                member.as_ref(),
                detail.into()
            ),
        }
    }

    pub fn lock_drift(message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_LOCK_DRIFT,
            line: None,
            message: message.into(),
        }
    }

    pub fn limit_class1_violation(message: impl Into<String>) -> Self {
        Self {
            code: ERR_LIMIT_CLASS1_VIOLATION,
            line: None,
            message: message.into(),
        }
    }

    pub fn limit_stack_law(message: impl Into<String>) -> Self {
        Self {
            code: ERR_LIMIT_STACK_LAW,
            line: None,
            message: message.into(),
        }
    }
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "[{}] line {}: {}", self.code, line, self.message),
            None => write!(f, "[{}] {}", self.code, self.message),
        }
    }
}

impl std::error::Error for ManifestError {}

/// Package metadata from the `[package]` section of `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageMeta {
    pub name: String,
    pub version: String,
    pub edition: String,
    pub entry: Option<String>,
    pub description: Option<String>,
}

/// Workspace configuration from the `[workspace]` section of `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceConfig {
    pub members: Vec<String>,
    pub exclude: Vec<String>,
    pub resolver: Option<String>,
}

/// Single dependency specification from `[dependencies]` or `[dependencies.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencySpec {
    pub name: String,
    pub version: Option<String>,
    pub path: Option<String>,
    pub optional: bool,
    pub features: Vec<String>,
}

/// `[limits.core_m0]` configuration for Zone A pure-kernel execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreM0Limits {
    /// Optional explicit override for `core_m0` step stack depth in bytes.
    /// When `None`, derived per target as `target.thread_stack_bytes / 4`.
    pub max_step_stack_bytes: Option<usize>,
    /// Weighted fuel ceiling per deterministic `core_m0` step.
    pub max_step_fuel: u64,
    /// Scratch buffer capacity in bytes for `&mut StepScratch`.
    pub max_scratch_bytes: usize,
    /// Static acyclic call depth cap for `core_m0` entrypoints.
    pub max_call_depth: usize,
}

impl Default for CoreM0Limits {
    fn default() -> Self {
        Self {
            max_step_stack_bytes: None,
            max_step_fuel: 1_000_000,
            max_scratch_bytes: 65_536,
            max_call_depth: 64,
        }
    }
}

/// `[limits.targets.<name>]` target profile configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetLimits {
    /// Target pointer width in bytes (Class 1 law: strictly `4` or `8`).
    pub ptr_bytes: u8,
    /// Target OS/runtime thread stack size in bytes (Class 1 law: `> 0`).
    pub thread_stack_bytes: usize,
    /// Optional target-specific step stack override in bytes (`<= thread_stack_bytes / 4`).
    pub max_step_stack_bytes: Option<usize>,
    /// Optional target heap budget in bytes (`Some(0)` for `#![no_std]` zero-heap targets).
    pub max_heap_bytes: Option<usize>,
}

impl Default for TargetLimits {
    fn default() -> Self {
        Self {
            ptr_bytes: 8,
            thread_stack_bytes: 2_097_152,
            max_step_stack_bytes: None,
            max_heap_bytes: None,
        }
    }
}

/// `[limits.codec]` configuration for canonical GFCBOR1/wire codec recursion & payload caps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecLimits {
    /// Maximum nesting depth permitted in Zone A (`<= zone_c_max_depth`).
    pub zone_a_max_depth: u32,
    /// Maximum nesting depth permitted at Zone C ingress (`> 3 * runtime.max_cps_recursion_depth`).
    pub zone_c_max_depth: u32,
    /// Maximum serialized payload size in bytes.
    pub max_payload_bytes: usize,
    /// Maximum element count in a single decoded collection.
    pub max_collection_len: usize,
}

impl Default for CodecLimits {
    fn default() -> Self {
        Self {
            zone_a_max_depth: 32,
            zone_c_max_depth: 256,
            max_payload_bytes: 16_777_216,
            max_collection_len: 65_536,
        }
    }
}

/// `[limits.wire]` configuration for GFC1/GFI1/GFTSPAN1/GSP2 wire framing caps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireLimits {
    pub max_frame_bytes: usize,
    pub max_gfc1_steps: usize,
    pub max_gfi1_symbols: usize,
    pub max_header_bytes: usize,
}

impl Default for WireLimits {
    fn default() -> Self {
        Self {
            max_frame_bytes: 16_777_216,
            max_gfc1_steps: 1_048_576,
            max_gfi1_symbols: 65_536,
            max_header_bytes: 65_536,
        }
    }
}

/// `[limits.smt]` configuration for SMT-LIB2 solver budgets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtLimits {
    pub timeout_ms: u64,
    pub rlimit: u64,
    pub max_vc_obligations: usize,
    pub max_parallel_workers: usize,
}

impl Default for SmtLimits {
    fn default() -> Self {
        Self {
            timeout_ms: 5_000,
            rlimit: 10_000_000,
            max_vc_obligations: 10_000,
            max_parallel_workers: 8,
        }
    }
}

/// `[limits.compiler]` configuration for frontend/middle-end budgets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilerLimits {
    pub max_diagnostics: usize,
    pub max_type_unify_depth: usize,
    pub max_mono_instantiations: usize,
    pub max_inline_cost: usize,
}

impl Default for CompilerLimits {
    fn default() -> Self {
        Self {
            max_diagnostics: 100,
            max_type_unify_depth: 256,
            max_mono_instantiations: 65_536,
            max_inline_cost: 256,
        }
    }
}

/// `[limits.lsp]` configuration for language server responsiveness budgets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspLimits {
    pub debounce_ms: u64,
    pub max_completion_items: usize,
    pub max_hover_bytes: usize,
    pub max_open_documents: usize,
}

impl Default for LspLimits {
    fn default() -> Self {
        Self {
            debounce_ms: 50,
            max_completion_items: 200,
            max_hover_bytes: 16_384,
            max_open_documents: 4_096,
        }
    }
}

/// `[limits.vm]` configuration for deterministic bytecode VM execution limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmLimits {
    pub max_instructions: u64,
    pub max_call_frames: usize,
    pub max_heap_objects: usize,
    pub max_bytecode_bytes: usize,
}

impl Default for VmLimits {
    fn default() -> Self {
        Self {
            max_instructions: 10_000_000,
            max_call_frames: 1_024,
            max_heap_objects: 1_048_576,
            max_bytecode_bytes: 16_777_216,
        }
    }
}

/// `[limits.runtime]` configuration for durable CPS & outbox/inbox retention windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeLimits {
    /// Maximum persisted CPS recursion depth (`codec.zone_c_max_depth > 3 * max_cps_recursion_depth`).
    pub max_cps_recursion_depth: u32,
    /// Deduplication inbox retention in seconds (`>= 2 * broker_topic_retention_secs`).
    pub inbox_retention_secs: u64,
    /// Broker topic retention in seconds.
    pub broker_topic_retention_secs: u64,
    /// Maximum concurrent in-flight effect invocations.
    pub max_inflight_effects: usize,
}

impl Default for RuntimeLimits {
    fn default() -> Self {
        Self {
            max_cps_recursion_depth: 64,
            inbox_retention_secs: 604_800,
            broker_topic_retention_secs: 259_200,
            max_inflight_effects: 4_096,
        }
    }
}

/// `[limits.ops]` configuration for graceful shutdown & Kubernetes lifecycle timings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsLimits {
    /// Kubernetes `terminationGracePeriodSeconds`.
    pub k8s_termination_grace_secs: u64,
    /// Kubernetes `preStop` hook sleep duration in seconds.
    pub k8s_pre_stop_secs: u64,
    /// Application-level graceful drain window in milliseconds.
    pub shutdown_grace_ms: u64,
    /// Safety buffer in seconds between drain completion and SIGKILL.
    pub k8s_safety_buffer_secs: u64,
}

impl Default for OpsLimits {
    fn default() -> Self {
        Self {
            k8s_termination_grace_secs: 60,
            k8s_pre_stop_secs: 5,
            shutdown_grace_ms: 30_000,
            k8s_safety_buffer_secs: 15,
        }
    }
}

/// `[limits.resilience]` configuration for circuit breakers, retries, and CoDel queues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResilienceLimits {
    /// Circuit-breaker failure threshold in basis points (`0 < bps <= 10_000`).
    pub cb_failure_threshold_bps: u32,
    /// Initial retry backoff in milliseconds (`<= retry_backoff_max_ms`).
    pub retry_backoff_base_ms: u64,
    /// Maximum retry backoff in milliseconds.
    pub retry_backoff_max_ms: u64,
    /// Maximum concurrent probe requests in half-open state (`>= 1`).
    pub cb_half_open_max_probes: u32,
    /// Consecutive successful probes required to close the circuit (`>= 1`).
    pub cb_half_open_success_threshold: u32,
    /// CoDel target sojourn time in milliseconds (`<= codel_interval_ms`).
    pub codel_target_sojourn_ms: u64,
    /// CoDel sliding interval in milliseconds.
    pub codel_interval_ms: u64,
}

impl Default for ResilienceLimits {
    fn default() -> Self {
        Self {
            cb_failure_threshold_bps: 5_000,
            retry_backoff_base_ms: 100,
            retry_backoff_max_ms: 30_000,
            cb_half_open_max_probes: 3,
            cb_half_open_success_threshold: 2,
            codel_target_sojourn_ms: 5,
            codel_interval_ms: 100,
        }
    }
}

/// `[limits.observe]` configuration for lock-free observability ring buffers and cardinality caps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserveLimits {
    /// Telemetry ring buffer capacity (Class 1 law: power of two and `>= 64`).
    pub ring_cap: usize,
    /// Default series cardinality cap per metric (`<= max_series_per_metric`).
    pub default_series_per_metric: usize,
    /// Hard maximum series cardinality cap per metric.
    pub max_series_per_metric: usize,
    /// Maximum attributes attached to a single trace span.
    pub max_span_attributes: usize,
}

impl Default for ObserveLimits {
    fn default() -> Self {
        Self {
            ring_cap: 4_096,
            default_series_per_metric: 1_000,
            max_series_per_metric: 10_000,
            max_span_attributes: 64,
        }
    }
}

/// Unified container for all 12 `gift.toml [limits.*]` tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitsConfig {
    pub core_m0: CoreM0Limits,
    pub targets: BTreeMap<String, TargetLimits>,
    pub codec: CodecLimits,
    pub wire: WireLimits,
    pub smt: SmtLimits,
    pub compiler: CompilerLimits,
    pub lsp: LspLimits,
    pub vm: VmLimits,
    pub runtime: RuntimeLimits,
    pub ops: OpsLimits,
    pub resilience: ResilienceLimits,
    pub observe: ObserveLimits,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        let mut targets = BTreeMap::new();
        targets.insert(
            "server".to_string(),
            TargetLimits {
                ptr_bytes: 8,
                thread_stack_bytes: 2_097_152,
                max_step_stack_bytes: None,
                max_heap_bytes: None,
            },
        );
        targets.insert(
            "musl".to_string(),
            TargetLimits {
                ptr_bytes: 8,
                thread_stack_bytes: 131_072,
                max_step_stack_bytes: None,
                max_heap_bytes: None,
            },
        );
        targets.insert(
            "wasm_client".to_string(),
            TargetLimits {
                ptr_bytes: 4,
                thread_stack_bytes: 1_048_576,
                max_step_stack_bytes: None,
                max_heap_bytes: Some(67_108_864),
            },
        );
        targets.insert(
            "embedded_ptr4".to_string(),
            TargetLimits {
                ptr_bytes: 4,
                thread_stack_bytes: 65_536,
                max_step_stack_bytes: None,
                max_heap_bytes: Some(0),
            },
        );

        Self {
            core_m0: CoreM0Limits::default(),
            targets,
            codec: CodecLimits::default(),
            wire: WireLimits::default(),
            smt: SmtLimits::default(),
            compiler: CompilerLimits::default(),
            lsp: LspLimits::default(),
            vm: VmLimits::default(),
            runtime: RuntimeLimits::default(),
            ops: OpsLimits::default(),
            resilience: ResilienceLimits::default(),
            observe: ObserveLimits::default(),
        }
    }
}

impl LimitsConfig {
    /// Computes the Class 1 validated effective `core_m0` step stack budget in bytes
    /// for `target_name`.
    ///
    /// Precedence:
    /// 1. `targets[target_name].max_step_stack_bytes` (if explicitly set)
    /// 2. `core_m0.max_step_stack_bytes` (if explicitly set)
    /// 3. Target-derived Class 1 ceiling `targets[target_name].thread_stack_bytes / 4`
    pub fn effective_step_stack_bytes(&self, target_name: &str) -> Result<usize, String> {
        let target = self.targets.get(target_name).ok_or_else(|| {
            format!("[{ERR_LIMIT_STACK_LAW}] unknown target profile '{target_name}'")
        })?;

        if target.ptr_bytes != 4 && target.ptr_bytes != 8 {
            return Err(format!(
                "[{ERR_LIMIT_STACK_LAW}] target '{target_name}': ptr_bytes={} is invalid (only 4 or 8 allowed)",
                target.ptr_bytes
            ));
        }

        if target.thread_stack_bytes == 0 {
            return Err(format!(
                "[{ERR_LIMIT_STACK_LAW}] target '{target_name}': thread_stack_bytes must be > 0"
            ));
        }

        let law_ceiling = target.thread_stack_bytes / 4;
        let requested = target
            .max_step_stack_bytes
            .or(self.core_m0.max_step_stack_bytes)
            .unwrap_or(law_ceiling);

        if requested == 0 || requested > law_ceiling {
            return Err(format!(
                "[{ERR_LIMIT_STACK_LAW}] target '{target_name}': effective_step_stack_bytes ({requested}) violates Class 1 stack law (must be 1..={law_ceiling}, derived from thread_stack_bytes={}/4)",
                target.thread_stack_bytes
            ));
        }

        Ok(requested)
    }

    /// Validates all 7 Class 1 cross-table physical/mathematical/protocol laws.
    ///
    /// Returns `Ok(())` when every invariant holds, or `Err(violations)` listing all
    /// detected violations in deterministic order.
    pub fn validate_class1_laws(&self) -> Result<(), Vec<String>> {
        let mut violations = Vec::new();

        // Law 1 & Law 7: per-target ptr_bytes in {4, 8}, thread_stack_bytes > 0,
        // and effective_step_stack_bytes <= thread_stack_bytes / 4.
        for (target_name, target) in &self.targets {
            let mut target_structural_ok = true;
            if target.ptr_bytes != 4 && target.ptr_bytes != 8 {
                violations.push(format!(
                    "[{ERR_LIMIT_STACK_LAW}] target '{target_name}': ptr_bytes={} is invalid (only 4 or 8 allowed)",
                    target.ptr_bytes
                ));
                target_structural_ok = false;
            }
            if target.thread_stack_bytes == 0 {
                violations.push(format!(
                    "[{ERR_LIMIT_STACK_LAW}] target '{target_name}': thread_stack_bytes must be > 0"
                ));
                target_structural_ok = false;
            }
            if target_structural_ok
                && let Err(err) = self.effective_step_stack_bytes(target_name)
            {
                violations.push(err);
            }
        }

        // Law 2: codec.zone_c_max_depth > 3 * runtime.max_cps_recursion_depth
        //        and codec.zone_a_max_depth <= codec.zone_c_max_depth.
        let min_zone_c_exclusive =
            3u64.saturating_mul(u64::from(self.runtime.max_cps_recursion_depth));
        if u64::from(self.codec.zone_c_max_depth) <= min_zone_c_exclusive {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] codec.zone_c_max_depth ({}) must be > 3 * runtime.max_cps_recursion_depth ({})",
                self.codec.zone_c_max_depth, min_zone_c_exclusive
            ));
        }
        if self.codec.zone_a_max_depth > self.codec.zone_c_max_depth {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] codec.zone_a_max_depth ({}) must be <= codec.zone_c_max_depth ({})",
                self.codec.zone_a_max_depth, self.codec.zone_c_max_depth
            ));
        }

        // Law 3: observe.ring_cap.is_power_of_two() && observe.ring_cap >= 64
        //        and observe.default_series_per_metric <= observe.max_series_per_metric.
        if !(self.observe.ring_cap.is_power_of_two() && self.observe.ring_cap >= 64) {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] observe.ring_cap ({}) must be a power of two and >= 64",
                self.observe.ring_cap
            ));
        }
        if self.observe.default_series_per_metric > self.observe.max_series_per_metric {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] observe.default_series_per_metric ({}) must be <= observe.max_series_per_metric ({})",
                self.observe.default_series_per_metric, self.observe.max_series_per_metric
            ));
        }

        // Law 4: ops.k8s_termination_grace_secs >=
        //        ops.k8s_pre_stop_secs + ops.shutdown_grace_ms.div_ceil(1000) + ops.k8s_safety_buffer_secs.
        let required_k8s_grace = self
            .ops
            .k8s_pre_stop_secs
            .saturating_add(self.ops.shutdown_grace_ms.div_ceil(1000))
            .saturating_add(self.ops.k8s_safety_buffer_secs);
        if self.ops.k8s_termination_grace_secs < required_k8s_grace {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] ops.k8s_termination_grace_secs ({}) must be >= k8s_pre_stop_secs + ceil(shutdown_grace_ms/1000) + k8s_safety_buffer_secs ({required_k8s_grace})",
                self.ops.k8s_termination_grace_secs
            ));
        }

        // Law 5: runtime.inbox_retention_secs >= 2 * runtime.broker_topic_retention_secs.
        let min_inbox_retention = self.runtime.broker_topic_retention_secs.saturating_mul(2);
        if self.runtime.inbox_retention_secs < min_inbox_retention {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] runtime.inbox_retention_secs ({}) must be >= 2 * runtime.broker_topic_retention_secs ({min_inbox_retention})",
                self.runtime.inbox_retention_secs
            ));
        }

        // Law 6: resilience bounds.
        if self.resilience.cb_failure_threshold_bps == 0
            || self.resilience.cb_failure_threshold_bps > 10_000
        {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] resilience.cb_failure_threshold_bps ({}) must satisfy 0 < bps <= 10_000",
                self.resilience.cb_failure_threshold_bps
            ));
        }
        if self.resilience.retry_backoff_base_ms > self.resilience.retry_backoff_max_ms {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] resilience.retry_backoff_base_ms ({}) must be <= resilience.retry_backoff_max_ms ({})",
                self.resilience.retry_backoff_base_ms, self.resilience.retry_backoff_max_ms
            ));
        }
        if self.resilience.cb_half_open_max_probes < 1 {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] resilience.cb_half_open_max_probes ({}) must be >= 1",
                self.resilience.cb_half_open_max_probes
            ));
        }
        if self.resilience.cb_half_open_success_threshold < 1 {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] resilience.cb_half_open_success_threshold ({}) must be >= 1",
                self.resilience.cb_half_open_success_threshold
            ));
        }
        if self.resilience.codel_target_sojourn_ms > self.resilience.codel_interval_ms {
            violations.push(format!(
                "[{ERR_LIMIT_CLASS1_VIOLATION}] resilience.codel_target_sojourn_ms ({}) must be <= resilience.codel_interval_ms ({})",
                self.resilience.codel_target_sojourn_ms, self.resilience.codel_interval_ms
            ));
        }

        if violations.is_empty() {
            Ok(())
        } else {
            Err(violations)
        }
    }
}

/// Parsed representation of a Gift v1.0 `gift.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GiftManifest {
    pub package: Option<PackageMeta>,
    pub workspace: Option<WorkspaceConfig>,
    pub dependencies: BTreeMap<String, DependencySpec>,
    pub limits: LimitsConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActiveSection {
    None,
    Package,
    Workspace,
    Dependencies,
    DependencyTable(String),
    LimitsCoreM0,
    LimitsTarget(String),
    LimitsCodec,
    LimitsWire,
    LimitsSmt,
    LimitsCompiler,
    LimitsLsp,
    LimitsVm,
    LimitsRuntime,
    LimitsOps,
    LimitsResilience,
    LimitsObserve,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TomlValue {
    Str(String),
    Bool(bool),
    Int(u64),
    Array(Vec<String>),
    InlineTable(BTreeMap<String, TomlValue>),
}

/// Parses a Gift v1.0 `gift.toml` manifest supporting `[package]`, `[workspace]`,
/// `[dependencies]`, and `[dependencies.<name>]` sections.
pub fn parse_gift_toml(input: &str) -> Result<GiftManifest, ManifestError> {
    let lines: Vec<&str> = input.lines().collect();
    let mut section = ActiveSection::None;

    let mut seen_package_section = false;
    let mut seen_workspace_section = false;
    let mut seen_dependencies_section = false;
    let mut seen_dep_subtables: BTreeSet<String> = BTreeSet::new();

    let mut pkg_name: Option<String> = None;
    let mut pkg_version: Option<String> = None;
    let mut pkg_edition: Option<String> = None;
    let mut pkg_entry: Option<String> = None;
    let mut pkg_description: Option<String> = None;

    let mut ws_members: Option<Vec<String>> = None;
    let mut ws_exclude: Option<Vec<String>> = None;
    let mut ws_resolver: Option<String> = None;

    let mut dependencies: BTreeMap<String, DependencySpec> = BTreeMap::new();
    let mut dep_subtable_fields: BTreeMap<String, (usize, BTreeMap<String, TomlValue>)> =
        BTreeMap::new();

    let mut limits = LimitsConfig::default();
    let mut seen_limit_sections: BTreeSet<String> = BTreeSet::new();
    let mut seen_limit_keys: BTreeSet<(String, String)> = BTreeSet::new();

    let mut idx = 0usize;
    while idx < lines.len() {
        let line_no = idx + 1;
        let stripped = strip_toml_comment(lines[idx]).trim();
        idx += 1;

        if stripped.is_empty() {
            continue;
        }

        if stripped.starts_with('[') {
            if !stripped.ends_with(']') || stripped.starts_with("[[") {
                return Err(ManifestError::parse(
                    line_no,
                    format!("invalid section header '{stripped}'"),
                ));
            }
            let header = stripped[1..stripped.len() - 1].trim();
            if header.is_empty() {
                return Err(ManifestError::parse(line_no, "empty section header"));
            }

            if header == "package" {
                if seen_package_section {
                    return Err(ManifestError::parse(line_no, "duplicate [package] section"));
                }
                seen_package_section = true;
                section = ActiveSection::Package;
            } else if header == "workspace" {
                if seen_workspace_section {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [workspace] section",
                    ));
                }
                seen_workspace_section = true;
                section = ActiveSection::Workspace;
            } else if header == "dependencies" {
                if seen_dependencies_section {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [dependencies] section",
                    ));
                }
                seen_dependencies_section = true;
                section = ActiveSection::Dependencies;
            } else if let Some(dep_name_raw) = header.strip_prefix("dependencies.") {
                let dep_name = parse_key_name(dep_name_raw.trim(), line_no)?;
                if !seen_dep_subtables.insert(dep_name.clone())
                    || dependencies.contains_key(&dep_name)
                {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate dependency '{dep_name}'"),
                    ));
                }
                dep_subtable_fields.insert(dep_name.clone(), (line_no, BTreeMap::new()));
                section = ActiveSection::DependencyTable(dep_name);
            } else if header == "limits.core_m0" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.core_m0] section",
                    ));
                }
                section = ActiveSection::LimitsCoreM0;
            } else if let Some(target_raw) = header.strip_prefix("limits.targets.") {
                let target_name = parse_key_name(target_raw.trim(), line_no)?;
                let canonical = format!("limits.targets.{target_name}");
                if !seen_limit_sections.insert(canonical) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate [limits.targets.{target_name}] section"),
                    ));
                }
                limits.targets.entry(target_name.clone()).or_default();
                section = ActiveSection::LimitsTarget(target_name);
            } else if header == "limits.codec" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.codec] section",
                    ));
                }
                section = ActiveSection::LimitsCodec;
            } else if header == "limits.wire" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.wire] section",
                    ));
                }
                section = ActiveSection::LimitsWire;
            } else if header == "limits.smt" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.smt] section",
                    ));
                }
                section = ActiveSection::LimitsSmt;
            } else if header == "limits.compiler" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.compiler] section",
                    ));
                }
                section = ActiveSection::LimitsCompiler;
            } else if header == "limits.lsp" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.lsp] section",
                    ));
                }
                section = ActiveSection::LimitsLsp;
            } else if header == "limits.vm" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.vm] section",
                    ));
                }
                section = ActiveSection::LimitsVm;
            } else if header == "limits.runtime" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.runtime] section",
                    ));
                }
                section = ActiveSection::LimitsRuntime;
            } else if header == "limits.ops" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.ops] section",
                    ));
                }
                section = ActiveSection::LimitsOps;
            } else if header == "limits.resilience" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.resilience] section",
                    ));
                }
                section = ActiveSection::LimitsResilience;
            } else if header == "limits.observe" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.observe] section",
                    ));
                }
                section = ActiveSection::LimitsObserve;
            } else {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unsupported section '[{header}]'"),
                ));
            }
            continue;
        }

        if section == ActiveSection::None {
            return Err(ManifestError::parse(
                line_no,
                "key-value pair found before any section header",
            ));
        }

        let (raw_key, raw_val_head) = split_key_value(stripped, line_no)?;
        let key = parse_key_name(raw_key, line_no)?;

        // Support multi-line arrays and inline tables.
        let mut raw_val = raw_val_head.to_string();
        while has_unclosed_delimiters(&raw_val) {
            if idx >= lines.len() {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unterminated array or inline table for key '{key}'"),
                ));
            }
            let next_part = strip_toml_comment(lines[idx]).trim();
            idx += 1;
            if !next_part.is_empty() {
                raw_val.push(' ');
                raw_val.push_str(next_part);
            }
        }

        let value = parse_toml_value(raw_val.trim(), line_no)?;

        match &section {
            ActiveSection::None => {
                return Err(ManifestError::parse(
                    line_no,
                    "key-value pair found before any section header",
                ));
            }
            ActiveSection::Package => match key.as_str() {
                "name" => {
                    if pkg_name.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.name"));
                    }
                    let s = expect_non_empty_string(value, "package.name", line_no)?;
                    pkg_name = Some(s);
                }
                "version" => {
                    if pkg_version.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.version"));
                    }
                    let s = expect_non_empty_string(value, "package.version", line_no)?;
                    pkg_version = Some(s);
                }
                "license" | "authors" => {
                    let _ = expect_non_empty_string(value, "package.meta", line_no)?;
                }
                "edition" => {
                    if pkg_edition.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.edition"));
                    }
                    let s = expect_non_empty_string(value, "package.edition", line_no)?;
                    pkg_edition = Some(s);
                }
                "entry" => {
                    if pkg_entry.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.entry"));
                    }
                    let s = expect_non_empty_string(value, "package.entry", line_no)?;
                    pkg_entry = Some(s);
                }
                "description" => {
                    if pkg_description.is_some() {
                        return Err(ManifestError::parse(
                            line_no,
                            "duplicate package.description",
                        ));
                    }
                    let s = expect_string(value, "package.description", line_no)?;
                    pkg_description = Some(s);
                }
                other => {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("unknown key '{other}' in [package]"),
                    ));
                }
            },
            ActiveSection::Workspace => match key.as_str() {
                "members" => {
                    if ws_members.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate workspace.members"));
                    }
                    let arr = expect_unique_non_empty_array(value, "workspace.members", line_no)?;
                    ws_members = Some(arr);
                }
                "exclude" => {
                    if ws_exclude.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate workspace.exclude"));
                    }
                    let arr = expect_unique_non_empty_array(value, "workspace.exclude", line_no)?;
                    ws_exclude = Some(arr);
                }
                "resolver" => {
                    if ws_resolver.is_some() {
                        return Err(ManifestError::parse(
                            line_no,
                            "duplicate workspace.resolver",
                        ));
                    }
                    let s = expect_non_empty_string(value, "workspace.resolver", line_no)?;
                    ws_resolver = Some(s);
                }
                other => {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("unknown key '{other}' in [workspace]"),
                    ));
                }
            },
            ActiveSection::Dependencies => {
                if dependencies.contains_key(&key) || dep_subtable_fields.contains_key(&key) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate dependency '{key}'"),
                    ));
                }
                let spec = build_dependency_spec(&key, value, line_no)?;
                dependencies.insert(key, spec);
            }
            ActiveSection::DependencyTable(dep_name) => {
                let (_, fields) = dep_subtable_fields
                    .get_mut(dep_name)
                    .ok_or_else(|| ManifestError::parse(line_no, "internal subtable error"))?;
                if fields.contains_key(&key) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate key '{key}' in [dependencies.{dep_name}]"),
                    ));
                }
                fields.insert(key, value);
            }
            ActiveSection::LimitsCoreM0 => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.core_m0", &key, line_no)?;
                match key.as_str() {
                    "max_step_stack_bytes" => {
                        limits.core_m0.max_step_stack_bytes = Some(expect_usize(
                            value,
                            "limits.core_m0.max_step_stack_bytes",
                            line_no,
                        )?);
                    }
                    "max_step_fuel" => {
                        limits.core_m0.max_step_fuel =
                            expect_u64(value, "limits.core_m0.max_step_fuel", line_no)?;
                    }
                    "max_scratch_bytes" => {
                        limits.core_m0.max_scratch_bytes =
                            expect_usize(value, "limits.core_m0.max_scratch_bytes", line_no)?;
                    }
                    "max_call_depth" => {
                        limits.core_m0.max_call_depth =
                            expect_usize(value, "limits.core_m0.max_call_depth", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.core_m0]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsTarget(target_name) => {
                let section_label = format!("limits.targets.{target_name}");
                ensure_unique_limit_key(&mut seen_limit_keys, &section_label, &key, line_no)?;
                let target = limits.targets.entry(target_name.clone()).or_default();
                match key.as_str() {
                    "ptr_bytes" => {
                        target.ptr_bytes =
                            expect_u8(value, &format!("{section_label}.ptr_bytes"), line_no)?;
                    }
                    "thread_stack_bytes" => {
                        target.thread_stack_bytes = expect_usize(
                            value,
                            &format!("{section_label}.thread_stack_bytes"),
                            line_no,
                        )?;
                    }
                    "max_step_stack_bytes" => {
                        target.max_step_stack_bytes = Some(expect_usize(
                            value,
                            &format!("{section_label}.max_step_stack_bytes"),
                            line_no,
                        )?);
                    }
                    "max_heap_bytes" => {
                        target.max_heap_bytes = Some(expect_usize(
                            value,
                            &format!("{section_label}.max_heap_bytes"),
                            line_no,
                        )?);
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [{section_label}]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsCodec => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.codec", &key, line_no)?;
                match key.as_str() {
                    "zone_a_max_depth" => {
                        limits.codec.zone_a_max_depth =
                            expect_u32(value, "limits.codec.zone_a_max_depth", line_no)?;
                    }
                    "zone_c_max_depth" => {
                        limits.codec.zone_c_max_depth =
                            expect_u32(value, "limits.codec.zone_c_max_depth", line_no)?;
                    }
                    "max_payload_bytes" => {
                        limits.codec.max_payload_bytes =
                            expect_usize(value, "limits.codec.max_payload_bytes", line_no)?;
                    }
                    "max_collection_len" => {
                        limits.codec.max_collection_len =
                            expect_usize(value, "limits.codec.max_collection_len", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.codec]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsWire => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.wire", &key, line_no)?;
                match key.as_str() {
                    "max_frame_bytes" => {
                        limits.wire.max_frame_bytes =
                            expect_usize(value, "limits.wire.max_frame_bytes", line_no)?;
                    }
                    "max_gfc1_steps" => {
                        limits.wire.max_gfc1_steps =
                            expect_usize(value, "limits.wire.max_gfc1_steps", line_no)?;
                    }
                    "max_gfi1_symbols" => {
                        limits.wire.max_gfi1_symbols =
                            expect_usize(value, "limits.wire.max_gfi1_symbols", line_no)?;
                    }
                    "max_header_bytes" => {
                        limits.wire.max_header_bytes =
                            expect_usize(value, "limits.wire.max_header_bytes", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.wire]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsSmt => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.smt", &key, line_no)?;
                match key.as_str() {
                    "timeout_ms" => {
                        limits.smt.timeout_ms =
                            expect_u64(value, "limits.smt.timeout_ms", line_no)?;
                    }
                    "rlimit" => {
                        limits.smt.rlimit = expect_u64(value, "limits.smt.rlimit", line_no)?;
                    }
                    "max_vc_obligations" => {
                        limits.smt.max_vc_obligations =
                            expect_usize(value, "limits.smt.max_vc_obligations", line_no)?;
                    }
                    "max_parallel_workers" => {
                        limits.smt.max_parallel_workers =
                            expect_usize(value, "limits.smt.max_parallel_workers", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.smt]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsCompiler => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.compiler", &key, line_no)?;
                match key.as_str() {
                    "max_diagnostics" => {
                        limits.compiler.max_diagnostics =
                            expect_usize(value, "limits.compiler.max_diagnostics", line_no)?;
                    }
                    "max_type_unify_depth" => {
                        limits.compiler.max_type_unify_depth =
                            expect_usize(value, "limits.compiler.max_type_unify_depth", line_no)?;
                    }
                    "max_mono_instantiations" => {
                        limits.compiler.max_mono_instantiations = expect_usize(
                            value,
                            "limits.compiler.max_mono_instantiations",
                            line_no,
                        )?;
                    }
                    "max_inline_cost" => {
                        limits.compiler.max_inline_cost =
                            expect_usize(value, "limits.compiler.max_inline_cost", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.compiler]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsLsp => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.lsp", &key, line_no)?;
                match key.as_str() {
                    "debounce_ms" => {
                        limits.lsp.debounce_ms =
                            expect_u64(value, "limits.lsp.debounce_ms", line_no)?;
                    }
                    "max_completion_items" => {
                        limits.lsp.max_completion_items =
                            expect_usize(value, "limits.lsp.max_completion_items", line_no)?;
                    }
                    "max_hover_bytes" => {
                        limits.lsp.max_hover_bytes =
                            expect_usize(value, "limits.lsp.max_hover_bytes", line_no)?;
                    }
                    "max_open_documents" => {
                        limits.lsp.max_open_documents =
                            expect_usize(value, "limits.lsp.max_open_documents", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.lsp]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsVm => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.vm", &key, line_no)?;
                match key.as_str() {
                    "max_instructions" => {
                        limits.vm.max_instructions =
                            expect_u64(value, "limits.vm.max_instructions", line_no)?;
                    }
                    "max_call_frames" => {
                        limits.vm.max_call_frames =
                            expect_usize(value, "limits.vm.max_call_frames", line_no)?;
                    }
                    "max_heap_objects" => {
                        limits.vm.max_heap_objects =
                            expect_usize(value, "limits.vm.max_heap_objects", line_no)?;
                    }
                    "max_bytecode_bytes" => {
                        limits.vm.max_bytecode_bytes =
                            expect_usize(value, "limits.vm.max_bytecode_bytes", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.vm]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsRuntime => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.runtime", &key, line_no)?;
                match key.as_str() {
                    "max_cps_recursion_depth" => {
                        limits.runtime.max_cps_recursion_depth = expect_u32(
                            value,
                            "limits.runtime.max_cps_recursion_depth",
                            line_no,
                        )?;
                    }
                    "inbox_retention_secs" => {
                        limits.runtime.inbox_retention_secs =
                            expect_u64(value, "limits.runtime.inbox_retention_secs", line_no)?;
                    }
                    "broker_topic_retention_secs" => {
                        limits.runtime.broker_topic_retention_secs = expect_u64(
                            value,
                            "limits.runtime.broker_topic_retention_secs",
                            line_no,
                        )?;
                    }
                    "max_inflight_effects" => {
                        limits.runtime.max_inflight_effects =
                            expect_usize(value, "limits.runtime.max_inflight_effects", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.runtime]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsOps => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.ops", &key, line_no)?;
                match key.as_str() {
                    "k8s_termination_grace_secs" => {
                        limits.ops.k8s_termination_grace_secs = expect_u64(
                            value,
                            "limits.ops.k8s_termination_grace_secs",
                            line_no,
                        )?;
                    }
                    "k8s_pre_stop_secs" => {
                        limits.ops.k8s_pre_stop_secs =
                            expect_u64(value, "limits.ops.k8s_pre_stop_secs", line_no)?;
                    }
                    "shutdown_grace_ms" => {
                        limits.ops.shutdown_grace_ms =
                            expect_u64(value, "limits.ops.shutdown_grace_ms", line_no)?;
                    }
                    "k8s_safety_buffer_secs" => {
                        limits.ops.k8s_safety_buffer_secs =
                            expect_u64(value, "limits.ops.k8s_safety_buffer_secs", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.ops]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsResilience => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.resilience", &key, line_no)?;
                match key.as_str() {
                    "cb_failure_threshold_bps" => {
                        limits.resilience.cb_failure_threshold_bps = expect_u32(
                            value,
                            "limits.resilience.cb_failure_threshold_bps",
                            line_no,
                        )?;
                    }
                    "retry_backoff_base_ms" => {
                        limits.resilience.retry_backoff_base_ms = expect_u64(
                            value,
                            "limits.resilience.retry_backoff_base_ms",
                            line_no,
                        )?;
                    }
                    "retry_backoff_max_ms" => {
                        limits.resilience.retry_backoff_max_ms = expect_u64(
                            value,
                            "limits.resilience.retry_backoff_max_ms",
                            line_no,
                        )?;
                    }
                    "cb_half_open_max_probes" => {
                        limits.resilience.cb_half_open_max_probes = expect_u32(
                            value,
                            "limits.resilience.cb_half_open_max_probes",
                            line_no,
                        )?;
                    }
                    "cb_half_open_success_threshold" => {
                        limits.resilience.cb_half_open_success_threshold = expect_u32(
                            value,
                            "limits.resilience.cb_half_open_success_threshold",
                            line_no,
                        )?;
                    }
                    "codel_target_sojourn_ms" => {
                        limits.resilience.codel_target_sojourn_ms = expect_u64(
                            value,
                            "limits.resilience.codel_target_sojourn_ms",
                            line_no,
                        )?;
                    }
                    "codel_interval_ms" => {
                        limits.resilience.codel_interval_ms =
                            expect_u64(value, "limits.resilience.codel_interval_ms", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.resilience]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsObserve => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.observe", &key, line_no)?;
                match key.as_str() {
                    "ring_cap" => {
                        limits.observe.ring_cap =
                            expect_usize(value, "limits.observe.ring_cap", line_no)?;
                    }
                    "default_series_per_metric" => {
                        limits.observe.default_series_per_metric = expect_usize(
                            value,
                            "limits.observe.default_series_per_metric",
                            line_no,
                        )?;
                    }
                    "max_series_per_metric" => {
                        limits.observe.max_series_per_metric =
                            expect_usize(value, "limits.observe.max_series_per_metric", line_no)?;
                    }
                    "max_span_attributes" => {
                        limits.observe.max_span_attributes =
                            expect_usize(value, "limits.observe.max_span_attributes", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.observe]"),
                        ));
                    }
                }
            }
        }
    }

    for (dep_name, (sub_line, fields)) in dep_subtable_fields {
        let spec = build_dependency_spec(&dep_name, TomlValue::InlineTable(fields), sub_line)?;
        dependencies.insert(dep_name, spec);
    }

    let package = if seen_package_section {
        let name = pkg_name.ok_or_else(|| {
            ManifestError::parse_global("[package] section is missing required field 'name'")
        })?;
        let version = pkg_version.ok_or_else(|| {
            ManifestError::parse_global("[package] section is missing required field 'version'")
        })?;
        Some(PackageMeta {
            name,
            version,
            edition: pkg_edition.unwrap_or_else(|| "1.0".to_string()),
            entry: pkg_entry,
            description: pkg_description,
        })
    } else {
        None
    };

    let workspace = if seen_workspace_section {
        Some(WorkspaceConfig {
            members: ws_members.unwrap_or_default(),
            exclude: ws_exclude.unwrap_or_default(),
            resolver: ws_resolver,
        })
    } else {
        None
    };

    if package.is_none() && workspace.is_none() {
        return Err(ManifestError::parse_global(
            "manifest must declare at least a [package] or [workspace] section",
        ));
    }

    Ok(GiftManifest {
        package,
        workspace,
        dependencies,
        limits,
    })
}

fn build_dependency_spec(
    name: &str,
    value: TomlValue,
    line_no: usize,
) -> Result<DependencySpec, ManifestError> {
    match value {
        TomlValue::Str(version) => {
            if version.trim().is_empty() {
                return Err(ManifestError::parse(
                    line_no,
                    format!("dependency '{name}' version cannot be empty"),
                ));
            }
            Ok(DependencySpec {
                name: name.to_string(),
                version: Some(version),
                path: None,
                optional: false,
                features: Vec::new(),
            })
        }
        TomlValue::InlineTable(table) => {
            let mut version: Option<String> = None;
            let mut path: Option<String> = None;
            let mut optional = false;
            let mut features: Vec<String> = Vec::new();

            for (field, field_val) in table {
                match field.as_str() {
                    "version" => {
                        version = Some(expect_non_empty_string(
                            field_val,
                            &format!("dependencies.{name}.version"),
                            line_no,
                        )?);
                    }
                    "path" => {
                        path = Some(expect_non_empty_string(
                            field_val,
                            &format!("dependencies.{name}.path"),
                            line_no,
                        )?);
                    }
                    "optional" => {
                        optional = expect_bool(
                            field_val,
                            &format!("dependencies.{name}.optional"),
                            line_no,
                        )?;
                    }
                    "features" => {
                        features = expect_unique_non_empty_array(
                            field_val,
                            &format!("dependencies.{name}.features"),
                            line_no,
                        )?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in dependency '{name}'"),
                        ));
                    }
                }
            }

            if version.is_none() && path.is_none() {
                return Err(ManifestError::parse(
                    line_no,
                    format!("dependency '{name}' must specify at least 'version' or 'path'"),
                ));
            }

            Ok(DependencySpec {
                name: name.to_string(),
                version,
                path,
                optional,
                features,
            })
        }
        _ => Err(ManifestError::parse(
            line_no,
            format!("dependency '{name}' must be a version string or inline table"),
        )),
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;

    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

fn split_key_value(line: &str, line_no: usize) -> Result<(&str, &str), ManifestError> {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;

    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '=' => {
                    let key = line[..idx].trim();
                    let val = line[idx + 1..].trim();
                    if key.is_empty() {
                        return Err(ManifestError::parse(line_no, "empty key before '='"));
                    }
                    if val.is_empty() {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("missing value for key '{key}'"),
                        ));
                    }
                    return Ok((key, val));
                }
                _ => {}
            }
        }
    }

    Err(ManifestError::parse(
        line_no,
        format!("expected 'key = value' assignment, got '{line}'"),
    ))
}

fn parse_key_name(raw: &str, line_no: usize) -> Result<String, ManifestError> {
    if raw.is_empty() {
        return Err(ManifestError::parse(line_no, "empty key name"));
    }
    if raw.starts_with('"') || raw.starts_with('\'') {
        let parsed = parse_string_literal(raw, line_no)?;
        if parsed.is_empty() {
            return Err(ManifestError::parse(line_no, "quoted key cannot be empty"));
        }
        return Ok(parsed);
    }
    if raw
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Ok(raw.to_string())
    } else {
        Err(ManifestError::parse(
            line_no,
            format!("invalid bare key '{raw}'"),
        ))
    }
}

fn has_unclosed_delimiters(raw: &str) -> bool {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut brackets: i32 = 0;
    let mut braces: i32 = 0;

    for ch in raw.chars() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '[' => brackets += 1,
                ']' => brackets -= 1,
                '{' => braces += 1,
                '}' => braces -= 1,
                _ => {}
            }
        }
    }

    brackets > 0 || braces > 0
}

fn parse_toml_value(raw: &str, line_no: usize) -> Result<TomlValue, ManifestError> {
    if raw.is_empty() {
        return Err(ManifestError::parse(line_no, "empty value"));
    }
    if raw == "true" {
        return Ok(TomlValue::Bool(true));
    }
    if raw == "false" {
        return Ok(TomlValue::Bool(false));
    }
    if raw.starts_with('"') || raw.starts_with('\'') {
        return Ok(TomlValue::Str(parse_string_literal(raw, line_no)?));
    }
    if raw.starts_with('[') {
        if !raw.ends_with(']') {
            return Err(ManifestError::parse(line_no, "unterminated array literal"));
        }
        let inner = raw[1..raw.len() - 1].trim();
        if inner.is_empty() {
            return Ok(TomlValue::Array(Vec::new()));
        }
        let parts = split_top_level(inner, ',', line_no)?;
        let mut items = Vec::with_capacity(parts.len());
        for part in parts {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            items.push(parse_string_literal(trimmed, line_no)?);
        }
        return Ok(TomlValue::Array(items));
    }
    if raw.starts_with('{') {
        if !raw.ends_with('}') {
            return Err(ManifestError::parse(
                line_no,
                "unterminated inline table literal",
            ));
        }
        let inner = raw[1..raw.len() - 1].trim();
        let mut map = BTreeMap::new();
        if inner.is_empty() {
            return Ok(TomlValue::InlineTable(map));
        }
        let parts = split_top_level(inner, ',', line_no)?;
        for part in parts {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (k_raw, v_raw) = split_key_value(trimmed, line_no)?;
            let k = parse_key_name(k_raw, line_no)?;
            if map.contains_key(&k) {
                return Err(ManifestError::parse(
                    line_no,
                    format!("duplicate key '{k}' in inline table"),
                ));
            }
            let v = parse_toml_value(v_raw, line_no)?;
            map.insert(k, v);
        }
        return Ok(TomlValue::InlineTable(map));
    }

    if raw.starts_with(|c: char| c.is_ascii_digit()) {
        return Ok(TomlValue::Int(parse_u64_literal(raw, line_no)?));
    }

    Err(ManifestError::parse(
        line_no,
        format!("unsupported value syntax '{raw}'"),
    ))
}

fn parse_u64_literal(raw: &str, line_no: usize) -> Result<u64, ManifestError> {
    if raw.is_empty() || raw.starts_with('_') || raw.ends_with('_') || raw.contains("__") {
        return Err(ManifestError::parse(
            line_no,
            format!("invalid integer literal '{raw}'"),
        ));
    }
    let mut digits = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if ch == '_' {
            continue;
        } else {
            return Err(ManifestError::parse(
                line_no,
                format!("invalid integer literal '{raw}'"),
            ));
        }
    }
    if digits.is_empty() {
        return Err(ManifestError::parse(
            line_no,
            format!("invalid integer literal '{raw}'"),
        ));
    }
    digits.parse::<u64>().map_err(|_| {
        ManifestError::parse(line_no, format!("integer literal '{raw}' out of u64 range"))
    })
}

fn ensure_unique_limit_key(
    seen: &mut BTreeSet<(String, String)>,
    section: &str,
    key: &str,
    line_no: usize,
) -> Result<(), ManifestError> {
    if !seen.insert((section.to_string(), key.to_string())) {
        return Err(ManifestError::parse(
            line_no,
            format!("duplicate key '{key}' in [{section}]"),
        ));
    }
    Ok(())
}

fn split_top_level(
    input: &str,
    delimiter: char,
    line_no: usize,
) -> Result<Vec<&str>, ManifestError> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut brackets: i32 = 0;
    let mut braces: i32 = 0;

    for (idx, ch) in input.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '[' => brackets += 1,
                ']' => {
                    brackets -= 1;
                    if brackets < 0 {
                        return Err(ManifestError::parse(line_no, "unexpected ']'"));
                    }
                }
                '{' => braces += 1,
                '}' => {
                    braces -= 1;
                    if braces < 0 {
                        return Err(ManifestError::parse(line_no, "unexpected '}'"));
                    }
                }
                c if c == delimiter && brackets == 0 && braces == 0 => {
                    parts.push(&input[start..idx]);
                    start = idx + ch.len_utf8();
                }
                _ => {}
            }
        }
    }

    if in_double || in_single || brackets != 0 || braces != 0 {
        return Err(ManifestError::parse(
            line_no,
            "unbalanced quotes, brackets, or braces",
        ));
    }

    parts.push(&input[start..]);
    Ok(parts)
}

fn parse_string_literal(raw: &str, line_no: usize) -> Result<String, ManifestError> {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                let next = chars.next().ok_or_else(|| {
                    ManifestError::parse(line_no, "trailing backslash in string literal")
                })?;
                match next {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unsupported escape sequence '\\{other}'"),
                        ));
                    }
                }
            } else if ch == '"' {
                return Err(ManifestError::parse(
                    line_no,
                    "unescaped quote inside string literal",
                ));
            } else {
                out.push(ch);
            }
        }
        Ok(out)
    } else if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        let inner = &raw[1..raw.len() - 1];
        if inner.contains('\'') {
            return Err(ManifestError::parse(
                line_no,
                "single quote inside literal string",
            ));
        }
        Ok(inner.to_string())
    } else {
        Err(ManifestError::parse(
            line_no,
            format!("expected quoted string literal, got '{raw}'"),
        ))
    }
}

fn expect_string(value: TomlValue, field: &str, line_no: usize) -> Result<String, ManifestError> {
    match value {
        TomlValue::Str(s) => Ok(s),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected string for '{field}'"),
        )),
    }
}

fn expect_non_empty_string(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<String, ManifestError> {
    let s = expect_string(value, field, line_no)?;
    if s.trim().is_empty() {
        return Err(ManifestError::parse(
            line_no,
            format!("'{field}' cannot be empty"),
        ));
    }
    Ok(s)
}

fn expect_bool(value: TomlValue, field: &str, line_no: usize) -> Result<bool, ManifestError> {
    match value {
        TomlValue::Bool(b) => Ok(b),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected boolean for '{field}'"),
        )),
    }
}

fn expect_u64(value: TomlValue, field: &str, line_no: usize) -> Result<u64, ManifestError> {
    match value {
        TomlValue::Int(n) => Ok(n),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected unsigned integer for '{field}'"),
        )),
    }
}

fn expect_u32(value: TomlValue, field: &str, line_no: usize) -> Result<u32, ManifestError> {
    let n = expect_u64(value, field, line_no)?;
    u32::try_from(n).map_err(|_| {
        ManifestError::parse(line_no, format!("integer value {n} out of u32 range for '{field}'"))
    })
}

fn expect_u8(value: TomlValue, field: &str, line_no: usize) -> Result<u8, ManifestError> {
    let n = expect_u64(value, field, line_no)?;
    u8::try_from(n).map_err(|_| {
        ManifestError::parse(line_no, format!("integer value {n} out of u8 range for '{field}'"))
    })
}

fn expect_usize(value: TomlValue, field: &str, line_no: usize) -> Result<usize, ManifestError> {
    let n = expect_u64(value, field, line_no)?;
    usize::try_from(n).map_err(|_| {
        ManifestError::parse(
            line_no,
            format!("integer value {n} out of usize range for '{field}'"),
        )
    })
}

fn expect_unique_non_empty_array(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<Vec<String>, ManifestError> {
    match value {
        TomlValue::Array(items) => {
            let mut seen = BTreeSet::new();
            for item in &items {
                if item.trim().is_empty() {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("'{field}' cannot contain empty entries"),
                    ));
                }
                if !seen.insert(item.clone()) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate entry '{item}' in '{field}'"),
                    ));
                }
            }
            Ok(items)
        }
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected string array for '{field}'"),
        )),
    }
}

/// Multi-package workspace dependency DAG with deterministic Kahn topological sorting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceGraph {
    packages: BTreeMap<String, GiftManifest>,
    workspace_members: BTreeSet<String>,
}

impl WorkspaceGraph {
    /// Creates an empty workspace dependency graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a single package manifest into the graph.
    pub fn add_package(&mut self, manifest: GiftManifest) -> Result<(), ManifestError> {
        let pkg_name = manifest
            .package
            .as_ref()
            .map(|p| p.name.clone())
            .ok_or_else(|| {
                ManifestError::parse_global(
                    "cannot add virtual manifest without [package] to WorkspaceGraph",
                )
            })?;

        if self.packages.contains_key(&pkg_name) {
            return Err(ManifestError::parse_global(format!(
                "duplicate package '{pkg_name}' in workspace graph"
            )));
        }

        self.packages.insert(pkg_name, manifest);
        Ok(())
    }

    /// Builds a `WorkspaceGraph` from an optional root manifest and a map of
    /// `member_path -> GiftManifest`.
    ///
    /// Verifies that every active member listed in `[workspace].members` exists in
    /// `member_manifests`, returning `E-PKG-MISSING-MEMBER` if any member is absent.
    pub fn from_manifests(
        root: Option<&GiftManifest>,
        member_manifests: &BTreeMap<String, GiftManifest>,
    ) -> Result<Self, ManifestError> {
        let mut graph = Self::new();

        if let Some(root_manifest) = root {
            if let Some(ws) = &root_manifest.workspace {
                let excluded: BTreeSet<&str> = ws.exclude.iter().map(String::as_str).collect();
                for member_path in &ws.members {
                    if excluded.contains(member_path.as_str()) {
                        continue;
                    }
                    let member_manifest = member_manifests.get(member_path).ok_or_else(|| {
                        ManifestError::missing_member(
                            member_path,
                            "declared in [workspace].members but manifest was not provided",
                        )
                    })?;
                    graph.workspace_members.insert(member_path.clone());
                    graph.add_package(member_manifest.clone())?;
                }
            }
            if root_manifest.package.is_some() {
                graph.add_package(root_manifest.clone())?;
            }
        } else {
            for (member_path, manifest) in member_manifests {
                graph.workspace_members.insert(member_path.clone());
                graph.add_package(manifest.clone())?;
            }
        }

        graph.validate_local_dependencies()?;
        Ok(graph)
    }

    /// Convenience loader that parses raw TOML strings for the optional root manifest
    /// and member manifests, then constructs the `WorkspaceGraph`.
    pub fn from_toml_sources(
        root_toml: Option<&str>,
        member_tomls: &BTreeMap<String, String>,
    ) -> Result<Self, ManifestError> {
        let root_manifest = match root_toml {
            Some(src) => Some(parse_gift_toml(src)?),
            None => None,
        };

        let mut parsed_members = BTreeMap::new();
        for (member_path, src) in member_tomls {
            let manifest = parse_gift_toml(src)?;
            parsed_members.insert(member_path.clone(), manifest);
        }

        Self::from_manifests(root_manifest.as_ref(), &parsed_members)
    }

    /// Returns the registered package manifests in deterministic lexicographical order.
    pub fn packages(&self) -> &BTreeMap<String, GiftManifest> {
        &self.packages
    }

    /// Returns the active workspace member paths loaded into the graph.
    pub fn workspace_members(&self) -> &BTreeSet<String> {
        &self.workspace_members
    }

    /// Ensures every local `path` dependency resolves to a package present in the graph.
    pub fn validate_local_dependencies(&self) -> Result<(), ManifestError> {
        for (pkg_name, manifest) in &self.packages {
            for (dep_name, spec) in &manifest.dependencies {
                if spec.path.is_some() && !self.packages.contains_key(dep_name) {
                    return Err(ManifestError::missing_member(
                        dep_name,
                        format!(
                            "referenced as path dependency by package '{pkg_name}' (path = '{}')",
                            spec.path.as_deref().unwrap_or("")
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Runs Kahn's topological sort over workspace packages with deterministic
    /// lexicographical tie-breaking.
    ///
    /// Dependencies appear before their dependents in the returned build order.
    /// Returns `E-PKG-MISSING-MEMBER` if a local path dependency is unresolved, or
    /// `E-PKG-CYCLE` if any cycle exists in the dependency DAG.
    pub fn resolve_build_order(&self) -> Result<Vec<String>, ManifestError> {
        self.validate_local_dependencies()?;

        // `in_degree[pkg]` = number of workspace packages that `pkg` depends on.
        // `dependents[dep]` = workspace packages that depend on `dep`.
        let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut workspace_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for pkg_name in self.packages.keys() {
            in_degree.insert(pkg_name.clone(), 0);
            dependents.insert(pkg_name.clone(), BTreeSet::new());
            workspace_deps.insert(pkg_name.clone(), BTreeSet::new());
        }

        for (pkg_name, manifest) in &self.packages {
            for dep_name in manifest.dependencies.keys() {
                if self.packages.contains_key(dep_name)
                    && let Some(deps) = workspace_deps.get_mut(pkg_name)
                    && deps.insert(dep_name.clone())
                {
                    if let Some(deg) = in_degree.get_mut(pkg_name) {
                        *deg += 1;
                    }
                    if let Some(rev) = dependents.get_mut(dep_name) {
                        rev.insert(pkg_name.clone());
                    }
                }
            }
        }

        let mut ready: BTreeSet<String> = BTreeSet::new();
        for (pkg_name, &deg) in &in_degree {
            if deg == 0 {
                ready.insert(pkg_name.clone());
            }
        }

        let mut build_order = Vec::with_capacity(self.packages.len());
        while let Some(current) = ready.pop_first() {
            build_order.push(current.clone());
            if let Some(rev_nodes) = dependents.get(&current) {
                for dependent in rev_nodes {
                    if let Some(deg) = in_degree.get_mut(dependent) {
                        *deg -= 1;
                        if *deg == 0 {
                            ready.insert(dependent.clone());
                        }
                    }
                }
            }
        }

        if build_order.len() != self.packages.len() {
            let remaining: BTreeSet<String> = in_degree
                .into_iter()
                .filter_map(|(name, deg)| if deg > 0 { Some(name) } else { None })
                .collect();
            let cycle = extract_deterministic_cycle(&remaining, &workspace_deps);
            return Err(ManifestError::cycle(&cycle));
        }

        Ok(build_order)
    }
}

fn extract_deterministic_cycle(
    remaining: &BTreeSet<String>,
    workspace_deps: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let Some(mut current) = remaining.iter().next().cloned() else {
        return Vec::new();
    };
    let mut visited_at: BTreeMap<String, usize> = BTreeMap::new();
    let mut path: Vec<String> = Vec::new();

    loop {
        if let Some(&start_idx) = visited_at.get(&current) {
            let mut cycle = path[start_idx..].to_vec();
            cycle.push(current);
            return cycle;
        }
        visited_at.insert(current.clone(), path.len());
        path.push(current.clone());

        if let Some(next) = workspace_deps
            .get(&current)
            .and_then(|deps| deps.iter().find(|d| remaining.contains(*d)))
        {
            current = next.clone();
        } else {
            return remaining.iter().cloned().collect();
        }
    }
}

/// Offline lockfile (`gift.lock`) pinning deterministic SHA-256 content digests
/// for every file in a Gift workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftLockfile {
    pub format_version: u32,
    pub entries: BTreeMap<String, String>,
    pub root_digest: String,
}

impl GiftLockfile {
    /// Generates a deterministic `GiftLockfile` for the given `path -> content` map.
    pub fn generate_lockfile(files: &BTreeMap<String, String>) -> Self {
        generate_lockfile(files)
    }

    /// Verifies that `files` matches this lockfile with zero drift.
    ///
    /// Returns `E-PKG-LOCK-DRIFT` on any missing file, extra file, content digest
    /// mismatch, or tampered `root_digest`.
    pub fn verify_lockfile(&self, files: &BTreeMap<String, String>) -> Result<(), ManifestError> {
        if self.format_version != 1 {
            return Err(ManifestError::lock_drift(format!(
                "unsupported gift.lock format version {}",
                self.format_version
            )));
        }

        for expected_path in self.entries.keys() {
            if !files.contains_key(expected_path) {
                return Err(ManifestError::lock_drift(format!(
                    "locked file '{expected_path}' is missing from workspace"
                )));
            }
        }

        for actual_path in files.keys() {
            if !self.entries.contains_key(actual_path) {
                return Err(ManifestError::lock_drift(format!(
                    "unexpected unlocked file '{actual_path}' found in workspace"
                )));
            }
        }

        for (path, content) in files {
            let expected_digest = self.entries.get(path).ok_or_else(|| {
                ManifestError::lock_drift(format!("missing lock entry for '{path}'"))
            })?;
            let actual_digest = compute_deterministic_digest(content.as_bytes());
            if &actual_digest != expected_digest {
                return Err(ManifestError::lock_drift(format!(
                    "content digest drift for '{path}': expected {expected_digest}, got {actual_digest}"
                )));
            }
        }

        let expected_root = compute_root_digest(&self.entries);
        if self.root_digest != expected_root {
            return Err(ManifestError::lock_drift(format!(
                "lockfile root digest drift: expected {expected_root}, got {}",
                self.root_digest
            )));
        }

        Ok(())
    }

    /// Serializes the lockfile into a deterministic canonical `gift.lock` text format.
    pub fn to_lock_string(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("version = {}\n", self.format_version));
        out.push_str(&format!("root_digest = \"{}\"\n", self.root_digest));
        for (path, digest) in &self.entries {
            out.push_str(&format!("file \"{path}\" = \"{digest}\"\n"));
        }
        out
    }

    /// Parses a canonical `gift.lock` text representation back into a `GiftLockfile`.
    pub fn parse_lock_string(input: &str) -> Result<Self, ManifestError> {
        let mut format_version: Option<u32> = None;
        let mut root_digest: Option<String> = None;
        let mut entries: BTreeMap<String, String> = BTreeMap::new();

        for (idx, raw_line) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("version") {
                let tmp_ver = format!("version{rest}");
                let (_, val) = split_key_value(&tmp_ver, line_no)?;
                let parsed = val.parse::<u32>().map_err(|_| {
                    ManifestError::parse(line_no, format!("invalid lockfile version '{val}'"))
                })?;
                format_version = Some(parsed);
            } else if let Some(rest) = line.strip_prefix("root_digest") {
                let tmp_dig = format!("root_digest{rest}");
                let (_, val) = split_key_value(&tmp_dig, line_no)?;
                root_digest = Some(parse_string_literal(val, line_no)?);
            } else if let Some(rest) = line.strip_prefix("file ") {
                let (path_raw, digest_raw) = split_key_value(rest.trim(), line_no)?;
                let path = parse_string_literal(path_raw, line_no)?;
                let digest = parse_string_literal(digest_raw, line_no)?;
                if entries.insert(path.clone(), digest).is_some() {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate lockfile entry for '{path}'"),
                    ));
                }
            } else {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unexpected gift.lock directive '{line}'"),
                ));
            }
        }

        Ok(Self {
            format_version: format_version.ok_or_else(|| {
                ManifestError::parse_global("gift.lock missing required 'version' field")
            })?,
            entries,
            root_digest: root_digest.ok_or_else(|| {
                ManifestError::parse_global("gift.lock missing required 'root_digest' field")
            })?,
        })
    }
}

/// Generates a deterministic `GiftLockfile` over a sorted `BTreeMap<path, content>`.
pub fn generate_lockfile(files: &BTreeMap<String, String>) -> GiftLockfile {
    let mut entries = BTreeMap::new();
    for (path, content) in files {
        let digest = compute_deterministic_digest(content.as_bytes());
        entries.insert(path.clone(), digest);
    }
    let root_digest = compute_root_digest(&entries);
    GiftLockfile {
        format_version: 1,
        entries,
        root_digest,
    }
}

fn compute_root_digest(entries: &BTreeMap<String, String>) -> String {
    let mut canonical = Vec::new();
    for (path, digest) in entries {
        canonical.extend_from_slice(path.as_bytes());
        canonical.push(0x00);
        canonical.extend_from_slice(digest.as_bytes());
        canonical.push(b'\n');
    }
    compute_deterministic_digest(&canonical)
}

/// Computes a deterministic 256-bit SHA-256 content digest via `sha2` formatted as `sha256:<64 hex chars>`.
pub fn compute_deterministic_digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(bytes);
    format!(
        "sha256:{}",
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_gift_toml_manifest() {
        let toml = r#"
# Root workspace + package manifest
[package]
name = "vault-app"
version = "1.0.0"
edition = "1.0"
entry = "src/main.gift"
description = "Flagship Gift v1.0 vault"

[workspace]
members = [
    "crates/ledger",
    "crates/crypto",
]
exclude = ["crates/scratch"]
resolver = "v1"

[dependencies]
ledger = { path = "crates/ledger", version = "1.0.0", features = ["strict", "audit"] }
std-math = "1.0.0"

[dependencies.crypto]
path = "crates/crypto"
optional = true
"#;

        let manifest = parse_gift_toml(toml).expect("valid gift.toml should parse");
        let pkg = manifest.package.expect("package section should exist");
        assert_eq!(pkg.name, "vault-app");
        assert_eq!(pkg.version, "1.0.0");
        assert_eq!(pkg.edition, "1.0");
        assert_eq!(pkg.entry.as_deref(), Some("src/main.gift"));
        assert_eq!(pkg.description.as_deref(), Some("Flagship Gift v1.0 vault"));

        let ws = manifest.workspace.expect("workspace section should exist");
        assert_eq!(ws.members, vec!["crates/ledger", "crates/crypto"]);
        assert_eq!(ws.exclude, vec!["crates/scratch"]);
        assert_eq!(ws.resolver.as_deref(), Some("v1"));

        assert_eq!(manifest.dependencies.len(), 3);
        let ledger = &manifest.dependencies["ledger"];
        assert_eq!(ledger.path.as_deref(), Some("crates/ledger"));
        assert_eq!(ledger.version.as_deref(), Some("1.0.0"));
        assert_eq!(ledger.features, vec!["strict", "audit"]);
        assert!(!ledger.optional);

        let std_math = &manifest.dependencies["std-math"];
        assert_eq!(std_math.version.as_deref(), Some("1.0.0"));
        assert_eq!(std_math.path, None);

        let crypto = &manifest.dependencies["crypto"];
        assert_eq!(crypto.path.as_deref(), Some("crates/crypto"));
        assert!(crypto.optional);
    }

    #[test]
    fn rejects_malformed_gift_toml_with_parse_error() {
        let missing_version = r#"
[package]
name = "broken"
"#;
        let err = parse_gift_toml(missing_version).unwrap_err();
        assert_eq!(err.code, ERR_PKG_PARSE);

        let unknown_section = r#"
[unknown]
foo = "bar"
"#;
        let err = parse_gift_toml(unknown_section).unwrap_err();
        assert_eq!(err.code, ERR_PKG_PARSE);
        assert_eq!(err.line, Some(2));

        let empty_dep_table = r#"
[package]
name = "app"
version = "0.1.0"

[dependencies]
bad = { optional = true }
"#;
        let err = parse_gift_toml(empty_dep_table).unwrap_err();
        assert_eq!(err.code, ERR_PKG_PARSE);
    }

    #[test]
    fn resolves_topological_build_order_with_lexicographical_tie_breaking() {
        let root_toml = r#"
[workspace]
members = ["pkg/app", "pkg/zeta", "pkg/alpha", "pkg/base"]
"#;
        let mut members = BTreeMap::new();
        members.insert(
            "pkg/base".to_string(),
            r#"
[package]
name = "base"
version = "1.0.0"
"#
            .to_string(),
        );
        members.insert(
            "pkg/zeta".to_string(),
            r#"
[package]
name = "zeta"
version = "1.0.0"

[dependencies]
base = { path = "../base" }
"#
            .to_string(),
        );
        members.insert(
            "pkg/alpha".to_string(),
            r#"
[package]
name = "alpha"
version = "1.0.0"

[dependencies]
base = { path = "../base" }
"#
            .to_string(),
        );
        members.insert(
            "pkg/app".to_string(),
            r#"
[package]
name = "app"
version = "1.0.0"

[dependencies]
zeta = { path = "../zeta" }
alpha = { path = "../alpha" }
"#
            .to_string(),
        );

        let graph = WorkspaceGraph::from_toml_sources(Some(root_toml), &members)
            .expect("valid workspace DAG should load");
        let order = graph
            .resolve_build_order()
            .expect("acyclic DAG should resolve");

        // `base` first, then `alpha` before `zeta` (lexicographical tie-break), then `app`.
        assert_eq!(order, vec!["base", "alpha", "zeta", "app"]);
    }

    #[test]
    fn detects_missing_workspace_member_and_missing_path_dep() {
        let root_toml = r#"
[workspace]
members = ["pkg/present", "pkg/absent"]
"#;
        let mut members = BTreeMap::new();
        members.insert(
            "pkg/present".to_string(),
            "[package]\nname = \"present\"\nversion = \"1.0.0\"\n".to_string(),
        );

        let err = WorkspaceGraph::from_toml_sources(Some(root_toml), &members).unwrap_err();
        assert_eq!(err.code, ERR_PKG_MISSING_MEMBER);

        let mut graph = WorkspaceGraph::new();
        let dangling = parse_gift_toml(
            r#"
[package]
name = "consumer"
version = "1.0.0"

[dependencies]
ghost = { path = "../ghost" }
"#,
        )
        .unwrap();
        graph.add_package(dangling).unwrap();
        let err = graph.resolve_build_order().unwrap_err();
        assert_eq!(err.code, ERR_PKG_MISSING_MEMBER);
    }

    #[test]
    fn rejects_cyclic_dependencies_with_cycle_error() {
        let mut graph = WorkspaceGraph::new();
        let pkg_a = parse_gift_toml(
            r#"
[package]
name = "a"
version = "1.0.0"

[dependencies]
b = { path = "../b" }
"#,
        )
        .unwrap();
        let pkg_b = parse_gift_toml(
            r#"
[package]
name = "b"
version = "1.0.0"

[dependencies]
c = { path = "../c" }
"#,
        )
        .unwrap();
        let pkg_c = parse_gift_toml(
            r#"
[package]
name = "c"
version = "1.0.0"

[dependencies]
a = { path = "../a" }
"#,
        )
        .unwrap();

        graph.add_package(pkg_a).unwrap();
        graph.add_package(pkg_b).unwrap();
        graph.add_package(pkg_c).unwrap();

        let err = graph.resolve_build_order().unwrap_err();
        assert_eq!(err.code, ERR_PKG_CYCLE);
        assert!(err.message.contains("a -> b -> c -> a"));
    }

    #[test]
    fn computes_standard_sha256_digests_and_detects_lockfile_drift() {
        // FIPS 180-4 SHA-256 test vectors.
        assert_eq!(
            compute_deterministic_digest(b""),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            compute_deterministic_digest(b"abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut files = BTreeMap::new();
        files.insert(
            "gift.toml".to_string(),
            "[package]\nname = \"vault\"\nversion = \"1.0.0\"\n".to_string(),
        );
        files.insert(
            "src/main.gift".to_string(),
            "module main\nfn main() -> Int { 42 }\n".to_string(),
        );

        let lock = generate_lockfile(&files);
        assert!(lock.verify_lockfile(&files).is_ok());

        // Round-trip lockfile text serialization.
        let serialized = lock.to_lock_string();
        let parsed_lock = GiftLockfile::parse_lock_string(&serialized).unwrap();
        assert_eq!(parsed_lock, lock);
        assert!(parsed_lock.verify_lockfile(&files).is_ok());

        // Content mutation triggers E-PKG-LOCK-DRIFT.
        let mut modified = files.clone();
        modified.insert(
            "src/main.gift".to_string(),
            "module main\nfn main() -> Int { 99 }\n".to_string(),
        );
        let err = lock.verify_lockfile(&modified).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);

        // Missing file triggers E-PKG-LOCK-DRIFT.
        let mut missing = files.clone();
        missing.remove("src/main.gift");
        let err = lock.verify_lockfile(&missing).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);

        // Extra unlocked file triggers E-PKG-LOCK-DRIFT.
        let mut extra = files.clone();
        extra.insert(
            "src/untracked.gift".to_string(),
            "module rogue\n".to_string(),
        );
        let err = lock.verify_lockfile(&extra).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);

        // Tampered root digest triggers E-PKG-LOCK-DRIFT.
        let mut tampered = lock.clone();
        tampered.root_digest =
            "sha256:0000000000000000000000000000000000000000000000000000000000000000".to_string();
        let err = tampered.verify_lockfile(&files).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);
    }

    #[test]
    fn default_limits_config_has_all_four_targets_and_satisfies_class1_laws() {
        let limits = LimitsConfig::default();
        assert!(limits.validate_class1_laws().is_ok());
        assert_eq!(limits.effective_step_stack_bytes("server").unwrap(), 524_288);
        assert_eq!(limits.effective_step_stack_bytes("musl").unwrap(), 32_768);
        assert_eq!(
            limits.effective_step_stack_bytes("wasm_client").unwrap(),
            262_144
        );
        assert_eq!(
            limits.effective_step_stack_bytes("embedded_ptr4").unwrap(),
            16_384
        );
        let unknown = limits
            .effective_step_stack_bytes("nonexistent_target")
            .unwrap_err();
        assert!(unknown.contains(ERR_LIMIT_STACK_LAW));
    }

    #[test]
    fn parses_all_twelve_limits_tables_with_underscore_integers() {
        let toml = r#"
[package]
name = "limits-demo"
version = "1.0.0"

[limits.core_m0]
max_step_stack_bytes = 16_384
max_step_fuel = 2_000_000
max_scratch_bytes = 131_072
max_call_depth = 48

[limits.targets.server]
ptr_bytes = 8
thread_stack_bytes = 4_194_304
max_step_stack_bytes = 524_288

[limits.targets.cortex_m4]
ptr_bytes = 4
thread_stack_bytes = 65_536
max_heap_bytes = 0

[limits.codec]
zone_a_max_depth = 32
zone_c_max_depth = 300
max_payload_bytes = 8_388_608
max_collection_len = 32_768

[limits.wire]
max_frame_bytes = 4_194_304
max_gfc1_steps = 524_288
max_gfi1_symbols = 32_768
max_header_bytes = 32_768

[limits.smt]
timeout_ms = 10_000
rlimit = 20_000_000
max_vc_obligations = 20_000
max_parallel_workers = 4

[limits.compiler]
max_diagnostics = 200
max_type_unify_depth = 512
max_mono_instantiations = 131_072
max_inline_cost = 512

[limits.lsp]
debounce_ms = 25
max_completion_items = 150
max_hover_bytes = 32_768
max_open_documents = 2_048

[limits.vm]
max_instructions = 5_000_000
max_call_frames = 512
max_heap_objects = 524_288
max_bytecode_bytes = 8_388_608

[limits.runtime]
max_cps_recursion_depth = 64
inbox_retention_secs = 864_000
broker_topic_retention_secs = 259_200
max_inflight_effects = 2_048

[limits.ops]
k8s_termination_grace_secs = 90
k8s_pre_stop_secs = 10
shutdown_grace_ms = 45_500
k8s_safety_buffer_secs = 20

[limits.resilience]
cb_failure_threshold_bps = 2_500
retry_backoff_base_ms = 50
retry_backoff_max_ms = 10_000
cb_half_open_max_probes = 5
cb_half_open_success_threshold = 3
codel_target_sojourn_ms = 5
codel_interval_ms = 100

[limits.observe]
ring_cap = 8_192
default_series_per_metric = 500
max_series_per_metric = 5_000
max_span_attributes = 32
"#;

        let manifest = parse_gift_toml(toml).expect("valid 12-table limits manifest should parse");
        assert!(manifest.limits.validate_class1_laws().is_ok());

        assert_eq!(manifest.limits.core_m0.max_step_stack_bytes, Some(16_384));
        assert_eq!(manifest.limits.core_m0.max_step_fuel, 2_000_000);
        assert_eq!(
            manifest.limits.effective_step_stack_bytes("server").unwrap(),
            524_288
        );
        assert_eq!(
            manifest
                .limits
                .effective_step_stack_bytes("cortex_m4")
                .unwrap(),
            16_384
        );
        assert_eq!(manifest.limits.codec.zone_c_max_depth, 300);
        assert_eq!(manifest.limits.wire.max_frame_bytes, 4_194_304);
        assert_eq!(manifest.limits.smt.rlimit, 20_000_000);
        assert_eq!(manifest.limits.compiler.max_diagnostics, 200);
        assert_eq!(manifest.limits.lsp.debounce_ms, 25);
        assert_eq!(manifest.limits.vm.max_instructions, 5_000_000);
        assert_eq!(manifest.limits.runtime.inbox_retention_secs, 864_000);
        assert_eq!(manifest.limits.ops.shutdown_grace_ms, 45_500);
        assert_eq!(manifest.limits.resilience.cb_failure_threshold_bps, 2_500);
        assert_eq!(manifest.limits.observe.ring_cap, 8_192);
    }

    #[test]
    fn rejects_invalid_underscore_integer_literals() {
        for bad in ["16__384", "16_384_", "123abc"] {
            let toml = format!(
                r#"[package]
name = "bad"
version = "1.0.0"
[limits.observe]
ring_cap = {bad}
"#
            );
            let err = parse_gift_toml(&toml).unwrap_err();
            assert_eq!(err.code, ERR_PKG_PARSE);
        }
    }

    #[test]
    fn validates_all_seven_class1_law_violations() {
        // Law 1: invalid ptr_bytes, zero thread_stack_bytes, and step stack > thread_stack / 4
        let mut l1 = LimitsConfig::default();
        l1.targets.get_mut("server").unwrap().ptr_bytes = 16;
        l1.targets.get_mut("musl").unwrap().thread_stack_bytes = 0;
        l1.targets
            .get_mut("embedded_ptr4")
            .unwrap()
            .max_step_stack_bytes = Some(16_385);
        let errs = l1.validate_class1_laws().unwrap_err();
        assert_eq!(errs.len(), 3);
        assert!(errs.iter().all(|e| e.contains(ERR_LIMIT_STACK_LAW)));

        // Law 2: codec depth vs CPS recursion depth and zone_a <= zone_c
        let mut l2 = LimitsConfig::default();
        l2.runtime.max_cps_recursion_depth = 100;
        l2.codec.zone_c_max_depth = 300; // must be strictly > 300
        l2.codec.zone_a_max_depth = 301;
        let errs = l2.validate_class1_laws().unwrap_err();
        assert_eq!(errs.len(), 2);
        assert!(errs.iter().all(|e| e.contains(ERR_LIMIT_CLASS1_VIOLATION)));

        // Law 3: observe ring_cap power-of-two >= 64 and default <= max series
        let mut l3 = LimitsConfig::default();
        l3.observe.ring_cap = 32;
        l3.observe.default_series_per_metric = 20_000;
        l3.observe.max_series_per_metric = 10_000;
        let errs = l3.validate_class1_laws().unwrap_err();
        assert_eq!(errs.len(), 2);

        let mut l3_non_pow2 = LimitsConfig::default();
        l3_non_pow2.observe.ring_cap = 100;
        assert!(l3_non_pow2.validate_class1_laws().is_err());

        // Law 4: ops k8s termination grace (ceil(30_001 / 1000) == 31; 5 + 31 + 15 = 51)
        let mut l4 = LimitsConfig::default();
        l4.ops.k8s_pre_stop_secs = 5;
        l4.ops.shutdown_grace_ms = 30_001;
        l4.ops.k8s_safety_buffer_secs = 15;
        l4.ops.k8s_termination_grace_secs = 50;
        let errs = l4.validate_class1_laws().unwrap_err();
        assert_eq!(errs.len(), 1);
        assert!(errs[0].contains(ERR_LIMIT_CLASS1_VIOLATION));
        l4.ops.k8s_termination_grace_secs = 51;
        assert!(l4.validate_class1_laws().is_ok());

        // Law 5: inbox_retention_secs >= 2 * broker_topic_retention_secs
        let mut l5 = LimitsConfig::default();
        l5.runtime.broker_topic_retention_secs = 100_000;
        l5.runtime.inbox_retention_secs = 199_999;
        let errs = l5.validate_class1_laws().unwrap_err();
        assert_eq!(errs.len(), 1);
        l5.runtime.inbox_retention_secs = 200_000;
        assert!(l5.validate_class1_laws().is_ok());

        // Law 6: resilience bounds
        let mut l6 = LimitsConfig::default();
        l6.resilience.cb_failure_threshold_bps = 10_001;
        l6.resilience.retry_backoff_base_ms = 5_000;
        l6.resilience.retry_backoff_max_ms = 1_000;
        l6.resilience.cb_half_open_max_probes = 0;
        l6.resilience.cb_half_open_success_threshold = 0;
        l6.resilience.codel_target_sojourn_ms = 200;
        l6.resilience.codel_interval_ms = 100;
        let errs = l6.validate_class1_laws().unwrap_err();
        assert_eq!(errs.len(), 5);
        assert!(errs.iter().all(|e| e.contains(ERR_LIMIT_CLASS1_VIOLATION)));

        // Law 6 edge: cb_failure_threshold_bps == 0 must also fail
        let mut l6_zero = LimitsConfig::default();
        l6_zero.resilience.cb_failure_threshold_bps = 0;
        assert!(l6_zero.validate_class1_laws().is_err());
    }
}
