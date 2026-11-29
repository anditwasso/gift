// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-EJECTABLE-3ZONE-WORKSPACE)

//! Three-Zone Acyclic Multi-File Ejectable Rust 2024 Workspace Generator.
//!
//! Emits a complete, publishable, zero-vendor-lock-in Rust 2024 Cargo workspace
//! partitioned into three strictly acyclic architectural zones:
//!
//!
//!   **Zone A (`core_domain`)**: Pure `#![no_std]` + `#![forbid(unsafe_code)]`
//!   domain kernel with strictly **zero external dependencies** and modules
//!   `types`, `error`, `state`, and `logic`, plus a deterministic invariant
//!   integration test suite (`tests/invariants_and_determinism.rs`).
//!
//!   **Zone B (`app_workflow`)**: Port traits and application workflow
//!   orchestration depending **only** on `core_domain`.
//!
//!   **Zone C (`host_runtime`)**: Effectful executable host and concrete
//!   adapters depending on `core_domain`, `app_workflow`, and strictly
//!   effect-pruned ecosystem crates derived from `active_effects`.
//!
//! Includes [`verify_workspace_zone_dag`] to statically prove zero Zone A
//! external dependencies, strict acyclicity with zero reverse edges, 100%
//! `#![forbid(unsafe_code)]` coverage across every emitted `.rs` file, and
//! zero vendor lock-in to internal Gift compiler crates.

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
use crate::std_prelude_registry::std_bindings::{StdBindingKind, lookup_std_binding};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const ERR_E_ZONE_ROOT_CLIPPY_ALL: &str = "E-ZONE-ROOT-CLIPPY-ALL";
const ERR_E_ZONE_ROOT_CLIPPY_LINTS: &str = "E-ZONE-ROOT-CLIPPY-LINTS";
const ERR_E_ZONE_ROOT_CLIPPY_PEDANTIC: &str = "E-ZONE-ROOT-CLIPPY-PEDANTIC";
const ERR_E_ZONE_ROOT_RELEASE_CGU: &str = "E-ZONE-ROOT-RELEASE-CGU";
const ERR_E_ZONE_ROOT_RELEASE_LTO: &str = "E-ZONE-ROOT-RELEASE-LTO";
const ERR_E_ZONE_ROOT_RELEASE_PANIC: &str = "E-ZONE-ROOT-RELEASE-PANIC";
const ERR_E_ZONE_ROOT_RELEASE_PROFILE: &str = "E-ZONE-ROOT-RELEASE-PROFILE";
const ERR_E_ZONE_ROOT_RELEASE_STRIP: &str = "E-ZONE-ROOT-RELEASE-STRIP";
const ERR_E_ZONE_ROOT_RESOLVER: &str = "E-ZONE-ROOT-RESOLVER";
const ERR_E_ZONE_ROOT_RUST_LINTS: &str = "E-ZONE-ROOT-RUST-LINTS";
const ERR_E_ZONE_ROOT_UNSAFE_FORBID: &str = "E-ZONE-ROOT-UNSAFE-FORBID";
const ERR_E_ZONE_ROOT_WORKSPACE: &str = "E-ZONE-ROOT-WORKSPACE";

/// Canonical Rust edition enforced across the generated workspace.
pub const WORKSPACE_EDITION: &str = "2024";

/// Canonical Cargo dependency resolver for Rust 2024 workspaces.
pub const WORKSPACE_RESOLVER: &str = "3";

/// Minimum Supported Rust Version pinned in workspace metadata and `clippy.toml`.
pub const WORKSPACE_MSRV: &str = "1.85.0";

/// Canonical `rustfmt.toml` line width.
pub const WORKSPACE_MAX_WIDTH: usize = 100;

/// Canonical internal crate names in strict topological order (Zone A -> B -> C).
pub const ZONE_A_CRATE: &str = "core_domain";
pub const ZONE_B_CRATE: &str = "app_workflow";
pub const ZONE_C_CRATE: &str = "host_runtime";

/// Input specification for generating a 3-zone ejectable Rust 2024 workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjectableWorkspaceSpec {
    pub project_name: String,
    pub version: String,
    pub license: String,
    pub types_rs: String,
    pub error_rs: String,
    pub state_rs: String,
    pub logic_rs: String,
    pub ports_rs: String,
    pub workflow_rs: String,
    pub host_main_rs: String,
    pub active_effects: BTreeSet<String>,
}

impl Default for EjectableWorkspaceSpec {
    fn default() -> Self {
        Self::minimal_template("gift_ejected_app")
    }
}

impl EjectableWorkspaceSpec {
    /// Creates a minimal, compiling 3-zone workspace specification template for `project_name`.
    #[must_use]
    pub fn minimal_template(project_name: impl Into<String>) -> Self {
        Self {
            project_name: project_name.into(),
            version: String::from("0.1.0"),
            license: String::from("MPL-2.0"),
            types_rs: String::from(
                "/// Domain identifier newtype.\n\
                 #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]\n\
                 pub struct AccountId(pub u64);\n\n\
                 /// Non-negative integer amount in minor currency units.\n\
                 #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]\n\
                 pub struct Amount(pub u64);\n",
            ),
            error_rs: String::from(
                "/// Pure domain error variants.\n\
                 #[derive(Debug, Clone, Copy, PartialEq, Eq)]\n\
                 pub enum DomainError {\n\
                     InsufficientBalance,\n\
                     ArithmeticOverflow,\n\
                 }\n",
            ),
            state_rs: String::from(
                "use crate::types::Amount;\n\n\
                 /// Pure immutable domain state snapshot.\n\
                 #[derive(Debug, Clone, Copy, PartialEq, Eq)]\n\
                 pub struct LedgerState {\n\
                     pub balance: Amount,\n\
                 }\n\n\
                 impl LedgerState {\n\
                     #[must_use]\n\
                     pub const fn new(balance: u64) -> Self {\n\
                         Self { balance: Amount(balance) }\n\
                     }\n\
                 }\n",
            ),
            logic_rs: String::from(
                "use crate::error::DomainError;\n\
                 use crate::state::LedgerState;\n\
                 use crate::types::Amount;\n\n\
                 /// Pure deterministic state transition applying a credit.\n\
                 ///\n\
                 /// # Errors\n\
                 /// Returns [`DomainError::ArithmeticOverflow`] on `u64` saturation.\n\
                 pub const fn apply_credit(\n\
                     state: LedgerState,\n\
                     delta: Amount,\n\
                 ) -> Result<LedgerState, DomainError> {\n\
                     match state.balance.0.checked_add(delta.0) {\n\
                         Some(next) => Ok(LedgerState { balance: Amount(next) }),\n\
                         None => Err(DomainError::ArithmeticOverflow),\n\
                     }\n\
                 }\n",
            ),
            ports_rs: String::from(
                "use core_domain::state::LedgerState;\n\n\
                 /// Zone B outbound port contract implemented by Zone C adapters.\n\
                 pub trait StateSink {\n\
                     fn record_snapshot(&mut self, state: LedgerState);\n\
                 }\n",
            ),
            workflow_rs: String::from(
                "use core_domain::error::DomainError;\n\
                 use core_domain::logic::apply_credit;\n\
                 use core_domain::state::LedgerState;\n\
                 use core_domain::types::Amount;\n\n\
                 use crate::ports::StateSink;\n\n\
                 /// Orchestrates a pure domain transition and notifies the outbound port.\n\
                 ///\n\
                 /// # Errors\n\
                 /// Propagates any [`DomainError`] returned by `core_domain::logic::apply_credit`.\n\
                 pub fn execute_credit<S: StateSink>(\n\
                     state: LedgerState,\n\
                     delta: Amount,\n\
                     sink: &mut S,\n\
                 ) -> Result<LedgerState, DomainError> {\n\
                     let next = apply_credit(state, delta)?;\n\
                     sink.record_snapshot(next);\n\
                     Ok(next)\n\
                 }\n",
            ),
            host_main_rs: String::from(
                "use app_workflow::workflow::execute_credit;\n\
                 use core_domain::state::LedgerState;\n\
                 use core_domain::types::Amount;\n\n\
                 fn main() {\n\
                     let mut sink = adapters::InMemoryStateSink::new();\n\
                     let initial = LedgerState::new(100);\n\
                     let _ = execute_credit(initial, Amount(50), &mut sink);\n\
                 }\n",
            ),
            active_effects: BTreeSet::new(),
        }
    }
}

/// Complete emitted 3-zone acyclic Rust 2024 workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjectableRustWorkspace {
    pub files: BTreeMap<String, String>,
    pub crate_dag_verified: bool,
    pub zone_a_zero_deps: bool,
}

impl EjectableRustWorkspace {
    /// Returns the number of generated files in the workspace.
    #[must_use]
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Returns the total UTF-8 byte length across all emitted files.
    #[must_use]
    pub fn total_bytes(&self) -> usize {
        let mut total = 0usize;
        for content in self.files.values() {
            total += content.len();
        }
        total
    }

    /// Looks up an emitted file by its workspace-relative path.
    #[must_use]
    pub fn get_file(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(String::as_str)
    }

    /// Returns all emitted workspace-relative file paths in deterministic sorted order.
    #[must_use]
    pub fn file_paths(&self) -> Vec<&str> {
        self.files.keys().map(String::as_str).collect()
    }
}

/// Ecosystem dependency entry resolved for an active Zone C effect.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EffectWheel {
    pub crate_name: String,
    pub spec_toml: String,
    pub reason: String,
}

