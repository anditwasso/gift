// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

use super::*;

const ERR_PREFIX_TYP: &str = "E-TYP-";
const ERR_TYP_MISMATCH: &str = "E-TYP-MISMATCH";

#[test]
fn generics_corpus_is_deterministic_and_balanced() {
    let c1 = generate_generics_corpus(0x6E3E_2026, 40);
    let c2 = generate_generics_corpus(0x6E3E_2026, 40);
    assert_eq!(c1, c2);

    let valid_count = c1.iter().filter(|c| c.expect_valid).count();
    let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
    assert_eq!(valid_count, 26); // 65%
    assert_eq!(invalid_count, 14); // 35%

    assert!(c1.iter().any(|c| c.source.contains("<T>")));
    assert!(c1.iter().any(|c| c.source.contains("<A, B>")));
    assert!(c1.iter().any(|c| c.source.contains("|>")));
    assert!(c1.iter().any(|c| c.source.contains("..")));
}

#[test]
fn normalize_generic_calls_is_idempotent_and_specializes_explicit_and_inferred() {
    let src = r#"
        type Kind = A | B | C;
        type Rec = { x: Int, k: Kind };

        fn id<T>(v: T) -> T {
            v
        }

        fn main() -> Int {
            let a = id<Int>(20);
            let b = a |> id;
            let r = id<Rec>(Rec { x: b, k: Kind.A });
            let k = id(Kind.B);
            let _c = Kind.C;
            match k {
                Kind.A => r.x +? 1,
                Kind.B => r.x +? 2,
                Kind.C => r.x +? 3,
            }
        }
    "#;

    let norm1 = normalize_generic_calls_for_spine(src);
    let norm2 = normalize_generic_calls_for_spine(&norm1);
    assert_eq!(norm1, norm2, "normalizer must be strictly idempotent");
    assert!(
        norm1.to_ascii_lowercase().contains("id_mono_int")
            || norm1.to_ascii_lowercase().contains("id_mono_int"),
        "norm1 was:\n{norm1}"
    );
    assert!(norm1.to_ascii_lowercase().contains("id_mono_rec"));
    assert!(norm1.to_ascii_lowercase().contains("id_mono_kind"));

    let vm_run = spine_run_source("norm_test.gift", &norm1, "main")
        .expect("normalized polymorphic program must run on gift-vm");
    assert_eq!(vm_run.value, VmVal::Int(22));
}

