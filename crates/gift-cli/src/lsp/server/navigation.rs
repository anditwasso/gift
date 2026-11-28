// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M5)
//! LSP 3.17 navigation, UTF-16 position conversion, incremental content edits,
//! code actions, document symbols, references, rename, hover, and signature help.

use lsp_types::{ParameterInformation, ParameterLabel, SignatureInformation};

use super::completion::{
    leading_ident, parse_field_list, parse_fn_header_signature, strip_line_comment,
};
use super::diagnostics::{count_code_braces, is_scan_ident_continue, is_scan_ident_start};
use super::*;

/// Converts a 0-based UTF-16 code-unit column offset within `line` into a valid
/// UTF-8 byte offset on a character boundary (clamped safely to `line.len()`).
pub fn utf16_col_to_byte_offset(line: &str, utf16_col: u32) -> usize {
    let mut cur_utf16: u32 = 0;
    for (byte_idx, ch) in line.char_indices() {
        if cur_utf16 >= utf16_col {
            return byte_idx;
        }
        let ch_utf16 = ch.len_utf16() as u32;
        if cur_utf16.saturating_add(ch_utf16) > utf16_col {
            return byte_idx;
        }
        cur_utf16 = cur_utf16.saturating_add(ch_utf16);
    }
    line.len()
}

/// Converts a 0-based UTF-8 byte offset within `line` into a 0-based UTF-16
/// code-unit column offset (clamped safely to `line.len()` and character boundaries).
pub fn byte_offset_to_utf16_col(line: &str, byte_col: usize) -> u32 {
    let clamped = byte_col.min(line.len());
    let mut utf16_col: u32 = 0;
    for (byte_idx, ch) in line.char_indices() {
        if byte_idx.saturating_add(ch.len_utf8()) > clamped {
            break;
        }
        utf16_col = utf16_col.saturating_add(ch.len_utf16() as u32);
    }
    utf16_col
}

fn utf16_position_to_byte_offset(src: &str, target_line: u32, target_utf16_col: u32) -> usize {
    let target = target_line as usize;
    let mut cur_line: usize = 0;
    let mut line_start: usize = 0;
    let bytes = src.as_bytes();
    let len = bytes.len();

    while cur_line < target && line_start < len {
        match bytes
            .get(line_start..)
            .and_then(|s| s.iter().position(|&b| b == b'\n'))
        {
            Some(rel_nl) => {
                line_start += rel_nl + 1;
                cur_line += 1;
            }
            None => {
                return len;
            }
        }
    }

    if cur_line < target {
        return len;
    }

    let tail = src.get(line_start..).unwrap_or("");
    let line_without_lf = tail.split_once('\n').map_or(tail, |(l, _)| l);
    let line_content = line_without_lf
        .strip_suffix('\r')
        .unwrap_or(line_without_lf);
    let col_bytes = utf16_col_to_byte_offset(line_content, target_utf16_col);
    let offset = line_start + col_bytes;
    debug_assert!(src.is_char_boundary(offset));
    offset
}

/// Applies LSP 3.17 `contentChanges` sequentially to `doc`.
///
/// When an entry carries a `range`, replaces the exact UTF-16 span safely;
/// when `range` is omitted or `null`, performs a full-document replacement.
pub fn apply_incremental_content_changes(doc: &str, changes: &[Value]) -> String {
    let mut current = doc.to_string();
    for change in changes {
        let Some(new_text) = change.get("text").and_then(Value::as_str) else {
            continue;
        };
        if let Some(range_val) = change.get("range").filter(|v| !v.is_null()) {
            let parsed_range = (|| -> Option<(u32, u32, u32, u32)> {
                let start = range_val.get("start")?;
                let end = range_val.get("end")?;
                let sl = u32::try_from(start.get("line")?.as_u64()?).ok()?;
                let sc = u32::try_from(start.get("character")?.as_u64()?).ok()?;
                let el = u32::try_from(end.get("line")?.as_u64()?).ok()?;
                let ec = u32::try_from(end.get("character")?.as_u64()?).ok()?;
                Some((sl, sc, el, ec))
            })();
            if let Some((sl, sc, el, ec)) = parsed_range {
                let start_byte = utf16_position_to_byte_offset(&current, sl, sc);
                let end_byte = utf16_position_to_byte_offset(&current, el, ec);
                let (lo, hi) = if start_byte <= end_byte {
                    (start_byte, end_byte)
                } else {
                    (end_byte, start_byte)
                };
                if current.is_char_boundary(lo) && current.is_char_boundary(hi) {
                    current.replace_range(lo..hi, new_text);
                }
            }
        } else {
            current = new_text.to_string();
        }
    }
    current
}

pub(super) fn find_local_definition(src: &str, symbol: &str) -> Option<(usize, usize)> {
    const DECL_PREFIXES: [&str; 9] = [
        "fn ", "decide ", "type ", "design ", "effect ", "spec ", "port ", "bind ", "unit ",
    ];

    for (line_idx, raw_line) in src.lines().enumerate() {
        let rest = raw_line.trim_start();
        let trimmed_start = raw_line.len().saturating_sub(rest.len());
        let (rest, pub_offset) = match rest.strip_prefix("pub ") {
            Some(stripped) => (stripped, 4),
            None => (rest, 0),
        };

        for prefix in DECL_PREFIXES {
            if let Some(after_kw) = rest.strip_prefix(prefix) {
                let name_len = after_kw
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                if after_kw.get(..name_len) == Some(symbol) {
                    let col_bytes = trimmed_start + pub_offset + prefix.len();
                    let utf16_col = byte_offset_to_utf16_col(raw_line, col_bytes) as usize;
                    return Some((line_idx, utf16_col));
                }
            }
        }
        // Detect unified Gift entity and rule definitions: `Entity {`, `Entity:`, `rule_name(...)`.
        let ident_len = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if ident_len > 0 && rest.get(..ident_len) == Some(symbol) {
            let after = rest.get(ident_len..).unwrap_or("").trim_start();
            if after.starts_with('(') || after.starts_with('{') || after.starts_with(':') {
                let col_bytes = trimmed_start + pub_offset;
                let utf16_col = byte_offset_to_utf16_col(raw_line, col_bytes) as usize;
                return Some((line_idx, utf16_col));
            }
        }
    }
    None
}

