#![forbid(unsafe_code)]
//! Effect-driven Zone C `sota-wheels` (21/21 world-standard Rust crate) synthesizer.
//!
//! Enforces Gift's 4-Tier Anti-NIH Constitution:
//! - **Tier 0 (Wall 2 TCB)** & **Tier 1 (Zone A `#![no_std]` core / `< 16 KiB` Wasm)** MUST stay
//!   strictly zero-external-dependency.
//! - **Tier 3 (Zone C `host_runtime`)** MUST NOT hand-roll networking, TLS, SQL, gRPC, JWT,
//!   IANA timezone math, or production CBOR; instead it prunes dependencies strictly by the
//!   module's declared static effect rows and injects only the exact audited `sota-wheels` crates
//!   behind `catch_unwind` + `Untrusted<T>::validate` firewalls.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use gift_ir::module::UpqModule;

/// Isolation tier in Gift's 4-tier Anti-NIH dependency quarantine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WheelTier {
    /// Tier 0/1: core/TCB/Wasm boundary (zero external deps by default; optional host bridge).
    Tier1Bridge,
    /// Tier 2: compiler/CLI/LSP/ops tooling crates.
    Tier2Tooling,
    /// Tier 3: Zone C host runtime adapters (`catch_unwind` + `Untrusted<T>::validate` required).
    Tier3ZoneC,
    /// Dev-only property-testing & shrinking crate.
    DevTest,
}

/// Static catalog entry for one of Gift's 21 audited `sota-wheels` crates.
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

/// Canonical 21/21 `sota-wheels` registry matching
/// `docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md` §3.1.
pub const SOTA_WHEELS_REGISTRY: [SotaWheelSpec; 21] = [
    SotaWheelSpec {
        crate_name: "logos",
        version: "0.14",
        features: "",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "lexer",
        trigger_effects: &["CompilerFrontend"],
    },
    SotaWheelSpec {
        crate_name: "rowan",
        version: "0.15",
        features: "",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "cst",
        trigger_effects: &["CompilerFrontend"],
    },
    SotaWheelSpec {
        crate_name: "salsa",
        version: "0.18",
        features: "",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "incremental",
        trigger_effects: &["CompilerFrontend", "Lsp"],
    },
    SotaWheelSpec {
        crate_name: "lsp-server",
        version: "0.7",
        features: "",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "lsp",
        trigger_effects: &["Lsp"],
    },
    SotaWheelSpec {
        crate_name: "lsp-types",
        version: "0.97",
        features: "",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "lsp",
        trigger_effects: &["Lsp"],
    },
    SotaWheelSpec {
        crate_name: "miette",
        version: "7",
        features: "fancy",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "diagnostics",
        trigger_effects: &["Cli"],
    },
    SotaWheelSpec {
        crate_name: "clap",
        version: "4",
        features: "derive",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "cli",
        trigger_effects: &["Cli"],
    },
    SotaWheelSpec {
        crate_name: "toml",
        version: "0.8",
        features: "",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "manifest",
        trigger_effects: &["Pkg", "Config"],
    },
    SotaWheelSpec {
        crate_name: "pubgrub",
        version: "0.2",
        features: "",
        default_features: true,
        tier: WheelTier::Tier2Tooling,
        domain: "pkg-solver",
        trigger_effects: &["Pkg"],
    },
    SotaWheelSpec {
        crate_name: "blake3",
        version: "1.5",
        features: "",
        default_features: true,
        tier: WheelTier::Tier1Bridge,
        domain: "hashing",
        trigger_effects: &["Crypto", "Hash", "Audit"],
    },
    SotaWheelSpec {
        crate_name: "subtle",
        version: "2.6",
        features: "",
        default_features: false,
        tier: WheelTier::Tier1Bridge,
        domain: "constant-time",
        trigger_effects: &["Crypto", "Secret", "Auth"],
    },
    SotaWheelSpec {
        crate_name: "ciborium",
        version: "0.2",
        features: "",
        default_features: true,
        tier: WheelTier::Tier3ZoneC,
        domain: "cbor-wire",
        trigger_effects: &["Codec", "Wire", "Events"],
    },
    SotaWheelSpec {
        crate_name: "rust_decimal",
        version: "1.36",
        features: "",
        default_features: true,
        tier: WheelTier::Tier3ZoneC,
        domain: "finance-decimal",
        trigger_effects: &["Ledger", "Money", "Decimal"],
    },
    SotaWheelSpec {
        crate_name: "jiff",
        version: "0.1",
        features: "",
        default_features: true,
        tier: WheelTier::Tier3ZoneC,
        domain: "timezone-calendar",
        trigger_effects: &["Clock", "Time", "Cron"],
    },
    SotaWheelSpec {
        crate_name: "tokio",
        version: "1",
        features: "rt-multi-thread, macros, sync, time",
        default_features: false,
        tier: WheelTier::Tier3ZoneC,
        domain: "async-runtime",
        trigger_effects: &["Async", "Net", "Http", "Grpc", "Db", "Io"],
    },
    SotaWheelSpec {
        crate_name: "reqwest",
        version: "0.12",
        features: "rustls-tls, json",
        default_features: false,
        tier: WheelTier::Tier3ZoneC,
        domain: "http-client",
        trigger_effects: &["Http", "Net", "Ai"],
    },
    SotaWheelSpec {
        crate_name: "tonic",
        version: "0.12",
        features: "",
        default_features: true,
        tier: WheelTier::Tier3ZoneC,
        domain: "grpc",
        trigger_effects: &["Grpc"],
    },
    SotaWheelSpec {
        crate_name: "sqlx",
        version: "0.8",
        features: "runtime-tokio, postgres",
        default_features: false,
        tier: WheelTier::Tier3ZoneC,
        domain: "sql-postgres",
        trigger_effects: &["Db", "Sql", "Storage"],
    },
    SotaWheelSpec {
        crate_name: "rustls",
        version: "0.23",
        features: "",
        default_features: true,
        tier: WheelTier::Tier3ZoneC,
        domain: "tls",
        trigger_effects: &["Tls", "Http", "Net"],
    },
    SotaWheelSpec {
        crate_name: "jsonwebtoken",
        version: "9",
        features: "",
        default_features: true,
        tier: WheelTier::Tier3ZoneC,
        domain: "jwt-auth",
        trigger_effects: &["Auth", "Jwt"],
    },
    SotaWheelSpec {
        crate_name: "proptest",
        version: "1.5",
        features: "",
        default_features: true,
        tier: WheelTier::DevTest,
        domain: "property-testing",
        trigger_effects: &["Test"],
    },
];

