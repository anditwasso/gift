#![forbid(unsafe_code)]

//! Documentation extractor, 5-mode doctest parser, and Markdown generator for Gift Core v1.0.
//!
//! Extracts `///` outer and `//!` inner module doc comments (`////+` ignored per
//! `GIFT-CLEAN-SPEC-01` §1.4), parses fenced ```` ```gift[,mode] ```` doctests across all
//! 5 [`DoctestMode`] variants, attaches doc blocks to following declarations, and renders
//! deterministic Markdown.

use std::fmt::{self, Write as _};

/// The 5 deterministic doctest execution modes supported by Gift Core v1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DoctestMode {
    Run,
    CompileFail,
    Verify,
    NoRun,
    Ignore,
}

const MODE_NAMES: [&str; 5] = ["run", "compile_fail", "verify", "no_run", "ignore"];

const MODE_ALIASES: &[(&str, DoctestMode)] = &[
    ("run", DoctestMode::Run),
    ("compile_fail", DoctestMode::CompileFail),
    ("compile-fail", DoctestMode::CompileFail),
    ("verify", DoctestMode::Verify),
    ("sim", DoctestMode::Verify),
    ("no_run", DoctestMode::NoRun),
    ("no-run", DoctestMode::NoRun),
    ("ignore", DoctestMode::Ignore),
];

impl DoctestMode {
    pub const ALL: [Self; 5] = [
        Self::Run,
        Self::CompileFail,
        Self::Verify,
        Self::NoRun,
        Self::Ignore,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        MODE_NAMES[self as usize]
    }

