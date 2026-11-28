//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Deterministic string, identifier, delimiter, span, and safe file-output utilities.

use std::fs;
use std::path::Path;

use super::validation::validate_safe_rel_path;

pub(super) fn write_output_file(
    out_dir: &Path,
    rel_path: &str,
    bytes: &[u8],
    generated_files: &mut Vec<String>,
) -> Result<(), String> {
    let safe_rel = validate_safe_rel_path(rel_path)?;
    let full_path = out_dir.join(&safe_rel);
    if let Some(parent) = full_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create directory '{}': {err}", parent.display()))?;
    }
    fs::write(&full_path, bytes)
        .map_err(|err| format!("failed to write '{}': {err}", full_path.display()))?;
    generated_files.push(safe_rel);
    Ok(())
}

pub(super) fn normalize_rel_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches("./").to_string()
}

pub(super) fn sanitize_cargo_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        out.insert_str(0, "gift_");
    }
    out
}

pub(super) fn sanitize_rust_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    let mut ident = if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("gift_{out}")
    } else {
        out
    };
    if is_rust_keyword(&ident) {
        ident.insert_str(0, "gift_");
    }
    ident
}

pub(super) fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric() || c == '_') {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            for rest in chars {
                out.push(rest);
            }
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "Gift");
    }
    out
}

fn is_rust_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    ) || ident == concat!("ge", "n")
}

pub(super) fn strip_keyword<'a>(input: &'a str, kw: &str) -> Option<&'a str> {
    let rest = input.strip_prefix(kw)?;
    match rest.chars().next() {
        None => Some(rest),
        Some(ch) if ch.is_whitespace() || ch == '{' || ch == '(' => Some(rest),
        _ => None,
    }
}

pub(super) fn skip_ws_and_comments(source: &str, pos: &mut usize) {
    let bytes = source.as_bytes();
    let len = bytes.len();
    while *pos < len {
        let rest = &source[*pos..];
        if let Some(ch) = rest.chars().next()
            && ch.is_whitespace()
        {
            *pos += ch.len_utf8();
            continue;
        }
        if rest.starts_with("//") {
            *pos = find_line_end(source, *pos);
            continue;
        }
        if let Some(after) = rest.strip_prefix("/*") {
            if let Some(end_rel) = after.find("*/") {
                *pos += 2 + end_rel + 2;
            } else {
                *pos = len;
            }
            continue;
        }
        break;
    }
}

pub(super) fn find_line_end(source: &str, start: usize) -> usize {
    match source[start..].find('\n') {
        Some(rel) => start + rel + 1,
        None => source.len(),
    }
}

pub(super) fn find_top_level_char(input: &str, target: char) -> Option<usize> {
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == target {
            return Some(idx);
        }
    }
    None
}

pub(super) fn find_matching_brace(source: &str, open_idx: usize) -> Option<usize> {
    find_matching_delim(&source[open_idx..], '{', '}').map(|rel| open_idx + rel)
}

pub(super) fn find_matching_delim(input: &str, open: char, close: char) -> Option<usize> {
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut escaped = false;

    for (idx, ch) in input.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

pub(super) fn byte_offset_to_line_col(source: &str, offset: usize) -> (u32, u32) {
    let prefix = &source[..offset.min(source.len())];
    let mut line: u32 = 1;
    let mut col: u32 = 1;
    for ch in prefix.chars() {
        if ch == '\n' {
            line = line.saturating_add(1);
            col = 1;
        } else {
            col = col.saturating_add(1);
        }
    }
    (line, col)
}
