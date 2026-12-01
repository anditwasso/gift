#![forbid(unsafe_code)]
//! Effect-driven Zone C `sota-wheels` (21/21 world-standard Rust crate) synthesizer
//! plus the 5 audited Bytecode Alliance Cranelift Tier-2 compiler backend wheels
//! (26 audited wheels total).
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

/// Static catalog entry for one of Gift's audited `sota-wheels` crates.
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

/// Canonical 21/21 `sota-wheels` registry matching
/// `docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md` §3.1.
pub const SOTA_WHEELS_REGISTRY: [SotaWheelSpec; 21] = [
    wheel!("logos", "0.14", "", true, Tier2Tooling, "lexer", ["CompilerFrontend"]),
    wheel!("rowan", "0.15", "", true, Tier2Tooling, "cst", ["CompilerFrontend"]),
    wheel!("salsa", "0.18", "", true, Tier2Tooling, "incremental", ["CompilerFrontend", "Lsp"]),
    wheel!("lsp-server", "0.7", "", true, Tier2Tooling, "lsp", ["Lsp"]),
    wheel!("lsp-types", "0.97", "", true, Tier2Tooling, "lsp", ["Lsp"]),
    wheel!("miette", "7", "fancy", true, Tier2Tooling, "diagnostics", ["Cli"]),
    wheel!("clap", "4", "derive", true, Tier2Tooling, "cli", ["Cli"]),
    wheel!("toml", "0.8", "", true, Tier2Tooling, "manifest", ["Pkg", "Config"]),
    wheel!("pubgrub", "0.2", "", true, Tier2Tooling, "pkg-solver", ["Pkg"]),
    wheel!("blake3", "1.5", "", true, Tier1Bridge, "hashing", ["Crypto", "Hash", "Audit"]),
    wheel!("subtle", "2.6", "", false, Tier1Bridge, "constant-time", ["Crypto", "Secret", "Auth"]),
    wheel!("ciborium", "0.2", "", true, Tier3ZoneC, "cbor-wire", ["Codec", "Wire", "Events"]),
    wheel!("rust_decimal", "1.36", "", true, Tier3ZoneC, "finance-decimal", ["Ledger", "Money", "Decimal"]),
    wheel!("jiff", "0.1", "", true, Tier3ZoneC, "timezone-calendar", ["Clock", "Time", "Cron"]),
    wheel!("tokio", "1", "rt-multi-thread, macros, sync, time", false, Tier3ZoneC, "async-runtime", ["Async", "Net", "Http", "Grpc", "Db", "Io"]),
    wheel!("reqwest", "0.12", "rustls-tls, json", false, Tier3ZoneC, "http-client", ["Http", "Net", "Ai"]),
    wheel!("tonic", "0.12", "", true, Tier3ZoneC, "grpc", ["Grpc"]),
    wheel!("sqlx", "0.8", "runtime-tokio, postgres", false, Tier3ZoneC, "sql-postgres", ["Db", "Sql", "Storage"]),
    wheel!("rustls", "0.23", "", true, Tier3ZoneC, "tls", ["Tls", "Http", "Net"]),
    wheel!("jsonwebtoken", "9", "", true, Tier3ZoneC, "jwt-auth", ["Auth", "Jwt"]),
    wheel!("proptest", "1.5", "", true, DevTest, "property-testing", ["Test"]),
];

/// Optional Tier-2 Bytecode Alliance Cranelift industrial compiler backend wheels
/// gated behind the explicit `CompilerBackend` effect/category.
pub const COMPILER_BACKEND_WHEELS: [SotaWheelSpec; 5] = [
    wheel!("cranelift-codegen", "0.116", "", true, Tier2Tooling, "compiler-backend-codegen", ["CompilerBackend"]),
    wheel!("cranelift-frontend", "0.116", "", true, Tier2Tooling, "compiler-backend-frontend", ["CompilerBackend"]),
    wheel!("cranelift-module", "0.116", "", true, Tier2Tooling, "compiler-backend-module", ["CompilerBackend"]),
    wheel!("cranelift-object", "0.116", "", true, Tier2Tooling, "compiler-backend-object", ["CompilerBackend"]),
    wheel!("target-lexicon", "0.13", "", true, Tier2Tooling, "compiler-backend-target", ["CompilerBackend"]),
];

