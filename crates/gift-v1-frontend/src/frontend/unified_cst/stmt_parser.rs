//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::parser::Parser;
use super::*;
use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_EXPECTED_PATTERN, ERR_E_SYN_FOR_IN, ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
};
use crate::unified_lexer::{Span, TokenKind};

const ERR_E_SYN_PATTERN_REST_NOT_TRAILING: &str = "E-SYN-PATTERN-REST-NOT-TRAILING";

impl<'a> Parser<'a> {
    pub(super) fn parse_block(&mut self) -> Option<Block> {
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_block_inner();
        self.exit_depth();
        res
    }

    pub(super) fn parse_block_inner(&mut self) -> Option<Block> {
        let open = self.expect_token(TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::with_capacity(if self.peek_kind() == TokenKind::RBrace {
            0
        } else {
            4
        });
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            if let Some(stmt) = self.parse_stmt() {
                stmts.push(stmt);
            }
            if self.pos == before {
                self.bump();
            }
        }
        let close = self.expect_token(TokenKind::RBrace, "`}`")?;
        Some(Block {
            stmts,
            span: open.span.merge(close.span),
        })
    }

    pub(super) fn parse_loop_ctrl_expr(&mut self) -> Option<Expr> {
        let tok = self.bump();
        if self.loop_depth == 0 {
            self.error(
                ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
                format!("`{}` is only allowed inside a `for` loop body", tok.lexeme),
                tok.span,
            );
        }
        match tok.kind {
            TokenKind::KwBreak => Some(Expr::Break(tok.span)),
            TokenKind::KwContinue => Some(Expr::Continue(tok.span)),
            _ if tok.lexeme == "break" => Some(Expr::Break(tok.span)),
            _ => Some(Expr::Continue(tok.span)),
        }
    }

    pub(super) fn parse_stmt(&mut self) -> Option<Stmt> {
        match self.peek_kind() {
            TokenKind::KwBind => self.parse_bind_stmt(false).map(Stmt::Bind),
            TokenKind::KwCheck => self.parse_check_stmt(),
            TokenKind::KwFor => self.parse_for_stmt(),
            TokenKind::KwWhen => self.parse_when_expr().map(Stmt::When),
            TokenKind::KwMatch => self.parse_match_expr().map(Stmt::Match),
            TokenKind::KwBreak | TokenKind::KwContinue => {
                let expr = self.parse_loop_ctrl_expr()?;
                if self.peek_kind() == TokenKind::Semicolon {
                    self.bump();
                }
                Some(Stmt::Expr(expr))
            }
            _ => {
                let lhs = self.parse_expr()?;
                let op = match self.peek_kind() {
                    TokenKind::ArrowLeft => Some(TransitionOp::Assign),
                    TokenKind::PlusEq => Some(TransitionOp::AddAssign),
                    TokenKind::MinusEq => Some(TransitionOp::SubAssign),
                    _ => None,
                };
                if let Some(op) = op {
                    self.bump();
                    let rhs = self.parse_expr()?;
                    let mut span = lhs.span().merge(rhs.span());
                    if self.peek_kind() == TokenKind::Semicolon {
                        span = span.merge(self.bump().span);
                    }
                    Some(Stmt::StateTransition {
                        target: lhs,
                        op,
                        value: rhs,
                        span,
                    })
                } else {
                    if self.peek_kind() == TokenKind::Semicolon {
                        self.bump();
                    }
                    Some(Stmt::Expr(lhs))
                }
            }
        }
    }

