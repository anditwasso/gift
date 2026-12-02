#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! LSP 3.17 `textDocument/codeAction` quick-fixes and `textDocument/semanticTokens/full` provider.

use std::collections::{BTreeSet, HashMap};

use gift_ir::span::LineIndex;
use gift_syntax::fmt::{FormatConfig, format_source};
use gift_syntax::is_frozen_keyword;
use gift_syntax::lexer::lex;
use gift_syntax::token::{Token, TokenKind};
use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, Position, Range, SemanticToken,
    SemanticTokenModifier, SemanticTokenType, SemanticTokens, SemanticTokensLegend, TextEdit, Uri,
    WorkspaceEdit,
};

use crate::workspace_index::{LspPosition, WorkspaceIndex};

use super::{
    byte_span_to_range, byte_to_position, collect_item_decl_starts, collect_param_decl_starts,
    is_renamable_ident, parse_uri,
};

/// Token type indices matching [`semantic_tokens_legend`].
pub(crate) const TOK_KEYWORD: u32 = 0;
pub(crate) const TOK_TYPE: u32 = 1;
pub(crate) const TOK_FUNCTION: u32 = 2;
const TOK_VARIABLE: u32 = 3;
pub(crate) const TOK_PARAMETER: u32 = 4;
const TOK_STRING: u32 = 5;
pub(crate) const TOK_NUMBER: u32 = 6;
pub(crate) const TOK_COMMENT: u32 = 7;
pub(crate) const TOK_OPERATOR: u32 = 8;
const TOK_PROPERTY: u32 = 9;
const TOK_CONTRACT: u32 = 11;
const TOK_TYPED_HOLE: u32 = 14;
const TOK_UNIT_TYPE: u32 = 15;

/// Token modifier bitmasks matching [`semantic_tokens_legend`].
const MOD_DECLARATION: u32 = 1 << 0;

/// Returns the advertised LSP 3.17 [`SemanticTokensLegend`] for Gift Core v1.0,
/// synchronized with `editors/vscode-gift/package.json` custom token types and modifiers.
#[must_use]
pub fn semantic_tokens_legend() -> SemanticTokensLegend {
    SemanticTokensLegend {
        token_types: vec![
            SemanticTokenType::KEYWORD,
            SemanticTokenType::TYPE,
            SemanticTokenType::FUNCTION,
            SemanticTokenType::VARIABLE,
            SemanticTokenType::PARAMETER,
            SemanticTokenType::STRING,
            SemanticTokenType::NUMBER,
            SemanticTokenType::COMMENT,
            SemanticTokenType::OPERATOR,
            SemanticTokenType::PROPERTY,
            SemanticTokenType::new("effect"),
            SemanticTokenType::new("contract"),
            SemanticTokenType::new("wireTag"),
            SemanticTokenType::new("secret"),
            SemanticTokenType::new("typedHole"),
            SemanticTokenType::new("unitType"),
        ],
        token_modifiers: vec![
            SemanticTokenModifier::DECLARATION,
            SemanticTokenModifier::READONLY,
            SemanticTokenModifier::new("secret"),
            SemanticTokenModifier::new("pure"),
            SemanticTokenModifier::new("constantTime"),
            SemanticTokenModifier::new("verified"),
            SemanticTokenModifier::new("linear"),
            SemanticTokenModifier::new("effectful"),
        ],
    }
}