/// Pruned Zone C wheel manifest synthesized from a [`UpqModule`]'s declared effect rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneCWheelPlan {
    pub selected_wheels: Vec<&'static SotaWheelSpec>,
    pub cargo_toml_dependencies: String,
    pub dev_dependencies: String,
}

/// Computes the minimal effect-pruned Zone C `sota-wheels` dependency set for `module`.
///
/// Never injects Tier 3 network/DB/TLS crates unless the module's declared effects
/// explicitly require them (zero bloat, zero Zone A/B contamination).
#[must_use]
pub fn plan_zone_c_wheels(module: &UpqModule) -> ZoneCWheelPlan {
    let mut active_effects: BTreeSet<String> = BTreeSet::new();
    for eff in &module.effect_names {
        active_effects.insert(eff.to_ascii_lowercase());
    }
    // Also inspect function & type names for explicit domain hints (e.g., `Ledger`, `Secret`).
    for ty in &module.types {
        if ty.name.to_ascii_lowercase().contains("ledger") {
            active_effects.insert(String::from("ledger"));
        }
        if ty.name.to_ascii_lowercase().contains("secret") {
            active_effects.insert(String::from("secret"));
        }
    }

    let mut selected = Vec::new();
    let mut deps = String::new();
    let mut dev_deps = String::new();

    for spec in &SOTA_WHEELS_REGISTRY {
        if spec.tier == WheelTier::DevTest {
            let _ = writeln!(dev_deps, "{} = \"{}\"", spec.crate_name, spec.version);
            continue;
        }
        if spec.tier == WheelTier::Tier2Tooling {
            continue;
        }
        let matched = spec
            .trigger_effects
            .iter()
            .any(|trig| active_effects.contains(&trig.to_ascii_lowercase()));
        if matched {
            selected.push(spec);
            format_cargo_dep_line(&mut deps, spec);
        }
    }

    ZoneCWheelPlan {
        selected_wheels: selected,
        cargo_toml_dependencies: deps,
        dev_dependencies: dev_deps,
    }
}

fn format_cargo_dep_line(out: &mut String, spec: &SotaWheelSpec) {
    if spec.features.is_empty() && spec.default_features {
        let _ = writeln!(out, "{} = \"{}\"", spec.crate_name, spec.version);
    } else {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_contains_exact_21_sota_wheels() {
        assert_eq!(SOTA_WHEELS_REGISTRY.len(), 21);
        let unique: BTreeSet<&str> = SOTA_WHEELS_REGISTRY
            .iter()
            .map(|s| s.crate_name)
            .collect();
        assert_eq!(unique.len(), 21);
    }

    #[test]
    fn pure_module_injects_zero_zone_c_wheels() {
        let module = UpqModule::new("pure_math");
        let plan = plan_zone_c_wheels(&module);
        assert!(plan.selected_wheels.is_empty());
        assert!(plan.cargo_toml_dependencies.is_empty());
        assert!(plan.dev_dependencies.contains("proptest"));
    }

    #[test]
    fn effect_pruned_zone_c_injects_exact_audited_wheels() {
        let mut module = UpqModule::new("payment_service");
        module.effect_names.push(String::from("Http"));
        module.effect_names.push(String::from("Db"));
        module.effect_names.push(String::from("Auth"));
        module.effect_names.push(String::from("Clock"));

        let plan = plan_zone_c_wheels(&module);
        let names: BTreeSet<&str> = plan.selected_wheels.iter().map(|w| w.crate_name).collect();
        assert!(names.contains("tokio"));
        assert!(names.contains("reqwest"));
        assert!(names.contains("rustls"));
        assert!(names.contains("sqlx"));
        assert!(names.contains("jsonwebtoken"));
        assert!(names.contains("jiff"));
        assert!(names.contains("subtle"));
        // Unused wheels like `tonic` and `ciborium` MUST be pruned!
        assert!(!names.contains("tonic"));
        assert!(!names.contains("ciborium"));
        // reqwest and sqlx MUST disable default-features (no implicit OpenSSL)
        assert!(plan.cargo_toml_dependencies.contains("default-features = false"));
    }
}