    /// Parses a fenced code block info string into `(DoctestMode, Option<expected_error>)`.
    #[must_use]
    pub fn parse_info_string(info: &str) -> Option<(Self, Option<String>)> {
        let mut parts = info
            .trim()
            .split([',', ' ', '\t'])
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if !parts.next()?.eq_ignore_ascii_case("gift") {
            return None;
        }
        let (mut mode, mut expected_error) = (Self::Run, None);
        for token in parts {
            let lower = token.to_ascii_lowercase();
            if let Some(&(_, mapped)) = MODE_ALIASES.iter().find(|&&(k, _)| k == lower) {
                mode = mapped;
            } else {
                let rest = token
                    .strip_prefix("compile_fail(")
                    .or_else(|| token.strip_prefix("compile-fail("))
                    .and_then(|s| s.strip_suffix(')'))?;
                mode = Self::CompileFail;
                let code = rest.trim();
                if !code.is_empty() {
                    expected_error = Some(code.to_string());
                }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocKind {
    Outer,
    Inner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedItem {
    pub kind: String,
    pub name: String,
    pub signature: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doctest {
    pub mode: DoctestMode,
    pub code: String,
    pub start_line: usize,
    pub end_line: usize,
    pub code_start_line: usize,
    pub item_name: Option<String>,
    pub expected_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocBlock {
    pub kind: DocKind,
    pub start_line: usize,
    pub end_line: usize,
    pub markdown: String,
    pub attached_item: Option<AttachedItem>,
    pub doctests: Vec<Doctest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocDocument {
    pub module_name: String,
    pub module_docs: Vec<DocBlock>,
    pub item_docs: Vec<DocBlock>,
    pub doctests: Vec<Doctest>,
}

impl DocDocument {
    /// Renders a deterministic Markdown documentation page for this module.
    #[must_use]
    pub fn render_markdown(&self) -> String {
        let mut out = format!("# Module `{}`\n", self.module_name);
        if !self.module_docs.is_empty() {
            out.push('\n');
            for (idx, block) in self.module_docs.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                let _ = writeln!(out, "{}", block.markdown.trim_end());
            }
        }
        if !self.item_docs.is_empty() {
            out.push_str("\n## Items\n");
            for block in &self.item_docs {
                out.push('\n');
                if let Some(item) = &block.attached_item {
                    let _ = write!(
                        out,
                        "### `{} {}` (line {})\n\n```gift\n{}\n```\n\n",
                        item.kind, item.name, item.line, item.signature,
                    );
                } else {
                    let _ = write!(
                        out,
                        "### Unattached Doc Block (line {})\n\n",
                        block.start_line
                    );
                }
                if !block.markdown.trim().is_empty() {
                    let _ = writeln!(out, "{}", block.markdown.trim_end());
                }
            }
        }
        if !self.doctests.is_empty() {
            out.push_str(
                "\n## Doctests\n\n| # | Mode | Line | Item |\n| --- | --- | --- | --- |\n",
            );
            for (i, dt) in self.doctests.iter().enumerate() {
                let item = dt.item_name.as_deref().unwrap_or("<module>");
                let _ = writeln!(
                    out,
                    "| {} | `{}` | {} | `{item}` |",
                    i + 1,
                    dt.mode.as_str(),
                    dt.start_line
                );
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
    let mut idx = 0;

    while idx < lines.len() {
        let Some((kind, content)) = parse_doc_comment_line(lines[idx]) else {
            idx += 1;
            continue;
        };
        let start_line = idx + 1;
        let mut raw_lines = vec![(start_line, content)];
        idx += 1;

        while let Some((next_kind, next_content)) =
            lines.get(idx).and_then(|l| parse_doc_comment_line(l))
        {
            if next_kind != kind {
                break;
            }
            raw_lines.push((idx + 1, next_content));
            idx += 1;
        }

        let attached_item = (kind == DocKind::Outer)
            .then(|| find_attached_item(&lines, idx))
            .flatten();
        let item_name = attached_item.as_ref().map(|item| item.name.as_str());
        let doctests = parse_doctests_from_doc_lines(&raw_lines, item_name);
        let markdown = raw_lines
            .iter()
            .map(|&(_, s)| s)
            .collect::<Vec<_>>()
            .join("\n");
        blocks.push(DocBlock {
            kind,
            start_line,
            end_line: idx,
            markdown,
            attached_item,
            doctests,
        });
    }
    blocks
}

#[must_use]
pub fn extract_doctests(src: &str) -> Vec<Doctest> {
    extract_doc_blocks(src)
        .into_iter()
        .flat_map(|b| b.doctests)
        .collect()
}

#[must_use]
pub fn extract_docs(module_name: &str, src: &str) -> DocDocument {
    let (mut module_docs, mut item_docs, mut doctests) = (Vec::new(), Vec::new(), Vec::new());
    for block in extract_doc_blocks(src) {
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

#[must_use]
pub fn generate_markdown_doc(module_name: &str, src: &str) -> String {
    extract_docs(module_name, src).render_markdown()
}

const DOC_PREFIXES: [(&str, DocKind, bool); 2] = [
    ("///", DocKind::Outer, true),
    ("//!", DocKind::Inner, false),
];

fn parse_doc_comment_line(line: &str) -> Option<(DocKind, &str)> {
    let trimmed = line.trim_start_matches([' ', '\t']);
    for &(prefix, kind, reject_extra_slash) in &DOC_PREFIXES {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if reject_extra_slash && rest.starts_with('/') {
                return None;
            }
            let body = rest.strip_prefix(' ').unwrap_or(rest);
            return Some((kind, body.strip_suffix('\r').unwrap_or(body)));
        }
    }
    None
}

fn find_attached_item(lines: &[&str], start_idx: usize) -> Option<AttachedItem> {
    for (offset, raw) in lines[start_idx..].iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with("//") {
            if parse_doc_comment_line(trimmed).is_some() {
                return None;
            }
            continue;
        }
        return parse_item_header(trimmed, start_idx + offset + 1);
    }
    None
}

const ITEM_KEYWORDS: [&str; 9] = [
    "fn", "type", "port", "unit", "bind", "always", "keep", "never", "check",
];

fn parse_item_header(trimmed_line: &str, line: usize) -> Option<AttachedItem> {
    let stripped = trimmed_line
        .strip_prefix("pub ")
        .map_or(trimmed_line, str::trim_start);
    let mut tokens = stripped.split_whitespace();
    let kind = tokens.next()?;
    if !ITEM_KEYWORDS.contains(&kind) {
        return None;
    }
    let clean = tokens
        .next()
        .and_then(|raw| raw.split(['(', '<', ':', '{', '=', ' ', '\t']).next())
        .filter(|s| !s.is_empty())
        .unwrap_or("<anonymous>");
    Some(AttachedItem {
        kind: kind.to_string(),
        name: clean.to_string(),
        signature: trimmed_line.trim_end_matches('{').trim_end().to_string(),
        line,
    })
}

fn parse_doctests_from_doc_lines(
    doc_lines: &[(usize, &str)],
    item_name: Option<&str>,
) -> Vec<Doctest> {
    let mut doctests = Vec::new();
    let mut i = 0;
    while i < doc_lines.len() {
        let (start_line, text) = doc_lines[i];
        let Some(after_fence) = text.trim_start().strip_prefix("```") else {
            i += 1;
            continue;
        };
        let extra = after_fence.bytes().take_while(|&b| b == b'`').count();
        let fence_len = 3 + extra;
        let parsed = DoctestMode::parse_info_string(&after_fence[extra..]);
        let (mut code_lines, mut end_line) = (Vec::new(), start_line);
        i += 1;
        while i < doc_lines.len() {
            let (cur_line, cur_text) = doc_lines[i];
            let cur_trimmed = cur_text.trim();
            end_line = cur_line;
            i += 1;
            if cur_trimmed.len() >= fence_len && cur_trimmed.bytes().all(|b| b == b'`') {
                break;
            }
            code_lines.push(cur_text);
        }
        if let Some((mode, expected_error)) = parsed {
            doctests.push(Doctest {
                mode,
                code: code_lines.join("\n"),
                start_line,
                end_line,
                code_start_line: start_line + 1,
                item_name: item_name.map(str::to_string),
                expected_error,
            });
        }
    }
    doctests
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_five_doctest_modes() {
        let src = "\
//! Module docs for arithmetic helpers.
//!
//! ```gift
//! bind x = add(2, 3)
//! check: x == 5
//! ```

/// Adds two integers.
///
/// ```gift,compile_fail(E-TYP-001)
/// bind bad = add(\"a\", 1)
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
";
        let doc = extract_docs("math", src);
        assert_eq!(
            (
                doc.module_docs.len(),
                doc.item_docs.len(),
                doc.doctests.len()
            ),
            (1, 1, 5)
        );
        assert_eq!(
            (
                doc.doctests[0].start_line,
                doc.doctests[0].code_start_line,
                doc.doctests[0].end_line
            ),
            (3, 4, 6)
        );
        assert!(doc.doctests[0].code.contains("bind x = add(2, 3)"));
        assert!(doc.doctests[2].code.contains("always comm"));

        const EXPECTED: &[(DoctestMode, Option<&str>, Option<&str>)] = &[
            (DoctestMode::Run, None, None),
            (DoctestMode::CompileFail, Some("add"), Some("E-TYP-001")),
            (DoctestMode::Verify, Some("add"), None),
            (DoctestMode::NoRun, Some("add"), None),
            (DoctestMode::Ignore, Some("add"), None),
        ];
        for (dt, &(mode, item, err)) in doc.doctests.iter().zip(EXPECTED) {
            assert_eq!(
                (
                    dt.mode,
                    dt.item_name.as_deref(),
                    dt.expected_error.as_deref()
                ),
                (mode, item, err)
            );
        }
    }

    #[test]
    fn ignores_quad_slash_comments_and_non_gift_fences() {
        let src = "\
//// This is a regular line comment, NOT a doc comment.
/// Real doc for `Order`.
/// ```json
/// {\"ignored\": true}
/// ```
/// ```gift,sim
/// bind o = Order.Pending
/// ```
type Order = | Pending | Paid
";
        let blocks = extract_doc_blocks(src);
        assert_eq!((blocks.len(), blocks[0].start_line), (1, 2));
        let attached = blocks[0]
            .attached_item
            .as_ref()
            .expect("should attach to type Order");
        assert_eq!(
            (
                attached.kind.as_str(),
                attached.name.as_str(),
                attached.line
            ),
            ("type", "Order", 9)
        );
        assert_eq!(
            (blocks[0].doctests.len(), blocks[0].doctests[0].mode),
            (1, DoctestMode::Verify)
        );
    }

    #[test]
    fn generates_deterministic_markdown_doc() {
        let src = "\
//! Core ledger primitives.

/// Settles an order.
///
/// ```gift
/// settle(order)
/// ```
fn settle(o: Order) -> Outcome {
  o
}
";
        let md = generate_markdown_doc("ledger", src);
        for needle in [
            "# Module `ledger`",
            "Core ledger primitives.",
            "### `fn settle` (line 8)",
            "| 1 | `run` | 5 | `settle` |",
        ] {
            assert!(md.contains(needle));
        }
        assert_eq!(md, generate_markdown_doc("ledger", src));
    }

    #[test]
    fn mode_info_string_edge_cases() {
        const CASES: &[(&str, Option<DoctestMode>)] = &[
            ("gift", Some(DoctestMode::Run)),
            ("gift,compile_fail", Some(DoctestMode::CompileFail)),
            ("gift,no_run", Some(DoctestMode::NoRun)),
            ("gift,verify", Some(DoctestMode::Verify)),
            ("gift,ignore", Some(DoctestMode::Ignore)),
            ("rust", None),
            ("gift,unknown_mode", None),
        ];
        for &(info, expected) in CASES {
            assert_eq!(
                DoctestMode::parse_info_string(info),
                expected.map(|m| (m, None))
            );
        }
    }
}
