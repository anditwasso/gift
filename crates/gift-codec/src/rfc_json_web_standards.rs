//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! World-standard JSON, CSV, URI Template, Web Linking, W3C Trace Context,
//! and CNCF CloudEvents 1.0 deterministic codecs and validators:
//!
//! 1. RFC 8785 JCS Canonical JSON (UTF-16 code-unit key ordering, section 3.2.3)
//! 2. RFC 6901 JSON Pointer (`~1` -> `/`, `~0` -> `~` unescaping & resolution)
//! 3. RFC 6902 JSON Patch (`Add`, `Remove`, `Replace`) & RFC 7396 Merge Patch
//! 4. RFC 4180 CSV row parser & formatter (quoted fields, `""` escaping, embedded commas)
//! 5. RFC 6570 URI Template Level 1-2 (`{var}` and `{+var}` percent-encoding)
//! 6. RFC 8288 Web Linking (`Link` header parser & formatter)
//! 7. W3C Trace Context (`traceparent` 16-byte trace-id / 8-byte parent-id)
//! 8. CNCF CloudEvents 1.0 envelope validator

use std::collections::BTreeMap;
use std::fmt::Write as _;

const ERR_JSON_POINTER_INVALID: &str = "E-CODEC-JSON-POINTER-INVALID";
const ERR_JSON_PATCH_FAILED: &str = "E-CODEC-JSON-PATCH-FAILED";
const ERR_CSV_MALFORMED: &str = "E-CODEC-CSV-MALFORMED";
const ERR_URI_TEMPLATE_INVALID: &str = "E-CODEC-URI-TEMPLATE-INVALID";
const ERR_WEB_LINK_INVALID: &str = "E-CODEC-WEB-LINK-INVALID";
const ERR_TRACEPARENT_INVALID: &str = "E-CODEC-TRACEPARENT-INVALID";
const ERR_CLOUDEVENT_INVALID: &str = "E-CODEC-CLOUDEVENT-INVALID";

// ============================================================================
// 1. RFC 8785 JCS Canonical JSON
// ============================================================================

/// Deterministic JSON value tree supporting RFC 8785 JCS canonicalization
/// (strictly integer numbers; zero floating-point non-determinism).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JcsValue {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<JcsValue>),
    Object(BTreeMap<String, JcsValue>),
}

impl JcsValue {
    /// Serializes this value into RFC 8785 JCS canonical JSON with zero
    /// insignificant whitespace and UTF-16 code-unit object key ordering
    /// (RFC 8785 section 3.2.3).
    #[must_use]
    pub fn to_canonical_json(&self) -> String {
        let mut out = String::new();
        self.write_canonical(&mut out);
        out
    }

    fn write_canonical(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(true) => out.push_str("true"),
            Self::Bool(false) => out.push_str("false"),
            Self::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Self::Str(s) => write_jcs_escaped_str(out, s),
            Self::Array(items) => {
                out.push('[');
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    item.write_canonical(out);
                }
                out.push(']');
            }
            Self::Object(map) => {
                let mut entries: Vec<(&String, &Self)> = map.iter().collect();
                entries.sort_by(|(ka, _), (kb, _)| ka.encode_utf16().cmp(kb.encode_utf16()));
                out.push('{');
                for (idx, (k, v)) in entries.into_iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    write_jcs_escaped_str(out, k);
                    out.push(':');
                    v.write_canonical(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_jcs_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ============================================================================
// 2. RFC 6901 JSON Pointer
// ============================================================================

/// Parsed RFC 6901 JSON Pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonPointer {
    tokens: Vec<String>,
}

impl JsonPointer {
    /// Parses an RFC 6901 JSON Pointer string (`""` for root, or `"/seg/..."`),
    /// unescaping `~1` -> `/` and `~0` -> `~` in a single pass.
    ///
    /// # Errors
    /// Returns `ERR_JSON_POINTER_INVALID` if a non-empty pointer does not start
    /// with `'/'` or contains an invalid `~` escape sequence.
    pub fn parse(input: &str) -> Result<Self, String> {
        if input.is_empty() {
            return Ok(Self { tokens: Vec::new() });
        }
        let Some(rest) = input.strip_prefix('/') else {
            return Err(format!(
                "{ERR_JSON_POINTER_INVALID}: non-empty JSON Pointer must start with '/'"
            ));
        };
        let mut tokens = Vec::new();
        for raw_seg in rest.split('/') {
            tokens.push(unescape_json_pointer_token(raw_seg)?);
        }
        Ok(Self { tokens })
    }

    /// Returns the unescaped reference tokens in order.
    #[must_use]
    pub fn tokens(&self) -> &[String] {
        &self.tokens
    }

    /// Resolves this pointer against `doc`, returning `None` if any segment is missing.
    #[must_use]
    pub fn resolve<'a>(&self, doc: &'a JcsValue) -> Option<&'a JcsValue> {
        let mut current = doc;
        for tok in &self.tokens {
            match current {
                JcsValue::Object(map) => {
                    current = map.get(tok)?;
                }
                JcsValue::Array(items) => {
                    let idx = parse_rfc6901_array_index(tok)?;
                    current = items.get(idx)?;
                }
                _ => return None,
            }
        }
        Some(current)
    }
}

