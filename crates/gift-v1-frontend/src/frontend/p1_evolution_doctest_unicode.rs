// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(EVOLUTION-DOCTEST-UNICODE-50DIM)

//! Wave Z Track 10: Orthogonal Dimensions #47–#50 (`@spec(EVOLUTION-DOCTEST-UNICODE-50DIM)`).
//!
//! Zero new language keywords (`+0` keywords). Strictly deterministic (`BTreeMap`/`BTreeSet`
//! only, zero floating-point operations, zero backtracking regexes, `#![forbid(unsafe_code)]`).
//!
//! # Locked World-SOTA Minimal Pareto-Optimal Designs
//!
//! ## Dimension #47 — Multi-Edition Lossless CST Auto-Migration Engine (`giftc fix --edition`)
//!
//!   **Single Unified HIR**: Editions (`E2026`, `E2029`, `E2032`) are package-metadata
//!   declarations (`+0` syntax keywords). All editions lower to a single canonical HIR
//!   (`HIR-UNIFIED-V1`), allowing mixed-edition dependency graphs without semantic splits.
//!
//!   **Lossless Trivia-Preserving CST Rewrites**: Source text is partitioned into lossless
//!   spans (`Code`, `LineComment`, `DocComment`, `StringLiteral`, `TripleStringLiteral`).
//!   Rewrite rules execute strictly on `Code` spans so 100% of comments, doc-tests, and
//!   string literals remain byte-for-byte untouched.
//!
//!   **Monotonic Epoch Chain & Fixed-Point Idempotence**: Transitions execute strictly along
//!   `E2026 -> E2029 -> E2032` and verify `migrate(migrate(src)) == migrate(src)` before
//!   returning a [`MigrationReport`].
//!
//! ## Dimension #48 — Executable Doc-Tests (`giftc test --doc`)
//!
//!   **Zero-Syntax-Overhead Verification**: Extracts fenced ```` ```gift ```` blocks from
//!   both `///` doc comments and standalone Markdown files with exact 1-indexed line anchors
//!   and attached symbol names for compilation, runtime, and proof gating.
//!
//!   **Explicit Gate Modes**: Supports `run` (default), `no_run` (`CompileOnly`),
//!   `compile_fail` (`CompileFail`), `proof` (`ProofCheck`), and `ignore` (`Ignore`).
//!   Unclosed fences or unknown fence attributes fail deterministically.
//!
//! ## Dimension #49 — Unicode 16 NFC/Bidi Lexer Guard, Zero-ReDoS Linear DFA Regex & Explicit IANA `tzdb`
//!
//!   **Unicode 16 NFC & Trojan Source Bidi Guard**: Rejects all CVE-2021-42574 bidirectional
//!   override/isolate/mark controls (`U+202A..=U+202E`, `U+2066..=U+2069`, `U+200E`, `U+200F`,
//!   `U+061C`) anywhere in source text and requires every identifier outside strings/comments
//!   to be in canonical Unicode 16 NFC form (providing the exact NFC replacement on failure).
//!
//!   **Zero-ReDoS Linear DFA Regex (`LinearDfaRegex`)**: Compiles regular expressions via
//!   Thompson NFA construction + alphabet equivalence-class partitioning + bounded subset
//!   construction (`NFA -> DFA`), rejecting backreferences and guaranteeing strict `O(n)`
//!   single-pass matching with zero backtracking and `O(1)` stack space.
//!
//!   **Explicit IANA `tzdb` Time (`ExplicitTzdbTime`)**: Forbids ambient host/OS timezone
//!   reads by requiring an explicit validated IANA zone identifier, explicit `tzdb` version
//!   tag (`YYYY[a-z]`), and bounded UTC offset, with pure-integer RFC-3339 canonical formatting.
//!
//! ## Dimension #50 — API Deprecation Sunset Lifecycle Gate & On-Demand AI Symbol Skeleton Summarizer
//!
//!   **3-Phase Sunset Gate (`DeprecationPolicy`)**: Enforces a monotonic lifecycle
//!   (`Active -> Warn -> DenyInNew -> HardError`) parameterized by `GiftEdition` and callsite
//!   newness so legacy code upgrades smoothly while new code cannot adopt sunsetting APIs.
//!
//!   **Token-Bounded AI Symbol Skeleton (`generate_ai_symbol_skeleton`)**: Strips brace-delimited
//!   implementation bodies (`{ /* ... */ }`) while preserving leading doc summaries, item
//!   signatures, and contract clauses (`requires`/`ensures`/`invariant`/`with`), enforcing a
//!   hard deterministic token budget at clean item boundaries.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use unicode_normalization::UnicodeNormalization;

// ============================================================================
// DIMENSION #47: Multi-Edition Lossless CST Auto-Migration Engine
// ============================================================================

/// Canonical unified HIR version tag shared by all Gift language editions.
pub const UNIFIED_HIR_EDITION_TAG: &str = "HIR-UNIFIED-V1";

/// Supported Gift language editions (`+0` keywords; configured in package metadata).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GiftEdition {
    E2026,
    E2029,
    E2032,
}

impl GiftEdition {
    /// Returns the canonical string identifier for this edition.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::E2026 => "2026",
            Self::E2029 => "2029",
            Self::E2032 => "2032",
        }
    }

    /// Parses a canonical edition string (`"2026"`, `"2029"`, `"2032"`, or `"E2026"` etc.).
    pub fn parse_edition(raw: &str) -> Option<Self> {
        match raw.trim() {
            "2026" | "E2026" => Some(Self::E2026),
            "2029" | "E2029" => Some(Self::E2029),
            "2032" | "E2032" => Some(Self::E2032),
            _ => None,
        }
    }

    /// Returns the immediate successor edition along the monotonic upgrade chain.
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::E2026 => Some(Self::E2029),
            Self::E2029 => Some(Self::E2032),
            Self::E2032 => None,
        }
    }
}

impl fmt::Display for GiftEdition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Returns the single unified HIR tag to which every edition lowers.
pub const fn lower_edition_to_unified_hir_tag(_edition: GiftEdition) -> &'static str {
    UNIFIED_HIR_EDITION_TAG
}

/// Declarative, idempotent CST-preserving edition rewrite rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditionRewriteRule {
    pub rule_id: String,
    pub from: GiftEdition,
    pub to: GiftEdition,
    pub legacy_pattern: String,
    pub canonical_replacement: String,
    pub word_boundary_only: bool,
    pub hir_lowering_note: String,
}

/// Audit record of a single applied CST rewrite at an exact 1-indexed line and column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedRewrite {
    pub rule_id: String,
    pub line: usize,
    pub column: usize,
    pub before: String,
    pub after: String,
}

fn default_unified_hir_edition_tag() -> &'static str {
    UNIFIED_HIR_EDITION_TAG
}

/// Result of a lossless multi-edition CST migration pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationReport {
    pub from: GiftEdition,
    pub to: GiftEdition,
    pub migrated_source: String,
    pub applied: Vec<AppliedRewrite>,
    pub idempotent_verified: bool,
    #[serde(skip_deserializing, default = "default_unified_hir_edition_tag")]
    pub unified_hir_edition_tag: &'static str,
}

/// Errors returned by [`migrate_source_lossless`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationError {
    NonMonotonicTransition { from: GiftEdition, to: GiftEdition },
    NonIdempotentRewrite { rule_id: String },
    EmptyLegacyPattern { rule_id: String },
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonMonotonicTransition { from, to } => {
                write!(f, "cannot migrate backwards from edition {from} to {to}")
            }
            Self::NonIdempotentRewrite { rule_id } => {
                write!(
                    f,
                    "edition rewrite rule `{rule_id}` failed idempotence verification"
                )
            }
            Self::EmptyLegacyPattern { rule_id } => {
                write!(
                    f,
                    "edition rewrite rule `{rule_id}` has an empty legacy pattern"
                )
            }
        }
    }
}

impl std::error::Error for MigrationError {}

