//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Lexical and surface-source parsing helpers for the P-1 bytecode VM compiler.

/// Strips `//` comments from a single line while respecting double-quoted strings and single-quoted char literals.
pub(super) fn strip_p1_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            i += 1;
        } else if b == b'\'' {
            in_char = true;
            i += 1;
        } else if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            return &line[..i];
        } else {
            i += 1;
        }
    }

    line
}

/// Checks whether a string starts with a whole keyword and returns the trailing slice after it.
pub(super) fn strip_leading_p1_keyword<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(kw)?;
    match rest.as_bytes().first() {
        None => Some(rest),
        Some(&b) if !(b.is_ascii_alphanumeric() || b == b'_') => Some(rest),
        _ => None,
    }
}

/// Counts `{` and `}` characters on a line outside string and char literals.
pub(super) fn count_p1_line_braces(line: &str) -> (usize, usize) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;
    let mut opens = 0usize;
    let mut closes = 0usize;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'\'' => in_char = true,
                b'{' => opens += 1,
                b'}' => closes += 1,
                _ => {}
            }
        }
        i += 1;
    }

    (opens, closes)
}

/// Checks whether a line contains the standalone lexeme `word` outside string and char literals.
pub(super) fn line_contains_p1_word(line: &str, word: &str) -> bool {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            i += 1;
        } else if b == b'\'' {
            in_char = true;
            i += 1;
        } else if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &line[start..i] == word {
                return true;
            }
        } else {
            i += 1;
        }
    }

    false
}

/// Parses the static upper iteration bound from a `for` loop header (supports `within N`, `lo..hi`, and `lo..=hi`).
pub(super) fn extract_p1_loop_bound(header: &str, line_no: usize) -> Result<u32, String> {
    let clean = header.trim_end_matches('{').trim();

    // 1. Prefer parsing the P-1 contextual keyword `within <N>`
    let tokens: Vec<&str> = clean.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if pair[0] == "within" {
            let raw_bound = pair[1].trim_end_matches('{').replace('_', "");
            return raw_bound.parse::<u32>().map_err(|_| {
                format!(
                    "E-VM-P1-INVALID-LOOP-BOUND:{line_no}: `within` requires a valid u32 loop bound, got `{}`",
                    pair[1]
                )
            });
        }
    }

    // 2. Parse range expression `lo..=hi` or `lo..hi`
    if let Some((lhs, rhs, inclusive)) = if let Some((l, r)) = clean.split_once("..=") {
        Some((l, r, true))
    } else if let Some((l, r)) = clean.split_once("..") {
        Some((l, r, false))
    } else {
        None
    } {
        let lo_str = lhs
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_start_matches('(')
            .replace('_', "");
        let hi_str = rhs
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches([')', '{'])
            .replace('_', "");
        if let (Ok(lo), Ok(hi)) = (lo_str.parse::<i64>(), hi_str.parse::<i64>()) {
            let count = if inclusive {
                if hi < lo {
                    0i64
                } else {
                    hi.saturating_sub(lo).saturating_add(1)
                }
            } else if hi <= lo {
                0i64
            } else {
                hi.saturating_sub(lo)
            };
            return u32::try_from(count).map_err(|_| {
                format!(
                    "E-VM-P1-LOOP-BOUND-OVERFLOW:{line_no}: loop range `{lo}..{hi}` exceeds u32 bound"
                )
            });
        }
    }

    // 3. For symbolic collection iteration without an explicit `within`, default to a minimal deterministic bound of 1
    Ok(1)
}

/// Extracts standalone integer constants from a single line outside string and char literals.
pub(super) fn extract_p1_int_consts(line: &str) -> Vec<i64> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;
    let mut out = Vec::new();

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            i += 1;
        } else if b == b'\'' {
            in_char = true;
            i += 1;
        } else if b.is_ascii_digit()
            || (b == b'-'
                && i + 1 < len
                && bytes[i + 1].is_ascii_digit()
                && (i == 0
                    || !bytes[i - 1].is_ascii_alphanumeric()
                        && bytes[i - 1] != b'_'
                        && bytes[i - 1] != b')'))
        {
            let prev_is_ident =
                i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let start = i;
            if b == b'-' {
                i += 1;
            }
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            let next_is_ident_or_dot =
                i < len && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' || bytes[i] == b'.');
            if !prev_is_ident && !next_is_ident_or_dot {
                let cleaned = line[start..i].replace('_', "");
                if let Ok(val) = cleaned.parse::<i64>() {
                    out.push(val);
                }
            }
        } else {
            i += 1;
        }
    }

    out
}
