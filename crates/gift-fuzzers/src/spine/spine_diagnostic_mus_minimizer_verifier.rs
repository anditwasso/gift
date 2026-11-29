// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! MARCO Minimal Unsatisfiable Core (MUS) Extraction, Multi-Error Recovery,
//! and Fix-It Self-Healing Convergence Verifier for Gift v1.0.
//!
//! Mechanically verifies two core diagnostic soundness properties across all 8
//! canonical Gift v1.0 error prefixes (`E-SYN`, `E-TYP`, `E-EFF`, `E-OWN`,
//! `E-PAT`, `E-COH`, `E-VER`, `E-PKG`):
//!
//!
//!   **Fix-It Self-Healing Convergence (`verify_fix_it_self_healing_convergence`)**:
//!    Executes a deterministic suite of 26 broken `.gift` programs spanning all
//!    8 canonical prefixes, verifies each emits a proof-grade `UnifiedDiagnostic`
//!    (canonical code, derivation chain, witness/counterexample, and `fix_hint`),
//!    applies the deterministic fix-it patch, and verifies the healed program
//!    passes both `spine_check_source` and `spine_build_source` to emit a clean
//!    `#![forbid(unsafe_code)]` Rust 2024 crate.
//!
//!   **Multi-Error Accumulation & MARCO MUS Isolation (`verify_multi_error_mus_isolation`)**:
//!    Tests composite `.gift` programs containing 2 to 4 independent errors across
//!    different functions and `design` declarations, runs MARCO-style minimal
//!    unsatisfiable core slicing (`extract_minimal_failing_declaration_slices`),
//!    and verifies both:
//!
//!   Removing all isolated failing MUS declarations leaves a valid `.gift`
//!      kernel (Maximally Satisfiable Subset) that passes `spine_check_source`.
//!
//!   Every isolated MUS declaration slice alone reproduces its exact canonical
//!      `UnifiedDiagnostic` and is minimal with respect to context declarations.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules only
//!
//!   Strictly deterministic `BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Rust 2024 edition compliant

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use gift_v1_frontend::diagnostic_catalog_ssot::{ERR_E_SYN_NO_AT_ATTR, ERR_E_TYP_MISSING_FIELD};
use gift_v1_frontend::diagnostics_constitution::lookup_code;
use gift_v1_frontend::parse;
use gift_v1_frontend::spine_driver::{UnifiedDiagnostic, spine_build_source, spine_check_source};
use gift_v1_frontend::spine_stage3_thir::{ThirDiagnostic, check_program_with_protocol_coherence};
use gift_v1_frontend::unified_check_pipeline::{DeepCheckFinding, run_full_deep_check};

const ERR_E_COH_OVERLAP: &str = "E-COH-OVERLAP";
const ERR_E_COH_UNKNOWN_METHOD: &str = "E-COH-UNKNOWN-METHOD";
const ERR_E_COH_UNKNOWN_PROTOCOL: &str = "E-COH-UNKNOWN-PROTOCOL";
const ERR_E_EFF_CONTAINMENT: &str = "E-EFF-CONTAINMENT";
const ERR_E_EFF_PURE_VIOLATION: &str = "E-EFF-PURE-VIOLATION";
const ERR_E_OWN_STACK_OVERFLOW_BOUND: &str = "E-OWN-STACK-OVERFLOW-BOUND";
const ERR_E_PKG_UNRESOLVED_MODULE: &str = "E-PKG-UNRESOLVED-MODULE";
const ERR_E_SYN_UNTERMINATED_STRING: &str = "E-SYN-UNTERMINATED-STRING";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNKNOWN_FIELD: &str = "E-TYP-UNKNOWN-FIELD";
const ERR_E_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";
const ERR_E_VER_CONSERVATION_VIOLATED: &str = "E-VER-CONSERVATION-VIOLATED";
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";

/// All 8 canonical Gift v1.0 diagnostic prefixes verified by this module.
pub const CANONICAL_8_PREFIXES: [&str; 8] = [
    "E-SYN", "E-TYP", "E-EFF", "E-OWN", "E-PAT", "E-COH", "E-VER", "E-PKG",
];

/// Aggregated verification report for Fix-It Self-Healing Convergence and
/// MARCO Minimal Unsatisfiable Core (MUS) isolation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusAndFixItReport {
    pub fix_it_cases_tested: usize,
    pub fix_it_self_healed_to_clean_rust0: usize,
    pub prefixes_healed: BTreeSet<String>,
    pub composite_mus_programs_tested: usize,
    pub minimal_cores_isolated: usize,
    pub all_minimality_invariants_held: bool,
    pub failures: Vec<String>,
}

/// Summary of Part 1 (Fix-It Self-Healing Convergence).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixItConvergenceReport {
    pub cases_tested: usize,
    pub self_healed_to_clean_rust0: usize,
    pub prefixes_healed: BTreeSet<String>,
    pub failures: Vec<String>,
}

/// Summary of Part 2 (Multi-Error Accumulation & MARCO MUS Isolation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusIsolationReport {
    pub composite_programs_tested: usize,
    pub minimal_cores_isolated: usize,
    pub all_minimality_invariants_held: bool,
    pub failures: Vec<String>,
}

/// A deterministic broken `.gift` program paired with its expected canonical
/// diagnostic prefix/code and machine-applicable fix-it replacement.
#[derive(Debug, Clone, Copy)]
struct FixItCase {
    name: &'static str,
    prefix: &'static str,
    expected_code: &'static str,
    file_name: &'static str,
    crate_name: &'static str,
    broken_source: &'static str,
    find_pattern: &'static str,
    replacement: &'static str,
}

/// A composite `.gift` program with multiple independent errors in separate
/// top-level declarations, used to verify multi-error accumulation and MARCO MUS isolation.
#[derive(Debug, Clone, Copy)]
struct CompositeMusCase {
    name: &'static str,
    file_name: &'static str,
    source: &'static str,
    expected_prefixes: &'static [&'static str],
    expect_direct_multi_error_accumulation: bool,
}

/// Classification of a top-level `.gift` declaration for MARCO MUS slicing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopLevelDeclKind {
    Module,
    Use,
    Type,
    Effect,
    Fn,
    Design,
    Spec,
    Other,
}

/// A single top-level `.gift` declaration slice extracted from source text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TopLevelDecl {
    kind: TopLevelDeclKind,
    text: String,
}

impl TopLevelDecl {
    /// Returns `true` for shared module/type/effect context declarations that
    /// define the schema referenced by executable functions and designs.
    fn is_context_schema(&self) -> bool {
        matches!(
            self.kind,
            TopLevelDeclKind::Module | TopLevelDeclKind::Type | TopLevelDeclKind::Effect
        )
    }
}

