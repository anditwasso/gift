#![forbid(unsafe_code)]

//! Clean Spec v1.0 static hygiene linter and deterministic OASIS SARIF 2.1.0 emitter.
//!
//! Checks Gift Core v1.0 sources for shadowing, unused bindings, line length, forbidden
//! legacy syntax (`@`, `;`, `/* */`, `?.`, `unsafe`, wildcard `.*`), missing `///` docs
//! on `pub` items, redundant parens, and malformed `// gift-lint: allow(...)` directives.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Diagnostic code for malformed `// gift-lint: allow(...)` suppression directives.
pub const E_LINT_INVALID_DIRECTIVE: &str = "E-LINT-INVALID-DIRECTIVE";

/// Severity level for a lint finding (maps directly to OASIS SARIF 2.1.0 `level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LintSeverity {
    Error,
    Warning,
    Note,
}

impl LintSeverity {
    /// SARIF 2.1.0 `level` string.
    #[must_use]
    pub const fn sarif_level(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }
}

impl fmt::Display for LintSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.sarif_level())
    }
}

/// Clean Spec v1.0 hygiene lint rules checked by [`LintEngine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LintRule {
    Shadowing,
    UnusedBinding,
    LineTooLong,
    ForbiddenLegacySyntax,
    MissingPubDoc,
    RedundantParens,
    InvalidLintDirective,
}

/// `(id, short_description, default_severity, suppressible)`
const RULE_META: [(&str, &str, LintSeverity, bool); 7] = [
    (
        "shadowing",
        "Local binding shadows an existing binding in scope",
        LintSeverity::Warning,
        true,
    ),
    (
        "unused_binding",
        "Local binding is never referenced in its scope",
        LintSeverity::Warning,
        true,
    ),
    (
        "line_too_long",
        "Line exceeds maximum configured length",
        LintSeverity::Warning,
        true,
    ),
    (
        "forbidden_legacy_syntax",
        "Forbidden legacy v0 syntax remnant in Clean Spec v1.0",
        LintSeverity::Error,
        true,
    ),
    (
        "missing_pub_doc",
        "Public item is missing a `///` documentation comment",
        LintSeverity::Warning,
        true,
    ),
    (
        "redundant_parens",
        "Redundant parentheses around expression",
        LintSeverity::Note,
        true,
    ),
    (
        E_LINT_INVALID_DIRECTIVE,
        "Malformed `// gift-lint: allow(...)` suppression directive",
        LintSeverity::Error,
        false,
    ),
];

impl LintRule {
    /// All lint rules in canonical order.
    pub const ALL: [LintRule; 7] = [
        Self::Shadowing,
        Self::UnusedBinding,
        Self::LineTooLong,
        Self::ForbiddenLegacySyntax,
        Self::MissingPubDoc,
        Self::RedundantParens,
        Self::InvalidLintDirective,
    ];

    /// Stable machine-readable rule ID used in SARIF and `// gift-lint: allow(<id>, reason = "...")`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        RULE_META[self as usize].0
    }

    /// Short human-readable description for SARIF `shortDescription`.
    #[must_use]
    pub const fn short_description(self) -> &'static str {
        RULE_META[self as usize].1
    }

    /// Default severity for this rule.
    #[must_use]
    pub const fn default_severity(self) -> LintSeverity {
        RULE_META[self as usize].2
    }

    /// Resolves a rule ID string (as written in `// gift-lint: allow(...)`) to a [`LintRule`].
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        let trimmed = id.trim();
        Self::ALL
            .into_iter()
            .find(|&r| RULE_META[r as usize].3 && r.id() == trimmed)
    }
}

/// A single diagnostic finding produced by [`LintEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFinding {
    pub rule: LintRule,
    pub severity: LintSeverity,
    pub message: String,
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub suggestion: Option<String>,
}

/// Configuration for [`LintEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintConfig {
    pub max_line_len: usize,
    pub enabled_rules: BTreeSet<LintRule>,
    pub check_implicit_public_docs: bool,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            max_line_len: 100,
            enabled_rules: LintRule::ALL.into_iter().collect(),
            check_implicit_public_docs: false,
        }
    }
}