/// Returns the built-in deterministic edition rewrite registry keyed by `(from, to)`.
pub fn builtin_edition_rules() -> BTreeMap<(GiftEdition, GiftEdition), Vec<EditionRewriteRule>> {
    let mut rules: BTreeMap<(GiftEdition, GiftEdition), Vec<EditionRewriteRule>> = BTreeMap::new();

    rules.insert(
        (GiftEdition::E2026, GiftEdition::E2029),
        vec![
            EditionRewriteRule {
                rule_id: "ED2029-001".to_string(),
                from: GiftEdition::E2026,
                to: GiftEdition::E2029,
                legacy_pattern: "legacy_eff(".to_string(),
                canonical_replacement: "eff(".to_string(),
                word_boundary_only: false,
                hir_lowering_note: "Unified HIR effect-row node is identical across E2026/E2029."
                    .to_string(),
            },
            EditionRewriteRule {
                rule_id: "ED2029-002".to_string(),
                from: GiftEdition::E2026,
                to: GiftEdition::E2029,
                legacy_pattern: "tz_implicit(".to_string(),
                canonical_replacement: "tz_explicit(".to_string(),
                word_boundary_only: false,
                hir_lowering_note: "Explicit IANA tzdb zone lowers to Unified HIR ZonedTime."
                    .to_string(),
            },
        ],
    );

    rules.insert(
        (GiftEdition::E2029, GiftEdition::E2032),
        vec![
            EditionRewriteRule {
                rule_id: "ED2032-001".to_string(),
                from: GiftEdition::E2029,
                to: GiftEdition::E2032,
                legacy_pattern: "legacy_handle".to_string(),
                canonical_replacement: "handle".to_string(),
                word_boundary_only: true,
                hir_lowering_note: "Algebraic handler lowers to Unified HIR HandlerFrame."
                    .to_string(),
            },
            EditionRewriteRule {
                rule_id: "ED2032-002".to_string(),
                from: GiftEdition::E2029,
                to: GiftEdition::E2032,
                legacy_pattern: "legacy_match".to_string(),
                canonical_replacement: "match".to_string(),
                word_boundary_only: true,
                hir_lowering_note: "Decision-tree match lowers to Unified HIR MatchTree."
                    .to_string(),
            },
        ],
    );

    rules
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CstSpanKind {
    Code,
    LineComment,
    DocComment,
    StringLiteral,
    TripleStringLiteral,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CstSpan {
    kind: CstSpanKind,
    text: String,
    start_line: usize,
    start_col: usize,
}

fn lex_lossless_cst_spans(source: &str) -> Vec<CstSpan> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut spans: Vec<CstSpan> = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    let mut col = 1usize;

    let mut code_buf = String::new();
    let mut code_start_line = 1usize;
    let mut code_start_col = 1usize;

    let flush_code = |buf: &mut String, out: &mut Vec<CstSpan>, s_line: usize, s_col: usize| {
        if !buf.is_empty() {
            out.push(CstSpan {
                kind: CstSpanKind::Code,
                text: std::mem::take(buf),
                start_line: s_line,
                start_col: s_col,
            });
        }
    };

    while i < len {
        // Check for triple-quoted string literal `"""..."""`
        if i + 2 < len && bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
            flush_code(&mut code_buf, &mut spans, code_start_line, code_start_col);
            let start = i;
            let s_line = line;
            let s_col = col;
            i += 3;
            col += 3;
            while i < len {
                if i + 2 < len && bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
                    i += 3;
                    col += 3;
                    break;
                }
                if let Some(ch) = source[i..].chars().next() {
                    i += ch.len_utf8();
                    if ch == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                }
            }
            spans.push(CstSpan {
                kind: CstSpanKind::TripleStringLiteral,
                text: source[start..i].to_string(),
                start_line: s_line,
                start_col: s_col,
            });
            code_start_line = line;
            code_start_col = col;
            continue;
        }

        // Check for regular string literal `"..."`
        if bytes[i] == b'"' {
            flush_code(&mut code_buf, &mut spans, code_start_line, code_start_col);
            let start = i;
            let s_line = line;
            let s_col = col;
            i += 1;
            col += 1;
            let mut escaped = false;
            while i < len {
                if let Some(ch) = source[i..].chars().next() {
                    i += ch.len_utf8();
                    if ch == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        break;
                    }
                }
            }
            spans.push(CstSpan {
                kind: CstSpanKind::StringLiteral,
                text: source[start..i].to_string(),
                start_line: s_line,
                start_col: s_col,
            });
            code_start_line = line;
            code_start_col = col;
            continue;
        }

        // Check for line comment `//...` or doc comment `///...`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            flush_code(&mut code_buf, &mut spans, code_start_line, code_start_col);
            let start = i;
            let s_line = line;
            let s_col = col;
            let is_doc = i + 2 < len && bytes[i + 2] == b'/';
            while i < len && bytes[i] != b'\n' {
                if let Some(ch) = source[i..].chars().next() {
                    i += ch.len_utf8();
                    col += 1;
                }
            }
            spans.push(CstSpan {
                kind: if is_doc {
                    CstSpanKind::DocComment
                } else {
                    CstSpanKind::LineComment
                },
                text: source[start..i].to_string(),
                start_line: s_line,
                start_col: s_col,
            });
            code_start_line = line;
            code_start_col = col;
            continue;
        }

        if code_buf.is_empty() {
            code_start_line = line;
            code_start_col = col;
        }
        if let Some(ch) = source[i..].chars().next() {
            code_buf.push(ch);
            i += ch.len_utf8();
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
    }

    flush_code(&mut code_buf, &mut spans, code_start_line, code_start_col);
    spans
}

fn is_ident_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn apply_rule_to_code_span(
    text: &str,
    start_line: usize,
    start_col: usize,
    rule: &EditionRewriteRule,
    applied: &mut Vec<AppliedRewrite>,
) -> String {
    let pat = rule.legacy_pattern.as_str();
    if pat.is_empty() || !text.contains(pat) {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    let mut cur_line = start_line;
    let mut cur_col = start_col;

    while cursor < text.len() {
        let rest = &text[cursor..];
        if rest.starts_with(pat) {
            let left_ok = if rule.word_boundary_only {
                let prev_char = text[..cursor].chars().next_back();
                match prev_char {
                    Some(c) => !is_ident_char(c),
                    None => true,
                }
            } else {
                true
            };
            let right_ok = if rule.word_boundary_only {
                let next_char = text[cursor + pat.len()..].chars().next();
                match next_char {
                    Some(c) => !is_ident_char(c),
                    None => true,
                }
            } else {
                true
            };

            if left_ok && right_ok {
                applied.push(AppliedRewrite {
                    rule_id: rule.rule_id.clone(),
                    line: cur_line,
                    column: cur_col,
                    before: rule.legacy_pattern.clone(),
                    after: rule.canonical_replacement.clone(),
                });
                out.push_str(&rule.canonical_replacement);
                for ch in pat.chars() {
                    if ch == '\n' {
                        cur_line += 1;
                        cur_col = 1;
                    } else {
                        cur_col += 1;
                    }
                }
                cursor += pat.len();
                continue;
            }
        }

        if let Some(ch) = rest.chars().next() {
            out.push(ch);
            cursor += ch.len_utf8();
            if ch == '\n' {
                cur_line += 1;
                cur_col = 1;
            } else {
                cur_col += 1;
            }
        }
    }

    out
}

fn apply_step_rules(
    source: &str,
    step_rules: &[EditionRewriteRule],
    applied: &mut Vec<AppliedRewrite>,
) -> Result<String, MigrationError> {
    for rule in step_rules {
        if rule.legacy_pattern.is_empty() {
            return Err(MigrationError::EmptyLegacyPattern {
                rule_id: rule.rule_id.clone(),
            });
        }
    }

    let mut spans = lex_lossless_cst_spans(source);
    for rule in step_rules {
        for span in &mut spans {
            if span.kind == CstSpanKind::Code {
                span.text = apply_rule_to_code_span(
                    &span.text,
                    span.start_line,
                    span.start_col,
                    rule,
                    applied,
                );
            }
        }
    }

    let mut rebuilt = String::with_capacity(source.len());
    for span in spans {
        rebuilt.push_str(&span.text);
    }
    Ok(rebuilt)
}

/// Applies lossless, trivia-preserving CST rewrites from `from` edition to `to` edition.
///
/// Guarantees:
///
///   Preserves 100% of comments, doc comments, string literals, and whitespace trivia.
///
///   Steps monotonically along `E2026 -> E2029 -> E2032`.
///
///   Verifies strict fixed-point idempotence before returning.
pub fn migrate_source_lossless(
    source: &str,
    from: GiftEdition,
    to: GiftEdition,
    custom_rules: Option<&BTreeMap<(GiftEdition, GiftEdition), Vec<EditionRewriteRule>>>,
) -> Result<MigrationReport, MigrationError> {
    if from > to {
        return Err(MigrationError::NonMonotonicTransition { from, to });
    }
    if from == to {
        return Ok(MigrationReport {
            from,
            to,
            migrated_source: source.to_string(),
            applied: Vec::new(),
            idempotent_verified: true,
            unified_hir_edition_tag: lower_edition_to_unified_hir_tag(to),
        });
    }

    let default_registry;
    let registry = match custom_rules {
        Some(r) => r,
        None => {
            default_registry = builtin_edition_rules();
            &default_registry
        }
    };

    let mut current_text = source.to_string();
    let mut applied: Vec<AppliedRewrite> = Vec::new();
    let mut step_from = from;
    let mut executed_steps: Vec<(GiftEdition, GiftEdition)> = Vec::new();

    while step_from < to {
        let Some(step_to) = step_from.next() else {
            break;
        };
        if let Some(step_rules) = registry.get(&(step_from, step_to)) {
            current_text = apply_step_rules(&current_text, step_rules, &mut applied)?;
            executed_steps.push((step_from, step_to));
        }
        step_from = step_to;
    }

    // Verify fixed-point idempotence across all executed transition steps.
    let mut verify_applied: Vec<AppliedRewrite> = Vec::new();
    let mut check_text = current_text.clone();
    for step_key in &executed_steps {
        if let Some(step_rules) = registry.get(step_key) {
            check_text = apply_step_rules(&check_text, step_rules, &mut verify_applied)?;
        }
    }
    if !verify_applied.is_empty() || check_text != current_text {
        let offending = verify_applied
            .first()
            .map(|r| r.rule_id.clone())
            .unwrap_or_else(|| "UNKNOWN".to_string());
        return Err(MigrationError::NonIdempotentRewrite { rule_id: offending });
    }

    Ok(MigrationReport {
        from,
        to,
        migrated_source: current_text,
        applied,
        idempotent_verified: true,
        unified_hir_edition_tag: lower_edition_to_unified_hir_tag(to),
    })
}

// ============================================================================
// DIMENSION #48: Executable Doc-Tests (`giftc test --doc`)
// ============================================================================

/// Execution or verification gate mode for an extracted doc-test block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DocTestMode {
    Run,
    CompileOnly,
    CompileFail,
    ProofCheck,
    Ignore,
}

