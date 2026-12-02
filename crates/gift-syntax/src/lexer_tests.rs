// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `lexer`.

use super::*;
use crate::token::{ALL_KEYWORDS_21, KW_PHF_TABLE};

fn assert_lossless(src: &str, out: &LexOutput) {
    let mut reconstructed = String::with_capacity(src.len());
    let mut prev_end: u32 = 0;
    for tok in &out.tokens {
        assert_eq!(tok.start, prev_end, "gap/overlap before {tok:?} in `{src}`");
        reconstructed.push_str(tok.slice(src));
        prev_end = tok.end();
    }
    assert_eq!(out.tokens.last().map(|t| t.kind), Some(TokenKind::Eof));
    assert_eq!(prev_end as usize, src.len());
    assert_eq!(reconstructed, src, "lossless roundtrip mismatch");
}

fn check_non_trivia(src: &str, expected: &[TokenKind]) {
    let out = lex(src);
    assert!(out.errors.is_empty(), "unexpected errors: {:?}", out.errors);
    assert_lossless(src, &out);
    let kinds: Vec<TokenKind> = out
        .tokens
        .iter()
        .filter(|t| !t.kind.is_trivia() && t.kind != TokenKind::Eof)
        .map(|t| t.kind)
        .collect();
    assert_eq!(kinds, expected);
}

fn check_errors(src: &str, expected: &[LexErrorKind]) -> LexOutput {
    let out = lex(src);
    assert_lossless(src, &out);
    let kinds: Vec<LexErrorKind> = out.errors.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, expected);
    out
}

#[test]
fn lex_all_21_keywords_and_phf_collision_freedom() {
    assert_eq!(KW_PHF_TABLE.iter().filter(|s| s.is_some()).count(), 21);
    let src = ALL_KEYWORDS_21.map(|(kw, _)| kw).join(" ");
    let expected: Vec<TokenKind> = ALL_KEYWORDS_21.iter().map(|&(_, k)| k).collect();
    check_non_trivia(&src, &expected);
    for &(kw, kind) in &ALL_KEYWORDS_21 {
        assert_eq!(kw_phf_lookup(kw), Some(kind));
    }
}

#[test]
fn swar_fast_paths_long_ident_whitespace_and_comments() {
    use TokenKind::*;
    let src = concat!(
        "//! inner module doc comment spanning more than sixteen bytes cleanly\n",
        "/// outer doc comment spanning more than sixteen bytes cleanly\n",
        "//// four slashes is a normal line comment per spec 1.4\n",
        " \t  \t   \t        \t  ",
        "very_long_ascii_identifier_exceeding_multiple_u64_words_1234567890 ",
        "// this is a very long ASCII single-line comment spanning many 8-byte SWAR words!\n",
    );
    let out = lex(src);
    assert!(out.errors.is_empty(), "unexpected errors: {:?}", out.errors);
    assert_lossless(src, &out);
    let kinds: Vec<TokenKind> = out.tokens.iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            InnerDocComment,
            Newline,
            OuterDocComment,
            Newline,
            LineComment,
            Newline,
            Whitespace,
            LowerIdent,
            Whitespace,
            LineComment,
            Newline,
            Eof,
        ]
    );
}

#[test]
fn rejects_all_unicode_bidi_controls() {
    const BIDI: &[char] = &[
        '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}',
        '\u{2068}', '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
    ];
    for &ch in BIDI {
        let src = format!("bind x = 1 {ch} // ok\n");
        let out = lex(&src);
        assert_lossless(&src, &out);
        assert!(
            out.errors
                .iter()
                .any(|e| e.kind == LexErrorKind::BidiControl),
            "expected BidiControl error for U+{:04X}",
            u32::from(ch)
        );
    }
    for src in ["// sneaky \u{202E} comment\n", "\"hello \u{2066} world\""] {
        check_errors(src, &[LexErrorKind::BidiControl]);
    }
}

#[test]
fn crlf_accepted_and_bare_cr_rejected() {
    let crlf = "bind x = 1\r\nbind y = 2\r\n";
    let out = lex(crlf);
    assert!(out.errors.is_empty());
    assert_lossless(crlf, &out);
    assert_eq!(
        out.tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Newline)
            .count(),
        2
    );

    let out_bare = check_errors("bind x = 1\rbind y = 2\n", &[LexErrorKind::BareCr]);
    assert_eq!(out_bare.errors[0].kind.code(), "E-LEX-CR");
}

#[test]
fn rejects_all_clean_spec_forbidden_constructs() {
    use LexErrorKind::*;
    check_errors(
        "@derive(Eq); /* block */ a?.b __hidden unsafe usize",
        &[
            ForbiddenAt,
            ForbiddenSemicolon,
            ForbiddenBlockComment,
            ForbiddenOptionalChain,
            DoubleUnderscore,
            ForbiddenLegacyKeyword,
            ForbiddenLegacyKeyword,
        ],
    );
}

#[test]
fn nested_string_interpolation_with_balanced_braces() {
    use TokenKind::*;
    check_non_trivia(
        r#""hello {name}, { { a } }, nested: {"inner {x}"}""#,
        &[
            StringStart,
            LowerIdent,
            StringMid,
            LBrace,
            LowerIdent,
            RBrace,
            StringMid,
            StringStart,
            LowerIdent,
            StringEnd,
            StringEnd,
        ],
    );
}

#[test]
fn numbers_ranges_method_calls_and_units() {
    use TokenKind::*;
    check_non_trivia(
        "0..10 0..=10 0.abs() 3.14 1e10 2.5e-3 50ms 100usd 0xff 0b1010 0o755",
        &[
            IntLit, DotDot, IntLit, IntLit, DotDotEq, IntLit, IntLit, Dot, LowerIdent, LParen,
            RParen, DecLit, FloatLit, FloatLit, UnitLit, UnitLit, IntLit, IntLit, IntLit,
        ],
    );
}

#[test]
fn invalid_numbers_and_unterminated_string() {
    use LexErrorKind::*;
    check_errors(
        "0x 0b102 1.5e+ \"unclosed",
        &[
            InvalidNumber,
            InvalidNumber,
            InvalidNumber,
            UnterminatedString,
        ],
    );
}

#[test]
fn all_operators_and_end_to_end_gift_program_lossless() {
    let src = r#"type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }
fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {
  always chk: s != OrderState.Pending ==> (1 <==> 1)
  within GasBudget(1000) {
    bind _tmp = s |> cap.commit? ?? 0
    _tmp += 1 -= 1 *= 1 /= 1 %= 1 &= 1 |= 1 ^= 1 <<= 1 >>= 1
  }
}
"#;
    let out = lex(src);
    assert!(out.errors.is_empty(), "unexpected errors: {:?}", out.errors);
    assert_lossless(src, &out);
}
