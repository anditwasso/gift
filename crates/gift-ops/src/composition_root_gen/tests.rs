//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use std::collections::BTreeSet;

#[test]
fn default_wheels_table_has_exactly_58_unique_capabilities() {
    assert_eq!(ONE_BEST_DEFAULT_WHEELS.len(), 58);

    let mut seen = BTreeSet::new();
    for spec in &ONE_BEST_DEFAULT_WHEELS {
        assert!(
            spec.capability.starts_with("std."),
            "capability must start with std.: {}",
            spec.capability
        );
        assert!(
            seen.insert(spec.capability),
            "duplicate capability in ONE_BEST_DEFAULT_WHEELS: {}",
            spec.capability
        );
        assert!(!spec.crate_name.is_empty());
        assert!(!spec.crate_version.is_empty());
        assert!(!spec.adapter_type.is_empty());
    }

    // Verify key authoritative mappings from SPEC-M6.
    assert_eq!(
        lookup_default_wheel("std.http").unwrap().crate_name,
        "reqwest"
    );
    assert_eq!(lookup_default_wheel("std.db").unwrap().crate_name, "sqlx");
    assert_eq!(lookup_default_wheel("std.time").unwrap().crate_name, "jiff");
    assert_eq!(
        lookup_default_wheel("std.decimal").unwrap().crate_name,
        "rust_decimal"
    );
    assert_eq!(
        lookup_default_wheel("std.crypto").unwrap().crate_name,
        "blake3"
    );
    assert_eq!(
        lookup_default_wheel("std.codec").unwrap().crate_name,
        "ciborium"
    );
}

#[test]
fn coherence_rejects_missing_binding() {
    let mut manifest = GiftManifest::new("orders-svc", "0.1.0", TargetProfile::Server);
    assert!(manifest.bind_default("std.http"));

    let required = vec![
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
    ];

    let errs = verify_port_coherence(&manifest, &required).unwrap_err();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].code(), ERR_M6_MISSING_BINDING);
    assert!(matches!(
        &errs[0],
        CoherenceError::MissingBinding { port_name, .. } if port_name == "std.db"
    ));
}

#[test]
fn coherence_rejects_duplicate_bindings_and_duplicate_requirements() {
    let mut manifest = GiftManifest::new("dup-svc", "0.1.0", TargetProfile::Server);
    let b1 = PortBinding::from_default_wheel("std.http").unwrap();
    let b2 = PortBinding::from_default_wheel("std.http").unwrap();
    manifest.bind_port("http_primary", b1);
    manifest.bind_port("http_secondary", b2);

    let required = vec![
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
    ];

    let errs = verify_port_coherence(&manifest, &required).unwrap_err();
    assert!(errs.iter().any(|e| e.code() == ERR_M6_DUPLICATE_BINDING));
    assert!(
        errs.iter()
            .any(|e| e.code() == ERR_M6_DUPLICATE_REQUIRED_PORT)
    );
}

#[test]
fn coherence_rejects_illegal_cross_zone_escalation_and_spoofing() {
    // Case 1: ZoneA caller trying to bind ZoneC std.db.
    let mut manifest = GiftManifest::new("zone-check", "0.1.0", TargetProfile::Server);
    assert!(manifest.bind_default("std.db"));

    let required = vec![RequiredPort::new("std.db", "std.db", PortZone::ZoneA)];
    let errs = verify_port_coherence(&manifest, &required).unwrap_err();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].code(), ERR_M6_CROSS_ZONE_VIOLATION);

    // Case 2: Spoofing std.http binding zone down to ZoneA.
    let mut spoofed_manifest = GiftManifest::new("spoof-check", "0.1.0", TargetProfile::Server);
    let mut http_binding = PortBinding::from_default_wheel("std.http").unwrap();
    http_binding.zone = PortZone::ZoneA;
    spoofed_manifest.bind_port("std.http", http_binding);

    let required_zone_c = vec![RequiredPort::new("std.http", "std.http", PortZone::ZoneC)];
    let spoof_errs = verify_port_coherence(&spoofed_manifest, &required_zone_c).unwrap_err();
    assert_eq!(spoof_errs.len(), 1);
    assert_eq!(spoof_errs[0].code(), ERR_M6_CROSS_ZONE_VIOLATION);
}

