//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::ast::format_cst_type;
use super::parser::{Parser, format_token_slice};
use super::*;
use crate::unified_lexer::{Span, TokenKind, visibility_of};

use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_DUP_FIELD, ERR_E_SYN_EXPECTED_ITEM, ERR_E_SYN_EXPECTED_TYPE,
    ERR_E_SYN_UNEXPECTED_TOKEN, ERR_E_SYN_UNIT_BODY,
};
const ERR_SYN_TYPE_BODY: &str = "E-SYN-TYPE-BODY";

impl<'a> Parser<'a> {
    pub(super) fn parse_angle_type_params(&mut self) -> Vec<String> {
        if self.peek_kind() != TokenKind::Lt {
            return Vec::new();
        }
        self.bump();
        let mut params = Vec::new();
        let mut depth: usize = 1;
        let mut current = String::new();
        while depth > 0 && self.peek_kind() != TokenKind::Eof {
            match self.peek_kind() {
                TokenKind::Lt => {
                    depth += 1;
                    let tok = self.bump();
                    current.push_str(&tok.lexeme);
                }
                TokenKind::Gt => {
                    depth -= 1;
                    let tok = self.bump();
                    if depth > 0 {
                        current.push_str(&tok.lexeme);
                    }
                }
                TokenKind::Comma if depth == 1 => {
                    self.bump();
                    let trimmed = current.trim();
                    if !trimmed.is_empty() {
                        params.push(trimmed.to_string());
                    }
                    current.clear();
                }
                _ => {
                    let tok = self.bump();
                    let needs_separator = current.ends_with(':')
                        || current.ends_with(',')
                        || (!current.is_empty()
                            && !current.ends_with('<')
                            && !matches!(
                                tok.kind,
                                TokenKind::Colon | TokenKind::Comma | TokenKind::Gt | TokenKind::Lt
                            ));
                    if needs_separator {
                        current.push(' ');
                    }
                    current.push_str(&tok.lexeme);
                }
            }
        }
        let trimmed = current.trim();
        if !trimmed.is_empty() {
            params.push(trimmed.to_string());
        }
        params
    }

    pub(super) fn parse_variant_payload_types(&mut self) -> (Vec<String>, Span) {
        let open = self.bump();
        let mut last_span = open.span;
        let mut payloads = Vec::new();
        let mut paren_depth: usize = 1;
        let mut angle_depth: usize = 0;
        let mut bracket_depth: usize = 0;
        let mut current = String::new();
        while paren_depth > 0 && self.peek_kind() != TokenKind::Eof {
            let tok = self.bump();
            last_span = tok.span;
            match tok.kind {
                TokenKind::LParen => {
                    paren_depth += 1;
                    current.push_str(&tok.lexeme);
                }
                TokenKind::RParen => {
                    paren_depth -= 1;
                    if paren_depth > 0 {
                        current.push_str(&tok.lexeme);
                    }
                }
                TokenKind::Lt => {
                    angle_depth += 1;
                    current.push_str(&tok.lexeme);
                }
                TokenKind::Gt => {
                    angle_depth = angle_depth.saturating_sub(1);
                    current.push_str(&tok.lexeme);
                }
                TokenKind::LBracket => {
                    bracket_depth += 1;
                    current.push_str(&tok.lexeme);
                }
                TokenKind::RBracket => {
                    bracket_depth = bracket_depth.saturating_sub(1);
                    current.push_str(&tok.lexeme);
                }
                TokenKind::Comma if paren_depth == 1 && angle_depth == 0 && bracket_depth == 0 => {
                    let trimmed = current.trim();
                    if !trimmed.is_empty() {
                        payloads.push(trimmed.to_string());
                    }
                    current.clear();
                }
                _ => {
                    let needs_separator = current.ends_with(':')
                        || current.ends_with(',')
                        || (!current.is_empty()
                            && !current.ends_with('<')
                            && !current.ends_with('(')
                            && !current.ends_with('[')
                            && !matches!(
                                tok.kind,
                                TokenKind::Colon
                                    | TokenKind::Comma
                                    | TokenKind::RParen
                                    | TokenKind::RBracket
                                    | TokenKind::Gt
                                    | TokenKind::Lt
                            ));
                    if needs_separator {
                        current.push(' ');
                    }
                    current.push_str(&tok.lexeme);
                }
            }
        }
        let trimmed = current.trim();
        if !trimmed.is_empty() {
            payloads.push(trimmed.to_string());
        }
        (payloads, last_span)
    }

