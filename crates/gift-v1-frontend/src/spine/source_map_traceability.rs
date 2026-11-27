// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Bidirectional Engineering Diagram <-> Source (`GFTSPAN1`) <-> Proof (`GFC1`)
//! Traceability & Impact-Radius Analysis.
//!
//! Pure `std`, zero-`unsafe`, deterministic (`BTreeMap`/`BTreeSet`) implementation
//! compatible with Rust 2024. Extracts exact byte, 1-based line, and 1-based column
//! anchors for every `module`, `fn`, `design`, `state`, `on`, and `spec` declaration
//! across Gift source files, binds them to engineering diagram nodes and Wall 2
//! `GFC1` proof step identifiers, and computes surgical impact radii when a source
//! line is edited.

use std::collections::{BTreeMap, BTreeSet};

/// Canonical source-map wire format identifier (`GFTSPAN1`).
pub const GFTSPAN1_FORMAT_TAG: &str = "GFTSPAN1";

/// Canonical Wall 2 proof certificate wire format identifier (`GFC1`).
pub const GFC1_FORMAT_TAG: &str = "GFC1";

/// Exact source-code location anchor for a Gift declaration (`GFTSPAN1` coordinates).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceAnchor {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// Bidirectional traceability record linking an engineering diagram node,
/// a Gift source declaration anchor (`GFTSPAN1`), and an optional Wall 2 proof
/// step identifier (`GFC1`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TraceEntry {
    pub diagram_id: String,
    pub node_id: String,
    pub symbol: String,
    pub anchor: SourceAnchor,
    pub proof_step_id: Option<String>,
}

/// Deterministic index supporting bidirectional Diagram <-> Source <-> Proof lookups
/// and line-level impact-radius analysis.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TraceabilityIndex {
    pub entries: Vec<TraceEntry>,
}

/// Recognized Gift declaration kinds tracked by the traceability scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclKind {
    Module,
    Fn,
    Design,
    State,
    On,
    Spec,
}

impl DeclKind {
    fn from_keyword(word: &str) -> Option<Self> {
        match word {
            "module" => Some(Self::Module),
            "fn" => Some(Self::Fn),
            "design" => Some(Self::Design),
            "state" => Some(Self::State),
            "on" => Some(Self::On),
            "spec" => Some(Self::Spec),
            _ => None,
        }
    }

    fn creates_lexical_scope(self) -> bool {
        matches!(self, Self::Module | Self::Design | Self::State)
    }
}

/// Active lexical scope pushed onto the scanner stack for symbol qualification.
#[derive(Debug, Clone)]
struct LexicalScope {
    name: String,
    end_byte: usize,
    is_file_module: bool,
}

/// Raw parsed declaration before expansion into diagram/proof trace entries.
#[derive(Debug, Clone)]
struct ParsedDecl {
    kind: DeclKind,
    symbol: String,
    anchor: SourceAnchor,
}

/// Token kinds needed to scan Gift declarations accurately while skipping
/// comments, strings, character literals, and member accesses.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    Punct(u8),
    DoubleColon,
    Newline,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    start_byte: usize,
    end_byte: usize,
    line: usize,
    col: usize,
}

impl TraceabilityIndex {
    /// Scans all provided Gift source files and builds a deterministic bidirectional
    /// traceability index binding every `module`, `fn`, `design`, `state`, `on`, and
    /// `spec` declaration to its engineering diagram nodes and Wall 2 `GFC1` proof steps.
    pub fn build_from_sources(files: &BTreeMap<String, String>) -> TraceabilityIndex {
        let mut entries = Vec::new();
        let mut seen_nodes: BTreeMap<(String, String), usize> = BTreeMap::new();

        for (file_path, source) in files {
            let decls = extract_declarations(file_path, source);
            for decl in decls {
                emit_entries_for_decl(&decl, &mut seen_nodes, &mut entries);
            }
        }

        TraceabilityIndex { entries }
    }

    /// Looks up the exact traceability record for a `(diagram_id, node_id)` pair.
    pub fn lookup_by_node(&self, diagram_id: &str, node_id: &str) -> Option<&TraceEntry> {
        self.entries
            .iter()
            .find(|entry| entry.diagram_id == diagram_id && entry.node_id == node_id)
    }