// ============================================================================
// Proof-Grade Diagnostic Normalization & 8-Prefix Oracle Helpers
// ============================================================================

/// Extracts a concrete witness/counterexample or backtick-quoted offending
/// token/path from a [`UnifiedDiagnostic`].
fn extract_witness_or_offending_token(diag: &UnifiedDiagnostic) -> Option<String> {
    if let Some(ref w) = diag.witness {
        let trimmed = w.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    let mut tokens: Vec<String> = Vec::new();
    for text in
        std::iter::once(diag.message.as_str()).chain(diag.derivation.iter().map(String::as_str))
    {
        let mut rest = text;
        while let Some(open) = rest.find('`') {
            let after_open = &rest[open + 1..];
            if let Some(close) = after_open.find('`') {
                let candidate = after_open[..close].trim();
                if !candidate.is_empty() && !tokens.iter().any(|t| t == candidate) {
                    tokens.push(candidate.to_string());
                }
                rest = &after_open[close + 1..];
            } else {
                break;
            }
        }
    }

    if !tokens.is_empty() {
        Some(format!("offending token/path: {}", tokens.join(", ")))
    } else {
        None
    }
}

/// Ensures a [`UnifiedDiagnostic`] carries a populated `witness` if one can be
/// derived from its offending backtick-quoted token or path.
fn normalize_unified_diagnostic(mut diag: UnifiedDiagnostic) -> UnifiedDiagnostic {
    if diag.witness.is_none() {
        diag.witness = extract_witness_or_offending_token(&diag);
    }
    diag
}

/// Lifts a Stage 3 strict protocol-coherence [`ThirDiagnostic`] into a
/// proof-grade [`UnifiedDiagnostic`].
fn thir_diag_to_unified(file_name: &str, d: ThirDiagnostic) -> UnifiedDiagnostic {
    let raw = UnifiedDiagnostic {
        code: d.code,
        stage: "stage3_protocol_coherence".to_string(),
        file: file_name.to_string(),
        line: d.span.line.max(1),
        col: d.span.col.max(1),
        message: d.message,
        derivation: d.derivation,
        witness: None,
        fix_hint: d.fix_hint,
    };
    normalize_unified_diagnostic(raw)
}

/// Lifts a deep ownership / static stack-bound [`DeepCheckFinding`] into a
/// proof-grade [`UnifiedDiagnostic`].
fn deep_finding_to_unified(file_name: &str, f: DeepCheckFinding) -> UnifiedDiagnostic {
    let line = f.line.max(1);
    let col = f.col.max(1);
    let fix_hint = if !f.fix_hint.trim().is_empty() {
        f.fix_hint
    } else {
        lookup_code(&f.code)
            .map(|spec| spec.fix_hint.to_string())
            .unwrap_or_else(|| {
                "Break unbounded recursion or replace it with a bounded `for` loop.".to_string()
            })
    };
    let mut derivation = vec![format!(
        "static ownership and stack-bound analysis on `{file_name}` at line {line}, col {col}"
    )];
    if !f.plain_explanation.trim().is_empty() {
        derivation.push(f.plain_explanation);
    }

    let raw = UnifiedDiagnostic {
        code: f.code,
        stage: "stage4_deep_ownership".to_string(),
        file: file_name.to_string(),
        line,
        col,
        message: f.message,
        derivation,
        witness: None,
        fix_hint,
    };
    let mut normalized = normalize_unified_diagnostic(raw);
    if normalized.witness.is_none() {
        normalized.witness = Some(format!("{file_name}:{line}:{col}"));
    }
    normalized
}

/// Runs the unified single-spine checker (`spine_check_source`) augmented with
/// strict protocol-coherence (`E-COH-*`) and static stack-bound ownership
/// (`E-OWN-*`) checks over real `.gift` source text.
fn check_source_all_8_prefixes(
    file_name: &str,
    source: &str,
) -> Result<(), Vec<UnifiedDiagnostic>> {
    let mut diags: Vec<UnifiedDiagnostic> = Vec::new();

    if let Err(spine_diags) = spine_check_source(file_name, source) {
        diags.extend(spine_diags.into_iter().map(normalize_unified_diagnostic));
    }

    if let Ok(program) = parse(source)
        && let Err(coh_diags) = check_program_with_protocol_coherence(&program)
    {
        for d in coh_diags {
            if d.code.starts_with("E-COH-")
                && !diags
                    .iter()
                    .any(|existing| existing.code == d.code && existing.message == d.message)
            {
                diags.push(thir_diag_to_unified(file_name, d));
            }
        }
    }

    let deep = run_full_deep_check(file_name, source);
    if !deep.passed {
        for f in deep.findings {
            if f.code.starts_with("E-OWN-")
                && !diags
                    .iter()
                    .any(|existing| existing.code == f.code && existing.message == f.message)
            {
                diags.push(deep_finding_to_unified(file_name, f));
            }
        }
    }

    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

/// Selects the best matching diagnostic for `(prefix, expected_code)`:
/// exact code first, then any diagnostic starting with `"{prefix}-"`.
fn select_matching_diagnostic<'a>(
    diags: &'a [UnifiedDiagnostic],
    prefix: &str,
    expected_code: &str,
) -> Option<&'a UnifiedDiagnostic> {
    if !expected_code.is_empty()
        && let Some(d) = diags.iter().find(|d| d.code == expected_code)
    {
        return Some(d);
    }
    let prefix_dash = format!("{prefix}-");
    diags.iter().find(|d| d.code.starts_with(&prefix_dash))
}

/// Checks whether a [`UnifiedDiagnostic`] satisfies all proof-grade criteria:
/// valid source span, non-empty derivation chain, concrete witness, and non-empty fix hint.
fn is_proof_grade_diagnostic(diag: &UnifiedDiagnostic) -> bool {
    let has_span = !diag.file.trim().is_empty() && diag.line >= 1 && diag.col >= 1;
    let has_derivation =
        !diag.derivation.is_empty() && diag.derivation.iter().all(|s| !s.trim().is_empty());
    let has_witness = diag
        .witness
        .as_deref()
        .is_some_and(|w| !w.trim().is_empty());
    let has_fix_hint = !diag.fix_hint.trim().is_empty();
    has_span && has_derivation && has_witness && has_fix_hint
}

// ============================================================================
// Part 1: Deterministic 26-Case Fix-It Self-Healing Convergence Suite
// ============================================================================

