#![forbid(unsafe_code)]
//! LSP 3.17 IDE feature suite for Gift Core v1.0 powered by `lsp-types` and [`WorkspaceIndex`].
//!
//! Implements:
//! - `textDocument/completion` (keywords, in-scope functions/params, struct fields after `.`,
//!   and `std.*` modules after `bind std.`)
//! - `textDocument/documentSymbol` (hierarchical outline of `fn`/`type`/`port`/`unit` declarations)
//! - `textDocument/signatureHelp` (call-site parameter hints and active parameter tracking)
//! - `textDocument/references` (workspace-wide reference lookup honoring `include_declaration`)
//! - `textDocument/prepareRename` & `textDocument/rename` (keyword rejection + workspace edits)
//! - `textDocument/codeAction` (prefix unused identifier with `_`, document formatting,
//!   and contract/ensure quick-insert)
//! - `textDocument/semanticTokens/full` (lexer-driven delta-encoded token stream + legend)

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::str::FromStr;

use gift_ir::span::LineIndex;
use gift_syntax::fmt::{FormatConfig, format_source};
use gift_syntax::lexer::lex;
use gift_syntax::token::{ALL_KEYWORDS_21, Token, TokenKind};
use gift_syntax::{IdentClass, classify_ident, is_frozen_keyword};
use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CompletionItem, CompletionItemKind,
    CompletionResponse, DocumentSymbol, Location, ParameterInformation, ParameterLabel, Position,
    PrepareRenameResponse, Range, SemanticToken, SemanticTokenModifier, SemanticTokenType,
    SemanticTokens, SemanticTokensLegend, SignatureHelp, SignatureInformation, SymbolKind,
    TextEdit, Uri, WorkspaceEdit,
};

use crate::workspace_index::{LspPosition, WorkspaceIndex};

/// JSON-RPC `-32602` Invalid Params error code used for invalid rename targets/names.
pub const ERR_INVALID_PARAMS: i64 = -32602;

/// Built-in Gift v1.0 `std.*` module catalog for import completion.
pub const STD_MODULES: &[(&str, &str)] = &[
    (
        "async",
        "Structured async tasks and cancellation (`std.async`)",
    ),
    (
        "codec",
        "Canonical wire codecs and GFCBOR1 framing (`std.codec`)",
    ),
    (
        "collections",
        "Bounded collections: Map, Set, Vec (`std.collections`)",
    ),
    (
        "config",
        "Typed validated runtime configuration (`std.config`)",
    ),
    (
        "core",
        "Core Option, Result, Outcome4, and formatting (`std.core`)",
    ),
    (
        "crypto",
        "SHA-256, AEAD, and constant-time primitives (`std.crypto`)",
    ),
    ("db", "Transactional database ports and queries (`std.db`)"),
    (
        "decimal",
        "Exact fixed-scale Decimal arithmetic (`std.decimal`)",
    ),
    (
        "dst",
        "Deterministic simulation testing harness (`std.dst`)",
    ),
    (
        "env",
        "Capability-gated process environment access (`std.env`)",
    ),
    (
        "error",
        "Structured error catalog and Outcome4 helpers (`std.error`)",
    ),
    (
        "fmt",
        "String formatting, i18n, and Display traits (`std.fmt`)",
    ),
    ("fs", "Capability-gated filesystem access (`std.fs`)"),
    (
        "http",
        "HTTP/1.1 framing, client, and server ports (`std.http`)",
    ),
    ("io", "Standard I/O streams and readers/writers (`std.io`)"),
    (
        "json",
        "Canonical JSON parsing and serialization (`std.json`)",
    ),
    (
        "ledger",
        "Accounting, monetary types, and Outcome4 (`std.ledger`)",
    ),
    (
        "math",
        "Numeric utilities, Decimal, and checked arithmetic (`std.math`)",
    ),
    (
        "mem",
        "Zero-alloc arenas, slices, and linear leases (`std.mem`)",
    ),
    ("net", "TCP/UDP sockets and network ports (`std.net`)"),
    (
        "observe",
        "Structured tracing, metrics, and W3C TraceContext (`std.observe`)",
    ),
    (
        "outcome4",
        "Four-way Ok/Fail/Cancel/Halt outcome algebra (`std.outcome4`)",
    ),
    ("path", "Validated UTF-8 filesystem paths (`std.path`)"),
    (
        "prelude",
        "Default Gift v1.0 standard prelude (`std.prelude`)",
    ),
    ("rand", "Deterministic seeded PRNG streams (`std.rand`)"),
    (
        "reconcile",
        "Three-way durable ledger reconciliation (`std.reconcile`)",
    ),
    (
        "regex",
        "Linear-time ReDoS-free regular expressions (`std.regex`)",
    ),
    (
        "result",
        "Result combinators and error catalog entries (`std.result`)",
    ),
    (
        "retry",
        "Idempotent retry, timeout, and compensation combinators (`std.retry`)",
    ),
    (
        "secret",
        "Constant-time Secret<T> wrappers and redaction (`std.secret`)",
    ),
    (
        "simd",
        "Portable deterministic SIMD vector ops (`std.simd`)",
    ),
    ("str", "UTF-8 string slicing and normalization (`std.str`)"),
    (
        "stream",
        "Bounded streaming iterators and backpressure (`std.stream`)",
    ),
    (
        "sync",
        "Structured concurrency channels and locks (`std.sync`)",
    ),
    (
        "telemetry",
        "Prometheus and OTLP telemetry export (`std.telemetry`)",
    ),
    (
        "test",
        "Unit testing and deterministic simulation harnesses (`std.test`)",
    ),
    (
        "time",
        "Deterministic clocks, instants, and durations (`std.time`)",
    ),
    (
        "tx",
        "Transactional outbox and saga compensation (`std.tx`)",
    ),
    (
        "unit",
        "Dimensional physical and financial units (`std.unit`)",
    ),
    (
        "utf8",
        "Strict UTF-8 validation and NFC normalization (`std.utf8`)",
    ),
    (
        "vec",
        "Deterministic dynamic and bounded vectors (`std.vec`)",
    ),
];