fn extract_word_range_at(
    src: &str,
    line: usize,
    character: usize,
) -> Option<(String, Range, usize)> {
    let target_line = src.lines().nth(line)?;
    let bytes = target_line.as_bytes();
    if bytes.is_empty() {
        return None;
    }

    let utf16_col = u32::try_from(character).unwrap_or(u32::MAX);
    let byte_off = utf16_col_to_byte_offset(target_line, utf16_col);
    let mut idx = if byte_off < bytes.len() {
        byte_off
    } else {
        bytes.len().saturating_sub(1)
    };
    if !bytes.get(idx).is_some_and(|&b| is_ident_byte(b)) {
        if let Some(prev) = idx.checked_sub(1)
            && bytes.get(prev).is_some_and(|&b| is_ident_byte(b))
        {
            idx = prev;
        } else {
            return None;
        }
    }

    let mut start = idx;
    while let Some(prev) = start.checked_sub(1)
        && bytes.get(prev).is_some_and(|&b| is_ident_byte(b))
    {
        start = prev;
    }
    let mut end = idx + 1;
    while bytes.get(end).is_some_and(|&b| is_ident_byte(b)) {
        end += 1;
    }

    let start_utf16 = byte_offset_to_utf16_col(target_line, start);
    let end_utf16 = byte_offset_to_utf16_col(target_line, end);
    let range = Range::new(
        Position::new(line as u32, start_utf16),
        Position::new(line as u32, end_utf16),
    );
    target_line
        .get(start..end)
        .map(|word| (word.to_string(), range, start))
}

pub(super) fn extract_word_at(src: &str, line: usize, character: usize) -> Option<String> {
    extract_word_range_at(src, line, character).map(|(word, _, _)| word)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub(super) fn document_end_position(src: &str) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 0usize;
    for ch in src.chars() {
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += ch.len_utf16();
        }
    }
    (line, col)
}

// ============================================================================
// LSP 3.17 Daily Developer Features
// codeAction, documentSymbol, references, signatureHelp
// ============================================================================

/// Deterministic LSP 3.17 `WorkspaceEdit` backed by `BTreeMap`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftWorkspaceEdit {
    pub changes: BTreeMap<String, Vec<TextEdit>>,
}

/// Deterministic LSP 3.17 `CodeAction` quick-fix item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftCodeAction {
    pub title: String,
    pub kind: &'static str,
    pub is_preferred: bool,
    pub edit: GiftWorkspaceEdit,
}

/// Deterministic LSP 3.17 `DocumentSymbol` entry with hierarchical `children`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftDocumentSymbol {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub kind: u32,
    pub range: Range,
    pub selection_range: Range,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<GiftDocumentSymbol>,
}

/// Deterministic LSP 3.17 `PrepareRename` result (`{ range, placeholder }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftPrepareRenameResult {
    pub range: Range,
    pub placeholder: String,
}

/// Deterministic LSP 3.17 `Location` with total ordering for sorted reference lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftLocation {
    pub uri: String,
    pub range: Range,
}

fn extract_range_param(params: Option<&Value>) -> Option<Range> {
    let r = params?.get("range")?;
    let start = r.get("start")?;
    let end = r.get("end")?;
    let sl = u32::try_from(start.get("line")?.as_u64()?).ok()?;
    let sc = u32::try_from(start.get("character")?.as_u64()?).ok()?;
    let el = u32::try_from(end.get("line")?.as_u64()?).ok()?;
    let ec = u32::try_from(end.get("character")?.as_u64()?).ok()?;
    Some(Range::new(Position::new(sl, sc), Position::new(el, ec)))
}