/// Computes actionable `textDocument/codeAction` items for `(uri, range)`.
///
/// Provides:
/// 1. QuickFix to prefix an unused (or cursor) identifier with `_`
/// 2. Source action to format the Gift document
/// 3. Refactor/quick-insert action to insert a contract `keep` / `ensure` clause
#[must_use]
pub fn code_actions(index: &WorkspaceIndex, uri: &str, range: Range) -> Vec<CodeActionOrCommand> {
    let Some(text) = index.document_text(uri) else {
        return Vec::new();
    };
    let Some(parsed_uri) = parse_uri(uri) else {
        return Vec::new();
    };
    let line_idx = LineIndex::new(text);
    let mut actions = Vec::new();

    // 1. QuickFix: Prefix unused identifier with `_`
    let cursor_pos = LspPosition {
        line: range.start.line,
        character_utf16: range.start.character,
    };
    if let Some((ident, start, end)) = find_prefixable_ident(index, uri, text, &cursor_pos) {
        let ident_range = byte_span_to_range(&line_idx, start, end);
        let edit_range = Range::new(ident_range.start, ident_range.start);
        actions.push(CodeActionOrCommand::CodeAction(CodeAction {
            title: format!("Prefix unused identifier `{ident}` with `_`"),
            kind: Some(CodeActionKind::QUICKFIX),
            edit: Some(single_file_edit(
                parsed_uri.clone(),
                vec![TextEdit {
                    range: edit_range,
                    new_text: "_".to_string(),
                }],
            )),
            is_preferred: Some(true),
            ..CodeAction::default()
        }));
    }

    // 2. Document formatting action
    if let Ok(formatted) = format_source(text, &FormatConfig::default()) {
        let end_pos = byte_to_position(&line_idx, u32::try_from(text.len()).unwrap_or(u32::MAX));
        actions.push(CodeActionOrCommand::CodeAction(CodeAction {
            title: "Format Gift document".to_string(),
            kind: Some(CodeActionKind::SOURCE_FIX_ALL),
            edit: Some(single_file_edit(
                parsed_uri.clone(),
                vec![TextEdit {
                    range: Range::new(Position::new(0, 0), end_pos),
                    new_text: formatted,
                }],
            )),
            ..CodeAction::default()
        }));
    }

    // 3. Contract / ensure quick-insert action
    if let Some(insert_pos) = find_contract_insert_position(text, &line_idx, range.start) {
        actions.push(CodeActionOrCommand::CodeAction(CodeAction {
            title: "Insert contract clause (keep / ensure)".to_string(),
            kind: Some(CodeActionKind::REFACTOR_REWRITE),
            edit: Some(single_file_edit(
                parsed_uri,
                vec![TextEdit {
                    range: Range::new(insert_pos, insert_pos),
                    new_text: "\n  keep true // ensure postcondition".to_string(),
                }],
            )),
            ..CodeAction::default()
        }));
    }

    actions
}

/// Computes the lexer-driven LSP 3.17 delta-encoded `textDocument/semanticTokens/full` stream.
#[must_use]
pub fn semantic_tokens_full(index: &WorkspaceIndex, uri: &str) -> SemanticTokens {
    let Some(text) = index.document_text(uri) else {
        return SemanticTokens::default();
    };
    let line_idx = LineIndex::new(text);
    let lex_out = lex(text);
    let non_trivia: Vec<Token> = lex_out
        .tokens
        .iter()
        .copied()
        .filter(|t| !t.kind.is_trivia() && !matches!(t.kind, TokenKind::Eof | TokenKind::Error))
        .collect();
    let param_starts = collect_param_decl_starts(&non_trivia);
    let item_decl_starts = collect_item_decl_starts(&non_trivia);
    let call_starts = collect_call_starts(&non_trivia);
    let prop_starts = collect_property_starts(&non_trivia);

    let mut data = Vec::new();
    let mut prev_line = 0u32;
    let mut prev_start = 0u32;

    for tok in &lex_out.tokens {
        if matches!(
            tok.kind,
            TokenKind::Whitespace | TokenKind::Newline | TokenKind::Eof | TokenKind::Error
        ) || tok.len == 0
        {
            continue;
        }
        let Some((token_type, token_modifiers_bitset)) = classify_semantic_token(
            tok,
            &param_starts,
            &item_decl_starts,
            &call_starts,
            &prop_starts,
        ) else {
            continue;
        };

        let slice = tok.slice(text);
        let mut chunk_byte_offset = tok.start;
        for line_part in slice.split('\n') {
            let utf16_len = line_part.encode_utf16().count();
            if utf16_len > 0 {
                let lc = line_idx.line_col(chunk_byte_offset);
                let delta_line = lc.line.saturating_sub(prev_line);
                let delta_start = if delta_line == 0 {
                    lc.col_utf16.saturating_sub(prev_start)
                } else {
                    lc.col_utf16
                };
                data.push(SemanticToken {
                    delta_line,
                    delta_start,
                    length: u32::try_from(utf16_len).unwrap_or(u32::MAX),
                    token_type,
                    token_modifiers_bitset,
                });
                prev_line = lc.line;
                prev_start = lc.col_utf16;
            }
            chunk_byte_offset = chunk_byte_offset
                .saturating_add(u32::try_from(line_part.len()).unwrap_or(0))
                .saturating_add(1);
        }
    }

    SemanticTokens {
        result_id: None,
        data,
    }
}

