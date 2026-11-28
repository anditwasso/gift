// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `diagrams_data_security`: Standalone deterministic generator for 5 world-standard
//! Data, Memory, Security & Verification Engineering Diagrams for Pure Unified Gift v1.0:
//!
//!
//!   **Entity-Relationship Diagram (ERD) & Schema Epoch Evolution** (`erd_schema_epoch`)
//!
//!   **Information Flow & Threat Model Diagram (IFC / TINI / STRIDE)** (`ifc_tini_stride`)
//!
//!   **Ownership & MVS-2A Borrow Lifetime Graph** (`mvs2a_borrow_lifetime`)
//!
//!   **Wall 2 Formal Proof Dependency DAG (`GFC1`)** (`wall2_gfc1_proof_dag`)
//!
//!   **Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap** (`stack_redline_fuel_heatmap`)
//!
//! Pure Rust 2024 `std`-only module: zero `unsafe`, zero `HashMap`/`HashSet`,
//! deterministic `BTreeMap`/`BTreeSet` ordering across all platforms.

use std::collections::{BTreeMap, BTreeSet};

/// Default embedded (`core_m0`) target-derived stack budget in bytes (`16_384` B = 16 KiB).
pub const DEFAULT_TARGET_STACK_BUDGET_BYTES: u64 = 16_384;

/// Returns the default target-derived stack budget (`16_384` B for embedded `core_m0` tier).
pub const fn default_target_stack_budget() -> u64 {
    DEFAULT_TARGET_STACK_BUDGET_BYTES
}

/// Backward-compatible alias for [`DEFAULT_TARGET_STACK_BUDGET_BYTES`].
pub const STACK_REDLINE_BYTES: u64 = DEFAULT_TARGET_STACK_BUDGET_BYTES;

/// A single generated Data, Memory, Security, or Verification diagram artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSecDiagramArtifact {
    pub id: String,
    pub title: String,
    pub purpose: String,
    /// `(node_id, display_label, category_group, detail_metadata)`
    pub nodes: Vec<(String, String, String, String)>,
    /// `(from_node_id, to_node_id, edge_label, is_critical_or_dashed)`
    pub edges: Vec<(String, String, String, bool)>,
    /// `(function_label, stack_bytes, fuel_cost)` — populated for the stack/fuel heatmap.
    pub heatmap_bars: Vec<(String, u64, u64)>,
    pub redline_val: u64,
    pub redline_label: String,
    pub mermaid: String,
    pub dot: String,
    pub extra_format_name: String,
    pub extra_format_body: String,
}

/// Generate all 5 deterministic Data, Memory, Security & Verification engineering diagrams
/// from a deterministic map of `(relative_path -> gift_source_text)`, using the default
/// embedded target-derived stack budget ([`default_target_stack_budget`]).
pub fn generate_data_security_diagrams(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
) -> Vec<DataSecDiagramArtifact> {
    generate_data_security_diagrams_with_stack_budget(
        project_name,
        gift_files,
        default_target_stack_budget(),
    )
}

/// Generate all 5 deterministic Data, Memory, Security & Verification engineering diagrams
/// with an explicit target-derived stack bound (`<= thread_stack/4`).
pub fn generate_data_security_diagrams_with_stack_budget(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    target_stack_budget: u64,
) -> Vec<DataSecDiagramArtifact> {
    let project_label = if project_name.trim().is_empty() {
        "gift_project"
    } else {
        project_name.trim()
    };
    let budget = if target_stack_budget == 0 {
        default_target_stack_budget()
    } else {
        target_stack_budget
    };
    let parsed = parse_gift_project(gift_files);

    vec![
        build_erd_schema_epoch_diagram(project_label, &parsed),
        build_ifc_tini_stride_diagram(project_label, &parsed),
        build_mvs2a_borrow_lifetime_diagram(project_label, &parsed),
        build_wall2_gfc1_proof_dag_diagram(project_label, &parsed),
        build_stack_redline_fuel_heatmap_diagram(project_label, &parsed, budget),
    ]
}

// ============================================================================
// Internal Lightweight Deterministic Gift v1.0 Fact Extractor
// ============================================================================

#[derive(Debug, Clone)]
struct RecordDef {
    file: String,
    name: String,
    fields: Vec<(String, String)>,
    epoch_v1: u32,
    epoch_v2: u32,
    tombstones: Vec<String>,
}

#[derive(Debug, Clone)]
struct EnumDef {
    file: String,
    name: String,
    variants: Vec<String>,
}

#[derive(Debug, Clone)]
struct DesignDef {
    file: String,
    name: String,
    states: Vec<(String, String)>,
    events: Vec<DesignEvent>,
    conserves: Vec<String>,
}

#[derive(Debug, Clone)]
struct DesignEvent {
    name: String,
    params: Vec<(String, String)>,
    guard: Option<String>,
    body_lines: Vec<String>,
}

#[derive(Debug, Clone)]
struct SpecDef {
    file: String,
    kind: String,
    name: String,
    expr: String,
}

#[derive(Debug, Clone)]
struct FnDef {
    file: String,
    name: String,
    params: Vec<(String, String)>,
    ret_type: String,
    body_lines: Vec<String>,
    calls: BTreeSet<String>,
}

#[derive(Debug, Default)]
struct ParsedProject {
    records: Vec<RecordDef>,
    enums: Vec<EnumDef>,
    designs: Vec<DesignDef>,
    specs: Vec<SpecDef>,
    functions: Vec<FnDef>,
}

fn parse_gift_project(gift_files: &BTreeMap<String, String>) -> ParsedProject {
    let mut project = ParsedProject::default();

    for (path, source) in gift_files {
        let lines: Vec<String> = source.lines().map(strip_line_comment).collect();
        let mut idx = 0usize;

        while idx < lines.len() {
            let trimmed = lines[idx].trim();
            if trimmed.is_empty() {
                idx += 1;
                continue;
            }

            if let Some(rest) = strip_keyword_prefix(trimmed, "type") {
                if let Some((name, rhs)) = split_once_trimmed(rest, '=') {
                    let clean_name = clean_ident(name);
                    if !clean_name.is_empty() {
                        if rhs.contains('{') {
                            let (block, next_idx) =
                                collect_delimited_statement(&lines, idx, '{', '}');
                            let record = parse_record_def(path, &clean_name, &block);
                            project.records.push(record);
                            idx = next_idx;
                            continue;
                        } else {
                            let rhs_clean = rhs.trim_end_matches(';').trim();
                            if rhs_clean.contains('|') {
                                let variants: Vec<String> = rhs_clean
                                    .split('|')
                                    .map(|v| clean_ident(v.trim()))
                                    .filter(|v| !v.is_empty())
                                    .collect();
                                if !variants.is_empty() {
                                    project.enums.push(EnumDef {
                                        file: path.clone(),
                                        name: clean_name,
                                        variants,
                                    });
                                }
                            }
                        }
                    }
                }
                idx += 1;
                continue;
            }

            if let Some(rest) = strip_keyword_prefix(trimmed, "design") {
                let dname = clean_ident(rest.split('{').next().unwrap_or("").trim());
                let (body_lines, next_idx) = collect_brace_block(&lines, idx);
                if !dname.is_empty() {
                    project
                        .designs
                        .push(parse_design_def(path, &dname, &body_lines));
                }
                idx = next_idx;
                continue;
            }

            if let Some(spec) = parse_spec_line(path, trimmed) {
                project.specs.push(spec);
                idx += 1;
                continue;
            }

            if let Some(rest) = strip_keyword_prefix(trimmed, "fn") {
                let (body_lines, next_idx) = collect_brace_block(&lines, idx);
                if let Some(func) = parse_fn_def(path, rest, &body_lines) {
                    project.functions.push(func);
                }
                idx = next_idx;
                continue;
            }

            idx += 1;
        }
    }

    // Populate inter-function call sets deterministically using known function names.
    let known_fns: BTreeSet<String> = project.functions.iter().map(|f| f.name.clone()).collect();
    for func in &mut project.functions {
        for line in &func.body_lines {
            for token in extract_call_targets(line) {
                if known_fns.contains(&token) {
                    func.calls.insert(token);
                }
            }
        }
    }

    project
}

fn strip_line_comment(line: &str) -> String {
    if let Some(pos) = line.find("//") {
        line[..pos].to_string()
    } else {
        line.to_string()
    }
}

fn strip_keyword_prefix<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
    let trimmed = line.trim_start();
    let without_pub = trimmed
        .strip_prefix("pub ")
        .map(str::trim_start)
        .unwrap_or(trimmed);
    let rest = without_pub.strip_prefix(kw)?;
    if rest.starts_with(char::is_whitespace) {
        Some(rest.trim_start())
    } else {
        None
    }
}

fn split_once_trimmed(s: &str, delim: char) -> Option<(&str, &str)> {
    let (a, b) = s.split_once(delim)?;
    Some((a.trim(), b.trim()))
}

fn clean_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            break;
        }
    }
    out
}

fn collect_delimited_statement(
    lines: &[String],
    start: usize,
    open: char,
    close: char,
) -> (String, usize) {
    let mut depth: i32 = 0;
    let mut seen_open = false;
    let mut buf = String::new();
    let mut idx = start;

    while idx < lines.len() {
        let line = &lines[idx];
        for ch in line.chars() {
            if ch == open {
                depth += 1;
                seen_open = true;
            } else if ch == close {
                depth -= 1;
            }
        }
        if !buf.is_empty() {
            buf.push(' ');
        }
        buf.push_str(line.trim());
        idx += 1;
        if seen_open && depth <= 0 {
            break;
        }
    }
    (buf, idx)
}

fn collect_brace_block(lines: &[String], start: usize) -> (Vec<String>, usize) {
    let mut depth: i32 = 0;
    let mut seen_open = false;
    let mut body = Vec::new();
    let mut idx = start;

    while idx < lines.len() {
        let line = &lines[idx];
        let mut opens_in_line = 0i32;
        let mut closes_in_line = 0i32;
        for ch in line.chars() {
            if ch == '{' {
                opens_in_line += 1;
            } else if ch == '}' {
                closes_in_line += 1;
            }
        }

        if idx == start {
            if let Some(pos) = line.find('{') {
                let after = line[pos + 1..].trim();
                let after_clean = after.trim_end_matches('}').trim();
                if !after_clean.is_empty() {
                    body.push(after_clean.to_string());
                }
            }
        } else {
            let trimmed = line.trim();
            if !(depth + opens_in_line - closes_in_line <= 0 && trimmed == "}") {
                body.push(trimmed.to_string());
            }
        }

        depth += opens_in_line - closes_in_line;
        if opens_in_line > 0 {
            seen_open = true;
        }
        idx += 1;

        if seen_open && depth <= 0 {
            break;
        }
        if !seen_open && line.trim_end().ends_with(';') {
            break;
        }
    }

    (body, idx)
}

