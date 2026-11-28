//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::{CfgStepKind, ParsedDesign, ParsedFunction, ParsedStateVar, ParsedTransition};

// ============================================================================
// Canonical Fallbacks & Parsing/Escaping Helpers
// ============================================================================

pub(super) fn canonical_fallback_design(project_name: &str) -> ParsedDesign {
    ParsedDesign {
        name: format!("{}_SM", sanitize_id(project_name)),
        states: vec![
            ParsedStateVar {
                name: "from_bal".to_string(),
                ty: "Int".to_string(),
                init_value: 1000,
            },
            ParsedStateVar {
                name: "to_bal".to_string(),
                ty: "Int".to_string(),
                init_value: 0,
            },
        ],
        transitions: vec![ParsedTransition {
            cmd_name: "Transfer".to_string(),
            params: "amount: Int".to_string(),
            guard: Some("amount > 0 && from_bal >= amount".to_string()),
            updates: vec![
                ("from_bal".to_string(), "from_bal -? amount".to_string()),
                ("to_bal".to_string(), "to_bal +? amount".to_string()),
            ],
            debits: vec!["from_bal".to_string()],
            credits: vec!["to_bal".to_string()],
            uses_checked_math: true,
            has_fail: false,
        }],
        must_invariants: vec!["from_bal >= 0".to_string(), "to_bal >= 0".to_string()],
        conserves_invariants: vec!["from_bal + to_bal".to_string()],
    }
}

pub(super) fn canonical_fallback_function() -> ParsedFunction {
    ParsedFunction {
        name: "main".to_string(),
        is_pub: true,
        effects: Vec::new(),
        steps: vec![
            CfgStepKind::Branch {
                cond: "valid_input".to_string(),
                has_else: true,
            },
            CfgStepKind::Match {
                scrutinee: "outcome".to_string(),
                arms: vec![
                    "Ok(v)".to_string(),
                    "Fail(e)".to_string(),
                    "Cancel".to_string(),
                    "Halt".to_string(),
                ],
            },
        ],
        uses_checked_math: true,
    }
}

pub(super) fn strip_line_comment(line: &str) -> &str {
    match line.split_once("//") {
        Some((before, _)) => before,
        None => line,
    }
}

pub(super) fn take_ident(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    let ident: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if ident.is_empty() { None } else { Some(ident) }
}

pub(super) fn extract_between_parens(s: &str) -> Option<String> {
    let start = s.find('(')?;
    let rest = &s[start + 1..];
    let end = rest.find(')')?;
    Some(rest[..end].trim().to_string())
}

pub(super) fn extract_when_guard(s: &str) -> Option<String> {
    let pos = s.find("when ")?;
    let after = &s[pos + 5..];
    let guard = after.split('{').next()?.trim();
    if guard.is_empty() {
        None
    } else {
        Some(guard.to_string())
    }
}

pub(super) fn extract_with_effects(line: &str) -> Vec<String> {
    let Some(pos) = line.find(" with ") else {
        return Vec::new();
    };
    let after = &line[pos + 6..];
    let head = after.split('{').next().unwrap_or("").trim();
    let cleaned = head.trim_matches(|c| c == '(' || c == ')');
    cleaned
        .split(',')
        .filter_map(|part| take_ident(part.trim()))
        .collect()
}

pub(super) fn split_assignment(line: &str) -> Option<(&str, &str)> {
    // Avoid matching `==`, `!=`, `<=`, `>=`, `=>`
    let bytes = line.as_bytes();
    for idx in 0..bytes.len() {
        if bytes[idx] == b'=' {
            let prev = if idx > 0 { bytes[idx - 1] } else { b' ' };
            let next = if idx + 1 < bytes.len() {
                bytes[idx + 1]
            } else {
                b' '
            };
            if prev != b'='
                && prev != b'!'
                && prev != b'<'
                && prev != b'>'
                && next != b'='
                && next != b'>'
            {
                return Some((&line[..idx], &line[idx + 1..]));
            }
        }
    }
    None
}

fn count_brace_delta(s: &str) -> i32 {
    let mut delta: i32 = 0;
    for ch in s.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

pub(super) fn collect_braced_block(lines: &[&str], start_idx: usize) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut i = start_idx;

    while i < lines.len() {
        let stripped = strip_line_comment(lines[i]);
        let d = count_brace_delta(stripped);
        if stripped.contains('{') {
            opened = true;
        }
        depth += d;
        if i > start_idx {
            out.push(lines[i].to_string());
        }
        i += 1;
        if opened && depth <= 0 {
            break;
        }
    }
    (out, i)
}

pub(super) fn collect_braced_strings(lines: &[String], start_idx: usize) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut i = start_idx;

    while i < lines.len() {
        let stripped = strip_line_comment(&lines[i]);
        let d = count_brace_delta(stripped);
        if stripped.contains('{') {
            opened = true;
        }
        depth += d;
        if i > start_idx {
            out.push(lines[i].clone());
        }
        i += 1;
        if opened && depth <= 0 {
            break;
        }
    }
    (out, i)
}

pub(super) fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        return "node".to_string();
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "n_");
    }
    out
}

pub(super) fn escape_mermaid(s: &str) -> String {
    s.replace('"', "'")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "")
        .replace('\n', " ")
}

pub(super) fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "")
        .replace('\n', "\\n")
}

pub(super) fn escape_puml(s: &str) -> String {
    s.replace('"', "'").replace('\r', "").replace('\n', " ")
}

pub(super) fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
