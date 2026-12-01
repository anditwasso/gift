//! Token definitions, 32-slot Perfect Hash Function for the frozen 21-word
//! Gift Core v1.0 keyword vocabulary, compact 12-byte `Token`, and `LexError`.
//!
//! Pure Rust `std`, zero external crates, `#![forbid(unsafe_code)]` compatible.

use std::fmt;
use std::ops::Range;

pub const E_LEX_BIDI: &str = "E-LEX-BIDI";
pub const E_LEX_CR: &str = "E-LEX-CR";
pub const E_LEX_DOUBLE_UNDERSCORE: &str = "E-LEX-DOUBLE-UNDERSCORE";
pub const E_LEX_NO_AT: &str = "E-LEX-NO-AT";
pub const E_LEX_NO_SEMI: &str = "E-LEX-NO-SEMI";
pub const E_LEX_NO_BLOCK_COMMENT: &str = "E-LEX-NO-BLOCK-COMMENT";
pub const E_LEX_NO_OPT_CHAIN: &str = "E-LEX-NO-OPT-CHAIN";
pub const E_LEX_FORBIDDEN_LEGACY_KW: &str = "E-SYN-NO-UNSAFE";
pub const E_LEX_UNTERMINATED_STRING: &str = "E-LEX-UNTERMINATED-STRING";
pub const E_LEX_INVALID_NUMBER: &str = "E-LEX-INVALID-NUMBER";
pub const E_LEX_UNEXPECTED_CHAR: &str = "E-LEX-UNEXPECTED-CHAR";

/// Token kind covering all 21 frozen Gift Core v1.0 keywords (17 core + 2 contextual
/// and 2 loop-only reserved), identifiers, literals, operators/punctuation, trivia,
/// `Error`, and `Eof`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TokenKind {
    // 17 Core (Global) Keywords
    KwType,
    KwFn,
    KwPort,
    KwUnit,
    KwBind,
    KwAlways,
    KwKeep,
    KwNever,
    KwWhen,
    KwElse,
    KwCheck,
    KwMatch,
    KwFor,
    KwDecide,
    KwTrue,
    KwFalse,
    KwWithin,
    // 2 Contextual (`in`, `by`) + 2 Loop-Only (`break`, `continue`)
    KwIn,
    KwBy,
    KwBreak,
    KwContinue,
    // Identifiers & Literals
    LowerIdent,
    UpperIdent,
    Underscore,
    IntLit,
    DecLit,
    FloatLit,
    UnitLit,
    StringLit,
    StringStart,
    StringMid,
    StringEnd,
    // Delimiters & Punctuation
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    DotDot,
    DotDotEq,
    Hash,
    Question,
    QuestionQuestion,
    Arrow,
    PipeGt,
    Implies,
    Iff,
    // Operators
    Plus,
    PlusEq,
    Minus,
    MinusEq,
    Star,
    StarEq,
    Slash,
    SlashEq,
    Percent,
    PercentEq,
    Amp,
    AmpAmp,
    AmpEq,
    Pipe,
    PipePipe,
    PipeEq,
    Caret,
    CaretEq,
    Tilde,
    Bang,
    BangEq,
    Eq,
    EqEq,
    Lt,
    LtEq,
    Shl,
    ShlEq,
    Gt,
    GtEq,
    Shr,
    ShrEq,
    // Trivia & Special
    Whitespace,
    Newline,
    LineComment,
    OuterDocComment,
    InnerDocComment,
    Error,
    Eof,
}

const F_CORE_KW: u8 = 1 << 0;
const F_CTX_KW: u8 = 1 << 1;
const F_LOOP_KW: u8 = 1 << 2;
const F_BOOL: u8 = 1 << 3;
const F_IDENT: u8 = 1 << 4;
const F_LOWER_LIKE: u8 = 1 << 5;
const F_TRIVIA: u8 = 1 << 6;
const F_COMMENT: u8 = 1 << 7;

const TOKEN_KIND_COUNT: usize = TokenKind::Eof as usize + 1;

