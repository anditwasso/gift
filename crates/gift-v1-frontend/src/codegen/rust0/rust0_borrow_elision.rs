// SPDX-License-Identifier: MPL-2.0
// @spec(RUST0-MASTERPIECE-BORROW-ELISION)
//! Wave Omega-Rust Track 1: Zero-Copy Borrow Elision & Idiomatic Slice Signature Optimizer.
//!
//! Analyzes emitted Rust-0 function bodies and parameter signatures to:
//!
//!   Classify parameter usage into [`ParamUsageMode::ReadOnly`],
//!    [`ParamUsageMode::MutatedInPlace`], or [`ParamUsageMode::MovedOrReturned`];
//!
//!   Rewrite owned parameter types into zero-copy idiomatic Rust 2024 signatures
//!    (`String` -> `&str`, `Vec<T>` -> `&[T]` / `&mut [T]` / `&mut Vec<T>`,
//!    non-`Copy` records -> `&Record` / `&mut Record`, and `Copy` values kept by value);
//!
//!   Elide redundant `.clone()` calls on `Copy` and read-only expressions while
//!    preserving comments and string/char literals byte-for-byte.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// How a function parameter is used inside a Rust-0 function body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParamUsageMode {
    /// Parameter is only read (field access, indexing, shared borrows, `&self` methods,
    /// comparisons, formatting/assertion macros, or unused).
    ReadOnly,
    /// Parameter is mutated in place (`&mut`, field/index assignment, compound assignment,
    /// or `&mut self` methods) without being moved out or returned by value.
    MutatedInPlace,
    /// Parameter is moved out, consumed by value, or returned from the function.
    MovedOrReturned,
}

impl ParamUsageMode {
    /// Returns `true` when the parameter is strictly read-only.
    #[must_use]
    pub const fn is_read_only(self) -> bool {
        matches!(self, Self::ReadOnly)
    }

    /// Returns `true` when the parameter is mutated in place.
    #[must_use]
    pub const fn is_mutated(self) -> bool {
        matches!(self, Self::MutatedInPlace)
    }

    /// Returns `true` when the parameter is moved or returned by value.
    #[must_use]
    pub const fn is_moved(self) -> bool {
        matches!(self, Self::MovedOrReturned)
    }

    /// Lattice join: `MovedOrReturned > MutatedInPlace > ReadOnly`.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::MovedOrReturned, _) | (_, Self::MovedOrReturned) => Self::MovedOrReturned,
            (Self::MutatedInPlace, _) | (_, Self::MutatedInPlace) => Self::MutatedInPlace,
            (Self::ReadOnly, Self::ReadOnly) => Self::ReadOnly,
        }
    }
}

/// Distinguishes slice-compatible in-place mutations from structural `Vec<T>` resizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VecMutationKind {
    /// Only element-level or in-place slice operations (`v[i] = x`, `v.sort()`, `v.reverse()`).
    SliceElementOnly,
    /// Structural length/capacity mutations (`push`, `pop`, `clear`, `extend`, `resize`, etc.)
    /// or passing `&mut v` to another function.
    StructuralResize,
}

/// Policy governing gated `Cow<'_, str>` synthesis (D2 `GATED_MECHANIZE`).
///
/// Blanket `Cow<'_, str>` synthesis is forbidden: synthesis is permitted only when
/// static analysis proves sufficient unmodified read-fast-paths alongside a strictly
/// bounded rare-mutation path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CowGatePolicy {
    /// Minimum number of statically proven unmodified read-fast-path return sites
    /// required before `Cow<'_, str>` synthesis is eligible.
    pub min_read_fast_paths: usize,
    /// Maximum number of rare guarded mutation/allocation paths permitted.
    pub max_rare_mutation_paths: usize,
    /// When `true`, any unconditional mutation/allocation before a read-fast-path
    /// early return forbids `Cow<'_, str>` synthesis.
    pub forbid_unconditional_mutation: bool,
}

impl Default for CowGatePolicy {
    fn default() -> Self {
        Self {
            min_read_fast_paths: 2,
            max_rare_mutation_paths: 1,
            forbid_unconditional_mutation: true,
        }
    }
}

/// Static eligibility decision for gated `Cow<'_, str>` synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CowSynthesisDecision {
    /// Parameter is strictly read-only with zero mutation paths; keep `&str`.
    KeepBorrowedStr,
    /// Mutation is unconditional, exceeds the rare-mutation threshold, or lacks
    /// sufficient read-fast-paths; keep owned `String` (never blanket `Cow`).
    KeepOwnedString,
    /// Static analysis proved read-fast-paths and a bounded rare-mutation path;
    /// eligible for `Cow<'_, str>` synthesis.
    SynthesizeCowStr {
        read_fast_paths: usize,
        rare_mutation_paths: usize,
    },
}

/// Result of optimizing a single function parameter signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizedParam {
    /// Original parameter identifier.
    pub name: String,
    /// Original Rust type annotation (trimmed).
    pub original_ty: String,
    /// Optimized idiomatic Rust type annotation.
    pub optimized_ty: String,
    /// Classified parameter usage mode.
    pub usage: ParamUsageMode,
    /// Whether the type annotation was rewritten from `original_ty`.
    pub was_rewritten: bool,
    /// Whether the parameter is a `Copy` value passed by value with zero pointer indirection.
    pub pass_by_value_copy: bool,
    /// Whether the parameter binding needs a `mut` prefix (e.g., `mut x: i64`).
    pub needs_mut_binding: bool,
}

impl OptimizedParam {
    /// Renders the parameter in canonical Rust syntax (`name: Ty` or `mut name: Ty`).
    #[must_use]
    pub fn render(&self) -> String {
        if self.needs_mut_binding {
            format!("mut {}: {}", self.name, self.optimized_ty)
        } else {
            format!("{}: {}", self.name, self.optimized_ty)
        }
    }
}

/// Record of a single function parameter signature rewrite applied during source optimization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureRewrite {
    /// Enclosing function name.
    pub fn_name: String,
    /// Parameter identifier.
    pub param_name: String,
    /// Original parameter type.
    pub original_ty: String,
    /// Rewritten idiomatic parameter type.
    pub optimized_ty: String,
    /// Detected usage mode that justified the rewrite.
    pub usage: ParamUsageMode,
}

/// Deterministic report returned by [`elide_redundant_clones_in_rust0`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorrowElisionReport {
    /// Rewritten Rust-0 source with redundant `.clone()` removed and idiomatic slice/str signatures.
    pub optimized_source: String,
    /// Total redundant `.clone()` calls elided across the module.
    pub clones_elided: usize,
    /// Total parameter signatures rewritten to idiomatic zero-copy borrows.
    pub signatures_optimized: usize,
    /// Total `Copy` parameters preserved by value with zero pointer indirection.
    pub copy_params_kept_by_value: usize,
    /// Ordered list of signature rewrites performed.
    pub rewrites: Vec<SignatureRewrite>,
    /// Deterministic per-function count of elided `.clone()` calls.
    pub per_function_clones_elided: BTreeMap<String, usize>,
}

// ============================================================================
// Lexical Segmentation (Comment & Literal Safe)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SegmentKind {
    Code,
    LineComment,
    BlockComment,
    StringLiteral,
    CharLiteral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SourceSegment {
    start: usize,
    end: usize,
    kind: SegmentKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Ident,
    Punct,
    Literal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CodeToken<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    kind: TokenKind,
}

/// Partitions `source` into contiguous, non-overlapping byte-range segments distinguishing
/// executable Rust code from comments and string/char literals.
fn segment_rust_source(source: &str) -> Vec<SourceSegment> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut segments: Vec<SourceSegment> = Vec::new();
    let mut i = 0usize;
    let mut code_start = 0usize;

    while i < len {
        // 1. Line comment: `// ... \n`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            if code_start < i {
                segments.push(SourceSegment {
                    start: code_start,
                    end: i,
                    kind: SegmentKind::Code,
                });
            }
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            segments.push(SourceSegment {
                start,
                end: i,
                kind: SegmentKind::LineComment,
            });
            code_start = i;
            continue;
        }

        // 2. Nested block comment: `/* ... */`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            if code_start < i {
                segments.push(SourceSegment {
                    start: code_start,
                    end: i,
                    kind: SegmentKind::Code,
                });
            }
            let start = i;
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            segments.push(SourceSegment {
                start,
                end: i,
                kind: SegmentKind::BlockComment,
            });
            code_start = i;
            continue;
        }

        // 3. Raw string literal: `r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`
        if let Some((raw_start, raw_end)) = try_scan_raw_string(bytes, i) {
            if code_start < raw_start {
                segments.push(SourceSegment {
                    start: code_start,
                    end: raw_start,
                    kind: SegmentKind::Code,
                });
            }
            segments.push(SourceSegment {
                start: raw_start,
                end: raw_end,
                kind: SegmentKind::StringLiteral,
            });
            i = raw_end;
            code_start = i;
            continue;
        }

        // 4. Byte/C string literal prefix (`b"`, `c"`) not preceded by identifier char
        if (bytes[i] == b'b' || bytes[i] == b'c')
            && i + 1 < len
            && bytes[i + 1] == b'"'
            && !is_preceded_by_ident(bytes, i)
        {
            if code_start < i {
                segments.push(SourceSegment {
                    start: code_start,
                    end: i,
                    kind: SegmentKind::Code,
                });
            }
            let start = i;
            let end = scan_quoted_string(bytes, i + 1);
            segments.push(SourceSegment {
                start,
                end,
                kind: SegmentKind::StringLiteral,
            });
            i = end;
            code_start = i;
            continue;
        }

        // 5. Normal string literal: `"..."`
        if bytes[i] == b'"' {
            if code_start < i {
                segments.push(SourceSegment {
                    start: code_start,
                    end: i,
                    kind: SegmentKind::Code,
                });
            }
            let start = i;
            let end = scan_quoted_string(bytes, i);
            segments.push(SourceSegment {
                start,
                end,
                kind: SegmentKind::StringLiteral,
            });
            i = end;
            code_start = i;
            continue;
        }

        // 6. Byte-char literal (`b'...'`)
        if bytes[i] == b'b'
            && i + 1 < len
            && bytes[i + 1] == b'\''
            && !is_preceded_by_ident(bytes, i)
            && let Some(end) = try_scan_char_literal(source, i + 1)
        {
            if code_start < i {
                segments.push(SourceSegment {
                    start: code_start,
                    end: i,
                    kind: SegmentKind::Code,
                });
            }
            segments.push(SourceSegment {
                start: i,
                end,
                kind: SegmentKind::CharLiteral,
            });
            i = end;
            code_start = i;
            continue;
        }

        // 7. Char literal (`'a'`, `'\n'`, `'\''`) vs lifetime (`'a`, `'static`)
        if bytes[i] == b'\''
            && let Some(end) = try_scan_char_literal(source, i)
        {
            if code_start < i {
                segments.push(SourceSegment {
                    start: code_start,
                    end: i,
                    kind: SegmentKind::Code,
                });
            }
            segments.push(SourceSegment {
                start: i,
                end,
                kind: SegmentKind::CharLiteral,
            });
            i = end;
            code_start = i;
            continue;
        }

        i += 1;
    }

    if code_start < len {
        segments.push(SourceSegment {
            start: code_start,
            end: len,
            kind: SegmentKind::Code,
        });
    }

    segments
}

