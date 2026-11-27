// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `gift doc` Markdown and self-contained HTML documentation
//! generator for Gift v1 source modules.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure Rust `std` only (zero external crates)
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//! - Self-contained HTML5 output with inline CSS, zero external scripts/CDNs,
//!   and complete HTML entity escaping (`<`, `>`, `&`, `"`, `'`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fmt::Write as _;

/// Classification of a documented Gift v1 item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DocItemKind {
    Module,
    Function,
    Design,
    TypeAlias,
    Struct,
    Enum,
}

impl DocItemKind {
    /// Human-readable singular label for this item kind.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Module => "Module",
            Self::Function => "Function",
            Self::Design => "Design",
            Self::TypeAlias => "Type Alias",
            Self::Struct => "Struct",
            Self::Enum => "Enum",
        }
    }

    /// Plural section heading for rendered documentation.
    pub const fn section_title(self) -> &'static str {
        match self {
            Self::Module => "Module",
            Self::Function => "Functions",
            Self::Design => "Designs",
            Self::TypeAlias => "Type Aliases",
            Self::Struct => "Structs",
            Self::Enum => "Enums",
        }
    }

    /// Lowercase deterministic slug used for HTML anchor IDs and CSS classes.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Function => "fn",
            Self::Design => "design",
            Self::TypeAlias => "type",
            Self::Struct => "struct",
            Self::Enum => "enum",
        }
    }
}

impl fmt::Display for DocItemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// A single extracted documentation item from a Gift v1 source file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocItem {
    pub kind: DocItemKind,
    pub name: String,
    pub signature: String,
    pub doc_lines: Vec<String>,
    pub effects: Vec<String>,
    pub specs: Vec<String>,
    pub line: usize,
}

/// Complete extracted documentation model for a Gift v1 module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleDoc {
    pub module_name: String,
    pub items: Vec<DocItem>,
}

/// Pending multi-line top-level declaration awaiting its terminating `{` or `;`.
struct PendingDecl {
    kind: DocItemKind,
    name: String,
    line: usize,
    doc_lines: Vec<String>,
    sig_parts: Vec<String>,
}

/// Extracts module metadata, `///` (and `//!`) doc comments, top-level items
/// (`module`, `fn`, `design`, `struct`, `enum`, `type`), effect annotations,
/// and `spec ...;` declarations inside `design` blocks from Gift v1 source text.
pub fn extract_docs(src: &str) -> ModuleDoc {
    let mut module_name = String::new();
    let mut items: Vec<DocItem> = Vec::new();
    let mut pending_docs: Vec<String> = Vec::new();
    let mut inner_module_docs: Vec<String> = Vec::new();
    let mut pending_decl: Option<PendingDecl> = None;
    let mut active_design: Option<(usize, usize)> = None;
    let mut pending_spec: Option<String> = None;
    let mut brace_depth: usize = 0;
    let mut in_block_comment = false;

    for (idx, raw_line) in src.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();

        // Handle inner (`//!`) and outer (`///`) doc comments outside block comments.
        if !in_block_comment {
            if let Some(rest) = trimmed.strip_prefix("//!") {
                inner_module_docs.push(strip_one_leading_space(rest).to_string());
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("///") {
                if pending_decl.is_none() && brace_depth == 0 {
                    pending_docs.push(strip_one_leading_space(rest).to_string());
                }
                continue;
            }
        }

        let (code_part, opens, closes) = scan_code_line(raw_line, &mut in_block_comment);
        let code_trimmed = code_part.trim();
        let depth_before = brace_depth;

        if code_trimmed.is_empty() {
            // Blank lines and non-doc comments break doc comment attachment
            // unless we are mid-signature.
            if pending_decl.is_none() && brace_depth == 0 {
                pending_docs.clear();
            }
            continue;
        }

        // Continue accumulating a multi-line top-level declaration signature.
        if let Some(mut decl) = pending_decl.take() {
            let (before_delim, terminated) = split_decl_terminator(code_trimmed);
            if !before_delim.is_empty() {
                decl.sig_parts.push(before_delim.to_string());
            }
            if terminated {
                let item = finalize_decl(decl);
                let is_design = item.kind == DocItemKind::Design;
                let item_idx = items.len();
                items.push(item);
                if is_design && opens > closes {
                    active_design = Some((item_idx, depth_before));
                } else if is_design && opens > 0 && opens == closes {
                    extract_inline_specs(code_trimmed, &mut items[item_idx].specs);
                }
            } else {
                pending_decl = Some(decl);
            }
            brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);
            if let Some((_, open_depth)) = active_design {
                if brace_depth <= open_depth {
                    active_design = None;
                    pending_spec = None;
                }
            }
            continue;
        }

        // Inside an active `design` block: collect `spec ...;` statements.
        if let Some((design_idx, open_depth)) = active_design {
            if let Some(mut spec_buf) = pending_spec.take() {
                spec_buf.push(' ');
                if let Some(semi_pos) = code_trimmed.find(';') {
                    spec_buf.push_str(code_trimmed[..=semi_pos].trim());
                    items[design_idx].specs.push(normalize_spaces(&spec_buf));
                } else {
                    spec_buf.push_str(code_trimmed);
                    pending_spec = Some(spec_buf);
                }
            } else if strip_keyword(code_trimmed, "spec").is_some() {
                if let Some(semi_pos) = code_trimmed.find(';') {
                    let spec_stmt = normalize_spaces(code_trimmed[..=semi_pos].trim());
                    items[design_idx].specs.push(spec_stmt);
                } else {
                    pending_spec = Some(code_trimmed.to_string());
                }
            }

            brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);
            if brace_depth <= open_depth {
                active_design = None;
                pending_spec = None;
            }
            continue;
        }

        // Top-level item recognition (`brace_depth == 0`).
        if brace_depth == 0 {
            if let Some((kind, name)) = parse_decl_start(code_trimmed) {
                let attached_docs = std::mem::take(&mut pending_docs);
                if kind == DocItemKind::Module {
                    if module_name.is_empty() {
                        module_name = name.clone();
                    }
                    let sig = normalize_spaces(code_trimmed);
                    items.push(DocItem {
                        kind: DocItemKind::Module,
                        name,
                        signature: sig,
                        doc_lines: attached_docs,
                        effects: Vec::new(),
                        specs: Vec::new(),
                        line: line_no,
                    });
                } else {
                    let (before_delim, terminated) = split_decl_terminator(code_trimmed);
                    let mut sig_parts = Vec::new();
                    if !before_delim.is_empty() {
                        sig_parts.push(before_delim.to_string());
                    }
                    let decl = PendingDecl {
                        kind,
                        name,
                        line: line_no,
                        doc_lines: attached_docs,
                        sig_parts,
                    };
                    if terminated {
                        let item = finalize_decl(decl);
                        let is_design = item.kind == DocItemKind::Design;
                        let item_idx = items.len();
                        items.push(item);
                        if is_design && opens > closes {
                            active_design = Some((item_idx, depth_before));
                        } else if is_design && opens > 0 && opens == closes {
                            extract_inline_specs(code_trimmed, &mut items[item_idx].specs);
                        }
                    } else {
                        pending_decl = Some(decl);
                    }
                }
            } else {
                pending_docs.clear();
            }
        }

        brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);
    }

    // Flush an unterminated declaration at EOF if one was started.
    if let Some(decl) = pending_decl.take() {
        items.push(finalize_decl(decl));
    }

    // Attach any `//!` inner module doc comments to the module item.
    if !inner_module_docs.is_empty() {
        if let Some(mod_item) = items.iter_mut().find(|it| it.kind == DocItemKind::Module) {
            mod_item.doc_lines.extend(inner_module_docs);
        } else {
            let name = if module_name.is_empty() {
                "module".to_string()
            } else {
                module_name.clone()
            };
            let sig = if module_name.is_empty() {
                String::new()
            } else {
                format!("module {};", module_name)
            };
            items.insert(
                0,
                DocItem {
                    kind: DocItemKind::Module,
                    name,
                    signature: sig,
                    doc_lines: inner_module_docs,
                    effects: Vec::new(),
                    specs: Vec::new(),
                    line: 1,
                },
            );
        }
    }

    ModuleDoc { module_name, items }
}

