// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `ast_graph_extract`: Standalone, resilient, token-aware structural AST extractor
//! for multi-file Pure Unified Gift v1.0 projects.
//!
//! Guarantees:
//! - Pure `std` only (zero external crate or private `crate::lib` dependencies)
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero unordered maps/sets)
//! - Zero floating-point types or operations
//! - Resilient recursive-descent extraction over multi-line signatures, `module`, `use`,
//!   `type`/`struct`/`enum`, `design { state/on/when/spec/must/forbid/conserves }`,
//!   `fn<T>(...) -> ... with ...`, control flow (`if`/`match`/`for`/`while`/`loop`/`return`),
//!   call sites, and `///` doc comments without panicking on partial syntax.

use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Exported Engineering Model Structs
// ============================================================================

/// Complete extracted engineering model for a Gift v1.0 project or workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedProjectModel {
    pub project_name: String,
    pub modules: Vec<ExtractedModule>,
    pub workspace_members: Vec<String>,
    pub dependencies: BTreeMap<String, String>,
}

/// Structural AST extraction of a single `.gift` module file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedModule {
    pub path: String,
    pub module_name: String,
    pub imports: Vec<String>,
    pub types: Vec<ExtractedType>,
    pub designs: Vec<ExtractedDesign>,
    pub functions: Vec<ExtractedFn>,
}

/// Extracted `type`, `struct`, or `enum` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedType {
    pub name: String,
    pub kind: String,
    pub fields_or_variants: Vec<(String, String)>,
}

/// Extracted `design` state machine declaration with states, transitions, and invariants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedDesign {
    pub name: String,
    pub states: Vec<(String, String)>,
    pub transitions: Vec<ExtractedTransition>,
    pub invariants: Vec<String>,
}

/// Extracted `on <Event>(...) [when <guard>] { ... }` transition inside a `design`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedTransition {
    pub event: String,
    pub params: Vec<(String, String)>,
    pub guard: Option<String>,
    pub mutated_states: Vec<String>,
}

/// Extracted `fn` declaration with signature, effect/zone classification, call graph,
/// control-flow metrics, and static stack/fuel bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedFn {
    pub name: String,
    pub generics: Vec<String>,
    pub params: Vec<(String, String)>,
    pub return_ty: String,
    pub effects: Vec<String>,
    pub zone: String,
    pub calls: Vec<String>,
    pub branches: usize,
    pub loops: usize,
    pub est_stack_bytes: u64,
    pub est_fuel: u64,
}

// ============================================================================
// Public Entry Points
// ============================================================================

/// Extract a complete deterministic `ExtractedProjectModel` from a sorted map of
/// `(relative_path -> gift_source)` and an optional `gift.toml` manifest.
pub fn extract_project_model(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
) -> ExtractedProjectModel {
    let (workspace_members, dependencies) = match gift_toml {
        Some(toml_src) => parse_gift_toml_manifest(toml_src),
        None => (Vec::new(), BTreeMap::new()),
    };

    let mut modules = Vec::with_capacity(gift_files.len());
    for (path, source) in gift_files {
        modules.push(extract_module(path, source));
    }

    ExtractedProjectModel {
        project_name: project_name.to_string(),
        modules,
        workspace_members,
        dependencies,
    }
}

/// Extract structural AST information from a single `.gift` file.
pub fn extract_module(path: &str, source: &str) -> ExtractedModule {
    let tokens = tokenize(source);
    let mut parser = Parser::new(tokens);
    let mut extracted = parser.parse_module(path);
    if extracted.module_name.is_empty() {
        extracted.module_name = derive_module_name_from_path(path);
    }
    extracted
}

// ============================================================================
// Tokenizer (Resilient, Multi-line, Comment-Aware)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    Number(String),
    StrLit(String),
    CharLit(String),
    Sym(String),
    Eof,
}

fn tokenize(source: &str) -> Vec<TokenKind> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut idx = 0usize;
    let mut tokens = Vec::new();

    while idx < len {
        let b = bytes[idx];

        // Skip ASCII whitespace.
        if b.is_ascii_whitespace() {
            idx += 1;
            continue;
        }

        // Line comments (`//`, `///`, `//!`).
        if b == b'/' && idx + 1 < len && bytes[idx + 1] == b'/' {
            idx += 2;
            while idx < len && bytes[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }

        // Block comments (`/* ... */`), supporting arbitrary nesting.
        if b == b'/' && idx + 1 < len && bytes[idx + 1] == b'*' {
            idx += 2;
            let mut depth = 1usize;
            while idx < len && depth > 0 {
                if bytes[idx] == b'/' && idx + 1 < len && bytes[idx + 1] == b'*' {
                    depth += 1;
                    idx += 2;
                } else if bytes[idx] == b'*' && idx + 1 < len && bytes[idx + 1] == b'/' {
                    depth -= 1;
                    idx += 2;
                } else {
                    idx += 1;
                }
            }
            continue;
        }

        // String literal `"..."`.
        if b == b'"' {
            let start = idx;
            idx += 1;
            while idx < len {
                if bytes[idx] == b'\\' && idx + 1 < len {
                    idx += 2;
                } else if bytes[idx] == b'"' {
                    idx += 1;
                    break;
                } else {
                    idx += 1;
                }
            }
            let slice = &source[start..idx];
            tokens.push(TokenKind::StrLit(slice.to_string()));
            continue;
        }

        // Character literal `'a'` or `'\n'`.
        if b == b'\'' {
            let start = idx;
            idx += 1;
            if idx < len && bytes[idx] == b'\\' && idx + 1 < len {
                idx += 2;
            } else if idx < len {
                idx += 1;
            }
            if idx < len && bytes[idx] == b'\'' {
                idx += 1;
            }
            let slice = &source[start..idx];
            tokens.push(TokenKind::CharLit(slice.to_string()));
            continue;
        }

        // Identifiers and keywords.
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = idx;
            idx += 1;
            while idx < len && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_') {
                idx += 1;
            }
            tokens.push(TokenKind::Ident(source[start..idx].to_string()));
            continue;
        }

        // Numeric literals (decimal, hex, binary, octal, underscores, optional dot decimal).
        if b.is_ascii_digit() {
            let start = idx;
            idx += 1;
            while idx < len && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_') {
                idx += 1;
            }
            if idx + 1 < len && bytes[idx] == b'.' && bytes[idx + 1].is_ascii_digit() {
                idx += 1;
                while idx < len && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_') {
                    idx += 1;
                }
            }
            tokens.push(TokenKind::Number(source[start..idx].to_string()));
            continue;
        }

        // Multi-character operators and punctuation.
        if idx + 2 < len && &source[idx..idx + 3] == "..=" {
            tokens.push(TokenKind::Sym("..=".to_string()));
            idx += 3;
            continue;
        }

        if idx + 1 < len {
            let two = &source[idx..idx + 2];
            if matches!(
                two,
                "->" | "=>"
                    | "::"
                    | ".."
                    | "=="
                    | "!="
                    | "<="
                    | ">="
                    | "&&"
                    | "||"
                    | "+="
                    | "-="
                    | "*="
                    | "/="
                    | "%="
                    | "|>"
            ) {
                tokens.push(TokenKind::Sym(two.to_string()));
                idx += 2;
                continue;
            }
        }

        // Single-byte ASCII symbol or multi-byte UTF-8 character.
        if b.is_ascii() {
            tokens.push(TokenKind::Sym(source[idx..idx + 1].to_string()));
            idx += 1;
        } else {
            let ch = source[idx..].chars().next().unwrap_or('?');
            idx += ch.len_utf8();
            tokens.push(TokenKind::Sym(ch.to_string()));
        }
    }

    tokens.push(TokenKind::Eof);
    tokens
}

// ============================================================================
// Recursive-Descent Structural AST Extractor
// ============================================================================

struct Parser {
    tokens: Vec<TokenKind>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<TokenKind>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &TokenKind {
        self.tokens.get(self.pos).unwrap_or(&TokenKind::Eof)
    }

