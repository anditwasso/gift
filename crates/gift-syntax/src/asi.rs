// SPDX-License-Identifier: MPL-2.0
//! Newline-aware Automatic Semicolon Insertion (ASI) Mealy state machine for Gift Core v1.0.
//!
//! Implements Section 5 of `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`: tracks bounded
//! `DelimStack`, suppresses `VirtualSemi` inside `Paren`/`Bracket` (re-enabling inside
//! nested `Brace`), and inserts zero-width `VirtualSemi` on newlines after statement-ending
//! tokens unless followed by a line-leading continuation (`AsiClass::BinaryContinuation`).

use std::fmt;

pub const DEFAULT_MAX_NESTING_DEPTH: usize = 256;
pub const E_SYN_MAX_NESTING_DEPTH: &str = "E-SYN-MAX-NESTING-DEPTH";
pub const E_SYN_UNMATCHED_DELIM: &str = "E-SYN-UNMATCHED-DELIM";

/// Line-leading continuation tokens (`T_cont`) from Gift Core v1.0 Section 5.
pub const CONTINUATION_TOKENS: [&str; 10] = [
    ".", "|>", "??", "else", "by", "->", "||", "&&", "==>", "<==>",
];

const DELIM_CHARS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

/// Delimiter kind tracked by [`DelimStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DelimKind {
    Paren,
    Bracket,
    Brace,
}

impl DelimKind {
    #[must_use]
    /// Returns the opening ASCII delimiter character for `self`.
    pub const fn open_char(self) -> char {
        DELIM_CHARS[self as usize].0
    }
    #[must_use]
    /// Returns the closing ASCII delimiter character for `self`.
    pub const fn close_char(self) -> char {
        DELIM_CHARS[self as usize].1
    }
}

impl fmt::Display for DelimKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.open_char(), self.close_char())
    }
}

/// Token classification consumed by [`AsiMachine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AsiClass {
    CanEndStmt,
    BinaryContinuation,
    LinePrefix,
    OpenDelim(DelimKind),
    CloseDelim(DelimKind),
    Newline,
    Trivia,
    Eof,
}

impl AsiClass {
    #[must_use]
    /// Returns `true` if this token class is horizontal whitespace or a comment.
    pub const fn is_trivia(self) -> bool {
        matches!(self, Self::Trivia)
    }
    #[must_use]
    /// Returns `true` if this token class is in `T_cont` and suppresses a preceding `VirtualSemi`.
    pub const fn suppresses_preceding_semi(self) -> bool {
        matches!(self, Self::BinaryContinuation)
    }
}

/// Statement-termination readiness state of the ASI Mealy machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AsiMode {
    #[default]
    Start,
    CanTerm,
}

/// Output action produced by a single step of [`AsiMachine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AsiAction {
    Continue,
    VirtualSemi,
}

/// Error reported by [`DelimStack`] or [`AsiMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsiError {
    MaxNestingDepthExceeded {
        max_depth: usize,
        delim: DelimKind,
    },
    MismatchedDelimiter {
        expected: DelimKind,
        found: DelimKind,
    },
    UnmatchedCloseDelimiter {
        found: DelimKind,
    },
}

impl AsiError {
    #[must_use]
    /// Returns the canonical diagnostic code for this ASI error.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::MaxNestingDepthExceeded { .. } => E_SYN_MAX_NESTING_DEPTH,
            Self::MismatchedDelimiter { .. } | Self::UnmatchedCloseDelimiter { .. } => {
                E_SYN_UNMATCHED_DELIM
            }
        }
    }
}

impl fmt::Display for AsiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MaxNestingDepthExceeded { max_depth, delim } => write!(
                f,
                "{E_SYN_MAX_NESTING_DEPTH}: delimiter '{}' exceeded maximum nesting depth of {max_depth}",
                delim.open_char(),
            ),
            Self::MismatchedDelimiter { expected, found } => write!(
                f,
                "{E_SYN_UNMATCHED_DELIM}: expected '{}' to close '{}', found '{}'",
                expected.close_char(),
                expected.open_char(),
                found.close_char(),
            ),
            Self::UnmatchedCloseDelimiter { found } => write!(
                f,
                "{E_SYN_UNMATCHED_DELIM}: unexpected closing delimiter '{}' with empty delimiter stack",
                found.close_char(),
            ),
        }
    }
}

