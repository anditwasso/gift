#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Blocks, statements, and 18-level Pratt expression parser (`when`, `match`, `for`, lambdas,
//! record spread `{ ..base, field: val }`, and `BreakNoBlock` / `ExprNoStruct` disambiguation).

use super::*;

impl<'a> Parser<'a> {
    // ── 5. Blocks & Statements ───────────────────────────────────────────────

    pub(super) fn parse_block(&mut self) {
        self.node(S::Block, |p| {
            p.with_recursion((), |p| {
                p.parse_brace_list(BraceSep::Any, "block", Self::parse_block_item)
            })
        });
    }
    pub(super) fn parse_block_item(&mut self) {
        if self.try_parse_common_item() {
            return;
        }
        if self.at(T::KwBind) {
            self.node(S::LocalBindStmt, |p| {
                p.expect(T::KwBind, "expected `bind`");
                p.parse_pattern();
                p.parse_bind_rhs("expected `=` in `bind` statement");
            });
        } else {
            let m = self.start();
            if self.parse_expr(FULL) {
                self.complete(m, S::ExprStmt);
            } else {
                self.abandon(m);
                self.error(None, "expected statement or expression");
                self.recover_until(BLOCK_SYNC);
            }
        }
    }

    // ── 8. 18-Level Pratt Expression Parser + BreakNoBlock Disambiguation ────