const fn build_token_flags() -> [u8; TOKEN_KIND_COUNT] {
    let mut flags = [0u8; TOKEN_KIND_COUNT];
    let mut i = TokenKind::KwType as usize;
    while i <= TokenKind::KwWithin as usize {
        flags[i] |= F_CORE_KW;
        i += 1;
    }
    const EXTRA: &[(TokenKind, u8)] = &[
        (TokenKind::KwIn, F_CTX_KW | F_LOWER_LIKE),
        (TokenKind::KwBy, F_CTX_KW | F_LOWER_LIKE),
        (TokenKind::KwBreak, F_LOOP_KW),
        (TokenKind::KwContinue, F_LOOP_KW),
        (TokenKind::KwTrue, F_BOOL),
        (TokenKind::KwFalse, F_BOOL),
        (TokenKind::LowerIdent, F_IDENT | F_LOWER_LIKE),
        (TokenKind::UpperIdent, F_IDENT),
        (TokenKind::Underscore, F_IDENT),
        (TokenKind::Whitespace, F_TRIVIA),
        (TokenKind::Newline, F_TRIVIA),
        (TokenKind::LineComment, F_TRIVIA | F_COMMENT),
        (TokenKind::OuterDocComment, F_TRIVIA | F_COMMENT),
        (TokenKind::InnerDocComment, F_TRIVIA | F_COMMENT),
    ];
    let mut j = 0;
    while j < EXTRA.len() {
        flags[EXTRA[j].0 as usize] |= EXTRA[j].1;
        j += 1;
    }
    flags
}

const TOKEN_FLAGS: [u8; TOKEN_KIND_COUNT] = build_token_flags();

impl TokenKind {
    #[inline]
    const fn has_any(self, mask: u8) -> bool {
        (TOKEN_FLAGS[self as usize] & mask) != 0
    }

    #[inline]
    #[must_use]
    pub const fn is_core_keyword(self) -> bool {
        self.has_any(F_CORE_KW)
    }
    #[inline]
    #[must_use]
    pub const fn is_contextual_keyword(self) -> bool {
        self.has_any(F_CTX_KW)
    }
    #[inline]
    #[must_use]
    pub const fn is_loop_keyword(self) -> bool {
        self.has_any(F_LOOP_KW)
    }
    #[inline]
    #[must_use]
    pub const fn is_keyword(self) -> bool {
        self.has_any(F_CORE_KW | F_CTX_KW | F_LOOP_KW)
    }
    #[inline]
    #[must_use]
    pub const fn is_bool_lit(self) -> bool {
        self.has_any(F_BOOL)
    }
    #[inline]
    #[must_use]
    pub const fn is_ident(self) -> bool {
        self.has_any(F_IDENT)
    }
    #[inline]
    #[must_use]
    pub const fn is_lower_ident_like(self) -> bool {
        self.has_any(F_LOWER_LIKE)
    }
    #[inline]
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        self.has_any(F_TRIVIA)
    }
    #[inline]
    #[must_use]
    pub const fn is_comment(self) -> bool {
        self.has_any(F_COMMENT)
    }
}

/// All 21 frozen Gift Core v1.0 keywords paired with their `TokenKind`.
pub const ALL_KEYWORDS_21: [(&str, TokenKind); 21] = [
    ("type", TokenKind::KwType),
    ("fn", TokenKind::KwFn),
    ("port", TokenKind::KwPort),
    ("unit", TokenKind::KwUnit),
    ("bind", TokenKind::KwBind),
    ("always", TokenKind::KwAlways),
    ("keep", TokenKind::KwKeep),
    ("never", TokenKind::KwNever),
    ("when", TokenKind::KwWhen),
    ("else", TokenKind::KwElse),
    ("check", TokenKind::KwCheck),
    ("match", TokenKind::KwMatch),
    ("for", TokenKind::KwFor),
    ("decide", TokenKind::KwDecide),
    ("true", TokenKind::KwTrue),
    ("false", TokenKind::KwFalse),
    ("within", TokenKind::KwWithin),
    ("in", TokenKind::KwIn),
    ("by", TokenKind::KwBy),
    ("break", TokenKind::KwBreak),
    ("continue", TokenKind::KwContinue),
];

/// Computes the O(1) 32-slot Perfect Hash Function index for a byte slice of length >= 2.
#[inline]
pub const fn kw_phf_slot(bytes: &[u8]) -> usize {
    let h = (bytes[0] as u32).wrapping_mul(2)
        ^ (bytes[1] as u32).wrapping_mul(191)
        ^ (bytes[bytes.len() - 1] as u32).wrapping_mul(31)
        ^ (bytes.len() as u32).wrapping_mul(17);
    ((h >> 4) & 31) as usize
}