/// Renders a deterministic, clean Markdown reference for a [`ModuleDoc`].
pub fn render_markdown(doc: &ModuleDoc) -> String {
    let mut out = String::new();

    if doc.module_name.is_empty() {
        let _ = writeln!(out, "# Module Reference");
    } else {
        let _ = writeln!(out, "# Module `{}`", doc.module_name);
    }

    // Render module-level doc comments first.
    let module_docs: Vec<&DocItem> = doc
        .items
        .iter()
        .filter(|it| it.kind == DocItemKind::Module)
        .collect();
    for mod_item in &module_docs {
        if !mod_item.doc_lines.is_empty() {
            let _ = writeln!(out);
            for line in &mod_item.doc_lines {
                let _ = writeln!(out, "{}", line);
            }
        }
    }

    // Group non-module items deterministically by DocItemKind.
    let mut grouped: BTreeMap<DocItemKind, Vec<&DocItem>> = BTreeMap::new();
    for item in &doc.items {
        if item.kind != DocItemKind::Module {
            grouped.entry(item.kind).or_default().push(item);
        }
    }

    if grouped.is_empty() {
        return out;
    }

    // Deterministic Table of Contents.
    let _ = writeln!(out);
    let _ = writeln!(out, "## Contents");
    let _ = writeln!(out);
    for (kind, group) in &grouped {
        let _ = writeln!(out, "- **{}**", kind.section_title());
        for item in group {
            let _ = writeln!(out, "  - `{}` (line {})", item.name, item.line);
        }
    }

    // Detailed sections in deterministic DocItemKind order.
    for (kind, group) in &grouped {
        let _ = writeln!(out);
        let _ = writeln!(out, "## {}", kind.section_title());

        for item in group {
            let _ = writeln!(out);
            let _ = writeln!(out, "### `{}`", item.name);
            let _ = writeln!(out);
            let _ = writeln!(out, "_Line {}_", item.line);
            let _ = writeln!(out);
            let _ = writeln!(out, "```gift");
            let _ = writeln!(out, "{}", item.signature);
            let _ = writeln!(out, "```");

            if !item.doc_lines.is_empty() {
                let _ = writeln!(out);
                for line in &item.doc_lines {
                    let _ = writeln!(out, "{}", line);
                }
            }

            if !item.effects.is_empty() {
                let _ = writeln!(out);
                let formatted_effects: Vec<String> = item
                    .effects
                    .iter()
                    .map(|eff| format!("`{}`", eff))
                    .collect();
                let _ = writeln!(out, "**Effects:** {}", formatted_effects.join(", "));
            }

            if !item.specs.is_empty() {
                let _ = writeln!(out);
                let _ = writeln!(out, "**Specifications:**");
                let _ = writeln!(out);
                for spec in &item.specs {
                    let _ = writeln!(out, "- `{}`", spec);
                }
            }
        }
    }

    out
}

