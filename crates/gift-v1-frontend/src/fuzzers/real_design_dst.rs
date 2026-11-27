// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Real user-code `design` state-machine parser and Deterministic Simulation
//! Testing (DST) executor for Gift v1.0.
//!
//! Parses `design Name { state ...; on Event(...) when ... { ... } spec conserves ...; }`
//! blocks directly from user `.gift` source text and executes deterministic
//! multi-seed stateful simulations driven by `SplitMix64`. Every arithmetic
//! operation uses checked `i128` math, and every `spec` invariant is verified
//! after initialization and after every enabled transition.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use crate::test_dst_runner::{DstConfig, DstSuiteReport, SplitMix64, TestCaseResult};

/// Maximum number of trace entries formatted verbatim in a failure reason
/// before summarizing the prefix while retaining the tail leading to failure.
const MAX_TRACE_ENTRIES_IN_REPORT: usize = 24;

/// A state variable declaration inside a `design` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateVarDecl {
    pub name: String,
    pub ty: String,
    pub initial_value: i128,
}

/// A typed parameter on an `on <Event>(...)` transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamDecl {
    pub name: String,
    pub ty: String,
}

/// A single state-variable assignment statement in a transition body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignStmt {
    pub target: String,
    pub expr: Expr,
}

/// An `on <Event>(...) [when <guard>] { <body...> }` transition declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionDecl {
    pub name: String,
    pub params: Vec<ParamDecl>,
    pub guard: Option<Expr>,
    pub body: Vec<AssignStmt>,
}

/// A `spec [conserves] <expr>;` invariant declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecDecl {
    pub kind: String,
    pub expr: Expr,
    pub raw: String,
}

/// A parsed `design` state machine extracted from `.gift` source code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDesign {
    pub name: String,
    pub state_vars: Vec<StateVarDecl>,
    pub transitions: Vec<TransitionDecl>,
    pub specs: Vec<SpecDecl>,
}

/// Unary operators supported in `when` guards, transition updates, and `spec` invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

/// Binary operators supported in `when` guards, transition updates, and `spec` invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    And,
    Or,
}

impl BinOp {
    const fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::And => "&&",
            Self::Or => "||",
        }
    }
}

/// Expression AST for `design` guards, assignments, and `spec` invariants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Int(i128),
    Bool(bool),
    Var(String),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
}

impl Expr {
    /// Renders the expression back into a canonical, human-readable string.
    #[must_use]
    pub fn to_source_string(&self) -> String {
        match self {
            Self::Int(v) => v.to_string(),
            Self::Bool(b) => b.to_string(),
            Self::Var(name) => name.clone(),
            Self::Unary { op, expr } => match op {
                UnaryOp::Neg => format!("-{}", expr.to_source_string()),
                UnaryOp::Not => format!("!{}", expr.to_source_string()),
            },
            Self::Binary { op, lhs, rhs } => {
                format!(
                    "{} {} {}",
                    lhs.to_source_string(),
                    op.symbol(),
                    rhs.to_source_string()
                )
            }
        }
    }
}

/// Error returned when parsing a `design` block from `.gift` source text fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl ParseError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    Int(i128),
    LBrace,
    RBrace,
    LParen,
    RParen,
    Colon,
    Semi,
    Comma,
    Plus,
    Minus,
    Star,
    Slash,
    Eq,
    EqEq,
    BangEq,
    Gt,
    Ge,
    Lt,
    Le,
    AndAnd,
    OrOr,
    Bang,
    PlusEq,
    MinusEq,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
    line: usize,
}