fn unescape_json_pointer_token(raw: &str) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '~' {
            match chars.next() {
                Some('0') => out.push('~'),
                Some('1') => out.push('/'),
                _ => {
                    return Err(format!(
                        "{ERR_JSON_POINTER_INVALID}: invalid escape sequence in token `{raw}`"
                    ));
                }
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn parse_rfc6901_array_index(tok: &str) -> Option<usize> {
    if tok == "0" {
        return Some(0);
    }
    let mut bytes = tok.bytes();
    let first = bytes.next()?;
    if !matches!(first, b'1'..=b'9') {
        return None;
    }
    if !bytes.all(|b| b.is_ascii_digit()) {
        return None;
    }
    tok.parse::<usize>().ok()
}

// ============================================================================
// 3. RFC 7396 Merge Patch & RFC 6902 JSON Patch
// ============================================================================

/// Applies an RFC 7396 JSON Merge Patch to `target` without mutating inputs.
#[must_use]
pub fn apply_merge_patch(target: &JcsValue, patch: &JcsValue) -> JcsValue {
    let JcsValue::Object(patch_map) = patch else {
        return patch.clone();
    };
    let mut result_map = match target {
        JcsValue::Object(target_map) => target_map.clone(),
        _ => BTreeMap::new(),
    };
    for (key, patch_val) in patch_map {
        if *patch_val == JcsValue::Null {
            result_map.remove(key);
        } else {
            let existing = result_map.get(key).unwrap_or(&JcsValue::Null);
            let merged = apply_merge_patch(existing, patch_val);
            result_map.insert(key.clone(), merged);
        }
    }
    JcsValue::Object(result_map)
}

/// Subset of RFC 6902 JSON Patch operations (`Add`, `Remove`, `Replace`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonPatchOp {
    Add { path: String, value: JcsValue },
    Remove { path: String },
    Replace { path: String, value: JcsValue },
}

/// Applies a sequence of RFC 6902 JSON Patch operations atomically to a clone of `target`.
///
/// # Errors
/// Returns `ERR_JSON_PATCH_FAILED` (or `ERR_JSON_POINTER_INVALID`) if any pointer
/// is invalid or references a non-existent parent/target slot.
pub fn apply_patch(target: &JcsValue, ops: &[JsonPatchOp]) -> Result<JcsValue, String> {
    let mut doc = target.clone();
    for op in ops {
        match op {
            JsonPatchOp::Add { path, value } => {
                let ptr = JsonPointer::parse(path)?;
                apply_patch_add(&mut doc, ptr.tokens(), value.clone())?;
            }
            JsonPatchOp::Remove { path } => {
                let ptr = JsonPointer::parse(path)?;
                apply_patch_remove(&mut doc, ptr.tokens())?;
            }
            JsonPatchOp::Replace { path, value } => {
                let ptr = JsonPointer::parse(path)?;
                apply_patch_replace(&mut doc, ptr.tokens(), value.clone())?;
            }
        }
    }
    Ok(doc)
}

fn resolve_parent_mut<'a>(
    doc: &'a mut JcsValue,
    parent_tokens: &[String],
) -> Result<&'a mut JcsValue, String> {
    let mut current = doc;
    for tok in parent_tokens {
        match current {
            JcsValue::Object(map) => {
                current = map.get_mut(tok).ok_or_else(|| {
                    format!("{ERR_JSON_PATCH_FAILED}: missing parent object key `{tok}`")
                })?;
            }
            JcsValue::Array(items) => {
                let idx = parse_rfc6901_array_index(tok).ok_or_else(|| {
                    format!("{ERR_JSON_PATCH_FAILED}: invalid parent array index `{tok}`")
                })?;
                current = items.get_mut(idx).ok_or_else(|| {
                    format!("{ERR_JSON_PATCH_FAILED}: parent array index {idx} out of bounds")
                })?;
            }
            _ => {
                return Err(format!(
                    "{ERR_JSON_PATCH_FAILED}: cannot traverse non-container at `{tok}`"
                ));
            }
        }
    }
    Ok(current)
}