struct Sink<'a> {
    file: &'a str,
    out: Vec<LintFinding>,
}

impl<'a> Sink<'a> {
    fn new(file: &'a str) -> Self {
        Self {
            file,
            out: Vec::new(),
        }
    }

    fn push(
        &mut self,
        rule: LintRule,
        line: usize,
        span: (usize, usize),
        msg: impl Into<String>,
        suggestion: Option<String>,
    ) {
        self.out.push(LintFinding {
            rule,
            severity: rule.default_severity(),
            message: msg.into(),
            file: self.file.to_string(),
            line,
            column: span.0,
            end_column: span.1,
            suggestion,
        });
    }

    fn emit(
        &mut self,
        rule: LintRule,
        line: usize,
        span: (usize, usize),
        msg: impl Into<String>,
        hint: impl Into<String>,
    ) {
        self.push(rule, line, span, msg, Some(hint.into()));
    }
}

type LinePass = fn(&LintEngine, &[&str], &mut Sink<'_>);

const LINE_PASSES: &[(LintRule, LinePass)] = &[
    (LintRule::LineTooLong, LintEngine::check_line_length),
    (
        LintRule::ForbiddenLegacySyntax,
        LintEngine::check_legacy_syntax,
    ),
    (LintRule::MissingPubDoc, LintEngine::check_missing_pub_doc),
    (
        LintRule::RedundantParens,
        LintEngine::check_redundant_parens,
    ),
];

/// `(token, require_word_boundary, diagnostic_message, fix_suggestion)`
const LEGACY_TOKENS: &[(&str, bool, &str, &str)] = &[
    (
        "@",
        false,
        "Forbidden legacy `@` annotation (`E-LEX-NO-AT`); use `by Path(...)`, `#N`, or `// gift-lint: allow(...)`",
        "Replace `@attr` with Clean Spec v1.0 `by` or `#N` syntax",
    ),
    (
        ";",
        false,
        "Forbidden explicit semicolon `;` (`E-LEX-NO-SEMI`); Gift v1.0 uses newline ASI",
        "Remove the trailing `;`",
    ),
    (
        "/*",
        false,
        "Forbidden block comment `/* ... */` (`E-LEX-NO-BLOCK-COMMENT`); use `//` line comments",
        "Convert block comment to `//` line comments",
    ),
    (
        "?.",
        false,
        "Forbidden optional chaining `?.` (`E-LEX-NO-OPT-CHAIN`); use `?`, `??`, or `match`",
        "Rewrite `?.` using `match` or postfix `?`",
    ),
    (
        "unsafe",
        true,
        "Forbidden `unsafe` keyword (`E-SYN-NO-UNSAFE`); isolate external boundaries via `port`",
        "Remove `unsafe` and route effects through a `port`",
    ),
];

/// Deterministic Clean Spec v1.0 hygiene linter.
#[derive(Debug, Clone)]
pub struct LintEngine {
    config: LintConfig,
}

impl Default for LintEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LintEngine {
    /// Creates a new [`LintEngine`] with default Clean Spec v1.0 settings.
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: LintConfig::default(),
        }
    }

    /// Creates a new [`LintEngine`] with a custom [`LintConfig`].
    #[must_use]
    pub fn with_config(config: LintConfig) -> Self {
        Self { config }
    }

    /// Returns the active [`LintConfig`].
    #[must_use]
    pub fn config(&self) -> &LintConfig {
        &self.config
    }

    /// Runs all enabled hygiene rules on `src` and returns findings sorted deterministically
    /// by `(file, line, column, rule)`.
    #[must_use]
    pub fn check(&self, file: &str, src: &str) -> Vec<LintFinding> {
        let lines: Vec<&str> = src.lines().collect();
        let mut sink = Sink::new(file);
        let mut suppressions: BTreeMap<usize, BTreeSet<LintRule>> = BTreeMap::new();

        self.collect_suppressions(&lines, &mut suppressions, &mut sink);
        for &(rule, pass) in LINE_PASSES {
            if self.is_enabled(rule) {
                pass(self, &lines, &mut sink);
            }
        }
        if self.is_enabled(LintRule::Shadowing) || self.is_enabled(LintRule::UnusedBinding) {
            self.check_bindings(&lines, &mut sink);
        }

        sink.out.retain(|f| {
            f.rule == LintRule::InvalidLintDirective
                || !suppressions
                    .get(&f.line)
                    .is_some_and(|s| s.contains(&f.rule))
        });
        sink.out.sort_by(|a, b| {
            a.file
                .cmp(&b.file)
                .then(a.line.cmp(&b.line))
                .then(a.column.cmp(&b.column))
                .then(a.rule.cmp(&b.rule))
                .then(a.message.cmp(&b.message))
        });
        sink.out
    }

    fn is_enabled(&self, rule: LintRule) -> bool {
        self.config.enabled_rules.contains(&rule)
    }

    fn collect_suppressions(
        &self,
        lines: &[&str],
        suppressions: &mut BTreeMap<usize, BTreeSet<LintRule>>,
        sink: &mut Sink<'_>,
    ) {
        let emit_invalid = self.is_enabled(LintRule::InvalidLintDirective);
        for (idx, line) in lines.iter().enumerate() {
            let line_no = idx + 1;
            let Some(rest) = line.trim().strip_prefix("// gift-lint:") else {
                continue;
            };
            let span = (1, line.chars().count() + 1);
            let Some(inner) = rest
                .trim()
                .strip_prefix("allow(")
                .and_then(|s| s.strip_suffix(')'))
            else {
                if emit_invalid {
                    sink.emit(
                        LintRule::InvalidLintDirective,
                        line_no,
                        span,
                        "Expected `// gift-lint: allow(<rule_id>, reason = \"...\")`",
                        "// gift-lint: allow(<rule_id>, reason = \"justification\")",
                    );
                }
                continue;
            };
            let mut parts = inner.splitn(2, ',');
            let rule_str = parts.next().map_or("", str::trim);
            let reason_part = parts.next().map_or("", str::trim);
            let valid_reason = reason_part
                .strip_prefix("reason")
                .map(str::trim_start)
                .and_then(|s| s.strip_prefix('='))
                .map(str::trim)
                .and_then(|s| s.strip_prefix('"'))
                .and_then(|s| s.strip_suffix('"'))
                .is_some_and(|r| !r.trim().is_empty());

            match (LintRule::from_id(rule_str), valid_reason) {
                (Some(rule), true) => {
                    suppressions.entry(line_no).or_default().insert(rule);
                    suppressions.entry(line_no + 1).or_default().insert(rule);
                }
                (None, _) if emit_invalid => sink.push(
                    LintRule::InvalidLintDirective,
                    line_no,
                    span,
                    format!("Unknown lint rule `{rule_str}` in suppression directive"),
                    None,
                ),
                (Some(_), false) if emit_invalid => sink.emit(
                    LintRule::InvalidLintDirective,
                    line_no,
                    span,
                    "Suppression directive requires a non-empty `reason = \"...\"`",
                    format!("// gift-lint: allow({rule_str}, reason = \"explain why\")"),
                ),
                _ => {}
            }
        }
    }

    fn check_line_length(&self, lines: &[&str], sink: &mut Sink<'_>) {
        let limit = self.config.max_line_len;
        for (idx, line) in lines.iter().enumerate() {
            let char_len = line.chars().count();
            if char_len > limit {
                sink.emit(
                    LintRule::LineTooLong,
                    idx + 1,
                    (limit + 1, char_len + 1),
                    format!("Line length {char_len} exceeds limit of {limit} characters"),
                    "Wrap this line to stay within the line width limit",
                );
            }
        }
    }

    fn check_legacy_syntax(&self, lines: &[&str], sink: &mut Sink<'_>) {
        for (idx, line) in lines.iter().enumerate() {
            let (line_no, code) = (idx + 1, strip_strings_and_line_comment(line));
            let (bytes, mut i) = (code.as_bytes(), 0usize);
            while i < bytes.len() {
                if let Some(&(tok, _wb, msg, hint)) =
                    LEGACY_TOKENS.iter().find(|&&(tok, wb, _, _)| {
                        bytes[i..].starts_with(tok.as_bytes())
                            && (!wb || is_word_boundary(bytes, i, i + tok.len()))
                    })
                {
                    sink.emit(
                        LintRule::ForbiddenLegacySyntax,
                        line_no,
                        (i + 1, i + 1 + tok.len()),
                        msg,
                        hint,
                    );
                    i += tok.len();
                } else {
                    i += 1;
                }
            }
            if code.trim().starts_with("bind ")
                && let Some(pos) = code.find(".*")
            {
                sink.emit(
                    LintRule::ForbiddenLegacySyntax, line_no, (pos + 1, pos + 3),
                    "Forbidden wildcard import `.*` (`E-SYN-WILDCARD-IMPORT`); use explicit import lists",
                    "Replace `.*` with explicit named items `{ ... }`",
                );
            }
        }
    }

    fn check_missing_pub_doc(&self, lines: &[&str], sink: &mut Sink<'_>) {
        let mut brace_depth = 0usize;
        for (idx, line) in lines.iter().enumerate() {
            let code = strip_strings_and_line_comment(line);
            let trimmed = code.trim();
            if brace_depth == 0
                && let Some((kind, name)) =
                    extract_item_header(trimmed, self.config.check_implicit_public_docs)
                && !has_preceding_outer_doc(lines, idx)
            {
                let col = line.len() - line.trim_start().len() + 1;
                sink.emit(
                    LintRule::MissingPubDoc,
                    idx + 1,
                    (col, col + trimmed.chars().count()),
                    format!("Public {kind} `{name}` is missing a `///` documentation comment"),
                    format!("Add a `///` doc comment above `{kind} {name}`"),
                );
            }
            for b in code.bytes() {
                if b == b'{' {
                    brace_depth += 1;
                } else if b == b'}' {
                    brace_depth = brace_depth.saturating_sub(1);
                }
            }
        }
    }

    fn check_redundant_parens(&self, lines: &[&str], sink: &mut Sink<'_>) {
        for (idx, line) in lines.iter().enumerate() {
            let (line_no, code) = (idx + 1, strip_strings_and_line_comment(line));
            if let Some(pos) = find_keyword_paren_before_brace(&code, "when") {
                sink.emit(
                    LintRule::RedundantParens,
                    line_no,
                    (pos + 1, pos + 2),
                    "Redundant parentheses around `when` condition",
                    "Remove the outer parentheses around the `when` condition",
                );
            }
            if let Some(eq_idx) = code.find('=') {
                let (lhs, rhs) = (code[..eq_idx].trim(), code[eq_idx + 1..].trim());
                if lhs.starts_with("bind ") && is_single_wrapped_atom(rhs) {
                    let col = eq_idx + 1 + code[eq_idx + 1..].find('(').unwrap_or(0) + 1;
                    sink.emit(
                        LintRule::RedundantParens,
                        line_no,
                        (col, col + rhs.len()),
                        "Redundant parentheses around simple binding expression",
                        format!(
                            "Remove outer parentheses: `{}`",
                            rhs[1..rhs.len() - 1].trim()
                        ),
                    );
                }
            }
            if let Some(pos) = find_double_parens(&code) {
                sink.emit(
                    LintRule::RedundantParens,
                    line_no,
                    (pos + 1, pos + 3),
                    "Redundant double parentheses `((...))`",
                    "Collapse nested parentheses to a single pair",
                );
            }
        }
    }

    fn check_bindings(&self, lines: &[&str], sink: &mut Sink<'_>) {
        struct BindingInfo {
            name: String,
            line: usize,
            column: usize,
            used: bool,
            is_param: bool,
        }

        let mut scopes: Vec<Vec<BindingInfo>> = vec![Vec::new()];
        for (idx, line) in lines.iter().enumerate() {
            let (line_no, code) = (idx + 1, strip_strings_and_line_comment(line));
            let trimmed = code.trim();

            let mut fn_params: Vec<(String, usize)> = Vec::new();
            if trimmed
                .strip_prefix("pub ")
                .unwrap_or(trimmed)
                .starts_with("fn ")
                && let (Some(lp), Some(rp)) = (code.find('('), code.find(')'))
                && lp < rp
            {
                let mut offset = lp + 1;
                for part in code[lp + 1..rp].split(',') {
                    let name_part = part.split(':').next().unwrap_or("").trim();
                    if is_valid_ident(name_part) && !name_part.starts_with('_') {
                        fn_params.push((
                            name_part.to_string(),
                            offset + part.find(name_part).unwrap_or(0) + 1,
                        ));
                    }
                    offset += part.len() + 1;
                }
            }

            let new_binding = if scopes.len() > 1
                && let Some(after_bind) = trimmed.strip_prefix("bind ")
                && let Some(eq_pos) = after_bind.find('=')
            {
                let ident = after_bind[..eq_pos]
                    .trim()
                    .split(':')
                    .next()
                    .unwrap_or("")
                    .trim();
                (is_valid_ident(ident) && ident != "_").then(|| {
                    let bp = code.find("bind ").unwrap_or(0);
                    let col = code[bp + 5..].find(ident).map_or(bp + 6, |p| bp + 6 + p);
                    (ident.to_string(), col, &after_bind[eq_pos + 1..])
                })
            } else {
                None
            };

            let scan_slice = new_binding
                .as_ref()
                .map_or(code.as_str(), |(_, _, rhs)| rhs);
            for ident in extract_idents(scan_slice) {
                if let Some(b) = scopes
                    .iter_mut()
                    .rev()
                    .find_map(|s| s.iter_mut().rev().find(|b| b.name == ident))
                {
                    b.used = true;
                }
            }

            if let Some((name, col, _)) = new_binding {
                if self.is_enabled(LintRule::Shadowing)
                    && scopes.iter().any(|s| s.iter().any(|b| b.name == name))
                {
                    sink.emit(
                        LintRule::Shadowing,
                        line_no,
                        (col, col + name.len()),
                        format!("Binding `{name}` shadows an earlier binding in scope"),
                        format!("Rename `{name}` to avoid shadowing"),
                    );
                }
                if let Some(cur) = scopes.last_mut() {
                    cur.push(BindingInfo {
                        name,
                        line: line_no,
                        column: col,
                        used: false,
                        is_param: false,
                    });
                }
            }

            for b in code.bytes() {
                if b == b'{' {
                    scopes.push(
                        fn_params
                            .drain(..)
                            .map(|(name, column)| BindingInfo {
                                name,
                                line: line_no,
                                column,
                                used: true,
                                is_param: true,
                            })
                            .collect(),
                    );
                } else if b == b'}'
                    && scopes.len() > 1
                    && let Some(closed) = scopes.pop()
                    && self.is_enabled(LintRule::UnusedBinding)
                {
                    for bi in closed
                        .into_iter()
                        .filter(|b| !b.is_param && !b.used && !b.name.starts_with('_'))
                    {
                        sink.emit(
                            LintRule::UnusedBinding,
                            bi.line,
                            (bi.column, bi.column + bi.name.len()),
                            format!("Local binding `{}` appears unused", bi.name),
                            format!("Prefix with `_{}` or remove unused binding", bi.name),
                        );
                    }
                }
            }
        }
    }
}

