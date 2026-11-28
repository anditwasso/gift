// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Self-contained Visual HTML5 Engineering Atlas & JSON Index Composer.
//!
//! Composes all 18 engineering diagram kinds across 6 engineering domains into a
//! publication-grade, zero-CDN, zero-JavaScript HTML5 blueprint document where every
//! native inline `<svg>` vector diagram renders immediately in any browser, paired
//! with pure-HTML `<details>` source drawers and a deterministic JSON index.

const BUF_CAP_16K: usize = 16_384;
const BUF_CAP_2K: usize = 2_048;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A single engineering diagram entry composed into the HTML5 Engineering Atlas
/// and its companion deterministic JSON index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasDiagramCard {
    pub id: String,
    pub category: String,
    pub title: String,
    pub purpose: String,
    pub node_count: usize,
    pub edge_count: usize,
    pub svg: String,
    pub mermaid: String,
    pub dot: String,
    pub extra_format_name: String,
    pub extra_format_body: String,
}

struct DomainGroup<'a> {
    name: String,
    slug: String,
    cards: Vec<IndexedCard<'a>>,
}

struct IndexedCard<'a> {
    card: &'a AtlasDiagramCard,
    anchor: String,
}

const ATLAS_STYLESHEET: &str = r##":root {
  --navy-deep: #081424;
  --navy-mid: #102542;
  --navy-accent: #1d4ed8;
  --navy-border: #25416b;
  --canvas: #f3f6fa;
  --surface: #ffffff;
  --surface-muted: #f8fafc;
  --ink-primary: #0f172a;
  --ink-secondary: #475569;
  --ink-muted: #64748b;
  --line: #d6e0ec;
  --line-strong: #b8c7db;
  --badge-bg: #e8f0fe;
  --badge-ink: #1e3a8a;
  --code-bg: #0f172a;
  --code-ink: #e2e8f0;
  --radius-sm: 6px;
  --radius-md: 10px;
  --radius-lg: 14px;
  --shadow-card: 0 1px 3px rgba(15, 23, 42, 0.06), 0 4px 14px rgba(15, 23, 42, 0.04);
  --font-sans: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif;
  --font-mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace;
}

*, *::before, *::after {
  box-sizing: border-box;
}

html {
  scroll-behavior: smooth;
}

body {
  margin: 0;
  padding: 0;
  background-color: var(--canvas);
  color: var(--ink-primary);
  font-family: var(--font-sans);
  font-size: 15px;
  line-height: 1.55;
  -webkit-font-smoothing: antialiased;
}

.atlas-header {
  background:
    linear-gradient(rgba(255, 255, 255, 0.035) 1px, transparent 1px),
    linear-gradient(90deg, rgba(255, 255, 255, 0.035) 1px, transparent 1px),
    linear-gradient(135deg, var(--navy-deep) 0%, var(--navy-mid) 100%);
  background-size: 28px 28px, 28px 28px, 100% 100%;
  color: #f8fafc;
  border-bottom: 3px solid var(--navy-accent);
  padding: 2.25rem 2rem 2rem;
}

.atlas-header-inner {
  max-width: 1480px;
  margin: 0 auto;
}

.atlas-eyebrow {
  display: inline-block;
  font-family: var(--font-mono);
  font-size: 0.72rem;
  font-weight: 600;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: #93c5fd;
  background: rgba(29, 78, 216, 0.22);
  border: 1px solid rgba(147, 197, 253, 0.35);
  border-radius: 999px;
  padding: 0.25rem 0.75rem;
  margin-bottom: 0.85rem;
}

.atlas-title {
  margin: 0 0 0.45rem;
  font-size: clamp(1.65rem, 2.8vw, 2.35rem);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: #ffffff;
}

.atlas-subtitle {
  margin: 0;
  max-width: 74ch;
  color: #cbd5e1;
  font-size: 0.96rem;
}

.kpi-strip {
  max-width: 1480px;
  margin: 1.5rem auto 0;
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
  gap: 0.85rem;
}

.kpi-card {
  background: rgba(255, 255, 255, 0.07);
  border: 1px solid rgba(148, 163, 184, 0.24);
  border-radius: var(--radius-md);
  padding: 0.85rem 1rem;
}

.kpi-value {
  display: block;
  font-family: var(--font-mono);
  font-size: 1.55rem;
  font-weight: 700;
  color: #ffffff;
  line-height: 1.15;
}

.kpi-label {
  display: block;
  margin-top: 0.25rem;
  font-size: 0.74rem;
  font-weight: 600;
  letter-spacing: 0.07em;
  text-transform: uppercase;
  color: #bfdbfe;
}

.atlas-shell {
  max-width: 1480px;
  margin: 0 auto;
  padding: 1.75rem 2rem 3rem;
  display: grid;
  grid-template-columns: 290px minmax(0, 1fr);
  gap: 1.75rem;
  align-items: start;
}

.atlas-toc {
  position: sticky;
  top: 1.25rem;
  max-height: calc(100vh - 2.5rem);
  overflow-y: auto;
  background: var(--surface);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-card);
  padding: 1.1rem 1rem;
}

.toc-heading {
  margin: 0 0 0.85rem;
  padding-bottom: 0.6rem;
  border-bottom: 1px solid var(--line);
  font-size: 0.78rem;
  font-weight: 700;
  letter-spacing: 0.09em;
  text-transform: uppercase;
  color: var(--ink-secondary);
}

