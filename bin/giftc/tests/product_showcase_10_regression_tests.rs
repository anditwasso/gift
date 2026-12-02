#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Regression tests verifying all 10 `examples/product_showcase/` pure-intent business
//! domains pass hygiene checks, `giftc check --verify`, and `giftc run` with exact
//! deterministic golden exit codes.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PRODUCT_SHOWCASE_CASES: &[(&str, i64)] = &[
    ("01_i18n_error_catalog.gift", 136),
    ("02_order_inventory_saga.gift", 150),
    ("03_rbac_tenant_policy.gift", 180),
    ("04_api_rate_limiter_quota.gift", 165),
    ("05_webhook_idempotency_ledger.gift", 195),
    ("06_ledger_reconciliation_3way.gift", 210),
    ("07_clinical_dosage_safety.gift", 220),
    ("08_circuit_breaker_retry_saga.gift", 205),
    ("09_config_schema_validator.gift", 215),
    ("10_multi_currency_fx_settlement.gift", 225),
];

fn giftc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_giftc")
}

fn showcase_path(filename: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/product_showcase")
        .join(filename)
}

fn run_giftc(args: &[&str]) -> Output {
    Command::new(giftc_bin())
        .args(args)
        .output()
        .expect("spawn giftc binary")
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn assert_pure_intent_hygiene(filename: &str, source: &str) {
    for (line_idx, raw_line) in source.lines().enumerate() {
        let code = raw_line.split("//").next().unwrap_or("");
        let bytes = code.as_bytes();
        for win in bytes.windows(2) {
            if win[0] == b'#' && matches!(win[1], b'1'..=b'9') {
                panic!(
                    "{filename}:{}: disallowed explicit wire tag `#{}` in pure-intent source",
                    line_idx + 1,
                    win[1] as char
                );
            }
        }
        for tok in code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            assert_ne!(
                tok,
                "I64",
                "{filename}:{}: disallowed low-level `I64` type token in pure-intent source (use `Int`)",
                line_idx + 1
            );
        }
    }
}

#[test]
fn product_showcase_golden_exit_codes_are_distinct_and_posix_safe() {
    let mut seen = BTreeSet::new();
    for &(filename, exit_code) in PRODUCT_SHOWCASE_CASES {
        assert!(
            (1..=255).contains(&exit_code),
            "{filename}: golden exit code {exit_code} must be in 1..=255"
        );
        assert!(
            seen.insert(exit_code),
            "{filename}: duplicate golden exit code {exit_code}"
        );
    }
    assert_eq!(seen.len(), 10);
}

#[test]
fn product_showcase_10_pure_intent_hygiene_verify_and_run() {
    for &(filename, expected_exit) in PRODUCT_SHOWCASE_CASES {
        let path = showcase_path(filename);
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
        assert_pure_intent_hygiene(filename, &source);

        let path_str = path.to_string_lossy().into_owned();

        let check_out = run_giftc(&["check", "--verify", path_str.as_str()]);
        let check_stdout = stdout_str(&check_out);
        let check_stderr = stderr_str(&check_out);
        assert!(
            check_out.status.success(),
            "`giftc check --verify {filename}` failed:\nstdout: {check_stdout}\nstderr: {check_stderr}"
        );
        assert!(
            check_stdout.contains("obligation(s) proved"),
            "`giftc check --verify {filename}` missing `obligation(s) proved`:\nstdout: {check_stdout}"
        );

        let run_out = run_giftc(&["run", path_str.as_str()]);
        let run_stdout = stdout_str(&run_out);
        let run_stderr = stderr_str(&run_out);
        assert!(
            run_out.status.success(),
            "`giftc run {filename}` failed:\nstdout: {run_stdout}\nstderr: {run_stderr}"
        );
        let expected_needle = format!("exit={expected_exit}");
        assert!(
            run_stdout.contains(&expected_needle),
            "`giftc run {filename}` missing `{expected_needle}`:\nstdout: {run_stdout}"
        );
    }
}