/// Resolves the minimal, effect-pruned set of Zone C ecosystem dependencies
/// for the given `active_effects`.
///
/// Unused effects contribute zero dependencies. Output is deterministically
/// deduplicated and sorted by crate name via `BTreeMap`.
#[must_use]
pub fn resolve_effect_wheels(active_effects: &BTreeSet<String>) -> Vec<EffectWheel> {
    let mut wheels: BTreeMap<String, EffectWheel> = BTreeMap::new();

    for raw_effect in active_effects {
        let norm = raw_effect.trim().to_ascii_lowercase();
        match norm.as_str() {
            "clock" | "time" => {
                insert_wheel(
                    &mut wheels,
                    "chrono",
                    "{ version = \"0.4\", default-features = false, features = [\"clock\"] }",
                    "Clock/Time effect",
                );
            }
            "http" | "net" => {
                insert_wheel(
                    &mut wheels,
                    "reqwest",
                    "{ version = \"0.12\", default-features = false, features = [\"rustls-tls\", \"json\"] }",
                    "Http/Net effect",
                );
                insert_wheel(
                    &mut wheels,
                    "tokio",
                    "{ version = \"1\", features = [\"rt-multi-thread\", \"macros\"] }",
                    "Async runtime for Http/Net effect",
                );
            }
            "db" | "sql" | "storage" => {
                insert_wheel(
                    &mut wheels,
                    "rusqlite",
                    "{ version = \"0.32\", features = [\"bundled\"] }",
                    "Db/Sql/Storage effect",
                );
            }
            "audit" | "log" | "trace" => {
                insert_wheel(
                    &mut wheels,
                    "tracing",
                    "\"0.1\"",
                    "Audit/Log/Trace structured telemetry effect",
                );
                insert_wheel(
                    &mut wheels,
                    "tracing-subscriber",
                    "{ version = \"0.3\", features = [\"fmt\"] }",
                    "Audit/Log/Trace subscriber",
                );
            }
            "json" | "serde" | "codec" => {
                insert_wheel(
                    &mut wheels,
                    "serde",
                    "{ version = \"1\", features = [\"derive\"] }",
                    "Json/Serde/Codec effect",
                );
                insert_wheel(&mut wheels, "serde_json", "\"1\"", "Json/Codec effect");
            }
            "crypto" | "hash" => {
                insert_wheel(&mut wheels, "sha2", "\"0.10\"", "Crypto/Hash effect");
            }
            "cli" | "args" => {
                insert_wheel(
                    &mut wheels,
                    "clap",
                    "{ version = \"4\", features = [\"derive\"] }",
                    "Cli/Args effect",
                );
            }
            "random" | "rng" => {
                insert_wheel(
                    &mut wheels,
                    "rand_chacha",
                    "\"0.3\"",
                    "Deterministic-capable Rng effect",
                );
            }
            "console" | "stdio" | "fs" | "file" | "filesystem" | "process" | "exec" | "cmd" => {
                // Default Zone C stdlib host adapters (StdConsoleAdapter, StdFsAdapter,
                // StdProcessAdapter) require zero third-party Cargo dependencies.
            }
            _ => {
                // Other stdlib-only effects (Env, Io) or custom adapters require zero
                // additional third-party crates.
            }
        }
    }

    wheels.into_values().collect()
}

fn insert_wheel(
    wheels: &mut BTreeMap<String, EffectWheel>,
    crate_name: &str,
    spec_toml: &str,
    reason: &str,
) {
    wheels
        .entry(String::from(crate_name))
        .or_insert_with(|| EffectWheel {
            crate_name: String::from(crate_name),
            spec_toml: String::from(spec_toml),
            reason: String::from(reason),
        });
}

/// Validates an [`EjectableWorkspaceSpec`] prior to emitting files.
///
/// # Errors
/// Returns a structured `E-WS-*` diagnostic when the project name, semver
/// version, SPDX license, or any required module body is invalid.
pub fn validate_workspace_spec(spec: &EjectableWorkspaceSpec) -> Result<(), String> {
    validate_project_name(&spec.project_name)?;
    validate_semver(&spec.version)?;
    validate_license(&spec.license)?;

    let required_modules: [(&str, &str); 7] = [
        ("types_rs", &spec.types_rs),
        ("error_rs", &spec.error_rs),
        ("state_rs", &spec.state_rs),
        ("logic_rs", &spec.logic_rs),
        ("ports_rs", &spec.ports_rs),
        ("workflow_rs", &spec.workflow_rs),
        ("host_main_rs", &spec.host_main_rs),
    ];

    for (field, content) in required_modules {
        if content.trim().is_empty() {
            return Err(format!(
                "E-WS-EMPTY-MODULE: required module `{field}` must be non-empty"
            ));
        }
    }

    for effect in &spec.active_effects {
        if effect.trim().is_empty() {
            return Err(String::from(
                "E-WS-EMPTY-EFFECT: active_effects must not contain blank entries",
            ));
        }
        if effect.contains('\n') || effect.contains('\r') {
            return Err(format!(
                "E-WS-INVALID-EFFECT: effect `{effect}` must be a single-line identifier"
            ));
        }
    }

    Ok(())
}