.toc-domain {
  margin-bottom: 0.95rem;
}

.toc-domain:last-child {
  margin-bottom: 0;
}

.toc-domain-link {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  text-decoration: none;
  font-size: 0.84rem;
  font-weight: 700;
  color: var(--navy-mid);
  padding: 0.25rem 0.35rem;
  border-radius: var(--radius-sm);
}

.toc-domain-link:hover {
  background: var(--badge-bg);
  color: var(--navy-accent);
}

.toc-count {
  font-family: var(--font-mono);
  font-size: 0.72rem;
  font-weight: 600;
  color: var(--badge-ink);
  background: var(--badge-bg);
  border-radius: 999px;
  padding: 0.08rem 0.48rem;
}

.toc-list {
  list-style: none;
  margin: 0.3rem 0 0;
  padding: 0 0 0 0.55rem;
  border-left: 2px solid var(--line);
}

.toc-list li {
  margin: 0.12rem 0;
}

.toc-item-link {
  display: block;
  text-decoration: none;
  font-size: 0.81rem;
  color: var(--ink-secondary);
  padding: 0.2rem 0.45rem;
  border-radius: var(--radius-sm);
}

.toc-item-link:hover {
  background: var(--surface-muted);
  color: var(--navy-accent);
}

.atlas-main {
  min-width: 0;
}

.domain-section {
  margin-bottom: 2.25rem;
}

.domain-section:last-child {
  margin-bottom: 0;
}

.domain-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  margin: 0 0 1rem;
  padding-bottom: 0.55rem;
  border-bottom: 2px solid var(--navy-mid);
}

.domain-title {
  margin: 0;
  font-size: 1.22rem;
  font-weight: 700;
  color: var(--navy-deep);
  letter-spacing: -0.01em;
}

.domain-meta {
  font-family: var(--font-mono);
  font-size: 0.76rem;
  font-weight: 600;
  color: var(--ink-secondary);
  background: var(--surface);
  border: 1px solid var(--line);
  border-radius: 999px;
  padding: 0.18rem 0.65rem;
}

.diagram-card {
  background: var(--surface);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-card);
  margin-bottom: 1.35rem;
  overflow: hidden;
  break-inside: avoid;
}

.diagram-card-head {
  padding: 1.15rem 1.35rem 0.9rem;
  border-bottom: 1px solid var(--line);
  background: var(--surface-muted);
}

.diagram-meta-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.6rem;
  margin-bottom: 0.55rem;
}

.badge-group {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.45rem;
}

.domain-badge {
  display: inline-block;
  font-size: 0.72rem;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--badge-ink);
  background: var(--badge-bg);
  border: 1px solid #c7d9fc;
  border-radius: 999px;
  padding: 0.16rem 0.62rem;
}

.diagram-id {
  display: inline-block;
  font-family: var(--font-mono);
  font-size: 0.74rem;
  color: var(--ink-muted);
  background: #ffffff;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  padding: 0.12rem 0.48rem;
}

.diagram-stats {
  display: flex;
  flex-wrap: wrap;
  gap: 0.45rem;
  font-family: var(--font-mono);
  font-size: 0.75rem;
  color: var(--ink-secondary);
}

.stat-pill {
  background: #ffffff;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  padding: 0.14rem 0.5rem;
}

.diagram-title {
  margin: 0 0 0.35rem;
  font-size: 1.12rem;
  font-weight: 700;
  color: var(--ink-primary);
}

.diagram-purpose {
  margin: 0;
  font-size: 0.92rem;
  color: var(--ink-secondary);
}

.svg-viewport {
  padding: 1.25rem;
  background:
    linear-gradient(rgba(15, 23, 42, 0.025) 1px, transparent 1px),
    linear-gradient(90deg, rgba(15, 23, 42, 0.025) 1px, transparent 1px),
    #ffffff;
  background-size: 20px 20px;
  overflow-x: auto;
  border-bottom: 1px solid var(--line);
}

.svg-viewport svg {
  display: block;
  max-width: 100%;
  height: auto;
  margin: 0 auto;
}

.source-drawers {
  padding: 0.85rem 1.35rem 1.1rem;
  display: grid;
  gap: 0.55rem;
  background: var(--surface);
}

.source-drawer {
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--surface-muted);
  overflow: hidden;
}

.source-drawer[open] {
  border-color: var(--line-strong);
}

.source-drawer summary {
  cursor: pointer;
  list-style: none;
  padding: 0.55rem 0.85rem;
  font-size: 0.83rem;
  font-weight: 600;
  color: var(--navy-mid);
  display: flex;
  align-items: center;
  justify-content: space-between;
  user-select: none;
}

.source-drawer summary::-webkit-details-marker {
  display: none;
}

.source-drawer summary::after {
  content: "+";
  font-family: var(--font-mono);
  font-size: 0.95rem;
  font-weight: 700;
  color: var(--navy-accent);
}

.source-drawer[open] summary::after {
  content: "-";
}

.source-drawer summary:hover {
  background: #edf2f9;
}