    /// Parses a `bind` declaration.
    ///
    /// `allow_import` distinguishes the two grammatically distinct forms that share the
    /// `bind` keyword: top-level items may be module imports
    /// (`BindImportDecl ::= 'bind' Ident BindImportTail?`, `docs/spec/ref/grammar.ebnf`),
    /// while statements are always immutable local bindings (`bind Pattern '=' Expr`).
    /// The import form is recognised by the absence of `=` right after the path, which is
    /// what makes the production LL(1).
    pub(super) fn parse_bind_stmt(&mut self, allow_import: bool) -> Option<BindStmt> {
        let kw = self.bump();
        let pattern = self.parse_pattern()?;
        // Local type annotations are removed: `bind` types are 100% inferred from the RHS expression.
        // If `:` appears here, delegate to `expect_token('=')` for a clear syntax diagnostic rather than silently ignoring it.
        // Module import forms: `bind std.core.math` / `bind std.core` / `bind ledger`
        // (trailing segments optional; single-segment paths were previously misclassified as local bindings missing `=`).
        let import_head = if allow_import && self.peek_kind() != TokenKind::Eq {
            match &pattern {
                Pattern::Construct {
                    name,
                    fields,
                    has_rest: false,
                    span,
                } if fields.is_empty() && name.contains('.') => Some((name.clone(), *span)),
                Pattern::Ident(name, span) => Some((name.clone(), *span)),
                _ => None,
            }
        } else {
            None
        };
        if let Some((head, head_span)) = import_head {
            let mut full = head;
            let mut end_span = head_span;
            while self.peek_kind() == TokenKind::Dot {
                self.bump();
                let (seg, seg_span) = self.expect_ident("module path segment")?;
                full.push('.');
                full.push_str(&seg);
                end_span = seg_span;
            }
            let span = kw.span.merge(end_span);
            // A single-segment path arrives as `Pattern::Ident`; normalise it to the
            // empty-field constructor shape so the lowerer treats every import uniformly
            // (a consumed-and-discarded path rather than a self-referential local binding).
            let pattern = match pattern {
                Pattern::Ident(..) => Pattern::Construct {
                    name: full.clone(),
                    fields: Vec::new(),
                    has_rest: false,
                    span,
                },
                other => other,
            };
            return Some(BindStmt {
                pattern,
                value: Expr::Ident { name: full, span },
                span,
            });
        }
        self.expect_token(TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        let mut span = kw.span.merge(value.span());
        if self.peek_kind() == TokenKind::Semicolon {
            span = span.merge(self.bump().span);
        }
        Some(BindStmt {
            pattern,
            value,
            span,
        })
    }

    pub(super) fn parse_check_stmt(&mut self) -> Option<Stmt> {
        let kw = self.bump();
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let cond = self.parse_expr()?;
        let within = if self.is_contextual("within") {
            Some(self.parse_within_clause()?)
        } else {
            None
        };
        self.in_header_expr = prev;
        let else_block = if self.peek_kind() == TokenKind::KwElse {
            self.bump();
            if self.reject_colon_block_if_present() {
                return None;
            }
            // ADR-074: `check cond else .Variant(...)` single-variant early-return syntax (including LSP `else .` recovery)
            if self.peek_kind() == TokenKind::Dot {
                let variant_expr = self.parse_leading_dot_variant()?;
                let vspan = variant_expr.span();
                Block {
                    stmts: vec![Stmt::Expr(variant_expr)],
                    span: vspan,
                }
            } else {
                self.parse_block()?
            }
        } else {
            let cond_span = within.as_ref().map_or_else(|| cond.span(), Expr::span);
            Block {
                stmts: vec![Stmt::Expr(Expr::Call {
                    callee: "reject".to_string(),
                    args: Vec::new(),
                    span: cond_span,
                })],
                span: cond_span,
            }
        };
        let span = kw.span.merge(else_block.span);
        Some(Stmt::Check {
            cond,
            within,
            else_block,
            span,
        })
    }

    pub(super) fn parse_for_stmt(&mut self) -> Option<Stmt> {
        let kw = self.bump();
        let is_simple_for_in = matches!(self.peek_kind(), TokenKind::Underscore | TokenKind::Ident)
            && self
                .tokens
                .get(self.pos + 1)
                .map(|t| t.kind == TokenKind::Ident && t.lexeme == "in")
                .unwrap_or(false);
        let is_paren_for_in = self.peek_kind() == TokenKind::LParen && {
            let mut idx = self.pos;
            let mut depth = 0usize;
            while let Some(tok) = self.tokens.get(idx) {
                match tok.kind {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            idx += 1;
                            break;
                        }
                    }
                    TokenKind::Eof => break,
                    _ => {}
                }
                idx += 1;
            }
            self.tokens
                .get(idx)
                .is_some_and(|t| t.kind == TokenKind::Ident && t.lexeme == "in")
        };
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let (var, iter, step) = if is_simple_for_in || is_paren_for_in {
            let var = if is_paren_for_in {
                self.bump(); // consume `(`
                let mut parts = Vec::new();
                while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
                    if self.peek_kind() == TokenKind::Underscore {
                        self.bump();
                        parts.push("_".to_string());
                    } else if self.peek_kind() == TokenKind::Ident {
                        parts.push(self.bump().lexeme.clone());
                    } else {
                        let (name, _) = self.expect_ident("loop pattern variable")?;
                        parts.push(name);
                    }
                    if self.peek_kind() == TokenKind::Comma {
                        self.bump();
                    } else {
                        break;
                    }
                }
                if self.expect_token(TokenKind::RParen, "`)`").is_none() {
                    self.in_header_expr = prev;
                    return None;
                }
                format!("({})", parts.join(", "))
            } else if self.peek_kind() == TokenKind::Underscore {
                self.bump();
                "_".to_string()
            } else {
                let (v, _) = self.expect_ident("loop variable")?;
                v
            };
            self.bump(); // consume `in`
            let Some(iter) = self.parse_expr() else {
                self.in_header_expr = prev;
                return None;
            };
            let step = if self.is_contextual("by") {
                self.bump();
                match self.parse_expr() {
                    Some(s) => Some(s),
                    None => {
                        self.in_header_expr = prev;
                        return None;
                    }
                }
            } else {
                None
            };
            (var, iter, step)
        } else {
            let Some(cond) = self.parse_expr() else {
                self.in_header_expr = prev;
                return None;
            };
            if !self.is_contextual("by") {
                self.in_header_expr = prev;
                let tok = self.peek();
                self.error(
                    ERR_E_SYN_FOR_IN,
                    "missing `in` in `for` loop header",
                    tok.span,
                );
                return None;
            }
            self.bump(); // consume `by`
            let Some(measure) = self.parse_expr() else {
                self.in_header_expr = prev;
                return None;
            };
            ("_".to_string(), cond, Some(measure))
        };
        let within = if self.is_contextual("within") {
            Some(self.parse_within_clause()?)
        } else {
            None
        };
        self.in_header_expr = prev;
        if self.reject_colon_block_if_present() {
            return None;
        }
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        let body = body?;
        let span = kw.span.merge(body.span);
        Some(Stmt::For {
            var,
            iter,
            step,
            within,
            body,
            span,
        })
    }

    pub(super) fn parse_when_expr(&mut self) -> Option<WhenExpr> {
        let kw = self.bump();
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let cond = self.parse_expr()?;
        self.in_header_expr = prev;
        if self.reject_colon_block_if_present() {
            return None;
        }
        let then_block = self.parse_block()?;
        let mut end_span = then_block.span;
        let else_branch = if self.peek_kind() == TokenKind::KwElse {
            self.bump();
            if self.peek_kind() == TokenKind::KwWhen {
                let nested = self.parse_when_expr()?;
                end_span = nested.span;
                Some(Box::new(ElseBranch::ElseWhen(nested)))
            } else {
                if self.reject_colon_block_if_present() {
                    return None;
                }
                let blk = self.parse_block()?;
                end_span = blk.span;
                Some(Box::new(ElseBranch::ElseBlock(blk)))
            }
        } else {
            None
        };
        Some(WhenExpr {
            cond: Box::new(cond),
            then_block,
            else_branch,
            span: kw.span.merge(end_span),
        })
    }

    pub(super) fn parse_match_expr(&mut self) -> Option<MatchExpr> {
        let kw = self.bump();
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let scrutinee = self.parse_expr()?;
        self.in_header_expr = prev;
        if self.reject_colon_block_if_present() {
            return None;
        }
        self.expect_token(TokenKind::LBrace, "`{`")?;
        let mut arms = Vec::with_capacity(if self.peek_kind() == TokenKind::RBrace {
            0
        } else {
            4
        });
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let first_pattern = self.parse_pattern()?;
            let mut patterns = vec![first_pattern];
            while self.peek_kind() == TokenKind::Pipe {
                self.bump();
                patterns.push(self.parse_pattern()?);
            }
            if self.peek_kind() == TokenKind::KwWhen {
                self.bump();
                let prev = self.in_header_expr;
                self.in_header_expr = true;
                let _ = self.parse_expr()?;
                self.in_header_expr = prev;
            }
            self.expect_token(TokenKind::FatArrow, "`=>`")?;
            let (body, end) = if self.peek_kind() == TokenKind::LBrace {
                let blk = self.parse_block()?;
                let end = blk.span;
                (MatchArmBody::Block(blk), end)
            } else {
                let expr = self.parse_expr()?;
                let mut end = expr.span();
                if matches!(
                    self.peek_kind(),
                    TokenKind::Eq | TokenKind::PlusEq | TokenKind::MinusEq
                ) {
                    self.bump();
                    let rhs = self.parse_expr()?;
                    end = end.merge(rhs.span());
                }
                (MatchArmBody::Expr(expr), end)
            };
            if self.peek_kind() == TokenKind::Comma {
                self.bump();
            }
            for pattern in patterns {
                let start = pattern.span();
                arms.push(MatchArm {
                    pattern,
                    body: body.clone(),
                    span: start.merge(end),
                });
            }
        }
        let close = self.expect_token(TokenKind::RBrace, "`}`")?;
        Some(MatchExpr {
            scrutinee: Box::new(scrutinee),
            arms,
            span: kw.span.merge(close.span),
        })
    }

    pub(super) fn parse_pattern(&mut self) -> Option<Pattern> {
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_pattern_inner();
        self.exit_depth();
        res
    }

    pub(super) fn parse_pattern_inner(&mut self) -> Option<Pattern> {
        match self.peek_kind() {
            TokenKind::Underscore => {
                let tok = self.bump();
                Some(Pattern::Wildcard(tok.span))
            }
            TokenKind::IntLit => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Int(tok.lexeme.clone()), tok.span))
            }
            TokenKind::FloatLit => {
                let tok = self.bump();
                Some(Pattern::Literal(
                    Literal::Float(tok.lexeme.clone()),
                    tok.span,
                ))
            }
            TokenKind::DurationLit => {
                let tok = self.bump();
                Some(Pattern::Literal(
                    Literal::Duration(tok.lexeme.clone()),
                    tok.span,
                ))
            }
            TokenKind::UnitLit => {
                let tok = self.bump();
                Some(Pattern::Literal(
                    parse_cst_unit_literal(&tok.lexeme),
                    tok.span,
                ))
            }
            TokenKind::StrLit => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Str(tok.lexeme.clone()), tok.span))
            }
            TokenKind::KwTrue => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Bool(true), tok.span))
            }
            TokenKind::KwFalse => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Bool(false), tok.span))
            }
            TokenKind::Dot => {
                let dot_tok = self.bump();
                let (vname, vspan) = self.expect_ident("leading-dot variant pattern")?;
                let mut full_name = String::with_capacity(1 + vname.len());
                full_name.push('.');
                full_name.push_str(&vname);
                let name_span = dot_tok.span.merge(vspan);
                if self.peek_kind() == TokenKind::LParen {
                    self.parse_pattern_construct_fields(full_name, name_span)
                } else {
                    Some(Pattern::Construct {
                        name: full_name,
                        fields: Vec::new(),
                        has_rest: false,
                        span: name_span,
                    })
                }
            }
            TokenKind::Ident => {
                let tok = self.bump();
                if self.peek_kind() == TokenKind::Dot {
                    self.bump();
                    let (vname, vspan) = self.expect_ident("variant pattern")?;
                    let mut full_name = String::with_capacity(tok.lexeme.len() + 1 + vname.len());
                    full_name.push_str(&tok.lexeme);
                    full_name.push('.');
                    full_name.push_str(&vname);
                    let name_span = tok.span.merge(vspan);
                    if self.peek_kind() == TokenKind::LParen {
                        self.parse_pattern_construct_fields(full_name, name_span)
                    } else {
                        Some(Pattern::Construct {
                            name: full_name,
                            fields: Vec::new(),
                            has_rest: false,
                            span: name_span,
                        })
                    }
                } else if self.peek_kind() == TokenKind::LParen {
                    self.parse_pattern_construct_fields(tok.lexeme.clone(), tok.span)
                } else {
                    Some(Pattern::Ident(tok.lexeme.clone(), tok.span))
                }
            }
            _ => {
                let tok = self.peek();
                self.error(
                    ERR_E_SYN_EXPECTED_PATTERN,
                    format!("expected pattern, found `{}`", tok.lexeme),
                    tok.span,
                );
                None
            }
        }
    }

    /// Parses constructor pattern fields, supporting ADR-074 trailing `..` rest wildcards (e.g., `Order(id, ..)`).
    pub(super) fn parse_pattern_construct_fields(
        &mut self,
        name: String,
        name_span: Span,
    ) -> Option<Pattern> {
        self.bump(); // `(`
        let mut fields = Vec::new();
        let mut has_rest = false;
        while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
            if self.peek_kind() == TokenKind::DotDot {
                let rest_tok = self.bump();
                has_rest = true;
                if self.peek_kind() == TokenKind::Comma {
                    self.bump();
                }
                if self.peek_kind() != TokenKind::RParen {
                    self.error(
                        ERR_E_SYN_PATTERN_REST_NOT_TRAILING,
                        "pattern rest wildcard `..` must appear at the end of the field list",
                        rest_tok.span,
                    );
                }
                break;
            }
            let (fname, fstart) = if self.peek_kind() == TokenKind::Underscore {
                let tok = self.bump();
                ("_".to_string(), tok.span)
            } else {
                self.expect_ident("pattern field")?
            };
            let (binding, fend) = if self.peek_kind() == TokenKind::Colon {
                self.bump();
                let pat = self.parse_pattern()?;
                let end = pat.span();
                (Some(pat), end)
            } else {
                (None, fstart)
            };
            fields.push(PatternField {
                name: fname,
                binding,
                span: fstart.merge(fend),
            });
            if self.peek_kind() == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        let close = self.expect_token(TokenKind::RParen, "`)`")?;
        Some(Pattern::Construct {
            name,
            fields,
            has_rest,
            span: name_span.merge(close.span),
        })
    }
}
