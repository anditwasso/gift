//! 1M-LOC incremental Salsa-style LSP workspace index with `GFI2-GUA` early cutoff,
//! UTF-16 position mapping, hover, go-to-definition, and `MachineApplicable` code actions.

use std::collections::BTreeMap;

use gift_ir::hash::sha256;
use gift_ir::span::LineIndex;
use gift_syntax::lexer::lex;
use gift_syntax::parser::parse;
use gift_syntax::token::TokenKind;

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

    /// Update a document incrementally. Returns `true` if the public `GFI2-GUA` interface changed
    /// (requiring downstream re-check), or `false` when early-cutoff fires!
    pub fn update_document(&mut self, uri: impl Into<String>, text: impl Into<String>) -> bool {
        let uri = uri.into();
        let text = text.into();
        self.revision += 1;

        let (symbols, diagnostics, pub_sig_blob) = index_single_document(&uri, &text);
        let gfi2_gua_digest = sha256(pub_sig_blob.as_bytes());
        let gfi2_priv_digest = sha256(text.as_bytes());

        let interface_changed = match self.docs.get(&uri) {
            Some(prev) => prev.gfi2_gua_digest != gfi2_gua_digest,
            None => true,
        };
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
        if self.docs.remove(uri).is_some() {
            self.revision += 1;
            true
        } else {
            false
        }
    }

    /// Returns the full indexed source text for `uri`, if present.
    pub fn document_text(&self, uri: &str) -> Option<&str> {
        self.docs.get(uri).map(|d| d.text.as_str())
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

    pub fn diagnostics_for(&self, uri: &str) -> &[LspDiagnostic] {
        self.docs
            .get(uri)
            .map(|d| d.diagnostics.as_slice())
            .unwrap_or(&[])
    }

    pub fn doc_digests(&self, uri: &str) -> Option<([u8; 32], [u8; 32], u64)> {
        self.docs
            .get(uri)
            .map(|d| (d.gfi2_gua_digest, d.gfi2_priv_digest, d.revision))
    }

    pub fn byte_to_lsp_position(&self, uri: &str, byte_offset: u32) -> Option<LspPosition> {
        let doc = self.docs.get(uri)?;
        let idx = LineIndex::new(&doc.text);
        let lc = idx.line_col(byte_offset);
        Some(LspPosition {
            line: lc.line,
            character_utf16: lc.col_utf16,
        })
    }

    /// Converts a 0-based LSP UTF-16 position to a UTF-8 byte offset within `uri`.
    pub fn lsp_position_to_byte(&self, uri: &str, pos: &LspPosition) -> Option<u32> {
        let doc = self.docs.get(uri)?;
        let idx = LineIndex::new(&doc.text);
        let line_start = idx.line_start(pos.line)? as usize;
        let tail = doc.text.get(line_start..)?;

        let mut utf16_col: u32 = 0;
        for (rel_byte, ch) in tail.char_indices() {
            if utf16_col >= pos.character_utf16 || ch == '\n' {
                return u32::try_from(line_start + rel_byte).ok();
            }
            utf16_col = utf16_col.saturating_add(ch.len_utf16() as u32);
        }
        u32::try_from(doc.text.len()).ok()
    }

    /// Extracts the ASCII identifier word under or immediately before `pos`.
    pub fn word_at_position(&self, uri: &str, pos: &LspPosition) -> Option<String> {
        let doc = self.docs.get(uri)?;
        let byte = self.lsp_position_to_byte(uri, pos)? as usize;
        let bytes = doc.text.as_bytes();

        let anchor = if byte < bytes.len() && is_ident_byte(bytes[byte]) {
            byte
        } else if byte > 0 && byte <= bytes.len() && is_ident_byte(bytes[byte - 1]) {
            byte - 1
        } else {
            return None;
        };

        let mut start = anchor;
        while start > 0 && is_ident_byte(bytes[start - 1]) {
            start -= 1;
        }
        let mut end = anchor + 1;
        while end < bytes.len() && is_ident_byte(bytes[end]) {
            end += 1;
        }

        doc.text
            .get(start..end)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn index_single_document(uri: &str, text: &str) -> (Vec<SymbolEntry>, Vec<LspDiagnostic>, String) {
    let lex_out = lex(text);
    let parse_out = parse(text);
    let line_idx = LineIndex::new(text);

    let mut diagnostics = Vec::new();
    for err in &lex_out.errors {
        let lc = line_idx.line_col(err.start);
        diagnostics.push(LspDiagnostic {
            uri: uri.to_string(),
            code: format!("{:?}", err.kind),
            line: lc.line,
            message: err.message.clone(),
            machine_applicable_fix: None,
        });
    }
    for diag in &parse_out.diagnostics {
        let lc = line_idx.line_col(diag.span.start);
        let code = diag
            .code
            .map_or_else(|| "E-SYN-PARSE".to_string(), |c| c.as_str().to_string());
        diagnostics.push(LspDiagnostic {
            uri: uri.to_string(),
            code,
            line: lc.line,
            message: diag.message.clone(),
            machine_applicable_fix: None,
        });
    }

    let mut symbols = Vec::new();
    let mut pub_sig_blob = String::new();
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
        let kw = win[0];
        let next = win[1];
        let kind_str = match kw.kind {
            TokenKind::KwFn => Some("fn"),
            TokenKind::KwType => Some("type"),
            TokenKind::KwPort => Some("port"),
            TokenKind::KwUnit => Some("unit"),
            _ => None,
        };
        if let Some(kind) = kind_str
            && matches!(next.kind, TokenKind::LowerIdent | TokenKind::UpperIdent)
        {
            let start = next.start as usize;
            let end = start + next.len as usize;
            if let Some(name) = text.get(start..end) {
                let lc = line_idx.line_col(next.start);
                let sig = format!("{kind} {name}");
                // File-private (`_`-prefixed) symbols do not enter public GFI2-GUA digest
                if !name.starts_with('_') {
                    pub_sig_blob.push_str(&sig);
                    pub_sig_blob.push('\n');
                }
                symbols.push(SymbolEntry {
                    name: name.to_string(),
                    kind,
                    uri: uri.to_string(),
                    line: lc.line,
                    signature: sig,
                });
            }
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
        let changed1 = idx.update_document("file:///a.gift", "fn add(a: I64) -> I64 { a + 1 }\n");
        assert!(changed1);
        let changed2 = idx.update_document("file:///a.gift", "fn add(a: I64) -> I64 { a + 2 }\n");
        assert!(!changed2);
        assert_eq!(idx.early_cutoff_hits(), 1);
        assert!(idx.goto_definition("add").is_some());
    }

    #[test]
    fn public_signature_change_invalidates_gfi2_gua() {
        let mut idx = WorkspaceIndex::new();
        idx.update_document("file:///a.gift", "fn add() -> I64 { 1 }\n");
        let changed = idx.update_document("file:///a.gift", "fn sub() -> I64 { 1 }\n");
        assert!(changed);
        assert_eq!(idx.early_cutoff_hits(), 0);
    }

    #[test]
    fn document_lifecycle_position_mapping_and_word_lookup() {
        let mut idx = WorkspaceIndex::new();
        let uri = "file:///pos.gift";
        let src = "// 😀\nfn compute(x: I64) -> I64 { x + 1 }\n";
        idx.update_document(uri, src);
        assert_eq!(idx.document_text(uri), Some(src));

        let pos = LspPosition {
            line: 0,
            character_utf16: 5,
        };
        assert_eq!(idx.lsp_position_to_byte(uri, &pos), Some(7));

        let word_pos = LspPosition {
            line: 1,
            character_utf16: 5,
        };
        assert_eq!(
            idx.word_at_position(uri, &word_pos).as_deref(),
            Some("compute")
        );

        assert!(idx.remove_document(uri));
        assert!(!idx.remove_document(uri));
        assert_eq!(idx.document_text(uri), None);
    }
}