fn tokenize(src: &str) -> Result<Vec<Token>, ParseError> {
    let chars: Vec<char> = src.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

    while i < chars.len() {
        let c = chars[i];

        if c.is_whitespace() {
            if c == '\n' {
                line += 1;
            }
            i += 1;
            continue;
        }

        // Line comment: // ...
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // Block comment: /* ... */
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            if i + 1 < chars.len() {
                i += 2;
            } else {
                i = chars.len();
            }
            continue;
        }

        // String literal: "..." (skipped so embedded text never triggers design parsing)
        if c == '"' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    if chars[i + 1] == '\n' {
                        line += 1;
                    }
                    i += 2;
                    continue;
                }
                if chars[i] == '\n' {
                    line += 1;
                }
                if chars[i] == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        // Identifiers and keywords
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            tokens.push(Token {
                kind: TokenKind::Ident(ident),
                line,
            });
            continue;
        }

        // Integer literals (allowing '_' separators and optional integer type suffix)
        if c.is_ascii_digit() {
            let mut digits = String::new();
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                if chars[i] != '_' {
                    digits.push(chars[i]);
                }
                i += 1;
            }
            // Skip optional type suffix (e.g. i64, u64, i128)
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let val = digits.parse::<i128>().map_err(|_| {
                ParseError::new(line, format!("invalid integer literal `{digits}`"))
            })?;
            tokens.push(Token {
                kind: TokenKind::Int(val),
                line,
            });
            continue;
        }

        // Two-character operators
        if i + 1 < chars.len() {
            let two = (c, chars[i + 1]);
            let matched = match two {
                ('=', '=') => Some(TokenKind::EqEq),
                ('!', '=') => Some(TokenKind::BangEq),
                ('>', '=') => Some(TokenKind::Ge),
                ('<', '=') => Some(TokenKind::Le),
                ('&', '&') => Some(TokenKind::AndAnd),
                ('|', '|') => Some(TokenKind::OrOr),
                ('+', '=') => Some(TokenKind::PlusEq),
                ('-', '=') => Some(TokenKind::MinusEq),
                _ => None,
            };
            if let Some(kind) = matched {
                tokens.push(Token { kind, line });
                i += 2;
                continue;
            }
        }

        // Single-character punctuation and operators
        let kind = match c {
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semi,
            ',' => TokenKind::Comma,
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '=' => TokenKind::Eq,
            '>' => TokenKind::Gt,
            '<' => TokenKind::Lt,
            '!' => TokenKind::Bang,
            _ => TokenKind::Other,
        };
        tokens.push(Token { kind, line });
        i += 1;
    }

    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    const fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&TokenKind> {
        self.tokens.get(self.pos).map(|t| &t.kind)
    }

    fn peek_line(&self) -> usize {
        self.tokens
            .get(self.pos)
            .map_or_else(|| self.tokens.last().map_or(1, |t| t.line), |t| t.line)
    }

    fn advance(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn eat_ident(&mut self, expected: &str) -> bool {
        let is_match = matches!(self.peek(), Some(TokenKind::Ident(s)) if s == expected);
        if is_match {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_ident(&mut self) -> Result<String, ParseError> {
        let line = self.peek_line();
        match self.advance().map(|t| &t.kind) {
            Some(TokenKind::Ident(s)) => Ok(s.clone()),
            _ => Err(ParseError::new(line, "expected identifier")),
        }
    }

    fn eat_kind(&mut self, expected: &TokenKind) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_kind(&mut self, expected: &TokenKind) -> Result<(), ParseError> {
        let line = self.peek_line();
        if self.eat_kind(expected) {
            Ok(())
        } else {
            Err(ParseError::new(
                line,
                format!("expected token `{expected:?}`"),
            ))
        }
    }

    fn parse_type_name(&mut self) -> Result<String, ParseError> {
        let mut ty = self.expect_ident()?;
        if self.eat_kind(&TokenKind::Lt) {
            ty.push('<');
            let mut depth = 1usize;
            while depth > 0 {
                let line = self.peek_line();
                let tok = self
                    .advance()
                    .ok_or_else(|| ParseError::new(line, "unterminated generic type argument"))?;
                match &tok.kind {
                    TokenKind::Lt => {
                        depth += 1;
                        ty.push('<');
                    }
                    TokenKind::Gt => {
                        depth -= 1;
                        ty.push('>');
                    }
                    TokenKind::Ident(s) => ty.push_str(s),
                    TokenKind::Comma => ty.push_str(", "),
                    _ => {}
                }
            }
        }
        Ok(ty)
    }

    fn parse_signed_int_literal(&mut self) -> Result<i128, ParseError> {
        let neg = self.eat_kind(&TokenKind::Minus);
        let line = self.peek_line();
        match self.advance().map(|t| &t.kind) {
            Some(TokenKind::Int(v)) => {
                if neg {
                    v.checked_neg()
                        .ok_or_else(|| ParseError::new(line, "integer literal overflow"))
                } else {
                    Ok(*v)
                }
            }
            _ => Err(ParseError::new(line, "expected integer literal")),
        }
    }

    fn parse_design(&mut self) -> Result<ParsedDesign, ParseError> {
        let line = self.peek_line();
        if !self.eat_ident("design") {
            return Err(ParseError::new(line, "expected `design` keyword"));
        }
        let name = self.expect_ident()?;
        self.expect_kind(&TokenKind::LBrace)?;

        let mut state_vars = Vec::new();
        let mut transitions = Vec::new();
        let mut specs = Vec::new();

        while !self.eat_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(ParseError::new(
                    self.peek_line(),
                    format!("unexpected end of input inside design `{name}`"),
                ));
            }

            if self.eat_ident("state") {
                let _ = self.eat_ident("mut");
                let var_name = self.expect_ident()?;
                self.expect_kind(&TokenKind::Colon)?;
                let ty = self.parse_type_name()?;
                let initial_value = if self.eat_kind(&TokenKind::Eq) {
                    self.parse_signed_int_literal()?
                } else {
                    0
                };
                let _ = self.eat_kind(&TokenKind::Semi);
                state_vars.push(StateVarDecl {
                    name: var_name,
                    ty,
                    initial_value,
                });
            } else if self.eat_ident("on") {
                transitions.push(self.parse_transition()?);
            } else if self.eat_ident("spec") {
                let kind = if self.eat_ident("conserves") {
                    "conserves".to_string()
                } else {
                    "invariant".to_string()
                };
                let expr = self.parse_expr()?;
                let raw = expr.to_source_string();
                let _ = self.eat_kind(&TokenKind::Semi);
                specs.push(SpecDecl { kind, expr, raw });
            } else {
                let err_line = self.peek_line();
                return Err(ParseError::new(
                    err_line,
                    format!(
                        "unexpected item inside design `{name}` (expected `state`, `on`, or `spec`)"
                    ),
                ));
            }
        }

        Ok(ParsedDesign {
            name,
            state_vars,
            transitions,
            specs,
        })
    }

    fn parse_transition(&mut self) -> Result<TransitionDecl, ParseError> {
        let name = self.expect_ident()?;
        let mut params = Vec::new();

        if self.eat_kind(&TokenKind::LParen) {
            while !self.eat_kind(&TokenKind::RParen) {
                let param_name = self.expect_ident()?;
                self.expect_kind(&TokenKind::Colon)?;
                let param_ty = self.parse_type_name()?;
                params.push(ParamDecl {
                    name: param_name,
                    ty: param_ty,
                });
                if !self.eat_kind(&TokenKind::Comma) {
                    self.expect_kind(&TokenKind::RParen)?;
                    break;
                }
            }
        }

        let guard = if self.eat_ident("when") {
            Some(self.parse_expr()?)
        } else {
            None
        };

        self.expect_kind(&TokenKind::LBrace)?;
        let mut body = Vec::new();
        while !self.eat_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(ParseError::new(
                    self.peek_line(),
                    format!("unterminated body for transition `{name}`"),
                ));
            }
            let target = self.expect_ident()?;
            let stmt = if self.eat_kind(&TokenKind::Eq) {
                let expr = self.parse_expr()?;
                AssignStmt { target, expr }
            } else if self.eat_kind(&TokenKind::PlusEq) {
                let rhs = self.parse_expr()?;
                AssignStmt {
                    target: target.clone(),
                    expr: Expr::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(Expr::Var(target)),
                        rhs: Box::new(rhs),
                    },
                }
            } else if self.eat_kind(&TokenKind::MinusEq) {
                let rhs = self.parse_expr()?;
                AssignStmt {
                    target: target.clone(),
                    expr: Expr::Binary {
                        op: BinOp::Sub,
                        lhs: Box::new(Expr::Var(target)),
                        rhs: Box::new(rhs),
                    },
                }
            } else {
                return Err(ParseError::new(
                    self.peek_line(),
                    format!("expected `=`, `+=`, or `-=` after `{target}` in transition `{name}`"),
                ));
            };
            let _ = self.eat_kind(&TokenKind::Semi);
            body.push(stmt);
        }

        Ok(TransitionDecl {
            name,
            params,
            guard,
            body,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_and()?;
        while self.eat_kind(&TokenKind::OrOr) {
            let rhs = self.parse_and()?;
            lhs = Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_cmp()?;
        while self.eat_kind(&TokenKind::AndAnd) {
            let rhs = self.parse_cmp()?;
            lhs = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_add_sub()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::EqEq) => BinOp::Eq,
                Some(TokenKind::BangEq) => BinOp::Ne,
                Some(TokenKind::Gt) => BinOp::Gt,
                Some(TokenKind::Ge) => BinOp::Ge,
                Some(TokenKind::Lt) => BinOp::Lt,
                Some(TokenKind::Le) => BinOp::Le,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_add_sub()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_add_sub(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_mul_div()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::Plus) => BinOp::Add,
                Some(TokenKind::Minus) => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_mul_div()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul_div(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::Star) => BinOp::Mul,
                Some(TokenKind::Slash) => BinOp::Div,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat_kind(&TokenKind::Minus) {
            let inner = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                expr: Box::new(inner),
            });
        }
        if self.eat_kind(&TokenKind::Bang) {
            let inner = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(inner),
            });
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let line = self.peek_line();
        match self.advance().map(|t| &t.kind) {
            Some(TokenKind::Int(v)) => Ok(Expr::Int(*v)),
            Some(TokenKind::Ident(s)) if s == "true" => Ok(Expr::Bool(true)),
            Some(TokenKind::Ident(s)) if s == "false" => Ok(Expr::Bool(false)),
            Some(TokenKind::Ident(s)) => Ok(Expr::Var(s.clone())),
            Some(TokenKind::LParen) => {
                let inner = self.parse_expr()?;
                self.expect_kind(&TokenKind::RParen)?;
                Ok(inner)
            }
            _ => Err(ParseError::new(line, "expected expression")),
        }
    }
}

