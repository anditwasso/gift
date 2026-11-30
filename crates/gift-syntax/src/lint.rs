#![forbid(unsafe_code)]

//! Clean Spec v1.0 static hygiene linter and deterministic OASIS SARIF 2.1.0 emitter.
//!
//! Checks Gift Core v1.0 source files for:
//! - Local binding shadowing (`shadowing`)
//! - Unused local bindings (`unused_binding`)
//! - Overly long lines (`line_too_long`)
//! - Forbidden legacy syntax remnants (`forbidden_legacy_syntax`: `@`, `;`, `/* */`, `?.`, `unsafe`, wildcard `*`)
//! - Missing `///` documentation on `pub` items (`missing_pub_doc`)
//! - Redundant outer parentheses (`redundant_parens`)
//! - Invalid `// gift-lint: allow(...)` directives (`invalid_lint_directive` / `E-LINT-INVALID-DIRECTIVE`)
//!
//! Emits deterministic OASIS SARIF 2.1.0 JSON via [`findings_to_sarif`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Diagnostic code for malformed `// gift-lint: allow(...)` suppression directives.
pub const E_LINT_INVALID_DIRECTIVE: &str = "E-LINT-INVALID-DIRECTIVE";

/// Severity level for a lint finding (maps directly to OASIS SARIF 2.1.0 `level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LintSeverity {
    /// Hard violation (e.g., forbidden legacy syntax or malformed lint directive).
    Error,
    /// Hygiene warning (e.g., shadowing, unused binding, line too long, missing doc).
    Warning,
    /// Stylistic suggestion (e.g., redundant parentheses).
    Note,
}

impl LintSeverity {
    /// SARIF 2.1.0 `level` string.
    #[must_use]
    pub const fn sarif_level(self) -> &'static str {
        match self {
            LintSeverity::Error => "error",
            LintSeverity::Warning => "warning",
            LintSeverity::Note => "note",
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
    /// Local `bind` shadows an existing binding or parameter in scope.
    Shadowing,
    /// Local `bind` (not prefixed with `_`) appears unused in its scope.
    UnusedBinding,
    /// Source line exceeds the configured maximum character width.
    LineTooLong,
    /// Forbidden v0 / legacy syntax remnant (`@`, `;`, `/*`, `?.`, `unsafe`, wildcard `bind a.*`).
    ForbiddenLegacySyntax,
    /// Public (`pub`) item lacks a preceding `///` doc comment block.
    MissingPubDoc,
    /// Unnecessary outer parentheses around a condition, binding RHS, or double-wrapped expression.
    RedundantParens,
    /// Malformed `// gift-lint: allow(...)` directive missing non-empty `reason = "..."` or unknown rule.
    InvalidLintDirective,
}

impl LintRule {
    /// All lint rules in canonical order.
    pub const ALL: [LintRule; 7] = [
        LintRule::Shadowing,
        LintRule::UnusedBinding,
        LintRule::LineTooLong,
        LintRule::ForbiddenLegacySyntax,
        LintRule::MissingPubDoc,
        LintRule::RedundantParens,
        LintRule::InvalidLintDirective,
    ];

    /// Stable machine-readable rule ID used in SARIF and `// gift-lint: allow(<id>, reason = "...")`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            LintRule::Shadowing => "shadowing",
            LintRule::UnusedBinding => "unused_binding",
            LintRule::LineTooLong => "line_too_long",
            LintRule::ForbiddenLegacySyntax => "forbidden_legacy_syntax",
            LintRule::MissingPubDoc => "missing_pub_doc",
            LintRule::RedundantParens => "redundant_parens",
            LintRule::InvalidLintDirective => E_LINT_INVALID_DIRECTIVE,
        }
    }

    /// Short human-readable description for SARIF `shortDescription`.
    #[must_use]
    pub const fn short_description(self) -> &'static str {
        match self {
            LintRule::Shadowing => "Local binding shadows an existing binding in scope",
            LintRule::UnusedBinding => "Local binding is never referenced in its scope",
            LintRule::LineTooLong => "Line exceeds maximum configured length",
            LintRule::ForbiddenLegacySyntax => "Forbidden legacy v0 syntax remnant in Clean Spec v1.0",
            LintRule::MissingPubDoc => "Public item is missing a `///` documentation comment",
            LintRule::RedundantParens => "Redundant parentheses around expression",
            LintRule::InvalidLintDirective => "Malformed `// gift-lint: allow(...)` suppression directive",
        }
    }

    /// Default severity for this rule.
    #[must_use]
    pub const fn default_severity(self) -> LintSeverity {
        match self {
            LintRule::Shadowing => LintSeverity::Warning,
            LintRule::UnusedBinding => LintSeverity::Warning,
            LintRule::LineTooLong => LintSeverity::Warning,
            LintRule::ForbiddenLegacySyntax => LintSeverity::Error,
            LintRule::MissingPubDoc => LintSeverity::Warning,
            LintRule::RedundantParens => LintSeverity::Note,
            LintRule::InvalidLintDirective => LintSeverity::Error,
        }
    }

    /// Resolves a rule ID string (as written in `// gift-lint: allow(...)`) to a [`LintRule`].
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim() {
            "shadowing" => Some(LintRule::Shadowing),
            "unused_binding" => Some(LintRule::UnusedBinding),
            "line_too_long" => Some(LintRule::LineTooLong),
            "forbidden_legacy_syntax" => Some(LintRule::ForbiddenLegacySyntax),
            "missing_pub_doc" => Some(LintRule::MissingPubDoc),
            "redundant_parens" => Some(LintRule::RedundantParens),
            _ => None,
        }
    }
}

