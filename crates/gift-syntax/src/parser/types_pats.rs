#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Left-factored LL(1) pattern parsing (`.Variant`, `A | B` or-patterns, `{ x, .. }` rest
//! patterns) and strict LL(1) type expression parsing with lossless `>>` splitting.

use super::*;

impl<'a> Parser<'a> {
    // ── 6. Patterns (Left-Factored LL(1)) ────────────────────────────────────

    pub(super) fn parse_pattern(&mut self) {
        self.with_recursion((), |p| match p.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                let m = p.start();
                p.bump();
                if p.at(T::Dot) {
                    while p.eat(T::Dot) {
                        if p.at_lower_ident_like() {
                            p.bump();
                        } else if p.at(T::UpperIdent) {
                            p.bump();
                            p.eat_dot_upper_chain();
                            break;
                        } else {
                            p.error(None, "expected identifier after `.` in pattern path");
                            break;
                        }
                    }
                    p.parse_ctor_pat_tail_opt();
                    p.complete(m, S::CtorPat);
                } else {
                    p.complete(m, S::IdentPat);
                }
            }
            Lookahead::Token(T::Dot) if p.nth(1) == Lookahead::Token(T::UpperIdent) => {
                p.node(S::CtorPat, |p| {
                    p.bump();
                    p.bump();
                    p.eat_dot_upper_chain();
                    p.parse_ctor_pat_tail_opt();
                })
            }
            Lookahead::Token(T::UpperIdent) => p.node(S::CtorPat, |p| {
                p.bump();
                p.eat_dot_upper_chain();
                p.parse_ctor_pat_tail_opt();
            }),
            Lookahead::Token(T::Underscore) => p.bump_node(S::WildcardPat),
            Lookahead::Token(k) if is_literal_kind(k) => p.bump_node(S::LiteralPat),
            Lookahead::Token(T::Minus)
                if matches!(
                    p.nth(1),
                    Lookahead::Token(T::IntLit | T::DecLit | T::FloatLit | T::UnitLit)
                ) =>
            {
                p.node(S::LiteralPat, |p| {
                    p.bump();
                    p.bump();
                });
            }
            Lookahead::Token(T::LParen) => p.parse_paren_pattern(),
            _ => p.node(S::Error, |p| {
                p.error(None, "expected pattern");
                if !p.at_eof() && !p.at_sync(PAT_SYNC) {
                    p.bump();
                }
            }),
        });
    }
    pub(super) fn parse_or_pattern(&mut self) {
        self.parse_pattern();
        while self.eat(T::Pipe) {
            self.parse_pattern();
        }
    }
    pub(super) fn parse_paren_pattern(&mut self) {
        self.parse_delim_comma_list(
            T::LParen,
            T::RParen,
            S::TuplePat,
            "tuple pattern",
            Self::parse_or_pattern,
        );
    }
    pub(super) fn parse_ctor_pat_tail(&mut self) {
        if self.at(T::LParen) {
            self.parse_bracketed(
                T::LParen,
                T::RParen,
                "constructor pattern",
                Self::parse_or_pattern,
            );
        } else if self.at(T::LBrace) {
            let mut seen_rest = false;
            self.parse_brace_list(BraceSep::OptComma, "record pattern", |p| {
                if p.eat(T::DotDot) {
                    if seen_rest {
                        p.error(None, "duplicate `..` rest pattern in record pattern");
                    }
                    seen_rest = true;
                    return;
                }
                p.node(S::FieldPat, |p| {
                    p.expect_lower_ident_like("expected field name in record pattern");
                    if p.eat(T::Colon) {
                        p.parse_or_pattern();
                    }
                });
            });
        }
    }

    // ── 7. Type Expressions (Strict LL(1) with `>>` Splitting) ───────────────

    pub(super) fn parse_type_expr(&mut self) {
        self.with_recursion((), |p| {
            let cp = p.checkpoint();
            let mut allow_opt = true;
            match p.current() {
                Lookahead::Token(k) if k.is_lower_ident_like() || k == T::UpperIdent => {
                    p.node(S::TypeExpr, |p| {
                        p.parse_type_path();
                        if p.at(T::Lt) {
                            p.parse_type_arg_list();
                        }
                    })
                }
                Lookahead::Token(T::LBracket) => p.node(S::SliceType, |p| {
                    p.bump();
                    p.parse_type_expr();
                    p.expect(T::RBracket, "expected `]` to close slice type");
                }),
                Lookahead::Token(T::LParen) => {
                    let m = p.start();
                    p.parse_bracketed(
                        T::LParen,
                        T::RParen,
                        "type expression",
                        Self::parse_type_expr,
                    );
                    if p.eat(T::Arrow) {
                        if p.at(T::LBrace) {
                            p.parse_bracketed(
                                T::LBrace,
                                T::RBrace,
                                "effect row",
                                Self::parse_type_path,
                            );
                        }
                        p.parse_type_expr();
                        p.complete(m, S::FnType);
                        allow_opt = false;
                    } else {
                        p.complete(m, S::TupleType);
                    }
                }
                _ => {
                    p.node(S::Error, |p| p.error(None, "expected type expression"));
                    allow_opt = false;
                }
            }
            if allow_opt && p.eat(T::Question) {
                p.node_at(cp, S::OptionalType, |_| {});
            }
        });
    }
    pub(super) fn parse_type_arg_list(&mut self) {
        self.parse_angle_list(
            S::TypeArgList,
            "unexpected token in type argument list",
            Self::parse_type_arg,
        );
    }
    pub(super) fn parse_type_arg(&mut self) {
        if self.at(T::IntLit) {
            self.bump();
        } else {
            self.parse_type_expr();
        }
    }
}
