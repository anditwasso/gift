// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(OPT-CROSS-CRATE-LTO)

//! Wave Apex Track 9: Cross-Crate `#[inline]` Boundary & Thin/Fat LTO Planner
//! (`@spec(OPT-CROSS-CRATE-LTO)`).
//!
//! Deterministic, integer-only, zero-unsafe optimization boundary planner for
//! Gift's 3-zone Rust workspace (`core_domain` -> `app_workflow` -> `host_runtime`).
//!
//! ## Rust Cross-Crate Inlining Invariants
//!
//!
//!   **Non-generic `pub fn` boundary barrier**: In Rust, non-generic `pub fn`
//!    items compiled into one crate (`core_domain`) cannot be inlined into a
//!    downstream crate (`app_workflow`) unless either `#[inline]` is attached
//!    (causing `rustc` to serialize MIR into `.rlib` metadata) or cross-crate
//!    LTO (`thin` or `fat`) is enabled.
//!
//!   **Zero-cost `core_domain` hot leaves**: Public non-generic `core_domain`
//!    leaf functions with `ir_ops <= 24` automatically receive `#[inline]` so
//!    `app_workflow` achieves zero-cost inlining even in `DevFast` and
//!    `ReleaseThinLto` builds without bloating `.rlib` metadata.
//!
//!   **Incremental `<50ms` rebuild firewall**: Cold IO adapters in
//!    `host_runtime` are explicitly pinned out-of-line with `#[inline(never)]`
//!    so host-side I/O glue never pollutes hot callers or triggers cascading
//!    incremental dev rebuilds.
//!
//!   **Exact Cargo `[profile.*]` synthesis**: Emits exact Cargo profile
//!    parameters (`opt-level`, `lto`, `codegen-units`, `panic`, `strip`,
//!    `incremental`) for `DevFast`, `ReleaseThinLto`, and `ReleaseFatLto`.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Canonical crate name for Zone 1 (pure deterministic domain core).
pub const CORE_DOMAIN_CRATE: &str = "core_domain";

/// Canonical crate name for Zone 2 (effectful application workflow orchestration).
pub const APP_WORKFLOW_CRATE: &str = "app_workflow";

/// Canonical crate name for Zone 3 (cold I/O adapters and host runtime bindings).
pub const HOST_RUNTIME_CRATE: &str = "host_runtime";

/// Maximum IR operation count eligible for automatic cross-crate `#[inline]`
/// emission on hot public `core_domain` leaf functions.
pub const HOT_LEAF_MAX_IR_OPS: u32 = 24;

/// Target incremental dev rebuild latency ceiling in milliseconds (`<50ms`).
pub const DEV_INCREMENTAL_REBUILD_BUDGET_MS: u32 = 50;

/// Baseline warm incremental dev rebuild cost in milliseconds when `host_runtime`
/// cold adapters remain strictly out-of-line.
pub const DEV_INCREMENTAL_BASE_MS: u32 = 18;

/// Domain-separation tag for canonical SHA-256 digests of `CrossCrateLtoPlan`.
pub const CROSS_CRATE_LTO_PLAN_DOMAIN: &[u8] = b"gift.opt.cross_crate_lto_plan.v1\0";

/// Cargo build optimization profile mode for the 3-zone workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BuildMode {
    /// Sub-50ms incremental developer loop (`opt-level = 0`, `lto = "off"`).
    DevFast,
    /// Parallel cross-crate ThinLTO release build (`opt-level = 3`, `lto = "thin"`).
    ReleaseThinLto,
    /// Maximum whole-program FatLTO release build (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`).
    ReleaseFatLto,
}

impl BuildMode {
    /// Returns the canonical Cargo profile table name (`"dev"` or `"release"`).
    #[must_use]
    pub const fn cargo_profile_name(self) -> &'static str {
        match self {
            Self::DevFast => "dev",
            Self::ReleaseThinLto | Self::ReleaseFatLto => "release",
        }
    }

    /// Returns `true` when cross-crate LTO is active in this build mode.
    #[must_use]
    pub const fn has_cross_crate_lto(self) -> bool {
        match self {
            Self::DevFast => false,
            Self::ReleaseThinLto | Self::ReleaseFatLto => true,
        }
    }
}

/// Architectural zone within the 3-zone Rust workspace (`core_domain` -> `app_workflow` -> `host_runtime`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WorkspaceZone {
    /// Pure, allocation-disciplined domain logic (`core_domain`).
    CoreDomain,
    /// Workflow and effect orchestration layer (`app_workflow`).
    AppWorkflow,
    /// Cold host I/O adapters and OS/network runtime edge (`host_runtime`).
    HostRuntime,
    /// Any crate outside the canonical 3-zone naming convention.
    ExternalOrUnknown,
}

impl WorkspaceZone {
    /// Returns the canonical zone label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CoreDomain => CORE_DOMAIN_CRATE,
            Self::AppWorkflow => APP_WORKFLOW_CRATE,
            Self::HostRuntime => HOST_RUNTIME_CRATE,
            Self::ExternalOrUnknown => "external",
        }
    }
}