fn apply_patch_add(doc: &mut JcsValue, tokens: &[String], value: JcsValue) -> Result<(), String> {
    let Some((last, parent_tokens)) = tokens.split_last() else {
        *doc = value;
        return Ok(());
    };
    let parent = resolve_parent_mut(doc, parent_tokens)?;
    match parent {
        JcsValue::Object(map) => {
            map.insert(last.clone(), value);
            Ok(())
        }
        JcsValue::Array(items) => {
            if last == "-" {
                items.push(value);
                return Ok(());
            }
            let idx = parse_rfc6901_array_index(last).ok_or_else(|| {
                format!("{ERR_JSON_PATCH_FAILED}: invalid array index `{last}` in add")
            })?;
            if idx > items.len() {
                return Err(format!(
                    "{ERR_JSON_PATCH_FAILED}: add index {idx} exceeds array length {}",
                    items.len()
                ));
            }
            items.insert(idx, value);
            Ok(())
        }
        _ => Err(format!(
            "{ERR_JSON_PATCH_FAILED}: cannot add `{last}` to non-container"
        )),
    }
}

fn apply_patch_remove(doc: &mut JcsValue, tokens: &[String]) -> Result<(), String> {
    let Some((last, parent_tokens)) = tokens.split_last() else {
        return Err(format!(
            "{ERR_JSON_PATCH_FAILED}: cannot remove root document"
        ));
    };
    let parent = resolve_parent_mut(doc, parent_tokens)?;
    match parent {
        JcsValue::Object(map) => {
            if map.remove(last).is_none() {
                return Err(format!(
                    "{ERR_JSON_PATCH_FAILED}: remove key `{last}` does not exist"
                ));
            }
            Ok(())
        }
        JcsValue::Array(items) => {
            let idx = parse_rfc6901_array_index(last).ok_or_else(|| {
                format!("{ERR_JSON_PATCH_FAILED}: invalid array index `{last}` in remove")
            })?;
            if idx >= items.len() {
                return Err(format!(
                    "{ERR_JSON_PATCH_FAILED}: remove index {idx} out of bounds"
                ));
            }
            items.remove(idx);
            Ok(())
        }
        _ => Err(format!(
            "{ERR_JSON_PATCH_FAILED}: cannot remove `{last}` from non-container"
        )),
    }
}

fn apply_patch_replace(
    doc: &mut JcsValue,
    tokens: &[String],
    value: JcsValue,
) -> Result<(), String> {
    let Some((last, parent_tokens)) = tokens.split_last() else {
        *doc = value;
        return Ok(());
    };
    let parent = resolve_parent_mut(doc, parent_tokens)?;
    match parent {
        JcsValue::Object(map) => {
            let slot = map.get_mut(last).ok_or_else(|| {
                format!("{ERR_JSON_PATCH_FAILED}: replace key `{last}` does not exist")
            })?;
            *slot = value;
            Ok(())
        }
        JcsValue::Array(items) => {
            let idx = parse_rfc6901_array_index(last).ok_or_else(|| {
                format!("{ERR_JSON_PATCH_FAILED}: invalid array index `{last}` in replace")
            })?;
            let slot = items.get_mut(idx).ok_or_else(|| {
                format!("{ERR_JSON_PATCH_FAILED}: replace index {idx} out of bounds")
            })?;
            *slot = value;
            Ok(())
        }
        _ => Err(format!(
            "{ERR_JSON_PATCH_FAILED}: cannot replace `{last}` in non-container"
        )),
    }
}

// ============================================================================
// 4. RFC 4180 CSV
// ============================================================================

