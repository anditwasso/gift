// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `diag`.

use std::collections::HashSet;

use super::*;
use crate::span::{DebugSpan, FileId};

#[test]
fn exact_126_codes_unique_and_roundtrip() {
    assert_eq!(DiagCode::ALL.len(), 126);

    let mut seen = HashSet::new();
    let mut errors = 0usize;
    let mut warnings = 0usize;

    for &code in &DiagCode::ALL {
        let s = code.code_str();
        assert!(!s.is_empty());
        assert_eq!(code.as_str(), s);
        assert!(seen.insert(s), "duplicate code string: {s}");
        assert_eq!(DiagCode::from_code_str(s), Some(code));
        assert!(!code.category().is_empty());
        assert!(!code.summary().is_empty());
        match code.default_severity() {
            DiagSeverity::Error => errors += 1,
            DiagSeverity::Warning => warnings += 1,
            DiagSeverity::Note => panic!("unexpected Note default severity"),
        }
    }

    assert_eq!(seen.len(), 126);
    assert_eq!(errors, 118);
    assert_eq!(warnings, 8);
    assert_eq!(DiagCode::from_code_str("E-DOES-NOT-EXIST"), None);
}

#[test]
fn legacy_crosswalk_orthogonal_routing_and_prefix_normalization() {
    const CASES: &[(&str, Option<DiagCode>)] = &[
        // Direct canonical matches
        ("E-LEX-BIDI", Some(DiagCode::ELexBidi)),
        ("E-LEX-NO-BLOCK-COMMENT", Some(DiagCode::ELexNoBlockComment)),
        ("E-TYP-POLY-RECURSION", Some(DiagCode::ETypPolyRecursion)),
        ("E-DIST-CALM-VIOLATION", Some(DiagCode::EDistCalmViolation)),
        // 10 mandatory misrouted legacy code corrections
        ("E-LEX-FORBIDDEN-AT", Some(DiagCode::ELexNoAt)),
        ("E-SYN-FORBIDDEN-SEMICOLON", Some(DiagCode::ELexNoSemi)),
        ("E-SYN-NO-SEMICOLON", Some(DiagCode::ELexNoSemi)),
        (
            "E-SYN-FORBIDDEN-BLOCK-COMMENT",
            Some(DiagCode::ELexNoBlockComment),
        ),
        ("E-SYN-FORBIDDEN-OPT-CHAIN", Some(DiagCode::ELexNoOptChain)),
        (
            "E-SYN-LOOP-CTRL-OUTSIDE-LOOP",
            Some(DiagCode::ESynLoopCtrlOutside),
        ),
        ("E-SYN-BIDI-TROJAN", Some(DiagCode::ELexBidi)),
        ("E-MEM-STACK-OVERFLOW", Some(DiagCode::EMemStackBound)),
        (
            "E-MOD-WILDCARD-IMPORT-FORBIDDEN",
            Some(DiagCode::ESynWildcardImport),
        ),
        ("E-PKG-CYCLIC-DEPENDENCY", Some(DiagCode::EModPkgCycle)),
        // Orthogonal domain mappings (zero cross-domain credit-assignment collapse)
        ("E-CAP-BUDGET-EXCEEDED", Some(DiagCode::ECapBudgetExceeded)),
        ("E-EFF-ROW-MISMATCH", Some(DiagCode::EEffRowMismatch)),
        ("E-EFF-UNDECLARED", Some(DiagCode::EEffUndeclared)),
        ("E-EFF-CPS-IN-NONCPS", Some(DiagCode::EEffCpsInNoncps)),
        (
            "E-OBS-UNBOUNDED-CARDINALITY",
            Some(DiagCode::EObsUnboundedCardinality),
        ),
        (
            "E-PKG-DIAMOND-CONFLICT",
            Some(DiagCode::EPkgDiamondConflict),
        ),
        (
            "E-SEC-TAINT-UNVALIDATED-INGRESS",
            Some(DiagCode::ESecTaintUnvalidatedIngress),
        ),
        ("E-SEC-SECRET-LEAKAGE", Some(DiagCode::ESecSecretLeakage)),
        ("E-SEC-ZONE-C-FFI-IN-ZONE-A", Some(DiagCode::EZoneBoundary)),
        (
            "E-TYP-NON-EXHAUSTIVE-MATCH",
            Some(DiagCode::ETypNonExhaustive),
        ),
        ("E-TYP-ARG-MISMATCH", Some(DiagCode::ETypMismatch)),
        ("E-TYP-ARG-ARITY", Some(DiagCode::ETypArityMismatch)),
        ("E-TYP-UNKNOWN-IDENT", Some(DiagCode::ETypUnknownIdent)),
        ("E-TYP-MISSING-FIELD", Some(DiagCode::ETypMissingField)),
        ("E-VER-PROOF-LAUNDERING", Some(DiagCode::EVerLaunder)),
        ("E-VER-PROOF-TIMEOUT", Some(DiagCode::EVerTimeout)),
        (
            "E-VER-COUNTEREXAMPLE-FOUND",
            Some(DiagCode::EVerCounterexample),
        ),
        ("E-VIS-ESCAPE", Some(DiagCode::EVisLeak)),
        ("W-DEAD-CODE", Some(DiagCode::WDeadCode)),
        ("W-OWN-LAYOUT-WIDENED", Some(DiagCode::WOwnLayoutWidened)),
        ("W-MONO-QUOTA-FN", Some(DiagCode::WMonoQuota)),
        // Prefix & case/underscore normalization
        ("  gift-e_lex_bidi  ", Some(DiagCode::ELexBidi)),
        ("ERR-ZONE-BOUNDARY", Some(DiagCode::EZoneBoundary)),
        ("WARN-MEM-FALSE-SHARING", Some(DiagCode::WMemFalseSharing)),
        ("E-TYPE-AMBIGUOUS", Some(DiagCode::ETypAmbiguous)),
        ("E-ZON-BOUNDARY", Some(DiagCode::EZoneBoundary)),
        (
            "GIFT-E-CAP-BUDGET-EXCEEDED",
            Some(DiagCode::ECapBudgetExceeded),
        ),
        // Retired legacy codes return None
        ("E-CHK-TYPE-MISMATCH", None),
        ("E-SSOT-LEAN-001", None),
        ("E-UNKNOWN-CODE", None),
    ];
    for &(input, expected) in CASES {
        assert_eq!(legacy_crosswalk(input), expected, "input: {input}");
    }
}