impl fmt::Display for WorkspaceZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Input descriptor for a function evaluated by the cross-crate boundary planner.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CrossCrateFn {
    /// Owning crate name (e.g. `"core_domain"`, `"app_workflow"`, `"host_runtime"`).
    pub crate_name: String,
    /// Unqualified or module-qualified function symbol name within the crate.
    pub fn_name: String,
    /// `true` when the function is exported across crate boundaries (`pub fn`).
    pub is_pub: bool,
    /// `true` when the function has type/const generic parameters (monomorphized at call sites).
    pub is_generic: bool,
    /// `true` when static/profile analysis marks this function as a hot leaf.
    pub is_hot_leaf: bool,
    /// Exact integer IR operation count for the function body.
    pub ir_ops: u32,
    /// `true` when the function is a cold host/IO adapter boundary.
    pub is_cold_adapter: bool,
}

/// Rust inlining attribute emitted by the cross-crate boundary planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InlineAttribute {
    /// Emit no explicit `#[inline*]` attribute.
    None,
    /// Emit `#[inline]` to export MIR into `.rlib` metadata for cross-crate inlining.
    Inline,
    /// Emit `#[inline(never)]` to force an out-of-line call boundary.
    InlineNever,
}

impl InlineAttribute {
    /// Returns the exact Rust attribute syntax, or an empty string for `None`.
    #[must_use]
    pub const fn as_rust_attr(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Inline => "#[inline]",
            Self::InlineNever => "#[inline(never)]",
        }
    }
}

impl fmt::Display for InlineAttribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_rust_attr())
    }
}

/// Deterministic rationale explaining why a particular `InlineAttribute` was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InlineReason {
    /// `core_domain` non-generic `pub fn` hot leaf (`<= 24` ops) needs `#[inline]` for cross-crate inlining.
    CoreDomainHotPublicLeaf,
    /// `host_runtime` cold IO adapter is pinned out-of-line (`#[inline(never)]`) to protect `<50ms` dev rebuilds.
    HostRuntimeColdAdapterOutOfLine,
    /// Non-`host_runtime` cold adapter is pinned out-of-line (`#[inline(never)]`) to isolate cold paths.
    ColdAdapterOutOfLine,
    /// Generic function is already monomorphized across crate boundaries by `rustc`.
    GenericAlreadyCrossCrateMonomorphized,
    /// Hot leaf exceeds the 24-op metadata budget; deferred to Thin/Fat LTO in release builds.
    HotLeafExceedsOpBudgetDeferredToLto,
    /// `app_workflow` public function preserves the incremental firewall in dev and defers to LTO in release.
    AppWorkflowBoundaryDeferredToLto,
    /// Private (`!is_pub`) function is strictly crate-local.
    PrivateCrateLocal,
    /// Non-hot public function stays out of `.rlib` inline metadata; eligible only under LTO.
    NonHotPublicOutOfLine,
}

/// Planned cross-crate optimization decision for a single function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FnInlineDecision {
    /// Canonical symbol key `"<crate_name>::<fn_name>"`.
    pub symbol_key: String,
    /// Resolved workspace zone for the owning crate.
    pub zone: WorkspaceZone,
    /// Owning crate name.
    pub crate_name: String,
    /// Function name within the owning crate.
    pub fn_name: String,
    /// Original IR operation count.
    pub ir_ops: u32,
    /// Selected Rust inlining attribute.
    pub attribute: InlineAttribute,
    /// Structured rationale for the selected attribute.
    pub reason: InlineReason,
    /// `true` when downstream crates can inline this function under the chosen `BuildMode`.
    pub cross_crate_inlinable: bool,
    /// `true` when cross-crate inlining specifically relied on `#[inline]` rather than generics or LTO.
    pub relies_on_inline_attr: bool,
    /// `true` when this decision protects incremental dev rebuild latency.
    pub protects_dev_incremental: bool,
}

/// Cargo `[profile.*]` LTO setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LtoMode {
    /// `lto = "off"`
    Off,
    /// `lto = "thin"`
    Thin,
    /// `lto = "fat"`
    Fat,
}

impl LtoMode {
    /// Returns the exact Cargo TOML string literal value.
    #[must_use]
    pub const fn as_cargo_value(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Thin => "thin",
            Self::Fat => "fat",
        }
    }
}

/// Cargo `[profile.*]` panic strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PanicStrategy {
    /// `panic = "unwind"`
    Unwind,
    /// `panic = "abort"`
    Abort,
}

impl PanicStrategy {
    /// Returns the exact Cargo TOML string literal value.
    #[must_use]
    pub const fn as_cargo_value(self) -> &'static str {
        match self {
            Self::Unwind => "unwind",
            Self::Abort => "abort",
        }
    }
}

/// Cargo `[profile.*]` symbol-stripping mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StripMode {
    /// `strip = "none"`
    None,
    /// `strip = "debuginfo"`
    Debuginfo,
    /// `strip = "symbols"`
    Symbols,
}

impl StripMode {
    /// Returns the exact Cargo TOML string literal value.
    #[must_use]
    pub const fn as_cargo_value(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Debuginfo => "debuginfo",
            Self::Symbols => "symbols",
        }
    }
}

