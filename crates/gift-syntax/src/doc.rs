#![forbid(unsafe_code)]

//! Documentation extractor, 5-mode doctest parser, and Markdown generator for Gift Core v1.0.
//!
//! Implements `gift doc` extraction over `///` outer doc comments and `//!` inner module doc
//! comments (`////` and longer slash runs are treated as ordinary line comments per
//! `GIFT-CLEAN-SPEC-01` §1.4), parses fenced ```` ```gift[,mode] ```` doctest blocks across all
//! 5 deterministic [`DoctestMode`] variants, attaches doc blocks to following declarations, and
//! renders deterministic Markdown documentation.

use std::fmt;

/// The 5 deterministic doctest execution modes supported by Gift Core v1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DoctestMode {
    /// Default mode (`gift`): compile and execute under `port Test`.
    Run,
    /// Expected compilation failure (`gift,compile_fail`): verify diagnostics are emitted.
    CompileFail,
    /// Formal verification / deterministic simulation (`gift,verify` or `gift,sim`).
    Verify,
    /// Compile-only (`gift,no_run`): type, effect, and borrow check without executing.
    NoRun,
    /// Ignored (`gift,ignore`): skip compilation/execution while keeping lexical sanity.
    Ignore,
}

impl DoctestMode {
    /// All 5 doctest modes in canonical order.
    pub const ALL: [DoctestMode; 5] = [
        DoctestMode::Run,
        DoctestMode::CompileFail,
        DoctestMode::Verify,
        DoctestMode::NoRun,
        DoctestMode::Ignore,
    ];

    /// Canonical info-string tag for this mode.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            DoctestMode::Run => "run",
            DoctestMode::CompileFail => "compile_fail",
            DoctestMode::Verify => "verify",
            DoctestMode::NoRun => "no_run",
            DoctestMode::Ignore => "ignore",
        }
    }

    /// Parses a fenced code block info string (the text after ```` ``` ````) into a
    /// `(DoctestMode, Option<expected_error>)` pair if the fence targets `gift`.
    ///
    /// Supported forms:
    /// - `gift` / `gift,run` -> [`DoctestMode::Run`]
    /// - `gift,compile_fail` / `gift,compile_fail(E-TYP-001)` -> [`DoctestMode::CompileFail`]
    /// - `gift,verify` / `gift,sim` -> [`DoctestMode::Verify`]
    /// - `gift,no_run` -> [`DoctestMode::NoRun`]
    /// - `gift,ignore` -> [`DoctestMode::Ignore`]
    #[must_use]
    pub fn parse_info_string(info: &str) -> Option<(Self, Option<String>)> {
        let trimmed = info.trim();
        if trimmed.is_empty() {
            return None;
        }

        let mut parts = trimmed
            .split([',', ' ', '\t'])
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let lang = parts.next()?;
        if !lang.eq_ignore_ascii_case("gift") {
            return None;
        }

        let mut mode = DoctestMode::Run;
        let mut expected_error: Option<String> = None;

        for token in parts {
            let lower = token.to_ascii_lowercase();
            if lower == "run" {
                mode = DoctestMode::Run;
            } else if lower == "compile_fail" || lower == "compile-fail" {
                mode = DoctestMode::CompileFail;
            } else if let Some(rest) = token
                .strip_prefix("compile_fail(")
                .or_else(|| token.strip_prefix("compile-fail("))
                .and_then(|s| s.strip_suffix(')'))
            {
                mode = DoctestMode::CompileFail;
                let code = rest.trim();
                if !code.is_empty() {
                    expected_error = Some(code.to_string());
                }
            } else if lower == "verify" || lower == "sim" {
                mode = DoctestMode::Verify;
            } else if lower == "no_run" || lower == "no-run" {
                mode = DoctestMode::NoRun;
            } else if lower == "ignore" {
                mode = DoctestMode::Ignore;
            } else {
                // Unknown modifier on a gift fence: do not silently misclassify.
                return None;
            }
        }

        Some((mode, expected_error))
    }
}