/// Escapes HTML special characters (`&`, `<`, `>`, `"`, `'`) into safe entities.
pub fn escape_html(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Renders a self-contained HTML5 reference document with inline CSS, zero
/// external scripts or CDNs, and deterministic output.
pub fn render_html(doc: &ModuleDoc) -> String {
    let mut out = String::new();
    let display_title = if doc.module_name.is_empty() {
        "Module Reference"
    } else {
        doc.module_name.as_str()
    };
    let escaped_title = escape_html(display_title);

    let mut grouped: BTreeMap<DocItemKind, Vec<&DocItem>> = BTreeMap::new();
    for item in &doc.items {
        if item.kind != DocItemKind::Module {
            grouped.entry(item.kind).or_default().push(item);
        }
    }

    let _ = writeln!(out, "<!DOCTYPE html>");
    let _ = writeln!(out, "<html lang=\"en\">");
    let _ = writeln!(out, "<head>");
    let _ = writeln!(out, "  <meta charset=\"utf-8\">");
    let _ = writeln!(
        out,
        "  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
    );
    let _ = writeln!(out, "  <title>{} &mdash; gift doc</title>", escaped_title);
    let _ = writeln!(out, "  <style>");
    let _ = writeln!(out, "    :root {{");
    let _ = writeln!(out, "      --bg: #f8fafc;");
    let _ = writeln!(out, "      --surface: #ffffff;");
    let _ = writeln!(out, "      --border: #e2e8f0;");
    let _ = writeln!(out, "      --ink: #0f172a;");
    let _ = writeln!(out, "      --muted: #475569;");
    let _ = writeln!(out, "      --accent: #1d4ed8;");
    let _ = writeln!(out, "      --code-bg: #f1f5f9;");
    let _ = writeln!(out, "      --eff-bg: #fef3c7;");
    let _ = writeln!(out, "      --eff-ink: #92400e;");
    let _ = writeln!(out, "      --spec-bg: #ecfdf5;");
    let _ = writeln!(out, "      --spec-border: #10b981;");
    let _ = writeln!(out, "      --spec-ink: #065f46;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    * {{ box-sizing: border-box; }}");
    let _ = writeln!(out, "    body {{");
    let _ = writeln!(out, "      margin: 0;");
    let _ = writeln!(out, "      background: var(--bg);");
    let _ = writeln!(out, "      color: var(--ink);");
    let _ = writeln!(
        out,
        "      font-family: system-ui, -apple-system, BlinkMacSystemFont, \"Segoe UI\", sans-serif;"
    );
    let _ = writeln!(out, "      line-height: 1.6;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(
        out,
        "    .container {{ max-width: 960px; margin: 0 auto; padding: 2rem 1.25rem 4rem; }}"
    );
    let _ = writeln!(
        out,
        "    header {{ border-bottom: 2px solid var(--border); padding-bottom: 1rem; margin-bottom: 1.75rem; }}"
    );
    let _ = writeln!(
        out,
        "    .eyebrow {{ font-size: 0.75rem; font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase; color: var(--accent); }}"
    );
    let _ = writeln!(
        out,
        "    h1 {{ margin: 0.25rem 0 0; font-size: 1.85rem; line-height: 1.25; }}"
    );
    let _ = writeln!(
        out,
        "    h2 {{ margin: 2rem 0 0.75rem; font-size: 1.35rem; border-bottom: 1px solid var(--border); padding-bottom: 0.35rem; }}"
    );
    let _ = writeln!(
        out,
        "    .module-doc {{ background: var(--surface); border: 1px solid var(--border); border-radius: 8px; padding: 1rem 1.25rem; margin-bottom: 1.5rem; }}"
    );
    let _ = writeln!(
        out,
        "    nav.toc {{ background: var(--surface); border: 1px solid var(--border); border-radius: 8px; padding: 1rem 1.25rem; margin-bottom: 2rem; }}"
    );
    let _ = writeln!(
        out,
        "    nav.toc h2 {{ margin-top: 0; font-size: 1rem; border-bottom: none; padding-bottom: 0; }}"
    );
    let _ = writeln!(
        out,
        "    nav.toc ul {{ margin: 0.35rem 0 0.5rem; padding-left: 1.25rem; }}"
    );
    let _ = writeln!(
        out,
        "    nav.toc a {{ color: var(--accent); text-decoration: none; }}"
    );
    let _ = writeln!(
        out,
        "    nav.toc a:hover {{ text-decoration: underline; }}"
    );
    let _ = writeln!(
        out,
        "    .doc-item {{ background: var(--surface); border: 1px solid var(--border); border-radius: 8px; padding: 1.15rem 1.25rem; margin-bottom: 1rem; }}"
    );
    let _ = writeln!(
        out,
        "    .item-header {{ display: flex; align-items: baseline; justify-content: space-between; gap: 0.75rem; flex-wrap: wrap; margin-bottom: 0.65rem; }}"
    );
    let _ = writeln!(
        out,
        "    .item-title {{ display: flex; align-items: center; gap: 0.5rem; font-size: 1.1rem; font-weight: 700; margin: 0; }}"
    );
    let _ = writeln!(
        out,
        "    .kind-badge {{ display: inline-block; font-size: 0.72rem; font-weight: 700; text-transform: uppercase; letter-spacing: 0.04em; padding: 0.15rem 0.45rem; border-radius: 4px; background: #dbeafe; color: #1e40af; }}"
    );
    let _ = writeln!(
        out,
        "    .line-ref {{ font-size: 0.8rem; color: var(--muted); }}"
    );
    let _ = writeln!(
        out,
        "    pre.signature {{ margin: 0 0 0.75rem; padding: 0.75rem 0.9rem; background: var(--code-bg); border-radius: 6px; overflow-x: auto; font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.9rem; }}"
    );
    let _ = writeln!(
        out,
        "    .doc-body p {{ margin: 0.4rem 0; color: var(--ink); }}"
    );
    let _ = writeln!(
        out,
        "    .effects {{ margin-top: 0.75rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }}"
    );
    let _ = writeln!(
        out,
        "    .effects-label {{ font-size: 0.85rem; font-weight: 600; color: var(--muted); }}"
    );
    let _ = writeln!(
        out,
        "    .effect-badge {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.8rem; background: var(--eff-bg); color: var(--eff-ink); padding: 0.15rem 0.5rem; border-radius: 999px; }}"
    );
    let _ = writeln!(
        out,
        "    .specs {{ margin-top: 0.75rem; background: var(--spec-bg); border-left: 3px solid var(--spec-border); border-radius: 4px; padding: 0.65rem 0.9rem; }}"
    );
    let _ = writeln!(
        out,
        "    .specs-label {{ font-size: 0.85rem; font-weight: 700; color: var(--spec-ink); margin: 0 0 0.35rem; }}"
    );
    let _ = writeln!(
        out,
        "    .specs ul {{ margin: 0; padding-left: 1.2rem; }}"
    );
    let _ = writeln!(
        out,
        "    .specs code {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.85rem; color: var(--spec-ink); }}"
    );
    let _ = writeln!(
        out,
        "    footer {{ margin-top: 2.5rem; padding-top: 1rem; border-top: 1px solid var(--border); font-size: 0.8rem; color: var(--muted); }}"
    );
    let _ = writeln!(out, "  </style>");
    let _ = writeln!(out, "</head>");
    let _ = writeln!(out, "<body>");
    let _ = writeln!(out, "  <div class=\"container\">");
    let _ = writeln!(out, "    <header>");
    let _ = writeln!(out, "      <div class=\"eyebrow\">Gift v1 Reference</div>");
    if doc.module_name.is_empty() {
        let _ = writeln!(out, "      <h1>Module Reference</h1>");
    } else {
        let _ = writeln!(out, "      <h1>Module <code>{}</code></h1>", escaped_title);
    }
    let _ = writeln!(out, "    </header>");

    // Module-level doc block.
    let module_doc_lines: Vec<&str> = doc
        .items
        .iter()
        .filter(|it| it.kind == DocItemKind::Module)
        .flat_map(|it| it.doc_lines.iter().map(String::as_str))
        .collect();
    if !module_doc_lines.is_empty() {
        let _ = writeln!(out, "    <section class=\"module-doc\">");
        for line in module_doc_lines {
            if !line.is_empty() {
                let _ = writeln!(out, "      <p>{}</p>", escape_html(line));
            }
        }
        let _ = writeln!(out, "    </section>");
    }

    // Table of contents.
    if !grouped.is_empty() {
        let _ = writeln!(out, "    <nav class=\"toc\" aria-label=\"Table of contents\">");
        let _ = writeln!(out, "      <h2>Contents</h2>");
        let _ = writeln!(out, "      <ul>");
        for (kind, group) in &grouped {
            let _ = writeln!(
                out,
                "        <li><a href=\"#section-{}\">{}</a> ({})<ul>",
                kind.slug(),
                escape_html(kind.section_title()),
                group.len()
            );
            for item in group {
                let anchor = item_anchor(item);
                let _ = writeln!(
                    out,
                    "          <li><a href=\"#{}\"><code>{}</code></a></li>",
                    anchor,
                    escape_html(&item.name)
                );
            }
            let _ = writeln!(out, "        </ul></li>");
        }
        let _ = writeln!(out, "      </ul>");
        let _ = writeln!(out, "    </nav>");
    }

    // Main sections.
    let _ = writeln!(out, "    <main>");
    for (kind, group) in &grouped {
        let _ = writeln!(out, "      <section id=\"section-{}\">", kind.slug());
        let _ = writeln!(out, "        <h2>{}</h2>", escape_html(kind.section_title()));
        for item in group {
            let anchor = item_anchor(item);
            let _ = writeln!(
                out,
                "        <article class=\"doc-item\" id=\"{}\">",
                anchor
            );
            let _ = writeln!(out, "          <div class=\"item-header\">");
            let _ = writeln!(
                out,
                "            <h3 class=\"item-title\"><span class=\"kind-badge\">{}</span><code>{}</code></h3>",
                escape_html(item.kind.label()),
                escape_html(&item.name)
            );
            let _ = writeln!(
                out,
                "            <span class=\"line-ref\">Line {}</span>",
                item.line
            );
            let _ = writeln!(out, "          </div>");
            let _ = writeln!(
                out,
                "          <pre class=\"signature\"><code>{}</code></pre>",
                escape_html(&item.signature)
            );

            if !item.doc_lines.is_empty() {
                let _ = writeln!(out, "          <div class=\"doc-body\">");
                for line in &item.doc_lines {
                    if !line.is_empty() {
                        let _ = writeln!(out, "            <p>{}</p>", escape_html(line));
                    }
                }
                let _ = writeln!(out, "          </div>");
            }

            if !item.effects.is_empty() {
                let _ = writeln!(out, "          <div class=\"effects\">");
                let _ = writeln!(
                    out,
                    "            <span class=\"effects-label\">Effects:</span>"
                );
                for eff in &item.effects {
                    let _ = writeln!(
                        out,
                        "            <span class=\"effect-badge\">{}</span>",
                        escape_html(eff)
                    );
                }
                let _ = writeln!(out, "          </div>");
            }

            if !item.specs.is_empty() {
                let _ = writeln!(out, "          <div class=\"specs\">");
                let _ = writeln!(
                    out,
                    "            <div class=\"specs-label\">Specifications</div>"
                );
                let _ = writeln!(out, "            <ul>");
                for spec in &item.specs {
                    let _ = writeln!(
                        out,
                        "              <li><code>{}</code></li>",
                        escape_html(spec)
                    );
                }
                let _ = writeln!(out, "            </ul>");
                let _ = writeln!(out, "          </div>");
            }

            let _ = writeln!(out, "        </article>");
        }
        let _ = writeln!(out, "      </section>");
    }
    let _ = writeln!(out, "    </main>");
    let _ = writeln!(
        out,
        "    <footer>Generated deterministically by <code>gift doc</code>.</footer>"
    );
    let _ = writeln!(out, "  </div>");
    let _ = writeln!(out, "</body>");
    let _ = writeln!(out, "</html>");

    out
}

// ============================================================================
// Internal Deterministic Helpers
// ============================================================================

fn strip_one_leading_space(s: &str) -> &str {
    s.strip_prefix(' ').unwrap_or(s)
}

fn item_anchor(item: &DocItem) -> String {
    let mut slug = String::new();
    for ch in item.name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            slug.push(ch.to_ascii_lowercase());
        } else {
            slug.push('-');
        }
    }
    format!("{}-{}-l{}", item.kind.slug(), slug, item.line)
}

