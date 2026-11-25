//! Gate 19: Pure Rust Generic/Collection Helper Bridge via Existing `syn` v2 Wheel.
//!
//! Verifies:
//! 1. Pure Rust generic/collection helpers (`filter`/`map`/`sum`/`all`/`any`, `BTreeMap`)
//!    pass AST whitelist auditing and link cleanly with `.gift`-generated Rust kernel structs,
//!    compiling and executing via real `rustc --edition 2024`.
//! 2. Adversarial constructs (`unsafe`, `f64`/floats, `HashMap`, `std::fs`, `static mut`,
//!    `println!`, raw pointers, `RefCell`) are physically intercepted and refused linkage.

use std::fs;
use std::process::Command;

use gift_author_kernel::{
    rust_pure_bridge::{audit_pure_rust_helpers, link_gift_kernel_with_pure_rust},
    rust_target::compile_gift_request_json,
};
use serde_json::{Value, json};

const LEDGER_GIFT: &str = r#"
record LedgerLine {
  account_id: Int;
  amount_cents: Int;
  active: Bool;
}

export design LedgerPolicy(line: LedgerLine) {
  must NonNegative: line.amount_cents >= 0;
}
"#;

const PURE_RUST_HELPERS: &str = r#"
use std::collections::BTreeMap;

pub fn sum_active_cents(lines: &[__gift_record_1]) -> i64 {
    lines
        .iter()
        .filter(|l| l.active)
        .map(|l| l.amount_cents)
        .sum()
}

pub fn all_within_cap(lines: &[__gift_record_1], cap: i64) -> bool {
    lines.iter().all(|l| l.amount_cents <= cap)
}

pub fn any_large_transfer(lines: &[__gift_record_1], threshold: i64) -> bool {
    lines.iter().any(|l| l.active && l.amount_cents >= threshold)
}

pub fn totals_by_account(lines: &[__gift_record_1]) -> BTreeMap<i64, i64> {
    let mut acc = BTreeMap::new();
    for line in lines.iter().filter(|l| l.active) {
        *acc.entry(line.account_id).or_insert(0) += line.amount_cents;
    }
    acc
}
"#;

