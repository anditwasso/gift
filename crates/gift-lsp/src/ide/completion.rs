#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Context-aware LSP 3.17 `textDocument/completion` provider (`std.*`, struct fields, params, keywords).

use std::collections::{BTreeMap, BTreeSet};

use gift_syntax::lexer::lex;
use gift_syntax::token::{ALL_KEYWORDS_21, Token, TokenKind};
use lsp_types::{CompletionItem, CompletionItemKind, CompletionResponse};

use crate::workspace_index::{LspPosition, WorkspaceIndex};

use super::{clamp_char_boundary, trailing_ident};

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
