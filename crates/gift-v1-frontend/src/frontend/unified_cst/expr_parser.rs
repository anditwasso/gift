//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::parser::Parser;
use super::*;
use crate::unified_lexer::{Span, TokenKind};

use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_CHAINED_COMPARISON, ERR_E_SYN_DUP_FIELD, ERR_E_SYN_EXPECTED_EXPR,
    ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE, ERR_E_SYN_INVALID_NAMED_ARG,
    ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP, ERR_E_SYN_TRAILING_CLOSURE_FORBIDDEN,
};
const ERR_SYN_INCOMPLETE_LEADING_DOT_VARIANT: &str = "E-SYN-INCOMPLETE-LEADING-DOT-VARIANT";
const ERR_SYN_INCOMPLETE_MEMBER_ACCESS: &str = "E-SYN-INCOMPLETE-MEMBER-ACCESS";

impl<'a> Parser<'a> {
    pub(super) fn parse_expr(&mut self) -> Option<Expr> {
        if !self.enter_depth() {
            return None;
        }
        let mut lhs = self.parse_logic_or();
        while let Some(cur) = lhs {
            let adjacent_next_kind = self
                .tokens
                .get(self.pos + 1)
                .filter(|next| next.span.start == self.peek().span.end)
                .map(|next| next.kind);
            if resolve_ll1_pipe_role(
                GrammarPosition::InfixExprOp,
                self.peek_kind(),
                adjacent_next_kind,
            ) == Some(PipeTokenRole::PipelineInfix)
            {
                self.bump();
                self.bump();
                if let Some(rhs) = self.parse_logic_or() {
                    let arg_span = cur.span();
                    let span = arg_span.merge(rhs.span());
                    lhs = match rhs {
                        Expr::Ident { name, .. } => Some(Expr::Call {
                            callee: name,
                            args: vec![CallArg::Positional(cur)],
                            span,
                        }),
                        Expr::Call {
                            callee, mut args, ..
                        } => {
                            args.insert(0, CallArg::Positional(cur));
                            Some(Expr::Call { callee, args, span })
                        }
                        Expr::Lambda { .. } => Some(Expr::IndirectCall {
                            callee: Box::new(rhs),
                            args: vec![CallArg::Positional(cur)],
                            span,
                        }),
                        other => Some(other),
                    };
                } else {
                    lhs = None;
                    break;
                }
            } else {
                lhs = Some(cur);
                break;
            }
        }
        self.exit_depth();
        lhs
    }

    pub(super) fn parse_logic_or(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_logic_and()?;
        while resolve_ll1_pipe_role(GrammarPosition::InfixExprOp, self.peek_kind(), None)
            == Some(PipeTokenRole::LogicalOrInfix)
        {
            self.bump();
            let rhs = self.parse_logic_and()?;
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op: BinaryOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Some(lhs)
    }

    pub(super) fn parse_logic_and(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_equality()?;
        while self.peek_kind() == TokenKind::AndAnd {
            self.bump();
            let rhs = self.parse_equality()?;
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op: BinaryOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Some(lhs)
    }

    pub(super) fn parse_equality(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_comparison()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::EqEq => Some(BinaryOp::Eq),
            TokenKind::BangEq => Some(BinaryOp::Ne),
            _ => None,
        } {
            self.bump();
            let rhs = self.parse_comparison()?;
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Some(lhs)
    }

    pub(super) fn parse_comparison(&mut self) -> Option<Expr> {
        let lhs = self.parse_range()?;
        let first_op = match self.peek_kind() {
            TokenKind::Lt => Some(BinaryOp::Lt),
            TokenKind::LtEq => Some(BinaryOp::Le),
            TokenKind::Gt => Some(BinaryOp::Gt),
            TokenKind::GtEq => Some(BinaryOp::Ge),
            _ => None,
        };
        let Some(op) = first_op else {
            return Some(lhs);
        };
        self.bump();
        let rhs = self.parse_range()?;
        let span = lhs.span().merge(rhs.span());
        let expr = Expr::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
            span,
        };
        if matches!(
            self.peek_kind(),
            TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq
        ) {
            let bad_tok = self.peek();
            self.error(
                ERR_E_SYN_CHAINED_COMPARISON,
                format!(
                    "chained comparison operator `{}` is forbidden; join comparisons explicitly with `&&` (ADR-074 G-FIX-2)",
                    bad_tok.lexeme
                ),
                bad_tok.span,
            );
            while matches!(
                self.peek_kind(),
                TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq
            ) {
                self.bump();
                let _ = self.parse_range();
            }
        }
        Some(expr)
    }

    pub(super) fn parse_range(&mut self) -> Option<Expr> {
        let lhs = self.parse_additive()?;
        let op = match self.peek_kind() {
            TokenKind::DotDot => Some(BinaryOp::Range),
            TokenKind::DotDotEq => Some(BinaryOp::RangeInclusive),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let rhs = self.parse_additive()?;
            let span = lhs.span().merge(rhs.span());
            Some(Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            })
        } else {
            Some(lhs)
        }
    }