/// Parses all top-level `design Name { ... }` blocks from a `.gift` source file.
///
/// Comments, string literals, and non-`design` top-level items (`module`, `use`,
/// `fn`, `struct`, etc.) are skipped cleanly.
pub fn parse_designs(src: &str) -> Result<Vec<ParsedDesign>, ParseError> {
    let tokens = tokenize(src)?;
    let mut parser = Parser::new(&tokens);
    let mut designs = Vec::new();
    let mut brace_depth = 0usize;

    while let Some(kind) = parser.peek() {
        let is_top_level_design =
            brace_depth == 0 && matches!(kind, TokenKind::Ident(ident) if ident == "design");
        if is_top_level_design {
            designs.push(parser.parse_design()?);
            continue;
        }
        match kind {
            TokenKind::LBrace => brace_depth += 1,
            TokenKind::RBrace => brace_depth = brace_depth.saturating_sub(1),
            _ => {}
        }
        parser.advance();
    }

    Ok(designs)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    Int(i128),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EvalError {
    UndefinedVar(String),
    TypeMismatch(&'static str),
    ArithmeticOverflow,
    DivisionByZero,
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndefinedVar(name) => write!(f, "undefined variable `{name}`"),
            Self::TypeMismatch(msg) => write!(f, "type mismatch: {msg}"),
            Self::ArithmeticOverflow => write!(f, "checked i128 arithmetic overflow"),
            Self::DivisionByZero => write!(f, "division by zero"),
        }
    }
}

