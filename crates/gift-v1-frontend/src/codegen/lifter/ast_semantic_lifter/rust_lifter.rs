//! @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::emit_and_helpers::{
    extract_invariant_stmt, parse_local_binding, sanitize_gift_expr,
};
use super::*;

// ============================================================================
// Rust Lifter (Lexical / Brace-Balanced Multi-Line Declaration Parser)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum RustTokenKind {
    Ident(String),
    Lifetime,
    Literal,
    Punct(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RustToken {
    kind: RustTokenKind,
    line: usize,
    byte_start: usize,
    byte_end: usize,
}

fn tokenize_rust(source: &str) -> Vec<RustToken> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    let mut line = 1usize;

    while pos < len {
        let b = bytes[pos];

        // Whitespace
        if b == b' ' || b == b'\t' || b == b'\r' {
            pos += 1;
            continue;
        }
        if b == b'\n' {
            line += 1;
            pos += 1;
            continue;
        }

        // Line comment `//...`
        if b == b'/' && bytes.get(pos + 1) == Some(&b'/') {
            pos += 2;
            while pos < len && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }

        // Nested block comment `/* ... /* ... */ ... */`
        if b == b'/' && bytes.get(pos + 1) == Some(&b'*') {
            pos += 2;
            let mut depth = 1usize;
            while pos < len && depth > 0 {
                if bytes[pos] == b'/' && bytes.get(pos + 1) == Some(&b'*') {
                    depth += 1;
                    pos += 2;
                } else if bytes[pos] == b'*' && bytes.get(pos + 1) == Some(&b'/') {
                    depth -= 1;
                    pos += 2;
                } else {
                    if bytes[pos] == b'\n' {
                        line += 1;
                    }
                    pos += 1;
                }
            }
            continue;
        }

        // Raw string literals: `r"..."`, `r#"..."#`, `br"..."`, `br#"..."#`, `cr"..."`, `cr#"..."#`
        if let Some((end_pos, new_line)) = try_scan_rust_raw_string(bytes, pos, line) {
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line,
                byte_start: pos,
                byte_end: end_pos,
            });
            pos = end_pos;
            line = new_line;
            continue;
        }

        // Byte or C string literals: `b"..."`, `c"..."`
        if (b == b'b' || b == b'c') && bytes.get(pos + 1) == Some(&b'"') {
            let start = pos;
            let start_line = line;
            let (end_pos, new_line) = scan_quoted_string(bytes, pos + 1, line);
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line: start_line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            line = new_line;
            continue;
        }

        // Byte char literal: `b'...'`
        if b == b'b' && bytes.get(pos + 1) == Some(&b'\'') {
            let start = pos;
            let start_line = line;
            if let Some(end_pos) = scan_rust_char_literal(source, pos + 1) {
                tokens.push(RustToken {
                    kind: RustTokenKind::Literal,
                    line: start_line,
                    byte_start: start,
                    byte_end: end_pos,
                });
                pos = end_pos;
                continue;
            }
        }

        // Regular string literal `"..."`
        if b == b'"' {
            let start = pos;
            let start_line = line;
            let (end_pos, new_line) = scan_quoted_string(bytes, pos, line);
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line: start_line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            line = new_line;
            continue;
        }

        // Char literal vs lifetime
        if b == b'\'' {
            let start = pos;
            let start_line = line;
            if let Some(end_pos) = scan_rust_char_literal(source, pos) {
                tokens.push(RustToken {
                    kind: RustTokenKind::Literal,
                    line: start_line,
                    byte_start: start,
                    byte_end: end_pos,
                });
                pos = end_pos;
                continue;
            }
            if let Some(next_b) = bytes.get(pos + 1).copied()
                && (next_b.is_ascii_alphabetic() || next_b == b'_')
            {
                let mut end_pos = pos + 2;
                while end_pos < len
                    && (bytes[end_pos].is_ascii_alphanumeric() || bytes[end_pos] == b'_')
                {
                    end_pos += 1;
                }
                tokens.push(RustToken {
                    kind: RustTokenKind::Lifetime,
                    line: start_line,
                    byte_start: start,
                    byte_end: end_pos,
                });
                pos = end_pos;
                continue;
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Punct('\''),
                line: start_line,
                byte_start: start,
                byte_end: start + 1,
            });
            pos += 1;
            continue;
        }

        // Raw identifier: `r#ident`
        if b == b'r'
            && bytes.get(pos + 1) == Some(&b'#')
            && bytes
                .get(pos + 2)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
        {
            let start = pos;
            let mut end_pos = pos + 3;
            while end_pos < len
                && (bytes[end_pos].is_ascii_alphanumeric() || bytes[end_pos] == b'_')
            {
                end_pos += 1;
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Ident(source[start + 2..end_pos].to_owned()),
                line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            continue;
        }

        // Identifiers / keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = pos;
            let mut end_pos = pos + 1;
            while end_pos < len
                && (bytes[end_pos].is_ascii_alphanumeric() || bytes[end_pos] == b'_')
            {
                end_pos += 1;
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Ident(source[start..end_pos].to_owned()),
                line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            continue;
        }

        // Numeric literals (careful not to consume `..` range operator)
        if b.is_ascii_digit() {
            let start = pos;
            let mut end_pos = pos + 1;
            while end_pos < len {
                let nb = bytes[end_pos];
                match nb {
                    b'_' => end_pos += 1,
                    c if c.is_ascii_alphanumeric() => end_pos += 1,
                    b'.' if bytes
                        .get(end_pos + 1)
                        .is_some_and(|after| after.is_ascii_digit()) =>
                    {
                        end_pos += 1;
                    }
                    _ => break,
                }
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            continue;
        }

        // Single character punctuation (UTF-8 safe)
        if let Some(ch) = source[pos..].chars().next() {
            let step = ch.len_utf8();
            tokens.push(RustToken {
                kind: RustTokenKind::Punct(ch),
                line,
                byte_start: pos,
                byte_end: pos + step,
            });
            pos += step;
        } else {
            pos += 1;
        }
    }

    tokens
}

fn try_scan_rust_raw_string(bytes: &[u8], pos: usize, start_line: usize) -> Option<(usize, usize)> {
    let len = bytes.len();
    let r_pos = if bytes.get(pos) == Some(&b'r') {
        pos
    } else if (bytes.get(pos) == Some(&b'b') || bytes.get(pos) == Some(&b'c'))
        && bytes.get(pos + 1) == Some(&b'r')
    {
        pos + 1
    } else {
        return None;
    };

    let mut cur = r_pos + 1;
    let mut hashes = 0usize;
    while cur < len && bytes[cur] == b'#' {
        hashes += 1;
        cur += 1;
    }
    if bytes.get(cur) != Some(&b'"') {
        return None;
    }
    cur += 1;

    let mut line = start_line;
    while cur < len {
        if bytes[cur] == b'\n' {
            line += 1;
            cur += 1;
            continue;
        }
        if bytes[cur] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && bytes.get(cur + 1 + matched) == Some(&b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some((cur + 1 + hashes, line));
            }
        }
        cur += 1;
    }
    Some((len, line))
}