.code-block {
  margin: 0;
  padding: 0.9rem 1rem;
  background: var(--code-bg);
  color: var(--code-ink);
  font-family: var(--font-mono);
  font-size: 0.8rem;
  line-height: 1.5;
  overflow-x: auto;
  border-top: 1px solid var(--line);
  white-space: pre;
}

.empty-state {
  background: var(--surface);
  border: 1px dashed var(--line-strong);
  border-radius: var(--radius-lg);
  padding: 2rem;
  text-align: center;
  color: var(--ink-secondary);
}

.atlas-footer {
  max-width: 1480px;
  margin: 0 auto;
  padding: 1.25rem 2rem 2.25rem;
  border-top: 1px solid var(--line);
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  font-size: 0.82rem;
  color: var(--ink-muted);
}

.back-to-top {
  color: var(--navy-accent);
  text-decoration: none;
  font-weight: 600;
}

.back-to-top:hover {
  text-decoration: underline;
}

@media (max-width: 1024px) {
  .atlas-shell {
    grid-template-columns: 1fr;
    padding: 1.25rem 1rem 2.25rem;
  }

  .atlas-toc {
    position: static;
    max-height: none;
  }

  .atlas-header {
    padding: 1.65rem 1rem 1.5rem;
  }

  .atlas-footer {
    padding: 1rem 1rem 1.75rem;
  }
}

@media print {
  body {
    background: #ffffff;
  }

  .atlas-shell {
    grid-template-columns: 1fr;
    padding: 1rem 0;
  }

  .atlas-toc {
    position: static;
    max-height: none;
    box-shadow: none;
  }

  .diagram-card {
    box-shadow: none;
  }
}
"##;

/// Composes all engineering diagram cards into a self-contained, zero-CDN, zero-JavaScript
/// HTML5 Engineering Atlas where every native inline `<svg>` renders immediately.
pub fn compose_master_html_atlas(
    project_name: &str,
    files_scanned: usize,
    cards: &[AtlasDiagramCard],
) -> String {
    let groups = group_cards_by_domain(cards);
    let diagram_count = cards.len();
    let domain_count = groups.len();
    let total_nodes: usize = cards.iter().map(|c| c.node_count).sum();
    let total_edges: usize = cards.iter().map(|c| c.edge_count).sum();

    let safe_project = escape_html(project_name);
    let mut out = String::with_capacity(BUF_CAP_16K + cards.len() * BUF_CAP_2K);

    let _ = writeln!(out, "<!DOCTYPE html>");
    let _ = writeln!(out, "<html lang=\"en\">");
    let _ = writeln!(out, "<head>");
    let _ = writeln!(out, "  <meta charset=\"utf-8\">");
    let _ = writeln!(
        out,
        "  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
    );
    let _ = writeln!(out, "  <title>{safe_project} — Engineering Atlas</title>");
    let _ = writeln!(out, "  <style>");
    out.push_str(ATLAS_STYLESHEET);
    let _ = writeln!(out, "  </style>");
    let _ = writeln!(out, "</head>");
    let _ = writeln!(out, "<body id=\"top\">");

    // Dark navy editorial blueprint header + KPI summary strip
    let _ = writeln!(out, "  <header class=\"atlas-header\">");
    let _ = writeln!(out, "    <div class=\"atlas-header-inner\">");
    let _ = writeln!(
        out,
        "      <span class=\"atlas-eyebrow\">Visual HTML5 Engineering Atlas · Zero-CDN · Pure Native SVG</span>"
    );
    let _ = writeln!(out, "      <h1 class=\"atlas-title\">{safe_project}</h1>");
    let _ = writeln!(
        out,
        "      <p class=\"atlas-subtitle\">Deterministic multi-domain systems and software architecture blueprints with live vector schematics and collapsible interchange source drawers.</p>"
    );
    let _ = writeln!(
        out,
        "      <section class=\"kpi-strip\" aria-label=\"Atlas KPI Summary\">"
    );
    write_kpi_card(&mut out, files_scanned, "Files Scanned");
    write_kpi_card(&mut out, diagram_count, "Engineering Diagrams");
    write_kpi_card(&mut out, domain_count, "Engineering Domains");
    write_kpi_card(&mut out, total_nodes, "Total Nodes");
    write_kpi_card(&mut out, total_edges, "Total Edges");
    let _ = writeln!(out, "      </section>");
    let _ = writeln!(out, "    </div>");
    let _ = writeln!(out, "  </header>");

    // Two-column layout: sticky left/top anchor TOC + main blueprint stream
    let _ = writeln!(out, "  <div class=\"atlas-shell\">");
    let _ = writeln!(
        out,
        "    <aside class=\"atlas-toc\" aria-label=\"Table of Contents\">"
    );
    let _ = writeln!(out, "      <nav aria-label=\"Engineering Domains\">");
    let _ = writeln!(
        out,
        "        <h2 class=\"toc-heading\">Engineering Domains</h2>"
    );
    if groups.is_empty() {
        let _ = writeln!(
            out,
            "        <p class=\"diagram-purpose\">No diagrams available.</p>"
        );
    } else {
        for group in &groups {
            let safe_domain = escape_html(&group.name);
            let _ = writeln!(out, "        <div class=\"toc-domain\">");
            let _ = writeln!(
                out,
                "          <a class=\"toc-domain-link\" href=\"#{}\"><span>{safe_domain}</span><span class=\"toc-count\">{}</span></a>",
                group.slug,
                group.cards.len()
            );
            let _ = writeln!(out, "          <ul class=\"toc-list\">");
            for item in &group.cards {
                let safe_title = escape_html(&item.card.title);
                let _ = writeln!(
                    out,
                    "            <li><a class=\"toc-item-link\" href=\"#{}\">{safe_title}</a></li>",
                    item.anchor
                );
            }
            let _ = writeln!(out, "          </ul>");
            let _ = writeln!(out, "        </div>");
        }
    }
    let _ = writeln!(out, "      </nav>");
    let _ = writeln!(out, "    </aside>");

    // Main content grouped by domain
    let _ = writeln!(out, "    <main class=\"atlas-main\">");
    if groups.is_empty() {
        let _ = writeln!(
            out,
            "      <div class=\"empty-state\">No engineering diagrams were supplied for {safe_project}.</div>"
        );
    } else {
        for group in &groups {
            let safe_domain = escape_html(&group.name);
            let count = group.cards.len();
            let noun = if count == 1 { "diagram" } else { "diagrams" };
            let _ = writeln!(
                out,
                "      <section class=\"domain-section\" id=\"{}\">",
                group.slug
            );
            let _ = writeln!(out, "        <div class=\"domain-header\">");
            let _ = writeln!(
                out,
                "          <h2 class=\"domain-title\">{safe_domain}</h2>"
            );
            let _ = writeln!(
                out,
                "          <span class=\"domain-meta\">{count} {noun}</span>"
            );
            let _ = writeln!(out, "        </div>");

            for item in &group.cards {
                write_diagram_card(&mut out, item.card, &item.anchor, &group.name);
            }

            let _ = writeln!(out, "      </section>");
        }
    }
    let _ = writeln!(out, "    </main>");
    let _ = writeln!(out, "  </div>");

    // Footer
    let _ = writeln!(out, "  <footer class=\"atlas-footer\">");
    let _ = writeln!(
        out,
        "    <span>{safe_project} · {files_scanned} files scanned · {diagram_count} diagrams across {domain_count} domains · Self-contained HTML5 (Zero-JS / Zero-CDN)</span>"
    );
    let _ = writeln!(
        out,
        "    <a class=\"back-to-top\" href=\"#top\">Back to top</a>"
    );
    let _ = writeln!(out, "  </footer>");
    let _ = writeln!(out, "</body>");
    let _ = writeln!(out, "</html>");

    out
}

