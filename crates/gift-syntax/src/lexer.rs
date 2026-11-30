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
        '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{061C}'
    )
}

// ── Safe 8-byte SWAR helpers (zero `unsafe`) ─────────────────────────────────

const HI_BITS: u64 = 0x8080_8080_8080_8080;
const LO_BITS: u64 = 0x0101_0101_0101_0101;

/// Returns `true` if any byte in `word` is `0x00`.
#[inline]
const fn swar_has_zero_byte(word: u64) -> bool {
    word.wrapping_sub(LO_BITS) & !word & HI_BITS != 0
}

/// Sets bit 7 of each byte lane where the byte equals `needle`.
#[inline]
const fn swar_eq_mask(word: u64, needle: u8) -> u64 {
    let x = word ^ u64::from_ne_bytes([needle; 8]);
    x.wrapping_sub(LO_BITS) & !x & HI_BITS
}

/// Sets bit 7 of each byte lane where `lo <= byte <= hi`.
/// Precondition: `ascii_word & HI_BITS == 0` and `hi <= 126`.
#[inline]
const fn swar_in_range_mask(ascii_word: u64, lo: u8, hi: u8) -> u64 {
    let ge_lo = ((ascii_word | HI_BITS) - u64::from_ne_bytes([lo; 8])) & HI_BITS;
    let gt_hi = ((ascii_word | HI_BITS) - u64::from_ne_bytes([hi + 1; 8])) & HI_BITS;
    ge_lo & !gt_hi
}

/// Returns `true` if all 8 bytes in `word` are ASCII space (`' '`) or tab (`'\t'`).
#[inline]
const fn swar_all_horiz_ws(word: u64) -> bool {
    (swar_eq_mask(word, b' ') | swar_eq_mask(word, b'\t')) == HI_BITS
}

/// Returns `true` if all 8 bytes in `word` are ASCII identifier continuation bytes `[A-Za-z0-9_]`.
#[inline]
const fn swar_all_ident_continue(word: u64) -> bool {
    if (word & HI_BITS) != 0 {
        return false;
    }
    let lower = swar_in_range_mask(word, b'a', b'z');
    let upper = swar_in_range_mask(word, b'A', b'Z');
    let digit = swar_in_range_mask(word, b'0', b'9');
    let under = swar_eq_mask(word, b'_');
    (lower | upper | digit | under) == HI_BITS
}

/// Returns `true` if all 8 bytes in `word` are safe ASCII comment payload bytes
/// (no non-ASCII, no `\n`, no `\r`, no `\0`).
#[inline]
const fn swar_all_safe_comment_ascii(word: u64) -> bool {
    if (word & HI_BITS) != 0 {
        return false;
    }
    !swar_has_zero_byte(word)
        && !swar_has_zero_byte(word ^ u64::from_ne_bytes([b'\n'; 8]))
        && !swar_has_zero_byte(word ^ u64::from_ne_bytes([b'\r'; 8]))
}

#[inline]
fn load_u64_ne(bytes: &[u8], pos: usize) -> u64 {
    let chunk: [u8; 8] = [
        bytes[pos],
        bytes[pos + 1],
        bytes[pos + 2],
        bytes[pos + 3],
        bytes[pos + 4],
        bytes[pos + 5],
        bytes[pos + 6],
        bytes[pos + 7],
    ];
    u64::from_ne_bytes(chunk)
}

#[inline]
const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

