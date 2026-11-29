// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
//! Recursive-descent and Pratt expression parser for `gift-v1-frontend`.

use crate::diagnostic_catalog_ssot::{ERR_E_SYN_EXPECTED_IDENT, ERR_E_SYN_UNEXPECTED_TOKEN};
use crate::{
    BinOp, Block, DesignDecl, DesignOnDecl, DesignSpecItem, DesignStateDecl, EffectDecl, EffectOp,
    EnumDecl, Expr, FnDecl, FrontendDiag, Keyword, MatchArm, ModuleDecl, Param, Program,
    RecordDecl, RecordField, Span, SpecConservesDecl, Stmt, Token, TokenKind, Type, UseDecl, lex,
};
use std::collections::BTreeSet;

const ERR_E_SYN_EXPECTED_SEMI: &str = "E-SYN-EXPECTED-SEMI";
const ERR_E_SYN_EXPECTED_TYPE_BODY: &str = "E-SYN-EXPECTED-TYPE-BODY";
const ERR_E_SYN_RECURSION_LIMIT: &str = "E-SYN-RECURSION-LIMIT";
const ERR_E_SYN_TOP_LEVEL: &str = "E-SYN-TOP-LEVEL";
const ERR_E_SYN_UNEXPECTED_EOF: &str = "E-SYN-UNEXPECTED-EOF";
const ERR_E_TOT_UNBOUNDED_LOOP: &str = "E-TOT-UNBOUNDED-LOOP";

// ============================================================================
// Parser (Recursive Descent + Pratt Expression Parser)
// ============================================================================

/// Hard recursion depth limit to prevent stack overflow on deeply nested inputs.
pub const MAX_RECURSION_DEPTH: usize = 48;

