//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Internal Lightweight Deterministic Gift v1.0 Fact Extractor
// ============================================================================

#[derive(Debug, Clone)]
pub(super) struct RecordDef {
    pub(super) file: String,
    pub(super) name: String,
    pub(super) fields: Vec<(String, String)>,
    pub(super) epoch_v1: u32,
    pub(super) epoch_v2: u32,
    pub(super) tombstones: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) struct EnumDef {
    pub(super) file: String,
    pub(super) name: String,
    pub(super) variants: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) struct DesignDef {
    pub(super) file: String,
    pub(super) name: String,
    pub(super) states: Vec<(String, String)>,
    pub(super) events: Vec<DesignEvent>,
    pub(super) conserves: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) struct DesignEvent {
    pub(super) name: String,
    pub(super) params: Vec<(String, String)>,
    pub(super) guard: Option<String>,
    pub(super) body_lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) struct SpecDef {
    pub(super) file: String,
    pub(super) kind: String,
    pub(super) name: String,
    pub(super) expr: String,
}

#[derive(Debug, Clone)]
pub(super) struct FnDef {
    pub(super) file: String,
    pub(super) name: String,
    pub(super) params: Vec<(String, String)>,
    pub(super) ret_type: String,
    pub(super) body_lines: Vec<String>,
    pub(super) calls: BTreeSet<String>,
}

#[derive(Debug, Default)]
pub(super) struct ParsedProject {
    pub(super) records: Vec<RecordDef>,
    pub(super) enums: Vec<EnumDef>,
    pub(super) designs: Vec<DesignDef>,
    pub(super) specs: Vec<SpecDef>,
    pub(super) functions: Vec<FnDef>,
}

pub(super) fn parse_gift_project(gift_files: &BTreeMap<String, String>) -> ParsedProject {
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

pub(super) fn strip_keyword_prefix<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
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

pub(super) fn split_once_trimmed(s: &str, delim: char) -> Option<(&str, &str)> {
    let (a, b) = s.split_once(delim)?;
    Some((a.trim(), b.trim()))
}

pub(super) fn clean_ident(raw: &str) -> String {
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

