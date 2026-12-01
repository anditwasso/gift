//! Single-pass SWAR-accelerated lossless lexer for Gift Core v1.0.
//!
//! Pure Rust `std`, zero external crates, `#![forbid(unsafe_code)]` compatible.
//! Uses safe 8-byte `u64::from_ne_bytes` word scanning for ASCII identifier,
//! whitespace, and single-line comment fast paths, enforces all Clean Spec v1.0
//! negative rules, and supports nested string interpolation (`"hello {name}"`).

use crate::token::{LexError, LexErrorKind, Token, TokenKind, kw_phf_lookup};

/// Result of lexing a Gift source string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub errors: Vec<LexError>,
}

/// Lexes `src` in a single pass into a lossless stream of [`Token`]s and any [`LexError`]s.
///
/// Concatenating `token.slice(src)` across all returned tokens equals `src` byte-for-byte.
#[must_use]
pub fn lex(src: &str) -> LexOutput {
    let mut lexer = Lexer::new(src);
    lexer.lex_all();
    LexOutput {
        tokens: lexer.tokens,
        errors: lexer.errors,
    }
}

/// Returns `true` if `ch` is a forbidden Unicode Bidi control character.
#[inline]
#[must_use]
pub const fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
    )
}

// ── Static Lexer Tables ──────────────────────────────────────────────────────

const NUL_MSG: &str = "NUL byte (U+0000) is forbidden in Gift source files";
const FORBIDDEN_LEGACY_KEYWORDS: &[&str] = &["unsafe", "usize"];
const RADIX_PREFIXES: &[(u8, u8, u32)] = &[(b'x', b'X', 16), (b'b', b'B', 2), (b'o', b'O', 8)];

const FORBIDDEN_PUNCT: &[(&[u8], LexErrorKind, &str)] = &[
    (
        b"@",
        LexErrorKind::ForbiddenAt,
        "'@' attribute prefix is forbidden in Gift Core v1.0; use `by Path(...)` or `#N`",
    ),
    (
        b";",
        LexErrorKind::ForbiddenSemicolon,
        "explicit semicolon ';' is forbidden in Gift Core v1.0; statements terminate via newline ASI",
    ),
    (
        b"?.",
        LexErrorKind::ForbiddenOptionalChain,
        "optional chaining '?.' is forbidden in Gift Core v1.0; use postfix '?', '??', or '|>'",
    ),
];

/// Longest-match-first table covering all 47 non-brace punctuation and operator tokens.
const PUNCT_TABLE: &[(&[u8], TokenKind)] = &[
    // 4-byte & 3-byte
    (b"<==>", TokenKind::Iff),
    (b"..=", TokenKind::DotDotEq),
    (b"==>", TokenKind::Implies),
    (b"<<=", TokenKind::ShlEq),
    (b">>=", TokenKind::ShrEq),
    // 2-byte
    (b"..", TokenKind::DotDot),
    (b"??", TokenKind::QuestionQuestion),
    (b"->", TokenKind::Arrow),
    (b"|>", TokenKind::PipeGt),
    (b"+=", TokenKind::PlusEq),
    (b"-=", TokenKind::MinusEq),
    (b"*=", TokenKind::StarEq),
    (b"/=", TokenKind::SlashEq),
    (b"%=", TokenKind::PercentEq),
    (b"&&", TokenKind::AmpAmp),
    (b"&=", TokenKind::AmpEq),
    (b"||", TokenKind::PipePipe),
    (b"|=", TokenKind::PipeEq),
    (b"^=", TokenKind::CaretEq),
    (b"!=", TokenKind::BangEq),
    (b"==", TokenKind::EqEq),
    (b"<=", TokenKind::LtEq),
    (b"<<", TokenKind::Shl),
    (b">=", TokenKind::GtEq),
    (b">>", TokenKind::Shr),
    // 1-byte
    (b"(", TokenKind::LParen),
    (b")", TokenKind::RParen),
    (b"[", TokenKind::LBracket),
    (b"]", TokenKind::RBracket),
    (b",", TokenKind::Comma),
    (b":", TokenKind::Colon),
    (b".", TokenKind::Dot),
    (b"#", TokenKind::Hash),
    (b"?", TokenKind::Question),
    (b"+", TokenKind::Plus),
    (b"-", TokenKind::Minus),
    (b"*", TokenKind::Star),
    (b"/", TokenKind::Slash),
    (b"%", TokenKind::Percent),
    (b"&", TokenKind::Amp),
    (b"|", TokenKind::Pipe),
    (b"^", TokenKind::Caret),
    (b"~", TokenKind::Tilde),
    (b"!", TokenKind::Bang),
    (b"=", TokenKind::Eq),
    (b"<", TokenKind::Lt),
    (b">", TokenKind::Gt),
];

