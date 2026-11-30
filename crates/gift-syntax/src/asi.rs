//! Newline-aware Automatic Semicolon Insertion (ASI) Mealy state machine for Gift Core v1.0.
//!
//! Implements Section 5 of `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`:
//! - Tracks open delimiters (`Paren`, `Bracket`, `Brace`) on a bounded `DelimStack`
//!   with a configurable maximum nesting depth guard for DoS protection.
//! - Suppresses `VirtualSemi` insertion whenever the top of the delimiter stack is
//!   `Paren` or `Bracket`, and re-enables insertion when a `Brace` is nested inside
//!   (for example `map(|x| { a\nb })`) or at top-level.
//! - Inserts zero-width `VirtualSemi` at newlines following statement-ending tokens
//!   (`AsiClass::CanEndStmt` or closing delimiters) unless the next non-trivia token
//!   is a line-leading continuation (`AsiClass::BinaryContinuation`).
//!
//! This module is intentionally decoupled from `token::TokenKind` via `AsiClass` so
//! `parser.rs` can map token kinds cleanly without circular coupling.

use std::fmt;

/// Default maximum delimiter nesting depth enforced by [`DelimStack`] and [`AsiMachine`].
pub const DEFAULT_MAX_NESTING_DEPTH: usize = 256;

/// Canonical diagnostic code emitted when delimiter nesting exceeds the configured limit.
pub const E_SYN_MAX_NESTING_DEPTH: &str = "E-SYN-MAX-NESTING-DEPTH";

/// Canonical diagnostic code emitted when a closing delimiter does not match the stack top.
pub const E_SYN_UNMATCHED_DELIM: &str = "E-SYN-UNMATCHED-DELIM";

/// Line-leading continuation tokens (`T_cont`) from Gift Core v1.0 Section 5.
pub const CONTINUATION_TOKENS: [&str; 10] = [
    ".", "|>", "??", "else", "by", "->", "||", "&&", "==>", "<==>",
];

/// Delimiter kind tracked by [`DelimStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DelimKind {
    /// `(...)` — suppresses `VirtualSemi` when on top of stack.
    Paren,
    /// `[...]` — suppresses `VirtualSemi` when on top of stack.
    Bracket,
    /// `{...}` — allows `VirtualSemi` even when nested inside `Paren` or `Bracket`.
    Brace,
}

impl DelimKind {
    /// Returns the opening ASCII character for this delimiter.
    #[must_use]
    pub const fn open_char(self) -> char {
        match self {
            Self::Paren => '(',
            Self::Bracket => '[',
            Self::Brace => '{',
        }
    }

    /// Returns the closing ASCII character for this delimiter.
    #[must_use]
    pub const fn close_char(self) -> char {
        match self {
            Self::Paren => ')',
            Self::Bracket => ']',
            Self::Brace => '}',
        }
    }
}

impl fmt::Display for DelimKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.open_char(), self.close_char())
    }
}

/// Token classification consumed by [`AsiMachine`].
///
/// `parser.rs` maps its concrete lexer token kinds into this compact enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AsiClass {
    /// Statement-ending token (`T_end`): identifiers, `_`, literals, `true`, `false`,
    /// `break`, `continue`, `decide`, `?`, or parser-confirmed generic closing `>`.
    CanEndStmt,
    /// Continuation token (`T_cont`) or line-leading binary/chaining operator that
    /// suppresses `VirtualSemi` when appearing at the start of the following line
    /// (`.`, `|>`, `??`, `else`, `by`, `->`, `||`, `&&`, `==>`, `<==>`, and binary ops).
    BinaryContinuation,
    /// Non-terminating line-prefix token (e.g. `fn`, `type`, `bind`, `when`, `match`,
    /// `for`, `within`, `,`, `:`, `=`, unary prefixes). Does not terminate a statement
    /// and does not suppress a preceding `VirtualSemi`.
    LinePrefix,
    /// Opening delimiter (`(`, `[`, `{`). Does not suppress a preceding `VirtualSemi`,
    /// preventing cross-line implicit call or indexing traps.
    OpenDelim(DelimKind),
    /// Closing delimiter (`)`, `]`, `}`). Pops the delimiter stack and enters `CanTerm`.
    CloseDelim(DelimKind),
    /// Line break (`\n` or `\r\n`).
    Newline,
    /// Non-newline trivia (spaces, tabs, `//`, `///`, `//!`).
    Trivia,
    /// End of input stream.
    Eof,
}