impl std::error::Error for AsiError {}

/// Bounded delimiter stack used by [`AsiMachine`] to track nested `()`, `[]`, and `{}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelimStack {
    stack: Vec<DelimKind>,
    max_depth: usize,
}

impl Default for DelimStack {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_NESTING_DEPTH)
    }
}

impl DelimStack {
    #[must_use]
    /// Creates an empty [`DelimStack`] enforcing `max_depth` nesting.
    pub fn new(max_depth: usize) -> Self {
        Self {
            stack: Vec::new(),
            max_depth,
        }
    }
    #[must_use]
    /// Returns the innermost active delimiter on the stack, if non-empty.
    pub fn top(&self) -> Option<DelimKind> {
        self.stack.last().copied()
    }
    #[must_use]
    /// Returns the current delimiter nesting depth.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }
    #[must_use]
    /// Returns the configured maximum nesting depth.
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }
    #[must_use]
    /// Returns `true` if the delimiter stack is empty.
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
    #[must_use]
    /// Returns the active delimiters from outermost to innermost.
    pub fn as_slice(&self) -> &[DelimKind] {
        &self.stack
    }
    /// Clears all tracked delimiters from the stack.
    pub fn clear(&mut self) {
        self.stack.clear();
    }

    #[must_use]
    /// Returns `true` if the innermost delimiter is `(` or `[`, suppressing `VirtualSemi`.
    pub fn suppresses_virtual_semi(&self) -> bool {
        matches!(self.top(), Some(DelimKind::Paren | DelimKind::Bracket))
    }

    /// Pushes an opening delimiter onto the stack.
    ///
    /// # Errors
    /// Returns [`AsiError::MaxNestingDepthExceeded`] if `depth() >= max_depth()`.
    pub fn push(&mut self, delim: DelimKind) -> Result<(), AsiError> {
        if self.stack.len() >= self.max_depth {
            return Err(AsiError::MaxNestingDepthExceeded {
                max_depth: self.max_depth,
                delim,
            });
        }
        self.stack.push(delim);
        Ok(())
    }

    /// Pops a matching closing delimiter from the stack.
    ///
    /// # Errors
    /// Returns [`AsiError::MismatchedDelimiter`] if the top delimiter differs from `found`,
    /// or [`AsiError::UnmatchedCloseDelimiter`] if the stack is empty.
    pub fn pop(&mut self, found: DelimKind) -> Result<(), AsiError> {
        match self.stack.last().copied() {
            Some(expected) if expected == found => {
                self.stack.pop();
                Ok(())
            }
            Some(expected) => Err(AsiError::MismatchedDelimiter { expected, found }),
            None => Err(AsiError::UnmatchedCloseDelimiter { found }),
        }
    }
}

/// Output element produced when running [`AsiMachine::process_stream`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsiStreamItem<T> {
    Token(T),
    VirtualSemi,
}

/// Newline-aware ASI Mealy state machine (`(AsiMode, DelimStack)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsiMachine {
    mode: AsiMode,
    delim_stack: DelimStack,
    errors: Vec<AsiError>,
}