struct EvalEnv<'a> {
    state: &'a BTreeMap<String, i128>,
    args: &'a BTreeMap<String, i128>,
    initial_state: &'a BTreeMap<String, i128>,
    initial_sum: i128,
}

fn eval_expr(expr: &Expr, env: &EvalEnv<'_>) -> Result<Value, EvalError> {
    match expr {
        Expr::Int(v) => Ok(Value::Int(*v)),
        Expr::Bool(b) => Ok(Value::Bool(*b)),
        Expr::Var(name) => {
            if name == "initial_sum" {
                return Ok(Value::Int(env.initial_sum));
            }
            if let Some(&v) = env.args.get(name) {
                return Ok(Value::Int(v));
            }
            if let Some(&v) = env.state.get(name) {
                return Ok(Value::Int(v));
            }
            if let Some(suffix) = name.strip_prefix("initial_") {
                if let Some(&v) = env.initial_state.get(suffix) {
                    return Ok(Value::Int(v));
                }
            }
            Err(EvalError::UndefinedVar(name.clone()))
        }
        Expr::Unary { op, expr } => match op {
            UnaryOp::Neg => match eval_expr(expr, env)? {
                Value::Int(v) => v
                    .checked_neg()
                    .map(Value::Int)
                    .ok_or(EvalError::ArithmeticOverflow),
                Value::Bool(_) => Err(EvalError::TypeMismatch("unary `-` requires integer")),
            },
            UnaryOp::Not => match eval_expr(expr, env)? {
                Value::Bool(b) => Ok(Value::Bool(!b)),
                Value::Int(_) => Err(EvalError::TypeMismatch("unary `!` requires bool")),
            },
        },
        Expr::Binary { op, lhs, rhs } => match op {
            BinOp::And => match eval_expr(lhs, env)? {
                Value::Bool(false) => Ok(Value::Bool(false)),
                Value::Bool(true) => match eval_expr(rhs, env)? {
                    Value::Bool(b) => Ok(Value::Bool(b)),
                    Value::Int(_) => Err(EvalError::TypeMismatch("`&&` requires bool operands")),
                },
                Value::Int(_) => Err(EvalError::TypeMismatch("`&&` requires bool operands")),
            },
            BinOp::Or => match eval_expr(lhs, env)? {
                Value::Bool(true) => Ok(Value::Bool(true)),
                Value::Bool(false) => match eval_expr(rhs, env)? {
                    Value::Bool(b) => Ok(Value::Bool(b)),
                    Value::Int(_) => Err(EvalError::TypeMismatch("`||` requires bool operands")),
                },
                Value::Int(_) => Err(EvalError::TypeMismatch("`||` requires bool operands")),
            },
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                let (Value::Int(a), Value::Int(b)) = (eval_expr(lhs, env)?, eval_expr(rhs, env)?)
                else {
                    return Err(EvalError::TypeMismatch(
                        "arithmetic operator requires integer operands",
                    ));
                };
                let res = match op {
                    BinOp::Add => a.checked_add(b).ok_or(EvalError::ArithmeticOverflow)?,
                    BinOp::Sub => a.checked_sub(b).ok_or(EvalError::ArithmeticOverflow)?,
                    BinOp::Mul => a.checked_mul(b).ok_or(EvalError::ArithmeticOverflow)?,
                    BinOp::Div => {
                        if b == 0 {
                            return Err(EvalError::DivisionByZero);
                        }
                        a.checked_div(b).ok_or(EvalError::ArithmeticOverflow)?
                    }
                    _ => {
                        return Err(EvalError::TypeMismatch(
                            "arithmetic operator requires integer operands",
                        ));
                    }
                };
                Ok(Value::Int(res))
            }
            BinOp::Eq | BinOp::Ne => {
                let lv = eval_expr(lhs, env)?;
                let rv = eval_expr(rhs, env)?;
                let eq = match (lv, rv) {
                    (Value::Int(a), Value::Int(b)) => a == b,
                    (Value::Bool(a), Value::Bool(b)) => a == b,
                    _ => {
                        return Err(EvalError::TypeMismatch(
                            "equality comparison requires matching operand types",
                        ));
                    }
                };
                Ok(Value::Bool(if *op == BinOp::Eq { eq } else { !eq }))
            }
            BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le => {
                let (Value::Int(a), Value::Int(b)) = (eval_expr(lhs, env)?, eval_expr(rhs, env)?)
                else {
                    return Err(EvalError::TypeMismatch(
                        "ordering comparison requires integer operands",
                    ));
                };
                let cmp = match op {
                    BinOp::Gt => a > b,
                    BinOp::Ge => a >= b,
                    BinOp::Lt => a < b,
                    BinOp::Le => a <= b,
                    _ => {
                        return Err(EvalError::TypeMismatch(
                            "ordering comparison requires integer operands",
                        ));
                    }
                };
                Ok(Value::Bool(cmp))
            }
        },
    }
}