fn scan_quoted_string(bytes: &[u8], open_quote: usize, start_line: usize) -> (usize, usize) {
    let len = bytes.len();
    let mut cur = open_quote + 1;
    let mut line = start_line;
    let mut escaped = false;

    while cur < len {
        let b = bytes[cur];
        if b == b'\n' {
            line += 1;
        }
        if escaped {
            escaped = false;
            cur += 1;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            cur += 1;
            continue;
        }
        if b == b'"' {
            return (cur + 1, line);
        }
        cur += 1;
    }
    (len, line)
}

fn scan_rust_char_literal(source: &str, open_quote: usize) -> Option<usize> {
    let after = source.get(open_quote + 1..)?;
    let mut chars = after.char_indices();
    let (_, first) = chars.next()?;
    if first == '\'' || first == '\n' || first == '\r' {
        return None;
    }
    if first == '\\' {
        let (_, esc) = chars.next()?;
        if let Some((idx, ch)) = chars.next()
            && ch == '\''
        {
            return Some(open_quote + 1 + idx + 1);
        }
        if esc == 'x' || esc == 'u' || esc.is_ascii_digit() {
            for (idx, ch) in chars {
                if idx > 16 || ch == '\n' || ch.is_whitespace() {
                    return None;
                }
                if ch == '\'' {
                    return Some(open_quote + 1 + idx + 1);
                }
            }
        }
        return None;
    }
    let (next_idx, second) = chars.next()?;
    if second == '\'' {
        Some(open_quote + 1 + next_idx + 1)
    } else {
        None
    }
}

fn rust_is_ident(tok: &RustToken, name: &str) -> bool {
    matches!(&tok.kind, RustTokenKind::Ident(s) if s == name)
}

fn rust_is_punct(tok: &RustToken, ch: char) -> bool {
    matches!(tok.kind, RustTokenKind::Punct(c) if c == ch)
}

fn rust_adjacent_punct_pair(tokens: &[RustToken], idx: usize, first: char, second: char) -> bool {
    match (tokens.get(idx), tokens.get(idx + 1)) {
        (Some(a), Some(b)) => {
            rust_is_punct(a, first) && rust_is_punct(b, second) && a.byte_end == b.byte_start
        }
        _ => false,
    }
}

fn skip_rust_balanced(
    tokens: &[RustToken],
    open_idx: usize,
    end: usize,
    open_ch: char,
    close_ch: char,
) -> usize {
    if open_idx >= end {
        return end;
    }
    if !tokens
        .get(open_idx)
        .is_some_and(|t| rust_is_punct(t, open_ch))
    {
        return open_idx + 1;
    }
    let mut depth = 0usize;
    let mut idx = open_idx;
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            if rust_is_punct(tok, open_ch) {
                depth += 1;
            } else if rust_is_punct(tok, close_ch) {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return idx + 1;
                }
            }
        }
        idx += 1;
    }
    end
}

fn skip_rust_angle_group(tokens: &[RustToken], open_idx: usize, end: usize) -> usize {
    if open_idx >= end || !tokens.get(open_idx).is_some_and(|t| rust_is_punct(t, '<')) {
        return open_idx;
    }
    let mut angle_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut idx = open_idx;

    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => paren_depth += 1,
                RustTokenKind::Punct(')') => paren_depth = paren_depth.saturating_sub(1),
                RustTokenKind::Punct('[') => bracket_depth += 1,
                RustTokenKind::Punct(']') => bracket_depth = bracket_depth.saturating_sub(1),
                RustTokenKind::Punct('{') => brace_depth += 1,
                RustTokenKind::Punct('}') => brace_depth = brace_depth.saturating_sub(1),
                RustTokenKind::Punct('<')
                    if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
                {
                    angle_depth += 1;
                }
                RustTokenKind::Punct('>')
                    if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
                {
                    // Do not treat `->` or `=>` as closing angle bracket
                    let is_arrow = idx > open_idx
                        && (rust_adjacent_punct_pair(tokens, idx - 1, '-', '>')
                            || rust_adjacent_punct_pair(tokens, idx - 1, '=', '>'));
                    if !is_arrow {
                        angle_depth = angle_depth.saturating_sub(1);
                        if angle_depth == 0 {
                            return idx + 1;
                        }
                    }
                }
                _ => {}
            }
        }
        idx += 1;
    }
    end
}

fn skip_rust_attributes(tokens: &[RustToken], mut idx: usize, end: usize) -> usize {
    while idx < end {
        if tokens.get(idx).is_some_and(|t| rust_is_punct(t, '#')) {
            if tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '[')) {
                idx = skip_rust_balanced(tokens, idx + 1, end, '[', ']');
                continue;
            }
            if tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '!'))
                && tokens.get(idx + 2).is_some_and(|t| rust_is_punct(t, '['))
            {
                idx = skip_rust_balanced(tokens, idx + 2, end, '[', ']');
                continue;
            }
        }
        break;
    }
    idx
}

fn skip_rust_visibility(tokens: &[RustToken], idx: usize, end: usize) -> usize {
    if idx < end && tokens.get(idx).is_some_and(|t| rust_is_ident(t, "pub")) {
        let next = idx + 1;
        if next < end && tokens.get(next).is_some_and(|t| rust_is_punct(t, '(')) {
            return skip_rust_balanced(tokens, next, end, '(', ')');
        }
        return next;
    }
    idx
}

fn skip_rust_until_semi_or_block(tokens: &[RustToken], mut idx: usize, end: usize) -> usize {
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => {
                    return skip_rust_balanced(tokens, idx, end, '{', '}');
                }
                RustTokenKind::Punct(';') => {
                    return idx + 1;
                }
                _ => {}
            }
        }
        idx += 1;
    }
    end
}

fn skip_rust_until_semi(tokens: &[RustToken], mut idx: usize, end: usize) -> usize {
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => {
                    idx = skip_rust_balanced(tokens, idx, end, '{', '}');
                    continue;
                }
                RustTokenKind::Punct(';') => {
                    return idx + 1;
                }
                _ => {}
            }
        }
        idx += 1;
    }
    end
}

fn find_rust_top_level_brace_or_semi(
    tokens: &[RustToken],
    start: usize,
    end: usize,
) -> Option<usize> {
    let mut idx = start;
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') | RustTokenKind::Punct(';') => {
                    return Some(idx);
                }
                _ => {}
            }
        }
        idx += 1;
    }
    None
}

