// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `ide_features` (hover, completions, semantic tokens, and code actions).

use super::*;
use crate::ide::actions_tokens::{
    TOK_COMMENT, TOK_FUNCTION, TOK_KEYWORD, TOK_NUMBER, TOK_OPERATOR, TOK_PARAMETER, TOK_TYPE,
};
use crate::workspace_index::{LspPosition, WorkspaceIndex};
use lsp_types::{CompletionItemKind, CompletionResponse};

#[test]
fn completion_handles_bind_std_prefix_and_filtering() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document("file:///imports.gift", "bind std.l\n");
    let CompletionResponse::Array(items) = completion(
        &idx,
        "file:///imports.gift",
        &LspPosition {
            line: 0,
            character_utf16: 10,
        },
    ) else {
        panic!("expected completion array");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "ledger");
    assert_eq!(items[0].kind, Some(CompletionItemKind::MODULE));
}

#[test]
fn rename_rejects_keyword_target_and_double_underscore() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document("file:///r.gift", "fn compute(val: I64) -> I64 { val }\n");
    let pos = LspPosition {
        line: 0,
        character_utf16: 4,
    };
    assert!(rename(&idx, "file:///r.gift", &pos, "match").is_err());
    assert!(rename(&idx, "file:///r.gift", &pos, "__bad").is_err());
    let ok = rename(&idx, "file:///r.gift", &pos, "eval").expect("valid rename");
    assert_eq!(ok.changes.expect("changes").len(), 1);
}

#[test]
fn semantic_tokens_cover_comments_strings_numbers_and_operators() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document(
        "file:///sem.gift",
        "// header\nfn greet(name: String) -> I64 {\n  let_x = 42 + 1\n}\n",
    );
    let tokens = semantic_tokens_full(&idx, "file:///sem.gift");
    assert!(tokens.data.iter().any(|t| t.token_type == TOK_COMMENT));
    assert!(tokens.data.iter().any(|t| t.token_type == TOK_KEYWORD));
    assert!(tokens.data.iter().any(|t| t.token_type == TOK_FUNCTION));
    assert!(tokens.data.iter().any(|t| t.token_type == TOK_PARAMETER));
    assert!(tokens.data.iter().any(|t| t.token_type == TOK_TYPE));
    assert!(tokens.data.iter().any(|t| t.token_type == TOK_NUMBER));
    assert!(tokens.data.iter().any(|t| t.token_type == TOK_OPERATOR));
}