impl AsiClass {
    /// Returns `true` if this class is ignorable trivia (`Trivia`).
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(self, Self::Trivia)
    }

    /// Returns `true` if this class suppresses `VirtualSemi` when starting the next line.
    #[must_use]
    pub const fn suppresses_preceding_semi(self) -> bool {
        matches!(self, Self::BinaryContinuation)
    }
}

/// Statement-termination readiness state of the ASI Mealy machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AsiMode {
    /// Start of a statement or after a non-terminating token; `Newline` will not emit `VS`.
    #[default]
    Start,
    /// Previous significant token was in `T_end`; `Newline` may emit `VirtualSemi`.
    CanTerm,
}

/// Output action produced by a single step of [`AsiMachine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AsiAction {
    /// No synthetic token inserted.
    Continue,
    /// Insert a zero-width synthetic `VirtualSemi` token before the next token.
    VirtualSemi,
}

/// Error reported by [`DelimStack`] or [`AsiMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsiError {
    /// Nesting depth exceeded `max_depth` (DoS protection).
    MaxNestingDepthExceeded {
        /// Configured nesting depth ceiling.
        max_depth: usize,
        /// The opening delimiter that tripped the guard.
        delim: DelimKind,
    },
    /// A closing delimiter did not match the currently open delimiter on top of the stack.
    MismatchedDelimiter {
        /// Delimiter expected based on the top of the stack.
        expected: DelimKind,
        /// Closing delimiter actually encountered.
        found: DelimKind,
    },
    /// A closing delimiter was encountered while the delimiter stack was empty.
    UnmatchedCloseDelimiter {
        /// Closing delimiter encountered with no matching open delimiter.
        found: DelimKind,
    },
}

impl AsiError {
    /// Returns the canonical Gift diagnostic code for this error.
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
                "{}: delimiter '{}' exceeded maximum nesting depth of {}",
                E_SYN_MAX_NESTING_DEPTH,
                delim.open_char(),
                max_depth
            ),
            Self::MismatchedDelimiter { expected, found } => write!(
                f,
                "{}: expected '{}' to close '{}', found '{}'",
                E_SYN_UNMATCHED_DELIM,
                expected.close_char(),
                expected.open_char(),
                found.close_char()
            ),
            Self::UnmatchedCloseDelimiter { found } => write!(
                f,
                "{}: unexpected closing delimiter '{}' with empty delimiter stack",
                E_SYN_UNMATCHED_DELIM,
                found.close_char()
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
    /// Creates an empty delimiter stack with an explicit maximum nesting depth.
    #[must_use]
    pub fn new(max_depth: usize) -> Self {
        Self {
            stack: Vec::new(),
            max_depth,
        }
    }

    /// Pushes an opening delimiter onto the stack, enforcing `max_depth`.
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

    /// Pops a closing delimiter if it matches the top of the stack.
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

    /// Returns the delimiter currently on top of the stack, if any.
    #[must_use]
    pub fn top(&self) -> Option<DelimKind> {
        self.stack.last().copied()
    }

    /// Returns the current nesting depth.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// Returns the configured maximum nesting depth.
    #[must_use]
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }

    /// Returns `true` if no delimiters are currently open.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    /// Returns `true` when the top delimiter is `Paren` or `Bracket`, which suppresses
    /// `VirtualSemi` emission on newlines.
    #[must_use]
    pub fn suppresses_virtual_semi(&self) -> bool {
        matches!(self.top(), Some(DelimKind::Paren | DelimKind::Bracket))
    }

    /// Returns the open delimiter stack slice from outermost to innermost.
    #[must_use]
    pub fn as_slice(&self) -> &[DelimKind] {
        &self.stack
    }

    /// Clears all open delimiters.
    pub fn clear(&mut self) {
        self.stack.clear();
    }
}