#[allow(clippy::mutable_key_type)] // `lsp_types::WorkspaceEdit::changes` requires `HashMap<Uri, Vec<TextEdit>>`.
fn single_file_edit(uri: Uri, edits: Vec<TextEdit>) -> WorkspaceEdit {
    let mut changes = HashMap::new();
    changes.insert(uri, edits);
    WorkspaceEdit {
        changes: Some(changes),
        ..WorkspaceEdit::default()
    }
}

fn collect_call_starts(toks: &[Token]) -> BTreeSet<u32> {
    let mut starts = BTreeSet::new();
    for win in toks.windows(2) {
        if win[0].kind == TokenKind::LowerIdent && win[1].kind == TokenKind::LParen {
            starts.insert(win[0].start);
        }
    }
    starts
}

fn collect_property_starts(toks: &[Token]) -> BTreeSet<u32> {
    let mut starts = BTreeSet::new();
    for win in toks.windows(2) {
        if win[0].kind == TokenKind::Dot && win[1].kind == TokenKind::LowerIdent {
            starts.insert(win[1].start);
        }
    }
    starts
}

fn classify_semantic_token(
    tok: &Token,
    param_starts: &BTreeSet<u32>,
    item_decl_starts: &BTreeSet<u32>,
    call_starts: &BTreeSet<u32>,
    prop_starts: &BTreeSet<u32>,
) -> Option<(u32, u32)> {
    if matches!(
        tok.kind,
        TokenKind::KwAlways | TokenKind::KwKeep | TokenKind::KwNever
    ) {
        return Some((TOK_CONTRACT, 0));
    }
    if tok.kind == TokenKind::KwDecide {
        return Some((TOK_TYPED_HOLE, 0));
    }
    if tok.kind.is_keyword() {
        return Some((TOK_KEYWORD, 0));
    }
    if tok.kind.is_comment() {
        return Some((TOK_COMMENT, 0));
    }
    match tok.kind {
        TokenKind::StringLit
        | TokenKind::StringStart
        | TokenKind::StringMid
        | TokenKind::StringEnd => Some((TOK_STRING, 0)),
        TokenKind::IntLit | TokenKind::DecLit | TokenKind::FloatLit => Some((TOK_NUMBER, 0)),
        TokenKind::UnitLit => Some((TOK_UNIT_TYPE, 0)),
        TokenKind::UpperIdent => {
            let mods = if item_decl_starts.contains(&tok.start) {
                MOD_DECLARATION
            } else {
                0
            };
            Some((TOK_TYPE, mods))
        }
        TokenKind::LowerIdent => {
            if item_decl_starts.contains(&tok.start) {
                Some((TOK_FUNCTION, MOD_DECLARATION))
            } else if param_starts.contains(&tok.start) {
                Some((TOK_PARAMETER, MOD_DECLARATION))
            } else if prop_starts.contains(&tok.start) {
                Some((TOK_PROPERTY, 0))
            } else if call_starts.contains(&tok.start) {
                Some((TOK_FUNCTION, 0))
            } else {
                Some((TOK_VARIABLE, 0))
            }
        }
        TokenKind::Plus
        | TokenKind::PlusEq
        | TokenKind::Minus
        | TokenKind::MinusEq
        | TokenKind::Star
        | TokenKind::StarEq
        | TokenKind::Slash
        | TokenKind::SlashEq
        | TokenKind::Percent
        | TokenKind::PercentEq
        | TokenKind::Amp
        | TokenKind::AmpAmp
        | TokenKind::AmpEq
        | TokenKind::Pipe
        | TokenKind::PipePipe
        | TokenKind::PipeEq
        | TokenKind::Caret
        | TokenKind::CaretEq
        | TokenKind::Tilde
        | TokenKind::Bang
        | TokenKind::BangEq
        | TokenKind::Eq
        | TokenKind::EqEq
        | TokenKind::Lt
        | TokenKind::LtEq
        | TokenKind::Shl
        | TokenKind::ShlEq
        | TokenKind::Gt
        | TokenKind::GtEq
        | TokenKind::Shr
        | TokenKind::ShrEq
        | TokenKind::Arrow
        | TokenKind::PipeGt
        | TokenKind::Implies
        | TokenKind::Iff
        | TokenKind::Question
        | TokenKind::QuestionQuestion => Some((TOK_OPERATOR, 0)),
        _ => None,
    }
}

