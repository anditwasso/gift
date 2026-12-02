// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
fn proof_erasure_i128_boundary_cases_are_sound_and_fail_closed() {
    let (min, max) = (I64_MIN_128, I64_MAX_128);
    for (op, lhs, rhs, expected) in [
        (ArithOp::Add, (0, max - 1), (0, 1), true),
        (ArithOp::Add, (0, max), (0, 1), false),
        (ArithOp::Add, (min + 1, 0), (-1, 0), true),
        (ArithOp::Add, (min, 0), (-1, 0), false),
        (ArithOp::Sub, (min + 1, max), (0, 1), true),
        (ArithOp::Sub, (min, 0), (1, 1), false),
        (ArithOp::Sub, (0, max), (-1, 0), false),
        (ArithOp::Mul, (-1_000, 1_000), (-1_000, 1_000), true),
        (ArithOp::Mul, (min, min), (-1, -1), false),
        (ArithOp::Mul, (max, max), (2, 2), false),
        (ArithOp::Div, (-1_000, 1_000), (1, 100), true),
        (ArithOp::Div, (-1_000, 1_000), (-1, 1), false),
        (ArithOp::Div, (min, min), (-1, -1), false),
        (ArithOp::Rem, (min, max), (2, 100), true),
        (ArithOp::Rem, (min, max), (-2, 2), false),
        (ArithOp::Rem, (min, min), (-1, -1), false),
        (ArithOp::Add, (10, 5), (0, 1), false),
        (ArithOp::Add, (i128::MAX, i128::MAX), (1, 1), false),
        (ArithOp::Mul, (i128::MAX, i128::MAX), (2, 2), false),
    ] {
        assert_eq!(can_erase_overflow(op, lhs, rhs), expected);
    }
}

#[test]
fn emitted_single_crate_passes_10000_bps_audit_and_proof_erasure() {
    let (module, certs) = sample_module_with_add();
    let erased = emit_single_crate_rust0(&module, &certs);
    assert_has(
        &erased,
        &[
            "Ok(100i64.wrapping_add(250) /* proof_cert: W2-ADD-001 */)",
            "#![no_std]",
            "#![forbid(unsafe_code)]",
            "#[repr(transparent)]",
            "#[repr(C, align(64))]",
            "impl core::error::Error for DomainError {}",
        ],
    );
    assert_lacks(
        &erased,
        &[
            "let v0: i64 = 100i64;",
            "let v2: i64 =",
            "fused_checked_sum",
        ],
    );
    assert_masterpiece(&erased);

    let checked = emit_single_crate_rust0(&module, &[]);
    assert_has(
        &checked,
        &["100i64.checked_add(250).ok_or(DomainError::ArithmeticOverflow)"],
    );
    assert_lacks(&checked, &["Ok(100i64.checked_add", "let v2: i64 ="]);
    assert_masterpiece(&checked);
}

#[test]
fn ejected_three_zone_workspace_is_acyclic_and_passes_audit() {
    let (module, certs) = sample_module_with_add();
    let ws = emit_masterpiece_rust0(&module, &certs);
    for path in [
        "Cargo.toml",
        "core_domain/Cargo.toml",
        "core_domain/src/lib.rs",
        "app_workflow/Cargo.toml",
        "app_workflow/src/lib.rs",
        "host_runtime/Cargo.toml",
        "host_runtime/src/main.rs",
    ] {
        assert!(ws.files.contains_key(path), "missing file: {path}");
    }
    assert_has(
        &ws.files["Cargo.toml"],
        &[
            "[profile.release]",
            "opt-level = 3",
            "lto = \"fat\"",
            "codegen-units = 1",
        ],
    );
    assert_has(
        &ws.files["app_workflow/src/lib.rs"],
        &["use core_domain::{LedgerDesign, DomainError};"],
    );
    assert_has(
        &ws.files["host_runtime/src/main.rs"],
        &[
            "Untrusted<T>",
            "pub fn validate<F, E>",
            "catch_unwind",
            "HostPanicErr",
            "core_domain::main_entry",
        ],
    );
    assert_ws_masterpiece(&ws);
}