/// Source format from which a doc-test block was extracted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocTestOrigin {
    DocComment,
    MarkdownFile,
}

/// Extracted executable Gift doc-test block with exact 1-indexed line anchors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocTestBlock {
    pub id: String,
    pub origin: DocTestOrigin,
    pub attached_symbol: Option<String>,
    pub start_line: usize,
    pub end_line: usize,
    pub fence_info: String,
    pub mode: DocTestMode,
    pub code: String,
    pub line_anchors: Vec<usize>,
}

/// Errors produced during doc-test extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocTestExtractError {
    UnclosedFence { open_line: usize },
    UnknownAttribute { line: usize, attr: String },
}

impl fmt::Display for DocTestExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnclosedFence { open_line } => {
                write!(
                    f,
                    "unclosed ```gift doc-test fence opened at line {open_line}"
                )
            }
            Self::UnknownAttribute { line, attr } => {
                write!(
                    f,
                    "unknown doc-test fence attribute `{attr}` at line {line}"
                )
            }
        }
    }
}

impl std::error::Error for DocTestExtractError {}

fn parse_gift_fence_header(
    raw_info: &str,
    line: usize,
) -> Result<Option<DocTestMode>, DocTestExtractError> {
    let trimmed = raw_info.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = trimmed
        .split([',', ' ', '\t'])
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return Ok(None);
    }
    let lang = parts[0];
    if lang != "gift" {
        return Ok(None);
    }

    let mut mode = DocTestMode::Run;
    for &attr in &parts[1..] {
        match attr {
            "run" => mode = DocTestMode::Run,
            "no_run" | "compile_only" => mode = DocTestMode::CompileOnly,
            "compile_fail" | "should_fail" => mode = DocTestMode::CompileFail,
            "proof" | "verify" => mode = DocTestMode::ProofCheck,
            "ignore" => mode = DocTestMode::Ignore,
            other => {
                return Err(DocTestExtractError::UnknownAttribute {
                    line,
                    attr: other.to_string(),
                });
            }
        }
    }
    Ok(Some(mode))
}

fn extract_symbol_from_declaration_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with("//") {
        return None;
    }
    let tokens: Vec<&str> = trimmed
        .split(|c: char| {
            c.is_whitespace() || c == '(' || c == '<' || c == '{' || c == ':' || c == '='
        })
        .filter(|t| !t.is_empty())
        .collect();
    let mut idx = 0usize;
    while idx < tokens.len() {
        match tokens[idx] {
            "pub" | "pure" | "async" | "const" => idx += 1,
            "fn" | "type" | "struct" | "enum" | "design" | "effect" | "protocol" | "mod" => {
                return tokens.get(idx + 1).map(|s| (*s).to_string());
            }
            _ => return None,
        }
    }
    None
}

fn extract_from_doc_lines(
    doc_lines: &[(usize, String)],
    origin: DocTestOrigin,
    attached_symbol: Option<String>,
    next_index: &mut usize,
    out: &mut Vec<DocTestBlock>,
) -> Result<(), DocTestExtractError> {
    let mut in_fence = false;
    let mut active_gift_mode: Option<DocTestMode> = None;
    let mut open_line = 0usize;
    let mut fence_info = String::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut anchors: Vec<usize> = Vec::new();

    for (line_no, text) in doc_lines {
        let trimmed = text.trim_start();
        if let Some(after_ticks) = trimmed.strip_prefix("```") {
            if !in_fence {
                in_fence = true;
                open_line = *line_no;
                fence_info = after_ticks.trim().to_string();
                active_gift_mode = parse_gift_fence_header(&fence_info, *line_no)?;
                code_lines.clear();
                anchors.clear();
            } else {
                in_fence = false;
                if let Some(mode) = active_gift_mode.take() {
                    let block_idx = *next_index;
                    *next_index += 1;
                    let id = match &attached_symbol {
                        Some(sym) => format!("doctest::{sym}::L{open_line}#{block_idx}"),
                        None => format!("doctest::L{open_line}#{block_idx}"),
                    };
                    out.push(DocTestBlock {
                        id,
                        origin,
                        attached_symbol: attached_symbol.clone(),
                        start_line: open_line,
                        end_line: *line_no,
                        fence_info: fence_info.clone(),
                        mode,
                        code: code_lines.join("\n"),
                        line_anchors: anchors.clone(),
                    });
                }
                code_lines.clear();
                anchors.clear();
            }
            continue;
        }

        if in_fence && active_gift_mode.is_some() {
            code_lines.push(text.clone());
            anchors.push(*line_no);
        }
    }

    if in_fence && active_gift_mode.is_some() {
        return Err(DocTestExtractError::UnclosedFence { open_line });
    }
    Ok(())
}

/// Extracts all executable ```` ```gift ```` doc-test blocks from `///` doc comments or Markdown.
///
/// Every returned [`DocTestBlock`] preserves exact 1-indexed source line anchors so
/// compiler diagnostics and proof obligations point directly to the originating doc line.
pub fn extract_doctest_blocks(
    source: &str,
    origin: DocTestOrigin,
) -> Result<Vec<DocTestBlock>, DocTestExtractError> {
    let raw_lines: Vec<&str> = source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let mut blocks: Vec<DocTestBlock> = Vec::new();
    let mut next_index = 1usize;

    match origin {
        DocTestOrigin::MarkdownFile => {
            let numbered: Vec<(usize, String)> = raw_lines
                .iter()
                .enumerate()
                .map(|(idx, l)| (idx + 1, (*l).to_string()))
                .collect();
            extract_from_doc_lines(&numbered, origin, None, &mut next_index, &mut blocks)?;
        }
        DocTestOrigin::DocComment => {
            let mut idx = 0usize;
            while idx < raw_lines.len() {
                let trimmed = raw_lines[idx].trim_start();
                if let Some(after_slashes) = trimmed.strip_prefix("///") {
                    let mut group: Vec<(usize, String)> = Vec::new();
                    let first_body = after_slashes
                        .strip_prefix(' ')
                        .unwrap_or(after_slashes)
                        .to_string();
                    group.push((idx + 1, first_body));
                    idx += 1;

                    while idx < raw_lines.len() {
                        let next_trimmed = raw_lines[idx].trim_start();
                        if let Some(rest) = next_trimmed.strip_prefix("///") {
                            let body = rest.strip_prefix(' ').unwrap_or(rest).to_string();
                            group.push((idx + 1, body));
                            idx += 1;
                        } else {
                            break;
                        }
                    }

                    // Peek at the next non-blank declaration line to bind attached_symbol.
                    let mut peek = idx;
                    let mut attached_symbol = None;
                    while peek < raw_lines.len() {
                        let p_trim = raw_lines[peek].trim();
                        if p_trim.is_empty() {
                            peek += 1;
                            continue;
                        }
                        attached_symbol = extract_symbol_from_declaration_line(p_trim);
                        break;
                    }

                    extract_from_doc_lines(
                        &group,
                        origin,
                        attached_symbol,
                        &mut next_index,
                        &mut blocks,
                    )?;
                } else {
                    idx += 1;
                }
            }
        }
    }

    Ok(blocks)
}

// ============================================================================
// DIMENSION #49: Unicode 16 NFC/Bidi Guard, Linear DFA Regex & Explicit IANA tzdb
// ============================================================================

/// Lexer security violation detected by [`check_unicode_nfc_and_bidi`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnicodeGuardViolation {
    /// Forbidden Trojan Source (CVE-2021-42574) bidirectional control character.
    BidiControl {
        line: usize,
        column: usize,
        codepoint: u32,
    },
    /// Identifier is not in Unicode 16 Normalization Form C (NFC).
    NonNfcIdentifier {
        line: usize,
        column: usize,
        found: String,
        nfc_canonical: String,
    },
}

impl fmt::Display for UnicodeGuardViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BidiControl {
                line,
                column,
                codepoint,
            } => write!(
                f,
                "E-LEX-BIDI-CONTROL at {line}:{column}: forbidden bidirectional control U+{codepoint:04X}"
            ),
            Self::NonNfcIdentifier {
                line,
                column,
                found,
                nfc_canonical,
            } => write!(
                f,
                "E-LEX-NON-NFC-IDENT at {line}:{column}: identifier `{found}` is not Unicode NFC (expected `{nfc_canonical}`)"
            ),
        }
    }
}