/// Serializes lint findings into a deterministic OASIS SARIF 2.1.0 JSON document.
#[must_use]
pub fn findings_to_sarif(findings: &[LintFinding]) -> String {
    let rules_used: BTreeSet<LintRule> = findings.iter().map(|f| f.rule).collect();
    let mut out = String::from(
        "{\n  \"$schema\": \"https://json.schemastore.org/sarif-2.1.0.json\",\n  \"version\": \"2.1.0\",\n  \"runs\": [\n    {\n      \"tool\": {\n        \"driver\": {\n          \"name\": \"gift-lint\",\n          \"version\": \"1.0.0\",\n          \"rules\": [",
    );
    if !rules_used.is_empty() {
        out.push('\n');
        for (i, rule) in rules_used.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            let _ = write!(
                out,
                "            {{\n              \"id\": \"{}\",\n              \"shortDescription\": {{ \"text\": \"{}\" }},\n              \"defaultConfiguration\": {{ \"level\": \"{}\" }}\n            }}",
                json_escape(rule.id()),
                json_escape(rule.short_description()),
                rule.default_severity().sarif_level(),
            );
        }
        out.push_str("\n          ");
    }
    out.push_str("]\n        }\n      },\n      \"results\": [");
    if !findings.is_empty() {
        out.push('\n');
        for (i, f) in findings.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            let _ = write!(
                out,
                "        {{\n          \"ruleId\": \"{}\",\n          \"level\": \"{}\",\n          \"message\": {{ \"text\": \"{}\" }},\n          \"locations\": [\n            {{\n              \"physicalLocation\": {{\n                \"artifactLocation\": {{ \"uri\": \"{}\" }},\n                \"region\": {{\n                  \"startLine\": {},\n                  \"startColumn\": {},\n                  \"endColumn\": {}\n                }}\n              }}\n            }}\n          ]\n        }}",
                json_escape(f.rule.id()),
                f.severity.sarif_level(),
                json_escape(&f.message),
                json_escape(&f.file),
                f.line,
                f.column,
                f.end_column,
            );
        }
        out.push_str("\n      ");
    }
    out.push_str("]\n    }\n  ]\n}\n");
    out
}