#[test]
fn auditor_rejects_forbidden_patterns_and_reduces_bps() {
    let bad = "pub fn bad(x: Option<i64>) -> i64 {\n    #[allow(dead_code)]\n    let _map: HashMap<i64, i64> = HashMap::new();\n    unsafe { x.unwrap() }\n}\n";
    let report = audit_rust0_masterpiece(bad);
    assert!(!report.is_masterpiece() && report.score_bps < MASTERPIECE_MAX_BPS);
    let ids: BTreeSet<&str> = report.violations.iter().map(|v| v.rule_id).collect();
    for rule in ["R01", "R02", "R03", "R04", "R07", "R15"] {
        assert!(ids.contains(rule));
    }
}

#[test]
fn token_auditor_blocks_whitespace_evasion_and_ignores_raw_strings() {
    let evasive = "#![forbid(unsafe_code)]\n#[ allow(dead_code)]\npub fn sneaky(x: Option<i64>) -> i64 {\n    let _ = core :: mem :: forget(x);\n    let _p = std :: ptr :: null::<u8>();\n    unsafe\n    { x . unwrap ( ) }\n}\n";
    let report = audit_rust0_masterpiece(evasive);
    let ids: BTreeSet<&str> = report.violations.iter().map(|v| v.rule_id).collect();
    for rule in ["R02", "R03", "R04", "R06"] {
        assert!(ids.contains(rule), "missing {rule} in {ids:?}");
    }

    let safe_raw = "#![no_std]\n#![forbid(unsafe_code)]\n/// Raw string containing forbidden tokens must not trigger false positives.\n#[must_use = \"domain result must be handled\"]\npub const fn demo() -> &'static str {\n    // unsafe { mem::forget(std::ptr::null::<u8>()) }\n    let _ch = '{';\n    r#\"unsafe { mem :: forget(0); std :: ptr :: null(); #[allow(all)] x.unwrap(); panic!() }\"#\n}\n";
    let ok = audit_rust0_for_zone(safe_raw, RustZoneProfile::ZoneA);
    assert!(
        ok.is_masterpiece(),
        "unexpected violations: {:?}",
        ok.violations
    );
}

#[test]
fn zone_specific_auditor_enforces_zone_a_b_c_contracts() {
    let (module, _) =
        super::part2::build_fib_module("zone_audit_demo", CmpPred::LtS, 2, true, None);
    let ws = emit_masterpiece_rust0(&module, &[]);
    assert!(
        audit_rust0_for_zone(&ws.files["core_domain/src/lib.rs"], RustZoneProfile::ZoneA)
            .is_masterpiece()
    );
    assert!(
        audit_rust0_for_zone(&ws.files["app_workflow/src/lib.rs"], RustZoneProfile::ZoneB)
            .is_masterpiece()
    );
    assert!(
        audit_rust0_for_zone(
            &ws.files["host_runtime/src/main.rs"],
            RustZoneProfile::ZoneC
        )
        .is_masterpiece()
    );
    assert!(ws.files["Cargo.toml"].contains("panic = \"unwind\""));

    let bad_za = "#![forbid(unsafe_code)]\nuse std::panic::catch_unwind;\n#[must_use]\npub fn bad() -> i64 { let _ = catch_unwind(|| 1); 0 }\n";
    let za_rep = audit_rust0_for_zone(bad_za, RustZoneProfile::ZoneA);
    let za_ids: BTreeSet<&str> = za_rep.violations.iter().map(|v| v.rule_id).collect();
    for rule in ["ZA01", "ZA02", "ZA03"] {
        assert!(za_ids.contains(rule), "missing {rule} in {za_ids:?}");
    }

    let bad_zc = "#![forbid(unsafe_code)]\n// panic = \"abort\"\n#[must_use]\npub fn run() -> i64 { let _ = std::panic::catch_unwind(|| 1); 0 }\n";
    let zc_rep = audit_rust0_for_zone(bad_zc, RustZoneProfile::ZoneC);
    assert!(zc_rep.violations.iter().any(|v| v.rule_id == "ZC01"));
}
