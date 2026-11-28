// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-MASTERPIECE-CLIPPY-GATE)

//! Wave Omega-Rust Track 6: Clippy Pedantic & `rustc -D warnings` Emitted Rust-0
//! Quality Gate and Mechanical Auto-Fixer.
//!
//! Provides deterministic, comment- and string-aware static auditing across 18
//! mechanically verifiable Rust 2024 rules (`E-RUST0-PEDANTIC-001` through
//! `E-RUST0-PEDANTIC-018`), alongside an idempotent mechanical auto-fixer for
//! formatting, whitespace, doc-comment spacing, redundant trailing returns, and
//! redundant `.collect::<Vec<_>>().into_iter()` round-trips.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Basis points scale representing a 100.00% clean audit score.
pub const MAX_QUALITY_SCORE_BPS: u32 = 10_000;

// Centralized pedantic gate diagnostic codes.
const ERR_RUST0_PEDANTIC_001: &str = "E-RUST0-PEDANTIC-001";
const ERR_RUST0_PEDANTIC_002: &str = "E-RUST0-PEDANTIC-002";
const ERR_RUST0_PEDANTIC_003: &str = "E-RUST0-PEDANTIC-003";
const ERR_RUST0_PEDANTIC_004: &str = "E-RUST0-PEDANTIC-004";
const ERR_RUST0_PEDANTIC_005: &str = "E-RUST0-PEDANTIC-005";
const ERR_RUST0_PEDANTIC_006: &str = "E-RUST0-PEDANTIC-006";
const ERR_RUST0_PEDANTIC_007: &str = "E-RUST0-PEDANTIC-007";
const ERR_RUST0_PEDANTIC_008: &str = "E-RUST0-PEDANTIC-008";
const ERR_RUST0_PEDANTIC_009: &str = "E-RUST0-PEDANTIC-009";
const ERR_RUST0_PEDANTIC_010: &str = "E-RUST0-PEDANTIC-010";
const ERR_RUST0_PEDANTIC_011: &str = "E-RUST0-PEDANTIC-011";
const ERR_RUST0_PEDANTIC_012: &str = "E-RUST0-PEDANTIC-012";
const ERR_RUST0_PEDANTIC_013: &str = "E-RUST0-PEDANTIC-013";
const ERR_RUST0_PEDANTIC_014: &str = "E-RUST0-PEDANTIC-014";
const ERR_RUST0_PEDANTIC_015: &str = "E-RUST0-PEDANTIC-015";
const ERR_RUST0_PEDANTIC_016: &str = "E-RUST0-PEDANTIC-016";
const ERR_RUST0_PEDANTIC_017: &str = "E-RUST0-PEDANTIC-017";
const ERR_RUST0_PEDANTIC_018: &str = "E-RUST0-PEDANTIC-018";

/// Canonical set of 18 mechanically verifiable Rust 2024 Clippy Pedantic and
/// `rustc -D warnings` quality rules for emitted Rust-0 modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ClippyLintRule {
    /// Emitted crate root must include `#![forbid(unsafe_code)]`.
    ForbidUnsafeHeader,
    /// Zero `unsafe` blocks, functions, traits, or impls.
    ZeroUnsafeBlock,
    /// Zero `#[allow(...)]` or `#![allow(...)]` warning suppressions.
    ZeroAllowAttr,
    /// Zero placeholder or abort macros (todo, unimplemented, panic, or unreachable).
    ZeroTodoOrPanic,
    /// Zero fallible unwrap or expect panic-inducing method calls.
    ZeroUnwrapOrExpect,
    /// Zero `transmute` or `transmute_copy` reinterpretation calls.
    ZeroTransmute,
    /// Zero non-deterministic hashers (`RandomState`, `DefaultHasher`, or unseeded `HashMap`/`HashSet`).
    ZeroNonDetHash,
    /// Zero linear `.iter()`/`.into_iter()`/`.iter_mut()` + `.find(` scans.
    ZeroLinearIterFind,
    /// All `()`, `[]`, `{}` delimiters, strings, and block comments must be balanced.
    BalancedDelimiters,
    /// Zero trailing spaces or tabs before newline or EOF.
    ZeroTrailingWhitespace,
    /// Zero runs of three or more consecutive blank lines.
    NoTripleBlankLines,
    /// Inherent `pub fn new() -> Self` must have a matching `Default` impl or derive.
    NewWithoutDefault,
    /// Zero redundant trailing `return expr;` at the end of a function body.
    RedundantReturn,
    /// Zero blank lines between an outer doc comment (`///`) and its documented item.
    EmptyLineAfterDocComment,
    /// Pure `pub fn` returning a non-unit value must carry `#[must_use]`.
    MissingMustUseOnPureFn,
    /// Zero floating-point types (`f32`, `f64`) or float literals in strict Zone A code.
    ZeroFloatInZoneA,
    /// Zero blind cache-line alignment (`#[repr(align(64))]` / `#[repr(align(128))]`) on emitted Rust-0 types.
    NoBlindCacheLineAlign,
    /// Zero blanket `#[inline]` or `#[inline(always)]` attributes on emitted Rust-0 functions/methods.
    NoBlanketInline,
}

impl ClippyLintRule {
    /// All 18 rules in canonical evaluation order.
    pub const ALL: [Self; 18] = [
        Self::ForbidUnsafeHeader,
        Self::ZeroUnsafeBlock,
        Self::ZeroAllowAttr,
        Self::ZeroTodoOrPanic,
        Self::ZeroUnwrapOrExpect,
        Self::ZeroTransmute,
        Self::ZeroNonDetHash,
        Self::ZeroLinearIterFind,
        Self::BalancedDelimiters,
        Self::ZeroTrailingWhitespace,
        Self::NoTripleBlankLines,
        Self::NewWithoutDefault,
        Self::RedundantReturn,
        Self::EmptyLineAfterDocComment,
        Self::MissingMustUseOnPureFn,
        Self::ZeroFloatInZoneA,
        Self::NoBlindCacheLineAlign,
        Self::NoBlanketInline,
    ];

    /// Stable machine-readable diagnostic error code for this rule.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ForbidUnsafeHeader => ERR_RUST0_PEDANTIC_001,
            Self::ZeroUnsafeBlock => ERR_RUST0_PEDANTIC_002,
            Self::ZeroAllowAttr => ERR_RUST0_PEDANTIC_003,
            Self::ZeroTodoOrPanic => ERR_RUST0_PEDANTIC_004,
            Self::ZeroUnwrapOrExpect => ERR_RUST0_PEDANTIC_005,
            Self::ZeroTransmute => ERR_RUST0_PEDANTIC_006,
            Self::ZeroNonDetHash => ERR_RUST0_PEDANTIC_007,
            Self::ZeroLinearIterFind => ERR_RUST0_PEDANTIC_008,
            Self::BalancedDelimiters => ERR_RUST0_PEDANTIC_009,
            Self::ZeroTrailingWhitespace => ERR_RUST0_PEDANTIC_010,
            Self::NoTripleBlankLines => ERR_RUST0_PEDANTIC_011,
            Self::NewWithoutDefault => ERR_RUST0_PEDANTIC_012,
            Self::RedundantReturn => ERR_RUST0_PEDANTIC_013,
            Self::EmptyLineAfterDocComment => ERR_RUST0_PEDANTIC_014,
            Self::MissingMustUseOnPureFn => ERR_RUST0_PEDANTIC_015,
            Self::ZeroFloatInZoneA => ERR_RUST0_PEDANTIC_016,
            Self::NoBlindCacheLineAlign => ERR_RUST0_PEDANTIC_017,
            Self::NoBlanketInline => ERR_RUST0_PEDANTIC_018,
        }
    }

    /// Corresponding rustc / Clippy pedantic lint identifier.
    #[must_use]
    pub const fn lint_name(self) -> &'static str {
        match self {
            Self::ForbidUnsafeHeader => "rust0::forbid_unsafe_header",
            Self::ZeroUnsafeBlock => "rustc::unsafe_code",
            Self::ZeroAllowAttr => "rust0::zero_allow_attr",
            Self::ZeroTodoOrPanic => "clippy::todo_or_panic",
            Self::ZeroUnwrapOrExpect => "clippy::unwrap_used",
            Self::ZeroTransmute => "rust0::zero_transmute",
            Self::ZeroNonDetHash => "rust0::deterministic_collections",
            Self::ZeroLinearIterFind => "rust0::zero_linear_iter_find",
            Self::BalancedDelimiters => "rustc::balanced_delimiters",
            Self::ZeroTrailingWhitespace => "rustfmt::trailing_whitespace",
            Self::NoTripleBlankLines => "rustfmt::no_triple_blank_lines",
            Self::NewWithoutDefault => "clippy::new_without_default",
            Self::RedundantReturn => "clippy::needless_return",
            Self::EmptyLineAfterDocComment => "clippy::empty_line_after_doc_comments",
            Self::MissingMustUseOnPureFn => "clippy::must_use_candidate",
            Self::ZeroFloatInZoneA => "rust0::zero_float_in_zone_a",
            Self::NoBlindCacheLineAlign => "rust0::no_blind_cacheline_align",
            Self::NoBlanketInline => "rust0::no_blanket_inline",
        }
    }

    /// Human-readable one-line description of the rule.
    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            Self::ForbidUnsafeHeader => "Crate must declare `#![forbid(unsafe_code)]`",
            Self::ZeroUnsafeBlock => "Emitted Rust-0 must contain zero `unsafe` tokens",
            Self::ZeroAllowAttr => "Emitted Rust-0 must not suppress warnings via `#[allow(...)]`",
            Self::ZeroTodoOrPanic => {
                concat!(
                    "Emitted Rust-0 must not invoke `todo",
                    "!`, `unimplemented",
                    "!`, `panic",
                    "!`, or `unreachable",
                    "!`"
                )
            }
            Self::ZeroUnwrapOrExpect => {
                concat!(
                    "Emitted Rust-0 must not call `.",
                    "unwrap",
                    "()` or `.",
                    "expect",
                    "(...)`"
                )
            }
            Self::ZeroTransmute => "Emitted Rust-0 must not invoke `transmute` or `transmute_copy`",
            Self::ZeroNonDetHash => {
                "Emitted Rust-0 must use deterministic `BTreeMap`/`BTreeSet` or fixed-seed `DetHashMap`/`DetHashSet` instead of randomized hashers"
            }
            Self::ZeroLinearIterFind => "Emitted Rust-0 must avoid linear iterator `.find(` scans",
            Self::BalancedDelimiters => {
                "All delimiters, string literals, and block comments must be balanced"
            }
            Self::ZeroTrailingWhitespace => "Lines must not contain trailing spaces or tabs",
            Self::NoTripleBlankLines => {
                "Source must not contain three or more consecutive blank lines"
            }
            Self::NewWithoutDefault => {
                "Types with `pub fn new() -> Self` must also implement or derive `Default`"
            }
            Self::RedundantReturn => {
                "Final expression in a function body should omit redundant `return ...;`"
            }
            Self::EmptyLineAfterDocComment => {
                "Outer doc comments (`///`) must not be separated from their item by blank lines"
            }
            Self::MissingMustUseOnPureFn => {
                "Pure `pub fn` returning a non-unit value should carry `#[must_use]`"
            }
            Self::ZeroFloatInZoneA => {
                "Zone A deterministic code must not contain floating-point types or literals"
            }
            Self::NoBlindCacheLineAlign => {
                "Emitted Rust-0 must not apply blind `#[repr(align(64))]` or `#[repr(align(128))]` padding"
            }
            Self::NoBlanketInline => {
                "Emitted Rust-0 must not emit blanket `#[inline]` or `#[inline(always)]` attributes"
            }
        }
    }

    /// Indicates whether `autofix_emitted_rust0_pedantic` can mechanically remediate this rule.
    #[must_use]
    pub const fn is_auto_fixable(self) -> bool {
        matches!(
            self,
            Self::ZeroTrailingWhitespace
                | Self::NoTripleBlankLines
                | Self::RedundantReturn
                | Self::EmptyLineAfterDocComment
        )
    }
}