/// Scans a source line, stripping `//` line comments and `/* ... */` block
/// comments while counting `{` and `}` outside string literals.
fn scan_code_line(line: &str, in_block_comment: &mut bool) -> (String, usize, usize) {
    let mut code = String::with_capacity(line.len());
    let mut opens: usize = 0;
    let mut closes: usize = 0;
    let mut chars = line.chars().peekable();
    let mut in_string = false;
    let mut escape_next = false;

    while let Some(ch) = chars.next() {
        if *in_block_comment {
            if ch == '*' && chars.peek() == Some(&'/') {
                let _ = chars.next();
                *in_block_comment = false;
            }
            continue;
        }

        if in_string {
            code.push(ch);
            if escape_next {
                escape_next = false;
            } else if ch == '\\' {
                escape_next = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        if ch == '/' && chars.peek() == Some(&'/') {
            break;
        }

        if ch == '/' && chars.peek() == Some(&'*') {
            let _ = chars.next();
            *in_block_comment = true;
            continue;
        }

        if ch == '"' {
            in_string = true;
            code.push(ch);
            continue;
        }

        if ch == '{' {
            opens += 1;
        } else if ch == '}' {
            closes += 1;
        }
        code.push(ch);
    }

    (code, opens, closes)
}

/// Strips an optional `pub` or `pub(...)` visibility prefix.
fn strip_visibility(s: &str) -> &str {
    let trimmed = s.trim_start();
    if let Some(after_pub) = trimmed.strip_prefix("pub") {
        if let Some(rest) = after_pub.strip_prefix('(') {
            if let Some(close_idx) = rest.find(')') {
                return rest[close_idx + 1..].trim_start();
            }
        } else if after_pub.starts_with(char::is_whitespace) {
            return after_pub.trim_start();
        }
    }
    trimmed
}

/// Matches a keyword at the start of `s` followed by whitespace.
fn strip_keyword<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    if rest.starts_with(char::is_whitespace) {
        Some(rest.trim_start())
    } else {
        None
    }
}

fn extract_ident(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    let end = trimmed
        .char_indices()
        .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(trimmed.len(), |(i, _)| i);
    if end == 0 {
        None
    } else {
        Some(trimmed[..end].to_string())
    }
}

fn extract_module_path(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    let end = trimmed
        .char_indices()
        .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == ':'))
        .map_or(trimmed.len(), |(i, _)| i);
    if end == 0 {
        None
    } else {
        Some(trimmed[..end].to_string())
    }
}