#[test]
fn coherence_rejects_embedded_incompatible_std_wheel() {
    let mut manifest = GiftManifest::new("mcu-node", "0.1.0", TargetProfile::Embedded);
    assert!(manifest.bind_default("std.db"));

    let required = vec![RequiredPort::new("std.db", "std.db", PortZone::ZoneC)];
    let errs = verify_port_coherence(&manifest, &required).unwrap_err();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].code(), ERR_M6_PROFILE_INCOMPATIBLE);
}

#[test]
fn generate_server_workspace_is_deterministic_and_pruned() {
    let mut manifest = GiftManifest::new("payments-core", "1.2.3", TargetProfile::Server);
    assert!(manifest.bind_default("std.http"));
    assert!(manifest.bind_default("std.db"));
    assert!(manifest.bind_default("std.decimal"));
    // Unused binding should be pruned from generated Cargo.toml.
    assert!(manifest.bind_default("std.search"));

    let required = vec![
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
        RequiredPort::new("std.decimal", "std.decimal", PortZone::ZoneA),
    ];

    let root_a = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
    let root_b = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
    assert_eq!(root_a, root_b);
    assert_eq!(root_a.cargo_toml_path, HIDDEN_CARGO_TOML_PATH);
    assert_eq!(root_a.host_bind_path, HIDDEN_HOST_BIND_PATH);
    assert!(root_a.cargo_toml.contains("reqwest = { version = \"0.12\""));
    assert!(root_a.cargo_toml.contains("sqlx = { version = \"0.8\""));
    assert!(
        root_a
            .cargo_toml
            .contains("rust_decimal = { version = \"1.36\"")
    );
    assert!(!root_a.cargo_toml.contains("tantivy"));
    assert!(
        root_a
            .host_bind_rs
            .contains("pub struct ReqwestHttpAdapter")
    );
    assert!(root_a.host_bind_rs.contains("pub struct SqlxDbAdapter"));
    assert!(
        root_a.host_bind_rs.contains("pub fn bind_all")
            || root_a.host_bind_rs.contains("pub const fn bind_all")
    );
    assert!(!root_a.host_bind_rs.contains("SimHostAdapter"));
    assert_eq!(root_a.content_blake3.len(), 64);
}

#[test]
fn generate_dst_workspace_switches_all_ports_to_sim_host_adapter() {
    let mut manifest = GiftManifest::new("payments-dst", "0.1.0", TargetProfile::Dst);
    assert!(manifest.bind_default("std.http"));
    assert!(manifest.bind_default("std.db"));
    assert!(manifest.bind_default("std.time"));

    let required = vec![
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
        RequiredPort::new("std.time", "std.time", PortZone::ZoneB),
    ];

    let build_root = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
    assert_eq!(build_root.profile, TargetProfile::Dst);
    assert!(build_root.cargo_toml.contains(SIM_HOST_RUNTIME_CRATE));
    assert!(!build_root.cargo_toml.contains("reqwest"));
    assert!(!build_root.cargo_toml.contains("sqlx"));
    assert!(
        build_root
            .host_bind_rs
            .contains("pub struct SimHostAdapter")
    );
    assert!(
        build_root
            .host_bind_rs
            .contains("pub const fn bind_deterministic(seed: u64) -> Self")
    );
    assert!(
        build_root
            .host_bind_rs
            .contains("(\"std.http\", \"std.http\", \"SimHostAdapter\")")
    );
    assert!(
        build_root
            .host_bind_rs
            .contains("(\"std.db\", \"std.db\", \"SimHostAdapter\")")
    );
}