/// Total count of audited wheels across the 21 runtime/tooling registry and 5 Cranelift backend wheels.
pub const AUDITED_WHEELS_TOTAL: usize =
    SOTA_WHEELS_REGISTRY.len() + COMPILER_BACKEND_WHEELS.len();

/// Iterates over all 26 audited wheels (21 core `sota-wheels` + 5 Cranelift compiler backend wheels).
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

/// Computes the minimal effect-pruned Zone C `sota-wheels` dependency set for `module`.
#[must_use]
pub fn plan_zone_c_wheels(module: &UpqModule) -> ZoneCWheelPlan {
    let mut active_effects: BTreeSet<String> =
        module.effect_names.iter().map(|e| e.to_ascii_lowercase()).collect();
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
    let active_effects: BTreeSet<String> =
        module.effect_names.iter().map(|e| e.to_ascii_lowercase()).collect();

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
mod tests {
    use super::*;

    #[test]
    fn registry_contains_exact_21_sota_wheels() {
        assert_eq!(SOTA_WHEELS_REGISTRY.len(), 21);
        let unique: BTreeSet<&str> = SOTA_WHEELS_REGISTRY.iter().map(|s| s.crate_name).collect();
        assert_eq!(unique.len(), 21);
    }

    #[test]
    fn pure_module_injects_zero_zone_c_wheels() {
        let plan = plan_zone_c_wheels(&UpqModule::new("pure_math"));
        assert!(plan.selected_wheels.is_empty());
        assert!(plan.cargo_toml_dependencies.is_empty());
        assert!(plan.dev_dependencies.contains("proptest"));
    }

    #[test]
    fn effect_pruned_zone_c_injects_exact_audited_wheels() {
        let mut module = UpqModule::new("payment_service");
        module.effect_names.extend(["Http", "Db", "Auth", "Clock"].map(String::from));
        let plan = plan_zone_c_wheels(&module);
        let names: BTreeSet<&str> = plan.selected_wheels.iter().map(|w| w.crate_name).collect();
        for req in ["tokio", "reqwest", "rustls", "sqlx", "jsonwebtoken", "jiff", "subtle"] {
            assert!(names.contains(req));
        }
        assert!(!names.contains("tonic"));
        assert!(!names.contains("ciborium"));
        assert!(plan.cargo_toml_dependencies.contains("default-features = false"));
    }

    #[test]
    fn compiler_backend_catalog_contains_5_cranelift_wheels_and_26_total() {
        assert_eq!(COMPILER_BACKEND_WHEELS.len(), 5);
        assert_eq!(AUDITED_WHEELS_TOTAL, 26);

        let backend_names: Vec<&str> = COMPILER_BACKEND_WHEELS.iter().map(|s| s.crate_name).collect();
        for expected in [
            "cranelift-codegen",
            "cranelift-frontend",
            "cranelift-module",
            "cranelift-object",
            "target-lexicon",
        ] {
            assert!(backend_names.contains(&expected));
        }

        for spec in &COMPILER_BACKEND_WHEELS {
            assert_eq!(spec.tier, WheelTier::Tier2Tooling);
            assert!(spec.trigger_effects.contains(&"CompilerBackend"));
        }

        let all_unique: BTreeSet<&str> = all_audited_wheels().map(|s| s.crate_name).collect();
        assert_eq!(all_unique.len(), 26);
    }

    #[test]
    fn compiler_backend_wheels_stay_quarantined_from_zone_c() {
        let pure_plan = plan_compiler_backend_wheels(&UpqModule::new("pure_math"));
        assert!(pure_plan.selected_wheels.is_empty());
        assert!(pure_plan.cargo_toml_dependencies.is_empty());

        let mut backend_mod = UpqModule::new("gift_cranelift_jit");
        backend_mod.effect_names.push(String::from("CompilerBackend"));

        let zone_c = plan_zone_c_wheels(&backend_mod);
        assert!(zone_c.selected_wheels.is_empty());
        assert!(zone_c.cargo_toml_dependencies.is_empty());

        let backend_plan = plan_compiler_backend_wheels(&backend_mod);
        assert_eq!(backend_plan.selected_wheels.len(), 5);
        for expected in [
            "cranelift-codegen",
            "cranelift-frontend",
            "cranelift-module",
            "cranelift-object",
            "target-lexicon",
        ] {
            assert!(backend_plan.cargo_toml_dependencies.contains(expected));
        }
    }
}