fn extract_include_declaration(params: Option<&Value>) -> bool {
    params
        .and_then(|p| p.get("context"))
        .and_then(|c| c.get("includeDeclaration"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

fn line_delete_range(lines: &[&str], line_idx: usize) -> Range {
    if line_idx + 1 < lines.len() {
        Range::new(
            Position::new(line_idx as u32, 0),
            Position::new((line_idx + 1) as u32, 0),
        )
    } else {
        Range::new(
            Position::new(line_idx as u32, 0),
            Position::new(
                line_idx as u32,
                lines.get(line_idx).map_or(0, |l| l.len()) as u32,
            ),
        )
    }
}

fn extract_err_variant_name(after_err: &str) -> String {
    let inner = after_err.split(')').next().unwrap_or(after_err).trim();
    let head = inner.split('(').next().unwrap_or(inner).trim();
    let after_colon = head.rsplit("::").next().unwrap_or(head).trim();
    let after_dot = after_colon.rsplit('.').next().unwrap_or(after_colon).trim();
    let ident_len = after_dot
        .bytes()
        .take_while(|b| is_scan_ident_continue(*b))
        .count();
    if ident_len > 0
        && after_dot
            .as_bytes()
            .first()
            .is_some_and(|&b| is_scan_ident_start(b))
        && let Some(ident) = after_dot.get(..ident_len)
    {
        ident.to_string()
    } else {
        "Error".to_string()
    }
}

fn make_single_edit_action(
    uri: &str,
    title: String,
    range: Range,
    new_text: String,
) -> GiftCodeAction {
    let mut changes: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();
    changes.insert(uri.to_string(), vec![TextEdit::new(range, new_text)]);
    GiftCodeAction {
        title,
        kind: "quickfix",
        is_preferred: true,
        edit: GiftWorkspaceEdit { changes },
    }
}

/// Computes deterministic 1-step Fix-It quick-fix `CodeAction` items for a document.
pub fn compute_code_actions(uri: &str, src: &str, range: Option<Range>) -> Vec<GiftCodeAction> {
    let lines: Vec<&str> = src.lines().collect();
    let mut actions: Vec<GiftCodeAction> = Vec::new();

    for (line_idx, raw_line) in lines.iter().enumerate() {
        if let Some(req_range) = range {
            let line_u32 = line_idx as u32;
            if line_u32 < req_range.start.line || line_u32 > req_range.end.line {
                continue;
            }
        }

        let code_part = strip_line_comment(raw_line);
        let trimmed = code_part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent_len = raw_line.len().saturating_sub(raw_line.trim_start().len());
        let indent = raw_line.get(..indent_len).unwrap_or("");

        // Quick-Fix 1: Legacy `else { Err(...) }` -> `check <cond> else .<Variant>`
        if let Some(else_err_pos) = code_part.find("else { Err(") {
            let after_err = code_part
                .get(else_err_pos + "else { Err(".len()..)
                .unwrap_or("");
            let variant = extract_err_variant_name(after_err);

            let guard_cond: Option<&str> = if let Some(rest) = trimmed.strip_prefix("when ") {
                rest.split('{').next().map(str::trim)
            } else if let Some(rest) = trimmed.strip_prefix("if ") {
                rest.split('{').next().map(str::trim)
            } else {
                None
            };

            if let Some(cond_raw) = guard_cond {
                let cond = if cond_raw.is_empty() {
                    "cond"
                } else {
                    cond_raw
                };
                let replacement = format!("{indent}check {cond} else .{variant}");
                let edit_range = Range::new(
                    Position::new(line_idx as u32, 0),
                    Position::new(line_idx as u32, raw_line.len() as u32),
                );
                actions.push(make_single_edit_action(
                    uri,
                    format!(
                        "Replace legacy `else {{ Err(...) }}` with `check {cond} else .{variant}`"
                    ),
                    edit_range,
                    replacement,
                ));
            } else {
                let end_col = match code_part.get(else_err_pos..).and_then(|s| s.find('}')) {
                    Some(rel) => else_err_pos + rel + 1,
                    None => code_part.trim_end().len(),
                };
                let edit_range = Range::new(
                    Position::new(line_idx as u32, else_err_pos as u32),
                    Position::new(line_idx as u32, end_col as u32),
                );
                actions.push(make_single_edit_action(
                    uri,
                    format!(
                        "Replace legacy `else {{ Err(...) }}` with `check ... else .{variant}`"
                    ),
                    edit_range,
                    format!("check cond else .{variant}"),
                ));
            }
        }

        // Quick-Fix 2: Remove redundant prelude `bind` or `use std.prelude`
        if let Some(after_bind) = trimmed.strip_prefix("bind ") {
            if let Some((lhs_raw, rhs_raw)) = after_bind.split_once('=') {
                let lhs = lhs_raw.split(':').next().unwrap_or(lhs_raw).trim();
                let rhs = rhs_raw.trim().trim_end_matches(';').trim();
                let is_prelude_sym = matches!(
                    lhs,
                    "prelude"
                        | "Int"
                        | "Bool"
                        | "Text"
                        | "Outcome"
                        | "Option"
                        | "Vec"
                        | "BTreeMap"
                        | "BTreeSet"
                        | "Ok"
                        | "Err"
                        | "Some"
                        | "None"
                );
                let is_prelude_rhs =
                    rhs.starts_with("std.prelude") || rhs.starts_with("std::prelude") || rhs == lhs;
                if !lhs.is_empty() && (is_prelude_sym || is_prelude_rhs) {
                    actions.push(make_single_edit_action(
                        uri,
                        format!("Remove redundant prelude `bind {lhs}`"),
                        line_delete_range(&lines, line_idx),
                        String::new(),
                    ));
                }
            }
        } else if trimmed.starts_with("use std.prelude") || trimmed.starts_with("use std::prelude")
        {
            actions.push(make_single_edit_action(
                uri,
                "Remove redundant `use std.prelude` import".to_string(),
                line_delete_range(&lines, line_idx),
                String::new(),
            ));
        }

        // Quick-Fix 3: Replace legacy `let` binding with `bind`
        if trimmed.starts_with("let ") {
            let edit_range = Range::new(
                Position::new(line_idx as u32, indent_len as u32),
                Position::new(line_idx as u32, (indent_len + 3) as u32),
            );
            actions.push(make_single_edit_action(
                uri,
                "Replace legacy `let` with `bind`".to_string(),
                edit_range,
                "bind".to_string(),
            ));
        }

        // Quick-Fix 4: Remove legacy trailing semicolon `;`
        let trimmed_end = code_part.trim_end();
        if trimmed_end.ends_with(';') {
            let semi_col = trimmed_end.len() - 1;
            let edit_range = Range::new(
                Position::new(line_idx as u32, semi_col as u32),
                Position::new(line_idx as u32, (semi_col + 1) as u32),
            );
            actions.push(make_single_edit_action(
                uri,
                "Remove legacy trailing semicolon `;`".to_string(),
                edit_range,
                String::new(),
            ));
        }
    }

    actions
}

pub(super) fn compute_code_actions_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Vec<GiftCodeAction> {
    let Some(uri) = extract_text_document_uri(params) else {
        return Vec::new();
    };
    let Some(doc) = db.document(&uri) else {
        return Vec::new();
    };
    let range = extract_range_param(params);
    compute_code_actions(&uri, &doc.source, range)
}

fn extract_inline_record_fields(
    raw_line: &str,
    line_idx: usize,
    open_delim: char,
    close_delim: char,
) -> Vec<GiftDocumentSymbol> {
    let code_part = strip_line_comment(raw_line);
    let Some(open_pos) = code_part.find(open_delim) else {
        return Vec::new();
    };
    let delim_len = open_delim.len_utf8();
    let Some(after_open) = code_part.get(open_pos + delim_len..) else {
        return Vec::new();
    };
    let Some(rel_close) = after_open.rfind(close_delim) else {
        return Vec::new();
    };
    let Some(inner) = after_open.get(..rel_close) else {
        return Vec::new();
    };
    let inner_base = open_pos + delim_len;
    let mut fields = Vec::new();
    let mut seg_start = 0usize;
    let mut paren_depth = 0usize;
    let mut angle_depth = 0usize;

    for (idx, ch) in inner.char_indices() {
        match ch {
            '(' | '[' | '{' => paren_depth += 1,
            ')' | ']' | '}' => paren_depth = paren_depth.saturating_sub(1),
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            ',' | ';' if paren_depth == 0 && angle_depth == 0 => {
                if let Some(sym) = parse_inline_field_segment(
                    raw_line,
                    line_idx,
                    inner_base + seg_start,
                    inner.get(seg_start..idx).unwrap_or(""),
                ) {
                    fields.push(sym);
                }
                seg_start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    if seg_start < inner.len()
        && let Some(sym) = parse_inline_field_segment(
            raw_line,
            line_idx,
            inner_base + seg_start,
            inner.get(seg_start..).unwrap_or(""),
        )
    {
        fields.push(sym);
    }
    fields
}

fn parse_inline_field_segment(
    raw_line: &str,
    line_idx: usize,
    seg_base_byte: usize,
    segment: &str,
) -> Option<GiftDocumentSymbol> {
    let ws = segment.len() - segment.trim_start().len();
    let trimmed = segment.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if !bytes.first().is_some_and(|&b| is_scan_ident_start(b)) {
        return None;
    }
    let name_len = bytes
        .iter()
        .take_while(|b| is_scan_ident_continue(**b))
        .count();
    let name = trimmed.get(..name_len)?;
    let after_name = trimmed.get(name_len..).unwrap_or("").trim_start();
    if !after_name.starts_with(':') || after_name.starts_with("::") {
        return None;
    }
    let name_start_byte = seg_base_byte + ws;
    let name_end_byte = name_start_byte + name_len;
    let seg_end_byte = name_start_byte + trimmed.len();
    let range = Range::new(
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, name_start_byte),
        ),
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, seg_end_byte),
        ),
    );
    let selection_range = Range::new(
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, name_start_byte),
        ),
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, name_end_byte),
        ),
    );
    Some(GiftDocumentSymbol {
        name: name.to_string(),
        detail: Some(trimmed.to_string()),
        kind: 8, // SymbolKind::FIELD
        range,
        selection_range,
        children: Vec::new(),
    })
}

