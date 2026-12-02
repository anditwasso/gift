#![forbid(unsafe_code)]
//! Modular LSP 3.17 IDE feature suite for Gift Core v1.0 (`gift-lsp::ide`).
//!
//! Decomposed into four cohesive submodules:
//! - [`mod@completion`]: context-aware completions (`std.*`, struct fields, params, keywords)
//! - [`navigation`]: workspace-wide references, `prepareRename`, and `rename`
//! - [`symbols_sig`]: `documentSymbol` outlines and `signatureHelp` call hints
//! - [`actions_tokens`]: `codeAction` quick-fixes and delta-encoded `semanticTokens`

pub mod actions_tokens;
pub mod completion;
pub mod navigation;
pub mod symbols_sig;

use std::collections::BTreeSet;
use std::str::FromStr;

use gift_ir::span::LineIndex;
use gift_syntax::token::{Token, TokenKind};
use gift_syntax::{IdentClass, classify_ident};
use lsp_types::{Position, Range, Uri};

#[cfg(test)]
pub(crate) use actions_tokens::{
    TOK_COMMENT, TOK_FUNCTION, TOK_KEYWORD, TOK_NUMBER, TOK_OPERATOR, TOK_PARAMETER, TOK_TYPE,
};
pub use actions_tokens::{code_actions, semantic_tokens_full, semantic_tokens_legend};
pub use completion::{STD_MODULES, completion};
pub use navigation::{ERR_INVALID_PARAMS, prepare_rename, references, rename};
pub use symbols_sig::{document_symbols, signature_help};

pub(super) fn parse_uri(raw: &str) -> Option<Uri> {
    Uri::from_str(raw).ok()
}

pub(super) fn byte_to_position(line_idx: &LineIndex, byte: u32) -> Position {
    let lc = line_idx.line_col(byte);
    Position::new(lc.line, lc.col_utf16)
}

pub(super) fn byte_span_to_range(line_idx: &LineIndex, start: u32, end: u32) -> Range {
    Range::new(
        byte_to_position(line_idx, start),
        byte_to_position(line_idx, end),
    )
}

pub(super) fn is_renamable_ident(word: &str) -> bool {
    matches!(
        classify_ident(word),
        IdentClass::LowerIdent | IdentClass::UpperIdent
    )
}

pub(super) fn clamp_char_boundary(s: &str, mut byte_idx: usize) -> usize {
    if byte_idx > s.len() {
        byte_idx = s.len();
    }
    while byte_idx > 0 && !s.is_char_boundary(byte_idx) {
        byte_idx -= 1;
    }
    byte_idx
}

pub(super) fn trailing_ident(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut start = bytes.len();
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    &s[start..]
}

pub(super) fn collect_item_decl_starts(toks: &[Token]) -> BTreeSet<u32> {
    let mut starts = BTreeSet::new();
    for win in toks.windows(2) {
        if matches!(
            win[0].kind,
            TokenKind::KwFn | TokenKind::KwType | TokenKind::KwPort | TokenKind::KwUnit
        ) && matches!(win[1].kind, TokenKind::LowerIdent | TokenKind::UpperIdent)
        {
            starts.insert(win[1].start);
        }
    }
    starts
}

pub(super) fn collect_param_decl_starts(toks: &[Token]) -> BTreeSet<u32> {
    let mut starts = BTreeSet::new();
    let mut i = 0;
    while i + 2 < toks.len() {
        if toks[i].kind == TokenKind::KwFn
            && matches!(
                toks[i + 1].kind,
                TokenKind::LowerIdent | TokenKind::UpperIdent
            )
            && toks[i + 2].kind == TokenKind::LParen
        {
            let mut j = i + 3;
            let mut depth = 1usize;
            while j < toks.len() && depth > 0 {
                match toks[j].kind {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => depth -= 1,
                    TokenKind::LowerIdent
                        if depth == 1
                            && j + 1 < toks.len()
                            && toks[j + 1].kind == TokenKind::Colon =>
                    {
                        starts.insert(toks[j].start);
                    }
                    _ => {}
                }
                j += 1;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    starts
}

pub(super) fn collect_declaration_starts(toks: &[Token]) -> BTreeSet<u32> {
    let mut starts = collect_item_decl_starts(toks);
    starts.extend(collect_param_decl_starts(toks));
    starts
}
