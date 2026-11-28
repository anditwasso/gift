// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M5)
//! Context-aware incomplete-input completion engine and symbol hover lookups.

use std::collections::BTreeSet;

use super::diagnostics::{
    count_code_braces, is_scan_ident_continue, is_scan_ident_start, parse_p1_diag_line,
};
use super::*;

// ============================================================================
// Context-Aware Incomplete-Input Completion Engine
// ============================================================================

#[derive(Debug, Default)]
struct CompletionSchemaIndex {
    /// Record / entity / unit / struct fields: `TypeName -> Vec<(field_name, field_type)>`.
    records: BTreeMap<String, Vec<(String, String)>>,
    /// Enum / algebraic sum variants: `EnumName -> Vec<VariantName>`.
    enums: BTreeMap<String, Vec<String>>,
    /// Functions accepting a receiver as first parameter: `TypeName -> Vec<(fn_name, signature)>`.
    methods: BTreeMap<String, Vec<(String, String)>>,
}

#[derive(Debug, Default)]
struct EnclosingFnContext {
    locals: BTreeMap<String, String>,
    ret_type: Option<String>,
    ret_err_type: Option<String>,
}

fn slice_line_prefix_at_col(line_str: &str, col: usize) -> &str {
    let mut utf16_offset = 0usize;
    let mut byte_idx = 0usize;
    for (idx, ch) in line_str.char_indices() {
        if utf16_offset >= col {
            return line_str.get(..idx).unwrap_or("");
        }
        utf16_offset += ch.len_utf16();
        byte_idx = idx + ch.len_utf8();
    }
    line_str.get(..byte_idx).unwrap_or("")
}

pub(super) fn find_omega_field_hint_position(src: &str, field_name: &str) -> (u32, u32) {
    for (line_idx, line) in src.lines().enumerate() {
        let code = strip_line_comment(line);
        let trimmed = code.trim_start();
        if let Some(rest) = trimmed.strip_prefix(field_name) {
            let valid_boundary = rest.is_empty()
                || rest.starts_with(':')
                || rest.starts_with('=')
                || rest.starts_with(char::is_whitespace);
            if valid_boundary {
                let leading_bytes = code.len().saturating_sub(trimmed.len());
                let end_byte = leading_bytes
                    .saturating_add(field_name.len())
                    .min(line.len());
                return (line_idx as u32, byte_offset_to_utf16_col(line, end_byte));
            }
        }
    }
    (0, 0)
}

pub(super) fn strip_line_comment(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let mut in_string = false;
    while let Some(&b) = bytes.get(i) {
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'\x22' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'\x22' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return raw.get(..i).unwrap_or(raw);
        }
        i += 1;
    }
    raw
}

pub(super) fn leading_ident(s: &str) -> Option<(&str, &str)> {
    let trimmed = s.trim_start();
    let bytes = trimmed.as_bytes();
    if !bytes.first().is_some_and(|&b| is_scan_ident_start(b)) {
        return None;
    }
    let mut i = 1usize;
    while bytes.get(i).is_some_and(|&b| is_scan_ident_continue(b)) {
        i += 1;
    }
    Some((trimmed.get(..i)?, trimmed.get(i..)?))
}

fn base_type_name(raw_ty: &str) -> &str {
    let trimmed = raw_ty.trim().trim_start_matches('&');
    let trimmed = trimmed.strip_prefix("mut ").unwrap_or(trimmed).trim();
    let end = trimmed
        .bytes()
        .take_while(|b| is_scan_ident_continue(*b))
        .count();
    trimmed.get(..end).unwrap_or("")
}

fn split_top_level_args(s: &str, delim: u8) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut angle_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;

    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if b == delim
                && angle_depth == 0
                && paren_depth == 0
                && brace_depth == 0
                && bracket_depth == 0 =>
            {
                if let Some(seg) = s.get(start..i) {
                    out.push(seg.trim());
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = s.get(start..).unwrap_or("").trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn extract_generic_args(raw_ty: &str) -> Vec<&str> {
    let trimmed = raw_ty.trim();
    let Some(open) = trimmed.find('<') else {
        return Vec::new();
    };
    let bytes = trimmed.as_bytes();
    let mut depth = 0usize;
    let mut close = None;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        if b == b'<' {
            depth += 1;
        } else if b == b'>' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                close = Some(i);
                break;
            }
        }
    }
    let Some(close_idx) = close else {
        return Vec::new();
    };
    split_top_level_args(trimmed.get(open + 1..close_idx).unwrap_or(""), b',')
}

fn clean_type_expr(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches([',', ';', '{']);
    let bytes = trimmed.as_bytes();
    let mut depth_angle = 0usize;
    let mut depth_paren = 0usize;
    let mut end = bytes.len();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' => depth_angle += 1,
            b'>' => depth_angle = depth_angle.saturating_sub(1),
            b'(' => depth_paren += 1,
            b')' => depth_paren = depth_paren.saturating_sub(1),
            b'=' | b'{' | b';' | b',' if depth_angle == 0 && depth_paren == 0 => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    trimmed.get(..end).unwrap_or("").trim().to_string()
}

pub(super) fn parse_field_list(raw_fields: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for segment in split_top_level_args(raw_fields, b',') {
        for sub_line in segment.lines() {
            let trimmed = strip_line_comment(sub_line)
                .trim()
                .trim_end_matches([',', ';']);
            if trimmed.is_empty() {
                continue;
            }
            let Some((first_word, after_word)) = leading_ident(trimmed) else {
                continue;
            };
            if matches!(
                first_word,
                "always"
                    | "keep"
                    | "never"
                    | "on"
                    | "when"
                    | "else"
                    | "fn"
                    | "decide"
                    | "spec"
                    | "must"
                    | "forbid"
                    | "check"
                    | "for"
                    | "match"
                    | "bind"
                    | "let"
            ) {
                continue;
            }
            let after_word = after_word.trim_start();
            let Some(after_colon) = after_word.strip_prefix(':') else {
                continue;
            };
            let ty = clean_type_expr(after_colon);
            if !ty.is_empty() && seen.insert(first_word.to_string()) {
                fields.push((first_word.to_string(), ty));
            }
        }
    }
    fields
}