/// Lex and parse a Gift v1 source string into a `Program` AST.
pub fn parse(src: &str) -> Result<Program, FrontendDiag> {
    let tokens = lex(src)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        depth: 0,
    };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn enter_recursion(&mut self) -> Result<(), FrontendDiag> {
        if self.depth >= MAX_RECURSION_DEPTH {
            return Err(FrontendDiag::new(
                ERR_E_SYN_RECURSION_LIMIT,
                format!("maximum nesting/recursion depth ({MAX_RECURSION_DEPTH}) exceeded"),
                self.current_span(),
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave_recursion(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn with_recursion_guard<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, FrontendDiag>,
    ) -> Result<T, FrontendDiag> {
        self.enter_recursion()?;
        let res = f(self);
        self.leave_recursion();
        res
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn current_span(&self) -> Span {
        if let Some(tok) = self.peek() {
            tok.span
        } else if let Some(last) = self.tokens.last() {
            last.span
        } else {
            Span::zero()
        }
    }

    fn advance(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn check_kind(&self, kind: &TokenKind) -> bool {
        self.peek().is_some_and(|t| &t.kind == kind)
    }

    fn check_kw(&self, kw: Keyword) -> bool {
        self.peek()
            .is_some_and(|t| matches!(t.kind, TokenKind::Keyword(k) if k == kw))
    }

    fn expect_kind(&mut self, expected: TokenKind, label: &str) -> Result<Token, FrontendDiag> {
        if self.check_kind(&expected) {
            self.advance().ok_or_else(|| {
                FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_EOF,
                    format!("expected {label}, found end of input"),
                    self.current_span(),
                )
            })
        } else if let Some(tok) = self.peek().cloned() {
            Err(FrontendDiag::new(
                ERR_E_SYN_UNEXPECTED_TOKEN,
                format!("expected {label}, found `{:?}`", tok.kind),
                tok.span,
            ))
        } else {
            Err(FrontendDiag::new(
                ERR_E_SYN_UNEXPECTED_EOF,
                format!("expected {label}, found end of input"),
                self.current_span(),
            ))
        }
    }

    fn expect_kw(&mut self, kw: Keyword) -> Result<Token, FrontendDiag> {
        self.expect_kind(TokenKind::Keyword(kw), kw.as_str())
    }

    fn expect_ident(&mut self, label: &str) -> Result<(String, Span), FrontendDiag> {
        let Some(tok) = self.peek().cloned() else {
            return Err(FrontendDiag::new(
                ERR_E_SYN_UNEXPECTED_EOF,
                format!("expected {label}, found end of input"),
                self.current_span(),
            ));
        };
        if let TokenKind::Ident(name) = tok.kind {
            self.pos += 1;
            Ok((name, tok.span))
        } else {
            Err(FrontendDiag::new(
                ERR_E_SYN_EXPECTED_IDENT,
                format!("expected {label}, found `{:?}`", tok.kind),
                tok.span,
            ))
        }
    }

    fn expect_path_segment(&mut self, label: &str) -> Result<(String, Span), FrontendDiag> {
        let Some(tok) = self.peek().cloned() else {
            return Err(FrontendDiag::new(
                ERR_E_SYN_UNEXPECTED_EOF,
                format!("expected {label}, found end of input"),
                self.current_span(),
            ));
        };
        match tok.kind {
            TokenKind::Ident(name) => {
                self.pos += 1;
                Ok((name, tok.span))
            }
            TokenKind::Keyword(kw) => {
                self.pos += 1;
                Ok((kw.as_str().to_string(), tok.span))
            }
            _ => Err(FrontendDiag::new(
                ERR_E_SYN_EXPECTED_IDENT,
                format!("expected {label}, found `{:?}`", tok.kind),
                tok.span,
            )),
        }
    }

    fn parse_dotted_path(&mut self, label: &str) -> Result<Vec<String>, FrontendDiag> {
        let (first, _) = self.expect_path_segment(label)?;
        let mut path = vec![first];
        while self.check_kind(&TokenKind::Dot) || self.check_kind(&TokenKind::ColonColon) {
            self.advance();
            let (seg, _) = self.expect_path_segment(label)?;
            path.push(seg);
        }
        Ok(path)
    }

    fn parse_module_decl(&mut self) -> Result<ModuleDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Module)?;
        let path = self.parse_dotted_path("module path segment")?;
        let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
        Ok(ModuleDecl {
            path,
            span: Span::new(
                kw_tok.span.start,
                semi.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_use_decl(&mut self) -> Result<UseDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Use)?;
        let path = self.parse_dotted_path("import path segment")?;
        let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
        Ok(UseDecl {
            path,
            span: Span::new(
                kw_tok.span.start,
                semi.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_design_decl(&mut self) -> Result<DesignDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Design)?;
        let (name, _) = self.expect_ident("design name")?;
        self.expect_kind(TokenKind::LBrace, "`{`")?;

        let mut states = Vec::new();
        let mut transitions = Vec::new();
        let mut specs = Vec::new();

        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_EOF,
                    "unterminated `design` block",
                    self.current_span(),
                ));
            }

            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Ident(s)) if s == "state") {
                let Some(st_tok) = self.advance() else {
                    return Err(FrontendDiag::new(
                        ERR_E_SYN_UNEXPECTED_EOF,
                        "expected `state`, found end of input",
                        self.current_span(),
                    ));
                };
                let (field_name, field_span) = self.expect_ident("state field name")?;
                self.expect_kind(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let neg = if self.check_kind(&TokenKind::Minus) {
                    self.advance();
                    true
                } else {
                    false
                };
                let init = match self.advance() {
                    Some(Token {
                        kind: TokenKind::IntLit(v),
                        ..
                    }) => {
                        if neg {
                            -v
                        } else {
                            v
                        }
                    }
                    Some(Token {
                        kind: TokenKind::DecimalLit(raw),
                        span,
                    }) => {
                        let (m, _) = crate::decimal_units_lowering::parse_decimal_literal(&raw)
                            .map_err(|msg| {
                                FrontendDiag::new(
                                    crate::decimal_units_lowering::ERR_LIT_DECIMAL_INVALID,
                                    msg,
                                    span,
                                )
                            })?;
                        if neg { -m } else { m }
                    }
                    Some(Token {
                        kind: TokenKind::DurationLit(raw),
                        span,
                    }) => {
                        let ms = crate::decimal_units_lowering::parse_duration_literal(&raw)
                            .map_err(|msg| {
                                FrontendDiag::new(
                                    crate::decimal_units_lowering::ERR_LIT_DURATION_INVALID,
                                    msg,
                                    span,
                                )
                            })?;
                        if neg { -ms } else { ms }
                    }
                    other => {
                        return Err(FrontendDiag::new(
                            ERR_E_SYN_UNEXPECTED_TOKEN,
                            format!(
                                "expected integer initial value for state `{field_name}`, found `{other:?}`"
                            ),
                            field_span,
                        ));
                    }
                };
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                states.push(DesignStateDecl {
                    name: field_name,
                    ty,
                    init,
                    span: Span::new(
                        st_tok.span.start,
                        semi.span.end,
                        st_tok.span.line,
                        st_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::On) {
                let on_tok = self.expect_kw(Keyword::On)?;
                let (cmd_name, _) = self.expect_ident("command name")?;
                let (param_name, param_ty) = if self.check_kind(&TokenKind::LParen) {
                    let params = self.parse_param_list()?;
                    if let Some(first) = params.into_iter().next() {
                        (first.name, first.ty)
                    } else {
                        (String::new(), Type::Int)
                    }
                } else {
                    (String::new(), Type::Int)
                };
                let guard = if self.check_kw(Keyword::When) {
                    self.advance();
                    Some(self.parse_expr_inner(0, false)?)
                } else {
                    None
                };
                self.expect_kind(TokenKind::LBrace, "`{`")?;
                let mut updates = Vec::new();
                while !self.check_kind(&TokenKind::RBrace) {
                    if self.peek().is_none() {
                        return Err(FrontendDiag::new(
                            ERR_E_SYN_UNEXPECTED_EOF,
                            "unterminated `on` transition block",
                            self.current_span(),
                        ));
                    }
                    let (target, _) = self.expect_ident("state field name")?;
                    self.expect_kind(TokenKind::Eq, "`=`")?;
                    let val = self.parse_expr(0)?;
                    self.expect_kind(TokenKind::Semi, "`;`")?;
                    updates.push((target, val));
                }
                let rb = self.expect_kind(TokenKind::RBrace, "`}`")?;
                transitions.push(DesignOnDecl {
                    cmd_name,
                    param_name,
                    param_ty,
                    guard,
                    updates,
                    span: Span::new(
                        on_tok.span.start,
                        rb.span.end,
                        on_tok.span.line,
                        on_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::Spec) {
                self.advance();
                if self.check_kw(Keyword::Conserves) {
                    self.advance();
                    let (f1, _) = self.expect_ident("conserved state field name")?;
                    if self.check_kind(&TokenKind::Plus) || self.check_kind(&TokenKind::Comma) {
                        self.advance();
                        let (f2, _) = self.expect_ident("second conserved state field name")?;
                        self.expect_kind(TokenKind::Semi, "`;`")?;
                        specs.push(DesignSpecItem::ConservesPair(f1, f2));
                    } else {
                        self.expect_kind(TokenKind::Semi, "`;`")?;
                        specs.push(DesignSpecItem::ConservesSingle(f1));
                    }
                } else if self.check_kw(Keyword::Must) {
                    self.advance();
                    let inv = self.parse_expr(0)?;
                    self.expect_kind(TokenKind::Semi, "`;`")?;
                    specs.push(DesignSpecItem::Must(inv));
                } else if self.check_kw(Keyword::Forbid) {
                    self.advance();
                    let forbidden = self.parse_expr(0)?;
                    self.expect_kind(TokenKind::Semi, "`;`")?;
                    specs.push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(forbidden))));
                } else {
                    return Err(FrontendDiag::new(
                        ERR_E_SYN_UNEXPECTED_TOKEN,
                        "expected `conserves`, `must`, or `forbid` after `spec` inside `design`",
                        self.current_span(),
                    ));
                }
            } else {
                let Some(tok) = self.peek().cloned() else {
                    return Err(FrontendDiag::new(
                        ERR_E_SYN_UNEXPECTED_EOF,
                        "unterminated `design` block",
                        self.current_span(),
                    ));
                };
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_TOKEN,
                    format!(
                        "expected `state`, `on`, or `spec` inside `design`, found `{:?}`",
                        tok.kind
                    ),
                    tok.span,
                ));
            }
        }

        let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(DesignDecl {
            name,
            states,
            transitions,
            specs,
            span: Span::new(
                kw_tok.span.start,
                rbrace.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_program(&mut self) -> Result<Program, FrontendDiag> {
        let mut module = None;
        let mut uses = Vec::new();
        let mut records = Vec::new();
        let mut enums = Vec::new();
        let mut specs = Vec::new();
        let mut effects = Vec::new();
        let mut designs = Vec::new();
        let mut functions = Vec::new();

        while self.peek().is_some() {
            // Optional `pub` visibility modifier
            if self.check_kw(Keyword::Pub) {
                self.advance();
            }

            if self.check_kw(Keyword::Module) {
                module = Some(self.parse_module_decl()?);
            } else if self.check_kw(Keyword::Use) {
                uses.push(self.parse_use_decl()?);
            } else if self.check_kw(Keyword::Type) {
                self.parse_type_decl(&mut records, &mut enums)?;
            } else if self.check_kw(Keyword::Spec) {
                specs.push(self.parse_spec_conserves_decl()?);
            } else if self.check_kw(Keyword::Effect) {
                effects.push(self.parse_effect_decl()?);
            } else if self.check_kw(Keyword::Design) {
                designs.push(self.parse_design_decl()?);
            } else if self.check_kw(Keyword::Fn) {
                functions.push(self.parse_fn_decl()?);
            } else {
                let tok = self.peek().cloned().ok_or_else(|| {
                    FrontendDiag::new(
                        ERR_E_SYN_UNEXPECTED_EOF,
                        "expected `module`, `use`, `type`, `spec`, `effect`, `design`, or `fn` declaration",
                        self.current_span(),
                    )
                })?;
                return Err(FrontendDiag::new(
                    ERR_E_SYN_TOP_LEVEL,
                    format!(
                        "expected top-level `module`, `use`, `type`, `spec`, `effect`, `design`, or `fn` declaration, found `{:?}`",
                        tok.kind
                    ),
                    tok.span,
                ));
            }
        }

        Ok(Program {
            module,
            uses,
            records,
            enums,
            specs,
            spec_decls: Vec::new(),
            effects,
            designs,
            functions,
        })
    }

    fn parse_record_brace_decl(
        &mut self,
        kw_tok: &Token,
        name: String,
    ) -> Result<RecordDecl, FrontendDiag> {
        self.advance();
        let mut fields = Vec::new();
        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_EOF,
                    "unterminated record type declaration",
                    self.current_span(),
                ));
            }
            let (field_name, field_span) = self.expect_ident("record field name")?;
            self.expect_kind(TokenKind::Colon, "`:`")?;
            let field_ty = self.parse_type()?;
            fields.push(RecordField {
                name: field_name,
                ty: field_ty,
                default: None,
                span: field_span,
            });
            if self.check_kind(&TokenKind::Comma) {
                self.advance();
                if self.check_kind(&TokenKind::RBrace) {
                    break;
                }
            } else {
                break;
            }
        }
        let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
        let end = if self.check_kind(&TokenKind::Semi) {
            self.advance().map_or(rbrace.span.end, |t| t.span.end)
        } else {
            rbrace.span.end
        };
        Ok(RecordDecl {
            name,
            fields,
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span: Span::new(kw_tok.span.start, end, kw_tok.span.line, kw_tok.span.col),
        })
    }

    fn parse_enum_variants_decl(
        &mut self,
        kw_tok: &Token,
        name: String,
    ) -> Result<EnumDecl, FrontendDiag> {
        if self.check_kind(&TokenKind::Pipe) {
            self.advance();
        }
        let mut variants = Vec::new();
        loop {
            let (next_variant, _) = self.expect_ident("enum variant name")?;
            variants.push(next_variant);
            if self.check_kind(&TokenKind::LParen) {
                self.advance();
                while !self.check_kind(&TokenKind::RParen) {
                    if self.peek().is_none() {
                        break;
                    }
                    self.advance();
                }
                if self.check_kind(&TokenKind::RParen) {
                    self.advance();
                }
            }
            if !self.check_kind(&TokenKind::Pipe) {
                break;
            }
            self.advance();
        }
        let end = if self.check_kind(&TokenKind::Semi) {
            self.advance().map_or(kw_tok.span.end, |t| t.span.end)
        } else {
            kw_tok.span.end
        };
        Ok(EnumDecl {
            name,
            variants,
            variant_payloads: Vec::new(),
            span: Span::new(kw_tok.span.start, end, kw_tok.span.line, kw_tok.span.col),
        })
    }

    fn parse_type_decl(
        &mut self,
        records: &mut Vec<RecordDecl>,
        enums: &mut Vec<EnumDecl>,
    ) -> Result<(), FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Type)?;
        let (name, _) = self.expect_ident("type name")?;
        if self.check_kind(&TokenKind::LParen) {
            self.advance();
            let mut fields = Vec::new();
            while !self.check_kind(&TokenKind::RParen) {
                let (field_name, field_span) = self.expect_ident("record field name")?;
                self.expect_kind(TokenKind::Colon, "`:`")?;
                let field_ty = self.parse_type()?;
                fields.push(RecordField {
                    name: field_name,
                    ty: field_ty,
                    default: None,
                    span: field_span,
                });
                if self.check_kind(&TokenKind::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
            let rparen = self.expect_kind(TokenKind::RParen, "`)`")?;
            if self.check_kind(&TokenKind::LBrace) {
                self.advance();
                let mut depth = 1u32;
                while depth > 0 {
                    if self.check_kind(&TokenKind::LBrace) {
                        depth += 1;
                        self.advance();
                    } else if self.check_kind(&TokenKind::RBrace) {
                        depth -= 1;
                        self.advance();
                    } else if self.peek().is_none() {
                        break;
                    } else {
                        self.advance();
                    }
                }
            }
            let end = rparen.span.end;
            records.push(RecordDecl {
                name,
                fields,
                methods: Vec::new(),
                invariants: Vec::new(),
                is_unit: false,
                span: Span::new(kw_tok.span.start, end, kw_tok.span.line, kw_tok.span.col),
            });
            Ok(())
        } else if self.check_kind(&TokenKind::Eq) {
            self.advance();
            if self.check_kind(&TokenKind::LBrace) {
                records.push(self.parse_record_brace_decl(&kw_tok, name)?);
                Ok(())
            } else if self.check_kind(&TokenKind::Pipe)
                || matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Ident(_)))
            {
                enums.push(self.parse_enum_variants_decl(&kw_tok, name)?);
                Ok(())
            } else {
                Err(FrontendDiag::new(
                    ERR_E_SYN_EXPECTED_TYPE_BODY,
                    "expected record `(...)` / `{...}` or enum `| Variant(...)`",
                    self.current_span(),
                ))
            }
        } else if self.check_kind(&TokenKind::LBrace) {
            records.push(self.parse_record_brace_decl(&kw_tok, name)?);
            Ok(())
        } else {
            enums.push(self.parse_enum_variants_decl(&kw_tok, name)?);
            Ok(())
        }
    }

    fn parse_spec_conserves_decl(&mut self) -> Result<SpecConservesDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Spec)?;
        self.expect_kw(Keyword::Conserves)?;
        let (name, _) = self.expect_ident("conservation law name")?;
        let params = self.parse_param_list()?;
        let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
        Ok(SpecConservesDecl {
            name,
            params,
            span: Span::new(
                kw_tok.span.start,
                semi.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_effect_decl(&mut self) -> Result<EffectDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Effect)?;
        let (name, _) = self.expect_ident("effect name")?;
        let mut ops = Vec::new();

        if self.check_kind(&TokenKind::Semi) {
            let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
            return Ok(EffectDecl {
                name,
                ops,
                span: Span::new(
                    kw_tok.span.start,
                    semi.span.end,
                    kw_tok.span.line,
                    kw_tok.span.col,
                ),
            });
        }

        self.expect_kind(TokenKind::LBrace, "`{` or `;`")?;
        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_EOF,
                    "unterminated `effect` block",
                    self.current_span(),
                ));
            }
            if self.check_kw(Keyword::Fn) {
                self.advance();
            }
            let (op_name, op_span) = self.expect_ident("effect operation name")?;
            let params = if self.check_kind(&TokenKind::LParen) {
                self.parse_param_list()?
            } else {
                Vec::new()
            };
            let ret_ty = if self.check_kind(&TokenKind::Arrow) {
                self.advance();
                self.parse_type()?
            } else {
                Type::Int
            };
            self.expect_kind(TokenKind::Semi, "`;`")?;
            ops.push(EffectOp {
                name: op_name,
                params,
                ret_ty,
                span: op_span,
            });
        }
        let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(EffectDecl {
            name,
            ops,
            span: Span::new(
                kw_tok.span.start,
                rbrace.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_fn_decl(&mut self) -> Result<FnDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Fn)?;
        let (name, _) = self.expect_ident("function name")?;

        let mut type_params = Vec::new();
        if self.check_kind(&TokenKind::Lt) {
            self.advance();
            if !self.check_kind(&TokenKind::Gt) {
                loop {
                    let (tp, _) = self.expect_ident("type parameter name")?;
                    type_params.push(tp);
                    if self.check_kind(&TokenKind::Comma) {
                        self.advance();
                        if self.check_kind(&TokenKind::Gt) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.expect_kind(TokenKind::Gt, "`>`")?;
        }

        let params = self.parse_param_list()?;
        self.expect_kind(TokenKind::Arrow, "`->`")?;
        let ret_ty = self.parse_type()?;

        let mut effects = BTreeSet::new();
        if self.check_kw(Keyword::With) {
            self.advance();
            let (first_eff, _) = self.expect_ident("effect name")?;
            effects.insert(first_eff);
            while self.check_kind(&TokenKind::Plus) || self.check_kind(&TokenKind::Comma) {
                self.advance();
                let (next_eff, _) = self.expect_ident("effect name")?;
                effects.insert(next_eff);
            }
        }

        let body = self.parse_block()?;
        let end = body.span.end;
        Ok(FnDecl {
            name,
            type_params,
            params,
            ret_ty,
            effects,
            body,
            span: Span::new(kw_tok.span.start, end, kw_tok.span.line, kw_tok.span.col),
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<Param>, FrontendDiag> {
        self.expect_kind(TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        if !self.check_kind(&TokenKind::RParen) {
            loop {
                let (name, name_span) = self.expect_ident("parameter name")?;
                self.expect_kind(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                params.push(Param {
                    name,
                    ty,
                    span: name_span,
                });
                if self.check_kind(&TokenKind::Comma) {
                    self.advance();
                    if self.check_kind(&TokenKind::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect_kind(TokenKind::RParen, "`)`")?;
        Ok(params)
    }

    fn parse_type(&mut self) -> Result<Type, FrontendDiag> {
        self.with_recursion_guard(|this| this.parse_type_inner())
    }

    fn parse_type_inner(&mut self) -> Result<Type, FrontendDiag> {
        let (name, span) = self.expect_ident("type name")?;
        // Hard determinism rule: immediately reject HashMap / HashSet via collections_lowering.
        let check_col = crate::collections_lowering::CollectionType::Named(name.clone());
        if let Err(msg) = crate::collections_lowering::lower_collection_type_to_rust(&check_col) {
            return Err(FrontendDiag::new(
                crate::collections_lowering::ERR_COL_NONDETERMINISTIC,
                msg,
                span,
            ));
        }
        if self.check_kind(&TokenKind::Lt) {
            self.advance();
            let mut args = Vec::new();
            if !self.check_kind(&TokenKind::Gt) {
                loop {
                    args.push(self.parse_type()?);
                    if self.check_kind(&TokenKind::Comma) {
                        self.advance();
                        if self.check_kind(&TokenKind::Gt) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.expect_kind(TokenKind::Gt, "`>`")?;
            return Ok(Type::Generic { name, args });
        }
        match name.as_str() {
            "Int" => Ok(Type::Int),
            "Bool" => Ok(Type::Bool),
            other => Ok(Type::Named(other.to_string())),
        }
    }

    fn parse_block(&mut self) -> Result<Block, FrontendDiag> {
        self.with_recursion_guard(|this| this.parse_block_inner())
    }

    fn parse_block_inner(&mut self) -> Result<Block, FrontendDiag> {
        let lbrace = self.expect_kind(TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        let mut tail = None;

        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_EOF,
                    "unterminated `{` block",
                    self.current_span(),
                ));
            }

            if let Some(TokenKind::Ident(name)) = self.peek().map(|tok| tok.kind.clone())
                && name == "bind"
            {
                let bind_tok = self.advance().ok_or_else(|| {
                    FrontendDiag::new(
                        ERR_E_SYN_UNEXPECTED_EOF,
                        "unterminated `bind` statement",
                        self.current_span(),
                    )
                })?;
                let (name, _) = self.expect_ident("bind variable name")?;
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let value = self.parse_expr(0)?;
                if self.check_kind(&TokenKind::Semi) {
                    let semi = self.advance().ok_or_else(|| {
                        FrontendDiag::new(
                            ERR_E_SYN_UNEXPECTED_EOF,
                            "unterminated `bind` statement",
                            self.current_span(),
                        )
                    })?;
                    stmts.push(Stmt::Let {
                        name,
                        ty: None,
                        value,
                        span: Span::new(
                            bind_tok.span.start,
                            semi.span.end,
                            bind_tok.span.line,
                            bind_tok.span.col,
                        ),
                    });
                } else {
                    stmts.push(Stmt::Let {
                        name,
                        ty: None,
                        value,
                        span: bind_tok.span,
                    });
                }
            } else if let Some(TokenKind::Ident(name)) = self.peek().map(|tok| tok.kind.clone())
                && name == "check"
            {
                let check_tok = self.advance().ok_or_else(|| {
                    FrontendDiag::new(
                        ERR_E_SYN_UNEXPECTED_EOF,
                        "unterminated `check` statement",
                        self.current_span(),
                    )
                })?;
                let cond = self.parse_expr(0)?;
                self.expect_kw(Keyword::Else)?;
                let fallback = self.parse_expr(0)?;
                if self.check_kind(&TokenKind::Semi) {
                    self.advance();
                }
                stmts.push(Stmt::Expr {
                    expr: Expr::Call {
                        name: "check".to_string(),
                        args: vec![cond, fallback],
                    },
                    span: check_tok.span,
                });
            } else if self.check_kw(Keyword::Let) {
                let let_tok = self.expect_kw(Keyword::Let)?;
                let (name, _) = self.expect_ident("variable name")?;
                let ty = if self.check_kind(&TokenKind::Colon) {
                    self.advance();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let value = self.parse_expr(0)?;
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                stmts.push(Stmt::Let {
                    name,
                    ty,
                    value,
                    span: Span::new(
                        let_tok.span.start,
                        semi.span.end,
                        let_tok.span.line,
                        let_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::Var) {
                let var_tok = self.expect_kw(Keyword::Var)?;
                let (name, _) = self.expect_ident("mutable variable name")?;
                let ty = if self.check_kind(&TokenKind::Colon) {
                    self.advance();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let value = self.parse_expr(0)?;
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                stmts.push(Stmt::Var {
                    name,
                    ty,
                    value,
                    span: Span::new(
                        var_tok.span.start,
                        semi.span.end,
                        var_tok.span.line,
                        var_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::For) {
                let for_tok = self.expect_kw(Keyword::For)?;
                let (var, _) = self.expect_ident("loop variable name")?;
                self.expect_kw(Keyword::In)?;
                let start = self.parse_expr_inner(0, false)?;
                self.expect_kind(TokenKind::DotDot, "`..`")?;
                let end_expr = self.parse_expr_inner(0, false)?;
                let body = self.parse_block()?;
                let end_pos = body.span.end;
                stmts.push(Stmt::For {
                    var,
                    start,
                    end: end_expr,
                    body,
                    span: Span::new(
                        for_tok.span.start,
                        end_pos,
                        for_tok.span.line,
                        for_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::While) || self.check_kw(Keyword::Loop) {
                return Err(FrontendDiag::new(
                    ERR_E_TOT_UNBOUNDED_LOOP,
                    format!(
                        "{ERR_E_TOT_UNBOUNDED_LOOP}: unbounded while/loop is forbidden in Gift v1.0; use bounded 'for i in 0..N' instead"
                    ),
                    self.current_span(),
                ));
            } else if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Ident(_)))
                && matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::Eq))
            {
                let (name, name_span) = self.expect_ident("assignment target")?;
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let value = self.parse_expr(0)?;
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                stmts.push(Stmt::Assign {
                    name,
                    value,
                    span: Span::new(
                        name_span.start,
                        semi.span.end,
                        name_span.line,
                        name_span.col,
                    ),
                });
            } else if self.check_kw(Keyword::Return) {
                let ret_tok = self.expect_kw(Keyword::Return)?;
                let value = self.parse_expr(0)?;
                let end = if self.check_kind(&TokenKind::Semi) {
                    self.advance()
                        .map_or_else(|| self.current_span().end, |t| t.span.end)
                } else {
                    self.current_span().end
                };
                stmts.push(Stmt::Return {
                    value,
                    span: Span::new(ret_tok.span.start, end, ret_tok.span.line, ret_tok.span.col),
                });
            } else {
                let expr_span = self.current_span();
                let expr = self.parse_expr(0)?;
                if self.check_kind(&TokenKind::Semi) {
                    let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                    stmts.push(Stmt::Expr {
                        expr,
                        span: Span::new(
                            expr_span.start,
                            semi.span.end,
                            expr_span.line,
                            expr_span.col,
                        ),
                    });
                } else if self.check_kind(&TokenKind::RBrace) {
                    tail = Some(Box::new(expr));
                    break;
                } else {
                    return Err(FrontendDiag::new(
                        ERR_E_SYN_EXPECTED_SEMI,
                        "expected `;` or `}` after expression",
                        self.current_span(),
                    ));
                }
            }
        }

        let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(Block {
            stmts,
            tail,
            span: Span::new(
                lbrace.span.start,
                rbrace.span.end,
                lbrace.span.line,
                lbrace.span.col,
            ),
        })
    }

    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, FrontendDiag> {
        self.parse_expr_inner(min_bp, true)
    }

    fn parse_expr_inner(
        &mut self,
        min_bp: u8,
        allow_struct_lit: bool,
    ) -> Result<Expr, FrontendDiag> {
        self.with_recursion_guard(|this| this.parse_expr_pratt(min_bp, allow_struct_lit))
    }

    fn parse_expr_pratt(
        &mut self,
        min_bp: u8,
        allow_struct_lit: bool,
    ) -> Result<Expr, FrontendDiag> {
        let mut lhs = self.parse_prefix_expr(allow_struct_lit)?;

        loop {
            if self.check_kind(&TokenKind::Question) {
                if 50 < min_bp {
                    break;
                }
                self.advance();
                lhs = Expr::Call {
                    name: "gift_try".to_string(),
                    args: vec![lhs],
                };
                continue;
            }

            // Postfix `.ident` (field access, enum variant, or `Effect.op(...)` perform)
            if self.check_kind(&TokenKind::Dot) {
                if 50 < min_bp {
                    break;
                }
                self.advance();
                let (member, member_span) =
                    self.expect_ident("field, variant, or operation name")?;
                if self.check_kind(&TokenKind::LParen) {
                    let args = self.parse_arg_list()?;
                    if let Expr::Var(effect_name) = lhs {
                        lhs = Expr::Perform {
                            effect_name,
                            op: member,
                            args,
                        };
                        continue;
                    }
                    return Err(FrontendDiag::new(
                        ERR_E_SYN_UNEXPECTED_TOKEN,
                        format!(
                            "operation call `.{member}(...)` is only supported on effect names"
                        ),
                        member_span,
                    ));
                }
                lhs = match lhs {
                    Expr::Var(type_or_var)
                        if type_or_var
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_uppercase()) =>
                    {
                        Expr::EnumVariant {
                            enum_name: type_or_var,
                            variant: member,
                        }
                    }
                    other => Expr::FieldAccess {
                        target: Box::new(other),
                        field: member,
                    },
                };
                continue;
            }

            // Pipeline operator `|>` desugars `lhs |> func` to `func(lhs)`
            if self.check_kind(&TokenKind::PipeGt) {
                if 5 < min_bp {
                    break;
                }
                self.advance();
                let (func_name, _) = self.expect_ident("function name after `|>`")?;
                let mut args = vec![lhs];
                if self.check_kind(&TokenKind::LParen) {
                    let extra = self.parse_arg_list()?;
                    args.extend(extra);
                }
                lhs = Expr::Call {
                    name: func_name,
                    args,
                };
                continue;
            }

            let Some(op) = self.peek().and_then(|t| token_to_binop(&t.kind)) else {
                break;
            };
            let (l_bp, r_bp) = infix_binding_power(op);
            if l_bp < min_bp {
                break;
            }
            self.advance();
            let rhs = self.parse_expr_inner(r_bp, allow_struct_lit)?;
            lhs = Expr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }

        Ok(lhs)
    }

    fn parse_prefix_expr(&mut self, allow_struct_lit: bool) -> Result<Expr, FrontendDiag> {
        let tok = self.peek().cloned().ok_or_else(|| {
            FrontendDiag::new(
                ERR_E_SYN_UNEXPECTED_EOF,
                "expected expression, found end of input",
                self.current_span(),
            )
        })?;

        match tok.kind {
            TokenKind::IntLit(v) => {
                self.advance();
                Ok(Expr::IntLit(v))
            }
            TokenKind::DecimalLit(raw) => {
                self.advance();
                let (mantissa, scale) = crate::decimal_units_lowering::parse_decimal_literal(&raw)
                    .map_err(|msg| {
                        FrontendDiag::new(
                            crate::decimal_units_lowering::ERR_LIT_DECIMAL_INVALID,
                            msg,
                            tok.span,
                        )
                    })?;
                Ok(Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                })
            }
            TokenKind::DurationLit(raw) => {
                self.advance();
                let millis =
                    crate::decimal_units_lowering::parse_duration_literal(&raw).map_err(|msg| {
                        let code = if msg
                            .starts_with(crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS)
                        {
                            crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS
                        } else {
                            crate::decimal_units_lowering::ERR_LIT_DURATION_INVALID
                        };
                        FrontendDiag::new(code, msg, tok.span)
                    })?;
                Ok(Expr::DurationLit { raw, millis })
            }
            TokenKind::Keyword(Keyword::True) => {
                self.advance();
                Ok(Expr::BoolLit(true))
            }
            TokenKind::Keyword(Keyword::False) => {
                self.advance();
                Ok(Expr::BoolLit(false))
            }
            TokenKind::StrLit(s) => {
                self.advance();
                Ok(Expr::StrLit(s))
            }
            TokenKind::Minus => {
                self.advance();
                let operand = self.parse_expr_inner(40, allow_struct_lit)?;
                Ok(Expr::UnaryNeg(Box::new(operand)))
            }
            TokenKind::Bang => {
                self.advance();
                let operand = self.parse_expr_inner(40, allow_struct_lit)?;
                Ok(Expr::UnaryNot(Box::new(operand)))
            }
            TokenKind::Keyword(Keyword::While) | TokenKind::Keyword(Keyword::Loop) => {
                Err(FrontendDiag::new(
                    ERR_E_TOT_UNBOUNDED_LOOP,
                    format!(
                        "{ERR_E_TOT_UNBOUNDED_LOOP}: unbounded while/loop is forbidden in Gift v1.0; use bounded 'for i in 0..N' instead"
                    ),
                    tok.span,
                ))
            }
            TokenKind::LParen => {
                self.advance();
                let inner = self.parse_expr_inner(0, true)?;
                self.expect_kind(TokenKind::RParen, "`)`")?;
                Ok(inner)
            }
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                Ok(block_to_expr(block))
            }
            TokenKind::Dot => {
                self.advance();
                let (variant, _) = self.expect_ident("enum variant name after `.`")?;
                let args = if self.check_kind(&TokenKind::LParen) {
                    self.advance();
                    let mut args = Vec::new();
                    while !self.check_kind(&TokenKind::RParen) {
                        if let Some(TokenKind::Ident(_)) = self.peek().map(|tok| tok.kind.clone()) {
                            self.advance();
                            if self.check_kind(&TokenKind::Colon) {
                                self.advance();
                            }
                            args.push(self.parse_expr(0)?);
                        } else {
                            args.push(self.parse_expr(0)?);
                        }
                        if self.check_kind(&TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect_kind(TokenKind::RParen, "`)`")?;
                    args
                } else {
                    Vec::new()
                };
                Ok(Expr::Call {
                    name: variant,
                    args,
                })
            }
            TokenKind::Keyword(Keyword::If) => self.parse_if_expr(),
            TokenKind::Keyword(Keyword::Match) => self.parse_match_expr(),
            TokenKind::Ident(name) => {
                // Optional `perform Effect.op(...)` or `perform Effect::op(...)` form.
                if name == "perform"
                    && matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::Ident(_)))
                    && matches!(
                        self.peek_at(2).map(|t| &t.kind),
                        Some(TokenKind::Dot | TokenKind::ColonColon)
                    )
                {
                    self.advance(); // consume `perform`
                    let (effect_name, _) = self.expect_ident("effect name")?;
                    self.advance(); // consume `.` or `::`
                    let (op, _) = self.expect_ident("effect operation name")?;
                    let args = if self.check_kind(&TokenKind::LParen) {
                        self.parse_arg_list()?
                    } else {
                        Vec::new()
                    };
                    return Ok(Expr::Perform {
                        effect_name,
                        op,
                        args,
                    });
                }

                self.advance();

                // `Effect::op(...)`
                if self.check_kind(&TokenKind::ColonColon) {
                    self.advance();
                    let (op, _) = self.expect_ident("effect operation name")?;
                    let args = if self.check_kind(&TokenKind::LParen) {
                        self.parse_arg_list()?
                    } else {
                        Vec::new()
                    };
                    return Ok(Expr::Perform {
                        effect_name: name,
                        op,
                        args,
                    });
                }

                // Function call `name(args...)`
                if self.check_kind(&TokenKind::LParen) {
                    let args = self.parse_arg_list()?;
                    return Ok(Expr::Call { name, args });
                }

                // Record literal `Ledger { from_bal: ..., to_bal: ... }`
                if allow_struct_lit && self.check_kind(&TokenKind::LBrace) {
                    return self.parse_record_lit(name);
                }

                Ok(Expr::Var(name))
            }
            other => Err(FrontendDiag::new(
                ERR_E_SYN_UNEXPECTED_TOKEN,
                format!("unexpected token `{other:?}` in expression"),
                tok.span,
            )),
        }
    }

    fn parse_record_lit(&mut self, type_name: String) -> Result<Expr, FrontendDiag> {
        self.with_recursion_guard(|this| this.parse_record_lit_inner(type_name))
    }

    fn parse_record_lit_inner(&mut self, type_name: String) -> Result<Expr, FrontendDiag> {
        self.expect_kind(TokenKind::LBrace, "`{`")?;
        let mut fields = Vec::new();
        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_EOF,
                    "unterminated record literal",
                    self.current_span(),
                ));
            }
            let (field_name, _) = self.expect_ident("record field name")?;
            self.expect_kind(TokenKind::Colon, "`:`")?;
            let value = self.parse_expr(0)?;
            fields.push((field_name, value));
            if self.check_kind(&TokenKind::Comma) {
                self.advance();
                if self.check_kind(&TokenKind::RBrace) {
                    break;
                }
            } else {
                break;
            }
        }
        self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(Expr::RecordLit { type_name, fields })
    }

    fn parse_match_expr(&mut self) -> Result<Expr, FrontendDiag> {
        self.with_recursion_guard(|this| this.parse_match_expr_inner())
    }

    fn parse_match_expr_inner(&mut self) -> Result<Expr, FrontendDiag> {
        self.expect_kw(Keyword::Match)?;
        let scrutinee = self.parse_expr_inner(0, false)?;
        self.expect_kind(TokenKind::LBrace, "`{`")?;
        let mut arms = Vec::new();
        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_EOF,
                    "unterminated `match` expression",
                    self.current_span(),
                ));
            }
            let (enum_name, arm_span) = self.expect_ident("enum type name in match arm")?;
            if self.check_kind(&TokenKind::Dot) || self.check_kind(&TokenKind::ColonColon) {
                self.advance();
            } else {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_TOKEN,
                    "expected `.` between enum type and variant in match arm",
                    self.current_span(),
                ));
            }
            let (variant, _) = self.expect_ident("enum variant name in match arm")?;
            self.expect_kind(TokenKind::FatArrow, "`=>`")?;
            let body = self.parse_expr(0)?;
            arms.push(MatchArm {
                enum_name,
                variant,
                body,
                span: arm_span,
            });
            if self.check_kind(&TokenKind::Comma) {
                self.advance();
            } else if !self.check_kind(&TokenKind::RBrace) {
                return Err(FrontendDiag::new(
                    ERR_E_SYN_UNEXPECTED_TOKEN,
                    "expected `,` or `}` after match arm",
                    self.current_span(),
                ));
            }
        }
        self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
        })
    }

    fn parse_if_expr(&mut self) -> Result<Expr, FrontendDiag> {
        self.with_recursion_guard(|this| this.parse_if_expr_inner())
    }

    fn parse_if_expr_inner(&mut self) -> Result<Expr, FrontendDiag> {
        self.expect_kw(Keyword::If)?;
        let cond = self.parse_expr_inner(0, false)?;
        let then_block = self.parse_block()?;
        let then_expr = block_to_expr(then_block);
        self.expect_kw(Keyword::Else)?;
        let else_expr = if self.check_kw(Keyword::If) {
            self.parse_if_expr()?
        } else {
            let else_block = self.parse_block()?;
            block_to_expr(else_block)
        };
        Ok(Expr::If {
            cond: Box::new(cond),
            then_expr: Box::new(then_expr),
            else_expr: Box::new(else_expr),
        })
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, FrontendDiag> {
        self.expect_kind(TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        if !self.check_kind(&TokenKind::RParen) {
            loop {
                if matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::Colon))
                    && matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Ident(_)))
                {
                    self.advance();
                    self.advance();
                }
                args.push(self.parse_expr(0)?);
                if self.check_kind(&TokenKind::Comma) {
                    self.advance();
                    if self.check_kind(&TokenKind::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect_kind(TokenKind::RParen, "`)`")?;
        Ok(args)
    }
}

fn block_to_expr(block: Block) -> Expr {
    if block.stmts.is_empty()
        && let Some(tail) = block.tail
    {
        return *tail;
    }
    Expr::Block(block)
}

fn token_to_binop(kind: &TokenKind) -> Option<BinOp> {
    match kind {
        TokenKind::PlusQuestion => Some(BinOp::CheckedAdd),
        TokenKind::MinusQuestion => Some(BinOp::CheckedSub),
        TokenKind::StarQuestion => Some(BinOp::CheckedMul),
        TokenKind::SlashQuestion => Some(BinOp::CheckedDiv),
        TokenKind::PercentQuestion => Some(BinOp::CheckedMod),
        TokenKind::Plus => Some(BinOp::Add),
        TokenKind::Minus => Some(BinOp::Sub),
        TokenKind::Star => Some(BinOp::Mul),
        TokenKind::EqEq => Some(BinOp::Eq),
        TokenKind::BangEq => Some(BinOp::Ne),
        TokenKind::Lt => Some(BinOp::Lt),
        TokenKind::Le => Some(BinOp::Le),
        TokenKind::Gt => Some(BinOp::Gt),
        TokenKind::Ge => Some(BinOp::Ge),
        TokenKind::AmpAmp => Some(BinOp::And),
        TokenKind::PipePipe => Some(BinOp::Or),
        _ => None,
    }
}

fn infix_binding_power(op: BinOp) -> (u8, u8) {
    match op {
        BinOp::Or => (6, 7),
        BinOp::And => (8, 9),
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => (10, 11),
        BinOp::Add | BinOp::Sub | BinOp::CheckedAdd | BinOp::CheckedSub => (20, 21),
        BinOp::Mul | BinOp::CheckedMul | BinOp::CheckedDiv | BinOp::CheckedMod => (30, 31),
    }
}

#[cfg(test)]
mod ledger_parser_tests {
    use super::parse;

    #[test]
    fn full_ledger_example_parses() {
        let src = include_str!("../../../../examples/basics/01_ledger_transfer.gift");
        let program = parse(src).expect("full ledger example must parse");
        assert_eq!(program.functions.len(), 2);
        let generic_src = "fn main() -> Outcome<Int, Int> { bind result = transfer_balance(700)? Ok(result.net_total) }";
        let lexed_generic = crate::unified_lexer::lex(generic_src);
        let cst_generic = crate::unified_cst::parse(&lexed_generic.tokens);
        assert!(
            cst_generic.diagnostics.is_empty(),
            "generic CST diagnostics: {:?}",
            cst_generic.diagnostics
        );
        let transfer_src = "fn transfer_balance(from_bal: Int, to_bal: Int, amt: Int) -> Outcome<Int, Int> { check amt > 0 else .InvalidAmount(amount: amt) bind new_from = from_bal - amt bind new_to = to_bal + amt Ok(new_to) }";
        let lexed_transfer = crate::unified_lexer::lex(transfer_src);
        let cst_transfer = crate::unified_cst::parse(&lexed_transfer.tokens);
        assert!(
            cst_transfer.diagnostics.is_empty(),
            "transfer CST diagnostics: {:?}",
            cst_transfer.diagnostics
        );
        let transfer_main_src = "fn transfer_balance(from_bal: Int, to_bal: Int, amt: Int) -> Outcome<Int, Int> { bind new_from = from_bal - amt bind new_to = to_bal + amt Ok(new_to) } fn main() -> Outcome<Int, Int> { bind result = transfer_balance(700,300,250)? Ok(result) }";
        let lexed_tm = crate::unified_lexer::lex(transfer_main_src);
        let cst_tm = crate::unified_cst::parse(&lexed_tm.tokens);
        assert!(
            cst_tm.diagnostics.is_empty(),
            "transfer+main CST diagnostics: {:?}",
            cst_tm.diagnostics
        );

        let lexed = crate::unified_lexer::lex(src);
        assert!(
            lexed.diagnostics.is_empty(),
            "ledger lexer diagnostics: {:?}",
            lexed.diagnostics
        );
        let cst = crate::unified_cst::parse(&lexed.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "ledger CST diagnostics: {:?}",
            cst.diagnostics
        );
    }

    #[test]
    fn ledger_example_parses_fn_and_try_propagation() {
        let src = r#"module demo;

fn transfer_balance(from_bal: Int, to_bal: Int, amt: Int) -> Outcome<Int, Int> {
  bind result = transfer_balance(700, 300, 250)?
  return result
}

fn main() -> Outcome<Int, Int> {
  bind result = transfer_balance(700, 300, 250)?
  Ok(result)
}
"#;
        let program = parse(src).expect("ledger example must parse");
        assert_eq!(program.functions.len(), 2);
    }
}