// ── Safe 8-byte SWAR helpers (zero `unsafe`) ─────────────────────────────────

const HI_BITS: u64 = 0x8080_8080_8080_8080;
const LO_BITS: u64 = 0x0101_0101_0101_0101;

#[inline]
const fn swar_has_zero_byte(w: u64) -> bool {
    w.wrapping_sub(LO_BITS) & !w & HI_BITS != 0
}

#[inline]
const fn swar_eq_mask(w: u64, needle: u8) -> u64 {
    let x = w ^ u64::from_ne_bytes([needle; 8]);
    x.wrapping_sub(LO_BITS) & !x & HI_BITS
}

#[inline]
const fn swar_in_range_mask(ascii_w: u64, lo: u8, hi: u8) -> u64 {
    let ge_lo = ((ascii_w | HI_BITS) - u64::from_ne_bytes([lo; 8])) & HI_BITS;
    let gt_hi = ((ascii_w | HI_BITS) - u64::from_ne_bytes([hi + 1; 8])) & HI_BITS;
    ge_lo & !gt_hi
}

#[inline]
const fn swar_all_horiz_ws(w: u64) -> bool {
    (swar_eq_mask(w, b' ') | swar_eq_mask(w, b'\t')) == HI_BITS
}

#[inline]
const fn swar_all_ident_continue(w: u64) -> bool {
    (w & HI_BITS) == 0
        && (swar_in_range_mask(w, b'a', b'z')
            | swar_in_range_mask(w, b'A', b'Z')
            | swar_in_range_mask(w, b'0', b'9')
            | swar_eq_mask(w, b'_'))
            == HI_BITS
}

#[inline]
const fn swar_all_safe_comment_ascii(w: u64) -> bool {
    (w & HI_BITS) == 0
        && !swar_has_zero_byte(w)
        && !swar_has_zero_byte(w ^ u64::from_ne_bytes([b'\n'; 8]))
        && !swar_has_zero_byte(w ^ u64::from_ne_bytes([b'\r'; 8]))
}

#[inline]
fn load_u64_ne(bytes: &[u8], pos: usize) -> u64 {
    u64::from_ne_bytes(bytes[pos..pos + 8].try_into().unwrap())
}

#[inline]
const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[inline]
const fn is_dec_digit_or_sep(b: u8) -> bool {
    b.is_ascii_digit() || b == b'_'
}