fn parse_enum_variants_from_rhs(rhs: &str) -> Vec<String> {
    let mut variants = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for part in rhs.split('|') {
        let candidate = strip_line_comment(part).trim();
        if candidate.is_empty() {
            continue;
        }
        if let Some((ident, _)) = leading_ident(candidate)
            && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && seen.insert(ident.to_string())
        {
            variants.push(ident.to_string());
        }
    }
    variants
}

fn parse_enum_variants_from_brace_body(body: &str) -> Vec<String> {
    let mut variants = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for raw_line in body.lines() {
        let clean = strip_line_comment(raw_line).trim();
        for piece in clean.split([',', '|']) {
            let p = piece.trim();
            if p.is_empty() || p.contains(':') {
                continue;
            }
            if let Some((ident, _)) = leading_ident(p)
                && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && seen.insert(ident.to_string())
            {
                variants.push(ident.to_string());
            }
        }
    }
    variants
}

fn build_completion_schema_index(src: &str) -> CompletionSchemaIndex {
    let mut index = CompletionSchemaIndex::default();

    // Built-in Prelude sum types
    index.enums.insert(
        "Option".to_string(),
        vec!["None".to_string(), "Some".to_string()],
    );
    index.enums.insert(
        "Outcome".to_string(),
        vec!["Err".to_string(), "Ok".to_string()],
    );
    index.enums.insert(
        "Result".to_string(),
        vec!["Err".to_string(), "Ok".to_string()],
    );

    let lines: Vec<&str> = src.lines().collect();
    let mut idx = 0usize;
    while let Some(&line) = lines.get(idx) {
        let raw = strip_line_comment(line).trim();
        if raw.is_empty() {
            idx += 1;
            continue;
        }
        let rest = raw.strip_prefix("pub ").unwrap_or(raw).trim_start();

        // 1. `type Name = VarA | VarB` (single- or multi-line sum type),
        //    `type Name(field: Ty, ...)`, or `type Name { ... }`
        if let Some(after_type) = rest.strip_prefix("type ")
            && let Some((type_name, after_name)) = leading_ident(after_type)
        {
            let after_name = after_name.trim_start();
            if let Some(after_eq) = after_name.strip_prefix('=') {
                let mut combined = after_eq.to_string();
                let mut look = idx + 1;
                while let Some(&next_line) = lines.get(look) {
                    let next_clean = strip_line_comment(next_line).trim();
                    if next_clean.starts_with('|') {
                        combined.push(' ');
                        combined.push_str(next_clean);
                        look += 1;
                    } else {
                        break;
                    }
                }
                let variants = parse_enum_variants_from_rhs(&combined);
                if !variants.is_empty() {
                    index.enums.insert(type_name.to_string(), variants);
                }
                idx = look;
                continue;
            }
            if let Some(after_lparen) = after_name.strip_prefix('(') {
                let mut combined = after_lparen.to_string();
                let mut look = idx + 1;
                while !combined.contains(')')
                    && let Some(&next_line) = lines.get(look)
                {
                    combined.push('\n');
                    combined.push_str(strip_line_comment(next_line));
                    look += 1;
                }
                let inner = combined.split(')').next().unwrap_or("");
                let fields = parse_field_list(inner);
                if !fields.is_empty() {
                    index.records.insert(type_name.to_string(), fields);
                }
                idx = look;
                continue;
            }
            if let Some((_, after_open)) = after_name.split_once('{') {
                let (body, next_idx) = collect_brace_block(&lines, idx, after_open);
                let fields = parse_field_list(&body);
                if !fields.is_empty() {
                    index.records.insert(type_name.to_string(), fields);
                } else {
                    let variants = parse_enum_variants_from_brace_body(&body);
                    if !variants.is_empty() {
                        index.enums.insert(type_name.to_string(), variants);
                    }
                }
                idx = next_idx;
                continue;
            }
        }

        // 2. `enum Name { VarA, VarB }`
        if let Some(after_enum) = rest.strip_prefix("enum ")
            && let Some((enum_name, after_name)) = leading_ident(after_enum)
            && let Some((_, after_open)) = after_name.split_once('{')
        {
            let (body, next_idx) = collect_brace_block(&lines, idx, after_open);
            let variants = parse_enum_variants_from_brace_body(&body);
            if !variants.is_empty() {
                index.enums.insert(enum_name.to_string(), variants);
            }
            idx = next_idx;
            continue;
        }

        // 3. `unit Name { ... }`, `design Name { ... }`, `record Name { ... }`, `Entity Name { ... }`
        let record_decl = rest
            .strip_prefix("unit ")
            .or_else(|| rest.strip_prefix("design "))
            .or_else(|| rest.strip_prefix("record "))
            .or_else(|| rest.strip_prefix("Entity "));
        if let Some(after_kw) = record_decl
            && let Some((rec_name, after_name)) = leading_ident(after_kw)
            && let Some((_, after_open)) = after_name.split_once('{')
        {
            let (body, next_idx) = collect_brace_block(&lines, idx, after_open);
            let fields = parse_field_list(&body);
            if !fields.is_empty() {
                index.records.insert(rec_name.to_string(), fields);
            }
            idx = next_idx;
            continue;
        }

        // 4. Unified record shorthand `Order { id: Int, ... }`
        if let Some((ident, after_ident)) = leading_ident(rest)
            && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        {
            let after_trimmed = after_ident.trim_start();
            if let Some(after_brace) = after_trimmed.strip_prefix('{') {
                let (body, next_idx) = collect_brace_block(&lines, idx, after_brace);
                let fields = parse_field_list(&body);
                if !fields.is_empty() {
                    index.records.insert(ident.to_string(), fields);
                }
                idx = next_idx;
                continue;
            }
        }

        // 5. `fn name(self: TypeName, ...)` receiver methods
        if let Some(after_fn) = rest
            .strip_prefix("fn ")
            .or_else(|| rest.strip_prefix("decide "))
            && let Some((fn_name, after_name)) = leading_ident(after_fn)
            && let Some((_, after_open)) = after_name.split_once('(')
            && let Some((params_str, _)) = after_open.split_once(')')
        {
            let params = parse_field_list(params_str);
            if let Some((first_param_name, first_param_ty)) = params.first()
                && first_param_name == "self"
            {
                let recv_ty = base_type_name(first_param_ty).to_string();
                if !recv_ty.is_empty() {
                    index
                        .methods
                        .entry(recv_ty)
                        .or_default()
                        .push((fn_name.to_string(), rest.to_string()));
                }
            }
        }

        idx += 1;
    }

    index
}