/// Parses a single RFC 4180 CSV row, supporting double-quoted fields,
/// escaped `""` quotes, and embedded commas.
///
/// # Errors
/// Returns `ERR_CSV_MALFORMED` on unclosed quoted fields or unescaped quotes.
pub fn csv_parse_row(line: &str) -> Result<Vec<String>, String> {
    let trimmed = line
        .strip_suffix('\n')
        .unwrap_or(line)
        .strip_suffix('\r')
        .unwrap_or(line.strip_suffix('\n').unwrap_or(line));
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let mut fields = Vec::new();
    let mut chars = trimmed.chars().peekable();
    loop {
        let mut field = String::new();
        if chars.peek() == Some(&'"') {
            let _ = chars.next();
            let mut closed = false;
            while let Some(ch) = chars.next() {
                if ch == '"' {
                    if chars.peek() == Some(&'"') {
                        let _ = chars.next();
                        field.push('"');
                    } else {
                        closed = true;
                        break;
                    }
                } else {
                    field.push(ch);
                }
            }
            if !closed {
                return Err(format!(
                    "{ERR_CSV_MALFORMED}: unterminated quoted CSV field"
                ));
            }
            fields.push(field);
            match chars.next() {
                None => break,
                Some(',') => continue,
                Some(other) => {
                    return Err(format!(
                        "{ERR_CSV_MALFORMED}: unexpected character `{other}` after closing quote"
                    ));
                }
            }
        } else {
            let mut ended_with_comma = false;
            for ch in chars.by_ref() {
                if ch == ',' {
                    ended_with_comma = true;
                    break;
                }
                if ch == '"' {
                    return Err(format!(
                        "{ERR_CSV_MALFORMED}: unexpected quote inside unquoted CSV field"
                    ));
                }
                field.push(ch);
            }
            fields.push(field);
            if !ended_with_comma {
                break;
            }
        }
    }
    Ok(fields)
}

/// Formats a slice of field values as an RFC 4180 CSV row, quoting fields that
/// contain commas, double quotes, CR, or LF and escaping `"` as `""`.
#[must_use]
pub fn csv_format_row(fields: &[&str]) -> String {
    let mut out = String::new();
    for (idx, field) in fields.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let needs_quote = field.contains(',')
            || field.contains('"')
            || field.contains('\n')
            || field.contains('\r');
        if needs_quote {
            out.push('"');
            for ch in field.chars() {
                if ch == '"' {
                    out.push_str("\"\"");
                } else {
                    out.push(ch);
                }
            }
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out
}

// ============================================================================
// 5. RFC 6570 URI Template (Level 1-2)
// ============================================================================

/// Expands an RFC 6570 Level 1-2 URI Template supporting `{var}` (simple string
/// expansion) and `{+var}` (reserved string expansion) with deterministic
/// uppercase percent-encoding.
///
/// # Errors
/// Returns `ERR_URI_TEMPLATE_INVALID` on unclosed `{`, stray `}`, empty
/// expression, or invalid variable name.
pub fn expand_uri_template(
    template: &str,
    vars: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars();
    while let Some(ch) = chars.next() {
        if ch == '}' {
            return Err(format!(
                "{ERR_URI_TEMPLATE_INVALID}: unmatched closing brace `}}`"
            ));
        }
        if ch != '{' {
            out.push(ch);
            continue;
        }
        let mut expr = String::new();
        let mut closed = false;
        for inner in chars.by_ref() {
            if inner == '}' {
                closed = true;
                break;
            }
            if inner == '{' {
                return Err(format!(
                    "{ERR_URI_TEMPLATE_INVALID}: nested opening brace `{{`"
                ));
            }
            expr.push(inner);
        }
        if !closed {
            return Err(format!(
                "{ERR_URI_TEMPLATE_INVALID}: unclosed template expression"
            ));
        }
        if expr.is_empty() {
            return Err(format!(
                "{ERR_URI_TEMPLATE_INVALID}: empty template expression `{{}}`"
            ));
        }
        let (allow_reserved, var_list) = match expr.strip_prefix('+') {
            Some(rest) => (true, rest),
            None => (false, expr.as_str()),
        };
        if var_list.is_empty() {
            return Err(format!(
                "{ERR_URI_TEMPLATE_INVALID}: missing variable name in `{{{expr}}}`"
            ));
        }
        let mut wrote_any = false;
        for var_name in var_list.split(',') {
            if !is_valid_uri_template_var(var_name) {
                return Err(format!(
                    "{ERR_URI_TEMPLATE_INVALID}: invalid variable name `{var_name}`"
                ));
            }
            if let Some(val) = vars.get(var_name) {
                if wrote_any {
                    out.push(',');
                }
                percent_encode_uri_value(&mut out, val, allow_reserved);
                wrote_any = true;
            }
        }
    }
    Ok(out)
}

fn is_valid_uri_template_var(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

fn is_rfc6570_unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~')
}

fn is_rfc6570_reserved(b: u8) -> bool {
    matches!(
        b,
        b':' | b'/'
            | b'?'
            | b'#'
            | b'['
            | b']'
            | b'@'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'='
    )
}

fn percent_encode_uri_value(out: &mut String, val: &str, allow_reserved: bool) {
    for b in val.bytes() {
        if is_rfc6570_unreserved(b) || (allow_reserved && is_rfc6570_reserved(b)) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
}

// ============================================================================
// 6. RFC 8288 Web Linking
// ============================================================================

/// RFC 8288 Web Link entry (`<target>; rel="rel"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebLink {
    pub target: String,
    pub rel: String,
}

/// Formats a slice of [`WebLink`] values into an RFC 8288 `Link` HTTP header value.
#[must_use]
pub fn format_link_header(links: &[WebLink]) -> String {
    let mut out = String::new();
    for (idx, link) in links.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "<{}>; rel=\"{}\"", link.target, link.rel);
    }
    out
}