fn find_rust_top_level_brace(tokens: &[RustToken], start: usize, end: usize) -> Option<usize> {
    let mut idx = start;
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => return Some(idx),
                _ => {}
            }
        }
        idx += 1;
    }
    None
}

fn reconstruct_rust_tokens(source: &str, tokens: &[RustToken]) -> String {
    let mut out = String::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if idx > 0
            && let Some(prev) = tokens.get(idx - 1)
            && tok.byte_start > prev.byte_end
        {
            out.push(' ');
        }
        if let Some(slice) = source.get(tok.byte_start..tok.byte_end) {
            out.push_str(slice);
        }
    }
    out.trim().to_owned()
}

fn split_rust_token_commas(tokens: &[RustToken]) -> Vec<&[RustToken]> {
    let mut parts = Vec::new();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut angle_depth = 0usize;
    let mut start = 0usize;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            RustTokenKind::Punct('(') => paren_depth += 1,
            RustTokenKind::Punct(')') => paren_depth = paren_depth.saturating_sub(1),
            RustTokenKind::Punct('[') => bracket_depth += 1,
            RustTokenKind::Punct(']') => bracket_depth = bracket_depth.saturating_sub(1),
            RustTokenKind::Punct('{') => brace_depth += 1,
            RustTokenKind::Punct('}') => brace_depth = brace_depth.saturating_sub(1),
            RustTokenKind::Punct('<')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                angle_depth += 1;
            }
            RustTokenKind::Punct('>')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                let is_arrow = idx > 0
                    && (rust_adjacent_punct_pair(tokens, idx - 1, '-', '>')
                        || rust_adjacent_punct_pair(tokens, idx - 1, '=', '>'));
                if !is_arrow {
                    angle_depth = angle_depth.saturating_sub(1);
                }
            }
            RustTokenKind::Punct(',')
                if paren_depth == 0
                    && bracket_depth == 0
                    && brace_depth == 0
                    && angle_depth == 0 =>
            {
                parts.push(&tokens[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < tokens.len() {
        parts.push(&tokens[start..]);
    }
    parts
}

fn find_rust_top_level_colon(tokens: &[RustToken]) -> Option<usize> {
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut angle_depth = 0usize;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            RustTokenKind::Punct('(') => paren_depth += 1,
            RustTokenKind::Punct(')') => paren_depth = paren_depth.saturating_sub(1),
            RustTokenKind::Punct('[') => bracket_depth += 1,
            RustTokenKind::Punct(']') => bracket_depth = bracket_depth.saturating_sub(1),
            RustTokenKind::Punct('{') => brace_depth += 1,
            RustTokenKind::Punct('}') => brace_depth = brace_depth.saturating_sub(1),
            RustTokenKind::Punct('<')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                angle_depth += 1;
            }
            RustTokenKind::Punct('>')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                let is_arrow = idx > 0
                    && (rust_adjacent_punct_pair(tokens, idx - 1, '-', '>')
                        || rust_adjacent_punct_pair(tokens, idx - 1, '=', '>'));
                if !is_arrow {
                    angle_depth = angle_depth.saturating_sub(1);
                }
            }
            RustTokenKind::Punct(':')
                if paren_depth == 0
                    && bracket_depth == 0
                    && brace_depth == 0
                    && angle_depth == 0 =>
            {
                let is_double_colon = rust_adjacent_punct_pair(tokens, idx, ':', ':')
                    || (idx > 0 && rust_adjacent_punct_pair(tokens, idx - 1, ':', ':'));
                if !is_double_colon {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn lift_rust_source(source: &str, ctx: &mut LiftContext) {
    let tokens = tokenize_rust(source);
    parse_rust_items(source, &tokens, 0, tokens.len(), None, ctx);
}

fn parse_rust_items(
    source: &str,
    tokens: &[RustToken],
    start: usize,
    end: usize,
    impl_self_ty: Option<&str>,
    ctx: &mut LiftContext,
) {
    let mut idx = start;
    while idx < end {
        let iter_start = idx;
        idx = skip_rust_attributes(tokens, idx, end);
        if idx >= end {
            break;
        }
        if tokens.get(idx).is_some_and(|t| rust_is_punct(t, ';')) {
            idx += 1;
            continue;
        }

        let item_line = tokens.get(idx).map_or(1, |t| t.line);
        idx = skip_rust_visibility(tokens, idx, end);
        if idx >= end {
            break;
        }

        // Parse optional item qualifiers: `default`, `const` (only before fn/unsafe/async/extern),
        // `async`, `unsafe`, `extern ["ABI"]`.
        let mut is_unsafe = false;
        let mut unsafe_line = item_line;
        let mut is_extern = false;

        while let Some(tok) = tokens.get(idx) {
            if rust_is_ident(tok, "default") {
                idx += 1;
                continue;
            }
            if rust_is_ident(tok, "const") {
                let next_is_fn_mod = tokens.get(idx + 1).is_some_and(|n| {
                    rust_is_ident(n, "fn")
                        || rust_is_ident(n, "unsafe")
                        || rust_is_ident(n, "async")
                        || rust_is_ident(n, "extern")
                });
                if next_is_fn_mod {
                    idx += 1;
                    continue;
                }
                break;
            }
            if rust_is_ident(tok, "async") {
                idx += 1;
                continue;
            }
            if rust_is_ident(tok, "unsafe") {
                is_unsafe = true;
                unsafe_line = tok.line;
                idx += 1;
                continue;
            }
            if rust_is_ident(tok, "extern") {
                is_extern = true;
                idx += 1;
                if tokens
                    .get(idx)
                    .is_some_and(|n| matches!(n.kind, RustTokenKind::Literal))
                {
                    idx += 1;
                }
                continue;
            }
            break;
        }

        let Some(head) = tokens.get(idx) else {
            break;
        };

        // `extern "C" { ... }` FFI block
        if is_extern && rust_is_punct(head, '{') {
            let _ = ctx.record_hole(
                item_line,
                &ctx.module_name.clone(),
                "extern FFI block requires manual verification",
            );
            idx = skip_rust_balanced(tokens, idx, end, '{', '}');
            continue;
        }

        // `struct`
        if rust_is_ident(head, "struct") {
            idx = parse_rust_struct_tokens(source, tokens, idx, end, ctx);
            continue;
        }

        // `enum`
        if rust_is_ident(head, "enum") {
            idx = parse_rust_enum_tokens(tokens, idx, end, ctx);
            continue;
        }

        // `fn`
        if rust_is_ident(head, "fn") {
            idx = parse_rust_fn_tokens(
                source,
                tokens,
                idx,
                end,
                item_line,
                is_unsafe,
                unsafe_line,
                is_extern,
                impl_self_ty,
                ctx,
            );
            continue;
        }

        // `impl`
        if rust_is_ident(head, "impl") {
            idx = parse_rust_impl_tokens(source, tokens, idx, end, is_unsafe, unsafe_line, ctx);
            continue;
        }

        // `trait`
        if rust_is_ident(head, "trait") {
            idx = parse_rust_trait_tokens(source, tokens, idx, end, is_unsafe, unsafe_line, ctx);
            continue;
        }

        // `mod`
        if rust_is_ident(head, "mod") {
            let mut cur = idx + 1;
            if tokens
                .get(cur)
                .is_some_and(|t| matches!(t.kind, RustTokenKind::Ident(_)))
            {
                cur += 1;
            }
            if tokens.get(cur).is_some_and(|t| rust_is_punct(t, '{')) {
                let block_end = skip_rust_balanced(tokens, cur, end, '{', '}');
                if block_end > cur + 1 {
                    parse_rust_items(source, tokens, cur + 1, block_end - 1, None, ctx);
                }
                idx = block_end;
            } else {
                idx = skip_rust_until_semi(tokens, cur, end);
            }
            continue;
        }

        // `static [mut]`
        if rust_is_ident(head, "static") {
            if tokens.get(idx + 1).is_some_and(|t| rust_is_ident(t, "mut")) {
                let _ = ctx.record_hole(
                    item_line,
                    &ctx.module_name.clone(),
                    "global mutable static requires explicit state ownership",
                );
            }
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }

        // `macro_rules! name { ... }`
        if rust_is_ident(head, "macro_rules")
            && tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '!'))
        {
            let macro_name = match tokens.get(idx + 2).map(|t| &t.kind) {
                Some(RustTokenKind::Ident(s)) => s.clone(),
                _ => ctx.module_name.clone(),
            };
            let _ = ctx.record_hole(
                head.line,
                &macro_name,
                "macro_rules definition cannot be losslessly lifted",
            );
            let mut cur = idx + 2;
            if tokens
                .get(cur)
                .is_some_and(|t| matches!(t.kind, RustTokenKind::Ident(_)))
            {
                cur += 1;
            }
            idx = skip_rust_macro_tail(tokens, cur, end);
            continue;
        }

        // `use`, `type`, `const`
        if rust_is_ident(head, "use") || rust_is_ident(head, "type") || rust_is_ident(head, "const")
        {
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }

        // Top-level macro invocation: `path::to::macro!(...)` / `[...]` / `{...}`
        if let Some((macro_name, macro_line, after_bang)) =
            match_rust_macro_invocation_head(tokens, idx, end)
        {
            let _ = ctx.record_hole(
                macro_line,
                &macro_name,
                "macro invocation cannot be losslessly lifted",
            );
            idx = skip_rust_macro_tail(tokens, after_bang, end);
            continue;
        }

        // Stray unsafe block at item level
        if is_unsafe && rust_is_punct(head, '{') {
            let _ = ctx.record_hole(
                unsafe_line,
                &ctx.module_name.clone(),
                "unsafe block requires manual verification",
            );
            idx = skip_rust_balanced(tokens, idx, end, '{', '}');
            continue;
        }

        idx = skip_rust_until_semi_or_block(tokens, idx, end);
        if idx <= iter_start {
            idx = iter_start + 1;
        }
    }
}

fn match_rust_macro_invocation_head(
    tokens: &[RustToken],
    start: usize,
    end: usize,
) -> Option<(String, usize, usize)> {
    let mut cur = start;
    let mut last_ident: Option<(String, usize)> = None;
    while cur < end {
        if let Some(tok) = tokens.get(cur)
            && let RustTokenKind::Ident(name) = &tok.kind
        {
            last_ident = Some((name.clone(), tok.line));
            cur += 1;
            if rust_adjacent_punct_pair(tokens, cur, ':', ':') {
                cur += 2;
                continue;
            }
            break;
        }
        return None;
    }
    let (name, line) = last_ident?;
    if tokens.get(cur).is_some_and(|t| rust_is_punct(t, '!')) {
        let after_bang = cur + 1;
        if tokens.get(after_bang).is_some_and(|t| {
            rust_is_punct(t, '(') || rust_is_punct(t, '[') || rust_is_punct(t, '{')
        }) {
            return Some((name, line, after_bang));
        }
    }
    None
}

fn skip_rust_macro_tail(tokens: &[RustToken], open_idx: usize, end: usize) -> usize {
    let after = match tokens.get(open_idx).map(|t| &t.kind) {
        Some(RustTokenKind::Punct('(')) => skip_rust_balanced(tokens, open_idx, end, '(', ')'),
        Some(RustTokenKind::Punct('[')) => skip_rust_balanced(tokens, open_idx, end, '[', ']'),
        Some(RustTokenKind::Punct('{')) => skip_rust_balanced(tokens, open_idx, end, '{', '}'),
        _ => skip_rust_until_semi(tokens, open_idx, end),
    };
    if after < end && tokens.get(after).is_some_and(|t| rust_is_punct(t, ';')) {
        after + 1
    } else {
        after
    }
}

fn parse_rust_struct_tokens(
    source: &str,
    tokens: &[RustToken],
    struct_kw_idx: usize,
    end: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = struct_kw_idx + 1;
    let name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            s.clone()
        }
        _ => return skip_rust_until_semi_or_block(tokens, cur, end),
    };
    let clean_name = sanitize_type_name(&name);

    // Optional generics `<...>`
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    let mut fields = Vec::new();

    // Tuple struct: `struct Name<T>(pub T, u64) where ...;`
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '(')) {
        let close_after = skip_rust_balanced(tokens, cur, end, '(', ')');
        if close_after > cur + 1 {
            let inner = &tokens[cur + 1..close_after - 1];
            for (pos, part) in split_rust_token_commas(inner).into_iter().enumerate() {
                let mut fidx = skip_rust_attributes(part, 0, part.len());
                fidx = skip_rust_visibility(part, fidx, part.len());
                if fidx < part.len() {
                    let field_line = part.get(fidx).map_or(1, |t| t.line);
                    let raw_ty = reconstruct_rust_tokens(source, &part[fidx..]);
                    if !raw_ty.is_empty() {
                        let ty = ctx.canonicalize_type(&raw_ty, field_line, &clean_name);
                        fields.push(LiftedField {
                            name: format!("f{pos}"),
                            ty,
                        });
                    }
                }
            }
        }
        ctx.types.push(LiftedTypeDecl {
            name: clean_name,
            fields,
            invariants: Vec::new(),
        });
        return skip_rust_until_semi(tokens, close_after, end);
    }

    // Optional `where` clause before `{` or `;`
    let Some(delim_idx) = find_rust_top_level_brace_or_semi(tokens, cur, end) else {
        ctx.types.push(LiftedTypeDecl {
            name: clean_name,
            fields,
            invariants: Vec::new(),
        });
        return end;
    };

    if tokens.get(delim_idx).is_some_and(|t| rust_is_punct(t, ';')) {
        ctx.types.push(LiftedTypeDecl {
            name: clean_name,
            fields,
            invariants: Vec::new(),
        });
        return delim_idx + 1;
    }

    // Named-field struct `{ ... }`
    let block_end = skip_rust_balanced(tokens, delim_idx, end, '{', '}');
    if block_end > delim_idx + 1 {
        let inner = &tokens[delim_idx + 1..block_end - 1];
        for part in split_rust_token_commas(inner) {
            let mut fidx = skip_rust_attributes(part, 0, part.len());
            fidx = skip_rust_visibility(part, fidx, part.len());
            if fidx >= part.len() {
                continue;
            }
            let field_slice = &part[fidx..];
            if let Some(colon_pos) = find_rust_top_level_colon(field_slice) {
                let name_tokens = &field_slice[..colon_pos];
                let ty_tokens = &field_slice[colon_pos + 1..];
                let raw_fname = reconstruct_rust_tokens(source, name_tokens);
                let raw_fty = reconstruct_rust_tokens(source, ty_tokens);
                let field_line = field_slice.first().map_or(1, |t| t.line);
                let fname = sanitize_gift_ident(&raw_fname);
                if !fname.is_empty() && !raw_fty.is_empty() {
                    let ty = ctx.canonicalize_type(&raw_fty, field_line, &clean_name);
                    fields.push(LiftedField { name: fname, ty });
                }
            }
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
    block_end
}

fn parse_rust_enum_tokens(
    tokens: &[RustToken],
    enum_kw_idx: usize,
    end: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = enum_kw_idx + 1;
    let name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            s.clone()
        }
        _ => return skip_rust_until_semi_or_block(tokens, cur, end),
    };

    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    ctx.types.push(LiftedTypeDecl {
        name: sanitize_type_name(&name),
        fields: vec![LiftedField {
            name: "tag".to_owned(),
            ty: "Int".to_owned(),
        }],
        invariants: Vec::new(),
    });

    match find_rust_top_level_brace_or_semi(tokens, cur, end) {
        Some(delim_idx) if tokens.get(delim_idx).is_some_and(|t| rust_is_punct(t, '{')) => {
            skip_rust_balanced(tokens, delim_idx, end, '{', '}')
        }
        Some(delim_idx) => delim_idx + 1,
        None => end,
    }
}