fn collect_brace_block(
    lines: &[&str],
    start_line: usize,
    first_line_after_open: &str,
) -> (String, usize) {
    let mut body = String::new();
    let mut depth: usize = 1;

    let consume = |segment: &str, body_out: &mut String, d: &mut usize| {
        for ch in segment.chars() {
            if ch == '{' {
                *d += 1;
                body_out.push(ch);
            } else if ch == '}' {
                *d = d.saturating_sub(1);
                if *d == 0 {
                    break;
                }
                body_out.push(ch);
            } else {
                body_out.push(ch);
            }
        }
    };

    consume(first_line_after_open, &mut body, &mut depth);
    let mut idx = start_line + 1;
    while depth > 0
        && let Some(&line) = lines.get(idx)
    {
        body.push('\n');
        let clean = strip_line_comment(line);
        consume(clean, &mut body, &mut depth);
        idx += 1;
    }
    (body, idx)
}

pub(super) fn parse_fn_header_signature(
    header: &str,
) -> Option<(Vec<(String, String)>, Option<String>, Option<String>)> {
    let trimmed = strip_line_comment(header).trim();
    let rest = trimmed.strip_prefix("pub ").unwrap_or(trimmed).trim_start();
    let after_kw = rest
        .strip_prefix("fn ")
        .or_else(|| rest.strip_prefix("decide "))
        .or_else(|| rest.strip_prefix("rule "))?;
    let (_fn_name, after_name) = leading_ident(after_kw)?;
    let (_, rest_after_open) = after_name.split_once('(')?;
    let (params_str, after_params_raw) = rest_after_open.split_once(')')?;
    let params = parse_field_list(params_str);

    let after_params = after_params_raw.trim();
    let mut ret_type: Option<String> = None;
    let mut ret_err_type: Option<String> = None;

    if let Some(after_arrow) = after_params.strip_prefix("->") {
        let ret_section = after_arrow.split('{').next().unwrap_or(after_arrow).trim();
        if let Some((ok_part, err_part)) = ret_section.split_once('!') {
            let ok_clean = clean_type_expr(ok_part);
            if !ok_clean.is_empty() {
                ret_type = Some(ok_clean);
            }
            let err_clean = clean_type_expr(err_part);
            if !err_clean.is_empty() {
                ret_err_type = Some(err_clean);
            }
        } else {
            let full_ret = clean_type_expr(ret_section);
            if !full_ret.is_empty() {
                let base = base_type_name(&full_ret);
                if base == "Outcome" || base == "Result" {
                    let gargs = extract_generic_args(&full_ret);
                    if let Some(err_arg) = gargs.get(1) {
                        ret_err_type = Some((*err_arg).to_string());
                    }
                }
                ret_type = Some(full_ret);
            }
        }
    }

    Some((params, ret_type, ret_err_type))
}

fn infer_rhs_type(
    rhs: &str,
    locals: &BTreeMap<String, String>,
    schema: &CompletionSchemaIndex,
) -> Option<String> {
    let trimmed = strip_line_comment(rhs).trim().trim_end_matches(';');
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("..") {
        return Some("Range".to_string());
    }
    if trimmed.starts_with('[') {
        return Some("Vec".to_string());
    }
    if let Some((ident, after)) = leading_ident(trimmed) {
        let after_trim = after.trim_start();
        let has_ctor_delim = after_trim.starts_with('(') || after_trim.starts_with('{');
        if has_ctor_delim && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
            return Some(ident.to_string());
        }
        if after_trim.is_empty() {
            return locals.get(ident).cloned();
        }
        if after_trim.starts_with('.') {
            return resolve_dotted_expr_type(trimmed, locals, schema);
        }
    }
    None
}

fn resolve_dotted_expr_type(
    expr: &str,
    locals: &BTreeMap<String, String>,
    schema: &CompletionSchemaIndex,
) -> Option<String> {
    let cleaned = expr
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    if cleaned.contains("..") {
        return Some("Range".to_string());
    }
    if cleaned.ends_with(".rev()")
        || cleaned.ends_with(".indexed()")
        || (cleaned.contains(".step(") && cleaned.ends_with(')'))
    {
        return Some("Range".to_string());
    }

    let mut segments = cleaned.split('.');
    let first = segments.next()?.trim();
    let first_ident = first.split('(').next().unwrap_or(first).trim();
    let mut current_ty = if let Some(ty) = locals.get(first_ident) {
        ty.clone()
    } else if schema.records.contains_key(first_ident) || schema.enums.contains_key(first_ident) {
        first_ident.to_string()
    } else {
        return None;
    };

    for seg in segments {
        let seg_clean = seg.trim();
        if seg_clean.is_empty() {
            continue;
        }
        let seg_name = seg_clean.split('(').next().unwrap_or(seg_clean).trim();
        if matches!(seg_name, "rev" | "step" | "indexed") {
            current_ty = "Range".to_string();
            continue;
        }
        let base = base_type_name(&current_ty);
        let fields = schema.records.get(base)?;
        let mut found_ty: Option<&String> = None;
        for (fname, fty) in fields {
            if fname == seg_name {
                found_ty = Some(fty);
                break;
            }
        }
        let field_ty = found_ty?;
        current_ty = field_ty.clone();
    }

    Some(current_ty)
}

