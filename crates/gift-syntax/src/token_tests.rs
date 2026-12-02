// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `token`.

use super::*;

#[test]
fn token_size_is_12_bytes() {
    assert_eq!(std::mem::size_of::<Token>(), 12);
}

#[test]
fn phf_table_has_21_unique_entries_and_zero_collisions() {
    assert_eq!(
        KW_PHF_TABLE.iter().filter(|slot| slot.is_some()).count(),
        21
    );
    for &(kw, expected_kind) in &ALL_KEYWORDS_21 {
        assert_eq!(
            kw_phf_lookup(kw),
            Some(expected_kind),
            "PHF lookup failed for `{kw}`"
        );
        assert!(expected_kind.is_keyword());
    }
}

#[test]
fn phf_rejects_non_keywords_and_legacy_words() {
    const NON_KEYWORDS: &[&str] = &[
        "",
        "a",
        "x",
        "let",
        "var",
        "if",
        "while",
        "loop",
        "return",
        "struct",
        "enum",
        "trait",
        "impl",
        "pub",
        "mut",
        "unsafe",
        "usize",
        "Type",
        "Fn",
        "TRUE",
        "FALSE",
        "continues",
        "within_scope",
        "by_ref",
        "in_place",
    ];
    for &word in NON_KEYWORDS {
        assert_eq!(kw_phf_lookup(word), None, "unexpected PHF hit for `{word}`");
    }
}

#[test]
fn keyword_tier_counts_match_clean_spec_v1() {
    let count = |p: fn(TokenKind) -> bool| ALL_KEYWORDS_21.iter().filter(|(_, k)| p(*k)).count();
    let (core, ctx, loop_only) = (
        count(TokenKind::is_core_keyword),
        count(TokenKind::is_contextual_keyword),
        count(TokenKind::is_loop_keyword),
    );
    assert_eq!(
        (core, ctx, loop_only, core + ctx + loop_only),
        (17, 2, 2, 21)
    );
}