fn scan_block_end(lines: &[&str], line_idx: usize, opens: usize, closes: usize) -> (usize, usize) {
    if opens > closes {
        let mut local_depth = opens - closes;
        let mut scan_line = line_idx;
        while local_depth > 0 && scan_line + 1 < lines.len() {
            scan_line += 1;
            let (o2, c2) = count_code_braces(lines.get(scan_line).copied().unwrap_or(""));
            local_depth = local_depth.saturating_add(o2).saturating_sub(c2);
        }
        (
            scan_line,
            lines.get(scan_line).map_or(0, |l| l.trim_end().len()),
        )
    } else {
        (
            line_idx,
            lines.get(line_idx).map_or(0, |l| l.trim_end().len()),
        )
    }
}

/// Extracts hierarchical `DocumentSymbol` trees (including `unit`/`type`/`port`/`design`
/// fields, methods, and invariants) with exact UTF-16 spans.
pub fn compute_document_symbols(src: &str) -> Vec<GiftDocumentSymbol> {
    const TOP_LEVEL_DECLS: [(&str, u32, bool); 9] = [
        ("type ", 23, true),    // SymbolKind::STRUCT (or 10 for sum types)
        ("fn ", 12, false),     // SymbolKind::FUNCTION
        ("decide ", 12, false), // SymbolKind::FUNCTION
        ("port ", 11, true),    // SymbolKind::INTERFACE
        ("unit ", 5, true),     // SymbolKind::CLASS
        ("design ", 5, true),   // SymbolKind::CLASS
        ("effect ", 11, true),  // SymbolKind::INTERFACE
        ("spec ", 2, true),     // SymbolKind::MODULE
        ("bind ", 13, false),   // SymbolKind::VARIABLE
    ];
    const MEMBER_METHODS: [&str; 3] = ["fn ", "decide ", "on "];
    const INVARIANT_KWS: [&str; 6] = [
        "always ",
        "keep ",
        "never ",
        "must ",
        "conserves ",
        "forbid ",
    ];

    struct SymbolFrame {
        symbol: GiftDocumentSymbol,
        open_depth: usize,
        collect_members: bool,
    }

    let lines: Vec<&str> = src.lines().collect();
    let mut symbols: Vec<GiftDocumentSymbol> = Vec::new();
    let mut stack: Vec<SymbolFrame> = Vec::new();
    let mut brace_depth: usize = 0;

    for (line_idx, raw_line) in lines.iter().enumerate() {
        let depth_before = brace_depth;
        let (opens, closes) = count_code_braces(raw_line);
        brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);

        let code_part = strip_line_comment(raw_line);
        let trimmed = code_part.trim();
        if !trimmed.is_empty() {
            let indent = raw_line.len() - raw_line.trim_start().len();
            let rest = code_part.get(indent..).unwrap_or(trimmed);
            let (after_pub, pub_len) = match rest.strip_prefix("pub ") {
                Some(s) => (s, 4usize),
                None => (rest, 0usize),
            };

            if depth_before == 0 {
                for (kw, default_kind, is_container) in TOP_LEVEL_DECLS {
                    if let Some(after_kw) = after_pub.strip_prefix(kw) {
                        let name_slice = after_kw.trim_start();
                        let ws_after_kw = after_kw.len().saturating_sub(name_slice.len());
                        let name_bytes = name_slice.as_bytes();
                        if !name_bytes.first().is_some_and(|&b| is_scan_ident_start(b)) {
                            break;
                        }
                        let name_len = name_bytes
                            .iter()
                            .take_while(|b| is_scan_ident_continue(**b))
                            .count();
                        let name = name_slice.get(..name_len).unwrap_or("").to_string();
                        let name_col = indent + pub_len + kw.len() + ws_after_kw;

                        let kind = if kw == "type " && after_kw.contains('|') {
                            10 // SymbolKind::ENUM
                        } else {
                            default_kind
                        };

                        let (end_line, end_col_bytes) =
                            scan_block_end(&lines, line_idx, opens, closes);
                        let end_line_str = lines.get(end_line).copied().unwrap_or("");
                        let range = Range::new(
                            Position::new(
                                line_idx as u32,
                                byte_offset_to_utf16_col(raw_line, indent),
                            ),
                            Position::new(
                                end_line as u32,
                                byte_offset_to_utf16_col(end_line_str, end_col_bytes),
                            ),
                        );
                        let selection_range = Range::new(
                            Position::new(
                                line_idx as u32,
                                byte_offset_to_utf16_col(raw_line, name_col),
                            ),
                            Position::new(
                                line_idx as u32,
                                byte_offset_to_utf16_col(raw_line, name_col + name_len),
                            ),
                        );

                        let mut inline_children = Vec::new();
                        if is_container && opens == closes {
                            if kw == "type " && after_kw.contains('(') && !after_kw.contains('|') {
                                inline_children =
                                    extract_inline_record_fields(raw_line, line_idx, '(', ')');
                            } else if after_kw.contains('{') && after_kw.contains('}') {
                                inline_children =
                                    extract_inline_record_fields(raw_line, line_idx, '{', '}');
                            }
                        }

                        let sym = GiftDocumentSymbol {
                            name,
                            detail: Some(trimmed.to_string()),
                            kind,
                            range,
                            selection_range,
                            children: inline_children,
                        };

                        if opens > closes {
                            stack.push(SymbolFrame {
                                symbol: sym,
                                open_depth: depth_before,
                                collect_members: is_container,
                            });
                        } else {
                            symbols.push(sym);
                        }
                        break;
                    }
                }
            } else if let Some((collect_members, open_depth)) =
                stack.last().map(|f| (f.collect_members, f.open_depth))
                && collect_members
                && depth_before == open_depth + 1
            {
                let mut matched_member = false;

                // 1. Nested methods: `fn`, `decide`, `on`
                for kw in MEMBER_METHODS {
                    if let Some(after_kw) = after_pub.strip_prefix(kw) {
                        let name_slice = after_kw.trim_start();
                        let ws_after_kw = after_kw.len().saturating_sub(name_slice.len());
                        let name_bytes = name_slice.as_bytes();
                        if name_bytes.first().is_some_and(|&b| is_scan_ident_start(b)) {
                            let name_len = name_bytes
                                .iter()
                                .take_while(|b| is_scan_ident_continue(**b))
                                .count();
                            let name = name_slice.get(..name_len).unwrap_or("").to_string();
                            let name_col = indent + pub_len + kw.len() + ws_after_kw;
                            let (end_line, end_col_bytes) =
                                scan_block_end(&lines, line_idx, opens, closes);
                            let end_line_str = lines.get(end_line).copied().unwrap_or("");
                            let range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, indent),
                                ),
                                Position::new(
                                    end_line as u32,
                                    byte_offset_to_utf16_col(end_line_str, end_col_bytes),
                                ),
                            );
                            let selection_range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col + name_len),
                                ),
                            );
                            let method_sym = GiftDocumentSymbol {
                                name,
                                detail: Some(trimmed.to_string()),
                                kind: 6, // SymbolKind::METHOD
                                range,
                                selection_range,
                                children: Vec::new(),
                            };
                            if opens > closes {
                                stack.push(SymbolFrame {
                                    symbol: method_sym,
                                    open_depth: depth_before,
                                    collect_members: false,
                                });
                            } else if let Some(parent) = stack.last_mut() {
                                parent.symbol.children.push(method_sym);
                            }
                            matched_member = true;
                        }
                        break;
                    }
                }

                // 2. Nested invariants: `always`, `keep`, `never`, `must`, `conserves`, `forbid`
                if !matched_member {
                    for inv_kw in INVARIANT_KWS {
                        if after_pub.starts_with(inv_kw) {
                            let kw_clean = inv_kw.trim_end();
                            let kw_start = indent + pub_len;
                            let kw_end = kw_start + kw_clean.len();
                            let range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, indent),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, raw_line.trim_end().len()),
                                ),
                            );
                            let selection_range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, kw_start),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, kw_end),
                                ),
                            );
                            if let Some(parent) = stack.last_mut() {
                                parent.symbol.children.push(GiftDocumentSymbol {
                                    name: trimmed.to_string(),
                                    detail: Some(format!("invariant ({kw_clean})")),
                                    kind: 7, // SymbolKind::PROPERTY
                                    range,
                                    selection_range,
                                    children: Vec::new(),
                                });
                            }
                            matched_member = true;
                            break;
                        }
                    }
                }

                // 3. Nested fields: `[pub ]<ident>: <Type> [= <default>]`
                if !matched_member {
                    let bytes = after_pub.as_bytes();
                    if bytes.first().is_some_and(|&b| is_scan_ident_start(b)) {
                        let name_len = bytes
                            .iter()
                            .take_while(|b| is_scan_ident_continue(**b))
                            .count();
                        let field_name = after_pub.get(..name_len).unwrap_or("");
                        let after_name = after_pub.get(name_len..).unwrap_or("").trim_start();
                        if !is_gift_keyword(field_name)
                            && after_name.starts_with(':')
                            && !after_name.starts_with("::")
                        {
                            let name_col = indent + pub_len;
                            let range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, indent),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, raw_line.trim_end().len()),
                                ),
                            );
                            let selection_range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col + name_len),
                                ),
                            );
                            if let Some(parent) = stack.last_mut() {
                                parent.symbol.children.push(GiftDocumentSymbol {
                                    name: field_name.to_string(),
                                    detail: Some(trimmed.to_string()),
                                    kind: 8, // SymbolKind::FIELD
                                    range,
                                    selection_range,
                                    children: Vec::new(),
                                });
                            }
                        }
                    }
                }
            }
        }

        while let Some(top) = stack.last() {
            if brace_depth <= top.open_depth {
                if let Some(finished) = stack.pop() {
                    if let Some(enclosing) = stack.last_mut() {
                        enclosing.symbol.children.push(finished.symbol);
                    } else {
                        symbols.push(finished.symbol);
                    }
                }
            } else {
                break;
            }
        }
    }

    while let Some(finished) = stack.pop() {
        if let Some(enclosing) = stack.last_mut() {
            enclosing.symbol.children.push(finished.symbol);
        } else {
            symbols.push(finished.symbol);
        }
    }

    symbols
}

