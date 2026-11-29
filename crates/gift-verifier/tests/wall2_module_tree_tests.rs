// SPDX-License-Identifier: MPL-2.0

use std::collections::BTreeMap;

use gift_verifier::error_codes::{
    ERR_W2_EXTERNAL_MOD, ERR_W2_MACRO, ERR_W2_MODULE_TREE, ERR_W2_STACK_OVERFLOW,
    ERR_W2_UNKNOWN_TYPE_SIZE, ERR_W2_UNSAFE,
};
use gift_verifier::rust0_ast_verifier::{
    Rust0Config, verify_rust0_crate_tree, verify_rust0_source,
};

fn source_tree(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(path, source)| ((*path).to_owned(), (*source).to_owned()))
        .collect()
}

#[test]
fn resolves_aliased_functions_in_the_crate_wide_stack_model() {
    let files = source_tree(&[
        (
            "src/lib.rs",
            "mod domain; use crate::domain::answer as evaluate; pub fn entry() -> i128 { evaluate() }",
        ),
        ("src/domain.rs", "pub fn answer() -> i128 { 42 }"),
    ]);
    let reports = verify_rust0_crate_tree(&files, &root("src/lib.rs"), Rust0Config::default())
        .expect("the imported function has a unique module identity");
    let report = &reports[0];
    assert_eq!(report.function_count, 2);
    let entry = report.local_frame_bytes["crate::entry"];
    let answer = report.local_frame_bytes["crate::domain::answer"];
    assert_eq!(report.max_call_chain_stack_bytes, entry + answer);
}

#[test]
fn composes_frame_budgets_across_module_boundaries() {
    let files = source_tree(&[
        (
            "src/lib.rs",
            "mod domain; pub fn entry(value: [u8; 64]) { domain::consume(value); }",
        ),
        (
            "src/domain.rs",
            "pub fn consume(value: [u8; 64]) { let _ = value; }",
        ),
    ]);
    let config = Rust0Config {
        max_stack_bytes: 200,
        ..Rust0Config::default()
    };
    let violations = verify_rust0_crate_tree(&files, &root("src/lib.rs"), config)
        .expect_err("the composed model stack must respect the configured budget");
    assert!(violations.iter().any(|violation| {
        violation.code == ERR_W2_STACK_OVERFLOW
            && violation.context == "crate::entry"
            && violation.detail.contains("transitive call-chain")
    }));
}

#[test]
fn resolves_distinct_same_named_types_through_explicit_import_aliases() {
    let files = source_tree(&[
        ("src/lib.rs", "mod left; mod right; mod logic;"),
        ("src/left.rs", "pub struct Counter { pub value: u8 }"),
        (
            "src/right.rs",
            "pub struct Counter { pub value: [u8; 128] }",
        ),
        (
            "src/logic.rs",
            "use crate::left::Counter as Small; use crate::right::Counter as Large; pub fn small(value: Small) -> Small { value } pub fn large(value: Large) -> Large { value }",
        ),
    ]);
    let reports = verify_rust0_crate_tree(&files, &root("src/lib.rs"), Rust0Config::default())
        .expect("imports select exact type declarations independent of simple-name collisions");
    assert!(
        reports[0].local_frame_bytes["crate::logic::large"]
            > reports[0].local_frame_bytes["crate::logic::small"]
    );
}

#[test]
fn does_not_import_unique_type_definitions_implicitly() {
    let files = source_tree(&[
        ("src/lib.rs", "mod domain; mod logic;"),
        ("src/domain.rs", "pub struct Amount { pub value: u8 }"),
        (
            "src/logic.rs",
            "pub fn consume(value: Amount) { let _ = value; }",
        ),
    ]);
    let violations = verify_rust0_crate_tree(&files, &root("src/lib.rs"), Rust0Config::default())
        .expect_err("a type outside lexical scope requires an import");
    assert!(
        violations
            .iter()
            .any(|violation| violation.code == ERR_W2_UNKNOWN_TYPE_SIZE)
    );
}

fn root(path: &str) -> Vec<String> {
    vec![path.to_owned()]
}

#[test]
fn verifies_nested_external_modules_from_the_exact_virtual_tree() {
    let files = source_tree(&[
        ("src/lib.rs", "#![forbid(unsafe_code)]\npub mod domain;\n"),
        ("src/domain/mod.rs", "//! Domain module.\npub mod types;\n"),
        (
            "src/domain/types.rs",
            "pub struct Amount { pub value: u32 }\n",
        ),
    ]);

    let reports = verify_rust0_crate_tree(&files, &root("src/lib.rs"), Rust0Config::default())
        .expect("all exact nested module sources should be resolved and verified");
    assert_eq!(reports.len(), 1);
}