/// Exact Cargo `[profile.*]` configuration emitted for a `BuildMode`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CargoProfileSettings {
    /// Cargo profile section name (`"dev"` or `"release"`).
    pub profile_name: String,
    /// `opt-level` integer (`0` for dev, `3` for release).
    pub opt_level: u8,
    /// `lto` mode (`off`, `thin`, or `fat`).
    pub lto: LtoMode,
    /// `codegen-units` count (`256` dev, `16` ThinLTO, `1` FatLTO).
    pub codegen_units: u16,
    /// `panic` strategy (`unwind` dev, `abort` release).
    pub panic: PanicStrategy,
    /// `strip` mode (`none` dev, `symbols` release).
    pub strip: StripMode,
    /// `incremental` flag (`true` dev, `false` release).
    pub incremental: bool,
}

impl CargoProfileSettings {
    /// Renders the exact Cargo `[profile.*]` TOML block.
    #[must_use]
    pub fn render_toml(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "[profile.{}]", self.profile_name);
        let _ = writeln!(out, "opt-level = {}", self.opt_level);
        let _ = writeln!(out, "lto = \"{}\"", self.lto.as_cargo_value());
        let _ = writeln!(out, "codegen-units = {}", self.codegen_units);
        let _ = writeln!(out, "panic = \"{}\"", self.panic.as_cargo_value());
        let _ = writeln!(out, "strip = \"{}\"", self.strip.as_cargo_value());
        let _ = writeln!(out, "incremental = {}", self.incremental);
        out
    }
}

/// Aggregated boundary metrics for a single workspace zone.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ZoneBoundarySummary {
    /// Total functions inspected in this zone.
    pub total_fns: usize,
    /// Functions marked with `#[inline]`.
    pub inline_marked_count: usize,
    /// Functions marked with `#[inline(never)]`.
    pub inline_never_count: usize,
    /// Functions left with no explicit inline attribute.
    pub unannotated_count: usize,
    /// Functions inlinable across crate boundaries under the active `BuildMode`.
    pub cross_crate_inlinable_count: usize,
}

/// Deterministic incremental-rebuild latency guard for the `<50ms` dev budget.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct IncrementalRebuildGuard {
    /// Configured warm incremental dev rebuild ceiling in milliseconds (`50`).
    pub dev_rebuild_budget_ms: u32,
    /// Number of `core_domain` hot public leaves exported with `#[inline]`.
    pub core_domain_inline_exports: usize,
    /// Number of `host_runtime` cold IO adapters pinned with `#[inline(never)]`.
    pub host_runtime_outlined_adapters: usize,
    /// Conservative integer estimate of warm incremental dev rebuild time in milliseconds.
    pub estimated_dev_rebuild_ms: u32,
    /// `true` when `estimated_dev_rebuild_ms <= dev_rebuild_budget_ms` and all `host_runtime` cold adapters are outlined.
    pub dev_budget_protected: bool,
}

/// Complete cross-crate `#[inline]` boundary and LTO plan for the 3-zone workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossCrateLtoPlan {
    /// Active build mode for which the plan was generated.
    pub mode: BuildMode,
    /// Exact Cargo `[profile.*]` settings for `mode`.
    pub cargo_profile: CargoProfileSettings,
    /// Rendered Cargo `[profile.*]` TOML block.
    pub cargo_profile_toml: String,
    /// Canonically sorted per-function decisions (ordered by `(zone, crate_name, fn_name)`).
    pub decisions: Vec<FnInlineDecision>,
    /// Deterministic O(log N) symbol index keyed by `"<crate_name>::<fn_name>"`.
    pub decisions_by_symbol: BTreeMap<String, FnInlineDecision>,
    /// Per-zone summary counts in deterministic `WorkspaceZone` order.
    pub zone_summaries: BTreeMap<WorkspaceZone, ZoneBoundarySummary>,
    /// Distinct crate names observed in the input, sorted lexicographically.
    pub crates_observed: BTreeSet<String>,
    /// Incremental dev rebuild protection summary.
    pub incremental_guard: IncrementalRebuildGuard,
    /// Canonical SHA-256 hex digest over the plan (invariant to input slice permutation).
    pub plan_digest_hex: String,
}

impl CrossCrateLtoPlan {
    /// Looks up a planned decision by `"<crate_name>::<fn_name>"` key.
    #[must_use]
    pub fn decision_for(&self, crate_name: &str, fn_name: &str) -> Option<&FnInlineDecision> {
        let key = format!("{crate_name}::{fn_name}");
        self.decisions_by_symbol.get(&key)
    }

    /// Renders deterministic Rust attribute stubs grouped by crate for inspection or codegen.
    #[must_use]
    pub fn render_annotated_stubs(&self) -> String {
        let mut out = String::new();
        let mut current_crate: Option<&str> = None;
        for decision in &self.decisions {
            if current_crate != Some(decision.crate_name.as_str()) {
                if current_crate.is_some() {
                    out.push('\n');
                }
                let _ = writeln!(out, "// crate: {} ({})", decision.crate_name, decision.zone);
                current_crate = Some(decision.crate_name.as_str());
            }
            let attr = decision.attribute.as_rust_attr();
            if !attr.is_empty() {
                let _ = writeln!(out, "{attr}");
            }
            let _ = writeln!(
                out,
                "// {} (ir_ops={}, cross_crate_inlinable={})",
                decision.fn_name, decision.ir_ops, decision.cross_crate_inlinable
            );
        }
        out
    }
}