pub(super) fn compute_document_symbols_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Vec<GiftDocumentSymbol> {
    let Some(uri) = extract_text_document_uri(params) else {
        return Vec::new();
    };
    let Some(doc) = db.document(&uri) else {
        return Vec::new();
    };
    compute_document_symbols(&doc.source)
}

fn is_declaration_site(raw_line: &str, ident_start: usize) -> bool {
    const DECL_KWS: [&str; 9] = [
        "fn", "type", "port", "unit", "bind", "decide", "effect", "design", "spec",
    ];
    let Some(prefix_raw) = raw_line.get(..ident_start) else {
        return false;
    };
    let prefix = prefix_raw.trim_end();
    for kw in DECL_KWS {
        if let Some(before) = prefix.strip_suffix(kw) {
            let boundary_ok = before
                .as_bytes()
                .last()
                .is_none_or(|&b| !is_scan_ident_continue(b));
            if boundary_ok {
                return true;
            }
        }
    }
    false
}

/// Scans all open documents in `IncrementalLspDb` for exact token-boundary matches
/// of the identifier at `(line, character)`, returning a deterministically sorted list.
pub fn compute_references(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
    include_declaration: bool,
) -> Vec<GiftLocation> {
    let Some(doc) = db.document(uri) else {
        return Vec::new();
    };
    let Some(target) = extract_word_at(&doc.source, line, character) else {
        return Vec::new();
    };

    let mut locations: Vec<GiftLocation> = Vec::new();
    for (doc_uri, state) in db.documents() {
        let mut block_comment_depth: usize = 0;
        for (line_idx, raw_line) in state.source.lines().enumerate() {
            let bytes = raw_line.as_bytes();
            let len = bytes.len();
            let mut i: usize = 0;

            while let Some(&b) = bytes.get(i) {
                if block_comment_depth > 0 {
                    if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                        block_comment_depth += 1;
                        i += 2;
                    } else if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                        block_comment_depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
                    break;
                }
                if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    block_comment_depth = 1;
                    i += 2;
                    continue;
                }
                if b == b'\x22' {
                    i += 1;
                    while let Some(&sc) = bytes.get(i) {
                        if sc == b'\\' {
                            i = (i + 2).min(len);
                            continue;
                        }
                        if sc == b'\x22' {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                if is_scan_ident_start(b) {
                    let start = i;
                    while bytes.get(i).is_some_and(|&c| is_scan_ident_continue(c)) {
                        i += 1;
                    }
                    if raw_line.get(start..i) == Some(target.as_str()) {
                        if !include_declaration && is_declaration_site(raw_line, start) {
                            continue;
                        }
                        let start_utf16 = byte_offset_to_utf16_col(raw_line, start);
                        let end_utf16 = byte_offset_to_utf16_col(raw_line, i);
                        locations.push(GiftLocation {
                            uri: doc_uri.clone(),
                            range: Range::new(
                                Position::new(line_idx as u32, start_utf16),
                                Position::new(line_idx as u32, end_utf16),
                            ),
                        });
                    }
                    continue;
                }
                i += 1;
            }
        }
    }

    locations.sort_by(|a, b| {
        (
            &a.uri,
            a.range.start.line,
            a.range.start.character,
            a.range.end.line,
            a.range.end.character,
        )
            .cmp(&(
                &b.uri,
                b.range.start.line,
                b.range.start.character,
                b.range.end.line,
                b.range.end.character,
            ))
    });
    locations
}

pub(super) fn compute_references_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Vec<GiftLocation> {
    let Some((uri, line, character)) = extract_text_document_position(params) else {
        return Vec::new();
    };
    let include_declaration = extract_include_declaration(params);
    compute_references(db, &uri, line, character, include_declaration)
}

#[derive(Debug, Clone)]
struct CallScanFrame {
    callee: Option<String>,
    commas: u32,
    inner_brackets: usize,
}

fn is_gift_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "type"
            | "fn"
            | "port"
            | "unit"
            | "bind"
            | "always"
            | "keep"
            | "never"
            | "when"
            | "else"
            | "check"
            | "match"
            | "for"
            | "decide"
            | "true"
            | "false"
            | "in"
            | "by"
            | "within"
            | "round"
            | "break"
            | "continue"
            | "pub"
            | "let"
            | "if"
            | "module"
            | "use"
            | "design"
            | "spec"
            | "effect"
            | "handle"
            | "on"
            | "must"
            | "conserves"
            | "forbid"
    )
}