    pub(super) fn parse_item(&mut self) -> Option<CstItem> {
        match self.peek_kind() {
            TokenKind::KwType => self.parse_p1_type_decl().map(CstItem::Type),
            TokenKind::KwFn => self.parse_p1_fn_decl().map(CstItem::Fn),
            TokenKind::KwUnit => self.parse_unit_decl().map(CstItem::Unit),
            TokenKind::KwPort => self.parse_port_decl().map(CstItem::Port),
            TokenKind::KwDecide => self.parse_decide_decl().map(CstItem::Decide),
            TokenKind::KwAlways | TokenKind::KwKeep | TokenKind::KwNever => {
                self.parse_invariant_decl().map(CstItem::Invariant)
            }
            TokenKind::KwBind => self.parse_bind_stmt(true).map(CstItem::TopBind),
            _ => {
                let tok = self.bump();
                self.error(
                    ERR_E_SYN_EXPECTED_ITEM,
                    format!(
                        "only type/fn/unit/port/decide/always/keep/never/bind are allowed at top level, found `{}`",
                        tok.lexeme
                    ),
                    tok.span,
                );
                None
            }
        }
    }

    /// Parses a P-1 `type` declaration: record `type Foo { a: Int }` / `type Foo(a: Int)`,
    /// enum `type E = A | B`, alias `type Alias = Int`, or refinement `type Pos = Int when it > 0`.
    pub(super) fn parse_p1_type_decl(&mut self) -> Option<CstTypeDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("type name")?;
        let type_params = self.parse_angle_type_params();