/// Returns `true` if `ch` is a Trojan Source bidirectional formatting/control codepoint.
pub const fn is_forbidden_bidi_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x061C
            | 0x200E
            | 0x200F
            | 0x202A..=0x202E
            | 0x2066..=0x2069
    )
}

fn is_gift_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

fn is_gift_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric() || is_combining_mark(ch)
}

fn is_combining_mark(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
    )
}

/// Audits source text for Trojan Source Bidi controls (everywhere, including comments/strings)
/// and enforces strict Unicode 16 NFC normalization on all identifiers in code spans.
pub fn check_unicode_nfc_and_bidi(source: &str) -> Result<(), Vec<UnicodeGuardViolation>> {
    let mut violations: Vec<UnicodeGuardViolation> = Vec::new();

    // Pass 1: Reject forbidden Bidi controls anywhere in the raw source stream.
    let mut line = 1usize;
    let mut col = 1usize;
    for ch in source.chars() {
        if is_forbidden_bidi_control(ch) {
            violations.push(UnicodeGuardViolation::BidiControl {
                line,
                column: col,
                codepoint: ch as u32,
            });
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }

    // Pass 2: Enforce NFC normalization on all identifiers inside Code spans.
    let spans = lex_lossless_cst_spans(source);
    for span in spans {
        if span.kind != CstSpanKind::Code {
            continue;
        }
        let mut s_line = span.start_line;
        let mut s_col = span.start_col;
        let mut chars = span.text.chars().peekable();

        while let Some(ch) = chars.next() {
            if is_gift_ident_start(ch) {
                let ident_line = s_line;
                let ident_col = s_col;
                let mut ident = String::new();
                ident.push(ch);
                s_col += 1;
                while let Some(&next_ch) = chars.peek() {
                    if is_gift_ident_continue(next_ch) {
                        ident.push(next_ch);
                        chars.next();
                        s_col += 1;
                    } else {
                        break;
                    }
                }
                if !ident.is_ascii() {
                    let canonical: String = ident.nfc().collect();
                    if canonical != ident {
                        violations.push(UnicodeGuardViolation::NonNfcIdentifier {
                            line: ident_line,
                            column: ident_col,
                            found: ident,
                            nfc_canonical: canonical,
                        });
                    }
                }
            } else if ch == '\n' {
                s_line += 1;
                s_col = 1;
            } else {
                s_col += 1;
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

// ----------------------------------------------------------------------------
// Zero-ReDoS Linear DFA Regex (Thompson NFA -> Equivalence-Class DFA)
// ----------------------------------------------------------------------------

/// Default upper bound on compiled DFA states to prevent exponential compile-time blowup.
pub const DEFAULT_MAX_DFA_STATES: usize = 4096;

/// Errors returned while compiling a [`LinearDfaRegex`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegexCompileError {
    EmptyPattern,
    UnbalancedParen { pos: usize },
    UnterminatedCharClass { pos: usize },
    DanglingQuantifier { pos: usize },
    DanglingEscape { pos: usize },
    UnsupportedBackreference { pos: usize },
    StateLimitExceeded { max_states: usize },
}

impl fmt::Display for RegexCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPattern => write!(f, "regex pattern cannot be empty"),
            Self::UnbalancedParen { pos } => {
                write!(f, "unbalanced parenthesis at byte offset {pos}")
            }
            Self::UnterminatedCharClass { pos } => {
                write!(
                    f,
                    "unterminated character class starting at byte offset {pos}"
                )
            }
            Self::DanglingQuantifier { pos } => {
                write!(f, "quantifier without preceding atom at byte offset {pos}")
            }
            Self::DanglingEscape { pos } => {
                write!(f, "dangling backslash escape at byte offset {pos}")
            }
            Self::UnsupportedBackreference { pos } => write!(
                f,
                "backreference at byte offset {pos} is forbidden in linear-time DFA regex"
            ),
            Self::StateLimitExceeded { max_states } => {
                write!(
                    f,
                    "DFA compilation exceeded state budget of {max_states} states"
                )
            }
        }
    }
}

impl std::error::Error for RegexCompileError {}

#[derive(Debug, Clone)]
enum RegexAst {
    Empty,
    Byte(u8),
    AnyByte,
    Class { bytes: BTreeSet<u8>, negated: bool },
    Concat(Vec<RegexAst>),
    Alt(Vec<RegexAst>),
    Star(Box<RegexAst>),
    Plus(Box<RegexAst>),
    Optional(Box<RegexAst>),
}

struct RegexParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> RegexParser<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_alt(&mut self) -> Result<RegexAst, RegexCompileError> {
        let mut branches = vec![self.parse_concat()?];
        while self.peek() == Some(b'|') {
            self.pos += 1;
            branches.push(self.parse_concat()?);
        }
        if branches.len() == 1 {
            Ok(branches.remove(0))
        } else {
            Ok(RegexAst::Alt(branches))
        }
    }

    fn parse_concat(&mut self) -> Result<RegexAst, RegexCompileError> {
        let mut items: Vec<RegexAst> = Vec::new();
        while let Some(b) = self.peek() {
            if b == b')' || b == b'|' {
                break;
            }
            items.push(self.parse_quantified()?);
        }
        match items.len() {
            0 => Ok(RegexAst::Empty),
            1 => Ok(items.remove(0)),
            _ => Ok(RegexAst::Concat(items)),
        }
    }

    fn parse_quantified(&mut self) -> Result<RegexAst, RegexCompileError> {
        let mut node = self.parse_atom()?;
        while let Some(q) = self.peek() {
            match q {
                b'*' => {
                    self.pos += 1;
                    node = RegexAst::Star(Box::new(node));
                }
                b'+' => {
                    self.pos += 1;
                    node = RegexAst::Plus(Box::new(node));
                }
                b'?' => {
                    self.pos += 1;
                    node = RegexAst::Optional(Box::new(node));
                }
                _ => break,
            }
        }
        Ok(node)
    }

    fn parse_atom(&mut self) -> Result<RegexAst, RegexCompileError> {
        let Some(b) = self.peek() else {
            return Ok(RegexAst::Empty);
        };
        match b {
            b'*' | b'+' | b'?' => Err(RegexCompileError::DanglingQuantifier { pos: self.pos }),
            b'(' => {
                let open_pos = self.pos;
                self.pos += 1;
                let inner = self.parse_alt()?;
                if self.peek() != Some(b')') {
                    return Err(RegexCompileError::UnbalancedParen { pos: open_pos });
                }
                self.pos += 1;
                Ok(inner)
            }
            b'[' => self.parse_char_class(),
            b'.' => {
                self.pos += 1;
                Ok(RegexAst::AnyByte)
            }
            b'\\' => self.parse_escape(),
            other => {
                self.pos += 1;
                Ok(RegexAst::Byte(other))
            }
        }
    }

    fn parse_escape(&mut self) -> Result<RegexAst, RegexCompileError> {
        let esc_pos = self.pos;
        self.pos += 1;
        let Some(next) = self.peek() else {
            return Err(RegexCompileError::DanglingEscape { pos: esc_pos });
        };
        self.pos += 1;
        match next {
            b'1'..=b'9' => Err(RegexCompileError::UnsupportedBackreference { pos: esc_pos }),
            b'd' => Ok(RegexAst::Class {
                bytes: (b'0'..=b'9').collect(),
                negated: false,
            }),
            b'w' => {
                let mut set: BTreeSet<u8> = (b'0'..=b'9').collect();
                set.extend(b'A'..=b'Z');
                set.extend(b'a'..=b'z');
                set.insert(b'_');
                Ok(RegexAst::Class {
                    bytes: set,
                    negated: false,
                })
            }
            b's' => {
                let mut set = BTreeSet::new();
                set.insert(b' ');
                set.insert(b'\t');
                set.insert(b'\n');
                set.insert(b'\r');
                Ok(RegexAst::Class {
                    bytes: set,
                    negated: false,
                })
            }
            b'n' => Ok(RegexAst::Byte(b'\n')),
            b'r' => Ok(RegexAst::Byte(b'\r')),
            b't' => Ok(RegexAst::Byte(b'\t')),
            literal => Ok(RegexAst::Byte(literal)),
        }
    }

    fn parse_char_class(&mut self) -> Result<RegexAst, RegexCompileError> {
        let open_pos = self.pos;
        self.pos += 1;
        let negated = if self.peek() == Some(b'^') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut set: BTreeSet<u8> = BTreeSet::new();
        let mut closed = false;

        while let Some(b) = self.peek() {
            if b == b']' && (!set.is_empty() || self.pos > open_pos + 1 + usize::from(negated)) {
                self.pos += 1;
                closed = true;
                break;
            }
            let first = if b == b'\\' {
                self.pos += 1;
                let Some(esc) = self.peek() else {
                    return Err(RegexCompileError::DanglingEscape { pos: self.pos - 1 });
                };
                self.pos += 1;
                esc
            } else {
                self.pos += 1;
                b
            };

            if self.peek() == Some(b'-')
                && self
                    .bytes
                    .get(self.pos + 1)
                    .copied()
                    .is_some_and(|n| n != b']')
            {
                self.pos += 1; // consume '-'
                let end = self.bytes[self.pos];
                self.pos += 1;
                if first <= end {
                    for v in first..=end {
                        set.insert(v);
                    }
                } else {
                    set.insert(first);
                    set.insert(end);
                }
            } else {
                set.insert(first);
            }
        }

        if !closed {
            return Err(RegexCompileError::UnterminatedCharClass { pos: open_pos });
        }
        Ok(RegexAst::Class {
            bytes: set,
            negated,
        })
    }
}