impl fmt::Display for DoctestMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Kind of doc comment block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocKind {
    /// Outer doc comment (`///`) attached to the immediately following item.
    Outer,
    /// Inner module doc comment (`//!`) attached to the enclosing module/file.
    Inner,
}

/// Declaration item that an outer `DocBlock` is attached to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedItem {
    /// Declaration keyword (`fn`, `type`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `check`).
    pub kind: String,
    /// Extracted item identifier (or anonymous label for unnamed contracts).
    pub name: String,
    /// Trimmed first-line signature of the declaration.
    pub signature: String,
    /// 1-based source line number where the declaration begins.
    pub line: usize,
}

/// A single fenced ```` ```gift[,mode] ```` doctest extracted from a doc comment block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doctest {
    /// Execution mode of the doctest.
    pub mode: DoctestMode,
    /// Extracted Gift source code inside the fenced block.
    pub code: String,
    /// 1-based source line of the opening fence line.
    pub start_line: usize,
    /// 1-based source line of the closing fence line (or last line if unclosed).
    pub end_line: usize,
    /// 1-based source line of the first line of code inside the fence.
    pub code_start_line: usize,
    /// Name of the attached item (if this doctest came from an item's `///` doc block).
    pub item_name: Option<String>,
    /// Optional expected diagnostic code (e.g., from `gift,compile_fail(E-TYP-001)`).
    pub expected_error: Option<String>,
}

/// A contiguous `///` or `//!` documentation block extracted from a Gift source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocBlock {
    /// Whether this is an outer (`///`) or inner (`//!`) doc block.
    pub kind: DocKind,
    /// 1-based line number of the first doc comment line in this block.
    pub start_line: usize,
    /// 1-based line number of the last doc comment line in this block.
    pub end_line: usize,
    /// Cleaned Markdown body (comment prefixes stripped).
    pub markdown: String,
    /// Following declaration item for [`DocKind::Outer`] blocks, if any.
    pub attached_item: Option<AttachedItem>,
    /// Doctests parsed from fenced ```` ```gift[,mode] ```` blocks inside this doc block.
    pub doctests: Vec<Doctest>,
}

/// Complete extracted documentation model for a Gift module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocDocument {
    /// Name of the documented module.
    pub module_name: String,
    /// Inner module doc blocks (`//!`).
    pub module_docs: Vec<DocBlock>,
    /// Outer item doc blocks (`///`).
    pub item_docs: Vec<DocBlock>,
    /// Flattened list of all doctests in source order.
    pub doctests: Vec<Doctest>,
}

impl DocDocument {
    /// Renders a deterministic Markdown documentation page for this module.
    #[must_use]
    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("# Module `");
        out.push_str(&self.module_name);
        out.push_str("`\n");

        if !self.module_docs.is_empty() {
            out.push('\n');
            for (idx, block) in self.module_docs.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                out.push_str(block.markdown.trim_end());
                out.push('\n');
            }
        }

        if !self.item_docs.is_empty() {
            out.push_str("\n## Items\n");
            for block in &self.item_docs {
                out.push('\n');
                if let Some(item) = &block.attached_item {
                    out.push_str("### `");
                    out.push_str(&item.kind);
                    out.push(' ');
                    out.push_str(&item.name);
                    out.push_str("` (line ");
                    out.push_str(&item.line.to_string());
                    out.push_str(")\n\n```gift\n");
                    out.push_str(&item.signature);
                    out.push_str("\n```\n\n");
                } else {
                    out.push_str("### Unattached Doc Block (line ");
                    out.push_str(&block.start_line.to_string());
                    out.push_str(")\n\n");
                }

                if !block.markdown.trim().is_empty() {
                    out.push_str(block.markdown.trim_end());
                    out.push('\n');
                }
            }
        }

        if !self.doctests.is_empty() {
            out.push_str("\n## Doctests\n\n");
            out.push_str("| # | Mode | Line | Item |\n");
            out.push_str("| --- | --- | --- | --- |\n");
            for (i, dt) in self.doctests.iter().enumerate() {
                let item_label = dt.item_name.as_deref().unwrap_or("<module>");
                out.push_str("| ");
                out.push_str(&(i + 1).to_string());
                out.push_str(" | `");
                out.push_str(dt.mode.as_str());
                out.push_str("` | ");
                out.push_str(&dt.start_line.to_string());
                out.push_str(" | `");
                out.push_str(item_label);
                out.push_str("` |\n");
            }
        }

        out
    }
}