/// A single concrete rule violation discovered during pedantic auditing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleViolation {
    pub rule: ClippyLintRule,
    pub code: String,
    pub lint_name: String,
    pub line: usize,
    pub message: String,
    pub fix_hint: String,
}

/// Per-rule pass/fail verdict in a [`PedanticAuditReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleVerdict {
    pub rule: ClippyLintRule,
    pub code: String,
    pub lint_name: String,
    pub passed: bool,
    pub applicable: bool,
    pub violation_count: usize,
}

/// Full structured report produced by [`audit_emitted_rust0_pedantic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedanticAuditReport {
    pub passed: bool,
    pub zone_a_strict: bool,
    pub rules_evaluated: usize,
    pub rules_passed: usize,
    pub rules_failed: usize,
    pub score_bps: u32,
    pub verdicts: BTreeMap<ClippyLintRule, RuleVerdict>,
    pub violations: Vec<RuleViolation>,
}

impl PedanticAuditReport {
    /// Returns `true` iff every applicable rule passed with zero violations.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.passed && self.violations.is_empty()
    }

    /// Returns the deterministic ordered set of rules that failed.
    #[must_use]
    pub fn failed_rules(&self) -> BTreeSet<ClippyLintRule> {
        let mut out = BTreeSet::new();
        for (rule, verdict) in &self.verdicts {
            if !verdict.passed {
                out.insert(*rule);
            }
        }
        out
    }

    /// Returns the deterministic ordered set of emitted `E-RUST0-PEDANTIC-*` error codes.
    #[must_use]
    pub fn error_codes(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for violation in &self.violations {
            out.insert(violation.code.clone());
        }
        out
    }
}

/// Record of one mechanical transformation applied by [`autofix_emitted_rust0_pedantic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedFix {
    pub rule: ClippyLintRule,
    pub line: usize,
    pub description: String,
}

/// Result of running the idempotent mechanical auto-fixer on emitted Rust-0 source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedanticFixResult {
    pub fixed_source: String,
    pub changed: bool,
    pub total_fixes: usize,
    pub trailing_whitespace_fixed: usize,
    pub triple_blank_lines_collapsed: usize,
    pub doc_comment_gaps_removed: usize,
    pub redundant_returns_rewritten: usize,
    pub redundant_collect_into_iter_removed: usize,
    pub applied_fixes: Vec<AppliedFix>,
}

/// Internal comment- and string-stripped view of a Rust source file that
/// preserves exact 1-based line numbers.
struct StrippedSource {
    lines: Vec<String>,
    unterminated_string_line: Option<usize>,
    unterminated_block_comment_line: Option<usize>,
}

/// Delegates comment and string stripping to [`crate::rust_lex::strip_rust_comments_and_strings`]
/// while also recording any unterminated string literal or block comment line for
/// [`ClippyLintRule::BalancedDelimiters`].
fn strip_comments_and_strings(source: &str) -> StrippedSource {
    let normalized = source.replace('\r', "");
    let (unterminated_string_line, unterminated_block_comment_line) =
        find_unterminated_literal_or_comment(&normalized);
    let stripped = crate::rust_lex::strip_rust_comments_and_strings(&normalized);
    let lines = stripped.split('\n').map(str::to_owned).collect();
    StrippedSource {
        lines,
        unterminated_string_line,
        unterminated_block_comment_line,
    }
}

/// Scans normalized LF-only Rust source for the first unterminated string literal
/// or unclosed nested block comment, returning `(unterminated_string_line, unterminated_block_comment_line)`.
fn find_unterminated_literal_or_comment(source: &str) -> (Option<usize>, Option<usize>) {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut unterminated_string_line: Option<usize> = None;
    let mut unterminated_block_comment_line: Option<usize> = None;

    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        // Line comment
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Nested block comment
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start_line = line;
            let mut depth: usize = 1;
            i += 2;
            while i < len && depth > 0 {
                if bytes[i] == b'\n' {
                    line += 1;
                    i += 1;
                } else if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth > 0 && unterminated_block_comment_line.is_none() {
                unterminated_block_comment_line = Some(start_line);
            }
            continue;
        }
        // Raw string literal: `r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`
        let prev_is_ident = i > 0 && is_ident_continue(bytes[i - 1]);
        if !prev_is_ident {
            let raw_after_prefix =
                if (b == b'b' || b == b'c') && i + 1 < len && bytes[i + 1] == b'r' {
                    Some(i + 2)
                } else if b == b'r' {
                    Some(i + 1)
                } else {
                    None
                };
            if let Some(mut cur) = raw_after_prefix {
                let mut hashes: usize = 0;
                while cur < len && bytes[cur] == b'#' {
                    hashes += 1;
                    cur += 1;
                }
                if cur < len && bytes[cur] == b'"' {
                    let start_line = line;
                    i = cur + 1;
                    let mut closed = false;
                    while i < len {
                        if bytes[i] == b'\n' {
                            line += 1;
                            i += 1;
                        } else if bytes[i] == b'"' {
                            let mut h = 0;
                            while h < hashes && i + 1 + h < len && bytes[i + 1 + h] == b'#' {
                                h += 1;
                            }
                            if h == hashes {
                                i += 1 + hashes;
                                closed = true;
                                break;
                            }
                            i += 1;
                        } else {
                            i += 1;
                        }
                    }
                    if !closed && unterminated_string_line.is_none() {
                        unterminated_string_line = Some(start_line);
                    }
                    continue;
                }
            }
        }
        // Standard, byte, or C string literal
        let quote_start = if b == b'"' {
            Some(i + 1)
        } else if !prev_is_ident && (b == b'b' || b == b'c') && i + 1 < len && bytes[i + 1] == b'"'
        {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut cur) = quote_start {
            let start_line = line;
            let mut closed = false;
            while cur < len {
                if bytes[cur] == b'\\' {
                    cur += 1;
                    if cur < len {
                        if bytes[cur] == b'\n' {
                            line += 1;
                        }
                        cur += 1;
                    }
                } else if bytes[cur] == b'"' {
                    cur += 1;
                    closed = true;
                    break;
                } else {
                    if bytes[cur] == b'\n' {
                        line += 1;
                    }
                    cur += 1;
                }
            }
            if !closed && unterminated_string_line.is_none() {
                unterminated_string_line = Some(start_line);
            }
            i = cur;
            continue;
        }
        // Char literal (so `'"'` does not start a string literal)
        if b == b'\'' {
            if i + 2 < len && bytes[i + 1] == b'\\' {
                let mut cur = i + 3;
                while cur < len && bytes[cur] != b'\'' && bytes[cur] != b'\n' {
                    cur += 1;
                }
                if cur < len && bytes[cur] == b'\'' {
                    i = cur + 1;
                    continue;
                }
            } else if i + 2 < len
                && bytes[i + 1] != b'\n'
                && bytes[i + 1] != b'\''
                && bytes[i + 2] == b'\''
            {
                i += 3;
                continue;
            }
        }
        i += 1;
    }

    (unterminated_string_line, unterminated_block_comment_line)
}

