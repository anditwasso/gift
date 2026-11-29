//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Manifest-directory and diagnostic unit tests for the workspace compiler.

use crate::diagnostic_catalog_ssot::{
    ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN, ERR_E_PKG_CYCLIC_DEPENDENCY, ERR_E_PKG_DIAMOND_CONFLICT,
    ERR_E_VIS_ESCAPE,
};

use super::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_ws_dir(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "gift_spine_ws_{label}_{}_{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp workspace dir");
    dir
}

#[test]
fn compiles_and_runs_vault_ledger_from_manifest_dir() {
    let vault_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/workspaces/vault_ledger");

    let compiled = compile_workspace_from_manifest_dir(&vault_dir)
        .expect("vault_ledger workspace must compile cleanly through single spine");
    assert_eq!(
        compiled.topo_order,
        vec![
            "ledger".to_string(),
            "vault".to_string(),
            "main".to_string(),
        ]
    );
    assert_eq!(compiled.check_report.module_count, 3);
    assert_eq!(compiled.check_report.wall2_designs_verified, 1);
    assert!(compiled.rust_artifact.lib_rs.contains("pub fn main"));
    assert!(compiled.rust_artifact.lib_rs.contains("step_in_place"));

    let vm_run = run_workspace_from_manifest_dir_on_vm(&vault_dir, "main")
        .expect("vault_ledger main() must execute cleanly on gift-vm");
    assert_eq!(vm_run.value, VmVal::Int(935));
}

#[test]
fn rejects_wildcard_import_and_visibility_escape_with_canonical_codes() {
    let wild_files = vec![
        SourceFile {
            path: "src/helper.gift".to_string(),
            content: "pub fn add_one(x: Int) -> Int { x +? 1 }
"
            .to_string(),
        },
        SourceFile {
            path: "src/main.gift".to_string(),
            content: "use helper::*;
pub fn main() -> Int { add_one(1) }
"
            .to_string(),
        },
    ];
    let wild_errs = compile_workspace_spine("wild_test", &wild_files)
        .expect_err("wildcard import must be rejected");
    assert!(
        wild_errs
            .iter()
            .any(|d| d.code == ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN),
        "expected {ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN}, got: {wild_errs:?}"
    );

    let escape_files = vec![SourceFile {
        path: "src/secret.gift".to_string(),
        content: r#"
type _PrivateSecret = {
key: Int,
};

pub fn leak_secret(s: _PrivateSecret) -> Int {
s.key
}
"#
        .to_string(),
    }];
    let escape_errs = compile_workspace_spine("escape_test", &escape_files)
        .expect_err("private type escaping public signature must be rejected");
    assert!(
        escape_errs.iter().any(|d| d.code == ERR_E_VIS_ESCAPE),
        "expected {ERR_E_VIS_ESCAPE}, got: {escape_errs:?}"
    );
}

#[test]
fn rejects_cyclic_and_diamond_conflict_manifest_workspaces() {
    // 1. Cyclic package dependency (`E-PKG-CYCLIC-DEPENDENCY`)
    let cyc_root = temp_ws_dir("pkg_cycle");
    fs::create_dir_all(cyc_root.join("crates/a/src")).unwrap();
    fs::create_dir_all(cyc_root.join("crates/b/src")).unwrap();
    fs::write(
        cyc_root.join("gift.toml"),
        r#"[workspace]
members = ["crates/a", "crates/b"]
"#,
    )
    .unwrap();
    fs::write(
        cyc_root.join("crates/a/gift.toml"),
        r#"[package]
name = "pkg_a"
version = "0.1.0"

[dependencies]
pkg_b = { path = "../b" }
"#,
    )
    .unwrap();
    fs::write(
        cyc_root.join("crates/b/gift.toml"),
        r#"[package]
name = "pkg_b"
version = "0.1.0"

[dependencies]
pkg_a = { path = "../a" }
"#,
    )
    .unwrap();
    fs::write(
        cyc_root.join("crates/a/src/a.gift"),
        "pub fn fa() -> Int { 1 }\n",
    )
    .unwrap();
    fs::write(
        cyc_root.join("crates/b/src/b.gift"),
        "pub fn fb() -> Int { 2 }\n",
    )
    .unwrap();

    let cyc_errs = compile_workspace_from_manifest_dir(&cyc_root)
        .expect_err("cyclic package workspace must fail");
    assert!(
        cyc_errs
            .iter()
            .any(|d| d.code == ERR_E_PKG_CYCLIC_DEPENDENCY),
        "expected {ERR_E_PKG_CYCLIC_DEPENDENCY}, got: {cyc_errs:?}"
    );

    // 2. Diamond version conflict (`E-PKG-DIAMOND-CONFLICT`)
    let dia_root = temp_ws_dir("diamond_conflict");
    fs::create_dir_all(dia_root.join("crates/left/src")).unwrap();
    fs::create_dir_all(dia_root.join("crates/right/src")).unwrap();
    fs::write(
        dia_root.join("gift.toml"),
        r#"[workspace]
members = ["crates/left", "crates/right"]
"#,
    )
    .unwrap();
    fs::write(
        dia_root.join("crates/left/gift.toml"),
        r#"[package]
name = "left_pkg"
version = "0.1.0"

[dependencies]
serde = "1.0.190"
"#,
    )
    .unwrap();
    fs::write(
        dia_root.join("crates/right/gift.toml"),
        r#"[package]
name = "right_pkg"
version = "0.1.0"

[dependencies]
serde = "2.0.0"
"#,
    )
    .unwrap();
    fs::write(
        dia_root.join("crates/left/src/left.gift"),
        "pub fn f_left() -> Int { 1 }
",
    )
    .unwrap();
    fs::write(
        dia_root.join("crates/right/src/right.gift"),
        "pub fn f_right() -> Int { 2 }
",
    )
    .unwrap();

    let dia_errs = compile_workspace_from_manifest_dir(&dia_root)
        .expect_err("diamond version conflict must fail");
    assert!(
        dia_errs
            .iter()
            .any(|d| d.code == ERR_E_PKG_DIAMOND_CONFLICT),
        "expected {ERR_E_PKG_DIAMOND_CONFLICT}, got: {dia_errs:?}"
    );

    let _ = fs::remove_dir_all(&cyc_root);
    let _ = fs::remove_dir_all(&dia_root);
}