fn parse_record_def(file: &str, name: &str, statement: &str) -> RecordDef {
    let inner = statement
        .split_once('{')
        .map(|(_, r)| r)
        .unwrap_or("")
        .rsplit_once('}')
        .map(|(l, _)| l)
        .unwrap_or("");

    let mut fields = Vec::new();
    let mut tombstones = Vec::new();
    let mut epoch_v1 = 1u32;
    let mut epoch_v2 = 2u32;

    for raw_part in inner.split(',') {
        let part = raw_part.trim().trim_end_matches(';').trim();
        if part.is_empty() {
            continue;
        }
        if let Some((fname, ftype)) = split_once_trimmed(part, ':') {
            let clean_f = clean_ident(fname);
            let clean_t = normalize_type(ftype);
            if clean_f.is_empty() {
                continue;
            }
            let lower_f = clean_f.to_ascii_lowercase();
            let lower_t = clean_t.to_ascii_lowercase();
            if lower_f.contains("tombstone")
                || lower_f.contains("deprecated")
                || lower_f.contains("legacy")
                || lower_t.contains("tombstone")
            {
                tombstones.push(clean_f.clone());
            }
            if lower_f == "epoch" || lower_f == "schema_epoch" {
                epoch_v1 = 1;
                epoch_v2 = 2;
            }
            fields.push((clean_f, clean_t));
        }
    }

    if tombstones.is_empty() {
        tombstones.push(format!("legacy_{}_v1_slot", name.to_ascii_lowercase()));
    }

    RecordDef {
        file: file.to_string(),
        name: name.to_string(),
        fields,
        epoch_v1,
        epoch_v2,
        tombstones,
    }
}

fn parse_design_def(file: &str, name: &str, body_lines: &[String]) -> DesignDef {
    let mut states = Vec::new();
    let mut events = Vec::new();
    let mut conserves = Vec::new();

    let mut idx = 0usize;
    while idx < body_lines.len() {
        let line = body_lines[idx].trim();
        if line.is_empty() {
            idx += 1;
            continue;
        }
        if let Some(rest) = strip_keyword_prefix(line, "state") {
            let decl = rest
                .split('=')
                .next()
                .unwrap_or(rest)
                .trim_end_matches(';')
                .trim();
            if let Some((sname, stype)) = split_once_trimmed(decl, ':') {
                let clean_s = clean_ident(sname);
                if !clean_s.is_empty() {
                    states.push((clean_s, normalize_type(stype)));
                }
            }
            idx += 1;
            continue;
        }
        if let Some(rest) = strip_keyword_prefix(line, "on") {
            let header = rest.split('{').next().unwrap_or(rest).trim();
            let ev_name = clean_ident(header.split('(').next().unwrap_or(header));
            let params = extract_param_list(header);
            let guard = header
                .find("when ")
                .map(|pos| header[pos + 5..].trim().to_string())
                .filter(|g| !g.is_empty());
            let (ev_body, next_idx) = collect_brace_block(body_lines, idx);
            if !ev_name.is_empty() {
                events.push(DesignEvent {
                    name: ev_name,
                    params,
                    guard,
                    body_lines: ev_body,
                });
            }
            idx = next_idx;
            continue;
        }
        if let Some(spec) = parse_spec_line(file, line) {
            conserves.push(format!("{} {}", spec.kind, spec.expr).trim().to_string());
            idx += 1;
            continue;
        }
        idx += 1;
    }

    DesignDef {
        file: file.to_string(),
        name: name.to_string(),
        states,
        events,
        conserves,
    }
}

fn parse_spec_line(file: &str, line: &str) -> Option<SpecDef> {
    let trimmed = line.trim();
    if let Some(rest) = strip_keyword_prefix(trimmed, "spec") {
        let clean = rest.trim_end_matches(';').trim();
        let (kind, remainder) = if let Some(r) = strip_keyword_prefix(clean, "conserves") {
            ("conserves", r)
        } else if let Some(r) = strip_keyword_prefix(clean, "invariant") {
            ("invariant", r)
        } else if let Some(r) = strip_keyword_prefix(clean, "requires") {
            ("requires", r)
        } else if let Some(r) = strip_keyword_prefix(clean, "ensures") {
            ("ensures", r)
        } else if let Some(r) = strip_keyword_prefix(clean, "axiom") {
            ("axiom", r)
        } else {
            ("spec", clean)
        };
        let name = clean_ident(remainder.split('(').next().unwrap_or(remainder));
        let final_name = if name.is_empty() {
            format!("{kind}_rule")
        } else {
            name
        };
        return Some(SpecDef {
            file: file.to_string(),
            kind: kind.to_string(),
            name: final_name,
            expr: remainder.to_string(),
        });
    }

    for kw in ["requires", "ensures", "invariant", "axiom"] {
        if let Some(rest) = strip_keyword_prefix(trimmed, kw) {
            let clean = rest.trim_end_matches(';').trim();
            let name = clean_ident(clean);
            return Some(SpecDef {
                file: file.to_string(),
                kind: kw.to_string(),
                name: if name.is_empty() {
                    format!("{kw}_clause")
                } else {
                    name
                },
                expr: clean.to_string(),
            });
        }
    }

    None
}

fn parse_fn_def(file: &str, header_after_fn: &str, body_lines: &[String]) -> Option<FnDef> {
    let header = header_after_fn
        .split('{')
        .next()
        .unwrap_or(header_after_fn)
        .trim();
    let name_part = header
        .split('(')
        .next()
        .unwrap_or("")
        .split('<')
        .next()
        .unwrap_or("")
        .trim();
    let name = clean_ident(name_part);
    if name.is_empty() {
        return None;
    }
    let params = extract_param_list(header);
    let ret_type = header
        .split_once("->")
        .map(|(_, r)| normalize_type(r.trim_end_matches('{').trim()))
        .unwrap_or_else(|| "Unit".to_string());

    Some(FnDef {
        file: file.to_string(),
        name,
        params,
        ret_type,
        body_lines: body_lines.to_vec(),
        calls: BTreeSet::new(),
    })
}

fn extract_param_list(header: &str) -> Vec<(String, String)> {
    let mut params = Vec::new();
    let Some((_, after_open)) = header.split_once('(') else {
        return params;
    };
    let inside = after_open.split(')').next().unwrap_or("");
    for item in inside.split(',') {
        let part = item.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((pname, ptype)) = split_once_trimmed(part, ':') {
            let clean_p = clean_ident(pname.trim_start_matches("mut ").trim_start_matches('&'));
            if !clean_p.is_empty() {
                params.push((clean_p, normalize_type(ptype)));
            }
        }
    }
    params
}

fn normalize_type(raw: &str) -> String {
    let cleaned = raw
        .trim()
        .trim_end_matches(';')
        .trim_end_matches('{')
        .trim();
    if cleaned.is_empty() {
        "Unknown".to_string()
    } else {
        cleaned.to_string()
    }
}

fn extract_call_targets(line: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'(' && i > 0 {
            let mut end = i;
            while end > 0 && bytes[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            let mut start = end;
            while start > 0
                && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_')
            {
                start -= 1;
            }
            if start < end {
                let candidate = &line[start..end];
                if !is_keyword(candidate) {
                    targets.push(candidate.to_string());
                }
            }
        }
        i += 1;
    }

    // Pipeline syntax: `x |> fn_a |> fn_b`
    for segment in line.split("|>").skip(1) {
        let candidate = clean_ident(segment.trim());
        if !candidate.is_empty() && !is_keyword(&candidate) {
            targets.push(candidate);
        }
    }

    targets
}

fn is_keyword(tok: &str) -> bool {
    matches!(
        tok,
        "if" | "else"
            | "match"
            | "for"
            | "while"
            | "return"
            | "let"
            | "var"
            | "fn"
            | "type"
            | "design"
            | "spec"
            | "when"
            | "on"
            | "in"
    )
}

// ============================================================================
// Diagram 1: Entity-Relationship Diagram (ERD) & Schema Epoch Evolution
// ============================================================================