fn parse_rust_impl_tokens(
    source: &str,
    tokens: &[RustToken],
    impl_kw_idx: usize,
    end: usize,
    is_unsafe: bool,
    unsafe_line: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = impl_kw_idx + 1;
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    let Some(brace_idx) = find_rust_top_level_brace(tokens, cur, end) else {
        if is_unsafe {
            let _ = ctx.record_hole(
                unsafe_line,
                &ctx.module_name.clone(),
                "unsafe impl block requires manual verification",
            );
        }
        return end;
    };

    let target_ty = extract_rust_impl_target_type(tokens, cur, brace_idx);
    if is_unsafe {
        let sym = target_ty
            .as_deref()
            .unwrap_or(ctx.module_name.as_str())
            .to_owned();
        let _ = ctx.record_hole(
            unsafe_line,
            &sym,
            "unsafe impl block requires manual verification",
        );
    }

    let block_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
    if block_end > brace_idx + 1 {
        parse_rust_items(
            source,
            tokens,
            brace_idx + 1,
            block_end - 1,
            target_ty.as_deref(),
            ctx,
        );
    }
    block_end
}

fn extract_rust_impl_target_type(
    tokens: &[RustToken],
    start: usize,
    brace_idx: usize,
) -> Option<String> {
    // Stop before any top-level `where` clause
    let mut header_end = start;
    while header_end < brace_idx {
        if let Some(tok) = tokens.get(header_end) {
            if rust_is_ident(tok, "where") {
                break;
            }
            if rust_is_punct(tok, '<') {
                header_end = skip_rust_angle_group(tokens, header_end, brace_idx);
                continue;
            }
            if rust_is_punct(tok, '(') {
                header_end = skip_rust_balanced(tokens, header_end, brace_idx, '(', ')');
                continue;
            }
        }
        header_end += 1;
    }

    // Look for top-level `for` (trait impl `impl Trait for TargetType`)
    let mut scan = start;
    let mut target_start = start;
    while scan < header_end {
        if let Some(tok) = tokens.get(scan) {
            if rust_is_punct(tok, '<') {
                scan = skip_rust_angle_group(tokens, scan, header_end);
                continue;
            }
            if rust_is_punct(tok, '(') {
                scan = skip_rust_balanced(tokens, scan, header_end, '(', ')');
                continue;
            }
            if rust_is_ident(tok, "for") {
                target_start = scan + 1;
                break;
            }
        }
        scan += 1;
    }

    // Find the last path segment identifier before any `<` in the target type
    let mut last_ident: Option<String> = None;
    let mut idx = target_start;
    while idx < header_end {
        if let Some(tok) = tokens.get(idx) {
            match &tok.kind {
                RustTokenKind::Punct('&') | RustTokenKind::Lifetime => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) if s == "mut" || s == "dyn" => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) => {
                    last_ident = Some(s.clone());
                    idx += 1;
                    if rust_adjacent_punct_pair(tokens, idx, ':', ':') {
                        idx += 2;
                        continue;
                    }
                    break;
                }
                _ => break,
            }
        }
        idx += 1;
    }

    last_ident.map(|name| sanitize_type_name(&name))
}

