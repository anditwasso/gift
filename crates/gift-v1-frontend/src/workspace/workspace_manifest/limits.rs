//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const BUF_CAP_16K: usize = 16_384;
const BUF_CAP_4K: usize = 4_096;
const BUF_CAP_64K: usize = 65_536;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::{ERR_LIMIT_CLASS1_VIOLATION, ERR_LIMIT_STACK_LAW};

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
            max_scratch_bytes: BUF_CAP_64K,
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
            max_collection_len: BUF_CAP_64K,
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
            max_gfi1_symbols: BUF_CAP_64K,
            max_header_bytes: BUF_CAP_64K,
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
            max_mono_instantiations: BUF_CAP_64K,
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
            max_hover_bytes: BUF_CAP_16K,
            max_open_documents: BUF_CAP_4K,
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
            max_inflight_effects: BUF_CAP_4K,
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
            ring_cap: BUF_CAP_4K,
            default_series_per_metric: 1_000,
            max_series_per_metric: 10_000,
            max_span_attributes: 64,
        }
    }
}

/// `[limits.rust0_mechanization]` Class 2 thresholds and hard guardrails for
/// Stage 6A Rust-0 mechanization and polishing passes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rust0MechanizationLimits {
    /// Maximum inline byte footprint for enum-keyed array maps before falling back.
    pub enum_map_max_inline_bytes: usize,
    /// Maximum bit capacity for inline fixed-width bitset lowering.
    pub bitset_max_bits: usize,
    /// Maximum inline byte footprint for stack-backed inline vectors.
    pub inline_vec_max_bytes: usize,
    /// Minimum distinct read-only paths required before introducing `Cow` borrowing.
    pub cow_min_read_paths: usize,
    /// Permits automatic `const fn` promotion on private (`fn`) helpers only.
    pub allow_private_const_fn_auto: bool,
    /// Hard guardrail: forbids automatic `const fn` promotion on `pub fn` API items.
    pub forbid_pub_const_fn_auto: bool,
    /// Hard guardrail: requires explicit call-site `?` propagation (no silent try-rewrites).
    pub require_explicit_callsite_try: bool,
    /// Hard guardrail: forbids silent AoS-to-SoA layout rewrites without explicit opt-in.
    pub forbid_silent_aos_to_soa: bool,
    /// Hard guardrail: forbids blind cache-line (`#[repr(align(64/128))]`) padding insertion.
    pub forbid_blind_cacheline_align: bool,
    /// Hard guardrail: forbids silent SIMD chunking/vectorization rewrites.
    pub forbid_silent_simd_chunk_rewrite: bool,
}

impl Default for Rust0MechanizationLimits {
    fn default() -> Self {
        Self {
            enum_map_max_inline_bytes: 1_024,
            bitset_max_bits: 256,
            inline_vec_max_bytes: 512,
            cow_min_read_paths: 2,
            allow_private_const_fn_auto: true,
            forbid_pub_const_fn_auto: true,
            require_explicit_callsite_try: true,
            forbid_silent_aos_to_soa: true,
            forbid_blind_cacheline_align: true,
            forbid_silent_simd_chunk_rewrite: true,
        }
    }
}

/// `[limits.rust0_architecture]` Class 2 thresholds and guardrails for
/// generated Rust-0 architecture organization and workspace partitioning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rust0ArchitectureLimits {
    /// Maximum finite states permitted for typestate ZST lowering before falling back.
    pub typestate_max_states: usize,
    /// Maximum monomorphized port-trait combinations before boundary partitioning.
    pub monomorph_max_port_combos: usize,
    /// Maximum monomorphized generated code footprint in bytes before dispatch fallback.
    pub monomorph_max_code_bytes: usize,
    /// Automatically upgrades single-crate emission to a Cargo workspace when I/O ports exist.
    pub auto_upgrade_workspace_on_io_ports: bool,
    /// Automatically privatizes struct fields governed by formal invariants behind validated constructors.
    pub auto_privatize_invariant_fields: bool,
    /// Hard guardrail: forbids `Box<dyn ...>` dynamic dispatch inside Zone A pure core.
    pub forbid_box_dyn_in_core: bool,
    /// Hard guardrail: forbids silent macro-level architectural restructuring without explicit intent.
    pub forbid_silent_macro_architecture_guess: bool,
}

impl Default for Rust0ArchitectureLimits {
    fn default() -> Self {
        Self {
            typestate_max_states: 8,
            monomorph_max_port_combos: 16,
            monomorph_max_code_bytes: BUF_CAP_64K,
            auto_upgrade_workspace_on_io_ports: true,
            auto_privatize_invariant_fields: true,
            forbid_box_dyn_in_core: true,
            forbid_silent_macro_architecture_guess: true,
        }
    }
}

/// Unified container for all 14 `gift.toml [limits.*]` tables.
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
    pub rust0_mechanization: Rust0MechanizationLimits,
    pub rust0_architecture: Rust0ArchitectureLimits,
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
                thread_stack_bytes: BUF_CAP_64K,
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
            rust0_mechanization: Rust0MechanizationLimits::default(),
            rust0_architecture: Rust0ArchitectureLimits::default(),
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
            if target_structural_ok && let Err(err) = self.effective_step_stack_bytes(target_name) {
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