/// Token type indices matching [`semantic_tokens_legend`].
const TOK_KEYWORD: u32 = 0;
const TOK_TYPE: u32 = 1;
const TOK_FUNCTION: u32 = 2;
const TOK_VARIABLE: u32 = 3;
const TOK_PARAMETER: u32 = 4;
const TOK_STRING: u32 = 5;
const TOK_NUMBER: u32 = 6;
const TOK_COMMENT: u32 = 7;
const TOK_OPERATOR: u32 = 8;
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

/// Computes context-aware LSP `textDocument/completion` items at `(uri, pos)`.
#[must_use]
pub fn completion(index: &WorkspaceIndex, uri: &str, pos: &LspPosition) -> CompletionResponse {
    let Some(text) = index.document_text(uri) else {
        return CompletionResponse::Array(Vec::new());
    };
    let raw_byte = index
        .lsp_position_to_byte(uri, pos)
        .map_or(text.len(), |b| (b as usize).min(text.len()));
    let cursor_byte = clamp_char_boundary(text, raw_byte);
    let prefix_before_cursor = &text[..cursor_byte];
    let current_line_prefix = prefix_before_cursor
        .rsplit_once('\n')
        .map_or(prefix_before_cursor, |(_, tail)| tail);

    // 1. `bind std.<partial>` module completion
    if let Some(partial) = extract_std_import_partial(current_line_prefix) {
        let items = STD_MODULES
            .iter()
            .filter(|(name, _)| name.starts_with(partial))
            .map(|(name, detail)| CompletionItem {
                label: (*name).to_string(),
                kind: Some(CompletionItemKind::MODULE),
                detail: Some((*detail).to_string()),
                ..CompletionItem::default()
            })
            .collect();
        return CompletionResponse::Array(items);
    }

    // 2. Struct field completion after `<receiver>.<partial>`
    if let Some((receiver, partial)) = extract_dot_receiver_and_partial(current_line_prefix) {
        let items = complete_struct_fields(index, text, cursor_byte, receiver, partial);
        return CompletionResponse::Array(items);
    }

    // 3. General completion: Gift v1.0 keywords + in-scope params + workspace functions/types/ports/units
    let partial = trailing_ident(current_line_prefix);
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();

    // In-scope parameters from the enclosing function (highest relevance)
    for (param_name, param_ty) in extract_enclosing_fn_params(text, cursor_byte) {
        if param_name.starts_with(partial) && seen.insert((param_name.clone(), "param")) {
            items.push(CompletionItem {
                label: param_name,
                kind: Some(CompletionItemKind::VARIABLE),
                detail: Some(format!("parameter: {param_ty}")),
                ..CompletionItem::default()
            });
        }
    }

    // Workspace symbols (functions, types, ports, units)
    for sym in index.all_symbols() {
        if sym.name.starts_with(partial) && seen.insert((sym.name.clone(), sym.kind)) {
            let kind = match sym.kind {
                "fn" => CompletionItemKind::FUNCTION,
                "type" => CompletionItemKind::STRUCT,
                "port" => CompletionItemKind::INTERFACE,
                "unit" => CompletionItemKind::UNIT,
                _ => CompletionItemKind::TEXT,
            };
            items.push(CompletionItem {
                label: sym.name.clone(),
                kind: Some(kind),
                detail: Some(sym.signature.clone()),
                ..CompletionItem::default()
            });
        }
    }

    // Gift Core v1.0 frozen 21-word keywords
    for &(kw, _) in &ALL_KEYWORDS_21 {
        if kw.starts_with(partial) && seen.insert((kw.to_string(), "kw")) {
            items.push(CompletionItem {
                label: kw.to_string(),
                kind: Some(CompletionItemKind::KEYWORD),
                detail: Some("Gift v1.0 keyword".to_string()),
                ..CompletionItem::default()
            });
        }
    }

    CompletionResponse::Array(items)
}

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

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