/// Synthesizes a Rust-0 architecture plan under `limits` and emits the corresponding
/// 3-zone acyclic ejectable Rust 2024 Cargo workspace.
///
/// # Errors
/// Returns a structured `E-WS-*` or `E-ZONE-*` diagnostic if `spec` is invalid
/// or fails static zone DAG verification.
pub fn emit_ejectable_workspace_with_arch_plan(
    spec: &EjectableWorkspaceSpec,
    arch_spec: &crate::rust0_arch_synth::Rust0ArchSynthesisSpec,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> Result<
    (
        EjectableRustWorkspace,
        crate::rust0_arch_synth::Rust0ArchSynthesisReport,
    ),
    String,
> {
    let arch_report = crate::rust0_arch_synth::synthesize_rust0_architecture(arch_spec, limits)?;
    let workspace = emit_ejectable_3zone_workspace(spec)?;
    Ok((workspace, arch_report))
}

/// Emits a complete, zero-vendor-lock-in, 3-zone acyclic Rust 2024 workspace
/// and statically verifies its zone DAG and `#![forbid(unsafe_code)]` invariants.
///
/// # Errors
/// Returns a structured `E-WS-*` or `E-ZONE-*` diagnostic if `spec` is invalid
/// or if the emitted workspace fails static zone DAG verification (for example,
/// when caller-supplied code contains `unsafe` blocks or reverse zone imports).
pub fn emit_ejectable_3zone_workspace(
    spec: &EjectableWorkspaceSpec,
) -> Result<EjectableRustWorkspace, String> {
    validate_workspace_spec(spec)?;

    let mut files = BTreeMap::new();

    // Workspace root manifests and tooling configs
    files.insert(
        String::from(MANIFEST_CARGO_TOML),
        render_root_cargo_toml(spec),
    );
    files.insert(String::from("rustfmt.toml"), render_rustfmt_toml());
    files.insert(String::from("clippy.toml"), render_clippy_toml());

    // Zone A: core_domain (#![no_std] + #![forbid(unsafe_code)], ZERO external deps)
    files.insert(
        String::from("crates/core_domain/Cargo.toml"),
        render_core_domain_cargo_toml(),
    );
    files.insert(
        String::from("crates/core_domain/src/lib.rs"),
        render_core_domain_lib_rs(&spec.project_name),
    );
    files.insert(
        String::from("crates/core_domain/src/types.rs"),
        render_forbid_unsafe_module("Zone A domain types.", &spec.types_rs),
    );
    files.insert(
        String::from("crates/core_domain/src/error.rs"),
        render_forbid_unsafe_module("Zone A domain errors.", &spec.error_rs),
    );
    files.insert(
        String::from("crates/core_domain/src/state.rs"),
        render_forbid_unsafe_module("Zone A domain state.", &spec.state_rs),
    );
    files.insert(
        String::from("crates/core_domain/src/logic.rs"),
        render_forbid_unsafe_module("Zone A pure domain logic.", &spec.logic_rs),
    );
    files.insert(
        String::from("crates/core_domain/tests/invariants_and_determinism.rs"),
        render_core_domain_invariants_test(&spec.project_name),
    );

    // Zone B: app_workflow (depends ONLY on core_domain)
    files.insert(
        String::from("crates/app_workflow/Cargo.toml"),
        render_app_workflow_cargo_toml(),
    );
    files.insert(
        String::from("crates/app_workflow/src/lib.rs"),
        render_app_workflow_lib_rs(&spec.project_name),
    );
    files.insert(
        String::from("crates/app_workflow/src/ports.rs"),
        render_forbid_unsafe_module("Zone B outbound port contracts.", &spec.ports_rs),
    );
    files.insert(
        String::from("crates/app_workflow/src/workflow.rs"),
        render_forbid_unsafe_module(
            "Zone B application workflow orchestration.",
            &spec.workflow_rs,
        ),
    );

    // Zone C: host_runtime (depends on core_domain + app_workflow + effect-pruned wheels)
    let wheels = resolve_effect_wheels(&spec.active_effects);
    files.insert(
        String::from("crates/host_runtime/Cargo.toml"),
        render_host_runtime_cargo_toml(spec, &wheels),
    );
    files.insert(
        String::from("crates/host_runtime/src/adapters.rs"),
        render_host_adapters_rs(&spec.active_effects),
    );
    files.insert(
        String::from("crates/host_runtime/src/main.rs"),
        render_host_main_rs(&spec.project_name, &spec.host_main_rs),
    );

    let mut workspace = EjectableRustWorkspace {
        files,
        crate_dag_verified: false,
        zone_a_zero_deps: false,
    };

    if let Err(violations) = verify_workspace_zone_dag(&workspace) {
        return Err(format!(
            "E-WS-VERIFY-FAILED: emitted workspace failed zone DAG verification:\n{}",
            violations.join("\n")
        ));
    }

    workspace.crate_dag_verified = true;
    workspace.zone_a_zero_deps = true;
    Ok(workspace)
}

/// Statically verifies the 3-zone acyclic workspace DAG, Zone A zero-dependency
/// guarantee, 100% `#![forbid(unsafe_code)]` coverage, and zero vendor lock-in.
///
/// # Errors
/// Returns `Err(violations)` containing one or more structured `E-ZONE-*`
/// diagnostic messages if any workspace invariant is violated.
pub fn verify_workspace_zone_dag(workspace: &EjectableRustWorkspace) -> Result<(), Vec<String>> {
    let mut violations: Vec<String> = Vec::new();

    // 1. Verify all 17 canonical files exist.
    let required_paths: [&str; 17] = [
        MANIFEST_CARGO_TOML,
        "rustfmt.toml",
        "clippy.toml",
        "crates/core_domain/Cargo.toml",
        "crates/core_domain/src/lib.rs",
        "crates/core_domain/src/types.rs",
        "crates/core_domain/src/error.rs",
        "crates/core_domain/src/state.rs",
        "crates/core_domain/src/logic.rs",
        "crates/core_domain/tests/invariants_and_determinism.rs",
        "crates/app_workflow/Cargo.toml",
        "crates/app_workflow/src/lib.rs",
        "crates/app_workflow/src/ports.rs",
        "crates/app_workflow/src/workflow.rs",
        "crates/host_runtime/Cargo.toml",
        "crates/host_runtime/src/main.rs",
        "crates/host_runtime/src/adapters.rs",
    ];
    for path in required_paths {
        if !workspace.files.contains_key(path) {
            violations.push(format!(
                "E-ZONE-MISSING-FILE: required workspace file `{path}` is absent"
            ));
        }
    }

    // 2. Verify root Cargo.toml invariants.
    if let Some(root_toml) = workspace.files.get(MANIFEST_CARGO_TOML) {
        verify_root_manifest(root_toml, &mut violations);
    }

    // 3. Parse dependencies for Zone A, Zone B, and Zone C manifests.
    let core_deps = workspace
        .files
        .get("crates/core_domain/Cargo.toml")
        .map_or_else(BTreeSet::new, |s| parse_cargo_dependencies(s));
    let workflow_deps = workspace
        .files
        .get("crates/app_workflow/Cargo.toml")
        .map_or_else(BTreeSet::new, |s| parse_cargo_dependencies(s));
    let host_deps = workspace
        .files
        .get("crates/host_runtime/Cargo.toml")
        .map_or_else(BTreeSet::new, |s| parse_cargo_dependencies(s));

    // 4. Zone A invariant: strictly ZERO external or internal dependencies.
    for dep in &core_deps {
        if dep == ZONE_B_CRATE || dep == ZONE_C_CRATE || dep == ZONE_A_CRATE {
            violations.push(format!(
                "E-ZONE-REVERSE-DEP: Zone A (`{ZONE_A_CRATE}`) must not depend on `{dep}`"
            ));
        } else {
            violations.push(format!(
                "E-ZONE-A-EXT-DEP: Zone A (`{ZONE_A_CRATE}`) must have 0 external dependencies, found `{dep}`"
            ));
        }
    }

    // 5. Zone A #![no_std] invariant + zero reverse-zone code references.
    if let Some(core_lib) = workspace.files.get("crates/core_domain/src/lib.rs")
        && !has_active_attribute_line(core_lib, "#![no_std]")
    {
        violations.push(String::from(
            "E-ZONE-A-NOSTD: `crates/core_domain/src/lib.rs` must declare `#![no_std]`",
        ));
    }
    for (path, content) in &workspace.files {
        if path.starts_with("crates/core_domain/src/") && path.ends_with(".rs") {
            let code_only = strip_line_comments(content);
            if code_only.contains("app_workflow::") || code_only.contains("host_runtime::") {
                violations.push(format!(
                    "E-ZONE-A-REVERSE-IMPORT: `{path}` references a higher zone crate"
                ));
            }
            if code_only.contains("extern crate std") {
                violations.push(format!(
                    "E-ZONE-A-STD-LEAK: `{path}` must not pull in `extern crate std`"
                ));
            }
        }
    }

    // 6. Zone B invariant: depends ONLY on core_domain.
    if !workflow_deps.contains(ZONE_A_CRATE) {
        violations.push(format!(
            "E-ZONE-B-MISSING-CORE: Zone B (`{ZONE_B_CRATE}`) must depend on `{ZONE_A_CRATE}`"
        ));
    }
    for dep in &workflow_deps {
        if dep == ZONE_A_CRATE {
            continue;
        }
        if dep == ZONE_C_CRATE || dep == ZONE_B_CRATE {
            violations.push(format!(
                "E-ZONE-REVERSE-DEP: Zone B (`{ZONE_B_CRATE}`) must not depend on `{dep}`"
            ));
        } else {
            violations.push(format!(
                "E-ZONE-B-EXT-DEP: Zone B (`{ZONE_B_CRATE}`) must depend ONLY on `{ZONE_A_CRATE}`, found `{dep}`"
            ));
        }
    }
    for (path, content) in &workspace.files {
        if path.starts_with("crates/app_workflow/src/") && path.ends_with(".rs") {
            let code_only = strip_line_comments(content);
            if code_only.contains("host_runtime::") {
                violations.push(format!(
                    "E-ZONE-B-REVERSE-IMPORT: `{path}` references Zone C (`host_runtime`)"
                ));
            }
        }
    }

    // 7. Zone C invariant: depends on core_domain + app_workflow, no self-dep.
    if !host_deps.contains(ZONE_A_CRATE) {
        violations.push(format!(
            "E-ZONE-C-MISSING-CORE: Zone C (`{ZONE_C_CRATE}`) must depend on `{ZONE_A_CRATE}`"
        ));
    }
    if !host_deps.contains(ZONE_B_CRATE) {
        violations.push(format!(
            "E-ZONE-C-MISSING-WORKFLOW: Zone C (`{ZONE_C_CRATE}`) must depend on `{ZONE_B_CRATE}`"
        ));
    }
    if host_deps.contains(ZONE_C_CRATE) {
        violations.push(format!(
            "E-ZONE-SELF-DEP: Zone C (`{ZONE_C_CRATE}`) must not depend on itself"
        ));
    }

    // 8. Explicit topological cycle check over internal crate graph.
    let mut internal_edges: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    internal_edges.insert(ZONE_A_CRATE, filter_internal_deps(&core_deps));
    internal_edges.insert(ZONE_B_CRATE, filter_internal_deps(&workflow_deps));
    internal_edges.insert(ZONE_C_CRATE, filter_internal_deps(&host_deps));
    if !is_acyclic_dag(&internal_edges) {
        violations.push(String::from(
            "E-ZONE-DAG-CYCLE: internal workspace crate dependency graph contains a cycle",
        ));
    }

    // 9. 100% #![forbid(unsafe_code)] proof and zero unsafe tokens across all .rs files.
    for (path, content) in &workspace.files {
        if !path.ends_with(".rs") {
            continue;
        }
        if !has_active_attribute_line(content, "#![forbid(unsafe_code)]") {
            violations.push(format!(
                "E-ZONE-UNSAFE-ATTR: `{path}` is missing `#![forbid(unsafe_code)]`"
            ));
        }
        let code_only = strip_line_comments(content);
        if contains_forbidden_unsafe_construct(&code_only) {
            violations.push(format!(
                "E-ZONE-UNSAFE-CODE: `{path}` contains a forbidden unsafe construct"
            ));
        }
    }

    // 10. Zero vendor lock-in proof: no internal Gift compiler crates in any manifest.
    for (path, content) in &workspace.files {
        if !path.ends_with(MANIFEST_CARGO_TOML) {
            continue;
        }
        for dep in parse_cargo_dependencies(content) {
            if is_vendor_locked_gift_crate(&dep) {
                violations.push(format!(
                    "E-ZONE-VENDOR-LOCKIN: `{path}` must not depend on compiler-internal crate `{dep}`"
                ));
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

fn verify_root_manifest(root_toml: &str, violations: &mut Vec<String>) {
    let required_fragments: [(&str, &str); 9] = [
        ("[workspace]", ERR_E_ZONE_ROOT_WORKSPACE),
        ("resolver = \"3\"", ERR_E_ZONE_ROOT_RESOLVER),
        ("[workspace.lints.rust]", ERR_E_ZONE_ROOT_RUST_LINTS),
        ("unsafe_code = \"forbid\"", ERR_E_ZONE_ROOT_UNSAFE_FORBID),
        ("[workspace.lints.clippy]", ERR_E_ZONE_ROOT_CLIPPY_LINTS),
        ("all = \"deny\"", ERR_E_ZONE_ROOT_CLIPPY_ALL),
        ("pedantic = \"warn\"", ERR_E_ZONE_ROOT_CLIPPY_PEDANTIC),
        ("[profile.release]", ERR_E_ZONE_ROOT_RELEASE_PROFILE),
        ("lto = \"fat\"", ERR_E_ZONE_ROOT_RELEASE_LTO),
    ];
    for (needle, code) in required_fragments {
        if !root_toml.contains(needle) {
            violations.push(format!(
                "{code}: root `Cargo.toml` is missing required setting `{needle}`"
            ));
        }
    }

    let release_fragments: [(&str, &str); 3] = [
        ("codegen-units = 1", ERR_E_ZONE_ROOT_RELEASE_CGU),
        ("panic = \"abort\"", ERR_E_ZONE_ROOT_RELEASE_PANIC),
        ("strip = \"symbols\"", ERR_E_ZONE_ROOT_RELEASE_STRIP),
    ];
    for (needle, code) in release_fragments {
        if !root_toml.contains(needle) {
            violations.push(format!(
                "{code}: root `Cargo.toml` `[profile.release]` is missing `{needle}`"
            ));
        }
    }
}

fn render_root_cargo_toml(spec: &EjectableWorkspaceSpec) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Auto-generated zero-vendor-lock-in Rust 2024 workspace."
    );
    let _ = writeln!(out, "# Project: {}", spec.project_name);
    let _ = writeln!(
        out,
        "# Strict acyclic 3-zone DAG: core_domain <- app_workflow <- host_runtime"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "[workspace]");
    let _ = writeln!(out, "members = [");
    let _ = writeln!(out, "    \"crates/{ZONE_A_CRATE}\",");
    let _ = writeln!(out, "    \"crates/{ZONE_B_CRATE}\",");
    let _ = writeln!(out, "    \"crates/{ZONE_C_CRATE}\",");
    let _ = writeln!(out, "]");
    let _ = writeln!(out, "resolver = \"{WORKSPACE_RESOLVER}\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[workspace.package]");
    let _ = writeln!(out, "version = \"{}\"", spec.version);
    let _ = writeln!(out, "edition = \"{WORKSPACE_EDITION}\"");
    let _ = writeln!(out, "rust-version = \"{WORKSPACE_MSRV}\"");
    let _ = writeln!(out, "license = \"{}\"", spec.license);
    let _ = writeln!(out);
    let _ = writeln!(out, "[workspace.lints.rust]");
    let _ = writeln!(out, "unsafe_code = \"forbid\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[workspace.lints.clippy]");
    let _ = writeln!(out, "all = \"deny\"");
    let _ = writeln!(out, "pedantic = \"warn\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[profile.release]");
    let _ = writeln!(out, "opt-level = 3");
    let _ = writeln!(out, "lto = \"fat\"");
    let _ = writeln!(out, "codegen-units = 1");
    let _ = writeln!(out, "panic = \"abort\"");
    let _ = writeln!(out, "strip = \"symbols\"");
    out
}

fn render_core_domain_cargo_toml() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{ZONE_A_CRATE}\"");
    let _ = writeln!(out, "version.workspace = true");
    let _ = writeln!(out, "edition.workspace = true");
    let _ = writeln!(out, "rust-version.workspace = true");
    let _ = writeln!(out, "license.workspace = true");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[dependencies]");
    let _ = writeln!(
        out,
        "# Zone A invariant: strictly zero external dependencies."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints]");
    let _ = writeln!(out, "workspace = true");
    out
}

fn render_core_domain_lib_rs(project_name: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "//! Zone A pure domain kernel for `{project_name}`.");
    let _ = writeln!(out, "//!");
    let _ = writeln!(
        out,
        "//! Strictly `#![no_std]`, `#![forbid(unsafe_code)]`, and zero external dependencies."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "pub mod error;");
    let _ = writeln!(out, "pub mod logic;");
    let _ = writeln!(out, "pub mod state;");
    let _ = writeln!(out, "pub mod types;");
    out
}