/// Parses an RFC 8288 `Link` header value into [`WebLink`] entries.
///
/// # Errors
/// Returns `ERR_WEB_LINK_INVALID` if an entry lacks `<target>` or a non-empty `rel` parameter.
pub fn parse_link_header(header: &str) -> Result<Vec<WebLink>, String> {
    let trimmed = header.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let parts = split_link_entries(trimmed)?;
    let mut links = Vec::with_capacity(parts.len());
    for part in parts {
        let entry = part.trim();
        let Some(after_lt) = entry.strip_prefix('<') else {
            return Err(format!(
                "{ERR_WEB_LINK_INVALID}: link entry must start with `<`: `{entry}`"
            ));
        };
        let Some((target_raw, params_raw)) = after_lt.split_once('>') else {
            return Err(format!(
                "{ERR_WEB_LINK_INVALID}: missing closing `>` in link entry `{entry}`"
            ));
        };
        let target = target_raw.trim();
        if target.is_empty() {
            return Err(format!("{ERR_WEB_LINK_INVALID}: empty link target URI"));
        }
        let mut rel_found: Option<String> = None;
        for param in params_raw.split(';') {
            let p = param.trim();
            if p.is_empty() {
                continue;
            }
            if let Some((k, v)) = p.split_once('=')
                && k.trim().eq_ignore_ascii_case("rel")
            {
                let v_trim = v.trim();
                let unquoted = v_trim
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .unwrap_or(v_trim)
                    .trim();
                if !unquoted.is_empty() {
                    rel_found = Some(unquoted.to_owned());
                }
            }
        }
        let rel = rel_found.ok_or_else(|| {
            format!("{ERR_WEB_LINK_INVALID}: missing `rel` parameter for `<{target}>`")
        })?;
        links.push(WebLink {
            target: target.to_owned(),
            rel,
        });
    }
    Ok(links)
}

fn split_link_entries(input: &str) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    let mut current = String::new();
    let mut in_angle = false;
    let mut in_quote = false;
    for ch in input.chars() {
        match ch {
            '<' if !in_quote => {
                in_angle = true;
                current.push(ch);
            }
            '>' if !in_quote => {
                in_angle = false;
                current.push(ch);
            }
            '"' if !in_angle => {
                in_quote = !in_quote;
                current.push(ch);
            }
            ',' if !in_angle && !in_quote => {
                entries.push(current);
                current = String::new();
            }
            other => current.push(other),
        }
    }
    if in_angle || in_quote {
        return Err(format!(
            "{ERR_WEB_LINK_INVALID}: unterminated delimiter in Link header"
        ));
    }
    if !current.trim().is_empty() {
        entries.push(current);
    }
    Ok(entries)
}

// ============================================================================
// 7. W3C Trace Context (`traceparent`)
// ============================================================================

/// W3C Trace Context `traceparent` header representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceParent {
    pub version: u8,
    pub trace_id: [u8; 16],
    pub parent_id: [u8; 8],
    pub trace_flags: u8,
}

impl TraceParent {
    /// Parses a W3C Trace Context `traceparent` header (`00-<32hex>-<16hex>-<2hex>`),
    /// rejecting uppercase hex, version `ff`, all-zero `trace_id`, and all-zero `parent_id`.
    ///
    /// # Errors
    /// Returns `ERR_TRACEPARENT_INVALID` on any syntax or semantic violation.
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut parts = input.split('-');
        let (Some(ver_s), Some(trace_s), Some(parent_s), Some(flags_s), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(format!(
                "{ERR_TRACEPARENT_INVALID}: traceparent must have exactly 4 hyphen-separated fields"
            ));
        };

        let mut ver_buf = [0u8; 1];
        decode_lower_hex_exact(ver_s, &mut ver_buf)?;
        let [version] = ver_buf;
        if version == 0xff {
            return Err(format!(
                "{ERR_TRACEPARENT_INVALID}: version `ff` is forbidden by W3C Trace Context"
            ));
        }