/// Extracts all contiguous `///` and `//!` doc blocks (with item attachment and doctests) from `src`.
#[must_use]
pub fn extract_doc_blocks(src: &str) -> Vec<DocBlock> {
    let lines: Vec<&str> = src.lines().collect();
    let mut blocks = Vec::new();
    let mut idx = 0usize;

    while idx < lines.len() {
        let Some((kind, content)) = parse_doc_comment_line(lines[idx]) else {
            idx += 1;
            continue;
        };

        let start_idx = idx;
        let mut raw_lines: Vec<(usize, &str)> = vec![(idx + 1, content)];
        idx += 1;

        while idx < lines.len() {
            match parse_doc_comment_line(lines[idx]) {
                Some((next_kind, next_content)) if next_kind == kind => {
                    raw_lines.push((idx + 1, next_content));
                    idx += 1;
                }
                _ => break,
            }
        }

        let start_line = start_idx + 1;
        let end_line = idx; // 1-based inclusive end line

        let attached_item = if kind == DocKind::Outer {
            find_attached_item(&lines, idx)
        } else {
            None
        };

        let item_name = attached_item.as_ref().map(|item| item.name.clone());
        let doctests = parse_doctests_from_doc_lines(&raw_lines, item_name.as_deref());

        let mut markdown = String::new();
        for (i, (_, line_text)) in raw_lines.iter().enumerate() {
            if i > 0 {
                markdown.push('\n');
            }
            markdown.push_str(line_text);
        }

        blocks.push(DocBlock {
            kind,
            start_line,
            end_line,
            markdown,
            attached_item,
            doctests,
        });
    }

    blocks
}

/// Extracts all fenced ```` ```gift[,mode] ```` doctests from `src` in source order.
#[must_use]
pub fn extract_doctests(src: &str) -> Vec<Doctest> {
    extract_doc_blocks(src)
        .into_iter()
        .flat_map(|block| block.doctests)
        .collect()
}

/// Extracts a complete [`DocDocument`] for `module_name` from Gift source text.
#[must_use]
pub fn extract_docs(module_name: &str, src: &str) -> DocDocument {
    let all_blocks = extract_doc_blocks(src);
    let mut module_docs = Vec::new();
    let mut item_docs = Vec::new();
    let mut doctests = Vec::new();

    for block in all_blocks {
        doctests.extend(block.doctests.iter().cloned());
        match block.kind {
            DocKind::Inner => module_docs.push(block),
            DocKind::Outer => item_docs.push(block),
        }
    }

    DocDocument {
        module_name: module_name.to_string(),
        module_docs,
        item_docs,
        doctests,
    }
}

/// Convenience helper that extracts docs and renders deterministic Markdown for `module_name`.
#[must_use]
pub fn generate_markdown_doc(module_name: &str, src: &str) -> String {
    extract_docs(module_name, src).render_markdown()
}

/// Parses a single source line as an outer (`///`) or inner (`//!`) doc comment.
///
/// Per `GIFT-CLEAN-SPEC-01` §1.4, four or more slashes (`////`) are ordinary line comments,
/// not doc comments.
fn parse_doc_comment_line(line: &str) -> Option<(DocKind, &str)> {
    let trimmed = line.trim_start_matches([' ', '\t']);
    if let Some(rest) = trimmed.strip_prefix("///") {
        if rest.starts_with('/') {
            return None;
        }
        let body = rest.strip_prefix(' ').unwrap_or(rest);
        let body = body.strip_suffix('\r').unwrap_or(body);
        return Some((DocKind::Outer, body));
    }
    if let Some(rest) = trimmed.strip_prefix("//!") {
        let body = rest.strip_prefix(' ').unwrap_or(rest);
        let body = body.strip_suffix('\r').unwrap_or(body);
        return Some((DocKind::Inner, body));
    }
    None
}