fn is_valid_gift_identifier(name: &str) -> bool {
    let bytes = name.as_bytes();
    if !bytes.first().is_some_and(|&b| is_scan_ident_start(b)) {
        return false;
    }
    bytes.iter().all(|b| is_scan_ident_continue(*b)) && !is_gift_keyword(name)
}

fn is_byte_pos_in_code(src: &str, target_line: usize, target_byte_col: usize) -> bool {
    let mut block_comment_depth: usize = 0;
    for (line_idx, raw_line) in src.lines().enumerate() {
        let bytes = raw_line.as_bytes();
        let len = bytes.len();
        let mut i: usize = 0;
        while let Some(&b) = bytes.get(i) {
            if line_idx == target_line && i == target_byte_col {
                return block_comment_depth == 0;
            }
            if block_comment_depth > 0 {
                if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    block_comment_depth += 1;
                    i += 2;
                } else if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    block_comment_depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
                if line_idx == target_line && target_byte_col >= i {
                    return false;
                }
                break;
            }
            if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                block_comment_depth = 1;
                i += 2;
                continue;
            }
            if b == b'\x22' {
                let str_start = i;
                i += 1;
                while let Some(&sc) = bytes.get(i) {
                    if sc == b'\\' {
                        i = (i + 2).min(len);
                        continue;
                    }
                    if sc == b'\x22' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                if line_idx == target_line && target_byte_col >= str_start && target_byte_col < i {
                    return false;
                }
                continue;
            }
            i += 1;
        }
        if line_idx == target_line {
            return block_comment_depth == 0;
        }
    }
    false
}