fn eval_bool(expr: &Expr, env: &EvalEnv<'_>) -> Result<bool, EvalError> {
    match eval_expr(expr, env)? {
        Value::Bool(b) => Ok(b),
        Value::Int(_) => Err(EvalError::TypeMismatch("expected boolean expression")),
    }
}

fn eval_int(expr: &Expr, env: &EvalEnv<'_>) -> Result<i128, EvalError> {
    match eval_expr(expr, env)? {
        Value::Int(v) => Ok(v),
        Value::Bool(_) => Err(EvalError::TypeMismatch("expected integer expression")),
    }
}

/// Samples a deterministic, bounded `i128` argument for a transition parameter
/// using `SplitMix64`, tailored to the declared Gift type.
fn sample_bounded_arg(prng: &mut SplitMix64, ty: &str) -> i128 {
    match ty {
        "bool" => i128::from(prng.next_range(0, 1)),
        "u8" => i128::from(prng.next_range(0, 255)),
        "u16" | "u32" | "u64" | "u128" | "usize" | "Nat" | "Amount" => {
            i128::from(prng.next_range(0, 1_000))
        }
        "i8" => i128::from(prng.next_range(-32, 127)),
        _ => i128::from(prng.next_range(-50, 1_000)),
    }
}

fn format_state_snapshot(state: &BTreeMap<String, i128>) -> String {
    let mut out = String::from("{");
    for (idx, (k, v)) in state.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{k}={v}");
    }
    out.push('}');
    out
}

fn format_event_call(
    step: usize,
    name: &str,
    params: &[ParamDecl],
    args: &BTreeMap<String, i128>,
) -> String {
    let mut out = String::new();
    let _ = write!(out, "step {step}: {name}(");
    for (idx, param) in params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let val = args.get(&param.name).copied().unwrap_or(0);
        let _ = write!(out, "{}={val}", param.name);
    }
    out.push(')');
    out
}

fn format_event_trace(trace: &[String]) -> String {
    if trace.is_empty() {
        return "<initial state>".to_string();
    }
    if trace.len() <= MAX_TRACE_ENTRIES_IN_REPORT {
        return trace.join(" -> ");
    }
    let skipped = trace.len() - MAX_TRACE_ENTRIES_IN_REPORT;
    let tail = trace[skipped..].join(" -> ");
    format!("<{skipped} earlier events omitted> -> {tail}")
}