fn parse_decl_start(code_trimmed: &str) -> Option<(DocItemKind, String)> {
    let rest = strip_visibility(code_trimmed);
    if let Some(after) = strip_keyword(rest, "module") {
        return extract_module_path(after).map(|name| (DocItemKind::Module, name));
    }
    if let Some(after) = strip_keyword(rest, "fn") {
        return extract_ident(after).map(|name| (DocItemKind::Function, name));
    }
    if let Some(after) = strip_keyword(rest, "design") {
        return extract_ident(after).map(|name| (DocItemKind::Design, name));
    }
    if let Some(after) = strip_keyword(rest, "struct") {
        return extract_ident(after).map(|name| (DocItemKind::Struct, name));
    }
    if let Some(after) = strip_keyword(rest, "enum") {
        return extract_ident(after).map(|name| (DocItemKind::Enum, name));
    }
    if let Some(after) = strip_keyword(rest, "type") {
        return extract_ident(after).map(|name| (DocItemKind::TypeAlias, name));
    }
    None
}

/// Splits a declaration line at its terminating `{` or `;` (ignoring `{`/`}`
/// inside effect annotations like `with {Io, Clock}` or string literals).
fn split_decl_terminator(code_trimmed: &str) -> (&str, bool) {
    let mut in_string = false;
    let mut escape_next = false;
    let mut bracket_depth: usize = 0;
    let mut paren_depth: usize = 0;

    let bytes = code_trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if in_string {
            if escape_next {
                escape_next = false;
            } else if ch == '\\' {
                escape_next = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            ';' if paren_depth == 0 && bracket_depth == 0 => {
                return (code_trimmed[..=i].trim(), true);
            }
            '{' if paren_depth == 0 && bracket_depth == 0 => {
                // Distinguish an effect set `{Eff1, Eff2}` right after `with`/`effect`/`effects`/`!`
                // from the opening body brace `{`.
                if is_effect_brace(code_trimmed, i) {
                    if let Some(close_rel) = code_trimmed[i + 1..].find('}') {
                        i = i + 1 + close_rel + 1;
                        continue;
                    }
                }
                return (code_trimmed[..i].trim(), true);
            }
            _ => {}
        }
        i += 1;
    }
    (code_trimmed, false)
}