/// A single diagnostic finding produced by [`LintEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFinding {
    /// Rule that triggered this finding.
    pub rule: LintRule,
    /// Severity level of the finding.
    pub severity: LintSeverity,
    /// Human-readable explanation.
    pub message: String,
    /// Logical file path / URI.
    pub file: String,
    /// 1-based line number.
    pub line: usize,
    /// 1-based start column (character index).
    pub column: usize,
    /// 1-based end column (exclusive character index).
    pub end_column: usize,
    /// Optional fix hint.
    pub suggestion: Option<String>,
}

/// Configuration for [`LintEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintConfig {
    /// Maximum allowed characters per line before triggering [`LintRule::LineTooLong`].
    pub max_line_len: usize,
    /// Set of enabled rules.
    pub enabled_rules: BTreeSet<LintRule>,
    /// If `true`, also flag Clean Spec v1.0 implicitly public top-level items (not prefixed with `_`).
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
        let mut findings = Vec::new();
        let mut suppressions: BTreeMap<usize, BTreeSet<LintRule>> = BTreeMap::new();

        // Pass 0: parse `// gift-lint: allow(...)` directives.
        self.collect_suppressions(file, &lines, &mut suppressions, &mut findings);

        // Pass 1: line-level rules (line length, legacy syntax, missing pub doc, redundant parens).
        if self.is_enabled(LintRule::LineTooLong) {
            self.check_line_length(file, &lines, &mut findings);
        }
        if self.is_enabled(LintRule::ForbiddenLegacySyntax) {
            self.check_legacy_syntax(file, &lines, &mut findings);
        }
        if self.is_enabled(LintRule::MissingPubDoc) {
            self.check_missing_pub_doc(file, &lines, &mut findings);
        }
        if self.is_enabled(LintRule::RedundantParens) {
            self.check_redundant_parens(file, &lines, &mut findings);
        }

        // Pass 2: scope-aware binding rules (shadowing & unused binding heuristic).
        if self.is_enabled(LintRule::Shadowing) || self.is_enabled(LintRule::UnusedBinding) {
            self.check_bindings(file, &lines, &mut findings);
        }

        // Apply valid `// gift-lint: allow(...)` suppressions (never suppress invalid directives).
        findings.retain(|f| {
            if f.rule == LintRule::InvalidLintDirective {
                return true;
            }
            let suppressed_here = suppressions
                .get(&f.line)
                .is_some_and(|set| set.contains(&f.rule));
            !suppressed_here
        });

        findings.sort_by(|a, b| {
            a.file
                .cmp(&b.file)
                .then(a.line.cmp(&b.line))
                .then(a.column.cmp(&b.column))
                .then(a.rule.cmp(&b.rule))
                .then(a.message.cmp(&b.message))
        });

        findings
    }

    fn is_enabled(&self, rule: LintRule) -> bool {
        self.config.enabled_rules.contains(&rule)
    }

    fn collect_suppressions(
        &self,
        file: &str,
        lines: &[&str],
        suppressions: &mut BTreeMap<usize, BTreeSet<LintRule>>,
        findings: &mut Vec<LintFinding>,
    ) {
        for (idx, line) in lines.iter().enumerate() {
            let line_no = idx + 1;
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("// gift-lint:") else {
                continue;
            };
            let rest = rest.trim();
            let Some(inner) = rest.strip_prefix("allow(").and_then(|s| s.strip_suffix(')')) else {
                if self.is_enabled(LintRule::InvalidLintDirective) {
                    findings.push(LintFinding {
                        rule: LintRule::InvalidLintDirective,
                        severity: LintRule::InvalidLintDirective.default_severity(),
                        message: "Expected `// gift-lint: allow(<rule_id>, reason = \"...\")`".to_string(),
                        file: file.to_string(),
                        line: line_no,
                        column: 1,
                        end_column: line.chars().count() + 1,
                        suggestion: Some(
                            "// gift-lint: allow(<rule_id>, reason = \"justification\")".to_string(),
                        ),
                    });
                }
                continue;
            };

            let mut parts = inner.splitn(2, ',');
            let rule_str = parts.next().map(str::trim).unwrap_or("");
            let reason_part = parts.next().map(str::trim).unwrap_or("");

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
                    // Suppresses the directive line and the immediately following line.
                    suppressions.entry(line_no).or_default().insert(rule);
                    suppressions.entry(line_no + 1).or_default().insert(rule);
                }
                (None, _) => {
                    if self.is_enabled(LintRule::InvalidLintDirective) {
                        findings.push(LintFinding {
                            rule: LintRule::InvalidLintDirective,
                            severity: LintRule::InvalidLintDirective.default_severity(),
                            message: format!("Unknown lint rule `{rule_str}` in suppression directive"),
                            file: file.to_string(),
                            line: line_no,
                            column: 1,
                            end_column: line.chars().count() + 1,
                            suggestion: None,
                        });
                    }
                }
                (Some(_), false) => {
                    if self.is_enabled(LintRule::InvalidLintDirective) {
                        findings.push(LintFinding {
                            rule: LintRule::InvalidLintDirective,
                            severity: LintRule::InvalidLintDirective.default_severity(),
                            message: "Suppression directive requires a non-empty `reason = \"...\"`".to_string(),
                            file: file.to_string(),
                            line: line_no,
                            column: 1,
                            end_column: line.chars().count() + 1,
                            suggestion: Some(format!(
                                "// gift-lint: allow({rule_str}, reason = \"explain why\")"
                            )),
                        });
                    }
                }
            }
        }
    }

    fn check_line_length(&self, file: &str, lines: &[&str], findings: &mut Vec<LintFinding>) {
        for (idx, line) in lines.iter().enumerate() {
            let char_len = line.chars().count();
            if char_len > self.config.max_line_len {
                findings.push(LintFinding {
                    rule: LintRule::LineTooLong,
                    severity: LintRule::LineTooLong.default_severity(),
                    message: format!(
                        "Line length {char_len} exceeds limit of {} characters",
                        self.config.max_line_len
                    ),
                    file: file.to_string(),
                    line: idx + 1,
                    column: self.config.max_line_len + 1,
                    end_column: char_len + 1,
                    suggestion: Some("Wrap this line to stay within the line width limit".to_string()),
                });
            }
        }
    }

    fn check_legacy_syntax(&self, file: &str, lines: &[&str], findings: &mut Vec<LintFinding>) {
        for (idx, line) in lines.iter().enumerate() {
            let line_no = idx + 1;
            let code = strip_strings_and_line_comment(line);
            let bytes = code.as_bytes();
            let mut i = 0usize;

            while i < bytes.len() {
                match bytes[i] {
                    b'@' => {
                        findings.push(LintFinding {
                            rule: LintRule::ForbiddenLegacySyntax,
                            severity: LintRule::ForbiddenLegacySyntax.default_severity(),
                            message: "Forbidden legacy `@` annotation (`E-LEX-NO-AT`); use `by Path(...)`, `#N`, or `// gift-lint: allow(...)`".to_string(),
                            file: file.to_string(),
                            line: line_no,
                            column: i + 1,
                            end_column: i + 2,
                            suggestion: Some("Replace `@attr` with Clean Spec v1.0 `by` or `#N` syntax".to_string()),
                        });
                        i += 1;
                    }
                    b';' => {
                        findings.push(LintFinding {
                            rule: LintRule::ForbiddenLegacySyntax,
                            severity: LintRule::ForbiddenLegacySyntax.default_severity(),
                            message: "Forbidden explicit semicolon `;` (`E-LEX-NO-SEMI`); Gift v1.0 uses newline ASI".to_string(),
                            file: file.to_string(),
                            line: line_no,
                            column: i + 1,
                            end_column: i + 2,
                            suggestion: Some("Remove the trailing `;`".to_string()),
                        });
                        i += 1;
                    }
                    b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                        findings.push(LintFinding {
                            rule: LintRule::ForbiddenLegacySyntax,
                            severity: LintRule::ForbiddenLegacySyntax.default_severity(),
                            message: "Forbidden block comment `/* ... */` (`E-LEX-NO-BLOCK-COMMENT`); use `//` line comments".to_string(),
                            file: file.to_string(),
                            line: line_no,
                            column: i + 1,
                            end_column: i + 3,
                            suggestion: Some("Convert block comment to `//` line comments".to_string()),
                        });
                        i += 2;
                    }
                    b'?' if i + 1 < bytes.len() && bytes[i + 1] == b'.' => {
                        findings.push(LintFinding {
                            rule: LintRule::ForbiddenLegacySyntax,
                            severity: LintRule::ForbiddenLegacySyntax.default_severity(),
                            message: "Forbidden optional chaining `?.` (`E-LEX-NO-OPT-CHAIN`); use `?`, `??`, or `match`".to_string(),
                            file: file.to_string(),
                            line: line_no,
                            column: i + 1,
                            end_column: i + 3,
                            suggestion: Some("Rewrite `?.` using `match` or postfix `?`".to_string()),
                        });
                        i += 2;
                    }
                    b'u' if code[i..].starts_with("unsafe")
                        && is_word_boundary(bytes, i, i + 6) =>
                    {
                        findings.push(LintFinding {
                            rule: LintRule::ForbiddenLegacySyntax,
                            severity: LintRule::ForbiddenLegacySyntax.default_severity(),
                            message: "Forbidden `unsafe` keyword (`E-SYN-NO-UNSAFE`); isolate external boundaries via `port`".to_string(),
                            file: file.to_string(),
                            line: line_no,
                            column: i + 1,
                            end_column: i + 7,
                            suggestion: Some("Remove `unsafe` and route effects through a `port`".to_string()),
                        });
                        i += 6;
                    }
                    _ => {
                        i += 1;
                    }
                }
            }

            // Check wildcard import (`bind foo.*`).
            let trimmed = code.trim();
            if trimmed.starts_with("bind ")
                && let Some(pos) = code.find(".*") {
                    findings.push(LintFinding {
                        rule: LintRule::ForbiddenLegacySyntax,
                        severity: LintRule::ForbiddenLegacySyntax.default_severity(),
                        message: "Forbidden wildcard import `.*` (`E-SYN-WILDCARD-IMPORT`); use explicit import lists".to_string(),
                        file: file.to_string(),
                        line: line_no,
                        column: pos + 1,
                        end_column: pos + 3,
                        suggestion: Some("Replace `.*` with explicit named items `{ ... }`".to_string()),
                    });
                }
        }
    }

    fn check_missing_pub_doc(&self, file: &str, lines: &[&str], findings: &mut Vec<LintFinding>) {
        let mut brace_depth = 0usize;

        for (idx, line) in lines.iter().enumerate() {
            let code = strip_strings_and_line_comment(line);
            let trimmed = code.trim();

            if brace_depth == 0 {
                let mut item_name: Option<String> = None;
                let mut item_kind: Option<&str> = None;

                if let Some(rest) = trimmed.strip_prefix("pub ") {
                    let mut words = rest.split_whitespace();
                    if let Some(kind) = words.next()
                        && matches!(kind, "fn" | "type" | "port" | "unit" | "bind") {
                            let name = words
                                .next()
                                .unwrap_or("<item>")
                                .split(['(', '<', ':', '{', '='])
                                .next()
                                .unwrap_or("<item>");
                            item_kind = Some(kind);
                            item_name = Some(name.to_string());
                        }
                } else if self.config.check_implicit_public_docs {
                    let mut words = trimmed.split_whitespace();
                    if let Some(kind) = words.next()
                        && matches!(kind, "fn" | "type" | "port" | "unit") {
                            let name = words
                                .next()
                                .unwrap_or("")
                                .split(['(', '<', ':', '{', '='])
                                .next()
                                .unwrap_or("");
                            if !name.is_empty() && !name.starts_with('_') {
                                item_kind = Some(kind);
                                item_name = Some(name.to_string());
                            }
                        }
                }

                if let (Some(kind), Some(name)) = (item_kind, item_name)
                    && !has_preceding_outer_doc(lines, idx) {
                        let col = line.len() - line.trim_start().len() + 1;
                        findings.push(LintFinding {
                            rule: LintRule::MissingPubDoc,
                            severity: LintRule::MissingPubDoc.default_severity(),
                            message: format!(
                                "Public {kind} `{name}` is missing a `///` documentation comment"
                            ),
                            file: file.to_string(),
                            line: idx + 1,
                            column: col,
                            end_column: col + trimmed.chars().count(),
                            suggestion: Some(format!("Add a `///` doc comment above `{kind} {name}`")),
                        });
                    }
            }

            for b in code.bytes() {
                match b {
                    b'{' => brace_depth += 1,
                    b'}' => brace_depth = brace_depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
    }

    fn check_redundant_parens(&self, file: &str, lines: &[&str], findings: &mut Vec<LintFinding>) {
        for (idx, line) in lines.iter().enumerate() {
            let line_no = idx + 1;
            let code = strip_strings_and_line_comment(line);

            // Pattern 1: `when (expr) {`
            if let Some(pos) = find_keyword_paren_before_brace(&code, "when") {
                findings.push(LintFinding {
                    rule: LintRule::RedundantParens,
                    severity: LintRule::RedundantParens.default_severity(),
                    message: "Redundant parentheses around `when` condition".to_string(),
                    file: file.to_string(),
                    line: line_no,
                    column: pos + 1,
                    end_column: pos + 2,
                    suggestion: Some("Remove the outer parentheses around the `when` condition".to_string()),
                });
            }

            // Pattern 2: `bind name = (simple_atom)`
            if let Some(eq_idx) = code.find('=') {
                let lhs = code[..eq_idx].trim();
                let rhs = code[eq_idx + 1..].trim();
                if lhs.starts_with("bind ") && is_single_wrapped_atom(rhs) {
                    let col = eq_idx + 1 + (code[eq_idx + 1..].find('(').unwrap_or(0)) + 1;
                    findings.push(LintFinding {
                        rule: LintRule::RedundantParens,
                        severity: LintRule::RedundantParens.default_severity(),
                        message: "Redundant parentheses around simple binding expression".to_string(),
                        file: file.to_string(),
                        line: line_no,
                        column: col,
                        end_column: col + rhs.len(),
                        suggestion: Some(format!(
                            "Remove outer parentheses: `{}`",
                            rhs[1..rhs.len() - 1].trim()
                        )),
                    });
                }
            }

            // Pattern 3: double parentheses `((...))` where the outer pair closes together.
            if let Some(pos) = find_double_parens(&code) {
                findings.push(LintFinding {
                    rule: LintRule::RedundantParens,
                    severity: LintRule::RedundantParens.default_severity(),
                    message: "Redundant double parentheses `((...))`".to_string(),
                    file: file.to_string(),
                    line: line_no,
                    column: pos + 1,
                    end_column: pos + 3,
                    suggestion: Some("Collapse nested parentheses to a single pair".to_string()),
                });
            }
        }
    }

    fn check_bindings(&self, file: &str, lines: &[&str], findings: &mut Vec<LintFinding>) {
        #[derive(Debug, Clone)]
        struct BindingInfo {
            name: String,
            line: usize,
            column: usize,
            used: bool,
            is_param: bool,
        }

        let mut scopes: Vec<Vec<BindingInfo>> = vec![Vec::new()];

        for (idx, line) in lines.iter().enumerate() {
            let line_no = idx + 1;
            let code = strip_strings_and_line_comment(line);
            let trimmed = code.trim();

            // Check function header parameters so shadowing a parameter is detected.
            let mut fn_params_to_push: Vec<(String, usize)> = Vec::new();
            let fn_trimmed = trimmed.strip_prefix("pub ").unwrap_or(trimmed);
            if fn_trimmed.starts_with("fn ")
                && let (Some(lp), Some(rp)) = (code.find('('), code.find(')'))
                    && lp < rp {
                        let params_slice = &code[lp + 1..rp];
                        let mut offset = lp + 1;
                        for part in params_slice.split(',') {
                            let name_part = part.split(':').next().unwrap_or("").trim();
                            if is_valid_ident(name_part) && !name_part.starts_with('_') {
                                let rel = part.find(name_part).unwrap_or(0);
                                fn_params_to_push.push((name_part.to_string(), offset + rel + 1));
                            }
                            offset += part.len() + 1;
                        }
                    }

            // Detect local `bind <ident> [: Type] = <rhs>` inside a function/block (`scopes.len() > 1`).
            let mut new_binding: Option<(String, usize, &str)> = None;
            if scopes.len() > 1
                && let Some(after_bind) = trimmed.strip_prefix("bind ")
                    && let Some(eq_pos) = after_bind.find('=') {
                        let lhs = after_bind[..eq_pos].trim();
                        let ident = lhs.split(':').next().unwrap_or("").trim();
                        if is_valid_ident(ident) && ident != "_" {
                            let bind_pos = code.find("bind ").unwrap_or(0);
                            let col = code[bind_pos + 5..]
                                .find(ident)
                                .map(|p| bind_pos + 5 + p + 1)
                                .unwrap_or(bind_pos + 6);
                            let rhs = &after_bind[eq_pos + 1..];
                            new_binding = Some((ident.to_string(), col, rhs));
                        }
                    }

            // Mark identifiers referenced on this line as used.
            // For a `bind x = rhs` line, only scan `rhs` so the LHS declaration doesn't count as a use.
            let scan_slice = if let Some((_, _, rhs)) = new_binding {
                rhs
            } else {
                &code
            };
            for ident in extract_idents(scan_slice) {
                for scope in scopes.iter_mut().rev() {
                    if let Some(binding) = scope.iter_mut().rev().find(|b| b.name == ident) {
                        binding.used = true;
                        break;
                    }
                }
            }

            // Register the new binding after scanning RHS (so `bind x = x + 1` marks outer `x` used
            // and flags shadowing).
            if let Some((name, col, _)) = new_binding {
                let shadows_existing = scopes
                    .iter()
                    .any(|scope| scope.iter().any(|b| b.name == name));
                if shadows_existing && self.is_enabled(LintRule::Shadowing) {
                    findings.push(LintFinding {
                        rule: LintRule::Shadowing,
                        severity: LintRule::Shadowing.default_severity(),
                        message: format!("Binding `{name}` shadows an earlier binding in scope"),
                        file: file.to_string(),
                        line: line_no,
                        column: col,
                        end_column: col + name.len(),
                        suggestion: Some(format!("Rename `{name}` to avoid shadowing")),
                    });
                }

                if let Some(current) = scopes.last_mut() {
                    current.push(BindingInfo {
                        name,
                        line: line_no,
                        column: col,
                        used: false,
                        is_param: false,
                    });
                }
            }

            // Process braces on this line to push/pop lexical scopes.
            for b in code.bytes() {
                match b {
                    b'{' => {
                        let mut next_scope = Vec::new();
                        if !fn_params_to_push.is_empty() {
                            for (pname, pcol) in fn_params_to_push.drain(..) {
                                next_scope.push(BindingInfo {
                                    name: pname,
                                    line: line_no,
                                    column: pcol,
                                    used: true,
                                    is_param: true,
                                });
                            }
                        }
                        scopes.push(next_scope);
                    }
                    b'}' => {
                        if scopes.len() > 1
                            && let Some(closed) = scopes.pop()
                                && self.is_enabled(LintRule::UnusedBinding) {
                                    for binfo in closed {
                                        if !binfo.is_param
                                            && !binfo.used
                                            && !binfo.name.starts_with('_')
                                        {
                                            findings.push(LintFinding {
                                                rule: LintRule::UnusedBinding,
                                                severity: LintRule::UnusedBinding
                                                    .default_severity(),
                                                message: format!(
                                                    "Local binding `{}` appears unused",
                                                    binfo.name
                                                ),
                                                file: file.to_string(),
                                                line: binfo.line,
                                                column: binfo.column,
                                                end_column: binfo.column + binfo.name.len(),
                                                suggestion: Some(format!(
                                                    "Prefix with `_{}` or remove unused binding",
                                                    binfo.name
                                                )),
                                            });
                                        }
                                    }
                                }
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Serializes lint findings into a deterministic OASIS SARIF 2.1.0 JSON document.
#[must_use]
pub fn findings_to_sarif(findings: &[LintFinding]) -> String {
    let mut rules_used: BTreeSet<LintRule> = BTreeSet::new();
    for f in findings {
        rules_used.insert(f.rule);
    }

    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"$schema\": \"https://json.schemastore.org/sarif-2.1.0.json\",\n");
    out.push_str("  \"version\": \"2.1.0\",\n");
    out.push_str("  \"runs\": [\n");
    out.push_str("    {\n");
    out.push_str("      \"tool\": {\n");
    out.push_str("        \"driver\": {\n");
    out.push_str("          \"name\": \"gift-lint\",\n");
    out.push_str("          \"version\": \"1.0.0\",\n");
    out.push_str("          \"rules\": [");

    if !rules_used.is_empty() {
        out.push('\n');
        for (i, rule) in rules_used.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            out.push_str("            {\n");
            out.push_str("              \"id\": \"");
            push_json_escaped(&mut out, rule.id());
            out.push_str("\",\n");
            out.push_str("              \"shortDescription\": { \"text\": \"");
            push_json_escaped(&mut out, rule.short_description());
            out.push_str("\" },\n");
            out.push_str("              \"defaultConfiguration\": { \"level\": \"");
            out.push_str(rule.default_severity().sarif_level());
            out.push_str("\" }\n");
            out.push_str("            }");
        }
        out.push_str("\n          ");
    }
    out.push_str("]\n");
    out.push_str("        }\n");
    out.push_str("      },\n");
    out.push_str("      \"results\": [");

    if !findings.is_empty() {
        out.push('\n');
        for (i, f) in findings.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            out.push_str("        {\n");
            out.push_str("          \"ruleId\": \"");
            push_json_escaped(&mut out, f.rule.id());
            out.push_str("\",\n");
            out.push_str("          \"level\": \"");
            out.push_str(f.severity.sarif_level());
            out.push_str("\",\n");
            out.push_str("          \"message\": { \"text\": \"");
            push_json_escaped(&mut out, &f.message);
            out.push_str("\" },\n");
            out.push_str("          \"locations\": [\n");
            out.push_str("            {\n");
            out.push_str("              \"physicalLocation\": {\n");
            out.push_str("                \"artifactLocation\": { \"uri\": \"");
            push_json_escaped(&mut out, &f.file);
            out.push_str("\" },\n");
            out.push_str("                \"region\": {\n");
            out.push_str(&format!("                  \"startLine\": {},\n", f.line));
            out.push_str(&format!("                  \"startColumn\": {},\n", f.column));
            out.push_str(&format!("                  \"endColumn\": {}\n", f.end_column));
            out.push_str("                }\n");
            out.push_str("              }\n");
            out.push_str("            }\n");
            out.push_str("          ]\n");
            out.push_str("        }");
        }
        out.push_str("\n      ");
    }
    out.push_str("]\n");
    out.push_str("    }\n");
    out.push_str("  ]\n");
    out.push_str("}\n");
    out
}

fn push_json_escaped(buf: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => buf.push_str("\\\""),
            '\\' => buf.push_str("\\\\"),
            '\n' => buf.push_str("\\n"),
            '\r' => buf.push_str("\\r"),
            '\t' => buf.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                buf.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => buf.push(c),
        }
    }
}

/// Replaces string literal contents with spaces and strips trailing `//` line comments
/// while preserving byte/column offsets for everything outside strings and comments.
fn strip_strings_and_line_comment(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        if in_string {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                out.push(' ');
                out.push(' ');
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_string = false;
                out.push('"');
                i += 1;
                continue;
            }
            out.push(' ');
            i += 1;
        } else {
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                break;
            }
            if bytes[i] == b'"' {
                in_string = true;
                out.push('"');
                i += 1;
                continue;
            }
            let ch = line[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out
}

fn is_word_boundary(bytes: &[u8], start: usize, end: usize) -> bool {
    let before_ok = start == 0
        || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
    let after_ok = end >= bytes.len()
        || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
    before_ok && after_ok
}

fn has_preceding_outer_doc(lines: &[&str], item_idx: usize) -> bool {
    let mut idx = item_idx;
    while idx > 0 {
        idx -= 1;
        let trimmed = lines[idx].trim();
        if trimmed.starts_with("///") && !trimmed.starts_with("////") {
            return true;
        }
        if trimmed.starts_with("// gift-lint:") {
            continue;
        }
        break;
    }
    false
}

fn find_keyword_paren_before_brace(code: &str, keyword: &str) -> Option<usize> {
    let needle = format!("{keyword} (");
    let pos = code.find(&needle)?;
    if !is_word_boundary(code.as_bytes(), pos, pos + keyword.len()) {
        return None;
    }
    let paren_start = pos + keyword.len() + 1;
    let rest = &code[paren_start..];
    let mut depth = 0usize;
    for (offset, ch) in rest.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let after = rest[offset + 1..].trim_start();
                    if after.starts_with('{') {
                        return Some(paren_start);
                    }
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

fn is_single_wrapped_atom(expr: &str) -> bool {
    if !(expr.starts_with('(') && expr.ends_with(')') && expr.len() >= 3) {
        return false;
    }
    let inner = expr[1..expr.len() - 1].trim();
    if inner.is_empty() || inner.contains([',', '(', ')', ' ']) {
        return false;
    }
    inner
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

fn find_double_parens(code: &str) -> Option<usize> {
    let bytes = code.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == b'(' && bytes[i + 1] == b'(' {
            // Check whether the outer `(` matches a `)` immediately after the inner `)`.
            let mut depth = 0usize;
            let mut inner_close: Option<usize> = None;
            for (j, &b) in bytes.iter().enumerate().skip(i) {
                match b {
                    b'(' => depth += 1,
                    b')' => {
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
                    _ => {}
                }
            }
        }
    }
    None
}

fn is_valid_ident(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

fn extract_idents(code: &str) -> Vec<&str> {
    let bytes = code.as_bytes();
    let mut idents = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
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
        let long_comment = format!("// {}", "a".repeat(110));
        let src = format!(
            r#"{long_comment}
pub fn process(x: Int) -> Int {{
  bind x = (42)
  bind unused_val = 10
  when (x > 0) {{
    bind z = ((x + 1))
    z
  }}
}}
@derive(Eq)
type Bad = Int;
"#
        );

        let engine = LintEngine::new();
        let findings = engine.check("src/demo.gift", &src);

        let rules_hit: BTreeSet<LintRule> = findings.iter().map(|f| f.rule).collect();
        assert!(rules_hit.contains(&LintRule::LineTooLong));
        assert!(rules_hit.contains(&LintRule::MissingPubDoc));
        assert!(rules_hit.contains(&LintRule::Shadowing));
        assert!(rules_hit.contains(&LintRule::UnusedBinding));
        assert!(rules_hit.contains(&LintRule::RedundantParens));
        assert!(rules_hit.contains(&LintRule::ForbiddenLegacySyntax));
    }

    #[test]
    fn suppression_directive_works_and_rejects_missing_reason() {
        let src = r#"// gift-lint: allow(missing_pub_doc, reason = "internal test fixture")
pub fn documented_by_suppression() -> Int {
  1
}

// gift-lint: allow(shadowing)
fn bad_directive() -> Int {
  1
}
"#;
        let engine = LintEngine::new();
        let findings = engine.check("src/suppress.gift", src);

        assert!(!findings.iter().any(|f| f.rule == LintRule::MissingPubDoc));
        assert!(findings
            .iter()
            .any(|f| f.rule == LintRule::InvalidLintDirective));
    }

    #[test]
    fn emits_deterministic_sarif_2_1_0_json() {
        let src = "pub fn legacy() -> Int {\n  bind x = 1;\n  x\n}\n";
        let engine = LintEngine::new();
        let findings = engine.check("src/main.gift", src);
        assert!(!findings.is_empty());

        let sarif_a = findings_to_sarif(&findings);
        let sarif_b = findings_to_sarif(&findings);
        assert_eq!(sarif_a, sarif_b);

        assert!(sarif_a.contains("\"version\": \"2.1.0\""));
        assert!(sarif_a.contains("sarif-2.1.0.json"));
        assert!(sarif_a.contains("\"name\": \"gift-lint\""));
        assert!(sarif_a.contains("\"ruleId\": \"forbidden_legacy_syntax\""));
        assert!(sarif_a.contains("\"ruleId\": \"missing_pub_doc\""));
        assert!(sarif_a.contains("\"uri\": \"src/main.gift\""));
    }

    #[test]
    fn ignores_legacy_tokens_inside_strings_and_line_comments() {
        let src = r#"/// Clean function mentioning legacy tokens only in strings and comments.
pub fn clean() -> String {
  // legacy examples: @attr; /* block */ a?.b unsafe
  "@not_an_attr; /* not a comment */ a?.b unsafe"
}
"#;
        let engine = LintEngine::new();
        let findings = engine.check("src/clean.gift", src);
        assert!(
            findings.is_empty(),
            "expected no findings, got: {findings:?}"
        );
    }
}