#[test]
fn generate_embedded_and_wasm_profiles_emit_expected_headers() {
    let mut embedded = GiftManifest::new("sensor-fw", "0.1.0", TargetProfile::Embedded);
    assert!(embedded.bind_default("std.crypto"));
    assert!(embedded.bind_default("std.mem"));

    let req_emb = vec![
        RequiredPort::new("std.crypto", "std.crypto", PortZone::ZoneA),
        RequiredPort::new("std.mem", "std.mem", PortZone::ZoneA),
    ];
    let emb_root = generate_hidden_cargo_workspace(&embedded, &req_emb).unwrap();
    assert!(emb_root.host_bind_rs.contains("#![no_std]"));
    assert!(emb_root.cargo_toml.contains("panic = \"abort\""));

    let mut wasm = GiftManifest::new("client-validator", "0.1.0", TargetProfile::Wasm);
    assert!(wasm.bind_default("std.codec"));
    let req_wasm = vec![RequiredPort::new("std.codec", "std.codec", PortZone::ZoneB)];
    let wasm_root = generate_hidden_cargo_workspace(&wasm, &req_wasm).unwrap();
    assert!(wasm_root.cargo_toml.contains("lto = \"fat\""));
    assert!(wasm_root.cargo_toml.contains("strip = \"symbols\""));
}

#[test]
fn manifest_json_roundtrip_preserves_order_and_fields() {
    let mut manifest = GiftManifest::new("roundtrip-app", "0.2.0", TargetProfile::Server);
    assert!(manifest.bind_default("std.time"));
    assert!(manifest.bind_default("std.crypto"));

    let json = serde_json::to_string(&manifest).unwrap();
    let decoded: GiftManifest = serde_json::from_str(&json).unwrap();
    assert_eq!(manifest, decoded);
}

#[test]
fn emitted_host_bind_includes_trait_health_config_and_graceful_shutdown() {
    let mut manifest = GiftManifest::new("ledger-api", "1.0.0", TargetProfile::Server);
    assert!(manifest.bind_default("std.http"));
    assert!(manifest.bind_default("std.db"));
    assert!(manifest.bind_default("std.decimal"));

    let required = vec![
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
        RequiredPort::new("std.decimal", "std.decimal", PortZone::ZoneA),
    ];

    let root = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
    let src = &root.host_bind_rs;

    // Trait definition with all required methods.
    assert!(src.contains("pub trait HostPortAdapter"));
    assert!(src.contains("fn port_name(&self) -> &'static str;"));
    assert!(src.contains("fn capability(&self) -> &'static str;"));
    assert!(src.contains("fn health_check(&self) -> Result<(), &'static str>;"));
    assert!(src.contains("fn timeout_ms(&self) -> u64;"));
    assert!(src.contains("fn max_retries(&self) -> u8;"));
    assert!(src.contains("fn begin_drain(&mut self);"));

    // Adapter trait implementations and deterministic config fields.
    assert!(src.contains("impl HostPortAdapter for ReqwestHttpAdapter"));
    assert!(src.contains("impl HostPortAdapter for SqlxDbAdapter"));
    assert!(src.contains("impl HostPortAdapter for RustDecimalAdapter"));
    assert!(src.contains("pub timeout_ms: u64,"));
    assert!(src.contains("pub max_retries: u8,"));
    assert!(src.contains("pub draining: bool,"));
    assert!(src.contains("pub endpoint_env_var: &'static str,"));
    assert!(src.contains("timeout_ms: 10000, max_retries: 3, draining: false, endpoint_env_var: \"GIFT_PORT_STD_HTTP_ENDPOINT\""));
    assert!(src.contains("timeout_ms: 5000, max_retries: 3, draining: false, endpoint_env_var: \"GIFT_PORT_STD_DB_ENDPOINT\""));
    assert!(src.contains("timeout_ms: 0, max_retries: 0, draining: false, endpoint_env_var: \"GIFT_PORT_STD_DECIMAL_ENDPOINT\""));

    // CompositionRoot coordinator alias, health_summary(), and graceful_shutdown().
    assert!(src.contains("pub type CompositionRoot = HostCompositionRoot;"));
    assert!(src.contains("pub fn health_summary(&self) -> HealthSummary"));
    assert!(src.contains("pub fn graceful_shutdown(&mut self) -> ShutdownReport"));
    assert!(src.contains("HostPortAdapter::health_check(&self.std_http)"));
    assert!(src.contains("HostPortAdapter::begin_drain(&mut self.std_db)"));
}