fn render_core_domain_invariants_test(project_name: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Zone A determinism and invariant verification tests for `{project_name}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "#[test]");
    let _ = writeln!(out, "fn zone_a_core_domain_modules_are_linked() {{");
    let _ = writeln!(
        out,
        "    // Verifies that Zone A compiles cleanly as a pure zero-dependency library"
    );
    let _ = writeln!(
        out,
        "    // exposing its canonical types, error, state, and logic modules."
    );
    let _ = writeln!(
        out,
        "    let type_name = core::any::type_name::<core_domain::error::DomainError>();"
    );
    let _ = writeln!(out, "    assert!(!type_name.is_empty());");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[test]");
    let _ = writeln!(out, "fn zone_a_deterministic_type_layout() {{");
    let _ = writeln!(
        out,
        "    let first = core::mem::size_of::<core_domain::state::LedgerState>();"
    );
    let _ = writeln!(
        out,
        "    let second = core::mem::size_of::<core_domain::state::LedgerState>();"
    );
    let _ = writeln!(out, "    assert_eq!(first, second);");
    let _ = writeln!(out, "}}");
    out
}

fn render_app_workflow_cargo_toml() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{ZONE_B_CRATE}\"");
    let _ = writeln!(out, "version.workspace = true");
    let _ = writeln!(out, "edition.workspace = true");
    let _ = writeln!(out, "rust-version.workspace = true");
    let _ = writeln!(out, "license.workspace = true");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[dependencies]");
    let _ = writeln!(out, "{ZONE_A_CRATE} = {{ path = \"../{ZONE_A_CRATE}\" }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints]");
    let _ = writeln!(out, "workspace = true");
    out
}

fn render_app_workflow_lib_rs(project_name: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Zone B application workflow and port traits for `{project_name}`."
    );
    let _ = writeln!(out, "//!");
    let _ = writeln!(
        out,
        "//! Depends exclusively on Zone A (`core_domain`) with zero host coupling."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "pub mod ports;");
    let _ = writeln!(out, "pub mod workflow;");
    out
}

fn render_host_runtime_cargo_toml(spec: &EjectableWorkspaceSpec, wheels: &[EffectWheel]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{ZONE_C_CRATE}\"");
    let _ = writeln!(out, "version.workspace = true");
    let _ = writeln!(out, "edition.workspace = true");
    let _ = writeln!(out, "rust-version.workspace = true");
    let _ = writeln!(out, "license.workspace = true");
    let _ = writeln!(out);
    let _ = writeln!(out, "[[bin]]");
    let _ = writeln!(out, "name = \"{}\"", spec.project_name);
    let _ = writeln!(out, "path = \"src/main.rs\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[dependencies]");
    let _ = writeln!(out, "{ZONE_A_CRATE} = {{ path = \"../{ZONE_A_CRATE}\" }}");
    let _ = writeln!(out, "{ZONE_B_CRATE} = {{ path = \"../{ZONE_B_CRATE}\" }}");
    if wheels.is_empty() {
        let _ = writeln!(
            out,
            "# Effect-pruned: no external wheels required for active_effects."
        );
    } else {
        let _ = writeln!(out, "# Effect-pruned ecosystem wheels:");
        for wheel in wheels {
            let _ = writeln!(
                out,
                "{} = {} # {}",
                wheel.crate_name, wheel.spec_toml, wheel.reason
            );
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints]");
    let _ = writeln!(out, "workspace = true");
    out
}

fn render_host_adapters_rs(active_effects: &BTreeSet<String>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Zone C concrete host adapters implementing Zone B port traits."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "use app_workflow::ports::StateSink;");
    let _ = writeln!(out, "use core_domain::state::LedgerState;");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Active effect capabilities declared for this host build."
    );
    let _ = writeln!(out, "pub const ACTIVE_EFFECTS: &[&str] = &[");
    for effect in active_effects {
        let _ = writeln!(out, "    \"{}\",", escape_rust_str(effect));
    }
    let _ = writeln!(out, "];");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Deterministic in-memory `StateSink` adapter.");
    let _ = writeln!(out, "#[derive(Debug, Default, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct InMemoryStateSink {{");
    let _ = writeln!(out, "    snapshots: Vec<LedgerState>,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl InMemoryStateSink {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{ snapshots: Vec::new() }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub fn snapshots(&self) -> &[LedgerState] {{");
    let _ = writeln!(out, "        &self.snapshots");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl StateSink for InMemoryStateSink {{");
    let _ = writeln!(
        out,
        "    fn record_snapshot(&mut self, state: LedgerState) {{"
    );
    let _ = writeln!(out, "        self.snapshots.push(state);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    let norm_effects: BTreeSet<String> = active_effects
        .iter()
        .map(|eff| eff.trim().to_ascii_lowercase())
        .collect();

    append_std_binding_mappings(&mut out, &norm_effects);

    let has_console = norm_effects.contains("console") || norm_effects.contains("stdio");
    let has_fs = norm_effects.contains("fs")
        || norm_effects.contains("file")
        || norm_effects.contains("filesystem");
    let has_process = norm_effects.contains("process")
        || norm_effects.contains("exec")
        || norm_effects.contains("cmd");
    let has_env = norm_effects.contains("env") || norm_effects.contains("environment");
    let has_rand = norm_effects.contains("rand")
        || norm_effects.contains("random")
        || norm_effects.contains("rng")
        || norm_effects.contains("entropy");

    if has_console {
        append_std_console_adapter(&mut out);
    }
    if has_fs {
        append_std_fs_adapter(&mut out);
    }
    if has_process {
        append_std_process_adapter(&mut out);
    }
    if has_env {
        append_std_env_adapter(&mut out);
    }
    if has_rand {
        append_std_rand_adapter(&mut out);
    }
    out
}

fn map_effect_to_std_module(norm_effect: &str) -> Option<&'static str> {
    match norm_effect {
        "console" | "stdio" => Some("std.console"),
        "fs" | "file" | "filesystem" => Some("std.fs"),
        "process" | "exec" | "cmd" => Some("std.process"),
        "env" | "environment" => Some("std.env"),
        "rand" | "random" | "rng" | "entropy" => Some("std.rand"),
        "http" | "http_client" | "http_server" | "web" => Some("std.http"),
        "net" | "tcp" | "udp" | "socket" => Some("std.net"),
        "db" | "sql" | "postgres" | "sqlite" => Some("std.db"),
        "time" | "clock" => Some("std.time"),
        "json" | "serde" | "codec" => Some("std.json"),
        "crypto" | "hash" => Some("std.crypto"),
        "audit" | "log" | "trace" | "telemetry" | "observe" => Some("std.observe"),
        "task" | "async" => Some("std.task"),
        "sync" => Some("std.sync"),
        "ffi" => Some("std.ffi"),
        _ => None,
    }
}

fn append_std_binding_mappings(out: &mut String, norm_effects: &BTreeSet<String>) {
    let mut std_modules: BTreeSet<&'static str> = BTreeSet::new();
    for eff in norm_effects {
        if let Some(std_mod) = map_effect_to_std_module(eff) {
            std_modules.insert(std_mod);
        }
    }

    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Deterministic `std_bindings` crate mapping entries `(module, tier, backing_crate, capability_flag)`."
    );
    let _ = writeln!(
        out,
        "pub const STD_BINDING_MAPPINGS: &[(&str, &str, &str, &str)] = &["
    );
    for std_mod in std_modules {
        if let Some(binding) = lookup_std_binding(std_mod) {
            let tier = match binding.kind {
                StdBindingKind::PureGift => "PureGift",
                StdBindingKind::RustCrateIntrinsic => "RustCrateIntrinsic",
                StdBindingKind::HostPort => "HostPort",
            };
            let cap = binding.capability_flag.unwrap_or("none");
            let _ = writeln!(
                out,
                "    // std_bindings: {} -> {} ({}, cap={})",
                binding.module, binding.backing_crate, tier, cap
            );
            let _ = writeln!(
                out,
                r#"    ("{}", "{}", "{}", "{}"),"#,
                escape_rust_str(binding.module),
                tier,
                escape_rust_str(binding.backing_crate),
                escape_rust_str(cap),
            );
        }
    }
    let _ = writeln!(out, "];");
}

fn append_std_console_adapter(out: &mut String) {
    out.push_str(
        r#"
/// Default Zone C `Console` host adapter backed by `std::io::stdout`/`stderr`/`stdin`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StdConsoleAdapter;

impl StdConsoleAdapter {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Writes `text` followed by a newline to `stdout`.
    pub fn write_line(&self, text: &str) -> Result<(), String> {
        use std::io::Write as _;
        let mut handle = std::io::stdout().lock();
        handle.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        handle.write_all(b"\n").map_err(|e| e.to_string())?;
        handle.flush().map_err(|e| e.to_string())
    }

    /// Writes `text` directly to `stdout` without a trailing newline.
    pub fn print(&self, text: &str) -> Result<(), String> {
        use std::io::Write as _;
        let mut handle = std::io::stdout().lock();
        handle.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        handle.flush().map_err(|e| e.to_string())
    }

    /// Writes `text` followed by a newline to `stderr`.
    pub fn write_err(&self, text: &str) -> Result<(), String> {
        use std::io::Write as _;
        let mut handle = std::io::stderr().lock();
        handle.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        handle.write_all(b"\n").map_err(|e| e.to_string())?;
        handle.flush().map_err(|e| e.to_string())
    }

    /// Writes `text` directly to `stderr` without a trailing newline.
    pub fn eprint(&self, text: &str) -> Result<(), String> {
        use std::io::Write as _;
        let mut handle = std::io::stderr().lock();
        handle.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        handle.flush().map_err(|e| e.to_string())
    }

    /// Reads a single UTF-8 line from `stdin` with trailing CR/LF trimmed.
    pub fn read_line(&self) -> Result<String, String> {
        let mut buf = String::new();
        std::io::stdin()
            .read_line(&mut buf)
            .map_err(|e| e.to_string())?;
        while buf.ends_with('\n') || buf.ends_with('\r') {
            buf.pop();
        }
        Ok(buf)
    }
}

/// Static effect trait matching Stage 6 Rust-0 `ConsoleEffect` evidence contract.
pub trait ConsoleEffect {
    #[must_use]
    fn evidence_tag(&self) -> u64;
    fn write_line(&mut self, text: &str) -> Result<(), String>;
    fn print(&mut self, text: &str) -> Result<(), String>;
    fn write_err(&mut self, text: &str) -> Result<(), String>;
    fn eprint(&mut self, text: &str) -> Result<(), String>;
    fn read_line(&mut self) -> Result<String, String>;
}

impl ConsoleEffect for StdConsoleAdapter {
    fn evidence_tag(&self) -> u64 {
        37
    }

    fn write_line(&mut self, text: &str) -> Result<(), String> {
        StdConsoleAdapter::write_line(self, text)
    }

    fn print(&mut self, text: &str) -> Result<(), String> {
        StdConsoleAdapter::print(self, text)
    }

    fn write_err(&mut self, text: &str) -> Result<(), String> {
        StdConsoleAdapter::write_err(self, text)
    }

    fn eprint(&mut self, text: &str) -> Result<(), String> {
        StdConsoleAdapter::eprint(self, text)
    }

    fn read_line(&mut self) -> Result<String, String> {
        StdConsoleAdapter::read_line(self)
    }
}

/// Explicit trait-binding helper constructing a `ConsoleEffect` host adapter.
#[must_use]
pub const fn bind_console_effect() -> StdConsoleAdapter {
    StdConsoleAdapter::new()
}
"#,
    );
}

fn append_std_fs_adapter(out: &mut String) {
    out.push_str(
        r#"
/// Default Zone C `Fs` host adapter with explicit `..` traversal rejection and `/` normalization.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StdFsAdapter {
    root: Option<std::path::PathBuf>,
}

impl StdFsAdapter {
    #[must_use]
    pub const fn new() -> Self {
        Self { root: None }
    }

    #[must_use]
    pub fn with_root(root: impl Into<std::path::PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
        }
    }

    fn resolve_safe_path(&self, raw_path: &str) -> Result<std::path::PathBuf, String> {
        if raw_path.trim().is_empty() {
            return Err(String::from("E-FS-EMPTY-PATH: path must be non-empty"));
        }
        if raw_path.contains('\0') {
            return Err(String::from("E-FS-INVALID-PATH: NUL byte forbidden in path"));
        }
        let normalized = raw_path.replace('\\', "/");
        if normalized.split('/').any(|seg| seg == "..") {
            return Err(format!(
                "E-FS-PATH-TRAVERSAL: parent traversal (`..`) forbidden in `{raw_path}`"
            ));
        }
        let rel_path = std::path::Path::new(&normalized);
        for comp in rel_path.components() {
            if matches!(comp, std::path::Component::ParentDir) {
                return Err(format!(
                    "E-FS-PATH-TRAVERSAL: parent traversal (`..`) forbidden in `{raw_path}`"
                ));
            }
        }
        match &self.root {
            Some(base) => {
                if rel_path.is_absolute() {
                    return Err(format!(
                        "E-FS-ABSOLUTE-PATH: absolute path `{raw_path}` forbidden under rooted Fs adapter"
                    ));
                }
                Ok(base.join(rel_path))
            }
            None => Ok(rel_path.to_path_buf()),
        }
    }

    /// Reads a UTF-8 text file after path-traversal validation.
    pub fn read_text(&self, path: &str) -> Result<String, String> {
        let safe = self.resolve_safe_path(path)?;
        std::fs::read_to_string(&safe).map_err(|e| e.to_string())
    }

    /// Writes UTF-8 text to `path` after path-traversal validation.
    pub fn write_text(&self, path: &str, content: &str) -> Result<(), String> {
        let safe = self.resolve_safe_path(path)?;
        std::fs::write(&safe, content).map_err(|e| e.to_string())
    }

    /// Reads raw bytes from `path` after path-traversal validation.
    pub fn read_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        let safe = self.resolve_safe_path(path)?;
        std::fs::read(&safe).map_err(|e| e.to_string())
    }

    /// Returns whether `path` exists after path-traversal validation.
    pub fn exists(&self, path: &str) -> Result<bool, String> {
        let safe = self.resolve_safe_path(path)?;
        Ok(safe.exists())
    }
}

/// Static effect trait matching Stage 6 Rust-0 `FsEffect` evidence contract.
pub trait FsEffect {
    #[must_use]
    fn evidence_tag(&self) -> u64;
    fn read_text(&mut self, path: &str) -> Result<String, String>;
    fn write_text(&mut self, path: &str, content: &str) -> Result<(), String>;
    fn read_bytes(&mut self, path: &str) -> Result<Vec<u8>, String>;
    fn exists(&mut self, path: &str) -> Result<bool, String>;
}

impl FsEffect for StdFsAdapter {
    fn evidence_tag(&self) -> u64 {
        41
    }

    fn read_text(&mut self, path: &str) -> Result<String, String> {
        StdFsAdapter::read_text(self, path)
    }

    fn write_text(&mut self, path: &str, content: &str) -> Result<(), String> {
        StdFsAdapter::write_text(self, path, content)
    }

    fn read_bytes(&mut self, path: &str) -> Result<Vec<u8>, String> {
        StdFsAdapter::read_bytes(self, path)
    }

    fn exists(&mut self, path: &str) -> Result<bool, String> {
        StdFsAdapter::exists(self, path)
    }
}

/// Explicit trait-binding helper constructing an `FsEffect` host adapter.
#[must_use]
pub const fn bind_fs_effect() -> StdFsAdapter {
    StdFsAdapter::new()
}
"#,
    );
}

fn append_std_process_adapter(out: &mut String) {
    out.push_str(
        r#"
/// Captured output of a strictly argv-only child process invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Default Zone C `Process` host adapter executing strictly argv-only commands (zero shell).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StdProcessAdapter;

impl StdProcessAdapter {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Executes `program` with explicit `args` via `std::process::Command` (never via a shell).
    pub fn run_argv(&self, program: &str, args: &[&str]) -> Result<ProcessOutput, String> {
        if program.trim().is_empty() {
            return Err(String::from("E-PROC-EMPTY-PROGRAM: program must be non-empty"));
        }
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        Ok(ProcessOutput {
            exit_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Static effect trait matching Stage 6 Rust-0 `ProcessEffect` evidence contract.
pub trait ProcessEffect {
    #[must_use]
    fn evidence_tag(&self) -> u64;
    fn run_argv(&mut self, program: &str, args: &[&str]) -> Result<ProcessOutput, String>;
}

impl ProcessEffect for StdProcessAdapter {
    fn evidence_tag(&self) -> u64 {
        43
    }

    fn run_argv(&mut self, program: &str, args: &[&str]) -> Result<ProcessOutput, String> {
        StdProcessAdapter::run_argv(self, program, args)
    }
}

/// Explicit trait-binding helper constructing a `ProcessEffect` host adapter.
#[must_use]
pub const fn bind_process_effect() -> StdProcessAdapter {
    StdProcessAdapter::new()
}
"#,
    );
}

fn append_std_env_adapter(out: &mut String) {
    out.push_str(
        r#"
/// Default Zone C `Env` host adapter providing safe read-only environment queries.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StdEnvAdapter {
    allowed_keys: Option<std::collections::BTreeSet<String>>,
}

impl StdEnvAdapter {
    #[must_use]
    pub const fn new() -> Self {
        Self { allowed_keys: None }
    }

    #[must_use]
    pub fn with_allowed_keys(keys: std::collections::BTreeSet<String>) -> Self {
        Self {
            allowed_keys: Some(keys),
        }
    }

    /// Reads environment variable `key` if permitted by the allowlist.
    pub fn get_var(&self, key: &str) -> Result<Option<String>, String> {
        if key.trim().is_empty() || key.contains('=') || key.contains(' ') {
            return Err(format!("E-ENV-INVALID-KEY: invalid environment key `{key}`"));
        }
        if let Some(allow) = &self.allowed_keys {
            if !allow.contains(key) {
                return Err(format!(
                    "E-ENV-CAPABILITY-DENIED: environment key `{key}` is not allowlisted"
                ));
            }
        }
        match std::env::var(key) {
            Ok(val) => Ok(Some(val)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(std::env::VarError::NotUnicode(_)) => Err(format!(
                "E-ENV-NON-UTF8: environment key `{key}` is not valid UTF-8"
            )),
        }
    }

    /// Returns whether environment variable `key` is present and readable.
    pub fn var_exists(&self, key: &str) -> Result<bool, String> {
        Ok(self.get_var(key)?.is_some())
    }
}

/// Static effect trait matching Stage 6 Rust-0 `EnvEffect` evidence contract.
pub trait EnvEffect {
    #[must_use]
    fn evidence_tag(&self) -> u64;
    fn get_var(&mut self, key: &str) -> Result<Option<String>, String>;
    fn var_exists(&mut self, key: &str) -> Result<bool, String>;
}

impl EnvEffect for StdEnvAdapter {
    fn evidence_tag(&self) -> u64 {
        47
    }

    fn get_var(&mut self, key: &str) -> Result<Option<String>, String> {
        StdEnvAdapter::get_var(self, key)
    }

    fn var_exists(&mut self, key: &str) -> Result<bool, String> {
        StdEnvAdapter::var_exists(self, key)
    }
}

/// Explicit trait-binding helper constructing an `EnvEffect` host adapter.
#[must_use]
pub const fn bind_env_effect() -> StdEnvAdapter {
    StdEnvAdapter::new()
}
"#,
    );
}

fn append_std_rand_adapter(out: &mut String) {
    out.push_str(
        r#"
/// Default Zone C `Rand` host adapter backed by a deterministic SplitMix64 stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StdRandAdapter {
    state: u64,
}

impl Default for StdRandAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl StdRandAdapter {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    #[must_use]
    pub const fn with_seed(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Generates the next deterministic pseudo-random `u64`.
    #[must_use]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Generates a deterministic pseudo-random `i128` in the inclusive range `[min, max]`.
    pub fn next_range_i128(&mut self, min: i128, max: i128) -> Result<i128, String> {
        if min > max {
            return Err(format!(
                "E-RAND-INVALID-RANGE: min ({min}) must be <= max ({max})"
            ));
        }
        let span = max.abs_diff(min);
        if span == u128::MAX {
            let hi = u128::from(self.next_u64()) << 64;
            let lo = u128::from(self.next_u64());
            let offset = hi | lo;
            return Ok(min.wrapping_add_unsigned(offset));
        }
        let width = span + 1;
        let sample = (u128::from(self.next_u64()) << 64) | u128::from(self.next_u64());
        let offset = sample % width;
        Ok(min.wrapping_add_unsigned(offset))
    }
}

/// Static effect trait matching Stage 6 Rust-0 `RandEffect` evidence contract.
pub trait RandEffect {
    #[must_use]
    fn evidence_tag(&self) -> u64;
    #[must_use]
    fn next_u64(&mut self) -> u64;
    fn next_range_i128(&mut self, min: i128, max: i128) -> Result<i128, String>;
}

impl RandEffect for StdRandAdapter {
    fn evidence_tag(&self) -> u64 {
        53
    }

    fn next_u64(&mut self) -> u64 {
        StdRandAdapter::next_u64(self)
    }

    fn next_range_i128(&mut self, min: i128, max: i128) -> Result<i128, String> {
        StdRandAdapter::next_range_i128(self, min, max)
    }
}

/// Explicit trait-binding helper constructing a `RandEffect` host adapter.
#[must_use]
pub const fn bind_rand_effect(seed: u64) -> StdRandAdapter {
    StdRandAdapter::with_seed(seed)
}
"#,
    );
}

fn render_host_main_rs(project_name: &str, raw_body: &str) -> String {
    let cleaned = strip_leading_forbid_unsafe(raw_body);
    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Zone C executable entrypoint for `{project_name}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "pub mod adapters;");
    let _ = writeln!(out);
    out.push_str(cleaned.trim_end());
    out.push('\n');
    out
}