const fn build_kw_phf_table() -> [Option<(&'static str, TokenKind)>; 32] {
    let mut table: [Option<(&'static str, TokenKind)>; 32] = [None; 32];
    let mut i = 0;
    while i < ALL_KEYWORDS_21.len() {
        let (kw, kind) = ALL_KEYWORDS_21[i];
        let slot = kw_phf_slot(kw.as_bytes());
        assert!(table[slot].is_none(), "PHF slot collision detected");
        table[slot] = Some((kw, kind));
        i += 1;
    }
    table
}

/// Compile-time 32-slot Perfect Hash Function table for all 21 frozen keywords.
pub static KW_PHF_TABLE: [Option<(&'static str, TokenKind)>; 32] = build_kw_phf_table();

/// O(1) collision-free Perfect Hash Function lookup for all 21 Gift Core v1.0 keywords.
#[inline]
#[must_use]
pub fn kw_phf_lookup(ident: &str) -> Option<TokenKind> {
    let bytes = ident.as_bytes();
    if !(2..=8).contains(&bytes.len()) {
        return None;
    }
    match KW_PHF_TABLE[kw_phf_slot(bytes)] {
        Some((kw, kind)) if kw == ident => Some(kind),
        _ => None,
    }
}

/// Compact 12-byte lossless lexical token referencing a byte slice in the source string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    pub kind: TokenKind,
    pub start: u32,
    pub len: u32,
}

const _: () = assert!(std::mem::size_of::<Token>() == 12);

impl Token {
    #[inline]
    #[must_use]
    pub const fn new(kind: TokenKind, start: u32, len: u32) -> Self {
        Self { kind, start, len }
    }
    #[inline]
    #[must_use]
    pub const fn end(self) -> u32 {
        self.start + self.len
    }
    #[inline]
    #[must_use]
    pub const fn range(self) -> Range<usize> {
        (self.start as usize)..((self.start + self.len) as usize)
    }
    #[inline]
    #[must_use]
    pub fn slice(self, src: &str) -> &str {
        &src[self.range()]
    }
}

/// Classification of lexical errors enforced by Gift Core v1.0 Clean Spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LexErrorKind {
    BidiControl,
    BareCr,
    DoubleUnderscore,
    ForbiddenAt,
    ForbiddenSemicolon,
    ForbiddenBlockComment,
    ForbiddenOptionalChain,
    ForbiddenLegacyKeyword,
    UnterminatedString,
    InvalidNumber,
    UnexpectedChar,
}

const LEX_ERROR_CODES: [&str; 11] = [
    E_LEX_BIDI,
    E_LEX_CR,
    E_LEX_DOUBLE_UNDERSCORE,
    E_LEX_NO_AT,
    E_LEX_NO_SEMI,
    E_LEX_NO_BLOCK_COMMENT,
    E_LEX_NO_OPT_CHAIN,
    E_LEX_FORBIDDEN_LEGACY_KW,
    E_LEX_UNTERMINATED_STRING,
    E_LEX_INVALID_NUMBER,
    E_LEX_UNEXPECTED_CHAR,
];

impl LexErrorKind {
    #[inline]
    #[must_use]
    pub const fn code(self) -> &'static str {
        LEX_ERROR_CODES[self as usize]
    }
}

/// Lexical diagnostic emitted during tokenization with exact byte span `[start, end)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LexError {
    pub kind: LexErrorKind,
    pub start: u32,
    pub end: u32,
    pub message: String,
}

impl LexError {
    #[must_use]
    pub fn new(kind: LexErrorKind, start: u32, end: u32, message: impl Into<String>) -> Self {
        Self {
            kind,
            start,
            end,
            message: message.into(),
        }
    }
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} [{}..{}]: {}",
            self.kind.code(),
            self.start,
            self.end,
            self.message
        )
    }
}

#[cfg(test)]
mod tests {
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
        let count =
            |p: fn(TokenKind) -> bool| ALL_KEYWORDS_21.iter().filter(|(_, k)| p(*k)).count();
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
}