#[test]
fn emitted_dst_and_embedded_host_bind_wire_trait_and_no_std_shutdown() {
    let mut dst_manifest = GiftManifest::new("sim-node", "0.1.0", TargetProfile::Dst);
    assert!(dst_manifest.bind_default("std.http"));
    let dst_req = vec![RequiredPort::new("std.http", "std.http", PortZone::ZoneC)];
    let dst_root = generate_hidden_cargo_workspace(&dst_manifest, &dst_req).unwrap();
    assert!(
        dst_root
            .host_bind_rs
            .contains("impl HostPortAdapter for SimHostAdapter")
    );
    assert!(
        dst_root
            .host_bind_rs
            .contains("pub fn health_summary(&self) -> HealthSummary")
    );
    assert!(
        dst_root
            .host_bind_rs
            .contains("pub fn graceful_shutdown(&mut self) -> ShutdownReport")
    );
    assert!(
        dst_root
            .host_bind_rs
            .contains("GIFT_PORT_STD_HTTP_ENDPOINT")
    );

    let mut emb_manifest = GiftManifest::new("mcu-node", "0.1.0", TargetProfile::Embedded);
    assert!(emb_manifest.bind_default("std.crypto"));
    let emb_req = vec![RequiredPort::new(
        "std.crypto",
        "std.crypto",
        PortZone::ZoneA,
    )];
    let emb_root = generate_hidden_cargo_workspace(&emb_manifest, &emb_req).unwrap();
    assert!(emb_root.host_bind_rs.contains("#![no_std]"));
    assert!(emb_root.host_bind_rs.contains("pub trait HostPortAdapter"));
    assert!(
        emb_root
            .host_bind_rs
            .contains("pub fn health_summary(&self) -> HealthSummary")
    );
    assert!(
        emb_root
            .host_bind_rs
            .contains("pub fn graceful_shutdown(&mut self) -> ShutdownReport")
    );
    assert!(!emb_root.host_bind_rs.contains("std::"));
}

#[test]
fn default_wheels_align_100_percent_with_canonical_58_std_modules() {
    const EXPECTED_58_STD_MODULES: [&str; 58] = [
        "std.ai",
        "std.analytics",
        "std.auth",
        "std.bytes",
        "std.cdc",
        "std.cloudevents",
        "std.codec",
        "std.collections",
        "std.console",
        "std.core",
        "std.cps",
        "std.cron",
        "std.crypto",
        "std.csv",
        "std.datetime",
        "std.db",
        "std.decimal",
        "std.encoding",
        "std.env",
        "std.events",
        "std.ffi",
        "std.float",
        "std.fs",
        "std.http",
        "std.http_link",
        "std.interval",
        "std.json",
        "std.json_patch",
        "std.math",
        "std.mem",
        "std.money",
        "std.net",
        "std.observe",
        "std.path",
        "std.problem",
        "std.process",
        "std.rand",
        "std.rational",
        "std.reconcile",
        "std.regex",
        "std.saga",
        "std.search",
        "std.security",
        "std.semver",
        "std.simd",
        "std.stream",
        "std.sync",
        "std.task",
        "std.test",
        "std.text",
        "std.time",
        "std.trace",
        "std.ui",
        "std.ulid",
        "std.unicode_guard",
        "std.units",
        "std.uri",
        "std.uuid",
    ];

    for module in EXPECTED_58_STD_MODULES {
        assert!(
            lookup_default_wheel(module).is_some(),
            "canonical std module `{module}` missing from ONE_BEST_DEFAULT_WHEELS"
        );
    }

    assert_eq!(
        lookup_default_wheel("std.datetime").map(|w| w.crate_name),
        Some("jiff")
    );
    assert_eq!(
        lookup_default_wheel("std.csv").map(|w| w.crate_name),
        Some("csv")
    );
    assert_eq!(
        lookup_default_wheel("std.json").map(|w| w.crate_name),
        Some("serde_json")
    );
    assert_eq!(
        lookup_default_wheel("std.regex").map(|w| w.crate_name),
        Some("regex-automata")
    );
    assert_eq!(
        lookup_default_wheel("std.unicode_guard").map(|w| w.required_zone),
        Some(PortZone::ZoneA)
    );

    for drifted in [
        "std.bounded",
        "std.http_server",
        "std.grpc",
        "std.tls",
        "std.io",
        "std.cache",
        "std.ledger",
        "std.governance",
        "std.flags",
        "std.obs",
    ] {
        assert!(
            lookup_default_wheel(drifted).is_none(),
            "drifted non-existent module `{drifted}` must not exist in ONE_BEST_DEFAULT_WHEELS"
        );
    }
}