        match self.peek_kind() {
            TokenKind::LBrace => {
                let mut fields = Vec::new();
                let mut variants = Vec::new();
                let mut field_defaults = Vec::new();
                let mut methods = Vec::new();
                let mut invariants = Vec::new();
                let close_span = self.parse_type_body_members(
                    &mut fields,
                    &mut variants,
                    &mut field_defaults,
                    &mut methods,
                    &mut invariants,
                )?;
                let mut seen_fields: BTreeSet<String> = BTreeSet::new();
                for (fname, _) in &fields {
                    if !seen_fields.insert(fname.clone()) {
                        self.error(
                            ERR_E_SYN_DUP_FIELD,
                            format!("duplicate field `{fname}` in type `{name}`"),
                            kw.span.merge(close_span),
                        );
                    }
                }
                Some(CstTypeDecl {
                    name,
                    type_params,
                    fields,
                    field_defaults,
                    variants,
                    variant_payloads: Vec::new(),
                    methods,
                    invariants,
                    alias_target: None,
                    refinement: None,
                    span: kw.span.merge(close_span),
                })
            }
            TokenKind::LParen => {
                self.bump();
                let mut fields = Vec::new();
                let mut field_defaults = Vec::new();
                let mut methods = Vec::new();
                let mut invariants = Vec::new();
                let mut seen_fields: BTreeSet<String> = BTreeSet::new();
                while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
                    let before = self.pos;
                    let Some((fname, fspan)) = self.expect_ident("field") else {
                        break;
                    };
                    if !seen_fields.insert(fname.clone()) {
                        self.error(
                            ERR_E_SYN_DUP_FIELD,
                            format!("duplicate field `{fname}` in type `{name}`"),
                            fspan,
                        );
                    }
                    let ty_str = if self.peek_kind() == TokenKind::Colon {
                        self.bump();
                        let Some(ty) = self.parse_type() else {
                            break;
                        };
                        format_cst_type(&ty)
                    } else {
                        "_".to_string()
                    };
                    if self.peek_kind() == TokenKind::Eq {
                        self.bump();
                        let Some(default) = self.parse_expr() else {
                            break;
                        };
                        field_defaults.push((fname.clone(), default));
                    }
                    fields.push((fname, ty_str));
                    if self.peek_kind() == TokenKind::Comma {
                        self.bump();
                    }
                    if self.pos == before {
                        break;
                    }
                }
                let close = self.expect_token(TokenKind::RParen, "`)`")?;
                let mut end_span = close.span;
                if self.peek_kind() == TokenKind::LBrace {
                    let mut ignored_variants = Vec::new();
                    end_span = self.parse_type_body_members(
                        &mut fields,
                        &mut ignored_variants,
                        &mut field_defaults,
                        &mut methods,
                        &mut invariants,
                    )?;
                }
                Some(CstTypeDecl {
                    name,
                    type_params,
                    fields,
                    field_defaults,
                    variants: Vec::new(),
                    variant_payloads: Vec::new(),
                    methods,
                    invariants,
                    alias_target: None,
                    refinement: None,
                    span: kw.span.merge(end_span),
                })
            }
            TokenKind::Eq => {
                self.bump();
                // Sum-type enum with leading `|`: `type E = | A | B`
                if self.peek_kind() == TokenKind::Pipe {
                    let mut variants = Vec::new();
                    let mut variant_payloads = Vec::new();
                    let mut end_span = kw.span;
                    while self.peek_kind() == TokenKind::Pipe
                        || self.peek_kind() == TokenKind::Ident
                    {
                        if self.peek_kind() == TokenKind::Pipe {
                            self.bump();
                        }
                        if self.peek_kind() == TokenKind::Ident {
                            let vtok = self.bump();
                            end_span = vtok.span;
                            variants.push(vtok.lexeme.clone());
                            if self.peek_kind() == TokenKind::LParen {
                                let (payloads, pspan) = self.parse_variant_payload_types();
                                end_span = pspan;
                                variant_payloads.push((vtok.lexeme.clone(), payloads));
                            }
                        } else {
                            break;
                        }
                    }
                    return Some(CstTypeDecl {
                        name,
                        type_params,
                        fields: Vec::new(),
                        field_defaults: Vec::new(),
                        variants,
                        variant_payloads,
                        methods: Vec::new(),
                        invariants: Vec::new(),
                        alias_target: None,
                        refinement: None,
                        span: kw.span.merge(end_span),
                    });
                }

                let first_ty = self.parse_type()?;
                let mut end_span = first_ty.span();
                let first_str = format_cst_type(&first_ty);

                if self.peek_kind() == TokenKind::KwWhen {
                    self.bump();
                    let ref_start = self.pos;
                    let prev = self.in_header_expr;
                    self.in_header_expr = true;
                    let pred = self.parse_expr()?;
                    self.in_header_expr = prev;
                    let ref_end = self.pos;
                    end_span = pred.span();
                    let refinement = Some(format_token_slice(&self.tokens[ref_start..ref_end]));
                    Some(CstTypeDecl {
                        name,
                        type_params,
                        fields: Vec::new(),
                        field_defaults: Vec::new(),
                        variants: Vec::new(),
                        variant_payloads: Vec::new(),
                        methods: Vec::new(),
                        invariants: Vec::new(),
                        alias_target: Some(first_str),
                        refinement,
                        span: kw.span.merge(end_span),
                    })
                } else if self.peek_kind() == TokenKind::Pipe
                    || self.peek_kind() == TokenKind::LParen
                    || self.peek_kind() == TokenKind::Ident
                {
                    let mut variant_payloads = Vec::new();
                    if self.peek_kind() == TokenKind::LParen {
                        let (payloads, pspan) = self.parse_variant_payload_types();
                        end_span = pspan;
                        variant_payloads.push((first_str.clone(), payloads));
                    }
                    let mut variants = vec![first_str];
                    loop {
                        if self.peek_kind() == TokenKind::Pipe {
                            self.bump();
                        }
                        if self.peek_kind() == TokenKind::Ident {
                            let vtok = self.bump();
                            end_span = vtok.span;
                            variants.push(vtok.lexeme.clone());
                            if self.peek_kind() == TokenKind::LParen {
                                let (payloads, pspan) = self.parse_variant_payload_types();
                                end_span = pspan;
                                variant_payloads.push((vtok.lexeme.clone(), payloads));
                            }
                        } else {
                            break;
                        }
                    }
                    Some(CstTypeDecl {
                        name,
                        type_params,
                        fields: Vec::new(),
                        field_defaults: Vec::new(),
                        variants,
                        variant_payloads,
                        methods: Vec::new(),
                        invariants: Vec::new(),
                        alias_target: None,
                        refinement: None,
                        span: kw.span.merge(end_span),
                    })
                } else {
                    if self.peek_kind() == TokenKind::Semicolon {
                        end_span = self.bump().span;
                    }
                    Some(CstTypeDecl {
                        name,
                        type_params,
                        fields: Vec::new(),
                        field_defaults: Vec::new(),
                        variants: Vec::new(),
                        variant_payloads: Vec::new(),
                        methods: Vec::new(),
                        invariants: Vec::new(),
                        alias_target: Some(first_str),
                        refinement: None,
                        span: kw.span.merge(end_span),
                    })
                }
            }
            TokenKind::Colon => {
                self.reject_colon_block_if_present();
                None
            }
            _ => {
                let tok = self.peek();
                self.error(
                    ERR_SYN_TYPE_BODY,
                    "type declaration requires a `{ ... }`, `(...)`, or `= ...` body",
                    tok.span,
                );
                None
            }
        }
    }

    /// Parses fields (with optional `= default`), entity-level invariants
    /// (`always`/`keep`/`never`), and methods (`fn`) inside `type Name { ... }` or `type Name(...) { ... }`.
    pub(super) fn parse_type_body_members(
        &mut self,
        fields: &mut Vec<(String, String)>,
        variants: &mut Vec<String>,
        field_defaults: &mut Vec<(String, Expr)>,
        methods: &mut Vec<CstFnDecl>,
        invariants: &mut Vec<TypeInvariantDecl>,
    ) -> Option<Span> {
        self.bump(); // `{`
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            match self.peek_kind() {
                TokenKind::KwAlways | TokenKind::KwKeep | TokenKind::KwNever => {
                    if let Some(invariant) = self.parse_inline_invariant_clause() {
                        invariants.push(invariant);
                    }
                }
                TokenKind::KwFn => {
                    if let Some(method) = self.parse_p1_fn_decl() {
                        methods.push(method);
                    }
                }
                TokenKind::Comma | TokenKind::Semicolon => {
                    self.bump();
                }
                _ => {
                    let Some((fname, _)) = self.expect_ident("field") else {
                        break;
                    };
                    if self.peek_kind() != TokenKind::Colon
                        && fields.is_empty()
                        && fname.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        && matches!(self.peek_kind(), TokenKind::Comma | TokenKind::RBrace)
                    {
                        variants.push(fname);
                        if self.peek_kind() == TokenKind::Comma {
                            self.bump();
                        }
                        continue;
                    }
                    let ty_str = if self.peek_kind() == TokenKind::Colon {
                        self.bump();
                        let Some(ty) = self.parse_type() else {
                            break;
                        };
                        format_cst_type(&ty)
                    } else {
                        "_".to_string()
                    };
                    if self.peek_kind() == TokenKind::Eq {
                        self.bump();
                        let Some(default) = self.parse_expr() else {
                            break;
                        };
                        field_defaults.push((fname.clone(), default));
                    }
                    fields.push((fname, ty_str));
                    if self.peek_kind() == TokenKind::Comma
                        || self.peek_kind() == TokenKind::Semicolon
                    {
                        self.bump();
                    }
                }
            }
            if self.pos == before {
                break;
            }
        }
        let close = self.expect_token(TokenKind::RBrace, "`}`")?;
        Some(close.span)
    }

    /// Parses inline invariant clauses (`always`/`keep`/`never`) inside `unit`/`type`/`port` blocks.
    pub(super) fn parse_inline_invariant_clause(&mut self) -> Option<TypeInvariantDecl> {
        let keyword = self.bump();
        let kind = match keyword.kind {
            TokenKind::KwAlways => InvariantKind::Always,
            TokenKind::KwKeep => InvariantKind::Keep,
            TokenKind::KwNever => InvariantKind::Never,
            _ => return None,
        };
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let predicate = self.parse_expr();
        self.in_header_expr = prev;
        let predicate = predicate?;
        let mut proof_by = None;
        let mut proof_body = None;
        let mut end_span = predicate.span();
        if self.is_contextual("by") {
            self.bump();
            if let Some((path, path_span)) = self.parse_dotted_path("evidence path") {
                proof_by = Some(path);
                end_span = path_span;
            }
        }
        if self.peek_kind() == TokenKind::LBrace {
            proof_body = self.parse_block();
            if let Some(body) = &proof_body {
                end_span = body.span;
            }
        }
        if self.is_contextual("by") {
            self.bump();
            if let Some((path, path_span)) = self.parse_dotted_path("evidence path") {
                proof_by = Some(path);
                end_span = path_span;
            }
        }
        if self.peek_kind() == TokenKind::Semicolon {
            end_span = self.bump().span;
        }
        Some(TypeInvariantDecl {
            kind,
            predicate,
            proof_by,
            proof_body,
            span: keyword.span.merge(end_span),
        })
    }

    /// Parses a P-1 `fn` declaration: `fn f(x: Int) -> Int ! Db { ... }`.
    pub(super) fn parse_p1_fn_decl(&mut self) -> Option<CstFnDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("function name")?;
        let type_params = self.parse_angle_type_params();
        self.expect_token(TokenKind::LParen, "`(`")?;
        let param_decls = self.parse_param_list();
        let params: Vec<(String, String)> = param_decls
            .into_iter()
            .map(|p| (p.name, format_cst_type(&p.ty)))
            .collect();
        self.expect_token(TokenKind::RParen, "`)`")?;

        let ret_type = if self.peek_kind() == TokenKind::Arrow {
            self.bump();
            let ty = self.parse_type()?;
            Some(format_cst_type(&ty))
        } else {
            None
        };

        let mut effects = Vec::new();
        if self.peek_kind() == TokenKind::Bang {
            self.bump();
            while let Some((mut eff, _)) = self.expect_ident("effect name") {
                while self.peek_kind() == TokenKind::Dot {
                    self.bump();
                    if let Some((seg, _)) = self.expect_ident("effect path segment") {
                        eff.push('.');
                        eff.push_str(&seg);
                    } else {
                        break;
                    }
                }
                effects.push(eff);
                if self.peek_kind() == TokenKind::Comma {
                    self.bump();
                } else {
                    break;
                }
            }
        }

        if self.is_contextual("within") {
            let _ = self.parse_within_clause()?;
        }
        if self.is_contextual("round") {
            self.bump();
            let _ = self.expect_ident("rounding mode")?;
        }
        if self.reject_colon_block_if_present() {
            return None;
        }

        let body_start = self.pos;
        let body = self.parse_block()?;
        let body_end = self.pos;
        let body_src = format_token_slice(&self.tokens[body_start..body_end]);
        let span = kw.span.merge(body.span);
        Some(CstFnDecl {
            name,
            type_params,
            params,
            ret_type,
            effects,
            body_src,
            body,
            span,
        })
    }

    pub(super) fn parse_unit_decl(&mut self) -> Option<UnitDecl> {
        let kw = self.bump();
        let (name, name_span) = self.expect_ident("unit name")?;
        let visibility = visibility_of(&name);
        let (fields, end_span) = match self.peek_kind() {
            TokenKind::LParen => {
                self.bump();
                let mut fields = self.parse_field_list(TokenKind::RParen);
                let close = self.expect_token(TokenKind::RParen, "`)`")?;
                let mut end_span = close.span;
                if self.peek_kind() == TokenKind::LBrace {
                    self.bump();
                    let extra_fields = self.parse_field_list(TokenKind::RBrace);
                    let brace_close = self.expect_token(TokenKind::RBrace, "`}`")?;
                    fields.extend(extra_fields);
                    end_span = brace_close.span;
                }
                (fields, end_span)
            }
            TokenKind::LBrace => {
                self.bump();
                let fields = self.parse_field_list(TokenKind::RBrace);
                let close = self.expect_token(TokenKind::RBrace, "`}`")?;
                (fields, close.span)
            }
            TokenKind::Eq => {
                self.bump();
                let expr = self.parse_expr()?;
                (Vec::new(), expr.span())
            }
            TokenKind::Colon => {
                self.reject_colon_block_if_present();
                return None;
            }
            next if Self::is_top_level_item_start(next) => (Vec::new(), name_span),
            _ => {
                let tok = self.peek();
                self.error(
                    ERR_E_SYN_UNIT_BODY,
                    "unit declaration requires `(...)`, `{ ... }`, `= <dimension>`, or a standalone dimension name",
                    tok.span,
                );
                return None;
            }
        };
        Some(UnitDecl {
            name,
            visibility,
            fields,
            span: kw.span.merge(end_span),
        })
    }

    pub(super) fn parse_field_list(&mut self, closing: TokenKind) -> Vec<FieldDecl> {
        let mut fields = Vec::with_capacity(if self.peek_kind() == closing { 0 } else { 4 });
        let mut seen_fields: BTreeSet<String> = BTreeSet::new();
        while self.peek_kind() != closing && self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            if closing == TokenKind::RBrace {
                match self.peek_kind() {
                    TokenKind::KwAlways | TokenKind::KwKeep | TokenKind::KwNever => {
                        self.parse_inline_invariant_clause();
                        continue;
                    }
                    TokenKind::KwFn => {
                        let _ = self.parse_p1_fn_decl();
                        continue;
                    }
                    TokenKind::Comma | TokenKind::Semicolon => {
                        self.bump();
                        continue;
                    }
                    _ => {}
                }
            }
            let Some((name, start)) = self.expect_ident("field") else {
                break;
            };
            if !seen_fields.insert(name.clone()) {
                self.error(
                    ERR_E_SYN_DUP_FIELD,
                    format!("duplicate field `{name}`"),
                    start,
                );
            }
            let ty = if self.peek_kind() == TokenKind::Colon {
                self.bump();
                let Some(ty) = self.parse_type() else {
                    break;
                };
                ty
            } else {
                CstType::Named {
                    name: "_".to_string(),
                    args: Vec::new(),
                    span: start,
                }
            };
            let mut end_span = ty.span();
            if self.peek_kind() == TokenKind::Eq {
                self.bump();
                if let Some(default_expr) = self.parse_expr() {
                    end_span = default_expr.span();
                } else {
                    break;
                }
            }
            let span = start.merge(end_span);
            fields.push(FieldDecl { name, ty, span });
            if self.peek_kind() == TokenKind::Comma || self.peek_kind() == TokenKind::Semicolon {
                self.bump();
            } else if closing != TokenKind::RBrace && self.peek_kind() != TokenKind::Ident {
                break;
            }
            if self.pos == before {
                break;
            }
        }
        fields
    }

    pub(super) fn parse_port_body_members(&mut self) -> Option<(Vec<PortMethodDecl>, Span)> {
        self.bump(); // `{`
        let mut methods = Vec::new();
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            match self.peek_kind() {
                TokenKind::KwFn => {
                    let fn_kw = self.bump();
                    let Some((m_name, _)) = self.expect_ident("port method name") else {
                        break;
                    };
                    let _ = self.parse_angle_type_params();
                    if self.expect_token(TokenKind::LParen, "`(`").is_none() {
                        break;
                    }
                    let m_params = self.parse_param_list();
                    let Some(rp) = self.expect_token(TokenKind::RParen, "`)`") else {
                        break;
                    };
                    let mut end_span = rp.span;
                    let m_ret_ty = if self.peek_kind() == TokenKind::Arrow {
                        self.bump();
                        let Some(ty) = self.parse_type() else {
                            break;
                        };
                        end_span = ty.span();
                        Some(ty)
                    } else {
                        None
                    };
                    if self.peek_kind() == TokenKind::Bang {
                        self.bump();
                        loop {
                            if self.expect_ident("effect name").is_none() {
                                break;
                            }
                            while self.peek_kind() == TokenKind::Dot {
                                self.bump();
                                if self.expect_ident("effect path segment").is_none() {
                                    break;
                                }
                            }
                            if self.peek_kind() == TokenKind::Comma {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    }
                    let m_within = if self.is_contextual("within") {
                        let Some(w) = self.parse_within_clause() else {
                            break;
                        };
                        end_span = w.span();
                        Some(w)
                    } else {
                        None
                    };
                    if self.is_contextual("round") {
                        self.bump();
                        if self.expect_ident("rounding mode").is_none() {
                            break;
                        }
                    }
                    if self.peek_kind() == TokenKind::LBrace
                        && let Some(blk) = self.parse_block()
                    {
                        end_span = blk.span;
                    }
                    if self.peek_kind() == TokenKind::Semicolon {
                        end_span = self.bump().span;
                    }
                    methods.push(PortMethodDecl {
                        name: m_name,
                        params: m_params,
                        ret_ty: m_ret_ty,
                        within: m_within,
                        span: fn_kw.span.merge(end_span),
                    });
                }
                TokenKind::KwAlways | TokenKind::KwKeep | TokenKind::KwNever => {
                    self.parse_inline_invariant_clause();
                }
                TokenKind::Comma | TokenKind::Semicolon => {
                    self.bump();
                }
                _ => {
                    let tok = self.bump();
                    self.error(
                        ERR_E_SYN_UNEXPECTED_TOKEN,
                        format!(
                            "expected `fn` member declaration inside port block, found `{}`",
                            tok.lexeme
                        ),
                        tok.span,
                    );
                }
            }
            if self.pos == before {
                self.bump();
            }
        }
        let close = self.expect_token(TokenKind::RBrace, "`}`")?;
        Some((methods, close.span))
    }

    pub(super) fn parse_port_decl(&mut self) -> Option<PortDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("port name")?;
        let visibility = visibility_of(&name);
        if self.peek_kind() == TokenKind::LBrace {
            let (methods, close_span) = self.parse_port_body_members()?;
            let within = if self.is_contextual("within") {
                Some(self.parse_within_clause()?)
            } else {
                None
            };
            let end_span = within.as_ref().map_or(close_span, Expr::span);
            return Some(PortDecl {
                name,
                visibility,
                params: Vec::new(),
                ret_ty: None,
                within,
                methods,
                span: kw.span.merge(end_span),
            });
        }
        self.expect_token(TokenKind::LParen, "`(`")?;
        let params = self.parse_param_list();
        let mut end_span = self.expect_token(TokenKind::RParen, "`)`")?.span;
        let ret_ty = if self.peek_kind() == TokenKind::Arrow {
            self.bump();
            let ty = self.parse_type()?;
            end_span = ty.span();
            Some(ty)
        } else {
            None
        };
        let within = if self.is_contextual("within") {
            let expr = self.parse_within_clause()?;
            end_span = expr.span();
            Some(expr)
        } else {
            None
        };
        if self.peek_kind() == TokenKind::Semicolon {
            end_span = self.bump().span;
        }
        Some(PortDecl {
            name,
            visibility,
            params,
            ret_ty,
            within,
            methods: Vec::new(),
            span: kw.span.merge(end_span),
        })
    }

    pub(super) fn parse_decide_decl(&mut self) -> Option<DecideDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("decide function name")?;
        let visibility = visibility_of(&name);
        let params = if self.peek_kind() == TokenKind::LParen {
            self.bump();
            let params = self.parse_param_list();
            self.expect_token(TokenKind::RParen, "`)`")?;
            params
        } else {
            Vec::new()
        };
        let ret_ty = if self.peek_kind() == TokenKind::Arrow {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        let within = if self.is_contextual("within") {
            Some(self.parse_within_clause()?)
        } else {
            None
        };
        let round_mode = if self.is_contextual("round") {
            self.bump();
            let (mode, _) = self.expect_ident("rounding mode")?;
            Some(mode)
        } else {
            None
        };
        if self.reject_colon_block_if_present() {
            return None;
        }
        let body = self.parse_block()?;
        let span = kw.span.merge(body.span);
        Some(DecideDecl {
            name,
            visibility,
            params,
            ret_ty,
            within,
            round_mode,
            body,
            span,
        })
    }

    pub(super) fn parse_dotted_path(&mut self, label: &str) -> Option<(String, Span)> {
        let (mut path, start_span) = self.expect_ident(label)?;
        let mut end_span = start_span;
        while self.peek_kind() == TokenKind::Dot {
            self.bump();
            let (seg, seg_span) = self.expect_ident("path segment")?;
            path.push('.');
            path.push_str(&seg);
            end_span = seg_span;
        }
        Some((path, start_span.merge(end_span)))
    }

    pub(super) fn parse_invariant_decl(&mut self) -> Option<InvariantDecl> {
        let kw = self.bump();
        let kind = match kw.kind {
            TokenKind::KwAlways => InvariantKind::Always,
            TokenKind::KwKeep => InvariantKind::Keep,
            TokenKind::KwNever => InvariantKind::Never,
            _ => {
                self.error(
                    ERR_E_SYN_UNEXPECTED_TOKEN,
                    format!(
                        "expected invariant keyword `always`/`keep`/`never`, found `{}`",
                        kw.lexeme
                    ),
                    kw.span,
                );
                return None;
            }
        };
        let (name, _) = self.expect_ident("invariant name")?;
        let mut proof_by = if self.is_contextual("by") {
            self.bump();
            let (path, _) = self.parse_dotted_path("evidence path")?;
            Some(path)
        } else {
            None
        };
        if self.reject_colon_block_if_present() {
            return None;
        }
        let body = self.parse_block()?;
        let mut end_span = body.span;
        if proof_by.is_none() && self.is_contextual("by") {
            self.bump();
            let (path, path_span) = self.parse_dotted_path("evidence path")?;
            proof_by = Some(path);
            end_span = path_span;
        }
        let span = kw.span.merge(end_span);
        Some(InvariantDecl {
            kind,
            name,
            proof_by,
            body,
            span,
        })
    }

    pub(super) fn parse_param_list(&mut self) -> Vec<ParamDecl> {
        let mut params = Vec::with_capacity(if self.peek_kind() == TokenKind::RParen {
            0
        } else {
            4
        });
        while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
            let Some((name, start)) = self.expect_ident("parameter") else {
                break;
            };
            let ty = if self.peek_kind() == TokenKind::Colon {
                self.bump();
                let Some(ty) = self.parse_type() else {
                    break;
                };
                ty
            } else {
                CstType::Named {
                    name: "_".to_string(),
                    args: Vec::new(),
                    span: start,
                }
            };
            let mut end_span = ty.span();
            if self.peek_kind() == TokenKind::Eq {
                self.bump();
                if let Some(default_expr) = self.parse_expr() {
                    end_span = default_expr.span();
                } else {
                    break;
                }
            }
            let span = start.merge(end_span);
            params.push(ParamDecl { name, ty, span });
            if self.peek_kind() == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        params
    }

    pub(super) fn parse_within_clause(&mut self) -> Option<Expr> {
        self.bump(); // consume contextual `within`
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let expr = self.parse_expr();
        self.in_header_expr = prev;
        expr
    }

    pub(super) fn parse_type(&mut self) -> Option<CstType> {
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_type_inner();
        self.exit_depth();
        res
    }

    pub(super) fn parse_type_inner(&mut self) -> Option<CstType> {
        let mut ty = match self.peek_kind() {
            TokenKind::Ident => {
                let tok = self.bump();
                if tok.lexeme == "Fn" && self.peek_kind() == TokenKind::LParen {
                    self.bump();
                    let mut params = Vec::new();
                    while self.peek_kind() != TokenKind::RParen
                        && self.peek_kind() != TokenKind::Eof
                    {
                        params.push(self.parse_type()?);
                        if self.peek_kind() == TokenKind::Comma {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    let _close = self.expect_token(TokenKind::RParen, "`)`")?;
                    let _arrow = self.expect_token(TokenKind::Arrow, "`->`")?;
                    let ret = self.parse_type()?;
                    let end_span = ret.span();
                    CstType::Fn {
                        params,
                        ret: Box::new(ret),
                        span: tok.span.merge(end_span),
                    }
                } else {
                    let mut end_span = tok.span;
                    let mut args = Vec::new();
                    if self.peek_kind() == TokenKind::Lt {
                        self.bump();
                        while self.peek_kind() != TokenKind::Gt
                            && self.peek_kind() != TokenKind::Eof
                        {
                            args.push(self.parse_type()?);
                            if self.peek_kind() == TokenKind::Comma {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                        end_span = self.expect_token(TokenKind::Gt, "`>`")?.span;
                    }
                    CstType::Named {
                        name: tok.lexeme.clone(),
                        args,
                        span: tok.span.merge(end_span),
                    }
                }
            }
            TokenKind::LBracket => {
                let open = self.bump();
                let first = self.parse_type()?;
                if self.peek_kind() == TokenKind::Colon {
                    self.bump();
                    let val = self.parse_type()?;
                    let close = self.expect_token(TokenKind::RBracket, "`]`")?;
                    CstType::Map {
                        key: Box::new(first),
                        val: Box::new(val),
                        span: open.span.merge(close.span),
                    }
                } else {
                    let close = self.expect_token(TokenKind::RBracket, "`]`")?;
                    CstType::List {
                        elem: Box::new(first),
                        span: open.span.merge(close.span),
                    }
                }
            }
            TokenKind::IntLit => {
                let tok = self.bump();
                CstType::Named {
                    name: tok.lexeme.clone(),
                    args: Vec::new(),
                    span: tok.span,
                }
            }
            TokenKind::LParen => {
                let open = self.bump();
                let close = self.expect_token(TokenKind::RParen, "`)`")?;
                CstType::Unit(open.span.merge(close.span))
            }
            _ => {
                let tok = self.peek();
                self.error(
                    ERR_E_SYN_EXPECTED_TYPE,
                    format!("expected type expression, found `{}`", tok.lexeme),
                    tok.span,
                );
                return None;
            }
        };
        while self.peek_kind() == TokenKind::Question {
            let q_tok = self.bump();
            let span = ty.span().merge(q_tok.span);
            ty = CstType::Named {
                name: "Option".to_string(),
                args: vec![ty],
                span,
            };
        }
        Some(ty)
    }
}
