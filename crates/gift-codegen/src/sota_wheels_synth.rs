#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Effect-driven Zone C vetted industrial Rust crate synthesizer (21/21 core crates)
//! plus the 5 audited Bytecode Alliance Cranelift Tier-2 compiler backend wheels
//! (26 audited wheels total) and the 16 live-wired workspace industrial crates.
//! Enforces Gift's 4-Tier Anti-NIH Constitution: Tier 0/1 stays zero-dep; Tier 2
//! tooling/compiler-backend wheels remain quarantined from Zone C runtime manifests;
//! Tier 3 (Zone C) prunes dependencies strictly by declared static effect rows.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use gift_ir::module::UpqModule;

/// Isolation tier in Gift's 4-tier Anti-NIH dependency quarantine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WheelTier {
    Tier1Bridge,
    Tier2Tooling,
    Tier3ZoneC,
    DevTest,
}

/// Static catalog entry for one of Gift's audited Zone C industrial crates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SotaWheelSpec {
    pub crate_name: &'static str,
    pub version: &'static str,
    pub features: &'static str,
    pub default_features: bool,
    pub tier: WheelTier,
    pub domain: &'static str,
    pub trigger_effects: &'static [&'static str],
}

macro_rules! wheel {
    ($name:expr, $ver:expr, $feat:expr, $def:expr, $tier:ident, $dom:expr, [$($eff:expr),*]) => {
        SotaWheelSpec {
            crate_name: $name,
            version: $ver,
            features: $feat,
            default_features: $def,
            tier: WheelTier::$tier,
            domain: $dom,
            trigger_effects: &[$($eff),*],
        }
    };
}

/// Canonical 21/21 Zone C industrial crate registry matching
/// `docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md` §3.1.
pub const SOTA_WHEELS_REGISTRY: [SotaWheelSpec; 21] = [
    wheel!(
        "logos",
        "0.14",
        "",
        true,
        Tier2Tooling,
        "lexer",
        ["CompilerFrontend"]
    ),
    wheel!(
        "rowan",
        "0.15",
        "",
        true,
        Tier2Tooling,
        "cst",
        ["CompilerFrontend"]
    ),
    wheel!(
        "salsa",
        "0.18",
        "",
        true,
        Tier2Tooling,
        "incremental",
        ["CompilerFrontend", "Lsp"]
    ),
    wheel!("lsp-server", "0.7", "", true, Tier2Tooling, "lsp", ["Lsp"]),
    wheel!("lsp-types", "0.97", "", true, Tier2Tooling, "lsp", ["Lsp"]),
    wheel!(
        "miette",
        "7",
        "fancy",
        true,
        Tier2Tooling,
        "diagnostics",
        ["Cli"]
    ),
    wheel!("clap", "4", "derive", true, Tier2Tooling, "cli", ["Cli"]),
    wheel!(
        "toml",
        "0.8",
        "",
        true,
        Tier2Tooling,
        "manifest",
        ["Pkg", "Config"]
    ),
    wheel!(
        "pubgrub",
        "0.2",
        "",
        true,
        Tier2Tooling,
        "pkg-solver",
        ["Pkg"]
    ),
    wheel!(
        "blake3",
        "1.5",
        "",
        true,
        Tier1Bridge,
        "hashing",
        ["Crypto", "Hash", "Audit"]
    ),
    wheel!(
        "subtle",
        "2.6",
        "",
        false,
        Tier1Bridge,
        "constant-time",
        ["Crypto", "Secret", "Auth"]
    ),
    wheel!(
        "ciborium",
        "0.2",
        "",
        true,
        Tier3ZoneC,
        "cbor-wire",
        ["Codec", "Wire", "Events"]
    ),
    wheel!(
        "rust_decimal",
        "1.36",
        "",
        true,
        Tier3ZoneC,
        "finance-decimal",
        ["Ledger", "Money", "Decimal"]
    ),
    wheel!(
        "jiff",
        "0.1",
        "",
        true,
        Tier3ZoneC,
        "timezone-calendar",
        ["Clock", "Time", "Cron"]
    ),
    wheel!(
        "tokio",
        "1",
        "rt-multi-thread, macros, sync, time",
        false,
        Tier3ZoneC,
        "async-runtime",
        ["Async", "Net", "Http", "Grpc", "Db", "Io"]
    ),
    wheel!(
        "reqwest",
        "0.12",
        "rustls-tls, json",
        false,
        Tier3ZoneC,
        "http-client",
        ["Http", "Net", "Ai"]
    ),
    wheel!("tonic", "0.12", "", true, Tier3ZoneC, "grpc", ["Grpc"]),
    wheel!(
        "sqlx",
        "0.8",
        "runtime-tokio, postgres",
        false,
        Tier3ZoneC,
        "sql-postgres",
        ["Db", "Sql", "Storage"]
    ),
    wheel!(
        "rustls",
        "0.23",
        "",
        true,
        Tier3ZoneC,
        "tls",
        ["Tls", "Http", "Net"]
    ),
    wheel!(
        "jsonwebtoken",
        "9",
        "",
        true,
        Tier3ZoneC,
        "jwt-auth",
        ["Auth", "Jwt"]
    ),
    wheel!(
        "proptest",
        "1.5",
        "",
        true,
        DevTest,
        "property-testing",
        ["Test"]
    ),
];

