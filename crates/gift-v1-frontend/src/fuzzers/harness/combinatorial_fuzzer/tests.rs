//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn combinatorial_oracle_100_cases_zero_panics_and_zero_failures() {
    let report = run_combinatorial_oracle(0x2026_1125, 100);
    assert_eq!(report.total_cases, 100);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 40);
    assert_eq!(report.invalid_rejected_with_diag, 60);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn combinatorial_oracle_500_cases_zero_panics_and_zero_failures() {
    let report = run_combinatorial_oracle(0x2026_1125, 500);
    assert_eq!(report.total_cases, 500);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected 500-case oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 200);
    assert_eq!(report.invalid_rejected_with_diag, 300);
}

#[test]
fn combinatorial_corpus_is_deterministic_and_covers_all_10_kinds() {
    let c1 = generate_combinatorial_corpus(0x2026_1125, 30);
    let c2 = generate_combinatorial_corpus(0x2026_1125, 30);
    assert_eq!(c1, c2);

    let hist = corpus_kind_histogram(&c1);
    assert_eq!(hist.len(), FuzzCaseKind::ALL.len());
    for kind in FuzzCaseKind::ALL {
        assert_eq!(hist.get(&kind), Some(&3));
    }
}

#[test]
fn combinatorial_oracle_fast_smoke_10_cases_all_kinds() {
    let report = run_combinatorial_oracle(0x2026_1125, 10);
    assert_eq!(report.total_cases, 10);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected 10-case smoke oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 4);
    assert_eq!(report.invalid_rejected_with_diag, 6);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn live_rustc_differential_batch_bit_exact_parity_with_gift_vm() {
    let report = run_live_rustc_differential_batch(0x2026_1125, 25);
    assert!(
        report.rustc_warnings_or_errors.is_empty(),
        "unexpected rustc warnings/errors: {:?}",
        report.rustc_warnings_or_errors
    );
    assert!(
        report.parity_mismatches.is_empty(),
        "unexpected parity mismatches: {:?}",
        report.parity_mismatches
    );
    assert_eq!(report.cases_compiled, 25);
    assert_eq!(report.bit_exact_matches, 25);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn combinatorial_oracle_1000_cases_and_ergonomic_200_cases_zero_panics_and_zero_failures() {
    let report = run_combinatorial_oracle(0x2026_1125, 1000);
    assert_eq!(report.total_cases, 1000);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected 1000-case oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 400);
    assert_eq!(report.invalid_rejected_with_diag, 600);

    let ergo = run_ergonomic_combinatorial_oracle(0x2026_1125, 200);
    assert_eq!(ergo.total_cases, 200);
    assert_eq!(ergo.panics_caught, 0);
    assert!(
        ergo.failures.is_empty(),
        "unexpected 200-case ergonomic oracle failures: {:?}",
        ergo.failures
    );
    assert_eq!(ergo.valid_passed + ergo.invalid_rejected_with_diag, 200);
    assert!(ergo.valid_passed > 0);
    assert!(ergo.invalid_rejected_with_diag > 0);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn design_and_borrow_oracle_100_cases_zero_panics_and_zero_failures() {
    let report = run_design_and_borrow_oracle(0xD65_DB01, 100);
    assert_eq!(report.total_cases, 100);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected 100-case design/borrow oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 40);
    assert_eq!(report.invalid_rejected_with_diag, 60);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn phase_d_plus_2000_case_oracle_zero_panics_and_zero_failures() {
    let report = run_phase_d_plus_2000_case_oracle(0xD65_2000);
    assert_eq!(report.total_cases, 2_000);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected 2000-case Phase D+ oracle failures: {:?}",
        report.failures
    );
    assert_eq!(
        report.valid_passed + report.invalid_rejected_with_diag,
        2_000
    );
    assert!(report.valid_passed > 0);
    assert!(report.invalid_rejected_with_diag > 0);
}