        let mut trace_id = [0u8; 16];
        decode_lower_hex_exact(trace_s, &mut trace_id)?;
        if trace_id == [0u8; 16] {
            return Err(format!(
                "{ERR_TRACEPARENT_INVALID}: all-zero trace-id is forbidden"
            ));
        }

        let mut parent_id = [0u8; 8];
        decode_lower_hex_exact(parent_s, &mut parent_id)?;
        if parent_id == [0u8; 8] {
            return Err(format!(
                "{ERR_TRACEPARENT_INVALID}: all-zero parent-id is forbidden"
            ));
        }

        let mut flags_buf = [0u8; 1];
        decode_lower_hex_exact(flags_s, &mut flags_buf)?;
        let [trace_flags] = flags_buf;

        Ok(Self {
            version,
            trace_id,
            parent_id,
            trace_flags,
        })
    }

    /// Formats this `TraceParent` as lowercase `vv-<32hex>-<16hex>-<2hex>`.
    #[must_use]
    pub fn format(&self) -> String {
        let mut out = String::with_capacity(55);
        let _ = write!(out, "{:02x}-", self.version);
        for b in self.trace_id {
            let _ = write!(out, "{b:02x}");
        }
        out.push('-');
        for b in self.parent_id {
            let _ = write!(out, "{b:02x}");
        }
        let _ = write!(out, "-{:02x}", self.trace_flags);
        out
    }
}

fn decode_lower_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

fn decode_lower_hex_exact(hex: &str, dst: &mut [u8]) -> Result<(), String> {
    if hex.len() != dst.len().saturating_mul(2) {
        return Err(format!(
            "{ERR_TRACEPARENT_INVALID}: expected {} lowercase hex chars, got {}",
            dst.len().saturating_mul(2),
            hex.len()
        ));
    }
    let mut bytes = hex.bytes();
    for slot in dst.iter_mut() {
        let (Some(hi_b), Some(lo_b)) = (bytes.next(), bytes.next()) else {
            return Err(format!("{ERR_TRACEPARENT_INVALID}: truncated hex field"));
        };
        let (Some(hi), Some(lo)) = (decode_lower_hex_nibble(hi_b), decode_lower_hex_nibble(lo_b))
        else {
            return Err(format!(
                "{ERR_TRACEPARENT_INVALID}: non-lowercase-hex character in `{hex}`"
            ));
        };
        *slot = (hi << 4) | lo;
    }
    Ok(())
}

// ============================================================================
// 8. CNCF CloudEvents 1.0
// ============================================================================

/// CNCF CloudEvents 1.0 structured event envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudEvent {
    pub id: String,
    pub source: String,
    pub specversion: String,
    pub event_type: String,
    pub datacontenttype: Option<String>,
    pub subject: Option<String>,
    pub time_rfc3339: Option<String>,
    pub data_json: Option<String>,
}

impl CloudEvent {
    /// Validates required CloudEvents 1.0 context attributes (`id`, `source`,
    /// `specversion == "1.0"`, `event_type`) and optional attribute hygiene.
    ///
    /// # Errors
    /// Returns `ERR_CLOUDEVENT_INVALID` if any required attribute is missing/empty
    /// or `specversion` is not `"1.0"`.
    pub fn validate(&self) -> Result<(), String> {
        if self.specversion != "1.0" {
            return Err(format!(
                "{ERR_CLOUDEVENT_INVALID}: specversion must be \"1.0\", got `{}`",
                self.specversion
            ));
        }
        if self.id.trim().is_empty() {
            return Err(format!(
                "{ERR_CLOUDEVENT_INVALID}: required attribute `id` must be non-empty"
            ));
        }
        if self.source.trim().is_empty() {
            return Err(format!(
                "{ERR_CLOUDEVENT_INVALID}: required attribute `source` must be non-empty"
            ));
        }
        if self.event_type.trim().is_empty() {
            return Err(format!(
                "{ERR_CLOUDEVENT_INVALID}: required attribute `type` must be non-empty"
            ));
        }
        if let Some(ref dct) = self.datacontenttype
            && dct.trim().is_empty()
        {
            return Err(format!(
                "{ERR_CLOUDEVENT_INVALID}: optional `datacontenttype` cannot be empty when set"
            ));
        }
        if let Some(ref subj) = self.subject
            && subj.trim().is_empty()
        {
            return Err(format!(
                "{ERR_CLOUDEVENT_INVALID}: optional `subject` cannot be empty when set"
            ));
        }
        if let Some(ref ts) = self.time_rfc3339
            && !is_plausible_rfc3339_timestamp(ts)
        {
            return Err(format!(
                "{ERR_CLOUDEVENT_INVALID}: invalid RFC 3339 timestamp `{ts}`"
            ));
        }
        Ok(())
    }
}