#[inline]
const fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

#[inline]
const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Checks whether a comment/string-stripped line contains an exact ASCII identifier token.
fn contains_ident_token(line: &str, target: &str) -> bool {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            if &line[start..i] == target {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Checks whether a stripped line contains `<macro_ident> !` (allowing spaces/tabs before `!`).
fn contains_macro_call(line: &str, macro_name: &str) -> bool {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            if &line[start..i] == macro_name {
                let mut j = i;
                while j < len && (bytes[j] == b' ' || bytes[j] == b'\t') {
                    j += 1;
                }
                if j < len && bytes[j] == b'!' {
                    return true;
                }
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Checks whether a stripped line contains `. <method> (` (allowing spaces/tabs).
fn contains_method_call(line: &str, method: &str) -> bool {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'.' {
            let mut j = i + 1;
            while j < len && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if j < len && is_ident_start(bytes[j]) {
                let start = j;
                j += 1;
                while j < len && is_ident_continue(bytes[j]) {
                    j += 1;
                }
                if &line[start..j] == method {
                    let mut k = j;
                    while k < len && (bytes[k] == b' ' || bytes[k] == b'\t') {
                        k += 1;
                    }
                    if k < len && bytes[k] == b'(' {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

/// Strips ASCII spaces and tabs from a string slice.
fn strip_inline_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch != ' ' && ch != '\t' {
            out.push(ch);
        }
    }
    out
}

/// Detects linear `.iter()`/`.into_iter()`/`.iter_mut()` chained to `.find(` across
/// single or multiple stripped lines. Returns 1-based line numbers of each hit.
fn find_linear_iter_find_lines(stripped_lines: &[String]) -> Vec<usize> {
    let mut joined = String::new();
    let mut line_starts: Vec<usize> = Vec::with_capacity(stripped_lines.len());
    for (idx, line) in stripped_lines.iter().enumerate() {
        line_starts.push(joined.len());
        joined.push_str(line);
        if idx + 1 < stripped_lines.len() {
            joined.push('\n');
        }
    }

    let bytes = joined.as_bytes();
    let len = bytes.len();
    let mut hits = Vec::new();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'.' {
            let dot_pos = i;
            let mut j = i + 1;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && is_ident_start(bytes[j]) {
                let m_start = j;
                j += 1;
                while j < len && is_ident_continue(bytes[j]) {
                    j += 1;
                }
                let method = &joined[m_start..j];
                if method == "iter" || method == "into_iter" || method == "iter_mut" {
                    while j < len && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j + 1 < len && bytes[j] == b'(' {
                        j += 1;
                        while j < len && bytes[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        if j < len && bytes[j] == b')' {
                            j += 1;
                            while j < len && bytes[j].is_ascii_whitespace() {
                                j += 1;
                            }
                            if j < len && bytes[j] == b'.' {
                                j += 1;
                                while j < len && bytes[j].is_ascii_whitespace() {
                                    j += 1;
                                }
                                if j < len && is_ident_start(bytes[j]) {
                                    let f_start = j;
                                    j += 1;
                                    while j < len && is_ident_continue(bytes[j]) {
                                        j += 1;
                                    }
                                    if &joined[f_start..j] == "find" {
                                        while j < len && bytes[j].is_ascii_whitespace() {
                                            j += 1;
                                        }
                                        if j < len && bytes[j] == b'(' {
                                            let line_num =
                                                byte_offset_to_line(&line_starts, dot_pos);
                                            hits.push(line_num);
                                            i = j + 1;
                                            continue;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    hits
}

/// Binary-searches `line_starts` to map a byte offset to its 1-based line number.
fn byte_offset_to_line(line_starts: &[usize], offset: usize) -> usize {
    match line_starts.binary_search(&offset) {
        Ok(idx) => idx + 1,
        Err(insert_idx) => insert_idx.max(1),
    }
}

/// Checks delimiter balance (`()`, `[]`, `{}`) across stripped lines and reports
/// unterminated strings/block comments.
fn check_balanced_delimiters(stripped: &StrippedSource) -> Vec<(usize, String)> {
    let mut issues = Vec::new();
    if let Some(line) = stripped.unterminated_block_comment_line {
        issues.push((
            line,
            "unterminated block comment `/* ...` detected".to_owned(),
        ));
    }
    if let Some(line) = stripped.unterminated_string_line {
        issues.push((line, "unterminated string literal detected".to_owned()));
    }

    let mut stack: Vec<(char, usize)> = Vec::new();
    for (idx, line) in stripped.lines.iter().enumerate() {
        let line_no = idx + 1;
        for ch in line.chars() {
            match ch {
                '(' | '[' | '{' => stack.push((ch, line_no)),
                ')' | ']' | '}' => {
                    let expected = match ch {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    };
                    match stack.pop() {
                        Some((open, _)) if open == expected => {}
                        Some((open, open_line)) => {
                            issues.push((
                                line_no,
                                format!(
                                    "mismatched closing delimiter `{ch}`; expected match for `{open}` opened at line {open_line}"
                                ),
                            ));
                        }
                        None => {
                            issues.push((
                                line_no,
                                format!(
                                    "unexpected closing delimiter `{ch}` with no matching opener"
                                ),
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    for (open, open_line) in stack {
        issues.push((open_line, format!("unclosed opening delimiter `{open}`")));
    }

    issues
}

/// Checks for inherent `pub fn new() -> Self` (or `-> TypeName`) without a
/// corresponding `Default` derive or `impl Default for TypeName`.
fn check_new_without_default(stripped_lines: &[String]) -> Vec<(usize, String)> {
    let mut types_with_default: BTreeSet<String> = BTreeSet::new();

    // 1. Collect `#[derive(...Default...)]` on structs/enums and `impl Default for TypeName`.
    let mut pending_default_derive = false;
    for line in stripped_lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            if trimmed.contains("derive") && contains_ident_token(trimmed, "Default") {
                pending_default_derive = true;
            }
            continue;
        }

        if pending_default_derive {
            if let Some(ty_name) = extract_declared_type_name(trimmed) {
                types_with_default.insert(ty_name);
            }
            pending_default_derive = false;
        }

        if let Some(ty_name) = extract_default_impl_target(trimmed) {
            types_with_default.insert(ty_name);
        }
    }

    // 2. Scan inherent `impl TypeName { ... }` blocks for zero-arg `pub fn new()`.
    let mut issues = Vec::new();
    let mut current_impl_type: Option<(String, usize)> = None;
    let mut brace_depth: usize = 0;

    for (idx, line) in stripped_lines.iter().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();

        if current_impl_type.is_none()
            && let Some(ty_name) = extract_inherent_impl_target(trimmed)
        {
            let target_depth = brace_depth + 1;
            current_impl_type = Some((ty_name, target_depth));
        }

        if let Some((ref ty_name, impl_depth)) = current_impl_type
            && brace_depth == impl_depth
            && is_zero_arg_pub_fn_new(trimmed, ty_name)
            && !types_with_default.contains(ty_name)
        {
            issues.push((
                        line_no,
                        format!(
                            "inherent `pub fn new()` on `{ty_name}` lacks a matching `Default` impl or derive"
                        ),
                    ));
        }

        for ch in line.chars() {
            match ch {
                '{' => brace_depth += 1,
                '}' => {
                    brace_depth = brace_depth.saturating_sub(1);
                    if let Some((_, impl_depth)) = current_impl_type
                        && brace_depth < impl_depth
                    {
                        current_impl_type = None;
                    }
                }
                _ => {}
            }
        }
    }

    issues
}

/// Extracts `TypeName` from `[pub[(...)]] struct TypeName...` or `enum TypeName...`.
fn extract_declared_type_name(trimmed: &str) -> Option<String> {
    let tokens = ascii_ident_tokens(trimmed);
    for (idx, tok) in tokens.iter().enumerate() {
        if (*tok == "struct" || *tok == "enum") && idx + 1 < tokens.len() {
            return Some(tokens[idx + 1].to_owned());
        }
    }
    None
}

/// Extracts `TypeName` from `impl[...] [core::default::|std::default::]Default for TypeName`.
fn extract_default_impl_target(trimmed: &str) -> Option<String> {
    if !trimmed.starts_with("impl") {
        return None;
    }
    let for_idx = find_keyword_boundary(trimmed, "for")?;
    let before_for = &trimmed[..for_idx];
    if !contains_ident_token(before_for, "Default") {
        return None;
    }
    let after_for = trimmed[for_idx + 3..].trim();
    first_ident_token(after_for).map(str::to_owned)
}

/// Extracts `TypeName` from an inherent `impl[<...>] TypeName[<...>] {` (not `impl Trait for Type`).
fn extract_inherent_impl_target(trimmed: &str) -> Option<String> {
    if !trimmed.starts_with("impl") {
        return None;
    }
    let after_impl = trimmed.strip_prefix("impl")?;
    if !after_impl.is_empty()
        && !after_impl.starts_with(' ')
        && !after_impl.starts_with('\t')
        && !after_impl.starts_with('<')
    {
        return None;
    }
    if find_keyword_boundary(trimmed, "for").is_some() {
        return None;
    }
    let rest = skip_generic_angle_brackets(after_impl.trim_start());
    first_ident_token(rest.trim_start()).map(str::to_owned)
}

/// Checks whether a line declares `pub fn new() -> Self` or `pub fn new() -> TypeName`.
fn is_zero_arg_pub_fn_new(trimmed: &str, ty_name: &str) -> bool {
    let compact = strip_inline_ws(trimmed);
    let has_pub_fn_new = compact.starts_with("pubfnnew()")
        || compact.starts_with("pubconstfnnew()")
        || compact.starts_with("pub(crate)fnnew()")
        || compact.starts_with("pub(crate)constfnnew()");
    if !has_pub_fn_new {
        return false;
    }
    if let Some(arrow_pos) = compact.find("->") {
        let ret_part = &compact[arrow_pos + 2..];
        ret_part.starts_with("Self") || ret_part.starts_with(ty_name)
    } else {
        false
    }
}

/// Skips a leading balanced `<...>` generic parameter list if present.
fn skip_generic_angle_brackets(s: &str) -> &str {
    if !s.starts_with('<') {
        return s;
    }
    let mut depth: usize = 0;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return &s[idx + 1..];
                }
            }
            _ => {}
        }
    }
    s
}

/// Finds a standalone ASCII keyword `kw` in `s`, returning its byte offset.
fn find_keyword_boundary(s: &str, kw: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            if &s[start..i] == kw {
                return Some(start);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Returns the first ASCII identifier token at the start of `s`.
fn first_ident_token(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return None;
    }
    let mut i = 1;
    while i < bytes.len() && is_ident_continue(bytes[i]) {
        i += 1;
    }
    Some(&s[..i])
}

/// Collects all ASCII identifier tokens in `s`.
fn ascii_ident_tokens(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < len {
        if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            tokens.push(&s[start..i]);
        } else {
            i += 1;
        }
    }
    tokens
}

/// Identifies 1-based line numbers of redundant trailing `return <expr>;` statements
/// immediately before a function's closing `}`.
fn find_redundant_return_lines(stripped_lines: &[String]) -> Vec<usize> {
    let mut hits = Vec::new();
    let mut fn_stack: Vec<(usize, Option<(usize, String)>)> = Vec::new();
    let mut pending_fn = false;
    let mut brace_depth: usize = 0;

    for (idx, line) in stripped_lines.iter().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();

        if contains_ident_token(trimmed, "fn") && trimmed.contains('(') && !trimmed.ends_with(';') {
            pending_fn = true;
        }

        // Single-line function body: `fn foo() -> i32 { return 1; }`
        if pending_fn && trimmed.contains('{') && trimmed.contains('}') {
            if let (Some(open_pos), Some(close_pos)) = (trimmed.find('{'), trimmed.rfind('}'))
                && open_pos < close_pos
            {
                let body = trimmed[open_pos + 1..close_pos].trim();
                if is_redundant_return_stmt(body) {
                    hits.push(line_no);
                }
            }
            pending_fn = false;
            continue;
        }

        let mut entered_fn_this_line = false;
        let mut closed_fn_this_line = false;

        for ch in line.chars() {
            match ch {
                '{' => {
                    brace_depth += 1;
                    if pending_fn {
                        fn_stack.push((brace_depth, None));
                        pending_fn = false;
                        entered_fn_this_line = true;
                    }
                }
                '}' => {
                    if let Some(&(fn_depth, _)) = fn_stack.last()
                        && brace_depth == fn_depth
                    {
                        if let Some((_, Some((stmt_line, stmt_text)))) = fn_stack.pop()
                            && is_redundant_return_stmt(&stmt_text)
                        {
                            hits.push(stmt_line);
                        }
                        closed_fn_this_line = true;
                    }
                    brace_depth = brace_depth.saturating_sub(1);
                }
                _ => {}
            }
        }

        if !entered_fn_this_line
            && !closed_fn_this_line
            && !trimmed.is_empty()
            && let Some(&mut (fn_depth, ref mut last_stmt)) = fn_stack.last_mut()
        {
            if brace_depth == fn_depth {
                *last_stmt = Some((line_no, trimmed.to_owned()));
            } else {
                // A nested block closed or executed after any prior statement; clear if depth > fn_depth
                *last_stmt = None;
            }
        }
    }

    hits
}

/// Checks if a single statement is `return <expr>;` (excluding bare `return;` and multi-statement lines).
fn is_redundant_return_stmt(stmt: &str) -> bool {
    let Some(rest) = stmt.strip_prefix("return") else {
        return false;
    };
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return false;
    }
    let expr_with_semi = rest.trim();
    let Some(expr) = expr_with_semi.strip_suffix(';') else {
        return false;
    };
    let expr = expr.trim();
    if expr.is_empty() || expr.contains(';') {
        return false;
    }
    // Ensure delimiters inside the returned expression are balanced on this line.
    let mut paren: i32 = 0;
    let mut bracket: i32 = 0;
    let mut brace: i32 = 0;
    for ch in expr.chars() {
        match ch {
            '(' => paren += 1,
            ')' => paren -= 1,
            '[' => bracket += 1,
            ']' => bracket -= 1,
            '{' => brace += 1,
            '}' => brace -= 1,
            _ => {}
        }
        if paren < 0 || bracket < 0 || brace < 0 {
            return false;
        }
    }
    paren == 0 && bracket == 0 && brace == 0
}

/// Detects blank lines between an outer doc comment (`///`) and a following item/attribute.
fn find_empty_lines_after_doc_comments(raw_lines: &[&str]) -> Vec<usize> {
    let mut hits = Vec::new();
    let mut idx = 0;
    let len = raw_lines.len();

    while idx < len {
        let trimmed = raw_lines[idx].trim();
        let is_outer_doc = trimmed.starts_with("///") && !trimmed.starts_with("////");
        if is_outer_doc {
            let mut cursor = idx + 1;
            while cursor < len {
                let t = raw_lines[cursor].trim();
                if t.starts_with("///") && !t.starts_with("////") {
                    cursor += 1;
                } else {
                    break;
                }
            }
            let blank_start = cursor;
            while cursor < len && raw_lines[cursor].trim().is_empty() {
                cursor += 1;
            }
            if cursor > blank_start && cursor < len {
                let next_trimmed = raw_lines[cursor].trim();
                if looks_like_documented_item_start(next_trimmed) {
                    hits.push(blank_start + 1);
                }
            }
            idx = cursor;
        } else {
            idx += 1;
        }
    }
    hits
}

fn looks_like_documented_item_start(trimmed: &str) -> bool {
    if trimmed.starts_with("#[") {
        return true;
    }
    let Some(first) = first_ident_token(trimmed) else {
        return false;
    };
    matches!(
        first,
        "pub"
            | "fn"
            | "const"
            | "async"
            | "struct"
            | "enum"
            | "trait"
            | "impl"
            | "type"
            | "static"
            | "mod"
            | "use"
    )
}

/// Checks for pure `pub fn` returning a non-unit type that lack `#[must_use]`.
fn find_missing_must_use_pure_fns(
    raw_lines: &[&str],
    stripped_lines: &[String],
) -> Vec<(usize, String)> {
    let mut hits = Vec::new();
    let len = stripped_lines.len();

    for idx in 0..len {
        let trimmed = stripped_lines[idx].trim();
        if !is_pub_fn_header(trimmed) {
            continue;
        }
        // Gather multi-line signature up to `{` or `;`
        let mut sig = trimmed.to_owned();
        let mut scan = idx;
        while !sig.contains('{') && !sig.contains(';') && scan + 1 < len {
            scan += 1;
            sig.push(' ');
            sig.push_str(stripped_lines[scan].trim());
        }

        let Some(fn_name) = extract_fn_name(&sig) else {
            continue;
        };
        if fn_name == "main" || fn_name == "new" || fn_name == "default" {
            continue;
        }

        // Must have a non-unit return type `-> ...`
        let Some(ret_type) = extract_fn_return_type(&sig) else {
            continue;
        };
        let compact_ret = strip_inline_ws(ret_type);
        if compact_ret.is_empty() || compact_ret == "()" {
            continue;
        }

        // Skip mutating functions (`&mut`)
        if let Some(params) = extract_fn_params(&sig) {
            let compact_params = strip_inline_ws(params);
            if compact_params.contains("&mut") {
                continue;
            }
        }

        // Look backwards over contiguous attributes and `///` doc comments for `#[must_use`
        if !has_preceding_must_use_attr(raw_lines, idx) {
            hits.push((
                idx + 1,
                format!("pure `pub fn {fn_name}` returns `{ret_type}` without `#[must_use]`"),
            ));
        }
    }

    hits
}

fn is_pub_fn_header(trimmed: &str) -> bool {
    if !trimmed.starts_with("pub") {
        return false;
    }
    let tokens = ascii_ident_tokens(trimmed);
    if tokens.first().copied() != Some("pub") {
        return false;
    }
    // Accept `pub fn`, `pub const fn`, `pub(crate) fn`, `pub(super) fn`, etc.
    let before_paren = trimmed.split('(').next().unwrap_or(trimmed);
    if trimmed.starts_with("pub(") {
        if let Some(close_paren) = trimmed.find(')') {
            let after_vis = trimmed[close_paren + 1..].trim_start();
            return after_vis.starts_with("fn ")
                || after_vis.starts_with("const fn ")
                || after_vis.starts_with("async fn ");
        }
        return false;
    }
    contains_ident_token(before_paren, "fn")
}

fn extract_fn_name(sig: &str) -> Option<&str> {
    let fn_pos = find_keyword_boundary(sig, "fn")?;
    let after_fn = sig[fn_pos + 2..].trim_start();
    first_ident_token(after_fn)
}

fn extract_fn_params(sig: &str) -> Option<&str> {
    let fn_pos = find_keyword_boundary(sig, "fn")?;
    let after_fn = &sig[fn_pos + 2..];
    let open = after_fn.find('(')?;
    let mut depth: usize = 0;
    for (offset, ch) in after_fn[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&after_fn[open + 1..open + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_fn_return_type(sig: &str) -> Option<&str> {
    let fn_pos = find_keyword_boundary(sig, "fn")?;
    let after_fn = &sig[fn_pos + 2..];
    let open = after_fn.find('(')?;
    let mut depth: usize = 0;
    let mut close_idx: Option<usize> = None;
    for (offset, ch) in after_fn[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close_idx = Some(open + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let after_params = &after_fn[close_idx? + 1..];
    let arrow = after_params.find("->")?;
    let after_arrow = &after_params[arrow + 2..];
    let end = after_arrow
        .find('{')
        .or_else(|| after_arrow.find(';'))
        .or_else(|| find_keyword_boundary(after_arrow, "where"))
        .unwrap_or(after_arrow.len());
    Some(after_arrow[..end].trim())
}

fn has_preceding_must_use_attr(raw_lines: &[&str], fn_line_idx: usize) -> bool {
    let mut cursor = fn_line_idx;
    while cursor > 0 {
        cursor -= 1;
        let trimmed = raw_lines[cursor].trim();
        if trimmed.is_empty() {
            break;
        }
        if trimmed.starts_with("///") {
            continue;
        }
        if trimmed.starts_with("#[") {
            let compact = strip_inline_ws(trimmed);
            if compact.starts_with("#[must_use") {
                return true;
            }
            continue;
        }
        break;
    }
    false
}

/// Checks whether a comment/string-stripped line contains a floating-point type
/// (`f32`/`f64`) or a numeric floating-point literal (excluding range `..` and
/// tuple field access like `pair.0`).
fn contains_zone_a_float(line: &str) -> Option<&'static str> {
    if contains_ident_token(line, "f32") {
        return Some("f32");
    }
    if contains_ident_token(line, "f64") {
        return Some("f64");
    }
    if contains_float_literal(line) {
        return Some("float literal");
    }
    None
}

fn contains_float_literal(line: &str) -> bool {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i].is_ascii_digit() {
            // Skip digits that are part of an identifier (e.g., `v1.0`) or tuple index (`pair.0`)
            if i > 0 && (is_ident_continue(bytes[i - 1]) || bytes[i - 1] == b'.') {
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                continue;
            }
            // Skip non-decimal radix literals (`0x...`, `0b...`, `0o...`)
            if bytes[i] == b'0'
                && i + 1 < len
                && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
            {
                i += 2;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                continue;
            }

            // Consume integer digits and underscores
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }

            // Decimal point followed by a digit (not `..` range and not `.method()`)
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                return true;
            }

            // Scientific notation exponent: `1e5`, `2E-3`
            if i < len && (bytes[i] == b'e' || bytes[i] == b'E') {
                let mut exp = i + 1;
                if exp < len && (bytes[exp] == b'+' || bytes[exp] == b'-') {
                    exp += 1;
                }
                if exp < len && bytes[exp].is_ascii_digit() {
                    return true;
                }
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Mechanically auto-fixes formatting, trailing whitespace, triple blank lines,
/// outer doc-comment gaps, redundant trailing `return expr;`, and redundant
/// `.collect::<Vec<_>>().into_iter()` chains on emitted Rust-0 source.
///
/// Guaranteed to be comment/string-safe and idempotent: running a second time on
/// `result.fixed_source` yields `changed == false` and `total_fixes == 0`.
#[must_use]
pub fn autofix_emitted_rust0_pedantic(rust_source: &str) -> PedanticFixResult {
    let mut applied_fixes: Vec<AppliedFix> = Vec::new();
    let mut trailing_whitespace_fixed: usize = 0;
    let mut triple_blank_lines_collapsed: usize = 0;
    let mut doc_comment_gaps_removed: usize = 0;
    let mut redundant_returns_rewritten: usize = 0;
    let mut redundant_collect_into_iter_removed: usize = 0;

    // Pass 1: Normalize CRLF and strip trailing spaces/tabs per line.
    let had_crlf = rust_source.contains('\r');
    let mut lines: Vec<String> = rust_source
        .split('\n')
        .enumerate()
        .map(|(idx, raw)| {
            let without_cr = raw.strip_suffix('\r').unwrap_or(raw);
            let trimmed_end = without_cr.trim_end_matches([' ', '\t']);
            if trimmed_end.len() != without_cr.len() {
                trailing_whitespace_fixed += 1;
                applied_fixes.push(AppliedFix {
                    rule: ClippyLintRule::ZeroTrailingWhitespace,
                    line: idx + 1,
                    description: "removed trailing whitespace".to_owned(),
                });
            }
            trimmed_end.to_owned()
        })
        .collect();

    // Pass 2: Remove redundant `.collect::<Vec<_>>().into_iter()` outside comments/strings.
    let stripped_pass2 = strip_comments_and_strings(&lines.join("\n"));
    for (idx, line) in lines.iter_mut().enumerate() {
        if let Some(stripped_line) = stripped_pass2.lines.get(idx) {
            let (rewritten, count) = strip_redundant_collect_into_iter_on_line(line, stripped_line);
            if count > 0 {
                *line = rewritten;
                redundant_collect_into_iter_removed += count;
                applied_fixes.push(AppliedFix {
                    rule: ClippyLintRule::ZeroLinearIterFind,
                    line: idx + 1,
                    description: "removed redundant `.collect::<Vec<_>>().into_iter()` round-trip"
                        .to_owned(),
                });
            }
        }
    }

    // Pass 3: Rewrite redundant trailing `return <expr>;` before a function's closing `}`.
    let stripped_pass3 = strip_comments_and_strings(&lines.join("\n"));
    let redundant_lines: BTreeSet<usize> = find_redundant_return_lines(&stripped_pass3.lines)
        .into_iter()
        .collect();
    for line_no in redundant_lines {
        if let Some(raw_line) = lines.get_mut(line_no - 1)
            && let Some(rewritten) = rewrite_redundant_return_line(raw_line)
        {
            *raw_line = rewritten;
            redundant_returns_rewritten += 1;
            applied_fixes.push(AppliedFix {
                rule: ClippyLintRule::RedundantReturn,
                line: line_no,
                description: "rewrote redundant trailing `return expr;` to implicit expression"
                    .to_owned(),
            });
        }
    }

    // Pass 4: Remove blank lines directly between outer doc comments (`///`) and their item.
    let mut after_doc_gap: Vec<String> = Vec::with_capacity(lines.len());
    let mut idx = 0;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        let is_outer_doc = trimmed.starts_with("///") && !trimmed.starts_with("////");
        if is_outer_doc {
            while idx < lines.len() {
                let t = lines[idx].trim();
                if t.starts_with("///") && !t.starts_with("////") {
                    after_doc_gap.push(lines[idx].clone());
                    idx += 1;
                } else {
                    break;
                }
            }
            let blank_start = idx;
            while idx < lines.len() && lines[idx].trim().is_empty() {
                idx += 1;
            }
            if idx > blank_start
                && idx < lines.len()
                && looks_like_documented_item_start(lines[idx].trim())
            {
                doc_comment_gaps_removed += idx - blank_start;
                applied_fixes.push(AppliedFix {
                    rule: ClippyLintRule::EmptyLineAfterDocComment,
                    line: blank_start + 1,
                    description: "removed blank line(s) after outer doc comment".to_owned(),
                });
                continue;
            }
            after_doc_gap.extend(lines[blank_start..idx].iter().cloned());
        } else {
            after_doc_gap.push(lines[idx].clone());
            idx += 1;
        }
    }

    // Pass 5: Collapse runs of 3+ consecutive blank lines down to a single blank line.
    let mut collapsed: Vec<String> = Vec::with_capacity(after_doc_gap.len());
    let mut blank_run_start: Option<usize> = None;
    let mut blank_run_len: usize = 0;

    for (line_idx, line) in after_doc_gap.into_iter().enumerate() {
        if line.is_empty() {
            if blank_run_len == 0 {
                blank_run_start = Some(line_idx + 1);
            }
            blank_run_len += 1;
        } else {
            if blank_run_len >= 3 {
                collapsed.push(String::new());
                triple_blank_lines_collapsed += 1;
                applied_fixes.push(AppliedFix {
                    rule: ClippyLintRule::NoTripleBlankLines,
                    line: blank_run_start.unwrap_or(line_idx + 1),
                    description: "collapsed 3+ consecutive blank lines to a single blank line"
                        .to_owned(),
                });
            } else {
                for _ in 0..blank_run_len {
                    collapsed.push(String::new());
                }
            }
            blank_run_len = 0;
            blank_run_start = None;
            collapsed.push(line);
        }
    }

    // Preserve at most one trailing blank line (i.e. single trailing newline at EOF).
    if blank_run_len >= 3 {
        triple_blank_lines_collapsed += 1;
        applied_fixes.push(AppliedFix {
            rule: ClippyLintRule::NoTripleBlankLines,
            line: blank_run_start.unwrap_or(collapsed.len() + 1),
            description: "collapsed trailing blank line run at EOF".to_owned(),
        });
    }
    while collapsed.last().is_some_and(String::is_empty) {
        collapsed.pop();
    }

    let mut fixed_source = collapsed.join("\n");
    if !fixed_source.is_empty() {
        fixed_source.push('\n');
    }

    let total_fixes = trailing_whitespace_fixed
        + triple_blank_lines_collapsed
        + doc_comment_gaps_removed
        + redundant_returns_rewritten
        + redundant_collect_into_iter_removed;
    let changed = had_crlf || fixed_source != rust_source;

    PedanticFixResult {
        fixed_source,
        changed,
        total_fixes,
        trailing_whitespace_fixed,
        triple_blank_lines_collapsed,
        doc_comment_gaps_removed,
        redundant_returns_rewritten,
        redundant_collect_into_iter_removed,
        applied_fixes,
    }
}

/// Removes `.collect::<Vec<_>>().into_iter()` on a line only when confirmed present
/// in the comment/string-stripped view of that line.
fn strip_redundant_collect_into_iter_on_line(
    raw_line: &str,
    stripped_line: &str,
) -> (String, usize) {
    const PATTERN: &str = ".collect::<Vec<_>>().into_iter()";
    if !stripped_line.contains(PATTERN) {
        return (raw_line.to_owned(), 0);
    }
    // Preserve any trailing line comment while replacing only in the code prefix.
    let code_limit = find_line_comment_start(raw_line).unwrap_or(raw_line.len());
    let code_part = &raw_line[..code_limit];
    let comment_part = &raw_line[code_limit..];
    let count = code_part.matches(PATTERN).count();
    if count == 0 {
        return (raw_line.to_owned(), 0);
    }
    let mut rebuilt = code_part.replace(PATTERN, "");
    rebuilt.push_str(comment_part);
    (rebuilt, count)
}

/// Finds the byte index of an unquoted `//` line comment on a single line.
fn find_line_comment_start(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_string = false;
    while i < len {
        if in_string {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_string = false;
            }
            i += 1;
        } else if bytes[i] == b'"' {
            in_string = true;
            i += 1;
        } else if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            return Some(i);
        } else {
            i += 1;
        }
    }
    None
}

/// Rewrites `    return expr;` (or single-line `fn f() -> i32 { return expr; }`)
/// into `    expr` while preserving indentation and trailing comments.
fn rewrite_redundant_return_line(raw_line: &str) -> Option<String> {
    let comment_pos = find_line_comment_start(raw_line);
    let code_part = match comment_pos {
        Some(pos) => &raw_line[..pos],
        None => raw_line,
    };
    let comment_part = match comment_pos {
        Some(pos) => &raw_line[pos..],
        None => "",
    };

    let indent_len = code_part
        .bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count();
    let indent = &code_part[..indent_len];
    let trimmed_code = code_part[indent_len..].trim_end();

    // Case A: standalone line `return <expr>;`
    if is_redundant_return_stmt(trimmed_code) {
        let rest = trimmed_code.strip_prefix("return")?.trim();
        let expr = rest.strip_suffix(';')?.trim();
        let mut out = String::with_capacity(raw_line.len());
        out.push_str(indent);
        out.push_str(expr);
        if !comment_part.is_empty() {
            out.push(' ');
            out.push_str(comment_part);
        }
        return Some(out);
    }

    // Case B: single-line function `... { return <expr>; }`
    if let (Some(open_pos), Some(close_pos)) = (trimmed_code.find('{'), trimmed_code.rfind('}'))
        && open_pos < close_pos
    {
        let inner = trimmed_code[open_pos + 1..close_pos].trim();
        if is_redundant_return_stmt(inner) {
            let rest = inner.strip_prefix("return")?.trim();
            let expr = rest.strip_suffix(';')?.trim();
            let mut out = String::with_capacity(raw_line.len());
            out.push_str(indent);
            out.push_str(&trimmed_code[..=open_pos]);
            out.push(' ');
            out.push_str(expr);
            out.push(' ');
            out.push_str(&trimmed_code[close_pos..]);
            if !comment_part.is_empty() {
                out.push(' ');
                out.push_str(comment_part);
            }
            return Some(out);
        }
    }

    None
}

/// Audits emitted Rust-0 source against all 18 Clippy Pedantic and
/// `rustc -D warnings` rules, returning per-rule verdicts and exact
/// `E-RUST0-PEDANTIC-*` diagnostics with zero comment/string false positives.
#[must_use]
pub fn audit_emitted_rust0_pedantic(rust_source: &str, zone_a_strict: bool) -> PedanticAuditReport {
    let stripped = strip_comments_and_strings(rust_source);
    let raw_lines: Vec<&str> = rust_source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    let mut violations: Vec<RuleViolation> = Vec::new();
    let mut counts: BTreeMap<ClippyLintRule, usize> = BTreeMap::new();
    for rule in ClippyLintRule::ALL {
        counts.insert(rule, 0);
    }

    let mut push_violation =
        |rule: ClippyLintRule, line: usize, message: String, fix_hint: &str| {
            if let Some(c) = counts.get_mut(&rule) {
                *c += 1;
            }
            violations.push(RuleViolation {
                rule,
                code: rule.code().to_owned(),
                lint_name: rule.lint_name().to_owned(),
                line,
                message,
                fix_hint: fix_hint.to_owned(),
            });
        };

    // 1. ForbidUnsafeHeader
    let has_forbid_unsafe = stripped
        .lines
        .iter()
        .any(|line| strip_inline_ws(line).contains("#![forbid(unsafe_code)]"));
    if !has_forbid_unsafe {
        push_violation(
            ClippyLintRule::ForbidUnsafeHeader,
            1,
            "missing crate-level `#![forbid(unsafe_code)]` header".to_owned(),
            "add `#![forbid(unsafe_code)]` at line 1 of the emitted Rust-0 module",
        );
    }

    // 2. ZeroUnsafeBlock
    for (idx, line) in stripped.lines.iter().enumerate() {
        if contains_ident_token(line, "unsafe") {
            push_violation(
                ClippyLintRule::ZeroUnsafeBlock,
                idx + 1,
                "forbidden `unsafe` keyword detected in emitted Rust-0".to_owned(),
                "remove all `unsafe` blocks, functions, traits, and impls from Rust-0 output",
            );
        }
    }

    // 3. ZeroAllowAttr
    for (idx, line) in stripped.lines.iter().enumerate() {
        let compact = strip_inline_ws(line);
        if compact.contains("#[allow(") || compact.contains("#![allow(") {
            push_violation(
                ClippyLintRule::ZeroAllowAttr,
                idx + 1,
                "forbidden lint-suppression attribute `#[allow(...)]` detected".to_owned(),
                "resolve the underlying warning cleanly instead of suppressing it with `allow`",
            );
        }
    }

    // 4. ZeroTodoOrPanic
    const FORBIDDEN_PANIC_MACROS: [&str; 4] = ["todo", "unimplemented", "panic", "unreachable"];
    for (idx, line) in stripped.lines.iter().enumerate() {
        for macro_name in FORBIDDEN_PANIC_MACROS {
            if contains_macro_call(line, macro_name) {
                push_violation(
                    ClippyLintRule::ZeroTodoOrPanic,
                    idx + 1,
                    format!("forbidden panic/placeholder macro `{macro_name}!` detected"),
                    "replace panic or placeholder macros with total, error-typed Rust-0 logic",
                );
            }
        }
    }

    // 5. ZeroUnwrapOrExpect
    for (idx, line) in stripped.lines.iter().enumerate() {
        if contains_method_call(line, "unwrap") {
            push_violation(
                ClippyLintRule::ZeroUnwrapOrExpect,
                idx + 1,
                concat!("forbidden `.", "unwrap", "()` call detected").to_owned(),
                "propagate errors via `?`, `match`, or `unwrap_or_default()`",
            );
        }
        if contains_method_call(line, "expect") {
            push_violation(
                ClippyLintRule::ZeroUnwrapOrExpect,
                idx + 1,
                concat!("forbidden `.", "expect", "(...)` call detected").to_owned(),
                "propagate errors via `?` or explicit `match` handling",
            );
        }
    }

    // 6. ZeroTransmute
    for (idx, line) in stripped.lines.iter().enumerate() {
        if contains_ident_token(line, "transmute") || contains_ident_token(line, "transmute_copy") {
            push_violation(
                ClippyLintRule::ZeroTransmute,
                idx + 1,
                "forbidden `transmute` / `transmute_copy` token detected".to_owned(),
                "use safe byte-conversion methods (`from_le_bytes`, `to_le_bytes`, `TryFrom`)",
            );
        }
    }

    // 7. ZeroNonDetHash (allows deterministic fixed-seed `DetHashMap`/`DetHashSet` or `with_hasher`)
    const NONDET_HASHER_TYPES: [&str; 2] = ["RandomState", "DefaultHasher"];
    let file_uses_with_hasher = stripped
        .lines
        .iter()
        .any(|line| contains_ident_token(line, "with_hasher"));
    for (idx, line) in stripped.lines.iter().enumerate() {
        for ty in NONDET_HASHER_TYPES {
            if contains_ident_token(line, ty) {
                push_violation(
                    ClippyLintRule::ZeroNonDetHash,
                    idx + 1,
                    format!("forbidden non-deterministic hasher `{ty}` detected"),
                    "use deterministic `BTreeMap`/`BTreeSet` (ordered) or fixed-seed `DetHashMap`/`DetHashSet` / `with_hasher` (unordered O(1))",
                );
            }
        }
        for ty in ["HashMap", "HashSet"] {
            if contains_ident_token(line, ty) {
                let compact = strip_inline_ws(line);
                let unseeded_on_line =
                    compact.contains("::new(") || compact.contains("::with_capacity(");
                if unseeded_on_line || !file_uses_with_hasher {
                    push_violation(
                        ClippyLintRule::ZeroNonDetHash,
                        idx + 1,
                        format!("forbidden unseeded non-deterministic `{ty}` detected"),
                        "use deterministic `BTreeMap`/`BTreeSet` (ordered) or fixed-seed `DetHashMap`/`DetHashSet` / `with_hasher` (unordered O(1))",
                    );
                }
            }
        }
    }

    // 8. ZeroLinearIterFind
    for line_no in find_linear_iter_find_lines(&stripped.lines) {
        push_violation(
            ClippyLintRule::ZeroLinearIterFind,
            line_no,
            "forbidden linear iterator `.find(` scan detected".to_owned(),
            "use an indexed `BTreeMap::get` / `DetHashMap::get` lookup instead of linear `.find(`",
        );
    }

    // 9. BalancedDelimiters
    for (line_no, msg) in check_balanced_delimiters(&stripped) {
        push_violation(
            ClippyLintRule::BalancedDelimiters,
            line_no,
            msg,
            "balance all `()`, `[]`, `{}`, string literals, and block comments",
        );
    }

    // 10. ZeroTrailingWhitespace
    for (idx, line) in raw_lines.iter().enumerate() {
        if line.ends_with(' ') || line.ends_with('\t') {
            push_violation(
                ClippyLintRule::ZeroTrailingWhitespace,
                idx + 1,
                "line contains trailing whitespace".to_owned(),
                "run `autofix_emitted_rust0_pedantic` to strip trailing spaces and tabs",
            );
        }
    }

    // 11. NoTripleBlankLines
    let mut consecutive_blanks: usize = 0;
    for (idx, line) in raw_lines.iter().enumerate() {
        if line.trim().is_empty() {
            consecutive_blanks += 1;
            if consecutive_blanks == 3 {
                push_violation(
                    ClippyLintRule::NoTripleBlankLines,
                    idx + 1,
                    "three or more consecutive blank lines detected".to_owned(),
                    "run `autofix_emitted_rust0_pedantic` to collapse excessive blank lines",
                );
            }
        } else {
            consecutive_blanks = 0;
        }
    }

    // 12. NewWithoutDefault
    for (line_no, msg) in check_new_without_default(&stripped.lines) {
        push_violation(
            ClippyLintRule::NewWithoutDefault,
            line_no,
            msg,
            "add `#[derive(Default)]` or `impl Default for <Type>` alongside `pub fn new()`",
        );
    }

    // 13. RedundantReturn
    for line_no in find_redundant_return_lines(&stripped.lines) {
        push_violation(
            ClippyLintRule::RedundantReturn,
            line_no,
            "redundant trailing `return expr;` at end of function body".to_owned(),
            "remove the `return` keyword and trailing semicolon, or run `autofix_emitted_rust0_pedantic`",
        );
    }

    // 14. EmptyLineAfterDocComment
    for line_no in find_empty_lines_after_doc_comments(&raw_lines) {
        push_violation(
            ClippyLintRule::EmptyLineAfterDocComment,
            line_no,
            "blank line separating outer doc comment (`///`) from its item".to_owned(),
            "remove blank lines between `///` doc comments and the following item",
        );
    }

    // 15. MissingMustUseOnPureFn
    for (line_no, msg) in find_missing_must_use_pure_fns(&raw_lines, &stripped.lines) {
        push_violation(
            ClippyLintRule::MissingMustUseOnPureFn,
            line_no,
            msg,
            "annotate pure value-returning `pub fn` with `#[must_use]`",
        );
    }

    // 16. ZeroFloatInZoneA
    if zone_a_strict {
        for (idx, line) in stripped.lines.iter().enumerate() {
            if let Some(kind) = contains_zone_a_float(line) {
                push_violation(
                    ClippyLintRule::ZeroFloatInZoneA,
                    idx + 1,
                    format!("forbidden floating-point construct ({kind}) in strict Zone A code"),
                    "use fixed-point integer arithmetic (`i64`/`i128` basis points) in Zone A",
                );
            }
        }
    }

    // 17. NoBlindCacheLineAlign
    for (idx, line) in stripped.lines.iter().enumerate() {
        let compact = strip_inline_ws(line);
        if compact.contains("#[repr(align(64))]")
            || compact.contains("#[repr(align(128))]")
            || (compact.contains("#[repr(")
                && (compact.contains("align(64)") || compact.contains("align(128)")))
        {
            push_violation(
                ClippyLintRule::NoBlindCacheLineAlign,
                idx + 1,
                "forbidden blind cache-line alignment `#[repr(align(64/128))]` detected".to_owned(),
                "remove blind cache-line padding on single-writer structs and use compact `#[repr(C)]` layout",
            );
        }
    }

    // 18. NoBlanketInline
    for (idx, line) in stripped.lines.iter().enumerate() {
        let compact = strip_inline_ws(line);
        if compact.contains("#[inline]") || compact.contains("#[inline(always)]") {
            push_violation(
                ClippyLintRule::NoBlanketInline,
                idx + 1,
                "forbidden blanket `#[inline]` or `#[inline(always)]` attribute detected"
                    .to_owned(),
                "remove blanket inline attributes and rely on rustc/LTO while preserving `#[must_use]`",
            );
        }
    }

    let mut verdicts: BTreeMap<ClippyLintRule, RuleVerdict> = BTreeMap::new();
    let mut rules_evaluated: usize = 0;
    let mut rules_passed: usize = 0;
    let mut rules_failed: usize = 0;

    for rule in ClippyLintRule::ALL {
        let applicable = rule != ClippyLintRule::ZeroFloatInZoneA || zone_a_strict;
        let violation_count = counts.get(&rule).copied().unwrap_or(0);
        let passed = !applicable || violation_count == 0;
        if applicable {
            rules_evaluated += 1;
            if passed {
                rules_passed += 1;
            } else {
                rules_failed += 1;
            }
        }
        verdicts.insert(
            rule,
            RuleVerdict {
                rule,
                code: rule.code().to_owned(),
                lint_name: rule.lint_name().to_owned(),
                passed,
                applicable,
                violation_count,
            },
        );
    }

    let score_bps = if rules_evaluated == 0 {
        MAX_QUALITY_SCORE_BPS
    } else {
        let num = u64::try_from(rules_passed).unwrap_or(0) * u64::from(MAX_QUALITY_SCORE_BPS);
        let den = u64::try_from(rules_evaluated).unwrap_or(1);
        u32::try_from(num / den).unwrap_or(0)
    };

    PedanticAuditReport {
        passed: rules_failed == 0,
        zone_a_strict,
        rules_evaluated,
        rules_passed,
        rules_failed,
        score_bps,
        verdicts,
        violations,
    }
}

/// Runs [`autofix_emitted_rust0_pedantic`] followed immediately by
/// [`audit_emitted_rust0_pedantic`] on the fixed output.
#[must_use]
pub fn autofix_and_audit_rust0_pedantic(
    rust_source: &str,
    zone_a_strict: bool,
) -> (PedanticFixResult, PedanticAuditReport) {
    let fix = autofix_emitted_rust0_pedantic(rust_source);
    let report = audit_emitted_rust0_pedantic(&fix.fixed_source, zone_a_strict);
    (fix, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAN_RUST0_MODULE: &str = "\
#![forbid(unsafe_code)]

//! Clean emitted Rust-0 module for pedantic gate verification.

use std::collections::BTreeMap;

/// Deterministic ledger balance state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vault {
    pub balance: i128,
}

impl Vault {
    /// Constructs an empty vault.
    #[must_use]
    pub const fn new() -> Self {
        Self { balance: 0 }
    }

    /// Deposits a non-negative amount and returns the new balance.
    #[must_use]
    pub fn preview_deposit(&self, delta: i128) -> i128 {
        if delta <= 0 {
            return self.balance;
        }
        self.balance + delta
    }

    /// Mutates balance in place.
    pub fn apply_deposit(&mut self, delta: i128) -> i128 {
        self.balance += delta;
        self.balance
    }
}

/// Looks up a deterministic account balance.
#[must_use]
pub fn lookup_balance(accounts: &BTreeMap<u64, i128>, id: u64) -> i128 {
    accounts.get(&id).copied().unwrap_or(0)
}
";

    #[test]
    fn clean_rust0_module_passes_all_18_rules_with_perfect_score() {
        let report = audit_emitted_rust0_pedantic(CLEAN_RUST0_MODULE, true);
        assert!(report.is_clean(), "violations: {:?}", report.violations);
        assert_eq!(report.rules_evaluated, 18);
        assert_eq!(report.rules_passed, 18);
        assert_eq!(report.rules_failed, 0);
        assert_eq!(report.score_bps, MAX_QUALITY_SCORE_BPS);
        assert!(report.failed_rules().is_empty());
        assert!(report.error_codes().is_empty());
    }

    #[test]
    fn comments_and_strings_produce_zero_false_positives() {
        let src = r##"#![forbid(unsafe_code)]

//! Module doc mentioning unsafe, HashMap, HashSet, f64, 3.14, #[allow(dead_code)].

/// Explains why we never use unsafe, transmute, panic!, todo!, or .unwrap().
#[must_use]
pub fn describe_policy() -> &'static str {
    /* nested /* unsafe { core::mem::transmute(1.0_f64) } */ comment */
    let _msg = "unsafe HashMap HashSet .unwrap() .expect() panic! todo! #[allow(all)] 2.5";
    let _raw = r#"unsafe { x.iter().find(|v| *v == 1.0) } #[allow(clippy::all)]"#;
    let _ch = '{';
    let _range_sum: i64 = (0..10).sum();
    let _pair = (1_i64, 2_i64);
    let _first = _pair.0;
    "clean"
}
"##;
        let report = audit_emitted_rust0_pedantic(src, true);
        assert!(
            report.is_clean(),
            "unexpected violations: {:?}",
            report.violations
        );
        assert_eq!(report.score_bps, MAX_QUALITY_SCORE_BPS);
    }

    #[test]
    fn safety_and_determinism_rules_emit_exact_error_codes() {
        let bad = concat!(
            "#[allow(dead_code)]\n",
            "use std::collections::HashMap;\n",
            "#[must_use]\n",
            "pub fn bad(xs: &[i64]) -> i64 {\n",
            "    let _m: HashMap<i64, i64> = HashMap::new();\n",
            "    let _y = unsafe { core::mem::transmute::<i64, u64>(1) };\n",
            "    let _found = xs.iter()\n",
            "        .find(|x| **x == 1)\n",
            "        .unwrap();\n",
            "    todo!()\n",
            "}\n",
        );
        let report = audit_emitted_rust0_pedantic(bad, true);
        assert!(!report.is_clean());
        let codes = report.error_codes();
        assert!(codes.contains(ERR_RUST0_PEDANTIC_001));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_002));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_003));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_004));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_005));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_006));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_007));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_008));
    }

    #[test]
    fn delimiter_and_formatting_rules_catch_exact_violations() {
        let broken = concat!(
            "#![forbid(unsafe_code)]\n",
            "\n",
            "/// Doc comment followed by a blank line.\n",
            "\n",
            "#[must_use]\n",
            "pub fn broken() -> i64 {   \n",
            "\n",
            "\n",
            "\n",
            "    let x = (1 + 2];\n",
            "    x\n",
            "}\n",
        );
        let report = audit_emitted_rust0_pedantic(broken, true);
        let failed = report.failed_rules();
        assert!(failed.contains(&ClippyLintRule::BalancedDelimiters));
        assert!(failed.contains(&ClippyLintRule::ZeroTrailingWhitespace));
        assert!(failed.contains(&ClippyLintRule::NoTripleBlankLines));
        assert!(failed.contains(&ClippyLintRule::EmptyLineAfterDocComment));
    }

    #[test]
    fn pedantic_idiomatic_rules_catch_new_without_default_redundant_return_and_must_use() {
        let src = "\
#![forbid(unsafe_code)]

pub struct Counter {
    pub count: i64,
}

impl Counter {
    #[must_use]
    pub fn new() -> Self {
        Self { count: 0 }
    }
}

pub fn double_val(x: i64) -> i64 {
    return x * 2;
}
";
        let report = audit_emitted_rust0_pedantic(src, true);
        let failed = report.failed_rules();
        assert!(failed.contains(&ClippyLintRule::NewWithoutDefault));
        assert!(failed.contains(&ClippyLintRule::RedundantReturn));
        assert!(failed.contains(&ClippyLintRule::MissingMustUseOnPureFn));
        assert_eq!(report.rules_failed, 3);
    }

    #[test]
    fn zone_a_float_rule_respects_strict_flag() {
        let src = "\
#![forbid(unsafe_code)]

#[must_use]
pub fn ratio(x: f64) -> f64 {
    x * 0.5
}
";
        let strict_report = audit_emitted_rust0_pedantic(src, true);
        assert!(!strict_report.is_clean());
        assert!(
            strict_report
                .failed_rules()
                .contains(&ClippyLintRule::ZeroFloatInZoneA)
        );
        assert!(strict_report.error_codes().contains(ERR_RUST0_PEDANTIC_016));

        let relaxed_report = audit_emitted_rust0_pedantic(src, false);
        assert!(
            relaxed_report.is_clean(),
            "relaxed violations: {:?}",
            relaxed_report.violations
        );
        assert_eq!(relaxed_report.rules_evaluated, 17);
        assert_eq!(relaxed_report.score_bps, MAX_QUALITY_SCORE_BPS);
    }

    #[test]
    fn deterministic_fixed_seed_hash_map_passes_while_random_state_fails() {
        let clean_det = r#"#![forbid(unsafe_code)]

use std::collections::HashMap;

/// Looks up using fixed-seed O(1) map when ordering is not required.
#[must_use]
pub fn build_seeded<S: core::hash::BuildHasher>(hasher: S) -> HashMap<u64, i64, S> {
    HashMap::with_hasher(hasher)
}

/// Uses canonical DetHashMap alias.
#[must_use]
pub fn lookup_det(m: &DetHashMap<u64, i64>, k: u64) -> i64 {
    m.get(&k).copied().unwrap_or(0)
}
"#;
        let report = audit_emitted_rust0_pedantic(clean_det, true);
        assert!(report.is_clean(), "violations: {:?}", report.violations);

        let bad_hasher = r#"#![forbid(unsafe_code)]

use std::collections::hash_map::{DefaultHasher, RandomState};

#[must_use]
pub fn bad_seed() -> u64 {
    let _s = RandomState::new();
    let _h = DefaultHasher::new();
    0
}
"#;
        let bad_report = audit_emitted_rust0_pedantic(bad_hasher, true);
        assert!(
            bad_report
                .failed_rules()
                .contains(&ClippyLintRule::ZeroNonDetHash)
        );
        assert!(bad_report.error_codes().contains(ERR_RUST0_PEDANTIC_007));
    }

    #[test]
    fn blind_cacheline_align_and_blanket_inline_emit_exact_error_codes() {
        let bad = concat!(
            "#![forbid(unsafe_code)]
",
            "#[repr(C)]
",
            "#[repr(align(64))]
",
            "pub struct PaddedState { pub x: u64 }
",
            "#[must_use]
",
            "#[inline(always)]
",
            "pub fn hot(x: u64) -> u64 { x }
",
            "#[must_use]
",
            "#[inline]
",
            "pub fn warm(x: u64) -> u64 { x }
",
        );
        let report = audit_emitted_rust0_pedantic(bad, true);
        let failed = report.failed_rules();
        let codes = report.error_codes();
        assert!(failed.contains(&ClippyLintRule::NoBlindCacheLineAlign));
        assert!(failed.contains(&ClippyLintRule::NoBlanketInline));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_017));
        assert!(codes.contains(ERR_RUST0_PEDANTIC_018));
    }

    #[test]
    fn autofix_mechanically_fixes_all_supported_issues_and_is_idempotent() {
        let messy = concat!(
            "#![forbid(unsafe_code)]   \r\n",
            "\r\n",
            "\r\n",
            "\r\n",
            "/// Computes sum of positive items.\r\n",
            "\r\n",
            "#[must_use]\r\n",
            "pub fn sum_pos(xs: &[i64]) -> i64 {\t\r\n",
            "    if xs.is_empty() {\r\n",
            "        return 0;\r\n",
            "    }\r\n",
            "    let total: i64 = xs.iter().copied().collect::<Vec<_>>().into_iter().sum();\r\n",
            "    return total;\r\n",
            "}\r\n",
        );

        let first = autofix_emitted_rust0_pedantic(messy);
        assert!(first.changed);
        assert!(first.trailing_whitespace_fixed >= 2);
        assert_eq!(first.triple_blank_lines_collapsed, 1);
        assert_eq!(first.doc_comment_gaps_removed, 1);
        assert_eq!(first.redundant_returns_rewritten, 1);
        assert_eq!(first.redundant_collect_into_iter_removed, 1);
        assert!(first.fixed_source.contains("return 0;"));
        assert!(!first.fixed_source.contains("return total;"));
        assert!(
            !first
                .fixed_source
                .contains(".collect::<Vec<_>>().into_iter()")
        );
        assert!(!first.fixed_source.contains('\r'));

        // Idempotence check: second pass must be a strict no-op.
        let second = autofix_emitted_rust0_pedantic(&first.fixed_source);
        assert!(!second.changed);
        assert_eq!(second.total_fixes, 0);
        assert_eq!(second.fixed_source, first.fixed_source);

        // Post-fix audit must pass 100% cleanly.
        let report = audit_emitted_rust0_pedantic(&first.fixed_source, true);
        assert!(report.is_clean(), "violations: {:?}", report.violations);
        assert_eq!(report.score_bps, MAX_QUALITY_SCORE_BPS);
    }

    #[test]
    fn autofix_and_audit_combined_pipeline_converges_cleanly() {
        let raw = concat!(
            "#![forbid(unsafe_code)]   \n",
            "\n",
            "\n",
            "\n",
            "/// Doubles an integer.\n",
            "\n",
            "#[must_use]\n",
            "pub fn double_i64(x: i64) -> i64 {\n",
            "    return x + x;\n",
            "}\n",
        );
        let (fix, report) = autofix_and_audit_rust0_pedantic(raw, true);
        assert!(fix.changed);
        assert!(report.is_clean(), "violations: {:?}", report.violations);
        assert_eq!(report.score_bps, MAX_QUALITY_SCORE_BPS);
    }

    #[test]
    fn unterminated_block_comment_and_string_trigger_balanced_delimiters() {
        let bad_comment = "#![forbid(unsafe_code)]\n/* unclosed comment\n";
        let r1 = audit_emitted_rust0_pedantic(bad_comment, true);
        assert!(
            r1.failed_rules()
                .contains(&ClippyLintRule::BalancedDelimiters)
        );

        let bad_string = "#![forbid(unsafe_code)]\npub const S: &str = \"unclosed;\n";
        let r2 = audit_emitted_rust0_pedantic(bad_string, true);
        assert!(
            r2.failed_rules()
                .contains(&ClippyLintRule::BalancedDelimiters)
        );
    }
}