fn parse_rust_trait_tokens(
    source: &str,
    tokens: &[RustToken],
    trait_kw_idx: usize,
    end: usize,
    is_unsafe: bool,
    unsafe_line: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = trait_kw_idx + 1;
    let trait_name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            sanitize_type_name(s)
        }
        _ => ctx.module_name.clone(),
    };

    if is_unsafe {
        let _ = ctx.record_hole(
            unsafe_line,
            &trait_name,
            "unsafe trait declaration requires manual verification",
        );
    }

    match find_rust_top_level_brace_or_semi(tokens, cur, end) {
        Some(delim_idx) if tokens.get(delim_idx).is_some_and(|t| rust_is_punct(t, '{')) => {
            let block_end = skip_rust_balanced(tokens, delim_idx, end, '{', '}');
            if block_end > delim_idx + 1 {
                parse_rust_items(
                    source,
                    tokens,
                    delim_idx + 1,
                    block_end - 1,
                    Some(&trait_name),
                    ctx,
                );
            }
            block_end
        }
        Some(delim_idx) => delim_idx + 1,
        None => end,
    }
}

fn parse_rust_fn_tokens(
    source: &str,
    tokens: &[RustToken],
    fn_kw_idx: usize,
    end: usize,
    item_line: usize,
    is_unsafe: bool,
    unsafe_line: usize,
    is_extern: bool,
    impl_self_ty: Option<&str>,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = fn_kw_idx + 1;
    let fn_name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            s.clone()
        }
        _ => return skip_rust_until_semi_or_block(tokens, cur, end),
    };
    let clean_fn_name = sanitize_gift_ident(&fn_name);

    // Optional generics `<...>`
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    // Parameter list `(...)`
    let mut params = Vec::new();
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '(')) {
        let close_after = skip_rust_balanced(tokens, cur, end, '(', ')');
        if close_after > cur + 1 {
            let param_tokens = &tokens[cur + 1..close_after - 1];
            for part in split_rust_token_commas(param_tokens) {
                let pidx = skip_rust_attributes(part, 0, part.len());
                if pidx >= part.len() {
                    continue;
                }
                let pslice = &part[pidx..];
                if is_rust_self_param(pslice) {
                    params.push(LiftedParam {
                        name: "self_state".to_owned(),
                        ty: impl_self_ty.unwrap_or("Int").to_owned(),
                    });
                    continue;
                }
                if let Some(colon_pos) = find_rust_top_level_colon(pslice) {
                    let pat_tokens = &pslice[..colon_pos];
                    let ty_tokens = &pslice[colon_pos + 1..];
                    let param_line = pslice.first().map_or(item_line, |t| t.line);
                    let pname = extract_rust_param_ident(pat_tokens);
                    let raw_ty = reconstruct_rust_tokens(source, ty_tokens);
                    let ty = ctx.canonicalize_type(&raw_ty, param_line, &clean_fn_name);
                    params.push(LiftedParam {
                        name: sanitize_gift_ident(&pname),
                        ty,
                    });
                }
            }
        }
        cur = close_after;
    }

    // Optional return type `-> Type` up to `where`, `{`, or `;`
    let mut return_type = None;
    if rust_adjacent_punct_pair(tokens, cur, '-', '>') {
        let ret_start = cur + 2;
        let mut ret_end = ret_start;
        while ret_end < end {
            if let Some(tok) = tokens.get(ret_end) {
                if rust_is_ident(tok, "where") || rust_is_punct(tok, '{') || rust_is_punct(tok, ';')
                {
                    break;
                }
                if rust_is_punct(tok, '(') {
                    ret_end = skip_rust_balanced(tokens, ret_end, end, '(', ')');
                    continue;
                }
                if rust_is_punct(tok, '[') {
                    ret_end = skip_rust_balanced(tokens, ret_end, end, '[', ']');
                    continue;
                }
                if rust_is_punct(tok, '<') {
                    ret_end = skip_rust_angle_group(tokens, ret_end, end);
                    continue;
                }
            }
            ret_end += 1;
        }
        let raw_ret = reconstruct_rust_tokens(source, &tokens[ret_start..ret_end]);
        let ret_line = tokens.get(ret_start).map_or(item_line, |t| t.line);
        if !raw_ret.is_empty() && raw_ret != "()" {
            return_type = Some(ctx.canonicalize_type(&raw_ret, ret_line, &clean_fn_name));
        }
        cur = ret_end;
    }

    // Optional `where` clause up to `{` or `;`
    let Some(body_delim) = find_rust_top_level_brace_or_semi(tokens, cur, end) else {
        return end;
    };

    let mut body = Vec::new();
    if is_unsafe {
        body.push(ctx.record_hole(
            unsafe_line,
            &clean_fn_name,
            "unsafe function declaration requires manual verification",
        ));
    }
    if is_extern {
        body.push(ctx.record_hole(
            item_line,
            &clean_fn_name,
            "extern FFI function declaration requires manual verification",
        ));
    }

    let next_idx = if tokens
        .get(body_delim)
        .is_some_and(|t| rust_is_punct(t, '{'))
    {
        let block_end = skip_rust_balanced(tokens, body_delim, end, '{', '}');
        if block_end > body_delim + 1 {
            let mut lifted = lift_rust_body_tokens(
                source,
                tokens,
                body_delim + 1,
                block_end - 1,
                &clean_fn_name,
                ctx,
            );
            body.append(&mut lifted);
        }
        block_end
    } else {
        body.push(ctx.record_hole(
            item_line,
            &clean_fn_name,
            "trait method declaration without body requires implementation",
        ));
        body_delim + 1
    };

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });

    next_idx
}

