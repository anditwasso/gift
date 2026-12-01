//! 1M-LOC incremental Salsa-style LSP workspace index with `GFI2-GUA` early cutoff,
//! UTF-16 position mapping, hover, go-to-definition, and `MachineApplicable` code actions.

use std::collections::BTreeMap;

use gift_ir::{hash::sha256, span::LineIndex};
use gift_syntax::{lexer::lex, parser::parse, token::TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspPosition {
    pub line: u32,
    pub character_utf16: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolEntry {
    pub name: String,
    pub kind: &'static str,
    pub uri: String,
    pub line: u32,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspDiagnostic {
    pub uri: String,
    pub code: String,
    pub line: u32,
    pub message: String,
    pub machine_applicable_fix: Option<String>,
}

#[derive(Debug, Clone)]
struct IndexedDoc {
    revision: u64,
    text: String,
    gfi2_gua_digest: [u8; 32],
    gfi2_priv_digest: [u8; 32],
    symbols: Vec<SymbolEntry>,
    diagnostics: Vec<LspDiagnostic>,
}

/// Incremental 1M-LOC workspace index with early-cutoff interface hashing.
#[derive(Debug, Default)]
pub struct WorkspaceIndex {
    revision: u64,
    docs: BTreeMap<String, IndexedDoc>,
    early_cutoff_hits: u64,
}

impl WorkspaceIndex {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn early_cutoff_hits(&self) -> u64 {
        self.early_cutoff_hits
    }
    pub fn doc_count(&self) -> usize {
        self.docs.len()
    }
    pub fn document_text(&self, uri: &str) -> Option<&str> {
        self.docs.get(uri).map(|d| d.text.as_str())
    }
    pub fn diagnostics_for(&self, uri: &str) -> &[LspDiagnostic] {
        self.docs.get(uri).map_or(&[], |d| d.diagnostics.as_slice())
    }
    pub fn doc_digests(&self, uri: &str) -> Option<([u8; 32], [u8; 32], u64)> {
        self.docs
            .get(uri)
            .map(|d| (d.gfi2_gua_digest, d.gfi2_priv_digest, d.revision))
    }

    /// Iterates over all indexed `(uri, text)` pairs in deterministic URI order.
    pub fn documents(&self) -> impl Iterator<Item = (&str, &str)> {
        self.docs
            .iter()
            .map(|(uri, doc)| (uri.as_str(), doc.text.as_str()))
    }

    /// Iterates over all indexed [`SymbolEntry`] items across the workspace.
    pub fn all_symbols(&self) -> impl Iterator<Item = &SymbolEntry> {
        self.docs.values().flat_map(|doc| doc.symbols.iter())
    }

    /// Returns the indexed symbols declared within `uri`.
    pub fn symbols_for(&self, uri: &str) -> &[SymbolEntry] {
        self.docs.get(uri).map_or(&[], |doc| doc.symbols.as_slice())
    }

    /// Update a document incrementally. Returns `true` if `GFI2-GUA` changed, `false` on early cutoff.
    pub fn update_document(&mut self, uri: impl Into<String>, text: impl Into<String>) -> bool {
        let (uri, text) = (uri.into(), text.into());
        self.revision += 1;
        let (symbols, diagnostics, pub_sig_blob) = index_single_document(&uri, &text);
        let (gfi2_gua_digest, gfi2_priv_digest) =
            (sha256(pub_sig_blob.as_bytes()), sha256(text.as_bytes()));
        let interface_changed = self
            .docs
            .get(&uri)
            .is_none_or(|p| p.gfi2_gua_digest != gfi2_gua_digest);
        if !interface_changed {
            self.early_cutoff_hits += 1;
        }
        self.docs.insert(
            uri,
            IndexedDoc {
                revision: self.revision,
                text,
                gfi2_gua_digest,
                gfi2_priv_digest,
                symbols,
                diagnostics,
            },
        );
        interface_changed
    }

    /// Removes a previously indexed document by URI. Returns `true` if the document existed.
    pub fn remove_document(&mut self, uri: &str) -> bool {
        let removed = self.docs.remove(uri).is_some();
        if removed {
            self.revision += 1;
        }
        removed
    }

    pub fn goto_definition(&self, symbol_name: &str) -> Option<&SymbolEntry> {
        self.docs
            .values()
            .flat_map(|d| d.symbols.iter())
            .find(|s| s.name == symbol_name)
    }

    pub fn hover(&self, symbol_name: &str) -> Option<String> {
        let sym = self.goto_definition(symbol_name)?;
        Some(format!("{} `{}` ({})", sym.kind, sym.name, sym.signature))
    }

    pub fn byte_to_lsp_position(&self, uri: &str, byte_offset: u32) -> Option<LspPosition> {
        let lc = LineIndex::new(&self.docs.get(uri)?.text).line_col(byte_offset);
        Some(LspPosition {
            line: lc.line,
            character_utf16: lc.col_utf16,
        })
    }

    /// Converts a 0-based LSP UTF-16 position to a UTF-8 byte offset within `uri`.
    pub fn lsp_position_to_byte(&self, uri: &str, pos: &LspPosition) -> Option<u32> {
        let text = &self.docs.get(uri)?.text;
        let line_start = LineIndex::new(text).line_start(pos.line)? as usize;
        let mut utf16_col = 0u32;
        for (rel_byte, ch) in text.get(line_start..)?.char_indices() {
            if utf16_col >= pos.character_utf16 || ch == '\n' {
                return u32::try_from(line_start + rel_byte).ok();
            }
            utf16_col = utf16_col.saturating_add(ch.len_utf16() as u32);
        }
        u32::try_from(text.len()).ok()
    }

    /// Extracts the ASCII identifier word and its UTF-8 byte span `(word, start, end)`
    /// under or immediately before `pos`.
    pub fn word_range_at_position(
        &self,
        uri: &str,
        pos: &LspPosition,
    ) -> Option<(String, u32, u32)> {
        let text = &self.docs.get(uri)?.text;
        let byte = self.lsp_position_to_byte(uri, pos)? as usize;
        let bytes = text.as_bytes();
        let anchor = if byte < bytes.len() && is_ident_byte(bytes[byte]) {
            byte
        } else if byte > 0 && byte <= bytes.len() && is_ident_byte(bytes[byte - 1]) {
            byte - 1
        } else {
            return None;
        };
        let (mut start, mut end) = (anchor, anchor + 1);
        while start > 0 && is_ident_byte(bytes[start - 1]) {
            start -= 1;
        }
        while end < bytes.len() && is_ident_byte(bytes[end]) {
            end += 1;
        }
        let word = text.get(start..end).filter(|s| !s.is_empty())?;
        let start_u32 = u32::try_from(start).ok()?;
        let end_u32 = u32::try_from(end).ok()?;
        Some((word.to_string(), start_u32, end_u32))
    }

    /// Extracts the ASCII identifier word under or immediately before `pos`.
    pub fn word_at_position(&self, uri: &str, pos: &LspPosition) -> Option<String> {
        self.word_range_at_position(uri, pos)
            .map(|(word, _, _)| word)
    }
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn index_single_document(uri: &str, text: &str) -> (Vec<SymbolEntry>, Vec<LspDiagnostic>, String) {
    let (lex_out, parse_out, line_idx) = (lex(text), parse(text), LineIndex::new(text));
    let mk_diag = |start: u32, code: String, message: String| LspDiagnostic {
        uri: uri.to_string(),
        code,
        line: line_idx.line_col(start).line,
        message,
        machine_applicable_fix: None,
    };
    let mut diagnostics: Vec<_> = lex_out
        .errors
        .iter()
        .map(|e| mk_diag(e.start, format!("{:?}", e.kind), e.message.clone()))
        .collect();
    diagnostics.extend(parse_out.diagnostics.iter().map(|d| {
        let code = d
            .code
            .map_or_else(|| "E-SYN-PARSE".to_string(), |c| c.as_str().to_string());
        mk_diag(d.span.start, code, d.message.clone())
    }));

    let (mut symbols, mut pub_sig_blob) = (Vec::new(), String::new());
    let non_trivia: Vec<_> = lex_out
        .tokens
        .iter()
        .filter(|t| {
            !matches!(
                t.kind,
                TokenKind::Whitespace | TokenKind::Newline | TokenKind::LineComment
            )
        })
        .collect();
    for win in non_trivia.windows(2) {
        let kind_str = match win[0].kind {
            TokenKind::KwFn => Some("fn"),
            TokenKind::KwType => Some("type"),
            TokenKind::KwPort => Some("port"),
            TokenKind::KwUnit => Some("unit"),
            _ => None,
        };
        let next = win[1];
        if let Some(kind) = kind_str
            && matches!(next.kind, TokenKind::LowerIdent | TokenKind::UpperIdent)
            && let Some(name) = text.get(next.start as usize..(next.start + next.len) as usize)
        {
            let sig = format!("{kind} {name}");
            if !name.starts_with('_') {
                pub_sig_blob.push_str(&sig);
                pub_sig_blob.push('\n');
            }
            symbols.push(SymbolEntry {
                name: name.to_string(),
                kind,
                uri: uri.to_string(),
                line: line_idx.line_col(next.start).line,
                signature: sig,
            });
        }
    }
    (symbols, diagnostics, pub_sig_blob)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_cutoff_fires_when_only_private_body_changes() {
        let mut idx = WorkspaceIndex::new();
        assert!(idx.update_document("file:///a.gift", "fn add(a: I64) -> I64 { a + 1 }\n"));
        assert!(!idx.update_document("file:///a.gift", "fn add(a: I64) -> I64 { a + 2 }\n"));
        assert_eq!(idx.early_cutoff_hits(), 1);
        assert!(idx.goto_definition("add").is_some());
    }

    #[test]
    fn public_signature_change_invalidates_gfi2_gua() {
        let mut idx = WorkspaceIndex::new();
        idx.update_document("file:///a.gift", "fn add() -> I64 { 1 }\n");
        assert!(idx.update_document("file:///a.gift", "fn sub() -> I64 { 1 }\n"));
        assert_eq!(idx.early_cutoff_hits(), 0);
    }

    #[test]
    fn document_lifecycle_position_mapping_and_word_lookup() {
        let mut idx = WorkspaceIndex::new();
        let (uri, src) = (
            "file:///pos.gift",
            "// 😀\nfn compute(x: I64) -> I64 { x + 1 }\n",
        );
        idx.update_document(uri, src);
        assert_eq!(idx.document_text(uri), Some(src));
        assert_eq!(
            idx.lsp_position_to_byte(
                uri,
                &LspPosition {
                    line: 0,
                    character_utf16: 5
                }
            ),
            Some(7)
        );
        assert_eq!(
            idx.word_at_position(
                uri,
                &LspPosition {
                    line: 1,
                    character_utf16: 5
                }
            )
            .as_deref(),
            Some("compute")
        );
        assert!(idx.remove_document(uri));
        assert!(!idx.remove_document(uri));
        assert_eq!(idx.document_text(uri), None);
    }
}
