// @spec(SPEC-M2)
#![forbid(unsafe_code)]


//! Gift v2.4+ 真 LL(1) CST 解析器（ADR-063 / ADR-064）。
//!
//! 严格单 Token 前瞻（仅 `peek()`，零回溯、零 `peek2()`），共 42 条产生式（<= 44）：
//!  1. Program             -> Item* EOF
//!  2. Item                -> UnitDecl | PortDecl | DecideDecl | InvariantDecl | BindStmt
//!  3. UnitDecl            -> 'unit' Ident ( '(' FieldList ')' | '{' FieldList '}' )
//!  4. PortDecl            -> 'port' Ident '(' ParamList ')' RetType? WithinClause?
//!  5. DecideDecl          -> 'decide' Ident '(' ParamList ')' RetType? WithinClause? RoundClause? Block
//!  6. InvariantDecl       -> ('always' | 'keep' | 'never') Ident Block
//!  7. FieldList           -> (Field (',' Field)* ','?)?
//!  8. Field               -> Ident ':' Type
//!  9. ParamList           -> (Param (',' Param)* ','?)?
//! 10. Param               -> Ident ':' Type
//! 11. RetType             -> '->' Type
//! 12. WithinClause        -> 'within' Expr
//! 13. RoundClause         -> 'round' Ident
//! 14. Type                -> Ident TypeArgs? | '[' Type (':' Type)? ']' | '(' ')'
//! 15. TypeArgs            -> '<' Type (',' Type)* ','? '>'
//! 16. Block               -> '{' Stmt* '}'
//! 17. Stmt                -> BindStmt | CheckStmt | ForStmt | WhenStmt | MatchStmt | ExprOrTransStmt
//! 18. BindStmt            -> 'bind' Pattern (':' Type)? '=' Expr ';'?
//! 19. CheckStmt           -> 'check' Expr WithinClause? 'else' Block
//! 20. ForStmt             -> 'for' Ident 'in' Expr ByClause? WithinClause? Block
//! 21. ByClause            -> 'by' Expr
//! 22. WhenStmt            -> 'when' Expr Block ('else' (WhenStmt | Block))?
//! 23. MatchStmt           -> 'match' Expr '{' MatchArm* '}'
//! 24. MatchArm            -> Pattern '=>' (Block | Expr) ','?
//! 25. ExprOrTransStmt     -> Expr (('<-' | '+=' | '-=') Expr)? ';'?
//! 26. Pattern             -> '_' | Literal | Ident ('(' PatternFields? ')')?
//! 27. PatternFields       -> PatternField (',' PatternField)* ','?
//! 28. PatternField        -> Ident (':' Pattern)?
//! 29. Expr                -> LogicOr
//! 30. LogicOr             -> LogicAnd ('||' LogicAnd)*
//! 31. LogicAnd            -> Equality ('&&' Equality)*
//! 32. Equality            -> Comparison (('==' | '!=') Comparison)*
//! 33. Comparison          -> Range (('<' | '<=' | '>' | '>=') Range)*
//! 34. Range               -> Additive (('..' | '..=') Additive)?
//! 35. Additive            -> Multiplicative (('+' | '-') Multiplicative)*
//! 36. Multiplicative      -> Unary (('*' | '/' | '%') Unary)*
//! 37. Unary               -> ('!' | '-') Unary | Postfix
//! 38. Postfix             -> Primary ('.' Ident ('(' ArgList ')')? | '[' Expr ']')*
//! 39. Primary             -> Literal | '_' | Ident ('(' ArgList ')')? | '(' Expr ')' | BracketLit | WhenStmt | MatchStmt
//! 40. BracketLit          -> '[' (']' | ':' ']' | Expr (':' Expr MapTail | ListTail) ']')
//! 41. ArgList             -> (Arg (',' Arg)* ','?)?
//! 42. Arg                 -> Expr (':' Expr)?


use crate::v27_unified_lexer::{Span, Token, TokenKind, Visibility, visibility_of};


/// 语法产生式总数冻结常量（必须 <= 44）。
pub const GRAMMAR_PRODUCTION_COUNT: usize = 42;