#[test]
fn generics_invalid_cases_reject_with_e_typ_diagnostics() {
    let mut rng = SplitMix64::new(0xBAD_6E3E);
    let cases = [
        generate_invalid_conflicting_type_param(1, &mut rng),
        generate_invalid_explicit_type_arg_mismatch(2, &mut rng),
        generate_invalid_generic_arity_mismatch(3, &mut rng),
    ];

    for (idx, case) in cases.iter().enumerate() {
        assert!(!case.expect_valid);
        let norm = normalize_generic_calls_for_spine(&case.source);
        let diags = spine_check_source(&format!("invalid_gen_{idx}.gift"), &norm)
            .expect_err("invalid generic case must be rejected");
        assert!(
            diags.iter().any(|d| d.code.starts_with(ERR_PREFIX_TYP)),
            "case #{idx} expected E-TYP-* diagnostic, got: {diags:?}"
        );
    }
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn generics_combinatorial_oracle_200_cases_zero_panics_and_zero_failures() {
    let report = run_generics_combinatorial_oracle(0x6E3E_2026, 200);
    assert_eq!(report.total_cases, 200);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected 200-case generics oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 130);
    assert_eq!(report.invalid_rejected_with_diag, 70);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn generics_live_rustc_differential_batch_25_cases_bit_exact() {
    let report = run_generics_live_rustc_differential_batch(0x6E3E_D1FF, 25);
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
fn nested_generics_and_records_normalizer_handles_nested_calls_records_and_mismatch() {
    let src = r#"
        type Boxed<T> = { val: T };
        type Pair<A, B> = { first: A, second: B };

        fn id<T>(x: T) -> T {
            x
        }

        fn select_left<A, B>(a: A, _b: B) -> A {
            a
        }

        fn main() -> Int {
            let v = 10 |> id |> id;
            let b = Boxed { val: id(id(v)) };
            let p_exp = Pair<Int, Bool> { first: select_left(id(b.val), id(true)), second: true };
            let p_inf = Pair { first: p_exp.first +? 5, second: false };
            let p_echo = id(id(p_inf));
            if p_exp.second {
                p_echo.first +? 7
            } else {
                p_echo.first
            }
        }
    "#;

    let norm1 = normalize_generic_calls_for_spine(src);
    let norm2 = normalize_generic_calls_for_spine(&norm1);
    assert_eq!(norm1, norm2, "normalizer must remain strictly idempotent");
    assert!(
        norm1.contains("type PairMonoIntBool"),
        "expected PascalCase PairMonoIntBool in:\n{norm1}"
    );
    assert!(
        norm1.contains("type BoxedMonoInt"),
        "expected PascalCase BoxedMonoInt in:\n{norm1}"
    );

    let vm_run = spine_run_source("nested_norm_test.gift", &norm1, "main")
        .expect("normalized nested generics + records program must run on gift-vm");
    assert_eq!(vm_run.value, VmVal::Int(22));

    let bad_src = r#"
        fn id<T>(x: T) -> T { x }
        fn must_match<T>(a: T, _b: T) -> T { a }
        fn main() -> Int {
            id(must_match(10, true))
        }
    "#;
    let bad_norm = normalize_generic_calls_for_spine(bad_src);
    let diags = spine_check_source("nested_mismatch_test.gift", &bad_norm)
        .expect_err("nested type mismatch must be rejected");
    assert!(
        diags.iter().any(|d| d.code == ERR_TYP_MISMATCH),
        "expected E-TYP-MISMATCH, got: {diags:?}"
    );
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn nested_generics_and_records_oracle_100_cases_zero_panics_and_zero_failures() {
    let report = run_nested_generics_and_records_oracle(0xD67_4E57, 100);
    assert_eq!(report.total_cases, 100);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected 100-case nested generics & records oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 65);
    assert_eq!(report.invalid_rejected_with_diag, 35);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn nested_generics_live_rustc_batch_20_cases_bit_exact() {
    let report = run_nested_generics_live_rustc_batch(0xD67_4E58, 20);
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
    assert_eq!(report.cases_compiled, 20);
    assert_eq!(report.bit_exact_matches, 20);
}

#[test]
fn generic_enum_and_handle_generator_is_deterministic_and_covers_all_constructs() {
    let mut rng1 = SplitMix64::new(0xE40C_1234);
    let mut rng2 = SplitMix64::new(0xE40C_1234);
    let c1 = generate_generic_enum_and_handle_case(0xE40C_1234, &mut rng1);
    let c2 = generate_generic_enum_and_handle_case(0xE40C_1234, &mut rng2);
    assert_eq!(c1, c2);
    assert!(c1.expect_valid);
    assert!(c1.expected_int_result.is_some());
    assert!(c1.source.contains("type Outcome<T, E> = Ok | Err;"));
    assert!(c1.source.contains("Outcome<Int, String>"));
    assert!(c1.source.contains("Outcome.Ok"));
    assert!(c1.source.contains("Outcome.Err"));
    assert!(c1.source.contains("type Boxed<T> = { val: T };"));
    assert!(
        c1.source
            .contains("fn unwrap_or<T>(b: Boxed<T>, ok: Bool, fallback: T) -> T")
    );
    assert!(c1.source.contains("effect Audit"));
    assert!(c1.source.contains("handle Audit"));
    assert!(c1.source.contains("perform Audit.tag"));
    assert!(c1.source.contains("/?"));
    assert!(c1.source.contains("%?"));
    assert!(c1.source.contains("&&"));
    assert!(c1.source.contains("||"));
    assert!(c1.source.contains("!"));
}

#[test]
fn generic_enum_and_handle_fuzzer_fast_smoke_4_cases() {
    let passed = run_generic_enum_and_handle_fuzzer(0xE40C_2026, 4)
        .expect("4-case generic enum & handle smoke must pass with 0 panics and 10,000 bps audit");
    assert_eq!(passed, 4);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn generic_enum_and_handle_fuzzer_100_cases_zero_panics_and_perfect_audit() {
    let passed = run_generic_enum_and_handle_fuzzer(0xE40C_2026, 100)
        .expect("100-case generic enum & handle fuzzer must pass with 0 panics, 0 diags, and 10,000 bps audit");
    assert_eq!(passed, 100);
}