#[test]
fn legacy_crosswalk_anti_collapse_and_detailed_subcode_preservation() {
    // Verify orthogonal domains do not collapse onto unrelated catch-alls.
    assert_ne!(
        legacy_crosswalk("W-DEAD-CODE"),
        Some(DiagCode::WDecideAmbiguous)
    );
    assert_ne!(
        legacy_crosswalk("E-OBS-UNBOUNDED-CARDINALITY"),
        Some(DiagCode::EObsSecretLeak)
    );
    assert_ne!(
        legacy_crosswalk("E-SEC-TAINT-UNVALIDATED-INGRESS"),
        Some(DiagCode::ESecExposeCps)
    );
    assert_ne!(
        legacy_crosswalk("E-MEM-STACK-OVERFLOW"),
        Some(DiagCode::EMemAtomicZone)
    );
    assert_ne!(
        legacy_crosswalk("E-VER-PROOF-TIMEOUT"),
        Some(DiagCode::EVerLaunder)
    );
    for lex_code in [
        "E-SYN-LEX-INVALID-ESCAPE",
        "E-SYN-LEX-UNEXPECTED-CHAR",
        "E-SYN-LEX-UNTERMINATED-COMMENT",
        "E-SYN-LEX-UNTERMINATED-STRING",
    ] {
        assert_eq!(
            legacy_crosswalk(lex_code),
            Some(DiagCode::ELexInvalidLiteral),
            "lexical error {lex_code} must stay in 01_lexer"
        );
    }

    // Exact match preserves `exact = true`.
    let exact = legacy_crosswalk_detailed("W-DEAD-CODE").expect("mapped");
    assert_eq!(exact.canonical, DiagCode::WDeadCode);
    assert_eq!(exact.legacy_subcode, "W-DEAD-CODE");
    assert!(exact.exact);

    // Grouped subcode preserves `exact = false` and exact `legacy_subcode`.
    let sub = legacy_crosswalk_detailed("E-VER-COUNTEREXAMPLE-FOUND").expect("mapped");
    assert_eq!(sub.canonical, DiagCode::EVerCounterexample);
    assert_eq!(sub.legacy_subcode, "E-VER-COUNTEREXAMPLE-FOUND");
    assert!(!sub.exact);

    // Every entry in LEGACY_GROUPS must be unique and non-empty.
    let mut seen = HashSet::new();
    for &(_target, codes) in LEGACY_GROUPS {
        for &code in codes {
            assert!(seen.insert(code), "duplicate legacy code: {code}");
        }
    }
    assert_eq!(seen.len(), 111);
}

