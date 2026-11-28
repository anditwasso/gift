//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Lossless workspace tokenizer and `module`/`use` header extractors.

use crate::module_resolver::derive_module_name_from_path;
use crate::spine_stage1_cst_hir::SourceFile;

// ============================================================================
// Lossless Workspace Lexer & Module/Use Header Extractors
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WsTokKind {
    Trivia,
    StrLit,
    Ident,
    Number,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct WsTok {
    pub(super) kind: WsTokKind,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
}

impl WsTok {
    fn is_trivia(&self) -> bool {
        self.kind == WsTokKind::Trivia
    }

    pub(super) fn is_punct(&self, s: &str) -> bool {
        self.kind == WsTokKind::Punct && self.text == s
    }

    pub(super) fn is_ident(&self, s: &str) -> bool {
        self.kind == WsTokKind::Ident && self.text == s
    }

    pub(super) fn is_keyword(&self) -> bool {
        self.kind == WsTokKind::Ident && is_ws_keyword(&self.text)
    }
}

pub(super) fn is_ws_keyword(s: &str) -> bool {
    matches!(
        s,
        "module"
            | "use"
            | "pub"
            | "type"
            | "effect"
            | "fn"
            | "handle"
            | "spec"
            | "design"
            | "let"
            | "var"
            | "if"
            | "else"
            | "match"
            | "for"
            | "in"
            | "while"
            | "loop"
            | "break"
            | "continue"
            | "return"
            | "with"
            | "on"
            | "when"
            | "must"
            | "forbid"
            | "conserves"
            | "fail"
            | "true"
            | "false"
    )
}

/// Lossless, infallible comment- and string-literal-aware scanner for workspace
/// cross-module generic pre-linking.
pub(super) fn lex_ws_lossless(src: &str) -> Vec<WsTok> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut tokens = Vec::new();

    while i < len {
        let ch = bytes[i];
        let start = i;

        // Whitespace
        if ch == b' ' || ch == b'\t' || ch == b'\r' || ch == b'\n' {
            while i < len
                && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\r' || bytes[i] == b'\n')
            {
                i += 1;
            }
            tokens.push(WsTok {
                kind: WsTokKind::Trivia,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Line comment: // ...
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                let c = src[i..].chars().next().unwrap_or(' ');
                i += c.len_utf8();
            }
            tokens.push(WsTok {
                kind: WsTokKind::Trivia,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Nested block comment: /* ... */
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    let c = src[i..].chars().next().unwrap_or(' ');
                    i += c.len_utf8();
                }
            }
            tokens.push(WsTok {
                kind: WsTokKind::Trivia,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // String literal
        if ch == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\\' {
                    i += 1;
                    if i < len {
                        let esc = src[i..].chars().next().unwrap_or(' ');
                        i += esc.len_utf8();
                    }
                    continue;
                }
                let c = src[i..].chars().next().unwrap_or(' ');
                i += c.len_utf8();
            }
            tokens.push(WsTok {
                kind: WsTokKind::StrLit,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Number
        if ch.is_ascii_digit() {
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            tokens.push(WsTok {
                kind: WsTokKind::Number,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Identifier or keyword
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(WsTok {
                kind: WsTokKind::Ident,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Two-character punctuation
        if i + 1 < len {
            let is_two = matches!(
                (ch, bytes[i + 1]),
                (b'+', b'?')
                    | (b'-', b'?')
                    | (b'*', b'?')
                    | (b'-', b'>')
                    | (b'=', b'>')
                    | (b'=', b'=')
                    | (b'!', b'=')
                    | (b'<', b'=')
                    | (b'>', b'=')
                    | (b':', b':')
                    | (b'.', b'.')
                    | (b'|', b'>')
            );
            if is_two {
                i += 2;
                tokens.push(WsTok {
                    kind: WsTokKind::Punct,
                    start,
                    end: i,
                    text: src[start..i].to_string(),
                });
                continue;
            }
        }

        let single_ch = src[i..].chars().next().unwrap_or('?');
        i += single_ch.len_utf8();
        tokens.push(WsTok {
            kind: WsTokKind::Punct,
            start,
            end: i,
            text: src[start..i].to_string(),
        });
    }

    tokens
}

pub(super) fn ws_next_sig(toks: &[WsTok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(super) fn ws_find_matching(
    toks: &[WsTok],
    open_idx: usize,
    open: &str,
    close: &str,
) -> Option<usize> {
    let mut depth: usize = 0;
    for (idx, tok) in toks.iter().enumerate().skip(open_idx) {
        if tok.is_punct(open) {
            depth += 1;
        } else if tok.is_punct(close) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

/// Parses `<T1, T2, ...>` (with balanced nested `<...>`) starting at `lt_idx`,
/// returning `(trimmed_arg_strings, gt_idx)`.
pub(super) fn ws_parse_angle_args(toks: &[WsTok], lt_idx: usize) -> Option<(Vec<String>, usize)> {
    if !toks.get(lt_idx)?.is_punct("<") {
        return None;
    }
    let mut depth: usize = 0;
    let mut args = Vec::new();
    let mut current = String::new();
    let mut idx = lt_idx;

    while idx < toks.len() {
        let tok = &toks[idx];
        if tok.is_punct("<") {
            if depth > 0 {
                current.push_str(&tok.text);
            }
            depth += 1;
        } else if tok.is_punct(">") {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                let trimmed = current.trim().to_string();
                if trimmed.is_empty() {
                    return None;
                }
                args.push(trimmed);
                return Some((args, idx));
            }
            current.push_str(&tok.text);
        } else if depth == 1 && tok.is_punct(",") {
            let trimmed = current.trim().to_string();
            if trimmed.is_empty() {
                return None;
            }
            args.push(trimmed);
            current.clear();
        } else if depth >= 1 {
            if tok.is_punct(";")
                || tok.is_punct("{")
                || tok.is_punct("}")
                || tok.is_punct("(")
                || tok.is_punct(")")
            {
                return None;
            }
            if !tok.is_trivia() {
                current.push_str(&tok.text);
            } else if !current.is_empty() && !current.ends_with(' ') {
                current.push(' ');
            }
        }
        idx += 1;
    }

    None
}

pub(super) fn ws_extract_module_name(file: &SourceFile, toks: &[WsTok]) -> String {
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
        } else if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        } else if brace_depth == 0 && toks[i].is_ident("module") {
            let mut segs = Vec::new();
            let mut cur = i + 1;
            while let Some(sig) = ws_next_sig(toks, cur) {
                if toks[sig].kind == WsTokKind::Ident && !toks[sig].is_keyword() {
                    segs.push(toks[sig].text.clone());
                    cur = sig + 1;
                    if let Some(after) = ws_next_sig(toks, cur)
                        && toks[after].is_punct(".")
                    {
                        cur = after + 1;
                        continue;
                    }
                    break;
                }
                break;
            }
            if !segs.is_empty() {
                return segs.join(".");
            }
        }
        i += 1;
    }

    // Fallback: file-is-module derivation (`src/ledger.gift` -> `ledger`)
    derive_module_name_from_path(&file.path)
}

#[derive(Debug, Clone)]
pub(super) struct WsUseStmt {
    pub(super) start_byte: usize,
    pub(super) end_byte: usize,
    pub(super) path: Vec<String>,
}

pub(super) fn ws_extract_uses(toks: &[WsTok]) -> Vec<WsUseStmt> {
    let mut uses = Vec::new();
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if brace_depth == 0 && toks[i].is_ident("use") {
            let start_byte = toks[i].start;
            let mut segs = Vec::new();
            let mut cur = i + 1;
            let mut end_byte = toks[i].end;
            while let Some(sig) = ws_next_sig(toks, cur) {
                if toks[sig].kind == WsTokKind::Ident && !toks[sig].is_keyword() {
                    segs.push(toks[sig].text.clone());
                    end_byte = toks[sig].end;
                    cur = sig + 1;
                    if let Some(after) = ws_next_sig(toks, cur) {
                        if toks[after].is_punct(".") {
                            cur = after + 1;
                            continue;
                        }
                        if toks[after].is_punct(";") {
                            end_byte = toks[after].end;
                            cur = after + 1;
                        }
                    }
                    break;
                }
                break;
            }
            if !segs.is_empty() {
                uses.push(WsUseStmt {
                    start_byte,
                    end_byte,
                    path: segs,
                });
                i = cur;
                continue;
            }
        }
        i += 1;
    }

    uses
}
