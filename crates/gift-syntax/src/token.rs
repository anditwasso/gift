//! Token definitions, 32-slot Perfect Hash Function for the frozen 21-word
//! Gift Core v1.0 keyword vocabulary, compact 12-byte `Token`, and `LexError`.
//!
//! Pure Rust `std`, zero external crates, `#![forbid(unsafe_code)]` compatible.

use std::fmt;
use std::ops::Range;

/// Canonical diagnostic code for Unicode Bidi control character rejection.
pub const E_LEX_BIDI: &str = "E-LEX-BIDI";
/// Canonical diagnostic code for bare carriage return (`\r`) rejection.
pub const E_LEX_CR: &str = "E-LEX-CR";
/// Canonical diagnostic code for double-underscore (`__*`) identifier rejection.
pub const E_LEX_DOUBLE_UNDERSCORE: &str = "E-LEX-DOUBLE-UNDERSCORE";
/// Canonical diagnostic code for forbidden `@` prefix.
pub const E_LEX_NO_AT: &str = "E-LEX-NO-AT";
/// Canonical diagnostic code for forbidden explicit `;` semicolon.
pub const E_LEX_NO_SEMI: &str = "E-LEX-NO-SEMI";
/// Canonical diagnostic code for forbidden `/* ... */` block comment.
pub const E_LEX_NO_BLOCK_COMMENT: &str = "E-LEX-NO-BLOCK-COMMENT";
/// Canonical diagnostic code for forbidden `?.` optional chaining operator.
pub const E_LEX_NO_OPT_CHAIN: &str = "E-LEX-NO-OPT-CHAIN";
/// Canonical diagnostic code for forbidden legacy keywords (`unsafe`, `usize`).
pub const E_LEX_FORBIDDEN_LEGACY_KW: &str = "E-SYN-NO-UNSAFE";
/// Canonical diagnostic code for unterminated string literals.
pub const E_LEX_UNTERMINATED_STRING: &str = "E-LEX-UNTERMINATED-STRING";
/// Canonical diagnostic code for malformed numeric literals.
pub const E_LEX_INVALID_NUMBER: &str = "E-LEX-INVALID-NUMBER";
/// Canonical diagnostic code for unexpected/illegal characters.
pub const E_LEX_UNEXPECTED_CHAR: &str = "E-LEX-UNEXPECTED-CHAR";

/// Token kind covering all 21 frozen Gift Core v1.0 keywords (17 core + 2 contextual
/// + 2 loop-only reserved), identifiers, literals (including string interpolation
///   segments), operators/punctuation, trivia, `Error`, and `Eof`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TokenKind {
    // ── 17 Core (Global) Keywords ────────────────────────────────────────
    /// `type`
    KwType,
    /// `fn`
    KwFn,
    /// `port`
    KwPort,
    /// `unit`
    KwUnit,
    /// `bind`
    KwBind,
    /// `always`
    KwAlways,
    /// `keep`
    KwKeep,
    /// `never`
    KwNever,
    /// `when`
    KwWhen,
    /// `else`
    KwElse,
    /// `check`
    KwCheck,
    /// `match`
    KwMatch,
    /// `for`
    KwFor,
    /// `decide`
    KwDecide,
    /// `true`
    KwTrue,
    /// `false`
    KwFalse,
    /// `within`
    KwWithin,

    // ── 2 Contextual Keywords ────────────────────────────────────────────
    /// `in`
    KwIn,
    /// `by`
    KwBy,

    // ── 2 Loop-Only (Reserved) Keywords ──────────────────────────────────
    /// `break`
    KwBreak,
    /// `continue`
    KwContinue,

    // ── Identifiers ──────────────────────────────────────────────────────
    /// `[a-z][A-Za-z0-9_]*` or `_[a-z0-9][A-Za-z0-9_]*` (`ValueNS ⊎ ModNS`).
    LowerIdent,
    /// `[A-Z][A-Za-z0-9_]*` or `_[A-Z][A-Za-z0-9_]*` (`TypeNS`).
    UpperIdent,
    /// Single `_` wildcard / discard / wire-tag tombstone.
    Underscore,

    // ── Literals ─────────────────────────────────────────────────────────
    /// Integer literal (`42`, `1_000`, `0xff`, `0b1010`, `0o755`).
    IntLit,
    /// Decimal literal with fractional digits (`3.14`, `100.00`).
    DecLit,
    /// Floating-point literal with exponent (`1e10`, `3.14e-2`, `2.5E+3`).
    FloatLit,
    /// Numeric literal with attached lowercase unit suffix (`50ms`, `100usd`).
    UnitLit,
    /// Plain non-interpolated string literal (`"hello"`).
    StringLit,
    /// Opening segment of an interpolated string up to and including `{` (`"hello {`).
    StringStart,
    /// Middle segment of an interpolated string from `}` up to and including `{` (`} world {`).
    StringMid,
    /// Closing segment of an interpolated string from `}` up to and including `"` (`}!"`).
    StringEnd,

    // ── Delimiters ───────────────────────────────────────────────────────
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `{`
    LBrace,
    /// `}`
    RBrace,

    // ── Punctuation & Multi-Character Operators ──────────────────────────
    /// `,`
    Comma,
    /// `:`
    Colon,
    /// `.`
    Dot,
    /// `..`
    DotDot,
    /// `..=`
    DotDotEq,
    /// `#` (wire-tag prefix `#1`)
    Hash,
    /// `?`
    Question,
    /// `??`
    QuestionQuestion,
    /// `->`
    Arrow,
    /// `|>`
    PipeGt,
    /// `==>`
    Implies,
    /// `<==>`
    Iff,

    // ── Arithmetic, Bitwise, Logical, Comparison & Assignment Operators ──
    /// `+`
    Plus,
    /// `+=`
    PlusEq,
    /// `-`
    Minus,
    /// `-=`
    MinusEq,
    /// `*`
    Star,
    /// `*=`
    StarEq,
    /// `/`
    Slash,
    /// `/=`
    SlashEq,
    /// `%`
    Percent,
    /// `%=`
    PercentEq,
    /// `&`
    Amp,
    /// `&&`
    AmpAmp,
    /// `&=`
    AmpEq,
    /// `|`
    Pipe,
    /// `||`
    PipePipe,
    /// `|=`
    PipeEq,
    /// `^`
    Caret,
    /// `^=`
    CaretEq,
    /// `~`
    Tilde,
    /// `!`
    Bang,
    /// `!=`
    BangEq,
    /// `=`
    Eq,
    /// `==`
    EqEq,
    /// `<`
    Lt,
    /// `<=`
    LtEq,
    /// `<<`
    Shl,
    /// `<<=`
    ShlEq,
    /// `>`
    Gt,
    /// `>=`
    GtEq,
    /// `>>`
    Shr,
    /// `>>=`
    ShrEq,

    // ── Trivia ───────────────────────────────────────────────────────────
    /// Horizontal ASCII whitespace (`' '` and `'\t'`).
    Whitespace,
    /// Line ending (`\n` or `\r\n`).
    Newline,
    /// Ordinary line comment (`//...` or `////...`).
    LineComment,
    /// Outer doc comment (`///...`, where 4th char is not `/`).
    OuterDocComment,
    /// Inner module doc comment (`//!...`).
    InnerDocComment,

    // ── Special ──────────────────────────────────────────────────────────
    /// Lexically invalid or forbidden span (preserved for lossless roundtrip).
    Error,
    /// End of file (zero-length sentinel token).
    Eof,
}