/// Classifies a crate name into its canonical 3-zone workspace layer.
#[must_use]
pub fn classify_workspace_zone(crate_name: &str) -> WorkspaceZone {
    let normalized = crate_name.trim();
    if normalized == CORE_DOMAIN_CRATE
        || normalized == "core-domain"
        || normalized.starts_with("core_domain_")
        || normalized.starts_with("core-domain-")
        || normalized == "core_m0"
    {
        WorkspaceZone::CoreDomain
    } else if normalized == APP_WORKFLOW_CRATE
        || normalized == "app-workflow"
        || normalized.starts_with("app_workflow_")
        || normalized.starts_with("app-workflow-")
    {
        WorkspaceZone::AppWorkflow
    } else if normalized == HOST_RUNTIME_CRATE
        || normalized == "host-runtime"
        || normalized.starts_with("host_runtime_")
        || normalized.starts_with("host-runtime-")
        || normalized == "app_host"
    {
        WorkspaceZone::HostRuntime
    } else {
        WorkspaceZone::ExternalOrUnknown
    }
}

/// Returns the canonical directed 3-zone dependency DAG edges
/// (`core_domain` -> `app_workflow` -> `host_runtime`, meaning downstream depends on upstream).
#[must_use]
pub const fn canonical_zone_dag() -> [(WorkspaceZone, WorkspaceZone); 2] {
    [
        (WorkspaceZone::CoreDomain, WorkspaceZone::AppWorkflow),
        (WorkspaceZone::AppWorkflow, WorkspaceZone::HostRuntime),
    ]
}

/// Validates whether `caller` is permitted to depend on `callee` in the 3-zone acyclic DAG.
///
/// Allowed directions:
///
///   Same zone (`caller == callee`)
///
///   `AppWorkflow` -> `CoreDomain`
///
///   `HostRuntime` -> `AppWorkflow` or `CoreDomain`
#[must_use]
pub const fn validate_zone_dependency(caller: WorkspaceZone, callee: WorkspaceZone) -> bool {
    matches!(
        (caller, callee),
        (WorkspaceZone::CoreDomain, WorkspaceZone::CoreDomain)
            | (
                WorkspaceZone::AppWorkflow,
                WorkspaceZone::CoreDomain | WorkspaceZone::AppWorkflow,
            )
            | (
                WorkspaceZone::HostRuntime,
                WorkspaceZone::CoreDomain | WorkspaceZone::AppWorkflow | WorkspaceZone::HostRuntime,
            )
    )
}

/// Builds the exact Cargo `[profile.*]` settings for a given `BuildMode`.
#[must_use]
pub fn cargo_profile_for_mode(mode: BuildMode) -> CargoProfileSettings {
    match mode {
        BuildMode::DevFast => CargoProfileSettings {
            profile_name: String::from(mode.cargo_profile_name()),
            opt_level: 0,
            lto: LtoMode::Off,
            codegen_units: 256,
            panic: PanicStrategy::Unwind,
            strip: StripMode::None,
            incremental: true,
        },
        BuildMode::ReleaseThinLto => CargoProfileSettings {
            profile_name: String::from(mode.cargo_profile_name()),
            opt_level: 3,
            lto: LtoMode::Thin,
            codegen_units: 16,
            panic: PanicStrategy::Abort,
            strip: StripMode::Symbols,
            incremental: false,
        },
        BuildMode::ReleaseFatLto => CargoProfileSettings {
            profile_name: String::from(mode.cargo_profile_name()),
            opt_level: 3,
            lto: LtoMode::Fat,
            codegen_units: 1,
            panic: PanicStrategy::Abort,
            strip: StripMode::Symbols,
            incremental: false,
        },
    }
}

/// Evaluates a single `CrossCrateFn` under `mode` and produces its deterministic `FnInlineDecision`.
fn evaluate_fn(mode: BuildMode, item: &CrossCrateFn) -> FnInlineDecision {
    let zone = classify_workspace_zone(&item.crate_name);
    let symbol_key = format!("{}::{}", item.crate_name, item.fn_name);
    let lto_active = mode.has_cross_crate_lto();

    let (attribute, reason, cross_crate_inlinable, relies_on_inline_attr, protects_dev_incremental) =
        if item.is_cold_adapter {
            let cold_reason = if zone == WorkspaceZone::HostRuntime {
                InlineReason::HostRuntimeColdAdapterOutOfLine
            } else {
                InlineReason::ColdAdapterOutOfLine
            };
            (
                InlineAttribute::InlineNever,
                cold_reason,
                false,
                false,
                zone == WorkspaceZone::HostRuntime,
            )
        } else if !item.is_pub {
            (
                InlineAttribute::None,
                InlineReason::PrivateCrateLocal,
                false,
                false,
                false,
            )
        } else if item.is_generic {
            (
                InlineAttribute::None,
                InlineReason::GenericAlreadyCrossCrateMonomorphized,
                true,
                false,
                false,
            )
        } else if zone == WorkspaceZone::CoreDomain
            && item.is_hot_leaf
            && item.ir_ops <= HOT_LEAF_MAX_IR_OPS
        {
            (
                InlineAttribute::Inline,
                InlineReason::CoreDomainHotPublicLeaf,
                true,
                true,
                false,
            )
        } else if zone == WorkspaceZone::CoreDomain && item.is_hot_leaf {
            (
                InlineAttribute::None,
                InlineReason::HotLeafExceedsOpBudgetDeferredToLto,
                lto_active,
                false,
                true,
            )
        } else if zone == WorkspaceZone::AppWorkflow {
            (
                InlineAttribute::None,
                InlineReason::AppWorkflowBoundaryDeferredToLto,
                lto_active,
                false,
                true,
            )
        } else {
            (
                InlineAttribute::None,
                InlineReason::NonHotPublicOutOfLine,
                lto_active,
                false,
                false,
            )
        };

    FnInlineDecision {
        symbol_key,
        zone,
        crate_name: item.crate_name.clone(),
        fn_name: item.fn_name.clone(),
        ir_ops: item.ir_ops,
        attribute,
        reason,
        cross_crate_inlinable,
        relies_on_inline_attr,
        protects_dev_incremental,
    }
}