/// Inspects lines immediately following a `///` block to attach it to a declaration.
fn find_attached_item(lines: &[&str], start_idx: usize) -> Option<AttachedItem> {
    let mut idx = start_idx;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.is_empty() {
            // Blank line detaches an outer doc comment from subsequent items.
            return None;
        }
        if trimmed.starts_with("//") {
            // Skip intervening non-doc line comments (e.g., `// gift-lint: allow(...)`).
            if parse_doc_comment_line(trimmed).is_some() {
                return None;
            }
            idx += 1;
            continue;
        }
        return parse_item_header(trimmed, idx + 1);
    }
    None
}

const ITEM_KEYWORDS: [&str; 9] = [
    "fn", "type", "port", "unit", "bind", "always", "keep", "never", "check",
];

fn parse_item_header(trimmed_line: &str, line_number: usize) -> Option<AttachedItem> {
    let stripped = trimmed_line
        .strip_prefix("pub ")
        .map(str::trim_start)
        .unwrap_or(trimmed_line);

    let mut tokens = stripped.split_whitespace();
    let kind = tokens.next()?;
    if !ITEM_KEYWORDS.contains(&kind) {
        return None;
    }

    let raw_name = tokens.next().unwrap_or("<anonymous>");
    let clean_name = raw_name
        .split(['(', '<', ':', '{', '=', ' ', '\t'])
        .next()
        .unwrap_or("<anonymous>");
    let name = if clean_name.is_empty() {
        "<anonymous>".to_string()
    } else {
        clean_name.to_string()
    };

    let signature = trimmed_line
        .trim_end_matches('{')
        .trim_end()
        .to_string();

    Some(AttachedItem {
        kind: kind.to_string(),
        name,
        signature,
        line: line_number,
    })
}