/// Composes a deterministic, machine-readable JSON index describing the project,
/// aggregate counts, domain groupings, and per-diagram metadata.
pub fn compose_master_json_index(
    project_name: &str,
    files_scanned: usize,
    cards: &[AtlasDiagramCard],
) -> String {
    let groups = group_cards_by_domain(cards);
    let diagram_count = cards.len();
    let domain_count = groups.len();
    let total_nodes: usize = cards.iter().map(|c| c.node_count).sum();
    let total_edges: usize = cards.iter().map(|c| c.edge_count).sum();

    let mut out = String::with_capacity(BUF_CAP_2K + cards.len() * 384);
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"schema_version\": \"1.0\",");
    let _ = writeln!(
        out,
        "  \"project_name\": \"{}\",",
        escape_json(project_name)
    );
    let _ = writeln!(out, "  \"files_scanned\": {files_scanned},");
    let _ = writeln!(out, "  \"diagram_count\": {diagram_count},");
    let _ = writeln!(out, "  \"domain_count\": {domain_count},");
    let _ = writeln!(out, "  \"total_nodes\": {total_nodes},");
    let _ = writeln!(out, "  \"total_edges\": {total_edges},");

    // Domains array
    let _ = writeln!(out, "  \"domains\": [");
    for (g_idx, group) in groups.iter().enumerate() {
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"name\": \"{}\",", escape_json(&group.name));
        let _ = writeln!(out, "      \"slug\": \"{}\",", escape_json(&group.slug));
        let _ = writeln!(out, "      \"diagram_count\": {},", group.cards.len());
        let _ = write!(out, "      \"diagram_ids\": [");
        for (c_idx, item) in group.cards.iter().enumerate() {
            if c_idx > 0 {
                out.push_str(", ");
            }
            let _ = write!(out, "\"{}\"", escape_json(&item.card.id));
        }
        let _ = writeln!(out, "]");
        let trailing = if g_idx + 1 < groups.len() { "," } else { "" };
        let _ = writeln!(out, "    }}{trailing}");
    }
    let _ = writeln!(out, "  ],");

    // Flattened deterministic diagrams array (in grouped domain order)
    let flat_cards: Vec<&IndexedCard<'_>> =
        groups.iter().flat_map(|group| group.cards.iter()).collect();
    let _ = writeln!(out, "  \"diagrams\": [");
    for (idx, item) in flat_cards.iter().enumerate() {
        let card = item.card;
        let sanitized_svg = sanitize_inline_svg(&card.svg);
        let has_svg = !card.svg.trim().is_empty();
        let has_mermaid = !card.mermaid.trim().is_empty();
        let has_dot = !card.dot.trim().is_empty();
        let has_extra =
            !card.extra_format_name.trim().is_empty() || !card.extra_format_body.trim().is_empty();

        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"id\": \"{}\",", escape_json(&card.id));
        let _ = writeln!(out, "      \"anchor\": \"{}\",", escape_json(&item.anchor));
        let _ = writeln!(
            out,
            "      \"category\": \"{}\",",
            escape_json(normalized_category(&card.category))
        );
        let _ = writeln!(out, "      \"title\": \"{}\",", escape_json(&card.title));
        let _ = writeln!(
            out,
            "      \"purpose\": \"{}\",",
            escape_json(&card.purpose)
        );
        let _ = writeln!(out, "      \"node_count\": {},", card.node_count);
        let _ = writeln!(out, "      \"edge_count\": {},", card.edge_count);
        let _ = writeln!(out, "      \"has_svg\": {has_svg},");
        let _ = writeln!(out, "      \"svg_bytes\": {},", sanitized_svg.len());
        let _ = writeln!(out, "      \"has_mermaid\": {has_mermaid},");
        let _ = writeln!(out, "      \"has_dot\": {has_dot},");
        let _ = writeln!(
            out,
            "      \"extra_format_name\": \"{}\",",
            escape_json(&card.extra_format_name)
        );
        let _ = writeln!(out, "      \"has_extra_format\": {has_extra}");
        let trailing = if idx + 1 < flat_cards.len() { "," } else { "" };
        let _ = writeln!(out, "    }}{trailing}");
    }
    let _ = writeln!(out, "  ]");
    let _ = writeln!(out, "}}");

    out
}

