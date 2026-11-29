// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
#![forbid(unsafe_code)]

//! Unified SOTA Wheel Production Bridge Layer (`#[cfg(feature = "sota-wheels")]`)
//! and Zero-Dependency Offline Kernel Implementations.
//!
//! This module defines three canonical trait facades for the Gift P-1 frontend:
//!
//!   [`CanonicalLexerBackend`]: lexical scanning producing [`LexOutput`].
//!
//!   [`CanonicalDiagnosticRenderer`]: deterministic source-snippet diagnostic rendering.
//!
//!   [`CanonicalIncrementalQueryEngine`]: memoized incremental file query & GFI1 early-cutoff tracking.
//!
//! Two backends share the exact same trait contracts and test suite:
//!
//!   **Default offline zero-dependency kernel** (always compiled):
//!
//!   [`OfflineV27LexerBackend`] -> directly delegates to [`crate::v27_unified_lexer::lex`]
//!
//!   [`OfflineDeterministicDiagnosticRenderer`] -> pure-`std` deterministic snippet renderer
//!
//!   [`OfflineIncrementalQueryEngine`] -> [`crate::salsa_incremental_engine::IncrementalDb`] + memoized `BTreeMap`
//!
//!   **Production SOTA wheels** (`#[cfg(feature = "sota-wheels")]`):
//!
//!   [`LogosDfaLexerBackend`] -> `logos` DFA-accelerated lexer with 1:1 `v27_unified_lexer` parity
//!
//!   [`MietteDiagnosticRenderer`] -> `miette` structured source-snippet diagnostic renderer
//!
//!   [`SalsaIncrementalQueryEngine`] -> `salsa` memoized incremental query database
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (zero hash-randomized maps/sets)

use crate::salsa_incremental_engine::{IncrementalDb, IncrementalStats, InterfaceHashes};
use crate::unified_lexer::{LexDiagnostic, LexOutput, Span, TokenKind, lex as v27_lex};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;

// ============================================================================
// 1. Canonical Bridge Manifest & Shared Value Types
// ============================================================================

/// Runtime-visible manifest describing which backend implementations are active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SotaBridgeManifest {
    pub sota_wheels_enabled: bool,
    pub lexer_backend: &'static str,
    pub diagnostic_renderer: &'static str,
    pub incremental_engine: &'static str,
}

/// Returns the active bridge manifest for the current feature configuration.
pub const fn active_bridge_manifest() -> SotaBridgeManifest {
    #[cfg(feature = "sota-wheels")]
    {
        SotaBridgeManifest {
            sota_wheels_enabled: true,
            lexer_backend: "logos-dfa",
            diagnostic_renderer: "miette-narratable",
            incremental_engine: "salsa-memoized",
        }
    }
    #[cfg(not(feature = "sota-wheels"))]
    {
        SotaBridgeManifest {
            sota_wheels_enabled: false,
            lexer_backend: "offline-v27",
            diagnostic_renderer: "offline-deterministic",
            incremental_engine: "offline-gfi1",
        }
    }
}

/// Diagnostic severity level shared across offline and `miette` renderers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Advice,
}

impl DiagnosticSeverity {
    /// Canonical lowercase label for deterministic plain-text headers.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Advice => "advice",
        }
    }
}

/// Source-span label attached to a [`CanonicalDiagnostic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticLabel {
    /// Zero-based UTF-8 byte offset into `source_text`.
    pub span_start: usize,
    /// Byte length of the highlighted slice (`0` renders a single-column caret).
    pub span_len: usize,
    /// Human-readable annotation displayed next to the span underline.
    pub message: String,
    /// Whether this label is the primary diagnostic anchor.
    pub primary: bool,
}

impl DiagnosticLabel {
    /// Creates a primary span label.
    pub fn primary(span_start: usize, span_len: usize, message: impl Into<String>) -> Self {
        Self {
            span_start,
            span_len,
            message: message.into(),
            primary: true,
        }
    }

    /// Creates a secondary context span label.
    pub fn secondary(span_start: usize, span_len: usize, message: impl Into<String>) -> Self {
        Self {
            span_start,
            span_len,
            message: message.into(),
            primary: false,
        }
    }
}

/// Canonical structured diagnostic payload consumed by [`CanonicalDiagnosticRenderer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalDiagnostic {
    pub code: String,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub source_name: String,
    pub source_text: String,
    pub labels: Vec<DiagnosticLabel>,
    pub help: Option<String>,
}

impl CanonicalDiagnostic {
    /// Converts a [`LexDiagnostic`] from `v27_unified_lexer` into a [`CanonicalDiagnostic`].
    pub fn from_lex_diagnostic(
        source_name: impl Into<String>,
        source_text: impl Into<String>,
        diag: &LexDiagnostic,
    ) -> Self {
        let start = diag.span.start as usize;
        let end = diag.span.end as usize;
        let len = end.saturating_sub(start).max(1);
        Self {
            code: diag.code.to_string(),
            severity: DiagnosticSeverity::Error,
            message: diag.message.clone(),
            source_name: source_name.into(),
            source_text: source_text.into(),
            labels: vec![DiagnosticLabel::primary(start, len, diag.message.clone())],
            help: None,
        }
    }

    /// Attaches an optional remediation hint to this diagnostic.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}

/// Memoized per-file summary returned by [`CanonicalIncrementalQueryEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncrementalFileSummary {
    pub path: String,
    pub revision: u64,
    /// Number of non-`Eof` tokens produced by canonical lexing.
    pub token_count: usize,
    /// Number of lexical diagnostics produced for this file.
    pub diagnostic_count: usize,
    /// `GFI1` 4-hash interface digest (`ast_hash`, `sig_hash`, `effect_hash`, `proof_hash`).
    pub interface_hashes: InterfaceHashes,
}

/// Deterministic mutation outcome returned by [`CanonicalIncrementalQueryEngine::upsert_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncrementalUpdateOutcome {
    pub stats: IncrementalStats,
    pub recompiled_paths: Vec<String>,
    pub global_revision: u64,
}

// ============================================================================
// 2. Unified Trait Facades
// ============================================================================

/// Unified lexer backend contract shared by the offline `v27_unified_lexer` kernel
/// and the `#[cfg(feature = "sota-wheels")]` `logos` DFA adapter.
pub trait CanonicalLexerBackend {
    /// Static identifier of this lexer backend.
    fn backend_name(&self) -> &'static str;

    /// Lexes Gift P-1 source code into canonical [`LexOutput`].
    fn lex_source(&self, source: &str) -> LexOutput;
}

/// Unified diagnostic renderer contract shared by the offline deterministic renderer
/// and the `#[cfg(feature = "sota-wheels")]` `miette` renderer.
pub trait CanonicalDiagnosticRenderer {
    /// Static identifier of this diagnostic renderer.
    fn renderer_name(&self) -> &'static str;

    /// Renders a single [`CanonicalDiagnostic`] into a deterministic UTF-8 report string.
    fn render_diagnostic(&self, diagnostic: &CanonicalDiagnostic) -> String;

    /// Renders a batch of diagnostics in order, separated by blank lines.
    fn render_batch(&self, diagnostics: &[CanonicalDiagnostic]) -> String {
        let mut out = String::new();
        for (idx, diag) in diagnostics.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            out.push_str(&self.render_diagnostic(diag));
        }
        out
    }
}

/// Unified incremental query engine contract shared by the offline `GFI1` kernel
/// and the `#[cfg(feature = "sota-wheels")]` `salsa` memoized database.
pub trait CanonicalIncrementalQueryEngine {
    /// Static identifier of this incremental query engine.
    fn engine_name(&self) -> &'static str;

    /// Inserts or updates a tracked source file and returns invalidation statistics.
    fn upsert_file(&mut self, path: &str, source: &str) -> IncrementalUpdateOutcome;

    /// Queries the memoized summary for a tracked source file.
    fn query_file_summary(&self, path: &str) -> Option<IncrementalFileSummary>;

    /// Returns the current global revision counter.
    fn global_revision(&self) -> u64;

    /// Returns the cumulative number of compilations recorded for `path`.
    fn compile_count(&self, path: &str) -> u64;

    /// Returns all tracked file paths in deterministic lexicographic order.
    fn tracked_paths(&self) -> Vec<String>;
}

// ============================================================================
// 3. Shared Deterministic LineIndex Helper
// ============================================================================

/// Pure-`std` byte-offset to 1-based `(line, col)` index matching `v27_unified_lexer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineIndex {
    line_starts: Vec<usize>,
    source_len: usize,
}

impl LineIndex {
    /// Builds a deterministic line-start table for `source`.
    pub fn new(source: &str) -> Self {
        let mut line_starts = vec![0usize];
        for (idx, &b) in source.as_bytes().iter().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self {
            line_starts,
            source_len: source.len(),
        }
    }