fn build_repro_cmd(design_name: &str, seed: u64, cfg: &DstConfig) -> String {
    format!(
        "gift test --dst --design {design_name} --seed {seed} --steps {} --fault-rate-bps {}",
        cfg.steps_per_seed, cfg.fault_rate_bps
    )
}

fn check_all_specs(
    design: &ParsedDesign,
    state: &BTreeMap<String, i128>,
    initial_state: &BTreeMap<String, i128>,
    initial_sum: i128,
) -> Result<(), String> {
    let empty_args = BTreeMap::new();
    let env = EvalEnv {
        state,
        args: &empty_args,
        initial_state,
        initial_sum,
    };
    for spec in &design.specs {
        match eval_bool(&spec.expr, &env) {
            Ok(true) => {}
            Ok(false) => {
                return Err(format!("spec {} `{}` violated", spec.kind, spec.raw));
            }
            Err(err) => {
                return Err(format!(
                    "spec {} `{}` evaluation error: {err}",
                    spec.kind, spec.raw
                ));
            }
        }
    }
    Ok(())
}

/// Runs a deterministic multi-seed stateful simulation over a single parsed
/// `design` state machine.
#[must_use]
pub fn run_single_design_dst(design: &ParsedDesign, cfg: &DstConfig) -> TestCaseResult {
    let mut initial_state = BTreeMap::new();
    let mut initial_sum = 0i128;
    for decl in &design.state_vars {
        initial_state.insert(decl.name.clone(), decl.initial_value);
        match initial_sum.checked_add(decl.initial_value) {
            Some(sum) => initial_sum = sum,
            None => {
                return TestCaseResult {
                    name: design.name.clone(),
                    passed: false,
                    seeds_run: 0,
                    failing_seed: Some(cfg.initial_seed),
                    failure_reason: Some(format!(
                        "design `{}` initial_sum overflowed i128",
                        design.name
                    )),
                    repro_cmd: Some(build_repro_cmd(&design.name, cfg.initial_seed, cfg)),
                };
            }
        }
    }

    for seed_idx in 0..cfg.num_seeds {
        let seed = cfg.initial_seed.wrapping_add(seed_idx as u64);
        let mut prng = SplitMix64::new(seed);
        let mut state = initial_state.clone();
        let mut trace: Vec<String> = Vec::new();

        // Verify all specs hold on the initial state.
        if let Err(violation) = check_all_specs(design, &state, &initial_state, initial_sum) {
            let reason = format!(
                "{violation} at initial state; state={}; trace=[{}]",
                format_state_snapshot(&state),
                format_event_trace(&trace)
            );
            return TestCaseResult {
                name: design.name.clone(),
                passed: false,
                seeds_run: seed_idx + 1,
                failing_seed: Some(seed),
                failure_reason: Some(reason),
                repro_cmd: Some(build_repro_cmd(&design.name, seed, cfg)),
            };
        }

        if design.transitions.is_empty() {
            continue;
        }

        for step in 0..cfg.steps_per_seed {
            let tx_idx = (prng.next_u64() % (design.transitions.len() as u64)) as usize;
            let tx = &design.transitions[tx_idx];

            let mut args = BTreeMap::new();
            for param in &tx.params {
                let val = sample_bounded_arg(&mut prng, &param.ty);
                args.insert(param.name.clone(), val);
            }

            // Evaluate `when` guard if present.
            if let Some(guard_expr) = &tx.guard {
                let env = EvalEnv {
                    state: &state,
                    args: &args,
                    initial_state: &initial_state,
                    initial_sum,
                };
                match eval_bool(guard_expr, &env) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(err) => {
                        let event_str = format_event_call(step, &tx.name, &tx.params, &args);
                        trace.push(event_str);
                        let reason = format!(
                            "guard evaluation error in `{}`: {err}; state={}; trace=[{}]",
                            tx.name,
                            format_state_snapshot(&state),
                            format_event_trace(&trace)
                        );
                        return TestCaseResult {
                            name: design.name.clone(),
                            passed: false,
                            seeds_run: seed_idx + 1,
                            failing_seed: Some(seed),
                            failure_reason: Some(reason),
                            repro_cmd: Some(build_repro_cmd(&design.name, seed, cfg)),
                        };
                    }
                }
            }

            // Apply transition body statements sequentially on a candidate state.
            let event_str = format_event_call(step, &tx.name, &tx.params, &args);
            trace.push(event_str);

            let mut next_state = state.clone();
            for stmt in &tx.body {
                if !next_state.contains_key(&stmt.target) {
                    let reason = format!(
                        "assignment to undeclared state variable `{}` in `{}`; state={}; trace=[{}]",
                        stmt.target,
                        tx.name,
                        format_state_snapshot(&next_state),
                        format_event_trace(&trace)
                    );
                    return TestCaseResult {
                        name: design.name.clone(),
                        passed: false,
                        seeds_run: seed_idx + 1,
                        failing_seed: Some(seed),
                        failure_reason: Some(reason),
                        repro_cmd: Some(build_repro_cmd(&design.name, seed, cfg)),
                    };
                }
                let env = EvalEnv {
                    state: &next_state,
                    args: &args,
                    initial_state: &initial_state,
                    initial_sum,
                };
                match eval_int(&stmt.expr, &env) {
                    Ok(new_val) => {
                        next_state.insert(stmt.target.clone(), new_val);
                    }
                    Err(err) => {
                        let reason = format!(
                            "transition `{}` arithmetic error updating `{}`: {err}; state={}; trace=[{}]",
                            tx.name,
                            stmt.target,
                            format_state_snapshot(&next_state),
                            format_event_trace(&trace)
                        );
                        return TestCaseResult {
                            name: design.name.clone(),
                            passed: false,
                            seeds_run: seed_idx + 1,
                            failing_seed: Some(seed),
                            failure_reason: Some(reason),
                            repro_cmd: Some(build_repro_cmd(&design.name, seed, cfg)),
                        };
                    }
                }
            }

            state = next_state;

            // Check every `spec` invariant after the transition.
            if let Err(violation) = check_all_specs(design, &state, &initial_state, initial_sum) {
                let reason = format!(
                    "{violation} at step {step}; state={}; trace=[{}]",
                    format_state_snapshot(&state),
                    format_event_trace(&trace)
                );
                return TestCaseResult {
                    name: design.name.clone(),
                    passed: false,
                    seeds_run: seed_idx + 1,
                    failing_seed: Some(seed),
                    failure_reason: Some(reason),
                    repro_cmd: Some(build_repro_cmd(&design.name, seed, cfg)),
                };
            }
        }
    }

    TestCaseResult {
        name: design.name.clone(),
        passed: true,
        seeds_run: cfg.num_seeds,
        failing_seed: None,
        failure_reason: None,
        repro_cmd: None,
    }
}