#[allow(clippy::mutable_key_type)] // `lsp_types::WorkspaceEdit::changes` requires `HashMap<Uri, Vec<TextEdit>>`.
fn single_file_edit(uri: Uri, edits: Vec<TextEdit>) -> WorkspaceEdit {
    let mut changes = HashMap::new();
    changes.insert(uri, edits);
    WorkspaceEdit {
        changes: Some(changes),
        ..WorkspaceEdit::default()
    }
}

fn parse_uri(raw: &str) -> Option<Uri> {
    Uri::from_str(raw).ok()
}

fn byte_to_position(line_idx: &LineIndex, byte: u32) -> Position {
    let lc = line_idx.line_col(byte);
    Position::new(lc.line, lc.col_utf16)
}

fn byte_span_to_range(line_idx: &LineIndex, start: u32, end: u32) -> Range {
    Range::new(
        byte_to_position(line_idx, start),
        byte_to_position(line_idx, end),
    )
}

fn is_renamable_ident(word: &str) -> bool {
    matches!(
        classify_ident(word),
        IdentClass::LowerIdent | IdentClass::UpperIdent
    )
}

fn clamp_char_boundary(s: &str, mut byte_idx: usize) -> usize {
    if byte_idx > s.len() {
        byte_idx = s.len();
    }
    while byte_idx > 0 && !s.is_char_boundary(byte_idx) {
        byte_idx -= 1;
    }
    byte_idx
}

fn trailing_ident(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut start = bytes.len();
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    &s[start..]
}

fn extract_std_import_partial(line_prefix: &str) -> Option<&str> {
    let trimmed = line_prefix.trim_start();
    let rest = trimmed.strip_prefix("bind ")?.trim_start();
    let after_std = rest.strip_prefix("std.")?;
    if after_std
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        Some(after_std)
    } else {
        None
    }
}

fn extract_dot_receiver_and_partial(line_prefix: &str) -> Option<(&str, &str)> {
    let partial = trailing_ident(line_prefix);
    let before_partial = &line_prefix[..line_prefix.len() - partial.len()];
    let before_dot = before_partial.strip_suffix('.')?;
    let receiver = trailing_ident(before_dot);
    if receiver.is_empty() {
        return None;
    }
    Some((receiver, partial))
}