impl TokenKind {
    /// Returns `true` for any of the 17 globally reserved core keywords.
    #[inline]
    #[must_use]
    pub const fn is_core_keyword(self) -> bool {
        matches!(
            self,
            Self::KwType
                | Self::KwFn
                | Self::KwPort
                | Self::KwUnit
                | Self::KwBind
                | Self::KwAlways
                | Self::KwKeep
                | Self::KwNever
                | Self::KwWhen
                | Self::KwElse
                | Self::KwCheck
                | Self::KwMatch
                | Self::KwFor
                | Self::KwDecide
                | Self::KwTrue
                | Self::KwFalse
                | Self::KwWithin
        )
    }

    /// Returns `true` for the 2 contextual keywords (`in`, `by`).
    #[inline]
    #[must_use]
    pub const fn is_contextual_keyword(self) -> bool {
        matches!(self, Self::KwIn | Self::KwBy)
    }

    /// Returns `true` for the 2 loop-only reserved keywords (`break`, `continue`).
    #[inline]
    #[must_use]
    pub const fn is_loop_keyword(self) -> bool {
        matches!(self, Self::KwBreak | Self::KwContinue)
    }

    /// Returns `true` for any of the 21 frozen keywords.
    #[inline]
    #[must_use]
    pub const fn is_keyword(self) -> bool {
        self.is_core_keyword() || self.is_contextual_keyword() || self.is_loop_keyword()
    }

    /// Returns `true` if the token is a boolean literal keyword (`true` or `false`).
    #[inline]
    #[must_use]
    pub const fn is_bool_lit(self) -> bool {
        matches!(self, Self::KwTrue | Self::KwFalse)
    }

    /// Returns `true` if the token is an identifier (`LowerIdent`, `UpperIdent`, or `Underscore`).
    #[inline]
    #[must_use]
    pub const fn is_ident(self) -> bool {
        matches!(self, Self::LowerIdent | Self::UpperIdent | Self::Underscore)
    }

    /// Returns `true` if the token can act as a `LowerIdent` in parser identifier positions
    /// (including contextual keywords `in` and `by`).
    #[inline]
    #[must_use]
    pub const fn is_lower_ident_like(self) -> bool {
        matches!(self, Self::LowerIdent | Self::KwIn | Self::KwBy)
    }