    fn peek_offset(&self, offset: usize) -> &TokenKind {
        self.tokens
            .get(self.pos.saturating_add(offset))
            .unwrap_or(&TokenKind::Eof)
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek(), TokenKind::Eof)
    }

    fn bump(&mut self) -> TokenKind {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len().saturating_sub(1) {
            self.pos += 1;
        }
        tok
    }

    fn is_ident(&self, expected: &str) -> bool {
        matches!(self.peek(), TokenKind::Ident(s) if s == expected)
    }

    fn eat_ident(&mut self, expected: &str) -> bool {
        if self.is_ident(expected) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn is_sym(&self, expected: &str) -> bool {
        matches!(self.peek(), TokenKind::Sym(s) if s == expected)
    }

    fn eat_sym(&mut self, expected: &str) -> bool {
        if self.is_sym(expected) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn take_ident(&mut self) -> Option<String> {
        if let TokenKind::Ident(name) = self.peek().clone() {
            self.bump();
            Some(name)
        } else {
            None
        }
    }

    fn is_top_level_starter(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::Ident(s)
                if matches!(
                    s.as_str(),
                    "module"
                        | "use"
                        | "pub"
                        | "type"
                        | "struct"
                        | "enum"
                        | "design"
                        | "fn"
                        | "effect"
                        | "spec"
                        | "handle"
                        | "extern"
                        | "async"
                        | "pure"
                )
        )
    }

    fn parse_module(&mut self, path: &str) -> ExtractedModule {
        let mut module_name = String::new();
        let mut imports = Vec::new();
        let mut seen_imports: BTreeSet<String> = BTreeSet::new();
        let mut types = Vec::new();
        let mut designs = Vec::new();
        let mut functions = Vec::new();

        while !self.at_eof() {
            let start_pos = self.pos;

            // Consume optional visibility / item modifiers.
            let mut is_extern = false;
            loop {
                if self.eat_ident("pub") {
                    // Optional visibility scope like `pub(crate)` or `pub(super)`.
                    if self.is_sym("(") {
                        let _ = self.collect_balanced("(", ")");
                    }
                } else if self.eat_ident("extern") {
                    is_extern = true;
                    // Optional ABI string like `extern "C"`.
                    if matches!(self.peek(), TokenKind::StrLit(_)) {
                        self.bump();
                    }
                } else if self.eat_ident("async") || self.eat_ident("pure") {
                    // Accepted modifier before `fn`.
                } else {
                    break;
                }
            }

            if self.eat_ident("module") {
                let parsed = self.parse_path_string();
                if !parsed.is_empty() && module_name.is_empty() {
                    module_name = parsed;
                }
                self.eat_sym(";");
            } else if self.eat_ident("use") {
                let import_str = self.parse_import_statement();
                if !import_str.is_empty() && seen_imports.insert(import_str.clone()) {
                    imports.push(import_str);
                }
            } else if self.eat_ident("struct") {
                if let Some(ty) = self.parse_struct_decl() {
                    types.push(ty);
                }
            } else if self.eat_ident("enum") {
                if let Some(ty) = self.parse_enum_decl() {
                    types.push(ty);
                }
            } else if self.eat_ident("type") {
                if let Some(ty) = self.parse_type_decl() {
                    types.push(ty);
                }
            } else if self.eat_ident("design") {
                if let Some(design) = self.parse_design_decl() {
                    designs.push(design);
                }
            } else if self.eat_ident("fn") {
                if let Some(func) = self.parse_fn_decl(is_extern) {
                    functions.push(func);
                }
            } else if self.eat_ident("effect") || self.eat_ident("spec") || self.eat_ident("handle")
            {
                self.skip_item_body();
            } else if self.pos == start_pos {
                // Resilient recovery: skip unrecognized token.
                self.bump();
            }
        }

        ExtractedModule {
            path: path.to_string(),
            module_name,
            imports,
            types,
            designs,
            functions,
        }
    }

    fn parse_path_string(&mut self) -> String {
        let mut parts = Vec::new();
        let mut sep = "::";
        if let Some(first) = self.take_ident() {
            parts.push(first);
        } else {
            return String::new();
        }
        loop {
            if self.eat_sym("::") {
                sep = "::";
                if let Some(next) = self.take_ident() {
                    parts.push(next);
                } else {
                    break;
                }
            } else if self.eat_sym(".") {
                sep = ".";
                if let Some(next) = self.take_ident() {
                    parts.push(next);
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        parts.join(sep)
    }

    fn parse_import_statement(&mut self) -> String {
        let mut toks = Vec::new();
        while !self.at_eof() {
            if self.eat_sym(";") {
                break;
            }
            if !toks.is_empty() && self.is_top_level_starter() {
                break;
            }
            if self.is_sym("{") {
                let inner = self.collect_balanced("{", "}");
                toks.push(TokenKind::Sym("{".to_string()));
                toks.extend(inner);
                toks.push(TokenKind::Sym("}".to_string()));
                self.eat_sym(";");
                break;
            }
            toks.push(self.bump());
        }
        format_tokens(&toks)
    }

    fn parse_generics_list(&mut self) -> Vec<String> {
        if !self.is_sym("<") {
            return Vec::new();
        }
        let inner = self.collect_balanced("<", ">");
        split_top_level(&inner, ",")
            .into_iter()
            .map(|slice| format_tokens(&slice))
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn parse_struct_decl(&mut self) -> Option<ExtractedType> {
        let name = self.take_ident()?;
        let _ = self.parse_generics_list();
        self.skip_where_clause();

        let fields = if self.is_sym("{") {
            let body = self.collect_balanced("{", "}");
            parse_named_fields(&body)
        } else if self.is_sym("(") {
            let body = self.collect_balanced("(", ")");
            self.eat_sym(";");
            parse_tuple_fields(&body)
        } else {
            self.eat_sym(";");
            Vec::new()
        };

        Some(ExtractedType {
            name,
            kind: "struct".to_string(),
            fields_or_variants: fields,
        })
    }

    fn parse_enum_decl(&mut self) -> Option<ExtractedType> {
        let name = self.take_ident()?;
        let _ = self.parse_generics_list();
        self.skip_where_clause();

        let variants = if self.is_sym("{") {
            let body = self.collect_balanced("{", "}");
            parse_enum_variants(&body)
        } else {
            self.eat_sym(";");
            Vec::new()
        };

        Some(ExtractedType {
            name,
            kind: "enum".to_string(),
            fields_or_variants: variants,
        })
    }

    fn parse_type_decl(&mut self) -> Option<ExtractedType> {
        let name = self.take_ident()?;
        let _ = self.parse_generics_list();
        self.skip_where_clause();

        // Direct struct-style `type Foo { a: i64, b: String }`.
        if self.is_sym("{") {
            let body = self.collect_balanced("{", "}");
            return Some(ExtractedType {
                name,
                kind: "struct".to_string(),
                fields_or_variants: parse_named_fields(&body),
            });
        }

        if !self.eat_sym("=") {
            self.eat_sym(";");
            return Some(ExtractedType {
                name,
                kind: "alias".to_string(),
                fields_or_variants: Vec::new(),
            });
        }

        // `type Foo = struct { ... }`
        if self.eat_ident("struct") {
            let fields = if self.is_sym("{") {
                let body = self.collect_balanced("{", "}");
                parse_named_fields(&body)
            } else {
                Vec::new()
            };
            self.eat_sym(";");
            return Some(ExtractedType {
                name,
                kind: "struct".to_string(),
                fields_or_variants: fields,
            });
        }

        // `type Foo = enum { ... }`
        if self.eat_ident("enum") {
            let variants = if self.is_sym("{") {
                let body = self.collect_balanced("{", "}");
                parse_enum_variants(&body)
            } else {
                Vec::new()
            };
            self.eat_sym(";");
            return Some(ExtractedType {
                name,
                kind: "enum".to_string(),
                fields_or_variants: variants,
            });
        }

        // `type Foo = { a: i64, b: String }`
        if self.is_sym("{") {
            let body = self.collect_balanced("{", "}");
            self.eat_sym(";");
            return Some(ExtractedType {
                name,
                kind: "struct".to_string(),
                fields_or_variants: parse_named_fields(&body),
            });
        }

        // Collect right-hand side up to `;` or next top-level starter.
        let mut rhs = Vec::new();
        while !self.at_eof() {
            if self.eat_sym(";") {
                break;
            }
            if !rhs.is_empty() && self.is_top_level_starter() {
                break;
            }
            if self.is_sym("{") {
                let inner = self.collect_balanced("{", "}");
                rhs.push(TokenKind::Sym("{".to_string()));
                rhs.extend(inner);
                rhs.push(TokenKind::Sym("}".to_string()));
            } else if self.is_sym("(") {
                let inner = self.collect_balanced("(", ")");
                rhs.push(TokenKind::Sym("(".to_string()));
                rhs.extend(inner);
                rhs.push(TokenKind::Sym(")".to_string()));
            } else {
                rhs.push(self.bump());
            }
        }

        // Pipe-delimited sum type: `type Status = Active | Paused(u64) | Closed`.
        let has_pipe = rhs
            .iter()
            .any(|t| matches!(t, TokenKind::Sym(s) if s == "|"));
        if has_pipe {
            let variants = parse_pipe_variants(&rhs);
            return Some(ExtractedType {
                name,
                kind: "enum".to_string(),
                fields_or_variants: variants,
            });
        }

        let target = format_tokens(&rhs);
        let fields_or_variants = if target.is_empty() {
            Vec::new()
        } else {
            vec![("target".to_string(), target)]
        };

        Some(ExtractedType {
            name,
            kind: "alias".to_string(),
            fields_or_variants,
        })
    }

    fn parse_design_decl(&mut self) -> Option<ExtractedDesign> {
        let name = self.take_ident()?;
        let _ = self.parse_generics_list();
        self.skip_where_clause();

        let body_tokens = if self.is_sym("{") {
            self.collect_balanced("{", "}")
        } else {
            Vec::new()
        };

        let mut design_parser = Parser::new(with_eof(body_tokens));
        let mut states = Vec::new();
        let mut transitions = Vec::new();
        let mut invariants = Vec::new();

        while !design_parser.at_eof() {
            let start_pos = design_parser.pos;

            if design_parser.eat_ident("state") || design_parser.eat_ident("var") {
                if design_parser.is_sym("{") {
                    let block = design_parser.collect_balanced("{", "}");
                    states.extend(parse_named_fields(&block));
                } else if let Some(field) = design_parser.parse_single_state_field() {
                    states.push(field);
                }
            } else if design_parser.eat_ident("on") {
                if let Some(tr) = design_parser.parse_transition() {
                    transitions.push(tr);
                }
            } else if design_parser.is_ident("spec")
                || design_parser.is_ident("must")
                || design_parser.is_ident("forbid")
                || design_parser.is_ident("conserves")
                || design_parser.is_ident("invariant")
            {
                let inv = design_parser.parse_invariant_clause();
                if !inv.is_empty() {
                    invariants.push(inv);
                }
            } else if design_parser.eat_ident("fn") {
                let _ = design_parser.parse_fn_decl(false);
            } else if design_parser.pos == start_pos {
                design_parser.bump();
            }
        }

        // Refine mutated_states against declared state names when states are present.
        let declared_state_names: BTreeSet<String> =
            states.iter().map(|(s, _)| s.clone()).collect();
        if !declared_state_names.is_empty() {
            for tr in &mut transitions {
                let filtered: Vec<String> = tr
                    .mutated_states
                    .iter()
                    .filter(|name| declared_state_names.contains(*name))
                    .cloned()
                    .collect();
                if !filtered.is_empty() {
                    tr.mutated_states = filtered;
                }
            }
        }

        Some(ExtractedDesign {
            name,
            states,
            transitions,
            invariants,
        })
    }

    fn parse_single_state_field(&mut self) -> Option<(String, String)> {
        let field_name = self.take_ident()?;
        let mut ty_tokens = Vec::new();
        if self.eat_sym(":") {
            let mut angle_depth = 0usize;
            while !self.at_eof() {
                if angle_depth == 0
                    && (self.is_sym("=")
                        || self.is_sym(";")
                        || self.is_sym(",")
                        || self.is_design_item_starter())
                {
                    break;
                }
                if self.is_sym("<") {
                    angle_depth += 1;
                } else if self.is_sym(">") {
                    angle_depth = angle_depth.saturating_sub(1);
                }
                ty_tokens.push(self.bump());
            }
        }
        // Skip optional initializer `= expr`.
        if self.eat_sym("=") {
            while !self.at_eof() {
                if self.eat_sym(";") || self.eat_sym(",") {
                    break;
                }
                if self.is_design_item_starter() {
                    break;
                }
                if self.is_sym("{") {
                    let _ = self.collect_balanced("{", "}");
                } else if self.is_sym("(") {
                    let _ = self.collect_balanced("(", ")");
                } else if self.is_sym("[") {
                    let _ = self.collect_balanced("[", "]");
                } else {
                    self.bump();
                }
            }
        } else {
            let _ = self.eat_sym(";") || self.eat_sym(",");
        }

        let ty_str = if ty_tokens.is_empty() {
            "Any".to_string()
        } else {
            format_tokens(&ty_tokens)
        };
        Some((field_name, ty_str))
    }

    fn is_design_item_starter(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::Ident(s)
                if matches!(
                    s.as_str(),
                    "state"
                        | "var"
                        | "on"
                        | "spec"
                        | "must"
                        | "forbid"
                        | "conserves"
                        | "invariant"
                        | "fn"
                )
        )
    }

    fn parse_transition(&mut self) -> Option<ExtractedTransition> {
        let event = self.take_ident()?;
        let params = if self.is_sym("(") {
            let inner = self.collect_balanced("(", ")");
            parse_param_list(&inner)
        } else {
            Vec::new()
        };

        // Optional `when <guard>` before `{`.
        let mut guard = None;
        if self.eat_ident("when") {
            let mut guard_toks = Vec::new();
            while !self.at_eof() && !self.is_sym("{") && !self.is_sym(";") {
                guard_toks.push(self.bump());
            }
            let formatted = format_tokens(&guard_toks);
            if !formatted.is_empty() {
                guard = Some(formatted);
            }
        }

        // Skip optional `-> ReturnType` or `with Effects` on transition header.
        while !self.at_eof() && !self.is_sym("{") && !self.is_sym(";") {
            if self.is_design_item_starter() {
                break;
            }
            self.bump();
        }

        let body_tokens = if self.is_sym("{") {
            self.collect_balanced("{", "}")
        } else {
            self.eat_sym(";");
            Vec::new()
        };

        // If no header guard was present, check for a leading `when <expr>` inside the body.
        if guard.is_none() {
            guard = extract_body_when_guard(&body_tokens);
        }

        let param_names: BTreeSet<String> = params.iter().map(|(n, _)| n.clone()).collect();
        let mutated_states = extract_mutated_states(&body_tokens, &param_names);

        Some(ExtractedTransition {
            event,
            params,
            guard,
            mutated_states,
        })
    }

    fn parse_invariant_clause(&mut self) -> String {
        let kw = match self.take_ident() {
            Some(k) => k,
            None => return String::new(),
        };

        // Handle `spec name { ... }` or `spec { ... }` or `must expr;` / `conserves expr;`.
        let mut head = Vec::new();
        head.push(TokenKind::Ident(kw));

        while !self.at_eof() {
            if self.eat_sym(";") {
                break;
            }
            if self.is_sym("{") {
                let inner = self.collect_balanced("{", "}");
                if !inner.is_empty() {
                    head.push(TokenKind::Sym(":".to_string()));
                    head.extend(inner);
                }
                break;
            }
            if head.len() > 1 && self.is_design_item_starter() {
                break;
            }
            head.push(self.bump());
        }

        format_tokens(&head)
    }

    fn parse_fn_decl(&mut self, is_extern: bool) -> Option<ExtractedFn> {
        let name = self.take_ident()?;
        let generics = self.parse_generics_list();

        let params = if self.is_sym("(") {
            let inner = self.collect_balanced("(", ")");
            parse_param_list(&inner)
        } else {
            Vec::new()
        };

        let mut return_ty = "()".to_string();
        let mut effects = Vec::new();
        let mut seen_effects: BTreeSet<String> = BTreeSet::new();

        // Support both pre-arrow (`with E -> T`) and post-arrow (`-> T with E`) clauses,
        // as well as multi-line headers and optional `where` clauses.
        loop {
            if self.eat_sym("->") {
                let ty_toks = self.collect_return_type_tokens();
                let formatted = format_tokens(&ty_toks);
                if !formatted.is_empty() {
                    return_ty = formatted;
                }
            } else if self.eat_ident("with") {
                let parsed_effects = self.parse_effect_list();
                for eff in parsed_effects {
                    if seen_effects.insert(eff.clone()) {
                        effects.push(eff);
                    }
                }
            } else if self.is_ident("where") {
                self.skip_where_clause();
            } else {
                break;
            }
        }

        let body_tokens = if self.is_sym("{") {
            self.collect_balanced("{", "}")
        } else {
            self.eat_sym(";");
            Vec::new()
        };

        let calls = extract_call_sites(&body_tokens);
        let (branches, loops, local_bindings, op_weight) = analyze_fn_body(&body_tokens);
        let zone = classify_zone(&effects, &calls, is_extern);
        let est_stack_bytes =
            estimate_stack_bytes(&params, local_bindings, branches, loops, calls.len());
        let est_fuel = estimate_fuel(
            op_weight,
            branches,
            loops,
            calls.len(),
            effects.len(),
            &zone,
        );

        Some(ExtractedFn {
            name,
            generics,
            params,
            return_ty,
            effects,
            zone,
            calls,
            branches,
            loops,
            est_stack_bytes,
            est_fuel,
        })
    }

    fn collect_return_type_tokens(&mut self) -> Vec<TokenKind> {
        let mut toks = Vec::new();
        let mut angle_depth = 0usize;
        while !self.at_eof() {
            if angle_depth == 0
                && (self.is_sym("{")
                    || self.is_sym(";")
                    || self.is_ident("with")
                    || self.is_ident("where")
                    || (!toks.is_empty() && self.is_top_level_starter()))
            {
                break;
            }
            if self.is_sym("<") {
                angle_depth += 1;
                toks.push(self.bump());
            } else if self.is_sym(">") {
                angle_depth = angle_depth.saturating_sub(1);
                toks.push(self.bump());
            } else if self.is_sym("(") {
                let inner = self.collect_balanced("(", ")");
                toks.push(TokenKind::Sym("(".to_string()));
                toks.extend(inner);
                toks.push(TokenKind::Sym(")".to_string()));
            } else if self.is_sym("[") {
                let inner = self.collect_balanced("[", "]");
                toks.push(TokenKind::Sym("[".to_string()));
                toks.extend(inner);
                toks.push(TokenKind::Sym("]".to_string()));
            } else {
                toks.push(self.bump());
            }
        }
        toks
    }

    fn parse_effect_list(&mut self) -> Vec<String> {
        let raw = if self.is_sym("[") {
            self.collect_balanced("[", "]")
        } else if self.is_sym("{") {
            // Distinguish `with { EffA, EffB } { body }` from `with EffA { body }`.
            // Only treat `{ ... }` as an effect set if followed by `{`, `->`, `where`, or `;`.
            if self.brace_block_is_effect_set() {
                self.collect_balanced("{", "}")
            } else {
                Vec::new()
            }
        } else {
            let mut toks = Vec::new();
            let mut angle_depth = 0usize;
            while !self.at_eof() {
                if angle_depth == 0
                    && (self.is_sym("{")
                        || self.is_sym(";")
                        || self.is_sym("->")
                        || self.is_ident("where")
                        || (!toks.is_empty() && self.is_top_level_starter()))
                {
                    break;
                }
                if self.is_sym("<") {
                    angle_depth += 1;
                } else if self.is_sym(">") {
                    angle_depth = angle_depth.saturating_sub(1);
                }
                toks.push(self.bump());
            }
            toks
        };

        split_top_level(&raw, ",")
            .into_iter()
            .flat_map(|part| split_top_level(&part, "+"))
            .map(|slice| format_tokens(&slice))
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn brace_block_is_effect_set(&self) -> bool {
        if !self.is_sym("{") {
            return false;
        }
        let mut depth = 0usize;
        let mut offset = 0usize;
        loop {
            match self.peek_offset(offset) {
                TokenKind::Sym(s) if s == "{" => depth += 1,
                TokenKind::Sym(s) if s == "}" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let next = self.peek_offset(offset + 1);
                        return matches!(
                            next,
                            TokenKind::Sym(ns) if ns == "{" || ns == "->" || ns == ";"
                        ) || matches!(next, TokenKind::Ident(ni) if ni == "where");
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
            offset += 1;
        }
    }

    fn skip_where_clause(&mut self) {
        if !self.eat_ident("where") {
            return;
        }
        while !self.at_eof() && !self.is_sym("{") && !self.is_sym(";") {
            if self.is_top_level_starter() {
                break;
            }
            self.bump();
        }
    }

    fn skip_item_body(&mut self) {
        while !self.at_eof() {
            if self.eat_sym(";") {
                break;
            }
            if self.is_sym("{") {
                let _ = self.collect_balanced("{", "}");
                break;
            }
            if self.is_top_level_starter() {
                break;
            }
            self.bump();
        }
    }

    fn collect_balanced(&mut self, open: &str, close: &str) -> Vec<TokenKind> {
        if !self.eat_sym(open) {
            return Vec::new();
        }
        let mut depth = 1usize;
        let mut out = Vec::new();
        while !self.at_eof() && depth > 0 {
            let tok = self.bump();
            match &tok {
                TokenKind::Sym(s) if s == open => {
                    depth += 1;
                    out.push(tok);
                }
                TokenKind::Sym(s) if s == close => {
                    depth -= 1;
                    if depth > 0 {
                        out.push(tok);
                    }
                }
                _ => out.push(tok),
            }
        }
        out
    }
}

// ============================================================================
// Token-Slice Helpers for Structs, Enums, Params, Bodies, Calls, & Bounds
// ============================================================================

fn with_eof(mut tokens: Vec<TokenKind>) -> Vec<TokenKind> {
    tokens.push(TokenKind::Eof);
    tokens
}

fn split_top_level(tokens: &[TokenKind], delimiter: &str) -> Vec<Vec<TokenKind>> {
    let mut parts = Vec::new();
    let mut current = Vec::new();
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut bracket = 0usize;
    let mut angle = 0usize;

    for tok in tokens {
        match tok {
            TokenKind::Sym(s)
                if s == delimiter && paren == 0 && brace == 0 && bracket == 0 && angle == 0 =>
            {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
                continue;
            }
            TokenKind::Sym(s) if s == "(" => paren += 1,
            TokenKind::Sym(s) if s == ")" => paren = paren.saturating_sub(1),
            TokenKind::Sym(s) if s == "{" => brace += 1,
            TokenKind::Sym(s) if s == "}" => brace = brace.saturating_sub(1),
            TokenKind::Sym(s) if s == "[" => bracket += 1,
            TokenKind::Sym(s) if s == "]" => bracket = bracket.saturating_sub(1),
            TokenKind::Sym(s) if s == "<" => angle += 1,
            TokenKind::Sym(s) if s == ">" => angle = angle.saturating_sub(1),
            _ => {}
        }
        current.push(tok.clone());
    }

    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn find_top_level_sym(tokens: &[TokenKind], target: &str) -> Option<usize> {
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut bracket = 0usize;
    let mut angle = 0usize;

    for (idx, tok) in tokens.iter().enumerate() {
        if paren == 0 && brace == 0 && bracket == 0 && angle == 0 {
            if matches!(tok, TokenKind::Sym(s) if s == target) {
                return Some(idx);
            }
        }
        match tok {
            TokenKind::Sym(s) if s == "(" => paren += 1,
            TokenKind::Sym(s) if s == ")" => paren = paren.saturating_sub(1),
            TokenKind::Sym(s) if s == "{" => brace += 1,
            TokenKind::Sym(s) if s == "}" => brace = brace.saturating_sub(1),
            TokenKind::Sym(s) if s == "[" => bracket += 1,
            TokenKind::Sym(s) if s == "]" => bracket = bracket.saturating_sub(1),
            TokenKind::Sym(s) if s == "<" => angle += 1,
            TokenKind::Sym(s) if s == ">" => angle = angle.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn parse_named_fields(tokens: &[TokenKind]) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    for entry in split_top_level(tokens, ",") {
        // Also support semicolon-separated fields inside `{ ... }`.
        for sub in split_top_level(&entry, ";") {
            let trimmed = strip_leading_visibility(&sub);
            if trimmed.is_empty() {
                continue;
            }
            if let Some(colon_idx) = find_top_level_sym(trimmed, ":") {
                let lhs = format_tokens(&trimmed[..colon_idx]);
                let rhs_slice = match find_top_level_sym(&trimmed[colon_idx + 1..], "=") {
                    Some(eq_idx) => &trimmed[colon_idx + 1..colon_idx + 1 + eq_idx],
                    None => &trimmed[colon_idx + 1..],
                };
                let rhs = format_tokens(rhs_slice);
                if !lhs.is_empty() {
                    fields.push((
                        lhs,
                        if rhs.is_empty() {
                            "Any".to_string()
                        } else {
                            rhs
                        },
                    ));
                }
            }
        }
    }
    fields
}

fn parse_tuple_fields(tokens: &[TokenKind]) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    for (idx, entry) in split_top_level(tokens, ",").into_iter().enumerate() {
        let trimmed = strip_leading_visibility(&entry);
        let ty = format_tokens(trimmed);
        if !ty.is_empty() {
            fields.push((idx.to_string(), ty));
        }
    }
    fields
}

fn parse_enum_variants(tokens: &[TokenKind]) -> Vec<(String, String)> {
    let mut variants = Vec::new();
    for entry in split_top_level(tokens, ",") {
        if entry.is_empty() {
            continue;
        }
        let Some(TokenKind::Ident(vname)) = entry.first() else {
            continue;
        };
        let payload = if entry.len() > 1 {
            format_tokens(&entry[1..])
        } else {
            "()".to_string()
        };
        variants.push((vname.clone(), payload));
    }
    variants
}

fn parse_pipe_variants(tokens: &[TokenKind]) -> Vec<(String, String)> {
    let mut variants = Vec::new();
    for entry in split_top_level(tokens, "|") {
        if entry.is_empty() {
            continue;
        }
        let Some(TokenKind::Ident(vname)) = entry.first() else {
            continue;
        };
        let payload = if entry.len() > 1 {
            format_tokens(&entry[1..])
        } else {
            "()".to_string()
        };
        variants.push((vname.clone(), payload));
    }
    variants
}

fn parse_param_list(tokens: &[TokenKind]) -> Vec<(String, String)> {
    let mut params = Vec::new();
    for entry in split_top_level(tokens, ",") {
        if entry.is_empty() {
            continue;
        }
        if let Some(colon_idx) = find_top_level_sym(&entry, ":") {
            let mut name_slice = &entry[..colon_idx];
            // Strip optional `mut` / `var` / `ref` parameter modifier.
            while let Some(TokenKind::Ident(first)) = name_slice.first() {
                if matches!(first.as_str(), "mut" | "var" | "ref") && name_slice.len() > 1 {
                    name_slice = &name_slice[1..];
                } else {
                    break;
                }
            }
            let pname = format_tokens(name_slice);
            let rhs_slice = match find_top_level_sym(&entry[colon_idx + 1..], "=") {
                Some(eq_idx) => &entry[colon_idx + 1..colon_idx + 1 + eq_idx],
                None => &entry[colon_idx + 1..],
            };
            let pty = format_tokens(rhs_slice);
            if !pname.is_empty() {
                params.push((
                    pname,
                    if pty.is_empty() {
                        "Any".to_string()
                    } else {
                        pty
                    },
                ));
            }
        } else {
            // Handle `self`, `&self`, `&mut self`, or untyped parameter.
            let text = format_tokens(&entry);
            if !text.is_empty() {
                if text.ends_with("self") {
                    params.push(("self".to_string(), text));
                } else {
                    params.push((text, "Any".to_string()));
                }
            }
        }
    }
    params
}

fn strip_leading_visibility(tokens: &[TokenKind]) -> &[TokenKind] {
    let mut idx = 0usize;
    if matches!(tokens.get(idx), Some(TokenKind::Ident(s)) if s == "pub") {
        idx += 1;
        if matches!(tokens.get(idx), Some(TokenKind::Sym(s)) if s == "(") {
            let mut depth = 1usize;
            idx += 1;
            while idx < tokens.len() && depth > 0 {
                match &tokens[idx] {
                    TokenKind::Sym(s) if s == "(" => depth += 1,
                    TokenKind::Sym(s) if s == ")" => depth -= 1,
                    _ => {}
                }
                idx += 1;
            }
        }
    }
    &tokens[idx..]
}

fn extract_body_when_guard(body: &[TokenKind]) -> Option<String> {
    if matches!(body.first(), Some(TokenKind::Ident(s)) if s == "when") {
        let mut guard_toks = Vec::new();
        for tok in &body[1..] {
            if matches!(tok, TokenKind::Sym(s) if s == "{" || s == ";") {
                break;
            }
            guard_toks.push(tok.clone());
        }
        let formatted = format_tokens(&guard_toks);
        if !formatted.is_empty() {
            return Some(formatted);
        }
    }
    None
}

fn extract_mutated_states(body: &[TokenKind], param_names: &BTreeSet<String>) -> Vec<String> {
    let mut locals: BTreeSet<String> = BTreeSet::new();
    let mut mutated: BTreeSet<String> = BTreeSet::new();

    for (idx, tok) in body.iter().enumerate() {
        // Track `let x` / `var x` local bindings.
        if matches!(tok, TokenKind::Ident(s) if s == "let" || s == "var") {
            let mut next_idx = idx + 1;
            if matches!(body.get(next_idx), Some(TokenKind::Ident(m)) if m == "mut") {
                next_idx += 1;
            }
            if let Some(TokenKind::Ident(local_name)) = body.get(next_idx) {
                locals.insert(local_name.clone());
            }
            continue;
        }

        // Detect assignment operators: `=`, `+=`, `-=`, `*=`, `/=`, `%=`.
        if matches!(
            tok,
            TokenKind::Sym(s) if matches!(s.as_str(), "=" | "+=" | "-=" | "*=" | "/=" | "%=")
        ) {
            if let Some((target, is_self_qualified)) = resolve_assignment_target(body, idx) {
                // Skip `let target = ...` initialization.
                let is_let_init = idx >= 2
                    && matches!(
                        body.get(idx.saturating_sub(2)),
                        Some(TokenKind::Ident(s)) if s == "let" || s == "var"
                    );
                if !is_let_init
                    && (is_self_qualified
                        || (!locals.contains(&target) && !param_names.contains(&target)))
                {
                    mutated.insert(target);
                }
            }
        }

        // Detect mutating method calls such as `balances.insert(...)` or `queue.push(...)`.
        if matches!(tok, TokenKind::Sym(s) if s == ".") {
            if let (
                Some(TokenKind::Ident(receiver)),
                Some(TokenKind::Ident(method)),
                Some(TokenKind::Sym(lparen)),
            ) = (
                idx.checked_sub(1).and_then(|p| body.get(p)),
                body.get(idx + 1),
                body.get(idx + 2),
            ) {
                if lparen == "("
                    && matches!(
                        method.as_str(),
                        "insert"
                            | "remove"
                            | "push"
                            | "pop"
                            | "set"
                            | "clear"
                            | "append"
                            | "extend"
                            | "swap"
                            | "update"
                    )
                    && !locals.contains(receiver)
                    && !param_names.contains(receiver)
                    && receiver != "self"
                {
                    mutated.insert(receiver.clone());
                }
            }
        }
    }

    mutated.into_iter().collect()
}

fn resolve_assignment_target(body: &[TokenKind], assign_idx: usize) -> Option<(String, bool)> {
    if assign_idx == 0 {
        return None;
    }
    let mut cur = assign_idx - 1;

    // Walk back past index brackets `target[k] = v`.
    while matches!(body.get(cur), Some(TokenKind::Sym(s)) if s == "]") {
        let mut depth = 1usize;
        while cur > 0 && depth > 0 {
            cur -= 1;
            match body.get(cur) {
                Some(TokenKind::Sym(s)) if s == "]" => depth += 1,
                Some(TokenKind::Sym(s)) if s == "[" => depth -= 1,
                _ => {}
            }
        }
        if cur == 0 {
            return None;
        }
        cur -= 1;
    }

    let TokenKind::Ident(ident) = body.get(cur)? else {
        return None;
    };

    // Check if preceded by `self.` or `state.`.
    if cur >= 2 {
        if let (Some(TokenKind::Ident(prefix)), Some(TokenKind::Sym(dot))) =
            (body.get(cur - 2), body.get(cur - 1))
        {
            if dot == "." && (prefix == "self" || prefix == "state") {
                return Some((ident.clone(), true));
            }
        }
    }

    Some((ident.clone(), false))
}

fn is_non_call_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "module"
            | "use"
            | "pub"
            | "type"
            | "struct"
            | "enum"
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
            | "where"
    )
}

fn extract_call_sites(body: &[TokenKind]) -> Vec<String> {
    let mut calls: BTreeSet<String> = BTreeSet::new();
    let len = body.len();

    for idx in 0..len {
        let TokenKind::Ident(ident) = &body[idx] else {
            continue;
        };
        if is_non_call_keyword(ident) {
            continue;
        }
        // Skip nested function declarations `fn helper(...)`.
        if idx > 0 && matches!(&body[idx - 1], TokenKind::Ident(prev) if prev == "fn") {
            continue;
        }

        // Check for direct call `ident(...)`, turbofish `ident::<T>(...)`,
        // or Gift type-application call `ident.<T>(...)`.
        let is_call = if matches!(body.get(idx + 1), Some(TokenKind::Sym(s)) if s == "(") {
            true
        } else if matches!(body.get(idx + 1), Some(TokenKind::Sym(s)) if s == "::" || s == ".")
            && matches!(body.get(idx + 2), Some(TokenKind::Sym(s)) if s == "<")
        {
            // Scan past balanced `<...>` to see if `(` follows.
            let mut scan = idx + 3;
            let mut depth = 1usize;
            while scan < len && depth > 0 {
                match &body[scan] {
                    TokenKind::Sym(s) if s == "<" => depth += 1,
                    TokenKind::Sym(s) if s == ">" => depth -= 1,
                    _ => {}
                }
                scan += 1;
            }
            matches!(body.get(scan), Some(TokenKind::Sym(s)) if s == "(")
        } else {
            false
        };

        if !is_call {
            continue;
        }

        // Reconstruct qualified path (`a::b::func` or `receiver.method`).
        let mut segments = vec![ident.clone()];
        let mut sep = "::";
        let mut back = idx;
        while back >= 2 {
            if let (Some(TokenKind::Ident(prev_ident)), Some(TokenKind::Sym(prev_sep))) =
                (body.get(back - 2), body.get(back - 1))
            {
                if prev_sep == "::" && !is_non_call_keyword(prev_ident) {
                    segments.push(prev_ident.clone());
                    sep = "::";
                    back -= 2;
                    continue;
                } else if prev_sep == "."
                    && segments.len() == 1
                    && !is_non_call_keyword(prev_ident)
                {
                    segments.push(prev_ident.clone());
                    sep = ".";
                    break;
                }
            }
            break;
        }
        segments.reverse();
        calls.insert(segments.join(sep));
    }

    calls.into_iter().collect()
}

fn analyze_fn_body(body: &[TokenKind]) -> (usize, usize, usize, u64) {
    let mut if_count = 0usize;
    let mut match_count = 0usize;
    let mut arrow_count = 0usize;
    let mut loops = 0usize;
    let mut local_bindings = 0usize;
    let mut op_weight = 0u64;

    for tok in body {
        match tok {
            TokenKind::Ident(s) => match s.as_str() {
                "if" => if_count += 1,
                "match" => match_count += 1,
                "for" | "while" | "loop" => loops += 1,
                "let" | "var" => {
                    local_bindings += 1;
                    op_weight += 2;
                }
                "return" | "fail" => op_weight += 2,
                _ => {}
            },
            TokenKind::Sym(s) => match s.as_str() {
                "=>" => arrow_count += 1,
                ";" => op_weight += 2,
                "+" | "-" | "*" | "/" | "%" | "==" | "!=" | "<=" | ">=" | "&&" | "||" | "|>" => {
                    op_weight += 1;
                }
                _ => {}
            },
            _ => {}
        }
    }

    let match_branches = if arrow_count > 0 {
        arrow_count
    } else {
        match_count
    };
    let branches = if_count + match_branches;

    (branches, loops, local_bindings, op_weight)
}

fn classify_zone(effects: &[String], calls: &[String], is_extern: bool) -> String {
    if is_extern {
        return "ZoneC".to_string();
    }

    let mut has_zone_b = false;
    for eff in effects {
        let lower = eff.to_ascii_lowercase();
        if lower.contains("ffi")
            || lower.contains("host")
            || lower.contains("unsafe")
            || lower.contains("extern")
            || lower.contains("syscall")
            || lower.contains("native")
            || lower.contains("cabi")
        {
            return "ZoneC".to_string();
        }
        if lower != "pure" && !lower.is_empty() {
            has_zone_b = true;
        }
    }

    for call in calls {
        let lower = call.to_ascii_lowercase();
        if lower.starts_with("ffi::")
            || lower.starts_with("host::")
            || lower.starts_with("host_adapter::")
        {
            return "ZoneC".to_string();
        }
    }

    if has_zone_b {
        "ZoneB".to_string()
    } else {
        "ZoneA".to_string()
    }
}

fn estimate_type_bytes(ty: &str) -> u64 {
    let trimmed = ty.trim();
    match trimmed {
        "()" | "Unit" => 0,
        "bool" | "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "u64" | "i64" | "usize"
        | "isize" | "char" => 8,
        "u128" | "i128" | "Decimal" => 16,
        _ if trimmed.starts_with("String")
            || trimmed.starts_with("Vec<")
            || trimmed.starts_with("BTreeMap<")
            || trimmed.starts_with("BTreeSet<") =>
        {
            24
        }
        _ => 16,
    }
}

fn estimate_stack_bytes(
    params: &[(String, String)],
    local_bindings: usize,
    branches: usize,
    loops: usize,
    call_count: usize,
) -> u64 {
    let base_frame = 32u64;
    let param_bytes: u64 = params.iter().map(|(_, ty)| estimate_type_bytes(ty)).sum();
    let local_bytes = (local_bindings as u64).saturating_mul(16);
    let control_bytes = (branches as u64)
        .saturating_mul(8)
        .saturating_add((loops as u64).saturating_mul(16));
    let spill_bytes = (call_count as u64).saturating_mul(8);

    let raw = base_frame
        .saturating_add(param_bytes)
        .saturating_add(local_bytes)
        .saturating_add(control_bytes)
        .saturating_add(spill_bytes);

    // Align upward to 8-byte stack boundary.
    (raw + 7) & !7
}

fn estimate_fuel(
    op_weight: u64,
    branches: usize,
    loops: usize,
    call_count: usize,
    effect_count: usize,
    zone: &str,
) -> u64 {
    let base = 10u64;
    let branch_fuel = (branches as u64).saturating_mul(5);
    let loop_fuel = (loops as u64).saturating_mul(50);
    let call_fuel = (call_count as u64).saturating_mul(15);
    let effect_fuel = (effect_count as u64).saturating_mul(20);
    let zone_fuel = if zone == "ZoneC" { 50u64 } else { 0u64 };

    base.saturating_add(op_weight)
        .saturating_add(branch_fuel)
        .saturating_add(loop_fuel)
        .saturating_add(call_fuel)
        .saturating_add(effect_fuel)
        .saturating_add(zone_fuel)
}

fn derive_module_name_from_path(path: &str) -> String {
    let file_part = path.rsplit('/').next().unwrap_or(path);
    let file_part = file_part.rsplit('\\').next().unwrap_or(file_part);
    let stem = file_part.strip_suffix(".gift").unwrap_or(file_part);
    if stem.is_empty() {
        "anonymous".to_string()
    } else {
        stem.to_string()
    }
}

fn format_tokens(tokens: &[TokenKind]) -> String {
    let mut out = String::new();
    let mut prev_text: Option<&str> = None;
    let mut prev_was_generic_open = false;
    let mut generic_depth = 0usize;

    for tok in tokens {
        let text = match tok {
            TokenKind::Ident(s)
            | TokenKind::Number(s)
            | TokenKind::StrLit(s)
            | TokenKind::CharLit(s)
            | TokenKind::Sym(s) => s.as_str(),
            TokenKind::Eof => continue,
        };

        let is_generic_open = text == "<"
            && prev_text
                .map(|p| is_type_name_like(p) || p == "::" || p == ".")
                .unwrap_or(false);
        let is_generic_close = text == ">" && generic_depth > 0;

        if let Some(prev) = prev_text {
            let needs_space = !matches!(text, "::" | "." | "," | ";" | ")" | "]" | ":")
                && !is_generic_open
                && !is_generic_close
                && !prev_was_generic_open
                && !matches!(prev, "::" | "." | "(" | "[" | "!" | "&")
                && !(prev == "->" && text == "(")
                && !(text == "(" && is_ident_like(prev))
                && !(text == "[" && is_ident_like(prev));

            if needs_space {
                out.push(' ');
            }
        }

        if is_generic_open {
            generic_depth += 1;
        } else if is_generic_close {
            generic_depth = generic_depth.saturating_sub(1);
        }

        out.push_str(text);
        prev_was_generic_open = is_generic_open;
        prev_text = Some(text);
    }

    out.trim().to_string()
}

fn is_ident_like(s: &str) -> bool {
    s.bytes()
        .next()
        .map(|b| b.is_ascii_alphabetic() || b == b'_')
        .unwrap_or(false)
}

fn is_type_name_like(s: &str) -> bool {
    s.bytes()
        .next()
        .map(|b| b.is_ascii_uppercase())
        .unwrap_or(false)
}

// ============================================================================
// Pure-std `gift.toml` Manifest Parser
// ============================================================================

fn parse_gift_toml_manifest(toml_src: &str) -> (Vec<String>, BTreeMap<String, String>) {
    let mut workspace_members = Vec::new();
    let mut seen_members: BTreeSet<String> = BTreeSet::new();
    let mut dependencies: BTreeMap<String, String> = BTreeMap::new();

    let mut current_section = String::new();
    let mut collecting_members = false;
    let mut members_buf = String::new();

    for raw_line in toml_src.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        if collecting_members {
            members_buf.push(' ');
            members_buf.push_str(line);
            if line.contains(']') {
                for member in extract_quoted_strings(&members_buf) {
                    if seen_members.insert(member.clone()) {
                        workspace_members.push(member);
                    }
                }
                members_buf.clear();
                collecting_members = false;
            }
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            current_section = line[1..line.len() - 1].trim().to_string();
            continue;
        }

        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let key = lhs.trim();
        let val = rhs.trim();

        if current_section == "workspace" && key == "members" {
            if val.contains(']') {
                for member in extract_quoted_strings(val) {
                    if seen_members.insert(member.clone()) {
                        workspace_members.push(member);
                    }
                }
            } else {
                collecting_members = true;
                members_buf.clear();
                members_buf.push_str(val);
            }
        } else if current_section == "dependencies" || current_section == "workspace.dependencies" {
            let parsed_val = parse_toml_dep_value(val);
            if !key.is_empty() && !parsed_val.is_empty() {
                dependencies.insert(key.to_string(), parsed_val);
            }
        }
    }

    // Flush unclosed multi-line members array gracefully.
    if collecting_members && !members_buf.is_empty() {
        for member in extract_quoted_strings(&members_buf) {
            if seen_members.insert(member.clone()) {
                workspace_members.push(member);
            }
        }
    }

    (workspace_members, dependencies)
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_double && !in_single => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn extract_quoted_strings(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let mut item = String::new();
            let mut escaped = false;
            for next_ch in chars.by_ref() {
                if escaped {
                    item.push(next_ch);
                    escaped = false;
                } else if next_ch == '\\' && quote == '"' {
                    escaped = true;
                } else if next_ch == quote {
                    break;
                } else {
                    item.push(next_ch);
                }
            }
            if !item.is_empty() {
                out.push(item);
            }
        }
    }
    out
}

fn parse_toml_dep_value(val: &str) -> String {
    let trimmed = val.trim();
    if trimmed.starts_with('{') {
        // Inline table such as `{ version = "1.0.0", path = "../foo" }`.
        let inner = trimmed.trim_start_matches('{').trim_end_matches('}');
        let mut path_fallback = None;
        for part in inner.split(',') {
            if let Some((k, v)) = part.split_once('=') {
                let k = k.trim();
                let extracted = extract_quoted_strings(v)
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| v.trim().to_string());
                if k == "version" && !extracted.is_empty() {
                    return extracted;
                }
                if k == "path" && !extracted.is_empty() {
                    path_fallback = Some(format!("path:{extracted}"));
                }
            }
        }
        return path_fallback.unwrap_or_else(|| trimmed.to_string());
    }

    extract_quoted_strings(trimmed)
        .into_iter()
        .next()
        .unwrap_or_else(|| trimmed.to_string())
}

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_multiline_functions_generics_effects_zones_and_calls() {
        let src = r#"
/// Core ledger module with multi-line functions.
module finance::ledger;

use std::collections::BTreeMap;
use finance::audit::{AuditLog, seal};

pub struct Account {
    pub id: u64,
    balance: i64,
}

pub enum LedgerError {
    InsufficientFunds(u64),
    Frozen,
}

type BasisPoints = u64;

/// Pure Zone A calculation with generics, branches, and loop.
pub fn compute_fee<T: Copy, U>(
    amount: u64,
    tiers: Vec<u64>,
    cap: BasisPoints,
) -> u64 {
    let mut total = 0;
    for t in tiers {
        if amount > t {
            total = add_checked(total, 10);
        } else {
            total = add_checked(total, 2);
        }
    }
    match cap {
        0 => return total,
        _ => return clamp_u64(total, cap),
    }
}

/// Effectful Zone B transfer function (post-arrow `with`).
pub fn apply_transfer(
    from: Account,
    to: Account,
    amount: u64,
) -> Result<u64, LedgerError>
    with Ledger, Clock
{
    let fee = compute_fee::<u64, u64>(amount, default_tiers(), 50);
    audit::record(from.id, to.id, fee);
    return fee;
}

/// Zone C host-adapter FFI boundary (pre-arrow `with`).
pub fn flush_hardware_hsm(payload: Vec<u8>) with HostAdapter, FFI -> bool {
    return ffi::submit_frame(payload);
}
"#;

        let mut files = BTreeMap::new();
        files.insert("src/ledger.gift".to_string(), src.to_string());
        let model = extract_project_model("ledger_suite", &files, None);

        assert_eq!(model.project_name, "ledger_suite");
        assert_eq!(model.modules.len(), 1);

        let m = &model.modules[0];
        assert_eq!(m.path, "src/ledger.gift");
        assert_eq!(m.module_name, "finance::ledger");
        assert_eq!(
            m.imports,
            vec![
                "std::collections::BTreeMap".to_string(),
                "finance::audit::{ AuditLog, seal }".to_string(),
            ]
        );

        // Verify types (struct, enum, alias).
        assert_eq!(m.types.len(), 3);
        assert_eq!(m.types[0].name, "Account");
        assert_eq!(m.types[0].kind, "struct");
        assert_eq!(
            m.types[0].fields_or_variants,
            vec![
                ("id".to_string(), "u64".to_string()),
                ("balance".to_string(), "i64".to_string()),
            ]
        );
        assert_eq!(m.types[1].name, "LedgerError");
        assert_eq!(m.types[1].kind, "enum");
        assert_eq!(m.types[1].fields_or_variants.len(), 2);
        assert_eq!(m.types[2].name, "BasisPoints");
        assert_eq!(m.types[2].kind, "alias");
        assert_eq!(
            m.types[2].fields_or_variants,
            vec![("target".to_string(), "u64".to_string())]
        );

        // Verify functions.
        assert_eq!(m.functions.len(), 3);

        let f0 = &m.functions[0];
        assert_eq!(f0.name, "compute_fee");
        assert_eq!(f0.generics, vec!["T: Copy".to_string(), "U".to_string()]);
        assert_eq!(f0.params.len(), 3);
        assert_eq!(f0.return_ty, "u64");
        assert!(f0.effects.is_empty());
        assert_eq!(f0.zone, "ZoneA");
        assert_eq!(f0.loops, 1);
        assert_eq!(f0.branches, 3); // 1 `if` + 2 `match` arms
        assert_eq!(
            f0.calls,
            vec!["add_checked".to_string(), "clamp_u64".to_string()]
        );
        assert_eq!(f0.est_stack_bytes % 8, 0);
        assert!(f0.est_stack_bytes >= 64);
        assert!(f0.est_fuel >= 80);

        let f1 = &m.functions[1];
        assert_eq!(f1.name, "apply_transfer");
        assert_eq!(f1.return_ty, "Result<u64, LedgerError>");
        assert_eq!(f1.effects, vec!["Ledger".to_string(), "Clock".to_string()]);
        assert_eq!(f1.zone, "ZoneB");
        assert!(f1.calls.contains(&"compute_fee".to_string()));
        assert!(f1.calls.contains(&"default_tiers".to_string()));
        assert!(f1.calls.contains(&"audit::record".to_string()));

        let f2 = &m.functions[2];
        assert_eq!(f2.name, "flush_hardware_hsm");
        assert_eq!(f2.return_ty, "bool");
        assert_eq!(
            f2.effects,
            vec!["HostAdapter".to_string(), "FFI".to_string()]
        );
        assert_eq!(f2.zone, "ZoneC");
        assert!(f2.calls.contains(&"ffi::submit_frame".to_string()));
        assert!(f2.est_fuel > 50);
    }

    #[test]
    fn extracts_design_states_transitions_guards_mutations_and_invariants() {
        let src = r#"
module escrow::machine;

design EscrowVault {
    state locked_funds: u64 = 0;
    state released_funds: u64 = 0;
    state status: VaultState;

    on Deposit(
        depositor: u64,
        amount: u64,
    ) when amount > 0 {
        let next_locked = locked_funds + amount;
        locked_funds = next_locked;
    }

    on Release(amount: u64) when locked_funds >= amount {
        locked_funds -= amount;
        self.released_funds += amount;
        status = VaultState::Released;
    }

    conserves locked_funds + released_funds == total_deposited;
    must locked_funds >= 0;
    forbid status == VaultState::Corrupted;
    spec no_underflow { locked_funds >= 0 }
}
"#;

        let mut files = BTreeMap::new();
        files.insert("src/escrow.gift".to_string(), src.to_string());
        let model = extract_project_model("escrow", &files, None);

        let m = &model.modules[0];
        assert_eq!(m.designs.len(), 1);
        let d = &m.designs[0];
        assert_eq!(d.name, "EscrowVault");
        assert_eq!(
            d.states,
            vec![
                ("locked_funds".to_string(), "u64".to_string()),
                ("released_funds".to_string(), "u64".to_string()),
                ("status".to_string(), "VaultState".to_string()),
            ]
        );
        assert_eq!(d.transitions.len(), 2);

        let t0 = &d.transitions[0];
        assert_eq!(t0.event, "Deposit");
        assert_eq!(
            t0.params,
            vec![
                ("depositor".to_string(), "u64".to_string()),
                ("amount".to_string(), "u64".to_string()),
            ]
        );
        assert_eq!(t0.guard.as_deref(), Some("amount > 0"));
        assert_eq!(t0.mutated_states, vec!["locked_funds".to_string()]);

        let t1 = &d.transitions[1];
        assert_eq!(t1.event, "Release");
        assert_eq!(t1.guard.as_deref(), Some("locked_funds >= amount"));
        assert_eq!(
            t1.mutated_states,
            vec![
                "locked_funds".to_string(),
                "released_funds".to_string(),
                "status".to_string(),
            ]
        );

        assert_eq!(d.invariants.len(), 4);
        assert!(d.invariants[0].starts_with("conserves "));
        assert!(d.invariants[1].starts_with("must "));
        assert!(d.invariants[2].starts_with("forbid "));
        assert!(d.invariants[3].starts_with("spec no_underflow:"));
    }

    #[test]
    fn parses_gift_toml_workspace_members_and_dependencies() {
        let toml = r#"
# Workspace manifest
[workspace]
members = [
    "crates/core_m0",
    "crates/dist_m2",
    "crates/host_c",
]

[dependencies]
gift-std = "1.0.0"
ledger-math = { version = "0.4.2", features = ["checked"] }
local-crypto = { path = "../local-crypto" }
"#;

        let mut files = BTreeMap::new();
        files.insert(
            "src/main.gift".to_string(),
            "fn main() -> u64 { return 1; }".to_string(),
        );

        let model = extract_project_model("mega_ws", &files, Some(toml));
        assert_eq!(
            model.workspace_members,
            vec![
                "crates/core_m0".to_string(),
                "crates/dist_m2".to_string(),
                "crates/host_c".to_string(),
            ]
        );
        assert_eq!(
            model.dependencies.get("gift-std").map(String::as_str),
            Some("1.0.0")
        );
        assert_eq!(
            model.dependencies.get("ledger-math").map(String::as_str),
            Some("0.4.2")
        );
        assert_eq!(
            model.dependencies.get("local-crypto").map(String::as_str),
            Some("path:../local-crypto")
        );
        assert_eq!(model.modules[0].module_name, "main");
    }

    #[test]
    fn handles_partial_and_malformed_syntax_without_panicking() {
        let broken = r#"
/// Incomplete file with unclosed comment and brace
@legacy_attr
fn partial_ok(x: i64) -> i64 {
    if x > 0 {
        return helper(x);
    }
/* unclosed block comment
"#;

        let m = extract_module("broken/partial.gift", broken);
        assert_eq!(m.module_name, "partial");
        assert_eq!(m.functions.len(), 1);
        assert_eq!(m.functions[0].name, "partial_ok");
        assert_eq!(m.functions[0].branches, 1);
        assert_eq!(m.functions[0].calls, vec!["helper".to_string()]);
    }

    #[test]
    fn extraction_is_strictly_deterministic_and_monotonic() {
        let a_src = "module alpha; fn simple(x: i64) -> i64 { return x; }";
        let b_src = r#"
module beta;
fn complex(a: i64, b: String, c: Vec<u64>) -> i64 with IO {
    let x = a + 1;
    let y = x + 2;
    while y > 0 {
        if x > 1 {
            step(y);
        }
        break;
    }
    return y;
}
"#;

        let mut files_one = BTreeMap::new();
        files_one.insert("b.gift".to_string(), b_src.to_string());
        files_one.insert("a.gift".to_string(), a_src.to_string());

        let mut files_two = BTreeMap::new();
        files_two.insert("a.gift".to_string(), a_src.to_string());
        files_two.insert("b.gift".to_string(), b_src.to_string());

        let m1 = extract_project_model("det", &files_one, None);
        let m2 = extract_project_model("det", &files_two, None);

        assert_eq!(m1, m2);
        assert_eq!(m1.modules[0].module_name, "alpha");
        assert_eq!(m1.modules[1].module_name, "beta");

        let simple_fn = &m1.modules[0].functions[0];
        let complex_fn = &m1.modules[1].functions[0];
        assert!(complex_fn.est_stack_bytes > simple_fn.est_stack_bytes);
        assert!(complex_fn.est_fuel > simple_fn.est_fuel);
        assert_eq!(simple_fn.zone, "ZoneA");
        assert_eq!(complex_fn.zone, "ZoneB");
    }
}
