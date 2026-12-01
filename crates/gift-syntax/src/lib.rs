#![forbid(unsafe_code)]

//! Layer 1 syntax frontend for Gift Core v1.0 (`gift-syntax`).
//!
//! Freezes the 21-word keyword vocabulary (`17 global + 2 contextual + 2 loop-only`),
//! strict ASCII identifier classification (rejecting `__*` with `E-LEX-DOUBLE-UNDERSCORE`),
//! the delimiter-aware ASI Mealy state machine, lossless CST, 18-level Pratt parser,
//! CST-to-UPQ IR lowering, and formatting/doc/lint/migration toolchains.

pub mod asi;
pub mod cst;
pub mod doc;
pub mod fmt;
pub mod lexer;
pub mod lint;
pub mod lower;
pub mod migrate;
pub mod module_loader;
pub mod parser;
pub mod token;

pub use module_loader::{
    LoadedModuleInfo, LoadedProgram, ModuleLoadError, ModuleLoader, TreeShakeStats,
};
pub use parser::{ParseResult, parse};

/// Diagnostic code emitted when an identifier starts with a double underscore (`__*`).
pub const E_LEX_DOUBLE_UNDERSCORE: &str = "E-LEX-DOUBLE-UNDERSCORE";

/// Diagnostic code emitted when an identifier is empty, non-ASCII, or malformed.
pub const E_LEX_INVALID_IDENT: &str = "E-LEX-INVALID-IDENT";

/// 17 globally reserved keywords in Gift Core v1.0.
pub const GLOBAL_KEYWORDS_17: [&str; 17] = [
    "type", "fn", "port", "unit", "bind", "always", "keep", "never", "when", "else", "check",
    "match", "for", "decide", "true", "false", "within",
];

/// 2 contextual keywords recognized only in unambiguous syntactic positions.
pub const CONTEXTUAL_KEYWORDS_2: [&str; 2] = ["in", "by"];

/// 2 loop-domain keywords valid only inside `for` loop bodies.
pub const LOOP_ONLY_KEYWORDS_2: [&str; 2] = ["break", "continue"];

/// Total frozen keyword count (`17 + 2 + 2 = 21`).
pub const FROZEN_KEYWORD_COUNT: usize =
    GLOBAL_KEYWORDS_17.len() + CONTEXTUAL_KEYWORDS_2.len() + LOOP_ONLY_KEYWORDS_2.len();

/// Line-leading continuation tokens (`T_cont`) that suppress `VirtualSemi` insertion.
pub const ASI_CONTINUATION_TOKENS: [&str; 10] = [
    ".", "|>", "??", "else", "by", "->", "||", "&&", "==>", "<==>",
];

/// Returns `true` if `word` is one of the 17 globally reserved keywords.
#[must_use]
pub fn is_global_keyword(word: &str) -> bool {
    GLOBAL_KEYWORDS_17.contains(&word)
}

/// Returns `true` if `word` is one of the 2 contextual keywords (`in`, `by`).
#[must_use]
pub fn is_contextual_keyword(word: &str) -> bool {
    CONTEXTUAL_KEYWORDS_2.contains(&word)
}

/// Returns `true` if `word` is one of the 2 loop-only keywords (`break`, `continue`).
#[must_use]
pub fn is_loop_only_keyword(word: &str) -> bool {
    LOOP_ONLY_KEYWORDS_2.contains(&word)
}

/// Returns `true` if `word` belongs to the frozen 21-word keyword table.
#[must_use]
pub fn is_frozen_keyword(word: &str) -> bool {
    is_global_keyword(word) || is_contextual_keyword(word) || is_loop_only_keyword(word)
}

/// Returns `true` if `tok` suppresses `VirtualSemi` when appearing at the start of the next line.
#[must_use]
pub fn is_asi_continuation_token(tok: &str) -> bool {
    ASI_CONTINUATION_TOKENS.contains(&tok)
}

/// Lexical classification of an ASCII identifier candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdentClass {
    /// `[a-z][A-Za-z0-9_]*` or `_[a-z0-9][A-Za-z0-9_]*` (`ValueNS ⊎ ModNS`).
    LowerIdent,
    /// `[A-Z][A-Za-z0-9_]*` or `_[A-Z][A-Za-z0-9_]*` (`TypeNS`).
    UpperIdent,
    /// Single `_` wildcard / discard / wire-tag tombstone.
    Underscore,
    /// Any `__*` prefix, rejected with `E-LEX-DOUBLE-UNDERSCORE`.
    DoubleUnderscoreError,
    /// Empty, non-ASCII, leading digit, or contains invalid characters.
    Invalid,
}