fn render_forbid_unsafe_module(doc_line: &str, raw_body: &str) -> String {
    let cleaned = strip_leading_forbid_unsafe(raw_body);
    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "//! {doc_line}");
    let _ = writeln!(out);
    out.push_str(cleaned.trim_end());
    out.push('\n');
    out
}

fn render_rustfmt_toml() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "edition = \"{WORKSPACE_EDITION}\"");
    let _ = writeln!(out, "max_width = {WORKSPACE_MAX_WIDTH}");
    let _ = writeln!(out, "newline_style = \"Unix\"");
    let _ = writeln!(out, "reorder_imports = true");
    let _ = writeln!(out, "use_field_init_shorthand = true");
    let _ = writeln!(out, "use_try_shorthand = true");
    out
}

fn render_clippy_toml() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "msrv = \"{WORKSPACE_MSRV}\"");
    let _ = writeln!(out, "cognitive-complexity-threshold = 25");
    let _ = writeln!(out, "too-many-arguments-threshold = 7");
    out
}

fn strip_leading_forbid_unsafe(body: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed == "#![forbid(unsafe_code)]" || trimmed == "#![no_std]" {
            continue;
        }
        lines.push(line);
    }
    let joined = lines.join("\n");
    joined.trim_start_matches('\n').to_string()
}