    /// Returns `true` if the token is trivia (whitespace, newline, or comment).
    #[inline]
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Whitespace
                | Self::Newline
                | Self::LineComment
                | Self::OuterDocComment
                | Self::InnerDocComment
        )
    }

    /// Returns `true` if the token is any comment variant.
    #[inline]
    #[must_use]
    pub const fn is_comment(self) -> bool {
        matches!(
            self,
            Self::LineComment | Self::OuterDocComment | Self::InnerDocComment
        )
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

/// Builds the 32-slot collision-free static PHF table at compile time.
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
    if bytes.len() < 2 || bytes.len() > 8 {
        return None;
    }
    let slot = kw_phf_slot(bytes);
    match KW_PHF_TABLE[slot] {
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

// Compile-time guarantee that `Token` stays compact at exactly 12 bytes.
const _: () = assert!(std::mem::size_of::<Token>() == 12);

impl Token {
    /// Creates a new token with the given kind, byte offset, and byte length.
    #[inline]
    #[must_use]
    pub const fn new(kind: TokenKind, start: u32, len: u32) -> Self {
        Self { kind, start, len }
    }

    /// Returns the exclusive end byte offset (`start + len`).
    #[inline]
    #[must_use]
    pub const fn end(self) -> u32 {
        self.start + self.len
    }

    /// Returns the byte range `start..end` as `Range<usize>`.
    #[inline]
    #[must_use]
    pub const fn range(self) -> Range<usize> {
        (self.start as usize)..((self.start + self.len) as usize)
    }

    /// Slices the original source text for this token.
    #[inline]
    #[must_use]
    pub fn slice(self, src: &str) -> &str {
        &src[self.range()]
    }
}

/// Classification of lexical errors enforced by Gift Core v1.0 Clean Spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LexErrorKind {
    /// Forbidden Unicode Bidi control character (`E-LEX-BIDI`).
    BidiControl,
    /// Bare carriage return `\r` without `\n` (`E-LEX-CR`).
    BareCr,
    /// Identifier starting with `__` (`E-LEX-DOUBLE-UNDERSCORE`).
    DoubleUnderscore,
    /// Forbidden `@` annotation/attribute prefix (`E-LEX-NO-AT`).
    ForbiddenAt,
    /// Forbidden explicit `;` semicolon (`E-LEX-NO-SEMI`).
    ForbiddenSemicolon,
    /// Forbidden `/* ... */` block comment (`E-LEX-NO-BLOCK-COMMENT`).
    ForbiddenBlockComment,
    /// Forbidden `?.` optional chaining operator (`E-LEX-NO-OPT-CHAIN`).
    ForbiddenOptionalChain,
    /// Forbidden legacy keyword (`usize` or `unsafe`).
    ForbiddenLegacyKeyword,
    /// Unterminated string literal or interpolation segment.
    UnterminatedString,
    /// Malformed numeric literal (empty radix digits, invalid base digit, or bad exponent).
    InvalidNumber,
    /// Unrecognized or illegal character (including NUL `U+0000`).
    UnexpectedChar,
}

impl LexErrorKind {
    /// Returns the canonical diagnostic code for this lexical error kind.
    #[inline]
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::BidiControl => E_LEX_BIDI,
            Self::BareCr => E_LEX_CR,
            Self::DoubleUnderscore => E_LEX_DOUBLE_UNDERSCORE,
            Self::ForbiddenAt => E_LEX_NO_AT,
            Self::ForbiddenSemicolon => E_LEX_NO_SEMI,
            Self::ForbiddenBlockComment => E_LEX_NO_BLOCK_COMMENT,
            Self::ForbiddenOptionalChain => E_LEX_NO_OPT_CHAIN,
            Self::ForbiddenLegacyKeyword => E_LEX_FORBIDDEN_LEGACY_KW,
            Self::UnterminatedString => E_LEX_UNTERMINATED_STRING,
            Self::InvalidNumber => E_LEX_INVALID_NUMBER,
            Self::UnexpectedChar => E_LEX_UNEXPECTED_CHAR,
        }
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
    /// Constructs a new lexical error.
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
        let occupied = KW_PHF_TABLE.iter().filter(|slot| slot.is_some()).count();
        assert_eq!(occupied, 21);

        for &(kw, expected_kind) in &ALL_KEYWORDS_21 {
            assert_eq!(
                kw_phf_lookup(kw),
                Some(expected_kind),
                "PHF lookup failed for keyword `{kw}`"
            );
            assert!(expected_kind.is_keyword());
        }
    }

    #[test]
    fn phf_rejects_non_keywords_and_legacy_words() {
        let non_keywords = [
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
        for word in non_keywords {
            assert_eq!(
                kw_phf_lookup(word),
                None,
                "unexpected PHF hit for `{word}`"
            );
        }
    }

    #[test]
    fn keyword_tier_counts_match_clean_spec_v1() {
        let core = ALL_KEYWORDS_21
            .iter()
            .filter(|(_, k)| k.is_core_keyword())
            .count();
        let contextual = ALL_KEYWORDS_21
            .iter()
            .filter(|(_, k)| k.is_contextual_keyword())
            .count();
        let loop_only = ALL_KEYWORDS_21
            .iter()
            .filter(|(_, k)| k.is_loop_keyword())
            .count();

        assert_eq!(core, 17);
        assert_eq!(contextual, 2);
        assert_eq!(loop_only, 2);
        assert_eq!(core + contextual + loop_only, 21);
    }
}
