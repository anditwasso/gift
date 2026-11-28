// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
// @adr(ADR-072, ADR-073, ADR-074)

//! Lossless canonical formatter and idempotence verifier for Gift P-1 (`ADR-074`).
//!
//! Guarantees:
//!
//!   Pure `std` only (zero external crate dependencies)
//!
//!   Deterministic execution with zero nondeterministic collections
//!
//!   100% lossless preservation of all `//` line comments, `///` doc comments,
//!   inline trailing comments, and blank-line paragraph separators
//!
//!   Canonical 2-space brace indentation, normalized operator spacing,
//!   zero trailing whitespace, and a single trailing LF newline
//!
//!   Canonical rewrite of legacy single-line `else { Err(.X)? }` guards to
//!   `ADR-074` concise `else .X`
//!
//!   Preserves pure-intent omitted `: Type` annotations on `Param`, `Field`,
//!   and `TypeFieldDecl` cleanly (never injecting redundant `: Int` noise)
//!
//!   Strict idempotence verification: `fmt(fmt(x)) == fmt(x)`

/// Canonical indentation width (2 ASCII spaces per nesting level, `ADR-074`).
pub const P1_CANONICAL_INDENT_SPACES: usize = 2;

/// Formats Gift P-1 source code into its lossless canonical representation (`ADR-074`).
///
/// Behavior:
///
///   Preserves 100% of `//` line comments, `///` doc comments, trailing comments,
///   and blank-line paragraph separators (collapsing runs of multiple blank lines
///   to a single blank line and trimming leading/trailing blank lines).
///
///   Applies canonical 2-space indentation driven by `{ ... }` brace nesting
///   (plus 1-level continuation indent for leading `|>` pipelines and multiline
///   sum-type `|` variants after `=`).
///
///   Normalizes operator spacing while preserving string, raw string, byte string,
///   triple-quoted multiline string, and char literals verbatim.
///
///   Rewrites legacy single-line `else { Err(.X)? }` (with optional payload args)
///   into `ADR-074` concise `else .X`.
///
///   Preserves pure-intent omitted `: Type` annotations on `Param`, `Field`, and
///   `TypeFieldDecl` (with or without `= Expr` defaults) without ever synthesizing
///   redundant `: Int` annotations.
///
///   Strips all trailing horizontal whitespace and guarantees exactly one trailing
///   `\n` for non-empty output (and `""` for empty or whitespace-only input).
pub fn format_p1_canonical(source: &str) -> String {
    let mut emitted: Vec<String> = Vec::new();
    let mut indent_depth: usize = 0;
    let mut consecutive_blanks: usize = 0;
    let mut in_triple_string = false;
    let mut after_sum_type_eq = false;

    for raw_line in source.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);

        if in_triple_string {
            emitted.push(line.to_string());
            if toggles_triple_quote_state(line, true) {
                in_triple_string = false;
            }
            consecutive_blanks = 0;
            after_sum_type_eq = false;
            continue;
        }

        if line.trim().is_empty() {
            if !emitted.is_empty() && consecutive_blanks == 0 {
                emitted.push(String::new());
                consecutive_blanks += 1;
            }
            after_sum_type_eq = false;
            continue;
        }

        consecutive_blanks = 0;
        let (code_slice, comment_slice, opens_triple) = split_code_and_comment(line);
        let trimmed_code = code_slice.trim();

        if trimmed_code.is_empty() {
            if let Some(comment) = comment_slice {
                let trimmed_comment = comment.trim_end_matches([' ', '\t']);
                let indent = " ".repeat(indent_depth.saturating_mul(P1_CANONICAL_INDENT_SPACES));
                emitted.push(format!("{indent}{trimmed_comment}"));
            }
            continue;
        }

        let rewritten = rewrite_legacy_else_err_variant(trimmed_code);
        let normalized = normalize_p1_code_spacing(&rewritten);
        let (leading_closes, total_opens, total_closes) =
            count_braces_outside_literals(&normalized);

        let base_depth = indent_depth.saturating_sub(leading_closes);
        let is_sum_variant_cont =
            after_sum_type_eq && (normalized.starts_with("| ") || normalized == "|");
        let is_pipe_cont = normalized.starts_with("|>");
        let line_depth = if leading_closes == 0 && (is_sum_variant_cont || is_pipe_cont) {
            base_depth.saturating_add(1)
        } else {
            base_depth
        };

        let indent = " ".repeat(line_depth.saturating_mul(P1_CANONICAL_INDENT_SPACES));
        let formatted_line = match comment_slice {
            Some(comment) => {
                let trimmed_comment = comment.trim_end_matches([' ', '\t']);
                format!("{indent}{normalized} {trimmed_comment}")
            }
            None => format!("{indent}{normalized}"),
        };

        emitted.push(formatted_line.trim_end_matches([' ', '\t']).to_string());
        indent_depth = indent_depth
            .saturating_add(total_opens)
            .saturating_sub(total_closes);
        after_sum_type_eq = normalized.ends_with('=') || is_sum_variant_cont;

        if opens_triple {
            in_triple_string = true;
        }
    }

    while emitted.last().is_some_and(String::is_empty) {
        emitted.pop();
    }

    if emitted.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(source.len() + 16);
    for line in &emitted {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Verifies strict formatter idempotence: `format_p1_canonical(format_p1_canonical(x)) == format_p1_canonical(x)`.
///
/// Returns `Ok(())` when the second pass is byte-for-byte identical to the first pass,
/// or `Err(String)` describing the first diverging 1-based line.
pub fn verify_format_idempotence(source: &str) -> Result<(), String> {
    let first = format_p1_canonical(source);
    let second = format_p1_canonical(&first);

    if first == second {
        return Ok(());
    }

    let first_lines: Vec<&str> = first.split('\n').collect();
    let second_lines: Vec<&str> = second.split('\n').collect();
    let shared = first_lines.len().min(second_lines.len());

    for idx in 0..shared {
        if first_lines[idx] != second_lines[idx] {
            return Err(format!(
                "format idempotence violated at line {}: pass1={:?}, pass2={:?}",
                idx + 1,
                first_lines[idx],
                second_lines[idx]
            ));
        }
    }

    Err(format!(
        "format idempotence violated: line count mismatch (pass1={}, pass2={})",
        first_lines.len(),
        second_lines.len()
    ))
}

/// Splits a single line into `(code_slice, Option<comment_slice>, opens_unclosed_triple_string)`.
///
/// Recognizes `//` comments only outside string, raw string, byte string,
/// triple-quoted string, and char literals.
fn split_code_and_comment(line: &str) -> (&str, Option<&str>, bool) {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let plain: Vec<char> = chars.iter().map(|&(_, ch)| ch).collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let (byte_idx, ch) = chars[i];

        // Raw string / raw byte string: `r"..."`, `r#"..."#`, `br"..."`, `br#"..."#`
        if let Some(next_i) = skip_raw_string_literal(&plain, i) {
            i = next_i;
            continue;
        }

        // Triple-quoted string: `"""..."""`
        if ch == '"' && i + 2 < len && plain[i + 1] == '"' && plain[i + 2] == '"' {
            i += 3;
            let mut closed = false;
            while i < len {
                if plain[i] == '\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if plain[i] == '"' && i + 2 < len && plain[i + 1] == '"' && plain[i + 2] == '"' {
                    i += 3;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return (line, None, true);
            }
            continue;
        }

        // Standard string literal: `"..."`
        if ch == '"' {
            i += 1;
            while i < len {
                if plain[i] == '\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if plain[i] == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        // Char literal: `'x'` or `'\x'`
        if ch == '\''
            && let Some(advance) = char_literal_len(&plain, i)
        {
            i += advance;
            continue;
        }

        // Line comment: `//`
        if ch == '/' && i + 1 < len && plain[i + 1] == '/' {
            return (&line[..byte_idx], Some(&line[byte_idx..]), false);
        }

        i += 1;
    }

    (line, None, false)
}

/// Checks whether a line toggles the triple-quoted string state an odd number of times.
fn toggles_triple_quote_state(line: &str, currently_in_triple: bool) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_triple = currently_in_triple;

    while i < len {
        if chars[i] == '\\' && i + 1 < len {
            i += 2;
            continue;
        }
        if chars[i] == '"' && i + 2 < len && chars[i + 1] == '"' && chars[i + 2] == '"' {
            in_triple = !in_triple;
            i += 3;
            continue;
        }
        i += 1;
    }

    in_triple != currently_in_triple
}

/// Rewrites legacy single-line `else { Err(.X)? }` (with optional payload arguments
/// `else { Err(.X(a, b))? }`) into `ADR-074` concise `else .X` (or `else .X(a, b)`).
///
/// Leaves string/char literals, multi-statement `else` blocks, and non-variant
/// `else { Err(expr)? }` expressions completely unchanged.
fn rewrite_legacy_else_err_variant(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(code.len());
    let mut i = 0;

    while i < len {
        if let Some(next_i) = skip_raw_string_literal(&chars, i) {
            for &ch in &chars[i..next_i] {
                out.push(ch);
            }
            i = next_i;
            continue;
        }

        if chars[i] == '"' {
            let next_i = skip_quoted_string(&chars, i);
            for &ch in &chars[i..next_i] {
                out.push(ch);
            }
            i = next_i;
            continue;
        }

        if chars[i] == '\''
            && let Some(advance) = char_literal_len(&chars, i)
        {
            for &ch in &chars[i..i + advance] {
                out.push(ch);
            }
            i += advance;
            continue;
        }

        if matches_keyword_at(&chars, i, "else")
            && let Some((variant_expr, next_i)) = parse_legacy_else_err_block(&chars, i + 4)
        {
            out.push_str("else ");
            out.push_str(&variant_expr);
            i = next_i;
            continue;
        }

        out.push(chars[i]);
        i += 1;
    }

    out
}

/// Attempts to parse `{ Err(.Variant) ? }` or `{ Err(.Variant(args...)) ? }` immediately
/// following `else`, returning `(variant_text, next_index)` on an exact single-expression match.
fn parse_legacy_else_err_block(chars: &[char], start: usize) -> Option<(String, usize)> {
    let len = chars.len();
    let mut p = skip_horizontal_ws(chars, start);

    // Expect `{`
    if p >= len || chars[p] != '{' {
        return None;
    }
    p = skip_horizontal_ws(chars, p + 1);

    // Expect `Err` keyword/constructor
    if !matches_keyword_at(chars, p, "Err") {
        return None;
    }
    p = skip_horizontal_ws(chars, p + 3);

    // Expect `(`
    if p >= len || chars[p] != '(' {
        return None;
    }
    p = skip_horizontal_ws(chars, p + 1);

    // Expect `.Ident`
    if p >= len || chars[p] != '.' {
        return None;
    }
    let dot_pos = p;
    p += 1;
    if p >= len || !is_ident_start(chars[p]) {
        return None;
    }
    p += 1;
    while p < len && is_ident_continue(chars[p]) {
        p += 1;
    }
    let name_end = p;

    let mut variant = String::new();
    for &ch in &chars[dot_pos..name_end] {
        variant.push(ch);
    }

    // Optional payload argument list: `(arg1, arg2)`
    let after_name = skip_horizontal_ws(chars, p);
    if after_name < len && chars[after_name] == '(' {
        let close_payload = find_matching_paren(chars, after_name)?;
        for &ch in &chars[after_name..=close_payload] {
            variant.push(ch);
        }
        p = close_payload + 1;
    }

    // Expect closing `)` of `Err(...)`
    p = skip_horizontal_ws(chars, p);
    if p >= len || chars[p] != ')' {
        return None;
    }

    // Expect `?`
    p = skip_horizontal_ws(chars, p + 1);
    if p >= len || chars[p] != '?' {
        return None;
    }

    // Expect closing `}`
    p = skip_horizontal_ws(chars, p + 1);
    if p >= len || chars[p] != '}' {
        return None;
    }

    Some((variant, p + 1))
}

/// Finds the index of the matching `)` for `chars[open_idx] == '('`, respecting nested
/// parentheses and string/char literals.
fn find_matching_paren(chars: &[char], open_idx: usize) -> Option<usize> {
    let len = chars.len();
    let mut depth: usize = 0;
    let mut i = open_idx;

    while i < len {
        if let Some(next_i) = skip_raw_string_literal(chars, i) {
            i = next_i;
            continue;
        }
        if chars[i] == '"' {
            i = skip_quoted_string(chars, i);
            continue;
        }
        if chars[i] == '\''
            && let Some(advance) = char_literal_len(chars, i)
        {
            i += advance;
            continue;
        }
        match chars[i] {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }

    None
}

/// Normalizes horizontal whitespace and operator spacing on a code-only line segment.
fn normalize_p1_code_spacing(code: &str) -> String {
    let chars: Vec<char> = code.trim().chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(code.len() + 16);
    let mut angle_depth: usize = 0;
    let mut i = 0;

    while i < len {
        let ch = chars[i];

        // Preserve raw strings (`r"..."`, `r#"..."#`, `br"..."`, `br#"..."#`) verbatim.
        if let Some(next_i) = skip_raw_string_literal(&chars, i) {
            for &rc in &chars[i..next_i] {
                out.push(rc);
            }
            i = next_i;
            continue;
        }

        // Preserve quoted and triple-quoted string literals verbatim.
        if ch == '"' {
            let next_i = skip_quoted_string(&chars, i);
            for &sc in &chars[i..next_i] {
                out.push(sc);
            }
            i = next_i;
            continue;
        }

        // Preserve char literals verbatim.
        if ch == '\''
            && let Some(advance) = char_literal_len(&chars, i)
        {
            for &cc in &chars[i..i + advance] {
                out.push(cc);
            }
            i += advance;
            continue;
        }

        // Collapse horizontal whitespace to a single ASCII space.
        if ch == ' ' || ch == '\t' {
            if !out.is_empty() && !out.ends_with(' ') && !out.ends_with('(') && !out.ends_with('[')
            {
                out.push(' ');
            }
            i += 1;
            continue;
        }

        // Preserve inclusive range `..=` intact.
        if ch == '.' && i + 2 < len && chars[i + 1] == '.' && chars[i + 2] == '=' {
            out.push_str("..=");
            i += 3;
            continue;
        }

        // Preserve exclusive range and pattern rest `..` intact.
        if ch == '.' && i + 1 < len && chars[i + 1] == '.' {
            out.push_str("..");
            i += 2;
            continue;
        }

        // Preserve path separator `::` without surrounding spaces.
        if ch == ':' && i + 1 < len && chars[i + 1] == ':' {
            trim_trailing_spaces(&mut out);
            out.push_str("::");
            i = skip_horizontal_ws(&chars, i + 2);
            continue;
        }

        // Normalize 2-character spaced operators.
        if i + 1 < len {
            let next = chars[i + 1];
            let is_two_char_spaced = matches!(
                (ch, next),
                ('=', '=')
                    | ('!', '=')
                    | ('<', '=')
                    | ('>', '=')
                    | ('&', '&')
                    | ('|', '|')
                    | ('-', '>')
                    | ('=', '>')
                    | ('|', '>')
                    | ('<', '-')
                    | ('+', '=')
                    | ('-', '=')
                    | ('*', '=')
                    | ('/', '=')
                    | ('%', '=')
            );
            if is_two_char_spaced {
                trim_trailing_spaces(&mut out);
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push(ch);
                out.push(next);
                i = skip_horizontal_ws(&chars, i + 2);
                if i < len {
                    out.push(' ');
                }
                continue;
            }
        }

        // Normalize standalone `=`.
        if ch == '=' {
            trim_trailing_spaces(&mut out);
            if !out.is_empty() {
                out.push(' ');
            }
            out.push('=');
            i = skip_horizontal_ws(&chars, i + 1);
            if i < len {
                out.push(' ');
            }
            continue;
        }

        // Normalize standalone `:` (no space before, single space after).
        if ch == ':' {
            trim_trailing_spaces(&mut out);
            out.push(':');
            i = skip_horizontal_ws(&chars, i + 1);
            if i < len {
                out.push(' ');
            }
            continue;
        }

        // Normalize `,` (no space before, single space after unless before closing delimiter).
        if ch == ',' {
            trim_trailing_spaces(&mut out);
            out.push(',');
            i = skip_horizontal_ws(&chars, i + 1);
            if i < len && !matches!(chars[i], ')' | ']' | '}') {
                out.push(' ');
            }
            continue;
        }

        // Normalize standalone `|` (sum type separator / leading variant bar).
        if ch == '|' {
            trim_trailing_spaces(&mut out);
            if !out.is_empty() {
                out.push(' ');
            }
            out.push('|');
            i = skip_horizontal_ws(&chars, i + 1);
            if i < len {
                out.push(' ');
            }
            continue;
        }

        // Distinguish generic type parameter `<...>` from binary comparison `<` / `>`.
        if ch == '<' {
            if is_generic_open_context(&out) {
                angle_depth += 1;
                out.push('<');
                i = skip_horizontal_ws(&chars, i + 1);
            } else {
                trim_trailing_spaces(&mut out);
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('<');
                i = skip_horizontal_ws(&chars, i + 1);
                if i < len {
                    out.push(' ');
                }
            }
            continue;
        }

        if ch == '>' {
            if angle_depth > 0 {
                angle_depth -= 1;
                trim_trailing_spaces(&mut out);
                out.push('>');
                i += 1;
            } else {
                trim_trailing_spaces(&mut out);
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('>');
                i = skip_horizontal_ws(&chars, i + 1);
                if i < len {
                    out.push(' ');
                }
            }
            continue;
        }

        // Normalize binary arithmetic operators while preserving scientific notation
        // exponent signs (`1e-5`, `2.5E+3`) and unary minus (`-1`, `x = -1`).
        if matches!(ch, '+' | '-' | '*' | '/' | '%') {
            if (ch == '+' || ch == '-') && is_sci_exponent_sign(&out) {
                out.push(ch);
                i += 1;
                continue;
            }
            if ch == '-' && is_unary_minus_context(&out) {
                out.push('-');
                i = skip_horizontal_ws(&chars, i + 1);
                continue;
            }
            trim_trailing_spaces(&mut out);
            if !out.is_empty() {
                out.push(' ');
            }
            out.push(ch);
            i = skip_horizontal_ws(&chars, i + 1);
            if i < len {
                out.push(' ');
            }
            continue;
        }

        // Normalize `(` and `[` (no trailing inner space).
        if ch == '(' || ch == '[' {
            out.push(ch);
            i = skip_horizontal_ws(&chars, i + 1);
            continue;
        }

        // Normalize `)` and `]` (no leading inner space).
        if ch == ')' || ch == ']' {
            trim_trailing_spaces(&mut out);
            out.push(ch);
            i += 1;
            continue;
        }

        // Normalize `{` (single space before unless at start/after opener; single space
        // after for non-empty single-line blocks, none for `{}` or EOL).
        if ch == '{' {
            trim_trailing_spaces(&mut out);
            if !out.is_empty() && !out.ends_with('(') && !out.ends_with('[') && !out.ends_with('{')
            {
                out.push(' ');
            }
            out.push('{');
            let next_non_ws = skip_horizontal_ws(&chars, i + 1);
            if next_non_ws < len && chars[next_non_ws] != '}' {
                out.push(' ');
            }
            i = next_non_ws;
            continue;
        }

        // Normalize `}` (single space before in non-empty single-line blocks, none for `{}`/`}}`;
        // single space after when followed by a token such as `else`).
        if ch == '}' {
            trim_trailing_spaces(&mut out);
            if !out.is_empty()
                && !out.ends_with('{')
                && !out.ends_with('}')
                && !out.ends_with('(')
                && !out.ends_with('[')
            {
                out.push(' ');
            }
            out.push('}');
            let next_non_ws = skip_horizontal_ws(&chars, i + 1);
            if next_non_ws < len
                && !matches!(
                    chars[next_non_ws],
                    ',' | ')' | ']' | '}' | ';' | '.' | '?' | ':'
                )
            {
                out.push(' ');
            }
            i = next_non_ws;
            continue;
        }

        out.push(ch);
        i += 1;
    }

    trim_trailing_spaces(&mut out);
    out
}

/// Counts `(leading_closing_braces, total_open_braces, total_close_braces)` outside
/// string and char literals on a code-only line.
fn count_braces_outside_literals(code: &str) -> (usize, usize, usize) {
    let chars: Vec<char> = code.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_prefix = true;
    let mut leading_closes = 0;
    let mut total_opens = 0;
    let mut total_closes = 0;

    while i < len {
        if let Some(next_i) = skip_raw_string_literal(&chars, i) {
            in_prefix = false;
            i = next_i;
            continue;
        }

        if chars[i] == '"' {
            in_prefix = false;
            i = skip_quoted_string(&chars, i);
            continue;
        }

        if chars[i] == '\''
            && let Some(advance) = char_literal_len(&chars, i)
        {
            in_prefix = false;
            i += advance;
            continue;
        }

        match chars[i] {
            '{' => {
                in_prefix = false;
                total_opens += 1;
            }
            '}' => {
                total_closes += 1;
                if in_prefix {
                    leading_closes += 1;
                }
            }
            ' ' | '\t' => {}
            _ => {
                in_prefix = false;
            }
        }

        i += 1;
    }

    (leading_closes, total_opens, total_closes)
}

/// If `chars[start..]` starts a raw string literal (`r"..."`, `r#"..."#`, `br"..."`,
/// `br#"..."#`) at a valid non-identifier boundary, returns the index immediately after
/// its closing delimiter.
fn skip_raw_string_literal(chars: &[char], start: usize) -> Option<usize> {
    let len = chars.len();
    if start > 0 && is_ident_continue(chars[start - 1]) {
        return None;
    }

    let mut p = start;
    if p < len && chars[p] == 'b' {
        p += 1;
    }
    if p >= len || chars[p] != 'r' {
        return None;
    }
    p += 1;

    let mut hashes: usize = 0;
    while p < len && chars[p] == '#' {
        hashes += 1;
        p += 1;
    }
    if p >= len || chars[p] != '"' {
        return None;
    }
    p += 1;

    while p < len {
        if chars[p] == '"' {
            let mut matched = 0;
            while matched < hashes && p + 1 + matched < len && chars[p + 1 + matched] == '#' {
                matched += 1;
            }
            if matched == hashes {
                return Some(p + 1 + hashes);
            }
        }
        p += 1;
    }

    Some(len)
}

/// Advances past a quoted (`"..."`) or triple-quoted (`"""..."""`) string literal starting
/// at `chars[start] == '"'`.
fn skip_quoted_string(chars: &[char], start: usize) -> usize {
    let len = chars.len();
    if start + 2 < len && chars[start + 1] == '"' && chars[start + 2] == '"' {
        let mut p = start + 3;
        while p < len {
            if chars[p] == '\\' && p + 1 < len {
                p += 2;
                continue;
            }
            if chars[p] == '"' && p + 2 < len && chars[p + 1] == '"' && chars[p + 2] == '"' {
                return p + 3;
            }
            p += 1;
        }
        return len;
    }

    let mut p = start + 1;
    while p < len {
        if chars[p] == '\\' && p + 1 < len {
            p += 2;
            continue;
        }
        if chars[p] == '"' {
            return p + 1;
        }
        p += 1;
    }
    len
}

/// Returns the character length of a closed char literal (`'x'` or `'\x'`) starting at `start`.
fn char_literal_len(chars: &[char], start: usize) -> Option<usize> {
    let len = chars.len();
    if start + 2 < len
        && chars[start + 1] != '\\'
        && chars[start + 1] != '\''
        && chars[start + 2] == '\''
    {
        return Some(3);
    }
    if start + 3 < len && chars[start + 1] == '\\' && chars[start + 3] == '\'' {
        return Some(4);
    }
    None
}

/// Checks whether `chars[start..]` matches `kw` with identifier word boundaries on both sides.
fn matches_keyword_at(chars: &[char], start: usize, kw: &str) -> bool {
    let kw_chars: Vec<char> = kw.chars().collect();
    let end = start + kw_chars.len();
    if end > chars.len() {
        return false;
    }
    if start > 0 && is_ident_continue(chars[start - 1]) {
        return false;
    }
    if end < chars.len() && is_ident_continue(chars[end]) {
        return false;
    }
    for offset in 0..kw_chars.len() {
        if chars[start + offset] != kw_chars[offset] {
            return false;
        }
    }
    true
}

/// Returns `true` if `<` immediately follows a PascalCase type identifier (e.g. `Result<`,
/// `Outcome<`, `List<`, `Map<`, `Option<`) rather than a value comparison.
fn is_generic_open_context(out: &str) -> bool {
    if out.ends_with(' ') || out.is_empty() {
        return false;
    }
    let word = trailing_ident_word(out);
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    chars.any(|c| c.is_ascii_lowercase())
}

/// Returns `true` if `+` or `-` immediately follows a scientific-notation exponent marker
/// (e.g. `1e-5`, `2.5E+3`).
fn is_sci_exponent_sign(out: &str) -> bool {
    let bytes = out.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let last = bytes[bytes.len() - 1];
    let prev = bytes[bytes.len() - 2];
    (last == b'e' || last == b'E') && prev.is_ascii_digit()
}

/// Returns `true` when `-` appears in a unary prefix position rather than binary subtraction.
fn is_unary_minus_context(out: &str) -> bool {
    let trimmed = out.trim_end_matches([' ', '\t']);
    let Some(last) = trimmed.chars().last() else {
        return true;
    };
    if matches!(
        last,
        '(' | '['
            | '{'
            | ','
            | ':'
            | '='
            | '<'
            | '>'
            | '!'
            | '+'
            | '-'
            | '*'
            | '/'
            | '%'
            | '&'
            | '|'
            | '^'
    ) {
        return true;
    }
    matches!(
        trailing_ident_word(trimmed),
        "bind"
            | "when"
            | "else"
            | "check"
            | "match"
            | "in"
            | "always"
            | "keep"
            | "never"
            | "by"
            | "within"
            | "round"
    )
}

/// Extracts the trailing ASCII identifier token at the end of `s`, or `""` if none.
fn trailing_ident_word(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut idx = bytes.len();
    while idx > 0 {
        let b = bytes[idx - 1];
        if b.is_ascii_alphanumeric() || b == b'_' {
            idx -= 1;
        } else {
            break;
        }
    }
    &s[idx..]
}

/// Returns `true` for ASCII identifier start characters.
fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

/// Returns `true` for ASCII identifier continuation characters.
fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Removes trailing ASCII spaces from `buf`.
fn trim_trailing_spaces(buf: &mut String) {
    while buf.ends_with(' ') {
        buf.pop();
    }
}

/// Advances index past horizontal whitespace (`' '` and `'\t'`).
fn skip_horizontal_ws(chars: &[char], mut idx: usize) -> usize {
    while idx < chars.len() && (chars[idx] == ' ' || chars[idx] == '\t') {
        idx += 1;
    }
    idx
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_all_line_comments_doc_comments_and_paragraph_blank_lines() {
        let input = "\n\n/// Module doc comment   \n// Leading section note  \ntype Account {\n    // Balance in minor units\n    balance:Int,   // inline comment   \n\n\n    // Active flag\n    active:Bool\n}\n\n\n// Trailing standalone comment  \n\n";
        let expected = "\
/// Module doc comment
// Leading section note
type Account {
  // Balance in minor units
  balance: Int, // inline comment

  // Active flag
  active: Bool
}

// Trailing standalone comment
";

        let formatted = format_p1_canonical(input);
        assert_eq!(formatted, expected);
        assert!(verify_format_idempotence(input).is_ok());
        assert!(verify_format_idempotence(&formatted).is_ok());
    }

    #[test]
    fn enforces_two_space_nested_brace_indentation_and_single_trailing_newline() {
        let input = "\
fn transfer(a:Int,b:Int,amt:Int)->Outcome<Int,Error>{
        when amt>0{
            match a>=amt{
                true=>{
                    bind next=a-amt
                    Ok(next)
                }
                false=>{
                    Fail(.Insufficient)
                }
            }
        }else{
            Fail(.NonPositive)
        }
}   ";

        let expected = "\
fn transfer(a: Int, b: Int, amt: Int) -> Outcome<Int, Error> {
  when amt > 0 {
    match a >= amt {
      true => {
        bind next = a - amt
        Ok(next)
      }
      false => {
        Fail(.Insufficient)
      }
    }
  } else {
    Fail(.NonPositive)
  }
}
";

        let formatted = format_p1_canonical(input);
        assert_eq!(formatted, expected);
        assert!(formatted.ends_with('\n'));
        assert!(!formatted.ends_with("\n\n"));
        for line in formatted.lines() {
            assert!(!line.ends_with(' '));
            assert!(!line.ends_with('\t'));
        }
        assert!(verify_format_idempotence(input).is_ok());
    }

    #[test]
    fn rewrites_legacy_else_err_variant_to_adr074_concise_form() {
        let input = "\
fn withdraw(bal:Int,amt:Int)->Result<Int,VaultErr>{
    check amt>0 else { Err(.InvalidAmount)? }
    check bal>=amt else{Err(.InsufficientFunds(bal,amt))?} // keep guard comment
    bind keep_str = \"else { Err(.InString)? }\"
    check bal!=0 else { Err(raw_err)? }
    Ok(bal-amt)
}
";

        let expected = "\
fn withdraw(bal: Int, amt: Int) -> Result<Int, VaultErr> {
  check amt > 0 else .InvalidAmount
  check bal >= amt else .InsufficientFunds(bal, amt) // keep guard comment
  bind keep_str = \"else { Err(.InString)? }\"
  check bal != 0 else { Err(raw_err)? }
  Ok(bal - amt)
}
";

        let formatted = format_p1_canonical(input);
        assert_eq!(formatted, expected);
        assert!(verify_format_idempotence(input).is_ok());
    }

    #[test]
    fn normalizes_operators_generics_scientific_literals_and_continuations() {
        let input = "\
type Expr =
| Lit(Int)
| Add(Expr,Expr)

fn eval(xs:List<Int>,m:Grid<Int>)->Result<Int,Err>{
    bind sci=1.5e-3+2E+4
    bind neg=-1
    bind cell=m[0,1]
    bind ok=xs|>len>0&&cell>=0..=10
    bind total=xs
    |>filter(ok)
    |>count
    Ok(total+neg)
}
";

        let expected = "\
type Expr =
  | Lit(Int)
  | Add(Expr, Expr)

fn eval(xs: List<Int>, m: Grid<Int>) -> Result<Int, Err> {
  bind sci = 1.5e-3 + 2E+4
  bind neg = -1
  bind cell = m[0, 1]
  bind ok = xs |> len > 0 && cell >= 0..=10
  bind total = xs
    |> filter(ok)
    |> count
  Ok(total + neg)
}
";

        let formatted = format_p1_canonical(input);
        assert_eq!(formatted, expected);
        assert!(verify_format_idempotence(input).is_ok());
    }

    #[test]
    fn preserves_multiline_triple_quoted_strings_and_handles_crlf_and_empty_input() {
        assert_eq!(format_p1_canonical(""), "");
        assert_eq!(format_p1_canonical("   \n\t\r\n  "), "");
        assert!(verify_format_idempotence("").is_ok());

        let crlf_src = "fn banner() -> Text {\r\n  bind s = \"\"\"\r\n    // not a comment\r\n    else { Err(.NotCode)? }\r\n  \"\"\"\r\n  s\r\n}\r\n";
        let expected = "\
fn banner() -> Text {
  bind s = \"\"\"
    // not a comment
    else { Err(.NotCode)? }
  \"\"\"
  s
}
";
        let formatted = format_p1_canonical(crlf_src);
        assert_eq!(formatted, expected);
        assert!(verify_format_idempotence(crlf_src).is_ok());
    }

    #[test]
    fn preserves_pure_intent_omitted_types_on_param_field_and_type_field_decl() {
        let input = "\
type Account{
    // Pure-intent TypeFieldDecl without explicit `: Type`
    balance,   // inferred from invariants and usage
    active=true,
    limit=1000
    always balance>=0
    fn credit(delta=1){
        balance+delta
    }
}