fn is_rust_self_param(tokens: &[RustToken]) -> bool {
    let mut idx = 0usize;
    while idx < tokens.len() {
        if let Some(tok) = tokens.get(idx) {
            match &tok.kind {
                RustTokenKind::Punct('&') | RustTokenKind::Lifetime => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) if s == "mut" => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) if s == "self" => {
                    return idx + 1 == tokens.len();
                }
                _ => return false,
            }
        }
        idx += 1;
    }
    false
}

fn extract_rust_param_ident(pat_tokens: &[RustToken]) -> String {
    for tok in pat_tokens {
        if let RustTokenKind::Ident(name) = &tok.kind
            && name != "mut"
            && name != "ref"
        {
            return name.clone();
        }
    }
    "arg".to_owned()
}

fn lift_rust_body_tokens(
    source: &str,
    tokens: &[RustToken],
    start: usize,
    end: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedStmt> {
    let mut out = Vec::new();
    let mut idx = start;

    while idx < end {
        let iter_start = idx;
        idx = skip_rust_attributes(tokens, idx, end);
        if idx >= end {
            break;
        }
        if tokens.get(idx).is_some_and(|t| rust_is_punct(t, ';')) {
            idx += 1;
            continue;
        }

        let Some(head) = tokens.get(idx) else {
            break;
        };
        let stmt_line = head.line;

        // Nested bare block `{ ... }`
        if rust_is_punct(head, '{') {
            let block_end = skip_rust_balanced(tokens, idx, end, '{', '}');
            if block_end > idx + 1 {
                let mut inner =
                    lift_rust_body_tokens(source, tokens, idx + 1, block_end - 1, symbol, ctx);
                out.append(&mut inner);
            }
            idx = block_end;
            continue;
        }

        // `unsafe { ... }`
        if rust_is_ident(head, "unsafe")
            && tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '{'))
        {
            let block_end = skip_rust_balanced(tokens, idx + 1, end, '{', '}');
            out.push(ctx.record_hole(
                stmt_line,
                symbol,
                "unsafe block requires manual verification",
            ));
            idx = block_end;
            continue;
        }

        // `loop { ... }`
        if rust_is_ident(head, "loop") && tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '{'))
        {
            let block_end = skip_rust_balanced(tokens, idx + 1, end, '{', '}');
            out.push(ctx.record_hole(
                stmt_line,
                symbol,
                "unbounded loop requires explicit finite bound",
            ));
            idx = block_end;
            continue;
        }

        // `while ... { ... }`
        if rust_is_ident(head, "while") {
            let next_idx = match find_rust_top_level_brace(tokens, idx + 1, end) {
                Some(brace_idx) => skip_rust_balanced(tokens, brace_idx, end, '{', '}'),
                None => end,
            };
            out.push(ctx.record_hole(
                stmt_line,
                symbol,
                "while loop requires explicit termination bound",
            ));
            idx = next_idx;
            continue;
        }

        // `for <var> in <iterable> { ... }`
        if rust_is_ident(head, "for")
            && let Some(brace_idx) = find_rust_top_level_brace(tokens, idx + 1, end)
        {
            let block_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
            let mut in_pos = None;
            let mut scan = idx + 1;
            while scan < brace_idx {
                if tokens.get(scan).is_some_and(|t| rust_is_ident(t, "in")) {
                    in_pos = Some(scan);
                    break;
                }
                scan += 1;
            }
            if let Some(in_idx) = in_pos {
                let var_raw = reconstruct_rust_tokens(source, &tokens[idx + 1..in_idx]);
                let iter_raw = reconstruct_rust_tokens(source, &tokens[in_idx + 1..brace_idx]);
                let body = if block_end > brace_idx + 1 {
                    lift_rust_body_tokens(source, tokens, brace_idx + 1, block_end - 1, symbol, ctx)
                } else {
                    Vec::new()
                };
                out.push(LiftedStmt::ForBounded {
                    var: sanitize_gift_ident(&var_raw),
                    iterable: sanitize_gift_expr(&iter_raw),
                    body,
                });
            } else {
                out.push(ctx.record_hole(
                    stmt_line,
                    symbol,
                    "for loop without static bound requires verification",
                ));
            }
            idx = block_end;
            continue;
        }

        // `if ... { ... } [else if ... { ... }] [else { ... }]`
        if rust_is_ident(head, "if") {
            let (stmt, next_idx) = lift_rust_if_chain_tokens(source, tokens, idx, end, symbol, ctx);
            out.push(stmt);
            idx = next_idx;
            continue;
        }

        // `match ... { ... }`
        if rust_is_ident(head, "match")
            && let Some(brace_idx) = find_rust_top_level_brace(tokens, idx + 1, end)
        {
            let block_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
            let (hole_line, reason) = detect_rust_tokens_risk(&tokens[idx..block_end]).unwrap_or((
                stmt_line,
                "match expression requires exhaustive pattern lifting",
            ));
            out.push(ctx.record_hole(hole_line, symbol, reason));
            idx = block_end;
            continue;
        }

        // Local `use` / `type` / `const`
        if rust_is_ident(head, "use") || rust_is_ident(head, "type") {
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }
        if rust_is_ident(head, "static") {
            if tokens.get(idx + 1).is_some_and(|t| rust_is_ident(t, "mut")) {
                out.push(ctx.record_hole(
                    stmt_line,
                    symbol,
                    "global mutable state requires explicit state passing",
                ));
            }
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }

        // General statement up to top-level `;` or end of block
        let (stmt_content_end, next_idx) = scan_rust_statement_end(tokens, idx, end);
        let stmt_tokens = &tokens[idx..stmt_content_end];
        if !stmt_tokens.is_empty() {
            let stmt_text = reconstruct_rust_tokens(source, stmt_tokens);

            // Check invariant macros first (`assert!`, `debug_assert!`, `assert_eq!`, `assert_ne!`, `invariant`)
            if let Some((kind, cond)) = extract_invariant_stmt(&stmt_text) {
                ctx.lifted_invariants += 1;
                out.push(LiftedStmt::Invariant {
                    kind,
                    condition: sanitize_gift_expr(&cond),
                });
            } else if let Some((risk_line, reason)) = detect_rust_tokens_risk(stmt_tokens) {
                out.push(ctx.record_hole(risk_line, symbol, reason));
            } else if stmt_text == "break" {
                out.push(LiftedStmt::Break);
            } else if stmt_text == "continue" {
                out.push(LiftedStmt::Continue);
            } else if let Some(ret_expr) = stmt_text.strip_prefix("return ") {
                out.push(LiftedStmt::Expr(sanitize_gift_expr(ret_expr.trim())));
            } else if stmt_text == "return" {
                // Unit return omitted
            } else if let Some((var_name, rhs)) =
                parse_local_binding(SourceDialect::Rust, &stmt_text)
            {
                out.push(LiftedStmt::Bind {
                    name: sanitize_gift_ident(&var_name),
                    value: sanitize_gift_expr(&rhs),
                });
            } else {
                out.push(LiftedStmt::Expr(sanitize_gift_expr(&stmt_text)));
            }
        }

        idx = if next_idx > iter_start {
            next_idx
        } else {
            iter_start + 1
        };
    }

    out
}