fn is_effect_brace(s: &str, brace_idx: usize) -> bool {
    let prefix = s[..brace_idx].trim_end();
    if prefix.ends_with('!') {
        return true;
    }
    for kw in ["with", "effect", "effects"] {
        if let Some(before) = prefix.strip_suffix(kw) {
            if before.is_empty()
                || before
                    .chars()
                    .last()
                    .is_some_and(|c| !(c.is_ascii_alphanumeric() || c == '_'))
            {
                return true;
            }
        }
    }
    false
}

fn normalize_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.trim().chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

fn finalize_decl(decl: PendingDecl) -> DocItem {
    let joined = decl.sig_parts.join(" ");
    let signature = normalize_spaces(&joined);
    let effects = match decl.kind {
        DocItemKind::Function | DocItemKind::Design => extract_effects(&signature),
        _ => Vec::new(),
    };
    DocItem {
        kind: decl.kind,
        name: decl.name,
        signature,
        doc_lines: decl.doc_lines,
        effects,
        specs: Vec::new(),
        line: decl.line,
    }
}

/// Extracts inline `spec ...;` clauses from a single-line `design Name { spec ...; }` block.
fn extract_inline_specs(code_trimmed: &str, specs: &mut Vec<String>) {
    if let Some(open_idx) = code_trimmed.find('{') {
        let mut rest = &code_trimmed[open_idx + 1..];
        while let Some(semi_idx) = rest.find(';') {
            let segment = rest[..=semi_idx].trim();
            if strip_keyword(segment, "spec").is_some() {
                specs.push(normalize_spaces(segment));
            }
            rest = &rest[semi_idx + 1..];
        }
    }
}

/// Extracts effect annotations from a Gift v1 signature.
///
/// Supports:
/// - `with [Eff1, Eff2]`, `with {Eff1, Eff2}`, `with (Eff1, Eff2)`, `with Eff1, Eff2`
/// - `effect [Eff1, Eff2]`, `effects [Eff1, Eff2]`, `effect {Eff1}`, `effects(Eff1)`
/// - `! [Eff1, Eff2]`, `!{Eff1, Eff2}`, `!(Eff1, Eff2)`, `! Eff1`
fn extract_effects(signature: &str) -> Vec<String> {
    let mut effects: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    let mut pos = 0;
    while pos < signature.len() {
        let tail = &signature[pos..];

        // Keyword forms: `with`, `effects`, `effect`
        let mut matched_rest: Option<&str> = None;
        for kw in ["effects", "effect", "with"] {
            if let Some(after) = tail.strip_prefix(kw) {
                let prev_ok = pos == 0
                    || signature[..pos]
                        .chars()
                        .last()
                        .is_some_and(|c| !(c.is_ascii_alphanumeric() || c == '_'));
                let next_ok = after
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_whitespace() || c == '[' || c == '{' || c == '(');
                if prev_ok && next_ok {
                    matched_rest = Some(after);
                    pos += kw.len();
                    break;
                }
            }
        }

        // Bang form: `! [Eff1, Eff2]`, `!{Eff1}`, `! Eff1` (ignoring `!=`).
        if matched_rest.is_none() {
            if let Some(after) = tail.strip_prefix('!') {
                let next_ch = after.chars().next();
                if next_ch != Some('=')
                    && next_ch.is_some_and(|c| {
                        c.is_whitespace()
                            || c == '['
                            || c == '{'
                            || c == '('
                            || c.is_ascii_uppercase()
                    })
                {
                    matched_rest = Some(after);
                    pos += 1;
                }
            }
        }

        if let Some(after) = matched_rest {
            let consumed = parse_effect_list(after, &mut effects, &mut seen);
            pos += consumed;
        } else {
            let step = tail.chars().next().map_or(1, char::len_utf8);
            pos += step;
        }
    }

    effects
}