#[derive(Debug, Clone)]
enum NfaState {
    Accept,
    Epsilon(usize),
    Split(usize, usize),
    MatchByte(u8, usize),
    MatchAny(usize),
    MatchClass {
        bytes: BTreeSet<u8>,
        negated: bool,
        next: usize,
    },
}

struct NfaBuilder {
    states: Vec<NfaState>,
}

impl NfaBuilder {
    fn new() -> Self {
        Self { states: Vec::new() }
    }

    fn push(&mut self, state: NfaState) -> usize {
        let id = self.states.len();
        self.states.push(state);
        id
    }

    /// Compiles `ast` into an NFA fragment `(entry, exit)` where `exit` is an `Accept` placeholder
    /// that can be patched to a successor state.
    fn compile_ast(&mut self, ast: &RegexAst) -> (usize, usize) {
        match ast {
            RegexAst::Empty => {
                let s = self.push(NfaState::Accept);
                (s, s)
            }
            RegexAst::Byte(b) => {
                let out = self.push(NfaState::Accept);
                let start = self.push(NfaState::MatchByte(*b, out));
                (start, out)
            }
            RegexAst::AnyByte => {
                let out = self.push(NfaState::Accept);
                let start = self.push(NfaState::MatchAny(out));
                (start, out)
            }
            RegexAst::Class { bytes, negated } => {
                let out = self.push(NfaState::Accept);
                let start = self.push(NfaState::MatchClass {
                    bytes: bytes.clone(),
                    negated: *negated,
                    next: out,
                });
                (start, out)
            }
            RegexAst::Concat(items) => {
                if items.is_empty() {
                    let s = self.push(NfaState::Accept);
                    return (s, s);
                }
                let (first_start, mut prev_end) = self.compile_ast(&items[0]);
                for item in &items[1..] {
                    let (next_start, next_end) = self.compile_ast(item);
                    self.states[prev_end] = NfaState::Epsilon(next_start);
                    prev_end = next_end;
                }
                (first_start, prev_end)
            }
            RegexAst::Alt(branches) => {
                let join = self.push(NfaState::Accept);
                let mut current_entry = join;
                for branch in branches.iter().rev() {
                    let (b_start, b_end) = self.compile_ast(branch);
                    self.states[b_end] = NfaState::Epsilon(join);
                    if current_entry == join {
                        current_entry = b_start;
                    } else {
                        current_entry = self.push(NfaState::Split(b_start, current_entry));
                    }
                }
                (current_entry, join)
            }
            RegexAst::Star(inner) => {
                let (i_start, i_end) = self.compile_ast(inner);
                let out = self.push(NfaState::Accept);
                let split = self.push(NfaState::Split(i_start, out));
                self.states[i_end] = NfaState::Epsilon(split);
                (split, out)
            }
            RegexAst::Plus(inner) => {
                let (i_start, i_end) = self.compile_ast(inner);
                let out = self.push(NfaState::Accept);
                let split = self.push(NfaState::Split(i_start, out));
                self.states[i_end] = NfaState::Epsilon(split);
                (i_start, out)
            }
            RegexAst::Optional(inner) => {
                let (i_start, i_end) = self.compile_ast(inner);
                let out = self.push(NfaState::Accept);
                let split = self.push(NfaState::Split(i_start, out));
                self.states[i_end] = NfaState::Epsilon(out);
                (split, out)
            }
        }
    }

    fn epsilon_closure(&self, seeds: &BTreeSet<usize>) -> BTreeSet<usize> {
        let mut closure = seeds.clone();
        let mut stack: Vec<usize> = seeds.iter().copied().collect();
        while let Some(s) = stack.pop() {
            match self.states[s] {
                NfaState::Epsilon(next) => {
                    if closure.insert(next) {
                        stack.push(next);
                    }
                }
                NfaState::Split(a, b) => {
                    if closure.insert(a) {
                        stack.push(a);
                    }
                    if closure.insert(b) {
                        stack.push(b);
                    }
                }
                _ => {}
            }
        }
        closure
    }

    fn step_byte(&self, states: &BTreeSet<usize>, byte: u8) -> BTreeSet<usize> {
        let mut next_seeds = BTreeSet::new();
        for &s in states {
            match &self.states[s] {
                NfaState::MatchByte(expected, target) if *expected == byte => {
                    next_seeds.insert(*target);
                }
                NfaState::MatchAny(target) => {
                    next_seeds.insert(*target);
                }
                NfaState::MatchClass {
                    bytes,
                    negated,
                    next,
                } => {
                    let contained = bytes.contains(&byte);
                    if (!negated && contained) || (*negated && !contained) {
                        next_seeds.insert(*next);
                    }
                }
                _ => {}
            }
        }
        self.epsilon_closure(&next_seeds)
    }

    fn build_equivalence_classes(&self) -> ([u8; 256], Vec<u8>) {
        let mut sig_to_class: BTreeMap<Vec<bool>, u8> = BTreeMap::new();
        let mut byte_to_class = [0u8; 256];
        let mut class_repr: Vec<u8> = Vec::new();

        for b_val in 0u16..=255u16 {
            let b = b_val as u8;
            let mut sig: Vec<bool> = Vec::new();
            for st in &self.states {
                match st {
                    NfaState::MatchByte(expected, _) => sig.push(*expected == b),
                    NfaState::MatchClass { bytes, negated, .. } => {
                        let contained = bytes.contains(&b);
                        sig.push((!negated && contained) || (*negated && !contained));
                    }
                    _ => {}
                }
            }
            let cls = if let Some(&existing) = sig_to_class.get(&sig) {
                existing
            } else {
                let id = class_repr.len() as u8;
                sig_to_class.insert(sig, id);
                class_repr.push(b);
                id
            };
            byte_to_class[b as usize] = cls;
        }

        (byte_to_class, class_repr)
    }
}

/// Sentinel DFA state indicating a dead/non-accepting sink transition.
const DFA_DEAD_STATE: usize = usize::MAX;

/// Bounded, zero-backtracking linear-time DFA regular expression engine (`O(n)` matching).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinearDfaRegex {
    pattern: String,
    anchored_end: bool,
    start_state: usize,
    accept_states: BTreeSet<usize>,
    byte_to_class: [u8; 256],
    transitions: Vec<Vec<usize>>,
}

impl LinearDfaRegex {
    /// Compiles `pattern` into a linear-time DFA using [`DEFAULT_MAX_DFA_STATES`].
    pub fn compile(pattern: &str) -> Result<Self, RegexCompileError> {
        Self::compile_with_limit(pattern, DEFAULT_MAX_DFA_STATES)
    }

    /// Compiles `pattern` into a linear-time DFA with an explicit upper bound on DFA states.
    pub fn compile_with_limit(
        pattern: &str,
        max_dfa_states: usize,
    ) -> Result<Self, RegexCompileError> {
        if pattern.is_empty() {
            return Err(RegexCompileError::EmptyPattern);
        }

        let mut slice = pattern;
        let anchored_start = if let Some(rest) = slice.strip_prefix('^') {
            slice = rest;
            true
        } else {
            false
        };
        let anchored_end = if let Some(rest) = slice.strip_suffix('$') {
            slice = rest;
            true
        } else {
            false
        };

        let mut parser = RegexParser::new(slice.as_bytes());
        let parsed = parser.parse_alt()?;
        if parser.pos < slice.len() {
            return Err(RegexCompileError::UnbalancedParen { pos: parser.pos });
        }

        // For unanchored start, prepend `.*` so matching stays strictly single-pass O(n).
        let full_ast = if anchored_start {
            parsed
        } else {
            RegexAst::Concat(vec![RegexAst::Star(Box::new(RegexAst::AnyByte)), parsed])
        };

        let mut nfa = NfaBuilder::new();
        let (entry, accept_nfa) = nfa.compile_ast(&full_ast);
        let (byte_to_class, class_repr) = nfa.build_equivalence_classes();
        let num_classes = class_repr.len();

        let mut start_seed = BTreeSet::new();
        start_seed.insert(entry);
        let start_set = nfa.epsilon_closure(&start_seed);

        let mut set_to_id: BTreeMap<BTreeSet<usize>, usize> = BTreeMap::new();
        let mut queue: VecDeque<BTreeSet<usize>> = VecDeque::new();
        let mut transitions: Vec<Vec<usize>> = Vec::new();
        let mut accept_states: BTreeSet<usize> = BTreeSet::new();

        set_to_id.insert(start_set.clone(), 0);
        if start_set.contains(&accept_nfa) {
            accept_states.insert(0);
        }
        transitions.push(vec![DFA_DEAD_STATE; num_classes]);
        queue.push_back(start_set);

        while let Some(current_set) = queue.pop_front() {
            let current_id = set_to_id[&current_set];
            for (cls_idx, &repr_byte) in class_repr.iter().enumerate() {
                let target_set = nfa.step_byte(&current_set, repr_byte);
                if target_set.is_empty() {
                    continue;
                }
                let target_id = if let Some(&existing) = set_to_id.get(&target_set) {
                    existing
                } else {
                    let new_id = transitions.len();
                    if new_id >= max_dfa_states {
                        return Err(RegexCompileError::StateLimitExceeded {
                            max_states: max_dfa_states,
                        });
                    }
                    set_to_id.insert(target_set.clone(), new_id);
                    if target_set.contains(&accept_nfa) {
                        accept_states.insert(new_id);
                    }
                    transitions.push(vec![DFA_DEAD_STATE; num_classes]);
                    queue.push_back(target_set);
                    new_id
                };
                transitions[current_id][cls_idx] = target_id;
            }
        }

        Ok(Self {
            pattern: pattern.to_string(),
            anchored_end,
            start_state: 0,
            accept_states,
            byte_to_class,
            transitions,
        })
    }