/// Computes the canonical SHA-256 hex digest for a sorted decision list and Cargo profile.
fn compute_plan_digest(
    mode: BuildMode,
    profile_toml: &str,
    decisions: &[FnInlineDecision],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(CROSS_CRATE_LTO_PLAN_DOMAIN);
    hasher.update(mode.cargo_profile_name().as_bytes());
    hasher.update(b"\0");
    hasher.update(profile_toml.as_bytes());
    hasher.update(b"\0");
    for d in decisions {
        hasher.update(d.symbol_key.as_bytes());
        hasher.update(b"|");
        hasher.update(d.zone.as_str().as_bytes());
        hasher.update(b"|");
        hasher.update(d.ir_ops.to_le_bytes());
        hasher.update(b"|");
        hasher.update(d.attribute.as_rust_attr().as_bytes());
        hasher.update(b"|");
        hasher.update([
            u8::from(d.cross_crate_inlinable),
            u8::from(d.relies_on_inline_attr),
        ]);
        hasher.update(b"\n");
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Plans cross-crate `#[inline]` / `#[inline(never)]` boundaries and Cargo `[profile.*]`
/// LTO settings for the 3-zone Rust workspace (`core_domain` -> `app_workflow` -> `host_runtime`).
///
/// The returned `CrossCrateLtoPlan` is 100% deterministic and invariant to input slice
/// permutation: functions are canonically sorted by `(zone, crate_name, fn_name)` and
/// indexed in `BTreeMap` / `BTreeSet` structures.
#[must_use]
pub fn plan_cross_crate_inlining_and_lto(
    mode: BuildMode,
    fns: &[CrossCrateFn],
) -> CrossCrateLtoPlan {
    let cargo_profile = cargo_profile_for_mode(mode);
    let cargo_profile_toml = cargo_profile.render_toml();

    let mut decisions: Vec<FnInlineDecision> =
        fns.iter().map(|item| evaluate_fn(mode, item)).collect();
    decisions.sort_by(|a, b| {
        a.zone
            .cmp(&b.zone)
            .then_with(|| a.crate_name.cmp(&b.crate_name))
            .then_with(|| a.fn_name.cmp(&b.fn_name))
            .then_with(|| a.ir_ops.cmp(&b.ir_ops))
    });

    let mut decisions_by_symbol = BTreeMap::new();
    let mut zone_summaries: BTreeMap<WorkspaceZone, ZoneBoundarySummary> = BTreeMap::new();
    let mut crates_observed = BTreeSet::new();

    let mut core_domain_inline_exports: usize = 0;
    let mut host_runtime_outlined_adapters: usize = 0;
    let mut host_runtime_inline_leaks: usize = 0;

    for decision in &decisions {
        crates_observed.insert(decision.crate_name.clone());
        decisions_by_symbol.insert(decision.symbol_key.clone(), decision.clone());

        let summary = zone_summaries.entry(decision.zone).or_default();
        summary.total_fns = summary.total_fns.saturating_add(1);
        match decision.attribute {
            InlineAttribute::Inline => {
                summary.inline_marked_count = summary.inline_marked_count.saturating_add(1);
            }
            InlineAttribute::InlineNever => {
                summary.inline_never_count = summary.inline_never_count.saturating_add(1);
            }
            InlineAttribute::None => {
                summary.unannotated_count = summary.unannotated_count.saturating_add(1);
            }
        }
        if decision.cross_crate_inlinable {
            summary.cross_crate_inlinable_count =
                summary.cross_crate_inlinable_count.saturating_add(1);
        }

        if decision.zone == WorkspaceZone::CoreDomain
            && decision.attribute == InlineAttribute::Inline
        {
            core_domain_inline_exports = core_domain_inline_exports.saturating_add(1);
        }
        if decision.zone == WorkspaceZone::HostRuntime {
            if decision.attribute == InlineAttribute::InlineNever {
                host_runtime_outlined_adapters = host_runtime_outlined_adapters.saturating_add(1);
            } else if decision.attribute == InlineAttribute::Inline {
                host_runtime_inline_leaks = host_runtime_inline_leaks.saturating_add(1);
            }
        }
    }

    // Conservative integer rebuild-time model:
    // base 18ms + 1ms per 4 core_domain #[inline] exports + 12ms penalty per host_runtime inline leak.
    let inline_overhead_ms = u32::try_from(core_domain_inline_exports / 4).unwrap_or(u32::MAX);
    let leak_penalty_ms = u32::try_from(host_runtime_inline_leaks)
        .unwrap_or(u32::MAX)
        .saturating_mul(12);
    let estimated_dev_rebuild_ms = DEV_INCREMENTAL_BASE_MS
        .saturating_add(inline_overhead_ms)
        .saturating_add(leak_penalty_ms);
    let dev_budget_protected = host_runtime_inline_leaks == 0
        && estimated_dev_rebuild_ms <= DEV_INCREMENTAL_REBUILD_BUDGET_MS;

    let incremental_guard = IncrementalRebuildGuard {
        dev_rebuild_budget_ms: DEV_INCREMENTAL_REBUILD_BUDGET_MS,
        core_domain_inline_exports,
        host_runtime_outlined_adapters,
        estimated_dev_rebuild_ms,
        dev_budget_protected,
    };

    let plan_digest_hex = compute_plan_digest(mode, &cargo_profile_toml, &decisions);

    CrossCrateLtoPlan {
        mode,
        cargo_profile,
        cargo_profile_toml,
        decisions,
        decisions_by_symbol,
        zone_summaries,
        crates_observed,
        incremental_guard,
        plan_digest_hex,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_fn(
        crate_name: &str,
        fn_name: &str,
        is_pub: bool,
        is_generic: bool,
        is_hot_leaf: bool,
        ir_ops: u32,
        is_cold_adapter: bool,
    ) -> CrossCrateFn {
        CrossCrateFn {
            crate_name: String::from(crate_name),
            fn_name: String::from(fn_name),
            is_pub,
            is_generic,
            is_hot_leaf,
            ir_ops,
            is_cold_adapter,
        }
    }

    #[test]
    fn hot_pub_core_domain_leaf_gets_inline_across_all_modes() {
        let fns = vec![
            mk_fn("core_domain", "add_checked", true, false, true, 6, false),
            mk_fn(
                "core_domain",
                "boundary_24_ops",
                true,
                false,
                true,
                24,
                false,
            ),
        ];

        for mode in [
            BuildMode::DevFast,
            BuildMode::ReleaseThinLto,
            BuildMode::ReleaseFatLto,
        ] {
            let plan = plan_cross_crate_inlining_and_lto(mode, &fns);
            for name in ["add_checked", "boundary_24_ops"] {
                let d = plan
                    .decision_for("core_domain", name)
                    .expect("decision must exist");
                assert_eq!(d.attribute, InlineAttribute::Inline);
                assert_eq!(d.attribute.as_rust_attr(), "#[inline]");
                assert_eq!(d.reason, InlineReason::CoreDomainHotPublicLeaf);
                assert!(d.cross_crate_inlinable);
                assert!(d.relies_on_inline_attr);
            }
            assert_eq!(plan.incremental_guard.core_domain_inline_exports, 2);
            assert!(plan.incremental_guard.dev_budget_protected);
        }
    }

    #[test]
    fn core_domain_leaf_above_24_ops_not_marked_inline_deferred_to_lto() {
        let fns = vec![mk_fn(
            "core_domain",
            "large_pricing_kernel",
            true,
            false,
            true,
            25,
            false,
        )];

        let dev_plan = plan_cross_crate_inlining_and_lto(BuildMode::DevFast, &fns);
        let dev_d = dev_plan
            .decision_for("core_domain", "large_pricing_kernel")
            .expect("dev decision");
        assert_eq!(dev_d.attribute, InlineAttribute::None);
        assert_eq!(
            dev_d.reason,
            InlineReason::HotLeafExceedsOpBudgetDeferredToLto
        );
        assert!(!dev_d.cross_crate_inlinable);
        assert!(dev_d.protects_dev_incremental);

        let thin_plan = plan_cross_crate_inlining_and_lto(BuildMode::ReleaseThinLto, &fns);
        let thin_d = thin_plan
            .decision_for("core_domain", "large_pricing_kernel")
            .expect("thin decision");
        assert_eq!(thin_d.attribute, InlineAttribute::None);
        assert!(thin_d.cross_crate_inlinable);

        let fat_plan = plan_cross_crate_inlining_and_lto(BuildMode::ReleaseFatLto, &fns);
        let fat_d = fat_plan
            .decision_for("core_domain", "large_pricing_kernel")
            .expect("fat decision");
        assert_eq!(fat_d.attribute, InlineAttribute::None);
        assert!(fat_d.cross_crate_inlinable);
    }

    #[test]
    fn host_runtime_cold_adapter_forced_inline_never_even_when_small_and_pub() {
        let fns = vec![
            mk_fn(
                "host_runtime",
                "pg_exec_query",
                true,
                false,
                false,
                10,
                true,
            ),
            mk_fn("host_runtime", "http_send_wire", true, true, true, 4, true),
        ];

        for mode in [
            BuildMode::DevFast,
            BuildMode::ReleaseThinLto,
            BuildMode::ReleaseFatLto,
        ] {
            let plan = plan_cross_crate_inlining_and_lto(mode, &fns);
            for name in ["pg_exec_query", "http_send_wire"] {
                let d = plan
                    .decision_for("host_runtime", name)
                    .expect("host adapter decision");
                assert_eq!(d.attribute, InlineAttribute::InlineNever);
                assert_eq!(d.attribute.as_rust_attr(), "#[inline(never)]");
                assert_eq!(d.reason, InlineReason::HostRuntimeColdAdapterOutOfLine);
                assert!(!d.cross_crate_inlinable);
                assert!(d.protects_dev_incremental);
            }
            assert_eq!(plan.incremental_guard.host_runtime_outlined_adapters, 2);
            assert!(plan.incremental_guard.dev_budget_protected);
            assert!(
                plan.incremental_guard.estimated_dev_rebuild_ms
                    <= DEV_INCREMENTAL_REBUILD_BUDGET_MS
            );
        }
    }

    #[test]
    fn generic_pub_fn_skips_redundant_inline_and_remains_cross_crate_inlinable() {
        let fns = vec![mk_fn(
            "core_domain",
            "fold_bounded",
            true,
            true,
            true,
            12,
            false,
        )];

        let plan = plan_cross_crate_inlining_and_lto(BuildMode::DevFast, &fns);
        let d = plan
            .decision_for("core_domain", "fold_bounded")
            .expect("generic decision");
        assert_eq!(d.attribute, InlineAttribute::None);
        assert_eq!(
            d.reason,
            InlineReason::GenericAlreadyCrossCrateMonomorphized
        );
        assert!(d.cross_crate_inlinable);
        assert!(!d.relies_on_inline_attr);
    }

    #[test]
    fn private_fn_is_crate_local_and_never_marked_inline() {
        let fns = vec![mk_fn(
            "core_domain",
            "internal_checksum_step",
            false,
            false,
            true,
            8,
            false,
        )];

        let plan = plan_cross_crate_inlining_and_lto(BuildMode::ReleaseFatLto, &fns);
        let d = plan
            .decision_for("core_domain", "internal_checksum_step")
            .expect("private decision");
        assert_eq!(d.attribute, InlineAttribute::None);
        assert_eq!(d.reason, InlineReason::PrivateCrateLocal);
        assert!(!d.cross_crate_inlinable);
    }

    #[test]
    fn app_workflow_boundary_respects_incremental_firewall_in_dev_and_lto_in_release() {
        let fns = vec![mk_fn(
            "app_workflow",
            "dispatch_order_step",
            true,
            false,
            true,
            14,
            false,
        )];

        let dev_plan = plan_cross_crate_inlining_and_lto(BuildMode::DevFast, &fns);
        let dev_d = dev_plan
            .decision_for("app_workflow", "dispatch_order_step")
            .expect("app_workflow dev decision");
        assert_eq!(dev_d.attribute, InlineAttribute::None);
        assert_eq!(dev_d.reason, InlineReason::AppWorkflowBoundaryDeferredToLto);
        assert!(!dev_d.cross_crate_inlinable);
        assert!(dev_d.protects_dev_incremental);

        let release_plan = plan_cross_crate_inlining_and_lto(BuildMode::ReleaseThinLto, &fns);
        let rel_d = release_plan
            .decision_for("app_workflow", "dispatch_order_step")
            .expect("app_workflow release decision");
        assert_eq!(rel_d.attribute, InlineAttribute::None);
        assert!(rel_d.cross_crate_inlinable);
    }

    #[test]
    fn cargo_profile_settings_and_toml_exact_for_all_three_modes() {
        let dev = plan_cross_crate_inlining_and_lto(BuildMode::DevFast, &[]);
        assert_eq!(dev.cargo_profile.profile_name, "dev");
        assert_eq!(dev.cargo_profile.opt_level, 0);
        assert_eq!(dev.cargo_profile.lto, LtoMode::Off);
        assert_eq!(dev.cargo_profile.codegen_units, 256);
        assert_eq!(dev.cargo_profile.panic, PanicStrategy::Unwind);
        assert_eq!(dev.cargo_profile.strip, StripMode::None);
        assert!(dev.cargo_profile.incremental);
        assert!(dev.cargo_profile_toml.contains("[profile.dev]"));
        assert!(dev.cargo_profile_toml.contains("lto = \"off\""));
        assert!(dev.cargo_profile_toml.contains("codegen-units = 256"));
        assert!(dev.cargo_profile_toml.contains("opt-level = 0"));
        assert!(dev.cargo_profile_toml.contains("panic = \"unwind\""));
        assert!(dev.cargo_profile_toml.contains("strip = \"none\""));

        let thin = plan_cross_crate_inlining_and_lto(BuildMode::ReleaseThinLto, &[]);
        assert_eq!(thin.cargo_profile.profile_name, "release");
        assert_eq!(thin.cargo_profile.opt_level, 3);
        assert_eq!(thin.cargo_profile.lto, LtoMode::Thin);
        assert_eq!(thin.cargo_profile.codegen_units, 16);
        assert_eq!(thin.cargo_profile.panic, PanicStrategy::Abort);
        assert_eq!(thin.cargo_profile.strip, StripMode::Symbols);
        assert!(!thin.cargo_profile.incremental);
        assert!(thin.cargo_profile_toml.contains("[profile.release]"));
        assert!(thin.cargo_profile_toml.contains("lto = \"thin\""));
        assert!(thin.cargo_profile_toml.contains("codegen-units = 16"));
        assert!(thin.cargo_profile_toml.contains("opt-level = 3"));
        assert!(thin.cargo_profile_toml.contains("panic = \"abort\""));
        assert!(thin.cargo_profile_toml.contains("strip = \"symbols\""));

        let fat = plan_cross_crate_inlining_and_lto(BuildMode::ReleaseFatLto, &[]);
        assert_eq!(fat.cargo_profile.profile_name, "release");
        assert_eq!(fat.cargo_profile.opt_level, 3);
        assert_eq!(fat.cargo_profile.lto, LtoMode::Fat);
        assert_eq!(fat.cargo_profile.codegen_units, 1);
        assert_eq!(fat.cargo_profile.panic, PanicStrategy::Abort);
        assert_eq!(fat.cargo_profile.strip, StripMode::Symbols);
        assert!(!fat.cargo_profile.incremental);
        assert!(fat.cargo_profile_toml.contains("lto = \"fat\""));
        assert!(fat.cargo_profile_toml.contains("codegen-units = 1"));
    }

    #[test]
    fn permutation_invariance_and_canonical_digest() {
        let a = mk_fn("core_domain", "fee_bps", true, false, true, 9, false);
        let b = mk_fn(
            "app_workflow",
            "run_settlement",
            true,
            false,
            true,
            18,
            false,
        );
        let c = mk_fn(
            "host_runtime",
            "write_wal_sync",
            true,
            false,
            false,
            16,
            true,
        );
        let d = mk_fn("core_domain", "hash_header", true, false, true, 24, false);

        let plan_forward = plan_cross_crate_inlining_and_lto(
            BuildMode::ReleaseThinLto,
            &[a.clone(), b.clone(), c.clone(), d.clone()],
        );
        let plan_reversed =
            plan_cross_crate_inlining_and_lto(BuildMode::ReleaseThinLto, &[d, c, b, a]);

        assert_eq!(plan_forward.decisions, plan_reversed.decisions);
        assert_eq!(
            plan_forward.decisions_by_symbol,
            plan_reversed.decisions_by_symbol
        );
        assert_eq!(plan_forward.zone_summaries, plan_reversed.zone_summaries);
        assert_eq!(plan_forward.plan_digest_hex, plan_reversed.plan_digest_hex);
        assert_eq!(plan_forward.plan_digest_hex.len(), 64);

        let dev_plan = plan_cross_crate_inlining_and_lto(
            BuildMode::DevFast,
            &[mk_fn("core_domain", "fee_bps", true, false, true, 9, false)],
        );
        assert_ne!(plan_forward.plan_digest_hex, dev_plan.plan_digest_hex);
    }

    #[test]
    fn zone_classification_and_three_zone_dag_direction() {
        assert_eq!(
            classify_workspace_zone("core_domain"),
            WorkspaceZone::CoreDomain
        );
        assert_eq!(
            classify_workspace_zone("core-domain-math"),
            WorkspaceZone::CoreDomain
        );
        assert_eq!(
            classify_workspace_zone("app_workflow"),
            WorkspaceZone::AppWorkflow
        );
        assert_eq!(
            classify_workspace_zone("host_runtime"),
            WorkspaceZone::HostRuntime
        );
        assert_eq!(
            classify_workspace_zone("third_party_helper"),
            WorkspaceZone::ExternalOrUnknown
        );

        let dag = canonical_zone_dag();
        assert_eq!(
            dag,
            [
                (WorkspaceZone::CoreDomain, WorkspaceZone::AppWorkflow),
                (WorkspaceZone::AppWorkflow, WorkspaceZone::HostRuntime),
            ]
        );
        assert!(validate_zone_dependency(
            WorkspaceZone::AppWorkflow,
            WorkspaceZone::CoreDomain
        ));
        assert!(validate_zone_dependency(
            WorkspaceZone::HostRuntime,
            WorkspaceZone::AppWorkflow
        ));
        assert!(validate_zone_dependency(
            WorkspaceZone::HostRuntime,
            WorkspaceZone::CoreDomain
        ));
        assert!(!validate_zone_dependency(
            WorkspaceZone::CoreDomain,
            WorkspaceZone::AppWorkflow
        ));
        assert!(!validate_zone_dependency(
            WorkspaceZone::CoreDomain,
            WorkspaceZone::HostRuntime
        ));
        assert!(!validate_zone_dependency(
            WorkspaceZone::AppWorkflow,
            WorkspaceZone::HostRuntime
        ));
    }

    #[test]
    fn empty_input_and_annotated_stub_rendering_are_deterministic() {
        let empty = plan_cross_crate_inlining_and_lto(BuildMode::DevFast, &[]);
        assert!(empty.decisions.is_empty());
        assert!(empty.decisions_by_symbol.is_empty());
        assert!(empty.zone_summaries.is_empty());
        assert!(empty.render_annotated_stubs().is_empty());
        assert!(empty.incremental_guard.dev_budget_protected);

        let populated = plan_cross_crate_inlining_and_lto(
            BuildMode::DevFast,
            &[
                mk_fn("host_runtime", "fs_flush", true, false, false, 11, true),
                mk_fn("core_domain", "clamp_u64", true, false, true, 5, false),
            ],
        );
        let stubs = populated.render_annotated_stubs();
        assert!(stubs.contains("// crate: core_domain (core_domain)"));
        assert!(stubs.contains("#[inline]\n// clamp_u64"));
        assert!(stubs.contains("// crate: host_runtime (host_runtime)"));
        assert!(stubs.contains("#[inline(never)]\n// fs_flush"));
    }
}