fn parse_effect_list(
    input: &str,
    effects: &mut Vec<String>,
    seen: &mut BTreeSet<String>,
) -> usize {
    let trimmed = input.trim_start();
    let leading_ws = input.len() - trimmed.len();

    let Some(first) = trimmed.chars().next() else {
        return leading_ws;
    };

    if let Some(close_delim) = match first {
        '[' => Some(']'),
        '{' => Some('}'),
        '(' => Some(')'),
        _ => None,
    } {
        if let Some(close_pos) = trimmed[1..].find(close_delim) {
            let inner = &trimmed[1..1 + close_pos];
            for part in inner.split(',') {
                let eff = part.trim();
                if is_valid_effect_name(eff) && seen.insert(eff.to_string()) {
                    effects.push(eff.to_string());
                }
            }
            return leading_ws + 1 + close_pos + 1;
        }
    }

    // Unbracketed comma-separated effect names, stopping before `->`, `where`, `{`, `;`.
    let mut offset = 0;
    loop {
        let rem = &trimmed[offset..];
        let rem_trimmed = rem.trim_start();
        offset += rem.len() - rem_trimmed.len();
        let current = &trimmed[offset..];
        if current.is_empty()
            || current.starts_with("->")
            || current.starts_with('{')
            || current.starts_with(';')
            || strip_keyword(current, "where").is_some()
        {
            break;
        }
        let end = current
            .char_indices()
            .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .map_or(current.len(), |(i, _)| i);
        if end == 0 {
            break;
        }
        let eff = &current[..end];
        if is_valid_effect_name(eff) && seen.insert(eff.to_string()) {
            effects.push(eff.to_string());
        }
        offset += end;
        let after_eff = trimmed[offset..].trim_start();
        let ws_after = trimmed[offset..].len() - after_eff.len();
        if after_eff.starts_with(',') {
            offset += ws_after + 1;
        } else {
            break;
        }
    }

    leading_ws + offset
}

fn is_valid_effect_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_GIFT: &str = r#"/// Core vault ledger module.
/// Enforces deterministic balance conservation.
module acme.ledger.vault;

/// Fixed-point currency amount.
pub type Balance = Decimal;

/// Immutable ledger receipt.
pub struct Receipt {
    tx_id: i64,
    amount: Balance,
}

/// Transfer failure reasons.
pub enum LedgerError {
    InsufficientFunds,
    Overflow,
}

/// Transfers `amount` from `from` to `to`.
/// Requires transactional database and clock effects.
pub fn transfer(from: i64, to: i64, amount: Balance) -> Result<Receipt, LedgerError> with [Db.Tx, Clock] {
    let ok = amount != 0;
    ok
}

/// Pure helper with no effects (name contains "with" to test word boundaries).
fn withdraw_preview(balance: Balance, amount: Balance) -> Balance {
    balance - amount
}

