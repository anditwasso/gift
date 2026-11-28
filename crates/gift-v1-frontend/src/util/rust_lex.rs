// SPDX-License-Identifier: MPL-2.0
// @spec(UTIL-RUST-LEX-SHARED)
// Canonical UTF-8-safe, raw-string-aware Rust lexical scanning and alignment helpers.
// Single Source of Truth (SSOT) replacing duplicated copies across frontend/codegen/spine passes.

#![forbid(unsafe_code)]

/// Returns `true` if `b` is a valid ASCII identifier start byte (`A-Z`, `a-z`, or `_`).
#[inline]
pub const fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

/// Returns `true` if `ch` is a valid ASCII identifier start character.
#[inline]
pub const fn is_ident_start_char(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

/// Returns `true` if `b` is a valid ASCII identifier continuation byte (`A-Z`, `a-z`, `0-9`, or `_`).
#[inline]
pub const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Returns `true` if `ch` is a valid ASCII identifier continuation character.
#[inline]
pub const fn is_ident_continue_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Rounds `value` up to the nearest multiple of `align` without overflowing.
/// Returns `value` unchanged when `align <= 1`.
#[inline]
pub const fn align_up(value: usize, align: usize) -> usize {
    if align <= 1 {
        return value;
    }
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value.saturating_add(align - rem)
    }
}

/// Rounds a `u64` `value` up to the nearest multiple of `align` without overflowing.
/// Returns `value` unchanged when `align <= 1`.
#[inline]
pub const fn align_up_u64(value: u64, align: u64) -> u64 {
    if align <= 1 {
        return value;
    }
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value.saturating_add(align - rem)
    }
}

/// Attempts to scan a Rust raw string (`r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`)
/// starting at byte index `start`. Returns the byte index immediately after the closing
/// delimiter if `start` begins a raw string, or `None` otherwise.
fn scan_raw_string_end(bytes: &[u8], start: usize) -> Option<usize> {
    let n = bytes.len();
    if start >= n {
        return None;
    }
    if start > 0 && is_ident_continue(bytes[start - 1]) {
        return None;
    }
    let mut pos = start;
    if (bytes[pos] == b'b' || bytes[pos] == b'c') && pos + 1 < n && bytes[pos + 1] == b'r' {
        pos += 2;
    } else if bytes[pos] == b'r' {
        pos += 1;
    } else {
        return None;
    }
    let mut hashes = 0usize;
    while pos < n && bytes[pos] == b'#' {
        hashes += 1;
        pos += 1;
    }
    if pos >= n || bytes[pos] != b'"' {
        return None;
    }
    pos += 1;
    while pos < n {
        if bytes[pos] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && pos + 1 + matched < n && bytes[pos + 1 + matched] == b'#' {
                matched += 1;
            }
            if matched == hashes {
                return Some(pos + 1 + hashes);
            }
        }
        pos += 1;
    }
    Some(n)
}

/// Attempts to scan a Rust regular, byte, or C-string literal (`"..."`, `b"..."`, `c"..."`)
/// starting at byte index `start`. Returns the byte index immediately after the closing `"`.
fn scan_quoted_string_end(bytes: &[u8], start: usize) -> Option<usize> {
    let n = bytes.len();
    if start >= n {
        return None;
    }
    let mut pos = start;
    if (bytes[pos] == b'b' || bytes[pos] == b'c') && pos + 1 < n && bytes[pos + 1] == b'"' {
        if start > 0 && is_ident_continue(bytes[start - 1]) {
            return None;
        }
        pos += 2;
    } else if bytes[pos] == b'"' {
        pos += 1;
    } else {
        return None;
    }
    while pos < n {
        if bytes[pos] == b'\\' {
            pos = if pos + 1 < n { pos + 2 } else { n };
        } else if bytes[pos] == b'"' {
            return Some(pos + 1);
        } else {
            pos += 1;
        }
    }
    Some(n)
}