/// Parses all user `design` state machines from `.gift` source text and
/// executes deterministic multi-seed DST verification over each one.
#[must_use]
pub fn run_real_user_design_dst(src: &str, cfg: &DstConfig) -> DstSuiteReport {
    let designs = match parse_designs(src) {
        Ok(d) => d,
        Err(err) => {
            return DstSuiteReport::from_results(vec![TestCaseResult {
                name: "design_parse".to_string(),
                passed: false,
                seeds_run: 0,
                failing_seed: None,
                failure_reason: Some(format!("failed to parse design block: {err}")),
                repro_cmd: None,
            }]);
        }
    };

    let results: Vec<TestCaseResult> = designs
        .iter()
        .map(|design| run_single_design_dst(design, cfg))
        .collect();

    DstSuiteReport::from_results(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_VAULT_SRC: &str = r#"
        design Vault {
            state balance: i64 = 0;

            on Deposit(amt: i64) when amt > 0 {
                balance = balance + amt;
            }

            on Withdraw(amt: i64) when amt > 0 && balance >= amt {
                balance = balance - amt;
            }

            spec conserves balance >= 0;
        }
    "#;

    const LEAKY_VAULT_SRC: &str = r#"
        design LeakyVault {
            state balance: i64 = 0;

            on Deposit(amt: i64) when amt > 0 {
                balance = balance + amt;
            }

            on Withdraw(amt: i64) {
                balance = balance - amt;
            }

            spec conserves balance >= 0;
        }
    "#;

    #[test]
    fn valid_conserving_vault_passes_100_seeds() {
        let cfg = DstConfig {
            initial_seed: 100,
            num_seeds: 100,
            steps_per_seed: 200,
            fault_rate_bps: 0,
        };

        let report = run_real_user_design_dst(VALID_VAULT_SRC, &cfg);
        assert!(report.all_passed(), "expected Vault to pass: {report:?}");
        assert_eq!(report.total, 1);
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 0);

        let res = &report.results[0];
        assert_eq!(res.name, "Vault");
        assert!(res.passed);
        assert_eq!(res.seeds_run, 100);
        assert_eq!(res.failing_seed, None);
        assert_eq!(res.failure_reason, None);
        assert_eq!(res.repro_cmd, None);
    }

    #[test]
    fn leaky_vault_without_guard_is_caught_and_reproduced_deterministically() {
        let cfg = DstConfig {
            initial_seed: 1,
            num_seeds: 100,
            steps_per_seed: 200,
            fault_rate_bps: 0,
        };

        let report = run_real_user_design_dst(LEAKY_VAULT_SRC, &cfg);
        assert!(!report.all_passed());
        assert_eq!(report.total, 1);
        assert_eq!(report.passed, 0);
        assert_eq!(report.failed, 1);

        let res = &report.results[0];
        assert_eq!(res.name, "LeakyVault");
        assert!(!res.passed);
        let failing_seed = res
            .failing_seed
            .expect("expected a concrete failing seed for LeakyVault");
        let reason = res
            .failure_reason
            .as_deref()
            .expect("expected a failure reason with violating event trace");
        assert!(
            reason.contains("balance >= 0"),
            "failure reason should name violated spec: {reason}"
        );
        assert!(
            reason.contains("Withdraw("),
            "failure reason should contain violating event sequence: {reason}"
        );

        let repro_cmd = res
            .repro_cmd
            .as_deref()
            .expect("expected a repro_cmd for failing seed");
        assert!(repro_cmd.contains("LeakyVault"));
        assert!(repro_cmd.contains(&format!("--seed {failing_seed}")));

        // Exact single-seed replay must reproduce the identical failure and trace.
        let replay_cfg =
            DstConfig::single_seed(failing_seed, cfg.steps_per_seed, cfg.fault_rate_bps);
        let replay_report = run_real_user_design_dst(LEAKY_VAULT_SRC, &replay_cfg);
        assert!(!replay_report.all_passed());
        let replay_res = &replay_report.results[0];
        assert_eq!(replay_res.failing_seed, Some(failing_seed));
        assert_eq!(replay_res.failure_reason.as_deref(), Some(reason));
        assert_eq!(replay_res.repro_cmd.as_deref(), Some(repro_cmd));
    }

    #[test]
    fn multi_account_conservation_initial_sum_passes_and_buggy_mint_fails() {
        let valid_ledger = r#"
            design LedgerTransfer {
                state alice: i64 = 500;
                state bob: i64 = 500;

                on SendAtoB(amt: i64) when amt > 0 && alice >= amt {
                    alice = alice - amt;
                    bob = bob + amt;
                }

                on SendBtoA(amt: i64) when amt > 0 && bob >= amt {
                    bob = bob - amt;
                    alice = alice + amt;
                }

                spec conserves alice >= 0;
                spec conserves bob >= 0;
                spec conserves alice + bob == initial_sum;
            }
        "#;

        let cfg = DstConfig {
            initial_seed: 7,
            num_seeds: 100,
            steps_per_seed: 150,
            fault_rate_bps: 0,
        };
        let pass_report = run_real_user_design_dst(valid_ledger, &cfg);
        assert!(
            pass_report.all_passed(),
            "expected LedgerTransfer to conserve initial_sum: {pass_report:?}"
        );

        let buggy_ledger = r#"
            design InflatingLedger {
                state alice: i64 = 500;
                state bob: i64 = 500;

                on SendAtoB(amt: i64) when amt > 0 && alice >= amt {
                    alice = alice - amt;
                    bob = bob + amt + 1;
                }

                spec conserves alice + bob == initial_sum;
            }
        "#;

        let fail_report = run_real_user_design_dst(buggy_ledger, &cfg);
        assert!(!fail_report.all_passed());
        let fail_res = &fail_report.results[0];
        assert_eq!(fail_res.name, "InflatingLedger");
        let reason = fail_res
            .failure_reason
            .as_deref()
            .expect("expected conservation failure reason");
        assert!(reason.contains("alice + bob == initial_sum"));
        assert!(reason.contains("SendAtoB("));
    }

    #[test]
    fn parser_ignores_comments_strings_and_surrounding_gift_items() {
        let src = r#"
            // design CommentedOut { state x: i64; }
            /* design BlockCommented { state y: i64; } */
            module demo_vault;
            use std.math;

            fn helper() -> i64 {
                let note = "design InsideString { state z: i64; }";
                0
            }

            design BoundedCounter {
                state count: u64 = 10;

                on Inc(delta: u64) when delta > 0 {
                    count += delta;
                }

                on Dec(delta: u64) when delta > 0 && count >= delta {
                    count -= delta;
                }

                spec conserves count >= 0;
            }
        "#;

        let parsed = parse_designs(src).expect("should parse design cleanly");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "BoundedCounter");
        assert_eq!(parsed[0].state_vars.len(), 1);
        assert_eq!(parsed[0].transitions.len(), 2);
        assert_eq!(parsed[0].specs.len(), 1);

        let cfg = DstConfig {
            initial_seed: 1,
            num_seeds: 50,
            steps_per_seed: 100,
            fault_rate_bps: 0,
        };
        let report = run_real_user_design_dst(src, &cfg);
        assert!(report.all_passed());
        assert_eq!(report.total, 1);
        assert_eq!(report.results[0].name, "BoundedCounter");
    }
}