fn collect_enclosing_fn_context(
    lines: &[&str],
    cursor_line: usize,
    schema: &CompletionSchemaIndex,
) -> (EnclosingFnContext, usize) {
    let mut ctx = EnclosingFnContext::default();
    let mut brace_depth = 0usize;
    let mut fn_start_line: Option<usize> = None;

    let limit = cursor_line.min(lines.len().saturating_sub(1));
    for (i, raw_line) in lines.iter().enumerate().take(limit + 1) {
        let clean = strip_line_comment(raw_line);
        if brace_depth == 0
            && let Some((params, ret_ty, ret_err_ty)) = parse_fn_header_signature(clean)
        {
            ctx = EnclosingFnContext {
                locals: BTreeMap::new(),
                ret_type: ret_ty,
                ret_err_type: ret_err_ty,
            };
            for (pname, pty) in params {
                ctx.locals.insert(pname, pty);
            }
            fn_start_line = Some(i);
        }
        if i < cursor_line {
            let (opens, closes) = count_code_braces(clean);
            brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);
            if brace_depth == 0 {
                fn_start_line = None;
            }
        }
    }

    // Collect local `bind` / `let` / `for` declarations from the enclosing function start up to cursor_line
    if let Some(start) = fn_start_line {
        for raw_line in lines.iter().take(limit + 1).skip(start) {
            let trimmed = strip_line_comment(raw_line).trim();
            if let Some(after_bind) = trimmed
                .strip_prefix("bind ")
                .or_else(|| trimmed.strip_prefix("let "))
            {
                let after_mut = after_bind.strip_prefix("mut ").unwrap_or(after_bind);
                if let Some((var_name, after_name)) = leading_ident(after_mut) {
                    let after_name = after_name.trim_start();
                    if let Some(after_colon) = after_name.strip_prefix(':') {
                        let ty = clean_type_expr(after_colon);
                        if !ty.is_empty() {
                            ctx.locals.insert(var_name.to_string(), ty);
                        }
                    } else if let Some(after_eq) = after_name.strip_prefix('=')
                        && let Some(inferred) = infer_rhs_type(after_eq, &ctx.locals, schema)
                    {
                        ctx.locals.insert(var_name.to_string(), inferred);
                    }
                }
            } else if let Some(after_for) = trimmed.strip_prefix("for ")
                && let Some((var_name, after_name)) = leading_ident(after_for)
            {
                let after_in = after_name.trim_start().strip_prefix("in ").unwrap_or("");
                if after_in.contains("..") {
                    ctx.locals.insert(var_name.to_string(), "Int".to_string());
                } else if let Some(iter_ty) = infer_rhs_type(after_in, &ctx.locals, schema) {
                    let gargs = extract_generic_args(&iter_ty);
                    if let Some(elem_ty) = gargs.first() {
                        ctx.locals
                            .insert(var_name.to_string(), (*elem_ty).to_string());
                    }
                }
            }
        }
    }

    (ctx, brace_depth)
}

fn extract_trailing_expr(s: &str) -> &str {
    let trimmed = s.trim_end();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() {
        return "";
    }
    let mut i = bytes.len();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    while let Some(prev_idx) = i.checked_sub(1) {
        let Some(&b) = bytes.get(prev_idx) else {
            break;
        };
        if b == b')' {
            paren_depth += 1;
            i -= 1;
            continue;
        }
        if b == b'(' {
            if paren_depth > 0 {
                paren_depth -= 1;
                i -= 1;
                continue;
            }
            break;
        }
        if b == b']' {
            bracket_depth += 1;
            i -= 1;
            continue;
        }
        if b == b'[' {
            if bracket_depth > 0 {
                bracket_depth -= 1;
                i -= 1;
                continue;
            }
            break;
        }
        if paren_depth > 0 || bracket_depth > 0 {
            i -= 1;
            continue;
        }
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' {
            i -= 1;
            continue;
        }
        // Allow `..=` inclusive range token inside receiver expression
        if b == b'=' && i >= 3 && bytes.get(i - 2) == Some(&b'.') && bytes.get(i - 3) == Some(&b'.')
        {
            i -= 1;
            continue;
        }
        break;
    }

    trimmed.get(i..).unwrap_or("").trim()
}

fn ends_with_keyword(s: &str, kw: &str) -> bool {
    let trimmed = s.trim_end();
    let Some(prefix) = trimmed.strip_suffix(kw) else {
        return false;
    };
    prefix
        .as_bytes()
        .last()
        .is_none_or(|b| !is_scan_ident_continue(*b))
}

fn deterministic_iterable_methods() -> Vec<LspCompletionItem> {
    vec![
        LspCompletionItem::new(
            "indexed",
            LspCompletionKind::Method,
            "fn(self) -> IndexedIter",
            "indexed()",
            Some("Yields deterministic `(index, item)` pairs in canonical order.".to_string()),
        ),
        LspCompletionItem::new(
            "len",
            LspCompletionKind::Method,
            "fn(self) -> Int",
            "len()",
            Some("Returns the exact deterministic element count.".to_string()),
        ),
        LspCompletionItem::new(
            "rev",
            LspCompletionKind::Method,
            "fn(self) -> RevIter",
            "rev()",
            Some("Reverses iteration order deterministically.".to_string()),
        ),
        LspCompletionItem::new(
            "step",
            LspCompletionKind::Method,
            "fn(self, n: Int) -> StepIter",
            "step(n)",
            Some("Advances deterministic iteration by stride `n`.".to_string()),
        ),
    ]
}

