// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Zero-Drift Polyglot SDK & API Contract Generation (`giftc bindgen`) for Gift v1.0.
//!
//! Extracts `design` state machines (states, events, event parameters, and `spec`
//! invariants), `fn` signatures (generics, parameters, return types, effects), and
//! user-defined `type`/`struct`/`enum` declarations from Gift v1.0 `.gift` sources,
//! then deterministically emits four synchronized contract artifacts:
//!
//!   OpenAPI 3.1.0 JSON specification (`paths` + `components.schemas`)
//!
//!   Protobuf v3 (`syntax = "proto3";`) message, enum, and service definitions
//!
//!   TypeScript `.d.ts` strict interfaces, discriminated unions, and client signatures
//!
//!   Python 3.11+ `@dataclass(frozen=True)` typed models and `Protocol` clients
//!
//! Guarantees:
//!
//!   Pure Rust 2024 `std` only (zero external crate dependencies)
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

// ============================================================================
// Public Contract Bundle & Extracted IR
// ============================================================================

/// Complete deterministic Polyglot SDK & API Contract bundle emitted by `giftc bindgen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolyglotBundle {
    pub openapi_3_1_json: String,
    pub protobuf_v3: String,
    pub typescript_dts: String,
    pub python_typed_py: String,
}

/// A single named, typed field or parameter in a Gift v1.0 contract.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContractField {
    pub name: String,
    pub gift_type: String,
}

/// Kind of user-defined Gift type declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TypeDeclKind {
    Struct,
    Enum,
}

/// Extracted `type`, `struct`, or `enum` declaration from a `.gift` module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TypeContract {
    pub name: String,
    pub kind: TypeDeclKind,
    pub members: Vec<ContractField>,
}

/// Extracted `on <Event>(...) [when <guard>]` event handler inside a `design`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesignEventContract {
    pub name: String,
    pub params: Vec<ContractField>,
    pub guard: Option<String>,
}

/// Extracted `design` state machine contract.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesignContract {
    pub name: String,
    pub module_name: String,
    pub source_file: String,
    pub states: Vec<ContractField>,
    pub events: Vec<DesignEventContract>,
    pub invariants: Vec<String>,
}

/// Extracted `fn` signature contract.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FnContract {
    pub name: String,
    pub module_name: String,
    pub source_file: String,
    pub generics: Vec<String>,
    pub params: Vec<ContractField>,
    pub return_type: String,
    pub effects: Vec<String>,
}

/// Canonical intermediate representation extracted from all `.gift` files in a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractIr {
    pub project_name: String,
    pub types: Vec<TypeContract>,
    pub designs: Vec<DesignContract>,
    pub functions: Vec<FnContract>,
}

// ============================================================================
// Public Entry Points
// ============================================================================

/// Deterministically extracts all `design` state machines, `fn` signatures, and
/// `type`/`struct`/`enum` definitions from `.gift` source files and emits a
/// synchronized `PolyglotBundle` (OpenAPI 3.1.0 JSON, Protobuf v3, TypeScript `.d.ts`,
/// and Python 3.11+ `@dataclass(frozen=True)`).
pub fn generate_polyglot_contracts(
    project_name: &str,
    files: &BTreeMap<String, String>,
) -> PolyglotBundle {
    let ir = extract_contract_ir(project_name, files);
    let known_types = collect_known_types(&ir);

    PolyglotBundle {
        openapi_3_1_json: emit_openapi_3_1_json(&ir, &known_types),
        protobuf_v3: emit_protobuf_v3(&ir, &known_types),
        typescript_dts: emit_typescript_dts(&ir, &known_types),
        python_typed_py: emit_python_typed_py(&ir, &known_types),
    }
}

/// Extracts the canonical `ContractIr` from a deterministic map of `(path -> source)`.
pub fn extract_contract_ir(project_name: &str, files: &BTreeMap<String, String>) -> ContractIr {
    let mut types_by_name: BTreeMap<String, TypeContract> = BTreeMap::new();
    let mut designs: Vec<DesignContract> = Vec::new();
    let mut functions: Vec<FnContract> = Vec::new();

    for (path, source) in files {
        if !is_gift_source_path(path) {
            continue;
        }
        let tokens = tokenize(source);
        let mut parser = Parser::new(tokens, path);
        let extracted = parser.parse_file();

        for ty in extracted.types {
            types_by_name.entry(ty.name.clone()).or_insert(ty);
        }
        designs.extend(extracted.designs);
        functions.extend(extracted.functions);
    }

    designs.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.source_file.cmp(&b.source_file))
    });
    functions.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.source_file.cmp(&b.source_file))
    });

    let sanitized_project = if project_name.trim().is_empty() {
        "gift_project".to_string()
    } else {
        project_name.trim().to_string()
    };

    ContractIr {
        project_name: sanitized_project,
        types: types_by_name.into_values().collect(),
        designs,
        functions,
    }
}

fn is_gift_source_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".gift") || !path.contains('.')
}

fn collect_known_types(ir: &ContractIr) -> BTreeSet<String> {
    let mut known = BTreeSet::new();
    for ty in &ir.types {
        known.insert(ty.name.clone());
    }
    for design in &ir.designs {
        known.insert(format!("{}State", design.name));
    }
    known
}

// ============================================================================
// Gift v1.0 Tokenizer
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    Number(String),
    StringLit(String),
    Arrow,      // ->
    FatArrow,   // =>
    ColonColon, // ::
    PipeGt,     // |>
    LBrace,     // {
    RBrace,     // }
    LParen,     // (
    RParen,     // )
    LBracket,   // [
    RBracket,   // ]
    LAngle,     // <
    RAngle,     // >
    Colon,      // :
    Semi,       // ;
    Comma,      // ,
    Dot,        // .
    Eq,         // =
    Pipe,       // |
    Other(String),
}