fn json_escape(s: &str) -> String {
    let mut buf = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => buf.push_str("\\\""),
            '\\' => buf.push_str("\\\\"),
            '\n' => buf.push_str("\\n"),
            '\r' => buf.push_str("\\r"),
            '\t' => buf.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(buf, "\\u{:04x}", c as u32);
            }
            c => buf.push(c),
        }
    }
    buf
}

fn extract_item_header(trimmed: &str, check_implicit: bool) -> Option<(&str, &str)> {
    let (rest, explicit) = match trimmed.strip_prefix("pub ") {
        Some(r) => (r, true),
        None if check_implicit => (trimmed, false),
        None => return None,
    };
    let mut words = rest.split_whitespace();
    let kind = words.next()?;
    if !(matches!(kind, "fn" | "type" | "port" | "unit") || (explicit && kind == "bind")) {
        return None;
    }
    let fallback = if explicit { "<item>" } else { "" };
    let name = words
        .next()
        .unwrap_or(fallback)
        .split(['(', '<', ':', '{', '='])
        .next()
        .unwrap_or(fallback);
    if !explicit && (name.is_empty() || name.starts_with('_')) {
        return None;
    }
    Some((kind, name))
}

/// Replaces string literal contents with spaces and strips trailing `//` line comments
/// while preserving byte/column offsets for everything outside strings and comments.
fn strip_strings_and_line_comment(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let (mut i, mut in_string) = (0usize, false);
    while i < bytes.len() {
        if in_string {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                out.push_str("  ");
                i += 2;
            } else {
                in_string = bytes[i] != b'"';
                out.push(if in_string { ' ' } else { '"' });
                i += 1;
            }
        } else if bytes[i..].starts_with(b"//") {
            break;
        } else if bytes[i] == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
        } else {
            let ch = line[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}
fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_word_boundary(bytes: &[u8], start: usize, end: usize) -> bool {
    (start == 0 || !is_ident_char(bytes[start - 1]))
        && (end >= bytes.len() || !is_ident_char(bytes[end]))
}

fn has_preceding_outer_doc(lines: &[&str], item_idx: usize) -> bool {
    for line in lines[..item_idx].iter().rev() {
        let t = line.trim();
        if t.starts_with("///") && !t.starts_with("////") {
            return true;
        }
        if !t.starts_with("// gift-lint:") {
            break;
        }
    }
    false
}

fn find_keyword_paren_before_brace(code: &str, keyword: &str) -> Option<usize> {
    let pos = code.find(&format!("{keyword} ("))?;
    if !is_word_boundary(code.as_bytes(), pos, pos + keyword.len()) {
        return None;
    }
    let paren_start = pos + keyword.len() + 1;
    let rest = &code[paren_start..];
    let mut depth = 0usize;
    for (offset, ch) in rest.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return rest[offset + 1..]
                    .trim_start()
                    .starts_with('{')
                    .then_some(paren_start);
            }
        }
    }
    None
}