impl Default for AsiMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl AsiMachine {
    #[must_use]
    /// Creates a new [`AsiMachine`] with the default nesting depth limit.
    pub fn new() -> Self {
        Self::with_max_depth(DEFAULT_MAX_NESTING_DEPTH)
    }
    #[must_use]
    /// Creates a new [`AsiMachine`] with a custom maximum delimiter nesting depth.
    pub fn with_max_depth(max_depth: usize) -> Self {
        Self {
            mode: AsiMode::Start,
            delim_stack: DelimStack::new(max_depth),
            errors: Vec::new(),
        }
    }
    #[must_use]
    /// Returns the current statement-termination readiness mode.
    pub const fn mode(&self) -> AsiMode {
        self.mode
    }
    #[must_use]
    /// Returns a reference to the active [`DelimStack`].
    pub const fn delim_stack(&self) -> &DelimStack {
        &self.delim_stack
    }
    #[must_use]
    /// Returns the current delimiter nesting depth.
    pub fn depth(&self) -> usize {
        self.delim_stack.depth()
    }
    #[must_use]
    /// Returns the configured maximum delimiter nesting depth.
    pub const fn max_depth(&self) -> usize {
        self.delim_stack.max_depth()
    }
    #[must_use]
    /// Returns `true` if the active delimiter stack suppresses `VirtualSemi` emission.
    pub fn suppresses_virtual_semi(&self) -> bool {
        self.delim_stack.suppresses_virtual_semi()
    }
    #[must_use]
    /// Returns all delimiter errors recorded during stream processing.
    pub fn errors(&self) -> &[AsiError] {
        &self.errors
    }

    /// Resets the ASI machine to its initial `Start` state with an empty stack.
    pub fn reset(&mut self) {
        self.mode = AsiMode::Start;
        self.delim_stack.clear();
        self.errors.clear();
    }

    #[must_use]
    /// Returns `true` if a newline in the current state emits `VirtualSemi` before `next_non_trivia`.
    pub fn should_insert_virtual_semi(&self, next_non_trivia: AsiClass) -> bool {
        self.mode == AsiMode::CanTerm
            && !self.delim_stack.suppresses_virtual_semi()
            && !next_non_trivia.suppresses_preceding_semi()
    }

    /// Advances the ASI state machine by one token class and optional lookahead.
    ///
    /// # Errors
    /// Returns [`AsiError`] if an opening delimiter exceeds `max_depth()` or a closing
    /// delimiter is unmatched or mismatched.
    pub fn step(
        &mut self,
        current: AsiClass,
        next_non_trivia: AsiClass,
    ) -> Result<AsiAction, AsiError> {
        match current {
            AsiClass::Trivia => Ok(AsiAction::Continue),
            AsiClass::CanEndStmt => {
                self.mode = AsiMode::CanTerm;
                Ok(AsiAction::Continue)
            }
            AsiClass::BinaryContinuation | AsiClass::LinePrefix | AsiClass::Eof => {
                self.mode = AsiMode::Start;
                Ok(AsiAction::Continue)
            }
            AsiClass::OpenDelim(delim) => {
                self.mode = AsiMode::Start;
                self.delim_stack
                    .push(delim)
                    .inspect_err(|err| self.errors.push(err.clone()))?;
                Ok(AsiAction::Continue)
            }
            AsiClass::CloseDelim(delim) => {
                self.mode = AsiMode::CanTerm;
                self.delim_stack
                    .pop(delim)
                    .inspect_err(|err| self.errors.push(err.clone()))?;
                Ok(AsiAction::Continue)
            }
            AsiClass::Newline if self.should_insert_virtual_semi(next_non_trivia) => {
                self.mode = AsiMode::Start;
                Ok(AsiAction::VirtualSemi)
            }
            AsiClass::Newline => Ok(AsiAction::Continue),
        }
    }

    /// Processes a token slice through the ASI Mealy machine, inserting [`AsiStreamItem::VirtualSemi`] tokens.
    ///
    /// # Errors
    /// Returns [`AsiError`] if any delimiter exceeds `max_depth()`, is mismatched, or remains unclosed.
    pub fn process_stream<T: Clone>(
        &mut self,
        tokens: &[(T, AsiClass)],
    ) -> Result<Vec<AsiStreamItem<T>>, AsiError> {
        let mut out = Vec::with_capacity(tokens.len());
        for (idx, (tok, class)) in tokens.iter().enumerate() {
            let next_non_trivia = if *class == AsiClass::Newline {
                tokens[idx + 1..]
                    .iter()
                    .map(|(_, c)| *c)
                    .find(|c| !matches!(c, AsiClass::Trivia | AsiClass::Newline))
                    .unwrap_or(AsiClass::Eof)
            } else {
                AsiClass::Eof
            };
            if self.step(*class, next_non_trivia)? == AsiAction::VirtualSemi {
                out.push(AsiStreamItem::VirtualSemi);
            }
            out.push(AsiStreamItem::Token(tok.clone()));
        }
        Ok(out)
    }