fn is_preceded_by_ident(bytes: &[u8], idx: usize) -> bool {
    idx > 0 && is_ident_continue(bytes[idx - 1])
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn scan_quoted_string(bytes: &[u8], open_quote: usize) -> usize {
    let len = bytes.len();
    let mut i = open_quote + 1;
    while i < len {
        if bytes[i] == b'\\' {
            i = (i + 2).min(len);
        } else if bytes[i] == b'"' {
            return i + 1;
        } else {
            i += 1;
        }
    }
    len
}

fn try_scan_raw_string(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let len = bytes.len();
    if is_preceded_by_ident(bytes, start) {
        return None;
    }
    let mut i = start;
    if bytes[i] == b'b' || bytes[i] == b'c' {
        i += 1;
        if i >= len || bytes[i] != b'r' {
            return None;
        }
        i += 1;
    } else if bytes[i] == b'r' {
        i += 1;
    } else {
        return None;
    }

    let mut hashes = 0usize;
    while i < len && bytes[i] == b'#' {
        hashes += 1;
        i += 1;
    }
    if i >= len || bytes[i] != b'"' {
        return None;
    }
    i += 1;

    while i < len {
        if bytes[i] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && i + 1 + matched < len && bytes[i + 1 + matched] == b'#' {
                matched += 1;
            }
            if matched == hashes {
                return Some((start, i + 1 + hashes));
            }
        }
        i += 1;
    }
    Some((start, len))
}

fn try_scan_char_literal(source: &str, open_quote: usize) -> Option<usize> {
    let rest = &source[open_quote + 1..];
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    if first == '\\' {
        // Escaped character literal: `'\n'`, `'\''`, `'\x7f'`, `'\u{1234}'`
        let (_, esc) = chars.next()?;
        if esc == 'u' {
            for (rel_idx, ch) in chars {
                if ch == '\'' {
                    return Some(open_quote + 1 + rel_idx + 1);
                }
                if ch == '\n' {
                    return None;
                }
            }
            return None;
        }
        for (rel_idx, ch) in chars {
            if ch == '\'' {
                return Some(open_quote + 1 + rel_idx + 1);
            }
            if ch == '\n' {
                return None;
            }
        }
        None
    } else if first == '\'' || first == '\n' {
        None
    } else {
        let (rel_idx, second) = chars.next()?;
        if second == '\'' {
            Some(open_quote + 1 + rel_idx + 1)
        } else {
            None
        }
    }
}

/// Tokenizes only `SegmentKind::Code` spans of `source` into flat [`CodeToken`]s with
/// exact byte offsets into `source`.
fn tokenize_code(source: &str) -> Vec<CodeToken<'_>> {
    let segments = segment_rust_source(source);
    let bytes = source.as_bytes();
    let mut tokens: Vec<CodeToken<'_>> = Vec::new();

    for seg in segments {
        if seg.kind != SegmentKind::Code {
            continue;
        }
        let mut i = seg.start;
        while i < seg.end {
            let b = bytes[i];
            if b.is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if is_ident_start(b) {
                let start = i;
                i += 1;
                while i < seg.end && is_ident_continue(bytes[i]) {
                    i += 1;
                }
                tokens.push(CodeToken {
                    text: &source[start..i],
                    start,
                    end: i,
                    kind: TokenKind::Ident,
                });
                continue;
            }
            if b.is_ascii_digit() {
                let start = i;
                i += 1;
                while i < seg.end && (is_ident_continue(bytes[i])) {
                    i += 1;
                }
                tokens.push(CodeToken {
                    text: &source[start..i],
                    start,
                    end: i,
                    kind: TokenKind::Literal,
                });
                continue;
            }
            // Multi-character operators
            if i + 2 < seg.end {
                let tri = &source[i..i + 3];
                if matches!(tri, "<<=" | ">>=" | "..=") {
                    tokens.push(CodeToken {
                        text: tri,
                        start: i,
                        end: i + 3,
                        kind: TokenKind::Punct,
                    });
                    i += 3;
                    continue;
                }
            }
            if i + 1 < seg.end {
                let duo = &source[i..i + 2];
                if matches!(
                    duo,
                    "::" | "->"
                        | "=>"
                        | "=="
                        | "!="
                        | "<="
                        | ">="
                        | "+="
                        | "-="
                        | "*="
                        | "/="
                        | "%="
                        | "&="
                        | "|="
                        | "^="
                        | "&&"
                        | "||"
                        | "<<"
                        | ">>"
                        | ".."
                ) {
                    tokens.push(CodeToken {
                        text: duo,
                        start: i,
                        end: i + 2,
                        kind: TokenKind::Punct,
                    });
                    i += 2;
                    continue;
                }
            }
            let start = i;
            let ch_len = source[i..seg.end].chars().next().map_or(1, char::len_utf8);
            i += ch_len;
            tokens.push(CodeToken {
                text: &source[start..i],
                start,
                end: i,
                kind: TokenKind::Punct,
            });
        }
    }

    tokens
}

// ============================================================================
// Type Classification Helpers
// ============================================================================

/// Returns `true` if `rust_ty` is a `String` type (`String`, `std::string::String`, `alloc::string::String`).
#[must_use]
pub fn is_string_type(rust_ty: &str) -> bool {
    matches!(
        rust_ty.trim(),
        "String" | "std::string::String" | "alloc::string::String"
    )
}

/// Extracts the inner element type `T` from `Vec<T>` (including `std::vec::Vec<T>` and
/// `alloc::vec::Vec<T>`), properly balancing nested generic angle brackets.
#[must_use]
pub fn extract_vec_inner(rust_ty: &str) -> Option<&str> {
    let trimmed = rust_ty.trim();
    let rest = trimmed
        .strip_prefix("Vec<")
        .or_else(|| trimmed.strip_prefix("std::vec::Vec<"))
        .or_else(|| trimmed.strip_prefix("alloc::vec::Vec<"))?;

    let mut depth = 1usize;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    if idx + 1 == rest.len() {
                        let inner = rest[..idx].trim();
                        if !inner.is_empty() {
                            return Some(inner);
                        }
                    }
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

/// Returns `true` if `rust_ty` is a byte vector (`Vec<u8>`, `std::vec::Vec<u8>`,
/// `alloc::vec::Vec<u8>`), eligible for zero-copy `&[u8]` / `&mut [u8]` lowering.
#[must_use]
pub fn is_bytes_vec_type(rust_ty: &str) -> bool {
    matches!(extract_vec_inner(rust_ty), Some("u8"))
}

/// Returns `true` if `rust_ty` is a `Copy` type: Rust integer/bool/char/unit primitives,
/// `NonZero*` types, shared references `&T`, user-registered `copy_types`, or recursive
/// `Copy` composites (`(A, B)`, `[T; N]`, `Option<T>`, `Result<T, E>`).
#[must_use]
pub fn is_copy_type(rust_ty: &str, copy_types: &BTreeSet<String>) -> bool {
    let trimmed = rust_ty.trim();
    if trimmed.is_empty() {
        return false;
    }

    // Shared references are always Copy; `&mut T` is never Copy.
    if trimmed.starts_with('&') {
        return !trimmed.starts_with("&mut ") && !trimmed.starts_with("&mut\t");
    }

    if is_builtin_copy_primitive(trimmed) {
        return true;
    }

    if copy_types.contains(trimmed) {
        return true;
    }

    // Also match unqualified tail segment for path-qualified Copy structs (e.g., `crate::Point`).
    if let Some((_, tail)) = trimmed.rsplit_once("::")
        && (is_builtin_copy_primitive(tail) || copy_types.contains(tail))
    {
        return true;
    }

    // Tuple `(A, B, ...)`
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = trimmed[1..trimmed.len() - 1].trim();
        if inner.is_empty() {
            return true;
        }
        let parts = split_top_level(inner, ',');
        return !parts.is_empty()
            && parts
                .iter()
                .all(|part| part.trim().is_empty() || is_copy_type(part, copy_types));
    }

    // Fixed-size array `[T; N]`
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let parts = split_top_level(inner, ';');
        if parts.len() == 2 {
            return is_copy_type(parts[0], copy_types);
        }
        return false;
    }

    // `Option<T>`
    if let Some(inner) = strip_generic_wrapper(trimmed, "Option")
        .or_else(|| strip_generic_wrapper(trimmed, "std::option::Option"))
        .or_else(|| strip_generic_wrapper(trimmed, "core::option::Option"))
    {
        return is_copy_type(inner, copy_types);
    }

    // `Result<T, E>`
    if let Some(inner) = strip_generic_wrapper(trimmed, "Result")
        .or_else(|| strip_generic_wrapper(trimmed, "std::result::Result"))
        .or_else(|| strip_generic_wrapper(trimmed, "core::result::Result"))
    {
        let parts = split_top_level(inner, ',');
        if parts.len() == 2 {
            return is_copy_type(parts[0], copy_types) && is_copy_type(parts[1], copy_types);
        }
    }

    false
}

fn is_builtin_copy_primitive(ty: &str) -> bool {
    matches!(
        ty,
        "()" | "bool"
            | "char"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "NonZeroU8"
            | "NonZeroU16"
            | "NonZeroU32"
            | "NonZeroU64"
            | "NonZeroU128"
            | "NonZeroUsize"
            | "NonZeroI8"
            | "NonZeroI16"
            | "NonZeroI32"
            | "NonZeroI64"
            | "NonZeroI128"
            | "NonZeroIsize"
    )
}

fn strip_generic_wrapper<'a>(ty: &'a str, wrapper: &str) -> Option<&'a str> {
    let rest = ty.strip_prefix(wrapper)?.strip_prefix('<')?;
    let mut depth = 1usize;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    if idx + 1 == rest.len() {
                        return Some(rest[..idx].trim());
                    }
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level(text: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut start = 0usize;

    for (idx, ch) in text.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            c if c == delimiter && angle == 0 && paren == 0 && bracket == 0 && brace == 0 => {
                parts.push(text[start..idx].trim());
                start = idx + c.len_utf8();
            }
            _ => {}
        }
    }
    if start <= text.len() {
        let tail = text[start..].trim();
        if !tail.is_empty() || !parts.is_empty() {
            parts.push(tail);
        }
    }
    parts
}

// ============================================================================
// 1. Parameter Usage Analysis
// ============================================================================