fn write_kpi_card(out: &mut String, value: usize, label: &str) {
    let _ = writeln!(out, "        <div class=\"kpi-card\">");
    let _ = writeln!(out, "          <span class=\"kpi-value\">{value}</span>");
    let _ = writeln!(out, "          <span class=\"kpi-label\">{label}</span>");
    let _ = writeln!(out, "        </div>");
}

fn write_diagram_card(out: &mut String, card: &AtlasDiagramCard, anchor: &str, domain_name: &str) {
    let safe_domain = escape_html(domain_name);
    let safe_id = escape_html(&card.id);
    let safe_title = escape_html(&card.title);
    let safe_purpose = escape_html(&card.purpose);
    let inline_svg = sanitize_inline_svg(&card.svg);

    let _ = writeln!(
        out,
        "        <article class=\"diagram-card\" id=\"{anchor}\">"
    );
    let _ = writeln!(out, "          <div class=\"diagram-card-head\">");
    let _ = writeln!(out, "            <div class=\"diagram-meta-row\">");
    let _ = writeln!(out, "              <div class=\"badge-group\">");
    let _ = writeln!(
        out,
        "                <span class=\"domain-badge\">{safe_domain}</span>"
    );
    let _ = writeln!(
        out,
        "                <span class=\"diagram-id\">{safe_id}</span>"
    );
    let _ = writeln!(out, "              </div>");
    let _ = writeln!(out, "              <div class=\"diagram-stats\">");
    let _ = writeln!(
        out,
        "                <span class=\"stat-pill\">Nodes: {}</span>",
        card.node_count
    );
    let _ = writeln!(
        out,
        "                <span class=\"stat-pill\">Edges: {}</span>",
        card.edge_count
    );
    let _ = writeln!(out, "              </div>");
    let _ = writeln!(out, "            </div>");
    let _ = writeln!(
        out,
        "            <h3 class=\"diagram-title\">{safe_title}</h3>"
    );
    let _ = writeln!(
        out,
        "            <p class=\"diagram-purpose\">{safe_purpose}</p>"
    );
    let _ = writeln!(out, "          </div>");

    // Live rendered inline SVG vector diagram
    let _ = writeln!(
        out,
        "          <div class=\"svg-viewport\" role=\"img\" aria-label=\"{safe_title}\">"
    );
    let _ = writeln!(out, "            {inline_svg}");
    let _ = writeln!(out, "          </div>");

    // Pure-HTML collapsible <details> source drawers
    let _ = writeln!(out, "          <div class=\"source-drawers\">");
    write_source_drawer(out, "Mermaid Source", &card.mermaid);
    write_source_drawer(out, "Graphviz DOT Source", &card.dot);

    if !card.extra_format_name.trim().is_empty() || !card.extra_format_body.trim().is_empty() {
        let extra_label = if card.extra_format_name.trim().is_empty() {
            String::from("Standard Export")
        } else {
            format!("Standard Export — {}", card.extra_format_name.trim())
        };
        write_source_drawer(out, &extra_label, &card.extra_format_body);
    }

    let _ = writeln!(out, "          </div>");
    let _ = writeln!(out, "        </article>");
}

fn write_source_drawer(out: &mut String, summary_label: &str, body: &str) {
    let safe_label = escape_html(summary_label);
    let safe_body = escape_html(body);
    let _ = writeln!(out, "            <details class=\"source-drawer\">");
    let _ = writeln!(out, "              <summary>{safe_label}</summary>");
    let _ = writeln!(
        out,
        "              <pre class=\"code-block\"><code>{safe_body}</code></pre>"
    );
    let _ = writeln!(out, "            </details>");
}