fn is_single_wrapped_atom(expr: &str) -> bool {
    if !(expr.starts_with('(') && expr.ends_with(')') && expr.len() >= 3) {
        return false;
    }
    let inner = expr[1..expr.len() - 1].trim();
    !inner.is_empty()
        && !inner.contains([',', '(', ')', ' '])
        && inner.bytes().all(|b| is_ident_char(b) || b == b'.')
}

fn find_double_parens(code: &str) -> Option<usize> {
    let bytes = code.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == b'(' && bytes[i + 1] == b'(' {
            let (mut depth, mut inner_close) = (0usize, None);
            for (j, &b) in bytes.iter().enumerate().skip(i) {
                if b == b'(' {
                    depth += 1;
                } else if b == b')' {
                    depth -= 1;
                    if depth == 1 && inner_close.is_none() {
                        inner_close = Some(j);
                    } else if depth == 0 {
                        if inner_close == Some(j - 1) {
                            return Some(i);
                        }
                        break;
                    }
                }
            }
        }
    }
    None
}

fn is_valid_ident(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && is_ident_start(b[0]) && b.iter().copied().all(is_ident_char)
}

fn extract_idents(code: &str) -> Vec<&str> {
    let bytes = code.as_bytes();
    let (mut idents, mut i) = (Vec::new(), 0usize);
    while i < bytes.len() {
        if is_ident_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            idents.push(&code[start..i]);
        } else {
            i += 1;
        }
    }
    idents
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triggers_all_core_hygiene_rules() {
        let src = format!(
            "// {}\npub fn process(x: Int) -> Int {{\n  bind x = (42)\n  bind unused_val = 10\n  when (x > 0) {{\n    bind z = ((x + 1))\n    z\n  }}\n}}\n@derive(Eq)\ntype Bad = Int;\n",
            "a".repeat(110)
        );
        let rules_hit: BTreeSet<LintRule> = LintEngine::new()
            .check("src/demo.gift", &src)
            .into_iter()
            .map(|f| f.rule)
            .collect();
        for expected in [
            LintRule::LineTooLong,
            LintRule::MissingPubDoc,
            LintRule::Shadowing,
            LintRule::UnusedBinding,
            LintRule::RedundantParens,
            LintRule::ForbiddenLegacySyntax,
        ] {
            assert!(rules_hit.contains(&expected));
        }
    }

    #[test]
    fn suppression_directive_works_and_rejects_missing_reason() {
        let src = "// gift-lint: allow(missing_pub_doc, reason = \"internal test fixture\")\npub fn documented_by_suppression() -> Int { 1 }\n// gift-lint: allow(shadowing)\nfn bad_directive() -> Int { 1 }\n";
        let findings = LintEngine::new().check("src/suppress.gift", src);
        assert!(!findings.iter().any(|f| f.rule == LintRule::MissingPubDoc));
        assert!(
            findings
                .iter()
                .any(|f| f.rule == LintRule::InvalidLintDirective)
        );
    }

    #[test]
    fn emits_deterministic_sarif_2_1_0_json() {
        let findings = LintEngine::new().check(
            "src/main.gift",
            "pub fn legacy() -> Int {\n  bind x = 1;\n  x\n}\n",
        );
        assert!(!findings.is_empty());
        let sarif_a = findings_to_sarif(&findings);
        assert_eq!(sarif_a, findings_to_sarif(&findings));
        for needle in [
            "\"version\": \"2.1.0\"",
            "sarif-2.1.0.json",
            "\"name\": \"gift-lint\"",
            "\"ruleId\": \"forbidden_legacy_syntax\"",
            "\"ruleId\": \"missing_pub_doc\"",
            "\"uri\": \"src/main.gift\"",
        ] {
            assert!(sarif_a.contains(needle));
        }
    }

    #[test]
    fn ignores_legacy_tokens_inside_strings_and_line_comments() {
        let src = "/// Clean function mentioning legacy tokens only in strings and comments.\npub fn clean() -> String {\n  // legacy examples: @attr; /* block */ a?.b unsafe\n  \"@not_an_attr; /* not a comment */ a?.b unsafe\"\n}\n";
        let findings = LintEngine::new().check("src/clean.gift", src);
        assert!(
            findings.is_empty(),
            "expected no findings, got: {findings:?}"
        );
    }
}