    /// Processes raw token text slices through the ASI Mealy machine, guarding
    /// newline-leading `.UpperIdent` variant shorthand so it starts a new item
    /// rather than continuing the previous expression.
    ///
    /// # Errors
    /// Returns [`AsiError`] if any delimiter exceeds `max_depth()`, is mismatched,
    /// or remains unclosed.
    pub fn process_text_stream<'a>(
        &mut self,
        tokens: &[&'a str],
    ) -> Result<Vec<AsiStreamItem<&'a str>>, AsiError> {
        let mut out = Vec::with_capacity(tokens.len());
        for (idx, &tok) in tokens.iter().enumerate() {
            let class = classify_text(tok);
            let next_non_trivia = if class == AsiClass::Newline {
                let mut iter = tokens[idx + 1..]
                    .iter()
                    .copied()
                    .map(|t| (t, classify_text(t)))
                    .filter(|(_, c)| !matches!(c, AsiClass::Trivia | AsiClass::Newline));
                match iter.next() {
                    Some((".", _))
                        if iter.next().is_some_and(|(t, _)| {
                            t.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
                        }) =>
                    {
                        AsiClass::LinePrefix
                    }
                    Some((_, c)) => c,
                    None => AsiClass::Eof,
                }
            } else {
                AsiClass::Eof
            };
            if self.step(class, next_non_trivia)? == AsiAction::VirtualSemi {
                out.push(AsiStreamItem::VirtualSemi);
            }
            out.push(AsiStreamItem::Token(tok));
        }
        Ok(out)
    }
}

const DELIM_CLASSES: [(&str, AsiClass); 6] = [
    ("(", AsiClass::OpenDelim(DelimKind::Paren)),
    (")", AsiClass::CloseDelim(DelimKind::Paren)),
    ("[", AsiClass::OpenDelim(DelimKind::Bracket)),
    ("]", AsiClass::CloseDelim(DelimKind::Bracket)),
    ("{", AsiClass::OpenDelim(DelimKind::Brace)),
    ("}", AsiClass::CloseDelim(DelimKind::Brace)),
];

const EXTRA_BINARY_CONT: &[&str] = &[
    "+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">=", "..", "..=", "|", "^", "&", "<<",
    ">>", "<-",
];

const LINE_PREFIX_TOKENS: &[&str] = &[
    "use", "type", "fn", "port", "unit", "bind", "always", "keep", "never", "when", "check",
    "match", "for", "within", "in", ",", ":", "#", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=",
    "^=", "<<=", ">>=", "!", "~",
];

/// Classifies raw token text into an [`AsiClass`] according to Gift Core v1.0 Section 5.
#[must_use]
pub fn classify_text(text: &str) -> AsiClass {
    if text.is_empty() {
        return AsiClass::Eof;
    }
    if matches!(text, "\n" | "\r\n") {
        return AsiClass::Newline;
    }
    if text.starts_with("//") || text.bytes().all(|b| matches!(b, b' ' | b'\t')) {
        return AsiClass::Trivia;
    }
    if let Some(&(_, class)) = DELIM_CLASSES.iter().find(|&&(tok, _)| tok == text) {
        return class;
    }
    if CONTINUATION_TOKENS.contains(&text) || EXTRA_BINARY_CONT.contains(&text) {
        return AsiClass::BinaryContinuation;
    }
    if LINE_PREFIX_TOKENS.contains(&text) {
        return AsiClass::LinePrefix;
    }
    AsiClass::CanEndStmt
}

#[cfg(test)]
#[path = "asi_tests.rs"]
mod tests;
