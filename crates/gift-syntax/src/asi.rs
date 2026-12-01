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
    pub const fn open_char(self) -> char {
        DELIM_CHARS[self as usize].0
    }
    #[must_use]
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
    pub const fn is_trivia(self) -> bool {
        matches!(self, Self::Trivia)
    }
    #[must_use]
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
    pub fn new(max_depth: usize) -> Self {
        Self {
            stack: Vec::new(),
            max_depth,
        }
    }
    #[must_use]
    pub fn top(&self) -> Option<DelimKind> {
        self.stack.last().copied()
    }
    #[must_use]
    pub fn depth(&self) -> usize {
        self.stack.len()
    }
    #[must_use]
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
    #[must_use]
    pub fn as_slice(&self) -> &[DelimKind] {
        &self.stack
    }
    pub fn clear(&mut self) {
        self.stack.clear();
    }

    #[must_use]
    pub fn suppresses_virtual_semi(&self) -> bool {
        matches!(self.top(), Some(DelimKind::Paren | DelimKind::Bracket))
    }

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
    pub fn new() -> Self {
        Self::with_max_depth(DEFAULT_MAX_NESTING_DEPTH)
    }
    #[must_use]
    pub fn with_max_depth(max_depth: usize) -> Self {
        Self {
            mode: AsiMode::Start,
            delim_stack: DelimStack::new(max_depth),
            errors: Vec::new(),
        }
    }
    #[must_use]
    pub const fn mode(&self) -> AsiMode {
        self.mode
    }
    #[must_use]
    pub const fn delim_stack(&self) -> &DelimStack {
        &self.delim_stack
    }
    #[must_use]
    pub fn depth(&self) -> usize {
        self.delim_stack.depth()
    }
    #[must_use]
    pub const fn max_depth(&self) -> usize {
        self.delim_stack.max_depth()
    }
    #[must_use]
    pub fn suppresses_virtual_semi(&self) -> bool {
        self.delim_stack.suppresses_virtual_semi()
    }
    #[must_use]
    pub fn errors(&self) -> &[AsiError] {
        &self.errors
    }

    pub fn reset(&mut self) {
        self.mode = AsiMode::Start;
        self.delim_stack.clear();
        self.errors.clear();
    }

    #[must_use]
    pub fn should_insert_virtual_semi(&self, next_non_trivia: AsiClass) -> bool {
        self.mode == AsiMode::CanTerm
            && !self.delim_stack.suppresses_virtual_semi()
            && !next_non_trivia.suppresses_preceding_semi()
    }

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
    ">>",
];

const LINE_PREFIX_TOKENS: &[&str] = &[
    "type", "fn", "port", "unit", "bind", "always", "keep", "never", "when", "check", "match",
    "for", "within", "in", ",", ":", "#", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "<<=", ">>=", "!", "~",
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
mod tests {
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
}
