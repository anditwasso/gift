// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sota_wheels_synth`.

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
    module
        .effect_names
        .extend(["Http", "Db", "Auth", "Clock"].map(String::from));
    let plan = plan_zone_c_wheels(&module);
    let names: BTreeSet<&str> = plan.selected_wheels.iter().map(|w| w.crate_name).collect();
    for req in [
        "tokio",
        "reqwest",
        "rustls",
        "sqlx",
        "jsonwebtoken",
        "jiff",
        "subtle",
    ] {
        assert!(names.contains(req));
    }
    assert!(!names.contains("tonic"));
    assert!(!names.contains("ciborium"));
    assert!(
        plan.cargo_toml_dependencies
            .contains("default-features = false")
    );
}

#[test]
fn compiler_backend_catalog_contains_5_cranelift_wheels_and_26_total() {
    assert_eq!(COMPILER_BACKEND_WHEELS.len(), 5);
    assert_eq!(AUDITED_WHEELS_TOTAL, 26);

    let backend_names: Vec<&str> = COMPILER_BACKEND_WHEELS
        .iter()
        .map(|s| s.crate_name)
        .collect();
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
    backend_mod
        .effect_names
        .push(String::from("CompilerBackend"));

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

#[test]
fn live_workspace_wheels_registry_is_complete_and_quarantined_from_wall2_tcb() {
    assert_eq!(LIVE_WORKSPACE_WHEELS.len(), 16);

    let names: Vec<&str> = LIVE_WORKSPACE_WHEELS
        .iter()
        .map(|&(name, _, _)| name)
        .collect();
    let unique: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(unique.len(), 16);

    for expected in [
        "cranelift-codegen",
        "cranelift-frontend",
        "cranelift-module",
        "cranelift-object",
        "target-lexicon",
        "object",
        "wasm-encoder",
        "wasmparser",
        "egg",
        "blake3",
        "serde",
        "serde_json",
        "lsp-types",
        "toml",
        "clap",
        "miette",
    ] {
        assert!(
            names.contains(&expected),
            "missing live workspace wheel: {expected}"
        );
    }

    let forbidden_tcb = ["gift-tcb-core", "gift-verifier", "gift-verdict-mux"];
    let allowed_hosts = [
        "gift-codegen",
        "gift-ir",
        "gift-lsp",
        "gift-ops-core",
        "giftc",
    ];

    for &(wheel_crate, workspace_crate, tier_role) in LIVE_WORKSPACE_WHEELS {
        assert!(!wheel_crate.is_empty());
        assert!(!workspace_crate.is_empty());
        assert!(
            tier_role.starts_with("Tier1Bridge:") || tier_role.starts_with("Tier2Tooling:"),
            "unexpected tier prefix for {wheel_crate}: {tier_role}"
        );

        for host in workspace_crate.split(',').map(str::trim) {
            assert!(
                !forbidden_tcb.contains(&host) && !host.starts_with("gift-mk-"),
                "live workspace wheel {wheel_crate} must not touch Wall 2 TCB crate {host}"
            );
            assert!(
                allowed_hosts.contains(&host),
                "unexpected host workspace crate {host} for {wheel_crate}"
            );
        }
    }
}