    pub(super) fn parse_additive(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_multiplicative()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::Plus => Some(BinaryOp::Add),
            TokenKind::Minus => Some(BinaryOp::Sub),
            _ => None,
        } {
            self.bump();
            let rhs = self.parse_multiplicative()?;
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Some(lhs)
    }

    pub(super) fn parse_multiplicative(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_unary()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::Star => Some(BinaryOp::Mul),
            TokenKind::Slash => Some(BinaryOp::Div),
            TokenKind::Percent => Some(BinaryOp::Rem),
            _ => None,
        } {
            self.bump();
            let rhs = self.parse_unary()?;
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }
        Some(lhs)
    }

    pub(super) fn parse_unary(&mut self) -> Option<Expr> {
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_unary_inner();
        self.exit_depth();
        res
    }

    pub(super) fn parse_unary_inner(&mut self) -> Option<Expr> {
        match self.peek_kind() {
            TokenKind::Bang => {
                let op_tok = self.bump();
                let expr = self.parse_unary()?;
                let span = op_tok.span.merge(expr.span());
                Some(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(expr),
                    span,
                })
            }
            TokenKind::Minus => {
                let op_tok = self.bump();
                let expr = self.parse_unary()?;
                let span = op_tok.span.merge(expr.span());
                Some(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                    span,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    /// Checks whether `.` is immediately followed by a newline or block/delimiter boundary, triggering LSP live-completion recovery.
    pub(super) fn is_incomplete_dot_boundary(&self, dot_span: Span) -> bool {
        let next = self.peek();
        next.span.line > dot_span.line
            || matches!(
                next.kind,
                TokenKind::RBrace
                    | TokenKind::Eof
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::Comma
                    | TokenKind::Semicolon
            )
            || (self.in_header_expr && next.kind == TokenKind::LBrace)
    }

    /// Parses an ADR-074 leading-dot variant expression `.Variant` / `.Variant(...)`,
    /// recovering as `IncompleteLeadingDotVariant` when `== .` or `else .` is followed by a newline or `}`.
    pub(super) fn parse_leading_dot_variant(&mut self) -> Option<Expr> {
        let dot_tok = self.bump();
        if self.is_incomplete_dot_boundary(dot_tok.span) {
            self.error(
                ERR_SYN_INCOMPLETE_LEADING_DOT_VARIANT,
                "missing variant identifier after leading `.` (LSP incomplete-input recovery triggered)",
                dot_tok.span,
            );
            return Some(Expr::IncompleteLeadingDotVariant { span: dot_tok.span });
        }
        let (variant, vspan) = self.expect_ident("leading-dot variant")?;
        let mut type_name = String::with_capacity(1 + variant.len());
        type_name.push('.');
        type_name.push_str(&variant);
        if self.peek_kind() == TokenKind::LParen && self.peek().span.line == self.prev_line() {
            self.bump();
            let args = self.parse_arg_list();
            let close = self.expect_token(TokenKind::RParen, "`)`")?;
            self.reject_trailing_closure_if_present();
            let span = dot_tok.span.merge(close.span);
            Some(Expr::Construct {
                type_name,
                args,
                span,
            })
        } else {
            let span = dot_tok.span.merge(vspan);
            Some(Expr::Construct {
                type_name,
                args: Vec::new(),
                span,
            })
        }
    }

    pub(super) fn parse_postfix(&mut self) -> Option<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::LParen => {
                    // Newlines separate block statements. A parenthesized expression at the
                    // start of the next line must not become a call on the previous value.
                    if self.peek().span.line > self.prev_line() {
                        break;
                    }
                    self.bump();
                    let args = self.parse_arg_list();
                    let close = self.expect_token(TokenKind::RParen, "`)`")?;
                    self.reject_trailing_closure_if_present();
                    let span = expr.span().merge(close.span);
                    expr = Expr::IndirectCall {
                        callee: Box::new(expr),
                        args,
                        span,
                    };
                }
                TokenKind::Dot => {
                    if self.peek().span.line > self.prev_line() {
                        break;
                    }
                    let dot_tok = self.bump();
                    if self.is_incomplete_dot_boundary(dot_tok.span) {
                        let span = expr.span().merge(dot_tok.span);
                        self.error(
                            ERR_SYN_INCOMPLETE_MEMBER_ACCESS,
                            "missing member identifier after `.` (LSP incomplete-input recovery triggered)",
                            dot_tok.span,
                        );
                        expr = Expr::IncompleteMemberAccess {
                            base: Box::new(expr),
                            span,
                        };
                        break;
                    }
                    let (member, mspan) = self.expect_ident("member")?;
                    if self.peek_kind() == TokenKind::LParen
                        && self.peek().span.line == self.prev_line()
                    {
                        self.bump();
                        let args = self.parse_arg_list();
                        let close = self.expect_token(TokenKind::RParen, "`)`")?;
                        self.reject_trailing_closure_if_present();
                        let span = expr.span().merge(close.span);
                        expr = Expr::MethodCall {
                            receiver: Box::new(expr),
                            method: member,
                            args,
                            span,
                        };
                    } else {
                        let span = expr.span().merge(mspan);
                        expr = Expr::FieldAccess {
                            receiver: Box::new(expr),
                            field: member,
                            span,
                        };
                    }
                }
                TokenKind::LBracket => {
                    if self.peek().span.line > self.prev_line() {
                        break;
                    }
                    self.bump();
                    let index = self.parse_expr()?;
                    let mut extra_indices = Vec::new();
                    while self.peek_kind() == TokenKind::Comma {
                        self.bump();
                        if self.peek_kind() == TokenKind::RBracket {
                            break;
                        }
                        extra_indices.push(self.parse_expr()?);
                    }
                    let close = self.expect_token(TokenKind::RBracket, "`]`")?;
                    let span = expr.span().merge(close.span);
                    expr = Expr::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                        extra_indices,
                        span,
                    };
                }
                TokenKind::Question => {
                    if self.peek().span.line > self.prev_line() {
                        break;
                    }
                    let q = self.bump();
                    let span = expr.span().merge(q.span);
                    expr = Expr::Try {
                        expr: Box::new(expr),
                        span,
                    };
                }
                _ => break,
            }
        }
        Some(expr)
    }

    pub(super) fn reject_trailing_closure_if_present(&mut self) {
        if !self.in_header_expr && self.peek_kind() == TokenKind::LBrace {
            let tok = self.peek();
            self.error(
                ERR_E_SYN_TRAILING_CLOSURE_FORBIDDEN,
                "Gift P-1 forbids trailing closure `{ ... }` syntax",
                tok.span,
            );
            self.error(
                ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE,
                "Gift v2.4+ forbids trailing closure `{ ... }` syntax",
                tok.span,
            );
        }
    }

    pub(super) fn parse_primary(&mut self) -> Option<Expr> {
        match self.peek_kind() {
            TokenKind::IntLit | TokenKind::HexLit | TokenKind::BinLit | TokenKind::OctLit => {
                let tok = self.bump();
                let mut span = tok.span;
                if self.peek_kind() == TokenKind::Ident
                    && self.peek().span.start == tok.span.end
                    && self
                        .peek()
                        .lexeme
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                {
                    let unit_tok = self.bump();
                    span = span.merge(unit_tok.span);
                    let combined = format!("{}{}", tok.lexeme, unit_tok.lexeme);
                    return Some(Expr::Literal(parse_cst_unit_literal(&combined), span));
                }
                Some(Expr::Literal(Literal::Int(tok.lexeme.clone()), span))
            }
            TokenKind::FloatLit => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Float(tok.lexeme.clone()), tok.span))
            }
            TokenKind::DurationLit => {
                let tok = self.bump();
                Some(Expr::Literal(
                    Literal::Duration(tok.lexeme.clone()),
                    tok.span,
                ))
            }
            TokenKind::UnitLit => {
                let tok = self.bump();
                Some(Expr::Literal(parse_cst_unit_literal(&tok.lexeme), tok.span))
            }
            TokenKind::StrLit => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Str(tok.lexeme.clone()), tok.span))
            }
            TokenKind::KwTrue => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Bool(true), tok.span))
            }
            TokenKind::KwFalse => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Bool(false), tok.span))
            }
            TokenKind::Underscore => {
                let tok = self.bump();
                Some(Expr::Wildcard(tok.span))
            }
            TokenKind::KwWhen => self.parse_when_expr().map(Expr::When),
            TokenKind::KwMatch => self.parse_match_expr().map(Expr::Match),
            kind if matches!(
                resolve_ll1_pipe_role(GrammarPosition::PrefixExprStart, kind, None),
                Some(
                    PipeTokenRole::ZeroArgLambdaPrefix | PipeTokenRole::ParameterizedLambdaPrefix
                )
            ) =>
            {
                self.parse_lambda_expr()
            }
            TokenKind::KwDecide => {
                let tok = self.bump();
                if self.peek_kind() == TokenKind::LParen && self.peek().span.line == tok.span.line {
                    self.bump();
                    let args = self.parse_arg_list();
                    let close = self.expect_token(TokenKind::RParen, "`)`")?;
                    self.reject_trailing_closure_if_present();
                    let span = tok.span.merge(close.span);
                    Some(Expr::Call {
                        callee: tok.lexeme.clone(),
                        args,
                        span,
                    })
                } else {
                    Some(Expr::Ident {
                        name: tok.lexeme.clone(),
                        span: tok.span,
                    })
                }
            }
            TokenKind::KwBreak | TokenKind::KwContinue => self.parse_loop_ctrl_expr(),
            TokenKind::LParen => {
                let open = self.bump();
                if self.peek_kind() == TokenKind::RParen {
                    let close = self.bump();
                    return Some(Expr::Ident {
                        name: "()".to_string(),
                        span: open.span.merge(close.span),
                    });
                }
                let inner = self.parse_expr()?;
                self.expect_token(TokenKind::RParen, "`)`")?;
                Some(inner)
            }
            TokenKind::LBracket => self.parse_bracket_lit(),
            TokenKind::Dot => self.parse_leading_dot_variant(),
            TokenKind::Ident => {
                let tok = self.bump();
                // Contextual keyword `within <budget> { ... }` budget block expression (supports postfix `?`, etc.)
                if tok.lexeme == "within"
                    && self.peek().span.line == tok.span.line
                    && matches!(
                        self.peek_kind(),
                        TokenKind::DurationLit
                            | TokenKind::UnitLit
                            | TokenKind::IntLit
                            | TokenKind::Ident
                    )
                {
                    let prev = self.in_header_expr;
                    self.in_header_expr = true;
                    let budget = self.parse_expr()?;
                    self.in_header_expr = prev;
                    if self.reject_colon_block_if_present() {
                        return None;
                    }
                    let body = self.parse_block()?;
                    let span = tok.span.merge(body.span);
                    return Some(Expr::When(WhenExpr {
                        cond: Box::new(budget),
                        then_block: body,
                        else_branch: None,
                        span,
                    }));
                }

                // Loop-scoped keywords `break` / `continue` (type `Never`)
                if tok.lexeme == "break" || tok.lexeme == "continue" {
                    if self.loop_depth == 0 {
                        self.error(
                            ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
                            format!("`{}` is only allowed inside a `for` loop body", tok.lexeme),
                            tok.span,
                        );
                    }
                    return if tok.lexeme == "break" {
                        Some(Expr::Break(tok.span))
                    } else {
                        Some(Expr::Continue(tok.span))
                    };
                }

                if self.peek_kind() == TokenKind::LParen && self.peek().span.line == tok.span.line {
                    self.bump();
                    let mut args = self.parse_arg_list();
                    let close = self.expect_token(TokenKind::RParen, "`)`")?;
                    self.reject_trailing_closure_if_present();
                    let span = tok.span.merge(close.span);

                    // `Set([...])` set literal
                    if tok.lexeme == "Set"
                        && args.len() == 1
                        && matches!(&args[0], CallArg::Positional(Expr::ListLit { .. }))
                        && let Some(CallArg::Positional(Expr::ListLit { elements, .. })) =
                            args.pop()
                    {
                        return Some(Expr::SetLit { elements, span });
                    }

                    // FE-01 parenthesized constructor syntax: UpperCamelCase type name `Vault(k: v)`
                    if tok
                        .lexeme
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                    {
                        return Some(Expr::Construct {
                            type_name: tok.lexeme.clone(),
                            args,
                            span,
                        });
                    }

                    Some(Expr::Call {
                        callee: tok.lexeme.clone(),
                        args,
                        span,
                    })
                } else {
                    self.reject_trailing_closure_if_present();
                    Some(Expr::Ident {
                        name: tok.lexeme.clone(),
                        span: tok.span,
                    })
                }
            }
            _ => {
                let tok = self.peek();
                self.error(
                    ERR_E_SYN_EXPECTED_EXPR,
                    format!("expected expression, found `{}`", tok.lexeme),
                    tok.span,
                );
                None
            }
        }
    }

    /// Parses the LL(1) prefix forms `|x: T| expr`, `|x| expr`, and `|| expr`.
    /// Contextual prefix-infix disambiguation (`LL1_PIPE_DISAMBIGUATION_TABLE`)
    /// guarantees zero conflict with infix `||` (logical OR) and infix `|>` (pipeline).
    pub(super) fn parse_lambda_expr(&mut self) -> Option<Expr> {
        let open = self.bump();
        let mut params = Vec::new();
        let close_span = match resolve_ll1_pipe_role(
            GrammarPosition::PrefixExprStart,
            open.kind,
            None,
        ) {
            Some(PipeTokenRole::ZeroArgLambdaPrefix) => open.span,
            Some(PipeTokenRole::ParameterizedLambdaPrefix) => {
                while self.peek_kind() != TokenKind::Pipe && self.peek_kind() != TokenKind::Eof {
                    let (name, name_span) = self.expect_ident("lambda parameter")?;
                    let (ty, span) = if self.peek_kind() == TokenKind::Colon {
                        self.bump();
                        let ty = self.parse_type()?;
                        let span = name_span.merge(ty.span());
                        (Some(ty), span)
                    } else {
                        (None, name_span)
                    };
                    params.push(LambdaParam { name, ty, span });
                    if self.peek_kind() == TokenKind::Comma {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect_token(TokenKind::Pipe, "closing `|`")?.span
            }
            _ => return None,
        };
        let body = self.parse_expr()?;
        Some(Expr::Lambda {
            params,
            span: open.span.merge(close_span).merge(body.span()),
            body: Box::new(body),
        })
    }

    /// Strict LL(1) left-factoring for `[]`, `[:]`, `[a, b]`, and `[k: v]`.
    pub(super) fn parse_bracket_lit(&mut self) -> Option<Expr> {
        let open = self.bump(); // `[`
        if self.peek_kind() == TokenKind::RBracket {
            let close = self.bump();
            return Some(Expr::ListLit {
                elements: Vec::new(),
                span: open.span.merge(close.span),
            });
        }
        if self.peek_kind() == TokenKind::Colon {
            self.bump();
            let close = self.expect_token(TokenKind::RBracket, "`]`")?;
            return Some(Expr::MapLit {
                entries: Vec::new(),
                span: open.span.merge(close.span),
            });
        }

        let first = self.parse_expr()?;
        if self.peek_kind() == TokenKind::Colon {
            self.bump();
            let first_val = self.parse_expr()?;
            let mut entries = vec![(first, first_val)];
            while self.peek_kind() == TokenKind::Comma {
                self.bump();
                if self.peek_kind() == TokenKind::RBracket {
                    break;
                }
                let k = self.parse_expr()?;
                self.expect_token(TokenKind::Colon, "`:`")?;
                let v = self.parse_expr()?;
                entries.push((k, v));
            }
            let close = self.expect_token(TokenKind::RBracket, "`]`")?;
            Some(Expr::MapLit {
                entries,
                span: open.span.merge(close.span),
            })
        } else {
            let mut elements = vec![first];
            while self.peek_kind() == TokenKind::Comma {
                self.bump();
                if self.peek_kind() == TokenKind::RBracket {
                    break;
                }
                elements.push(self.parse_expr()?);
            }
            let close = self.expect_token(TokenKind::RBracket, "`]`")?;
            Some(Expr::ListLit {
                elements,
                span: open.span.merge(close.span),
            })
        }
    }

    /// Strict LL(1) left-factored argument list supporting positional arguments, named `k: v` arguments, and `..base` record spread updates.
    pub(super) fn parse_arg_list(&mut self) -> Vec<CallArg> {
        let mut args = Vec::with_capacity(if self.peek_kind() == TokenKind::RParen {
            0
        } else {
            4
        });
        while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
            if self.peek_kind() == TokenKind::DotDot {
                let dotdot = self.bump();
                let Some(base) = self.parse_expr() else {
                    break;
                };
                let full = dotdot.span.merge(base.span());
                args.push(CallArg::Named {
                    name: "..".to_string(),
                    value: base,
                    span: full,
                });
                if self.peek_kind() == TokenKind::Comma {
                    self.bump();
                } else {
                    break;
                }
                continue;
            }
            let Some(first) = self.parse_expr() else {
                break;
            };
            if self.peek_kind() == TokenKind::Colon {
                self.bump();
                let Some(val) = self.parse_expr() else {
                    break;
                };
                match first {
                    Expr::Ident { name, span } => {
                        if args.iter().any(|arg| {
                            matches!(arg, CallArg::Named { name: existing, .. } if existing == &name)
                        }) {
                            self.error(
                                ERR_E_SYN_DUP_FIELD,
                                format!("duplicate named field argument `{name}`"),
                                span,
                            );
                        }
                        let full = span.merge(val.span());
                        args.push(CallArg::Named {
                            name,
                            value: val,
                            span: full,
                        });
                    }
                    other => {
                        self.error(
                            ERR_E_SYN_INVALID_NAMED_ARG,
                            "left-hand side of a named argument must be a field identifier",
                            other.span(),
                        );
                    }
                }
            } else {
                args.push(CallArg::Positional(first));
            }
            if self.peek_kind() == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        args
    }
}
