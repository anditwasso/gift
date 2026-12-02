// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `asi`.

use super::*;

fn run_tokens(raw: &[&str]) -> Vec<AsiStreamItem<String>> {
    let classified: Vec<_> = raw
        .iter()
        .map(|&t| (t.to_string(), classify_text(t)))
        .collect();
    AsiMachine::new()
        .process_stream(&classified)
        .expect("ASI stream should succeed")
}

fn count_virtual_semis(items: &[AsiStreamItem<String>]) -> usize {
    items
        .iter()
        .filter(|item| matches!(item, AsiStreamItem::VirtualSemi))
        .count()
}

#[test]
fn multiline_binary_expression_suppresses_virtual_semi() {
    const CASES: &[&[&str]] = &[
        &["a", "+", "\n", "b"],
        &["a", "\n", "+", "b"],
        &["x", "\n", "|>", "f", "\n", "??", "fallback"],
        &["p", "\n", "&&", "q", "\n", "==>", "r"],
    ];
    for &tokens in CASES {
        assert_eq!(count_virtual_semis(&run_tokens(tokens)), 0);
    }
}

#[test]
fn return_or_break_followed_by_newline_and_expr_inserts_virtual_semi() {
    let break_stream = run_tokens(&["break", "\n", "expr"]);
    assert_eq!(count_virtual_semis(&break_stream), 1);
    assert_eq!(
        break_stream,
        vec![
            AsiStreamItem::Token("break".into()),
            AsiStreamItem::VirtualSemi,
            AsiStreamItem::Token("\n".into()),
            AsiStreamItem::Token("expr".into()),
        ]
    );
    let return_stream = run_tokens(&["return", "\n", "expr"]);
    assert_eq!(count_virtual_semis(&return_stream), 1);
    assert_eq!(return_stream[1], AsiStreamItem::VirtualSemi);
}

#[test]
fn chained_method_calls_across_lines_and_comments() {
    let chained = run_tokens(&[
        "items",
        "\n",
        "// filter active",
        "\n",
        ".",
        "filter",
        "(",
        "pred",
        ")",
        "\n",
        ".",
        "map",
        "(",
        "f",
        ")",
        "\n",
        "next_stmt",
    ]);
    assert_eq!(count_virtual_semis(&chained), 1);
    let vs = chained
        .iter()
        .position(|x| matches!(x, AsiStreamItem::VirtualSemi))
        .unwrap();
    assert_eq!(chained[vs + 2], AsiStreamItem::Token("next_stmt".into()));
}

#[test]
fn parens_and_brackets_suppress_while_braces_enable_virtual_semi() {
    const CASES: &[(&[&str], usize)] = &[
        (&["f", "(", "a", "\n", "b", ")"], 0),
        (&["[", "1", "\n", "2", "]"], 0),
        (
            &[
                "map", "(", "{", "a", "\n", "b", "}", "\n", "c", ")", "\n", "d",
            ],
            2,
        ),
    ];
    for &(tokens, expected) in CASES {
        assert_eq!(count_virtual_semis(&run_tokens(tokens)), expected);
    }
}

#[test]
fn open_paren_or_bracket_on_next_line_does_not_suppress_virtual_semi() {
    for tokens in [
        &["foo", "\n", "(", "x", ")"][..],
        &["arr", "\n", "[", "0", "]"][..],
    ] {
        assert_eq!(count_virtual_semis(&run_tokens(tokens)), 1);
    }
}

#[test]
fn else_and_by_suppress_virtual_semi() {
    const CASES: &[&[&str]] = &[
        &["when", "cond", "{", "a", "}", "\n", "else", "{", "b", "}"],
        &["type", "Foo", "{", "x", ":", "Int", "}", "\n", "by", "Eq"],
    ];
    for &tokens in CASES {
        assert_eq!(count_virtual_semis(&run_tokens(tokens)), 0);
    }
}

#[test]
fn multiple_blank_lines_emit_at_most_one_virtual_semi() {
    assert_eq!(
        count_virtual_semis(&run_tokens(&["a", "\n", "\n", "\n", "b"])),
        1
    );
}

#[test]
fn deep_nesting_guard_enforces_max_depth() {
    let mut m = AsiMachine::with_max_depth(4);
    for _ in 0..4 {
        assert_eq!(
            m.step(AsiClass::OpenDelim(DelimKind::Paren), AsiClass::Eof),
            Ok(AsiAction::Continue)
        );
    }
    assert_eq!(m.depth(), 4);
    let err = m
        .step(AsiClass::OpenDelim(DelimKind::Brace), AsiClass::Eof)
        .unwrap_err();
    assert_eq!(
        err,
        AsiError::MaxNestingDepthExceeded {
            max_depth: 4,
            delim: DelimKind::Brace
        }
    );
    assert_eq!(
        (err.code(), m.errors().len(), m.depth()),
        (E_SYN_MAX_NESTING_DEPTH, 1, 4)
    );
}

#[test]
fn mismatched_and_unmatched_delimiters_report_errors_without_panicking() {
    let mut m = AsiMachine::new();
    let unmatched = m
        .step(AsiClass::CloseDelim(DelimKind::Paren), AsiClass::Eof)
        .unwrap_err();
    assert_eq!(
        unmatched,
        AsiError::UnmatchedCloseDelimiter {
            found: DelimKind::Paren
        }
    );
    assert_eq!(m.mode(), AsiMode::CanTerm);

    m.reset();
    m.step(AsiClass::OpenDelim(DelimKind::Paren), AsiClass::Eof)
        .unwrap();
    let mismatched = m
        .step(AsiClass::CloseDelim(DelimKind::Brace), AsiClass::Eof)
        .unwrap_err();
    assert_eq!(
        mismatched,
        AsiError::MismatchedDelimiter {
            expected: DelimKind::Paren,
            found: DelimKind::Brace
        }
    );
    assert_eq!(
        (mismatched.code(), m.errors().len()),
        (E_SYN_UNMATCHED_DELIM, 1)
    );
}