#[test]
fn rejects_unresolved_and_ambiguous_modules() {
    let missing = source_tree(&[("src/lib.rs", "mod absent;\n")]);
    let violations = verify_rust0_crate_tree(&missing, &root("src/lib.rs"), Rust0Config::default())
        .expect_err("an absent child module must fail closed");
    assert_eq!(violations[0].code, ERR_W2_MODULE_TREE);
    assert!(violations[0].detail.contains("no source file"));

    let ambiguous = source_tree(&[
        ("src/lib.rs", "mod child;\n"),
        ("src/child.rs", "pub fn from_file() {}\n"),
        ("src/child/mod.rs", "pub fn from_mod() {}\n"),
    ]);
    let violations =
        verify_rust0_crate_tree(&ambiguous, &root("src/lib.rs"), Rust0Config::default())
            .expect_err("two candidates for one module must fail closed");
    assert_eq!(violations[0].code, ERR_W2_MODULE_TREE);
    assert!(violations[0].detail.contains("ambiguous"));
}

#[test]
fn rejects_path_overrides_and_unreachable_rust_files() {
    let overridden = source_tree(&[
        ("src/lib.rs", "#[path = \"../outside.rs\"] mod outside;\n"),
        ("outside.rs", "pub fn outside() {}\n"),
    ]);
    let violations =
        verify_rust0_crate_tree(&overridden, &root("src/lib.rs"), Rust0Config::default())
            .expect_err("path overrides must not escape the standard module resolver");
    assert_eq!(violations[0].code, ERR_W2_MODULE_TREE);
    assert!(violations[0].detail.contains("override"));

    let orphan = source_tree(&[
        ("src/lib.rs", "pub fn safe() {}\n"),
        ("src/unreachable.rs", "pub fn unchecked() {}\n"),
    ]);
    let violations = verify_rust0_crate_tree(&orphan, &root("src/lib.rs"), Rust0Config::default())
        .expect_err("every Rust file must belong to a verified crate root");
    assert_eq!(violations[0].code, ERR_W2_MODULE_TREE);
    assert!(violations[0].detail.contains("not reachable"));
}

#[test]
fn applies_wall2_rules_to_every_resolved_child_source() {
    let files = source_tree(&[
        ("src/lib.rs", "mod child;\n"),
        (
            "src/child.rs",
            "pub fn forbidden() { unsafe { let _value = 1; } }\n",
        ),
    ]);
    let violations = verify_rust0_crate_tree(&files, &root("src/lib.rs"), Rust0Config::default())
        .expect_err("unsafe constructs in child modules must be checked");
    assert!(
        violations
            .iter()
            .any(|violation| violation.code == ERR_W2_UNSAFE)
    );
}

#[test]
fn standalone_verifier_still_rejects_external_modules_without_a_tree() {
    let violations = verify_rust0_source("mod child;\n", Rust0Config::default())
        .expect_err("single-source verification cannot authorize unseen module contents");
    assert!(
        violations
            .iter()
            .any(|violation| violation.code == ERR_W2_EXTERNAL_MOD)
    );
}

#[test]
fn native_binary_root_allows_output_macros_but_still_rejects_panics() {
    let roots = vec!["src/lib.rs".to_owned(), "src/main.rs".to_owned()];
    let files = source_tree(&[
        ("src/lib.rs", "pub fn answer() -> i128 { 42 }\n"),
        (
            "src/main.rs",
            "fn main() { println!(\"{}\", library::answer()); eprintln!(\"done\"); }\n",
        ),
    ]);
    let reports = verify_rust0_crate_tree(&files, &roots, Rust0Config::default())
        .expect("explicit binary crate root may print through stdout/stderr");
    assert_eq!(reports.len(), 2);

    let files = source_tree(&[
        ("src/lib.rs", "pub fn answer() -> i128 { 42 }\n"),
        ("src/main.rs", "fn main() { panic!(\"no\"); }\n"),
    ]);
    let violations = verify_rust0_crate_tree(&files, &roots, Rust0Config::default())
        .expect_err("host output policy must not allow panic macros");
    assert!(
        violations
            .iter()
            .any(|violation| violation.code == ERR_W2_MACRO)
    );
}

#[test]
fn resolves_unique_type_definitions_across_external_modules() {
    let files = source_tree(&[
        ("src/lib.rs", "mod domain;\nmod logic;\n"),
        ("src/domain.rs", "pub struct Counter { pub value: i128 }\n"),
        (
            "src/logic.rs",
            "use crate::domain::Counter;\npub fn new_counter(value: i128) -> Counter { Counter { value } }\n",
        ),
    ]);
    verify_rust0_crate_tree(&files, &root("src/lib.rs"), Rust0Config::default())
        .expect("a unique crate-local type must contribute its proven layout across modules");
}

#[test]
fn fails_closed_when_external_module_type_names_are_ambiguous() {
    let files = source_tree(&[
        ("src/lib.rs", "mod left;\nmod right;\nmod logic;\n"),
        ("src/left.rs", "pub struct Counter { pub value: u8 }\n"),
        (
            "src/right.rs",
            "pub struct Counter { pub value: [u8; 128] }\n",
        ),
        (
            "src/logic.rs",
            "pub fn consume(value: Counter) -> Counter { value }\n",
        ),
    ]);
    let violations = verify_rust0_crate_tree(&files, &root("src/lib.rs"), Rust0Config::default())
        .expect_err("ambiguous crate-wide type names must not guess a stack layout");
    assert!(violations.iter().any(|violation| {
        violation.code == ERR_W2_UNKNOWN_TYPE_SIZE && violation.detail.contains("Counter")
    }));
}