/// Output element produced when running [`AsiMachine::process_stream`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsiStreamItem<T> {
    /// Original token forwarded unchanged.
    Token(T),
    /// Zero-width synthetic statement terminator inserted at a newline.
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
    /// Creates an `AsiMachine` with [`DEFAULT_MAX_NESTING_DEPTH`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_depth(DEFAULT_MAX_NESTING_DEPTH)
    }

    /// Creates an `AsiMachine` with a custom maximum delimiter nesting depth.
    #[must_use]
    pub fn with_max_depth(max_depth: usize) -> Self {
        Self {
            mode: AsiMode::Start,
            delim_stack: DelimStack::new(max_depth),
            errors: Vec::new(),
        }
    }

    /// Returns the current readiness mode (`Start` or `CanTerm`).
    #[must_use]
    pub const fn mode(&self) -> AsiMode {
        self.mode
    }

    /// Returns a shared reference to the underlying [`DelimStack`].
    #[must_use]
    pub const fn delim_stack(&self) -> &DelimStack {
        &self.delim_stack
    }

    /// Returns the current delimiter nesting depth.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.delim_stack.depth()
    }

    /// Returns the configured maximum delimiter nesting depth.
    #[must_use]
    pub const fn max_depth(&self) -> usize {
        self.delim_stack.max_depth()
    }

    /// Returns `true` if `VirtualSemi` is currently suppressed by `()` or `[]`.
    #[must_use]
    pub fn suppresses_virtual_semi(&self) -> bool {
        self.delim_stack.suppresses_virtual_semi()
    }

    /// Returns all accumulated delimiter/depth errors observed by this machine.
    #[must_use]
    pub fn errors(&self) -> &[AsiError] {
        &self.errors
    }

    /// Resets the machine state, delimiter stack, and recorded errors.
    pub fn reset(&mut self) {
        self.mode = AsiMode::Start;
        self.delim_stack.clear();
        self.errors.clear();
    }

    /// Evaluates whether a newline followed by `next_non_trivia` would emit `VirtualSemi`
    /// without mutating machine state.
    #[must_use]
    pub fn should_insert_virtual_semi(&self, next_non_trivia: AsiClass) -> bool {
        self.mode == AsiMode::CanTerm
            && !self.delim_stack.suppresses_virtual_semi()
            && !next_non_trivia.suppresses_preceding_semi()
    }

    /// Advances the Mealy machine by one token class, using `next_non_trivia` lookahead
    /// when `current == AsiClass::Newline`.
    ///
    /// On delimiter mismatch or nesting overflow, the error is recorded in `self.errors`
    /// and returned as `Err(err)` while keeping the machine in a consistent recovery state.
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
            AsiClass::BinaryContinuation | AsiClass::LinePrefix => {
                self.mode = AsiMode::Start;
                Ok(AsiAction::Continue)
            }
            AsiClass::OpenDelim(delim) => {
                self.mode = AsiMode::Start;
                if let Err(err) = self.delim_stack.push(delim) {
                    self.errors.push(err.clone());
                    return Err(err);
                }
                Ok(AsiAction::Continue)
            }
            AsiClass::CloseDelim(delim) => {
                // Closing delimiters are in T_end even during error recovery.
                self.mode = AsiMode::CanTerm;
                if let Err(err) = self.delim_stack.pop(delim) {
                    self.errors.push(err.clone());
                    return Err(err);
                }
                Ok(AsiAction::Continue)
            }
            AsiClass::Newline => {
                if self.should_insert_virtual_semi(next_non_trivia) {
                    self.mode = AsiMode::Start;
                    Ok(AsiAction::VirtualSemi)
                } else {
                    Ok(AsiAction::Continue)
                }
            }
            AsiClass::Eof => {
                self.mode = AsiMode::Start;
                Ok(AsiAction::Continue)
            }
        }
    }

    /// Processes a classified token stream, inserting [`AsiStreamItem::VirtualSemi`]
    /// wherever a newline terminates a statement.
    ///
    /// Lookahead across a `Newline` skips all subsequent `Trivia` and `Newline` tokens
    /// so blank lines or comments preceding a continuation token (e.g. `.method()`) do
    /// not falsely terminate the statement, and multiple blank lines never emit duplicate
    /// `VirtualSemi` items.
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

            let action = self.step(*class, next_non_trivia)?;
            if action == AsiAction::VirtualSemi {
                out.push(AsiStreamItem::VirtualSemi);
            }
            out.push(AsiStreamItem::Token(tok.clone()));
        }

        Ok(out)
    }
}