/// Classifies an identifier candidate according to Gift Core v1.0 lexical rules.
#[must_use]
pub fn classify_ident(text: &str) -> IdentClass {
    let bytes = text.as_bytes();
    if bytes.is_empty() || !text.is_ascii() {
        return IdentClass::Invalid;
    }

    if text == "_" {
        return IdentClass::Underscore;
    }

    if text.starts_with("__") {
        return IdentClass::DoubleUnderscoreError;
    }

    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return IdentClass::Invalid;
    }

    match bytes[0] {
        b'a'..=b'z' => IdentClass::LowerIdent,
        b'A'..=b'Z' => IdentClass::UpperIdent,
        b'_' => match bytes.get(1).copied() {
            Some(b'A'..=b'Z') => IdentClass::UpperIdent,
            Some(b'a'..=b'z' | b'0'..=b'9') => IdentClass::LowerIdent,
            _ => IdentClass::Invalid,
        },
        _ => IdentClass::Invalid,
    }
}

/// Validates an identifier candidate, mapping rejected classes to canonical diagnostic codes.
pub fn validate_ident(text: &str) -> Result<IdentClass, &'static str> {
    match classify_ident(text) {
        IdentClass::DoubleUnderscoreError => Err(E_LEX_DOUBLE_UNDERSCORE),
        IdentClass::Invalid => Err(E_LEX_INVALID_IDENT),
        valid => Ok(valid),
    }
}

/// Returns `true` if `text` is a valid file-private (`_` prefixed) identifier.
#[must_use]
pub fn is_file_private_ident(text: &str) -> bool {
    matches!(
        classify_ident(text),
        IdentClass::LowerIdent | IdentClass::UpperIdent
    ) && text.starts_with('_')
}

/// Delimiter kind tracked on the ASI Mealy machine stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DelimKind {
    /// `(...)` — suppresses `VirtualSemi` when on top of stack.
    Paren,
    /// `[...]` — suppresses `VirtualSemi` when on top of stack.
    Bracket,
    /// `{...}` — allows `VirtualSemi` even when nested inside `Paren` or `Bracket`.
    Brace,
}

/// Statement-termination readiness state of the ASI Mealy machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AsiMode {
    /// Start of a statement or after a non-terminating token; `Newline` will not emit `VS`.
    #[default]
    Start,
    /// Previous token belongs to `T_end`; `Newline` may emit `VS` unless suppressed.
    CanTerm,
}

/// Newline-sensitive ASI Mealy machine state (`(AsiMode, Vec<DelimKind>)`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AsiState {
    pub mode: AsiMode,
    pub delim_stack: Vec<DelimKind>,
}

impl AsiState {
    /// Creates an initial ASI state at `AsiMode::Start` with an empty delimiter stack.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes an opening delimiter onto the stack and resets mode to `Start`.
    pub fn push_delim(&mut self, delim: DelimKind) {
        self.delim_stack.push(delim);
        self.mode = AsiMode::Start;
    }

    /// Pops a matching closing delimiter from the stack and transitions to `CanTerm`.
    /// Returns `false` if the stack is empty or the top delimiter does not match `expected`.
    pub fn pop_delim(&mut self, expected: DelimKind) -> bool {
        if self.delim_stack.last().copied() == Some(expected) {
            self.delim_stack.pop();
            self.mode = AsiMode::CanTerm;
            true
        } else {
            false
        }
    }

    /// Returns `true` if the top of the delimiter stack is `Paren` or `Bracket`.
    #[must_use]
    pub fn suppresses_virtual_semi(&self) -> bool {
        matches!(
            self.delim_stack.last(),
            Some(DelimKind::Paren | DelimKind::Bracket)
        )
    }

    /// Updates readiness mode after consuming a non-trivia, non-delimiter token.
    pub fn on_token(&mut self, can_terminate: bool) {
        self.mode = if can_terminate {
            AsiMode::CanTerm
        } else {
            AsiMode::Start
        };
    }

    /// Returns `true` if a `Newline` followed by a token with `next_is_continuation`
    /// should emit a zero-width `VirtualSemi`.
    #[must_use]
    pub fn should_emit_virtual_semi(&self, next_is_continuation: bool) -> bool {
        self.mode == AsiMode::CanTerm && !self.suppresses_virtual_semi() && !next_is_continuation
    }

    /// Processes a `Newline`, returning `true` when `VirtualSemi` is emitted.
    pub fn on_newline(&mut self, next_is_continuation: bool) -> bool {
        if self.should_emit_virtual_semi(next_is_continuation) {
            self.mode = AsiMode::Start;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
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
}
