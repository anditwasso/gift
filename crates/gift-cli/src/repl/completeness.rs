//! @spec(SPEC-M7)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! String- and comment-aware multi-line input completeness scanner for `giftc repl`.
//!
//! Tracks `{}`, `()`, and `[]` nesting depth outside `//` line comments and
//! double-quoted string literals so multi-line Gift declarations (`fn`, `type`,
//! `port`, `match`, `when`) accumulate cleanly before evaluation.

/// Result of checking whether a buffered REPL input is syntactically ready to submit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputCompleteness {
    /// All delimiters and string literals are closed (or an unbalanced closer was seen,
    /// so the parser should immediately report a syntax diagnostic).
    Complete,
    /// At least one delimiter or string literal remains open; read another line.
    Incomplete,
}

/// Scans `input` outside `//` line comments and `"..."` string literals to decide
/// whether the REPL should prompt for a continuation line or evaluate immediately.
#[must_use]
pub fn check_input_completeness(input: &str) -> InputCompleteness {
    let mut brace_depth: i32 = 0;
    let mut paren_depth: i32 = 0;
    let mut bracket_depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut in_line_comment = false;

    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
            }
            continue;
        }

        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        if ch == '/' && chars.peek() == Some(&'/') {
            let _ = chars.next();
            in_line_comment = true;
            continue;
        }

        match ch {
            '"' => in_string = true,
            '{' => brace_depth = brace_depth.saturating_add(1),
            '}' => {
                brace_depth = brace_depth.saturating_sub(1);
                if brace_depth < 0 {
                    return InputCompleteness::Complete;
                }
            }
            '(' => paren_depth = paren_depth.saturating_add(1),
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                if paren_depth < 0 {
                    return InputCompleteness::Complete;
                }
            }
            '[' => bracket_depth = bracket_depth.saturating_add(1),
            ']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                if bracket_depth < 0 {
                    return InputCompleteness::Complete;
                }
            }
            _ => {}
        }
    }

    if in_string || brace_depth > 0 || paren_depth > 0 || bracket_depth > 0 {
        InputCompleteness::Incomplete
    } else {
        InputCompleteness::Complete
    }
}