/// Classifies raw token text into an [`AsiClass`] according to Gift Core v1.0 Section 5.
///
/// This helper is intended for tests and simple tokenizers; `parser.rs` can map its
/// `TokenKind` directly to `AsiClass` without string matching.
#[must_use]
pub fn classify_text(text: &str) -> AsiClass {
    if text.is_empty() {
        return AsiClass::Eof;
    }
    if text == "\n" || text == "\r\n" {
        return AsiClass::Newline;
    }
    if text.starts_with("//") || text.bytes().all(|b| matches!(b, b' ' | b'\t')) {
        return AsiClass::Trivia;
    }

    match text {
        "(" => AsiClass::OpenDelim(DelimKind::Paren),
        ")" => AsiClass::CloseDelim(DelimKind::Paren),
        "[" => AsiClass::OpenDelim(DelimKind::Bracket),
        "]" => AsiClass::CloseDelim(DelimKind::Bracket),
        "{" => AsiClass::OpenDelim(DelimKind::Brace),
        "}" => AsiClass::CloseDelim(DelimKind::Brace),

        // Spec T_cont + binary continuation operators.
        "." | "|>" | "??" | "else" | "by" | "->" | "||" | "&&" | "==>" | "<==>" | "+" | "-"
        | "*" | "/" | "%" | "==" | "!=" | "<" | "<=" | ">" | ">=" | ".." | "..=" | "|" | "^"
        | "&" | "<<" | ">>" => AsiClass::BinaryContinuation,

        // Non-terminating statement/expression prefixes and separators.
        "type" | "fn" | "port" | "unit" | "bind" | "always" | "keep" | "never" | "when"
        | "check" | "match" | "for" | "within" | "in" | "," | ":" | "#" | "=" | "+=" | "-="
        | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" | "!" | "~" => {
            AsiClass::LinePrefix
        }

        // Spec T_end tokens (including `break`, `continue`, `decide`, `true`, `false`, `_`, `?`,
        // identifiers, and literals).
        _ => AsiClass::CanEndStmt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_tokens(raw: &[&str]) -> Vec<AsiStreamItem<String>> {
        let classified: Vec<(String, AsiClass)> = raw
            .iter()
            .map(|&t| (t.to_string(), classify_text(t)))
            .collect();
        let mut machine = AsiMachine::new();
        machine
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
        // Trailing binary op on line 1 (LinePrefix/BinaryContinuation -> Start)
        let trailing_op = run_tokens(&["a", "+", "\n", "b"]);
        assert_eq!(count_virtual_semis(&trailing_op), 0);

        // Leading binary op on line 2 (`+`, `|>`, `&&`, `||`, `??`, `==>`)
        let leading_plus = run_tokens(&["a", "\n", "+", "b"]);
        assert_eq!(count_virtual_semis(&leading_plus), 0);

        let leading_pipe = run_tokens(&["x", "\n", "|>", "f", "\n", "??", "fallback"]);
        assert_eq!(count_virtual_semis(&leading_pipe), 0);

        let leading_logic = run_tokens(&["p", "\n", "&&", "q", "\n", "==>", "r"]);
        assert_eq!(count_virtual_semis(&leading_logic), 0);
    }

    #[test]
    fn return_or_break_followed_by_newline_and_expr_inserts_virtual_semi() {
        // `break\nexpr` (and analogously `return\nexpr` where the keyword is `CanEndStmt`)
        // MUST terminate the first statement at the newline rather than swallowing `expr`.
        let break_newline_expr = run_tokens(&["break", "\n", "expr"]);
        assert_eq!(count_virtual_semis(&break_newline_expr), 1);
        assert_eq!(
            break_newline_expr,
            vec![
                AsiStreamItem::Token("break".into()),
                AsiStreamItem::VirtualSemi,
                AsiStreamItem::Token("\n".into()),
                AsiStreamItem::Token("expr".into()),
            ]
        );

        let return_newline_expr = run_tokens(&["return", "\n", "expr"]);
        assert_eq!(count_virtual_semis(&return_newline_expr), 1);
        assert_eq!(return_newline_expr[1], AsiStreamItem::VirtualSemi);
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
        // No VirtualSemi before `.filter` or `.map`, but one before `next_stmt`.
        assert_eq!(count_virtual_semis(&chained), 1);
        let vs_pos = chained
            .iter()
            .position(|x| matches!(x, AsiStreamItem::VirtualSemi))
            .expect("expected one VirtualSemi");
        assert_eq!(chained[vs_pos + 2], AsiStreamItem::Token("next_stmt".into()));
    }

    #[test]
    fn parens_and_brackets_suppress_while_braces_enable_virtual_semi() {
        // Inside `(...)`: newline between items does NOT insert VirtualSemi.
        let in_parens = run_tokens(&["f", "(", "a", "\n", "b", ")"]);
        assert_eq!(count_virtual_semis(&in_parens), 0);

        // Inside `[...]`: newline does NOT insert VirtualSemi.
        let in_brackets = run_tokens(&["[", "1", "\n", "2", "]"]);
        assert_eq!(count_virtual_semis(&in_brackets), 0);

        // Brace nested inside Paren (`map(|x| { a\nb })`):
        // Inside `{ ... }`, VirtualSemi IS emitted; outside `}` back inside `(...)`, suppressed.
        let brace_in_paren = run_tokens(&[
            "map", "(", "{", "a", "\n", "b", "}", "\n", "c", ")", "\n", "d",
        ]);
        // Expected VirtualSemis:
        // 1. after `a` inside `{ ... }`
        // 2. NOT after `}` because top of stack is `Paren`
        // 3. after `)` because stack is empty again
        assert_eq!(count_virtual_semis(&brace_in_paren), 2);
    }

    #[test]
    fn open_paren_or_bracket_on_next_line_does_not_suppress_virtual_semi() {
        // Spec Section 5: `(` and `[` are NOT in T_cont (prevents cross-line implicit call trap).
        let call_trap = run_tokens(&["foo", "\n", "(", "x", ")"]);
        assert_eq!(count_virtual_semis(&call_trap), 1);

        let index_trap = run_tokens(&["arr", "\n", "[", "0", "]"]);
        assert_eq!(count_virtual_semis(&index_trap), 1);
    }

    #[test]
    fn else_and_by_suppress_virtual_semi() {
        let when_else = run_tokens(&["when", "cond", "{", "a", "}", "\n", "else", "{", "b", "}"]);
        assert_eq!(count_virtual_semis(&when_else), 0);

        let derive_by = run_tokens(&["type", "Foo", "{", "x", ":", "Int", "}", "\n", "by", "Eq"]);
        assert_eq!(count_virtual_semis(&derive_by), 0);
    }

    #[test]
    fn multiple_blank_lines_emit_at_most_one_virtual_semi() {
        let blank_lines = run_tokens(&["a", "\n", "\n", "\n", "b"]);
        assert_eq!(count_virtual_semis(&blank_lines), 1);
    }

    #[test]
    fn deep_nesting_guard_enforces_max_depth() {
        let mut machine = AsiMachine::with_max_depth(4);
        for _ in 0..4 {
            assert_eq!(
                machine.step(AsiClass::OpenDelim(DelimKind::Paren), AsiClass::Eof),
                Ok(AsiAction::Continue)
            );
        }
        assert_eq!(machine.depth(), 4);

        let err = machine
            .step(AsiClass::OpenDelim(DelimKind::Brace), AsiClass::Eof)
            .expect_err("5th open delimiter must trip max_depth=4 guard");
        assert_eq!(
            err,
            AsiError::MaxNestingDepthExceeded {
                max_depth: 4,
                delim: DelimKind::Brace,
            }
        );
        assert_eq!(err.code(), E_SYN_MAX_NESTING_DEPTH);
        assert_eq!(machine.errors().len(), 1);
        assert_eq!(machine.depth(), 4);
    }

    #[test]
    fn mismatched_and_unmatched_delimiters_report_errors_without_panicking() {
        let mut machine = AsiMachine::new();
        let unmatched = machine
            .step(AsiClass::CloseDelim(DelimKind::RParen_test_helper()), AsiClass::Eof)
            .expect_err("closing on empty stack must error");
        assert_eq!(
            unmatched,
            AsiError::UnmatchedCloseDelimiter {
                found: DelimKind::Paren,
            }
        );
        assert_eq!(machine.mode(), AsiMode::CanTerm);

        machine.reset();
        machine
            .step(AsiClass::OpenDelim(DelimKind::Paren), AsiClass::Eof)
            .unwrap();
        let mismatched = machine
            .step(AsiClass::CloseDelim(DelimKind::Brace), AsiClass::Eof)
            .expect_err("mismatched closing delimiter must error");
        assert_eq!(
            mismatched,
            AsiError::MismatchedDelimiter {
                expected: DelimKind::Paren,
                found: DelimKind::Brace,
            }
        );
        assert_eq!(mismatched.code(), E_SYN_UNMATCHED_DELIM);
        assert_eq!(machine.errors().len(), 1);
    }

    impl DelimKind {
        #[allow(non_snake_case)]
        const fn RParen_test_helper() -> Self {
            Self::Paren
        }
    }
}