/// Validates and locates the identifier at `(line, character)` for `textDocument/prepareRename`.
pub fn compute_prepare_rename(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
) -> Option<GiftPrepareRenameResult> {
    let doc = db.document(uri)?;
    let (word, range, start_byte) = extract_word_range_at(&doc.source, line, character)?;
    if is_gift_keyword(&word) || !is_byte_pos_in_code(&doc.source, line, start_byte) {
        return None;
    }
    Some(GiftPrepareRenameResult {
        range,
        placeholder: word,
    })
}

pub(super) fn compute_prepare_rename_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Option<GiftPrepareRenameResult> {
    let (uri, line, character) = extract_text_document_position(params)?;
    compute_prepare_rename(db, &uri, line, character)
}

/// Computes a deterministic cross-document `GiftWorkspaceEdit` renaming the identifier
/// at `(line, character)` to `new_name` across all open documents, skipping comments
/// and string literals.
pub fn compute_rename(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
    new_name: &str,
) -> Option<GiftWorkspaceEdit> {
    if !is_valid_gift_identifier(new_name) {
        return None;
    }
    let _ = compute_prepare_rename(db, uri, line, character)?;
    let locations = compute_references(db, uri, line, character, true);
    if locations.is_empty() {
        return None;
    }
    let mut changes: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();
    for loc in locations {
        changes
            .entry(loc.uri)
            .or_default()
            .push(TextEdit::new(loc.range, new_name.to_string()));
    }
    Some(GiftWorkspaceEdit { changes })
}

pub(super) fn compute_rename_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Option<GiftWorkspaceEdit> {
    let (uri, line, character) = extract_text_document_position(params)?;
    let new_name = params?.get("newName")?.as_str()?;
    compute_rename(db, &uri, line, character, new_name)
}

pub(super) fn compute_hover_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Option<Hover> {
    let (uri, line, character) = extract_text_document_position(params)?;
    let doc = db.document(&uri)?;
    let (word, range, _) = extract_word_range_at(&doc.source, line, character)?;

    let markdown = lookup_hover_markdown(&word)
        .map(str::to_string)
        .or_else(|| lookup_unified_dynamic_hover(&uri, &doc.source, line, &word))
        .or_else(|| {
            find_callable_signature(&doc.source, &word)
                .or_else(|| {
                    db.documents().iter().find_map(|(other_uri, other_doc)| {
                        if other_uri == &uri {
                            None
                        } else {
                            find_callable_signature(&other_doc.source, &word)
                        }
                    })
                })
                .map(|(sig, _)| format!("```gift\n{sig}\n```"))
        })
        .or_else(|| lookup_local_symbol_hover(&doc.source, &word))
        .or_else(|| {
            db.documents().iter().find_map(|(other_uri, other_doc)| {
                if other_uri == &uri {
                    None
                } else {
                    lookup_local_symbol_hover(&other_doc.source, &word)
                }
            })
        })?;

    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value: markdown,
        }),
        range: Some(range),
    })
}

pub(super) fn cursor_byte_offset(
    src: &str,
    target_line: usize,
    target_col: usize,
) -> Option<usize> {
    let target_utf16 = u32::try_from(target_col).unwrap_or(u32::MAX);
    let mut current_line = 0usize;
    let mut line_start = 0usize;
    for (idx, ch) in src.char_indices() {
        if current_line == target_line {
            let line_tail = src.get(line_start..).unwrap_or("");
            let line_str = line_tail.split_once('\n').map_or(line_tail, |(l, _)| l);
            let offset = line_start + utf16_col_to_byte_offset(line_str, target_utf16);
            debug_assert!(src.is_char_boundary(offset));
            return Some(offset);
        }
        if ch == '\n' {
            current_line += 1;
            line_start = idx + 1;
        }
    }
    if current_line == target_line {
        let line_tail = src.get(line_start..).unwrap_or("");
        let offset = line_start + utf16_col_to_byte_offset(line_tail, target_utf16);
        debug_assert!(src.is_char_boundary(offset));
        Some(offset)
    } else {
        None
    }
}