    /// Converts a byte offset into 1-based `(line, col)` coordinates.
    pub fn line_col(&self, byte_offset: usize) -> (u32, u32) {
        let clamped = byte_offset.min(self.source_len);
        let line_idx = self
            .line_starts
            .partition_point(|&start| start <= clamped)
            .saturating_sub(1);
        let line_start = self.line_starts[line_idx];
        (
            (line_idx + 1) as u32,
            (clamped.saturating_sub(line_start) + 1) as u32,
        )
    }

    /// Extracts the 1-based line text without trailing `\r` or `\n`.
    pub fn line_text<'a>(&self, source: &'a str, line_1based: u32) -> &'a str {
        let idx = line_1based.saturating_sub(1) as usize;
        let Some(&start) = self.line_starts.get(idx) else {
            return "";
        };
        let end = self
            .line_starts
            .get(idx + 1)
            .copied()
            .unwrap_or(source.len());
        let slice = source.get(start..end).unwrap_or("");
        slice.trim_end_matches(['\r', '\n'])
    }

    /// Builds a [`Span`] from a byte range `[start, end)`.
    pub fn span(&self, start: usize, end: usize) -> Span {
        let (line, col) = self.line_col(start);
        Span::new(start as u32, end as u32, line, col)
    }
}

/// Counts non-`Eof` tokens and lexical diagnostics for a source buffer using `backend`.
fn evaluate_lex_metrics<B: CanonicalLexerBackend>(backend: &B, source: &str) -> (usize, usize) {
    let lex_out = backend.lex_source(source);
    let token_count = lex_out
        .tokens
        .iter()
        .filter(|tok| tok.kind != TokenKind::Eof)
        .count();
    (token_count, lex_out.diagnostics.len())
}

// ============================================================================
// 4. Default Zero-Dependency Offline Kernel Implementations
// ============================================================================

/// Zero-dependency offline lexer backend directly delegating to [`crate::v27_unified_lexer::lex`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OfflineV27LexerBackend;

impl OfflineV27LexerBackend {
    pub const fn new() -> Self {
        Self
    }
}

impl CanonicalLexerBackend for OfflineV27LexerBackend {
    fn backend_name(&self) -> &'static str {
        "offline-v27"
    }

    fn lex_source(&self, source: &str) -> LexOutput {
        v27_lex(source)
    }
}

/// Zero-dependency deterministic plain-text source-snippet diagnostic renderer.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OfflineDeterministicDiagnosticRenderer;

impl OfflineDeterministicDiagnosticRenderer {
    pub const fn new() -> Self {
        Self
    }
}

impl CanonicalDiagnosticRenderer for OfflineDeterministicDiagnosticRenderer {
    fn renderer_name(&self) -> &'static str {
        "offline-deterministic"
    }

    fn render_diagnostic(&self, diagnostic: &CanonicalDiagnostic) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "{}[{}]: {}",
            diagnostic.severity.as_str(),
            diagnostic.code,
            diagnostic.message
        );

        let index = LineIndex::new(&diagnostic.source_text);
        if let Some(anchor) = diagnostic
            .labels
            .iter()
            .find(|lbl| lbl.primary)
            .or_else(|| diagnostic.labels.first())
        {
            let (line, col) = index.line_col(anchor.span_start);
            let _ = writeln!(out, "  --> {}:{}:{}", diagnostic.source_name, line, col);
        } else {
            let _ = writeln!(out, "  --> {}", diagnostic.source_name);
        }

        if !diagnostic.labels.is_empty() {
            let max_line = diagnostic
                .labels
                .iter()
                .map(|lbl| index.line_col(lbl.span_start).0)
                .max()
                .unwrap_or(1);
            let gutter_width = max_line.to_string().len();
            let pad = " ".repeat(gutter_width);

            let _ = writeln!(out, "{pad} |");
            for label in &diagnostic.labels {
                let (line, col) = index.line_col(label.span_start);
                let line_str = index.line_text(&diagnostic.source_text, line);
                let _ = writeln!(out, "{line:>gutter_width$} | {line_str}");

                // Compute display offset in UTF-8 characters up to the byte column.
                let byte_col_0 = col.saturating_sub(1) as usize;
                let clamped_col = clamp_char_boundary(line_str, byte_col_0);
                let char_indent = line_str[..clamped_col].chars().count();

                let remaining = &line_str[clamped_col..];
                let clamped_end = clamp_char_boundary(remaining, label.span_len);
                let caret_count = remaining[..clamped_end].chars().count().max(1);
                let caret_char = if label.primary { '^' } else { '-' };
                let carets: String = std::iter::repeat_n(caret_char, caret_count).collect();
                let spaces = " ".repeat(char_indent);

                if label.message.is_empty() {
                    let _ = writeln!(out, "{pad} | {spaces}{carets}");
                } else {
                    let _ = writeln!(out, "{pad} | {spaces}{carets} {}", label.message);
                }
            }
            let _ = writeln!(out, "{pad} |");
        }

        if let Some(help) = &diagnostic.help {
            let _ = writeln!(out, "  = help: {help}");
        }

        out
    }
}

/// Clamps a byte index into `text` down to the nearest valid UTF-8 character boundary.
fn clamp_char_boundary(text: &str, mut byte_idx: usize) -> usize {
    if byte_idx >= text.len() {
        return text.len();
    }
    while byte_idx > 0 && !text.is_char_boundary(byte_idx) {
        byte_idx -= 1;
    }
    byte_idx
}

/// Returns `true` when `trimmed` begins with a top-level Gift P-1 declaration keyword
/// (`fn`, `type`, `effect`, or `design`) followed by whitespace.
fn starts_with_top_level_decl_keyword(trimmed: &str) -> bool {
    const KEYWORDS: [&str; 4] = ["fn", "type", "effect", "design"];
    for kw in KEYWORDS {
        if let Some(rest) = trimmed.strip_prefix(kw)
            && rest.starts_with(char::is_whitespace)
        {
            return true;
        }
    }
    false
}

/// Normalizes Gift P-1 source for [`IncrementalDb`]:
///
///   Terminates newline-delimited `module` and `use` header lines with `;` so module/import
///    declarations cleanly delimit from subsequent items.
///
///   Promotes top-level Gift P-1 declarations (`fn`, `type`, `effect`, `design`) without the
///    retired `pub` keyword to `pub <decl>` so [`IncrementalDb`] hashes their signatures into
///    `sig_hash` and propagates interface invalidation to dependent files.
fn normalize_headers_for_incremental_db(source: &str) -> String {
    let mut out = String::with_capacity(source.len().saturating_add(32));
    let mut brace_depth: usize = 0;

    for segment in source.split_inclusive('\n') {
        let (line, newline) = if let Some(stripped) = segment.strip_suffix("\r\n") {
            (stripped, "\r\n")
        } else if let Some(stripped) = segment.strip_suffix('\n') {
            (stripped, "\n")
        } else {
            (segment, "")
        };

        let (code_part, comment_part) = match line.find("//") {
            Some(pos) => (&line[..pos], &line[pos..]),
            None => (line, ""),
        };
        let trimmed_code = code_part.trim();
        let is_header = brace_depth == 0
            && (trimmed_code.starts_with("module ") || trimmed_code.starts_with("use "))
            && !trimmed_code.ends_with(';')
            && !trimmed_code.ends_with('{')
            && !trimmed_code.ends_with('}');
        let is_top_level_p1_decl =
            brace_depth == 0 && starts_with_top_level_decl_keyword(trimmed_code);

        if is_header {
            out.push_str(code_part.trim_end());
            out.push(';');
            if !comment_part.is_empty() {
                out.push(' ');
                out.push_str(comment_part);
            }
        } else if is_top_level_p1_decl {
            let trimmed_start = code_part.trim_start();
            let leading_ws_len = code_part.len().saturating_sub(trimmed_start.len());
            if let Some(leading_ws) = code_part.get(..leading_ws_len) {
                out.push_str(leading_ws);
            }
            out.push_str("pub ");
            out.push_str(trimmed_start);
            out.push_str(comment_part);
        } else {
            out.push_str(line);
        }
        out.push_str(newline);

        for ch in trimmed_code.chars() {
            match ch {
                '{' => brace_depth = brace_depth.saturating_add(1),
                '}' => brace_depth = brace_depth.saturating_sub(1),
                _ => {}
            }
        }
    }

    out
}

/// Zero-dependency offline incremental query engine backed by [`IncrementalDb`]
/// and deterministic `BTreeMap` memoization.
#[derive(Debug, Clone, Default)]
pub struct OfflineIncrementalQueryEngine {
    db: IncrementalDb,
    raw_sources: BTreeMap<String, String>,
    memo: BTreeMap<String, IncrementalFileSummary>,
}