fn find_prefixable_ident(
    index: &WorkspaceIndex,
    uri: &str,
    text: &str,
    cursor_pos: &LspPosition,
) -> Option<(String, u32, u32)> {
    // Prefer the identifier directly under the cursor if it is non-keyword and not prefixed with `_`
    if let Some((word, start, end)) = index.word_range_at_position(uri, cursor_pos)
        && !is_frozen_keyword(&word)
        && is_renamable_ident(&word)
        && !word.starts_with('_')
    {
        return Some((word, start, end));
    }

    // Otherwise check for an unused parameter declared on the cursor line
    let lex_out = lex(text);
    let non_trivia: Vec<Token> = lex_out
        .tokens
        .iter()
        .copied()
        .filter(|t| !t.kind.is_trivia() && !matches!(t.kind, TokenKind::Eof | TokenKind::Error))
        .collect();
    let param_starts = collect_param_decl_starts(&non_trivia);
    let line_idx = LineIndex::new(text);

    for tok in &non_trivia {
        if !param_starts.contains(&tok.start) {
            continue;
        }
        let name = tok.slice(text);
        if name.starts_with('_') {
            continue;
        }
        if line_idx.line_col(tok.start).line == cursor_pos.line {
            let count = non_trivia
                .iter()
                .filter(|t| matches!(t.kind, TokenKind::LowerIdent) && t.slice(text) == name)
                .count();
            if count == 1 {
                return Some((name.to_string(), tok.start, tok.end()));
            }
        }
    }
    None
}

fn find_contract_insert_position(
    text: &str,
    line_idx: &LineIndex,
    cursor: Position,
) -> Option<Position> {
    let lex_out = lex(text);
    let non_trivia: Vec<Token> = lex_out
        .tokens
        .iter()
        .copied()
        .filter(|t| !t.kind.is_trivia() && !matches!(t.kind, TokenKind::Eof | TokenKind::Error))
        .collect();

    // Find the opening `{` of the function enclosing or nearest to `cursor.line`
    let mut best_brace_end: Option<u32> = None;
    let mut i = 0;
    while i < non_trivia.len() {
        if non_trivia[i].kind == TokenKind::KwFn {
            let fn_line = line_idx.line_col(non_trivia[i].start).line;
            if fn_line <= cursor.line {
                let mut j = i + 1;
                while j < non_trivia.len() && non_trivia[j].kind != TokenKind::LBrace {
                    j += 1;
                }
                if j < non_trivia.len() {
                    best_brace_end = Some(non_trivia[j].end());
                }
            }
        }
        i += 1;
    }

    best_brace_end.map(|b| byte_to_position(line_idx, b))
}