unit Ledger{total,pending=0,retries=-1}

fn transfer(from,to,amt=10){
    check amt>0 else { Err(.NonPositive)? }
    bind next=from-amt
    Ok(next)
}

decide settle(buyer,seller,fee=0){
    buyer-fee
}

port settle_wire(acct:AccountId,amt:Money)->Result<Money,Err>
";

        let expected = "\
type Account {
  // Pure-intent TypeFieldDecl without explicit `: Type`
  balance, // inferred from invariants and usage
  active = true,
  limit = 1000
  always balance >= 0
  fn credit(delta = 1) {
    balance + delta
  }
}

unit Ledger { total, pending = 0, retries = -1 }

fn transfer(from, to, amt = 10) {
  check amt > 0 else .NonPositive
  bind next = from - amt
  Ok(next)
}

decide settle(buyer, seller, fee = 0) {
  buyer - fee
}

port settle_wire(acct: AccountId, amt: Money) -> Result<Money, Err>
";

        let formatted = format_p1_canonical(input);
        assert_eq!(formatted, expected);
        assert!(!formatted.contains(": Int"));
        assert!(verify_format_idempotence(input).is_ok());
        assert!(verify_format_idempotence(&formatted).is_ok());
    }

    #[test]
    fn pure_intent_omitted_types_edge_cases_are_idempotent_and_zero_panic() {
        let cases = [
            "type Point{x,y}",
            "type Point{x=0,y=-1,}",
            "unit Rgb{r=0,g=0,b=0}",
            "unit Empty { }",
            "fn mix(a,b=1,c:Text=\"x: Int\",d=r\"y: Int\",e=.Pending){a}",
            "fn trailing(a,b,){a+b}",
            "fn noop() { }",
            "}}} unmatched braces and \"unclosed string",
        ];

        for src in cases {
            let first = format_p1_canonical(src);
            let second = format_p1_canonical(&first);
            assert_eq!(first, second, "non-idempotent output for input: {src:?}");
            assert!(verify_format_idempotence(src).is_ok());
        }

        let single_line =
            format_p1_canonical("type Point{x,y=0}\nunit Rgb{r=0,g=0,b=0}\nfn add(a,b){a+b}\n");
        assert_eq!(
            single_line,
            "type Point { x, y = 0 }\nunit Rgb { r = 0, g = 0, b = 0 }\nfn add(a, b) { a + b }\n"
        );
        assert!(!single_line.contains(": Int"));
    }
}
