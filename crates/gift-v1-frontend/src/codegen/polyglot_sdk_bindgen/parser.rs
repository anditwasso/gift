//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::tokenizer::{TokenKind, token_to_text};
use super::{
    ContractField, DesignContract, DesignEventContract, FnContract, TypeContract, TypeDeclKind,
};

// ============================================================================
// Gift v1.0 Structural Parser
// ============================================================================

pub(super) struct ParsedFile {
    pub(super) types: Vec<TypeContract>,
    pub(super) designs: Vec<DesignContract>,
    pub(super) functions: Vec<FnContract>,
}

pub(super) struct Parser {
    tokens: Vec<TokenKind>,
    pos: usize,
    source_file: String,
    module_name: String,
}

impl Parser {
    pub(super) fn new(tokens: Vec<TokenKind>, source_file: &str) -> Self {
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

    pub(super) fn parse_file(&mut self) -> ParsedFile {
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