fn is_plausible_rfc3339_timestamp(ts: &str) -> bool {
    // Minimum RFC 3339 form: YYYY-MM-DDTHH:MM:SSZ (20 ASCII chars).
    if ts.len() < 20 || !ts.is_ascii() {
        return false;
    }
    let has_t = ts.contains('T') || ts.contains('t');
    let has_tz =
        ts.ends_with('Z') || ts.ends_with('z') || ts.contains('+') || ts.matches('-').count() >= 3;
    has_t && has_tz
}

// ============================================================================
// Unit Tests (All 8 World Standards)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc8785_jcs_canonical_json_utf16_key_order_and_escaping() {
        let mut map = BTreeMap::new();
        map.insert("z".to_owned(), JcsValue::Int(1));
        map.insert(
            "a".to_owned(),
            JcsValue::Str("line1\n\"quoted\"\t\\".to_owned()),
        );
        // RFC 8785 section 3.2.3: U+1F600 (surrogate 0xD83D 0xDE00) MUST sort BEFORE U+E000.
        map.insert("\u{E000}".to_owned(), JcsValue::Bool(false));
        map.insert("\u{1F600}".to_owned(), JcsValue::Bool(true));

        let doc = JcsValue::Object(map);
        let canonical = doc.to_canonical_json();
        assert_eq!(
            canonical,
            "{\"a\":\"line1\\n\\\"quoted\\\"\\t\\\\\",\"z\":1,\"\u{1F600}\":true,\"\u{E000}\":false}"
        );
    }

    #[test]
    fn rfc6901_json_pointer_unescaping_and_resolution() {
        let mut inner = BTreeMap::new();
        inner.insert("a/b".to_owned(), JcsValue::Int(42));
        inner.insert("m~n".to_owned(), JcsValue::Str("tilde".to_owned()));
        inner.insert("~1".to_owned(), JcsValue::Bool(true));
        let mut root_map = BTreeMap::new();
        root_map.insert(
            "items".to_owned(),
            JcsValue::Array(vec![JcsValue::Object(inner)]),
        );
        let doc = JcsValue::Object(root_map);

        let p_slash = JsonPointer::parse("/items/0/a~1b").expect("valid pointer");
        assert_eq!(p_slash.resolve(&doc), Some(&JcsValue::Int(42)));

        let p_tilde = JsonPointer::parse("/items/0/m~0n").expect("valid pointer");
        assert_eq!(
            p_tilde.resolve(&doc),
            Some(&JcsValue::Str("tilde".to_owned()))
        );

        // RFC 6901 section 4: `~01` unescapes to `~1`, NOT `/`.
        let p_tilde_one = JsonPointer::parse("/items/0/~01").expect("valid pointer");
        assert_eq!(p_tilde_one.resolve(&doc), Some(&JcsValue::Bool(true)));

        // Root pointer.
        let p_root = JsonPointer::parse("").expect("root pointer");
        assert_eq!(p_root.resolve(&doc), Some(&doc));

        // Rejects missing leading slash and malformed escape.
        assert!(JsonPointer::parse("items/0").is_err());
        assert!(JsonPointer::parse("/items/~2").is_err());
    }

    #[test]
    fn rfc7396_merge_patch_and_rfc6902_json_patch() {
        let mut base = BTreeMap::new();
        base.insert("title".to_owned(), JcsValue::Str("v1".to_owned()));
        base.insert("obsolete".to_owned(), JcsValue::Int(99));
        let target = JcsValue::Object(base);

        let mut merge = BTreeMap::new();
        merge.insert("title".to_owned(), JcsValue::Str("v2".to_owned()));
        merge.insert("obsolete".to_owned(), JcsValue::Null);
        merge.insert(
            "tags".to_owned(),
            JcsValue::Array(vec![JcsValue::Str("core".to_owned())]),
        );
        let merged = apply_merge_patch(&target, &JcsValue::Object(merge));
        assert_eq!(
            merged.to_canonical_json(),
            "{\"tags\":[\"core\"],\"title\":\"v2\"}"
        );

        let patched = apply_patch(
            &merged,
            &[
                JsonPatchOp::Add {
                    path: "/tags/-".to_owned(),
                    value: JcsValue::Str("jcs".to_owned()),
                },
                JsonPatchOp::Replace {
                    path: "/title".to_owned(),
                    value: JcsValue::Str("v3".to_owned()),
                },
                JsonPatchOp::Remove {
                    path: "/tags/0".to_owned(),
                },
            ],
        )
        .expect("valid json patch");
        assert_eq!(
            patched.to_canonical_json(),
            "{\"tags\":[\"jcs\"],\"title\":\"v3\"}"
        );

        // Removing missing key fails closed.
        let bad = apply_patch(
            &patched,
            &[JsonPatchOp::Remove {
                path: "/nonexistent".to_owned(),
            }],
        );
        assert!(bad.is_err());
    }

    #[test]
    fn rfc4180_csv_parse_and_format_roundtrip() {
        let fields = ["plain", "with,comma", "say \"hi\"", "both, \"all\""];
        let row = csv_format_row(&fields);
        assert_eq!(
            row,
            "plain,\"with,comma\",\"say \"\"hi\"\"\",\"both, \"\"all\"\"\""
        );

        let parsed = csv_parse_row(&row).expect("valid csv row");
        assert_eq!(
            parsed,
            vec![
                "plain".to_owned(),
                "with,comma".to_owned(),
                "say \"hi\"".to_owned(),
                "both, \"all\"".to_owned(),
            ]
        );
        assert!(csv_parse_row("\"unterminated").is_err());
    }

    #[test]
    fn rfc6570_uri_template_level_1_and_2() {
        let mut vars = BTreeMap::new();
        vars.insert("user".to_owned(), "alice smith".to_owned());
        vars.insert("path".to_owned(), "/v1/orders/42".to_owned());

        let lvl1 = expand_uri_template("https://api.example.com/users/{user}", &vars)
            .expect("level 1 expansion");
        assert_eq!(lvl1, "https://api.example.com/users/alice%20smith");

        let lvl2 = expand_uri_template("https://api.example.com{+path}?u={user}", &vars)
            .expect("level 2 expansion");
        assert_eq!(lvl2, "https://api.example.com/v1/orders/42?u=alice%20smith");

        assert!(expand_uri_template("https://example.com/{unclosed", &vars).is_err());
    }

    #[test]
    fn rfc8288_web_linking_format_and_parse_roundtrip() {
        let links = vec![
            WebLink {
                target: "https://example.com/items?page=2".to_owned(),
                rel: "next".to_owned(),
            },
            WebLink {
                target: "https://example.com/items?page=10".to_owned(),
                rel: "last".to_owned(),
            },
        ];
        let header = format_link_header(&links);
        assert_eq!(
            header,
            "<https://example.com/items?page=2>; rel=\"next\", <https://example.com/items?page=10>; rel=\"last\""
        );
        let parsed = parse_link_header(&header).expect("valid Link header");
        assert_eq!(parsed, links);
        assert!(parse_link_header("<https://example.com/no-rel>").is_err());
    }

    #[test]
    fn w3c_trace_context_parse_format_and_zero_rejection() {
        let raw = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let tp = TraceParent::parse(raw).expect("valid traceparent");
        assert_eq!(tp.version, 0x00);
        assert_eq!(tp.trace_flags, 0x01);
        assert_eq!(tp.format(), raw);

        // Reject all-zero trace_id and all-zero parent_id.
        assert!(
            TraceParent::parse("00-00000000000000000000000000000000-00f067aa0ba902b7-01").is_err()
        );
        assert!(
            TraceParent::parse("00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01").is_err()
        );
        // Reject version ff and uppercase hex.
        assert!(
            TraceParent::parse("ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01").is_err()
        );
        assert!(
            TraceParent::parse("00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01").is_err()
        );
    }

    #[test]
    fn cncf_cloudevents_1_0_validation() {
        let valid = CloudEvent {
            id: "evt-001".to_owned(),
            source: "https://gift.example.com/ledger".to_owned(),
            specversion: "1.0".to_owned(),
            event_type: "com.gift.ledger.settled".to_owned(),
            datacontenttype: Some("application/json".to_owned()),
            subject: Some("acct/42".to_owned()),
            time_rfc3339: Some("2026-11-29T00:00:00Z".to_owned()),
            data_json: Some("{\"amount\":100}".to_owned()),
        };
        assert_eq!(valid.validate(), Ok(()));

        let mut bad_ver = valid.clone();
        bad_ver.specversion = "0.3".to_owned();
        assert!(bad_ver.validate().is_err());

        let mut empty_id = valid.clone();
        empty_id.id = "   ".to_owned();
        assert!(empty_id.validate().is_err());

        let mut bad_time = valid;
        bad_time.time_rfc3339 = Some("not-a-timestamp".to_owned());
        assert!(bad_time.validate().is_err());
    }
}