/// Optional Tier-2 Bytecode Alliance Cranelift industrial compiler backend wheels
/// gated behind the explicit `CompilerBackend` effect/category.
pub const COMPILER_BACKEND_WHEELS: [SotaWheelSpec; 5] = [
    wheel!(
        "cranelift-codegen",
        "0.116",
        "",
        true,
        Tier2Tooling,
        "compiler-backend-codegen",
        ["CompilerBackend"]
    ),
    wheel!(
        "cranelift-frontend",
        "0.116",
        "",
        true,
        Tier2Tooling,
        "compiler-backend-frontend",
        ["CompilerBackend"]
    ),
    wheel!(
        "cranelift-module",
        "0.116",
        "",
        true,
        Tier2Tooling,
        "compiler-backend-module",
        ["CompilerBackend"]
    ),
    wheel!(
        "cranelift-object",
        "0.116",
        "",
        true,
        Tier2Tooling,
        "compiler-backend-object",
        ["CompilerBackend"]
    ),
    wheel!(
        "target-lexicon",
        "0.13",
        "",
        true,
        Tier2Tooling,
        "compiler-backend-target",
        ["CompilerBackend"]
    ),
];

/// Registry of all 16 live-wired industrial crates currently integrated in the
/// Gift workspace (`(crate_name, workspace_crate, tier_and_role)`).
/// Every entry is strictly quarantined outside Wall 2 TCB (`gift-tcb-core`,
/// `gift-verifier`, and `tcb/gift-mk-*`).
pub const LIVE_WORKSPACE_WHEELS: &[(&str, &str, &str)] = &[
    (
        "cranelift-codegen",
        "gift-codegen",
        "Tier2Tooling: Cranelift IR code generation & machine ISA lowering (feature: cranelift-backend)",
    ),
    (
        "cranelift-frontend",
        "gift-codegen",
        "Tier2Tooling: SSA function builder frontend for Cranelift IR (feature: cranelift-backend)",
    ),
    (
        "cranelift-module",
        "gift-codegen",
        "Tier2Tooling: Cranelift module linkage & symbol management (feature: cranelift-backend)",
    ),
    (
        "cranelift-object",
        "gift-codegen",
        "Tier2Tooling: Native ELF/Mach-O/COFF object emission via Cranelift (feature: cranelift-backend)",
    ),
    (
        "target-lexicon",
        "gift-codegen",
        "Tier2Tooling: Target triple parsing & ABI/ISA identification (feature: cranelift-backend)",
    ),
    (
        "object",
        "gift-codegen",
        "Tier2Tooling: Object file inspection & symbol/section verification (feature: cranelift-backend)",
    ),
    (
        "wasm-encoder",
        "gift-codegen",
        "Tier2Tooling: Spec-compliant WebAssembly binary module encoding (feature: wasm-wheels)",
    ),
    (
        "wasmparser",
        "gift-codegen",
        "Tier2Tooling: WebAssembly binary decoding & validation (feature: wasm-wheels)",
    ),
    (
        "egg",
        "gift-ir",
        "Tier2Tooling: Equality saturation e-graph optimization pass (feature: industrial-wheels)",
    ),
    (
        "blake3",
        "gift-ir",
        "Tier1Bridge: BLAKE3 cryptographic hashing for IR & audit digests (feature: industrial-wheels)",
    ),
    (
        "serde",
        "gift-lsp, gift-ops-core",
        "Tier2Tooling: Derive-based structured serialization for LSP & ops manifests (features: industrial-lsp, industrial-ops)",
    ),
    (
        "serde_json",
        "gift-lsp",
        "Tier2Tooling: JSON-RPC wire serialization for Language Server Protocol (feature: industrial-lsp)",
    ),
    (
        "lsp-types",
        "gift-lsp",
        "Tier2Tooling: Canonical LSP protocol data structures & capabilities (feature: industrial-lsp)",
    ),
    (
        "toml",
        "gift-ops-core",
        "Tier2Tooling: TOML manifest parsing & serialization for gift-ops (feature: industrial-ops)",
    ),
    (
        "clap",
        "giftc",
        "Tier2Tooling: Derive-based CLI argument parsing for giftc (feature: industrial-cli)",
    ),
    (
        "miette",
        "giftc",
        "Tier2Tooling: Fancy diagnostic rendering & source-span reporting for giftc (feature: industrial-cli)",
    ),
];