/// 语法解析诊断。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstProgram {
    pub items: Vec<CstItem>,
    pub diagnostics: Vec<ParseDiagnostic>,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstItem {
    Unit(UnitDecl),
    Port(PortDecl),
    Decide(DecideDecl),
    Invariant(InvariantDecl),
    TopBind(BindStmt),
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitDecl {
    pub name: String,
    pub visibility: Visibility,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDecl {
    pub name: String,
    pub ty: CstType,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortDecl {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<ParamDecl>,
    pub ret_ty: Option<CstType>,
    pub within: Option<Expr>,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideDecl {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<ParamDecl>,
    pub ret_ty: Option<CstType>,
    pub within: Option<Expr>,
    pub round_mode: Option<String>,
    pub body: Block,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamDecl {
    pub name: String,
    pub ty: CstType,
    pub span: Span,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvariantKind {
    Always,
    Keep,
    Never,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantDecl {
    pub kind: InvariantKind,
    pub name: String,
    pub body: Block,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstType {
    Named {
        name: String,
        args: Vec<CstType>,
        span: Span,
    },
    List {
        elem: Box<CstType>,
        span: Span,
    },
    Map {
        key: Box<CstType>,
        val: Box<CstType>,
        span: Span,
    },
    Unit(Span),
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionOp {
    Assign,    // <-
    AddAssign, // +=
    SubAssign, // -=
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindStmt {
    pub pattern: Pattern,
    pub ty: Option<CstType>,
    pub value: Expr,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Bind(BindStmt),
    Check {
        cond: Expr,
        within: Option<Expr>,
        else_block: Block,
        span: Span,
    },
    For {
        var: String,
        iter: Expr,
        step: Option<Expr>,
        within: Option<Expr>,
        body: Block,
        span: Span,
    },
    When(WhenExpr),
    Match(MatchExpr),
    StateTransition {
        target: Expr,
        op: TransitionOp,
        value: Expr,
        span: Span,
    },
    Expr(Expr),
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhenExpr {
    pub cond: Box<Expr>,
    pub then_block: Block,
    pub else_branch: Option<Box<ElseBranch>>,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElseBranch {
    ElseWhen(WhenExpr),
    ElseBlock(Block),
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchExpr {
    pub scrutinee: Box<Expr>,
    pub arms: Vec<MatchArm>,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: MatchArmBody,
    pub span: Span,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchArmBody {
    Block(Block),
    Expr(Expr),
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Wildcard(Span),
    Literal(Literal, Span),
    Ident(String, Span),
    Construct {
        name: String,
        fields: Vec<PatternField>,
        span: Span,
    },
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternField {
    pub name: String,
    pub binding: Option<Pattern>,
    pub span: Span,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Neg,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Range,
    RangeInclusive,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallArg {
    Positional(Expr),
    Named {
        name: String,
        value: Expr,
        span: Span,
    },
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    Int(String),
    Float(String),
    Duration(String),
    Str(String),
    Bool(bool),
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Literal(Literal, Span),
    Wildcard(Span),
    Ident {
        name: String,
        span: Span,
    },
    Break(Span),
    Continue(Span),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    Call {
        callee: String,
        args: Vec<CallArg>,
        span: Span,
    },
    /// FE-01 括号构造语法：`Vault(k: v)`
    Construct {
        type_name: String,
        args: Vec<CallArg>,
        span: Span,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<CallArg>,
        span: Span,
    },
    FieldAccess {
        receiver: Box<Expr>,
        field: String,
        span: Span,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
    ListLit {
        elements: Vec<Expr>,
        span: Span,
    },
    /// 方括号 Map 字面量：`[k: v]` / `[:]`
    MapLit {
        entries: Vec<(Expr, Expr)>,
        span: Span,
    },
    /// `Set([...])` 集合字面量
    SetLit {
        elements: Vec<Expr>,
        span: Span,
    },
    When(WhenExpr),
    Match(MatchExpr),
}


impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Self::Literal(_, s)
            | Self::Wildcard(s)
            | Self::Ident { span: s, .. }
            | Self::Break(s)
            | Self::Continue(s)
            | Self::Unary { span: s, .. }
            | Self::Binary { span: s, .. }
            | Self::Call { span: s, .. }
            | Self::Construct { span: s, .. }
            | Self::MethodCall { span: s, .. }
            | Self::FieldAccess { span: s, .. }
            | Self::Index { span: s, .. }
            | Self::ListLit { span: s, .. }
            | Self::MapLit { span: s, .. }
            | Self::SetLit { span: s, .. } => *s,
            Self::When(w) => w.span,
            Self::Match(m) => m.span,
        }
    }
}


/// 解析 Token 流为 Gift v2.4+ CST。
pub fn parse(tokens: &[Token]) -> CstProgram {
    let mut parser = Parser::new(tokens);
    let items = parser.parse_program();
    CstProgram {
        items,
        diagnostics: parser.diagnostics,
    }
}


struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    loop_depth: u32,
    in_header_expr: bool,
    diagnostics: Vec<ParseDiagnostic>,
}


impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            loop_depth: 0,
            in_header_expr: false,
            diagnostics: Vec::new(),
        }
    }


    /// 真 LL(1) 唯一前瞻方法：仅查看当前 Token。
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("Token 流至少包含 Eof"))
    }


    fn peek_kind(&self) -> TokenKind {
        self.peek().kind
    }


    fn is_contextual(&self, kw: &str) -> bool {
        self.peek_kind() == TokenKind::Ident && self.peek().lexeme == kw
    }


    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }


    fn error(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.diagnostics.push(ParseDiagnostic {
            code,
            message: message.into(),
            span,
        });
    }


    fn expect(&mut self, kind: TokenKind, expected: &str) -> Option<Token> {
        if self.peek_kind() == kind {
            Some(self.bump())
        } else {
            let tok = self.peek().clone();
            self.error(
                "E-SYN-UNEXPECTED-TOKEN",
                format!("期望 {}，实际遇到 `{}`", expected, tok.lexeme),
                tok.span,
            );
            None
        }
    }


    fn expect_ident(&mut self, label: &str) -> Option<(String, Span)> {
        if self.peek_kind() == TokenKind::Ident {
            let tok = self.bump();
            Some((tok.lexeme, tok.span))
        } else {
            let tok = self.peek().clone();
            self.error(
                "E-SYN-EXPECTED-IDENT",
                format!("期望{}标识符，实际遇到 `{}`", label, tok.lexeme),
                tok.span,
            );
            None
        }
    }


    /// 块开头强制校验：若遇到 `:` 则直接报 `E-SYN-BLOCK-BRACE-ONLY`。
    fn reject_colon_block_if_present(&mut self) -> bool {
        if self.peek_kind() == TokenKind::Colon {
            let tok = self.bump();
            self.error(
                "E-SYN-BLOCK-BRACE-ONLY",
                "Gift v2.4+ 已移除 `:` 缩进块语法，必须使用 `{ ... }`",
                tok.span,
            );
            true
        } else {
            false
        }
    }


    fn parse_program(&mut self) -> Vec<CstItem> {
        let mut items = Vec::new();
        while self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            if let Some(item) = self.parse_item() {
                items.push(item);
            }
            if self.pos == before {
                self.bump();
            }
        }
        items
    }


    fn parse_item(&mut self) -> Option<CstItem> {
        match self.peek_kind() {
            TokenKind::KwUnit => self.parse_unit_decl().map(CstItem::Unit),
            TokenKind::KwPort => self.parse_port_decl().map(CstItem::Port),
            TokenKind::KwDecide => self.parse_decide_decl().map(CstItem::Decide),
            TokenKind::KwAlways | TokenKind::KwKeep | TokenKind::KwNever => {
                self.parse_invariant_decl().map(CstItem::Invariant)
            }
            TokenKind::KwBind => self.parse_bind_stmt().map(CstItem::TopBind),
            _ => {
                let tok = self.bump();
                self.error(
                    "E-SYN-EXPECTED-ITEM",
                    format!(
                        "顶层仅允许 unit/port/decide/always/keep/never/bind，实际遇到 `{}`",
                        tok.lexeme
                    ),
                    tok.span,
                );
                None
            }
        }
    }


    fn parse_unit_decl(&mut self) -> Option<UnitDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("unit 名称")?;
        let visibility = visibility_of(&name);
        let (fields, end_span) = match self.peek_kind() {
            TokenKind::LParen => {
                self.bump();
                let fields = self.parse_field_list(TokenKind::RParen);
                let close = self.expect(TokenKind::RParen, "`)`")?;
                (fields, close.span)
            }
            TokenKind::LBrace => {
                self.bump();
                let fields = self.parse_field_list(TokenKind::RBrace);
                let close = self.expect(TokenKind::RBrace, "`}`")?;
                (fields, close.span)
            }
            TokenKind::Colon => {
                self.reject_colon_block_if_present();
                return None;
            }
            _ => {
                let tok = self.peek().clone();
                self.error(
                    "E-SYN-UNIT-BODY",
                    "unit 声明需使用 `(...)` 或 `{ ... }` 字段列表",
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


    fn parse_field_list(&mut self, closing: TokenKind) -> Vec<FieldDecl> {
        let mut fields = Vec::new();
        while self.peek_kind() != closing && self.peek_kind() != TokenKind::Eof {
            let Some((name, start)) = self.expect_ident("字段") else {
                break;
            };
            if self.expect(TokenKind::Colon, "`:`").is_none() {
                break;
            }
            let Some(ty) = self.parse_type() else {
                break;
            };
            let span = start.merge(ty.span());
            fields.push(FieldDecl { name, ty, span });
            if self.peek_kind() == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        fields
    }


    fn parse_port_decl(&mut self) -> Option<PortDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("port 名称")?;
        let visibility = visibility_of(&name);
        self.expect(TokenKind::LParen, "`(`")?;
        let params = self.parse_param_list();
        let mut end_span = self.expect(TokenKind::RParen, "`)`")?.span;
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
            span: kw.span.merge(end_span),
        })
    }


    fn parse_decide_decl(&mut self) -> Option<DecideDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("decide 函数名")?;
        let visibility = visibility_of(&name);
        self.expect(TokenKind::LParen, "`(`")?;
        let params = self.parse_param_list();
        self.expect(TokenKind::RParen, "`)`")?;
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
            let (mode, _) = self.expect_ident("round 舍入模式")?;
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


    fn parse_invariant_decl(&mut self) -> Option<InvariantDecl> {
        let kw = self.bump();
        let kind = match kw.kind {
            TokenKind::KwAlways => InvariantKind::Always,
            TokenKind::KwKeep => InvariantKind::Keep,
            TokenKind::KwNever => InvariantKind::Never,
            _ => unreachable!(),
        };
        let (name, _) = self.expect_ident("不变式名称")?;
        if self.reject_colon_block_if_present() {
            return None;
        }
        let body = self.parse_block()?;
        let span = kw.span.merge(body.span);
        Some(InvariantDecl {
            kind,
            name,
            body,
            span,
        })
    }


    fn parse_param_list(&mut self) -> Vec<ParamDecl> {
        let mut params = Vec::new();
        while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
            let Some((name, start)) = self.expect_ident("参数") else {
                break;
            };
            if self.expect(TokenKind::Colon, "`:`").is_none() {
                break;
            }
            let Some(ty) = self.parse_type() else {
                break;
            };
            let span = start.merge(ty.span());
            params.push(ParamDecl { name, ty, span });
            if self.peek_kind() == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        params
    }


    fn parse_within_clause(&mut self) -> Option<Expr> {
        self.bump(); // consume contextual `within`
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let expr = self.parse_expr();
        self.in_header_expr = prev;
        expr
    }


    fn parse_type(&mut self) -> Option<CstType> {
        match self.peek_kind() {
            TokenKind::Ident => {
                let tok = self.bump();
                let mut end_span = tok.span;
                let mut args = Vec::new();
                if self.peek_kind() == TokenKind::Lt {
                    self.bump();
                    while self.peek_kind() != TokenKind::Gt && self.peek_kind() != TokenKind::Eof {
                        args.push(self.parse_type()?);
                        if self.peek_kind() == TokenKind::Comma {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    end_span = self.expect(TokenKind::Gt, "`>`")?.span;
                }
                Some(CstType::Named {
                    name: tok.lexeme,
                    args,
                    span: tok.span.merge(end_span),
                })
            }
            TokenKind::LBracket => {
                let open = self.bump();
                let first = self.parse_type()?;
                if self.peek_kind() == TokenKind::Colon {
                    self.bump();
                    let val = self.parse_type()?;
                    let close = self.expect(TokenKind::RBracket, "`]`")?;
                    Some(CstType::Map {
                        key: Box::new(first),
                        val: Box::new(val),
                        span: open.span.merge(close.span),
                    })
                } else {
                    let close = self.expect(TokenKind::RBracket, "`]`")?;
                    Some(CstType::List {
                        elem: Box::new(first),
                        span: open.span.merge(close.span),
                    })
                }
            }
            TokenKind::LParen => {
                let open = self.bump();
                let close = self.expect(TokenKind::RParen, "`)`")?;
                Some(CstType::Unit(open.span.merge(close.span)))
            }
            _ => {
                let tok = self.peek().clone();
                self.error(
                    "E-SYN-EXPECTED-TYPE",
                    format!("期望类型表达式，实际遇到 `{}`", tok.lexeme),
                    tok.span,
                );
                None
            }
        }
    }


    fn parse_block(&mut self) -> Option<Block> {
        let open = self.expect(TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            if let Some(stmt) = self.parse_stmt() {
                stmts.push(stmt);
            }
            if self.pos == before {
                self.bump();
            }
        }
        let close = self.expect(TokenKind::RBrace, "`}`")?;
        Some(Block {
            stmts,
            span: open.span.merge(close.span),
        })
    }


    fn parse_stmt(&mut self) -> Option<Stmt> {
        match self.peek_kind() {
            TokenKind::KwBind => self.parse_bind_stmt().map(Stmt::Bind),
            TokenKind::KwCheck => self.parse_check_stmt(),
            TokenKind::KwFor => self.parse_for_stmt(),
            TokenKind::KwWhen => self.parse_when_expr().map(Stmt::When),
            TokenKind::KwMatch => self.parse_match_expr().map(Stmt::Match),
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


    fn parse_bind_stmt(&mut self) -> Option<BindStmt> {
        let kw = self.bump();
        let pattern = self.parse_pattern()?;
        let ty = if self.peek_kind() == TokenKind::Colon {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        let mut span = kw.span.merge(value.span());
        if self.peek_kind() == TokenKind::Semicolon {
            span = span.merge(self.bump().span);
        }
        Some(BindStmt {
            pattern,
            ty,
            value,
            span,
        })
    }


    fn parse_check_stmt(&mut self) -> Option<Stmt> {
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
        self.expect(TokenKind::KwElse, "`else`")?;
        if self.reject_colon_block_if_present() {
            return None;
        }
        let else_block = self.parse_block()?;
        let span = kw.span.merge(else_block.span);
        Some(Stmt::Check {
            cond,
            within,
            else_block,
            span,
        })
    }


    fn parse_for_stmt(&mut self) -> Option<Stmt> {
        let kw = self.bump();
        let (var, _) = self.expect_ident("循环变量")?;
        if self.is_contextual("in") {
            self.bump();
        } else {
            let tok = self.peek().clone();
            self.error("E-SYN-FOR-IN", "for 循环头缺少 `in`", tok.span);
            return None;
        }
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let iter = self.parse_expr()?;
        let step = if self.is_contextual("by") {
            self.bump();
            Some(self.parse_expr()?)
        } else {
            None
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


    fn parse_when_expr(&mut self) -> Option<WhenExpr> {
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


    fn parse_match_expr(&mut self) -> Option<MatchExpr> {
        let kw = self.bump();
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let scrutinee = self.parse_expr()?;
        self.in_header_expr = prev;
        if self.reject_colon_block_if_present() {
            return None;
        }
        self.expect(TokenKind::LBrace, "`{`")?;
        let mut arms = Vec::new();
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let pattern = self.parse_pattern()?;
            let start = pattern.span();
            self.expect(TokenKind::FatArrow, "`=>`")?;
            let (body, end) = if self.peek_kind() == TokenKind::LBrace {
                let blk = self.parse_block()?;
                let end = blk.span;
                (MatchArmBody::Block(blk), end)
            } else {
                let expr = self.parse_expr()?;
                let end = expr.span();
                (MatchArmBody::Expr(expr), end)
            };
            if self.peek_kind() == TokenKind::Comma {
                self.bump();
            }
            arms.push(MatchArm {
                pattern,
                body,
                span: start.merge(end),
            });
        }
        let close = self.expect(TokenKind::RBrace, "`}`")?;
        Some(MatchExpr {
            scrutinee: Box::new(scrutinee),
            arms,
            span: kw.span.merge(close.span),
        })
    }


    fn parse_pattern(&mut self) -> Option<Pattern> {
        match self.peek_kind() {
            TokenKind::Underscore => {
                let tok = self.bump();
                Some(Pattern::Wildcard(tok.span))
            }
            TokenKind::IntLit => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Int(tok.lexeme), tok.span))
            }
            TokenKind::FloatLit => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Float(tok.lexeme), tok.span))
            }
            TokenKind::StrLit => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Str(tok.lexeme), tok.span))
            }
            TokenKind::KwTrue => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Bool(true), tok.span))
            }
            TokenKind::KwFalse => {
                let tok = self.bump();
                Some(Pattern::Literal(Literal::Bool(false), tok.span))
            }
            TokenKind::Ident => {
                let tok = self.bump();
                if self.peek_kind() == TokenKind::LParen {
                    self.bump();
                    let mut fields = Vec::new();
                    while self.peek_kind() != TokenKind::RParen
                        && self.peek_kind() != TokenKind::Eof
                    {
                        let (fname, fstart) = self.expect_ident("模式字段")?;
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
                    let close = self.expect(TokenKind::RParen, "`)`")?;
                    Some(Pattern::Construct {
                        name: tok.lexeme,
                        fields,
                        span: tok.span.merge(close.span),
                    })
                } else {
                    Some(Pattern::Ident(tok.lexeme, tok.span))
                }
            }
            _ => {
                let tok = self.peek().clone();
                self.error(
                    "E-SYN-EXPECTED-PATTERN",
                    format!("期望模式，实际遇到 `{}`", tok.lexeme),
                    tok.span,
                );
                None
            }
        }
    }


    fn parse_expr(&mut self) -> Option<Expr> {
        self.parse_logic_or()
    }


    fn parse_logic_or(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_logic_and()?;
        while self.peek_kind() == TokenKind::OrOr {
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


    fn parse_logic_and(&mut self) -> Option<Expr> {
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


    fn parse_equality(&mut self) -> Option<Expr> {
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


    fn parse_comparison(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_range()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::Lt => Some(BinaryOp::Lt),
            TokenKind::LtEq => Some(BinaryOp::Le),
            TokenKind::Gt => Some(BinaryOp::Gt),
            TokenKind::GtEq => Some(BinaryOp::Ge),
            _ => None,
        } {
            self.bump();
            let rhs = self.parse_range()?;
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


    fn parse_range(&mut self) -> Option<Expr> {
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


    fn parse_additive(&mut self) -> Option<Expr> {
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


    fn parse_multiplicative(&mut self) -> Option<Expr> {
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


    fn parse_unary(&mut self) -> Option<Expr> {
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


    fn parse_postfix(&mut self) -> Option<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::Dot => {
                    self.bump();
                    let (member, mspan) = self.expect_ident("成员")?;
                    if self.peek_kind() == TokenKind::LParen {
                        self.bump();
                        let args = self.parse_arg_list();
                        let close = self.expect(TokenKind::RParen, "`)`")?;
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
                    self.bump();
                    let index = self.parse_expr()?;
                    let close = self.expect(TokenKind::RBracket, "`]`")?;
                    let span = expr.span().merge(close.span);
                    expr = Expr::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                        span,
                    };
                }
                _ => break,
            }
        }
        Some(expr)
    }


    fn reject_trailing_closure_if_present(&mut self) {
        if !self.in_header_expr && self.peek_kind() == TokenKind::LBrace {
            let tok = self.peek().clone();
            self.error(
                "E-SYN-FORBIDDEN-TRAILING-CLOSURE",
                "Gift v2.4+ 禁止尾随闭包 `{ ... }` 语法",
                tok.span,
            );
        }
    }


    fn parse_primary(&mut self) -> Option<Expr> {
        match self.peek_kind() {
            TokenKind::IntLit => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Int(tok.lexeme), tok.span))
            }
            TokenKind::FloatLit => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Float(tok.lexeme), tok.span))
            }
            TokenKind::DurationLit => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Duration(tok.lexeme), tok.span))
            }
            TokenKind::StrLit => {
                let tok = self.bump();
                Some(Expr::Literal(Literal::Str(tok.lexeme), tok.span))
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
            TokenKind::LParen => {
                self.bump();
                let inner = self.parse_expr()?;
                self.expect(TokenKind::RParen, "`)`")?;
                Some(inner)
            }
            TokenKind::LBracket => self.parse_bracket_lit(),
            TokenKind::Ident => {
                let tok = self.bump();
                // 循环域关键字 break / continue（类型 Never）
                if tok.lexeme == "break" || tok.lexeme == "continue" {
                    if self.loop_depth == 0 {
                        self.error(
                            "E-SYN-LOOP-CTRL-OUTSIDE-LOOP",
                            format!("`{}` 仅允许在 `for` 循环体内使用", tok.lexeme),
                            tok.span,
                        );
                    }
                    return if tok.lexeme == "break" {
                        Some(Expr::Break(tok.span))
                    } else {
                        Some(Expr::Continue(tok.span))
                    };
                }


                if self.peek_kind() == TokenKind::LParen {
                    self.bump();
                    let args = self.parse_arg_list();
                    let close = self.expect(TokenKind::RParen, "`)`")?;
                    self.reject_trailing_closure_if_present();
                    let span = tok.span.merge(close.span);


                    // `Set([...])` 集合字面量
                    if tok.lexeme == "Set" && args.len() == 1 {
                        if let CallArg::Positional(Expr::ListLit { elements, .. }) = &args[0] {
                            return Some(Expr::SetLit {
                                elements: elements.clone(),
                                span,
                            });
                        }
                    }


                    // FE-01 括号构造语法：大写首字母类型名 `Vault(k: v)`
                    if tok
                        .lexeme
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                    {
                        return Some(Expr::Construct {
                            type_name: tok.lexeme,
                            args,
                            span,
                        });
                    }


                    Some(Expr::Call {
                        callee: tok.lexeme,
                        args,
                        span,
                    })
                } else {
                    self.reject_trailing_closure_if_present();
                    Some(Expr::Ident {
                        name: tok.lexeme,
                        span: tok.span,
                    })
                }
            }
            _ => {
                let tok = self.peek().clone();
                self.error(
                    "E-SYN-EXPECTED-EXPR",
                    format!("期望表达式，实际遇到 `{}`", tok.lexeme),
                    tok.span,
                );
                None
            }
        }
    }


    /// 真 LL(1) 左因子分解：`[]`、`[:]`、`[a, b]`、`[k: v]`。
    fn parse_bracket_lit(&mut self) -> Option<Expr> {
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
            let close = self.expect(TokenKind::RBracket, "`]`")?;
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
                self.expect(TokenKind::Colon, "`:`")?;
                let v = self.parse_expr()?;
                entries.push((k, v));
            }
            let close = self.expect(TokenKind::RBracket, "`]`")?;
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
            let close = self.expect(TokenKind::RBracket, "`]`")?;
            Some(Expr::ListLit {
                elements,
                span: open.span.merge(close.span),
            })
        }
    }


    /// 真 LL(1) 左因子分解参数列表：支持位置参数与命名参数 `k: v`。
    fn parse_arg_list(&mut self) -> Vec<CallArg> {
        let mut args = Vec::new();
        while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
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
                        let full = span.merge(val.span());
                        args.push(CallArg::Named {
                            name,
                            value: val,
                            span: full,
                        });
                    }
                    other => {
                        self.error(
                            "E-SYN-INVALID-NAMED-ARG",
                            "命名参数左侧必须是字段标识符",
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


impl CstType {
    pub fn span(&self) -> Span {
        match self {
            Self::Named { span, .. }
            | Self::List { span, .. }
            | Self::Map { span, .. }
            | Self::Unit(span) => *span,
        }
    }
}


impl Pattern {
    pub fn span(&self) -> Span {
        match self {
            Self::Wildcard(s)
            | Self::Literal(_, s)
            | Self::Ident(_, s)
            | Self::Construct { span: s, .. } => *s,
        }
    }
}