    /// Executes a strictly `O(n)` single-pass DFA match with zero backtracking.
    pub fn is_match(&self, input: &str) -> bool {
        let mut state = self.start_state;
        if !self.anchored_end && self.accept_states.contains(&state) {
            return true;
        }
        for &b in input.as_bytes() {
            let cls = self.byte_to_class[b as usize] as usize;
            state = self.transitions[state][cls];
            if state == DFA_DEAD_STATE {
                return false;
            }
            if !self.anchored_end && self.accept_states.contains(&state) {
                return true;
            }
        }
        self.accept_states.contains(&state)
    }

    /// Returns the number of compiled DFA states.
    pub fn state_count(&self) -> usize {
        self.transitions.len()
    }

    /// Returns the original regex pattern string.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }
}

// ----------------------------------------------------------------------------
// Explicit IANA `tzdb` Zoned Timestamp
// ----------------------------------------------------------------------------

/// Validation errors for [`ExplicitTzdbTime`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TzdbError {
    EmptyZoneId,
    InvalidIanaZoneId { zone_id: String },
    InvalidTzdbVersion { version: String },
    OffsetOutOfRange { offset_minutes: i16 },
}

impl fmt::Display for TzdbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyZoneId => write!(f, "explicit IANA timezone identifier cannot be empty"),
            Self::InvalidIanaZoneId { zone_id } => {
                write!(f, "invalid IANA timezone identifier `{zone_id}`")
            }
            Self::InvalidTzdbVersion { version } => {
                write!(
                    f,
                    "invalid IANA tzdb version tag `{version}` (expected YYYY[a-z])"
                )
            }
            Self::OffsetOutOfRange { offset_minutes } => write!(
                f,
                "UTC offset {offset_minutes} minutes is outside valid range -720..=840"
            ),
        }
    }
}

impl std::error::Error for TzdbError {}

/// Validates an IANA timezone identifier (e.g. `"UTC"`, `"Asia/Singapore"`, `"America/Indiana/Indianapolis"`).
pub fn validate_iana_zone_id(zone_id: &str) -> bool {
    if zone_id.is_empty() || zone_id.len() > 64 {
        return false;
    }
    if zone_id == "UTC" {
        return true;
    }
    let segments: Vec<&str> = zone_id.split('/').collect();
    if segments.len() < 2 || segments.len() > 3 {
        return false;
    }
    for seg in segments {
        if seg.is_empty() || seg == "." || seg == ".." {
            return false;
        }
        let Some(first) = seg.bytes().next() else {
            return false;
        };
        if !first.is_ascii_alphabetic() {
            return false;
        }
        if !seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+'))
        {
            return false;
        }
    }
    true
}

/// Validates an IANA `tzdb` release version tag (e.g. `"2026a"`, `"2025b"`).
pub fn validate_tzdb_version(version: &str) -> bool {
    let bytes = version.as_bytes();
    if bytes.len() != 5 {
        return false;
    }
    bytes[0..4].iter().all(|b| b.is_ascii_digit()) && bytes[4].is_ascii_lowercase()
}

/// Deterministic zoned timestamp requiring an explicit IANA zone ID and `tzdb` version tag.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExplicitTzdbTime {
    pub epoch_seconds: i64,
    pub iana_zone: String,
    pub tzdb_version: String,
    pub utc_offset_minutes: i16,
}

impl ExplicitTzdbTime {
    /// Constructs a validated [`ExplicitTzdbTime`], rejecting ambient or malformed zones.
    pub fn new(
        epoch_seconds: i64,
        iana_zone: &str,
        tzdb_version: &str,
        utc_offset_minutes: i16,
    ) -> Result<Self, TzdbError> {
        if iana_zone.is_empty() {
            return Err(TzdbError::EmptyZoneId);
        }
        if !validate_iana_zone_id(iana_zone) {
            return Err(TzdbError::InvalidIanaZoneId {
                zone_id: iana_zone.to_string(),
            });
        }
        if !validate_tzdb_version(tzdb_version) {
            return Err(TzdbError::InvalidTzdbVersion {
                version: tzdb_version.to_string(),
            });
        }
        if !(-720..=840).contains(&utc_offset_minutes) {
            return Err(TzdbError::OffsetOutOfRange {
                offset_minutes: utc_offset_minutes,
            });
        }
        Ok(Self {
            epoch_seconds,
            iana_zone: iana_zone.to_string(),
            tzdb_version: tzdb_version.to_string(),
            utc_offset_minutes,
        })
    }

    /// Formats the timestamp as canonical RFC-3339 with explicit IANA zone and `tzdb` tag:
    /// `YYYY-MM-DDTHH:MM:SS+HH:MM[Area/Location|tzdb=YYYYx]`.
    pub fn format_canonical(&self) -> String {
        let local_secs = self
            .epoch_seconds
            .saturating_add(i64::from(self.utc_offset_minutes) * 60);
        let days = local_secs.div_euclid(86_400);
        let rem = local_secs.rem_euclid(86_400);
        let hour = rem / 3_600;
        let minute = (rem % 3_600) / 60;
        let second = rem % 60;

        let (year, month, day) = civil_from_unix_days(days);
        let sign = if self.utc_offset_minutes < 0 {
            '-'
        } else {
            '+'
        };
        let abs_off = self.utc_offset_minutes.unsigned_abs();
        let off_h = abs_off / 60;
        let off_m = abs_off % 60;

        format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{sign}{off_h:02}:{off_m:02}[{}|tzdb={}]",
            self.iana_zone, self.tzdb_version
        )
    }
}

/// Pure-integer civil date conversion from Unix epoch days (Howard Hinnant algorithm).
fn civil_from_unix_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

// ============================================================================
// DIMENSION #50: API Deprecation Sunset Lifecycle Gate & AI Symbol Skeleton
// ============================================================================

/// Declarative 3-phase deprecation and sunset policy for a public Gift API symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeprecationPolicy {
    pub symbol: String,
    pub since_edition: GiftEdition,
    pub deny_in_new_edition: GiftEdition,
    pub sunset_edition: GiftEdition,
    pub replacement: String,
    pub rationale: String,
}

/// Outcome of evaluating a symbol callsite against its [`DeprecationPolicy`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeprecationVerdict {
    Active,
    Warn {
        symbol: String,
        replacement: String,
        sunset_edition: GiftEdition,
    },
    DenyInNew {
        symbol: String,
        replacement: String,
        sunset_edition: GiftEdition,
    },
    HardError {
        symbol: String,
        replacement: String,
        sunset_edition: GiftEdition,
    },
}

/// Validation error for malformed [`DeprecationPolicy`] lifecycles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeprecationPolicyError {
    NonMonotonicLifecycle { symbol: String },
}

impl fmt::Display for DeprecationPolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonMonotonicLifecycle { symbol } => write!(
                f,
                "deprecation policy for `{symbol}` must satisfy since <= deny_in_new <= sunset"
            ),
        }
    }
}

impl std::error::Error for DeprecationPolicyError {}

/// Validates that `since_edition <= deny_in_new_edition <= sunset_edition`.
pub fn validate_deprecation_policy(
    policy: &DeprecationPolicy,
) -> Result<(), DeprecationPolicyError> {
    if policy.since_edition <= policy.deny_in_new_edition
        && policy.deny_in_new_edition <= policy.sunset_edition
    {
        Ok(())
    } else {
        Err(DeprecationPolicyError::NonMonotonicLifecycle {
            symbol: policy.symbol.clone(),
        })
    }
}