/// Total count of audited wheels across the 21 runtime/tooling registry and 5 Cranelift backend wheels.
pub const AUDITED_WHEELS_TOTAL: usize = SOTA_WHEELS_REGISTRY.len() + COMPILER_BACKEND_WHEELS.len();

/// Iterates over all 26 audited crates (21 core Zone C crates + 5 Cranelift compiler backend crates).
pub fn all_audited_wheels() -> impl Iterator<Item = &'static SotaWheelSpec> {
    SOTA_WHEELS_REGISTRY
        .iter()
        .chain(COMPILER_BACKEND_WHEELS.iter())
}

/// Pruned Zone C wheel manifest synthesized from a [`UpqModule`]'s declared effect rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneCWheelPlan {
    pub selected_wheels: Vec<&'static SotaWheelSpec>,
    pub cargo_toml_dependencies: String,
    pub dev_dependencies: String,
}

/// Computes the minimal effect-pruned Zone C industrial dependency set for `module`.
#[must_use]
pub fn plan_zone_c_wheels(module: &UpqModule) -> ZoneCWheelPlan {
    let mut active_effects: BTreeSet<String> = module
        .effect_names
        .iter()
        .map(|e| e.to_ascii_lowercase())
        .collect();
    for ty in &module.types {
        let lower = ty.name.to_ascii_lowercase();
        for hint in ["ledger", "secret"] {
            if lower.contains(hint) {
                active_effects.insert(String::from(hint));
            }
        }
    }

    let (mut selected, mut deps, mut dev_deps) = (Vec::new(), String::new(), String::new());
    for spec in &SOTA_WHEELS_REGISTRY {
        match spec.tier {
            WheelTier::DevTest => {
                let _ = writeln!(dev_deps, "{} = \"{}\"", spec.crate_name, spec.version);
            }
            WheelTier::Tier2Tooling => {}
            WheelTier::Tier1Bridge | WheelTier::Tier3ZoneC => {
                if spec
                    .trigger_effects
                    .iter()
                    .any(|t| active_effects.contains(&t.to_ascii_lowercase()))
                {
                    selected.push(spec);
                    format_cargo_dep_line(&mut deps, spec);
                }
            }
        }
    }

    ZoneCWheelPlan {
        selected_wheels: selected,
        cargo_toml_dependencies: deps,
        dev_dependencies: dev_deps,
    }
}

/// Computes the optional Tier-2 Cranelift compiler backend wheel set when `module`
/// declares the `CompilerBackend` effect.
#[must_use]
pub fn plan_compiler_backend_wheels(module: &UpqModule) -> ZoneCWheelPlan {
    let active_effects: BTreeSet<String> = module
        .effect_names
        .iter()
        .map(|e| e.to_ascii_lowercase())
        .collect();

    let (mut selected, mut deps) = (Vec::new(), String::new());
    for spec in &COMPILER_BACKEND_WHEELS {
        if spec
            .trigger_effects
            .iter()
            .any(|t| active_effects.contains(&t.to_ascii_lowercase()))
        {
            selected.push(spec);
            format_cargo_dep_line(&mut deps, spec);
        }
    }

    ZoneCWheelPlan {
        selected_wheels: selected,
        cargo_toml_dependencies: deps,
        dev_dependencies: String::new(),
    }
}

fn format_cargo_dep_line(out: &mut String, spec: &SotaWheelSpec) {
    if spec.features.is_empty() && spec.default_features {
        let _ = writeln!(out, "{} = \"{}\"", spec.crate_name, spec.version);
        return;
    }
    let feats: Vec<String> = spec
        .features
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("\"{s}\""))
        .collect();
    let mut parts = vec![format!("version = \"{}\"", spec.version)];
    if !spec.default_features {
        parts.push(String::from("default-features = false"));
    }
    if !feats.is_empty() {
        parts.push(format!("features = [{}]", feats.join(", ")));
    }
    let _ = writeln!(out, "{} = {{ {} }}", spec.crate_name, parts.join(", "));
}

#[cfg(test)]
#[path = "sota_wheels_synth_tests.rs"]
mod tests;