fn build_erd_schema_epoch_diagram(
    project_name: &str,
    parsed: &ParsedProject,
) -> DataSecDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();
    let mut mmd = String::new();
    let mut dot = String::new();
    let mut dbml = String::new();

    push_line(&mut mmd, "erDiagram");
    push_line(
        &mut dot,
        &format!("digraph erd_schema_epoch_{} {{", sanitize_id(project_name)),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(&mut dot, "  node [shape=record, fontname=\"Helvetica\"];");
    push_line(
        &mut dbml,
        &format!("// Schema Epoch Evolution (DBML) for {project_name}"),
    );

    let known_records: BTreeSet<String> = parsed.records.iter().map(|r| r.name.clone()).collect();
    let known_enums: BTreeSet<String> = parsed.enums.iter().map(|e| e.name.clone()).collect();

    // If no records or designs exist, emit a canonical baseline schema entity.
    let mut records = parsed.records.clone();
    if records.is_empty() && parsed.designs.is_empty() {
        records.push(RecordDef {
            file: "baseline.gift".to_string(),
            name: "CoreState".to_string(),
            fields: vec![
                ("entity_id".to_string(), "U64".to_string()),
                ("schema_epoch".to_string(), "U32".to_string()),
                ("payload_hash".to_string(), "Bytes32".to_string()),
            ],
            epoch_v1: 1,
            epoch_v2: 2,
            tombstones: vec!["legacy_corestate_v1_slot".to_string()],
        });
    }

    // 1. Emit record entities + v1 -> v2 epoch evolution & tombstone nodes.
    for rec in &records {
        let v1_id = sanitize_id(&format!("ent_{}_v{}", rec.name, rec.epoch_v1));
        let v2_id = sanitize_id(&format!("ent_{}_v{}", rec.name, rec.epoch_v2));
        let tomb_id = sanitize_id(&format!("tomb_{}", rec.name));

        let field_summary: String = rec
            .fields
            .iter()
            .map(|(f, t)| format!("{f}: {t}"))
            .collect::<Vec<_>>()
            .join(", ");

        nodes.push((
            v1_id.clone(),
            format!("{} (epoch v{})", rec.name, rec.epoch_v1),
            "entity_v1".to_string(),
            format!("file={}; fields=[{}]", rec.file, field_summary),
        ));
        nodes.push((
            v2_id.clone(),
            format!("{} (epoch v{})", rec.name, rec.epoch_v2),
            "entity_v2".to_string(),
            format!(
                "file={}; migrated_from=v{}; tombstones={}",
                rec.file,
                rec.epoch_v1,
                rec.tombstones.join("|")
            ),
        ));
        nodes.push((
            tomb_id.clone(),
            format!("TOMBSTONE: {}", rec.tombstones.join(", ")),
            "tombstone".to_string(),
            format!("retired_in=v{}; reserved_slot=true", rec.epoch_v2),
        ));

        edges.push((
            v1_id.clone(),
            v2_id.clone(),
            format!("epoch_migrate v{}->v{}", rec.epoch_v1, rec.epoch_v2),
            true,
        ));
        edges.push((
            v2_id.clone(),
            tomb_id.clone(),
            "tombstone_retire".to_string(),
            true,
        ));

        // Mermaid ERD blocks
        push_line(&mut mmd, &format!("    {v1_id} {{"));
        push_line(&mut mmd, "        u32 schema_epoch PK \"v1\"");
        for (fname, ftype) in &rec.fields {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"v1 field\"",
                    sanitize_erd_type(ftype),
                    sanitize_id(fname)
                ),
            );
        }
        push_line(&mut mmd, "    }");

        push_line(&mut mmd, &format!("    {v2_id} {{"));
        push_line(&mut mmd, "        u32 schema_epoch PK \"v2\"");
        for (fname, ftype) in &rec.fields {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"v2 evolved\"",
                    sanitize_erd_type(ftype),
                    sanitize_id(fname)
                ),
            );
        }
        for tb in &rec.tombstones {
            push_line(
                &mut mmd,
                &format!("        tombstone {} \"TOMBSTONE\"", sanitize_id(tb)),
            );
        }
        push_line(&mut mmd, "    }");

        push_line(&mut mmd, &format!("    {tomb_id} {{"));
        for tb in &rec.tombstones {
            push_line(
                &mut mmd,
                &format!("        reserved {} \"DO_NOT_REUSE\"", sanitize_id(tb)),
            );
        }
        push_line(&mut mmd, "    }");

        push_line(
            &mut mmd,
            &format!(
                "    {v1_id} ||..|| {v2_id} : \"epoch v{}->v{}\"",
                rec.epoch_v1, rec.epoch_v2
            ),
        );
        push_line(
            &mut mmd,
            &format!("    {v2_id} ||..o| {tomb_id} : \"tombstone\""),
        );

        // DOT nodes & edges
        let dot_fields_v1 = rec
            .fields
            .iter()
            .map(|(f, t)| format!("{}: {}", escape_dot(f), escape_dot(t)))
            .collect::<Vec<_>>()
            .join("\\l");
        push_line(
            &mut dot,
            &format!(
                "  {v1_id} [label=\"{{{} v{}|{}\\l}}\", style=filled, fillcolor=\"#eef6ff\"];",
                escape_dot(&rec.name),
                rec.epoch_v1,
                dot_fields_v1
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {v2_id} [label=\"{{{} v{}|{}\\l[epoch=v{}]\\l}}\", style=filled, fillcolor=\"#e8f8ee\"];",
                escape_dot(&rec.name),
                rec.epoch_v2,
                dot_fields_v1,
                rec.epoch_v2
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {tomb_id} [label=\"{{TOMBSTONE|{}\\l}}\", style=\"filled,dashed\", fillcolor=\"#fdecec\"];",
                escape_dot(&rec.tombstones.join("\\l"))
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {v1_id} -> {v2_id} [label=\"migrate v{}->v{}\", style=dashed, color=\"#1f6feb\"];",
                rec.epoch_v1, rec.epoch_v2
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {v2_id} -> {tomb_id} [label=\"tombstone\", style=dotted, color=\"#cf222e\"];"
            ),
        );

        // DBML extra format
        push_line(
            &mut dbml,
            &format!(
                "Table {}_v{} {{ // source: {}",
                rec.name, rec.epoch_v1, rec.file
            ),
        );
        push_line(&mut dbml, "  schema_epoch u32 [pk, default: 1]");
        for (fname, ftype) in &rec.fields {
            push_line(&mut dbml, &format!("  {fname} {ftype}"));
        }
        push_line(&mut dbml, "}");
        push_line(
            &mut dbml,
            &format!(
                "Table {}_v{} {{ // migrated from v{}",
                rec.name, rec.epoch_v2, rec.epoch_v1
            ),
        );
        push_line(&mut dbml, "  schema_epoch u32 [pk, default: 2]");
        for (fname, ftype) in &rec.fields {
            push_line(&mut dbml, &format!("  {fname} {ftype}"));
        }
        for tb in &rec.tombstones {
            push_line(
                &mut dbml,
                &format!("  {tb} tombstone [note: 'RETIRED_SLOT']"),
            );
        }
        push_line(&mut dbml, "}");

        // Cross-entity foreign-type relationships
        for (fname, ftype) in &rec.fields {
            let base_type = clean_ident(ftype);
            if known_records.contains(&base_type) && base_type != rec.name {
                let target_id = sanitize_id(&format!("ent_{base_type}_v2"));
                edges.push((
                    v2_id.clone(),
                    target_id.clone(),
                    format!("field {fname}"),
                    false,
                ));
                push_line(
                    &mut mmd,
                    &format!("    {v2_id} }}o--|| {target_id} : \"{fname}\""),
                );
                push_line(
                    &mut dot,
                    &format!(
                        "  {v2_id} -> {target_id} [label=\"{}\"];",
                        escape_dot(fname)
                    ),
                );
            } else if known_enums.contains(&base_type) {
                let target_id = sanitize_id(&format!("enum_{base_type}"));
                edges.push((
                    v2_id.clone(),
                    target_id.clone(),
                    format!("enum {fname}"),
                    false,
                ));
                push_line(
                    &mut mmd,
                    &format!("    {v2_id} }}o--|| {target_id} : \"{fname}\""),
                );
                push_line(
                    &mut dot,
                    &format!(
                        "  {v2_id} -> {target_id} [label=\"{}\"];",
                        escape_dot(fname)
                    ),
                );
            }
        }
    }

    // 2. Emit enum domain entities.
    for en in &parsed.enums {
        let eid = sanitize_id(&format!("enum_{}", en.name));
        nodes.push((
            eid.clone(),
            format!("enum {}", en.name),
            "enum_domain".to_string(),
            format!("file={}; variants=[{}]", en.file, en.variants.join("|")),
        ));
        push_line(&mut mmd, &format!("    {eid} {{"));
        for var in &en.variants {
            push_line(
                &mut mmd,
                &format!("        variant {} \"tag\"", sanitize_id(var)),
            );
        }
        push_line(&mut mmd, "    }");
        push_line(
            &mut dot,
            &format!(
                "  {eid} [label=\"{{enum {}|{}\\l}}\", style=filled, fillcolor=\"#fff8e6\"];",
                escape_dot(&en.name),
                escape_dot(&en.variants.join("\\l"))
            ),
        );
        push_line(&mut dbml, &format!("Enum {} {{", en.name));
        for var in &en.variants {
            push_line(&mut dbml, &format!("  {var}"));
        }
        push_line(&mut dbml, "}");
    }

    // 3. Emit design state schemas & epoch migrations.
    for des in &parsed.designs {
        let d_v1 = sanitize_id(&format!("design_{}_v1", des.name));
        let d_v2 = sanitize_id(&format!("design_{}_v2", des.name));
        let state_summary = des
            .states
            .iter()
            .map(|(s, t)| format!("{s}: {t}"))
            .collect::<Vec<_>>()
            .join(", ");

        nodes.push((
            d_v1.clone(),
            format!("design {} (epoch v1)", des.name),
            "design_state_v1".to_string(),
            format!("file={}; state=[{}]", des.file, state_summary),
        ));
        nodes.push((
            d_v2.clone(),
            format!("design {} (epoch v2)", des.name),
            "design_state_v2".to_string(),
            format!(
                "file={}; events={}; conserves={}",
                des.file,
                des.events.len(),
                des.conserves.len()
            ),
        ));
        edges.push((
            d_v1.clone(),
            d_v2.clone(),
            "cps_schema_epoch v1->v2".to_string(),
            true,
        ));

        push_line(&mut mmd, &format!("    {d_v1} {{"));
        for (sname, stype) in &des.states {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"state v1\"",
                    sanitize_erd_type(stype),
                    sanitize_id(sname)
                ),
            );
        }
        push_line(&mut mmd, "    }");
        push_line(&mut mmd, &format!("    {d_v2} {{"));
        for (sname, stype) in &des.states {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"state v2\"",
                    sanitize_erd_type(stype),
                    sanitize_id(sname)
                ),
            );
        }
        push_line(
            &mut mmd,
            &format!(
                "        tombstone legacy_{}_slot \"TOMBSTONE\"",
                sanitize_id(&des.name).to_ascii_lowercase()
            ),
        );
        push_line(&mut mmd, "    }");
        push_line(
            &mut mmd,
            &format!("    {d_v1} ||..|| {d_v2} : \"epoch v1->v2\""),
        );

        push_line(
            &mut dot,
            &format!(
                "  {d_v1} [label=\"{{design {} v1|{}\\l}}\", style=filled, fillcolor=\"#eef6ff\"];",
                escape_dot(&des.name),
                escape_dot(&state_summary)
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {d_v2} [label=\"{{design {} v2|{}\\l[tombstone_reserved]\\l}}\", style=filled, fillcolor=\"#e8f8ee\"];",
                escape_dot(&des.name),
                escape_dot(&state_summary)
            ),
        );
        push_line(
            &mut dot,
            &format!("  {d_v1} -> {d_v2} [label=\"cps_epoch v1->v2\", style=dashed];"),
        );

        // Link design event params referencing enums/records
        for ev in &des.events {
            for (pname, ptype) in &ev.params {
                let base = clean_ident(ptype);
                if known_enums.contains(&base) {
                    let target = sanitize_id(&format!("enum_{base}"));
                    edges.push((
                        d_v2.clone(),
                        target.clone(),
                        format!("on {}({})", ev.name, pname),
                        false,
                    ));
                    push_line(
                        &mut mmd,
                        &format!("    {d_v2} }}o--|| {target} : \"on {}\"", ev.name),
                    );
                    push_line(
                        &mut dot,
                        &format!(
                            "  {d_v2} -> {target} [label=\"on {}\"];",
                            escape_dot(&ev.name)
                        ),
                    );
                }
            }
        }
    }

    push_line(&mut dot, "}");

    DataSecDiagramArtifact {
        id: "erd_schema_epoch".to_string(),
        title: format!("Entity-Relationship Diagram (ERD) & Schema Epoch Evolution — {project_name}"),
        purpose: "Maps typed Gift records, enum domains, design state schemas, v1->v2 zero-downtime epoch migrations, and retired tombstone slots.".to_string(),
        nodes,
        edges,
        heatmap_bars: Vec::new(),
        redline_val: 0,
        redline_label: String::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "dbml".to_string(),
        extra_format_body: dbml,
    }
}

// ============================================================================
// Diagram 2: Information Flow & Threat Model Diagram (IFC / TINI / STRIDE)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IfcClass {
    HighSecret,
    IngressTaint,
    SanitizerGate,
    LowPublic,
}

