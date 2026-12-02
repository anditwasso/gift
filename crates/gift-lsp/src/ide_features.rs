#![forbid(unsafe_code)]
//! Compatibility facade for the modular LSP 3.17 IDE feature suite ([`crate::ide`]).

pub use crate::ide::*;

#[cfg(test)]
use crate::ide::{
    TOK_COMMENT, TOK_FUNCTION, TOK_KEYWORD, TOK_NUMBER, TOK_OPERATOR, TOK_PARAMETER, TOK_TYPE,
};
#[cfg(test)]
use crate::workspace_index::{LspPosition, WorkspaceIndex};
#[cfg(test)]
use lsp_types::{CompletionItemKind, CompletionResponse};

#[cfg(test)]
#[path = "ide_features_tests.rs"]
mod tests;