fn escape_rust_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out
}

/// Parses declared dependency crate names from all dependency tables in a `Cargo.toml`.
///
/// Supports both inline entries under `[dependencies]` / `[dev-dependencies]` /
/// `[build-dependencies]` / `[target.<cfg>.dependencies]` and sub-table headers
/// such as `[dependencies.foo]`.
#[must_use]
pub fn parse_cargo_dependencies(cargo_toml: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let mut in_dep_section = false;

    for raw_line in cargo_toml.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = line.trim_start_matches('[').trim_end_matches(']').trim();
            if let Some(sub_dep) = extract_subtable_dependency(header) {
                deps.insert(sub_dep);
                in_dep_section = false;
                continue;
            }
            in_dep_section = header == "dependencies"
                || header == "dev-dependencies"
                || header == "build-dependencies"
                || header.ends_with(".dependencies")
                || header.ends_with(".dev-dependencies")
                || header.ends_with(".build-dependencies");
            continue;
        }
        if !in_dep_section {
            continue;
        }
        if let Some((lhs, _rhs)) = line.split_once('=') {
            let key = lhs.trim().trim_matches('"').trim_matches('\'');
            let crate_name = key.split('.').next().unwrap_or("");
            if !crate_name.is_empty() {
                deps.insert(String::from(crate_name));
            }
        }
    }

    deps
}

fn extract_subtable_dependency(header: &str) -> Option<String> {
    let markers: [&str; 6] = [
        "dependencies.",
        "dev-dependencies.",
        "build-dependencies.",
        ".dependencies.",
        ".dev-dependencies.",
        ".build-dependencies.",
    ];
    for marker in markers {
        if let Some((_prefix, rest)) = header.split_once(marker) {
            let crate_name = rest
                .split('.')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            if !crate_name.is_empty() {
                return Some(String::from(crate_name));
            }
        }
    }
    None
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_double {
            escaped = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '#' && !in_double && !in_single {
            return &line[..idx];
        }
    }
    line
}

fn filter_internal_deps(deps: &BTreeSet<String>) -> BTreeSet<&'static str> {
    let mut internal = BTreeSet::new();
    if deps.contains(ZONE_A_CRATE) {
        internal.insert(ZONE_A_CRATE);
    }
    if deps.contains(ZONE_B_CRATE) {
        internal.insert(ZONE_B_CRATE);
    }
    if deps.contains(ZONE_C_CRATE) {
        internal.insert(ZONE_C_CRATE);
    }
    internal
}

/// Kahn's topological sort verifying strict acyclicity of internal crate edges.
fn is_acyclic_dag(edges: &BTreeMap<&str, BTreeSet<&str>>) -> bool {
    let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
    for &node in edges.keys() {
        indegree.insert(node, 0);
    }
    for (&node, deps) in edges {
        for &dep in deps {
            if dep == node {
                return false;
            }
            if let Some(count) = indegree.get_mut(node) {
                *count += 1;
            }
        }
    }

    let mut ready: BTreeSet<&str> = BTreeSet::new();
    for (&node, &deg) in &indegree {
        if deg == 0 {
            ready.insert(node);
        }
    }

    let mut visited = 0usize;
    while let Some(current) = ready.pop_first() {
        visited += 1;
        for (&node, deps) in edges {
            if deps.contains(current)
                && let Some(deg) = indegree.get_mut(node)
            {
                *deg = deg.saturating_sub(1);
                if *deg == 0 {
                    ready.insert(node);
                }
            }
        }
    }

    visited == edges.len()
}

