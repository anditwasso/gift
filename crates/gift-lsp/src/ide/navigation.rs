#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Workspace-wide LSP 3.17 `textDocument/references`, `prepareRename`, and `rename` handlers.

use std::collections::HashMap;

use gift_ir::span::LineIndex;
use gift_syntax::is_frozen_keyword;
use gift_syntax::lexer::lex;
use gift_syntax::token::{Token, TokenKind};
use lsp_types::{Location, PrepareRenameResponse, TextEdit, Uri, WorkspaceEdit};

use crate::workspace_index::{LspPosition, WorkspaceIndex};

use super::{byte_span_to_range, collect_declaration_starts, is_renamable_ident, parse_uri};

/// JSON-RPC `-32602` Invalid Params error code used for invalid rename targets/names.
pub const ERR_INVALID_PARAMS: i64 = -32602;

/// Computes workspace-wide `textDocument/references` locations for the symbol at `(uri, pos)`.
#[must_use]
pub fn references(
    index: &WorkspaceIndex,
    uri: &str,
    pos: &LspPosition,
    include_declaration: bool,
) -> Vec<Location> {
    let Some(symbol) = index.word_at_position(uri, pos) else {
        return Vec::new();
    };
    if is_frozen_keyword(&symbol) {
        return Vec::new();
    }

    let mut locations = Vec::new();
    for (doc_uri, doc_text) in index.documents() {
        let Some(parsed_uri) = parse_uri(doc_uri) else {
            continue;
        };
        let line_idx = LineIndex::new(doc_text);
        let lex_out = lex(doc_text);
        let non_trivia: Vec<Token> = lex_out
            .tokens
            .iter()
            .copied()
            .filter(|t| !t.kind.is_trivia() && !matches!(t.kind, TokenKind::Eof | TokenKind::Error))
            .collect();
        let decl_starts = collect_declaration_starts(&non_trivia);

        for tok in &non_trivia {
            if !matches!(tok.kind, TokenKind::LowerIdent | TokenKind::UpperIdent) {
                continue;
            }
            if tok.slice(doc_text) != symbol {
                continue;
            }
            if !include_declaration && decl_starts.contains(&tok.start) {
                continue;
            }
            locations.push(Location {
                uri: parsed_uri.clone(),
                range: byte_span_to_range(&line_idx, tok.start, tok.end()),
            });
        }
    }
    locations
}

/// Validates the identifier under `(uri, pos)` for `textDocument/prepareRename`.
///
/// # Errors
///
/// Returns `Err((ERR_INVALID_PARAMS, message))` if the token under the cursor is a frozen
/// Gift v1.0 keyword or is not a renamable identifier.
pub fn prepare_rename(
    index: &WorkspaceIndex,
    uri: &str,
    pos: &LspPosition,
) -> Result<Option<PrepareRenameResponse>, (i64, String)> {
    let Some(text) = index.document_text(uri) else {
        return Ok(None);
    };
    let Some((word, start, end)) = index.word_range_at_position(uri, pos) else {
        return Ok(None);
    };
    if is_frozen_keyword(&word) {
        return Err((
            ERR_INVALID_PARAMS,
            format!("Cannot rename Gift keyword `{word}`"),
        ));
    }
    if !is_renamable_ident(&word) {
        return Err((
            ERR_INVALID_PARAMS,
            format!("Cannot rename invalid identifier `{word}`"),
        ));
    }
    let line_idx = LineIndex::new(text);
    let range = byte_span_to_range(&line_idx, start, end);
    Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
        range,
        placeholder: word,
    }))
}

/// Performs workspace-wide `textDocument/rename` of the identifier at `(uri, pos)` to `new_name`.
///
/// # Errors
///
/// Returns `Err((ERR_INVALID_PARAMS, message))` if [`prepare_rename`] fails, no renamable
/// identifier exists at `(uri, pos)`, or `new_name` is a frozen Gift keyword or invalid
/// identifier.
#[allow(clippy::mutable_key_type)] // `lsp_types::WorkspaceEdit::changes` requires `HashMap<Uri, Vec<TextEdit>>`.
pub fn rename(
    index: &WorkspaceIndex,
    uri: &str,
    pos: &LspPosition,
    new_name: &str,
) -> Result<WorkspaceEdit, (i64, String)> {
    // Validate cursor target first
    let prepared = prepare_rename(index, uri, pos)?;
    if prepared.is_none() {
        return Err((
            ERR_INVALID_PARAMS,
            "No renamable identifier at cursor position".to_string(),
        ));
    }
    // Validate new_name
    if is_frozen_keyword(new_name) || !is_renamable_ident(new_name) {
        return Err((
            ERR_INVALID_PARAMS,
            format!("Invalid target identifier `{new_name}`"),
        ));
    }

    let locs = references(index, uri, pos, true);
    let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
    for loc in locs {
        changes.entry(loc.uri).or_default().push(TextEdit {
            range: loc.range,
            new_text: new_name.to_string(),
        });
    }
    Ok(WorkspaceEdit {
        changes: Some(changes),
        ..WorkspaceEdit::default()
    })
}