    /// Looks up all traceability entries bound to a given qualified symbol name.
    pub fn lookup_by_symbol(&self, symbol: &str) -> Vec<&TraceEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.symbol == symbol)
            .collect()
    }

    /// Looks up all traceability entries bound to a given Wall 2 `GFC1` proof step ID.
    pub fn lookup_by_proof_step(&self, proof_step_id: &str) -> Vec<&TraceEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.proof_step_id.as_deref() == Some(proof_step_id))
            .collect()
    }

    /// Computes the exact sorted set of affected diagram IDs and Wall 2 `GFC1` proof step IDs
    /// when `file:edited_line` (1-based line number) is modified.
    ///
    /// An entry in `file` is affected if:
    /// 1. Its declaration starts on `edited_line`, OR
    /// 2. Its declaration span encloses `edited_line` (i.e., `entry.anchor.line < edited_line`,
    ///    no disjoint later entry in the same file has already started at or before `edited_line`,
    ///    and either a nested child entry exists at/after `edited_line` or `edited_line` lies within
    ///    the entry's byte-bounded line extent).
    pub fn impact_radius(&self, file: &str, edited_line: usize) -> BTreeSet<String> {
        let mut impacted = BTreeSet::new();
        if edited_line == 0 {
            return impacted;
        }

        let file_entries: Vec<&TraceEntry> = self
            .entries
            .iter()
            .filter(|entry| entry.anchor.file == file)
            .collect();

        if file_entries.is_empty() {
            return impacted;
        }

        for entry in &file_entries {
            if anchor_covers_line(&entry.anchor, edited_line, &file_entries) {
                impacted.insert(entry.diagram_id.clone());
                if let Some(proof_id) = &entry.proof_step_id {
                    impacted.insert(proof_id.clone());
                }
            }
        }

        impacted
    }

    /// Serializes the traceability index to deterministic, RFC 8259 compliant JSON
    /// without external dependencies.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str("  \"source_map_format\": ");
        push_json_string(&mut out, GFTSPAN1_FORMAT_TAG);
        out.push_str(",\n");
        out.push_str("  \"proof_format\": ");
        push_json_string(&mut out, GFC1_FORMAT_TAG);
        out.push_str(",\n");
        out.push_str("  \"entry_count\": ");
        out.push_str(&self.entries.len().to_string());
        out.push_str(",\n");
        out.push_str("  \"entries\": [");

        if !self.entries.is_empty() {
            out.push('\n');
            for (idx, entry) in self.entries.iter().enumerate() {
                out.push_str("    {\n");
                out.push_str("      \"diagram_id\": ");
                push_json_string(&mut out, &entry.diagram_id);
                out.push_str(",\n");
                out.push_str("      \"node_id\": ");
                push_json_string(&mut out, &entry.node_id);
                out.push_str(",\n");
                out.push_str("      \"symbol\": ");
                push_json_string(&mut out, &entry.symbol);
                out.push_str(",\n");
                out.push_str("      \"anchor\": {\n");
                out.push_str("        \"file\": ");
                push_json_string(&mut out, &entry.anchor.file);
                out.push_str(",\n");
                out.push_str("        \"line\": ");
                out.push_str(&entry.anchor.line.to_string());
                out.push_str(",\n");
                out.push_str("        \"col\": ");
                out.push_str(&entry.anchor.col.to_string());
                out.push_str(",\n");
                out.push_str("        \"start_byte\": ");
                out.push_str(&entry.anchor.start_byte.to_string());
                out.push_str(",\n");
                out.push_str("        \"end_byte\": ");
                out.push_str(&entry.anchor.end_byte.to_string());
                out.push('\n');
                out.push_str("      },\n");
                out.push_str("      \"proof_step_id\": ");
                match &entry.proof_step_id {
                    Some(proof_id) => push_json_string(&mut out, proof_id),
                    None => out.push_str("null"),
                }
                out.push('\n');
                out.push_str("    }");
                if idx + 1 < self.entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str("  ]");
        } else {
            out.push(']');
        }

        out.push('\n');
        out.push('}');
        out
    }
}

/// Determines whether `anchor` covers `edited_line` within `file_entries`.
fn anchor_covers_line(
    anchor: &SourceAnchor,
    edited_line: usize,
    file_entries: &[&TraceEntry],
) -> bool {
    if anchor.line == edited_line {
        return true;
    }
    if edited_line < anchor.line {
        return false;
    }

    // If any disjoint declaration in the same file begins after this anchor ends
    // and starts at or before `edited_line`, then this anchor has already closed.
    let closed_before_edit = file_entries.iter().any(|other| {
        other.anchor.start_byte >= anchor.end_byte && other.anchor.line <= edited_line
    });
    if closed_before_edit {
        return false;
    }

    // If a lexically nested child entry starts at or after `edited_line`,
    // this anchor strictly encloses `edited_line`.
    let has_child_at_or_after = file_entries.iter().any(|other| {
        other.anchor.start_byte > anchor.start_byte
            && other.anchor.end_byte <= anchor.end_byte
            && other.anchor.line >= edited_line
    });
    if has_child_at_or_after {
        return true;
    }

    // Otherwise, bound the maximum line extent by the byte length of the span.
    let span_bytes = anchor.end_byte.saturating_sub(anchor.start_byte);
    if span_bytes == 0 {
        return false;
    }

    let max_end_line = anchor.line.saturating_add(span_bytes);
    edited_line <= max_end_line
}