#[test]
fn emitted_server_host_bind_reads_env_vars_and_implements_port_traits() {
    let mut manifest = GiftManifest::new("ledger-host", "1.0.0", TargetProfile::Server);
    assert!(manifest.bind_default("std.http"));
    assert!(manifest.bind_default("std.db"));
    assert!(manifest.bind_default("std.time"));

    let required = vec![
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
        RequiredPort::new("std.time", "std.time", PortZone::ZoneB),
    ];

    let root = generate_hidden_cargo_workspace(&manifest, &required).unwrap();
    let src = &root.host_bind_rs;

    assert!(src.contains("std::env::var(\"GIFT_PORT_STD_HTTP_ENDPOINT\").ok()"));
    assert!(src.contains("std::env::var(\"GIFT_PORT_STD_DB_ENDPOINT\").ok()"));
    assert!(src.contains("std::env::var(self.endpoint_env_var)"));
    assert!(src.contains("pub fn bind_from_env() -> Result<Self, &'static str>"));
    assert!(src.contains("pub fn resolve_endpoint(&self) -> Result<&str, &'static str>"));
    assert!(src.contains("pub trait DbPort"));
    assert!(src.contains("impl DbPort for SqlxDbAdapter"));
    assert!(src.contains("fn commit_idempotent(&self, payload: &str)"));
    assert!(src.contains("pub trait HttpTransportPort"));
    assert!(src.contains("impl HttpTransportPort for ReqwestHttpAdapter"));
    assert!(src.contains("pub trait MonotonicClockPort"));
    assert!(src.contains("impl MonotonicClockPort for JiffClockAdapter"));
}

#[test]
fn composition_root_respects_custom_ops_runtime_limits_and_k8s_grace_gate() {
    let mut manifest = GiftManifest::new("ops-param-host", "1.0.0", TargetProfile::Server);
    assert!(manifest.bind_default("std.http"));
    assert!(manifest.bind_default("std.db"));

    let required = vec![
        RequiredPort::new("std.http", "std.http", PortZone::ZoneC),
        RequiredPort::new("std.db", "std.db", PortZone::ZoneC),
    ];

    let custom_limits = OpsRuntimeLimits {
        adapter_timeout_zone_c_net_ms: 12_500,
        adapter_timeout_zone_c_db_ms: 7_500,
        adapter_max_retries_zone_c_io: 5,
        ..OpsRuntimeLimits::default()
    };

    let root = generate_hidden_cargo_workspace_with_limits(&manifest, &required, &custom_limits)
        .expect("valid custom OpsRuntimeLimits must succeed");
    assert!(
        root.host_bind_rs
            .contains("timeout_ms: 12500, max_retries: 5")
    );
    assert!(
        root.host_bind_rs
            .contains("timeout_ms: 7500, max_retries: 5")
    );

    // Violating Class 1 K8s graceful shutdown budget must fail closed.
    let mut bad_limits = custom_limits;
    bad_limits.k8s_termination_grace_secs = 20;
    let errs = generate_hidden_cargo_workspace_with_limits(&manifest, &required, &bad_limits)
        .expect_err("invalid K8s grace budget must be rejected");
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].code(), ERR_M6_INVALID_MANIFEST);
}