/// Deterministic suite of 26 broken `.gift` programs spanning all 8 canonical
/// error prefixes (`E-SYN`, `E-TYP`, `E-EFF`, `E-OWN`, `E-PAT`, `E-COH`,
/// `E-VER`, `E-PKG`), each paired with a machine-applicable fix-it patch.
const FIX_IT_CASES: &[FixItCase] = &[
    // -------------------------------------------------------------------------
    // 1. E-SYN (4 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "syn_no_at_attr",
        prefix: "E-SYN",
        expected_code: ERR_E_SYN_NO_AT_ATTR,
        file_name: "fix_syn_at.gift",
        crate_name: "fix_syn_at",
        broken_source: "@pure fn f() -> Int {\n    1\n}\n",
        find_pattern: "@pure ",
        replacement: "",
    },
    FixItCase {
        name: "syn_missing_module_semicolon",
        prefix: "E-SYN",
        expected_code: "",
        file_name: "fix_syn_semi.gift",
        crate_name: "fix_syn_semi",
        broken_source: "module demo.semi\nfn f() -> Int {\n    1\n}\n",
        find_pattern: "module demo.semi",
        replacement: "module demo.semi;",
    },
    FixItCase {
        name: "syn_unterminated_string",
        prefix: "E-SYN",
        expected_code: ERR_E_SYN_UNTERMINATED_STRING,
        file_name: "fix_syn_str.gift",
        crate_name: "fix_syn_str",
        broken_source: "fn bad_str() -> Int {\n    let s = \"unterminated;\n    1\n}\n",
        find_pattern: "\"unterminated;",
        replacement: "\"unterminated\";",
    },
    FixItCase {
        name: "syn_unclosed_brace",
        prefix: "E-SYN",
        expected_code: "",
        file_name: "fix_syn_brace.gift",
        crate_name: "fix_syn_brace",
        broken_source: "fn unclosed(x: Int) -> Int {\n    let y = x +? 1;\n    y\n",
        find_pattern: "    y\n",
        replacement: "    y\n}\n",
    },
    // -------------------------------------------------------------------------
    // 2. E-TYP (4 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "typ_return_mismatch",
        prefix: "E-TYP",
        expected_code: ERR_E_TYP_MISMATCH,
        file_name: "fix_typ_ret.gift",
        crate_name: "fix_typ_ret",
        broken_source: "fn bad_ret(x: Int) -> Bool {\n    x +? 1\n}\n",
        find_pattern: "-> Bool",
        replacement: "-> Int",
    },
    FixItCase {
        name: "typ_missing_record_field",
        prefix: "E-TYP",
        expected_code: ERR_E_TYP_MISSING_FIELD,
        file_name: "fix_typ_missing_field.gift",
        crate_name: "fix_typ_missing_field",
        broken_source: "type Pair = { a: Int, b: Int };\nfn mk() -> Pair {\n    Pair { a: 1 }\n}\n",
        find_pattern: "Pair { a: 1 }",
        replacement: "Pair { a: 1, b: 2 }",
    },
    FixItCase {
        name: "typ_unknown_record_field",
        prefix: "E-TYP",
        expected_code: ERR_E_TYP_UNKNOWN_FIELD,
        file_name: "fix_typ_unknown_field.gift",
        crate_name: "fix_typ_unknown_field",
        broken_source: "type Pair = { a: Int, b: Int };\nfn rd(p: Pair) -> Int {\n    p.nonexistent\n}\n",
        find_pattern: "p.nonexistent",
        replacement: "p.a",
    },
    FixItCase {
        name: "typ_unknown_enum_variant",
        prefix: "E-TYP",
        expected_code: ERR_E_TYP_UNKNOWN_VARIANT,
        file_name: "fix_typ_unknown_variant.gift",
        crate_name: "fix_typ_unknown_variant",
        broken_source: "type Color = Red | Blue;\nfn pick() -> Color {\n    Color.Green\n}\n",
        find_pattern: "Color.Green",
        replacement: "Color.Red",
    },
    // -------------------------------------------------------------------------
    // 3. E-EFF (3 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "eff_pure_fn_performs_db",
        prefix: "E-EFF",
        expected_code: ERR_E_EFF_PURE_VIOLATION,
        file_name: "fix_eff_pure.gift",
        crate_name: "fix_eff_pure",
        broken_source: "effect Db {\n    fn write(amount: Int) -> Int;\n}\nfn pure_writer(amount: Int) -> Int {\n    Db.write(amount)\n}\n",
        find_pattern: "fn pure_writer(amount: Int) -> Int {",
        replacement: "fn pure_writer(amount: Int) -> Int with Db {",
    },
    FixItCase {
        name: "eff_containment_missing_db",
        prefix: "E-EFF",
        expected_code: ERR_E_EFF_CONTAINMENT,
        file_name: "fix_eff_containment.gift",
        crate_name: "fix_eff_containment",
        broken_source: "effect Db {\n    fn write(amount: Int) -> Int;\n}\neffect Log {\n    fn emit(code: Int) -> Int;\n}\nfn partial_eff(amount: Int) -> Int with Log {\n    Db.write(amount)\n}\n",
        find_pattern: "with Log {",
        replacement: "with Log, Db {",
    },
    FixItCase {
        name: "eff_transitive_callee_leak",
        prefix: "E-EFF",
        expected_code: ERR_E_EFF_PURE_VIOLATION,
        file_name: "fix_eff_transitive.gift",
        crate_name: "fix_eff_transitive",
        broken_source: "effect Net {\n    fn send(packet: Int) -> Int;\n}\nfn send_helper(packet: Int) -> Int with Net {\n    Net.send(packet)\n}\nfn pure_caller(packet: Int) -> Int {\n    send_helper(packet)\n}\n",
        find_pattern: "fn pure_caller(packet: Int) -> Int {",
        replacement: "fn pure_caller(packet: Int) -> Int with Net {",
    },
    // -------------------------------------------------------------------------
    // 4. E-OWN (3 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "own_unconditional_self_recursion",
        prefix: "E-OWN",
        expected_code: ERR_E_OWN_STACK_OVERFLOW_BOUND,
        file_name: "fix_own_self_rec.gift",
        crate_name: "fix_own_self_rec",
        broken_source: "fn spin(x: Int) -> Int {\n    spin(x +? 1)\n}\n",
        find_pattern: "spin(x +? 1)",
        replacement: "x +? 1",
    },
    FixItCase {
        name: "own_mutual_recursion_cycle",
        prefix: "E-OWN",
        expected_code: ERR_E_OWN_STACK_OVERFLOW_BOUND,
        file_name: "fix_own_mutual_rec.gift",
        crate_name: "fix_own_mutual_rec",
        broken_source: "fn ping(x: Int) -> Int {\n    pong(x +? 1)\n}\nfn pong(x: Int) -> Int {\n    ping(x +? 1)\n}\n",
        find_pattern: "ping(x +? 1)",
        replacement: "x +? 1",
    },
    FixItCase {
        name: "own_conditional_unbounded_recursion",
        prefix: "E-OWN",
        expected_code: ERR_E_OWN_STACK_OVERFLOW_BOUND,
        file_name: "fix_own_cond_rec.gift",
        crate_name: "fix_own_cond_rec",
        broken_source: "fn countdown(n: Int) -> Int {\n    if n <= 0 {\n        0\n    } else {\n        countdown(n -? 1)\n    }\n}\n",
        find_pattern: "countdown(n -? 1)",
        replacement: "n -? 1",
    },
    // -------------------------------------------------------------------------
    // 5. E-PAT (3 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "pat_missing_single_variant",
        prefix: "E-PAT",
        expected_code: "",
        file_name: "fix_pat_single.gift",
        crate_name: "fix_pat_single",
        broken_source: "type Kind = A | B | C;\nfn classify(k: Kind) -> Int {\n    match k {\n        Kind.A => 1,\n        Kind.B => 2\n    }\n}\n",
        find_pattern: "Kind.B => 2",
        replacement: "Kind.B => 2,\n        Kind.C => 3",
    },
    FixItCase {
        name: "pat_missing_multiple_variants",
        prefix: "E-PAT",
        expected_code: "",
        file_name: "fix_pat_multi.gift",
        crate_name: "fix_pat_multi",
        broken_source: "type Lifecycle = Init | Active | Closed;\nfn tag(s: Lifecycle) -> Int {\n    match s {\n        Lifecycle.Init => 0\n    }\n}\n",
        find_pattern: "Lifecycle.Init => 0",
        replacement: "Lifecycle.Init => 0,\n        Lifecycle.Active => 1,\n        Lifecycle.Closed => 2",
    },
    FixItCase {
        name: "pat_nested_match_missing_variant",
        prefix: "E-PAT",
        expected_code: "",
        file_name: "fix_pat_nested.gift",
        crate_name: "fix_pat_nested",
        broken_source: "type Role = Admin | User;\ntype Action = Read | Write | Delete;\nfn authorize(r: Role, a: Action) -> Int {\n    match r {\n        Role.Admin => 1,\n        Role.User => match a {\n            Action.Read => 1,\n            Action.Write => 0\n        }\n    }\n}\n",
        find_pattern: "Action.Write => 0",
        replacement: "Action.Write => 0,\n            Action.Delete => 0",
    },
    // -------------------------------------------------------------------------
    // 6. E-COH (3 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "coh_duplicate_record_overlap",
        prefix: "E-COH",
        expected_code: ERR_E_COH_OVERLAP,
        file_name: "fix_coh_overlap.gift",
        crate_name: "fix_coh_overlap",
        broken_source: "type Account = { balance: Int };\ntype Account = { balance: Int };\nfn read_bal(a: Account) -> Int {\n    a.balance\n}\n",
        find_pattern: "type Account = { balance: Int };\ntype Account = { balance: Int };",
        replacement: "type Account = { balance: Int };",
    },
    FixItCase {
        name: "coh_unknown_protocol_in_with",
        prefix: "E-COH",
        expected_code: ERR_E_COH_UNKNOWN_PROTOCOL,
        file_name: "fix_coh_unknown_proto.gift",
        crate_name: "fix_coh_unknown_proto",
        broken_source: "fn send_alert(x: Int) -> Int with MissingProto {\n    x +? 1\n}\n",
        find_pattern: "with MissingProto ",
        replacement: "",
    },
    FixItCase {
        name: "coh_unknown_effect_method",
        prefix: "E-COH",
        expected_code: ERR_E_COH_UNKNOWN_METHOD,
        file_name: "fix_coh_unknown_method.gift",
        crate_name: "fix_coh_unknown_method",
        broken_source: "effect Store {\n    fn put(v: Int) -> Int;\n}\nfn save(v: Int) -> Int with Store {\n    Store.missing_op(v)\n}\n",
        find_pattern: "Store.missing_op(v)",
        replacement: "Store.put(v)",
    },
    // -------------------------------------------------------------------------
    // 7. E-VER (3 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "ver_conservation_leak",
        prefix: "E-VER",
        expected_code: ERR_E_VER_CONSERVATION_VIOLATED,
        file_name: "fix_ver_leak.gift",
        crate_name: "fix_ver_leak",
        broken_source: "design LeakingVault {\n    state alice: Int = 1000;\n    state bob: Int = 0;\n    on Leak(amt: Int) when alice >= 100 {\n        alice = alice -? 100;\n        bob = bob +? 95;\n    }\n    spec must alice >= 0;\n    spec must bob >= 0;\n    spec conserves alice + bob;\n}\n",
        find_pattern: "bob = bob +? 95;",
        replacement: "bob = bob +? 100;",
    },
    FixItCase {
        name: "ver_nonneg_constant_underflow",
        prefix: "E-VER",
        expected_code: ERR_E_VER_NONNEG_VIOLATED,
        file_name: "fix_ver_const_underflow.gift",
        crate_name: "fix_ver_const_underflow",
        broken_source: "design UnderflowVault {\n    state alice: Int = 1000;\n    state bob: Int = 0;\n    on Withdraw(amt: Int) when alice >= 40 {\n        alice = alice -? 100;\n        bob = bob +? 100;\n    }\n    spec must alice >= 0;\n    spec must bob >= 0;\n    spec conserves alice + bob;\n}\n",
        find_pattern: "when alice >= 40",
        replacement: "when alice >= 100",
    },
    FixItCase {
        name: "ver_nonneg_symbolic_underflow",
        prefix: "E-VER",
        expected_code: ERR_E_VER_NONNEG_VIOLATED,
        file_name: "fix_ver_sym_underflow.gift",
        crate_name: "fix_ver_sym_underflow",
        broken_source: "design SymbolicUnderflowVault {\n    state alice: Int = 1000;\n    state bob: Int = 0;\n    on Drain(amt: Int) when alice >= 50 {\n        alice = alice -? amt;\n        bob = bob +? amt;\n    }\n    spec must alice >= 0;\n    spec must bob >= 0;\n    spec conserves alice + bob;\n}\n",
        find_pattern: "when alice >= 50",
        replacement: "when alice >= amt",
    },
    // -------------------------------------------------------------------------
    // 8. E-PKG (3 cases)
    // -------------------------------------------------------------------------
    FixItCase {
        name: "pkg_unresolved_module_entry",
        prefix: "E-PKG",
        expected_code: ERR_E_PKG_UNRESOLVED_MODULE,
        file_name: "fix_pkg_entry.gift",
        crate_name: "fix_pkg_entry",
        broken_source: "module app.entry;\nuse missing.dep.helper;\npub fn main() -> Int {\n    1\n}\n",
        find_pattern: "use missing.dep.helper;\n",
        replacement: "",
    },
    FixItCase {
        name: "pkg_unresolved_module_client",
        prefix: "E-PKG",
        expected_code: ERR_E_PKG_UNRESOLVED_MODULE,
        file_name: "fix_pkg_client.gift",
        crate_name: "fix_pkg_client",
        broken_source: "module ledger.client;\nuse ghost.crypto.sign;\npub fn fee(x: Int) -> Int {\n    x +? 1\n}\n",
        find_pattern: "use ghost.crypto.sign;\n",
        replacement: "",
    },
    FixItCase {
        name: "pkg_unresolved_module_billing",
        prefix: "E-PKG",
        expected_code: ERR_E_PKG_UNRESOLVED_MODULE,
        file_name: "fix_pkg_billing.gift",
        crate_name: "fix_pkg_billing",
        broken_source: "module billing.invoice;\nuse nonexistent.tax.rate;\ntype Amount = { cents: Int };\npub fn total(a: Amount) -> Int {\n    a.cents\n}\n",
        find_pattern: "use nonexistent.tax.rate;\n",
        replacement: "",
    },
];