fn has_active_attribute_line(source: &str, attr: &str) -> bool {
    for line in source.lines() {
        if line.trim() == attr {
            return true;
        }
    }
    false
}

fn strip_line_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn contains_forbidden_unsafe_construct(code: &str) -> bool {
    let needles: [&str; 6] = [
        "unsafe {",
        "unsafe{",
        "unsafe fn ",
        "unsafe impl ",
        "unsafe trait ",
        "allow(unsafe_code)",
    ];
    for needle in needles {
        if code.contains(needle) {
            return true;
        }
    }
    false
}

fn is_vendor_locked_gift_crate(dep: &str) -> bool {
    dep.starts_with("gift-") || dep.starts_with("gift_")
}

fn validate_project_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(String::from(
            "E-WS-PROJECT-NAME: project_name must be non-empty",
        ));
    }
    if name == ZONE_A_CRATE || name == ZONE_B_CRATE || name == ZONE_C_CRATE {
        return Err(format!(
            "E-WS-PROJECT-NAME-RESERVED: project_name `{name}` collides with a reserved zone crate"
        ));
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_alphabetic() {
        return Err(format!(
            "E-WS-PROJECT-NAME: project_name `{name}` must start with an ASCII letter"
        ));
    }
    if name.ends_with('-') || name.ends_with('_') {
        return Err(format!(
            "E-WS-PROJECT-NAME: project_name `{name}` must not end with `-` or `_`"
        ));
    }
    for ch in name.chars() {
        if !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
            return Err(format!(
                "E-WS-PROJECT-NAME: invalid character `{ch}` in project_name `{name}`"
            ));
        }
    }
    Ok(())
}

fn validate_semver(version: &str) -> Result<(), String> {
    let core = version.split('-').next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return Err(format!(
            "E-WS-VERSION: version `{version}` must follow MAJOR.MINOR.PATCH semver"
        ));
    }
    for part in parts {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "E-WS-VERSION: invalid numeric component `{part}` in version `{version}`"
            ));
        }
    }
    Ok(())
}