fn complete_struct_fields(
    index: &WorkspaceIndex,
    current_text: &str,
    cursor_byte: usize,
    receiver: &str,
    partial: &str,
) -> Vec<CompletionItem> {
    let mut struct_fields: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (_, doc_text) in index.documents() {
        collect_struct_fields(doc_text, &mut struct_fields);
    }

    // Attempt to resolve the receiver's type from enclosing function parameters
    let receiver_ty = extract_enclosing_fn_params(current_text, cursor_byte)
        .into_iter()
        .find(|(name, _)| name == receiver)
        .map(|(_, ty)| ty);

    let mut items = Vec::new();
    let mut seen = BTreeSet::new();

    if let Some(ty) = receiver_ty
        && let Some(fields) = struct_fields.get(&ty)
    {
        for (fname, fty) in fields {
            if fname.starts_with(partial) && seen.insert(fname.clone()) {
                items.push(CompletionItem {
                    label: fname.clone(),
                    kind: Some(CompletionItemKind::FIELD),
                    detail: Some(format!("{ty}.{fname}: {fty}")),
                    ..CompletionItem::default()
                });
            }
        }
        return items;
    }

    // Fallback: offer matching fields across all indexed structs in deterministic order
    for (ty, fields) in &struct_fields {
        for (fname, fty) in fields {
            if fname.starts_with(partial) && seen.insert(fname.clone()) {
                items.push(CompletionItem {
                    label: fname.clone(),
                    kind: Some(CompletionItemKind::FIELD),
                    detail: Some(format!("{ty}.{fname}: {fty}")),
                    ..CompletionItem::default()
                });
            }
        }
    }
    items
}

fn collect_struct_fields(text: &str, out: &mut BTreeMap<String, Vec<(String, String)>>) {
    let lex_out = lex(text);
    let toks: Vec<Token> = lex_out
        .tokens
        .iter()
        .copied()
        .filter(|t| !t.kind.is_trivia() && !matches!(t.kind, TokenKind::Eof | TokenKind::Error))
        .collect();
    let mut i = 0;
    while i + 2 < toks.len() {
        if toks[i].kind == TokenKind::KwType && toks[i + 1].kind == TokenKind::UpperIdent {
            let type_name = toks[i + 1].slice(text).to_string();
            let mut j = i + 2;
            if j < toks.len() && toks[j].kind == TokenKind::Eq {
                j += 1;
            }
            if j < toks.len() && toks[j].kind == TokenKind::LBrace {
                j += 1;
                let mut depth = 1usize;
                let entry = out.entry(type_name).or_default();
                while j < toks.len() && depth > 0 {
                    match toks[j].kind {
                        TokenKind::LBrace => depth += 1,
                        TokenKind::RBrace => depth -= 1,
                        TokenKind::LowerIdent
                            if depth == 1
                                && j + 2 < toks.len()
                                && toks[j + 1].kind == TokenKind::Colon =>
                        {
                            let fname = toks[j].slice(text).to_string();
                            let fty = toks[j + 2].slice(text).to_string();
                            entry.push((fname, fty));
                        }
                        _ => {}
                    }
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
}

fn extract_enclosing_fn_params(text: &str, cursor_byte: usize) -> Vec<(String, String)> {
    let lex_out = lex(text);
    let toks: Vec<Token> = lex_out
        .tokens
        .iter()
        .copied()
        .filter(|t| !t.kind.is_trivia() && !matches!(t.kind, TokenKind::Eof | TokenKind::Error))
        .collect();

    let mut latest_params = Vec::new();
    let mut i = 0;
    while i + 2 < toks.len() {
        if (toks[i].start as usize) > cursor_byte {
            break;
        }
        if toks[i].kind == TokenKind::KwFn
            && matches!(
                toks[i + 1].kind,
                TokenKind::LowerIdent | TokenKind::UpperIdent
            )
            && toks[i + 2].kind == TokenKind::LParen
        {
            let mut params = Vec::new();
            let mut j = i + 3;
            let mut paren_depth = 1usize;
            while j < toks.len() && paren_depth > 0 {
                match toks[j].kind {
                    TokenKind::LParen => paren_depth += 1,
                    TokenKind::RParen => paren_depth -= 1,
                    TokenKind::LowerIdent
                        if paren_depth == 1
                            && j + 2 < toks.len()
                            && toks[j + 1].kind == TokenKind::Colon =>
                    {
                        params.push((
                            toks[j].slice(text).to_string(),
                            toks[j + 2].slice(text).to_string(),
                        ));
                    }
                    _ => {}
                }
                j += 1;
            }
            latest_params = params;
            i = j;
            continue;
        }
        i += 1;
    }
    latest_params
}

fn collect_item_decl_starts(toks: &[Token]) -> BTreeSet<u32> {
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

fn collect_param_decl_starts(toks: &[Token]) -> BTreeSet<u32> {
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

fn collect_declaration_starts(toks: &[Token]) -> BTreeSet<u32> {
    let mut starts = collect_item_decl_starts(toks);
    starts.extend(collect_param_decl_starts(toks));
    starts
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

#[cfg(test)]
#[path = "ide_features_tests.rs"]
mod tests;