fn parse_doctests_from_doc_lines(
    doc_lines: &[(usize, &str)],
    item_name: Option<&str>,
) -> Vec<Doctest> {
    let mut doctests = Vec::new();
    let mut i = 0usize;

    while i < doc_lines.len() {
        let (line_no, text) = doc_lines[i];
        let trimmed = text.trim_start();
        if let Some(after_fence) = trimmed.strip_prefix("```") {
            let fence_len = 3 + after_fence.chars().take_while(|&c| c == '`').count();
            let info = &after_fence[fence_len - 3..];
            let parsed_mode = DoctestMode::parse_info_string(info);

            let start_line = line_no;
            let code_start_line = line_no + 1;
            let mut code_lines = Vec::new();
            let mut end_line = line_no;
            i += 1;

            while i < doc_lines.len() {
                let (cur_line, cur_text) = doc_lines[i];
                let cur_trimmed = cur_text.trim();
                if cur_trimmed.len() >= fence_len
                    && cur_trimmed.chars().all(|c| c == '`')
                {
                    end_line = cur_line;
                    i += 1;
                    break;
                }
                code_lines.push(cur_text);
                end_line = cur_line;
                i += 1;
            }

            if let Some((mode, expected_error)) = parsed_mode {
                doctests.push(Doctest {
                    mode,
                    code: code_lines.join("\n"),
                    start_line,
                    end_line,
                    code_start_line,
                    item_name: item_name.map(str::to_string),
                    expected_error,
                });
            }
        } else {
            i += 1;
        }
    }

    doctests
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_five_doctest_modes() {
        let src = r#"//! Module docs for arithmetic helpers.
//!
//! ```gift
//! bind x = add(2, 3)
//! check: x == 5
//! ```

/// Adds two integers.
///
/// ```gift,compile_fail(E-TYP-001)
/// bind bad = add("a", 1)
/// ```
///
/// ```gift,verify
/// always comm: add(a, b) == add(b, a)
/// ```
///
/// ```gift,no_run
/// bind huge = add(1000000, 2000000)
/// ```
///
/// ```gift,ignore
/// // pseudocode sketch
/// add(pending, value)
/// ```
fn add(a: Int, b: Int) -> Int {
  a + b
}
"#;

        let doc = extract_docs("math", src);
        assert_eq!(doc.module_docs.len(), 1);
        assert_eq!(doc.item_docs.len(), 1);
        assert_eq!(doc.doctests.len(), 5);

        assert_eq!(doc.doctests[0].mode, DoctestMode::Run);
        assert_eq!(doc.doctests[0].item_name, None);
        assert_eq!(doc.doctests[0].start_line, 3);
        assert_eq!(doc.doctests[0].code_start_line, 4);
        assert_eq!(doc.doctests[0].end_line, 6);
        assert!(doc.doctests[0].code.contains("bind x = add(2, 3)"));

        assert_eq!(doc.doctests[1].mode, DoctestMode::CompileFail);
        assert_eq!(doc.doctests[1].item_name.as_deref(), Some("add"));
        assert_eq!(
            doc.doctests[1].expected_error.as_deref(),
            Some("E-TYP-001")
        );

        assert_eq!(doc.doctests[2].mode, DoctestMode::Verify);
        assert_eq!(doc.doctests[2].item_name.as_deref(), Some("add"));
        assert!(doc.doctests[2].code.contains("always comm"));

        assert_eq!(doc.doctests[3].mode, DoctestMode::NoRun);
        assert_eq!(doc.doctests[3].item_name.as_deref(), Some("add"));

        assert_eq!(doc.doctests[4].mode, DoctestMode::Ignore);
        assert_eq!(doc.doctests[4].item_name.as_deref(), Some("add"));
    }

    #[test]
    fn ignores_quad_slash_comments_and_non_gift_fences() {
        let src = r#"//// This is a regular line comment, NOT a doc comment.
/// Real doc for `Order`.
/// ```json
/// {"ignored": true}
/// ```
/// ```gift,sim
/// bind o = Order.Pending
/// ```
type Order = | Pending | Paid
"#;

        let blocks = extract_doc_blocks(src);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].start_line, 2);
        let attached = blocks[0]
            .attached_item
            .as_ref()
            .expect("should attach to type Order");
        assert_eq!(attached.kind, "type");
        assert_eq!(attached.name, "Order");
        assert_eq!(attached.line, 9);

        // `json` fence is ignored; `gift,sim` maps to DoctestMode::Verify.
        assert_eq!(blocks[0].doctests.len(), 1);
        assert_eq!(blocks[0].doctests[0].mode, DoctestMode::Verify);
    }

    #[test]
    fn generates_deterministic_markdown_doc() {
        let src = r#"//! Core ledger primitives.

/// Settles an order.
///
/// ```gift
/// settle(order)
/// ```
fn settle(o: Order) -> Outcome {
  o
}
"#;
        let md = generate_markdown_doc("ledger", src);
        assert!(md.contains("# Module `ledger`"));
        assert!(md.contains("Core ledger primitives."));
        assert!(md.contains("### `fn settle` (line 8)"));
        assert!(md.contains("| 1 | `run` | 5 | `settle` |"));

        // Deterministic across repeated runs.
        assert_eq!(md, generate_markdown_doc("ledger", src));
    }

    #[test]
    fn mode_info_string_edge_cases() {
        assert_eq!(
            DoctestMode::parse_info_string("gift"),
            Some((DoctestMode::Run, None))
        );
        assert_eq!(
            DoctestMode::parse_info_string("gift,compile_fail"),
            Some((DoctestMode::CompileFail, None))
        );
        assert_eq!(
            DoctestMode::parse_info_string("gift,no_run"),
            Some((DoctestMode::NoRun, None))
        );
        assert_eq!(
            DoctestMode::parse_info_string("gift,verify"),
            Some((DoctestMode::Verify, None))
        );
        assert_eq!(
            DoctestMode::parse_info_string("gift,ignore"),
            Some((DoctestMode::Ignore, None))
        );
        assert_eq!(DoctestMode::parse_info_string("rust"), None);
        assert_eq!(DoctestMode::parse_info_string("gift,unknown_mode"), None);
    }
}
