#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! LSP 3.17 `textDocument/documentSymbol` outline and `textDocument/signatureHelp` providers.

use lsp_types::{
    DocumentSymbol, ParameterInformation, ParameterLabel, Position, Range, SignatureHelp,
    SignatureInformation, SymbolKind,
};

use crate::workspace_index::{LspPosition, WorkspaceIndex};

use super::{clamp_char_boundary, trailing_ident};

/// Computes `textDocument/documentSymbol` outline entries for `uri` from [`WorkspaceIndex`].
#[must_use]
pub fn document_symbols(index: &WorkspaceIndex, uri: &str) -> Vec<DocumentSymbol> {
    index
        .symbols_for(uri)
        .iter()
        .map(|sym| {
            let kind = match sym.kind {
                "fn" => SymbolKind::FUNCTION,
                "type" => SymbolKind::STRUCT,
                "port" => SymbolKind::INTERFACE,
                "unit" => SymbolKind::CONSTANT,
                _ => SymbolKind::VARIABLE,
            };
            let selection_range = Range::new(
                Position::new(sym.line, sym.col_utf16),
                Position::new(sym.line, sym.end_col_utf16),
            );
            let full_start = Position::new(sym.range_start_line, sym.range_start_col);
            let full_end = Position::new(sym.range_end_line, sym.range_end_col);
            let range = if full_start <= selection_range.start && full_end >= selection_range.end {
                Range::new(full_start, full_end)
            } else {
                selection_range
            };
            #[allow(deprecated)]
            DocumentSymbol {
                name: sym.name.clone(),
                detail: Some(sym.signature.clone()),
                kind,
                tags: None,
                deprecated: None,
                range,
                selection_range,
                children: None,
            }
        })
        .collect()
}

/// Computes `textDocument/signatureHelp` for the innermost enclosing call at `(uri, pos)`.
#[must_use]
pub fn signature_help(
    index: &WorkspaceIndex,
    uri: &str,
    pos: &LspPosition,
) -> Option<SignatureHelp> {
    let text = index.document_text(uri)?;
    let raw_byte = index
        .lsp_position_to_byte(uri, pos)
        .map_or(text.len(), |b| (b as usize).min(text.len()));
    let cursor_byte = clamp_char_boundary(text, raw_byte);
    let prefix = text.get(..cursor_byte)?;
    let bytes = prefix.as_bytes();

    // Scan backward to the innermost unclosed `(`, counting top-level `,` arguments.
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_string = false;
    let mut active_param = 0u32;
    let mut open_paren_idx = None;

    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        let b = bytes[i];
        if b == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
            in_string = !in_string;
            continue;
        }
        if in_string {
            continue;
        }
        match b {
            b')' => paren_depth += 1,
            b']' => bracket_depth += 1,
            b'}' => brace_depth += 1,
            b'[' => bracket_depth = bracket_depth.saturating_sub(1),
            b'{' => brace_depth = brace_depth.saturating_sub(1),
            b'(' => {
                if paren_depth == 0 {
                    open_paren_idx = Some(i);
                    break;
                }
                paren_depth -= 1;
            }
            b',' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                active_param = active_param.saturating_add(1);
            }
            _ => {}
        }
    }

    let open_idx = open_paren_idx?;
    let before_paren = prefix.get(..open_idx)?.trim_end();
    let callee = trailing_ident(before_paren);
    if callee.is_empty() {
        return None;
    }

    let sym = index
        .all_symbols()
        .find(|s| s.kind == "fn" && s.name == callee)?;
    let params = parse_signature_param_labels(&sym.signature);
    let clamped_param = if params.is_empty() {
        0
    } else {
        active_param.min(u32::try_from(params.len() - 1).unwrap_or(0))
    };
    let param_infos: Vec<ParameterInformation> = params
        .into_iter()
        .map(|label| ParameterInformation {
            label: ParameterLabel::Simple(label),
            documentation: None,
        })
        .collect();

    Some(SignatureHelp {
        signatures: vec![SignatureInformation {
            label: sym.signature.clone(),
            documentation: None,
            parameters: Some(param_infos),
            active_parameter: Some(clamped_param),
        }],
        active_signature: Some(0),
        active_parameter: Some(clamped_param),
    })
}

fn parse_signature_param_labels(signature: &str) -> Vec<String> {
    let Some(open) = signature.find('(') else {
        return Vec::new();
    };
    let rest = &signature[open + 1..];
    let mut depth = 0usize;
    let mut close = None;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '(' | '<' | '[' => depth += 1,
            '>' | ']' => depth = depth.saturating_sub(1),
            ')' => {
                if depth == 0 {
                    close = Some(idx);
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    let inner = close.map_or(rest, |c| &rest[..c]).trim();
    if inner.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut d = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '(' | '<' | '[' | '{' => d += 1,
            ')' | '>' | ']' | '}' => d = d.saturating_sub(1),
            ',' if d == 0 => {
                let seg = inner[start..idx].trim();
                if !seg.is_empty() {
                    out.push(seg.to_string());
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}