/// Evaluates the 3-phase API deprecation sunset lifecycle (`Warn -> DenyInNew -> HardError`).
pub fn check_deprecation_sunset(
    policy: &DeprecationPolicy,
    current_edition: GiftEdition,
    is_new_code: bool,
) -> Result<DeprecationVerdict, DeprecationPolicyError> {
    validate_deprecation_policy(policy)?;

    if current_edition >= policy.sunset_edition {
        return Ok(DeprecationVerdict::HardError {
            symbol: policy.symbol.clone(),
            replacement: policy.replacement.clone(),
            sunset_edition: policy.sunset_edition,
        });
    }
    if current_edition >= policy.deny_in_new_edition && is_new_code {
        return Ok(DeprecationVerdict::DenyInNew {
            symbol: policy.symbol.clone(),
            replacement: policy.replacement.clone(),
            sunset_edition: policy.sunset_edition,
        });
    }
    if current_edition >= policy.since_edition {
        return Ok(DeprecationVerdict::Warn {
            symbol: policy.symbol.clone(),
            replacement: policy.replacement.clone(),
            sunset_edition: policy.sunset_edition,
        });
    }
    Ok(DeprecationVerdict::Active)
}

/// Callsite reference audited by [`audit_callsites_against_sunset`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallsiteRef {
    pub symbol: String,
    pub file: String,
    pub line: usize,
    pub is_new_code: bool,
}

/// Batch-evaluates callsites against a deterministic `BTreeMap` deprecation policy registry.
pub fn audit_callsites_against_sunset(
    policies: &BTreeMap<String, DeprecationPolicy>,
    callsites: &[CallsiteRef],
    current_edition: GiftEdition,
) -> Result<Vec<(CallsiteRef, DeprecationVerdict)>, DeprecationPolicyError> {
    let mut results: Vec<(CallsiteRef, DeprecationVerdict)> = Vec::new();
    for callsite in callsites {
        if let Some(policy) = policies.get(&callsite.symbol) {
            let verdict = check_deprecation_sunset(policy, current_edition, callsite.is_new_code)?;
            results.push((callsite.clone(), verdict));
        } else {
            results.push((callsite.clone(), DeprecationVerdict::Active));
        }
    }
    Ok(results)
}

// ----------------------------------------------------------------------------
// On-Demand AI Symbol Skeleton Summarizer
// ----------------------------------------------------------------------------

/// Token-bounded symbol, signature, and contract skeleton produced for AI context windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSkeletonSummary {
    pub skeleton: String,
    pub estimated_tokens: usize,
    pub included_symbols: Vec<String>,
    pub omitted_symbols: usize,
    pub original_bytes: usize,
    pub skeleton_bytes: usize,
}

fn estimate_token_count(text: &str) -> usize {
    let mut count = 0usize;
    let mut in_word = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            in_word = false;
        } else if ch.is_alphanumeric() || ch == '_' {
            if !in_word {
                count += 1;
                in_word = true;
            }
        } else {
            count += 1;
            in_word = false;
        }
    }
    count
}

fn is_contract_line(trimmed: &str) -> bool {
    trimmed.starts_with("requires ")
        || trimmed.starts_with("ensures ")
        || trimmed.starts_with("invariant ")
        || trimmed.starts_with("with ")
}

fn is_item_header_line(trimmed: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "pub fn ",
        "fn ",
        "pub pure fn ",
        "pure fn ",
        "pub type ",
        "type ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "pub design ",
        "design ",
        "pub effect ",
        "effect ",
        "pub protocol ",
        "protocol ",
        "pub const ",
        "const ",
        "pub mod ",
        "mod ",
    ];
    PREFIXES.iter().any(|p| trimmed.starts_with(p))
}

fn count_braces_in_line(line: &str) -> (usize, usize) {
    let mut opens = 0usize;
    let mut closes = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if !in_str && i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'/' {
            break;
        }
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => opens += 1,
                b'}' => closes += 1,
                _ => {}
            }
        }
        i += 1;
    }
    (opens, closes)
}

/// Strips implementation bodies from Gift source code to produce a token-bounded
/// symbol, signature, and contract skeleton suitable for on-demand AI context loading.
pub fn generate_ai_symbol_skeleton(source: &str, max_tokens: usize) -> AiSkeletonSummary {
    let lines: Vec<&str> = source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    let mut extracted_items: Vec<(Option<String>, String)> = Vec::new();
    let mut pending_doc: Option<String> = None;
    let mut idx = 0usize;

    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.is_empty() {
            pending_doc = None;
            idx += 1;
            continue;
        }
        if trimmed.starts_with("///") {
            if pending_doc.is_none() {
                pending_doc = Some(trimmed.to_string());
            }
            idx += 1;
            continue;
        }
        if is_item_header_line(trimmed) {
            let symbol = extract_symbol_from_declaration_line(trimmed);
            let mut item_lines: Vec<String> = Vec::new();
            if let Some(doc) = pending_doc.take() {
                item_lines.push(doc);
            }

            let is_fn_like = trimmed.starts_with("pub fn ")
                || trimmed.starts_with("fn ")
                || trimmed.starts_with("pub pure fn ")
                || trimmed.starts_with("pure fn ");

            // Collect signature + contract lines until opening `{` or terminating `;`.
            let mut depth = 0isize;
            let mut found_body = false;

            while idx < lines.len() {
                let cur = lines[idx].trim();
                let (opens, closes) = count_braces_in_line(cur);

                if !found_body {
                    if is_fn_like && opens > 0 {
                        if let Some(brace_pos) = cur.find('{') {
                            let header_part = cur[..brace_pos].trim_end();
                            if !header_part.is_empty() {
                                item_lines.push(format!("{header_part} {{ /* ... */ }}"));
                            } else if let Some(last) = item_lines.last_mut() {
                                last.push_str(" { /* ... */ }");
                            }
                        }
                        depth += (opens as isize) - (closes as isize);
                        found_body = true;
                        idx += 1;
                        if depth <= 0 {
                            break;
                        }
                        continue;
                    } else {
                        item_lines.push(cur.to_string());
                        depth += (opens as isize) - (closes as isize);
                        idx += 1;
                        if opens > 0 {
                            found_body = true;
                            if depth <= 0 {
                                break;
                            }
                        } else if cur.ends_with(';')
                            || (!is_fn_like
                                && idx < lines.len()
                                && !is_contract_line(lines[idx].trim())
                                && !lines[idx].trim().starts_with('{'))
                        {
                            break;
                        }
                        continue;
                    }
                } else {
                    if !is_fn_like {
                        // Preserve type/struct/enum/design/protocol fields & contract lines.
                        let next_depth = depth + (opens as isize) - (closes as isize);
                        if depth <= 1 || is_contract_line(cur) || next_depth == 0 {
                            item_lines.push(lines[idx].to_string());
                        }
                        depth = next_depth;
                    } else {
                        depth += (opens as isize) - (closes as isize);
                    }
                    idx += 1;
                    if depth <= 0 {
                        break;
                    }
                }
            }

            extracted_items.push((symbol, item_lines.join("\n")));
            continue;
        }

        pending_doc = None;
        idx += 1;
    }

    let mut out_chunks: Vec<String> = Vec::new();
    let mut included_symbols: Vec<String> = Vec::new();
    let mut used_tokens = 0usize;
    let mut omitted_symbols = 0usize;

    for (sym, chunk) in extracted_items {
        let chunk_tokens = estimate_token_count(&chunk);
        if used_tokens + chunk_tokens <= max_tokens
            || (out_chunks.is_empty() && max_tokens > 0 && chunk_tokens <= max_tokens)
        {
            used_tokens += chunk_tokens;
            if let Some(name) = sym {
                included_symbols.push(name);
            }
            out_chunks.push(chunk);
        } else {
            omitted_symbols += 1;
        }
    }

    if omitted_symbols > 0 {
        let notice =
            format!("// ... {omitted_symbols} item(s) omitted (token budget {max_tokens} reached)");
        used_tokens += estimate_token_count(&notice);
        out_chunks.push(notice);
    }

    let skeleton = out_chunks.join("\n\n");
    let skeleton_bytes = skeleton.len();

    AiSkeletonSummary {
        skeleton,
        estimated_tokens: used_tokens,
        included_symbols,
        omitted_symbols,
        original_bytes: source.len(),
        skeleton_bytes,
    }
}

// ============================================================================
// UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dim47_lossless_cst_migration_preserves_comments_and_strings() {
        let src = r#"/// Doc comment mentioning legacy_eff(x) and tz_implicit(y) must stay intact.