fn group_cards_by_domain(cards: &[AtlasDiagramCard]) -> Vec<DomainGroup<'_>> {
    let mut domain_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut groups: Vec<DomainGroup<'_>> = Vec::new();
    let mut used_anchors: BTreeSet<String> = BTreeSet::new();

    for card in cards {
        let domain_name = normalized_category(&card.category).to_owned();
        let group_idx = if let Some(&existing_idx) = domain_index.get(&domain_name) {
            existing_idx
        } else {
            let slug = unique_anchor("domain", &domain_name, &mut used_anchors);
            let next_idx = groups.len();
            domain_index.insert(domain_name.clone(), next_idx);
            groups.push(DomainGroup {
                name: domain_name,
                slug,
                cards: Vec::new(),
            });
            next_idx
        };

        let anchor_seed = if card.id.trim().is_empty() {
            card.title.as_str()
        } else {
            card.id.as_str()
        };
        let anchor = unique_anchor("diagram", anchor_seed, &mut used_anchors);
        groups[group_idx].cards.push(IndexedCard { card, anchor });
    }

    groups
}

fn normalized_category(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "General"
    } else {
        trimmed
    }
}

fn unique_anchor(prefix: &str, raw: &str, used: &mut BTreeSet<String>) -> String {
    let base = format!("{prefix}-{}", slugify(raw));
    if used.insert(base.clone()) {
        return base;
    }
    let mut suffix: usize = 2;
    loop {
        let candidate = format!("{base}-{suffix}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn slugify(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        String::from("item")
    } else {
        slug
    }
}

fn sanitize_inline_svg(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::from(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 120\" role=\"img\" aria-label=\"Empty diagram placeholder\"><rect x=\"1\" y=\"1\" width=\"638\" height=\"118\" rx=\"8\" fill=\"#f8fafc\" stroke=\"#cbd5e1\" stroke-dasharray=\"6 4\"/><text x=\"320\" y=\"65\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"14\" fill=\"#64748b\">No SVG vector blueprint provided</text></svg>",
        );
    }
    strip_script_tags(trimmed)
}

fn strip_script_tags(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut result = String::with_capacity(input.len());
    let mut cursor = 0;

    while cursor < input.len() {
        if let Some(rel_start) = lower[cursor..].find("<script") {
            let start = cursor + rel_start;
            result.push_str(&input[cursor..start]);
            if let Some(rel_end) = lower[start..].find("</script>") {
                cursor = start + rel_end + "</script>".len();
            } else {
                break;
            }
        } else {
            result.push_str(&input[cursor..]);
            break;
        }
    }

    result
}