// ── Lexer Implementation ─────────────────────────────────────────────────────

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    tokens: Vec<Token>,
    errors: Vec<LexError>,
    /// Stack of active string interpolation brace depths.
    /// Each entry tracks nested `{ ... }` count inside an open interpolation `{ ... }`.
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

    fn lex_all(&mut self) {
        while self.pos < self.bytes.len() {
            let start = self.pos;
            let b = self.bytes[self.pos];

            match b {
                // Horizontal ASCII whitespace (SWAR fast path)
                b' ' | b'\t' => self.lex_whitespace(start),

                // Newlines: LF or CRLF; bare CR is rejected with E-LEX-CR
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
                        self.error(
                            LexErrorKind::BareCr,
                            start,
                            self.pos,
                            "bare carriage return '\\r' is forbidden; use LF '\\n' or CRLF '\\r\\n'",
                        );
                        self.emit(TokenKind::Error, start, self.pos);
                    }
                }

                // Identifiers & 21 frozen keywords (SWAR fast path)
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.lex_ident_or_keyword(start),

                // Numbers: IntLit, DecLit, FloatLit, UnitLit
                b'0'..=b'9' => self.lex_number(start),

                // Strings & nested string interpolation
                b'"' => self.lex_string(start, false),

                // Braces (coordinate with string interpolation stack)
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
                        } else {
                            *depth -= 1;
                            self.pos += 1;
                            self.emit(TokenKind::RBrace, start, self.pos);
                        }
                    } else {
                        self.pos += 1;
                        self.emit(TokenKind::RBrace, start, self.pos);
                    }
                }

                // Simple delimiters & punctuation
                b'(' => {
                    self.pos += 1;
                    self.emit(TokenKind::LParen, start, self.pos);
                }
                b')' => {
                    self.pos += 1;
                    self.emit(TokenKind::RParen, start, self.pos);
                }
                b'[' => {
                    self.pos += 1;
                    self.emit(TokenKind::LBracket, start, self.pos);
                }
                b']' => {
                    self.pos += 1;
                    self.emit(TokenKind::RBracket, start, self.pos);
                }
                b',' => {
                    self.pos += 1;
                    self.emit(TokenKind::Comma, start, self.pos);
                }
                b':' => {
                    self.pos += 1;
                    self.emit(TokenKind::Colon, start, self.pos);
                }
                b'#' => {
                    self.pos += 1;
                    self.emit(TokenKind::Hash, start, self.pos);
                }
                b'~' => {
                    self.pos += 1;
                    self.emit(TokenKind::Tilde, start, self.pos);
                }

                // Forbidden single-char tokens: `@` and `;`
                b'@' => {
                    self.pos += 1;
                    self.error(
                        LexErrorKind::ForbiddenAt,
                        start,
                        self.pos,
                        "'@' attribute prefix is forbidden in Gift Core v1.0; use `by Path(...)` or `#N`",
                    );
                    self.emit(TokenKind::Error, start, self.pos);
                }
                b';' => {
                    self.pos += 1;
                    self.error(
                        LexErrorKind::ForbiddenSemicolon,
                        start,
                        self.pos,
                        "explicit semicolon ';' is forbidden in Gift Core v1.0; statements terminate via newline ASI",
                    );
                    self.emit(TokenKind::Error, start, self.pos);
                }

                // Multi-character operators & comments
                b'.' => self.lex_dot(start),
                b'?' => self.lex_question(start),
                b'/' => self.lex_slash(start),
                b'+' => self.lex_eq_or_single(start, TokenKind::Plus, TokenKind::PlusEq),
                b'-' => self.lex_minus(start),
                b'*' => self.lex_eq_or_single(start, TokenKind::Star, TokenKind::StarEq),
                b'%' => self.lex_eq_or_single(start, TokenKind::Percent, TokenKind::PercentEq),
                b'^' => self.lex_eq_or_single(start, TokenKind::Caret, TokenKind::CaretEq),
                b'!' => self.lex_eq_or_single(start, TokenKind::Bang, TokenKind::BangEq),
                b'&' => self.lex_amp(start),
                b'|' => self.lex_pipe(start),
                b'=' => self.lex_eq(start),
                b'<' => self.lex_lt(start),
                b'>' => self.lex_gt(start),

                // NUL byte or any other unexpected ASCII / UTF-8 character
                _ => self.lex_unexpected_or_bidi(start),
            }
        }

        // Emit zero-length Eof sentinel
        let eof_pos = self.bytes.len();
        self.emit(TokenKind::Eof, eof_pos, eof_pos);
    }

    // ── Whitespace (SWAR 8-byte fast path) ───────────────────────────────

    fn lex_whitespace(&mut self, start: usize) {
        self.pos += 1;
        while self.pos + 8 <= self.bytes.len() {
            let word = load_u64_ne(self.bytes, self.pos);
            if swar_all_horiz_ws(word) {
                self.pos += 8;
            } else {
                break;
            }
        }
        while let Some(b' ' | b'\t') = self.peek() {
            self.pos += 1;
        }
        self.emit(TokenKind::Whitespace, start, self.pos);
    }

    // ── Identifiers & 21-word PHF lookup (SWAR 8-byte fast path) ─────────

    fn lex_ident_or_keyword(&mut self, start: usize) {
        self.pos += 1;
        while self.pos + 8 <= self.bytes.len() {
            let word = load_u64_ne(self.bytes, self.pos);
            if swar_all_ident_continue(word) {
                self.pos += 8;
            } else {
                break;
            }
        }
        while let Some(b) = self.peek() {
            if is_ident_continue(b) {
                self.pos += 1;
            } else {
                break;
            }
        }

        let text = &self.src[start..self.pos];

        // Single underscore wildcard
        if text == "_" {
            self.emit(TokenKind::Underscore, start, self.pos);
            return;
        }

        // Reject double-underscore prefix `__*` (E-LEX-DOUBLE-UNDERSCORE)
        if text.starts_with("__") {
            self.error(
                LexErrorKind::DoubleUnderscore,
                start,
                self.pos,
                format!("identifier `{text}` starting with '__' is forbidden"),
            );
            self.emit(TokenKind::Error, start, self.pos);
            return;
        }

        // Reject legacy forbidden keywords `unsafe` and `usize`
        if text == "unsafe" || text == "usize" {
            self.error(
                LexErrorKind::ForbiddenLegacyKeyword,
                start,
                self.pos,
                format!("legacy keyword `{text}` is forbidden in Gift Core v1.0"),
            );
            self.emit(TokenKind::Error, start, self.pos);
            return;
        }

        // O(1) 32-slot PHF lookup for all 21 frozen keywords
        if let Some(kw_kind) = kw_phf_lookup(text) {
            self.emit(kw_kind, start, self.pos);
            return;
        }

        // Case-based namespace split: UpperIdent vs LowerIdent (supporting file-private `_` prefix)
        let bytes = text.as_bytes();
        let kind = match bytes[0] {
            b'A'..=b'Z' => TokenKind::UpperIdent,
            b'a'..=b'z' => TokenKind::LowerIdent,
            b'_' => match bytes[1] {
                b'A'..=b'Z' => TokenKind::UpperIdent,
                _ => TokenKind::LowerIdent,
            },
            _ => TokenKind::LowerIdent,
        };
        self.emit(kind, start, self.pos);
    }

    // ── Numeric Literals (IntLit, DecLit, FloatLit, UnitLit) ─────────────

    fn lex_number(&mut self, start: usize) {
        if self.bytes[start] == b'0' {
            match self.peek_at(1) {
                Some(b'x' | b'X') => {
                    self.lex_radix_int(start, 16);
                    return;
                }
                Some(b'b' | b'B') => {
                    self.lex_radix_int(start, 2);
                    return;
                }
                Some(b'o' | b'O') => {
                    self.lex_radix_int(start, 8);
                    return;
                }
                _ => {}
            }
        }

        // Consume integer part
        self.consume_dec_digits();

        let mut is_decimal = false;
        let mut is_float = false;

        // Longest-match disambiguation: only consume `.` if followed by an ASCII digit
        // so `0..10` and `0.abs()` leave `..` or `.` for subsequent tokens.
        if self.peek() == Some(b'.')
            && self.peek_at(1).is_some_and(|next| next.is_ascii_digit())
        {
            is_decimal = true;
            self.pos += 1; // consume '.'
            self.consume_dec_digits();
        }

        // Check for scientific exponent (`e`/`E` followed by `+`/`-`, digit, or end of number)
        if let Some(b'e' | b'E') = self.peek() {
            let after_e = self.peek_at(1);
            let is_exponent = match after_e {
                Some(b'+' | b'-') => true,
                Some(c) if c.is_ascii_digit() => true,
                // Trailing `1e` not followed by an identifier letter is a malformed exponent
                Some(c) if c.is_ascii_alphabetic() || c == b'_' => false,
                _ => true,
            };

            if is_exponent {
                is_float = true;
                self.pos += 1; // consume 'e'/'E'
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                let exp_start = self.pos;
                self.consume_dec_digits();
                let exp_slice = &self.bytes[exp_start..self.pos];
                let has_digit = exp_slice.iter().any(u8::is_ascii_digit);
                if !has_digit {
                    // Consume any trailing ident chars to avoid spurious split tokens
                    while let Some(b) = self.peek() {
                        if is_ident_continue(b) {
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    self.error(
                        LexErrorKind::InvalidNumber,
                        start,
                        self.pos,
                        format!(
                            "malformed exponent in numeric literal `{}`",
                            &self.src[start..self.pos]
                        ),
                    );
                    self.emit(TokenKind::Error, start, self.pos);
                    return;
                }
            }
        }

        // Check for attached lowercase unit suffix (e.g. `50ms`, `100usd`, `3.5kg`)
        if !is_float && self.peek().is_some_and(|c| c.is_ascii_lowercase()) {
            self.pos += 1;
            while let Some(b) = self.peek() {
                if is_ident_continue(b) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            self.emit(TokenKind::UnitLit, start, self.pos);
            return;
        }

        // Reject stray uppercase/underscore suffix immediately glued to a number
        if self
            .peek()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        {
            while let Some(b) = self.peek() {
                if is_ident_continue(b) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            self.error(
                LexErrorKind::InvalidNumber,
                start,
                self.pos,
                format!(
                    "invalid suffix on numeric literal `{}`",
                    &self.src[start..self.pos]
                ),
            );
            self.emit(TokenKind::Error, start, self.pos);
            return;
        }

        let kind = if is_float {
            TokenKind::FloatLit
        } else if is_decimal {
            TokenKind::DecLit
        } else {
            TokenKind::IntLit
        };
        self.emit(kind, start, self.pos);
    }

    fn lex_radix_int(&mut self, start: usize, radix: u32) {
        self.pos += 2; // consume 0x / 0b / 0o
        let mut has_digit = false;
        let mut invalid = false;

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
            self.error(
                LexErrorKind::InvalidNumber,
                start,
                self.pos,
                format!(
                    "invalid base-{radix} integer literal `{}`",
                    &self.src[start..self.pos]
                ),
            );
            self.emit(TokenKind::Error, start, self.pos);
        } else {
            self.emit(TokenKind::IntLit, start, self.pos);
        }
    }

    fn consume_dec_digits(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    // ── String Literals & Nested String Interpolation ────────────────────

    fn lex_string(&mut self, start: usize, resuming: bool) {
        self.pos += 1; // consume opening `"` or interpolation-closing `}`

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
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
                    // Escape sequence: skip backslash and next character if present
                    self.pos += 1;
                    if self.pos < self.bytes.len() {
                        let ch = self.src[self.pos..].chars().next().unwrap();
                        let ch_len = ch.len_utf8();
                        if is_bidi_control(ch) {
                            self.error(
                                LexErrorKind::BidiControl,
                                self.pos,
                                self.pos + ch_len,
                                format!(
                                    "forbidden Unicode Bidi control character U+{:04X}",
                                    ch as u32
                                ),
                            );
                        }
                        self.pos += ch_len;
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
                        "NUL byte (U+0000) is forbidden in Gift source files",
                    );
                    self.pos += 1;
                }
                _ if b < 0x80 => {
                    self.pos += 1;
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    let ch_len = ch.len_utf8();
                    if is_bidi_control(ch) {
                        self.error(
                            LexErrorKind::BidiControl,
                            self.pos,
                            self.pos + ch_len,
                            format!(
                                "forbidden Unicode Bidi control character U+{:04X} inside string",
                                ch as u32
                            ),
                        );
                    }
                    self.pos += ch_len;
                }
            }
        }

        // Reached EOF without closing quote
        self.error(
            LexErrorKind::UnterminatedString,
            start,
            self.pos,
            "unterminated string literal",
        );
        self.emit(TokenKind::Error, start, self.pos);
    }

    // ── Comments & Slash Operators (SWAR 8-byte fast path) ───────────────

    fn lex_slash(&mut self, start: usize) {
        match self.peek_at(1) {
            Some(b'/') => self.lex_line_comment(start),
            Some(b'*') => self.lex_forbidden_block_comment(start),
            Some(b'=') => {
                self.pos += 2;
                self.emit(TokenKind::SlashEq, start, self.pos);
            }
            _ => {
                self.pos += 1;
                self.emit(TokenKind::Slash, start, self.pos);
            }
        }
    }

    fn lex_line_comment(&mut self, start: usize) {
        self.pos += 2; // consume `//`
        let kind = match self.peek() {
            Some(b'!') => {
                self.pos += 1;
                TokenKind::InnerDocComment
            }
            Some(b'/') => {
                if self.peek_at(1) == Some(b'/') {
                    // `////` and longer are ordinary LineComment per Spec §1.4
                    TokenKind::LineComment
                } else {
                    self.pos += 1;
                    TokenKind::OuterDocComment
                }
            }
            _ => TokenKind::LineComment,
        };

        while self.pos < self.bytes.len() {
            // SWAR 8-byte fast path for safe ASCII comment payload
            while self.pos + 8 <= self.bytes.len() {
                let word = load_u64_ne(self.bytes, self.pos);
                if swar_all_safe_comment_ascii(word) {
                    self.pos += 8;
                } else {
                    break;
                }
            }

            if self.pos >= self.bytes.len() {
                break;
            }

            let b = self.bytes[self.pos];
            if b == b'\n' || b == b'\r' {
                break;
            } else if b == 0x00 {
                self.error(
                    LexErrorKind::UnexpectedChar,
                    self.pos,
                    self.pos + 1,
                    "NUL byte (U+0000) is forbidden in Gift source files",
                );
                self.pos += 1;
            } else if b < 0x80 {
                self.pos += 1;
            } else {
                let ch = self.src[self.pos..].chars().next().unwrap();
                let ch_len = ch.len_utf8();
                if is_bidi_control(ch) {
                    self.error(
                        LexErrorKind::BidiControl,
                        self.pos,
                        self.pos + ch_len,
                        format!(
                            "forbidden Unicode Bidi control character U+{:04X} inside comment",
                            ch as u32
                        ),
                    );
                }
                self.pos += ch_len;
            }
        }

        self.emit(kind, start, self.pos);
    }

    fn lex_forbidden_block_comment(&mut self, start: usize) {
        self.pos += 2; // consume `/*`
        let mut depth: u32 = 1;
        while self.pos < self.bytes.len() && depth > 0 {
            if self.bytes[self.pos] == b'/' && self.peek_at(1) == Some(b'*') {
                depth += 1;
                self.pos += 2;
            } else if self.bytes[self.pos] == b'*' && self.peek_at(1) == Some(b'/') {
                depth -= 1;
                self.pos += 2;
            } else {
                let b = self.bytes[self.pos];
                if b >= 0x80 {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    let ch_len = ch.len_utf8();
                    if is_bidi_control(ch) {
                        self.error(
                            LexErrorKind::BidiControl,
                            self.pos,
                            self.pos + ch_len,
                            format!(
                                "forbidden Unicode Bidi control character U+{:04X}",
                                ch as u32
                            ),
                        );
                    }
                    self.pos += ch_len;
                } else {
                    self.pos += 1;
                }
            }
        }
        self.error(
            LexErrorKind::ForbiddenBlockComment,
            start,
            self.pos,
            "block comments '/* ... */' are forbidden in Gift Core v1.0; use '//', '///', or '//!'",
        );
        self.emit(TokenKind::Error, start, self.pos);
    }

    // ── Operators ────────────────────────────────────────────────────────

    fn lex_dot(&mut self, start: usize) {
        if self.peek_at(1) == Some(b'.') {
            if self.peek_at(2) == Some(b'=') {
                self.pos += 3;
                self.emit(TokenKind::DotDotEq, start, self.pos);
            } else {
                self.pos += 2;
                self.emit(TokenKind::DotDot, start, self.pos);
            }
        } else {
            self.pos += 1;
            self.emit(TokenKind::Dot, start, self.pos);
        }
    }

    fn lex_question(&mut self, start: usize) {
        match self.peek_at(1) {
            Some(b'.') => {
                self.pos += 2;
                self.error(
                    LexErrorKind::ForbiddenOptionalChain,
                    start,
                    self.pos,
                    "optional chaining '?.' is forbidden in Gift Core v1.0; use postfix '?', '??', or '|>'",
                );
                self.emit(TokenKind::Error, start, self.pos);
            }
            Some(b'?') => {
                self.pos += 2;
                self.emit(TokenKind::QuestionQuestion, start, self.pos);
            }
            _ => {
                self.pos += 1;
                self.emit(TokenKind::Question, start, self.pos);
            }
        }
    }

    fn lex_eq_or_single(&mut self, start: usize, single: TokenKind, with_eq: TokenKind) {
        if self.peek_at(1) == Some(b'=') {
            self.pos += 2;
            self.emit(with_eq, start, self.pos);
        } else {
            self.pos += 1;
            self.emit(single, start, self.pos);
        }
    }

    fn lex_minus(&mut self, start: usize) {
        match self.peek_at(1) {
            Some(b'>') => {
                self.pos += 2;
                self.emit(TokenKind::Arrow, start, self.pos);
            }
            Some(b'=') => {
                self.pos += 2;
                self.emit(TokenKind::MinusEq, start, self.pos);
            }
            _ => {
                self.pos += 1;
                self.emit(TokenKind::Minus, start, self.pos);
            }
        }
    }

    fn lex_amp(&mut self, start: usize) {
        match self.peek_at(1) {
            Some(b'&') => {
                self.pos += 2;
                self.emit(TokenKind::AmpAmp, start, self.pos);
            }
            Some(b'=') => {
                self.pos += 2;
                self.emit(TokenKind::AmpEq, start, self.pos);
            }
            _ => {
                self.pos += 1;
                self.emit(TokenKind::Amp, start, self.pos);
            }
        }
    }

    fn lex_pipe(&mut self, start: usize) {
        match self.peek_at(1) {
            Some(b'|') => {
                self.pos += 2;
                self.emit(TokenKind::PipePipe, start, self.pos);
            }
            Some(b'>') => {
                self.pos += 2;
                self.emit(TokenKind::PipeGt, start, self.pos);
            }
            Some(b'=') => {
                self.pos += 2;
                self.emit(TokenKind::PipeEq, start, self.pos);
            }
            _ => {
                self.pos += 1;
                self.emit(TokenKind::Pipe, start, self.pos);
            }
        }
    }

    fn lex_eq(&mut self, start: usize) {
        if self.peek_at(1) == Some(b'=') {
            if self.peek_at(2) == Some(b'>') {
                self.pos += 3;
                self.emit(TokenKind::Implies, start, self.pos);
            } else {
                self.pos += 2;
                self.emit(TokenKind::EqEq, start, self.pos);
            }
        } else {
            self.pos += 1;
            self.emit(TokenKind::Eq, start, self.pos);
        }
    }

    fn lex_lt(&mut self, start: usize) {
        match self.peek_at(1) {
            Some(b'=') => {
                if self.peek_at(2) == Some(b'=') && self.peek_at(3) == Some(b'>') {
                    self.pos += 4;
                    self.emit(TokenKind::Iff, start, self.pos);
                } else {
                    self.pos += 2;
                    self.emit(TokenKind::LtEq, start, self.pos);
                }
            }
            Some(b'<') => {
                if self.peek_at(2) == Some(b'=') {
                    self.pos += 3;
                    self.emit(TokenKind::ShlEq, start, self.pos);
                } else {
                    self.pos += 2;
                    self.emit(TokenKind::Shl, start, self.pos);
                }
            }
            _ => {
                self.pos += 1;
                self.emit(TokenKind::Lt, start, self.pos);
            }
        }
    }

    fn lex_gt(&mut self, start: usize) {
        match self.peek_at(1) {
            Some(b'=') => {
                self.pos += 2;
                self.emit(TokenKind::GtEq, start, self.pos);
            }
            Some(b'>') => {
                if self.peek_at(2) == Some(b'=') {
                    self.pos += 3;
                    self.emit(TokenKind::ShrEq, start, self.pos);
                } else {
                    self.pos += 2;
                    self.emit(TokenKind::Shr, start, self.pos);
                }
            }
            _ => {
                self.pos += 1;
                self.emit(TokenKind::Gt, start, self.pos);
            }
        }
    }

    // ── Unexpected & Bidi Control Characters ─────────────────────────────

    fn lex_unexpected_or_bidi(&mut self, start: usize) {
        let ch = self.src[start..].chars().next().unwrap();
        let end = start + ch.len_utf8();
        self.pos = end;

        if is_bidi_control(ch) {
            self.error(
                LexErrorKind::BidiControl,
                start,
                end,
                format!(
                    "forbidden Unicode Bidi control character U+{:04X}",
                    ch as u32
                ),
            );
        } else if ch == '\0' {
            self.error(
                LexErrorKind::UnexpectedChar,
                start,
                end,
                "NUL byte (U+0000) is forbidden in Gift source files",
            );
        } else {
            self.error(
                LexErrorKind::UnexpectedChar,
                start,
                end,
                format!("unexpected character `{ch}` (U+{:04X})", ch as u32),
            );
        }
        self.emit(TokenKind::Error, start, end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::{ALL_KEYWORDS_21, KW_PHF_TABLE, kw_phf_lookup};

    fn assert_lossless(src: &str, out: &LexOutput) {
        let mut reconstructed = String::with_capacity(src.len());
        let mut prev_end: u32 = 0;
        for tok in &out.tokens {
            assert_eq!(
                tok.start, prev_end,
                "gap or overlap before token {tok:?} in `{src}`"
            );
            reconstructed.push_str(tok.slice(src));
            prev_end = tok.end();
        }
        assert_eq!(out.tokens.last().map(|t| t.kind), Some(TokenKind::Eof));
        assert_eq!(prev_end as usize, src.len());
        assert_eq!(reconstructed, src, "lossless roundtrip mismatch");
    }

    #[test]
    fn lex_all_21_keywords_and_phf_collision_freedom() {
        assert_eq!(KW_PHF_TABLE.iter().filter(|s| s.is_some()).count(), 21);

        let src = ALL_KEYWORDS_21
            .iter()
            .map(|(kw, _)| *kw)
            .collect::<Vec<_>>()
            .join(" ");
        let out = lex(&src);
        assert!(out.errors.is_empty(), "unexpected errors: {:?}", out.errors);
        assert_lossless(&src, &out);

        let non_trivia: Vec<TokenKind> = out
            .tokens
            .iter()
            .filter(|t| !t.kind.is_trivia() && t.kind != TokenKind::Eof)
            .map(|t| t.kind)
            .collect();
        let expected: Vec<TokenKind> = ALL_KEYWORDS_21.iter().map(|(_, k)| *k).collect();
        assert_eq!(non_trivia, expected);

        for &(kw, kind) in &ALL_KEYWORDS_21 {
            assert_eq!(kw_phf_lookup(kw), Some(kind));
        }
    }

    #[test]
    fn swar_fast_paths_long_ident_whitespace_and_comments() {
        let long_ws = " \t  \t   \t        \t  ";
        let long_ident = "very_long_ascii_identifier_exceeding_multiple_u64_words_1234567890";
        let long_comment = "// this is a very long ASCII single-line comment spanning many 8-byte SWAR words!\n";
        let outer_doc = "/// outer doc comment spanning more than sixteen bytes cleanly\n";
        let inner_doc = "//! inner module doc comment spanning more than sixteen bytes cleanly\n";
        let four_slash = "//// four slashes is a normal line comment per spec 1.4\n";
        let src = format!("{inner_doc}{outer_doc}{four_slash}{long_ws}{long_ident} {long_comment}");

        let out = lex(&src);
        assert!(out.errors.is_empty(), "unexpected errors: {:?}", out.errors);
        assert_lossless(&src, &out);

        let kinds: Vec<TokenKind> = out.tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::InnerDocComment,
                TokenKind::Newline,
                TokenKind::OuterDocComment,
                TokenKind::Newline,
                TokenKind::LineComment,
                TokenKind::Newline,
                TokenKind::Whitespace,
                TokenKind::LowerIdent,
                TokenKind::Whitespace,
                TokenKind::LineComment,
                TokenKind::Newline,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn rejects_all_unicode_bidi_controls() {
        let bidi_chars = [
            '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}',
            '\u{2068}', '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
        ];
        for ch in bidi_chars {
            let src = format!("bind x = 1 {ch} // ok\n");
            let out = lex(&src);
            assert_lossless(&src, &out);
            assert!(
                out.errors.iter().any(|e| e.kind == LexErrorKind::BidiControl),
                "expected BidiControl error for U+{:04X}",
                ch as u32
            );
        }

        // Also rejected inside comments and strings
        let in_comment = "// sneaky \u{202E} comment\n";
        let out_c = lex(in_comment);
        assert_lossless(in_comment, &out_c);
        assert_eq!(out_c.errors.len(), 1);
        assert_eq!(out_c.errors[0].kind, LexErrorKind::BidiControl);

        let in_string = "\"hello \u{2066} world\"";
        let out_s = lex(in_string);
        assert_lossless(in_string, &out_s);
        assert_eq!(out_s.errors.len(), 1);
        assert_eq!(out_s.errors[0].kind, LexErrorKind::BidiControl);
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

        let bare = "bind x = 1\rbind y = 2\n";
        let out_bare = lex(bare);
        assert_lossless(bare, &out_bare);
        assert_eq!(out_bare.errors.len(), 1);
        assert_eq!(out_bare.errors[0].kind, LexErrorKind::BareCr);
        assert_eq!(out_bare.errors[0].kind.code(), "E-LEX-CR");
    }

    #[test]
    fn rejects_all_clean_spec_forbidden_constructs() {
        let src = "@derive(Eq); /* block */ a?.b __hidden unsafe usize";
        let out = lex(src);
        assert_lossless(src, &out);

        let err_kinds: Vec<LexErrorKind> = out.errors.iter().map(|e| e.kind).collect();
        assert_eq!(
            err_kinds,
            vec![
                LexErrorKind::ForbiddenAt,
                LexErrorKind::ForbiddenSemicolon,
                LexErrorKind::ForbiddenBlockComment,
                LexErrorKind::ForbiddenOptionalChain,
                LexErrorKind::DoubleUnderscore,
                LexErrorKind::ForbiddenLegacyKeyword,
                LexErrorKind::ForbiddenLegacyKeyword,
            ]
        );
    }

    #[test]
    fn nested_string_interpolation_with_balanced_braces() {
        let src = r#""hello {name}, { { a } }, nested: {"inner {x}"}""#;
        let out = lex(src);
        assert!(out.errors.is_empty(), "unexpected errors: {:?}", out.errors);
        assert_lossless(src, &out);

        let kinds: Vec<TokenKind> = out
            .tokens
            .iter()
            .filter(|t| !t.kind.is_trivia() && t.kind != TokenKind::Eof)
            .map(|t| t.kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::StringStart, // "hello {
                TokenKind::LowerIdent,  // name
                TokenKind::StringMid,   // }, {
                TokenKind::LBrace,      // {
                TokenKind::LowerIdent,  // a
                TokenKind::RBrace,      // }
                TokenKind::StringMid,   // }, nested: {
                TokenKind::StringStart, // "inner {
                TokenKind::LowerIdent,  // x
                TokenKind::StringEnd,   // }"
                TokenKind::StringEnd,   // }"
            ]
        );
    }

    #[test]
    fn numbers_ranges_method_calls_and_units() {
        let src = "0..10 0..=10 0.abs() 3.14 1e10 2.5e-3 50ms 100usd 0xff 0b1010 0o755";
        let out = lex(src);
        assert!(out.errors.is_empty(), "unexpected errors: {:?}", out.errors);
        assert_lossless(src, &out);

        let kinds: Vec<TokenKind> = out
            .tokens
            .iter()
            .filter(|t| !t.kind.is_trivia() && t.kind != TokenKind::Eof)
            .map(|t| t.kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::IntLit,
                TokenKind::DotDot,
                TokenKind::IntLit,
                TokenKind::IntLit,
                TokenKind::DotDotEq,
                TokenKind::IntLit,
                TokenKind::IntLit,
                TokenKind::Dot,
                TokenKind::LowerIdent,
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::DecLit,
                TokenKind::FloatLit,
                TokenKind::FloatLit,
                TokenKind::UnitLit,
                TokenKind::UnitLit,
                TokenKind::IntLit,
                TokenKind::IntLit,
                TokenKind::IntLit,
            ]
        );
    }

    #[test]
    fn invalid_numbers_and_unterminated_string() {
        let src = "0x 0b102 1.5e+ \"unclosed";
        let out = lex(src);
        assert_lossless(src, &out);

        let err_kinds: Vec<LexErrorKind> = out.errors.iter().map(|e| e.kind).collect();
        assert_eq!(
            err_kinds,
            vec![
                LexErrorKind::InvalidNumber,
                LexErrorKind::InvalidNumber,
                LexErrorKind::InvalidNumber,
                LexErrorKind::UnterminatedString,
            ]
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