/// Stateful vault machine with conservation invariants.
pub design VaultMachine with [Db.Tx] {
    state {
        hot: i64 = 1000,
        cold: i64 = 5000,
    }
    spec must hot >= 0;
    spec must cold >= 0;
    spec conserves hot + cold;
    on sweep(amt) when amt > 0 {
        hot = hot - amt;
        cold = cold + amt;
    }
}
"#;

    #[test]
    fn extracts_module_docs_and_all_item_kinds() {
        let doc = extract_docs(SAMPLE_GIFT);
        assert_eq!(doc.module_name, "acme.ledger.vault");

        let module_item = doc
            .items
            .iter()
            .find(|it| it.kind == DocItemKind::Module)
            .expect("module item");
        assert_eq!(module_item.name, "acme.ledger.vault");
        assert_eq!(
            module_item.doc_lines,
            vec![
                "Core vault ledger module.",
                "Enforces deterministic balance conservation."
            ]
        );
        assert_eq!(module_item.line, 3);

        let alias_item = doc
            .items
            .iter()
            .find(|it| it.kind == DocItemKind::TypeAlias)
            .expect("type alias item");
        assert_eq!(alias_item.name, "Balance");
        assert_eq!(alias_item.signature, "pub type Balance = Decimal;");
        assert_eq!(alias_item.doc_lines, vec!["Fixed-point currency amount."]);

        let struct_item = doc
            .items
            .iter()
            .find(|it| it.kind == DocItemKind::Struct)
            .expect("struct item");
        assert_eq!(struct_item.name, "Receipt");
        assert_eq!(struct_item.signature, "pub struct Receipt");

        let enum_item = doc
            .items
            .iter()
            .find(|it| it.kind == DocItemKind::Enum)
            .expect("enum item");
        assert_eq!(enum_item.name, "LedgerError");
        assert_eq!(enum_item.signature, "pub enum LedgerError");
    }

    #[test]
    fn extracts_functions_effects_and_word_boundaries() {
        let doc = extract_docs(SAMPLE_GIFT);

        let transfer = doc
            .items
            .iter()
            .find(|it| it.kind == DocItemKind::Function && it.name == "transfer")
            .expect("transfer fn");
        assert_eq!(transfer.effects, vec!["Db.Tx", "Clock"]);
        assert_eq!(
            transfer.doc_lines,
            vec![
                "Transfers `amount` from `from` to `to`.",
                "Requires transactional database and clock effects."
            ]
        );

        let preview = doc
            .items
            .iter()
            .find(|it| it.kind == DocItemKind::Function && it.name == "withdraw_preview")
            .expect("withdraw_preview fn");
        assert!(
            preview.effects.is_empty(),
            "identifier `withdraw_preview` must not trigger `with` effect parsing"
        );
    }

    #[test]
    fn extracts_design_specs_and_effects() {
        let doc = extract_docs(SAMPLE_GIFT);
        let vault = doc
            .items
            .iter()
            .find(|it| it.kind == DocItemKind::Design && it.name == "VaultMachine")
            .expect("VaultMachine design");

        assert_eq!(vault.effects, vec!["Db.Tx"]);
        assert_eq!(
            vault.specs,
            vec![
                "spec must hot >= 0;",
                "spec must cold >= 0;",
                "spec conserves hot + cold;",
            ]
        );
        assert_eq!(
            vault.doc_lines,
            vec!["Stateful vault machine with conservation invariants."]
        );
    }

    #[test]
    fn extracts_multiline_signatures_and_alternate_effect_syntaxes() {
        let src = r#"module net.client;

/// Sends a request with pre-arrow effect syntax.
pub fn fetch(
    url: String,
    timeout_ms: i64,
) effects [Net.Allowlist, Clock] -> Result<String, i64> {
    Ok(url)
}

/// Bang effect annotation form.
fn log_event(msg: String) -> Unit ! {Io, Audit} {
    ()
}
"#;
        let doc = extract_docs(src);
        assert_eq!(doc.module_name, "net.client");

        let fetch = doc
            .items
            .iter()
            .find(|it| it.name == "fetch")
            .expect("fetch fn");
        assert_eq!(fetch.effects, vec!["Net.Allowlist", "Clock"]);
        assert!(fetch.signature.contains("pub fn fetch("));
        assert!(fetch.signature.contains("-> Result<String, i64>"));

        let log_event = doc
            .items
            .iter()
            .find(|it| it.name == "log_event")
            .expect("log_event fn");
        assert_eq!(log_event.effects, vec!["Io", "Audit"]);
    }

    #[test]
    fn renders_clean_markdown_reference() {
        let doc = extract_docs(SAMPLE_GIFT);
        let md = render_markdown(&doc);

        assert!(md.starts_with("# Module `acme.ledger.vault`\n"));
        assert!(md.contains("Core vault ledger module."));
        assert!(md.contains("## Contents"));
        assert!(md.contains("## Functions"));
        assert!(md.contains("### `transfer`"));
        assert!(md.contains("**Effects:** `Db.Tx`, `Clock`"));
        assert!(md.contains("## Designs"));
        assert!(md.contains("### `VaultMachine`"));
        assert!(md.contains("**Specifications:**"));
        assert!(md.contains("- `spec conserves hot + cold;`"));
        assert!(md.contains("## Type Aliases"));
        assert!(md.contains("## Structs"));
        assert!(md.contains("## Enums"));
    }

    #[test]
    fn renders_self_contained_html_with_strict_escaping() {
        let src = r#"/// Module handling <script>alert("xss")</script> & "quotes" > safety.
module security.escape;

/// Checks `a < b && c > d` with "quoted" bounds.
pub fn check_bounds<T>(a: T, b: T) -> bool with [Io] {
    true
}

/// Design with comparison specs.
design Guard {
    spec must x < 10 && y > 0;
}
"#;
        let doc = extract_docs(src);
        let html = render_html(&doc);

        assert!(html.starts_with("<!DOCTYPE html>\n"));
        assert!(html.contains("<style>"));
        assert!(!html.contains("<script>"));
        assert!(!html.contains("http://"));
        assert!(!html.contains("https://"));

        // Verify HTML entities are properly escaped.
        assert!(html.contains("&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;"));
        assert!(html.contains("&amp; &quot;quotes&quot; &gt; safety."));
        assert!(html.contains("pub fn check_bounds&lt;T&gt;(a: T, b: T) -&gt; bool with [Io]"));
        assert!(html.contains("spec must x &lt; 10 &amp;&amp; y &gt; 0;"));
    }

    #[test]
    fn output_is_strictly_deterministic() {
        let doc_a = extract_docs(SAMPLE_GIFT);
        let doc_b = extract_docs(SAMPLE_GIFT);
        assert_eq!(doc_a, doc_b);

        let md_a = render_markdown(&doc_a);
        let md_b = render_markdown(&doc_b);
        assert_eq!(md_a, md_b);

        let html_a = render_html(&doc_a);
        let html_b = render_html(&doc_b);
        assert_eq!(html_a, html_b);
    }
}