fn escape_html(input: &str) -> String {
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

fn escape_json(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\u{0008}' => escaped.push_str("\\b"),
            '\u{000C}' => escaped.push_str("\\f"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(escaped, "\\u{:04x}", c as u32);
            }
            c => escaped.push(c),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_svg(label: &str) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 420 120\"><rect x=\"8\" y=\"8\" width=\"404\" height=\"104\" rx=\"8\" fill=\"#eff6ff\" stroke=\"#1d4ed8\"/><text x=\"210\" y=\"64\" text-anchor=\"middle\" font-size=\"14\" fill=\"#0f172a\">{label}</text></svg>"
        )
    }

    fn build_18_diagram_fixture() -> Vec<AtlasDiagramCard> {
        let specs: [(&str, &str, &str, &str, &str, &str); 18] = [
            (
                "d01",
                "1. System Architecture",
                "C4 Context Map",
                "Shows external actors and system boundaries.",
                "PlantUML",
                "@startuml\nactor User\n@enduml",
            ),
            (
                "d02",
                "1. System Architecture",
                "Module Dependency DAG",
                "Maps acyclic crate and module dependencies.",
                "SysML v2",
                "package GiftArch { part def Module; }",
            ),
            (
                "d03",
                "1. System Architecture",
                "Workspace Crate Topology",
                "Illustrates 9-crate workspace layering.",
                "PlantUML",
                "@startuml\ncomponent giftc\n@enduml",
            ),
            (
                "d04",
                "2. Behavioral & State",
                "Finite State Machine",
                "Visualizes verified state transitions.",
                "PlantUML",
                "@startuml\n[*] --> Idle\n@enduml",
            ),
            (
                "d05",
                "2. Behavioral & State",
                "Sequence Interaction Flow",
                "Captures request/response lifelines.",
                "PlantUML",
                "@startuml\nClient -> Vault : transfer\n@enduml",
            ),
            (
                "d06",
                "2. Behavioral & State",
                "Activity Pipeline",
                "Details compiler lowering stages.",
                "SysML v2",
                "action def LowerPipeline {}",
            ),
            (
                "d07",
                "3. Concurrency & Control",
                "Petri Net Model",
                "Analyzes places, transitions, and tokens.",
                "PNML",
                "<pnml><net id=\"n1\"><place id=\"p1\"/></net></pnml>",
            ),
            (
                "d08",
                "3. Concurrency & Control",
                "PLCopen Function Block",
                "Represents deterministic control logic.",
                "PLCopen XML",
                "<project><types><pous/></types></project>",
            ),
            (
                "d09",
                "3. Concurrency & Control",
                "Causal Event Graph",
                "Tracks happens-before causal edges.",
                "DOT-Ext",
                "causal { e1 -> e2; }",
            ),
            (
                "d10",
                "4. Data & Types",
                "Entity-Relationship Schema",
                "Defines persistent ledger entities.",
                "PlantUML",
                "@startuml\nentity Account\n@enduml",
            ),
            (
                "d11",
                "4. Data & Types",
                "Type & Effect Lattice",
                "Shows pure vs effectful capability bounds.",
                "SysML v2",
                "attribute def EffectBound;",
            ),
            (
                "d12",
                "4. Data & Types",
                "Dataflow & Pipe Graph",
                "Traces immutable value transformations.",
                "PlantUML",
                "@startuml\nInput --> Output\n@enduml",
            ),
            (
                "d13",
                "5. Security & Assurance",
                "Threat Model DFD",
                "Highlights trust boundaries and assets.",
                "CycloneDX SBOM",
                "{\"bomFormat\":\"CycloneDX\",\"specVersion\":\"1.5\"}",
            ),
            (
                "d14",
                "5. Security & Assurance",
                "Capability & Auth Matrix",
                "Maps least-privilege effect grants.",
                "CycloneDX SBOM",
                "{\"components\":[{\"name\":\"gift-security\"}]}",
            ),
            (
                "d15",
                "5. Security & Assurance",
                "Supply-Chain SBOM Graph",
                "Tracks pinned dependencies and hashes.",
                "CycloneDX SBOM",
                "<bom xmlns=\"http://cyclonedx.org/schema/bom/1.5\"/>",
            ),
            (
                "d16",
                "6. Verification & Runtime",
                "Bytecode CFG",
                "Displays basic blocks and jumps.",
                "PlantUML",
                "@startuml\nBB0 --> BB1\n@enduml",
            ),
            (
                "d17",
                "6. Verification & Runtime",
                "Incremental Query Graph",
                "Tracks durability and early cutoff.",
                "SysML v2",
                "part def QueryNode;",
            ),
            (
                "d18",
                "6. Verification & Runtime",
                "Deployment & Artifact Map",
                "Shows compiled binary and bundle outputs.",
                "PlantUML",
                "@startuml\nnode Host\n@enduml",
            ),
        ];

        specs
            .iter()
            .enumerate()
            .map(
                |(i, (id, cat, title, purpose, ext_name, ext_body))| AtlasDiagramCard {
                    id: (*id).to_owned(),
                    category: (*cat).to_owned(),
                    title: (*title).to_owned(),
                    purpose: (*purpose).to_owned(),
                    node_count: 4 + i,
                    edge_count: 6 + i * 2,
                    svg: sample_svg(title),
                    mermaid: format!("graph TD\n  A[{title}] --> B[Verified]"),
                    dot: format!("digraph {id} {{\n  \"A\" -> \"B\";\n}}"),
                    extra_format_name: (*ext_name).to_owned(),
                    extra_format_body: (*ext_body).to_owned(),
                },
            )
            .collect()
    }

    #[test]
    fn html_atlas_composes_all_18_diagrams_and_6_domains() {
        let cards = build_18_diagram_fixture();
        let html = compose_master_html_atlas("Gift Sovereign Vault", 42, &cards);

        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<html lang=\"en\">"));
        assert!(html.contains("<title>Gift Sovereign Vault — Engineering Atlas</title>"));

        // KPI strip values: 42 files, 18 diagrams, 6 domains
        assert!(html.contains("<span class=\"kpi-value\">42</span>"));
        assert!(html.contains("<span class=\"kpi-label\">Files Scanned</span>"));
        assert!(html.contains("<span class=\"kpi-value\">18</span>"));
        assert!(html.contains("<span class=\"kpi-label\">Engineering Diagrams</span>"));
        assert!(html.contains("<span class=\"kpi-value\">6</span>"));
        assert!(html.contains("<span class=\"kpi-label\">Engineering Domains</span>"));

        // Verify all 18 cards and inline SVGs are present
        assert_eq!(html.matches("class=\"diagram-card\"").count(), 18);
        assert_eq!(html.matches("class=\"domain-section\"").count(), 6);
        assert_eq!(
            html.matches("<svg xmlns=\"http://www.w3.org/2000/svg\"")
                .count(),
            18
        );

        // Verify collapsible <details> drawers (3 per card = 54 total)
        assert_eq!(
            html.matches("<details class=\"source-drawer\">").count(),
            54
        );
        assert!(html.contains("<summary>Mermaid Source</summary>"));
        assert!(html.contains("<summary>Graphviz DOT Source</summary>"));
        assert!(html.contains("<summary>Standard Export — PlantUML</summary>"));
        assert!(html.contains("<summary>Standard Export — SysML v2</summary>"));
        assert!(html.contains("<summary>Standard Export — PNML</summary>"));
        assert!(html.contains("<summary>Standard Export — PLCopen XML</summary>"));
        assert!(html.contains("<summary>Standard Export — CycloneDX SBOM</summary>"));

        // Verify XML exports inside <details> are properly HTML-escaped
        assert!(html.contains("&lt;pnml&gt;&lt;net id=&quot;n1&quot;&gt;"));
        assert!(
            html.contains(
                "&lt;project&gt;&lt;types&gt;&lt;pous/&gt;&lt;/types&gt;&lt;/project&gt;"
            )
        );

        // Verify zero <script> and zero external CDN links
        let lower = html.to_ascii_lowercase();
        assert!(!lower.contains("<script"));
        assert!(!lower.contains("</script>"));
        assert!(!lower.contains("<link "));
        assert!(!lower.contains("@import"));
    }

    #[test]
    fn html_atlas_escapes_text_and_strips_scripts_from_svg() {
        let cards = vec![AtlasDiagramCard {
            id: "sec<1>".to_owned(),
            category: "Security & \"Trust\"".to_owned(),
            title: "XSS <script>alert(1)</script> Check".to_owned(),
            purpose: "Ensures <tags> & 'quotes' are escaped.".to_owned(),
            node_count: 2,
            edge_count: 1,
            svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert('x')</script><rect width=\"10\" height=\"10\"/></svg>".to_owned(),
            mermaid: "graph TD; A[\"<script>x</script>\"] --> B".to_owned(),
            dot: "digraph { \"a\" -> \"b\"; }".to_owned(),
            extra_format_name: "PNML".to_owned(),
            extra_format_body: "<pnml><script>bad()</script></pnml>".to_owned(),
        }];

        let html = compose_master_html_atlas("Proj <A&B>", 1, &cards);
        let lower = html.to_ascii_lowercase();

        assert!(!lower.contains("<script"));
        assert!(html.contains("Proj &lt;A&amp;B&gt;"));
        assert!(html.contains("Security &amp; &quot;Trust&quot;"));
        assert!(html.contains("Ensures &lt;tags&gt; &amp; &#39;quotes&#39; are escaped."));
        // Trusted SVG element still renders inline without the script block
        assert!(html.contains(
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect width=\"10\" height=\"10\"/></svg>"
        ));
    }

    #[test]
    fn html_atlas_handles_empty_cards_and_empty_svg() {
        let empty_html = compose_master_html_atlas("EmptyRepo", 0, &[]);
        assert!(empty_html.contains("No engineering diagrams were supplied for EmptyRepo."));
        assert!(!empty_html.to_ascii_lowercase().contains("<script"));

        let blank_svg_card = vec![AtlasDiagramCard {
            id: "blank".to_owned(),
            category: "".to_owned(),
            title: "Blank Blueprint".to_owned(),
            purpose: "Tests fallback SVG rendering.".to_owned(),
            node_count: 0,
            edge_count: 0,
            svg: "   ".to_owned(),
            mermaid: String::new(),
            dot: String::new(),
            extra_format_name: String::new(),
            extra_format_body: String::new(),
        }];
        let html = compose_master_html_atlas("FallbackRepo", 3, &blank_svg_card);
        assert!(html.contains("No SVG vector blueprint provided"));
        assert!(html.contains("<span class=\"domain-badge\">General</span>"));
        assert_eq!(html.matches("<details class=\"source-drawer\">").count(), 2);
    }

    #[test]
    fn html_and_json_outputs_are_strictly_deterministic() {
        let cards = build_18_diagram_fixture();
        let html_a = compose_master_html_atlas("DeterminismTest", 12, &cards);
        let html_b = compose_master_html_atlas("DeterminismTest", 12, &cards);
        assert_eq!(html_a, html_b);

        let json_a = compose_master_json_index("DeterminismTest", 12, &cards);
        let json_b = compose_master_json_index("DeterminismTest", 12, &cards);
        assert_eq!(json_a, json_b);
    }

    #[test]
    fn json_index_contains_expected_metadata_and_escaping() {
        let cards = vec![
            AtlasDiagramCard {
                id: "dup".to_owned(),
                category: "Arch".to_owned(),
                title: "Line1\nLine2 \"Quoted\" \\Path".to_owned(),
                purpose: "Tab\there".to_owned(),
                node_count: 5,
                edge_count: 7,
                svg: sample_svg("A"),
                mermaid: "graph TD; A-->B".to_owned(),
                dot: "digraph {}".to_owned(),
                extra_format_name: "SysML v2".to_owned(),
                extra_format_body: "package P {}".to_owned(),
            },
            AtlasDiagramCard {
                id: "dup".to_owned(),
                category: "Arch".to_owned(),
                title: "Second Card".to_owned(),
                purpose: "Checks anchor deduplication.".to_owned(),
                node_count: 3,
                edge_count: 2,
                svg: String::new(),
                mermaid: String::new(),
                dot: "digraph {}".to_owned(),
                extra_format_name: String::new(),
                extra_format_body: String::new(),
            },
        ];

        let json = compose_master_json_index("Proj \"X\"", 9, &cards);
        assert!(json.contains("\"schema_version\": \"1.0\""));
        assert!(json.contains("\"project_name\": \"Proj \\\"X\\\"\""));
        assert!(json.contains("\"files_scanned\": 9"));
        assert!(json.contains("\"diagram_count\": 2"));
        assert!(json.contains("\"domain_count\": 1"));
        assert!(json.contains("\"total_nodes\": 8"));
        assert!(json.contains("\"total_edges\": 9"));
        assert!(json.contains("\"anchor\": \"diagram-dup\""));
        assert!(json.contains("\"anchor\": \"diagram-dup-2\""));
        assert!(json.contains("\"title\": \"Line1\\nLine2 \\\"Quoted\\\" \\\\Path\""));
        assert!(json.contains("\"purpose\": \"Tab\\there\""));
        assert!(json.contains("\"has_svg\": true"));
        assert!(json.contains("\"has_svg\": false"));
        assert!(json.contains("\"extra_format_name\": \"SysML v2\""));
    }
}