impl OfflineIncrementalQueryEngine {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CanonicalIncrementalQueryEngine for OfflineIncrementalQueryEngine {
    fn engine_name(&self) -> &'static str {
        "offline-gfi1"
    }

    fn upsert_file(&mut self, path: &str, source: &str) -> IncrementalUpdateOutcome {
        self.raw_sources
            .insert(path.to_string(), source.to_string());
        let normalized = normalize_headers_for_incremental_db(source);
        let stats = self.db.set_file(path, &normalized);
        let recompiled_paths = self.db.last_recompiled().to_vec();
        let lexer = OfflineV27LexerBackend::new();

        for target in &recompiled_paths {
            if let Some(rev) = self.db.get_file(target) {
                let raw_src = self
                    .raw_sources
                    .get(target)
                    .map(String::as_str)
                    .unwrap_or(rev.source.as_str());
                let (token_count, diagnostic_count) = evaluate_lex_metrics(&lexer, raw_src);
                self.memo.insert(
                    target.clone(),
                    IncrementalFileSummary {
                        path: rev.path.clone(),
                        revision: rev.rev,
                        token_count,
                        diagnostic_count,
                        interface_hashes: rev.hashes,
                    },
                );
            }
        }

        IncrementalUpdateOutcome {
            stats,
            recompiled_paths,
            global_revision: self.db.global_rev(),
        }
    }

    fn query_file_summary(&self, path: &str) -> Option<IncrementalFileSummary> {
        self.memo.get(path).cloned()
    }

    fn global_revision(&self) -> u64 {
        self.db.global_rev()
    }

    fn compile_count(&self, path: &str) -> u64 {
        self.db.compile_count(path)
    }

    fn tracked_paths(&self) -> Vec<String> {
        self.db.files().keys().cloned().collect()
    }
}

// ============================================================================
// 5. Production SOTA Wheel Adapters (`#[cfg(feature = "sota-wheels")]`)
// ============================================================================

#[cfg(feature = "sota-wheels")]
pub mod sota_wheels {
    //! Production SOTA wheel adapters compiled when `feature = "sota-wheels"` is enabled:
    //! - [`LogosDfaLexerBackend`] (`logos` DFA lexical scanner)
    //! - [`MietteDiagnosticRenderer`] (`miette` snippet diagnostic renderer)
    //! - [`SalsaIncrementalQueryEngine`] (`salsa` memoized incremental query database)

    use crate::diagnostic_catalog_ssot::{ERR_E_SYN_FORBIDDEN_OPT_CHAIN, ERR_E_SYN_NO_AT_ATTR};
    const ERR_E_LEX_INVALID_ESCAPE: &str = "E-LEX-INVALID-ESCAPE";
    const ERR_E_LEX_UNEXPECTED_CHAR: &str = "E-LEX-UNEXPECTED-CHAR";
    const ERR_E_LEX_UNTERMINATED_COMMENT: &str = "E-LEX-UNTERMINATED-COMMENT";
    const ERR_E_LEX_UNTERMINATED_STRING: &str = "E-LEX-UNTERMINATED-STRING";

    use super::{
        CanonicalDiagnostic, CanonicalDiagnosticRenderer, CanonicalIncrementalQueryEngine,
        CanonicalLexerBackend, DiagnosticSeverity, IncrementalFileSummary,
        IncrementalUpdateOutcome, LineIndex, evaluate_lex_metrics,
    };
    use crate::salsa_incremental_engine::{IncrementalDb, InterfaceHashes};
    use crate::unified_lexer::{LexDiagnostic, LexOutput, Token, TokenKind};
    use logos::Logos;
    use miette::{
        LabeledSpan, MietteDiagnostic, NamedSource, NarratableReportHandler, Report, Severity,
        SourceSpan,
    };
    use proptest::prelude::Strategy;
    use proptest::string::string_regex;
    use proptest::test_runner::{Config, TestCaseError, TestRng, TestRunner};
    use rowan::{GreenNodeBuilder, Language, SyntaxKind, SyntaxNode, SyntaxToken};
    use salsa::Setter;
    use std::collections::BTreeMap;

    // ------------------------------------------------------------------------
    // 5.1 `logos` DFA Lexer Backend
    // ------------------------------------------------------------------------

    /// Compile-time DFA token table generated by `logos` matching Gift P-1 `v27_unified_lexer`.
    #[derive(Logos, Debug, Clone, Copy, PartialEq, Eq)]
    #[logos(skip r"[ \t\r\n\f]+")]
    #[logos(skip(r"//[^\n]*", allow_greedy = true))]
    enum LogosRawToken {
        // 16 global + 4 contextual + 2 loop-domain = 22 P-1 keywords (4 contextual keywords lex as Ident)
        #[token("type")]
        KwType,
        #[token("fn")]
        KwFn,
        #[token("always")]
        KwAlways,
        #[token("keep")]
        KwKeep,
        #[token("never")]
        KwNever,
        #[token("when")]
        KwWhen,
        #[token("else")]
        KwElse,
        #[token("check")]
        KwCheck,
        #[token("match")]
        KwMatch,
        #[token("for")]
        KwFor,
        #[token("port")]
        KwPort,
        #[token("bind")]
        KwBind,
        #[token("unit")]
        KwUnit,
        #[token("decide")]
        KwDecide,
        #[token("true")]
        KwTrue,
        #[token("false")]
        KwFalse,
        #[token("break")]
        KwBreak,
        #[token("continue")]
        KwContinue,

        // Single underscore vs general identifier
        #[token("_", priority = 3)]
        Underscore,
        #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*")]
        Ident,

        // Numeric & string starters
        #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*")]
        FloatLit,
        #[regex(r"[0-9][0-9_]*")]
        IntLit,
        #[token("\"")]
        StringStart,
        #[token("/*")]
        BlockCommentStart,

        // Multi-character operators & punctuation
        #[token("..=")]
        DotDotEq,
        #[token("..")]
        DotDot,
        #[token("<-")]
        ArrowLeft,
        #[token("+=")]
        PlusEq,
        #[token("-=")]
        MinusEq,
        #[token("->")]
        Arrow,
        #[token("=>")]
        FatArrow,
        #[token("==")]
        EqEq,
        #[token("!=")]
        BangEq,
        #[token("<=")]
        LtEq,
        #[token(">=")]
        GtEq,
        #[token("&&")]
        AndAnd,
        #[token("||")]
        OrOr,

        // Single-character delimiters & operators
        #[token("(")]
        LParen,
        #[token(")")]
        RParen,
        #[token("{")]
        LBrace,
        #[token("}")]
        RBrace,
        #[token("[")]
        LBracket,
        #[token("]")]
        RBracket,
        #[token(",")]
        Comma,
        #[token(":")]
        Colon,
        #[token(";")]
        Semicolon,
        #[token(".")]
        Dot,
        #[token("=")]
        Eq,
        #[token("<")]
        Lt,
        #[token(">")]
        Gt,
        #[token("!")]
        Bang,
        #[token("+")]
        Plus,
        #[token("-")]
        Minus,
        #[token("*")]
        Star,
        #[token("/")]
        Slash,
        #[token("%")]
        Percent,

        // Explicitly rejected constructs (1:1 diagnostic parity with `v27_unified_lexer`)
        #[token("?.")]
        ForbiddenOptChain,
        #[token("@")]
        ForbiddenAtAttr,
        #[token("&")]
        LoneAmp,
        #[token("|")]
        LonePipe,
        #[token("?")]
        LoneQuestion,
    }

    /// Production `logos` DFA-accelerated lexer backend implementing [`CanonicalLexerBackend`].
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct LogosDfaLexerBackend;

    impl LogosDfaLexerBackend {
        pub const fn new() -> Self {
            Self
        }

        fn match_duration_suffix(rest: &[u8]) -> Option<usize> {
            let candidates: [&[u8]; 5] = [b"ms", b"us", b"ns", b"s", b"m"];
            for cand in candidates {
                if rest.starts_with(cand) {
                    let boundary = rest
                        .get(cand.len())
                        .is_none_or(|b| !(b.is_ascii_alphanumeric() || *b == b'_'));
                    if boundary {
                        return Some(cand.len());
                    }
                }
            }
            None
        }
    }

    impl CanonicalLexerBackend for LogosDfaLexerBackend {
        fn backend_name(&self) -> &'static str {
            "logos-dfa"
        }