fn tokenize(src: &str) -> Vec<TokenKind> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut out = Vec::new();

    while i < len {
        let b = bytes[i];

        // Skip whitespace
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // Line comment: // ...
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Block comment: /* ... */
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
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
                    i += 1;
                }
            }
            continue;
        }

        // String literal
        if b == b'"' {
            i += 1;
            let mut lit = String::new();
            while i < len {
                let ch = bytes[i];
                if ch == b'\\' && i + 1 < len {
                    lit.push(bytes[i + 1] as char);
                    i += 2;
                } else if ch == b'"' {
                    i += 1;
                    break;
                } else {
                    lit.push(ch as char);
                    i += 1;
                }
            }
            out.push(TokenKind::StringLit(lit));
            continue;
        }

        // Char literal
        if b == b'\'' {
            i += 1;
            let mut lit = String::new();
            while i < len {
                let ch = bytes[i];
                if ch == b'\\' && i + 1 < len {
                    lit.push(bytes[i + 1] as char);
                    i += 2;
                } else if ch == b'\'' {
                    i += 1;
                    break;
                } else {
                    lit.push(ch as char);
                    i += 1;
                }
            }
            out.push(TokenKind::StringLit(lit));
            continue;
        }

        // Identifier
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(TokenKind::Ident(src[start..i].to_string()));
            continue;
        }

        // Number literal (including decimals and duration/unit suffixes)
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'_'
                    || (bytes[i] == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit()))
            {
                i += 1;
            }
            out.push(TokenKind::Number(src[start..i].to_string()));
            continue;
        }

        // Two-character tokens
        if i + 1 < len {
            let pair = &src[i..i + 2];
            match pair {
                "->" => {
                    out.push(TokenKind::Arrow);
                    i += 2;
                    continue;
                }
                "=>" => {
                    out.push(TokenKind::FatArrow);
                    i += 2;
                    continue;
                }
                "::" => {
                    out.push(TokenKind::ColonColon);
                    i += 2;
                    continue;
                }
                "|>" => {
                    out.push(TokenKind::PipeGt);
                    i += 2;
                    continue;
                }
                "==" | "!=" | "<=" | ">=" | "&&" | "||" | "+?" | "-?" | "*?" | "/?" | ".." => {
                    out.push(TokenKind::Other(pair.to_string()));
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Single-character tokens
        let single = match b {
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b'<' => TokenKind::LAngle,
            b'>' => TokenKind::RAngle,
            b':' => TokenKind::Colon,
            b';' => TokenKind::Semi,
            b',' => TokenKind::Comma,
            b'.' => TokenKind::Dot,
            b'=' => TokenKind::Eq,
            b'|' => TokenKind::Pipe,
            _ => {
                // Advance safely across UTF-8 char boundary
                let ch = src[i..].chars().next().unwrap_or('?');
                let ch_len = ch.len_utf8();
                i += ch_len;
                out.push(TokenKind::Other(ch.to_string()));
                continue;
            }
        };
        out.push(single);
        i += 1;
    }

    out
}

fn token_to_text(tok: &TokenKind) -> String {
    match tok {
        TokenKind::Ident(s) | TokenKind::Number(s) | TokenKind::Other(s) => s.clone(),
        TokenKind::StringLit(s) => format!("\"{}\"", s),
        TokenKind::Arrow => "->".to_string(),
        TokenKind::FatArrow => "=>".to_string(),
        TokenKind::ColonColon => "::".to_string(),
        TokenKind::PipeGt => "|>".to_string(),
        TokenKind::LBrace => "{".to_string(),
        TokenKind::RBrace => "}".to_string(),
        TokenKind::LParen => "(".to_string(),
        TokenKind::RParen => ")".to_string(),
        TokenKind::LBracket => "[".to_string(),
        TokenKind::RBracket => "]".to_string(),
        TokenKind::LAngle => "<".to_string(),
        TokenKind::RAngle => ">".to_string(),
        TokenKind::Colon => ":".to_string(),
        TokenKind::Semi => ";".to_string(),
        TokenKind::Comma => ",".to_string(),
        TokenKind::Dot => ".".to_string(),
        TokenKind::Eq => "=".to_string(),
        TokenKind::Pipe => "|".to_string(),
    }
}

// ============================================================================
// Gift v1.0 Structural Parser
// ============================================================================

struct ParsedFile {
    types: Vec<TypeContract>,
    designs: Vec<DesignContract>,
    functions: Vec<FnContract>,
}

struct Parser {
    tokens: Vec<TokenKind>,
    pos: usize,
    source_file: String,
    module_name: String,
}

impl Parser {
    fn new(tokens: Vec<TokenKind>, source_file: &str) -> Self {
        Self {
            tokens,
            pos: 0,
            source_file: source_file.to_string(),
            module_name: derive_module_name(source_file),
        }
    }

    fn peek(&self) -> Option<&TokenKind> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<TokenKind> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn is_ident(&self, expected: &str) -> bool {
        matches!(self.peek(), Some(TokenKind::Ident(s)) if s == expected)
    }

    fn eat_ident(&mut self) -> Option<String> {
        match self.peek() {
            Some(TokenKind::Ident(_)) => {
                if let Some(TokenKind::Ident(s)) = self.next() {
                    Some(s)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn eat_token(&mut self, expected: &TokenKind) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn skip_balanced_braces(&mut self) {
        if !self.eat_token(&TokenKind::LBrace) {
            return;
        }
        let mut depth: usize = 1;
        while let Some(tok) = self.next() {
            match tok {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    fn skip_until_semi_or_brace(&mut self) {
        while let Some(tok) = self.peek() {
            match tok {
                TokenKind::Semi => {
                    self.pos += 1;
                    break;
                }
                TokenKind::LBrace => {
                    self.skip_balanced_braces();
                    break;
                }
                TokenKind::RBrace => break,
                _ => {
                    self.pos += 1;
                }
            }
        }
    }

    fn parse_file(&mut self) -> ParsedFile {
        let mut types = Vec::new();
        let mut designs = Vec::new();
        let mut functions = Vec::new();

        while let Some(tok) = self.peek().cloned() {
            match tok {
                TokenKind::Ident(ref kw) if kw == "module" => {
                    self.pos += 1;
                    let mut parts = Vec::new();
                    while let Some(part) = self.eat_ident() {
                        parts.push(part);
                        if !self.eat_token(&TokenKind::Dot)
                            && !self.eat_token(&TokenKind::ColonColon)
                        {
                            break;
                        }
                    }
                    if !parts.is_empty() {
                        self.module_name = parts.join(".");
                    }
                    let _ = self.eat_token(&TokenKind::Semi);
                }
                TokenKind::Ident(ref kw) if kw == "pub" || kw == "export" => {
                    self.pos += 1;
                }
                TokenKind::Ident(ref kw) if kw == "design" => {
                    self.pos += 1;
                    if let Some(d) = self.parse_design() {
                        designs.push(d);
                    }
                }
                TokenKind::Ident(ref kw) if kw == "fn" => {
                    self.pos += 1;
                    if let Some(f) = self.parse_fn() {
                        functions.push(f);
                    }
                }
                TokenKind::Ident(ref kw) if kw == "type" => {
                    self.pos += 1;
                    if let Some(t) = self.parse_type_decl() {
                        types.push(t);
                    }
                }
                TokenKind::Ident(ref kw) if kw == "struct" => {
                    self.pos += 1;
                    if let Some(t) = self.parse_struct_decl() {
                        types.push(t);
                    }
                }
                TokenKind::Ident(ref kw) if kw == "enum" => {
                    self.pos += 1;
                    if let Some(t) = self.parse_enum_decl() {
                        types.push(t);
                    }
                }
                TokenKind::LBrace => {
                    self.skip_balanced_braces();
                }
                _ => {
                    self.pos += 1;
                }
            }
        }

        ParsedFile {
            types,
            designs,
            functions,
        }
    }

    fn parse_design(&mut self) -> Option<DesignContract> {
        let name = self.eat_ident()?;
        // Optional generic parameters on design
        if self.peek() == Some(&TokenKind::LAngle) {
            let _ = self.parse_generics();
        }
        if !self.eat_token(&TokenKind::LBrace) {
            return None;
        }

        let mut states = Vec::new();
        let mut events = Vec::new();
        let mut invariants = Vec::new();

        while let Some(tok) = self.peek().cloned() {
            match tok {
                TokenKind::RBrace => {
                    self.pos += 1;
                    break;
                }
                TokenKind::Ident(ref kw) if kw == "state" => {
                    self.pos += 1;
                    self.parse_design_state(&mut states);
                }
                TokenKind::Ident(ref kw) if kw == "on" => {
                    self.pos += 1;
                    if let Some(ev) = self.parse_design_event() {
                        events.push(ev);
                    }
                }
                TokenKind::Ident(ref kw) if kw == "spec" => {
                    self.pos += 1;
                    let inv = self.collect_until_semi();
                    if !inv.is_empty() {
                        invariants.push(inv);
                    }
                }
                TokenKind::LBrace => {
                    self.skip_balanced_braces();
                }
                _ => {
                    self.pos += 1;
                }
            }
        }

        Some(DesignContract {
            name,
            module_name: self.module_name.clone(),
            source_file: self.source_file.clone(),
            states,
            events,
            invariants,
        })
    }

    fn parse_design_state(&mut self, states: &mut Vec<ContractField>) {
        // Form A: `state { field1: Int = 0, field2: Str = "" }`
        if self.eat_token(&TokenKind::LBrace) {
            while let Some(tok) = self.peek() {
                if tok == &TokenKind::RBrace {
                    self.pos += 1;
                    break;
                }
                if let Some(field_name) = self.eat_ident() {
                    let gift_type = if self.eat_token(&TokenKind::Colon) {
                        self.parse_type_expr(&[
                            TokenKind::Eq,
                            TokenKind::Comma,
                            TokenKind::Semi,
                            TokenKind::RBrace,
                        ])
                    } else {
                        "Int".to_string()
                    };
                    if self.eat_token(&TokenKind::Eq) {
                        self.skip_expr_until(&[
                            TokenKind::Comma,
                            TokenKind::Semi,
                            TokenKind::RBrace,
                        ]);
                    }
                    let _ = self.eat_token(&TokenKind::Comma);
                    let _ = self.eat_token(&TokenKind::Semi);
                    states.push(ContractField {
                        name: field_name,
                        gift_type,
                    });
                } else {
                    self.pos += 1;
                }
            }
            return;
        }

        // Form B: `state balance: Int = 1000;`
        if let Some(field_name) = self.eat_ident() {
            let gift_type = if self.eat_token(&TokenKind::Colon) {
                self.parse_type_expr(&[TokenKind::Eq, TokenKind::Semi, TokenKind::RBrace])
            } else {
                "Int".to_string()
            };
            if self.eat_token(&TokenKind::Eq) {
                self.skip_expr_until(&[TokenKind::Semi, TokenKind::RBrace]);
            }
            let _ = self.eat_token(&TokenKind::Semi);
            states.push(ContractField {
                name: field_name,
                gift_type,
            });
        }
    }

    fn parse_design_event(&mut self) -> Option<DesignEventContract> {
        let name = self.eat_ident()?;
        let params = if self.peek() == Some(&TokenKind::LParen) {
            self.parse_param_list()
        } else {
            Vec::new()
        };

        let guard = if self.is_ident("when") {
            self.pos += 1;
            let text = self.collect_until_brace_or_semi();
            if text.is_empty() { None } else { Some(text) }
        } else {
            None
        };

        if self.peek() == Some(&TokenKind::LBrace) {
            self.skip_balanced_braces();
            if self.is_ident("else") {
                self.pos += 1;
                if self.peek() == Some(&TokenKind::LBrace) {
                    self.skip_balanced_braces();
                }
            }
        } else {
            let _ = self.eat_token(&TokenKind::Semi);
        }

        Some(DesignEventContract {
            name,
            params,
            guard,
        })
    }

    fn parse_fn(&mut self) -> Option<FnContract> {
        let name = self.eat_ident()?;
        let generics = if self.peek() == Some(&TokenKind::LAngle) {
            self.parse_generics()
        } else {
            Vec::new()
        };

        let params = if self.peek() == Some(&TokenKind::LParen) {
            self.parse_param_list()
        } else {
            Vec::new()
        };

        let return_type = if self.eat_token(&TokenKind::Arrow) {
            self.parse_type_expr(&[TokenKind::LBrace, TokenKind::Semi])
        } else {
            "Unit".to_string()
        };

        let mut effects = Vec::new();
        if self.is_ident("with") {
            self.pos += 1;
            let _ = self.eat_token(&TokenKind::LParen);
            let _ = self.eat_token(&TokenKind::LBrace);
            while let Some(tok) = self.peek() {
                match tok {
                    TokenKind::LBrace | TokenKind::Semi => break,
                    TokenKind::RParen | TokenKind::RBrace => {
                        self.pos += 1;
                        break;
                    }
                    TokenKind::Comma => {
                        self.pos += 1;
                    }
                    TokenKind::Ident(_) => {
                        if let Some(eff) = self.eat_ident() {
                            effects.push(eff);
                        }
                    }
                    _ => break,
                }
            }
        }

        self.skip_until_semi_or_brace();

        Some(FnContract {
            name,
            module_name: self.module_name.clone(),
            source_file: self.source_file.clone(),
            generics,
            params,
            return_type,
            effects,
        })
    }

    fn parse_type_decl(&mut self) -> Option<TypeContract> {
        let name = self.eat_ident()?;
        if self.peek() == Some(&TokenKind::LAngle) {
            let _ = self.parse_generics();
        }
        if !self.eat_token(&TokenKind::Eq) {
            self.skip_until_semi_or_brace();
            return None;
        }

        // Record type: `type Ledger = { from_bal: Int, to_bal: Int };`
        if self.eat_token(&TokenKind::LBrace) {
            let mut members = Vec::new();
            while let Some(tok) = self.peek() {
                if tok == &TokenKind::RBrace {
                    self.pos += 1;
                    break;
                }
                if let Some(field_name) = self.eat_ident() {
                    let gift_type = if self.eat_token(&TokenKind::Colon) {
                        self.parse_type_expr(&[TokenKind::Comma, TokenKind::RBrace])
                    } else {
                        "Int".to_string()
                    };
                    let _ = self.eat_token(&TokenKind::Comma);
                    members.push(ContractField {
                        name: field_name,
                        gift_type,
                    });
                } else {
                    self.pos += 1;
                }
            }
            let _ = self.eat_token(&TokenKind::Semi);
            return Some(TypeContract {
                name,
                kind: TypeDeclKind::Struct,
                members,
            });
        }

        // Sum/Enum type: `type TxKind = Transfer | Fee | Refund;`
        let mut variants = Vec::new();
        let mut saw_pipe = false;
        while let Some(tok) = self.peek() {
            if tok == &TokenKind::Semi {
                self.pos += 1;
                break;
            }
            if tok == &TokenKind::Pipe {
                saw_pipe = true;
                self.pos += 1;
                continue;
            }
            if let Some(variant) = self.eat_ident() {
                // Skip optional tuple payload on variant
                if self.peek() == Some(&TokenKind::LParen) {
                    let _ = self.parse_param_list();
                }
                variants.push(ContractField {
                    name: variant,
                    gift_type: "Unit".to_string(),
                });
            } else {
                self.pos += 1;
            }
        }

        if saw_pipe || !variants.is_empty() {
            Some(TypeContract {
                name,
                kind: TypeDeclKind::Enum,
                members: variants,
            })
        } else {
            None
        }
    }

    fn parse_struct_decl(&mut self) -> Option<TypeContract> {
        let name = self.eat_ident()?;
        if self.peek() == Some(&TokenKind::LAngle) {
            let _ = self.parse_generics();
        }
        if !self.eat_token(&TokenKind::LBrace) {
            return None;
        }
        let mut members = Vec::new();
        while let Some(tok) = self.peek() {
            if tok == &TokenKind::RBrace {
                self.pos += 1;
                break;
            }
            if let Some(field_name) = self.eat_ident() {
                let gift_type = if self.eat_token(&TokenKind::Colon) {
                    self.parse_type_expr(&[TokenKind::Comma, TokenKind::Semi, TokenKind::RBrace])
                } else {
                    "Int".to_string()
                };
                let _ = self.eat_token(&TokenKind::Comma);
                let _ = self.eat_token(&TokenKind::Semi);
                members.push(ContractField {
                    name: field_name,
                    gift_type,
                });
            } else {
                self.pos += 1;
            }
        }
        Some(TypeContract {
            name,
            kind: TypeDeclKind::Struct,
            members,
        })
    }

    fn parse_enum_decl(&mut self) -> Option<TypeContract> {
        let name = self.eat_ident()?;
        if self.peek() == Some(&TokenKind::LAngle) {
            let _ = self.parse_generics();
        }
        if !self.eat_token(&TokenKind::LBrace) {
            return None;
        }
        let mut members = Vec::new();
        while let Some(tok) = self.peek() {
            if tok == &TokenKind::RBrace {
                self.pos += 1;
                break;
            }
            if let Some(variant) = self.eat_ident() {
                if self.peek() == Some(&TokenKind::LParen) {
                    let _ = self.parse_param_list();
                }
                let _ = self.eat_token(&TokenKind::Comma);
                members.push(ContractField {
                    name: variant,
                    gift_type: "Unit".to_string(),
                });
            } else {
                self.pos += 1;
            }
        }
        Some(TypeContract {
            name,
            kind: TypeDeclKind::Enum,
            members,
        })
    }

    fn parse_generics(&mut self) -> Vec<String> {
        let mut generics = Vec::new();
        if !self.eat_token(&TokenKind::LAngle) {
            return generics;
        }
        let mut depth: usize = 1;
        while let Some(tok) = self.next() {
            match tok {
                TokenKind::LAngle => depth += 1,
                TokenKind::RAngle => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                TokenKind::Ident(id) if depth == 1 => {
                    generics.push(id);
                }
                _ => {}
            }
        }
        generics
    }

    fn parse_param_list(&mut self) -> Vec<ContractField> {
        let mut params = Vec::new();
        if !self.eat_token(&TokenKind::LParen) {
            return params;
        }
        while let Some(tok) = self.peek() {
            if tok == &TokenKind::RParen {
                self.pos += 1;
                break;
            }
            if tok == &TokenKind::Comma {
                self.pos += 1;
                continue;
            }
            if let Some(param_name) = self.eat_ident() {
                let gift_type = if self.eat_token(&TokenKind::Colon) {
                    self.parse_type_expr(&[TokenKind::Comma, TokenKind::RParen])
                } else {
                    "Int".to_string()
                };
                params.push(ContractField {
                    name: param_name,
                    gift_type,
                });
                let _ = self.eat_token(&TokenKind::Comma);
            } else {
                self.pos += 1;
            }
        }
        params
    }

    fn parse_type_expr(&mut self, stop_tokens: &[TokenKind]) -> String {
        let mut parts = Vec::new();
        let mut angle_depth: usize = 0;
        let mut paren_depth: usize = 0;
        let mut bracket_depth: usize = 0;

        while let Some(tok) = self.peek() {
            if angle_depth == 0 && paren_depth == 0 && bracket_depth == 0 {
                if stop_tokens.contains(tok) {
                    break;
                }
                if matches!(tok, TokenKind::Ident(s) if s == "with" || s == "when") {
                    break;
                }
            }
            let Some(consumed) = self.next() else {
                break;
            };
            match &consumed {
                TokenKind::LAngle => angle_depth += 1,
                TokenKind::RAngle => angle_depth = angle_depth.saturating_sub(1),
                TokenKind::LParen => paren_depth += 1,
                TokenKind::RParen => paren_depth = paren_depth.saturating_sub(1),
                TokenKind::LBracket => bracket_depth += 1,
                TokenKind::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
                _ => {}
            }
            parts.push(token_to_text(&consumed));
        }

        let joined = parts.join("");
        if joined.is_empty() {
            "Unit".to_string()
        } else {
            joined
        }
    }

    fn skip_expr_until(&mut self, stop_tokens: &[TokenKind]) {
        let mut paren_depth: usize = 0;
        let mut brace_depth: usize = 0;
        let mut bracket_depth: usize = 0;

        while let Some(tok) = self.peek() {
            if paren_depth == 0
                && brace_depth == 0
                && bracket_depth == 0
                && stop_tokens.contains(tok)
            {
                break;
            }
            let Some(consumed) = self.next() else {
                break;
            };
            match consumed {
                TokenKind::LParen => paren_depth += 1,
                TokenKind::RParen => paren_depth = paren_depth.saturating_sub(1),
                TokenKind::LBrace => brace_depth += 1,
                TokenKind::RBrace => brace_depth = brace_depth.saturating_sub(1),
                TokenKind::LBracket => bracket_depth += 1,
                TokenKind::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
                _ => {}
            }
        }
    }

    fn collect_until_semi(&mut self) -> String {
        let mut parts = Vec::new();
        while let Some(tok) = self.peek() {
            if tok == &TokenKind::Semi {
                self.pos += 1;
                break;
            }
            if tok == &TokenKind::RBrace {
                break;
            }
            let Some(consumed) = self.next() else {
                break;
            };
            parts.push(token_to_text(&consumed));
        }
        parts.join(" ")
    }

    fn collect_until_brace_or_semi(&mut self) -> String {
        let mut parts = Vec::new();
        while let Some(tok) = self.peek() {
            if tok == &TokenKind::LBrace || tok == &TokenKind::Semi || tok == &TokenKind::RBrace {
                break;
            }
            let Some(consumed) = self.next() else {
                break;
            };
            parts.push(token_to_text(&consumed));
        }
        parts.join(" ")
    }
}

fn derive_module_name(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    let stem = base.strip_suffix(".gift").unwrap_or(base);
    if stem.is_empty() {
        "main".to_string()
    } else {
        stem.to_string()
    }
}

// ============================================================================
// Gift Type Parsing & Naming Helpers
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParsedType {
    Int,
    UInt,
    Float,
    Decimal,
    Bool,
    Str,
    Bytes,
    Duration,
    Unit,
    Option(Box<ParsedType>),
    List(Box<ParsedType>),
    Map(Box<ParsedType>, Box<ParsedType>),
    Result(Box<ParsedType>, Box<ParsedType>),
    Generic(String),
    Named(String),
}

fn parse_gift_type(raw: &str, generics: &[String]) -> ParsedType {
    let s = raw.trim();
    if s.is_empty() || s == "()" || s == "Unit" || s == "Void" || s == "void" {
        return ParsedType::Unit;
    }

    // Slice / array syntax `[T]`
    if let Some(inner) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        return ParsedType::List(Box::new(parse_gift_type(inner, generics)));
    }

    // Parameterized types: Option<T>, List<T>, Vec<T>, Map<K, V>, Result<T, E>
    if s.ends_with('>')
        && let Some(lt_idx) = s.find('<')
    {
        let head = s[..lt_idx].trim();
        let inner = &s[lt_idx + 1..s.len() - 1];
        let args = split_top_level_comma(inner);
        match head {
            "Option" | "Optional" if args.len() == 1 => {
                return ParsedType::Option(Box::new(parse_gift_type(&args[0], generics)));
            }
            "List" | "Vec" | "Seq" | "Array" if args.len() == 1 => {
                return ParsedType::List(Box::new(parse_gift_type(&args[0], generics)));
            }
            "Map" | "BTreeMap" | "Dict" if args.len() == 2 => {
                return ParsedType::Map(
                    Box::new(parse_gift_type(&args[0], generics)),
                    Box::new(parse_gift_type(&args[1], generics)),
                );
            }
            "Result" if args.len() == 2 => {
                return ParsedType::Result(
                    Box::new(parse_gift_type(&args[0], generics)),
                    Box::new(parse_gift_type(&args[1], generics)),
                );
            }
            _ => {}
        }
    }

    if generics.iter().any(|g| g == s) {
        return ParsedType::Generic(s.to_string());
    }

    match s {
        "Int" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize" => ParsedType::Int,
        "UInt" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" => ParsedType::UInt,
        "Float" | "f32" | "f64" => ParsedType::Float,
        "Decimal" | "Money" => ParsedType::Decimal,
        "Bool" | "bool" => ParsedType::Bool,
        "Str" | "String" | "str" | "Text" => ParsedType::Str,
        "Bytes" | "ByteBuf" => ParsedType::Bytes,
        "Duration" | "Timestamp" => ParsedType::Duration,
        _ => ParsedType::Named(s.to_string()),
    }
}

fn split_top_level_comma(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut angle: usize = 0;
    let mut paren: usize = 0;
    let mut bracket: usize = 0;

    for ch in s.chars() {
        match ch {
            '<' => {
                angle += 1;
                current.push(ch);
            }
            '>' => {
                angle = angle.saturating_sub(1);
                current.push(ch);
            }
            '(' => {
                paren += 1;
                current.push(ch);
            }
            ')' => {
                paren = paren.saturating_sub(1);
                current.push(ch);
            }
            '[' => {
                bracket += 1;
                current.push(ch);
            }
            ']' => {
                bracket = bracket.saturating_sub(1);
                current.push(ch);
            }
            ',' if angle == 0 && paren == 0 && bracket == 0 => {
                out.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

fn to_snake_case(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            continue;
        }
        if ch.is_ascii_uppercase() {
            let prev_is_lower = idx > 0 && chars[idx - 1].is_ascii_lowercase();
            let next_is_lower = idx + 1 < chars.len() && chars[idx + 1].is_ascii_lowercase();
            if !out.is_empty() && !out.ends_with('_') && (prev_is_lower || next_is_lower) {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "item".to_string()
    } else if trimmed.as_bytes()[0].is_ascii_digit() {
        format!("n_{}", trimmed)
    } else {
        trimmed
    }
}

fn to_pascal_case(input: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in input.chars() {
        if !ch.is_ascii_alphanumeric() {
            cap_next = true;
            continue;
        }
        if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "Item".to_string()
    } else if out.as_bytes()[0].is_ascii_digit() {
        format!("N{}", out)
    } else {
        out
    }
}

fn to_camel_case(input: &str) -> String {
    let pascal = to_pascal_case(input);
    let mut chars = pascal.chars();
    match chars.next() {
        Some(first) => {
            let mut res = String::new();
            res.push(first.to_ascii_lowercase());
            res.push_str(chars.as_str());
            res
        }
        None => "item".to_string(),
    }
}

fn to_screaming_snake_case(input: &str) -> String {
    to_snake_case(input).to_ascii_uppercase()
}

fn sanitize_python_ident(name: &str) -> String {
    let snake = to_snake_case(name);
    match snake.as_str() {
        "false" | "none" | "true" | "and" | "as" | "assert" | "async" | "await" | "break"
        | "class" | "continue" | "def" | "del" | "elif" | "else" | "except" | "finally" | "for"
        | "from" | "global" | "if" | "import" | "in" | "is" | "lambda" | "nonlocal" | "not"
        | "or" | "pass" | "raise" | "return" | "try" | "while" | "with" | "yield" | "match"
        | "case" | "type" => format!("{}_", snake),
        _ => snake,
    }
}

fn sanitize_ts_ident(name: &str) -> String {
    let camel = to_camel_case(name);
    match camel.as_str() {
        "break" | "case" | "catch" | "class" | "const" | "continue" | "debugger" | "default"
        | "delete" | "do" | "else" | "enum" | "export" | "extends" | "false" | "finally"
        | "for" | "function" | "if" | "import" | "in" | "instanceof" | "new" | "null"
        | "return" | "super" | "switch" | "this" | "throw" | "true" | "try" | "typeof" | "var"
        | "void" | "while" | "with" | "yield" => format!("{}_", camel),
        _ => camel,
    }
}

// ============================================================================
// 1. OpenAPI 3.1.0 JSON Emitter
// ============================================================================

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn openapi_schema_for_type(ty: &ParsedType, known_types: &BTreeSet<String>) -> String {
    match ty {
        ParsedType::Int | ParsedType::Duration => {
            "{\"type\": \"integer\", \"format\": \"int64\"}".to_string()
        }
        ParsedType::UInt => {
            "{\"type\": \"integer\", \"format\": \"int64\", \"minimum\": 0}".to_string()
        }
        ParsedType::Float => "{\"type\": \"number\", \"format\": \"double\"}".to_string(),
        ParsedType::Decimal => "{\"type\": \"string\", \"format\": \"decimal\"}".to_string(),
        ParsedType::Bool => "{\"type\": \"boolean\"}".to_string(),
        ParsedType::Str => "{\"type\": \"string\"}".to_string(),
        ParsedType::Bytes => "{\"type\": \"string\", \"contentEncoding\": \"base64\"}".to_string(),
        ParsedType::Unit => "{\"type\": \"null\"}".to_string(),
        ParsedType::Option(inner) => format!(
            "{{\"oneOf\": [{}, {{\"type\": \"null\"}}]}}",
            openapi_schema_for_type(inner, known_types)
        ),
        ParsedType::List(inner) => format!(
            "{{\"type\": \"array\", \"items\": {}}}",
            openapi_schema_for_type(inner, known_types)
        ),
        ParsedType::Map(_, val) => format!(
            "{{\"type\": \"object\", \"additionalProperties\": {}}}",
            openapi_schema_for_type(val, known_types)
        ),
        ParsedType::Result(ok_ty, err_ty) => format!(
            "{{\"oneOf\": [{{\"type\": \"object\", \"properties\": {{\"ok\": {}}}, \"required\": [\"ok\"]}}, {{\"type\": \"object\", \"properties\": {{\"err\": {}}}, \"required\": [\"err\"]}}]}}",
            openapi_schema_for_type(ok_ty, known_types),
            openapi_schema_for_type(err_ty, known_types)
        ),
        ParsedType::Generic(_) => "{}".to_string(),
        ParsedType::Named(name) => {
            if known_types.contains(name) {
                format!(
                    "{{\"$ref\": {}}}",
                    escape_json_str(&format!("#/components/schemas/{}", name))
                )
            } else {
                format!(
                    "{{\"type\": \"string\", \"x-gift-type\": {}}}",
                    escape_json_str(name)
                )
            }
        }
    }
}

fn build_openapi_object_schema(
    fields: &[ContractField],
    generics: &[String],
    known_types: &BTreeSet<String>,
) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str("        \"type\": \"object\",\n");
    s.push_str("        \"additionalProperties\": false,\n");
    s.push_str("        \"properties\": {");
    if !fields.is_empty() {
        s.push('\n');
        for (idx, field) in fields.iter().enumerate() {
            let parsed = parse_gift_type(&field.gift_type, generics);
            let field_schema = openapi_schema_for_type(&parsed, known_types);
            let comma = if idx + 1 < fields.len() { "," } else { "" };
            let _ = writeln!(
                s,
                "          {}: {}{}",
                escape_json_str(&field.name),
                field_schema,
                comma
            );
        }
        s.push_str("        }");
    } else {
        s.push('}');
    }
    if !fields.is_empty() {
        s.push_str(",\n        \"required\": [");
        for (idx, field) in fields.iter().enumerate() {
            if idx > 0 {
                s.push_str(", ");
            }
            s.push_str(&escape_json_str(&field.name));
        }
        s.push(']');
    }
    s.push_str("\n      }");
    s
}

fn emit_openapi_3_1_json(ir: &ContractIr, known_types: &BTreeSet<String>) -> String {
    let mut paths: BTreeMap<String, String> = BTreeMap::new();
    let mut schemas: BTreeMap<String, String> = BTreeMap::new();

    // User-defined types
    for ty in &ir.types {
        match ty.kind {
            TypeDeclKind::Struct => {
                schemas.insert(
                    ty.name.clone(),
                    build_openapi_object_schema(&ty.members, &[], known_types),
                );
            }
            TypeDeclKind::Enum => {
                let mut enum_json = String::new();
                enum_json.push_str("{\n        \"type\": \"string\",\n        \"enum\": [");
                for (idx, variant) in ty.members.iter().enumerate() {
                    if idx > 0 {
                        enum_json.push_str(", ");
                    }
                    enum_json.push_str(&escape_json_str(&variant.name));
                }
                enum_json.push_str("]\n      }");
                schemas.insert(ty.name.clone(), enum_json);
            }
        }
    }

    // Designs: State schemas + Event request schemas + Event POST paths
    for design in &ir.designs {
        let state_schema_name = format!("{}State", design.name);
        schemas.insert(
            state_schema_name.clone(),
            build_openapi_object_schema(&design.states, &[], known_types),
        );

        let design_slug = to_snake_case(&design.name);
        for ev in &design.events {
            let req_schema_name = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
            schemas.insert(
                req_schema_name.clone(),
                build_openapi_object_schema(&ev.params, &[], known_types),
            );

            let endpoint = format!(
                "/designs/{}/events/{}",
                design_slug,
                to_snake_case(&ev.name)
            );
            let op_id = format!("{}_{}", design.name, ev.name);
            let summary = format!("Dispatch {} event on {}", ev.name, design.name);
            let guard_extra = match &ev.guard {
                Some(g) => format!(",\n        \"x-gift-guard\": {}", escape_json_str(g)),
                None => String::new(),
            };

            let path_body = format!(
                "{{\n      \"post\": {{\n        \"operationId\": {},\n        \"summary\": {},\n        \"tags\": [{}]{},\n        \"requestBody\": {{\n          \"required\": true,\n          \"content\": {{\n            \"application/json\": {{\n              \"schema\": {{\"$ref\": {}}}\n            }}\n          }}\n        }},\n        \"responses\": {{\n          \"200\": {{\n            \"description\": {},\n            \"content\": {{\n              \"application/json\": {{\n                \"schema\": {{\"$ref\": {}}}\n              }}\n            }}\n          }}\n        }}\n      }}\n    }}",
                escape_json_str(&op_id),
                escape_json_str(&summary),
                escape_json_str(&design.name),
                guard_extra,
                escape_json_str(&format!("#/components/schemas/{}", req_schema_name)),
                escape_json_str(&format!("Updated {} state", design.name)),
                escape_json_str(&format!("#/components/schemas/{}", state_schema_name)),
            );
            paths.insert(endpoint, path_body);
        }
    }

    // Functions: Request/Response schemas + Function POST paths
    for func in &ir.functions {
        let pascal_fn = to_pascal_case(&func.name);
        let req_schema_name = format!("{}Request", pascal_fn);
        let resp_schema_name = format!("{}Response", pascal_fn);

        schemas.insert(
            req_schema_name.clone(),
            build_openapi_object_schema(&func.params, &func.generics, known_types),
        );

        let ret_fields = vec![ContractField {
            name: "result".to_string(),
            gift_type: func.return_type.clone(),
        }];
        schemas.insert(
            resp_schema_name.clone(),
            build_openapi_object_schema(&ret_fields, &func.generics, known_types),
        );

        let endpoint = format!("/functions/{}", to_snake_case(&func.name));
        let op_id = format!("fn_{}", to_snake_case(&func.name));
        let summary = format!("Invoke Gift function {}", func.name);

        let path_body = format!(
            "{{\n      \"post\": {{\n        \"operationId\": {},\n        \"summary\": {},\n        \"tags\": [\"Functions\"],\n        \"requestBody\": {{\n          \"required\": true,\n          \"content\": {{\n            \"application/json\": {{\n              \"schema\": {{\"$ref\": {}}}\n            }}\n          }}\n        }},\n        \"responses\": {{\n          \"200\": {{\n            \"description\": {},\n            \"content\": {{\n              \"application/json\": {{\n                \"schema\": {{\"$ref\": {}}}\n              }}\n            }}\n          }}\n        }}\n      }}\n    }}",
            escape_json_str(&op_id),
            escape_json_str(&summary),
            escape_json_str(&format!("#/components/schemas/{}", req_schema_name)),
            escape_json_str(&format!("Result of {}", func.name)),
            escape_json_str(&format!("#/components/schemas/{}", resp_schema_name)),
        );
        paths.insert(endpoint, path_body);
    }

    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"openapi\": \"3.1.0\",\n");
    out.push_str("  \"info\": {\n");
    let _ = writeln!(
        out,
        "    \"title\": {},",
        escape_json_str(&format!("{} API", ir.project_name))
    );
    out.push_str("    \"version\": \"1.0.0\",\n");
    out.push_str("    \"x-gift-generator\": \"giftc bindgen\"\n");
    out.push_str("  },\n");

    // Emit paths
    out.push_str("  \"paths\": {");
    if !paths.is_empty() {
        out.push('\n');
        let total = paths.len();
        for (idx, (endpoint, body)) in paths.into_iter().enumerate() {
            let comma = if idx + 1 < total { "," } else { "" };
            let _ = writeln!(out, "    {}: {}{}", escape_json_str(&endpoint), body, comma);
        }
        out.push_str("  },\n");
    } else {
        out.push_str("},\n");
    }

    // Emit components.schemas
    out.push_str("  \"components\": {\n");
    out.push_str("    \"schemas\": {");
    if !schemas.is_empty() {
        out.push('\n');
        let total = schemas.len();
        for (idx, (schema_name, schema_body)) in schemas.into_iter().enumerate() {
            let comma = if idx + 1 < total { "," } else { "" };
            let _ = writeln!(
                out,
                "      {}: {}{}",
                escape_json_str(&schema_name),
                schema_body,
                comma
            );
        }
        out.push_str("    }\n");
    } else {
        out.push_str("}\n");
    }
    out.push_str("  }\n");
    out.push_str("}\n");
    out
}

// ============================================================================
// 2. Protobuf v3 Emitter
// ============================================================================

fn proto_scalar_for_map_key(ty: &ParsedType) -> &'static str {
    match ty {
        ParsedType::Int | ParsedType::Duration => "int64",
        ParsedType::UInt => "uint64",
        ParsedType::Bool => "bool",
        _ => "string",
    }
}

fn proto_type_for(ty: &ParsedType, known_types: &BTreeSet<String>) -> String {
    match ty {
        ParsedType::Int | ParsedType::Duration => "int64".to_string(),
        ParsedType::UInt => "uint64".to_string(),
        ParsedType::Float => "double".to_string(),
        ParsedType::Decimal | ParsedType::Str | ParsedType::Generic(_) => "string".to_string(),
        ParsedType::Bool => "bool".to_string(),
        ParsedType::Bytes => "bytes".to_string(),
        ParsedType::Unit => "string".to_string(),
        ParsedType::Option(inner) => {
            format!("optional {}", proto_singular_type(inner, known_types))
        }
        ParsedType::List(inner) => {
            format!("repeated {}", proto_singular_type(inner, known_types))
        }
        ParsedType::Map(k, v) => format!(
            "map<{}, {}>",
            proto_scalar_for_map_key(k),
            proto_singular_type(v, known_types)
        ),
        ParsedType::Result(_, _) => "string".to_string(),
        ParsedType::Named(name) => {
            if known_types.contains(name) {
                name.clone()
            } else {
                "string".to_string()
            }
        }
    }
}

fn proto_singular_type(ty: &ParsedType, known_types: &BTreeSet<String>) -> String {
    match ty {
        ParsedType::Option(inner) | ParsedType::List(inner) => {
            proto_singular_type(inner, known_types)
        }
        ParsedType::Map(_, _) | ParsedType::Result(_, _) => "string".to_string(),
        other => proto_type_for(other, known_types),
    }
}

fn emit_protobuf_v3(ir: &ContractIr, known_types: &BTreeSet<String>) -> String {
    let mut out = String::new();
    let pkg = to_snake_case(&ir.project_name);

    out.push_str("syntax = \"proto3\";\n\n");
    let _ = writeln!(out, "package {};\n", pkg);
    let _ = writeln!(
        out,
        "// Generated by giftc bindgen for {} — DO NOT EDIT\n",
        ir.project_name
    );

    // User-defined types
    for ty in &ir.types {
        match ty.kind {
            TypeDeclKind::Enum => {
                let prefix = to_screaming_snake_case(&ty.name);
                let _ = writeln!(out, "enum {} {{", ty.name);
                let _ = writeln!(out, "  {}_UNSPECIFIED = 0;", prefix);
                for (idx, variant) in ty.members.iter().enumerate() {
                    let _ = writeln!(
                        out,
                        "  {}_{} = {};",
                        prefix,
                        to_screaming_snake_case(&variant.name),
                        idx + 1
                    );
                }
                out.push_str("}\n\n");
            }
            TypeDeclKind::Struct => {
                let _ = writeln!(out, "message {} {{", ty.name);
                for (idx, field) in ty.members.iter().enumerate() {
                    let parsed = parse_gift_type(&field.gift_type, &[]);
                    let pty = proto_type_for(&parsed, known_types);
                    let _ = writeln!(
                        out,
                        "  {} {} = {};",
                        pty,
                        to_snake_case(&field.name),
                        idx + 1
                    );
                }
                out.push_str("}\n\n");
            }
        }
    }

    // Design state machines -> State message + Event Request messages + Service
    for design in &ir.designs {
        let state_msg = format!("{}State", design.name);
        let _ = writeln!(out, "message {} {{", state_msg);
        for (idx, st) in design.states.iter().enumerate() {
            let parsed = parse_gift_type(&st.gift_type, &[]);
            let pty = proto_type_for(&parsed, known_types);
            let _ = writeln!(out, "  {} {} = {};", pty, to_snake_case(&st.name), idx + 1);
        }
        out.push_str("}\n\n");

        for ev in &design.events {
            let req_msg = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
            let _ = writeln!(out, "message {} {{", req_msg);
            for (idx, param) in ev.params.iter().enumerate() {
                let parsed = parse_gift_type(&param.gift_type, &[]);
                let pty = proto_type_for(&parsed, known_types);
                let _ = writeln!(
                    out,
                    "  {} {} = {};",
                    pty,
                    to_snake_case(&param.name),
                    idx + 1
                );
            }
            out.push_str("}\n\n");
        }

        let _ = writeln!(out, "service {}Service {{", design.name);
        for ev in &design.events {
            let rpc_name = to_pascal_case(&ev.name);
            let req_msg = format!("{}{}Request", design.name, rpc_name);
            let _ = writeln!(
                out,
                "  rpc {}({}) returns ({});",
                rpc_name, req_msg, state_msg
            );
        }
        out.push_str("}\n\n");
    }

    // Functions -> Request/Response messages + FunctionsService
    if !ir.functions.is_empty() {
        for func in &ir.functions {
            let pascal_fn = to_pascal_case(&func.name);
            let _ = writeln!(out, "message {}Request {{", pascal_fn);
            for (idx, param) in func.params.iter().enumerate() {
                let parsed = parse_gift_type(&param.gift_type, &func.generics);
                let pty = proto_type_for(&parsed, known_types);
                let _ = writeln!(
                    out,
                    "  {} {} = {};",
                    pty,
                    to_snake_case(&param.name),
                    idx + 1
                );
            }
            out.push_str("}\n\n");

            let ret_parsed = parse_gift_type(&func.return_type, &func.generics);
            let _ = writeln!(out, "message {}Response {{", pascal_fn);
            if ret_parsed != ParsedType::Unit {
                let pty = proto_type_for(&ret_parsed, known_types);
                let _ = writeln!(out, "  {} result = 1;", pty);
            }
            out.push_str("}\n\n");
        }

        let _ = writeln!(
            out,
            "service {}FunctionsService {{",
            to_pascal_case(&ir.project_name)
        );
        for func in &ir.functions {
            let pascal_fn = to_pascal_case(&func.name);
            let _ = writeln!(
                out,
                "  rpc {}({}Request) returns ({}Response);",
                pascal_fn, pascal_fn, pascal_fn
            );
        }
        out.push_str("}\n");
    }

    out
}

// ============================================================================
// 3. TypeScript `.d.ts` Emitter
// ============================================================================

fn ts_type_for(ty: &ParsedType, known_types: &BTreeSet<String>) -> String {
    match ty {
        ParsedType::Int | ParsedType::UInt | ParsedType::Float | ParsedType::Duration => {
            "number".to_string()
        }
        ParsedType::Decimal | ParsedType::Str => "string".to_string(),
        ParsedType::Bool => "boolean".to_string(),
        ParsedType::Bytes => "Uint8Array".to_string(),
        ParsedType::Unit => "void".to_string(),
        ParsedType::Option(inner) => format!("{} | null", ts_type_for(inner, known_types)),
        ParsedType::List(inner) => {
            let inner_ts = ts_type_for(inner, known_types);
            if inner_ts.contains(' ') {
                format!("readonly ({})[]", inner_ts)
            } else {
                format!("readonly {}[]", inner_ts)
            }
        }
        ParsedType::Map(k, v) => format!(
            "Record<{}, {}>",
            ts_type_for(k, known_types),
            ts_type_for(v, known_types)
        ),
        ParsedType::Result(ok_ty, err_ty) => format!(
            "{{ readonly ok: {} }} | {{ readonly err: {} }}",
            ts_type_for(ok_ty, known_types),
            ts_type_for(err_ty, known_types)
        ),
        ParsedType::Generic(g) => g.clone(),
        ParsedType::Named(name) => {
            if known_types.contains(name) {
                name.clone()
            } else {
                "unknown".to_string()
            }
        }
    }
}

fn emit_typescript_dts(ir: &ContractIr, known_types: &BTreeSet<String>) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated by giftc bindgen for {} — DO NOT EDIT\n",
        ir.project_name
    );

    // User-defined types
    for ty in &ir.types {
        match ty.kind {
            TypeDeclKind::Enum => {
                let variants: Vec<String> = ty
                    .members
                    .iter()
                    .map(|v| format!("\"{}\"", v.name))
                    .collect();
                let union = if variants.is_empty() {
                    "never".to_string()
                } else {
                    variants.join(" | ")
                };
                let _ = writeln!(out, "export type {} = {};\n", ty.name, union);
            }
            TypeDeclKind::Struct => {
                let _ = writeln!(out, "export interface {} {{", ty.name);
                for field in &ty.members {
                    let parsed = parse_gift_type(&field.gift_type, &[]);
                    let _ = writeln!(
                        out,
                        "  readonly {}: {};",
                        field.name,
                        ts_type_for(&parsed, known_types)
                    );
                }
                out.push_str("}\n\n");
            }
        }
    }

    // Design state machines -> State interface + Event Request interfaces + Event union + Client
    for design in &ir.designs {
        let state_iface = format!("{}State", design.name);
        let _ = writeln!(out, "export interface {} {{", state_iface);
        for st in &design.states {
            let parsed = parse_gift_type(&st.gift_type, &[]);
            let _ = writeln!(
                out,
                "  readonly {}: {};",
                st.name,
                ts_type_for(&parsed, known_types)
            );
        }
        out.push_str("}\n\n");

        for ev in &design.events {
            let req_iface = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
            let _ = writeln!(out, "export interface {} {{", req_iface);
            for param in &ev.params {
                let parsed = parse_gift_type(&param.gift_type, &[]);
                let _ = writeln!(
                    out,
                    "  readonly {}: {};",
                    param.name,
                    ts_type_for(&parsed, known_types)
                );
            }
            out.push_str("}\n\n");
        }

        if design.events.is_empty() {
            let _ = writeln!(out, "export type {}Event = never;\n", design.name);
        } else {
            let _ = writeln!(out, "export type {}Event =", design.name);
            for (idx, ev) in design.events.iter().enumerate() {
                let req_iface = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
                let semi = if idx + 1 == design.events.len() {
                    ";"
                } else {
                    ""
                };
                let _ = writeln!(
                    out,
                    "  | {{ readonly type: \"{}\"; readonly payload: {} }}{}",
                    ev.name, req_iface, semi
                );
            }
            out.push('\n');
        }

        let _ = writeln!(out, "export interface {}Client {{", design.name);
        for ev in &design.events {
            let method = sanitize_ts_ident(&ev.name);
            let req_iface = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
            let _ = writeln!(
                out,
                "  {}(req: {}): Promise<{}>;",
                method, req_iface, state_iface
            );
        }
        out.push_str("}\n\n");
    }

    // Functions -> Request/Response interfaces + Project Functions Client
    if !ir.functions.is_empty() {
        for func in &ir.functions {
            let pascal_fn = to_pascal_case(&func.name);
            let type_params = if func.generics.is_empty() {
                String::new()
            } else {
                format!("<{}>", func.generics.join(", "))
            };
            let _ = writeln!(
                out,
                "export interface {}Request{} {{",
                pascal_fn, type_params
            );
            for param in &func.params {
                let parsed = parse_gift_type(&param.gift_type, &func.generics);
                let _ = writeln!(
                    out,
                    "  readonly {}: {};",
                    param.name,
                    ts_type_for(&parsed, known_types)
                );
            }
            out.push_str("}\n\n");

            let ret_parsed = parse_gift_type(&func.return_type, &func.generics);
            let _ = writeln!(
                out,
                "export interface {}Response{} {{",
                pascal_fn, type_params
            );
            let _ = writeln!(
                out,
                "  readonly result: {};",
                ts_type_for(&ret_parsed, known_types)
            );
            out.push_str("}\n\n");
        }

        let _ = writeln!(
            out,
            "export interface {}Client {{",
            to_pascal_case(&ir.project_name)
        );
        for func in &ir.functions {
            let method = sanitize_ts_ident(&func.name);
            let type_params = if func.generics.is_empty() {
                String::new()
            } else {
                format!("<{}>", func.generics.join(", "))
            };
            let params_rendered: Vec<String> = func
                .params
                .iter()
                .map(|p| {
                    let parsed = parse_gift_type(&p.gift_type, &func.generics);
                    format!(
                        "{}: {}",
                        sanitize_ts_ident(&p.name),
                        ts_type_for(&parsed, known_types)
                    )
                })
                .collect();
            let ret_parsed = parse_gift_type(&func.return_type, &func.generics);
            let _ = writeln!(
                out,
                "  {}{}({}): Promise<{}>;",
                method,
                type_params,
                params_rendered.join(", "),
                ts_type_for(&ret_parsed, known_types)
            );
        }
        out.push_str("}\n");
    }

    out
}

// ============================================================================
// 4. Python 3.11+ `@dataclass(frozen=True)` Emitter
// ============================================================================

fn python_type_for(ty: &ParsedType, known_types: &BTreeSet<String>) -> String {
    match ty {
        ParsedType::Int | ParsedType::UInt | ParsedType::Duration => "int".to_string(),
        ParsedType::Float => "float".to_string(),
        ParsedType::Decimal | ParsedType::Str => "str".to_string(),
        ParsedType::Bool => "bool".to_string(),
        ParsedType::Bytes => "bytes".to_string(),
        ParsedType::Unit => "None".to_string(),
        ParsedType::Option(inner) => format!("{} | None", python_type_for(inner, known_types)),
        ParsedType::List(inner) => format!("list[{}]", python_type_for(inner, known_types)),
        ParsedType::Map(k, v) => format!(
            "dict[{}, {}]",
            python_type_for(k, known_types),
            python_type_for(v, known_types)
        ),
        ParsedType::Result(ok_ty, err_ty) => format!(
            "{} | {}",
            python_type_for(ok_ty, known_types),
            python_type_for(err_ty, known_types)
        ),
        ParsedType::Generic(_) => "Any".to_string(),
        ParsedType::Named(name) => {
            if known_types.contains(name) {
                name.clone()
            } else {
                "Any".to_string()
            }
        }
    }
}

fn emit_python_typed_py(ir: &ContractIr, known_types: &BTreeSet<String>) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Generated by giftc bindgen for {} — DO NOT EDIT",
        ir.project_name
    );
    out.push_str("from __future__ import annotations\n\n");
    out.push_str("from dataclasses import dataclass\n");
    if ir.types.iter().any(|t| t.kind == TypeDeclKind::Enum) {
        out.push_str("from enum import Enum\n");
    }
    out.push_str("from typing import Any, Protocol\n\n");

    // User-defined types
    for ty in &ir.types {
        match ty.kind {
            TypeDeclKind::Enum => {
                let _ = writeln!(out, "class {}(str, Enum):", ty.name);
                if ty.members.is_empty() {
                    out.push_str("    pass\n\n");
                } else {
                    for variant in &ty.members {
                        let _ = writeln!(
                            out,
                            "    {} = \"{}\"",
                            to_screaming_snake_case(&variant.name),
                            variant.name
                        );
                    }
                    out.push('\n');
                }
            }
            TypeDeclKind::Struct => {
                out.push_str("@dataclass(frozen=True)\n");
                let _ = writeln!(out, "class {}:", ty.name);
                if ty.members.is_empty() {
                    out.push_str("    pass\n\n");
                } else {
                    for field in &ty.members {
                        let parsed = parse_gift_type(&field.gift_type, &[]);
                        let _ = writeln!(
                            out,
                            "    {}: {}",
                            sanitize_python_ident(&field.name),
                            python_type_for(&parsed, known_types)
                        );
                    }
                    out.push('\n');
                }
            }
        }
    }

    // Design state machines -> State dataclass + Event Request dataclasses + Client Protocol
    for design in &ir.designs {
        let state_cls = format!("{}State", design.name);
        out.push_str("@dataclass(frozen=True)\n");
        let _ = writeln!(out, "class {}:", state_cls);
        if design.states.is_empty() {
            out.push_str("    pass\n\n");
        } else {
            for st in &design.states {
                let parsed = parse_gift_type(&st.gift_type, &[]);
                let _ = writeln!(
                    out,
                    "    {}: {}",
                    sanitize_python_ident(&st.name),
                    python_type_for(&parsed, known_types)
                );
            }
            out.push('\n');
        }

        for ev in &design.events {
            let req_cls = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
            out.push_str("@dataclass(frozen=True)\n");
            let _ = writeln!(out, "class {}:", req_cls);
            if ev.params.is_empty() {
                out.push_str("    pass\n\n");
            } else {
                for param in &ev.params {
                    let parsed = parse_gift_type(&param.gift_type, &[]);
                    let _ = writeln!(
                        out,
                        "    {}: {}",
                        sanitize_python_ident(&param.name),
                        python_type_for(&parsed, known_types)
                    );
                }
                out.push('\n');
            }
        }

        let _ = writeln!(out, "class {}Client(Protocol):", design.name);
        if design.events.is_empty() {
            out.push_str("    ...\n\n");
        } else {
            for ev in &design.events {
                let method = sanitize_python_ident(&ev.name);
                let req_cls = format!("{}{}Request", design.name, to_pascal_case(&ev.name));
                let _ = writeln!(
                    out,
                    "    def {}(self, req: {}) -> {}: ...",
                    method, req_cls, state_cls
                );
            }
            out.push('\n');
        }
    }

    // Functions -> Request/Response dataclasses + FunctionsClient Protocol
    if !ir.functions.is_empty() {
        for func in &ir.functions {
            let pascal_fn = to_pascal_case(&func.name);
            out.push_str("@dataclass(frozen=True)\n");
            let _ = writeln!(out, "class {}Request:", pascal_fn);
            if func.params.is_empty() {
                out.push_str("    pass\n\n");
            } else {
                for param in &func.params {
                    let parsed = parse_gift_type(&param.gift_type, &func.generics);
                    let _ = writeln!(
                        out,
                        "    {}: {}",
                        sanitize_python_ident(&param.name),
                        python_type_for(&parsed, known_types)
                    );
                }
                out.push('\n');
            }

            let ret_parsed = parse_gift_type(&func.return_type, &func.generics);
            out.push_str("@dataclass(frozen=True)\n");
            let _ = writeln!(out, "class {}Response:", pascal_fn);
            let _ = writeln!(
                out,
                "    result: {}",
                python_type_for(&ret_parsed, known_types)
            );
            out.push('\n');
        }

        let _ = writeln!(
            out,
            "class {}Client(Protocol):",
            to_pascal_case(&ir.project_name)
        );
        for func in &ir.functions {
            let method = sanitize_python_ident(&func.name);
            let mut params = vec!["self".to_string()];
            for param in &func.params {
                let parsed = parse_gift_type(&param.gift_type, &func.generics);
                params.push(format!(
                    "{}: {}",
                    sanitize_python_ident(&param.name),
                    python_type_for(&parsed, known_types)
                ));
            }
            let ret_parsed = parse_gift_type(&func.return_type, &func.generics);
            let _ = writeln!(
                out,
                "    def {}({}) -> {}: ...",
                method,
                params.join(", "),
                python_type_for(&ret_parsed, known_types)
            );
        }
    }

    out
}

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    /// Strict pure-`std` recursive-descent JSON validator to verify that the
    /// emitted OpenAPI 3.1.0 JSON is 100% syntactically valid RFC 8259 JSON.
    struct JsonValidator<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> JsonValidator<'a> {
        fn new(src: &'a str) -> Self {
            Self {
                bytes: src.as_bytes(),
                pos: 0,
            }
        }

        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
        }

        fn validate_all(&mut self) -> Result<(), String> {
            self.validate_value()?;
            self.skip_ws();
            if self.pos != self.bytes.len() {
                return Err(format!("trailing bytes at offset {}", self.pos));
            }
            Ok(())
        }

        fn validate_value(&mut self) -> Result<(), String> {
            self.skip_ws();
            let &b = self
                .bytes
                .get(self.pos)
                .ok_or_else(|| "unexpected EOF".to_string())?;
            match b {
                b'{' => self.validate_object(),
                b'[' => self.validate_array(),
                b'"' => self.validate_string(),
                b't' => self.expect_literal(b"true"),
                b'f' => self.expect_literal(b"false"),
                b'n' => self.expect_literal(b"null"),
                b'-' | b'0'..=b'9' => self.validate_number(),
                _ => Err(format!(
                    "unexpected byte {} at offset {}",
                    b as char, self.pos
                )),
            }
        }

        fn expect_literal(&mut self, lit: &[u8]) -> Result<(), String> {
            if self.bytes[self.pos..].starts_with(lit) {
                self.pos += lit.len();
                Ok(())
            } else {
                Err(format!("expected literal at offset {}", self.pos))
            }
        }

        fn validate_string(&mut self) -> Result<(), String> {
            if self.bytes.get(self.pos) != Some(&b'"') {
                return Err(format!("expected '\"' at offset {}", self.pos));
            }
            self.pos += 1;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'"' {
                    self.pos += 1;
                    return Ok(());
                }
                if b == b'\\' {
                    self.pos += 2;
                    continue;
                }
                if b < 0x20 {
                    return Err(format!("unescaped control char at offset {}", self.pos));
                }
                self.pos += 1;
            }
            Err("unterminated string".to_string())
        }

        fn validate_number(&mut self) -> Result<(), String> {
            if self.bytes.get(self.pos) == Some(&b'-') {
                self.pos += 1;
            }
            let start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == start {
                return Err(format!("invalid number at offset {}", self.pos));
            }
            if self.bytes.get(self.pos) == Some(&b'.') {
                self.pos += 1;
                while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                    self.pos += 1;
                }
            }
            Ok(())
        }

        fn validate_array(&mut self) -> Result<(), String> {
            self.pos += 1; // '['
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b']') {
                self.pos += 1;
                return Ok(());
            }
            loop {
                self.validate_value()?;
                self.skip_ws();
                match self.bytes.get(self.pos) {
                    Some(&b',') => {
                        self.pos += 1;
                    }
                    Some(&b']') => {
                        self.pos += 1;
                        return Ok(());
                    }
                    _ => return Err(format!("expected ',' or ']' at offset {}", self.pos)),
                }
            }
        }

        fn validate_object(&mut self) -> Result<(), String> {
            self.pos += 1; // '{'
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b'}') {
                self.pos += 1;
                return Ok(());
            }
            loop {
                self.skip_ws();
                self.validate_string()?;
                self.skip_ws();
                if self.bytes.get(self.pos) != Some(&b':') {
                    return Err(format!("expected ':' at offset {}", self.pos));
                }
                self.pos += 1;
                self.validate_value()?;
                self.skip_ws();
                match self.bytes.get(self.pos) {
                    Some(&b',') => {
                        self.pos += 1;
                    }
                    Some(&b'}') => {
                        self.pos += 1;
                        return Ok(());
                    }
                    _ => return Err(format!("expected ',' or '}}' at offset {}", self.pos)),
                }
            }
        }
    }

    fn sample_vault_files() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert(
            "src/vault.gift".to_string(),
            r#"
module app.vault;

type TxKind = Deposit | Withdraw;
type LedgerEntry = { account: Str, delta: Int, kind: TxKind };

design VaultEngine {
    state balance: Int = 1000;
    state frozen: Bool = false;

    on Deposit(amt: Int, memo: Option<Str>) when amt > 0 {
        balance = balance +? amt;
    }

    on Withdraw(amt: Int) when amt > 0 && amt <= balance {
        balance = balance -? amt;
    }

    spec conserves balance;
}

fn compute_fee(amount: Int, bps: Int, tags: List<Str>) -> Int with Db {
    return amount *? bps;
}

fn identity<T>(value: T) -> T {
    return value;
}
"#
            .to_string(),
        );
        files
    }

    #[test]
    fn test_openapi_3_1_json_valid_and_complete() {
        let files = sample_vault_files();
        let bundle = generate_polyglot_contracts("vault-core", &files);

        JsonValidator::new(&bundle.openapi_3_1_json)
            .validate_all()
            .expect("OpenAPI 3.1.0 output must be strictly valid JSON");

        assert!(bundle.openapi_3_1_json.contains("\"openapi\": \"3.1.0\""));
        assert!(bundle.openapi_3_1_json.contains("\"paths\": {"));
        assert!(
            bundle
                .openapi_3_1_json
                .contains("\"/designs/vault_engine/events/deposit\"")
        );
        assert!(
            bundle
                .openapi_3_1_json
                .contains("\"/designs/vault_engine/events/withdraw\"")
        );
        assert!(
            bundle
                .openapi_3_1_json
                .contains("\"/functions/compute_fee\"")
        );
        assert!(bundle.openapi_3_1_json.contains("\"components\": {"));
        assert!(bundle.openapi_3_1_json.contains("\"schemas\": {"));
        assert!(bundle.openapi_3_1_json.contains("\"VaultEngineState\""));
        assert!(
            bundle
                .openapi_3_1_json
                .contains("\"VaultEngineDepositRequest\"")
        );
        assert!(bundle.openapi_3_1_json.contains("\"TxKind\""));
        assert!(bundle.openapi_3_1_json.contains("\"LedgerEntry\""));
    }

    #[test]
    fn test_protobuf_v3_messages_and_services() {
        let files = sample_vault_files();
        let bundle = generate_polyglot_contracts("vault-core", &files);

        assert!(bundle.protobuf_v3.starts_with("syntax = \"proto3\";"));
        assert!(bundle.protobuf_v3.contains("package vault_core;"));
        assert!(bundle.protobuf_v3.contains("enum TxKind {"));
        assert!(bundle.protobuf_v3.contains("TX_KIND_UNSPECIFIED = 0;"));
        assert!(bundle.protobuf_v3.contains("message LedgerEntry {"));
        assert!(bundle.protobuf_v3.contains("message VaultEngineState {"));
        assert!(bundle.protobuf_v3.contains("int64 balance = 1;"));
        assert!(bundle.protobuf_v3.contains("bool frozen = 2;"));
        assert!(
            bundle
                .protobuf_v3
                .contains("message VaultEngineDepositRequest {")
        );
        assert!(bundle.protobuf_v3.contains("optional string memo = 2;"));
        assert!(bundle.protobuf_v3.contains("service VaultEngineService {"));
        assert!(
            bundle
                .protobuf_v3
                .contains("rpc Deposit(VaultEngineDepositRequest) returns (VaultEngineState);")
        );
        assert!(
            bundle
                .protobuf_v3
                .contains("service VaultCoreFunctionsService {")
        );
        assert!(
            bundle
                .protobuf_v3
                .contains("rpc ComputeFee(ComputeFeeRequest) returns (ComputeFeeResponse);")
        );
    }

    #[test]
    fn test_typescript_dts_interfaces_and_clients() {
        let files = sample_vault_files();
        let bundle = generate_polyglot_contracts("vault-core", &files);

        assert!(
            bundle
                .typescript_dts
                .contains("export type TxKind = \"Deposit\" | \"Withdraw\";")
        );
        assert!(
            bundle
                .typescript_dts
                .contains("export interface LedgerEntry {")
        );
        assert!(
            bundle
                .typescript_dts
                .contains("export interface VaultEngineState {")
        );
        assert!(bundle.typescript_dts.contains("readonly balance: number;"));
        assert!(bundle.typescript_dts.contains("readonly frozen: boolean;"));
        assert!(
            bundle
                .typescript_dts
                .contains("readonly memo: string | null;")
        );
        assert!(
            bundle
                .typescript_dts
                .contains("export interface VaultEngineClient {")
        );
        assert!(
            bundle
                .typescript_dts
                .contains("deposit(req: VaultEngineDepositRequest): Promise<VaultEngineState>;")
        );
        assert!(
            bundle
                .typescript_dts
                .contains("export interface VaultCoreClient {")
        );
        assert!(bundle.typescript_dts.contains(
            "computeFee(amount: number, bps: number, tags: readonly string[]): Promise<number>;"
        ));
        assert!(
            bundle
                .typescript_dts
                .contains("identity<T>(value: T): Promise<T>;")
        );
    }

    #[test]
    fn test_python_3_11_frozen_dataclasses_and_protocols() {
        let files = sample_vault_files();
        let bundle = generate_polyglot_contracts("vault-core", &files);

        assert!(
            bundle
                .python_typed_py
                .contains("from __future__ import annotations")
        );
        assert!(
            bundle
                .python_typed_py
                .contains("from dataclasses import dataclass")
        );
        assert!(bundle.python_typed_py.contains("@dataclass(frozen=True)"));
        assert!(bundle.python_typed_py.contains("class TxKind(str, Enum):"));
        assert!(bundle.python_typed_py.contains("class VaultEngineState:"));
        assert!(bundle.python_typed_py.contains("    balance: int"));
        assert!(bundle.python_typed_py.contains("    frozen: bool"));
        assert!(bundle.python_typed_py.contains("    memo: str | None"));
        assert!(
            bundle
                .python_typed_py
                .contains("class VaultEngineClient(Protocol):")
        );
        assert!(bundle.python_typed_py.contains(
            "def deposit(self, req: VaultEngineDepositRequest) -> VaultEngineState: ..."
        ));
        assert!(
            bundle.python_typed_py.contains(
                "def compute_fee(self, amount: int, bps: int, tags: list[str]) -> int: ..."
            )
        );
    }

    #[test]
    fn test_strict_determinism_across_repeated_and_reordered_runs() {
        let mut files_a = BTreeMap::new();
        files_a.insert(
            "a_orders.gift".to_string(),
            r#"
design OrderMachine {
    state { total: Int = 0, paid: Int = 0 }
    on Pay(from: Int, amount: Int) when amount > 0 {
        paid = paid +? amount;
    }
    on Reset {
        paid = 0;
    }
}
fn settle(from: Int, to: Int) -> Bool {
    return true;
}
"#
            .to_string(),
        );
        files_a.insert(
            "b_risk.gift".to_string(),
            r#"
fn score(metrics: Map<Str, Int>) -> Int {
    return 100;
}
"#
            .to_string(),
        );
        files_a.insert(
            "gift.toml".to_string(),
            "[package]\nname = \"demo\"\n".to_string(),
        );

        let mut files_b = BTreeMap::new();
        files_b.insert(
            "gift.toml".to_string(),
            "[package]\nname = \"demo\"\n".to_string(),
        );
        files_b.insert(
            "b_risk.gift".to_string(),
            files_a.get("b_risk.gift").unwrap().clone(),
        );
        files_b.insert(
            "a_orders.gift".to_string(),
            files_a.get("a_orders.gift").unwrap().clone(),
        );

        let bundle_1 = generate_polyglot_contracts("acme-settlement", &files_a);
        let bundle_2 = generate_polyglot_contracts("acme-settlement", &files_b);

        assert_eq!(bundle_1, bundle_2);
        JsonValidator::new(&bundle_1.openapi_3_1_json)
            .validate_all()
            .expect("multi-file OpenAPI JSON must be valid");
        // Verify Python reserved keyword escaping (`from` -> `from_`)
        assert!(bundle_1.python_typed_py.contains("    from_: int"));
        // Verify zero-param event emits valid `pass` body in Python
        assert!(
            bundle_1
                .python_typed_py
                .contains("class OrderMachineResetRequest:\n    pass")
        );
    }

    #[test]
    fn test_empty_project_produces_valid_contracts() {
        let files = BTreeMap::new();
        let bundle = generate_polyglot_contracts("empty_app", &files);

        JsonValidator::new(&bundle.openapi_3_1_json)
            .validate_all()
            .expect("empty project OpenAPI JSON must still be valid");
        assert!(bundle.openapi_3_1_json.contains("\"openapi\": \"3.1.0\""));
        assert!(bundle.protobuf_v3.starts_with("syntax = \"proto3\";"));
        assert!(bundle.typescript_dts.contains("empty_app"));
        assert!(
            bundle
                .python_typed_py
                .contains("from __future__ import annotations")
        );
    }
}
