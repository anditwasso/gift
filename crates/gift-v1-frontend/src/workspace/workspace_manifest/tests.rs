//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use std::collections::BTreeSet;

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
fn records_only_target_profiles_explicitly_declared_by_the_manifest() {
    let manifest = parse_gift_toml(
        r#"
[package]
name = "targeted-app"
version = "0.1.0"
entry = "src/main.gift"

[limits.targets.server]
ptr_bytes = 8
thread_stack_bytes = 2097152
"#,
    )
    .expect("valid target profile should parse");

    assert_eq!(
        manifest.declared_target_profiles,
        BTreeSet::from(["server".to_owned()])
    );
    assert!(manifest.limits.targets.contains_key("embedded_ptr4"));
    assert!(!manifest.declared_target_profiles.contains("embedded_ptr4"));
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
    assert_eq!(
        limits.effective_step_stack_bytes("server").unwrap(),
        524_288
    );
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
        manifest
            .limits
            .effective_step_stack_bytes("server")
            .unwrap(),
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

#[test]
fn default_rust0_mechanization_limits_match_class2_spec() {
    let mech = LimitsConfig::default().rust0_mechanization;
    assert_eq!(mech, Rust0MechanizationLimits::default());
    assert_eq!(mech.enum_map_max_inline_bytes, 1_024);
    assert_eq!(mech.bitset_max_bits, 256);
    assert_eq!(mech.inline_vec_max_bytes, 512);
    assert_eq!(mech.cow_min_read_paths, 2);
    assert!(mech.allow_private_const_fn_auto);
    assert!(mech.forbid_pub_const_fn_auto);
    assert!(mech.require_explicit_callsite_try);
    assert!(mech.forbid_silent_aos_to_soa);
    assert!(mech.forbid_blind_cacheline_align);
    assert!(mech.forbid_silent_simd_chunk_rewrite);
}

#[test]
fn parses_rust0_mechanization_limits_overrides_and_rejects_invalid_entries() {
    let toml = r#"
[package]
name = "rust0-mech-demo"
version = "1.0.0"

[limits.rust0_mechanization]
enum_map_max_inline_bytes = 2_048
bitset_max_bits = 512
inline_vec_max_bytes = 256
cow_min_read_paths = 3
allow_private_const_fn_auto = false
forbid_pub_const_fn_auto = true
require_explicit_callsite_try = true
forbid_silent_aos_to_soa = false
forbid_blind_cacheline_align = true
forbid_silent_simd_chunk_rewrite = false
"#;

    let manifest = parse_gift_toml(toml).expect("valid [limits.rust0_mechanization] should parse");
    assert!(manifest.limits.validate_class1_laws().is_ok());
    let mech = &manifest.limits.rust0_mechanization;
    assert_eq!(mech.enum_map_max_inline_bytes, 2_048);
    assert_eq!(mech.bitset_max_bits, 512);
    assert_eq!(mech.inline_vec_max_bytes, 256);
    assert_eq!(mech.cow_min_read_paths, 3);
    assert!(!mech.allow_private_const_fn_auto);
    assert!(mech.forbid_pub_const_fn_auto);
    assert!(mech.require_explicit_callsite_try);
    assert!(!mech.forbid_silent_aos_to_soa);
    assert!(mech.forbid_blind_cacheline_align);
    assert!(!mech.forbid_silent_simd_chunk_rewrite);

    // Unknown key rejected with E-PKG-PARSE.
    let unknown_key = r#"
[package]
name = "bad-unknown"
version = "1.0.0"
[limits.rust0_mechanization]
nonexistent_knob = true
"#;
    assert_eq!(
        parse_gift_toml(unknown_key).unwrap_err().code,
        ERR_PKG_PARSE
    );

    // Duplicate key rejected with E-PKG-PARSE.
    let dup_key = r#"
[package]
name = "bad-dup-key"
version = "1.0.0"
[limits.rust0_mechanization]
bitset_max_bits = 128
bitset_max_bits = 256
"#;
    assert_eq!(parse_gift_toml(dup_key).unwrap_err().code, ERR_PKG_PARSE);

    // Duplicate section rejected with E-PKG-PARSE.
    let dup_section = r#"
[package]
name = "bad-dup-sec"
version = "1.0.0"
[limits.rust0_mechanization]
bitset_max_bits = 128
[limits.rust0_mechanization]
cow_min_read_paths = 4
"#;
    assert_eq!(
        parse_gift_toml(dup_section).unwrap_err().code,
        ERR_PKG_PARSE
    );

    // Type mismatch (int for bool guardrail / bool for usize threshold) rejected with E-PKG-PARSE.
    let bad_bool = r#"
[package]
name = "bad-bool"
version = "1.0.0"
[limits.rust0_mechanization]
forbid_pub_const_fn_auto = 1
"#;
    assert_eq!(parse_gift_toml(bad_bool).unwrap_err().code, ERR_PKG_PARSE);

    let bad_usize = r#"
[package]
name = "bad-usize"
version = "1.0.0"
[limits.rust0_mechanization]
enum_map_max_inline_bytes = true
"#;
    assert_eq!(parse_gift_toml(bad_usize).unwrap_err().code, ERR_PKG_PARSE);
}

#[test]
fn default_rust0_architecture_limits_match_class2_spec() {
    let arch = LimitsConfig::default().rust0_architecture;
    assert_eq!(arch, Rust0ArchitectureLimits::default());
    assert_eq!(arch.typestate_max_states, 8);
    assert_eq!(arch.monomorph_max_port_combos, 16);
    assert_eq!(arch.monomorph_max_code_bytes, 65_536);
    assert!(arch.auto_upgrade_workspace_on_io_ports);
    assert!(arch.auto_privatize_invariant_fields);
    assert!(arch.forbid_box_dyn_in_core);
    assert!(arch.forbid_silent_macro_architecture_guess);
}

#[test]
fn parses_rust0_architecture_limits_overrides_and_rejects_invalid_entries() {
    let toml = r#"
[package]
name = "rust0-arch-demo"
version = "1.0.0"

[limits.rust0_architecture]
typestate_max_states = 12
monomorph_max_port_combos = 32
monomorph_max_code_bytes = 131_072
auto_upgrade_workspace_on_io_ports = false
auto_privatize_invariant_fields = false
forbid_box_dyn_in_core = true
forbid_silent_macro_architecture_guess = true
"#;

    let manifest = parse_gift_toml(toml).expect("valid [limits.rust0_architecture] should parse");
    assert!(manifest.limits.validate_class1_laws().is_ok());
    let arch = &manifest.limits.rust0_architecture;
    assert_eq!(arch.typestate_max_states, 12);
    assert_eq!(arch.monomorph_max_port_combos, 32);
    assert_eq!(arch.monomorph_max_code_bytes, 131_072);
    assert!(!arch.auto_upgrade_workspace_on_io_ports);
    assert!(!arch.auto_privatize_invariant_fields);
    assert!(arch.forbid_box_dyn_in_core);
    assert!(arch.forbid_silent_macro_architecture_guess);

    // Unknown key rejected with E-PKG-PARSE.
    let unknown_key = r#"
[package]
name = "bad-arch-unknown"
version = "1.0.0"
[limits.rust0_architecture]
unknown_arch_knob = true
"#;
    assert_eq!(
        parse_gift_toml(unknown_key).unwrap_err().code,
        ERR_PKG_PARSE
    );

    // Duplicate key rejected with E-PKG-PARSE.
    let dup_key = r#"
[package]
name = "bad-arch-dup-key"
version = "1.0.0"
[limits.rust0_architecture]
typestate_max_states = 8
typestate_max_states = 16
"#;
    assert_eq!(parse_gift_toml(dup_key).unwrap_err().code, ERR_PKG_PARSE);

    // Duplicate section rejected with E-PKG-PARSE.
    let dup_section = r#"
[package]
name = "bad-arch-dup-sec"
version = "1.0.0"
[limits.rust0_architecture]
typestate_max_states = 8
[limits.rust0_architecture]
monomorph_max_port_combos = 16
"#;
    assert_eq!(
        parse_gift_toml(dup_section).unwrap_err().code,
        ERR_PKG_PARSE
    );

    // Type mismatch (int for bool / bool for usize) rejected with E-PKG-PARSE.
    let bad_bool = r#"
[package]
name = "bad-arch-bool"
version = "1.0.0"
[limits.rust0_architecture]
forbid_box_dyn_in_core = 1
"#;
    assert_eq!(parse_gift_toml(bad_bool).unwrap_err().code, ERR_PKG_PARSE);

    let bad_usize = r#"
[package]
name = "bad-arch-usize"
version = "1.0.0"
[limits.rust0_architecture]
typestate_max_states = false
"#;
    assert_eq!(parse_gift_toml(bad_usize).unwrap_err().code, ERR_PKG_PARSE);
}