/// Applies a deterministic single-occurrence fix-it replacement to `source`.
fn apply_fix_it_patch(source: &str, find_pattern: &str, replacement: &str) -> Option<String> {
    if !source.contains(find_pattern) {
        return None;
    }
    Some(source.replacen(find_pattern, replacement, 1))
}

/// Part 1: Mechanically verifies Fix-It Self-Healing Convergence across all 26
/// broken `.gift` cases spanning all 8 canonical diagnostic prefixes.
pub fn verify_fix_it_self_healing_convergence() -> FixItConvergenceReport {
    let mut self_healed = 0usize;
    let mut prefixes_healed = BTreeSet::new();
    let mut failures = Vec::new();

    for case in FIX_IT_CASES {
        let step_result = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            // 1. Broken source must be rejected with a proof-grade diagnostic matching prefix/code.
            let broken_diags = match check_source_all_8_prefixes(case.file_name, case.broken_source)
            {
                Ok(()) => {
                    return Err(format!(
                        "[{}] expected `{}` rejection on broken source, but check passed",
                        case.name, case.prefix
                    ));
                }
                Err(diags) => diags,
            };

            let matched =
                select_matching_diagnostic(&broken_diags, case.prefix, case.expected_code)
                    .ok_or_else(|| {
                        let codes: Vec<&str> =
                            broken_diags.iter().map(|d| d.code.as_str()).collect();
                        format!(
                            "[{}] expected diagnostic with prefix `{}` (code `{}`), got {:?}",
                            case.name, case.prefix, case.expected_code, codes
                        )
                    })?;

            if !is_proof_grade_diagnostic(matched) {
                return Err(format!(
                    "[{}] diagnostic `{}` is not proof-grade (missing span/derivation/witness/fix_hint)",
                    case.name, matched.code
                ));
            }

            // 2. Apply the deterministic fix-it patch.
            let patched =
                apply_fix_it_patch(case.broken_source, case.find_pattern, case.replacement)
                    .ok_or_else(|| {
                        format!(
                            "[{}] fix-it pattern `{}` not found in broken source",
                            case.name, case.find_pattern
                        )
                    })?;

            // 3. Re-run 8-prefix check, spine_check_source, AND spine_build_source on patched source.
            if let Err(post_diags) = check_source_all_8_prefixes(case.file_name, &patched) {
                let codes: Vec<&str> = post_diags.iter().map(|d| d.code.as_str()).collect();
                return Err(format!(
                    "[{}] patched source still failed 8-prefix check with {:?}",
                    case.name, codes
                ));
            }

            if let Err(spine_errs) = spine_check_source(case.file_name, &patched) {
                let codes: Vec<&str> = spine_errs.iter().map(|d| d.code.as_str()).collect();
                return Err(format!(
                    "[{}] patched source failed spine_check_source with {:?}",
                    case.name, codes
                ));
            }

            let built =
                spine_build_source(case.crate_name, case.file_name, &patched).map_err(|errs| {
                    let codes: Vec<&str> = errs.iter().map(|d| d.code.as_str()).collect();
                    format!(
                        "[{}] patched source failed spine_build_source with {:?}",
                        case.name, codes
                    )
                })?;

            if !built
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
            {
                return Err(format!(
                    "[{}] emitted Rust-0 lib.rs missing `#![forbid(unsafe_code)]`",
                    case.name
                ));
            }
            if !built
                .rust_artifact
                .cargo_toml
                .contains("edition = \"2024\"")
            {
                return Err(format!(
                    "[{}] emitted Cargo.toml missing `edition = \"2024\"`",
                    case.name
                ));
            }

            Ok(())
        }));

        match step_result {
            Ok(Ok(())) => {
                self_healed += 1;
                prefixes_healed.insert(case.prefix.to_string());
            }
            Ok(Err(msg)) => failures.push(msg),
            Err(_) => failures.push(format!(
                "[{}] panicked during fix-it verification",
                case.name
            )),
        }
    }

    FixItConvergenceReport {
        cases_tested: FIX_IT_CASES.len(),
        self_healed_to_clean_rust0: self_healed,
        prefixes_healed,
        failures,
    }
}

