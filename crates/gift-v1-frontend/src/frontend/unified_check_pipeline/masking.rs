//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

// ============================================================================
// Comment & String Masking (Preserves Exact 1-Based Line & Column Coordinates)
// ============================================================================

/// Replace the interior of string literals (`"..."`), line comments (`//...`),
/// and block comments (`/* ... */`) with ASCII spaces while preserving every
/// `\n` and character count so 1-based `(line, col)` coordinates match `src`.
pub(super) fn mask_comments_and_strings(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;

    while i < len {
        let ch = chars[i];
        // Line comment `// ...`
        if ch == '/' && i + 1 < len && chars[i + 1] == '/' {
            out.push(' ');
            out.push(' ');
            i += 2;
            while i < len && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        // Block comment `/* ... */` (supports nesting)
        if ch == '/' && i + 1 < len && chars[i + 1] == '*' {
            let mut depth = 1usize;
            out.push(' ');
            out.push(' ');
            i += 2;
            while i < len && depth > 0 {
                if chars[i] == '/' && i + 1 < len && chars[i + 1] == '*' {
                    depth += 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if chars[i] == '*' && i + 1 < len && chars[i + 1] == '/' {
                    depth -= 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if chars[i] == '\n' {
                    out.push('\n');
                    i += 1;
                } else {
                    out.push(' ');
                    i += 1;
                }
            }
            continue;
        }
        // Double-quoted string literal `"..."`
        if ch == '"' {
            out.push(' ');
            i += 1;
            while i < len {
                let c = chars[i];
                if c == '\\' && i + 1 < len {
                    out.push(' ');
                    if chars[i + 1] == '\n' {
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                    i += 2;
                } else if c == '"' {
                    out.push(' ');
                    i += 1;
                    break;
                } else if c == '\n' {
                    out.push('\n');
                    i += 1;
                } else {
                    out.push(' ');
                    i += 1;
                }
            }
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
}

pub(super) fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

pub(super) fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Find every standalone occurrence of identifier `word` in `masked`, returning
/// 1-based `(line, col)` coordinates in source order.
pub(super) fn find_ident_occurrences(masked: &str, word: &str) -> Vec<(usize, usize)> {
    let mut hits = Vec::new();
    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if is_ident_start(chars[i]) {
                let start = i;
                while i < chars.len() && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let token: String = chars[start..i].iter().collect();
                if token == word {
                    hits.push((line_idx + 1, start + 1));
                }
            } else {
                i += 1;
            }
        }
    }
    hits
}

/// Find every substring occurrence of `needle` in `masked`, returning 1-based
/// `(line, col)` coordinates in source order.
pub(super) fn find_substring_occurrences(masked: &str, needle: &str) -> Vec<(usize, usize)> {
    let mut hits = Vec::new();
    if needle.is_empty() {
        return hits;
    }
    for (line_idx, line_text) in masked.lines().enumerate() {
        let mut search_start = 0usize;
        while let Some(rel) = line_text[search_start..].find(needle) {
            let byte_pos = search_start + rel;
            let col = line_text[..byte_pos].chars().count() + 1;
            hits.push((line_idx + 1, col));
            search_start = byte_pos + needle.len();
        }
    }
    hits
}