pub(super) fn find_active_call_at_position(
    src: &str,
    line: usize,
    character: usize,
) -> Option<(String, u32)> {
    let end_byte = cursor_byte_offset(src, line, character)?;
    let prefix = src.get(..end_byte)?;
    let bytes = prefix.as_bytes();
    let len = bytes.len();

    let mut stack: Vec<CallScanFrame> = Vec::new();
    let mut last_ident: Option<String> = None;
    let mut i: usize = 0;

    while let Some(&c) = bytes.get(i) {
        if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while bytes.get(i).is_some_and(|&b| b != b'\n') {
                i += 1;
            }
            continue;
        }
        if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < len && !(bytes.get(i) == Some(&b'*') && bytes.get(i + 1) == Some(&b'/')) {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        if c == b'\x22' {
            last_ident = None;
            i += 1;
            while let Some(&sc) = bytes.get(i) {
                if sc == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if sc == b'\x22' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if is_scan_ident_start(c) {
            let start = i;
            while bytes.get(i).is_some_and(|&b| is_scan_ident_continue(b)) {
                i += 1;
            }
            last_ident = prefix.get(start..i).map(str::to_string);
            continue;
        }
        if c == b'(' {
            stack.push(CallScanFrame {
                callee: last_ident.take(),
                commas: 0,
                inner_brackets: 0,
            });
            i += 1;
            continue;
        }
        if c == b')' {
            let _ = stack.pop();
            last_ident = None;
            i += 1;
            continue;
        }
        if c == b'[' || c == b'{' {
            if let Some(top) = stack.last_mut() {
                top.inner_brackets += 1;
            }
            last_ident = None;
            i += 1;
            continue;
        }
        if c == b']' || c == b'}' {
            if let Some(top) = stack.last_mut() {
                top.inner_brackets = top.inner_brackets.saturating_sub(1);
            }
            last_ident = None;
            i += 1;
            continue;
        }
        if c == b',' {
            if let Some(top) = stack.last_mut()
                && top.inner_brackets == 0
            {
                top.commas += 1;
            }
            last_ident = None;
            i += 1;
            continue;
        }
        if !c.is_ascii_whitespace() {
            last_ident = None;
        }
        i += 1;
    }

    for frame in stack.iter().rev() {
        if let Some(callee) = &frame.callee {
            return Some((callee.clone(), frame.commas));
        }
    }
    None
}

fn find_callable_signature(src: &str, callee: &str) -> Option<(String, Vec<String>)> {
    for raw_line in src.lines() {
        let code_part = strip_line_comment(raw_line).trim();
        let rest = code_part
            .strip_prefix("pub ")
            .unwrap_or(code_part)
            .trim_start();

        let fn_after = rest
            .strip_prefix("fn ")
            .or_else(|| rest.strip_prefix("decide "))
            .or_else(|| rest.strip_prefix("rule "));
        if let Some(after_kw) = fn_after
            && let Some((name, _)) = leading_ident(after_kw)
            && name == callee
            && let Some((params, ret_type, ret_err_type)) = parse_fn_header_signature(raw_line)
        {
            let param_labels: Vec<String> = params
                .into_iter()
                .map(|(pname, ptype)| {
                    if ptype.is_empty() {
                        pname
                    } else {
                        format!("{pname}: {ptype}")
                    }
                })
                .collect();
            let params_joined = param_labels.join(", ");
            let sig_label = match (ret_type, ret_err_type) {
                (Some(ok_ty), Some(err_ty))
                    if !ok_ty.starts_with("Outcome") && !ok_ty.starts_with("Result") =>
                {
                    format!("fn {callee}({params_joined}) -> {ok_ty} ! {err_ty}")
                }
                (Some(ok_ty), _) => {
                    format!("fn {callee}({params_joined}) -> {ok_ty}")
                }
                (None, _) => format!("fn {callee}({params_joined})"),
            };
            return Some((sig_label, param_labels));
        }

        if let Some(after_type) = rest.strip_prefix("type ")
            && let Some((name, after_name)) = leading_ident(after_type)
            && name == callee
        {
            let trimmed_after = after_name.trim_start();
            if let Some(after_open) = trimmed_after.strip_prefix('(')
                && let Some((params_str, _)) = after_open.split_once(')')
            {
                let fields = parse_field_list(params_str);
                let param_labels: Vec<String> = fields
                    .into_iter()
                    .map(|(fname, ftype)| {
                        if ftype.is_empty() {
                            fname
                        } else {
                            format!("{fname}: {ftype}")
                        }
                    })
                    .collect();
                let sig_label = format!("type {callee}({})", param_labels.join(", "));
                return Some((sig_label, param_labels));
            }
        }
    }
    None
}

/// Computes active function signature and parameter labels for the call expression at cursor.
pub fn compute_signature_help(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
) -> Option<SignatureHelp> {
    let doc = db.document(uri)?;
    let (callee, active_param) = find_active_call_at_position(&doc.source, line, character)?;

    let mut found = find_callable_signature(&doc.source, &callee);
    if found.is_none() {
        for (other_uri, other_doc) in db.documents() {
            if other_uri == uri {
                continue;
            }
            if let Some(sig) = find_callable_signature(&other_doc.source, &callee) {
                found = Some(sig);
                break;
            }
        }
    }

    let (sig_label, param_labels) = found?;
    let parameters: Vec<ParameterInformation> = param_labels
        .into_iter()
        .map(|pl| ParameterInformation {
            label: ParameterLabel::Simple(pl),
            documentation: None,
        })
        .collect();
    let clamped_active = if parameters.is_empty() {
        0
    } else {
        active_param.min((parameters.len() - 1) as u32)
    };

    Some(SignatureHelp {
        signatures: vec![SignatureInformation {
            label: sig_label,
            documentation: None,
            parameters: Some(parameters),
            active_parameter: Some(clamped_active),
        }],
        active_signature: Some(0),
        active_parameter: Some(clamped_active),
    })
}

pub(super) fn compute_signature_help_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Option<SignatureHelp> {
    let (uri, line, character) = extract_text_document_position(params)?;
    compute_signature_help(db, &uri, line, character)
}