// ============================================================================
// Part 2: MARCO Minimal Unsatisfiable Core (MUS) Slicer & Multi-Error Isolation
// ============================================================================

/// Classifies a trimmed top-level declaration snippet by its leading keyword.
fn classify_top_level_decl(trimmed: &str) -> TopLevelDeclKind {
    let head = trimmed
        .strip_prefix("pub ")
        .map(str::trim_start)
        .unwrap_or(trimmed);

    if head.starts_with("module ") {
        TopLevelDeclKind::Module
    } else if head.starts_with("use ") {
        TopLevelDeclKind::Use
    } else if head.starts_with("type ") {
        TopLevelDeclKind::Type
    } else if head.starts_with("effect ") {
        TopLevelDeclKind::Effect
    } else if head.starts_with("fn ") {
        TopLevelDeclKind::Fn
    } else if head.starts_with("design ") {
        TopLevelDeclKind::Design
    } else if head.starts_with("spec ") {
        TopLevelDeclKind::Spec
    } else {
        TopLevelDeclKind::Other
    }
}

/// Splits a `.gift` source file into top-level declarations while respecting
/// nested `{ ... }` blocks, string literals, and `//` / `/* ... */` comments.
fn split_top_level_declarations(source: &str) -> Vec<TopLevelDecl> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut decls: Vec<TopLevelDecl> = Vec::new();

    let mut i = 0usize;
    let mut brace_depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut decl_start: Option<usize> = None;

    while i < len {
        let b = bytes[i];

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }

        if in_block_comment {
            if b == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        // Comment starts outside strings.
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            in_block_comment = true;
            i += 2;
            continue;
        }

        if decl_start.is_none() {
            if b.is_ascii_whitespace() {
                i += 1;
                continue;
            }
            decl_start = Some(i);
        }

        match b {
            b'"' => {
                in_string = true;
                i += 1;
            }
            b'{' => {
                brace_depth += 1;
                i += 1;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                if brace_depth == 0
                    && let Some(start) = decl_start
                {
                    let snippet = source[start..=i].trim();
                    let kind = classify_top_level_decl(snippet);
                    // Record declarations (`type Pair = { ... };`) end at the trailing `;`.
                    if kind != TopLevelDeclKind::Type {
                        decls.push(TopLevelDecl {
                            kind,
                            text: snippet.to_string(),
                        });
                        decl_start = None;
                    }
                }
                i += 1;
            }
            b';' => {
                if brace_depth == 0
                    && let Some(start) = decl_start
                {
                    let snippet = source[start..=i].trim();
                    if !snippet.is_empty() {
                        decls.push(TopLevelDecl {
                            kind: classify_top_level_decl(snippet),
                            text: snippet.to_string(),
                        });
                    }
                    decl_start = None;
                }
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    if let Some(start) = decl_start {
        let tail = source[start..].trim();
        if !tail.is_empty() {
            decls.push(TopLevelDecl {
                kind: classify_top_level_decl(tail),
                text: tail.to_string(),
            });
        }
    }

    decls
}

/// Joins a slice of declarations with newline separators.
fn join_decls(decls: &[&TopLevelDecl]) -> String {
    let mut out = String::new();
    for (idx, d) in decls.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&d.text);
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Extracts the ordered set of canonical error codes from a diagnostic list.
fn diag_code_set(diags: &[UnifiedDiagnostic]) -> BTreeSet<String> {
    diags.iter().map(|d| d.code.clone()).collect()
}

/// MARCO-style shrink step: starting from `active_context + [failing_decl]`,
/// iteratively removes every context declaration whose omission still reproduces
/// the exact same canonical error code set, yielding a minimal unsatisfiable
/// core (MUS).
fn shrink_to_minimal_core(
    context_decls: &[&TopLevelDecl],
    failing_decl: &TopLevelDecl,
    target_codes: &BTreeSet<String>,
) -> (String, Vec<UnifiedDiagnostic>) {
    let mut kept_context: Vec<&TopLevelDecl> = context_decls.to_vec();
    let mut best_diags: Vec<UnifiedDiagnostic> = Vec::new();

    let mut idx = 0usize;
    while idx < kept_context.len() {
        let mut trial: Vec<&TopLevelDecl> = Vec::with_capacity(kept_context.len());
        for (j, &ctx) in kept_context.iter().enumerate() {
            if j != idx {
                trial.push(ctx);
            }
        }
        trial.push(failing_decl);
        let trial_src = join_decls(&trial);

        match spine_check_source("mus_shrink.gift", &trial_src) {
            Err(trial_diags) if diag_code_set(&trial_diags) == *target_codes => {
                kept_context.remove(idx);
                best_diags = trial_diags
                    .into_iter()
                    .map(normalize_unified_diagnostic)
                    .collect();
            }
            _ => {
                idx += 1;
            }
        }
    }

    let mut final_decls = kept_context;
    final_decls.push(failing_decl);
    let final_src = join_decls(&final_decls);

    if best_diags.is_empty()
        && let Err(diags) = spine_check_source("mus_final.gift", &final_src)
    {
        best_diags = diags
            .into_iter()
            .map(normalize_unified_diagnostic)
            .collect();
    }

    (final_src, best_diags)
}

/// MARCO Minimal Unsatisfiable Core (MUS) slicer over top-level `.gift`
/// declarations.
///
/// Isolates each independent minimal failing declaration slice `(slice_src, diags)`
/// such that:
///
///   Removing all isolated failing declarations leaves a valid `.gift` kernel
///   that passes `spine_check_source`, AND
///
///   Each isolated slice alone reproduces its exact canonical `UnifiedDiagnostic`(s)
///   and cannot be shrunk further by removing any context declaration without
///   losing or altering its canonical diagnostic code.
pub fn extract_minimal_failing_declaration_slices(
    source: &str,
) -> Vec<(String, Vec<UnifiedDiagnostic>)> {
    // If the whole program is already valid, there are zero failing MUS cores.
    if spine_check_source("mus_full.gift", source).is_ok() {
        return Vec::new();
    }

    let decls = split_top_level_declarations(source);
    let context_decls: Vec<&TopLevelDecl> =
        decls.iter().filter(|d| d.is_context_schema()).collect();
    let candidate_decls: Vec<&TopLevelDecl> =
        decls.iter().filter(|d| !d.is_context_schema()).collect();

    let mut cores: Vec<(String, Vec<UnifiedDiagnostic>)> = Vec::new();

    for cand in &candidate_decls {
        let mut slice_decls = context_decls.clone();
        slice_decls.push(*cand);
        let slice_src = join_decls(&slice_decls);

        if let Err(raw_diags) = spine_check_source("mus_candidate.gift", &slice_src) {
            let normalized: Vec<UnifiedDiagnostic> = raw_diags
                .into_iter()
                .map(normalize_unified_diagnostic)
                .collect();
            let target_codes = diag_code_set(&normalized);
            let (minimal_src, minimal_diags) =
                shrink_to_minimal_core(&context_decls, cand, &target_codes);
            cores.push((minimal_src, minimal_diags));
        }
    }

    // Fallback: if no non-schema candidate failed, the failure lies in a schema
    // declaration itself (e.g., malformed `module`, `type`, or `effect`).
    if cores.is_empty() {
        for ctx in &context_decls {
            let single_src = format!("{}\n", ctx.text);
            if let Err(raw_diags) = spine_check_source("mus_schema.gift", &single_src) {
                let normalized: Vec<UnifiedDiagnostic> = raw_diags
                    .into_iter()
                    .map(normalize_unified_diagnostic)
                    .collect();
                cores.push((single_src, normalized));
            }
        }
    }

    cores
}

/// Composite `.gift` programs containing 2 to 4 independent errors across
/// different functions, imports, and `design` state machines.
const COMPOSITE_MUS_CASES: &[CompositeMusCase] = &[
    CompositeMusCase {
        name: "composite_2_errors_typ_and_pat",
        file_name: "mus_composite_2.gift",
        source: r#"
module demo.mus2;
type Status = Open | Closed | Pending;
fn healthy_sum(a: Int, b: Int) -> Int {
    a +? b
}
fn f1_mismatch(x: Int) -> Bool {
    x +? 1
}
fn f2_non_exhaustive(s: Status) -> Int {
    match s {
        Status.Open => 1,
        Status.Closed => 2
    }
}
"#,
        expected_prefixes: &["E-TYP", "E-PAT"],
        expect_direct_multi_error_accumulation: true,
    },
    CompositeMusCase {
        name: "composite_3_errors_typ_eff_ver",
        file_name: "mus_composite_3a.gift",
        source: r#"
module demo.mus3a;
type Point = { x: Int, y: Int };
effect Db {
    fn write(v: Int) -> Int;
}
effect Log {
    fn emit(v: Int) -> Int;
}
fn healthy_double(n: Int) -> Int {
    n +? n
}
fn f1_missing_field() -> Point {
    Point { x: 10 }
}
fn f2_eff_containment(v: Int) -> Int with Log {
    Db.write(v)
}
design WeakEscrow {
    state alice: Int = 1000;
    state bob: Int = 0;
    on Withdraw(amt: Int) when alice >= 40 {
        alice = alice -? 100;
        bob = bob +? 100;
    }
    spec must alice >= 0;
    spec must bob >= 0;
    spec conserves alice + bob;
}
"#,
        expected_prefixes: &["E-TYP", "E-EFF", "E-VER"],
        expect_direct_multi_error_accumulation: false,
    },
    CompositeMusCase {
        name: "composite_3_errors_pkg_typ_eff",
        file_name: "mus_composite_3b.gift",
        source: r#"
module demo.mus3b;
use missing.dep.util;
type Color = Red | Blue;
effect Net {
    fn send(x: Int) -> Int;
}
fn healthy_id(x: Int) -> Int {
    x
}
fn f1_unknown_variant() -> Color {
    Color.Green
}
fn f2_pure_net(x: Int) -> Int {
    Net.send(x)
}
"#,
        expected_prefixes: &["E-PKG", "E-TYP", "E-EFF"],
        expect_direct_multi_error_accumulation: false,
    },
    CompositeMusCase {
        name: "composite_4_errors_typ_pat_eff_ver",
        file_name: "mus_composite_4.gift",
        source: r#"
module demo.mus4;
type Pair = { a: Int, b: Int };
type Kind = Alpha | Beta | Gamma;
effect Db {
    fn write(v: Int) -> Int;
}
fn healthy_add(x: Int, y: Int) -> Int {
    x +? y
}
fn f1_unknown_field(p: Pair) -> Int {
    p.ghost
}
fn f2_non_exhaustive(k: Kind) -> Int {
    match k {
        Kind.Alpha => 1,
        Kind.Beta => 2
    }
}
fn f3_unhandled_effect(v: Int) -> Int {
    Db.write(v)
}
design Vault {
    state alice: Int = 1000;
    state bob: Int = 0;
    on Leak(amt: Int) when alice >= 100 {
        alice = alice -? 100;
        bob = bob +? 95;
    }
    spec must alice >= 0;
    spec must bob >= 0;
    spec conserves alice + bob;
}
"#,
        expected_prefixes: &["E-TYP", "E-PAT", "E-EFF", "E-VER"],
        expect_direct_multi_error_accumulation: false,
    },
];

/// Part 2: Verifies multi-error accumulation and MARCO MUS isolation across all
/// composite `.gift` programs.
pub fn verify_multi_error_mus_isolation() -> MusIsolationReport {
    let mut minimal_cores_isolated = 0usize;
    let mut all_invariants_held = true;
    let mut failures = Vec::new();

    for case in COMPOSITE_MUS_CASES {
        let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<usize, String> {
            // 1. Composite program itself must fail spine_check_source.
            let full_diags = match spine_check_source(case.file_name, case.source) {
                Ok(_) => {
                    return Err(format!(
                        "[{}] composite program unexpectedly passed spine_check_source",
                        case.name
                    ));
                }
                Err(ds) => ds,
            };

            // When all errors live in Stage 3, verify spine_check_source does NOT
            // bail out on the first function's error.
            if case.expect_direct_multi_error_accumulation {
                for expected_prefix in case.expected_prefixes {
                    let prefix_dash = format!("{expected_prefix}-");
                    if !full_diags.iter().any(|d| d.code.starts_with(&prefix_dash)) {
                        let codes: Vec<&str> = full_diags.iter().map(|d| d.code.as_str()).collect();
                        return Err(format!(
                            "[{}] direct spine_check_source bailed early; missing `{expected_prefix}-*` in {:?}",
                            case.name, codes
                        ));
                    }
                }
            }

            // 2. Run MARCO MUS slicer.
            let cores = extract_minimal_failing_declaration_slices(case.source);
            if cores.len() != case.expected_prefixes.len() {
                return Err(format!(
                    "[{}] expected {} isolated MUS cores, found {}",
                    case.name,
                    case.expected_prefixes.len(),
                    cores.len()
                ));
            }

            // 3. Verify each isolated MUS reproduces its exact canonical diagnostic alone
            //    and satisfies minimality (removing any single declaration from the core
            //    either passes or alters the canonical error code set).
            let mut failing_decl_texts: BTreeSet<String> = BTreeSet::new();
            for (idx, ((slice_src, slice_diags), expected_prefix)) in
                cores.iter().zip(case.expected_prefixes.iter()).enumerate()
            {
                let prefix_dash = format!("{expected_prefix}-");
                if !slice_diags.iter().any(|d| d.code.starts_with(&prefix_dash)) {
                    let codes: Vec<&str> = slice_diags.iter().map(|d| d.code.as_str()).collect();
                    return Err(format!(
                        "[{}] MUS #{idx} expected `{expected_prefix}-*`, got {:?}",
                        case.name, codes
                    ));
                }

                // Exact standalone reproduction check.
                let rechecked = spine_check_source("mus_recheck.gift", slice_src);
                let recheck_diags = match rechecked {
                    Ok(_) => {
                        return Err(format!(
                            "[{}] MUS #{idx} passed when re-checked in isolation",
                            case.name
                        ));
                    }
                    Err(ds) => ds,
                };
                if diag_code_set(&recheck_diags) != diag_code_set(slice_diags) {
                    return Err(format!(
                        "[{}] MUS #{idx} did not reproduce exact diagnostic code set on standalone re-check",
                        case.name
                    ));
                }

                // Minimality check: dropping any single declaration from `slice_src`
                // must NOT reproduce the exact same canonical error code set.
                let slice_parts = split_top_level_declarations(slice_src);
                if let Some(last) = slice_parts.last() {
                    failing_decl_texts.insert(last.text.clone());
                }
                let expected_codes = diag_code_set(slice_diags);
                for drop_idx in 0..slice_parts.len() {
                    let reduced_refs: Vec<&TopLevelDecl> = slice_parts
                        .iter()
                        .enumerate()
                        .filter_map(|(j, d)| if j != drop_idx { Some(d) } else { None })
                        .collect();
                    if reduced_refs.is_empty() {
                        continue;
                    }
                    let reduced_src = join_decls(&reduced_refs);
                    if let Err(reduced_diags) =
                        spine_check_source("mus_min_check.gift", &reduced_src)
                        && diag_code_set(&reduced_diags) == expected_codes
                    {
                        return Err(format!(
                            "[{}] MUS #{idx} is not minimal: dropping decl #{drop_idx} still reproduced {:?}",
                            case.name, expected_codes
                        ));
                    }
                }
            }

            // 4. Removing all isolated failing MUS declarations must leave a valid `.gift`
            //    kernel (Maximally Satisfiable Subset) that passes `spine_check_source`.
            let all_decls = split_top_level_declarations(case.source);
            let kernel_refs: Vec<&TopLevelDecl> = all_decls
                .iter()
                .filter(|d| !failing_decl_texts.contains(&d.text))
                .collect();
            let kernel_src = join_decls(&kernel_refs);

            if let Err(kernel_errs) = spine_check_source("mus_kernel.gift", &kernel_src) {
                let codes: Vec<&str> = kernel_errs.iter().map(|d| d.code.as_str()).collect();
                return Err(format!(
                    "[{}] kernel after removing all failing MUS declarations still failed with {:?}",
                    case.name, codes
                ));
            }

            Ok(cores.len())
        }));

        match outcome {
            Ok(Ok(count)) => minimal_cores_isolated += count,
            Ok(Err(msg)) => {
                all_invariants_held = false;
                failures.push(msg);
            }
            Err(_) => {
                all_invariants_held = false;
                failures.push(format!(
                    "[{}] panicked during MUS isolation verification",
                    case.name
                ));
            }
        }
    }

    MusIsolationReport {
        composite_programs_tested: COMPOSITE_MUS_CASES.len(),
        minimal_cores_isolated,
        all_minimality_invariants_held: all_invariants_held && failures.is_empty(),
        failures,
    }
}