fn builtin_methods_for_type(base_ty: &str) -> Vec<LspCompletionItem> {
    match base_ty {
        "Range" | "RangeInclusive" => deterministic_iterable_methods(),
        "Vec" | "Slice" | "Array" | "List" | "BTreeSet" => {
            let mut items = deterministic_iterable_methods();
            items.push(LspCompletionItem::new(
                "is_empty",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_empty()",
                Some("Returns `true` when the collection contains zero elements.".to_string()),
            ));
            items
        }
        "BTreeMap" => {
            let mut items = deterministic_iterable_methods();
            items.push(LspCompletionItem::new(
                "contains_key",
                LspCompletionKind::Method,
                "fn(self, key: K) -> Bool",
                "contains_key(key)",
                Some("Checks whether the ordered map contains `key`.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "get",
                LspCompletionKind::Method,
                "fn(self, key: K) -> Option<V>",
                "get(key)",
                Some("Looks up `key` in deterministic `BTreeMap` order.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "is_empty",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_empty()",
                Some("Returns `true` when the ordered map has no entries.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "keys",
                LspCompletionKind::Method,
                "fn(self) -> KeysIter",
                "keys()",
                Some("Iterates over map keys in strictly ascending order.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "values",
                LspCompletionKind::Method,
                "fn(self) -> ValuesIter",
                "values()",
                Some("Iterates over map values in canonical key order.".to_string()),
            ));
            items
        }
        "Untrusted" => vec![
            LspCompletionItem::new(
                "parse",
                LspCompletionKind::Method,
                "fn(self) -> Outcome<T, ParseError>",
                "parse()",
                Some("Parses Zone C `Untrusted` payload across the taint boundary.".to_string()),
            ),
            LspCompletionItem::new(
                "validate",
                LspCompletionKind::Method,
                "fn(self) -> Outcome<T, ValidationError>",
                "validate()",
                Some("Sanitizes Zone C `Untrusted` input into a verified value.".to_string()),
            ),
        ],
        "Outcome" | "Result" => vec![
            LspCompletionItem::new(
                "is_err",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_err()",
                Some("Returns `true` if this outcome is an error variant.".to_string()),
            ),
            LspCompletionItem::new(
                "is_ok",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_ok()",
                Some("Returns `true` if this outcome is a success value.".to_string()),
            ),
            LspCompletionItem::new(
                "map",
                LspCompletionKind::Method,
                "fn(self, f) -> Outcome<U, E>",
                "map(f)",
                Some("Transforms the success value while preserving the error.".to_string()),
            ),
            LspCompletionItem::new(
                "map_err",
                LspCompletionKind::Method,
                "fn(self, f) -> Outcome<T, F>",
                "map_err(f)",
                Some("Transforms the error value while preserving success.".to_string()),
            ),
        ],
        "Option" => vec![
            LspCompletionItem::new(
                "is_none",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_none()",
                Some("Returns `true` when the option is `.None`.".to_string()),
            ),
            LspCompletionItem::new(
                "is_some",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_some()",
                Some("Returns `true` when the option holds a value.".to_string()),
            ),
            LspCompletionItem::new(
                "map",
                LspCompletionKind::Method,
                "fn(self, f) -> Option<U>",
                "map(f)",
                Some("Transforms the contained value if present.".to_string()),
            ),
            LspCompletionItem::new(
                "unwrap_or",
                LspCompletionKind::Method,
                "fn(self, default: T) -> T",
                "unwrap_or(default)",
                Some("Returns the contained value or a deterministic fallback.".to_string()),
            ),
        ],
        "Decimal" => vec![
            LspCompletionItem::new(
                "abs",
                LspCompletionKind::Method,
                "fn(self) -> Decimal",
                "abs()",
                Some("Returns the exact absolute decimal value.".to_string()),
            ),
            LspCompletionItem::new(
                "round",
                LspCompletionKind::Method,
                "fn(self, scale: Int) -> Decimal",
                "round(scale)",
                Some("Rounds deterministically to `scale` fractional digits.".to_string()),
            ),
            LspCompletionItem::new(
                "scale",
                LspCompletionKind::Method,
                "fn(self) -> Int",
                "scale()",
                Some("Returns the fixed decimal scale.".to_string()),
            ),
        ],
        _ => Vec::new(),
    }
}

fn filter_and_sort_completions(
    items: Vec<LspCompletionItem>,
    typed_prefix: &str,
) -> Vec<LspCompletionItem> {
    let mut dedup: BTreeMap<(LspCompletionKind, String), LspCompletionItem> = BTreeMap::new();
    for item in items {
        if typed_prefix.is_empty() || item.label.starts_with(typed_prefix) {
            dedup.entry((item.kind, item.label.clone())).or_insert(item);
        }
    }
    dedup.into_values().collect()
}

fn emit_enum_variant_completions(
    enum_name: &str,
    schema: &CompletionSchemaIndex,
    typed_prefix: &str,
) -> Vec<LspCompletionItem> {
    let base = base_type_name(enum_name);
    let Some(variants) = schema.enums.get(base) else {
        return Vec::new();
    };
    let items: Vec<LspCompletionItem> = variants
        .iter()
        .map(|variant| {
            LspCompletionItem::new(
                variant.clone(),
                LspCompletionKind::EnumMember,
                format!("{base}.{variant}"),
                variant.clone(),
                Some(format!("Variant `.{variant}` of enum `{base}`.")),
            )
        })
        .collect();
    filter_and_sort_completions(items, typed_prefix)
}

fn anchor_completions(
    brace_depth: usize,
    fn_ctx: &EnclosingFnContext,
    typed_prefix: &str,
) -> Vec<LspCompletionItem> {
    let mut items = Vec::new();

    if brace_depth == 0 {
        // Top-level anchor keywords
        let top_keywords = [
            ("type", "Nominal record or algebraic sum type declaration"),
            (
                "fn",
                "Pure or explicitly effect-annotated function declaration",
            ),
            ("port", "World boundary I/O capability port contract"),
            (
                "bind",
                "Bind an implementation or simulation stub to a `port`",
            ),
            ("unit", "State unit / dimension declaration with invariants"),
            ("decide", "Explicit interactive decision hole"),
        ];
        for (kw, doc) in top_keywords {
            items.push(LspCompletionItem::new(
                kw,
                LspCompletionKind::Keyword,
                "Gift top-level keyword",
                kw,
                Some(doc.to_string()),
            ));
        }
    } else {
        // Statement-level anchor keywords
        let stmt_keywords = [
            ("bind", "Immutable local variable binding"),
            (
                "check",
                "Static or runtime invariant assertion with `else` error branch",
            ),
            ("when", "Guarded conditional branch"),
            ("match", "Exhaustive pattern matching expression"),
            ("for", "Deterministic bounded loop (`for i in 0..n`)"),
            ("else", "Fallback or error branch"),
        ];
        for (kw, doc) in stmt_keywords {
            items.push(LspCompletionItem::new(
                kw,
                LspCompletionKind::Keyword,
                "Gift statement keyword",
                kw,
                Some(doc.to_string()),
            ));
        }
        // In-scope locals
        for (var_name, var_ty) in &fn_ctx.locals {
            items.push(LspCompletionItem::new(
                var_name.clone(),
                LspCompletionKind::Field,
                format!("local: {var_ty}"),
                var_name.clone(),
                None,
            ));
        }
    }

    // Core Prelude types available at both top-level and statement anchors
    let prelude_types = [
        (
            "Untrusted",
            "Zone C tainted external boundary wrapper (`Untrusted<T>`)",
        ),
        ("Outcome", "Typed deterministic result (`Outcome<T, E>`)"),
        ("Option", "Optional value (`Option<T>`)"),
        ("Decimal", "Fixed-scale exact decimal (`Decimal<S>`)"),
    ];
    for (ty, doc) in prelude_types {
        items.push(LspCompletionItem::new(
            ty,
            LspCompletionKind::Type,
            "Gift Prelude type",
            ty,
            Some(doc.to_string()),
        ));
    }

    filter_and_sort_completions(items, typed_prefix)
}

pub(super) fn complete_in_source(src: &str, line: usize, col: usize) -> Vec<LspCompletionItem> {
    let lines: Vec<&str> = src.lines().collect();
    let line_str = lines.get(line).copied().unwrap_or("");
    let line_prefix = slice_line_prefix_at_col(line_str, col);

    let typed_len = line_prefix
        .as_bytes()
        .iter()
        .rev()
        .take_while(|b| is_scan_ident_continue(**b))
        .count();
    let split_idx = line_prefix.len().saturating_sub(typed_len);
    let before_typed = line_prefix.get(..split_idx).unwrap_or("");
    let typed_prefix = line_prefix.get(split_idx..).unwrap_or("");

    let schema = build_completion_schema_index(src);
    let (fn_ctx, brace_depth) = collect_enclosing_fn_context(&lines, line, &schema);

    // Trigger 1 & 2: Dot-triggered completion (`.` right before typed_prefix)
    if let Some(before_dot_raw) = before_typed.strip_suffix('.') {
        // Guard against `..` range operator being mistaken for member access
        if before_dot_raw.ends_with('.') {
            return Vec::new();
        }
        let before_dot = before_dot_raw.trim_end();

        // Mode A: Leading-dot variant completion after `else .` -> strictly return error / enum variants (0 noise)
        if ends_with_keyword(before_dot, "else") {
            if let Some(err_ty) = fn_ctx.ret_err_type.as_deref() {
                return emit_enum_variant_completions(err_ty, &schema, typed_prefix);
            }
            if let Some(ret_ty) = fn_ctx.ret_type.as_deref() {
                return emit_enum_variant_completions(ret_ty, &schema, typed_prefix);
            }
            return Vec::new();
        }

        // Mode B: Leading-dot variant completion after `== .` or `!= .` -> strictly LHS enum variants (0 noise)
        if let Some(lhs_raw) = before_dot
            .strip_suffix("==")
            .or_else(|| before_dot.strip_suffix("!="))
        {
            let lhs_expr = extract_trailing_expr(lhs_raw);
            if let Some(lhs_ty) = resolve_dotted_expr_type(lhs_expr, &fn_ctx.locals, &schema) {
                return emit_enum_variant_completions(&lhs_ty, &schema, typed_prefix);
            }
            return Vec::new();
        }

        // Mode C: Member access `expr.` -> exact entity/record fields + deterministic methods
        let receiver_expr = extract_trailing_expr(before_dot);
        if receiver_expr.is_empty() {
            return Vec::new();
        }

        let mut items = Vec::new();
        if let Some(resolved_ty) = resolve_dotted_expr_type(receiver_expr, &fn_ctx.locals, &schema)
        {
            let base = base_type_name(&resolved_ty);
            if let Some(fields) = schema.records.get(base) {
                for (fname, fty) in fields {
                    items.push(LspCompletionItem::new(
                        fname.clone(),
                        LspCompletionKind::Field,
                        format!("{base}.{fname}: {fty}"),
                        fname.clone(),
                        Some(format!("Field `{fname}: {fty}` on `{base}`.")),
                    ));
                }
            }
            if let Some(user_methods) = schema.methods.get(base) {
                for (mname, msig) in user_methods {
                    items.push(LspCompletionItem::new(
                        mname.clone(),
                        LspCompletionKind::Method,
                        msig.clone(),
                        format!("{mname}()"),
                        Some(format!("Method `{mname}` on `{base}`.")),
                    ));
                }
            }
            items.extend(builtin_methods_for_type(base));
        }

        return filter_and_sort_completions(items, typed_prefix);
    }

    // Trigger 3: Top-level / statement anchor completion
    anchor_completions(brace_depth, &fn_ctx, typed_prefix)
}

// ============================================================================
// Hover & Definition Lookup
// ============================================================================

pub(super) fn lookup_hover_markdown(symbol: &str) -> Option<&'static str> {
    match symbol {
        "design" => Some(
            "**`design`** *(Gift v1 keyword)*\n\nDeclares a deterministic state machine with typed state fields, guarded `on` command transitions, and verifiable `must` / `conserves` invariants.",
        ),
        "spec" => Some(
            "**`spec`** *(Gift v1 keyword)*\n\nDeclares a formal specification block checked statically and lowered into verifiable proof obligations.",
        ),
        "conserves" => Some(
            "**`conserves`** *(Gift v1 keyword)*\n\nDeclares a conservation invariant (for example, double-entry balance sum preservation) that every transition must uphold.",
        ),
        "must" => Some(
            "**`must`** *(Gift v1 keyword)*\n\nDeclares a mandatory safety invariant that must hold across all reachable states.",
        ),
        "forbid" => Some(
            "**`forbid`** *(Gift v1 keyword)*\n\nDeclares a forbidden state or effect transition rejected at compile/verification time.",
        ),
        "effect" => Some(
            "**`effect`** *(Gift v1 keyword)*\n\nDeclares an algebraic effect capability boundary. Pure functions cannot invoke undeclared effects (`E-EFF-PURE-VIOLATION`).",
        ),
        "handle" => Some(
            "**`handle`** *(Gift v1 keyword)*\n\nInstalls a typed effect handler for an effectful computation block.",
        ),
        "fn" => Some(
            "**`fn`** *(Gift v1 keyword)*\n\nDeclares a pure or explicitly effect-annotated Gift v1 function.",
        ),
        "type" => Some(
            "**`type`** *(Gift v1 keyword)*\n\nDeclares a nominal record or algebraic sum type.",
        ),
        "module" => Some(
            "**`module`** *(Gift v1 keyword)*\n\nDeclares the canonical dotted module path for a Gift v1 compilation unit.",
        ),
        "use" => Some(
            "**`use`** *(Gift v1 keyword)*\n\nImports symbols from another Gift v1 module or the deterministic standard prelude.",
        ),
        "on" => Some(
            "**`on`** *(Gift v1 keyword)*\n\nDefines a command transition handler inside a `design` block.",
        ),
        "when" => Some(
            "**`when`** *(Gift v1 keyword)*\n\nSpecifies a boolean precondition guard on a `design` transition or pattern arm.",
        ),
        "Decimal" => Some(
            "**`Decimal<S>`** *(Gift v1 exact numeric type)*\n\nFixed-scale exact decimal value backed by `i128`. Gift v1 forbids IEEE-754 floating-point types to guarantee deterministic financial arithmetic.",
        ),
        "BTreeMap" => Some(
            "**`BTreeMap<K, V>`** *(Gift v1 deterministic map)*\n\nOrdered key-value map with deterministic iteration order. Required in place of non-deterministic hash maps.",
        ),
        "BTreeSet" => Some(
            "**`BTreeSet<T>`** *(Gift v1 deterministic set)*\n\nOrdered set with deterministic iteration order. Required in place of non-deterministic hash sets.",
        ),
        "HashMap" => Some(
            "**`HashMap`** *(Forbidden — `E-COL-NONDETERMINISTIC`)*\n\nHash-based maps have non-deterministic iteration order and are forbidden in Gift v1. Replace with `BTreeMap<K, V>`.",
        ),
        "Int" => Some(
            "**`Int`** *(Gift v1 primitive)*\n\nSigned 128-bit exact integer (`i128`). Supports checked arithmetic operators `+?`, `-?`, `*?`.",
        ),
        "Bool" => Some("**`Bool`** *(Gift v1 primitive)*\n\nBoolean value (`true` or `false`)."),
        "Duration" => Some(
            "**`Duration`** *(Gift v1 SI duration type)*\n\nExact SI duration literal supporting `ms`, `s`, `m`, and `h`. Day suffixes (`1d`) are rejected (`E-LIT-DURATION-NO-DAYS`).",
        ),
        "Option" => Some(
            "**`Option<T>`** *(Gift v1 prelude type)*\n\nRepresents an optional value (`Some(T)` or `None`).",
        ),
        "Result" => Some(
            "**`Result<T, E>`** *(Gift v1 prelude type)*\n\nRepresents either a success value (`Ok(T)`) or a typed error (`Err(E)`).",
        ),
        "Vec" => Some(
            "**`Vec<T>`** *(Gift v1 collection)*\n\nContiguous growable sequence with deterministic order.",
        ),
        "always" => Some(
            "**`always`** *(Gift invariant primitive)*\n\nDeclares entity field domain invariants or port range preconditions (used by N-ary bitwidth synthesis and Wall-2 verification).",
        ),
        "keep" => Some(
            "**`keep`** *(Gift conservation primitive)*\n\nDeclares multi-variable conservation laws and template-polyhedron upper bounds across state fields (e.g. `keep buyer + seller + fee <= 255`), automatically proved by Wall-2 `GFC1 v2`.",
        ),
        "never" => {
            Some("**`never`** *(Gift prohibition primitive)*\n\nDeclares forbidden states that no reachable transition may ever enter.")
        }
        "port" => Some(
            "**`port`** *(Gift world-boundary port)*\n\nDeclares an explicit typed boundary contract between pure rules and external IO/protocols (`FE-04` enforces explicit parameter signatures).",
        ),
        "bind" => Some(
            "**`bind`** *(Gift port binding)*\n\nBinds a real driver, simulated clock `SimClock`, or test stub to a declared `port` interface.",
        ),
        "unit" => Some(
            "**`unit`** *(Gift dimensional unit)*\n\nDeclares a nominal dimensional type (e.g. `unit USD`, `unit ms`) to prevent accidental unit mixing.",
        ),
        "decide" => Some(
            "**`decide`** *(Gift interactive decision hole)*\n\nExplicitly marks an unfrozen branch to be resolved interactively by the architect or compiler without silent erasure.",
        ),
        "else" => Some(
            "**`else`** *(Gift P-1 keyword)*\n\nFallback branch for `when` or error-variant exit for `check <cond> else .<Variant>`.",
        ),
        "check" => Some(
            "**`check`** *(Gift P-1 keyword)*\n\nPrecondition guard (`check <cond> else .<Variant>`) that fails fast with a typed error variant.",
        ),
        "match" => Some(
            "**`match`** *(Gift P-1 keyword)*\n\nExhaustive pattern matching over sum types and values.",
        ),
        "for" => Some(
            "**`for`** *(Gift P-1 keyword)*\n\nBounded deterministic iteration (`for item in range_or_collection { ... }`).",
        ),
        "true" | "false" => Some(
            "**`Bool` literal** *(Gift P-1 keyword)*\n\nBoolean truth value (`true` or `false`).",
        ),
        "in" => Some(
            "**`in`** *(Gift P-1 contextual keyword)*\n\nIntroduces the bounded iterable source in a `for` loop.",
        ),
        "by" => Some(
            "**`by`** *(Gift P-1 contextual keyword)*\n\nSpecifies a deterministic step, ordering, or key projection.",
        ),
        "within" => Some(
            "**`within`** *(Gift P-1 contextual keyword)*\n\nSpecifies a bounded time or resource budget window.",
        ),
        "round" => Some(
            "**`round`** *(Gift P-1 contextual keyword)*\n\nSpecifies explicit deterministic rounding mode for exact `Decimal` arithmetic.",
        ),
        "break" => Some(
            "**`break`** *(Gift P-1 loop keyword)*\n\nExits the innermost enclosing bounded `for` loop.",
        ),
        "continue" => Some(
            "**`continue`** *(Gift P-1 loop keyword)*\n\nAdvances to the next iteration of the innermost enclosing `for` loop.",
        ),
        "Text" => Some("**`Text`** *(Gift v1 primitive)*\n\nUTF-8 encoded immutable text value."),
        "Outcome" => Some(
            "**`Outcome<T, E>`** *(Gift P-1 prelude type)*\n\nTyped fallible outcome (`Ok(T)` or domain error variant `.<Variant>`).",
        ),
        "Untrusted" => Some(
            "**`Untrusted<T>`** *(Gift Zone C taint wrapper)*\n\nMarks external input from Zone C host boundaries until validated via `check`.",
        ),
        _ => None,
    }
}

pub(super) fn lookup_unified_dynamic_hover(
    uri: &str,
    src: &str,
    line: usize,
    word: &str,
) -> Option<String> {
    if crate::detect_surface(src) == crate::Surface::Legacy {
        return None;
    }
    if let Ok(entity) = gift_v1_frontend::stage6_bitwidth_bridge::parse_omega_entity_intervals(src)
    {
        let mut matched_fields = Vec::new();
        for f in &entity.fields {
            if f.name == word {
                let opt = gift_v1_frontend::bitwidth_synth::synthesize_optimal_int(f.interval);
                matched_fields.push(format!(
                    "- `{}.{}`: range `[{}..={}]` -> auto-narrowed Rust native width **`{}`**",
                    entity.entity_name,
                    f.name,
                    f.interval.lo,
                    f.interval.hi,
                    opt.rust_type_name()
                ));
            }
        }
        if !matched_fields.is_empty() {
            return Some(format!(
                "**`{word}`** *(Gift bitwidth & conservation insight)*\n\n{}",
                matched_fields.join("\n")
            ));
        }
        if entity.entity_name == word
            && let Ok(cg) = gift_v1_frontend::stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(src)
        {
            return Some(format!(
                "**`{word}`** *(Gift entity layout & Wall-2 verified)*\n\n- Optimal compact layout: `{} B`\n- Compression vs i64: `{} bps`",
                cg.optimal_packed_bytes, cg.memory_saved_vs_i64_bps
            ));
        }
    }
    let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
    match frontend.check_p1_end_to_end(uri, src) {
        Ok(report) => {
            if let Ok(cst) = frontend.parse_p1_cst(src) {
                for item in &cst.items {
                    match item {
                        gift_v1_frontend::unified_cst::CstItem::Unit(u) => {
                            if u.name == word {
                                return Some(format!(
                                    "**`{word}`** *(P-1 Unit · Wall2 `{}`)*\n\n- Field count: `{}`",
                                    report.wall2_tag,
                                    u.fields.len()
                                ));
                            }
                            for f in &u.fields {
                                if f.name == word {
                                    return Some(format!(
                                        "**`{}.{}`** *(P-1 Unit field · Wall2 `{}`)*\n\n- Type: `{:?}`",
                                        u.name, f.name, report.wall2_tag, f.ty
                                    ));
                                }
                            }
                        }
                        gift_v1_frontend::unified_cst::CstItem::Decide(d) if d.name == word => {
                            return Some(format!(
                                "**`{word}`** *(P-1 Decide · Wall2 `{}`)*",
                                report.wall2_tag
                            ));
                        }
                        gift_v1_frontend::unified_cst::CstItem::Fn(f) if f.name == word => {
                            return Some(format!(
                                "**`{word}`** *(P-1 Fn · Wall2 `{}`)*",
                                report.wall2_tag
                            ));
                        }
                        _ => {}
                    }
                }
            }
            None
        }
        Err(errs) => {
            let lsp_line1 = line + 1;
            let hit = errs
                .iter()
                .find(|d| d.contains(&format!("({lsp_line1}:")) || d.contains(word))
                .or_else(|| errs.first())?;
            let (code, msg, _, _) = parse_p1_diag_line(hit);
            Some(format!("**[{code}]** `{msg}`"))
        }
    }
}

pub(super) fn lookup_local_symbol_hover(src: &str, symbol: &str) -> Option<String> {
    let (line_idx, _) = find_local_definition(src, symbol)?;
    let def_line = src.lines().nth(line_idx)?.trim();
    Some(format!(
        "```gift\n{def_line}\n```\n\nDefined on line {}.",
        line_idx + 1
    ))
}