        fn lex_source(&self, source: &str) -> LexOutput {
            let index = LineIndex::new(source);
            let mut lexer = LogosRawToken::lexer(source);
            let mut tokens = Vec::new();
            let mut diagnostics = Vec::new();

            while let Some(res) = lexer.next() {
                let range = lexer.span();
                match res {
                    Ok(LogosRawToken::BlockCommentStart) => {
                        let rem = lexer.remainder().as_bytes();
                        let mut i = 0usize;
                        let mut depth = 1u32;
                        while i < rem.len() && depth > 0 {
                            if i + 1 < rem.len() && rem[i] == b'/' && rem[i + 1] == b'*' {
                                depth += 1;
                                i += 2;
                            } else if i + 1 < rem.len() && rem[i] == b'*' && rem[i + 1] == b'/' {
                                depth -= 1;
                                i += 2;
                            } else {
                                i += 1;
                            }
                        }
                        lexer.bump(i);
                        if depth > 0 {
                            diagnostics.push(LexDiagnostic {
                                code: ERR_E_LEX_UNTERMINATED_COMMENT,
                                message: "unterminated block comment `/* ... */`".to_string(),
                                span: index.span(range.start, range.end + i),
                            });
                        }
                    }
                    Ok(LogosRawToken::StringStart) => {
                        let rem = lexer.remainder().as_bytes();
                        let mut i = 0usize;
                        let mut value = String::new();
                        let mut closed = false;
                        let mut hit_newline = false;
                        while i < rem.len() {
                            let b = rem[i];
                            i += 1;
                            match b {
                                b'"' => {
                                    closed = true;
                                    break;
                                }
                                b'\\' => {
                                    if i >= rem.len() {
                                        break;
                                    }
                                    let esc = rem[i];
                                    i += 1;
                                    match esc {
                                        b'n' => value.push('\n'),
                                        b'r' => value.push('\r'),
                                        b't' => value.push('\t'),
                                        b'"' => value.push('"'),
                                        b'\\' => value.push('\\'),
                                        other => {
                                            diagnostics.push(LexDiagnostic {
                                                code: ERR_E_LEX_INVALID_ESCAPE,
                                                message: format!(
                                                    "invalid string escape sequence `\\{}`",
                                                    other as char
                                                ),
                                                span: index.span(range.start, range.end + i),
                                            });
                                            value.push(other as char);
                                        }
                                    }
                                }
                                b'\n' => {
                                    hit_newline = true;
                                    diagnostics.push(LexDiagnostic {
                                        code: ERR_E_LEX_UNTERMINATED_STRING,
                                        message: "unterminated string literal".to_string(),
                                        span: index.span(range.start, range.end + i),
                                    });
                                    break;
                                }
                                other => value.push(other as char),
                            }
                        }
                        lexer.bump(i);
                        if closed {
                            tokens.push(Token {
                                kind: TokenKind::StrLit,
                                lexeme: value,
                                span: index.span(range.start, range.end + i),
                            });
                        } else if !hit_newline {
                            diagnostics.push(LexDiagnostic {
                                code: ERR_E_LEX_UNTERMINATED_STRING,
                                message: "unterminated string literal at end of file".to_string(),
                                span: index.span(range.start, range.end + i),
                            });
                        }
                    }
                    Ok(LogosRawToken::IntLit) => {
                        let rem = lexer.remainder().as_bytes();
                        if let Some(suffix_len) = Self::match_duration_suffix(rem) {
                            lexer.bump(suffix_len);
                            let end = range.end + suffix_len;
                            tokens.push(Token {
                                kind: TokenKind::DurationLit,
                                lexeme: source[range.start..end].to_string(),
                                span: index.span(range.start, end),
                            });
                        } else {
                            tokens.push(Token {
                                kind: TokenKind::IntLit,
                                lexeme: source[range.start..range.end].to_string(),
                                span: index.span(range.start, range.end),
                            });
                        }
                    }
                    Ok(LogosRawToken::ForbiddenOptChain) => {
                        diagnostics.push(LexDiagnostic {
                            code: ERR_E_SYN_FORBIDDEN_OPT_CHAIN,
                            message:
                                "Gift v2.4+ forbids optional chaining `?.`; use explicit `match` or `check`"
                                    .to_string(),
                            span: index.span(range.start, range.end),
                        });
                    }
                    Ok(LogosRawToken::ForbiddenAtAttr) => {
                        diagnostics.push(LexDiagnostic {
                            code: ERR_E_SYN_NO_AT_ATTR,
                            message: "Gift v2.4+ forbids `@` attribute prefix syntax".to_string(),
                            span: index.span(range.start, range.end),
                        });
                    }
                    Ok(LogosRawToken::LoneAmp) => {
                        diagnostics.push(LexDiagnostic {
                            code: ERR_E_LEX_UNEXPECTED_CHAR,
                            message: "standalone `&` is not supported; use `&&` for logical AND"
                                .to_string(),
                            span: index.span(range.start, range.end),
                        });
                    }
                    Ok(LogosRawToken::LonePipe) => {
                        diagnostics.push(LexDiagnostic {
                            code: ERR_E_LEX_UNEXPECTED_CHAR,
                            message: "standalone `|` is not supported; use `||` for logical OR"
                                .to_string(),
                            span: index.span(range.start, range.end),
                        });
                    }
                    Ok(LogosRawToken::LoneQuestion) => {
                        diagnostics.push(LexDiagnostic {
                            code: ERR_E_LEX_UNEXPECTED_CHAR,
                            message: "unrecognized character `?`".to_string(),
                            span: index.span(range.start, range.end),
                        });
                    }
                    Ok(raw) => {
                        let kind = match raw {
                            LogosRawToken::KwType => TokenKind::KwType,
                            LogosRawToken::KwFn => TokenKind::KwFn,
                            LogosRawToken::KwAlways => TokenKind::KwAlways,
                            LogosRawToken::KwKeep => TokenKind::KwKeep,
                            LogosRawToken::KwNever => TokenKind::KwNever,
                            LogosRawToken::KwWhen => TokenKind::KwWhen,
                            LogosRawToken::KwElse => TokenKind::KwElse,
                            LogosRawToken::KwCheck => TokenKind::KwCheck,
                            LogosRawToken::KwMatch => TokenKind::KwMatch,
                            LogosRawToken::KwFor => TokenKind::KwFor,
                            LogosRawToken::KwPort => TokenKind::KwPort,
                            LogosRawToken::KwBind => TokenKind::KwBind,
                            LogosRawToken::KwUnit => TokenKind::KwUnit,
                            LogosRawToken::KwDecide => TokenKind::KwDecide,
                            LogosRawToken::KwTrue => TokenKind::KwTrue,
                            LogosRawToken::KwFalse => TokenKind::KwFalse,
                            LogosRawToken::KwBreak => TokenKind::KwBreak,
                            LogosRawToken::KwContinue => TokenKind::KwContinue,
                            LogosRawToken::Underscore => TokenKind::Underscore,
                            LogosRawToken::Ident => TokenKind::Ident,
                            LogosRawToken::FloatLit => TokenKind::FloatLit,
                            LogosRawToken::DotDotEq => TokenKind::DotDotEq,
                            LogosRawToken::DotDot => TokenKind::DotDot,
                            LogosRawToken::ArrowLeft => TokenKind::ArrowLeft,
                            LogosRawToken::PlusEq => TokenKind::PlusEq,
                            LogosRawToken::MinusEq => TokenKind::MinusEq,
                            LogosRawToken::Arrow => TokenKind::Arrow,
                            LogosRawToken::FatArrow => TokenKind::FatArrow,
                            LogosRawToken::EqEq => TokenKind::EqEq,
                            LogosRawToken::BangEq => TokenKind::BangEq,
                            LogosRawToken::LtEq => TokenKind::LtEq,
                            LogosRawToken::GtEq => TokenKind::GtEq,
                            LogosRawToken::AndAnd => TokenKind::AndAnd,
                            LogosRawToken::OrOr => TokenKind::OrOr,
                            LogosRawToken::LParen => TokenKind::LParen,
                            LogosRawToken::RParen => TokenKind::RParen,
                            LogosRawToken::LBrace => TokenKind::LBrace,
                            LogosRawToken::RBrace => TokenKind::RBrace,
                            LogosRawToken::LBracket => TokenKind::LBracket,
                            LogosRawToken::RBracket => TokenKind::RBracket,
                            LogosRawToken::Comma => TokenKind::Comma,
                            LogosRawToken::Colon => TokenKind::Colon,
                            LogosRawToken::Semicolon => TokenKind::Semicolon,
                            LogosRawToken::Dot => TokenKind::Dot,
                            LogosRawToken::Eq => TokenKind::Eq,
                            LogosRawToken::Lt => TokenKind::Lt,
                            LogosRawToken::Gt => TokenKind::Gt,
                            LogosRawToken::Bang => TokenKind::Bang,
                            LogosRawToken::Plus => TokenKind::Plus,
                            LogosRawToken::Minus => TokenKind::Minus,
                            LogosRawToken::Star => TokenKind::Star,
                            LogosRawToken::Slash => TokenKind::Slash,
                            LogosRawToken::Percent => TokenKind::Percent,
                            LogosRawToken::IntLit
                            | LogosRawToken::StringStart
                            | LogosRawToken::BlockCommentStart
                            | LogosRawToken::ForbiddenOptChain
                            | LogosRawToken::ForbiddenAtAttr
                            | LogosRawToken::LoneAmp
                            | LogosRawToken::LonePipe
                            | LogosRawToken::LoneQuestion => continue,
                        };
                        tokens.push(Token {
                            kind,
                            lexeme: source[range.start..range.end].to_string(),
                            span: index.span(range.start, range.end),
                        });
                    }
                    Err(()) => {
                        let byte = source.as_bytes().get(range.start).copied().unwrap_or(0);
                        diagnostics.push(LexDiagnostic {
                            code: ERR_E_LEX_UNEXPECTED_CHAR,
                            message: format!(
                                "illegal character `{}` (0x{:02X})",
                                byte as char, byte
                            ),
                            span: index.span(range.start, range.end),
                        });
                    }
                }
            }

            tokens.push(Token {
                kind: TokenKind::Eof,
                lexeme: String::new(),
                span: index.span(source.len(), source.len()),
            });

            LexOutput {
                tokens,
                diagnostics,
            }
        }
    }

    // ------------------------------------------------------------------------
    // 5.2 `miette` Source-Snippet Diagnostic Renderer
    // ------------------------------------------------------------------------

    /// Production `miette` diagnostic renderer implementing [`CanonicalDiagnosticRenderer`].
    ///
    /// Uses `miette::NarratableReportHandler` so rendering stays deterministic,
    /// ANSI-free, and compatible with default `miette = "7"` crate features.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct MietteDiagnosticRenderer;

    impl MietteDiagnosticRenderer {
        pub const fn new() -> Self {
            Self
        }

        fn map_severity(severity: DiagnosticSeverity) -> Severity {
            match severity {
                DiagnosticSeverity::Error => Severity::Error,
                DiagnosticSeverity::Warning => Severity::Warning,
                DiagnosticSeverity::Advice => Severity::Advice,
            }
        }
    }

    impl CanonicalDiagnosticRenderer for MietteDiagnosticRenderer {
        fn renderer_name(&self) -> &'static str {
            "miette-narratable"
        }

        fn render_diagnostic(&self, diagnostic: &CanonicalDiagnostic) -> String {
            let mut miette_diag = MietteDiagnostic::new(diagnostic.message.clone())
                .with_code(diagnostic.code.clone())
                .with_severity(Self::map_severity(diagnostic.severity));

            if let Some(help) = &diagnostic.help {
                miette_diag = miette_diag.with_help(help.clone());
            }

            if !diagnostic.labels.is_empty() {
                let src_len = diagnostic.source_text.len();
                let labels: Vec<LabeledSpan> = diagnostic
                    .labels
                    .iter()
                    .map(|lbl| {
                        let start = lbl.span_start.min(src_len);
                        let len = lbl.span_len.min(src_len.saturating_sub(start));
                        let span = SourceSpan::new(start.into(), len);
                        let msg = if lbl.message.is_empty() {
                            None
                        } else {
                            Some(lbl.message.clone())
                        };
                        if lbl.primary {
                            LabeledSpan::new_primary_with_span(msg, span)
                        } else {
                            LabeledSpan::new_with_span(msg, span)
                        }
                    })
                    .collect();
                miette_diag = miette_diag.with_labels(labels);
            }

            let named = NamedSource::new(
                diagnostic.source_name.clone(),
                diagnostic.source_text.clone(),
            );
            let report = Report::new(miette_diag).with_source_code(named);

            let mut rendered = String::new();
            let handler = NarratableReportHandler::new();
            let _ = handler.render_report(&mut rendered, report.as_ref());
            rendered
        }
    }

    // ------------------------------------------------------------------------
    // 5.3 `salsa` Memoized Incremental Query Database
    // ------------------------------------------------------------------------

    /// Salsa input entity representing a tracked Gift source file.
    #[salsa::input]
    struct SalsaSourceInput {
        path: String,
        source: String,
    }

    /// Salsa memoized query computing `(token_count, diagnostic_count)` for a [`SalsaSourceInput`].
    #[salsa::tracked]
    fn salsa_lex_metrics(db: &dyn salsa::Database, file: SalsaSourceInput) -> (usize, usize) {
        let source = file.source(db);
        let lexer = LogosDfaLexerBackend::new();
        evaluate_lex_metrics(&lexer, &source)
    }

    /// Production `salsa` memoized incremental query database implementing
    /// [`CanonicalIncrementalQueryEngine`].
    pub struct SalsaIncrementalQueryEngine {
        db: salsa::DatabaseImpl,
        inputs: BTreeMap<String, SalsaSourceInput>,
        tracker: IncrementalDb,
    }

    impl Default for SalsaIncrementalQueryEngine {
        fn default() -> Self {
            Self::new()
        }
    }

    impl SalsaIncrementalQueryEngine {
        pub fn new() -> Self {
            Self {
                db: salsa::DatabaseImpl::new(),
                inputs: BTreeMap::new(),
                tracker: IncrementalDb::new(),
            }
        }
    }

    impl CanonicalIncrementalQueryEngine for SalsaIncrementalQueryEngine {
        fn engine_name(&self) -> &'static str {
            "salsa-memoized"
        }

        fn upsert_file(&mut self, path: &str, source: &str) -> IncrementalUpdateOutcome {
            let normalized = super::normalize_headers_for_incremental_db(source);
            let stats = self.tracker.set_file(path, &normalized);
            let recompiled_paths = self.tracker.last_recompiled().to_vec();

            if let Some(&existing) = self.inputs.get(path) {
                if !recompiled_paths.is_empty() {
                    existing.set_source(&mut self.db).to(source.to_string());
                }
            } else {
                let input = SalsaSourceInput::new(&self.db, path.to_string(), source.to_string());
                self.inputs.insert(path.to_string(), input);
            }

            // Warm Salsa's memoized query table for all invalidated paths.
            for target in &recompiled_paths {
                if let Some(&input) = self.inputs.get(target) {
                    let _ = salsa_lex_metrics(&self.db, input);
                }
            }

            IncrementalUpdateOutcome {
                stats,
                recompiled_paths,
                global_revision: self.tracker.global_rev(),
            }
        }

        fn query_file_summary(&self, path: &str) -> Option<IncrementalFileSummary> {
            let &input = self.inputs.get(path)?;
            let rev = self.tracker.get_file(path)?;
            let (token_count, diagnostic_count) = salsa_lex_metrics(&self.db, input);
            let interface_hashes: InterfaceHashes = rev.hashes;
            Some(IncrementalFileSummary {
                path: rev.path.clone(),
                revision: rev.rev,
                token_count,
                diagnostic_count,
                interface_hashes,
            })
        }

        fn global_revision(&self) -> u64 {
            self.tracker.global_rev()
        }

        fn compile_count(&self, path: &str) -> u64 {
            self.tracker.compile_count(path)
        }

        fn tracked_paths(&self) -> Vec<String> {
            self.tracker.files().keys().cloned().collect()
        }
    }

    // ------------------------------------------------------------------------
    // 5.4 `rowan` Lossless CST Bridge
    // ------------------------------------------------------------------------

    /// Concrete syntax node and token kinds for the Gift P-1 `rowan` lossless CST.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    #[repr(u16)]
    pub enum GiftRowanKind {
        SourceFile = 0,
        FnDecl = 1,
        TypeDecl = 2,
        UnitDecl = 3,
        Block = 4,
        Stmt = 5,
        TriviaWhitespace = 6,
        TriviaComment = 7,
        TokenKw = 8,
        TokenIdent = 9,
        TokenLiteral = 10,
        TokenPunct = 11,
        TokenOperator = 12,
        TokenError = 13,
    }

    impl GiftRowanKind {
        const fn to_raw(self) -> u16 {
            self as u16
        }

        const fn from_raw(raw: u16) -> Self {
            match raw {
                0 => Self::SourceFile,
                1 => Self::FnDecl,
                2 => Self::TypeDecl,
                3 => Self::UnitDecl,
                4 => Self::Block,
                5 => Self::Stmt,
                6 => Self::TriviaWhitespace,
                7 => Self::TriviaComment,
                8 => Self::TokenKw,
                9 => Self::TokenIdent,
                10 => Self::TokenLiteral,
                11 => Self::TokenPunct,
                12 => Self::TokenOperator,
                _ => Self::TokenError,
            }
        }
    }

    /// `rowan::Language` tag type for Gift P-1 lossless syntax trees.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum GiftRowanLang {}

    impl Language for GiftRowanLang {
        type Kind = GiftRowanKind;

        fn kind_from_raw(raw: SyntaxKind) -> Self::Kind {
            GiftRowanKind::from_raw(raw.0)
        }

        fn kind_to_raw(kind: Self::Kind) -> SyntaxKind {
            SyntaxKind(kind.to_raw())
        }
    }

    /// Typed `rowan::SyntaxNode` for Gift P-1 CST trees.
    pub type GiftRowanNode = SyntaxNode<GiftRowanLang>;
    /// Typed `rowan::SyntaxToken` for Gift P-1 CST leaves.
    pub type GiftRowanToken = SyntaxToken<GiftRowanLang>;

    /// Lossless `rowan` CST builder preserving every byte of source text, whitespace,
    /// and comments with exact `root.text() == source` roundtrip parity.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct RowanLosslessCstBridge;

    impl RowanLosslessCstBridge {
        pub const fn new() -> Self {
            Self
        }

        fn map_token_kind(kind: TokenKind) -> GiftRowanKind {
            match kind {
                TokenKind::KwAlways
                | TokenKind::KwKeep
                | TokenKind::KwNever
                | TokenKind::KwWhen
                | TokenKind::KwElse
                | TokenKind::KwCheck
                | TokenKind::KwMatch
                | TokenKind::KwFor
                | TokenKind::KwPort
                | TokenKind::KwBind
                | TokenKind::KwUnit
                | TokenKind::KwDecide
                | TokenKind::KwTrue
                | TokenKind::KwFalse
                | TokenKind::KwType
                | TokenKind::KwFn
                | TokenKind::KwBreak
                | TokenKind::KwContinue => GiftRowanKind::TokenKw,
                TokenKind::Ident | TokenKind::Underscore => GiftRowanKind::TokenIdent,
                TokenKind::IntLit
                | TokenKind::FloatLit
                | TokenKind::DurationLit
                | TokenKind::UnitLit
                | TokenKind::StrLit
                | TokenKind::HexLit
                | TokenKind::BinLit
                | TokenKind::OctLit
                | TokenKind::SciLit
                | TokenKind::RawStrLit
                | TokenKind::ByteStrLit
                | TokenKind::TripleStrLit => GiftRowanKind::TokenLiteral,
                TokenKind::LParen
                | TokenKind::RParen
                | TokenKind::LBrace
                | TokenKind::RBrace
                | TokenKind::LBracket
                | TokenKind::RBracket
                | TokenKind::Comma
                | TokenKind::Colon
                | TokenKind::Semicolon
                | TokenKind::Dot
                | TokenKind::DotDot
                | TokenKind::DotDotEq
                | TokenKind::Arrow
                | TokenKind::FatArrow => GiftRowanKind::TokenPunct,
                TokenKind::ArrowLeft
                | TokenKind::PlusEq
                | TokenKind::MinusEq
                | TokenKind::Pipe
                | TokenKind::Question
                | TokenKind::Eq
                | TokenKind::EqEq
                | TokenKind::BangEq
                | TokenKind::Lt
                | TokenKind::LtEq
                | TokenKind::Gt
                | TokenKind::GtEq
                | TokenKind::AndAnd
                | TokenKind::OrOr
                | TokenKind::Bang
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::Star
                | TokenKind::Slash
                | TokenKind::Percent => GiftRowanKind::TokenOperator,
                TokenKind::Eof => GiftRowanKind::TokenError,
            }
        }

        fn emit_trivia_slice(builder: &mut GreenNodeBuilder<'_>, gap: &str) {
            let mut offset = 0usize;
            let bytes = gap.as_bytes();
            while let Some(&b) = bytes.get(offset) {
                if b.is_ascii_whitespace() {
                    let start = offset;
                    while bytes.get(offset).is_some_and(u8::is_ascii_whitespace) {
                        offset += 1;
                    }
                    if let Some(ws) = gap.get(start..offset) {
                        builder.token(SyntaxKind(GiftRowanKind::TriviaWhitespace.to_raw()), ws);
                    }
                } else if gap.get(offset..).is_some_and(|s| s.starts_with("//")) {
                    let start = offset;
                    while bytes.get(offset).is_some_and(|&ch| ch != b'\n') {
                        offset += 1;
                    }
                    if let Some(comment) = gap.get(start..offset) {
                        builder.token(SyntaxKind(GiftRowanKind::TriviaComment.to_raw()), comment);
                    }
                } else if gap.get(offset..).is_some_and(|s| s.starts_with("/*")) {
                    let start = offset;
                    offset += 2;
                    let mut depth = 1u32;
                    while offset < bytes.len() && depth > 0 {
                        if bytes.get(offset..offset + 2) == Some(b"/*") {
                            depth += 1;
                            offset += 2;
                        } else if bytes.get(offset..offset + 2) == Some(b"*/") {
                            depth -= 1;
                            offset += 2;
                        } else {
                            offset += 1;
                        }
                    }
                    if let Some(comment) = gap.get(start..offset) {
                        builder.token(SyntaxKind(GiftRowanKind::TriviaComment.to_raw()), comment);
                    }
                } else {
                    let start = offset;
                    offset += gap
                        .get(offset..)
                        .and_then(|s| s.chars().next())
                        .map_or(1, char::len_utf8);
                    if let Some(err_slice) = gap.get(start..offset) {
                        builder.token(SyntaxKind(GiftRowanKind::TokenError.to_raw()), err_slice);
                    }
                }
            }
        }

        /// Parses Gift P-1 `source` into a lossless [`GiftRowanNode`] tree whose
        /// full-fidelity text equals `source` byte-for-byte.
        pub fn parse_lossless(&self, source: &str) -> GiftRowanNode {
            let lex_out = LogosDfaLexerBackend::new().lex_source(source);
            let mut builder = GreenNodeBuilder::new();
            builder.start_node(SyntaxKind(GiftRowanKind::SourceFile.to_raw()));

            let mut cursor = 0usize;
            let mut open_decls: usize = 0;
            let mut block_depth: usize = 0;

            for tok in &lex_out.tokens {
                if tok.kind == TokenKind::Eof {
                    break;
                }
                let start = (tok.span.start as usize).min(source.len());
                let end = (tok.span.end as usize).min(source.len());
                if start > cursor
                    && let Some(gap) = source.get(cursor..start)
                {
                    Self::emit_trivia_slice(&mut builder, gap);
                    cursor = start;
                }
                if end > cursor
                    && let Some(slice) = source.get(cursor..end)
                {
                    let starts_decl = block_depth == 0
                        && matches!(
                            tok.kind,
                            TokenKind::KwFn | TokenKind::KwType | TokenKind::KwUnit
                        );
                    if starts_decl {
                        while open_decls > 0 {
                            builder.finish_node();
                            open_decls -= 1;
                        }
                        let decl_kind = match tok.kind {
                            TokenKind::KwFn => GiftRowanKind::FnDecl,
                            TokenKind::KwType => GiftRowanKind::TypeDecl,
                            _ => GiftRowanKind::UnitDecl,
                        };
                        builder.start_node(SyntaxKind(decl_kind.to_raw()));
                        open_decls += 1;
                    } else if tok.kind == TokenKind::LBrace {
                        builder.start_node(SyntaxKind(GiftRowanKind::Block.to_raw()));
                        block_depth += 1;
                    }

                    builder.token(SyntaxKind(Self::map_token_kind(tok.kind).to_raw()), slice);
                    cursor = end;

                    if tok.kind == TokenKind::RBrace && block_depth > 0 {
                        builder.finish_node();
                        block_depth -= 1;
                        if block_depth == 0 && open_decls > 0 {
                            builder.finish_node();
                            open_decls -= 1;
                        }
                    }
                }
            }

            if cursor < source.len()
                && let Some(tail) = source.get(cursor..)
            {
                Self::emit_trivia_slice(&mut builder, tail);
            }

            while block_depth > 0 {
                builder.finish_node();
                block_depth -= 1;
            }
            while open_decls > 0 {
                builder.finish_node();
                open_decls -= 1;
            }
            builder.finish_node();
            GiftRowanNode::new_root(builder.finish())
        }
    }

    // ------------------------------------------------------------------------
    // 5.5 `proptest` Deterministic Lex & CST Roundtrip Property Bridge
    // ------------------------------------------------------------------------

    /// Summary of a deterministic `proptest` lexer-parity and CST-roundtrip run.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct LexRoundtripReport {
        pub cases_run: u32,
        pub passed: bool,
    }

    /// Deterministic property-testing bridge backed by `proptest::test_runner::TestRunner`.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct ProptestFrontendBridge;

    impl ProptestFrontendBridge {
        pub const fn new() -> Self {
            Self
        }

        /// Executes `cases` deterministic `proptest` iterations verifying:
        /// 1. `LogosDfaLexerBackend` == `OfflineV27LexerBackend` bit-exact token parity;
        /// 2. `RowanLosslessCstBridge::parse_lossless(src).text() == src` roundtrip fidelity.
        pub fn run_deterministic_lex_roundtrip_properties(
            &self,
            cases: u32,
        ) -> Result<LexRoundtripReport, String> {
            let count = cases.max(1);
            let config = Config {
                cases: count,
                failure_persistence: None,
                ..Config::default()
            };
            let rng = TestRng::deterministic_rng(config.rng_algorithm);
            let mut runner = TestRunner::new_with_rng(config, rng);

            let ident_strat = string_regex("[a-zA-Z_][a-zA-Z0-9_]{0,12}")
                .map_err(|e| format!("proptest regex error: {e}"))?;
            let int_strat =
                string_regex("[0-9]{1,6}").map_err(|e| format!("proptest regex error: {e}"))?;
            let comment_strat = string_regex("// [a-zA-Z0-9 _-]{0,16}")
                .map_err(|e| format!("proptest regex error: {e}"))?;

            let program_strat = (ident_strat, int_strat, comment_strat).prop_map(
                |(name, val, comment)| {
                    format!(
                        "{comment}\nfn {name}(x: Int, _: Int) -> Int {{\n    bind tmp = x + {val}\n    when tmp > 0 {{ tmp }} else {{ 0 }}\n}}\n"
                    )
                },
            );

            let logos = LogosDfaLexerBackend::new();
            let offline = super::OfflineV27LexerBackend::new();
            let cst_bridge = RowanLosslessCstBridge::new();

            runner
                .run(&program_strat, |src| {
                    let logos_out = logos.lex_source(&src);
                    let offline_out = offline.lex_source(&src);
                    if logos_out != offline_out {
                        return Err(TestCaseError::fail(
                            "logos DFA output diverged from offline v27 lexer",
                        ));
                    }
                    let cst = cst_bridge.parse_lossless(&src);
                    if cst.text().to_string() != src {
                        return Err(TestCaseError::fail(
                            "rowan lossless CST text roundtrip mismatch",
                        ));
                    }
                    Ok(())
                })
                .map_err(|err| format!("proptest failure: {err}"))?;

            Ok(LexRoundtripReport {
                cases_run: count,
                passed: true,
            })
        }
    }
}