fn validate_license(license: &str) -> Result<(), String> {
    if license.trim().is_empty() {
        return Err(String::from("E-WS-LICENSE: license must be non-empty"));
    }
    if license.contains('"') || license.contains('\n') || license.contains('\r') {
        return Err(format!(
            "E-WS-LICENSE: license `{license}` contains forbidden TOML characters"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERR_E_FS_PATH_TRAVERSAL: &str = "E-FS-PATH-TRAVERSAL";
    const ERR_E_ZONE_A_EXT_DEP: &str = "E-ZONE-A-EXT-DEP";
    const ERR_E_ZONE_DAG_CYCLE: &str = "E-ZONE-DAG-CYCLE";
    const ERR_E_ZONE_REVERSE_DEP: &str = "E-ZONE-REVERSE-DEP";
    const ERR_E_ZONE_UNSAFE_ATTR: &str = "E-ZONE-UNSAFE-ATTR";
    const ERR_E_ZONE_UNSAFE_CODE: &str = "E-ZONE-UNSAFE-CODE";
    const ERR_E_ZONE_VENDOR_LOCKIN: &str = "E-ZONE-VENDOR-LOCKIN";

    fn sample_spec_with_effects(effects: &[&str]) -> EjectableWorkspaceSpec {
        let mut spec = EjectableWorkspaceSpec::minimal_template("treasury_engine");
        for &eff in effects {
            spec.active_effects.insert(String::from(eff));
        }
        spec
    }

    fn inject_dep_into_manifest(manifest: &mut String, dep_line: &str) {
        let replacement = format!("[dependencies]\n{dep_line}\n");
        *manifest = manifest.replacen("[dependencies]\n", &replacement, 1);
    }

    #[test]
    fn test_emit_complete_3zone_workspace_and_dag_proof() {
        let spec = sample_spec_with_effects(&["Clock", "Db", "Audit"]);
        let ws =
            emit_ejectable_3zone_workspace(&spec).expect("valid 3-zone spec must emit cleanly");

        assert!(ws.crate_dag_verified);
        assert!(ws.zone_a_zero_deps);
        assert_eq!(ws.file_count(), 17);
        assert!(verify_workspace_zone_dag(&ws).is_ok());

        let root_toml = ws.get_file("Cargo.toml").expect("root Cargo.toml");
        assert!(root_toml.contains("[workspace]"));
        assert!(root_toml.contains("resolver = \"3\""));
        assert!(root_toml.contains("unsafe_code = \"forbid\""));
        assert!(root_toml.contains("all = \"deny\""));
        assert!(root_toml.contains("pedantic = \"warn\""));
        assert!(root_toml.contains("lto = \"fat\""));
        assert!(root_toml.contains("codegen-units = 1"));
        assert!(root_toml.contains("panic = \"abort\""));
        assert!(root_toml.contains("strip = \"symbols\""));

        let rustfmt = ws.get_file("rustfmt.toml").expect("rustfmt.toml");
        assert!(rustfmt.contains("edition = \"2024\""));

        let clippy = ws.get_file("clippy.toml").expect("clippy.toml");
        assert!(clippy.contains("msrv = \"1.85.0\""));
    }

    #[test]
    fn test_zone_a_zero_external_deps_and_no_std() {
        let spec = sample_spec_with_effects(&["Http", "Db", "Clock", "Crypto"]);
        let ws = emit_ejectable_3zone_workspace(&spec).expect("workspace emission");

        let core_toml = ws
            .get_file("crates/core_domain/Cargo.toml")
            .expect("core_domain Cargo.toml");
        let parsed = parse_cargo_dependencies(core_toml);
        assert!(
            parsed.is_empty(),
            "Zone A must have zero dependencies, found: {parsed:?}"
        );

        let core_lib = ws
            .get_file("crates/core_domain/src/lib.rs")
            .expect("core_domain lib.rs");
        assert!(has_active_attribute_line(core_lib, "#![no_std]"));
        assert!(has_active_attribute_line(
            core_lib,
            "#![forbid(unsafe_code)]"
        ));

        let inv_test = ws
            .get_file("crates/core_domain/tests/invariants_and_determinism.rs")
            .expect("invariants test");
        assert!(has_active_attribute_line(
            inv_test,
            "#![forbid(unsafe_code)]"
        ));
    }

    #[test]
    fn test_zone_b_depends_only_on_core_domain() {
        let spec = sample_spec_with_effects(&["Http", "Json", "Audit"]);
        let ws = emit_ejectable_3zone_workspace(&spec).expect("workspace emission");

        let wf_toml = ws
            .get_file("crates/app_workflow/Cargo.toml")
            .expect("app_workflow Cargo.toml");
        let parsed = parse_cargo_dependencies(wf_toml);
        let mut expected = BTreeSet::new();
        expected.insert(String::from(ZONE_A_CRATE));
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_effect_pruning_empty_vs_active_effects() {
        let empty_spec = sample_spec_with_effects(&[]);
        let empty_ws = emit_ejectable_3zone_workspace(&empty_spec).expect("empty effects ws");
        let host_empty = empty_ws
            .get_file("crates/host_runtime/Cargo.toml")
            .expect("host Cargo.toml");
        let empty_deps = parse_cargo_dependencies(host_empty);
        let mut base_expected = BTreeSet::new();
        base_expected.insert(String::from(ZONE_A_CRATE));
        base_expected.insert(String::from(ZONE_B_CRATE));
        assert_eq!(empty_deps, base_expected);

        let rich_spec = sample_spec_with_effects(&["Http", "Db", "Clock", "Audit", "Crypto"]);
        let rich_ws = emit_ejectable_3zone_workspace(&rich_spec).expect("rich effects ws");
        let host_rich = rich_ws
            .get_file("crates/host_runtime/Cargo.toml")
            .expect("host Cargo.toml");
        let rich_deps = parse_cargo_dependencies(host_rich);
        assert!(rich_deps.contains("reqwest"));
        assert!(rich_deps.contains("tokio"));
        assert!(rich_deps.contains("rusqlite"));
        assert!(rich_deps.contains("chrono"));
        assert!(rich_deps.contains("tracing"));
        assert!(rich_deps.contains("sha2"));
        assert!(!rich_deps.contains("clap"));
        assert!(!rich_deps.contains("rand_chacha"));
    }

    #[test]
    fn test_verify_rejects_zone_a_external_dependency() {
        let spec = sample_spec_with_effects(&[]);
        let mut ws = emit_ejectable_3zone_workspace(&spec).expect("base ws");

        if let Some(core_toml) = ws.files.get_mut("crates/core_domain/Cargo.toml") {
            inject_dep_into_manifest(core_toml, "serde = \"1\"");
        }

        let err = verify_workspace_zone_dag(&ws).expect_err("must reject Zone A external dep");
        assert!(err.iter().any(|msg| msg.contains(ERR_E_ZONE_A_EXT_DEP)));
    }

    #[test]
    fn test_verify_rejects_reverse_dependency_and_cycle() {
        let spec = sample_spec_with_effects(&[]);
        let mut ws = emit_ejectable_3zone_workspace(&spec).expect("base ws");

        if let Some(core_toml) = ws.files.get_mut("crates/core_domain/Cargo.toml") {
            inject_dep_into_manifest(core_toml, "app_workflow = { path = \"../app_workflow\" }");
        }
        if let Some(wf_toml) = ws.files.get_mut("crates/app_workflow/Cargo.toml") {
            inject_dep_into_manifest(wf_toml, "host_runtime = { path = \"../host_runtime\" }");
        }

        let err = verify_workspace_zone_dag(&ws).expect_err("must reject reverse deps and cycle");
        assert!(err.iter().any(|msg| msg.contains(ERR_E_ZONE_REVERSE_DEP)));
        assert!(err.iter().any(|msg| msg.contains(ERR_E_ZONE_DAG_CYCLE)));
    }

    #[test]
    fn test_verify_rejects_missing_forbid_unsafe_or_unsafe_block() {
        let spec = sample_spec_with_effects(&[]);
        let mut ws = emit_ejectable_3zone_workspace(&spec).expect("base ws");

        ws.files.insert(
            String::from("crates/core_domain/src/logic.rs"),
            String::from("pub fn bad() { unsafe { } }\n"),
        );

        let err = verify_workspace_zone_dag(&ws).expect_err("must reject unsafe");
        assert!(err.iter().any(|msg| msg.contains(ERR_E_ZONE_UNSAFE_ATTR)));
        assert!(err.iter().any(|msg| msg.contains(ERR_E_ZONE_UNSAFE_CODE)));
    }

    #[test]
    fn test_verify_rejects_vendor_lockin_gift_crate() {
        let spec = sample_spec_with_effects(&[]);
        let mut ws = emit_ejectable_3zone_workspace(&spec).expect("base ws");

        if let Some(host_toml) = ws.files.get_mut("crates/host_runtime/Cargo.toml") {
            inject_dep_into_manifest(host_toml, "gift-runtime = \"0.1\"");
        }

        let err = verify_workspace_zone_dag(&ws).expect_err("must reject gift vendor lock-in");
        assert!(err.iter().any(|msg| msg.contains(ERR_E_ZONE_VENDOR_LOCKIN)));
    }

    #[test]
    fn test_deterministic_emission_across_repeated_calls() {
        let spec_a = sample_spec_with_effects(&["Audit", "Clock", "Db"]);
        let spec_b = sample_spec_with_effects(&["Db", "Audit", "Clock"]);

        let ws_a = emit_ejectable_3zone_workspace(&spec_a).expect("ws_a");
        let ws_b = emit_ejectable_3zone_workspace(&spec_b).expect("ws_b");

        assert_eq!(ws_a, ws_b);
        assert!(ws_a.total_bytes() > 1000);
        assert_eq!(ws_a.file_paths().len(), 17);
    }

    #[test]
    fn test_spec_validation_rejects_invalid_inputs() {
        let mut bad_name = EjectableWorkspaceSpec::minimal_template("core_domain");
        assert!(emit_ejectable_3zone_workspace(&bad_name).is_err());

        bad_name.project_name = String::from("123invalid");
        assert!(emit_ejectable_3zone_workspace(&bad_name).is_err());

        let mut bad_ver = EjectableWorkspaceSpec::minimal_template("valid_app");
        bad_ver.version = String::from("1.0");
        assert!(emit_ejectable_3zone_workspace(&bad_ver).is_err());

        let mut empty_logic = EjectableWorkspaceSpec::minimal_template("valid_app");
        empty_logic.logic_rs = String::from("   \n  ");
        assert!(emit_ejectable_3zone_workspace(&empty_logic).is_err());

        let mut unsafe_logic = EjectableWorkspaceSpec::minimal_template("valid_app");
        unsafe_logic.logic_rs = String::from("pub fn f() { unsafe { } }\n");
        assert!(emit_ejectable_3zone_workspace(&unsafe_logic).is_err());
    }

    #[test]
    fn test_render_host_adapters_emits_console_fs_process_without_panics() {
        let spec = sample_spec_with_effects(&["Console", "Fs", "Process"]);
        let ws = emit_ejectable_3zone_workspace(&spec)
            .expect("Console/Fs/Process workspace must emit cleanly");
        assert!(verify_workspace_zone_dag(&ws).is_ok());

        // Stdlib-only host adapters add zero external Cargo dependencies.
        let host_toml = ws
            .get_file("crates/host_runtime/Cargo.toml")
            .expect("host Cargo.toml");
        let host_deps = parse_cargo_dependencies(host_toml);
        let mut expected_deps = BTreeSet::new();
        expected_deps.insert(String::from(ZONE_A_CRATE));
        expected_deps.insert(String::from(ZONE_B_CRATE));
        assert_eq!(host_deps, expected_deps);

        let adapters = ws
            .get_file("crates/host_runtime/src/adapters.rs")
            .expect("host adapters.rs");
        assert!(has_active_attribute_line(
            adapters,
            "#![forbid(unsafe_code)]"
        ));

        // 1. Console adapter
        assert!(adapters.contains("pub struct StdConsoleAdapter;"));
        assert!(adapters.contains("pub fn write_line("));
        assert!(adapters.contains("pub fn print("));
        assert!(adapters.contains("pub fn write_err("));
        assert!(adapters.contains("pub fn eprint("));
        assert!(adapters.contains("pub fn read_line("));
        assert!(adapters.contains("std::io::stdout()"));
        assert!(adapters.contains("std::io::stderr()"));
        assert!(adapters.contains("std::io::stdin()"));

        // 2. Fs adapter
        assert!(adapters.contains("pub struct StdFsAdapter {"));
        assert!(adapters.contains("pub fn read_text("));
        assert!(adapters.contains("pub fn write_text("));
        assert!(adapters.contains("pub fn read_bytes("));
        assert!(adapters.contains("pub fn exists("));
        assert!(adapters.contains("std::path::Path::new"));
        assert!(adapters.contains("std::path::Component::ParentDir"));
        assert!(adapters.contains(ERR_E_FS_PATH_TRAVERSAL));
        assert!(adapters.contains("raw_path.replace('\\\\', \"/\")"));

        // 3. Process adapter
        assert!(adapters.contains("pub struct StdProcessAdapter;"));
        assert!(adapters.contains("pub fn run_argv("));
        assert!(adapters.contains("std::process::Command::new(program)"));
        assert!(adapters.contains(".args(args)"));

        // Zero-panic discipline in emitted adapters.rs
        assert!(!adapters.contains(".unwrap("));
        assert!(!adapters.contains(".expect("));
        assert!(!adapters.contains("panic!("));

        // Effect pruning: empty active_effects omits optional stdlib adapters.
        let empty_adapters = render_host_adapters_rs(&BTreeSet::new());
        assert!(!empty_adapters.contains("StdConsoleAdapter"));
        assert!(!empty_adapters.contains("StdFsAdapter"));
        assert!(!empty_adapters.contains("StdProcessAdapter"));
    }

    #[test]
    fn test_render_host_adapters_wires_effect_traits_env_rand_and_std_bindings() {
        let spec = sample_spec_with_effects(&["Console", "Fs", "Process", "Env", "Rand"]);
        let ws = emit_ejectable_3zone_workspace(&spec)
            .expect("Console/Fs/Process/Env/Rand workspace must emit cleanly");
        assert!(verify_workspace_zone_dag(&ws).is_ok());

        let adapters = ws
            .get_file("crates/host_runtime/src/adapters.rs")
            .expect("host adapters.rs");

        // std_bindings crate mapping entries
        assert!(adapters.contains("pub const STD_BINDING_MAPPINGS:"));
        assert!(adapters.contains(r#"("std.console", "HostPort", "gift-ops", "--allow-console")"#));
        assert!(adapters.contains(r#"("std.fs", "HostPort", "gift-ops", "--allow-fs")"#));
        assert!(adapters.contains(r#"("std.process", "HostPort", "gift-ops", "--allow-run")"#));
        assert!(adapters.contains(r#"("std.env", "HostPort", "gift-ops", "--allow-env")"#));
        assert!(
            adapters.contains(r#"("std.rand", "HostPort", "gift-security", "--allow-entropy")"#)
        );

        // Concrete effect traits, impls, and explicit trait-binding helpers
        for needle in [
            "pub trait ConsoleEffect",
            "impl ConsoleEffect for StdConsoleAdapter",
            "pub const fn bind_console_effect() -> StdConsoleAdapter",
            "pub trait FsEffect",
            "impl FsEffect for StdFsAdapter",
            "pub const fn bind_fs_effect() -> StdFsAdapter",
            "pub trait ProcessEffect",
            "impl ProcessEffect for StdProcessAdapter",
            "pub const fn bind_process_effect() -> StdProcessAdapter",
            "pub struct StdEnvAdapter",
            "pub trait EnvEffect",
            "impl EnvEffect for StdEnvAdapter",
            "pub const fn bind_env_effect() -> StdEnvAdapter",
            "pub struct StdRandAdapter",
            "pub trait RandEffect",
            "impl RandEffect for StdRandAdapter",
            "pub const fn bind_rand_effect(seed: u64) -> StdRandAdapter",
        ] {
            assert!(adapters.contains(needle), "adapters.rs missing `{needle}`");
        }

        // Zero-panic & zero-unsafe discipline
        assert!(!adapters.contains(".unwrap("));
        assert!(!adapters.contains(".expect("));
        assert!(!adapters.contains("panic!("));
        assert!(!adapters.contains("unsafe {"));

        // Effect pruning omits all optional adapters and traits when empty
        let empty = render_host_adapters_rs(&BTreeSet::new());
        for omitted in [
            "StdEnvAdapter",
            "StdRandAdapter",
            "ConsoleEffect",
            "FsEffect",
            "ProcessEffect",
            "EnvEffect",
            "RandEffect",
        ] {
            assert!(
                !empty.contains(omitted),
                "empty adapters must omit `{omitted}`"
            );
        }
    }
}