/// Analyzes `fn_body` to determine how `param_name` is used:
///
///   [`ParamUsageMode::ReadOnly`]: only read, borrowed immutably, or unused.
///
///   [`ParamUsageMode::MutatedInPlace`]: mutated via `&mut`, assignment, or `&mut self` methods.
///
///   [`ParamUsageMode::MovedOrReturned`]: moved out, consumed by value, or returned.
///
/// Comments and string/char literals are ignored so mentions inside docs or strings
/// never cause false positives.
#[must_use]
pub fn analyze_param_usage(fn_body: &str, param_name: &str) -> ParamUsageMode {
    if param_name.is_empty() {
        return ParamUsageMode::ReadOnly;
    }

    let tokens = tokenize_code(fn_body);
    if tokens.is_empty() {
        return ParamUsageMode::ReadOnly;
    }

    let mut mode = ParamUsageMode::ReadOnly;
    let mut i = 0usize;
    let len = tokens.len();

    while i < len {
        let tok = tokens[i];
        if tok.kind != TokenKind::Ident || tok.text != param_name {
            i += 1;
            continue;
        }

        // Skip field accesses (`other.param_name`) and path segments (`Foo::param_name`).
        if i > 0 && matches!(tokens[i - 1].text, "." | "::") {
            i += 1;
            continue;
        }

        // Skip struct literal field key (`Foo { param_name: expr }`), but NOT shorthand
        // (`Foo { param_name }` or `Foo { param_name, ... }`).
        if is_struct_field_key(&tokens, i) {
            i += 1;
            continue;
        }

        // Skip binding introduction (`let param_name = ...` or `let mut param_name = ...`).
        if is_let_binding_lhs(&tokens, i) {
            i += 1;
            continue;
        }

        let occurrence_mode = classify_occurrence(&tokens, i);
        mode = mode.join(occurrence_mode);
        if mode.is_moved() {
            return ParamUsageMode::MovedOrReturned;
        }
        i += 1;
    }

    mode
}

/// Propagates interprocedural parameter usage modes across a module call graph to a
/// monotone fixed point using [`ParamUsageMode::join`] (`ReadOnly < MutatedInPlace < MovedOrReturned`).
///
/// Each entry `(caller_fn, caller_param_idx) -> [(callee_fn, callee_param_idx), ...]` in
/// `call_edges` records that the caller's parameter flows into the listed callee parameter(s).
/// Whenever a callee's parameter mode increases, every upstream caller parameter is monotonically
/// joined and re-queued via a deterministic `VecDeque` worklist. Because the [`ParamUsageMode`]
/// lattice has height 3, each edge is relaxed at most 3 times (`O(V + E)` worst-case time).
#[must_use]
pub fn propagate_param_usage_fixpoint(
    call_edges: &BTreeMap<(String, usize), Vec<(String, usize)>>,
    local_modes: &BTreeMap<(String, usize), ParamUsageMode>,
) -> BTreeMap<(String, usize), ParamUsageMode> {
    let mut modes: BTreeMap<(String, usize), ParamUsageMode> = local_modes.clone();
    let mut reverse_edges: BTreeMap<(String, usize), BTreeSet<(String, usize)>> = BTreeMap::new();

    for (caller_param, callees) in call_edges {
        modes
            .entry(caller_param.clone())
            .or_insert(ParamUsageMode::ReadOnly);
        for callee_param in callees {
            modes
                .entry(callee_param.clone())
                .or_insert(ParamUsageMode::ReadOnly);
            reverse_edges
                .entry(callee_param.clone())
                .or_default()
                .insert(caller_param.clone());
        }
    }

    let mut queue: VecDeque<(String, usize)> = modes.keys().cloned().collect();
    let mut in_queue: BTreeSet<(String, usize)> = modes.keys().cloned().collect();

    while let Some(callee_param) = queue.pop_front() {
        in_queue.remove(&callee_param);
        let callee_mode = modes
            .get(&callee_param)
            .copied()
            .unwrap_or(ParamUsageMode::ReadOnly);
        if let Some(callers) = reverse_edges.get(&callee_param) {
            for caller_param in callers {
                if let Some(caller_mode) = modes.get_mut(caller_param) {
                    let joined = caller_mode.join(callee_mode);
                    if joined != *caller_mode {
                        *caller_mode = joined;
                        if in_queue.insert(caller_param.clone()) {
                            queue.push_back(caller_param.clone());
                        }
                    }
                }
            }
        }
    }

    modes
}

/// Classifies whether an in-place mutation of a `Vec<T>` parameter only mutates slice
/// elements (`&mut [T]`) or performs structural resizes (`&mut Vec<T>`).
#[must_use]
pub fn classify_vec_mutation(fn_body: &str, param_name: &str) -> VecMutationKind {
    let tokens = tokenize_code(fn_body);
    let len = tokens.len();

    for i in 0..len {
        if tokens[i].kind != TokenKind::Ident || tokens[i].text != param_name {
            continue;
        }
        if i > 0 && matches!(tokens[i - 1].text, "." | "::") {
            continue;
        }
        if is_struct_field_key(&tokens, i) || is_let_binding_lhs(&tokens, i) {
            continue;
        }

        // Passing `&mut param` directly to another function may resize it.
        if i >= 2 && tokens[i - 2].text == "&" && tokens[i - 1].text == "mut" {
            // Unless immediately indexed (`&mut param[i]`).
            if i + 1 >= len || tokens[i + 1].text != "[" {
                return VecMutationKind::StructuralResize;
            }
        }

        // Direct method call on `param`
        if i + 2 < len && tokens[i + 1].text == "." && tokens[i + 2].kind == TokenKind::Ident {
            let method = tokens[i + 2].text;
            if is_vec_structural_mut_method(method) {
                return VecMutationKind::StructuralResize;
            }
        }

        // Reassignment `param = ...`
        if i + 1 < len && tokens[i + 1].text == "=" {
            return VecMutationKind::StructuralResize;
        }
    }

    VecMutationKind::SliceElementOnly
}

/// Statically analyzes `fn_body` to determine whether a `String`/`&str` parameter
/// in a `String`-returning function satisfies the gated `Cow<'_, str>` threshold
/// (read-fast-path + rare guarded mutation, never blanket).
#[must_use]
pub fn analyze_cow_str_eligibility(
    fn_body: &str,
    param_name: &str,
    return_ty: &str,
    policy: &CowGatePolicy,
) -> CowSynthesisDecision {
    if param_name.is_empty() {
        return CowSynthesisDecision::KeepBorrowedStr;
    }

    if !is_string_type(return_ty) {
        return if analyze_param_usage(fn_body, param_name).is_read_only() {
            CowSynthesisDecision::KeepBorrowedStr
        } else {
            CowSynthesisDecision::KeepOwnedString
        };
    }

    let tokens = tokenize_code(fn_body);
    if tokens.is_empty() {
        return CowSynthesisDecision::KeepBorrowedStr;
    }

    let len = tokens.len();
    let mut brace_stack: Vec<bool> = Vec::new();
    let mut guard_depth: usize = 0;
    let mut pending_guard_brace = false;
    let mut read_fast_paths: usize = 0;
    let mut early_return_read_fast_paths: usize = 0;
    let mut rare_mutation_paths: usize = 0;
    let mut has_unconditional_mutation = false;

    let mut i = 0usize;
    while i < len {
        let tok = tokens[i];

        if tok.kind == TokenKind::Ident && matches!(tok.text, "if" | "else" | "match") {
            pending_guard_brace = true;
            i += 1;
            continue;
        }
        if tok.text == "=>" {
            pending_guard_brace = true;
            i += 1;
            continue;
        }
        if tok.text == "{" {
            let is_guard = pending_guard_brace;
            pending_guard_brace = false;
            brace_stack.push(is_guard);
            if is_guard {
                guard_depth += 1;
            }
            i += 1;
            continue;
        }
        if tok.text == "}" {
            pending_guard_brace = false;
            if let Some(was_guard) = brace_stack.pop()
                && was_guard
            {
                guard_depth = guard_depth.saturating_sub(1);
            }
            i += 1;
            continue;
        }

        // 1. Explicit `return <unmodified param>;` read-fast-path
        if tok.kind == TokenKind::Ident
            && tok.text == "return"
            && let Some(next_i) = match_unmodified_str_return(&tokens, i + 1, param_name)
        {
            read_fast_paths += 1;
            early_return_read_fast_paths += 1;
            i = next_i;
            continue;
        }

        // 2. Tail expression inside a guarded block `{ ... <unmodified param> }`
        if guard_depth > 0
            && (i == 0 || matches!(tokens[i - 1].text, "{" | ";" | "=>"))
            && let Some(next_i) = match_unmodified_str_return(&tokens, i, param_name)
            && (next_i >= len || matches!(tokens[next_i].text, "}" | ","))
        {
            read_fast_paths += 1;
            i = next_i;
            continue;
        }

        // 3. Mutation or allocating string transformation on `param_name`
        if tok.kind == TokenKind::Ident
            && tok.text == param_name
            && (i == 0 || !matches!(tokens[i - 1].text, "." | "::"))
            && !is_struct_field_key(&tokens, i)
            && !is_let_binding_lhs(&tokens, i)
        {
            let mut is_mut_or_alloc = false;
            let chain_end = skip_access_chain(&tokens, i);
            if chain_end < len && is_assignment_op(tokens[chain_end].text) {
                is_mut_or_alloc = true;
            } else if i + 3 < len
                && tokens[i + 1].text == "."
                && tokens[i + 2].kind == TokenKind::Ident
                && (tokens[i + 3].text == "(" || tokens[i + 3].text == "::")
            {
                let method = tokens[i + 2].text;
                if is_mutating_method(method) || is_allocating_str_transform(method) {
                    is_mut_or_alloc = true;
                }
            } else if i >= 2 && tokens[i - 2].text == "&" && tokens[i - 1].text == "mut" {
                is_mut_or_alloc = true;
            }

            if is_mut_or_alloc {
                if guard_depth > 0 || early_return_read_fast_paths > 0 {
                    rare_mutation_paths += 1;
                } else {
                    has_unconditional_mutation = true;
                }
            }
        }

        i += 1;
    }

    if policy.forbid_unconditional_mutation && has_unconditional_mutation {
        return CowSynthesisDecision::KeepOwnedString;
    }
    if rare_mutation_paths == 0 {
        return if has_unconditional_mutation {
            CowSynthesisDecision::KeepOwnedString
        } else {
            CowSynthesisDecision::KeepBorrowedStr
        };
    }
    if read_fast_paths >= policy.min_read_fast_paths
        && rare_mutation_paths <= policy.max_rare_mutation_paths
    {
        CowSynthesisDecision::SynthesizeCowStr {
            read_fast_paths,
            rare_mutation_paths,
        }
    } else {
        CowSynthesisDecision::KeepOwnedString
    }
}

