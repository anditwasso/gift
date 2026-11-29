//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::diagnostic_catalog_ssot::{
    ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN, ERR_E_PKG_CYCLIC_DEPENDENCY, ERR_E_PKG_DIAMOND_CONFLICT,
};
use crate::wire_contracts::{
    GFI1_MAGIC, GFTSPAN1_MAGIC, can_early_cutoff, decode_gfi1, decode_gftspan1,
};
use crate::workspace_manifest::{GiftLockfile, parse_gift_toml};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const ERR_E_MOD_CYCLE: &str = "E-MOD-CYCLE";
const ERR_E_PKG_INVALID_NAME: &str = "E-PKG-INVALID-NAME";
const ERR_E_PKG_LOCK_INTEGRITY: &str = "E-PKG-LOCK-INTEGRITY";
const ERR_E_PKG_PATH_TRAVERSAL: &str = "E-PKG-PATH-TRAVERSAL";

static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

fn make_temp_dir(label: &str) -> PathBuf {
    let seq = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "gift_ws_builder_{label}_{}_{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("should create temp test dir");
    dir
}

#[test]
fn builds_multi_file_workspace_with_rust2024_and_wire_artifacts() {
    let root = make_temp_dir("multi_file");
    let ws_dir = root.join("workspace");
    let src_dir = ws_dir.join("src");
    let out_dir = root.join("out");
    fs::create_dir_all(&src_dir).unwrap();

    fs::write(
        ws_dir.join("gift.toml"),
        r#"
[package]
name = "flagship-vault"
version = "1.0.0"
edition = "1.0"
entry = "src/main.gift"
"#,
    )
    .unwrap();

    fs::write(
        src_dir.join("ledger.gift"),
        r#"
module ledger

use std.math

fn compute_fee(amount: i64, rate: i64) -> i64 {
    let total = amount + rate
    return total
}
"#,
    )
    .unwrap();

    fs::write(
        src_dir.join("vault.gift"),
        r#"
module vault

use ledger

design VaultMachine {
    state {
        hot_balance: i64 = 1000
        cold_balance: i64 = 5000
    }
    invariant hot_balance + cold_balance == 6000
    on sweep_to_cold(amount: i64) {
        hot_balance = hot_balance - amount
        cold_balance = cold_balance + amount
    }
}
"#,
    )
    .unwrap();

    fs::write(
        src_dir.join("main.gift"),
        r#"
module main

use vault
use ledger

fn entry_check(x: i64) -> i64 {
    let doubled = x + x
    return doubled
}
"#,
    )
    .unwrap();

    let output = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
        .expect("workspace build should succeed");

    assert_eq!(output.package_name, "flagship-vault");
    // Dependency order: ledger -> vault -> main
    assert_eq!(output.build_order, vec!["ledger", "vault", "main"]);
    assert_eq!(output.iface_count, 3);
    assert!(output.lock_digest.starts_with("sha256:"));
    assert!(output.span_table_bytes > GFTSPAN1_MAGIC.len());

    // Check Cargo.toml edition = "2024"
    let cargo_toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
    assert!(cargo_toml.contains("edition = \"2024\""));
    assert!(cargo_toml.contains("name = \"flagship-vault\""));

    // Check src/lib.rs forbids unsafe and exports all modules
    let lib_rs = fs::read_to_string(out_dir.join("src/lib.rs")).unwrap();
    assert!(lib_rs.contains("#![forbid(unsafe_code)]"));
    assert!(lib_rs.contains("pub mod ledger;"));
    assert!(lib_rs.contains("pub mod vault;"));
    assert!(lib_rs.contains("pub mod main;"));

    // Check lowered design struct + step() + conservation assertion
    let vault_rs = fs::read_to_string(out_dir.join("src/vault.rs")).unwrap();
    assert!(vault_rs.contains("pub struct VaultMachine"));
    assert!(vault_rs.contains("pub fn step(&mut self, event: VaultMachineEvent)"));
    assert!(vault_rs.contains("assert_eq!(self.total_conserved(), self.initial_total"));
    assert!(vault_rs.contains("checked_sub"));
    assert!(vault_rs.contains("checked_add"));

    // Check src/main.rs invokes entry module
    let main_rs = fs::read_to_string(out_dir.join("src/main.rs")).unwrap();
    assert!(main_rs.contains("#![forbid(unsafe_code)]"));
    assert!(main_rs.contains("flagship_vault::main::verify_module()"));

    // Check GFTSPAN1 wire file round-trips cleanly
    let span_raw = fs::read(out_dir.join("target/gift_spans.bin")).unwrap();
    assert_eq!(span_raw.len(), output.span_table_bytes);
    assert_eq!(&span_raw[..8], GFTSPAN1_MAGIC);
    let decoded_spans = decode_gftspan1(&span_raw).expect("GFTSPAN1 should decode");
    assert!(decoded_spans.entries.len() >= 6);

    // Check GFI1 interface files round-trip cleanly
    for mod_name in &output.build_order {
        let iface_raw = fs::read(out_dir.join(format!("target/{mod_name}.gift_iface"))).unwrap();
        assert_eq!(&iface_raw[..4], GFI1_MAGIC);
        let decoded_iface = decode_gfi1(&iface_raw).expect("GFI1 should decode");
        assert_eq!(decoded_iface.module_name, *mod_name);
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn produces_byte_identical_deterministic_builds() {
    let root = make_temp_dir("deterministic");
    let ws_dir = root.join("ws");
    let src_dir = ws_dir.join("src");
    fs::create_dir_all(&src_dir).unwrap();

    fs::write(
        ws_dir.join("gift.toml"),
        "[package]\nname = \"repro-demo\"\nversion = \"0.2.0\"\n",
    )
    .unwrap();
    fs::write(
        src_dir.join("zeta.gift"),
        "fn z(a: i64) -> i64 { return a }\n",
    )
    .unwrap();
    fs::write(
        src_dir.join("alpha.gift"),
        "fn a(b: i64) -> i64 { return b }\n",
    )
    .unwrap();

    let out_a = root.join("out_a");
    let out_b = root.join("out_b");
    let res_a = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_a).unwrap();
    let res_b = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_b).unwrap();

    assert_eq!(res_a, res_b);
    assert_eq!(res_a.build_order, vec!["alpha", "zeta"]);

    for rel in &res_a.generated_files {
        let bytes_a = fs::read(out_a.join(rel)).unwrap();
        let bytes_b = fs::read(out_b.join(rel)).unwrap();
        assert_eq!(bytes_a, bytes_b, "mismatch in generated file '{rel}'");
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn gfi1_early_cutoff_holds_when_only_function_body_changes() {
    let root = make_temp_dir("early_cutoff");
    let ws_dir = root.join("ws");
    let src_dir = ws_dir.join("src");
    fs::create_dir_all(&src_dir).unwrap();

    fs::write(
        ws_dir.join("gift.toml"),
        "[package]\nname = \"cutoff-demo\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    fs::write(
        src_dir.join("calc.gift"),
        "fn score(x: i64) -> i64 {\n    let y = x + 1\n    return y\n}\n",
    )
    .unwrap();

    let out1 = root.join("out1");
    build_multi_file_workspace(&ws_dir.join("gift.toml"), &out1).unwrap();
    let iface1 = decode_gfi1(&fs::read(out1.join("target/calc.gift_iface")).unwrap()).unwrap();

    // Modify only the private body; signature, effects, and proof obligations remain identical.
    fs::write(
        src_dir.join("calc.gift"),
        "fn score(x: i64) -> i64 {\n    let y = x + 2\n    return y\n}\n",
    )
    .unwrap();

    let out2 = root.join("out2");
    build_multi_file_workspace(&ws_dir.join("gift.toml"), &out2).unwrap();
    let iface2 = decode_gfi1(&fs::read(out2.join("target/calc.gift_iface")).unwrap()).unwrap();

    assert_ne!(iface1.ast_hash, iface2.ast_hash);
    assert!(can_early_cutoff(&iface1, &iface2));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_cyclic_module_imports() {
    let root = make_temp_dir("cycle");
    let ws_dir = root.join("ws");
    let src_dir = ws_dir.join("src");
    fs::create_dir_all(&src_dir).unwrap();

    fs::write(
        ws_dir.join("gift.toml"),
        "[package]\nname = \"cycle-test\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        src_dir.join("a.gift"),
        "use b\nfn fa() -> i64 { return 1 }\n",
    )
    .unwrap();
    fs::write(
        src_dir.join("b.gift"),
        "use a\nfn fb() -> i64 { return 2 }\n",
    )
    .unwrap();

    let err = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out")).unwrap_err();
    assert!(err.contains(ERR_E_MOD_CYCLE));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn builds_multi_member_workspace_respecting_exclude() {
    let root = make_temp_dir("members");
    let ws_dir = root.join("ws");
    let core_src = ws_dir.join("crates/core/src");
    let app_src = ws_dir.join("crates/app/src");
    fs::create_dir_all(&core_src).unwrap();
    fs::create_dir_all(&app_src).unwrap();

    fs::write(
        ws_dir.join("gift.toml"),
        r#"
[workspace]
members = ["crates/core", "crates/app", "crates/ignored"]
exclude = ["crates/ignored"]
"#,
    )
    .unwrap();

    fs::write(
        ws_dir.join("crates/core/gift.toml"),
        "[package]\nname = \"core-pkg\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    fs::write(
        core_src.join("math.gift"),
        "fn add_one(v: i64) -> i64 { return v + 1 }\n",
    )
    .unwrap();

    fs::write(
        ws_dir.join("crates/app/gift.toml"),
        r#"
[package]
name = "app-pkg"
version = "1.0.0"

[dependencies]
core-pkg = { path = "../core" }
"#,
    )
    .unwrap();
    fs::write(
        app_src.join("runner.gift"),
        "use math\nfn run(v: i64) -> i64 { return v }\n",
    )
    .unwrap();

    let out_dir = root.join("out");
    let output = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
        .expect("multi-member workspace should build");

    assert_eq!(output.package_name, "app-pkg");
    assert_eq!(output.build_order, vec!["math", "runner"]);
    assert_eq!(output.iface_count, 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn errors_cleanly_when_no_gift_sources_exist() {
    let root = make_temp_dir("empty_src");
    let ws_dir = root.join("ws");
    fs::create_dir_all(ws_dir.join("src")).unwrap();
    fs::write(
        ws_dir.join("gift.toml"),
        "[package]\nname = \"empty-pkg\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let err = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out")).unwrap_err();
    assert!(err.contains("no .gift source modules discovered"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn emits_sorted_external_dependencies_into_cargo_toml() {
    let root = make_temp_dir("external_deps");
    let ws_dir = root.join("ws");
    let src_dir = ws_dir.join("src");
    let out_dir = root.join("out");
    fs::create_dir_all(&src_dir).unwrap();

    fs::write(
        ws_dir.join("gift.toml"),
        r#"
[package]
name = "payments-host"
version = "0.4.0"
edition = "1.0"

[dependencies]
sqlx = { version = "0.8", features = ["runtime-tokio", "postgres"] }
blake3 = "1.5"
reqwest = { version = "0.12", features = ["rustls-tls", "json"], optional = true }
local-adapter = { path = "vendor/local-adapter" }

[dependencies.rust_decimal]
version = "1.36"
features = ["maths"]
"#,
    )
    .unwrap();
    fs::write(
        src_dir.join("main.gift"),
        "fn ping(x: i64) -> i64 { return x }\n",
    )
    .unwrap();

    build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
        .expect("workspace with external dependencies should build");

    let cargo_toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
    assert!(cargo_toml.contains("[dependencies]\n"));

    let deps_block = cargo_toml
        .split("[dependencies]\n")
        .nth(1)
        .expect("Cargo.toml should contain [dependencies] section");
    let dep_lines: Vec<&str> = deps_block
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();

    assert_eq!(
        dep_lines,
        vec![
            "blake3 = \"1.5\"",
            "local-adapter = { path = \"vendor/local-adapter\" }",
            "reqwest = { version = \"0.12\", features = [\"json\", \"rustls-tls\"], optional = true }",
            "rust_decimal = { version = \"1.36\", features = [\"maths\"] }",
            "sqlx = { version = \"0.8\", features = [\"postgres\", \"runtime-tokio\"] }",
        ]
    );

    // Verify the emitted [package] and [dependencies] sections parse cleanly via parse_gift_toml.
    let pkg_header = cargo_toml
        .split("\n[lib]\n")
        .next()
        .expect("Cargo.toml should contain [package] before [lib]");
    let parseable = format!("{pkg_header}\n\n[dependencies]\n{deps_block}");
    let parsed = parse_gift_toml(&parseable)
        .expect("generated Cargo.toml [package] and [dependencies] must parse cleanly");
    assert_eq!(parsed.package.as_ref().unwrap().name, "payments-host");
    assert_eq!(parsed.dependencies.len(), 5);
    assert_eq!(
        parsed
            .dependencies
            .get("blake3")
            .unwrap()
            .version
            .as_deref(),
        Some("1.5")
    );
    assert_eq!(
        parsed.dependencies.get("sqlx").unwrap().features,
        vec!["postgres", "runtime-tokio"]
    );
    assert!(parsed.dependencies.get("reqwest").unwrap().optional);
    assert_eq!(
        parsed
            .dependencies
            .get("local-adapter")
            .unwrap()
            .path
            .as_deref(),
        Some("vendor/local-adapter")
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn merges_member_external_dependencies_and_excludes_internal_crates() {
    let root = make_temp_dir("member_deps");
    let ws_dir = root.join("ws");
    let core_src = ws_dir.join("crates/core/src");
    let app_src = ws_dir.join("crates/app/src");
    fs::create_dir_all(&core_src).unwrap();
    fs::create_dir_all(&app_src).unwrap();

    fs::write(
        ws_dir.join("gift.toml"),
        r#"
[workspace]
members = ["crates/core", "crates/app"]
"#,
    )
    .unwrap();

    fs::write(
        ws_dir.join("crates/core/gift.toml"),
        r#"
[package]
name = "core-pkg"
version = "1.0.0"

[dependencies]
blake3 = "1.5"
sqlx = { version = "0.8", features = ["postgres"], optional = true }
"#,
    )
    .unwrap();
    fs::write(
        core_src.join("math.gift"),
        "fn add_one(v: i64) -> i64 { return v + 1 }\n",
    )
    .unwrap();

    fs::write(
        ws_dir.join("crates/app/gift.toml"),
        r#"
[package]
name = "app-pkg"
version = "1.0.0"

[dependencies]
core-pkg = { path = "../core" }
sqlx = { version = "0.8", features = ["runtime-tokio"] }
"#,
    )
    .unwrap();
    fs::write(
        app_src.join("runner.gift"),
        "use math\nfn run(v: i64) -> i64 { return v }\n",
    )
    .unwrap();

    let out_dir = root.join("out");
    build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
        .expect("multi-member workspace with external deps should build");

    let cargo_toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
    assert!(cargo_toml.contains("blake3 = \"1.5\""));
    assert!(
        cargo_toml
            .contains("sqlx = { version = \"0.8\", features = [\"postgres\", \"runtime-tokio\"] }")
    );
    assert!(!cargo_toml.contains("core-pkg ="));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rt09_rejects_path_traversal_and_absolute_path_injection() {
    assert!(validate_safe_rel_path("../secret").is_err());
    assert!(validate_safe_rel_path("crates/../../etc/passwd").is_err());
    assert!(validate_safe_rel_path("/etc/passwd").is_err());
    assert!(validate_safe_rel_path("\\\\server\\share").is_err());
    assert!(validate_safe_rel_path(concat!("C:", "/Windows/System32")).is_err());
    assert!(validate_safe_rel_path("crates/a\0b").is_err());
    assert!(validate_safe_rel_path("").is_err());
    assert_eq!(
        validate_safe_rel_path("./crates/core").unwrap(),
        "crates/core"
    );

    // End-to-end: workspace member traversal is rejected fail-closed.
    let root = make_temp_dir("rt09_member_traversal");
    let ws_dir = root.join("ws");
    fs::create_dir_all(ws_dir.join("src")).unwrap();
    fs::write(
        ws_dir.join("gift.toml"),
        "[workspace]\nmembers = [\"../escape\"]\n",
    )
    .unwrap();
    let err = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out"))
        .expect_err("workspace member path traversal must fail closed");
    assert!(
        err.contains(ERR_E_PKG_PATH_TRAVERSAL),
        "unexpected error: {err}"
    );

    // End-to-end: external dependency absolute path injection is rejected fail-closed.
    let root2 = make_temp_dir("rt09_dep_abs_path");
    let ws2 = root2.join("ws");
    fs::create_dir_all(ws2.join("src")).unwrap();
    fs::write(
        ws2.join("gift.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nevil = { path = \"/etc/passwd\" }\n",
    )
    .unwrap();
    fs::write(
        ws2.join("src/main.gift"),
        "fn ping(x: i64) -> i64 { return x }\n",
    )
    .unwrap();
    let err2 = build_multi_file_workspace(&ws2.join("gift.toml"), &root2.join("out"))
        .expect_err("absolute dependency path must fail closed");
    assert!(
        err2.contains(ERR_E_PKG_PATH_TRAVERSAL),
        "unexpected error: {err2}"
    );

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&root2);
}

#[test]
fn rt09_rejects_empty_and_illegal_package_names() {
    assert!(validate_package_name("").is_err());
    assert!(validate_package_name("123bad").is_err());
    assert!(validate_package_name("bad/pkg").is_err());
    assert!(validate_package_name("bad..pkg").is_err());
    assert!(validate_package_name("has space").is_err());
    assert!(validate_package_name("pkg\"inject").is_err());
    assert!(validate_package_name(&"a".repeat(65)).is_err());
    assert!(validate_package_name("valid_pkg-01").is_ok());

    let root = make_temp_dir("rt09_illegal_pkg");
    let ws_dir = root.join("ws");
    fs::create_dir_all(ws_dir.join("src")).unwrap();
    fs::write(
        ws_dir.join("gift.toml"),
        "[package]\nname = \"bad/name\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        ws_dir.join("src/main.gift"),
        "fn ping(x: i64) -> i64 { return x }\n",
    )
    .unwrap();
    let err = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out"))
        .expect_err("illegal package name must fail closed");
    assert!(
        err.contains(ERR_E_PKG_INVALID_NAME),
        "unexpected error: {err}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rt09_rejects_lockfile_missing_or_malformed_hashes() {
    let mut inputs = BTreeMap::new();
    inputs.insert(
        "gift.toml".to_string(),
        "[package]\nname = \"a\"\n".to_string(),
    );
    inputs.insert(
        "src/main.gift".to_string(),
        "fn f(x: i64) -> i64 { return x }\n".to_string(),
    );

    let valid_lock = GiftLockfile::generate_lockfile(&inputs);
    assert!(verify_workspace_lockfile(&valid_lock, &inputs).is_ok());

    // Missing hash entry for a required dependency/source file.
    let mut missing_entry = valid_lock.clone();
    missing_entry.entries.remove("src/main.gift");
    let err = verify_workspace_lockfile(&missing_entry, &inputs)
        .expect_err("lockfile missing required entry must fail closed");
    assert!(
        err.contains(ERR_E_PKG_LOCK_INTEGRITY),
        "unexpected error: {err}"
    );

    // Empty / non-hex hash in lockfile entry.
    let mut empty_hash = valid_lock.clone();
    empty_hash
        .entries
        .insert("src/main.gift".to_string(), String::new());
    let err2 = verify_workspace_lockfile(&empty_hash, &inputs)
        .expect_err("lockfile entry with empty hash must fail closed");
    assert!(
        err2.contains(ERR_E_PKG_LOCK_INTEGRITY),
        "unexpected error: {err2}"
    );

    // Path traversal key inside lockfile entries.
    let mut bad_path_lock = valid_lock.clone();
    bad_path_lock
        .entries
        .insert("../evil.gift".to_string(), "a".repeat(64));
    let required: BTreeSet<String> = inputs.keys().cloned().collect();
    let err3 = validate_lockfile_integrity(&bad_path_lock, &required)
        .expect_err("lockfile entry with '..' path traversal must fail closed");
    assert!(
        err3.contains(ERR_E_PKG_LOCK_INTEGRITY),
        "unexpected error: {err3}"
    );

    // End-to-end: tampered existing gift.lock on disk with empty hash fails closed.
    let root = make_temp_dir("rt09_tampered_lock");
    let ws_dir = root.join("ws");
    fs::create_dir_all(ws_dir.join("src")).unwrap();
    fs::write(
        ws_dir.join("gift.toml"),
        "[package]\nname = \"locked-app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        ws_dir.join("src/main.gift"),
        "fn ping(x: i64) -> i64 { return x }\n",
    )
    .unwrap();
    fs::write(
        ws_dir.join("gift.lock"),
        format!(
            "version = 1\nroot_digest = \"{}\"\nfile \"gift.toml\" = \"\"\n",
            "a".repeat(64)
        ),
    )
    .unwrap();
    let err4 = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out"))
        .expect_err("workspace with missing-hash gift.lock must fail closed");
    assert!(
        err4.contains(ERR_E_PKG_LOCK_INTEGRITY),
        "unexpected error: {err4}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_diamond_dependency_conflicts_with_canonical_code() {
    let version_pins = vec![
        PackageDepPin {
            requester: "pkg_a".to_string(),
            dep_name: "serde".to_string(),
            version: Some("1.0.190".to_string()),
            checksum: None,
            path: None,
        },
        PackageDepPin {
            requester: "pkg_b".to_string(),
            dep_name: "serde".to_string(),
            version: Some("2.0.0".to_string()),
            checksum: None,
            path: None,
        },
    ];
    let err = validate_diamond_dependencies(&version_pins)
        .expect_err("incompatible major versions must fail with E-PKG-DIAMOND-CONFLICT");
    assert!(
        err.contains(ERR_E_PKG_DIAMOND_CONFLICT),
        "unexpected error: {err}"
    );

    let checksum_pins = vec![
        PackageDepPin {
            requester: "pkg_a".to_string(),
            dep_name: "blake3".to_string(),
            version: Some("1.5.0".to_string()),
            checksum: Some("sha256:aaaa".to_string()),
            path: None,
        },
        PackageDepPin {
            requester: "pkg_b".to_string(),
            dep_name: "blake3".to_string(),
            version: Some("1.5.1".to_string()),
            checksum: Some("sha256:bbbb".to_string()),
            path: None,
        },
    ];
    let err_cs = validate_diamond_dependencies(&checksum_pins)
        .expect_err("conflicting checksums must fail with E-PKG-DIAMOND-CONFLICT");
    assert!(
        err_cs.contains(ERR_E_PKG_DIAMOND_CONFLICT),
        "unexpected error: {err_cs}"
    );
}

#[test]
fn rejects_cyclic_package_and_wildcard_imports_in_workspace_builder() {
    let root = make_temp_dir("pkg_cycle_and_wildcard");
    let ws_dir = root.join("ws");
    fs::create_dir_all(ws_dir.join("crates/a/src")).unwrap();
    fs::create_dir_all(ws_dir.join("crates/b/src")).unwrap();
    fs::write(
        ws_dir.join("gift.toml"),
        r#"[workspace]
members = ["crates/a", "crates/b"]
"#,
    )
    .unwrap();
    fs::write(
        ws_dir.join("crates/a/gift.toml"),
        r#"[package]
name = "pkg_a"
version = "0.1.0"

[dependencies]
pkg_b = { path = "../b" }
"#,
    )
    .unwrap();
    fs::write(
        ws_dir.join("crates/b/gift.toml"),
        r#"[package]
name = "pkg_b"
version = "0.1.0"

[dependencies]
pkg_a = { path = "../a" }
"#,
    )
    .unwrap();
    fs::write(
        ws_dir.join("crates/a/src/a.gift"),
        "fn fa(x: i64) -> i64 { return x }\n",
    )
    .unwrap();
    fs::write(
        ws_dir.join("crates/b/src/b.gift"),
        "fn fb(x: i64) -> i64 { return x }\n",
    )
    .unwrap();

    let cyc_err = discover_workspace_from_manifest_dir(&ws_dir)
        .expect_err("cyclic packages must fail with E-PKG-CYCLIC-DEPENDENCY");
    assert!(
        cyc_err.contains(ERR_E_PKG_CYCLIC_DEPENDENCY),
        "unexpected error: {cyc_err}"
    );

    let wild_ws = root.join("wild_ws");
    fs::create_dir_all(wild_ws.join("src")).unwrap();
    fs::write(
        wild_ws.join("gift.toml"),
        r#"[package]
name = "wild_app"
version = "0.1.0"
"#,
    )
    .unwrap();
    fs::write(
        wild_ws.join("src/main.gift"),
        "use foo::*
fn main(x: i64) -> i64 { return x }
",
    )
    .unwrap();
    let wild_err = build_multi_file_workspace(&wild_ws.join("gift.toml"), &root.join("out"))
        .expect_err("wildcard import must fail with E-MOD-WILDCARD-IMPORT-FORBIDDEN");
    assert!(
        wild_err.contains(ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN),
        "unexpected error: {wild_err}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn discovers_vault_ledger_workspace_from_manifest_dir() {
    let vault_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/workspaces/vault_ledger");
    let discovered = discover_workspace_from_manifest_dir(&vault_dir)
        .expect("vault_ledger workspace should discover cleanly");
    assert_eq!(discovered.package_name, "v1_0_workspace_demo");
    assert_eq!(discovered.source_files.len(), 3);
    let paths: Vec<&str> = discovered
        .source_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec!["src/ledger.gift", "src/main.gift", "src/vault.gift"]
    );
}