// Line comment: legacy_handle legacy_match
fn boot() {
    let note = "legacy_eff(x) and legacy_match inside string literal";
    let a = legacy_eff(io);
    let b = tz_implicit("Asia/Singapore");
    legacy_handle a {
        legacy_match b { _ => 0 }
    }
}
"#;
        let report = migrate_source_lossless(src, GiftEdition::E2026, GiftEdition::E2032, None)
            .expect("migration E2026 -> E2032 must succeed");
        assert!(report.idempotent_verified);
        assert_eq!(report.unified_hir_edition_tag, UNIFIED_HIR_EDITION_TAG);
        assert_eq!(report.applied.len(), 4);
        assert!(report.migrated_source.contains(
            "/// Doc comment mentioning legacy_eff(x) and tz_implicit(y) must stay intact."
        ));
        assert!(
            report
                .migrated_source
                .contains("// Line comment: legacy_handle legacy_match")
        );
        assert!(
            report
                .migrated_source
                .contains("\"legacy_eff(x) and legacy_match inside string literal\"")
        );
        assert!(report.migrated_source.contains("let a = eff(io);"));
        assert!(
            report
                .migrated_source
                .contains("let b = tz_explicit(\"Asia/Singapore\");")
        );
        assert!(report.migrated_source.contains("handle a {"));
        assert!(report.migrated_source.contains("match b { _ => 0 }"));

        // Explicit idempotence check via second call.
        let second = migrate_source_lossless(
            &report.migrated_source,
            GiftEdition::E2026,
            GiftEdition::E2032,
            None,
        )
        .expect("re-running migration must be idempotent");
        assert_eq!(second.migrated_source, report.migrated_source);
        assert!(second.applied.is_empty());
    }

    #[test]
    fn test_dim47_rejects_backwards_edition_migration() {
        let err =
            migrate_source_lossless("fn f() {}", GiftEdition::E2032, GiftEdition::E2026, None)
                .expect_err("backwards migration must fail");
        assert_eq!(
            err,
            MigrationError::NonMonotonicTransition {
                from: GiftEdition::E2032,
                to: GiftEdition::E2026,
            }
        );
    }

    #[test]
    fn test_dim48_extracts_doctests_from_doc_comments_with_exact_line_anchors() {
        let src = "\
/// Transfers funds atomically.
///
/// ```gift
/// let x = transfer(10);
/// assert(x == 10);
/// ```
///
/// ```gift,proof
/// invariant balance >= 0
/// ```
pub fn transfer(amount: Int) -> Int {
    amount
}
";
        let blocks = extract_doctest_blocks(src, DocTestOrigin::DocComment)
            .expect("doctest extraction must succeed");
        assert_eq!(blocks.len(), 2);

        assert_eq!(blocks[0].attached_symbol.as_deref(), Some("transfer"));
        assert_eq!(blocks[0].mode, DocTestMode::Run);
        assert_eq!(blocks[0].start_line, 3);
        assert_eq!(blocks[0].end_line, 6);
        assert_eq!(blocks[0].line_anchors, vec![4, 5]);
        assert_eq!(blocks[0].code, "let x = transfer(10);\nassert(x == 10);");

        assert_eq!(blocks[1].mode, DocTestMode::ProofCheck);
        assert_eq!(blocks[1].start_line, 8);
        assert_eq!(blocks[1].end_line, 10);
        assert_eq!(blocks[1].line_anchors, vec![9]);
    }

    #[test]
    fn test_dim48_rejects_unclosed_fence_in_markdown() {
        let md = "# Guide\n\n```gift\nlet a = 1;\n";
        let err = extract_doctest_blocks(md, DocTestOrigin::MarkdownFile)
            .expect_err("unclosed fence must error");
        assert_eq!(err, DocTestExtractError::UnclosedFence { open_line: 3 });
    }

    #[test]
    fn test_dim49_unicode_nfc_and_trojan_source_bidi_guard() {
        // Valid NFC identifier (precomposed é = U+00E9).
        assert!(check_unicode_nfc_and_bidi("fn caf\u{00E9}() -> Int { 1 }").is_ok());

        // Non-NFC NFD identifier (e + U+0301 combining acute accent).
        let nfd_err = check_unicode_nfc_and_bidi("fn cafe\u{0301}() -> Int { 1 }")
            .expect_err("non-NFC identifier must be rejected");
        assert_eq!(nfd_err.len(), 1);
        assert_eq!(
            nfd_err[0],
            UnicodeGuardViolation::NonNfcIdentifier {
                line: 1,
                column: 4,
                found: "cafe\u{0301}".to_string(),
                nfc_canonical: "caf\u{00E9}".to_string(),
            }
        );

        // Trojan Source RLO (U+202E) inside a comment must still be rejected.
        let bidi_err = check_unicode_nfc_and_bidi("// comment \u{202E} evil\nfn ok() {}")
            .expect_err("Bidi override control must be rejected");
        assert_eq!(
            bidi_err[0],
            UnicodeGuardViolation::BidiControl {
                line: 1,
                column: 12,
                codepoint: 0x202E,
            }
        );
    }

    #[test]
    fn test_dim49_linear_dfa_regex_zero_redos_and_backref_rejection() {
        // Classic catastrophic backtracking pattern `(a+)+b` against adversarial input.
        let re = LinearDfaRegex::compile("^(a+)+b$").expect("compile must succeed");
        let evil_input = format!("{}c", "a".repeat(5_000));
        assert!(!re.is_match(&evil_input));
        assert!(re.is_match("aaaaab"));

        // Character class + alternation + unanchored match.
        let email_like =
            LinearDfaRegex::compile("[a-z0-9_]+@(gift|lang)\\.dev").expect("compile must succeed");
        assert!(email_like.is_match("contact: dev_01@gift.dev!"));
        assert!(!email_like.is_match("contact: dev_01@other.org"));

        // Backreferences must be rejected.
        let backref_err =
            LinearDfaRegex::compile("(a)\\1").expect_err("backreference must be rejected");
        assert_eq!(
            backref_err,
            RegexCompileError::UnsupportedBackreference { pos: 3 }
        );
    }

    #[test]
    fn test_dim49_explicit_iana_tzdb_time() {
        let ts = ExplicitTzdbTime::new(1_764_201_600, "Asia/Singapore", "2026a", 480)
            .expect("valid explicit tzdb timestamp");
        assert_eq!(
            ts.format_canonical(),
            "2025-11-27T08:00:00+08:00[Asia/Singapore|tzdb=2026a]"
        );

        assert_eq!(
            ExplicitTzdbTime::new(0, "", "2026a", 0),
            Err(TzdbError::EmptyZoneId)
        );
        assert_eq!(
            ExplicitTzdbTime::new(0, "Local", "2026a", 0),
            Err(TzdbError::InvalidIanaZoneId {
                zone_id: "Local".to_string()
            })
        );
        assert_eq!(
            ExplicitTzdbTime::new(0, "UTC", "2026", 0),
            Err(TzdbError::InvalidTzdbVersion {
                version: "2026".to_string()
            })
        );
    }

    #[test]
    fn test_dim50_deprecation_sunset_lifecycle_gate() {
        let policy = DeprecationPolicy {
            symbol: "std.time.now_local".to_string(),
            since_edition: GiftEdition::E2026,
            deny_in_new_edition: GiftEdition::E2029,
            sunset_edition: GiftEdition::E2032,
            replacement: "std.time.now_tzdb".to_string(),
            rationale: "Ambient host local time violates deterministic replay.".to_string(),
        };

        // E2026: Warn for both legacy and new code.
        assert!(matches!(
            check_deprecation_sunset(&policy, GiftEdition::E2026, false),
            Ok(DeprecationVerdict::Warn { .. })
        ));
        // E2029: Warn for legacy code, DenyInNew for new code.
        assert!(matches!(
            check_deprecation_sunset(&policy, GiftEdition::E2029, false),
            Ok(DeprecationVerdict::Warn { .. })
        ));
        assert!(matches!(
            check_deprecation_sunset(&policy, GiftEdition::E2029, true),
            Ok(DeprecationVerdict::DenyInNew { .. })
        ));
        // E2032: HardError unconditionally.
        assert!(matches!(
            check_deprecation_sunset(&policy, GiftEdition::E2032, false),
            Ok(DeprecationVerdict::HardError { .. })
        ));
    }

    #[test]
    fn test_dim50_ai_symbol_skeleton_strips_bodies_and_respects_budget() {
        let src = r#"
/// Computes deterministic fee in minor currency units.
/// Additional detail line omitted from compact skeleton.
pub pure fn compute_fee(amount: Int, bps: Int) -> Int
  requires amount >= 0
  ensures result >= 0
{
    let raw = amount * bps;
    let rounded = (raw + 5000) / 10000;
    rounded
}

/// Applies settlement transition.
pub fn settle(ledger: Ledger, tx_id: Id) -> Result<Receipt, Err> {
    let entry = ledger.load(tx_id)?;
    ledger.commit(entry)
}
"#;
        let full_summary = generate_ai_symbol_skeleton(src, 200);
        assert_eq!(full_summary.included_symbols, vec!["compute_fee", "settle"]);
        assert_eq!(full_summary.omitted_symbols, 0);
        assert!(full_summary.skeleton.contains("requires amount >= 0"));
        assert!(full_summary.skeleton.contains("ensures result >= 0"));
        assert!(full_summary.skeleton.contains("{ /* ... */ }"));
        assert!(!full_summary.skeleton.contains("rounded"));
        assert!(!full_summary.skeleton.contains("ledger.commit"));
        assert!(full_summary.skeleton_bytes < full_summary.original_bytes);

        // Tight token budget includes first symbol and cleanly omits the second.
        let tight = generate_ai_symbol_skeleton(src, 60);
        assert_eq!(tight.included_symbols, vec!["compute_fee"]);
        assert_eq!(tight.omitted_symbols, 1);
        assert!(tight.skeleton.contains("1 item(s) omitted"));
    }
}