/// Matches an unmodified return expression of `param_name`:
/// `param`, `param.to_owned()`, `param.to_string()`, `param.clone()`,
/// `String::from(param)`, or `Cow::Borrowed(param)`.
/// Returns the token index immediately after the expression (skipping optional `;`).
fn match_unmodified_str_return(
    tokens: &[CodeToken<'_>],
    start: usize,
    param_name: &str,
) -> Option<usize> {
    let len = tokens.len();
    if start >= len {
        return None;
    }

    // `String::from(param)` or `Cow::Borrowed(param)`
    if start + 5 < len
        && tokens[start].kind == TokenKind::Ident
        && matches!(tokens[start].text, "String" | "Cow")
        && tokens[start + 1].text == "::"
        && tokens[start + 2].kind == TokenKind::Ident
        && matches!(tokens[start + 2].text, "from" | "Borrowed")
        && tokens[start + 3].text == "("
        && tokens[start + 4].kind == TokenKind::Ident
        && tokens[start + 4].text == param_name
        && tokens[start + 5].text == ")"
    {
        let end = start + 6;
        if end >= len || matches!(tokens[end].text, ";" | "}" | ",") {
            return Some(if end < len && tokens[end].text == ";" {
                end + 1
            } else {
                end
            });
        }
        return None;
    }

    if tokens[start].kind != TokenKind::Ident || tokens[start].text != param_name {
        return None;
    }

    // `param.to_owned()` / `param.to_string()` / `param.clone()`
    if start + 4 < len
        && tokens[start + 1].text == "."
        && tokens[start + 2].kind == TokenKind::Ident
        && matches!(tokens[start + 2].text, "to_owned" | "to_string" | "clone")
        && tokens[start + 3].text == "("
        && tokens[start + 4].text == ")"
    {
        let end = start + 5;
        if end >= len || matches!(tokens[end].text, ";" | "}" | ",") {
            return Some(if end < len && tokens[end].text == ";" {
                end + 1
            } else {
                end
            });
        }
        return None;
    }

    // Bare `param`
    let end = start + 1;
    if end >= len || matches!(tokens[end].text, ";" | "}" | ",") {
        return Some(if end < len && tokens[end].text == ";" {
            end + 1
        } else {
            end
        });
    }

    None
}

fn is_allocating_str_transform(method: &str) -> bool {
    matches!(
        method,
        "replace"
            | "replacen"
            | "to_uppercase"
            | "to_lowercase"
            | "to_ascii_uppercase"
            | "to_ascii_lowercase"
            | "repeat"
            | "insert_str"
    )
}

fn has_direct_param_reassignment(fn_body: &str, param_name: &str) -> bool {
    let tokens = tokenize_code(fn_body);
    let len = tokens.len();
    for i in 0..len {
        if tokens[i].kind != TokenKind::Ident || tokens[i].text != param_name {
            continue;
        }
        if i > 0 && matches!(tokens[i - 1].text, "." | "::") {
            continue;
        }
        if is_struct_field_key(&tokens, i) || is_let_binding_lhs(&tokens, i) {
            continue;
        }
        if i + 1 < len && is_assignment_op(tokens[i + 1].text) {
            return true;
        }
    }
    false
}

fn is_struct_field_key(tokens: &[CodeToken<'_>], idx: usize) -> bool {
    if idx + 1 >= tokens.len() || tokens[idx + 1].text != ":" {
        return false;
    }
    // Check preceding token: `{` or `,` indicates struct literal field label.
    if idx == 0 {
        return false;
    }
    matches!(tokens[idx - 1].text, "{" | ",")
}

fn is_let_binding_lhs(tokens: &[CodeToken<'_>], idx: usize) -> bool {
    if idx >= 1 && tokens[idx - 1].text == "let" {
        return true;
    }
    if idx >= 2 && tokens[idx - 2].text == "let" && tokens[idx - 1].text == "mut" {
        return true;
    }
    false
}

fn classify_occurrence(tokens: &[CodeToken<'_>], idx: usize) -> ParamUsageMode {
    let len = tokens.len();

    // 1. Explicit borrow prefix: `&param` or `&mut param`
    if idx >= 2 && tokens[idx - 2].text == "&" && tokens[idx - 1].text == "mut" {
        return ParamUsageMode::MutatedInPlace;
    }
    if idx >= 1 && tokens[idx - 1].text == "&" {
        return ParamUsageMode::ReadOnly;
    }

    // 2. `for x in param` consumes `param` via `IntoIterator`.
    if idx >= 1 && tokens[idx - 1].text == "in" {
        let after = skip_access_chain(tokens, idx);
        if after == idx + 1 {
            return ParamUsageMode::MovedOrReturned;
        }
    }

    // 3. Direct assignment or compound assignment to `param`, `param.field`, or `param[idx]`
    let chain_end = skip_access_chain(tokens, idx);
    if chain_end < len && is_assignment_op(tokens[chain_end].text) {
        return ParamUsageMode::MutatedInPlace;
    }

    // 4. Method call directly on `param`: `param.<method>(...)`
    if idx + 2 < len && tokens[idx + 1].text == "." && tokens[idx + 2].kind == TokenKind::Ident {
        let method = tokens[idx + 2].text;
        let has_call_parens =
            idx + 3 < len && (tokens[idx + 3].text == "(" || tokens[idx + 3].text == "::");
        if has_call_parens {
            if is_consuming_method(method) {
                return ParamUsageMode::MovedOrReturned;
            }
            if is_mutating_method(method) {
                return ParamUsageMode::MutatedInPlace;
            }
            return ParamUsageMode::ReadOnly;
        }
        // Field read (`param.field`) — check if it is later mutated or moved
        if chain_end < len && is_assignment_op(tokens[chain_end].text) {
            return ParamUsageMode::MutatedInPlace;
        }
        return ParamUsageMode::ReadOnly;
    }

    // 5. Indexing `param[i]` (already checked assignment above, so read-only indexing)
    if idx + 1 < len && tokens[idx + 1].text == "[" {
        return ParamUsageMode::ReadOnly;
    }

    // 6. Binary comparison or arithmetic operator directly adjacent -> ReadOnly
    if idx + 1 < len && is_read_only_binary_op(tokens[idx + 1].text) {
        return ParamUsageMode::ReadOnly;
    }
    if idx > 0 && is_read_only_binary_op(tokens[idx - 1].text) {
        return ParamUsageMode::ReadOnly;
    }

    // 7. Inside a known read-only macro invocation (`format!`, `println!`, `assert_eq!`, etc.)
    if is_inside_read_only_macro(tokens, idx) {
        return ParamUsageMode::ReadOnly;
    }

    // 8. Explicit `return param`
    if idx >= 1 && tokens[idx - 1].text == "return" {
        return ParamUsageMode::MovedOrReturned;
    }

    // 9. Tail expression or standalone value moved into binding/call/constructor:
    //    - `let y = param;`
    //    - `foo(param)` / `Some(param)` / `Ok(param)`
    //    - `Foo { field: param }` / `Foo { param }`
    //    - tail expression `{ ... param }`
    if idx == len - 1 || matches!(tokens[idx + 1].text, ";" | "," | ")" | "}" | "]") {
        // Standalone statement `param;` is a move/drop only if preceded by `=`/`return`/`(`/`,`/`{`/`[`
        if idx == 0 {
            return ParamUsageMode::MovedOrReturned;
        }
        let prev = tokens[idx - 1].text;
        if matches!(
            prev,
            "=" | "return" | "(" | "," | "{" | "[" | ":" | "=>" | ";" | "else"
        ) {
            return ParamUsageMode::MovedOrReturned;
        }
    }

    ParamUsageMode::ReadOnly
}

fn skip_access_chain(tokens: &[CodeToken<'_>], start: usize) -> usize {
    let mut i = start + 1;
    let len = tokens.len();
    while i < len {
        if tokens[i].text == "." && i + 1 < len {
            // Stop before a method call `.method(`
            if i + 2 < len && (tokens[i + 2].text == "(" || tokens[i + 2].text == "::") {
                break;
            }
            i += 2;
        } else if tokens[i].text == "[" {
            let mut depth = 1usize;
            i += 1;
            while i < len && depth > 0 {
                if tokens[i].text == "[" {
                    depth += 1;
                } else if tokens[i].text == "]" {
                    depth -= 1;
                }
                i += 1;
            }
        } else {
            break;
        }
    }
    i
}

fn is_assignment_op(op: &str) -> bool {
    matches!(
        op,
        "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
    )
}

fn is_read_only_binary_op(op: &str) -> bool {
    matches!(
        op,
        "==" | "!=" | "<" | ">" | "<=" | ">=" | "+" | "-" | "*" | "/" | "%" | "&&" | "||"
    )
}

fn is_consuming_method(method: &str) -> bool {
    matches!(
        method,
        "into"
            | "into_iter"
            | "into_bytes"
            | "into_boxed_slice"
            | "into_boxed_str"
            | "into_inner"
            | "into_string"
            | "into_vec"
            | "unwrap"
            | "unwrap_or"
            | "unwrap_or_else"
            | "unwrap_or_default"
            | "map"
            | "and_then"
    )
}

fn is_vec_structural_mut_method(method: &str) -> bool {
    matches!(
        method,
        "push"
            | "pop"
            | "insert"
            | "remove"
            | "swap_remove"
            | "clear"
            | "truncate"
            | "resize"
            | "resize_with"
            | "reserve"
            | "reserve_exact"
            | "shrink_to_fit"
            | "shrink_to"
            | "extend"
            | "extend_from_slice"
            | "append"
            | "drain"
            | "retain"
            | "retain_mut"
            | "dedup"
            | "dedup_by"
            | "dedup_by_key"
            | "splice"
            | "split_off"
    )
}

fn is_mutating_method(method: &str) -> bool {
    if is_vec_structural_mut_method(method) {
        return true;
    }
    if matches!(
        method,
        "push_str"
            | "swap"
            | "reverse"
            | "rotate_left"
            | "rotate_right"
            | "sort"
            | "sort_unstable"
            | "sort_by"
            | "sort_by_key"
            | "sort_unstable_by"
            | "sort_unstable_by_key"
            | "fill"
            | "fill_with"
            | "copy_from_slice"
            | "clone_from_slice"
            | "clone_from"
            | "iter_mut"
            | "get_mut"
            | "first_mut"
            | "last_mut"
            | "split_at_mut"
            | "chunks_mut"
            | "chunks_exact_mut"
            | "as_mut_slice"
            | "as_mut_str"
            | "as_mut"
            | "entry"
            | "make_ascii_uppercase"
            | "make_ascii_lowercase"
            | "replace_range"
    ) {
        return true;
    }
    method.starts_with("set_")
        || method.starts_with("add_")
        || method.starts_with("update_")
        || method.starts_with("write_")
        || method.starts_with("mut_")
}

fn is_inside_read_only_macro(tokens: &[CodeToken<'_>], idx: usize) -> bool {
    let mut depth = 0isize;
    let mut j = idx;
    while j > 0 {
        j -= 1;
        match tokens[j].text {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
                if depth == 0 {
                    if j >= 2 && tokens[j - 1].text == "!" {
                        return matches!(
                            tokens[j - 2].text,
                            "format"
                                | "println"
                                | "print"
                                | "eprintln"
                                | "eprint"
                                | "write"
                                | "writeln"
                                | "assert"
                                | "assert_eq"
                                | "assert_ne"
                                | "debug_assert"
                                | "debug_assert_eq"
                                | "debug_assert_ne"
                                | "dbg"
                        );
                    }
                    return false;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    false
}

// ============================================================================
// 2. Signature Optimizer
// ============================================================================

/// Optimizes a single Rust-0 parameter signature given its detected [`ParamUsageMode`]
/// and the set of known `Copy` types:
///
///   `String` (`ReadOnly`) -> `&str`
///
///   `String` (`MutatedInPlace`) -> `&mut String`
///
///   `Vec<T>` (`ReadOnly`) -> `&[T]`
///
///   `Vec<T>` (`MutatedInPlace`) -> `&mut Vec<T>` (see [`optimize_param_signature_with_body`]
///   for narrowing element-only mutations to `&mut [T]`)
///
///   Non-`Copy` `Record` (`ReadOnly`) -> `&Record`, (`MutatedInPlace`) -> `&mut Record`
///
///   `Copy` primitives / units / small structs -> pass by value `T` (zero pointer indirection)
///
///   `MovedOrReturned` -> preserved owned `T`
#[must_use]
pub fn optimize_param_signature(
    param_name: &str,
    rust_ty: &str,
    usage: ParamUsageMode,
    copy_types: &BTreeSet<String>,
) -> OptimizedParam {
    optimize_param_signature_internal(
        param_name,
        rust_ty,
        usage,
        VecMutationKind::StructuralResize,
        copy_types,
    )
}

/// Body-aware variant of [`optimize_param_signature`] that inspects `fn_body` to determine
/// both [`ParamUsageMode`] and [`VecMutationKind`], emitting `&mut [T]` for slice-only
/// in-place mutations and `&mut Vec<T>` for structural resize mutations.
#[must_use]
pub fn optimize_param_signature_with_body(
    param_name: &str,
    rust_ty: &str,
    fn_body: &str,
    copy_types: &BTreeSet<String>,
) -> OptimizedParam {
    let usage = analyze_param_usage(fn_body, param_name);
    let vec_kind = if usage.is_mutated() && extract_vec_inner(rust_ty).is_some() {
        classify_vec_mutation(fn_body, param_name)
    } else {
        VecMutationKind::StructuralResize
    };
    optimize_param_signature_internal(param_name, rust_ty, usage, vec_kind, copy_types)
}

fn optimize_param_signature_internal(
    param_name: &str,
    rust_ty: &str,
    usage: ParamUsageMode,
    vec_kind: VecMutationKind,
    copy_types: &BTreeSet<String>,
) -> OptimizedParam {
    let trimmed_ty = rust_ty.trim();

    // Already a reference (`&T` or `&mut T`): preserve verbatim.
    if trimmed_ty.starts_with('&') {
        return OptimizedParam {
            name: param_name.to_string(),
            original_ty: trimmed_ty.to_string(),
            optimized_ty: trimmed_ty.to_string(),
            usage,
            was_rewritten: false,
            pass_by_value_copy: !trimmed_ty.starts_with("&mut "),
            needs_mut_binding: false,
        };
    }

    // Copy primitives, units, and small Copy structs: always pass by value (zero pointer indirection).
    if is_copy_type(trimmed_ty, copy_types) {
        return OptimizedParam {
            name: param_name.to_string(),
            original_ty: trimmed_ty.to_string(),
            optimized_ty: trimmed_ty.to_string(),
            usage,
            was_rewritten: false,
            pass_by_value_copy: true,
            needs_mut_binding: usage.is_mutated(),
        };
    }

    // Moved or returned non-Copy types must remain owned.
    if usage.is_moved() {
        return OptimizedParam {
            name: param_name.to_string(),
            original_ty: trimmed_ty.to_string(),
            optimized_ty: trimmed_ty.to_string(),
            usage,
            was_rewritten: false,
            pass_by_value_copy: false,
            needs_mut_binding: false,
        };
    }

    // String -> &str (ReadOnly) or &mut String (MutatedInPlace)
    if is_string_type(trimmed_ty) {
        let optimized_ty = match usage {
            ParamUsageMode::ReadOnly => "&str".to_string(),
            ParamUsageMode::MutatedInPlace => "&mut String".to_string(),
            ParamUsageMode::MovedOrReturned => trimmed_ty.to_string(),
        };
        return OptimizedParam {
            name: param_name.to_string(),
            original_ty: trimmed_ty.to_string(),
            optimized_ty,
            usage,
            was_rewritten: true,
            pass_by_value_copy: false,
            needs_mut_binding: false,
        };
    }

    // Vec<T> -> &[T] (ReadOnly), &mut [T] (SliceElementOnly), or &mut Vec<T> (StructuralResize)
    if let Some(inner) = extract_vec_inner(trimmed_ty) {
        let optimized_ty = match usage {
            ParamUsageMode::ReadOnly => format!("&[{inner}]"),
            ParamUsageMode::MutatedInPlace => match vec_kind {
                VecMutationKind::SliceElementOnly => format!("&mut [{inner}]"),
                VecMutationKind::StructuralResize => format!("&mut Vec<{inner}>"),
            },
            ParamUsageMode::MovedOrReturned => trimmed_ty.to_string(),
        };
        return OptimizedParam {
            name: param_name.to_string(),
            original_ty: trimmed_ty.to_string(),
            optimized_ty,
            usage,
            was_rewritten: true,
            pass_by_value_copy: false,
            needs_mut_binding: false,
        };
    }

    // Non-Copy Record / struct / container -> &Record (ReadOnly) or &mut Record (MutatedInPlace)
    let optimized_ty = match usage {
        ParamUsageMode::ReadOnly => format!("&{trimmed_ty}"),
        ParamUsageMode::MutatedInPlace => format!("&mut {trimmed_ty}"),
        ParamUsageMode::MovedOrReturned => trimmed_ty.to_string(),
    };
    OptimizedParam {
        name: param_name.to_string(),
        original_ty: trimmed_ty.to_string(),
        optimized_ty,
        usage,
        was_rewritten: true,
        pass_by_value_copy: false,
        needs_mut_binding: false,
    }
}

// ============================================================================
// 3. Whole-Module Rust-0 Borrow Elision & Redundant `.clone()` Removal
// ============================================================================

#[derive(Debug, Clone)]
struct ByteEdit {
    start: usize,
    end: usize,
    replacement: String,
}

/// Runs the safe-by-default Wave Omega-Rust Track 1 redundant `.clone()` elision pass
/// over an emitted Rust-0 source module:
///
///   Never rewrites function parameter signatures (preventing `E0308` call-site mismatches
///   for both internal and external callers); use [`optimize_module_signatures_with_callsites`]
///   when opt-in signature rewriting is explicitly desired;
///
///   Tracks `Copy` parameters kept by value with zero pointer indirection;
///
///   Elides redundant `.clone()` calls on proven `Copy` expressions and read-only method chains,
///   comparisons, and shared borrows;
///
///   Never modifies comments (`//...`, `/*...*/`) or string/raw-string/char literals.
#[must_use]
pub fn elide_redundant_clones_in_rust0(
    rust_source: &str,
    copy_types: &BTreeSet<String>,
) -> BorrowElisionReport {
    elide_clones_and_optionally_rewrite_signatures(rust_source, copy_types, false)
}

/// Explicit opt-in signature optimizer + `.clone()` elision pass.
///
/// Rewrites read-only `String` -> `&str` and `Vec<T>` -> `&[T]` parameter signatures ONLY
/// for functions that are neither `main`, nor inside `impl Trait for Type`, nor called
/// internally anywhere in the same module (guaranteeing zero internal `E0308` call-site
/// mismatches), while also eliding redundant `.clone()` calls.
#[must_use]
pub fn optimize_module_signatures_with_callsites(
    rust_source: &str,
    copy_types: &BTreeSet<String>,
) -> BorrowElisionReport {
    elide_clones_and_optionally_rewrite_signatures(rust_source, copy_types, true)
}

fn elide_clones_and_optionally_rewrite_signatures(
    rust_source: &str,
    copy_types: &BTreeSet<String>,
    rewrite_signatures: bool,
) -> BorrowElisionReport {
    let tokens = tokenize_code(rust_source);
    let mut edits: Vec<ByteEdit> = Vec::new();
    let mut rewrites: Vec<SignatureRewrite> = Vec::new();
    let mut per_function_clones_elided: BTreeMap<String, usize> = BTreeMap::new();
    let mut clones_elided = 0usize;
    let mut signatures_optimized = 0usize;
    let mut copy_params_kept_by_value = 0usize;

    // Identify `impl <Trait> for <Type> { ... }` byte ranges so we never alter trait-impl signatures.
    let trait_impl_ranges = find_trait_impl_ranges(&tokens);
    // Collect all function names that have at least one internal call site in this module.
    let internal_called_fns = if rewrite_signatures {
        collect_internal_called_functions(&tokens)
    } else {
        BTreeSet::new()
    };

    let len = tokens.len();
    let mut i = 0usize;
    while i < len {
        if tokens[i].kind != TokenKind::Ident || tokens[i].text != "fn" {
            i += 1;
            continue;
        }
        if i + 2 >= len || tokens[i + 1].kind != TokenKind::Ident {
            i += 1;
            continue;
        }

        let fn_name = tokens[i + 1].text;
        let fn_byte_pos = tokens[i].start;
        let in_trait_impl = is_in_any_range(fn_byte_pos, &trait_impl_ranges);

        // Skip optional generic parameter list `<...>`
        let mut cursor = i + 2;
        if cursor < len && tokens[cursor].text == "<" {
            cursor = skip_balanced(&tokens, cursor, "<", ">");
        }
        if cursor >= len || tokens[cursor].text != "(" {
            i += 1;
            continue;
        }

        let params_open_idx = cursor;
        let params_close_idx = find_matching_delim(&tokens, params_open_idx, "(", ")");
        let Some(params_close_idx) = params_close_idx else {
            i += 1;
            continue;
        };

        // Locate function body `{ ... }` (skipping return type and `where` clause; ignore `;` declarations)
        let mut body_open_idx = params_close_idx + 1;
        while body_open_idx < len
            && tokens[body_open_idx].text != "{"
            && tokens[body_open_idx].text != ";"
        {
            body_open_idx += 1;
        }
        if body_open_idx >= len || tokens[body_open_idx].text != "{" {
            i = params_close_idx + 1;
            continue;
        }
        let Some(body_close_idx) = find_matching_delim(&tokens, body_open_idx, "{", "}") else {
            i = body_open_idx + 1;
            continue;
        };

        let body_start_byte = tokens[body_open_idx].end;
        let body_end_byte = tokens[body_close_idx].start;
        let fn_body_str = &rust_source[body_start_byte..body_end_byte];

        // Parse parameters and build local Copy-typed identifier set for `.clone()` elision.
        let mut copy_idents: BTreeSet<String> = BTreeSet::new();
        let params_inner_start = tokens[params_open_idx].end;
        let params_inner_end = tokens[params_close_idx].start;
        let params_slice = &rust_source[params_inner_start..params_inner_end];

        let parsed_params = parse_param_spans(rust_source, params_inner_start, params_slice);
        for param in &parsed_params {
            if is_copy_type(&param.ty, copy_types) {
                copy_idents.insert(param.name.clone());
                copy_params_kept_by_value += 1;
                continue;
            }

            // Safe-by-default: only rewrite signatures when explicitly opted in AND the
            // function has no internal call sites in the same module (avoiding E0308).
            if !rewrite_signatures
                || in_trait_impl
                || fn_name == "main"
                || internal_called_fns.contains(fn_name)
            {
                continue;
            }
            // Already a reference (`&mut T`): preserve verbatim.
            if param.ty.trim().starts_with('&') {
                continue;
            }

            let optimized =
                optimize_param_signature_with_body(&param.name, &param.ty, fn_body_str, copy_types);
            if !optimized.was_rewritten || optimized.usage.is_moved() {
                continue;
            }

            // Ensure rewriting `String` -> `&str` or `Vec<T>` -> `&[T]` will not break an
            // un-elidable `.clone()` whose owned result is returned or moved.
            let is_slice_or_str =
                is_string_type(&param.ty) || extract_vec_inner(&param.ty).is_some();
            if optimized.usage.is_read_only()
                && is_slice_or_str
                && has_non_elidable_clone_of(fn_body_str, &param.name)
            {
                continue;
            }

            // Never rewrite a directly reassigned binding (`param = new_val;`) to `&mut T`
            // without dereference rewriting.
            if optimized.usage.is_mutated()
                && has_direct_param_reassignment(fn_body_str, &param.name)
            {
                continue;
            }

            if optimized.usage.is_mutated()
                && let Some((mut_start, mut_end)) = param.mut_prefix_span
            {
                edits.push(ByteEdit {
                    start: mut_start,
                    end: mut_end,
                    replacement: String::new(),
                });
            }
            edits.push(ByteEdit {
                start: param.ty_start,
                end: param.ty_end,
                replacement: optimized.optimized_ty.clone(),
            });
            signatures_optimized += 1;
            // Rewritten shared references (`&str`, `&[T]`, `&Record`) are `Copy`; `&mut T` is not.
            if optimized.usage.is_read_only() {
                copy_idents.insert(param.name.clone());
            }
            rewrites.push(SignatureRewrite {
                fn_name: fn_name.to_string(),
                param_name: param.name.clone(),
                original_ty: param.ty.clone(),
                optimized_ty: optimized.optimized_ty,
                usage: optimized.usage,
            });
        }

        // Collect local `let x: CopyTy = ...` bindings inside this function body.
        collect_local_copy_bindings(
            &tokens[body_open_idx..=body_close_idx],
            copy_types,
            &mut copy_idents,
        );

        // Elide redundant `.clone()` calls inside this function body (code tokens only!).
        let body_tokens = &tokens[body_open_idx + 1..body_close_idx];
        let mut fn_clones = 0usize;
        let mut t = 0usize;
        while t < body_tokens.len() {
            if is_clone_call_at(body_tokens, t) {
                let dot_tok = body_tokens[t];
                let close_paren_tok = body_tokens[t + 3];
                if is_redundant_clone(body_tokens, t, &copy_idents) {
                    edits.push(ByteEdit {
                        start: dot_tok.start,
                        end: close_paren_tok.end,
                        replacement: String::new(),
                    });
                    fn_clones += 1;
                    clones_elided += 1;
                    t += 4;
                    continue;
                }
            }
            t += 1;
        }

        if fn_clones > 0 {
            *per_function_clones_elided
                .entry(fn_name.to_string())
                .or_insert(0) += fn_clones;
        }

        i = body_close_idx + 1;
    }

    let optimized_source = apply_byte_edits(rust_source, &mut edits);

    BorrowElisionReport {
        optimized_source,
        clones_elided,
        signatures_optimized,
        copy_params_kept_by_value,
        rewrites,
        per_function_clones_elided,
    }
}

#[derive(Debug, Clone)]
struct ParamSpan {
    name: String,
    ty: String,
    ty_start: usize,
    ty_end: usize,
    mut_prefix_span: Option<(usize, usize)>,
}

fn parse_param_spans(full_source: &str, base_offset: usize, params_slice: &str) -> Vec<ParamSpan> {
    let mut out = Vec::new();
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut part_start = 0usize;

    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (idx, ch) in params_slice.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            ',' if angle == 0 && paren == 0 && bracket == 0 && brace == 0 => {
                ranges.push((part_start, idx));
                part_start = idx + 1;
            }
            _ => {}
        }
    }
    if part_start < params_slice.len() {
        ranges.push((part_start, params_slice.len()));
    }

    for (rel_start, rel_end) in ranges {
        let raw_part = &params_slice[rel_start..rel_end];
        let trimmed = raw_part.trim();
        if trimmed.is_empty()
            || trimmed == "self"
            || trimmed == "&self"
            || trimmed == "&mut self"
            || trimmed == "mut self"
        {
            continue;
        }
        // Find top-level `:` separating parameter name from type.
        let Some(colon_rel) = find_top_level_colon(raw_part) else {
            continue;
        };
        let name_section = &raw_part[..colon_rel];
        let name_lead_ws = name_section.len() - name_section.trim_start().len();
        let raw_name = name_section.trim();
        let (clean_name, mut_prefix_span) = if let Some(after_mut) = raw_name.strip_prefix("mut ") {
            let after_mut_ws = after_mut.len() - after_mut.trim_start().len();
            let mut_start = base_offset + rel_start + name_lead_ws;
            let mut_end = mut_start + 4 + after_mut_ws;
            (after_mut.trim(), Some((mut_start, mut_end)))
        } else {
            (raw_name, None)
        };
        if clean_name.is_empty() || !clean_name.bytes().all(is_ident_continue) {
            continue;
        }

        let after_colon = &raw_part[colon_rel + 1..];
        let lead_ws = after_colon.len() - after_colon.trim_start().len();
        let ty_trimmed = after_colon.trim();
        if ty_trimmed.is_empty() {
            continue;
        }
        let ty_start = base_offset + rel_start + colon_rel + 1 + lead_ws;
        let ty_end = ty_start + ty_trimmed.len();
        if ty_end <= full_source.len() {
            out.push(ParamSpan {
                name: clean_name.to_string(),
                ty: ty_trimmed.to_string(),
                ty_start,
                ty_end,
                mut_prefix_span,
            });
        }
    }

    out
}

fn find_top_level_colon(part: &str) -> Option<usize> {
    let bytes = part.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b':' {
            if i + 1 < bytes.len() && bytes[i + 1] == b':' {
                i += 2;
                continue;
            }
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_trait_impl_ranges(tokens: &[CodeToken<'_>]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let len = tokens.len();
    let mut i = 0usize;
    while i < len {
        if tokens[i].kind == TokenKind::Ident && tokens[i].text == "impl" {
            let mut j = i + 1;
            let mut saw_for = false;
            let mut angle = 0usize;
            while j < len && tokens[j].text != "{" && tokens[j].text != ";" {
                if tokens[j].text == "<" {
                    angle += 1;
                } else if tokens[j].text == ">" {
                    angle = angle.saturating_sub(1);
                } else if angle == 0
                    && tokens[j].kind == TokenKind::Ident
                    && tokens[j].text == "for"
                {
                    saw_for = true;
                }
                j += 1;
            }
            if saw_for
                && j < len
                && tokens[j].text == "{"
                && let Some(close_idx) = find_matching_delim(tokens, j, "{", "}")
            {
                ranges.push((tokens[j].start, tokens[close_idx].end));
                i = close_idx + 1;
                continue;
            }
        }
        i += 1;
    }
    ranges
}

fn is_in_any_range(pos: usize, ranges: &[(usize, usize)]) -> bool {
    for &(start, end) in ranges {
        if pos >= start && pos <= end {
            return true;
        }
    }
    false
}

fn skip_balanced(tokens: &[CodeToken<'_>], open_idx: usize, open: &str, close: &str) -> usize {
    if let Some(close_idx) = find_matching_delim(tokens, open_idx, open, close) {
        close_idx + 1
    } else {
        open_idx + 1
    }
}

fn find_matching_delim(
    tokens: &[CodeToken<'_>],
    open_idx: usize,
    open: &str,
    close: &str,
) -> Option<usize> {
    let mut depth = 0usize;
    let mut j = open_idx;
    while j < tokens.len() {
        if tokens[j].text == open {
            depth += 1;
        } else if tokens[j].text == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}

fn collect_internal_called_functions(tokens: &[CodeToken<'_>]) -> BTreeSet<String> {
    let mut called = BTreeSet::new();
    let len = tokens.len();
    let mut i = 0usize;
    while i < len {
        if tokens[i].kind == TokenKind::Ident {
            let is_fn_decl =
                i > 0 && tokens[i - 1].kind == TokenKind::Ident && tokens[i - 1].text == "fn";
            if !is_fn_decl && i + 1 < len {
                let next = tokens[i + 1].text;
                if next == "(" {
                    called.insert(tokens[i].text.to_string());
                } else if next == "::" && i + 2 < len && tokens[i + 2].text == "<" {
                    let after_turbo = skip_balanced(tokens, i + 2, "<", ">");
                    if after_turbo < len && tokens[after_turbo].text == "(" {
                        called.insert(tokens[i].text.to_string());
                    }
                }
            }
        }
        i += 1;
    }
    called
}

fn collect_local_copy_bindings(
    body_tokens: &[CodeToken<'_>],
    copy_types: &BTreeSet<String>,
    copy_idents: &mut BTreeSet<String>,
) {
    let len = body_tokens.len();
    let mut i = 0usize;
    while i + 2 < len {
        if body_tokens[i].kind == TokenKind::Ident && body_tokens[i].text == "let" {
            let mut name_idx = i + 1;
            if name_idx < len && body_tokens[name_idx].text == "mut" {
                name_idx += 1;
            }
            if name_idx < len && body_tokens[name_idx].kind == TokenKind::Ident {
                let ident_name = body_tokens[name_idx].text;
                if name_idx + 2 < len && body_tokens[name_idx + 1].text == ":" {
                    let mut ty_end = name_idx + 2;
                    let mut ty_str = String::new();
                    while ty_end < len
                        && body_tokens[ty_end].text != "="
                        && body_tokens[ty_end].text != ";"
                    {
                        ty_str.push_str(body_tokens[ty_end].text);
                        ty_end += 1;
                    }
                    if is_copy_type(&ty_str, copy_types) {
                        copy_idents.insert(ident_name.to_string());
                    } else {
                        // Shadowing an earlier Copy param/binding with a non-Copy type.
                        copy_idents.remove(ident_name);
                    }
                } else {
                    // Unannotated `let x = ...` may shadow an earlier Copy binding with a non-Copy type.
                    copy_idents.remove(ident_name);
                }
            }
        }
        i += 1;
    }
}

fn is_clone_call_at(tokens: &[CodeToken<'_>], dot_idx: usize) -> bool {
    dot_idx + 3 < tokens.len()
        && tokens[dot_idx].text == "."
        && tokens[dot_idx + 1].kind == TokenKind::Ident
        && tokens[dot_idx + 1].text == "clone"
        && tokens[dot_idx + 2].text == "("
        && tokens[dot_idx + 3].text == ")"
}

fn is_redundant_clone(
    tokens: &[CodeToken<'_>],
    dot_idx: usize,
    copy_idents: &BTreeSet<String>,
) -> bool {
    if dot_idx == 0 {
        return false;
    }

    // 1. Copy literal receiver: `42_i64.clone()`, `true.clone()`, `false.clone()`
    let prev = tokens[dot_idx - 1];
    if prev.kind == TokenKind::Literal
        || (prev.kind == TokenKind::Ident && matches!(prev.text, "true" | "false"))
    {
        return true;
    }

    // 2. Known Copy identifier receiver: `count.clone()`, `point.clone()`
    if prev.kind == TokenKind::Ident && copy_idents.contains(prev.text) {
        // Ensure it is not a field on an arbitrary non-Copy struct (`other.count.clone()`).
        let is_field = dot_idx >= 2 && tokens[dot_idx - 2].text == ".";
        if !is_field {
            return true;
        }
    }

    // 3. Shared borrow immediately before receiver: `&x.clone()` -> `&x`
    if dot_idx >= 2 && tokens[dot_idx - 2].text == "&" && prev.kind == TokenKind::Ident {
        return true;
    }

    let after_idx = dot_idx + 4;
    if after_idx < tokens.len() {
        // 4. Chained directly into a read-only `&self` method: `expr.clone().len()`, `expr.clone().iter()`
        if after_idx + 1 < tokens.len()
            && tokens[after_idx].text == "."
            && tokens[after_idx + 1].kind == TokenKind::Ident
            && is_read_only_chained_method(tokens[after_idx + 1].text)
        {
            return true;
        }

        // 5. Immediately compared for equality/ordering: `expr.clone() == other`
        if matches!(
            tokens[after_idx].text,
            "==" | "!=" | "<" | ">" | "<=" | ">="
        ) {
            return true;
        }
    }

    false
}

fn is_read_only_chained_method(method: &str) -> bool {
    matches!(
        method,
        "len"
            | "is_empty"
            | "iter"
            | "contains"
            | "starts_with"
            | "ends_with"
            | "as_str"
            | "as_slice"
            | "as_bytes"
            | "chars"
            | "bytes"
            | "lines"
            | "trim"
            | "first"
            | "last"
            | "get"
            | "windows"
            | "chunks"
            | "binary_search"
    )
}

fn has_non_elidable_clone_of(fn_body: &str, param_name: &str) -> bool {
    let tokens = tokenize_code(fn_body);
    let empty_copy: BTreeSet<String> = BTreeSet::new();
    for i in 1..tokens.len() {
        if tokens[i - 1].kind == TokenKind::Ident
            && tokens[i - 1].text == param_name
            && (i < 2 || !matches!(tokens[i - 2].text, "." | "::"))
            && is_clone_call_at(&tokens, i)
            && !is_redundant_clone(&tokens, i, &empty_copy)
        {
            return true;
        }
    }
    false
}

fn apply_byte_edits(source: &str, edits: &mut [ByteEdit]) -> String {
    if edits.is_empty() {
        return source.to_string();
    }
    edits.sort_by_key(|e| (e.start, e.end));

    let mut out = String::with_capacity(source.len());
    let mut cursor = 0usize;
    for edit in edits.iter() {
        if edit.start < cursor || edit.end > source.len() || edit.start > edit.end {
            continue;
        }
        out.push_str(&source[cursor..edit.start]);
        out.push_str(&edit.replacement);
        cursor = edit.end;
    }
    out.push_str(&source[cursor..]);
    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_copy_types() -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        set.insert("Point2D".to_string());
        set.insert("OrderId".to_string());
        set
    }

    #[test]
    fn test_analyze_param_usage_read_only_vs_mutated_vs_moved() {
        let ro_body = "let n = label.len(); if label.starts_with(\"ok\") { n + 1 } else { n }";
        assert_eq!(
            analyze_param_usage(ro_body, "label"),
            ParamUsageMode::ReadOnly
        );

        let mut_body = "items.push(42); items.sort();";
        assert_eq!(
            analyze_param_usage(mut_body, "items"),
            ParamUsageMode::MutatedInPlace
        );

        let moved_body = "let out = payload; return out;";
        assert_eq!(
            analyze_param_usage(moved_body, "payload"),
            ParamUsageMode::MovedOrReturned
        );

        let returned_body = "if flag { return msg; } String::new()";
        assert_eq!(
            analyze_param_usage(returned_body, "msg"),
            ParamUsageMode::MovedOrReturned
        );
    }

    #[test]
    fn test_analyze_param_usage_ignores_comments_and_string_literals() {
        let body = r##"
            // items.push(99); return items;
            /* items = Vec::new(); /* nested items.clear(); */ */
            let note = "items.push(1); return items;";
            let raw = r#"items.pop();"#;
            items.len() + note.len() + raw.len()
        "##;
        assert_eq!(analyze_param_usage(body, "items"), ParamUsageMode::ReadOnly);
    }

    #[test]
    fn test_optimize_param_signature_string_vec_record_and_copy() {
        let copy = sample_copy_types();

        let s_ro = optimize_param_signature("title", "String", ParamUsageMode::ReadOnly, &copy);
        assert_eq!(s_ro.optimized_ty, "&str");
        assert!(s_ro.was_rewritten);
        assert_eq!(s_ro.render(), "title: &str");

        let v_ro = optimize_param_signature("xs", "Vec<i64>", ParamUsageMode::ReadOnly, &copy);
        assert_eq!(v_ro.optimized_ty, "&[i64]");
        assert!(v_ro.was_rewritten);

        let v_mut =
            optimize_param_signature("xs", "Vec<i64>", ParamUsageMode::MutatedInPlace, &copy);
        assert_eq!(v_mut.optimized_ty, "&mut Vec<i64>");
        assert!(v_mut.was_rewritten);

        let rec_ro =
            optimize_param_signature("rec", "OrderRecord", ParamUsageMode::ReadOnly, &copy);
        assert_eq!(rec_ro.optimized_ty, "&OrderRecord");
        assert!(rec_ro.was_rewritten);

        let rec_mut =
            optimize_param_signature("rec", "OrderRecord", ParamUsageMode::MutatedInPlace, &copy);
        assert_eq!(rec_mut.optimized_ty, "&mut OrderRecord");
        assert!(rec_mut.was_rewritten);

        let copy_prim = optimize_param_signature("n", "usize", ParamUsageMode::ReadOnly, &copy);
        assert_eq!(copy_prim.optimized_ty, "usize");
        assert!(!copy_prim.was_rewritten);
        assert!(copy_prim.pass_by_value_copy);

        let copy_unit = optimize_param_signature("u", "()", ParamUsageMode::ReadOnly, &copy);
        assert_eq!(copy_unit.optimized_ty, "()");
        assert!(copy_unit.pass_by_value_copy);

        let copy_struct =
            optimize_param_signature("pt", "Point2D", ParamUsageMode::ReadOnly, &copy);
        assert_eq!(copy_struct.optimized_ty, "Point2D");
        assert!(!copy_struct.was_rewritten);
        assert!(copy_struct.pass_by_value_copy);
    }

    #[test]
    fn test_optimize_vec_mutated_slice_vs_structural_with_body() {
        let copy = sample_copy_types();

        let slice_only_body = "xs[0] = 7; xs.sort(); xs.reverse();";
        let slice_opt =
            optimize_param_signature_with_body("xs", "Vec<i64>", slice_only_body, &copy);
        assert_eq!(slice_opt.usage, ParamUsageMode::MutatedInPlace);
        assert_eq!(slice_opt.optimized_ty, "&mut [i64]");

        let resize_body = "xs.push(9); xs.truncate(4);";
        let vec_opt = optimize_param_signature_with_body("xs", "Vec<i64>", resize_body, &copy);
        assert_eq!(vec_opt.usage, ParamUsageMode::MutatedInPlace);
        assert_eq!(vec_opt.optimized_ty, "&mut Vec<i64>");
    }

    #[test]
    fn test_elide_redundant_clones_and_rewrite_signatures() {
        let copy = sample_copy_types();
        let src = r#"
pub fn summarize(name: String, scores: Vec<i64>, id: OrderId, limit: usize) -> usize {
    let a = id.clone();
    let b = limit.clone();
    let len = name.clone().len() + scores.clone().len();
    if a == id && b > 0 {
        len
    } else {
        0
    }
}
"#;
        // Default pass is safe-by-default: elides redundant clones without altering signatures.
        let safe_report = elide_redundant_clones_in_rust0(src, &copy);
        assert_eq!(safe_report.signatures_optimized, 0);
        assert_eq!(safe_report.clones_elided, 4);
        assert_eq!(safe_report.copy_params_kept_by_value, 2);
        assert_eq!(
            safe_report.per_function_clones_elided.get("summarize"),
            Some(&4)
        );
        assert!(safe_report.optimized_source.contains(
            "pub fn summarize(name: String, scores: Vec<i64>, id: OrderId, limit: usize)"
        ));
        assert!(safe_report.optimized_source.contains("let a = id;"));
        assert!(safe_report.optimized_source.contains("let b = limit;"));
        assert!(
            safe_report
                .optimized_source
                .contains("let len = name.len() + scores.len();")
        );

        // Explicit opt-in rewrites uncalled function signatures safely.
        let opt_report = optimize_module_signatures_with_callsites(src, &copy);
        assert_eq!(opt_report.signatures_optimized, 2);
        assert_eq!(opt_report.clones_elided, 4);
        assert!(
            opt_report.optimized_source.contains(
                "pub fn summarize(name: &str, scores: &[i64], id: OrderId, limit: usize)"
            )
        );
    }

    #[test]
    fn test_elide_preserves_comments_and_string_literals_verbatim() {
        let copy = sample_copy_types();
        let src = r##"
// Keep comment: fn fake(x: String) { let _ = x.clone().len(); }
/* Block comment: scores.clone().len() /* nested x.clone() */ */
pub fn describe(label: String, count: i64) -> usize {
    let doc = "count.clone() and label.clone().len() stay untouched";
    let raw = r#"pub fn inner(s: String) { s.clone().len() }"#;
    let c = count.clone();
    if c > 0 {
        label.clone().len() + doc.len() + raw.len()
    } else {
        0
    }
}
"##;
        let report = elide_redundant_clones_in_rust0(src, &copy);
        assert_eq!(report.signatures_optimized, 0);
        assert_eq!(report.clones_elided, 2);
        assert!(
            report
                .optimized_source
                .contains("// Keep comment: fn fake(x: String) { let _ = x.clone().len(); }")
        );
        assert!(
            report
                .optimized_source
                .contains("/* Block comment: scores.clone().len() /* nested x.clone() */ */")
        );
        assert!(
            report
                .optimized_source
                .contains("\"count.clone() and label.clone().len() stay untouched\"")
        );
        assert!(
            report
                .optimized_source
                .contains("r#\"pub fn inner(s: String) { s.clone().len() }\"#")
        );
        assert!(
            report
                .optimized_source
                .contains("pub fn describe(label: String, count: i64) -> usize")
        );
        assert!(report.optimized_source.contains("let c = count;"));

        let opt_report = optimize_module_signatures_with_callsites(src, &copy);
        assert_eq!(opt_report.signatures_optimized, 1);
        assert!(
            opt_report
                .optimized_source
                .contains("pub fn describe(label: &str, count: i64) -> usize")
        );
    }

    #[test]
    fn test_never_rewrites_signatures_with_internal_callsites() {
        let copy = sample_copy_types();
        let src = r#"
fn helper(label: String, items: Vec<i64>) -> usize {
    label.len() + items.len()
}

pub fn entry(label: String, items: Vec<i64>) -> usize {
    helper(label, items)
}
"#;
        let safe_report = elide_redundant_clones_in_rust0(src, &copy);
        assert_eq!(safe_report.signatures_optimized, 0);
        assert!(
            safe_report
                .optimized_source
                .contains("fn helper(label: String, items: Vec<i64>) -> usize")
        );

        let opt_report = optimize_module_signatures_with_callsites(src, &copy);
        assert_eq!(opt_report.signatures_optimized, 0);
        assert!(
            opt_report
                .optimized_source
                .contains("fn helper(label: String, items: Vec<i64>) -> usize")
        );
        assert!(
            opt_report
                .optimized_source
                .contains("pub fn entry(label: String, items: Vec<i64>) -> usize")
        );
    }

    #[test]
    fn test_preserves_moved_params_and_trait_impl_signatures() {
        let copy = sample_copy_types();
        let src = r#"
pub fn take_ownership(msg: String) -> String {
    msg
}

pub fn clone_for_return(msg: String) -> String {
    return msg.clone();
}

impl MyTrait for Handler {
    fn handle(input: String, count: i64) -> usize {
        let n = count.clone();
        input.len() + (n as usize)
    }
}
"#;
        let report = elide_redundant_clones_in_rust0(src, &copy);
        assert_eq!(report.signatures_optimized, 0);
        assert_eq!(report.clones_elided, 1);
        assert!(
            report
                .optimized_source
                .contains("pub fn take_ownership(msg: String) -> String")
        );
        assert!(
            report
                .optimized_source
                .contains("pub fn clone_for_return(msg: String) -> String")
        );
        assert!(
            report
                .optimized_source
                .contains("fn handle(input: String, count: i64) -> usize")
        );
        assert!(report.optimized_source.contains("let n = count;"));
    }

    #[test]
    fn test_nested_generic_vec_and_copy_composites() {
        let copy = sample_copy_types();
        assert_eq!(
            extract_vec_inner("Vec<BTreeMap<String, i64>>"),
            Some("BTreeMap<String, i64>")
        );
        assert!(is_copy_type("(OrderId, usize)", &copy));
        assert!(is_copy_type("[Point2D; 4]", &copy));
        assert!(is_copy_type("Option<OrderId>", &copy));
        assert!(is_copy_type("Result<i64, OrderId>", &copy));
        assert!(!is_copy_type("Option<String>", &copy));
        assert!(!is_copy_type("&mut i64", &copy));
        assert!(is_copy_type("&String", &copy));
    }

    #[test]
    fn test_is_bytes_vec_type_classification() {
        assert!(is_bytes_vec_type("Vec<u8>"));
        assert!(is_bytes_vec_type("std::vec::Vec<u8>"));
        assert!(is_bytes_vec_type("alloc::vec::Vec<u8>"));
        assert!(!is_bytes_vec_type("Vec<i64>"));
        assert!(!is_bytes_vec_type("String"));
    }

    #[test]
    fn test_cow_gate_synthesizes_only_when_read_fast_paths_and_rare_mutation_proven() {
        let policy = CowGatePolicy::default();
        assert_eq!(policy.min_read_fast_paths, 2);
        assert!(policy.forbid_unconditional_mutation);

        let gated_early_return = r#"
            if input.is_empty() {
                return input.to_owned();
            }
            if !input.contains(' ') {
                return input.to_owned();
            }
            input.replace(' ', "_")
        "#;
        assert_eq!(
            analyze_cow_str_eligibility(gated_early_return, "input", "String", &policy),
            CowSynthesisDecision::SynthesizeCowStr {
                read_fast_paths: 2,
                rare_mutation_paths: 1,
            }
        );

        let gated_branches = r#"
            if input.is_empty() {
                input.to_owned()
            } else if input.is_ascii() {
                input.to_string()
            } else {
                input.to_lowercase()
            }
        "#;
        assert_eq!(
            analyze_cow_str_eligibility(gated_branches, "input", "String", &policy),
            CowSynthesisDecision::SynthesizeCowStr {
                read_fast_paths: 2,
                rare_mutation_paths: 1,
            }
        );
    }

    #[test]
    fn test_cow_gate_rejects_unconditional_mutation_insufficient_fast_paths_and_pure_reads() {
        let policy = CowGatePolicy::default();

        // Unconditional mutation before any read-fast-path -> KeepOwnedString
        let unconditional = r#"
            let out = input.to_uppercase();
            if out.is_empty() {
                return input.to_owned();
            }
            if out.len() < 4 {
                return input.to_owned();
            }
            out
        "#;
        assert_eq!(
            analyze_cow_str_eligibility(unconditional, "input", "String", &policy),
            CowSynthesisDecision::KeepOwnedString
        );

        // Only 1 read-fast-path (< min_read_fast_paths = 2) -> never blanket Cow
        let single_fast_path = r#"
            if input.is_empty() {
                return input.to_owned();
            }
            input.replace(' ', "_")
        "#;
        assert_eq!(
            analyze_cow_str_eligibility(single_fast_path, "input", "String", &policy),
            CowSynthesisDecision::KeepOwnedString
        );

        // Zero mutations -> KeepBorrowedStr
        let pure_read = r#"
            if input.is_empty() {
                return input.to_owned();
            }
            input.to_owned()
        "#;
        assert_eq!(
            analyze_cow_str_eligibility(pure_read, "input", "String", &policy),
            CowSynthesisDecision::KeepBorrowedStr
        );
    }

    #[test]
    fn test_optimize_module_signatures_rewrites_mutated_in_place_and_non_copy_records() {
        let copy = sample_copy_types();
        let src = r#"
pub fn inspect_and_mutate(
    rec: OrderRecord,
    mut target: OrderRecord,
    raw_bytes: Vec<u8>,
    mut scratch: Vec<u8>,
    mut log: Vec<u8>,
) -> usize {
    target.total += rec.total;
    scratch[0] = raw_bytes[0];
    log.push(1);
    rec.total + raw_bytes.len()
}
"#;
        let report = optimize_module_signatures_with_callsites(src, &copy);
        assert_eq!(report.signatures_optimized, 5);
        assert!(report.optimized_source.contains("rec: &OrderRecord"));
        assert!(report.optimized_source.contains("target: &mut OrderRecord"));
        assert!(report.optimized_source.contains("raw_bytes: &[u8]"));
        assert!(report.optimized_source.contains("scratch: &mut [u8]"));
        assert!(report.optimized_source.contains("log: &mut Vec<u8>"));
    }

    #[test]
    fn test_propagate_param_usage_fixpoint_linear_chain_and_diamond() {
        let mut local_modes = BTreeMap::new();
        local_modes.insert(("top".to_string(), 0), ParamUsageMode::ReadOnly);
        local_modes.insert(("mid_a".to_string(), 0), ParamUsageMode::ReadOnly);
        local_modes.insert(("mid_b".to_string(), 0), ParamUsageMode::MutatedInPlace);
        local_modes.insert(("leaf".to_string(), 0), ParamUsageMode::MovedOrReturned);
        local_modes.insert(("pure_fn".to_string(), 0), ParamUsageMode::ReadOnly);

        let mut call_edges: BTreeMap<(String, usize), Vec<(String, usize)>> = BTreeMap::new();
        call_edges.insert(
            ("top".to_string(), 0),
            vec![("mid_a".to_string(), 0), ("mid_b".to_string(), 0)],
        );
        call_edges.insert(("mid_a".to_string(), 0), vec![("leaf".to_string(), 0)]);

        let solved = propagate_param_usage_fixpoint(&call_edges, &local_modes);
        assert_eq!(
            solved.get(&("leaf".to_string(), 0)),
            Some(&ParamUsageMode::MovedOrReturned)
        );
        assert_eq!(
            solved.get(&("mid_a".to_string(), 0)),
            Some(&ParamUsageMode::MovedOrReturned)
        );
        assert_eq!(
            solved.get(&("mid_b".to_string(), 0)),
            Some(&ParamUsageMode::MutatedInPlace)
        );
        assert_eq!(
            solved.get(&("top".to_string(), 0)),
            Some(&ParamUsageMode::MovedOrReturned)
        );
        assert_eq!(
            solved.get(&("pure_fn".to_string(), 0)),
            Some(&ParamUsageMode::ReadOnly)
        );
    }

    #[test]
    fn test_propagate_param_usage_fixpoint_mutual_recursion_cycle() {
        let mut local_modes = BTreeMap::new();
        local_modes.insert(("even".to_string(), 0), ParamUsageMode::ReadOnly);
        local_modes.insert(("odd".to_string(), 0), ParamUsageMode::MutatedInPlace);

        let mut call_edges: BTreeMap<(String, usize), Vec<(String, usize)>> = BTreeMap::new();
        call_edges.insert(("even".to_string(), 0), vec![("odd".to_string(), 0)]);
        call_edges.insert(("odd".to_string(), 0), vec![("even".to_string(), 0)]);

        let solved = propagate_param_usage_fixpoint(&call_edges, &local_modes);
        assert_eq!(
            solved.get(&("even".to_string(), 0)),
            Some(&ParamUsageMode::MutatedInPlace)
        );
        assert_eq!(
            solved.get(&("odd".to_string(), 0)),
            Some(&ParamUsageMode::MutatedInPlace)
        );
    }
}
