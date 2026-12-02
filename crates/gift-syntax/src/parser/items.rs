#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Top-level compilation unit and item declarations (`bind`, `type`, `fn`, `port`, `unit`,
//! contracts, and `check`) for the Gift Core v1.0 LL(1) parser.

use super::*;

impl<'a> Parser<'a> {
    // ── 1. Compilation Unit & Top-Level Items ────────────────────────────────

    pub(super) fn parse_source_file(&mut self) {
        let m = self.start_raw();
        self.eat_docs(T::InnerDocComment);
        while !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at_eof() {
                break;
            }
            self.parse_top_item();
            self.eat_virtual_semis();
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token at top level");
            }
        }
        if let Some((kind, len)) = self.pending_split.take() {
            self.push_token(token_to_syntax_kind(kind), len);
        }
        while self.pos < self.tokens.len() {
            self.emit_input_token(self.tokens[self.pos]);
            self.pos += 1;
        }
        self.complete(m, S::SourceFile);
    }
    pub(super) fn try_parse_common_item(&mut self) -> bool {
        match self.current() {
            Lookahead::Token(T::KwFn) => self.parse_fn_decl(),
            Lookahead::Token(T::KwCheck) => self.parse_check_decl(),
            Lookahead::Token(T::KwAlways) => self.parse_contract_decl(S::AlwaysDecl),
            Lookahead::Token(T::KwKeep) => self.parse_contract_decl(S::KeepDecl),
            Lookahead::Token(T::KwNever) => self.parse_contract_decl(S::NeverDecl),
            _ => return false,
        }
        true
    }
    pub(super) fn parse_top_item(&mut self) {
        if self.try_parse_common_item() {
            return;
        }
        match self.current() {
            Lookahead::Token(T::KwBind) => self.parse_top_bind_decl(),
            Lookahead::Token(T::KwType) => self.parse_type_decl(),
            Lookahead::Token(T::KwPort) => self.parse_port_decl(),
            Lookahead::Token(T::KwUnit) => self.parse_unit_decl(),
            _ => self.doc_node(S::Error, |p| {
                p.error(None, "expected top-level declaration (`bind`, `type`, `fn`, `port`, `unit`, `always`, `keep`, `never`, or `check`)");
                p.bump();
                p.recover_until(TOP_SYNC);
            }),
        }
    }

    // ── 2. Left-Factored TopBindDecl (Imports & Top-Level Bindings) ──────────

    pub(super) fn parse_top_bind_decl(&mut self) {
        self.doc_node(S::TopBindDecl, |p| {
            p.expect(T::KwBind, "expected `bind`");
            match p.current() {
                Lookahead::Token(k) if k.is_lower_ident_like() => {
                    p.bump();
                    match p.current() {
                        Lookahead::Token(T::Colon) => {
                            p.parse_bind_rhs("expected `=` after type annotation in `bind`")
                        }
                        Lookahead::Token(T::Eq) => {
                            p.bump();
                            p.parse_expr(FULL);
                        }
                        Lookahead::Token(T::Dot) => {
                            p.bump();
                            p.parse_top_bind_path_tail();
                        }
                        _ => p.error(
                            None,
                            "expected `:`, `=`, or `.` after identifier in top-level `bind`",
                        ),
                    }
                }
                Lookahead::Token(T::UpperIdent) => {
                    p.bump();
                    p.eat_dot_upper_chain();
                    p.parse_ctor_pat_tail_opt();
                    p.parse_bind_rhs("expected `=` in top-level pattern `bind`");
                }
                Lookahead::Token(k) if k == T::Underscore || is_literal_kind(k) => {
                    p.bump();
                    p.parse_bind_rhs("expected `=` in `bind` declaration");
                }
                Lookahead::Token(T::LParen) => {
                    p.parse_paren_pattern();
                    p.parse_bind_rhs("expected `=` in `bind` declaration");
                }
                _ => {
                    p.error(
                        None,
                        "expected identifier, pattern, or import path after `bind`",
                    );
                    p.recover_until(TOP_SYNC);
                }
            }
        });
    }
    pub(super) fn parse_top_bind_path_tail(&mut self) {
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                self.bump();
                if self.eat(T::Dot) {
                    self.parse_top_bind_path_tail();
                } else if self.eat(T::Colon) {
                    self.expect_lower_ident_like("expected lowercase alias after `:`");
                }
            }
            Lookahead::Token(T::UpperIdent) => {
                self.bump();
                if matches!(self.current(), Lookahead::Token(T::LParen | T::LBrace)) {
                    self.parse_ctor_pat_tail();
                    self.parse_bind_rhs("expected `=` after constructor pattern in `bind`");
                    return;
                }
                if self.at(T::Dot) {
                    while self.eat(T::Dot) {
                        if self.at(T::Star) {
                            self.error_wildcard_import();
                            return;
                        }
                        self.expect(T::UpperIdent, "expected uppercase variant or type name");
                    }
                    self.parse_ctor_pat_tail_opt();
                }
                self.parse_type_annot_opt();
                if self.eat(T::Eq) {
                    self.parse_expr(FULL);
                }
            }
            Lookahead::Token(T::LBrace) => self.node(S::ImportList, |p| {
                p.parse_brace_list(BraceSep::CommaError, "import list", Self::parse_import_item);
            }),
            Lookahead::Token(T::Star) => self.error_wildcard_import(),
            _ => self.error(
                None,
                "expected module/item name or `{ ... }` after `.` in `bind`",
            ),
        }
    }
    pub(super) fn parse_import_item(&mut self) {
        self.node(S::ImportItem, |p| match p.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                p.bump();
                if p.eat(T::Colon) {
                    p.expect_lower_ident_like("expected lowercase alias after `:`");
                }
            }
            Lookahead::Token(T::UpperIdent) => {
                p.bump();
                if p.eat(T::Colon) {
                    p.expect(T::UpperIdent, "expected uppercase alias after `:`");
                }
            }
            Lookahead::Token(T::Star) => p.error_wildcard_import(),
            _ => {
                p.error(None, "expected import item identifier");
                if !p.at(T::Comma) && !p.at(T::RBrace) {
                    p.bump();
                }
            }
        });
    }

    // ── 3. TypeDecl, RecordBody, SumBody, WireTag, DeriveClause ──────────────

    pub(super) fn parse_type_decl(&mut self) {
        self.doc_node(S::TypeDecl, |p| {
            p.expect(T::KwType, "expected `type`");
            p.expect(T::UpperIdent, "expected uppercase type name");
            if p.at(T::Lt) {
                p.parse_type_param_list();
            }
            if p.eat(T::Eq) {
                p.parse_type_body();
            } else if p.at(T::LBrace) {
                p.parse_record_body();
            } else {
                p.error(None, "expected `=` or `{` in `type` declaration");
            }
            p.parse_derive_opt();
        });
    }
    pub(super) fn parse_type_param_list(&mut self) {
        self.parse_angle_list(
            S::TypeParamList,
            "unexpected token in type parameter list",
            |p| {
                p.node(S::TypeParam, |p| {
                    p.expect(T::UpperIdent, "expected uppercase type parameter name");
                    if p.eat(T::Colon) {
                        p.parse_type_expr();
                    } else if p.eat(T::KwBy) {
                        p.parse_type_path();
                        while p.eat(T::Plus) {
                            p.parse_type_path();
                        }
                    }
                    if p.eat(T::Eq) {
                        p.parse_type_arg();
                    }
                });
            },
        );
    }
    pub(super) fn parse_type_body(&mut self) {
        match self.current() {
            Lookahead::Token(T::Pipe) => self.node(S::SumBody, |p| {
                while p.eat(T::Pipe) {
                    let before = p.cursor_state();
                    p.parse_variant_item();
                    if p.cursor_state() == before {
                        break;
                    }
                }
            }),
            Lookahead::Token(T::LBrace) => self.node(S::SumBody, |p| {
                p.parse_brace_list(BraceSep::Any, "sum type body", |p| {
                    if p.eat(T::Pipe) {
                        p.parse_variant_item();
                    } else {
                        p.error(None, "expected `|` before sum type variant");
                        p.bump();
                    }
                });
            }),
            _ => self.parse_type_expr(),
        }
    }
    pub(super) fn parse_record_body(&mut self) {
        self.node(S::RecordBody, |p| {
            p.parse_brace_list(
                BraceSep::OptComma,
                "record body",
                Self::parse_field_or_tombstone,
            )
        });
    }
    pub(super) fn parse_field_or_tombstone(&mut self) {
        let m = self.start_with_docs();
        if self.at(T::Hash) {
            self.parse_wire_tag();
            if self.eat(T::Colon) {
                self.expect(T::Underscore, "expected `_` for field tombstone");
                self.complete(m, S::FieldTombstone);
                return;
            }
        }
        self.parse_typed_binding_tail("expected field name", "expected `:` after field name");
        self.complete(m, S::FieldDecl);
    }
    pub(super) fn parse_variant_item(&mut self) {
        let m = self.start_with_docs();
        if self.at(T::Hash) {
            self.parse_wire_tag();
            if self.at(T::Colon) && self.nth(1) == Lookahead::Token(T::Underscore) {
                self.bump();
                self.bump();
                self.complete(m, S::VariantTombstone);
                return;
            }
            if self.eat(T::Underscore) {
                self.complete(m, S::VariantTombstone);
                return;
            }
        }
        self.expect(T::UpperIdent, "expected uppercase variant constructor name");
        if self.at(T::LParen) {
            self.parse_bracketed(
                T::LParen,
                T::RParen,
                "variant payload types",
                Self::parse_type_expr,
            );
        } else if self.at(T::LBrace) {
            self.parse_record_body();
        }
        self.complete(m, S::VariantDecl);
    }
    pub(super) fn parse_wire_tag(&mut self) {
        self.node(S::WireTag, |p| {
            p.expect(T::Hash, "expected `#`");
            p.expect(T::IntLit, "expected integer wire tag after `#`");
        });
    }
    pub(super) fn parse_derive_item(&mut self) {
        self.node(S::DeriveItem, |p| {
            p.parse_type_path();
            if p.at(T::LParen) {
                p.parse_arg_list();
            }
        });
    }
    pub(super) fn parse_type_path(&mut self) {
        self.node(S::TypePath, |p| {
            while p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(T::Dot) {
                p.bump();
                p.bump();
            }
            p.expect(T::UpperIdent, "expected uppercase type name");
        });
    }

    // ── 4. FnDecl, PortDecl, UnitDecl, Contracts ─────────────────────────────

    pub(super) fn parse_fn_sig(&mut self, fn_msg: &str, name_msg: &str) {
        self.expect(T::KwFn, fn_msg);
        self.expect_lower_ident_like(name_msg);
        if self.at(T::Lt) {
            self.parse_type_param_list();
        }
        self.parse_delim_comma_list(T::LParen, T::RParen, S::ParamList, "parameter list", |p| {
            p.node(S::Param, |p| {
                p.expect_lower_ident_like("expected parameter name");
                p.parse_type_annot_opt();
                if p.eat(T::Eq) {
                    p.parse_expr(FULL);
                }
            });
        });
        if self.eat(T::Arrow) {
            self.parse_type_expr();
        }
        if self.at(T::KwBy) {
            self.parse_by_clause(S::EffectClause, Self::parse_type_path);
        }
    }
    pub(super) fn parse_fn_decl(&mut self) {
        self.doc_node(S::FnDecl, |p| {
            p.parse_fn_sig("expected `fn`", "expected function name");
            p.with_loop_depth(0, |p| {
                if p.at(T::LBrace) {
                    p.parse_block();
                } else if p.eat(T::Eq) {
                    p.parse_required_expr(FULL, "expected expression after `=` in function body");
                } else {
                    p.error(None, "expected `{ ... }` or `= expr` for function body");
                }
            });
        });
    }
    pub(super) fn parse_port_decl(&mut self) {
        self.doc_node(S::PortDecl, |p| {
            p.expect(T::KwPort, "expected `port`");
            p.expect(T::UpperIdent, "expected uppercase port name");
            if p.at(T::Lt) {
                p.parse_type_param_list();
            }
            p.parse_brace_list(BraceSep::Any, "port body", |p| {
                p.doc_node(S::PortMember, |p| {
                    p.parse_fn_sig(
                        "expected `fn` in port member declaration",
                        "expected port method name",
                    )
                });
            });
        });
    }
    pub(super) fn parse_unit_decl(&mut self) {
        self.doc_node(S::UnitDecl, |p| {
            p.expect(T::KwUnit, "expected `unit`");
            p.expect(T::UpperIdent, "expected uppercase unit name");
            if p.eat(T::Eq) {
                p.parse_type_expr();
            }
            p.parse_derive_opt();
        });
    }
    pub(super) fn parse_contract_decl(&mut self, node_kind: SyntaxKind) {
        self.doc_node(node_kind, |p| {
            p.bump();
            if p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(T::Colon) {
                p.bump();
                p.bump();
            } else {
                let _ = p.eat(T::Colon);
            }
            p.parse_required_expr(FULL, "expected expression in contract declaration");
        });
    }
    pub(super) fn parse_check_decl(&mut self) {
        self.doc_node(S::CheckDecl, |p| {
            p.expect(T::KwCheck, "expected `check`");
            if p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(T::LBrace) {
                p.bump();
                p.parse_block();
            } else if p.at(T::LBrace) {
                p.parse_block();
            } else {
                if p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(T::Colon) {
                    p.bump();
                    p.bump();
                } else {
                    let _ = p.eat(T::Colon);
                }
                p.parse_required_expr(
                    FULL,
                    "expected `{ ... }` or expression in `check` declaration",
                );
            }
        });
    }
}
