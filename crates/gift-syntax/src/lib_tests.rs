// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `lib`.

use super::*;
use std::collections::BTreeSet;

#[test]
fn frozen_21_keywords_sum_and_unique() {
    assert_eq!(GLOBAL_KEYWORDS_17.len(), 17);
    assert_eq!(CONTEXTUAL_KEYWORDS_2.len(), 2);
    assert_eq!(LOOP_ONLY_KEYWORDS_2.len(), 2);
    assert_eq!(FROZEN_KEYWORD_COUNT, 21);

    let mut seen = BTreeSet::new();
    for kw in GLOBAL_KEYWORDS_17
        .iter()
        .chain(CONTEXTUAL_KEYWORDS_2.iter())
        .chain(LOOP_ONLY_KEYWORDS_2.iter())
    {
        assert!(seen.insert(*kw), "duplicate keyword found: {kw}");
        assert!(is_frozen_keyword(kw));
        assert_eq!(classify_ident(kw), IdentClass::LowerIdent);
    }
    assert_eq!(seen.len(), 21);
    assert!(!is_frozen_keyword("let"));
    assert!(!is_frozen_keyword("unsafe"));
}

#[test]
fn ident_classification_and_double_underscore_rejection() {
    assert_eq!(classify_ident("order_id"), IdentClass::LowerIdent);
    assert_eq!(classify_ident("_helper"), IdentClass::LowerIdent);
    assert_eq!(classify_ident("_0tmp"), IdentClass::LowerIdent);
    assert!(is_file_private_ident("_helper"));
    assert!(!is_file_private_ident("order_id"));

    assert_eq!(classify_ident("OrderState"), IdentClass::UpperIdent);
    assert_eq!(classify_ident("_PrivateType"), IdentClass::UpperIdent);
    assert!(is_file_private_ident("_PrivateType"));

    assert_eq!(classify_ident("_"), IdentClass::Underscore);
    assert!(!is_file_private_ident("_"));

    assert_eq!(classify_ident("__"), IdentClass::DoubleUnderscoreError);
    assert_eq!(
        classify_ident("__internal"),
        IdentClass::DoubleUnderscoreError
    );
    assert_eq!(classify_ident("__Type"), IdentClass::DoubleUnderscoreError);
    assert_eq!(validate_ident("__internal"), Err(E_LEX_DOUBLE_UNDERSCORE));

    assert_eq!(classify_ident(""), IdentClass::Invalid);
    assert_eq!(classify_ident("9lives"), IdentClass::Invalid);
    assert_eq!(classify_ident("a-b"), IdentClass::Invalid);
    assert_eq!(classify_ident("café"), IdentClass::Invalid);
    assert_eq!(validate_ident("9lives"), Err(E_LEX_INVALID_IDENT));
}

#[test]
fn asi_state_delimiter_and_continuation_rules() {
    let mut asi = AsiState::new();
    assert!(!asi.on_newline(false));

    asi.on_token(true);
    assert!(!asi.on_newline(is_asi_continuation_token("|>")));
    assert_eq!(asi.mode, AsiMode::CanTerm);

    assert!(asi.on_newline(is_asi_continuation_token("(")));
    assert_eq!(asi.mode, AsiMode::Start);

    asi.push_delim(DelimKind::Paren);
    asi.on_token(true);
    assert!(asi.suppresses_virtual_semi());
    assert!(!asi.on_newline(false));

    // Brace nested inside Paren re-enables VirtualSemi emission.
    asi.push_delim(DelimKind::Brace);
    asi.on_token(true);
    assert!(!asi.suppresses_virtual_semi());
    assert!(asi.on_newline(false));

    assert!(asi.pop_delim(DelimKind::Brace));
    assert!(asi.suppresses_virtual_semi());
    assert!(!asi.on_newline(false));

    assert!(asi.pop_delim(DelimKind::Paren));
    assert!(!asi.suppresses_virtual_semi());
    assert!(asi.on_newline(false));
}