/// Attempts to scan a Rust character or byte-character literal (`'x'`, `'\n'`, `'\u{1F600}'`,
/// `b'x'`, `b'\x7f'`) while leaving Rust lifetimes (`'a`, `'static`, `'_`) untouched.
fn scan_char_literal_end(src: &str, start: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    if start >= n {
        return None;
    }
    let is_byte = bytes[start] == b'b'
        && start + 1 < n
        && bytes[start + 1] == b'\''
        && (start == 0 || !is_ident_continue(bytes[start - 1]));
    let quote_pos = if is_byte {
        start + 1
    } else if bytes[start] == b'\'' {
        start
    } else {
        return None;
    };
    let body_start = quote_pos + 1;
    if body_start >= n {
        return None;
    }
    if bytes[body_start] == b'\\' {
        let esc = body_start + 1;
        if esc >= n {
            return None;
        }
        let end_candidate = match bytes[esc] {
            b'n' | b'r' | b't' | b'\\' | b'\'' | b'"' | b'0' => esc + 1,
            b'x' => {
                if esc + 2 < n
                    && bytes[esc + 1].is_ascii_hexdigit()
                    && bytes[esc + 2].is_ascii_hexdigit()
                {
                    esc + 3
                } else {
                    return None;
                }
            }
            b'u' if !is_byte => {
                if esc + 1 >= n || bytes[esc + 1] != b'{' {
                    return None;
                }
                let mut cur = esc + 2;
                let mut hex_count = 0usize;
                while cur < n && bytes[cur] != b'}' {
                    if bytes[cur].is_ascii_hexdigit() {
                        hex_count += 1;
                    } else if bytes[cur] != b'_' {
                        return None;
                    }
                    cur += 1;
                }
                if cur < n && bytes[cur] == b'}' && hex_count > 0 && hex_count <= 6 {
                    cur + 1
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        if end_candidate < n && bytes[end_candidate] == b'\'' {
            return Some(end_candidate + 1);
        }
        return None;
    }
    let ch = src[body_start..].chars().next()?;
    if ch == '\n' || ch == '\r' || ch == '\'' {
        return None;
    }
    if is_byte && !ch.is_ascii() {
        return None;
    }
    let after_char = body_start + ch.len_utf8();
    if after_char < n && bytes[after_char] == b'\'' {
        Some(after_char + 1)
    } else {
        None
    }
}

/// Scans a nested Rust block comment starting at `start` (where `bytes[start..start+2] == b"/*"`).
/// Returns the byte index immediately after the matching `*/` (or `bytes.len()` if unclosed).
fn scan_block_comment_end(bytes: &[u8], start: usize) -> usize {
    let n = bytes.len();
    let mut pos = start + 2;
    let mut depth = 1usize;
    while pos < n && depth > 0 {
        if pos + 1 < n && bytes[pos] == b'/' && bytes[pos + 1] == b'*' {
            depth += 1;
            pos += 2;
        } else if pos + 1 < n && bytes[pos] == b'*' && bytes[pos + 1] == b'/' {
            depth -= 1;
            pos += 2;
        } else {
            pos += 1;
        }
    }
    pos
}

/// Strips Rust line comments (`//`), nested block comments (`/* ... */`), string literals
/// (`"..."`, `b"..."`, `c"..."`), raw string literals (`r#"..."#`, `br#"..."#`, `cr#"..."#`),
/// and character literals (`'a'`, `'\n'`, `b'a'`) from `src`.
///
/// Guarantees:
///
///   100% UTF-8 safe: multi-byte characters outside comments/strings are preserved verbatim.
///
///   Preserves `\n` after line comments so line structure remains intact.
///
///   Preserves Rust lifetimes (`'a`, `'static`) untouched.
///
///   Replaces stripped block comments, strings, and char literals with a single ASCII space
///   so adjacent tokens never fuse.
pub fn strip_rust_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;

    while i < n {
        if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i = scan_block_comment_end(bytes, i);
            out.push(' ');
            continue;
        }
        if let Some(end) = scan_raw_string_end(bytes, i) {
            i = end;
            out.push(' ');
            continue;
        }
        if let Some(end) = scan_quoted_string_end(bytes, i) {
            i = end;
            out.push(' ');
            continue;
        }
        if let Some(end) = scan_char_literal_end(src, i) {
            i = end;
            out.push(' ');
            continue;
        }
        let Some(ch) = src[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Finds the byte index of the closing delimiter matching `open` at `open_idx` in `src`.
///
/// Skips Rust line comments, nested block comments, raw strings, quoted strings, and char
/// literals so delimiters inside literals or comments never corrupt nesting depth.
/// Returns `None` if `open_idx` is out of bounds, does not hold `open`, or has no matching `close`.
pub fn find_matching_delimiter(src: &str, open_idx: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    if open_idx >= n || bytes[open_idx] != open {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_idx;

    while i < n {
        if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i = scan_block_comment_end(bytes, i);
            continue;
        }
        if let Some(end) = scan_raw_string_end(bytes, i) {
            i = end;
            continue;
        }
        if let Some(end) = scan_quoted_string_end(bytes, i) {
            i = end;
            continue;
        }
        if let Some(end) = scan_char_literal_end(src, i) {
            i = end;
            continue;
        }
        let b = bytes[i];
        if open == close {
            if b == open {
                if depth == 0 {
                    depth = 1;
                } else {
                    return Some(i);
                }
            }
            i += 1;
            continue;
        }
        if b == open {
            depth += 1;
            i += 1;
        } else if b == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
            i += 1;
        } else {
            let Some(ch) = src[i..].chars().next() else {
                break;
            };
            i += ch.len_utf8();
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::{
        align_up, align_up_u64, find_matching_delimiter, is_ident_continue, is_ident_continue_char,
        is_ident_start, is_ident_start_char, strip_rust_comments_and_strings,
    };

    #[test]
    fn test_utf8_preserved_while_stripping_comments_and_strings() {
        let src = "let π = \"café 🚀 // not comment\"; // \u{65E5}\u{672C}\u{8A9E}\u{30B3}\u{30E1}\u{30F3}\u{30C8}\nlet résumé = 42;";
        let stripped = strip_rust_comments_and_strings(src);
        assert!(stripped.contains("let π =  ;"));
        assert!(stripped.contains("\nlet résumé = 42;"));
        assert!(!stripped.contains("café"));
        assert!(!stripped.contains("\u{65E5}\u{672C}\u{8A9E}"));
    }

    #[test]
    fn test_raw_byte_and_c_strings_stripped_accurately() {
        let src = concat!(
            "let a = r#\"inner \"quotes\" and /* fake */\"#;\n",
            "let b = r##\"contains \"# inside\"##;\n",
            "let c = br#\"raw bytes\"#;\n",
            "let d = cr\"c raw\";\n",
            "let foo_r = \"normal\";"
        );
        let stripped = strip_rust_comments_and_strings(src);
        assert!(!stripped.contains("inner"));
        assert!(!stripped.contains("contains"));
        assert!(!stripped.contains("raw bytes"));
        assert!(!stripped.contains("c raw"));
        assert!(!stripped.contains("normal"));
        assert!(stripped.contains("let foo_r =  ;"));
    }

    #[test]
    fn test_nested_block_comments_and_lifetimes_vs_char_literals() {
        let src = "fn f<'a, 'static>(x: &'a str) -> char { /* outer /* inner */ still */ let c = '{'; let u = '\\u{1F600}'; let b = b'}'; c }";
        let stripped = strip_rust_comments_and_strings(src);
        assert!(stripped.contains("fn f<'a, 'static>(x: &'a str) -> char"));
        assert!(!stripped.contains("outer"));
        assert!(!stripped.contains("inner"));
        assert!(!stripped.contains("still"));
        assert!(!stripped.contains("1F600"));
        assert!(stripped.contains("let c =  ;"));
        assert!(stripped.contains("let u =  ;"));
        assert!(stripped.contains("let b =  ;"));
    }

    #[test]
    fn test_ident_predicates() {
        assert!(is_ident_start(b'a'));
        assert!(is_ident_start(b'Z'));
        assert!(is_ident_start(b'_'));
        assert!(!is_ident_start(b'0'));
        assert!(!is_ident_start(b'-'));

        assert!(is_ident_continue(b'0'));
        assert!(is_ident_continue(b'_'));
        assert!(is_ident_continue(b'q'));
        assert!(!is_ident_continue(b'.'));

        assert!(is_ident_start_char('_'));
        assert!(!is_ident_start_char('9'));
        assert!(is_ident_continue_char('9'));
        assert!(!is_ident_continue_char('!'));
    }

    #[test]
    fn test_find_matching_delimiter_skips_strings_comments_and_chars() {
        let src =
            "fn demo() { let s = r#\"}}}\"#; let c = '}'; /* } */ let inner = { 1 + 2 }; } tail";
        let open_idx = src.find('{').expect("opening brace exists");
        let close_idx = find_matching_delimiter(src, open_idx, b'{', b'}')
            .expect("matching closing brace exists");
        assert_eq!(&src[close_idx..], "} tail");
    }

    #[test]
    fn test_find_matching_delimiter_handles_unclosed_and_invalid_start() {
        let unclosed = "fn broken() { let x = (1 + 2);";
        let open_idx = unclosed.find('{').expect("opening brace exists");
        assert_eq!(
            find_matching_delimiter(unclosed, open_idx, b'{', b'}'),
            None
        );
        assert_eq!(find_matching_delimiter(unclosed, 0, b'{', b'}'), None);
        assert_eq!(find_matching_delimiter(unclosed, 999, b'{', b'}'), None);
    }

    #[test]
    fn test_align_up_and_align_up_u64() {
        assert_eq!(align_up(0, 8), 0);
        assert_eq!(align_up(1, 8), 8);
        assert_eq!(align_up(8, 8), 8);
        assert_eq!(align_up(9, 8), 16);
        assert_eq!(align_up(13, 0), 13);
        assert_eq!(align_up(13, 1), 13);
        assert_eq!(align_up(10, 6), 12);
        assert_eq!(align_up(usize::MAX, 16), usize::MAX);

        assert_eq!(align_up_u64(0, 16), 0);
        assert_eq!(align_up_u64(17, 16), 32);
        assert_eq!(align_up_u64(u64::MAX, 16), u64::MAX);
    }
}