/// Runs the complete MARCO MUS Extraction, Multi-Error Recovery, and Fix-It
/// Self-Healing Convergence verification suite across all 8 canonical prefixes.
pub fn run_mus_and_fix_it_convergence_suite() -> MusAndFixItReport {
    let fix_it = verify_fix_it_self_healing_convergence();
    let mus = verify_multi_error_mus_isolation();

    let mut failures = fix_it.failures;
    failures.extend(mus.failures);

    MusAndFixItReport {
        fix_it_cases_tested: fix_it.cases_tested,
        fix_it_self_healed_to_clean_rust0: fix_it.self_healed_to_clean_rust0,
        prefixes_healed: fix_it.prefixes_healed,
        composite_mus_programs_tested: mus.composite_programs_tested,
        minimal_cores_isolated: mus.minimal_cores_isolated,
        all_minimality_invariants_held: mus.all_minimality_invariants_held,
        failures,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fix_it_self_healing_converges_100_percent_across_all_8_prefixes() {
        let rep = verify_fix_it_self_healing_convergence();

        assert!(
            rep.cases_tested >= 24,
            "expected at least 24 fix-it cases, got {}",
            rep.cases_tested
        );
        assert_eq!(
            rep.self_healed_to_clean_rust0, rep.cases_tested,
            "all fix-it cases must self-heal to clean Rust-0; failures: {:?}",
            rep.failures
        );
        assert_eq!(
            rep.prefixes_healed.len(),
            8,
            "expected all 8 canonical prefixes healed, got {:?}",
            rep.prefixes_healed
        );
        for prefix in CANONICAL_8_PREFIXES {
            assert!(
                rep.prefixes_healed.contains(prefix),
                "missing healed prefix `{prefix}`"
            );
        }
        assert!(
            rep.failures.is_empty(),
            "unexpected fix-it failures: {:?}",
            rep.failures
        );
    }

    #[test]
    fn mus_slicer_isolates_4_independent_errors_and_leaves_valid_kernel() {
        let composite = COMPOSITE_MUS_CASES[3].source;
        let cores = extract_minimal_failing_declaration_slices(composite);

        assert_eq!(
            cores.len(),
            4,
            "expected 4 independent minimal failing cores, found {}",
            cores.len()
        );

        let expected = ["E-TYP-", "E-PAT-", "E-EFF-", "E-VER-"];
        for (idx, ((slice_src, diags), prefix)) in cores.iter().zip(expected.iter()).enumerate() {
            assert!(
                diags.iter().any(|d| d.code.starts_with(prefix)),
                "core #{idx} expected `{prefix}*`, got {:?}",
                diags.iter().map(|d| &d.code).collect::<Vec<_>>()
            );
            let standalone = spine_check_source("recheck.gift", slice_src).unwrap_err();
            assert_eq!(
                diag_code_set(&standalone),
                diag_code_set(diags),
                "core #{idx} must reproduce exact diagnostic codes in isolation"
            );
        }
    }

    #[test]
    fn multi_error_mus_isolation_holds_all_minimality_invariants() {
        let rep = verify_multi_error_mus_isolation();

        assert!(
            rep.composite_programs_tested >= 4,
            "expected at least 4 composite MUS programs, got {}",
            rep.composite_programs_tested
        );
        assert!(
            rep.minimal_cores_isolated >= 12,
            "expected at least 12 isolated minimal cores, got {}",
            rep.minimal_cores_isolated
        );
        assert!(
            rep.all_minimality_invariants_held,
            "all MUS minimality invariants must hold; failures: {:?}",
            rep.failures
        );
        assert!(
            rep.failures.is_empty(),
            "unexpected MUS failures: {:?}",
            rep.failures
        );
    }

    #[test]
    fn clean_program_yields_zero_mus_cores() {
        let clean = r#"
module demo.clean;
type Pair = { a: Int, b: Int };
fn sum_pair(p: Pair) -> Int {
    p.a +? p.b
}
"#;
        let cores = extract_minimal_failing_declaration_slices(clean);
        assert!(
            cores.is_empty(),
            "clean .gift program must yield 0 MUS cores, got {}",
            cores.len()
        );
    }

    #[test]
    fn full_mus_and_fix_it_convergence_suite_passes_all_gates() {
        let rep = run_mus_and_fix_it_convergence_suite();

        assert!(rep.fix_it_cases_tested >= 24);
        assert_eq!(
            rep.fix_it_self_healed_to_clean_rust0,
            rep.fix_it_cases_tested
        );
        assert_eq!(rep.prefixes_healed.len(), 8);
        assert!(rep.composite_mus_programs_tested >= 4);
        assert!(rep.minimal_cores_isolated >= 12);
        assert!(rep.all_minimality_invariants_held);
        assert!(
            rep.failures.is_empty(),
            "suite failures: {:?}",
            rep.failures
        );
    }
}
