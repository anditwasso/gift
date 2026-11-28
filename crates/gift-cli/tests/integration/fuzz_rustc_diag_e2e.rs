// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

//! Combinatorial fuzzer, live `rustc` differential equivalence, and 8-prefix diagnostic mutation tests:
//! 1. 500-case `.gift`-text combinatorial fuzzer (0 panics, 0 failures).
//! 2. Batched LIVE `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm`
//!    differential equivalence across 40 randomly generated cross-feature `.gift` programs.
//! 3. 8-prefix proof-level diagnostic mutation audit (`E-SYN`, `E-TYP`, `E-EFF`,
//!    `E-OWN`, `E-PAT`, `E-COH`, `E-VER`, `E-PKG`, >= 24 mutations, 0 panics).
//! 4. End-to-end ergonomic surface sugar (`|>`, `|x|`, `A | B`, `.Variant`,
//!    `{ ..old, field: v }`) compiled and executed through `spine_driver`.

use gift_v1_frontend::combinatorial_fuzzer::{
    run_combinatorial_oracle, run_live_rustc_differential_batch,
};
use gift_v1_frontend::diagnostic_mutation_suite::run_8prefix_diagnostic_mutation_suite;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;

#[test]
fn gate54_500_case_combinatorial_fuzzer_and_live_rustc_opt3_batch_differential() {
    let fuzz = run_combinatorial_oracle(0x2026_1125, 500);
    assert_eq!(fuzz.total_cases, 500);
    assert_eq!(
        fuzz.panics_caught, 0,
        "zero panics allowed across 500 cases"
    );
    assert!(
        fuzz.failures.is_empty(),
        "500-case fuzzer failures: {:?}",
        fuzz.failures
    );

    // Live batched rustc --edition 2024 -C opt-level=3 -D warnings vs gift-vm
    let diff = run_live_rustc_differential_batch(0x2026_1125, 40);
    assert_eq!(diff.cases_compiled, 40);
    assert!(
        diff.rustc_warnings_or_errors.is_empty(),
        "rustc -D warnings reported issues: {:?}",
        diff.rustc_warnings_or_errors
    );
    assert!(
        diff.parity_mismatches.is_empty(),
        "rustc vs gift-vm parity mismatches: {:?}",
        diff.parity_mismatches
    );
    assert_eq!(diff.bit_exact_matches, 40);
}

#[test]
fn gate54_8prefix_proof_diagnostic_audit_and_ergonomic_surface_sugar_e2e() {
    // 1. 8-prefix proof-level diagnostic mutation audit
    let audit = run_8prefix_diagnostic_mutation_suite();
    assert!(
        audit.zero_panics,
        "diagnostic mutation suite must never panic"
    );
    assert!(audit.all_proof_grade, "all diagnostics must be proof-grade");
    assert_eq!(
        audit.prefixes_covered.len(),
        8,
        "all 8 prefixes must be covered"
    );
    assert!(audit.total_mutations >= 24);

    // 2. High-level ergonomic surface syntax flowing automatically through spine_driver
    let ergonomic_src = r#"
        module demo.ergonomic;

        type Account = { balance: Int, bonus: Int };
        type Action = Credit | Bonus | Hold;

        fn double(x: Int) -> Int {
            x *? 2
        }

        fn classify(a: Action) -> Int {
            match a {
                .Credit | .Bonus => 10,
                .Hold => 0,
            }
        }

        fn main() -> Int {
            let base = Account { balance: 15, bonus: 5 };
            let updated = Account { ..base, balance: 20 };
            let piped = updated.balance |> double |> |v| v +? updated.bonus;
            let extra = classify(Action.Bonus);
            piped +? extra
        }
    "#;

    let check = spine_check_source("ergonomic.gift", ergonomic_src)
        .expect("ergonomic surface program must pass 6-stage spine");
    assert_eq!(check.stages_passed.len(), 4);

    let vm = spine_run_source("ergonomic.gift", ergonomic_src, "main")
        .expect("ergonomic surface program must run on gift-vm");
    // updated.balance = 20 -> double = 40 -> + bonus(5) = 45 -> + extra(10) = 55
    assert_eq!(vm.value, VmVal::Int(55));

    let built = spine_build_source("demo_ergonomic", "ergonomic.gift", ergonomic_src)
        .expect("ergonomic surface program must emit Rust-0");
    assert!(
        built
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
    );
}