#[cfg(feature = "sota-wheels")]
pub use sota_wheels::{
    GiftRowanKind, GiftRowanLang, GiftRowanNode, GiftRowanToken, LexRoundtripReport,
    LogosDfaLexerBackend, MietteDiagnosticRenderer, ProptestFrontendBridge, RowanLosslessCstBridge,
    SalsaIncrementalQueryEngine,
};

// ============================================================================
// 6. Shared Contract Tests (Offline Kernel + Production SOTA Wheels)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic_catalog_ssot::{ERR_E_SYN_FORBIDDEN_OPT_CHAIN, ERR_E_SYN_NO_AT_ATTR};
    const ERR_E_LEX_UNTERMINATED_COMMENT: &str = "E-LEX-UNTERMINATED-COMMENT";
    const ERR_E_SYN_TEST: &str = "E-SYN-TEST";
    use crate::unified_lexer::{
        P1_CONTEXTUAL_KEYWORDS, P1_GLOBAL_KEYWORDS, P1_LOOP_DOMAIN_KEYWORDS,
    };

    const P1_SAMPLE_PROGRAM: &str = "\
// Gift P-1 canonical ledger sample
type Account { balance: Int, active: Bool }
unit Ledger { total: Int }
fn transfer(a: Int, amt: Int) -> Int {
    bind timeout = 50ms
    bind ratio = 1.25
    bind label = \"ok\\n\"
    for i in 0..=3 {
        when i == 2 { break } else { continue }
    }
    bind next = a + amt
    next
}
";

    const P1_ADVERSARIAL_SNIPPET: &str = "@pure\nfn bad(x: Int) -> Int { x?.y }\n";

    /// Shared lexer contract verified identically against both offline `v27_unified_lexer`
    /// and `#[cfg(feature = "sota-wheels")]` `LogosDfaLexerBackend`.
    fn assert_lexer_backend_contract<B: CanonicalLexerBackend>(backend: &B) {
        assert!(!backend.backend_name().is_empty());

        // 1. Clean P-1 program lexes without diagnostics and ends with Eof.
        let out = backend.lex_source(P1_SAMPLE_PROGRAM);
        assert!(
            out.diagnostics.is_empty(),
            "unexpected lex diagnostics from {}: {:?}",
            backend.backend_name(),
            out.diagnostics
        );
        assert!(out.tokens.len() > 20);
        assert_eq!(out.tokens.last().map(|t| t.kind), Some(TokenKind::Eof));

        // 2. Deterministic repeatability.
        let out_again = backend.lex_source(P1_SAMPLE_PROGRAM);
        assert_eq!(out, out_again);

        // 3. All 22 P-1 keywords scan cleanly without diagnostics.
        let all_22: Vec<&str> = P1_GLOBAL_KEYWORDS
            .iter()
            .chain(P1_CONTEXTUAL_KEYWORDS.iter())
            .chain(P1_LOOP_DOMAIN_KEYWORDS.iter())
            .copied()
            .collect();
        assert_eq!(all_22.len(), 22);
        let kw_stream = backend.lex_source(&all_22.join(" "));
        assert!(kw_stream.diagnostics.is_empty());
        assert_eq!(kw_stream.tokens.len(), 23);

        // 4. Retired keywords remain ordinary identifiers.
        let retired = backend.lex_source("pub let var if while return as _ _private");
        assert!(retired.diagnostics.is_empty());
        for tok in &retired.tokens[..7] {
            assert_eq!(tok.kind, TokenKind::Ident);
        }
        assert_eq!(retired.tokens[7].kind, TokenKind::Underscore);
        assert_eq!(retired.tokens[8].kind, TokenKind::Ident);
        assert_eq!(retired.tokens[8].lexeme, "_private");

        // 5. Forbidden `@` attribute and `?.` optional chaining emit canonical codes.
        let bad = backend.lex_source(P1_ADVERSARIAL_SNIPPET);
        let codes: Vec<&str> = bad.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&ERR_E_SYN_NO_AT_ATTR));
        assert!(codes.contains(&ERR_E_SYN_FORBIDDEN_OPT_CHAIN));

        // 6. Nested block comments and unterminated block comments.
        let nested_ok = backend.lex_source("/* outer /* inner */ still comment */ bind x = 1");
        assert!(nested_ok.diagnostics.is_empty());
        assert_eq!(nested_ok.tokens[0].kind, TokenKind::KwBind);

        let unclosed_comment = backend.lex_source("/* unclosed");
        assert_eq!(unclosed_comment.diagnostics.len(), 1);
        assert_eq!(
            unclosed_comment.diagnostics[0].code,
            ERR_E_LEX_UNTERMINATED_COMMENT
        );
    }

    /// Shared diagnostic renderer contract verified identically against both
    /// `OfflineDeterministicDiagnosticRenderer` and `MietteDiagnosticRenderer`.
    fn assert_diagnostic_renderer_contract<R: CanonicalDiagnosticRenderer>(renderer: &R) {
        assert!(!renderer.renderer_name().is_empty());

        let lex_out = OfflineV27LexerBackend::new().lex_source(P1_ADVERSARIAL_SNIPPET);
        assert!(!lex_out.diagnostics.is_empty());

        let diag = CanonicalDiagnostic::from_lex_diagnostic(
            "demo.gift",
            P1_ADVERSARIAL_SNIPPET,
            &lex_out.diagnostics[0],
        )
        .with_help("Remove the `@` prefix and use standard P-1 keywords.");

        let rendered = renderer.render_diagnostic(&diag);
        assert!(
            rendered.contains(ERR_E_SYN_NO_AT_ATTR),
            "rendered output missing diagnostic code: {rendered}"
        );
        assert!(
            rendered.contains("demo.gift"),
            "rendered output missing source name: {rendered}"
        );
        assert!(
            rendered.contains("Remove the `@` prefix"),
            "rendered output missing help text: {rendered}"
        );

        // Deterministic repeatability.
        assert_eq!(rendered, renderer.render_diagnostic(&diag));

        // Batch rendering.
        assert!(renderer.render_batch(&[]).is_empty());
        let batch = renderer.render_batch(&[diag.clone(), diag]);
        assert!(batch.contains(ERR_E_SYN_NO_AT_ATTR));
    }

    /// Shared incremental query engine contract verified identically against both
    /// `OfflineIncrementalQueryEngine` and `SalsaIncrementalQueryEngine`.
    fn assert_incremental_engine_contract<E: CanonicalIncrementalQueryEngine>(engine: &mut E) {
        assert!(!engine.engine_name().is_empty());
        assert_eq!(engine.global_revision(), 0);
        assert!(engine.tracked_paths().is_empty());
        assert!(engine.query_file_summary("missing.gift").is_none());

        let base_v1 = "\
module base
fn add(a: Int, b: Int) -> Int {
    a + b
}
";
        let app_v1 = "\
module app
use base
fn main() -> Int {
    add(1, 2)
}
";

        let r1 = engine.upsert_file("base.gift", base_v1);
        assert_eq!(r1.stats.total_files, 1);
        assert_eq!(r1.stats.recompiled, 1);
        assert_eq!(engine.compile_count("base.gift"), 1);

        let r2 = engine.upsert_file("app.gift", app_v1);
        assert_eq!(r2.stats.total_files, 2);
        assert_eq!(r2.stats.recompiled, 1);
        assert_eq!(engine.compile_count("app.gift"), 1);
        assert_eq!(
            engine.tracked_paths(),
            vec!["app.gift".to_string(), "base.gift".to_string()]
        );

        // Idempotent re-upsert triggers 0 recompiles and 2 cache hits.
        let r_same = engine.upsert_file("base.gift", base_v1);
        assert_eq!(r_same.stats.recompiled, 0);
        assert_eq!(r_same.stats.cache_hits, 2);

        // Body-only edit triggers GFI1 Early Cutoff: only `base.gift` recompiles.
        let base_v2_body_only = "\
module base
fn add(a: Int, b: Int) -> Int {
    bind sum = a + b
    sum
}
";
        let r_cutoff = engine.upsert_file("base.gift", base_v2_body_only);
        assert_eq!(r_cutoff.stats.recompiled, 1);
        assert_eq!(r_cutoff.stats.early_cutoffs, 1);
        assert_eq!(r_cutoff.recompiled_paths, vec!["base.gift".to_string()]);
        assert_eq!(engine.compile_count("base.gift"), 2);
        assert_eq!(engine.compile_count("app.gift"), 1);

        let base_summary = engine
            .query_file_summary("base.gift")
            .expect("base.gift summary must exist");
        assert!(base_summary.token_count > 10);
        assert_eq!(base_summary.diagnostic_count, 0);

        // Interface signature change invalidates both `base.gift` and dependent `app.gift`.
        let base_v3_sig_change = "\
module base
fn add(a: Int, b: Int, c: Int) -> Int {
    a + b + c
}
";
        let r_sig = engine.upsert_file("base.gift", base_v3_sig_change);
        assert_eq!(r_sig.stats.recompiled, 2);
        assert_eq!(r_sig.stats.early_cutoffs, 0);
        assert_eq!(engine.compile_count("base.gift"), 3);
        assert_eq!(engine.compile_count("app.gift"), 2);
    }

    #[test]
    fn offline_lexer_satisfies_canonical_contract() {
        let backend = OfflineV27LexerBackend::new();
        assert_eq!(backend.backend_name(), "offline-v27");
        assert_lexer_backend_contract(&backend);
    }

    #[test]
    fn offline_diagnostic_renderer_satisfies_canonical_contract() {
        let renderer = OfflineDeterministicDiagnosticRenderer::new();
        assert_eq!(renderer.renderer_name(), "offline-deterministic");
        assert_diagnostic_renderer_contract(&renderer);
    }

    #[test]
    fn offline_incremental_engine_satisfies_canonical_contract() {
        let mut engine = OfflineIncrementalQueryEngine::new();
        assert_eq!(engine.engine_name(), "offline-gfi1");
        assert_incremental_engine_contract(&mut engine);
    }

    #[test]
    fn manifest_reports_active_backends_consistently() {
        let manifest = active_bridge_manifest();
        assert_eq!(manifest.sota_wheels_enabled, cfg!(feature = "sota-wheels"));
        if manifest.sota_wheels_enabled {
            assert_eq!(manifest.lexer_backend, "logos-dfa");
            assert_eq!(manifest.diagnostic_renderer, "miette-narratable");
            assert_eq!(manifest.incremental_engine, "salsa-memoized");
        } else {
            assert_eq!(manifest.lexer_backend, "offline-v27");
            assert_eq!(manifest.diagnostic_renderer, "offline-deterministic");
            assert_eq!(manifest.incremental_engine, "offline-gfi1");
        }
    }

    #[test]
    fn line_index_handles_crlf_and_multibyte_boundaries_safely() {
        let src = "bind a = \"\u{4E2D}\u{6587}\"\r\n@bad\n";
        let idx = LineIndex::new(src);
        assert_eq!(idx.line_col(0), (1, 1));
        let at_pos = src.find('@').expect("'@' present");
        assert_eq!(idx.line_col(at_pos), (2, 1));
        assert_eq!(idx.line_text(src, 1), "bind a = \"\u{4E2D}\u{6587}\"");
        assert_eq!(idx.line_text(src, 2), "@bad");

        // Rendering a diagnostic with a mid-UTF-8 byte offset must never panic.
        let diag = CanonicalDiagnostic {
            code: ERR_E_SYN_TEST.to_string(),
            severity: DiagnosticSeverity::Warning,
            message: "multibyte boundary check".to_string(),
            source_name: "utf8.gift".to_string(),
            source_text: src.to_string(),
            labels: vec![DiagnosticLabel::primary(11, 4, "utf8 slice")],
            help: None,
        };
        let rendered = OfflineDeterministicDiagnosticRenderer::new().render_diagnostic(&diag);
        assert!(rendered.contains(&format!("warning[{ERR_E_SYN_TEST}]")));
        assert!(rendered.contains("utf8.gift:1:"));
    }

    #[cfg(feature = "sota-wheels")]
    #[test]
    fn logos_lexer_satisfies_contract_and_matches_offline_v27_bit_exact() {
        let offline = OfflineV27LexerBackend::new();
        let logos = LogosDfaLexerBackend::new();
        assert_eq!(logos.backend_name(), "logos-dfa");
        assert_lexer_backend_contract(&logos);

        for sample in [
            P1_SAMPLE_PROGRAM,
            P1_ADVERSARIAL_SNIPPET,
            "/* a /* b */ c */ bind x = 10ms + 2.5 + 0..=9",
            "bind s = \"hello\\t\\n\\\"world\\\"\"",
        ] {
            assert_eq!(
                logos.lex_source(sample),
                offline.lex_source(sample),
                "logos DFA lexer diverged from offline v27_unified_lexer on: {sample}"
            );
        }
    }

    #[cfg(feature = "sota-wheels")]
    #[test]
    fn miette_renderer_satisfies_canonical_contract() {
        let renderer = MietteDiagnosticRenderer::new();
        assert_eq!(renderer.renderer_name(), "miette-narratable");
        assert_diagnostic_renderer_contract(&renderer);
    }

    #[cfg(feature = "sota-wheels")]
    #[test]
    fn salsa_engine_satisfies_contract_and_matches_offline_gfi1_stats() {
        let mut salsa_engine = SalsaIncrementalQueryEngine::new();
        assert_eq!(salsa_engine.engine_name(), "salsa-memoized");
        assert_incremental_engine_contract(&mut salsa_engine);

        let mut offline_engine = OfflineIncrementalQueryEngine::new();
        assert_incremental_engine_contract(&mut offline_engine);

        assert_eq!(
            salsa_engine.query_file_summary("base.gift"),
            offline_engine.query_file_summary("base.gift")
        );
        assert_eq!(
            salsa_engine.query_file_summary("app.gift"),
            offline_engine.query_file_summary("app.gift")
        );
    }

    #[cfg(feature = "sota-wheels")]
    #[test]
    fn rowan_lossless_cst_preserves_full_fidelity_roundtrip() {
        let bridge = RowanLosslessCstBridge::new();
        for sample in [
            P1_SAMPLE_PROGRAM,
            P1_ADVERSARIAL_SNIPPET,
            "// leading comment\n/* nested /* block */ comment */\nfn _priv(_: Int) -> Int {\n    0\n}\n",
            "bind crlf = 1\r\n// trailing",
        ] {
            let root = bridge.parse_lossless(sample);
            assert_eq!(root.kind(), GiftRowanKind::SourceFile);
            assert_eq!(root.text().to_string(), sample);
        }

        let fn_root = bridge.parse_lossless(P1_SAMPLE_PROGRAM);
        let has_fn = fn_root
            .descendants()
            .any(|node| node.kind() == GiftRowanKind::FnDecl);
        let has_type = fn_root
            .descendants()
            .any(|node| node.kind() == GiftRowanKind::TypeDecl);
        assert!(has_fn);
        assert!(has_type);
    }

    #[cfg(feature = "sota-wheels")]
    #[test]
    fn proptest_bridge_verifies_deterministic_lex_and_cst_roundtrip() {
        let report = ProptestFrontendBridge::new()
            .run_deterministic_lex_roundtrip_properties(32)
            .expect("deterministic proptest lex/cst properties");
        assert!(report.passed);
        assert_eq!(report.cases_run, 32);
    }
}