// ── Lexer Implementation ─────────────────────────────────────────────────────

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    tokens: Vec<Token>,
    errors: Vec<LexError>,
    /// Stack of nested `{ ... }` depths inside active string interpolations.
    interp_stack: Vec<u32>,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            tokens: Vec::with_capacity(src.len() / 4 + 1),
            errors: Vec::new(),
            interp_stack: Vec::new(),
        }
    }

    #[inline]
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    #[inline]
    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    #[inline]
    fn emit(&mut self, kind: TokenKind, start: usize, end: usize) {
        self.tokens
            .push(Token::new(kind, start as u32, (end - start) as u32));
    }

    #[inline]
    fn error(&mut self, kind: LexErrorKind, start: usize, end: usize, msg: impl Into<String>) {
        self.errors
            .push(LexError::new(kind, start as u32, end as u32, msg));
    }

    #[inline]
    fn emit_error(&mut self, kind: LexErrorKind, start: usize, end: usize, msg: impl Into<String>) {
        self.error(kind, start, end, msg);
        self.emit(TokenKind::Error, start, end);
    }

    #[inline]
    fn advance_swar(&mut self, pred: fn(u64) -> bool) {
        while self.pos + 8 <= self.bytes.len() && pred(load_u64_ne(self.bytes, self.pos)) {
            self.pos += 8;
        }
    }

    #[inline]
    fn advance_while(&mut self, pred: impl Fn(u8) -> bool) {
        while self.peek().is_some_and(&pred) {
            self.pos += 1;
        }
    }

    fn advance_char_checking_bidi(&mut self, ctx: &str) -> char {
        let ch = self.src[self.pos..].chars().next().unwrap();
        let end = self.pos + ch.len_utf8();
        if is_bidi_control(ch) {
            self.error(
                LexErrorKind::BidiControl,
                self.pos,
                end,
                format!(
                    "forbidden Unicode Bidi control character U+{:04X}{ctx}",
                    u32::from(ch)
                ),
            );
        }
        self.pos = end;
        ch
    }

    fn lex_all(&mut self) {
        while self.pos < self.bytes.len() {
            let start = self.pos;
            match self.bytes[start] {
                b' ' | b'\t' => {
                    self.pos += 1;
                    self.advance_swar(swar_all_horiz_ws);
                    self.advance_while(|b| matches!(b, b' ' | b'\t'));
                    self.emit(TokenKind::Whitespace, start, self.pos);
                }
                b'\n' => {
                    self.pos += 1;
                    self.emit(TokenKind::Newline, start, self.pos);
                }
                b'\r' => {
                    if self.peek_at(1) == Some(b'\n') {
                        self.pos += 2;
                        self.emit(TokenKind::Newline, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.emit_error(
                            LexErrorKind::BareCr,
                            start,
                            self.pos,
                            "bare carriage return '\\r' is forbidden; use LF '\\n' or CRLF '\\r\\n'",
                        );
                    }
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.lex_ident_or_keyword(start),
                b'0'..=b'9' => self.lex_number(start),
                b'"' => self.lex_string(start, false),
                b'{' => {
                    if let Some(depth) = self.interp_stack.last_mut() {
                        *depth += 1;
                    }
                    self.pos += 1;
                    self.emit(TokenKind::LBrace, start, self.pos);
                }
                b'}' => {
                    if let Some(depth) = self.interp_stack.last_mut() {
                        if *depth == 0 {
                            self.interp_stack.pop();
                            self.lex_string(start, true);
                            continue;
                        }
                        *depth -= 1;
                    }
                    self.pos += 1;
                    self.emit(TokenKind::RBrace, start, self.pos);
                }
                b'/' => match self.peek_at(1) {
                    Some(b'/') => self.lex_line_comment(start),
                    Some(b'*') => self.lex_forbidden_block_comment(start),
                    _ => {
                        self.try_lex_punct(start);
                    }
                },
                _ => {
                    if !self.try_lex_punct(start) {
                        self.lex_unexpected_or_bidi(start);
                    }
                }
            }
        }
        let eof = self.bytes.len();
        self.emit(TokenKind::Eof, eof, eof);
    }

    // ── Identifiers & 21-word PHF lookup (SWAR 8-byte fast path) ─────────

    fn lex_ident_or_keyword(&mut self, start: usize) {
        self.pos += 1;
        self.advance_swar(swar_all_ident_continue);
        self.advance_while(is_ident_continue);

        let text = &self.src[start..self.pos];
        if text == "_" {
            self.emit(TokenKind::Underscore, start, self.pos);
            return;
        }
        if text.starts_with("__") {
            let msg = format!("identifier `{text}` starting with '__' is forbidden");
            self.emit_error(LexErrorKind::DoubleUnderscore, start, self.pos, msg);
            return;
        }
        if FORBIDDEN_LEGACY_KEYWORDS.contains(&text) {
            let msg = format!("legacy keyword `{text}` is forbidden in Gift Core v1.0");
            self.emit_error(LexErrorKind::ForbiddenLegacyKeyword, start, self.pos, msg);
            return;
        }
        if let Some(kw) = kw_phf_lookup(text) {
            self.emit(kw, start, self.pos);
            return;
        }
        let b = text.as_bytes();
        let lead = if b[0] == b'_' { b[1] } else { b[0] };
        let kind = if lead.is_ascii_uppercase() {
            TokenKind::UpperIdent
        } else {
            TokenKind::LowerIdent
        };
        self.emit(kind, start, self.pos);
    }

    // ── Numeric Literals (IntLit, DecLit, FloatLit, UnitLit) ─────────────

    fn lex_number(&mut self, start: usize) {
        if self.bytes[start] == b'0'
            && let Some(next) = self.peek_at(1)
            && let Some(&(_, _, radix)) = RADIX_PREFIXES
                .iter()
                .find(|&&(lo, hi, _)| next == lo || next == hi)
        {
            self.lex_radix_int(start, radix);
            return;
        }

        self.advance_while(is_dec_digit_or_sep);
        let mut is_decimal = false;
        let mut is_float = false;

        // Longest-match disambiguation: only consume `.` if followed by an ASCII digit
        if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|n| n.is_ascii_digit()) {
            is_decimal = true;
            self.pos += 1;
            self.advance_while(is_dec_digit_or_sep);
        }

        // Scientific exponent (`e`/`E` not followed by an identifier letter or `_`)
        if matches!(self.peek(), Some(b'e' | b'E'))
            && !matches!(self.peek_at(1), Some(c) if c.is_ascii_alphabetic() || c == b'_')
        {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            self.advance_while(is_dec_digit_or_sep);
            if !self.bytes[exp_start..self.pos]
                .iter()
                .any(u8::is_ascii_digit)
            {
                self.advance_while(is_ident_continue);
                let msg = format!(
                    "malformed exponent in numeric literal `{}`",
                    &self.src[start..self.pos]
                );
                self.emit_error(LexErrorKind::InvalidNumber, start, self.pos, msg);
                return;
            }
        }

        // Attached lowercase unit suffix (e.g. `50ms`, `100usd`, `3.5kg`)
        if !is_float && self.peek().is_some_and(|c| c.is_ascii_lowercase()) {
            self.pos += 1;
            self.advance_while(is_ident_continue);
            self.emit(TokenKind::UnitLit, start, self.pos);
            return;
        }

        // Reject stray uppercase/underscore suffix immediately glued to a number
        if self
            .peek()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        {
            self.advance_while(is_ident_continue);
            let msg = format!(
                "invalid suffix on numeric literal `{}`",
                &self.src[start..self.pos]
            );
            self.emit_error(LexErrorKind::InvalidNumber, start, self.pos, msg);
            return;
        }

        let kind = match (is_float, is_decimal) {
            (true, _) => TokenKind::FloatLit,
            (false, true) => TokenKind::DecLit,
            (false, false) => TokenKind::IntLit,
        };
        self.emit(kind, start, self.pos);
    }

    fn lex_radix_int(&mut self, start: usize, radix: u32) {
        self.pos += 2;
        let (mut has_digit, mut invalid) = (false, false);
        while let Some(b) = self.peek() {
            if b == b'_' {
                self.pos += 1;
            } else if (b as char).is_digit(radix) {
                has_digit = true;
                self.pos += 1;
            } else if is_ident_continue(b) {
                invalid = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if !has_digit || invalid {
            let msg = format!(
                "invalid base-{radix} integer literal `{}`",
                &self.src[start..self.pos]
            );
            self.emit_error(LexErrorKind::InvalidNumber, start, self.pos, msg);
        } else {
            self.emit(TokenKind::IntLit, start, self.pos);
        }
    }

    // ── String Literals & Nested String Interpolation ────────────────────

    fn lex_string(&mut self, start: usize, resuming: bool) {
        self.pos += 1; // consume opening `"` or interpolation-closing `}`
        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    self.pos += 1;
                    let kind = if resuming {
                        TokenKind::StringEnd
                    } else {
                        TokenKind::StringLit
                    };
                    self.emit(kind, start, self.pos);
                    return;
                }
                b'{' => {
                    self.pos += 1;
                    self.interp_stack.push(0);
                    let kind = if resuming {
                        TokenKind::StringMid
                    } else {
                        TokenKind::StringStart
                    };
                    self.emit(kind, start, self.pos);
                    return;
                }
                b'\\' => {
                    self.pos += 1;
                    if self.pos < self.bytes.len() {
                        self.advance_char_checking_bidi("");
                    }
                }
                b'\r' => {
                    if self.peek_at(1) == Some(b'\n') {
                        self.pos += 2;
                    } else {
                        self.error(
                            LexErrorKind::BareCr,
                            self.pos,
                            self.pos + 1,
                            "bare carriage return '\\r' inside string literal is forbidden",
                        );
                        self.pos += 1;
                    }
                }
                0x00 => {
                    self.error(
                        LexErrorKind::UnexpectedChar,
                        self.pos,
                        self.pos + 1,
                        NUL_MSG,
                    );
                    self.pos += 1;
                }
                0x01..=0x7F => self.pos += 1,
                _ => {
                    self.advance_char_checking_bidi(" inside string");
                }
            }
        }
        self.emit_error(
            LexErrorKind::UnterminatedString,
            start,
            self.pos,
            "unterminated string literal",
        );
    }

    // ── Comments (SWAR 8-byte fast path) ─────────────────────────────────

    fn lex_line_comment(&mut self, start: usize) {
        self.pos += 2; // consume `//`
        let kind = match self.peek() {
            Some(b'!') => {
                self.pos += 1;
                TokenKind::InnerDocComment
            }
            Some(b'/') if self.peek_at(1) != Some(b'/') => {
                self.pos += 1;
                TokenKind::OuterDocComment
            }
            _ => TokenKind::LineComment,
        };
        loop {
            self.advance_swar(swar_all_safe_comment_ascii);
            let Some(b) = self.peek() else { break };
            match b {
                b'\n' | b'\r' => break,
                0x00 => {
                    self.error(
                        LexErrorKind::UnexpectedChar,
                        self.pos,
                        self.pos + 1,
                        NUL_MSG,
                    );
                    self.pos += 1;
                }
                0x01..=0x7F => self.pos += 1,
                _ => {
                    self.advance_char_checking_bidi(" inside comment");
                }
            }
        }
        self.emit(kind, start, self.pos);
    }

    fn lex_forbidden_block_comment(&mut self, start: usize) {
        self.pos += 2; // consume `/*`
        let mut depth: u32 = 1;
        while self.pos < self.bytes.len() && depth > 0 {
            let rest = &self.bytes[self.pos..];
            if rest.starts_with(b"/*") {
                depth += 1;
                self.pos += 2;
            } else if rest.starts_with(b"*/") {
                depth -= 1;
                self.pos += 2;
            } else if rest[0] >= 0x80 {
                self.advance_char_checking_bidi("");
            } else {
                self.pos += 1;
            }
        }
        self.emit_error(
            LexErrorKind::ForbiddenBlockComment,
            start,
            self.pos,
            "block comments '/* ... */' are forbidden in Gift Core v1.0; use '//', '///', or '//!'",
        );
    }

    // ── Table-Driven Punctuation, Operators & Unexpected Characters ──────

    fn try_lex_punct(&mut self, start: usize) -> bool {
        let rest = &self.bytes[start..];
        for &(pat, err_kind, msg) in FORBIDDEN_PUNCT {
            if rest.starts_with(pat) {
                self.pos += pat.len();
                self.emit_error(err_kind, start, self.pos, msg);
                return true;
            }
        }
        for &(pat, kind) in PUNCT_TABLE {
            if rest.starts_with(pat) {
                self.pos += pat.len();
                self.emit(kind, start, self.pos);
                return true;
            }
        }
        false
    }

    fn lex_unexpected_or_bidi(&mut self, start: usize) {
        let ch = self.advance_char_checking_bidi("");
        if !is_bidi_control(ch) {
            let msg = if ch == '\0' {
                NUL_MSG.to_string()
            } else {
                format!("unexpected character `{ch}` (U+{:04X})", u32::from(ch))
            };
            self.error(LexErrorKind::UnexpectedChar, start, self.pos, msg);
        }
        self.emit(TokenKind::Error, start, self.pos);
    }
}

#[cfg(test)]
mod tests {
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
}