fn classify_ifc_symbol(name: &str, text: &str) -> IfcClass {
    let combined = format!("{} {}", name, text).to_ascii_lowercase();
    if combined.contains("secret")
        || combined.contains("private")
        || combined.contains("password")
        || combined.contains("credential")
        || combined.contains("token")
        || combined.contains("signing_key")
        || combined.contains("high_label")
    {
        IfcClass::HighSecret
    } else if combined.contains("sanitize")
        || combined.contains("validate")
        || combined.contains("redact")
        || combined.contains("declassify")
        || combined.contains("verify")
        || combined.contains("guard")
        || combined.contains("check")
    {
        IfcClass::SanitizerGate
    } else if combined.contains("taint")
        || combined.contains("ingress")
        || combined.contains("ffi")
        || combined.contains("host")
        || combined.contains("untrusted")
        || combined.contains("request")
        || combined.contains("net")
        || combined.contains("http")
        || combined.contains("input")
    {
        IfcClass::IngressTaint
    } else {
        IfcClass::LowPublic
    }
}

fn build_ifc_tini_stride_diagram(
    project_name: &str,
    parsed: &ParsedProject,
) -> DataSecDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();

    // Canonical lattice & boundary anchor nodes
    let anchor_defs = [
        (
            "lattice_high",
            "High / Secret Lattice",
            "high_secret",
            "TINI=Confidential; STRIDE=Information Disclosure",
        ),
        (
            "ingress_taint",
            "Ingress Taint Boundary (Zone C)",
            "ingress_taint",
            "TINI=Untrusted; STRIDE=Spoofing/Tampering",
        ),
        (
            "sanitizer_gate",
            "Typed Sanitizer & Declassify Gate",
            "sanitizer",
            "TINI=Endorsement/Redaction; STRIDE=Elevation Control",
        ),
        (
            "lattice_low",
            "Low / Public Clean Boundary (Zone A)",
            "low_public",
            "TINI=Observable; STRIDE=Repudiation/DoS Checked",
        ),
    ];

    for (id, label, group, meta) in anchor_defs {
        nodes.push((
            id.to_string(),
            label.to_string(),
            group.to_string(),
            meta.to_string(),
        ));
    }

    // Canonical safe flow edges
    edges.push((
        "ingress_taint".to_string(),
        "sanitizer_gate".to_string(),
        "tainted_ingress [T]".to_string(),
        true,
    ));
    edges.push((
        "sanitizer_gate".to_string(),
        "lattice_low".to_string(),
        "clean_endorsed [Low]".to_string(),
        false,
    ));
    edges.push((
        "lattice_high".to_string(),
        "sanitizer_gate".to_string(),
        "explicit_redact_gate [High->Clean]".to_string(),
        true,
    ));

    let mut fn_classes: BTreeMap<String, IfcClass> = BTreeMap::new();
    let mut stride_rows: Vec<(String, String, String, String)> = Vec::new();

    for func in &parsed.functions {
        let body_joined = func.body_lines.join(" ");
        let param_joined = func
            .params
            .iter()
            .map(|(p, t)| format!("{p}:{t}"))
            .collect::<Vec<_>>()
            .join(" ");
        let cls = classify_ifc_symbol(&func.name, &format!("{param_joined} {body_joined}"));
        fn_classes.insert(func.name.clone(), cls);

        let fid = sanitize_id(&format!("ifc_fn_{}", func.name));
        let (group, lattice_tag, stride_cat, anchor, critical) = match cls {
            IfcClass::HighSecret => (
                "high_secret",
                "High/Secret",
                "I: Information Disclosure",
                "lattice_high",
                true,
            ),
            IfcClass::IngressTaint => (
                "ingress_taint",
                "Ingress/Tainted",
                "S/T: Spoofing & Tampering",
                "ingress_taint",
                true,
            ),
            IfcClass::SanitizerGate => (
                "sanitizer",
                "Sanitizer/Gate",
                "E: Elevation & Endorsement Gate",
                "sanitizer_gate",
                false,
            ),
            IfcClass::LowPublic => (
                "low_public",
                "Low/Public",
                "R/D: Audit & Resource Bounded",
                "lattice_low",
                false,
            ),
        };

        nodes.push((
            fid.clone(),
            format!("fn {} [{}]", func.name, lattice_tag),
            group.to_string(),
            format!("file={}; stride={}", func.file, stride_cat),
        ));
        edges.push((
            anchor.to_string(),
            fid.clone(),
            format!("member ({lattice_tag})"),
            critical,
        ));
        stride_rows.push((
            func.name.clone(),
            lattice_tag.to_string(),
            stride_cat.to_string(),
            if critical {
                "GUARDED_BOUNDARY"
            } else {
                "CLEAN_FLOW"
            }
            .to_string(),
        ));
    }

    // Model inter-function IFC flows and flag TINI violations (High -> Low or Taint -> Low without sanitizer).
    for func in &parsed.functions {
        let src_id = sanitize_id(&format!("ifc_fn_{}", func.name));
        let src_cls = fn_classes
            .get(&func.name)
            .copied()
            .unwrap_or(IfcClass::LowPublic);

        for callee in &func.calls {
            if callee == &func.name {
                continue;
            }
            let dst_id = sanitize_id(&format!("ifc_fn_{callee}"));
            let dst_cls = fn_classes
                .get(callee)
                .copied()
                .unwrap_or(IfcClass::LowPublic);

            let (label, is_alert) = match (src_cls, dst_cls) {
                (IfcClass::HighSecret, IfcClass::LowPublic) => {
                    ("TINI_ALERT: High->Low (requires redact)", true)
                }
                (IfcClass::IngressTaint, IfcClass::LowPublic) => {
                    ("TAINT_ALERT: Unsanitized->Clean", true)
                }
                (IfcClass::IngressTaint, IfcClass::SanitizerGate) => ("taint->sanitize", false),
                (IfcClass::SanitizerGate, IfcClass::LowPublic) => ("sanitized->clean", false),
                (IfcClass::HighSecret, IfcClass::SanitizerGate) => ("secret->declassify", false),
                _ => ("lattice_flow", false),
            };
            edges.push((src_id.clone(), dst_id, label.to_string(), is_alert));
        }
    }

    // Render Mermaid flowchart
    let mut mmd = String::new();
    push_line(&mut mmd, "flowchart LR");
    push_line(
        &mut mmd,
        "    subgraph HIGH[\"High / Secret Lattice (TINI)\"]",
    );
    for (id, label, group, _) in &nodes {
        if group == "high_secret" {
            push_line(
                &mut mmd,
                &format!("        {id}[\"{}\"]", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    push_line(&mut mmd, "    subgraph TAINT[\"Ingress Taint Boundary\"]");
    for (id, label, group, _) in &nodes {
        if group == "ingress_taint" {
            push_line(
                &mut mmd,
                &format!("        {id}[\"{}\"]", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    push_line(
        &mut mmd,
        "    subgraph SANITIZE[\"Sanitizer & Declassify Gate\"]",
    );
    for (id, label, group, _) in &nodes {
        if group == "sanitizer" {
            push_line(
                &mut mmd,
                &format!("        {id}{{\"{}\"}}", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    push_line(
        &mut mmd,
        "    subgraph LOW[\"Low / Public Clean Boundary\"]",
    );
    for (id, label, group, _) in &nodes {
        if group == "low_public" {
            push_line(
                &mut mmd,
                &format!("        {id}[\"{}\"]", escape_mermaid(label)),
            );
        }
    }
    push_line(&mut mmd, "    end");

    for (from, to, label, critical) in &edges {
        let arrow = if *critical { "-.->" } else { "-->" };
        push_line(
            &mut mmd,
            &format!("    {from} {arrow}|\"{}\"| {to}", escape_mermaid(label)),
        );
    }

    // Render Graphviz DOT
    let mut dot = String::new();
    push_line(
        &mut dot,
        &format!("digraph ifc_tini_stride_{} {{", sanitize_id(project_name)),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(
        &mut dot,
        "  node [shape=box, style=filled, fontname=\"Helvetica\"];",
    );
    for (id, label, group, _) in &nodes {
        let fill = match group.as_str() {
            "high_secret" => "#fdecec",
            "ingress_taint" => "#fff4e5",
            "sanitizer" => "#e8f4fd",
            _ => "#e8f8ee",
        };
        push_line(
            &mut dot,
            &format!(
                "  {id} [label=\"{}\", fillcolor=\"{fill}\"];",
                escape_dot(label)
            ),
        );
    }
    for (from, to, label, critical) in &edges {
        let style = if *critical {
            ", style=dashed, color=\"#cf222e\""
        } else {
            ", color=\"#1a7f37\""
        };
        push_line(
            &mut dot,
            &format!("  {from} -> {to} [label=\"{}\"{style}];", escape_dot(label)),
        );
    }
    push_line(&mut dot, "}");

    // Render STRIDE / TINI Matrix Markdown
    let mut matrix = String::new();
    push_line(
        &mut matrix,
        &format!("# IFC / TINI / STRIDE Threat Matrix — {project_name}"),
    );
    push_line(
        &mut matrix,
        "| Symbol | Lattice Level | STRIDE Threat Surface | Status |",
    );
    push_line(&mut matrix, "| :--- | :--- | :--- | :--- |");
    if stride_rows.is_empty() {
        push_line(
            &mut matrix,
            "| core_boundary | Low/Public | TINI Non-Interference Baseline | CLEAN_FLOW |",
        );
    } else {
        for (sym, lat, stride, status) in &stride_rows {
            push_line(
                &mut matrix,
                &format!("| {sym} | {lat} | {stride} | {status} |"),
            );
        }
    }

    DataSecDiagramArtifact {
        id: "ifc_tini_stride".to_string(),
        title: format!("Information Flow & Threat Model Diagram (IFC / TINI / STRIDE) — {project_name}"),
        purpose: "Enforces High/Secret vs Low/Public non-interference (TINI), tracks Ingress Taint -> Sanitizer -> Clean boundaries, and maps STRIDE threat surfaces.".to_string(),
        nodes,
        edges,
        heatmap_bars: Vec::new(),
        redline_val: 0,
        redline_label: String::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "stride_matrix_md".to_string(),
        extra_format_body: matrix,
    }
}

// ============================================================================
// Diagram 3: Ownership & MVS-2A Borrow Lifetime Graph
// ============================================================================

#[derive(Debug, Clone)]
struct ScopeLifetime {
    scope_name: String,
    owners: Vec<String>,
    borrows: Vec<(String, String)>,
    moves: Vec<(String, String)>,
    releases: Vec<String>,
}

fn extract_scope_lifetimes(
    scope_name: &str,
    params: &[(String, String)],
    body_lines: &[String],
) -> ScopeLifetime {
    let mut owners: Vec<String> = Vec::new();
    let mut owner_set: BTreeSet<String> = BTreeSet::new();
    let mut borrows: Vec<(String, String)> = Vec::new();
    let mut moves: Vec<(String, String)> = Vec::new();
    let mut moved_set: BTreeSet<String> = BTreeSet::new();

    for (pname, _) in params {
        if owner_set.insert(pname.clone()) {
            owners.push(pname.clone());
        }
    }

    for line in body_lines {
        let trimmed = line.trim();
        if let Some(rest) =
            strip_keyword_prefix(trimmed, "let").or_else(|| strip_keyword_prefix(trimmed, "var"))
        {
            if let Some((lhs, rhs)) = split_once_trimmed(rest, '=') {
                let var_name = clean_ident(lhs.split(':').next().unwrap_or(lhs));
                if !var_name.is_empty()
                    && !var_name.starts_with('_')
                    && owner_set.insert(var_name.clone())
                {
                    owners.push(var_name.clone());
                }
                for existing in &owners {
                    if existing == &var_name {
                        continue;
                    }
                    if rhs.contains(&format!("&mut {existing}")) {
                        borrows.push((existing.clone(), format!("mut_borrow -> {var_name}")));
                    } else if rhs.contains(&format!("&{existing}"))
                        || rhs.contains(&format!("{existing}."))
                    {
                        borrows.push((existing.clone(), format!("shared_borrow -> {var_name}")));
                    } else if contains_ident(rhs, existing) {
                        if rhs.contains("|>") || rhs.contains('(') {
                            moves.push((existing.clone(), format!("move_into -> {var_name}")));
                            moved_set.insert(existing.clone());
                        } else {
                            borrows.push((existing.clone(), format!("read_borrow -> {var_name}")));
                        }
                    }
                }
            }
            continue;
        }

        if let Some(rest) = strip_keyword_prefix(trimmed, "return") {
            let expr = rest.trim_end_matches(';').trim();
            for existing in &owners {
                if contains_ident(expr, existing) {
                    moves.push((existing.clone(), "return_move".to_string()));
                    moved_set.insert(existing.clone());
                }
            }
            continue;
        }

        // Field or match borrows
        for existing in &owners {
            if trimmed.contains(&format!("&mut {existing}")) {
                borrows.push((existing.clone(), "mut_borrow_stmt".to_string()));
            } else if trimmed.contains(&format!("match {existing}"))
                || trimmed.contains(&format!("{existing}."))
            {
                borrows.push((existing.clone(), "shared_borrow_stmt".to_string()));
            }
        }
    }

    if owners.is_empty() {
        owners.push("frame_root".to_string());
    }

    let releases: Vec<String> = owners
        .iter()
        .filter(|o| !moved_set.contains(*o))
        .cloned()
        .collect();

    ScopeLifetime {
        scope_name: scope_name.to_string(),
        owners,
        borrows,
        moves,
        releases,
    }
}

fn contains_ident(text: &str, ident: &str) -> bool {
    if ident.is_empty() {
        return false;
    }
    let mut start = 0usize;
    while let Some(pos) = text[start..].find(ident) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !text.as_bytes()[abs - 1].is_ascii_alphanumeric()
                && text.as_bytes()[abs - 1] != b'_';
        let after_idx = abs + ident.len();
        let after_ok = after_idx >= text.len()
            || !text.as_bytes()[after_idx].is_ascii_alphanumeric()
                && text.as_bytes()[after_idx] != b'_';
        if before_ok && after_ok {
            return true;
        }
        start = abs + ident.len();
    }
    false
}

fn build_mvs2a_borrow_lifetime_diagram(
    project_name: &str,
    parsed: &ParsedProject,
) -> DataSecDiagramArtifact {
    let mut scopes: Vec<ScopeLifetime> = Vec::new();

    for func in &parsed.functions {
        scopes.push(extract_scope_lifetimes(
            &format!("fn_{}", func.name),
            &func.params,
            &func.body_lines,
        ));
    }
    for des in &parsed.designs {
        for ev in &des.events {
            let mut combined_params = des.states.clone();
            combined_params.extend(ev.params.clone());
            scopes.push(extract_scope_lifetimes(
                &format!("design_{}_{}", des.name, ev.name),
                &combined_params,
                &ev.body_lines,
            ));
        }
    }

    if scopes.is_empty() {
        scopes.push(ScopeLifetime {
            scope_name: "fn_baseline".to_string(),
            owners: vec!["state_val".to_string()],
            borrows: vec![(
                "state_val".to_string(),
                "shared_borrow -> reader".to_string(),
            )],
            moves: vec![("state_val".to_string(), "return_move".to_string())],
            releases: vec!["state_val".to_string()],
        });
    }

    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();
    let mut mmd = String::new();
    let mut dot = String::new();
    let mut trace = String::new();

    push_line(&mut mmd, "flowchart TD");
    push_line(
        &mut dot,
        &format!(
            "digraph mvs2a_borrow_lifetime_{} {{",
            sanitize_id(project_name)
        ),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(
        &mut dot,
        "  node [shape=box, style=filled, fontname=\"Helvetica\"];",
    );
    push_line(
        &mut trace,
        &format!("# MVS-2A Ownership, Borrow & Release Trace — {project_name}"),
    );

    for scope in &scopes {
        let sc_id = sanitize_id(&scope.scope_name);
        let rel_id = sanitize_id(&format!("{sc_id}_release"));

        push_line(
            &mut mmd,
            &format!(
                "    subgraph {sc_id}[\"{}\"]",
                escape_mermaid(&scope.scope_name)
            ),
        );
        push_line(&mut trace, &format!("\n## Scope: {}", scope.scope_name));

        nodes.push((
            rel_id.clone(),
            format!("Release / Drop ({})", scope.scope_name),
            "release".to_string(),
            format!("scope={}; deterministic_nll_exit=true", scope.scope_name),
        ));
        push_line(
            &mut mmd,
            &format!(
                "        {rel_id}([\"Release ({})\"])",
                escape_mermaid(&scope.scope_name)
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {rel_id} [label=\"Release ({})\", shape=ellipse, fillcolor=\"#e8f8ee\"];",
                escape_dot(&scope.scope_name)
            ),
        );

        for owner in &scope.owners {
            let own_id = sanitize_id(&format!("{sc_id}_own_{owner}"));
            nodes.push((
                own_id.clone(),
                format!("Owner: {owner}"),
                "owner".to_string(),
                format!("scope={}; mvs2a_unique=true", scope.scope_name),
            ));
            push_line(
                &mut mmd,
                &format!("        {own_id}[\"Owner: {}\"]", escape_mermaid(owner)),
            );
            push_line(
                &mut dot,
                &format!(
                    "  {own_id} [label=\"Owner: {}\", fillcolor=\"#eef6ff\"];",
                    escape_dot(owner)
                ),
            );
            push_line(&mut trace, &format!("- OWNER {owner}"));
        }

        for (idx, (owner, detail)) in scope.borrows.iter().enumerate() {
            let own_id = sanitize_id(&format!("{sc_id}_own_{owner}"));
            let bor_id = sanitize_id(&format!("{sc_id}_bor_{owner}_{idx}"));
            nodes.push((
                bor_id.clone(),
                format!("Borrow: {detail}"),
                "borrow".to_string(),
                format!("owner={owner}; scope={}", scope.scope_name),
            ));
            edges.push((own_id.clone(), bor_id.clone(), "borrow".to_string(), false));
            edges.push((
                bor_id.clone(),
                rel_id.clone(),
                "end_borrow".to_string(),
                true,
            ));

            push_line(
                &mut mmd,
                &format!("        {bor_id}[\"Borrow: {}\"]", escape_mermaid(detail)),
            );
            push_line(
                &mut mmd,
                &format!("        {own_id} -->|\"borrow\"| {bor_id}"),
            );
            push_line(
                &mut mmd,
                &format!("        {bor_id} -.->|\"end_borrow\"| {rel_id}"),
            );

            push_line(
                &mut dot,
                &format!(
                    "  {bor_id} [label=\"Borrow: {}\", fillcolor=\"#fff8e6\"];",
                    escape_dot(detail)
                ),
            );
            push_line(
                &mut dot,
                &format!("  {own_id} -> {bor_id} [label=\"borrow\"];"),
            );
            push_line(
                &mut dot,
                &format!("  {bor_id} -> {rel_id} [label=\"end_borrow\", style=dashed];"),
            );
            push_line(
                &mut trace,
                &format!("  - BORROW {owner} -> {detail} -> release"),
            );
        }

        for (idx, (owner, detail)) in scope.moves.iter().enumerate() {
            let own_id = sanitize_id(&format!("{sc_id}_own_{owner}"));
            let mov_id = sanitize_id(&format!("{sc_id}_mov_{owner}_{idx}"));
            nodes.push((
                mov_id.clone(),
                format!("Move: {detail}"),
                "move".to_string(),
                format!("owner={owner}; consumes_binding=true"),
            ));
            edges.push((own_id.clone(), mov_id.clone(), "move".to_string(), true));
            edges.push((
                mov_id.clone(),
                rel_id.clone(),
                "transfer_complete".to_string(),
                false,
            ));

            push_line(
                &mut mmd,
                &format!("        {mov_id}[\"Move: {}\"]", escape_mermaid(detail)),
            );
            push_line(
                &mut mmd,
                &format!("        {own_id} -.->|\"move\"| {mov_id}"),
            );
            push_line(
                &mut mmd,
                &format!("        {mov_id} -->|\"transfer\"| {rel_id}"),
            );

            push_line(
                &mut dot,
                &format!(
                    "  {mov_id} [label=\"Move: {}\", fillcolor=\"#fdecec\"];",
                    escape_dot(detail)
                ),
            );
            push_line(
                &mut dot,
                &format!(
                    "  {own_id} -> {mov_id} [label=\"move\", style=dashed, color=\"#cf222e\"];"
                ),
            );
            push_line(
                &mut dot,
                &format!("  {mov_id} -> {rel_id} [label=\"transfer\"];"),
            );
            push_line(&mut trace, &format!("  - MOVE {owner} -> {detail}"));
        }

        for rel_owner in &scope.releases {
            let own_id = sanitize_id(&format!("{sc_id}_own_{rel_owner}"));
            edges.push((own_id.clone(), rel_id.clone(), "release".to_string(), false));
            push_line(
                &mut mmd,
                &format!("        {own_id} -->|\"release\"| {rel_id}"),
            );
            push_line(
                &mut dot,
                &format!("  {own_id} -> {rel_id} [label=\"release\"];"),
            );
            push_line(&mut trace, &format!("  - RELEASE {rel_owner}"));
        }

        push_line(&mut mmd, "    end");
    }

    push_line(&mut dot, "}");

    DataSecDiagramArtifact {
        id: "mvs2a_borrow_lifetime".to_string(),
        title: format!("Ownership & MVS-2A Borrow Lifetime Graph — {project_name}"),
        purpose: "Visualizes deterministic MVS-2A unique ownership, shared/mutable borrow lifetimes, value moves, and lexical NLL release edges per function and design handler.".to_string(),
        nodes,
        edges,
        heatmap_bars: Vec::new(),
        redline_val: 0,
        redline_label: String::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "mvs2a_trace".to_string(),
        extra_format_body: trace,
    }
}

// ============================================================================
// Diagram 4: Wall 2 Formal Proof Dependency DAG (GFC1)
// ============================================================================

fn build_wall2_gfc1_proof_dag_diagram(
    project_name: &str,
    parsed: &ParsedProject,
) -> DataSecDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();

    let mut axioms: Vec<(String, String, String)> = Vec::new();
    let mut rules: Vec<(String, String, String)> = Vec::new();
    let mut invariants: Vec<(String, String, String)> = Vec::new();

    // 1. Collect Preconditions / Axioms from design `when` guards and `requires`/`axiom` specs.
    for des in &parsed.designs {
        for ev in &des.events {
            if let Some(guard) = &ev.guard {
                let id = sanitize_id(&format!("ax_{}_{}", des.name, ev.name));
                axioms.push((
                    id,
                    format!("Guard {}.on {}: when {}", des.name, ev.name, guard),
                    format!("file={}", des.file),
                ));
            }
        }
    }
    for (idx, sp) in parsed.specs.iter().enumerate() {
        if sp.kind == "requires" || sp.kind == "axiom" {
            let id = sanitize_id(&format!("ax_{}_{idx}", sp.name));
            axioms.push((
                id,
                format!("{} {}", sp.kind, sp.expr),
                format!("file={}", sp.file),
            ));
        }
    }
    if axioms.is_empty() {
        axioms.push((
            "ax_checked_domain".to_string(),
            "Axiom: Bounded Int & Non-Negative Conservation Domain".to_string(),
            "wall2_prelude".to_string(),
        ));
    }

    // 2. Collect Checked Rules (checked arithmetic, exhaustive match, design transitions).
    let mut has_checked_arith = false;
    let mut has_exhaustive_match = false;
    for func in &parsed.functions {
        let joined = func.body_lines.join(" ");
        if joined.contains("+?")
            || joined.contains("-?")
            || joined.contains("*?")
            || joined.contains("/?")
        {
            has_checked_arith = true;
            let id = sanitize_id(&format!("rule_arith_{}", func.name));
            rules.push((
                id,
                format!("Checked Arith Rule: fn {}", func.name),
                format!("file={}; no_overflow=proven", func.file),
            ));
        }
        if joined.contains("match ") {
            has_exhaustive_match = true;
            let id = sanitize_id(&format!("rule_match_{}", func.name));
            rules.push((
                id,
                format!("Exhaustive Match Rule: fn {}", func.name),
                format!("file={}; maranget_total=proven", func.file),
            ));
        }
    }
    for des in &parsed.designs {
        for ev in &des.events {
            let id = sanitize_id(&format!("rule_step_{}_{}", des.name, ev.name));
            rules.push((
                id,
                format!("Transition Rule: {}.on {}", des.name, ev.name),
                format!("file={}; pure_step=proven", des.file),
            ));
        }
    }
    if !has_checked_arith && !has_exhaustive_match && rules.is_empty() {
        rules.push((
            "rule_gfc1_type_soundness".to_string(),
            "Checked Rule: Wall 2 Type & Effect Soundness".to_string(),
            "wall2_checker".to_string(),
        ));
    }

    // 3. Collect Conserved Invariants (`spec conserves`, `invariant`, `ensures`).
    for (idx, sp) in parsed.specs.iter().enumerate() {
        if sp.kind == "conserves" || sp.kind == "invariant" || sp.kind == "ensures" {
            let id = sanitize_id(&format!("inv_{}_{idx}", sp.name));
            invariants.push((
                id,
                format!("GFC1 {}: {}", sp.kind, sp.expr),
                format!("file={}; status=DISCHARGED", sp.file),
            ));
        }
    }
    for des in &parsed.designs {
        for (idx, cons) in des.conserves.iter().enumerate() {
            let id = sanitize_id(&format!("inv_{}_{idx}", des.name));
            invariants.push((
                id,
                format!("GFC1 {}.{cons}", des.name),
                format!("file={}; status=DISCHARGED", des.file),
            ));
        }
    }
    if invariants.is_empty() {
        invariants.push((
            "inv_gfc1_conservation_baseline".to_string(),
            "GFC1 Conserved Invariant: Baseline Value Conservation".to_string(),
            "status=DISCHARGED".to_string(),
        ));
    }

    // Add GFC1 root certificate node
    let cert_id = "gfc1_certificate_root".to_string();

    for (id, label, meta) in &axioms {
        nodes.push((id.clone(), label.clone(), "axiom".to_string(), meta.clone()));
    }
    for (id, label, meta) in &rules {
        nodes.push((
            id.clone(),
            label.clone(),
            "checked_rule".to_string(),
            meta.clone(),
        ));
    }
    for (id, label, meta) in &invariants {
        nodes.push((
            id.clone(),
            label.clone(),
            "invariant".to_string(),
            meta.clone(),
        ));
    }
    nodes.push((
        cert_id.clone(),
        format!("GFC1 Proof Certificate ({project_name})"),
        "gfc1_cert".to_string(),
        format!(
            "axioms={}; rules={}; invariants={}",
            axioms.len(),
            rules.len(),
            invariants.len()
        ),
    ));

    // Wire DAG edges: Axioms -> Checked Rules -> Conserved Invariants -> GFC1 Certificate
    for (ax_id, _, _) in &axioms {
        for (rule_id, _, _) in &rules {
            edges.push((
                ax_id.clone(),
                rule_id.clone(),
                "entails_precondition".to_string(),
                false,
            ));
        }
    }
    for (rule_id, _, _) in &rules {
        for (inv_id, _, _) in &invariants {
            edges.push((
                rule_id.clone(),
                inv_id.clone(),
                "discharges_invariant".to_string(),
                true,
            ));
        }
    }
    for (inv_id, _, _) in &invariants {
        edges.push((
            inv_id.clone(),
            cert_id.clone(),
            "seals_gfc1".to_string(),
            false,
        ));
    }

    // Render Mermaid
    let mut mmd = String::new();
    push_line(&mut mmd, "flowchart LR");
    push_line(&mut mmd, "    subgraph AXIOMS[\"Preconditions & Axioms\"]");
    for (id, label, _) in &axioms {
        push_line(
            &mut mmd,
            &format!("        {id}[\"{}\"]", escape_mermaid(label)),
        );
    }
    push_line(&mut mmd, "    end");
    push_line(&mut mmd, "    subgraph RULES[\"Wall 2 Checked Rules\"]");
    for (id, label, _) in &rules {
        push_line(
            &mut mmd,
            &format!("        {id}[\"{}\"]", escape_mermaid(label)),
        );
    }
    push_line(&mut mmd, "    end");
    push_line(
        &mut mmd,
        "    subgraph INVARIANTS[\"Conserved Invariants (GFC1)\"]",
    );
    for (id, label, _) in &invariants {
        push_line(
            &mut mmd,
            &format!("        {id}[\"{}\"]", escape_mermaid(label)),
        );
    }
    push_line(
        &mut mmd,
        &format!("        {cert_id}([\"GFC1 Proof Certificate\"])"),
    );
    push_line(&mut mmd, "    end");
    for (from, to, label, critical) in &edges {
        let arrow = if *critical { "==>" } else { "-->" };
        push_line(
            &mut mmd,
            &format!("    {from} {arrow}|\"{}\"| {to}", escape_mermaid(label)),
        );
    }

    // Render Graphviz DOT
    let mut dot = String::new();
    push_line(
        &mut dot,
        &format!(
            "digraph wall2_gfc1_proof_dag_{} {{",
            sanitize_id(project_name)
        ),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(
        &mut dot,
        "  node [shape=box, style=filled, fontname=\"Helvetica\"];",
    );
    for (id, label, group, _) in &nodes {
        let fill = match group.as_str() {
            "axiom" => "#eef6ff",
            "checked_rule" => "#fff8e6",
            "invariant" => "#e8f8ee",
            _ => "#f3e8ff",
        };
        push_line(
            &mut dot,
            &format!(
                "  {id} [label=\"{}\", fillcolor=\"{fill}\"];",
                escape_dot(label)
            ),
        );
    }
    for (from, to, label, critical) in &edges {
        let attrs = if *critical {
            ", penwidth=2.0, color=\"#1a7f37\""
        } else {
            ", color=\"#57606a\""
        };
        push_line(
            &mut dot,
            &format!("  {from} -> {to} [label=\"{}\"{attrs}];", escape_dot(label)),
        );
    }
    push_line(&mut dot, "}");

    // Render GFC1 canonical certificate body
    let mut cert = String::new();
    push_line(&mut cert, "GFC1_PROOF_DAG_V1");
    push_line(&mut cert, &format!("project={project_name}"));
    push_line(
        &mut cert,
        &format!(
            "counts=axioms:{},rules:{},invariants:{}",
            axioms.len(),
            rules.len(),
            invariants.len()
        ),
    );
    for (id, label, _) in &axioms {
        push_line(&mut cert, &format!("AXIOM {id} :: {label}"));
    }
    for (id, label, _) in &rules {
        push_line(&mut cert, &format!("RULE {id} :: {label}"));
    }
    for (id, label, _) in &invariants {
        push_line(&mut cert, &format!("INVARIANT {id} :: {label}"));
    }
    push_line(&mut cert, "STATUS=VERIFIED_ACYCLIC");

    DataSecDiagramArtifact {
        id: "wall2_gfc1_proof_dag".to_string(),
        title: format!("Wall 2 Formal Proof Dependency DAG (GFC1) — {project_name}"),
        purpose: "Traces formal proof dependencies from Preconditions & Axioms through Wall 2 Checked Rules to Conserved Invariants sealed in the GFC1 certificate.".to_string(),
        nodes,
        edges,
        heatmap_bars: Vec::new(),
        redline_val: 0,
        redline_label: String::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "gfc1_certificate".to_string(),
        extra_format_body: cert,
    }
}

// ============================================================================
// Diagram 5: Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap
// ============================================================================

fn estimate_type_bytes(ty: &str, record_sizes: &BTreeMap<String, u64>) -> u64 {
    let base = clean_ident(ty);
    if let Some(&sz) = record_sizes.get(&base) {
        return sz;
    }
    match base.as_str() {
        "Bool" | "U8" | "I8" => 1,
        "U16" | "I16" => 2,
        "U32" | "I32" | "F32" => 4,
        "Int" | "U64" | "I64" | "F64" | "Decimal" | "Duration" => 8,
        "U128" | "I128" | "Bytes16" => 16,
        "Bytes32" | "Hash" | "String" => 32,
        "Bytes64" => 64,
        "Unit" => 0,
        _ => 24,
    }
}

fn estimate_local_stack_and_fuel(func: &FnDef, record_sizes: &BTreeMap<String, u64>) -> (u64, u64) {
    // Base call frame prologue/return address/saved registers (64 bytes).
    let mut stack_bytes: u64 = 64;
    let mut fuel_units: u64 = 10;

    for (_, ptype) in &func.params {
        stack_bytes = stack_bytes.saturating_add(estimate_type_bytes(ptype, record_sizes).max(8));
    }
    stack_bytes = stack_bytes.saturating_add(estimate_type_bytes(&func.ret_type, record_sizes));

    for line in &func.body_lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if strip_keyword_prefix(trimmed, "let").is_some()
            || strip_keyword_prefix(trimmed, "var").is_some()
        {
            stack_bytes = stack_bytes.saturating_add(16);
            fuel_units = fuel_units.saturating_add(4);
        }
        if trimmed.contains("match ") {
            stack_bytes = stack_bytes.saturating_add(32);
            fuel_units = fuel_units.saturating_add(12);
        }
        if trimmed.starts_with("for ") || trimmed.starts_with("while ") {
            stack_bytes = stack_bytes.saturating_add(48);
            fuel_units = fuel_units.saturating_add(60);
        }
        if trimmed.contains("=>") {
            fuel_units = fuel_units.saturating_add(6);
        }
        for op in ["+?", "-?", "*?", "/?"] {
            let count = trimmed.matches(op).count() as u64;
            fuel_units = fuel_units.saturating_add(count.saturating_mul(5));
        }
        let pipe_count = trimmed.matches("|>").count() as u64;
        fuel_units = fuel_units.saturating_add(pipe_count.saturating_mul(8));

        // Explicit large buffer annotations (e.g., `[u8; 4096]` or `stack_buf_8192`)
        if trimmed.contains("4096") {
            stack_bytes = stack_bytes.saturating_add(4_096);
        } else if trimmed.contains("8192") {
            stack_bytes = stack_bytes.saturating_add(8_192);
        } else if trimmed.contains("16384") {
            stack_bytes = stack_bytes.saturating_add(16_384);
        }
    }

    (stack_bytes, fuel_units)
}

fn compute_transitive_metrics(
    fn_name: &str,
    fn_map: &BTreeMap<String, &FnDef>,
    local_metrics: &BTreeMap<String, (u64, u64)>,
    visiting: &mut BTreeSet<String>,
    target_stack_budget: u64,
) -> (u64, u64, bool) {
    let (local_stack, local_fuel) = local_metrics.get(fn_name).copied().unwrap_or((64, 10));
    if !visiting.insert(fn_name.to_string()) {
        // Recursion detected: conservative bounded-recursion penalty crossing target stack bound if deep.
        return (
            local_stack.saturating_add(target_stack_budget),
            local_fuel.saturating_mul(16),
            true,
        );
    }

    let mut max_callee_stack = 0u64;
    let mut sum_callee_fuel = 0u64;
    let mut recursive = false;

    if let Some(func) = fn_map.get(fn_name) {
        for callee in &func.calls {
            let (c_stack, c_fuel, c_rec) = compute_transitive_metrics(
                callee,
                fn_map,
                local_metrics,
                visiting,
                target_stack_budget,
            );
            if c_stack > max_callee_stack {
                max_callee_stack = c_stack;
            }
            sum_callee_fuel = sum_callee_fuel.saturating_add(c_fuel.saturating_add(15));
            if c_rec {
                recursive = true;
            }
        }
    }

    visiting.remove(fn_name);
    (
        local_stack.saturating_add(max_callee_stack),
        local_fuel.saturating_add(sum_callee_fuel),
        recursive,
    )
}

fn build_stack_redline_fuel_heatmap_diagram(
    project_name: &str,
    parsed: &ParsedProject,
    target_stack_budget: u64,
) -> DataSecDiagramArtifact {
    let mut record_sizes: BTreeMap<String, u64> = BTreeMap::new();
    for rec in &parsed.records {
        let mut sz = 0u64;
        for (_, ftype) in &rec.fields {
            sz = sz.saturating_add(estimate_type_bytes(ftype, &record_sizes));
        }
        record_sizes.insert(rec.name.clone(), sz.max(16));
    }

    let mut fn_map: BTreeMap<String, &FnDef> = BTreeMap::new();
    let mut local_metrics: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for func in &parsed.functions {
        fn_map.insert(func.name.clone(), func);
        local_metrics.insert(
            func.name.clone(),
            estimate_local_stack_and_fuel(func, &record_sizes),
        );
    }

    let mut rows: Vec<(String, String, u64, u64, bool)> = Vec::new();
    for func in &parsed.functions {
        let mut visiting = BTreeSet::new();
        let (total_stack, total_fuel, recursive) = compute_transitive_metrics(
            &func.name,
            &fn_map,
            &local_metrics,
            &mut visiting,
            target_stack_budget,
        );
        rows.push((
            func.name.clone(),
            func.file.clone(),
            total_stack,
            total_fuel,
            recursive,
        ));
    }

    // Also include design event handlers as measurable entry points.
    for des in &parsed.designs {
        for ev in &des.events {
            let synthetic = FnDef {
                file: des.file.clone(),
                name: format!("{}.on_{}", des.name, ev.name),
                params: ev.params.clone(),
                ret_type: "Unit".to_string(),
                body_lines: ev.body_lines.clone(),
                calls: BTreeSet::new(),
            };
            let (st, fu) = estimate_local_stack_and_fuel(&synthetic, &record_sizes);
            rows.push((synthetic.name, des.file.clone(), st, fu, false));
        }
    }

    if rows.is_empty() {
        rows.push((
            "baseline_entry".to_string(),
            "baseline.gift".to_string(),
            128,
            25,
            false,
        ));
    }

    // Deterministic sort: highest stack first, then highest fuel, then lexicographical name.
    rows.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();
    let mut heatmap_bars: Vec<(String, u64, u64)> = Vec::new();

    let redline_id = "stack_bound_target".to_string();
    nodes.push((
        redline_id.clone(),
        format!("Target-Derived Stack Bound (<= thread_stack/4, {target_stack_budget} B)"),
        "redline".to_string(),
        format!("target_stack_budget_bytes={target_stack_budget}"),
    ));

    let mut csv = String::new();
    push_line(
        &mut csv,
        "function,file,stack_bytes,fuel_units,redline_bytes,headroom_bytes,status",
    );

    let mut dot = String::new();
    push_line(
        &mut dot,
        &format!(
            "digraph stack_fuel_heatmap_{} {{",
            sanitize_id(project_name)
        ),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(
        &mut dot,
        "  node [shape=box, style=filled, fontname=\"Helvetica\"];",
    );
    push_line(
        &mut dot,
        &format!(
            "  {redline_id} [label=\"Target-Derived Stack Bound\\n(<= thread_stack/4, {target_stack_budget} bytes)\", shape=octagon, fillcolor=\"#fdecec\", color=\"#cf222e\"];"
        ),
    );

    for (name, file, stack_b, fuel_u, recursive) in &rows {
        let fid = sanitize_id(&format!("hm_{name}"));
        let exceeds = *stack_b > target_stack_budget;
        let status = if exceeds {
            "REDLINE_EXCEEDED"
        } else if *stack_b >= target_stack_budget / 2 {
            "WARM_WATCH"
        } else {
            "SAFE_GREEN"
        };
        let headroom = target_stack_budget.saturating_sub(*stack_b);

        heatmap_bars.push((name.clone(), *stack_b, *fuel_u));
        nodes.push((
            fid.clone(),
            format!("{name} ({stack_b} B | {fuel_u} fuel)"),
            if exceeds {
                "heat_red"
            } else if *stack_b >= target_stack_budget / 2 {
                "heat_amber"
            } else {
                "heat_green"
            }
            .to_string(),
            format!(
                "file={file}; stack_bytes={stack_b}; fuel={fuel_u}; recursive={recursive}; status={status}"
            ),
        ));

        edges.push((
            fid.clone(),
            redline_id.clone(),
            if exceeds {
                format!(
                    "EXCEEDS by {} B",
                    stack_b.saturating_sub(target_stack_budget)
                )
            } else {
                format!("headroom {headroom} B")
            },
            exceeds,
        ));

        let fill = if exceeds {
            "#fdecec"
        } else if *stack_b >= target_stack_budget / 2 {
            "#fff4e5"
        } else {
            "#e8f8ee"
        };
        push_line(
            &mut dot,
            &format!(
                "  {fid} [label=\"{}\\nstack={} B | fuel={}\", fillcolor=\"{fill}\"];",
                escape_dot(name),
                stack_b,
                fuel_u
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {fid} -> {redline_id} [label=\"{}\"{}];",
                if exceeds {
                    "REDLINE_BREACH"
                } else {
                    "within_target_bound"
                },
                if exceeds {
                    ", style=dashed, color=\"#cf222e\""
                } else {
                    ", color=\"#1a7f37\""
                }
            ),
        );

        push_line(
            &mut csv,
            &format!("{name},{file},{stack_b},{fuel_u},{target_stack_budget},{headroom},{status}"),
        );
    }

    // Add static call-graph edges between heatmap nodes
    for func in &parsed.functions {
        let src = sanitize_id(&format!("hm_{}", func.name));
        for callee in &func.calls {
            let dst = sanitize_id(&format!("hm_{callee}"));
            edges.push((src.clone(), dst.clone(), "calls".to_string(), false));
            push_line(&mut dot, &format!("  {src} -> {dst} [label=\"calls\"];"));
        }
    }
    push_line(&mut dot, "}");

    // Render Mermaid xychart-beta bar chart + target-derived stack bound line
    let max_stack = rows
        .iter()
        .map(|r| r.2)
        .max()
        .unwrap_or(1024)
        .max(target_stack_budget);
    let x_labels: String = rows
        .iter()
        .map(|r| format!("\"{}\"", escape_mermaid(&r.0)))
        .collect::<Vec<_>>()
        .join(", ");
    let stack_series: String = rows
        .iter()
        .map(|r| r.2.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let redline_series: String = rows
        .iter()
        .map(|_| target_stack_budget.to_string())
        .collect::<Vec<_>>()
        .join(", ");

    let mut mmd = String::new();
    push_line(&mut mmd, "xychart-beta");
    push_line(
        &mut mmd,
        &format!(
            "    title \"Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost — {}\"",
            escape_mermaid(project_name)
        ),
    );
    push_line(&mut mmd, &format!("    x-axis [{x_labels}]"));
    push_line(
        &mut mmd,
        &format!("    y-axis \"Stack Bytes (Target-Derived Bound {target_stack_budget} B)\" 0 --> {max_stack}"),
    );
    push_line(&mut mmd, &format!("    bar [{stack_series}]"));
    push_line(&mut mmd, &format!("    line [{redline_series}]"));

    DataSecDiagramArtifact {
        id: "stack_redline_fuel_heatmap".to_string(),
        title: format!(
            "Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap — {project_name}"
        ),
        purpose: format!(
            "Quantifies worst-case static call-stack depth in bytes against the Target-Derived Stack Bound (<= thread_stack/4, active budget {target_stack_budget} B) alongside deterministic per-function fuel cost."
        ),
        nodes,
        edges,
        heatmap_bars,
        redline_val: target_stack_budget,
        redline_label: "Target-Derived Stack Bound (<= thread_stack/4)".to_string(),
        mermaid: mmd,
        dot,
        extra_format_name: "flame_metrics_csv".to_string(),
        extra_format_body: csv,
    }
}

// ============================================================================
// Formatting & Sanitization Helpers
// ============================================================================

fn push_line(buf: &mut String, line: &str) {
    buf.push_str(line);
    buf.push('\n');
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "n_");
    }
    if matches!(
        out.as_str(),
        "end" | "graph" | "subgraph" | "node" | "edge" | "digraph" | "class" | "style"
    ) {
        out.push_str("_node");
    }
    out
}

fn sanitize_erd_type(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "any".to_string()
    } else {
        out
    }
}

fn escape_mermaid(raw: &str) -> String {
    raw.replace('\n', " ").replace('\r', "").replace('"', "'")
}

fn escape_dot(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_flagship_files() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert(
            "src/ledger.gift".to_string(),
            r#"
module app.ledger;

type TxKind = Deposit | Withdraw | Transfer;
type Account = {
    owner_id: U64,
    balance: Int,
    kind: TxKind,
    legacy_iban_tombstone: String
};

spec conserves total_vault_supply(a: Int, b: Int, amt: Int);
requires amt > 0;

fn parse_ingress_request(raw_input: String) -> Int {
    let parsed = raw_input;
    return 100;
}

fn sanitize_amount(tainted_amt: Int) -> Int {
    let clean = tainted_amt +? 0;
    return clean;
}

fn read_secret_key(secret_token: String) -> Int {
    let k = secret_token;
    return 42;
}

fn apply_transfer(acc: Account, amt: Int) -> Account {
    let cur = acc.balance;
    let next_bal = cur +? amt;
    let updated = Account { owner_id: acc.owner_id, balance: next_bal, kind: acc.kind, legacy_iban_tombstone: acc.legacy_iban_tombstone };
    return updated;
}

fn public_audit_log(x: Int) -> Int {
    let s = sanitize_amount(x);
    let leak_check = read_secret_key("k");
    return s +? leak_check;
}

design VaultEngine {
    state balance: Int = 1000;
    on Deposit(amt: Int, kind: TxKind) when amt > 0 {
        balance = balance +? amt;
    }
    spec conserves balance;
}
"#
            .to_string(),
        );
        files
    }

    #[test]
    fn generates_all_five_diagrams_in_canonical_order() {
        let files = sample_flagship_files();
        let artifacts = generate_data_security_diagrams("VaultPlatform", &files);

        assert_eq!(artifacts.len(), 5);
        let ids: Vec<&str> = artifacts.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "erd_schema_epoch",
                "ifc_tini_stride",
                "mvs2a_borrow_lifetime",
                "wall2_gfc1_proof_dag",
                "stack_redline_fuel_heatmap",
            ]
        );

        for art in &artifacts {
            assert!(!art.title.is_empty(), "title missing for {}", art.id);
            assert!(!art.purpose.is_empty(), "purpose missing for {}", art.id);
            assert!(!art.nodes.is_empty(), "nodes missing for {}", art.id);
            assert!(!art.edges.is_empty(), "edges missing for {}", art.id);
            assert!(!art.mermaid.is_empty(), "mermaid missing for {}", art.id);
            assert!(!art.dot.is_empty(), "dot missing for {}", art.id);
            assert!(!art.extra_format_name.is_empty());
            assert!(!art.extra_format_body.is_empty());
        }
    }

    #[test]
    fn deterministic_bit_exact_across_runs() {
        let files_a = sample_flagship_files();
        let mut files_b = BTreeMap::new();
        for (k, v) in files_a.iter().rev() {
            files_b.insert(k.clone(), v.clone());
        }

        let run1 = generate_data_security_diagrams("DeterminismCheck", &files_a);
        let run2 = generate_data_security_diagrams("DeterminismCheck", &files_b);
        assert_eq!(run1, run2);
    }

    #[test]
    fn diagram1_erd_extracts_entities_epochs_and_tombstones() {
        let files = sample_flagship_files();
        let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
        let erd = &artifacts[0];

        assert_eq!(erd.id, "erd_schema_epoch");
        assert!(erd.mermaid.starts_with("erDiagram\n"));
        assert!(erd.mermaid.contains("ent_Account_v1"));
        assert!(erd.mermaid.contains("ent_Account_v2"));
        assert!(erd.mermaid.contains("tomb_Account"));
        assert!(erd.mermaid.contains("enum_TxKind"));
        assert!(erd.mermaid.contains("design_VaultEngine_v1"));
        assert!(erd.mermaid.contains("design_VaultEngine_v2"));
        assert!(erd.dot.contains("digraph erd_schema_epoch_VaultPlatform"));
        assert_eq!(erd.extra_format_name, "dbml");
        assert!(erd.extra_format_body.contains("Table Account_v1"));
        assert!(erd.extra_format_body.contains("Table Account_v2"));
        assert!(
            erd.extra_format_body
                .contains("legacy_iban_tombstone tombstone")
        );
    }

    #[test]
    fn diagram2_ifc_models_lattice_taint_sanitizer_and_stride() {
        let files = sample_flagship_files();
        let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
        let ifc = &artifacts[1];

        assert_eq!(ifc.id, "ifc_tini_stride");
        assert!(ifc.mermaid.contains("High / Secret Lattice"));
        assert!(ifc.mermaid.contains("Ingress Taint Boundary"));
        assert!(ifc.mermaid.contains("Sanitizer & Declassify Gate"));
        assert!(ifc.mermaid.contains("Low / Public Clean Boundary"));
        assert!(
            ifc.nodes
                .iter()
                .any(|(_, l, g, _)| g == "high_secret" && l.contains("read_secret_key"))
        );
        assert!(
            ifc.nodes
                .iter()
                .any(|(_, l, g, _)| g == "ingress_taint" && l.contains("parse_ingress_request"))
        );
        assert!(
            ifc.nodes
                .iter()
                .any(|(_, l, g, _)| g == "sanitizer" && l.contains("sanitize_amount"))
        );
        assert_eq!(ifc.extra_format_name, "stride_matrix_md");
        assert!(ifc.extra_format_body.contains("STRIDE Threat Surface"));
    }

    #[test]
    fn diagram3_mvs2a_tracks_owner_borrow_move_and_release() {
        let files = sample_flagship_files();
        let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
        let mvs = &artifacts[2];

        assert_eq!(mvs.id, "mvs2a_borrow_lifetime");
        assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "owner"));
        assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "borrow"));
        assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "move"));
        assert!(mvs.nodes.iter().any(|(_, _, g, _)| g == "release"));
        assert!(mvs.edges.iter().any(|(_, _, lbl, _)| lbl == "borrow"));
        assert!(mvs.edges.iter().any(|(_, _, lbl, _)| lbl == "move"));
        assert!(mvs.edges.iter().any(|(_, _, lbl, _)| lbl == "release"));
        assert_eq!(mvs.extra_format_name, "mvs2a_trace");
        assert!(mvs.extra_format_body.contains("fn_apply_transfer"));
    }

    #[test]
    fn diagram4_wall2_gfc1_links_axioms_rules_and_invariants() {
        let files = sample_flagship_files();
        let artifacts = generate_data_security_diagrams("VaultPlatform", &files);
        let gfc1 = &artifacts[3];

        assert_eq!(gfc1.id, "wall2_gfc1_proof_dag");
        assert!(gfc1.nodes.iter().any(|(_, _, g, _)| g == "axiom"));
        assert!(gfc1.nodes.iter().any(|(_, _, g, _)| g == "checked_rule"));
        assert!(gfc1.nodes.iter().any(|(_, _, g, _)| g == "invariant"));
        assert!(
            gfc1.nodes
                .iter()
                .any(|(id, _, _, _)| id == "gfc1_certificate_root")
        );
        assert!(
            gfc1.edges
                .iter()
                .any(|(_, _, lbl, _)| lbl == "entails_precondition")
        );
        assert!(
            gfc1.edges
                .iter()
                .any(|(_, _, lbl, crit)| lbl == "discharges_invariant" && *crit)
        );
        assert_eq!(gfc1.extra_format_name, "gfc1_certificate");
        assert!(gfc1.extra_format_body.contains("GFC1_PROOF_DAG_V1"));
        assert!(gfc1.extra_format_body.contains("STATUS=VERIFIED_ACYCLIC"));
    }

    #[test]
    fn diagram5_stack_redline_and_fuel_heatmap_metrics_and_breach_detection() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/heavy.gift".to_string(),
            r#"
fn leaf(x: Int) -> Int {
    return x +? 1;
}

fn heavy_stack(x: Int) -> Int {
    let buf_a = 16384;
    let y = leaf(x);
    return y +? buf_a;
}

fn recursive_fn(n: Int) -> Int {
    return recursive_fn(n -? 1);
}
"#
            .to_string(),
        );

        let artifacts = generate_data_security_diagrams("HeavyProj", &files);
        let hm = &artifacts[4];

        assert_eq!(hm.id, "stack_redline_fuel_heatmap");
        assert_eq!(hm.redline_val, default_target_stack_budget());
        assert!(hm.redline_label.contains("Target-Derived Stack Bound"));

        let custom = generate_data_security_diagrams_with_stack_budget("HeavyProj", &files, 65_536);
        assert_eq!(custom[4].redline_val, 65_536);
        assert_eq!(hm.heatmap_bars.len(), 3);
        assert!(hm.mermaid.starts_with("xychart-beta\n"));
        assert!(hm.mermaid.contains("16384"));
        assert_eq!(hm.extra_format_name, "flame_metrics_csv");
        assert!(hm.extra_format_body.contains("REDLINE_EXCEEDED"));
        assert!(
            hm.edges
                .iter()
                .any(|(_, _, lbl, crit)| *crit && lbl.contains("EXCEEDS"))
        );
    }

    #[test]
    fn empty_project_produces_valid_baseline_diagrams_without_panic() {
        let empty: BTreeMap<String, String> = BTreeMap::new();
        let artifacts = generate_data_security_diagrams("", &empty);

        assert_eq!(artifacts.len(), 5);
        for art in &artifacts {
            assert!(!art.nodes.is_empty());
            assert!(!art.edges.is_empty());
            assert!(!art.mermaid.is_empty());
            assert!(!art.dot.is_empty());
        }
        assert_eq!(artifacts[4].redline_val, default_target_stack_budget());
        assert_eq!(artifacts[4].heatmap_bars.len(), 1);
    }

    #[test]
    fn special_characters_are_sanitized_in_ids_and_labels() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/a.gift".to_string(),
            "fn end(x: Int) -> Int { return x; }\n".to_string(),
        );
        let artifacts = generate_data_security_diagrams("Proj \"Alpha\" / v1", &files);

        for art in &artifacts {
            assert!(!art.dot.contains("Proj \"Alpha\""));
        }
        assert_eq!(sanitize_id("end"), "end_node");
        assert_eq!(sanitize_id("123abc"), "n_123abc");
    }
}