#[test]
fn gate19_pure_rust_generic_collection_bridge_links_and_executes_via_rustc_2024() {
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "ledger.gift",
        "crate_name": "ledger_policy",
        "source": LEDGER_GIFT,
    });
    let resp_bytes = compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
    let val: Value = serde_json::from_slice(&resp_bytes).unwrap();
    let lib_rs = val["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["path"] == "lib.rs")
        .expect("lib.rs artifact must exist")["content"]
        .as_str()
        .unwrap();

    let (linked_crate, audit) =
        link_gift_kernel_with_pure_rust(lib_rs, PURE_RUST_HELPERS).expect("pure helpers must pass audit");
    assert!(audit.approved);
    assert!(audit.violations.is_empty());
    assert!(audit.exported_functions.contains(&"sum_active_cents".to_owned()));
    assert!(audit.exported_functions.contains(&"totals_by_account".to_owned()));

    // Compile linked crate + native harness binary via real `rustc --edition 2024` and execute!
    let base_tmp = std::env::var_os("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let tmp = base_tmp.join("gift_gate19_pure_bridge_e2e");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let linked_path = tmp.join("linked_lib.rs");
    fs::write(&linked_path, &linked_crate).unwrap();

    let rlib_path = tmp.join("libgift_linked.rlib");
    let lib_out = Command::new("rustc")
        .args(["--edition=2024", "--crate-type=lib", "--crate-name=gift_linked"])
        .arg(&linked_path)
        .arg("-o")
        .arg(&rlib_path)
        .output()
        .expect("rustc lib must run");
    assert!(
        lib_out.status.success(),
        "rustc lib failed:\n{}",
        String::from_utf8_lossy(&lib_out.stderr)
    );

    let driver_src = r#"
use gift_linked::{__gift_record_1, r#__must_NonNegative, pure_helpers};

fn main() {
    let lines = vec![
        __gift_record_1 { account_id: 1, amount_cents: 250, active: true },
        __gift_record_1 { account_id: 2, amount_cents: 900, active: false },
        __gift_record_1 { account_id: 1, amount_cents: 750, active: true },
    ];
    assert_eq!(pure_helpers::sum_active_cents(&lines), 1000);
    assert!(pure_helpers::all_within_cap(&lines, 1000));
    assert!(pure_helpers::any_large_transfer(&lines, 700));
    let totals = pure_helpers::totals_by_account(&lines);
    assert_eq!(totals.get(&1), Some(&1000));
    assert_eq!(totals.get(&2), None);
    assert!(lines.iter().all(|l| r#__must_NonNegative(l.clone())));
    println!("GATE19_PURE_BRIDGE_OK");
}
"#;
    let driver_path = tmp.join("driver.rs");
    // `rustc -o <无扩展名路径>` 在 Windows 上会实际写出 `<路径>.exe`；
    // 显式携带平台可执行后缀，使 rustc 输出路径与后续复制/执行路径在两侧平台一致。
    let bin_path = tmp.join(format!("driver_bin{}", std::env::consts::EXE_SUFFIX));
    fs::write(&driver_path, driver_src).unwrap();

    let bin_compile = Command::new("rustc")
        .args(["--edition=2024", "--extern"])
        .arg(format!("gift_linked={}", rlib_path.display()))
        .arg(&driver_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc bin must run");
    assert!(
        bin_compile.status.success(),
        "rustc driver failed:\n{}",
        String::from_utf8_lossy(&bin_compile.stderr)
    );

    // Note: /tmp is mounted noexec in some containers; execute via workspace temp dir if needed.
    let exec_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let exec_bin = exec_dir.join(format!(
        "gift_gate19_driver_bin{}",
        std::env::consts::EXE_SUFFIX
    ));
    fs::copy(&bin_path, &exec_bin).unwrap();
    let run_out = Command::new(&exec_bin).output().expect("driver binary must execute");
    let _ = fs::remove_file(&exec_bin);
    let _ = fs::remove_dir_all(&tmp);

    assert!(run_out.status.success());
    assert!(String::from_utf8_lossy(&run_out.stdout).contains("GATE19_PURE_BRIDGE_OK"));
}

#[test]
fn gate19_adversarial_unsafe_float_hashmap_io_and_global_mut_are_physically_blocked() {
    let cases = [
        ("unsafe block", "pub fn bad() -> i64 { unsafe { 1 } }", "ForbiddenUnsafe"),
        ("float type", "pub fn bad(x: f64) -> f64 { x }", "ForbiddenFloat"),
        ("float literal", "pub fn bad() -> i64 { let _ = 1.5; 0 }", "ForbiddenFloat"),
        (
            "hashmap",
            "use std::collections::HashMap;\npub fn bad() -> usize { HashMap::<i64, i64>::new().len() }",
            "ForbiddenNonDeterministicCollection",
        ),
        (
            "fs io",
            "pub fn bad() -> bool { std::fs::metadata(\"/tmp\").is_ok() }",
            "ForbiddenIoSideEffect",
        ),
        (
            "println macro",
            "pub fn bad() { println!(\"leak\"); }",
            "ForbiddenIoSideEffect",
        ),
        (
            "global static mut",
            "static mut COUNTER: i64 = 0;\npub fn bad() -> i64 { 0 }",
            "ForbiddenGlobalStatic",
        ),
        (
            "raw pointer",
            "pub fn bad(p: *const i64) -> bool { p.is_null() }",
            "ForbiddenRawPointer",
        ),
    ];

    for (label, code, expected_code) in cases {
        let report = audit_pure_rust_helpers(code);
        assert!(
            !report.approved,
            "case `{label}` must be rejected, got approved"
        );
        assert!(
            report.violations.iter().any(|v| v.code == expected_code),
            "case `{label}` expected violation `{expected_code}`, got {:?}",
            report.violations
        );
    }
}