/// Expands a parsed Gift declaration into its canonical engineering diagram and
/// Wall 2 `GFC1` proof trace entries.
fn emit_entries_for_decl(
    decl: &ParsedDecl,
    seen_nodes: &mut BTreeMap<(String, String), usize>,
    out: &mut Vec<TraceEntry>,
) {
    let bindings: Vec<(&str, String, Option<String>)> = match decl.kind {
        DeclKind::Module => vec![
            ("arch_module_dag", format!("mod::{}", decl.symbol), None),
            (
                "arch_c4_container",
                format!("c4::mod::{}", decl.symbol),
                None,
            ),
        ],
        DeclKind::Fn => {
            let proof = Some(format!("{}::fn::{}::vc_01", GFC1_FORMAT_TAG, decl.symbol));
            vec![
                (
                    "behavior_cfg",
                    format!("cfg::fn::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "enterprise_call_graph",
                    format!("call::fn::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "data_wall2_proof_dag",
                    format!("proof::fn::{}", decl.symbol),
                    proof,
                ),
            ]
        }
        DeclKind::Design => {
            let proof = Some(format!(
                "{}::design::{}::inv_01",
                GFC1_FORMAT_TAG, decl.symbol
            ));
            vec![
                (
                    "arch_domain_class",
                    format!("class::design::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "behavior_uml_state_machine",
                    format!("sm::design::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "data_wall2_proof_dag",
                    format!("proof::design::{}", decl.symbol),
                    proof,
                ),
            ]
        }
        DeclKind::State => {
            let proof = Some(format!(
                "{}::state::{}::typestate_01",
                GFC1_FORMAT_TAG, decl.symbol
            ));
            vec![
                (
                    "behavior_uml_state_machine",
                    format!("sm::state::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "behavior_petri_net",
                    format!("pn::place::{}", decl.symbol),
                    proof,
                ),
            ]
        }
        DeclKind::On => {
            let proof = Some(format!("{}::on::{}::step_01", GFC1_FORMAT_TAG, decl.symbol));
            vec![
                (
                    "behavior_uml_state_machine",
                    format!("sm::transition::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "behavior_sequence",
                    format!("seq::on::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "behavior_saga_recovery",
                    format!("saga::on::{}", decl.symbol),
                    proof,
                ),
            ]
        }
        DeclKind::Spec => {
            let proof = Some(format!(
                "{}::spec::{}::axiom_01",
                GFC1_FORMAT_TAG, decl.symbol
            ));
            vec![
                (
                    "data_wall2_proof_dag",
                    format!("proof::spec::{}", decl.symbol),
                    proof.clone(),
                ),
                (
                    "data_ifc_stride",
                    format!("sec::spec::{}", decl.symbol),
                    proof,
                ),
            ]
        }
    };

    for (diagram_id, base_node_id, proof_step_id) in bindings {
        let key = (diagram_id.to_string(), base_node_id.clone());
        let count = seen_nodes.entry(key).or_insert(0);
        *count += 1;
        let node_id = if *count == 1 {
            base_node_id
        } else {
            format!("{}#{}", base_node_id, *count)
        };

        out.push(TraceEntry {
            diagram_id: diagram_id.to_string(),
            node_id,
            symbol: decl.symbol.clone(),
            anchor: decl.anchor.clone(),
            proof_step_id,
        });
    }
}

/// Extracts all `module`, `fn`, `design`, `state`, `on`, and `spec` declarations
/// with exact byte, line, and column anchors from a single Gift source file.
fn extract_declarations(file_path: &str, source: &str) -> Vec<ParsedDecl> {
    let tokens = tokenize(source);
    let mut decls = Vec::new();
    let mut scopes: Vec<LexicalScope> = Vec::new();

    let mut idx = 0;
    while idx < tokens.len() {
        let tok = &tokens[idx];

        // Pop any braced scopes that ended at or before the current token.
        while let Some(top) = scopes.last() {
            if !top.is_file_module && top.end_byte <= tok.start_byte {
                scopes.pop();
            } else {
                break;
            }
        }

        let Some(kind) = (match &tok.kind {
            TokenKind::Ident(word) => DeclKind::from_keyword(word),
            _ => None,
        }) else {
            idx += 1;
            continue;
        };

        // Skip member accesses (`foo.state`, `bus.on(...)`) and path segments (`a::state`).
        if is_member_or_path_continuation(&tokens, idx) {
            idx += 1;
            continue;
        }

        // Determine the declaration name and the token index where scanning for
        // the declaration's terminating delimiter should begin.
        let (raw_name, scan_start_idx) = match extract_decl_name(&tokens, idx, kind) {
            Some(pair) => pair,
            None => {
                idx += 1;
                continue;
            }
        };

        let (end_byte, has_brace_body) = find_decl_end_byte(&tokens, scan_start_idx, tok.end_byte);

        // File-level `module foo;` replaces any prior file-level module prefix.
        if kind == DeclKind::Module && !has_brace_body {
            scopes.retain(|s| !s.is_file_module);
        }

        let qualified_symbol = qualify_symbol(&scopes, &raw_name);

        decls.push(ParsedDecl {
            kind,
            symbol: qualified_symbol,
            anchor: SourceAnchor {
                file: file_path.to_string(),
                line: tok.line,
                col: tok.col,
                start_byte: tok.start_byte,
                end_byte,
            },
        });

        if kind == DeclKind::Module && !has_brace_body {
            scopes.push(LexicalScope {
                name: raw_name,
                end_byte: source.len(),
                is_file_module: true,
            });
        } else if kind.creates_lexical_scope() && has_brace_body {
            scopes.push(LexicalScope {
                name: raw_name,
                end_byte,
                is_file_module: false,
            });
        }

        idx += 1;
    }

    decls
}

/// Checks if the token immediately preceding `idx` (ignoring newlines) is `.` or `::`.
fn is_member_or_path_continuation(tokens: &[Token], idx: usize) -> bool {
    let mut prev = idx;
    while prev > 0 {
        prev -= 1;
        match tokens[prev].kind {
            TokenKind::Newline => continue,
            TokenKind::Punct(b'.') | TokenKind::DoubleColon => return true,
            _ => return false,
        }
    }
    false
}

/// Extracts the identifier name of a declaration starting at `kw_idx`.
/// Returns `Some((name, next_scan_idx))` or `None` if this keyword occurrence
/// is not a valid declaration (for example, a `fn(i32) -> i32` function-pointer type).
fn extract_decl_name(tokens: &[Token], kw_idx: usize, kind: DeclKind) -> Option<(String, usize)> {
    let mut next_idx = kw_idx + 1;
    while next_idx < tokens.len() && matches!(tokens[next_idx].kind, TokenKind::Newline) {
        next_idx += 1;
    }

    if next_idx >= tokens.len() {
        return None;
    }

    match &tokens[next_idx].kind {
        TokenKind::Ident(name) => Some((name.clone(), next_idx + 1)),
        TokenKind::Punct(b'{') if kind == DeclKind::Spec => {
            // Anonymous `spec { ... }` block anchored by its line number.
            let anon = format!("spec@L{}", tokens[kw_idx].line);
            Some((anon, next_idx))
        }
        _ => None,
    }
}

/// Scans forward from `scan_start_idx` to locate the exact `end_byte` of a declaration.
/// Returns `(end_byte, has_brace_body)`.
fn find_decl_end_byte(tokens: &[Token], scan_start_idx: usize, fallback_end: usize) -> (usize, bool) {
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut last_content_end = if scan_start_idx > 0 && scan_start_idx <= tokens.len() {
        tokens[scan_start_idx - 1].end_byte
    } else {
        fallback_end
    };

    let mut idx = scan_start_idx;
    while idx < tokens.len() {
        let tok = &tokens[idx];
        match tok.kind {
            TokenKind::Punct(b'(') => {
                paren_depth += 1;
                last_content_end = tok.end_byte;
            }
            TokenKind::Punct(b')') => {
                paren_depth = paren_depth.saturating_sub(1);
                last_content_end = tok.end_byte;
            }
            TokenKind::Punct(b'[') => {
                bracket_depth += 1;
                last_content_end = tok.end_byte;
            }
            TokenKind::Punct(b']') => {
                bracket_depth = bracket_depth.saturating_sub(1);
                last_content_end = tok.end_byte;
            }
            TokenKind::Punct(b'{') if paren_depth == 0 && bracket_depth == 0 => {
                let end = find_matching_closing_brace(tokens, idx);
                return (end, true);
            }
            TokenKind::Punct(b';') if paren_depth == 0 && bracket_depth == 0 => {
                return (tok.end_byte, false);
            }
            TokenKind::Punct(b',') if paren_depth == 0 && bracket_depth == 0 => {
                return (tok.end_byte, false);
            }
            TokenKind::Punct(b'}') if paren_depth == 0 && bracket_depth == 0 => {
                return (last_content_end, false);
            }
            TokenKind::Newline if paren_depth == 0 && bracket_depth == 0 => {
                // Allow a `{` on the next non-newline token (Allman brace style).
                let mut lookahead = idx + 1;
                while lookahead < tokens.len()
                    && matches!(tokens[lookahead].kind, TokenKind::Newline)
                {
                    lookahead += 1;
                }
                if lookahead < tokens.len() && matches!(tokens[lookahead].kind, TokenKind::Punct(b'{')) {
                    let end = find_matching_closing_brace(tokens, lookahead);
                    return (end, true);
                }
                return (last_content_end, false);
            }
            TokenKind::Newline => {}
            _ => {
                last_content_end = tok.end_byte;
            }
        }
        idx += 1;
    }

    (last_content_end, false)
}

/// Given the index of an opening `{` token, returns the `end_byte` of its matching `}`.
fn find_matching_closing_brace(tokens: &[Token], open_idx: usize) -> usize {
    let mut depth: usize = 0;
    let mut idx = open_idx;
    while idx < tokens.len() {
        match tokens[idx].kind {
            TokenKind::Punct(b'{') => depth += 1,
            TokenKind::Punct(b'}') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return tokens[idx].end_byte;
                }
            }
            _ => {}
        }
        idx += 1;
    }
    tokens.last().map_or(0, |t| t.end_byte)
}

/// Joins active lexical scope names with `raw_name` using `::`.
fn qualify_symbol(scopes: &[LexicalScope], raw_name: &str) -> String {
    if scopes.is_empty() {
        return raw_name.to_string();
    }
    let mut out = String::new();
    for scope in scopes {
        if !out.is_empty() {
            out.push_str("::");
        }
        out.push_str(&scope.name);
    }
    out.push_str("::");
    out.push_str(raw_name);
    out
}

/// Lexes Gift source into tokens with exact byte offsets, 1-based line numbers,
/// and 1-based Unicode scalar column numbers, skipping comments and literals.
fn tokenize(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut pos: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;

    while pos < len {
        let b = bytes[pos];

        // Newline handling (`\r\n` or `\n`).
        if b == b'\n' {
            tokens.push(Token {
                kind: TokenKind::Newline,
                start_byte: pos,
                end_byte: pos + 1,
                line,
                col,
            });
            pos += 1;
            line += 1;
            col = 1;
            continue;
        }
        if b == b'\r' {
            let start = pos;
            let start_col = col;
            pos += 1;
            if pos < len && bytes[pos] == b'\n' {
                pos += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Newline,
                start_byte: start,
                end_byte: pos,
                line,
                col: start_col,
            });
            line += 1;
            col = 1;
            continue;
        }

        // Horizontal whitespace.
        if b == b' ' || b == b'\t' {
            pos += 1;
            col += 1;
            continue;
        }

        // Line comment `// ...`
        if b == b'/' && pos + 1 < len && bytes[pos + 1] == b'/' {
            pos += 2;
            col += 2;
            while pos < len && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
                let ch_len = utf8_char_len(bytes[pos]);
                pos = (pos + ch_len).min(len);
                col += 1;
            }
            continue;
        }

        // Nested block comment `/* ... */`
        if b == b'/' && pos + 1 < len && bytes[pos + 1] == b'*' {
            let mut depth: usize = 1;
            pos += 2;
            col += 2;
            while pos < len && depth > 0 {
                if bytes[pos] == b'/' && pos + 1 < len && bytes[pos + 1] == b'*' {
                    depth += 1;
                    pos += 2;
                    col += 2;
                } else if bytes[pos] == b'*' && pos + 1 < len && bytes[pos + 1] == b'/' {
                    depth -= 1;
                    pos += 2;
                    col += 2;
                } else if bytes[pos] == b'\n' {
                    pos += 1;
                    line += 1;
                    col = 1;
                } else if bytes[pos] == b'\r' {
                    pos += 1;
                    if pos < len && bytes[pos] == b'\n' {
                        pos += 1;
                    }
                    line += 1;
                    col = 1;
                } else {
                    let ch_len = utf8_char_len(bytes[pos]);
                    pos = (pos + ch_len).min(len);
                    col += 1;
                }
            }
            continue;
        }

        // String literal `"..."`
        if b == b'"' {
            pos += 1;
            col += 1;
            while pos < len {
                if bytes[pos] == b'\\' && pos + 1 < len {
                    let esc_len = utf8_char_len(bytes[pos + 1]);
                    pos = (pos + 1 + esc_len).min(len);
                    col += 2;
                } else if bytes[pos] == b'"' {
                    pos += 1;
                    col += 1;
                    break;
                } else if bytes[pos] == b'\n' {
                    pos += 1;
                    line += 1;
                    col = 1;
                } else {
                    let ch_len = utf8_char_len(bytes[pos]);
                    pos = (pos + ch_len).min(len);
                    col += 1;
                }
            }
            continue;
        }

        // Character literal `'x'` or `'\n'` (avoid consuming lifetimes like `'a`).
        if b == b'\'' {
            if let Some((next_pos, cols_advanced)) = try_skip_char_literal(bytes, pos) {
                pos = next_pos;
                col += cols_advanced;
                continue;
            }
            pos += 1;
            col += 1;
            continue;
        }

        // Path separator `::`
        if b == b':' && pos + 1 < len && bytes[pos + 1] == b':' {
            tokens.push(Token {
                kind: TokenKind::DoubleColon,
                start_byte: pos,
                end_byte: pos + 2,
                line,
                col,
            });
            pos += 2;
            col += 2;
            continue;
        }

        // Identifiers (`[A-Za-z_][A-Za-z0-9_]*`).
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = pos;
            let start_col = col;
            pos += 1;
            col += 1;
            while pos < len && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                pos += 1;
                col += 1;
            }
            let word = source[start..pos].to_string();
            tokens.push(Token {
                kind: TokenKind::Ident(word),
                start_byte: start,
                end_byte: pos,
                line,
                col: start_col,
            });
            continue;
        }

        // Significant single-byte punctuation.
        if matches!(
            b,
            b'{' | b'}' | b'(' | b')' | b'[' | b']' | b';' | b',' | b'.' | b':'
        ) {
            tokens.push(Token {
                kind: TokenKind::Punct(b),
                start_byte: pos,
                end_byte: pos + 1,
                line,
                col,
            });
            pos += 1;
            col += 1;
            continue;
        }

        // Any other UTF-8 scalar value.
        let ch_len = utf8_char_len(b);
        pos = (pos + ch_len).min(len);
        col += 1;
    }

    tokens
}

/// Attempts to skip a character literal starting at `bytes[pos] == b'\''`.
/// Returns `Some((new_pos, cols_advanced))` if a valid closing `'` is found
/// on the same line within a char literal shape; otherwise returns `None` (e.g., lifetime `'a`).
fn try_skip_char_literal(bytes: &[u8], pos: usize) -> Option<(usize, usize)> {
    let len = bytes.len();
    if pos + 2 >= len {
        return None;
    }
    if bytes[pos + 1] == b'\\' {
        // Escaped char literal like `'\n'`, `'\''`, or `'\u{1F600}'`.
        let esc_byte = bytes[pos + 2];
        if esc_byte == b'\n' || esc_byte == b'\r' {
            return None;
        }
        let first_esc_len = utf8_char_len(esc_byte);
        let mut cursor = (pos + 2 + first_esc_len).min(len);
        let mut cols = 3;
        while cursor < len && cols < 16 {
            if bytes[cursor] == b'\n' || bytes[cursor] == b'\r' {
                return None;
            }
            if bytes[cursor] == b'\'' {
                return Some((cursor + 1, cols + 1));
            }
            let ch_len = utf8_char_len(bytes[cursor]);
            cursor = (cursor + ch_len).min(len);
            cols += 1;
        }
        None
    } else {
        let ch_len = utf8_char_len(bytes[pos + 1]);
        let close_idx = pos + 1 + ch_len;
        if close_idx < len && bytes[close_idx] == b'\'' {
            Some((close_idx + 1, 3))
        } else {
            None
        }
    }
}

/// Returns the UTF-8 byte length of a scalar value from its leading byte.
fn utf8_char_len(first_byte: u8) -> usize {
    if first_byte < 0x80 {
        1
    } else if (first_byte & 0xE0) == 0xC0 {
        2
    } else if (first_byte & 0xF0) == 0xE0 {
        3
    } else if (first_byte & 0xF8) == 0xF0 {
        4
    } else {
        1
    }
}

/// Appends an RFC 8259 escaped JSON string literal to `out`.
fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let code = c as u32;
                let hex = [
                    b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c',
                    b'd', b'e', b'f',
                ];
                out.push_str("\\u00");
                out.push(hex[((code >> 4) & 0xF) as usize] as char);
                out.push(hex[(code & 0xF) as usize] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_sources() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert(
            "src/payments.gift".to_string(),
            concat!(
                "module payments;\n",                                // line 1
                "\n",                                                // line 2
                "// design IgnoredComment { state Fake }\n",         // line 3
                "design Escrow {\n",                                 // line 4
                "    state Pending;\n",                              // line 5
                "    state Settled {\n",                             // line 6
                "        receipt_id: u64,\n",                        // line 7
                "    }\n",                                           // line 8
                "    on Approve(amount: u64) {\n",                   // line 9
                "        let msg = \"fn fake_in_string() {}\";\n",   // line 10
                "        let s = self.state;\n",                     // line 11
                "    }\n",                                           // line 12
                "}\n",                                               // line 13
                "\n",                                                // line 14
                "pub fn transfer(from: u64, to: u64) -> bool {\n",   // line 15
                "    from > 0 && to > 0\n",                          // line 16
                "}\n",                                               // line 17
                "\n",                                                // line 18
                "spec balance_non_negative {\n",                     // line 19
                "    balance >= 0\n",                                // line 20
                "}\n",                                               // line 21
            )
            .to_string(),
        );
        files
    }

    #[test]
    fn extracts_exact_byte_line_col_anchors_for_all_six_constructs() {
        let files = sample_sources();
        let src = files.get("src/payments.gift").expect("sample file present");
        let index = TraceabilityIndex::build_from_sources(&files);

        // 1. module payments;
        let mod_entry = index
            .lookup_by_node("arch_module_dag", "mod::payments")
            .expect("module entry");
        assert_eq!(mod_entry.symbol, "payments");
        assert_eq!(mod_entry.anchor.file, "src/payments.gift");
        assert_eq!(mod_entry.anchor.line, 1);
        assert_eq!(mod_entry.anchor.col, 1);
        assert_eq!(
            &src[mod_entry.anchor.start_byte..mod_entry.anchor.end_byte],
            "module payments;"
        );
        assert_eq!(mod_entry.proof_step_id, None);

        // 2. design Escrow { ... }
        let design_entry = index
            .lookup_by_node("behavior_uml_state_machine", "sm::design::payments::Escrow")
            .expect("design entry");
        assert_eq!(design_entry.anchor.line, 4);
        assert_eq!(design_entry.anchor.col, 1);
        assert!(
            src[design_entry.anchor.start_byte..design_entry.anchor.end_byte]
                .starts_with("design Escrow {")
        );
        assert!(
            src[design_entry.anchor.start_byte..design_entry.anchor.end_byte].ends_with('}')
        );
        assert_eq!(
            design_entry.proof_step_id.as_deref(),
            Some("GFC1::design::payments::Escrow::inv_01")
        );

        // 3. state Pending;
        let state_entry = index
            .lookup_by_node(
                "behavior_uml_state_machine",
                "sm::state::payments::Escrow::Pending",
            )
            .expect("state Pending entry");
        assert_eq!(state_entry.anchor.line, 5);
        assert_eq!(state_entry.anchor.col, 5);
        assert_eq!(
            &src[state_entry.anchor.start_byte..state_entry.anchor.end_byte],
            "state Pending;"
        );
        assert_eq!(
            state_entry.proof_step_id.as_deref(),
            Some("GFC1::state::payments::Escrow::Pending::typestate_01")
        );

        // 4. on Approve(...) { ... }
        let on_entry = index
            .lookup_by_node(
                "behavior_sequence",
                "seq::on::payments::Escrow::Approve",
            )
            .expect("on Approve entry");
        assert_eq!(on_entry.anchor.line, 9);
        assert_eq!(on_entry.anchor.col, 5);
        assert!(
            src[on_entry.anchor.start_byte..on_entry.anchor.end_byte]
                .starts_with("on Approve(amount: u64) {")
        );
        assert_eq!(
            on_entry.proof_step_id.as_deref(),
            Some("GFC1::on::payments::Escrow::Approve::step_01")
        );

        // 5. pub fn transfer(...)
        let fn_entry = index
            .lookup_by_node("enterprise_call_graph", "call::fn::payments::transfer")
            .expect("fn transfer entry");
        assert_eq!(fn_entry.anchor.line, 15);
        assert_eq!(fn_entry.anchor.col, 5); // `pub ` is 4 chars, `fn` starts at col 5
        assert!(
            src[fn_entry.anchor.start_byte..fn_entry.anchor.end_byte]
                .starts_with("fn transfer(from: u64, to: u64) -> bool {")
        );
        assert_eq!(
            fn_entry.proof_step_id.as_deref(),
            Some("GFC1::fn::payments::transfer::vc_01")
        );

        // 6. spec balance_non_negative { ... }
        let spec_entry = index
            .lookup_by_node(
                "data_wall2_proof_dag",
                "proof::spec::payments::balance_non_negative",
            )
            .expect("spec entry");
        assert_eq!(spec_entry.anchor.line, 19);
        assert_eq!(spec_entry.anchor.col, 1);
        assert_eq!(
            spec_entry.proof_step_id.as_deref(),
            Some("GFC1::spec::payments::balance_non_negative::axiom_01")
        );

        // Comments, strings, and `.state` member accesses must not produce phantom entries.
        assert!(index.lookup_by_symbol("payments::IgnoredComment").is_empty());
        assert!(index.lookup_by_symbol("payments::Escrow::fake_in_string").is_empty());
    }

    #[test]
    fn surgical_impact_radius_distinguishes_nested_and_disjoint_edits() {
        let files = sample_sources();
        let index = TraceabilityIndex::build_from_sources(&files);

        // Editing line 10 (inside `on Approve`, nested inside `design Escrow`)
        // affects both `on Approve` and its enclosing `design Escrow` diagrams & proofs,
        // but NOT `fn transfer` or `spec balance_non_negative`.
        let on_impact = index.impact_radius("src/payments.gift", 10);
        assert!(on_impact.contains("behavior_uml_state_machine"));
        assert!(on_impact.contains("behavior_sequence"));
        assert!(on_impact.contains("behavior_saga_recovery"));
        assert!(on_impact.contains("arch_domain_class"));
        assert!(on_impact.contains("GFC1::on::payments::Escrow::Approve::step_01"));
        assert!(on_impact.contains("GFC1::design::payments::Escrow::inv_01"));
        assert!(!on_impact.contains("enterprise_call_graph"));
        assert!(!on_impact.contains("GFC1::fn::payments::transfer::vc_01"));
        assert!(!on_impact.contains("GFC1::spec::payments::balance_non_negative::axiom_01"));

        // Editing line 16 (inside `fn transfer`) affects only `fn transfer`'s diagrams & proof.
        let fn_impact = index.impact_radius("src/payments.gift", 16);
        assert!(fn_impact.contains("behavior_cfg"));
        assert!(fn_impact.contains("enterprise_call_graph"));
        assert!(fn_impact.contains("data_wall2_proof_dag"));
        assert!(fn_impact.contains("GFC1::fn::payments::transfer::vc_01"));
        assert!(!fn_impact.contains("behavior_uml_state_machine"));
        assert!(!fn_impact.contains("GFC1::design::payments::Escrow::inv_01"));

        // Editing line 20 (inside `spec balance_non_negative`) affects only the spec's views & proof.
        let spec_impact = index.impact_radius("src/payments.gift", 20);
        assert!(spec_impact.contains("data_wall2_proof_dag"));
        assert!(spec_impact.contains("data_ifc_stride"));
        assert!(spec_impact.contains("GFC1::spec::payments::balance_non_negative::axiom_01"));
        assert!(!spec_impact.contains("enterprise_call_graph"));

        // Line 0 or unknown file produces an empty impact radius.
        assert!(index.impact_radius("src/payments.gift", 0).is_empty());
        assert!(index.impact_radius("src/missing.gift", 5).is_empty());
    }

    #[test]
    fn bidirectional_lookups_by_symbol_and_proof_step_work() {
        let files = sample_sources();
        let index = TraceabilityIndex::build_from_sources(&files);

        let by_sym = index.lookup_by_symbol("payments::transfer");
        assert_eq!(by_sym.len(), 3);

        let by_proof = index.lookup_by_proof_step("GFC1::fn::payments::transfer::vc_01");
        assert_eq!(by_proof.len(), 3);
        assert_eq!(by_proof[0].anchor.line, 15);

        assert!(index.lookup_by_node("enterprise_call_graph", "nonexistent").is_none());
    }

    #[test]
    fn handles_multi_file_nested_comments_lifetimes_and_duplicate_names() {
        let mut files = BTreeMap::new();
        files.insert(
            "a.gift".to_string(),
            concat!(
                "/* outer /* nested fn hidden() {} */ still comment */\n",
                "fn borrow<'a>(x: &'a str, cb: fn(u32) -> u32) -> &'a str {\n",
                "    let quote = '\"';\n",
                "    let tick = '\\'';\n",
                "    x\n",
                "}\n",
                "spec {\n",
                "    true\n",
                "}\n",
            )
            .to_string(),
        );
        files.insert(
            "b.gift".to_string(),
            "fn borrow() {\n}\n".to_string(),
        );

        let index = TraceabilityIndex::build_from_sources(&files);

        // Nested comment `fn hidden` and function-pointer type `fn(u32)` are ignored.
        assert!(index.lookup_by_symbol("hidden").is_empty());

        // First `fn borrow` in `a.gift` gets base node_id; duplicate in `b.gift` gets `#2`.
        let first = index
            .lookup_by_node("behavior_cfg", "cfg::fn::borrow")
            .expect("first borrow");
        assert_eq!(first.anchor.file, "a.gift");
        assert_eq!(first.anchor.line, 2);

        let second = index
            .lookup_by_node("behavior_cfg", "cfg::fn::borrow#2")
            .expect("second borrow");
        assert_eq!(second.anchor.file, "b.gift");
        assert_eq!(second.anchor.line, 1);

        // Anonymous `spec { ... }` at line 7 in `a.gift` is anchored cleanly.
        let anon_spec = index
            .lookup_by_node("data_wall2_proof_dag", "proof::spec::spec@L7")
            .expect("anonymous spec");
        assert_eq!(anon_spec.anchor.line, 7);
    }

    #[test]
    fn json_serialization_is_deterministic_and_escapes_special_chars() {
        let mut files = BTreeMap::new();
        files.insert(
            "dir\\file\"quoted\".gift".to_string(),
            "fn alpha() {\n}\n".to_string(),
        );

        let index = TraceabilityIndex::build_from_sources(&files);
        let json = index.to_json();

        assert!(json.contains("\"source_map_format\": \"GFTSPAN1\""));
        assert!(json.contains("\"proof_format\": \"GFC1\""));
        assert!(json.contains("\"entry_count\": 3"));
        assert!(json.contains("\"file\": \"dir\\\\file\\\"quoted\\\".gift\""));
        assert!(json.contains("\"proof_step_id\": \"GFC1::fn::alpha::vc_01\""));

        // Empty index serializes cleanly.
        let empty = TraceabilityIndex::default();
        let empty_json = empty.to_json();
        assert!(empty_json.contains("\"entry_count\": 0"));
        assert!(empty_json.contains("\"entries\": []"));
    }
}