fn scan_rust_statement_end(tokens: &[RustToken], start: usize, end: usize) -> (usize, usize) {
    let mut cur = start;
    while cur < end {
        if let Some(tok) = tokens.get(cur) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    cur = skip_rust_balanced(tokens, cur, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    cur = skip_rust_balanced(tokens, cur, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => {
                    let after_brace = skip_rust_balanced(tokens, cur, end, '{', '}');
                    // Macro invocation with brace delimiter like `foo! { ... }` ends the statement
                    // unless followed by `;` or `.` or binary operator.
                    if cur > start && tokens.get(cur - 1).is_some_and(|t| rust_is_punct(t, '!')) {
                        if after_brace < end
                            && tokens
                                .get(after_brace)
                                .is_some_and(|t| rust_is_punct(t, ';'))
                        {
                            return (after_brace, after_brace + 1);
                        }
                        return (after_brace, after_brace);
                    }
                    cur = after_brace;
                    continue;
                }
                RustTokenKind::Punct(';') => {
                    return (cur, cur + 1);
                }
                _ => {}
            }
        }
        cur += 1;
    }
    (end, end)
}

fn lift_rust_if_chain_tokens(
    source: &str,
    tokens: &[RustToken],
    if_idx: usize,
    end: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> (LiftedStmt, usize) {
    let Some(brace_idx) = find_rust_top_level_brace(tokens, if_idx + 1, end) else {
        let line = tokens.get(if_idx).map_or(1, |t| t.line);
        return (
            ctx.record_hole(line, symbol, "malformed if expression without block"),
            end,
        );
    };

    let cond_tokens = &tokens[if_idx + 1..brace_idx];
    let cond = reconstruct_rust_tokens(source, cond_tokens);
    let then_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
    let then_branch = if then_end > brace_idx + 1 {
        lift_rust_body_tokens(source, tokens, brace_idx + 1, then_end - 1, symbol, ctx)
    } else {
        Vec::new()
    };

    let mut else_branch = Vec::new();
    let mut next_idx = then_end;

    if next_idx < end
        && tokens
            .get(next_idx)
            .is_some_and(|t| rust_is_ident(t, "else"))
    {
        let after_else = next_idx + 1;
        if after_else < end
            && tokens
                .get(after_else)
                .is_some_and(|t| rust_is_ident(t, "if"))
        {
            let (nested, after_nested) =
                lift_rust_if_chain_tokens(source, tokens, after_else, end, symbol, ctx);
            else_branch.push(nested);
            next_idx = after_nested;
        } else if after_else < end
            && tokens
                .get(after_else)
                .is_some_and(|t| rust_is_punct(t, '{'))
        {
            let else_end = skip_rust_balanced(tokens, after_else, end, '{', '}');
            if else_end > after_else + 1 {
                else_branch = lift_rust_body_tokens(
                    source,
                    tokens,
                    after_else + 1,
                    else_end - 1,
                    symbol,
                    ctx,
                );
            }
            next_idx = else_end;
        }
    }

    (
        LiftedStmt::When {
            condition: sanitize_gift_expr(&cond),
            then_branch,
            else_branch,
        },
        next_idx,
    )
}

fn detect_rust_tokens_risk(tokens: &[RustToken]) -> Option<(usize, &'static str)> {
    let len = tokens.len();
    for (idx, tok) in tokens.iter().enumerate() {
        // `unsafe` keyword
        if rust_is_ident(tok, "unsafe") {
            return Some((tok.line, "unsafe block requires manual verification"));
        }

        // `static mut`
        if rust_is_ident(tok, "static")
            && tokens.get(idx + 1).is_some_and(|n| rust_is_ident(n, "mut"))
        {
            return Some((
                tok.line,
                "global mutable state requires explicit state passing",
            ));
        }

        // Raw pointer types `*mut` / `*const`
        if rust_is_punct(tok, '*')
            && tokens
                .get(idx + 1)
                .is_some_and(|n| rust_is_ident(n, "mut") || rust_is_ident(n, "const"))
        {
            return Some((
                tok.line,
                "raw pointer operation requires manual verification",
            ));
        }

        // `.as_ptr(` / `.as_mut_ptr(`
        if rust_is_punct(tok, '.')
            && tokens
                .get(idx + 1)
                .is_some_and(|n| rust_is_ident(n, "as_ptr") || rust_is_ident(n, "as_mut_ptr"))
            && tokens.get(idx + 2).is_some_and(|n| rust_is_punct(n, '('))
        {
            return Some((
                tok.line,
                "raw pointer operation requires manual verification",
            ));
        }

        // `transmute` or `as *`
        if rust_is_ident(tok, "transmute")
            || (rust_is_ident(tok, "as")
                && tokens.get(idx + 1).is_some_and(|n| rust_is_punct(n, '*')))
        {
            return Some((tok.line, "unchecked cast requires manual verification"));
        }

        // `downcast_ref` / `downcast_mut`
        if rust_is_ident(tok, "downcast_ref") || rust_is_ident(tok, "downcast_mut") {
            return Some((
                tok.line,
                "dynamic reflection requires explicit typed dispatch",
            ));
        }

        // Fallible unwrapping calls without error handling
        if rust_is_punct(tok, '.')
            && tokens.get(idx + 1).is_some_and(|n| {
                rust_is_ident(n, concat!("un", "wrap")) || rust_is_ident(n, concat!("ex", "pect"))
            })
            && tokens.get(idx + 2).is_some_and(|n| rust_is_punct(n, '('))
        {
            return Some((
                tok.line,
                "fallible call without error handling requires verification",
            ));
        }

        // Explicit trap macro invocations
        if let RustTokenKind::Ident(name) = &tok.kind
            && tokens.get(idx + 1).is_some_and(|n| rust_is_punct(n, '!'))
            && tokens.get(idx + 2).is_some_and(|n| {
                rust_is_punct(n, '(') || rust_is_punct(n, '[') || rust_is_punct(n, '{')
            })
        {
            if name == concat!("pan", "ic")
                || name == concat!("unreach", "able")
                || name == concat!("to", "do")
                || name == concat!("unimple", "mented")
            {
                return Some((tok.line, "explicit trap call requires total fallback"));
            }
            return Some((tok.line, "macro invocation cannot be losslessly lifted"));
        }

        // Closure: `move |...|` or `|...|` / `||` in expression-start position
        if rust_is_ident(tok, "move") && tokens.get(idx + 1).is_some_and(|n| rust_is_punct(n, '|'))
        {
            return Some((tok.line, "closure capture cannot be losslessly lifted"));
        }
        if rust_is_punct(tok, '|') && is_rust_expr_start_before(tokens, idx) {
            // Zero-arg closure `|| expr`
            if rust_adjacent_punct_pair(tokens, idx, '|', '|') {
                return Some((tok.line, "closure capture cannot be losslessly lifted"));
            }
            // Parameterized closure `|a, b| expr`
            let mut scan = idx + 1;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut angle = 0usize;
            while scan < len {
                if let Some(st) = tokens.get(scan) {
                    match st.kind {
                        RustTokenKind::Punct('(') => paren += 1,
                        RustTokenKind::Punct(')') => paren = paren.saturating_sub(1),
                        RustTokenKind::Punct('[') => bracket += 1,
                        RustTokenKind::Punct(']') => bracket = bracket.saturating_sub(1),
                        RustTokenKind::Punct('<') => angle += 1,
                        RustTokenKind::Punct('>') => angle = angle.saturating_sub(1),
                        RustTokenKind::Punct(';') => break,
                        RustTokenKind::Punct('|') if paren == 0 && bracket == 0 && angle == 0 => {
                            return Some((tok.line, "closure capture cannot be losslessly lifted"));
                        }
                        _ => {}
                    }
                }
                scan += 1;
            }
        }
    }
    None
}

fn is_rust_expr_start_before(tokens: &[RustToken], idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    let Some(prev) = tokens.get(idx - 1) else {
        return true;
    };
    match &prev.kind {
        RustTokenKind::Punct(
            '=' | '(' | '[' | '{' | ',' | ';' | ':' | '>' | '+' | '-' | '*' | '/' | '&',
        ) => true,
        RustTokenKind::Ident(s) => {
            matches!(s.as_str(), "return" | "move" | "async" | "in" | "else")
        }
        _ => false,
    }
}