    pub(super) fn parse_expr(&mut self, full: bool) -> bool {
        self.parse_expr_bp(0, full).is_some()
    }
    pub(super) fn parse_expr_bp(&mut self, min_bp: u8, full: bool) -> Option<bool> {
        self.with_recursion(None, |p| {
            let cp = p.checkpoint();
            let mut can_struct = p.parse_nud(min_bp, full)?;
            let mut last_non_assoc_bp: Option<u8> = None;
            loop {
                let before = p.cursor_state();
                let Lookahead::Token(op) = p.current() else { break; };
                if let Some(l_bp) = postfix_binding_power(op) {
                    if l_bp < min_bp { break; }
                    can_struct = p.parse_postfix(cp, can_struct);
                    last_non_assoc_bp = None;
                } else if op == T::LBrace && full && can_struct {
                    if 35 < min_bp { break; }
                    p.node_at(cp, S::StructExpr, Self::parse_struct_body);
                    can_struct = false;
                    last_non_assoc_bp = None;
                } else if op == T::Bang && matches!(p.nth(1), Lookahead::Token(T::LParen | T::LBracket | T::LBrace)) {
                    p.node_at(cp, S::Error, |p| {
                        p.error(Some(DiagCode::ESynNoMacro), "macros (`ident!(...)`) are forbidden in Gift Core v1.0; use `by Path(...)` derives");
                        p.bump();
                        p.skip_balanced_group();
                    });
                    can_struct = false;
                } else if let Some((l_bp, r_bp, assoc, node_kind)) = infix_spec(op) {
                    if l_bp < min_bp { break; }
                    if assoc == Assoc::NonAssoc && last_non_assoc_bp == Some(l_bp) {
                        if l_bp == 2 { p.error(Some(DiagCode::ESynChainAssign), "chained assignment is forbidden in Gift Core v1.0"); }
                        else { p.error(None, "chained non-associative operator is forbidden; add parentheses"); }
                    }
                    p.node_at(cp, node_kind, |p| {
                        p.bump();
                        let rhs_min_bp = if assoc == Assoc::NonAssoc { r_bp.saturating_add(1) } else { r_bp };
                        if p.parse_expr_bp(rhs_min_bp, full).is_none() { p.error(None, "expected expression after operator"); }
                    });
                    can_struct = false;
                    last_non_assoc_bp = (assoc == Assoc::NonAssoc).then_some(l_bp);
                } else {
                    break;
                }
                if p.cursor_state() == before { break; }
            }
            Some(can_struct)
        })
    }
    pub(super) fn parse_struct_body(&mut self) {
        self.parse_brace_list(BraceSep::OptComma, "record literal", |p| {
            if p.eat(T::DotDot) {
                p.parse_required_expr(FULL, "expected base expression after `..` in record spread");
            } else {
                p.node(S::StructFieldInit, |p| {
                    p.expect_lower_ident_like("expected field name in record literal");
                    if p.eat(T::Colon) {
                        p.parse_required_expr(FULL, "expected field value expression");
                    }
                });
            }
        });
    }
    pub(super) fn parse_nud(&mut self, min_bp: u8, full: bool) -> Option<bool> {
        let Lookahead::Token(kind) = self.current() else {
            return None;
        };
        match kind {
            T::PipePipe | T::Pipe => self.parse_lambda_expr(min_bp.max(1), full),
            T::KwBreak => self.parse_loop_ctrl(T::KwBreak, S::BreakExpr, Some(full)),
            T::KwContinue => self.parse_loop_ctrl(T::KwContinue, S::ContinueExpr, None),
            T::Minus | T::Bang | T::Tilde => {
                let r_bp = prefix_binding_power(kind).unwrap_or(33);
                self.node(S::UnaryExpr, |p| {
                    p.bump();
                    if p.parse_expr_bp(r_bp, full).is_none() {
                        p.error(None, "expected expression after unary operator");
                    }
                });
            }
            k if is_literal_kind(k) => self.bump_node(S::LiteralExpr),
            T::StringStart => self.node(S::LiteralExpr, |p| {
                p.bump();
                loop {
                    let before = p.cursor_state();
                    p.parse_required_expr(FULL, "expected expression inside string interpolation");
                    if p.eat(T::StringMid) {
                        if p.cursor_state() == before {
                            break;
                        }
                        continue;
                    }
                    if p.eat(T::StringEnd) {
                        break;
                    }
                    p.error(None, "unterminated string interpolation");
                    break;
                }
            }),
            k if k.is_lower_ident_like() => self.bump_node(S::PathExpr),
            T::UpperIdent => {
                self.bump_node(S::PathExpr);
                return Some(true);
            }
            T::Dot if self.nth(1) == Lookahead::Token(T::UpperIdent) => {
                self.node(S::PathExpr, |p| {
                    p.bump();
                    p.bump();
                });
                return Some(true);
            }
            T::LBrace => {
                return full.then(|| {
                    if self.nth(1) == Lookahead::Token(T::DotDot) {
                        self.node(S::StructExpr, Self::parse_struct_body);
                    } else {
                        self.parse_block();
                    }
                    false
                });
            }
            T::KwWhen => self.parse_when_expr(),
            T::KwMatch => self.node(S::MatchExpr, |p| {
                p.expect(T::KwMatch, "expected `match`");
                p.parse_required_expr(NO_STRUCT, "expected scrutinee expression after `match`");
                p.parse_brace_list(BraceSep::OptComma, "`match` expression", |p| {
                    p.node(S::MatchArm, |p| {
                        p.parse_or_pattern();
                        if p.at_vs() && p.nth(1) == Lookahead::Token(T::KwWhen) {
                            p.bump();
                        }
                        if p.eat(T::KwWhen) {
                            p.parse_required_expr(FULL, "expected guard expression after `when`");
                        }
                        p.expect(T::Arrow, "expected `->` in `match` arm");
                        p.parse_required_expr(FULL, "expected body expression in `match` arm");
                    });
                });
            }),
            T::KwFor => self.node(S::ForExpr, |p| {
                p.expect(T::KwFor, "expected `for`");
                p.parse_pattern();
                p.expect(T::KwIn, "expected `in` after `for` loop pattern");
                p.parse_required_expr(NO_STRUCT, "expected iterable expression after `in`");
                let next_depth = p.loop_depth + 1;
                p.with_loop_depth(next_depth, Self::parse_block);
            }),
            T::KwWithin => self.node(S::WithinExpr, |p| {
                p.bump();
                p.parse_required_expr(NO_STRUCT, "expected budget expression after `within`");
                p.parse_block();
            }),
            T::KwDecide => self.node(S::DecideExpr, |p| {
                p.bump();
                let _ = p.eat(T::StringLit);
            }),
            T::LParen => {
                let m = self.start();
                let (count, saw_comma) =
                    self.parse_bracketed(T::LParen, T::RParen, "parenthesized expression", |p| {
                        p.parse_required_expr(FULL, "expected expression");
                    });
                self.complete(
                    m,
                    if count == 1 && !saw_comma {
                        S::ParenExpr
                    } else {
                        S::TupleExpr
                    },
                );
            }
            T::LBracket => self.parse_delim_comma_list(
                T::LBracket,
                T::RBracket,
                S::ArrayExpr,
                "array literal",
                |p| {
                    p.parse_required_expr(FULL, "expected expression in array literal");
                },
            ),
            _ => return None,
        }
        Some(false)
    }
    pub(super) fn parse_postfix(&mut self, cp: usize, can_struct: bool) -> bool {
        let m = self.start_at(cp);
        match self.current() {
            Lookahead::Token(T::Dot) => {
                self.bump();
                match self.current() {
                    Lookahead::Token(T::Lt) => {
                        self.parse_type_arg_list();
                        self.complete(m, S::TypeAppExpr);
                        can_struct
                    }
                    Lookahead::Token(T::UpperIdent) => {
                        self.bump();
                        self.complete(m, S::FieldExpr);
                        true
                    }
                    Lookahead::Token(k) if k.is_lower_ident_like() || k == T::IntLit => {
                        self.bump();
                        self.complete(m, S::FieldExpr);
                        false
                    }
                    _ => {
                        self.error(None, "expected field name, variant name, tuple index, or `<TypeArgs>` after `.`");
                        self.complete(m, S::FieldExpr);
                        false
                    }
                }
            }
            Lookahead::Token(T::LParen) => {
                self.parse_arg_list();
                self.complete(m, S::CallExpr);
                false
            }
            Lookahead::Token(T::LBracket) => {
                self.bump();
                self.parse_required_expr(FULL, "expected index expression");
                self.expect(T::RBracket, "expected `]` to close index expression");
                self.complete(m, S::IndexExpr);
                false
            }
            Lookahead::Token(T::Question) => {
                self.bump();
                self.complete(m, S::TryExpr);
                false
            }
            _ => {
                self.abandon(m);
                can_struct
            }
        }
    }
    pub(super) fn parse_arg_list(&mut self) {
        self.parse_delim_comma_list(T::LParen, T::RParen, S::ArgList, "argument list", |p| {
            p.node(S::Arg, |p| {
                if p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(T::Colon) {
                    p.bump();
                    p.bump();
                    p.parse_required_expr(FULL, "expected expression after `:` in named argument");
                } else {
                    p.parse_required_expr(FULL, "expected argument expression");
                }
            });
        });
    }
    pub(super) fn parse_lambda_expr(&mut self, body_min_bp: u8, full: bool) {
        self.node(S::LambdaExpr, |p| {
            if !p.eat(T::PipePipe) {
                p.expect(T::Pipe, "expected `|` to start lambda parameter list");
                p.node(S::LambdaParamList, |p| {
                    p.parse_sep_list(
                        |p| p.at(T::Pipe),
                        "unexpected token in lambda parameter list",
                        |p| {
                            p.node(S::LambdaParam, |p| {
                                p.expect_lower_ident_like("expected lambda parameter name");
                                p.parse_type_annot_opt();
                            });
                        },
                    );
                });
                p.expect(T::Pipe, "expected `|` to close lambda parameter list");
            }
            p.with_loop_depth(0, |p| {
                if p.parse_expr_bp(body_min_bp, full).is_none() {
                    p.error(None, "expected lambda body expression");
                }
            });
        });
    }
    pub(super) fn parse_when_expr(&mut self) {
        self.node(S::WhenExpr, |p| {
            p.expect(T::KwWhen, "expected `when`");
            p.parse_required_expr(NO_STRUCT, "expected condition expression after `when`");
            p.parse_block();
            if p.at(T::KwElse) {
                p.node(S::ElseClause, |p| {
                    p.bump();
                    if p.at(T::KwWhen) {
                        p.parse_when_expr();
                    } else {
                        p.parse_block();
                    }
                });
            }
        });
    }
    pub(super) fn parse_loop_ctrl(&mut self, kw: TokenKind, node: SyntaxKind, mode: Option<bool>) {
        self.node(node, |p| {
            if p.loop_depth == 0 {
                p.error(
                    Some(DiagCode::ESynLoopCtrlOutside),
                    "loop control (`break`/`continue`) is only allowed inside a `for` loop body",
                );
            }
            p.expect(kw, "expected loop control keyword");
            if let Some(expr_full) = mode
                && p.can_start_expr(expr_full)
            {
                let _ = p.parse_expr_bp(1, expr_full);
            }
        });
    }
    pub(super) fn can_start_expr(&self, full: bool) -> bool {
        match self.current() {
            Lookahead::Token(k) if is_literal_kind(k) || k.is_lower_ident_like() => true,
            Lookahead::Token(
                T::StringStart
                | T::UpperIdent
                | T::KwWhen
                | T::KwMatch
                | T::KwFor
                | T::KwWithin
                | T::KwDecide
                | T::KwBreak
                | T::KwContinue
                | T::LParen
                | T::LBracket
                | T::PipePipe
                | T::Pipe
                | T::Minus
                | T::Bang
                | T::Tilde,
            ) => true,
            Lookahead::Token(T::Dot) if self.nth(1) == Lookahead::Token(T::UpperIdent) => true,
            Lookahead::Token(T::LBrace) => full,
            _ => false,
        }
    }
    pub(super) fn skip_balanced_group(&mut self) {
        let Some((open, close)) = DELIM_PAIRS.iter().copied().find(|&(o, _)| self.at(o)) else {
            return;
        };
        let mut nest = 0usize;
        while !self.at_eof() {
            let before = self.cursor_state();
            if self.at(open) {
                nest += 1;
                self.bump();
            } else if self.at(close) {
                self.bump();
                nest = nest.saturating_sub(1);
                if nest == 0 {
                    break;
                }
            } else {
                self.bump();
            }
            if self.cursor_state() == before {
                break;
            }
        }
    }
}