#[test]
fn diagnostic_bag_operations_and_sorting() {
    let mut bag = DiagnosticBag::new();
    assert!(bag.is_empty());
    assert!(!bag.has_errors());

    let s1 = Span::new(FileId(1), 20, 25).expect("valid span");
    let s0 = DebugSpan::new(0, 8).expect("valid span");

    bag.push(
        Diagnostic::new(DiagCode::WMemFalseSharing, s1, "possible false sharing")
            .with_note("align fields to 64B cache line")
            .with_fix_hint("insert padding field"),
    );
    assert!(!bag.has_errors());
    assert_eq!(bag.warning_count(), 1);
    assert_eq!(bag.error_count(), 0);

    bag.emit(
        DiagCode::ELexDoubleUnderscore,
        s0,
        "double underscore identifier is reserved",
    );
    assert!(bag.has_errors());
    assert_eq!(bag.len(), 2);
    assert_eq!(bag.error_count(), 1);
    assert_eq!(bag.warning_count(), 1);

    bag.sort_deterministic();
    assert_eq!(bag.as_slice()[0].code, DiagCode::ELexDoubleUnderscore);
    assert_eq!(bag.as_slice()[1].code, DiagCode::WMemFalseSharing);
}

#[test]
fn sarif_2_1_0_serialization_escaping_and_determinism() {
    let src = "let a = \"hi\"\nlet 😀 = __bad\n";
    let line_index = LineIndex::with_uri(src, "src/example.gift");

    // "__bad" on line 1 starts after "let 😀 = " (4 + 4 + 3 = 11 bytes from line 1 start 13 => 24..29)
    let bad_start = src.find("__bad").expect("found __bad") as u32;
    let bad_end = bad_start + 5;
    let span1 = Span::new(FileId(0), bad_start, bad_end).expect("valid span");
    let span2 = Span::new(FileId(0), 0, 3).expect("valid span");

    let d1 = Diagnostic::new(
        DiagCode::ELexDoubleUnderscore,
        span1,
        "reserved \"__bad\" path\\name\nwith\ttab\u{07}bell",
    )
    .with_note("note 1: avoid `__*`")
    .with_fix_hint("rename to `bad`");
    let d2 = Diagnostic::warning(DiagCode::WMemFalseSharing, span2, "cache-line sharing");
    let d3 = Diagnostic::new(DiagCode::ELexDoubleUnderscore, span1, "duplicate rule id");

    let sarif_a = to_sarif_json(&[d1.clone(), d2.clone(), d3.clone()], &line_index);
    let sarif_b = to_sarif_json(&[d1, d2, d3], &line_index);

    assert_eq!(sarif_a, sarif_b);

    const EXPECTED_SUBSTRINGS: &[&str] = &[
        "\"version\":\"2.1.0\"",
        "\"$schema\":\"https://json.schemastore.org/sarif-2.1.0.json\"",
        "\"uri\":\"src/example.gift\"",
        "reserved \\\"__bad\\\" path\\\\name\\nwith\\ttab\\u0007bell",
        // 1-based line 2, UTF-16 column: "let " (4) + "😀" (2) + " = " (3) = 9 -> 1-based col 10
        "\"startLine\":2,\"startColumn\":10,\"endLine\":2,\"endColumn\":15",
        "\"notes\":[\"note 1: avoid `__*`\"]",
        "\"fixHint\":\"rename to `bad`\"",
    ];
    for &needle in EXPECTED_SUBSTRINGS {
        assert!(
            sarif_a.contains(needle),
            "missing SARIF substring: {needle}"
        );
    }

    // Deduplicated rules: E-LEX-DOUBLE-UNDERSCORE appears once in rules (id field)
    assert_eq!(
        sarif_a
            .matches("\"id\":\"E-LEX-DOUBLE-UNDERSCORE\"")
            .count(),
        1
    );
    assert_eq!(sarif_a.matches("\"id\":\"W-MEM-FALSE-SHARING\"").count(), 1);
    assert_eq!(
        sarif_a
            .matches("\"ruleId\":\"E-LEX-DOUBLE-UNDERSCORE\"")
            .count(),
        2
    );

    let empty = to_sarif_json(&[], &line_index);
    assert!(empty.contains("\"rules\":[]"));
    assert!(empty.contains("\"results\":[]"));
}
