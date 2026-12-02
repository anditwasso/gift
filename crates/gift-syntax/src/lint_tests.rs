// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `lint`.

use super::*;

#[test]
fn triggers_all_core_hygiene_rules() {
    let src = format!(
        "// {}\npub fn process(x: Int) -> Int {{\n  bind x = (42)\n  bind unused_val = 10\n  when (x > 0) {{\n    bind z = ((x + 1))\n    z\n  }}\n}}\n@derive(Eq)\ntype Bad = Int;\n",
        "a".repeat(110)
    );
    let rules_hit: BTreeSet<LintRule> = LintEngine::new()
        .check("src/demo.gift", &src)
        .into_iter()
        .map(|f| f.rule)
        .collect();
    for expected in [
        LintRule::LineTooLong,
        LintRule::MissingPubDoc,
        LintRule::Shadowing,
        LintRule::UnusedBinding,
        LintRule::RedundantParens,
        LintRule::ForbiddenLegacySyntax,
    ] {
        assert!(rules_hit.contains(&expected));
    }
}

#[test]
fn suppression_directive_works_and_rejects_missing_reason() {
    let src = "// gift-lint: allow(missing_pub_doc, reason = \"internal test fixture\")\npub fn documented_by_suppression() -> Int { 1 }\n// gift-lint: allow(shadowing)\nfn bad_directive() -> Int { 1 }\n";
    let findings = LintEngine::new().check("src/suppress.gift", src);
    assert!(!findings.iter().any(|f| f.rule == LintRule::MissingPubDoc));
    assert!(
        findings
            .iter()
            .any(|f| f.rule == LintRule::InvalidLintDirective)
    );
}

#[test]
fn emits_deterministic_sarif_2_1_0_json() {
    let findings = LintEngine::new().check(
        "src/main.gift",
        "pub fn legacy() -> Int {\n  bind x = 1;\n  x\n}\n",
    );
    assert!(!findings.is_empty());
    let sarif_a = findings_to_sarif(&findings);
    assert_eq!(sarif_a, findings_to_sarif(&findings));
    for needle in [
        "\"version\": \"2.1.0\"",
        "sarif-2.1.0.json",
        "\"name\": \"gift-lint\"",
        "\"ruleId\": \"forbidden_legacy_syntax\"",
        "\"ruleId\": \"missing_pub_doc\"",
        "\"uri\": \"src/main.gift\"",
    ] {
        assert!(sarif_a.contains(needle));
    }
}

#[test]
fn ignores_legacy_tokens_inside_strings_and_line_comments() {
    let src = "/// Clean function mentioning legacy tokens only in strings and comments.\npub fn clean() -> String {\n  // legacy examples: @attr; /* block */ a?.b unsafe\n  \"@not_an_attr; /* not a comment */ a?.b unsafe\"\n}\n";
    let findings = LintEngine::new().check("src/clean.gift", src);
    assert!(
        findings.is_empty(),
        "expected no findings, got: {findings:?}"
    );
}
