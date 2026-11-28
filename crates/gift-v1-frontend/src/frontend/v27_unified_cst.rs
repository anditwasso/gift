// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
#![forbid(unsafe_code)]

//! Gift P-1 零重载真 LL(1) CST 解析器（对齐 ADR-072 / ADR-073，承接 ADR-063 / ADR-064）。
//!
//! 规范对齐与架构边界：
//!
//!   **P-1 22 词零重载表层（ADR-072）**：锁定 `16` 全局 + `4` 上下文（`in`/`by`/`within`/`round`）+ `2` 循环域（`break`/`continue`）
//!   的零重载正交表层（`docs/spec/ref/grammar.ebnf`），物理禁止 `;`、`@`、`/*`、`?.` 及遗留膨胀顶层声明关键字
//!   （由 `validate_p1_zero_overload_surface` 执行静态契约检查）。
//!
//!   **EB-2 混合自举三区边界（ADR-073）**：本模块归属 Zone A（`core_m0` ~60% 纯核 LL(1) 解析与语法契约判定）与
//!   Zone B（`dist_m2` ~30% 托管 CST 树构造）交界，严格零 `unsafe`、零 OS/FFI 依赖、零反向耦合 Zone C（`app_host` ~10%）。
//!
//!   **下游兼容性冻结**：保留既有 42 条运行期产生式（<= 44）及全部公开 CST 类型与 `parse` 签名，确保零破坏平滑演进。
//!
//! 严格单 Token 前瞻（仅 `peek()`，零回溯、零 `peek2()`），共 42 条产生式（<= 44）：
//!
//!   Program             -> Item* EOF
//!
//!   Item                -> UnitDecl | PortDecl | DecideDecl | InvariantDecl | BindStmt
//!
//!   UnitDecl            -> 'unit' Ident ( '(' FieldList ')' | '{' FieldList '}' )
//!
//!   PortDecl            -> 'port' Ident '(' ParamList ')' RetType? WithinClause?
//!
//!   DecideDecl          -> 'decide' Ident '(' ParamList ')' RetType? WithinClause? RoundClause? Block
//!
//!   InvariantDecl       -> ('always' | 'keep' | 'never') Ident ('by' Path)? Block ('by' Path)?
//!
//!   FieldList           -> (Field (',' Field)* ','?)?
//!
//!   Field               -> Ident ':' Type
//!
//!   ParamList           -> (Param (',' Param)* ','?)?
//!
//!   Param               -> Ident ':' Type
//!
//!   RetType             -> '->' Type
//!
//!   WithinClause        -> 'within' Expr
//!
//!   RoundClause         -> 'round' Ident
//!
//!   Type                -> Ident TypeArgs? | '[' Type (':' Type)? ']' | '(' ')'
//!
//!   TypeArgs            -> '<' Type (',' Type)* ','? '>'
//!
//!   Block               -> '{' Stmt* '}'
//!
//!   Stmt                -> BindStmt | CheckStmt | ForStmt | WhenStmt | MatchStmt | ExprOrTransStmt
//!
//!   BindStmt            -> 'bind' Pattern '=' Expr ';'?   （局部类型标注不属语言：可推导）
//!
//!   CheckStmt           -> 'check' Expr WithinClause? 'else' (Block | '.' Ident ('(' ArgList ')')?)
//!
//!   ForStmt             -> 'for' Ident 'in' Expr ByClause? WithinClause? Block
//!
//!   ByClause            -> 'by' Expr
//!
//!   WhenStmt            -> 'when' Expr Block ('else' (WhenStmt | Block))?
//!
//!   MatchStmt           -> 'match' Expr '{' MatchArm* '}'
//!
//!   MatchArm            -> Pattern '=>' (Block | Expr) ','?
//!
//!   ExprOrTransStmt     -> Expr (('<-' | '+=' | '-=') Expr)? ';'?
//!
//!   Pattern             -> '_' | Literal | '.'? Ident ('(' PatternFields? ')')?
//!
//!   PatternFields       -> (PatternField (',' PatternField)* (',' '..')? | '..') ','?
//!
//!   PatternField        -> Ident (':' Pattern)?
//!
//!   Expr                -> LogicOr
//!
//!   LogicOr             -> LogicAnd ('||' LogicAnd)*
//!
//!   LogicAnd            -> Equality ('&&' Equality)*
//!
//!   Equality            -> Comparison (('==' | '!=') Comparison)*
//!
//!   Comparison          -> Range (('<' | '<=' | '>' | '>=') Range)*
//!
//!   Range               -> Additive (('..' | '..=') Additive)?
//!
//!   Additive            -> Multiplicative (('+' | '-') Multiplicative)*
//!
//!   Multiplicative      -> Unary (('*' | '/' | '%') Unary)*
//!
//!   Unary               -> ('!' | '-') Unary | Postfix
//!
//!   Postfix             -> Primary ('.' Ident? ('(' ArgList ')')? | '[' Expr (',' Expr)* ','? ']')*
//!
//!   Primary             -> Literal | '_' | '.' Ident? ('(' ArgList ')')? | Ident ('(' ArgList ')')? | '(' Expr ')' | BracketLit | WhenStmt | MatchStmt
//!
//!   BracketLit          -> '[' (']' | ':' ']' | Expr (':' Expr MapTail | ListTail) ']')
//!
//!   ArgList             -> (Arg (',' Arg)* ','?)?
//!
//!   Arg                 -> Expr (':' Expr)?

use std::collections::{BTreeMap, BTreeSet};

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
pub struct CstTypeDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<(String, String)>,
    pub variants: Vec<String>,
    pub variant_payloads: Vec<(String, Vec<String>)>,
    pub alias_target: Option<String>,
    pub refinement: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstFnDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub params: Vec<(String, String)>,
    pub ret_type: Option<String>,
    pub effects: Vec<String>,
    pub body_src: String,
    /// ADR-074：保留已解析的函数体 CST 块，供 LSP 残缺输入联想恢复与下游直接遍历。
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstItem {
    Unit(UnitDecl),
    Port(PortDecl),
    Decide(DecideDecl),
    Invariant(InvariantDecl),
    TopBind(BindStmt),
    Type(CstTypeDecl),
    Fn(CstFnDecl),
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
    /// ADR-074：`always`/`keep`/`never ... by Path` 可选证据槽路径。
    pub proof_by: Option<String>,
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
        /// ADR-074：模式尾部是否包含 `..` 省略剩余字段（如 `Order(id, ..)`）。
        has_rest: bool,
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
    Unit {
        raw: String,
        value: String,
        unit: String,
        scale: u8,
    },
    Str(String),
    Bool(bool),
}

/// Parses a unit-suffixed integer or fixed-point decimal lexeme into `Literal::Unit`.
pub fn parse_cst_unit_literal(raw: &str) -> Literal {
    if let Ok(parsed) = crate::decimal_units_lowering::parse_unit_literal(raw) {
        let value = raw
            .strip_suffix(parsed.unit.as_str())
            .unwrap_or(raw)
            .to_string();
        Literal::Unit {
            raw: raw.to_string(),
            value,
            unit: parsed.unit,
            scale: parsed.scale,
        }
    } else {
        let split_idx = raw
            .find(|c: char| !c.is_ascii_digit() && c != '_' && c != '.' && c != '-' && c != '+')
            .unwrap_or(raw.len());
        let (val, unit) = raw.split_at(split_idx);
        let scale = val
            .split_once('.')
            .map(|(_, frac)| frac.bytes().filter(|b| b.is_ascii_digit()).count() as u8)
            .unwrap_or(0);
        Literal::Unit {
            raw: raw.to_string(),
            value: val.to_string(),
            unit: unit.to_string(),
            scale,
        }
    }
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
        /// ADR-074：多维数组索引的附加维度（如 `m[i, j]` 中的 `[j]`；一维索引为空）。
        extra_indices: Vec<Expr>,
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
    /// ADR-074 LSP 实时联想残缺输入恢复：`expr.` 后遇换行或 `}` 时保留接收者子树，不丢弃函数体。
    IncompleteMemberAccess {
        base: Box<Expr>,
        span: Span,
    },
    /// ADR-074 LSP 实时联想残缺输入恢复：`== .` / `else .` 后遇换行或 `}` 时保留前导点占位节点，不丢弃函数体。
    IncompleteLeadingDotVariant {
        span: Span,
    },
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
            | Self::SetLit { span: s, .. }
            | Self::IncompleteMemberAccess { span: s, .. }
            | Self::IncompleteLeadingDotVariant { span: s } => *s,
            Self::When(w) => w.span,
            Self::Match(m) => m.span,
        }
    }
}

/// 解析 Token 流为 Gift v2.4+ CST。
pub fn parse(tokens: &[Token]) -> CstProgram {
    let mut parser = Parser::new(tokens);
    let items = parser.parse_program();
    if parser.diagnostics.is_empty() {
        check_p1_cst_exhaustiveness_and_effects(&items, &mut parser.diagnostics);
    }
    CstProgram {
        items,
        diagnostics: parser.diagnostics,
    }
}

/// 最大递归解析深度上限，防止恶意深层嵌套触发栈溢出 DoS。
pub const MAX_PARSE_DEPTH: usize = 128;

/// 空 Token 切片时的安全兜底 EOF Token，彻底消除 `peek()` panic。
static SYNTHETIC_EOF_TOKEN: Token = Token {
    kind: TokenKind::Eof,
    lexeme: String::new(),
    span: Span::new(0, 0, 1, 1),
};

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
    loop_depth: u32,
    in_header_expr: bool,
    diagnostics: Vec<ParseDiagnostic>,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
            loop_depth: 0,
            in_header_expr: false,
            diagnostics: Vec::new(),
        }
    }

    fn enter_depth(&mut self) -> bool {
        if self.depth >= MAX_PARSE_DEPTH {
            let span = self.peek().span;
            self.error(
                "E-SYN-MAX-DEPTH",
                format!("语法嵌套深度超过上限 {}", MAX_PARSE_DEPTH),
                span,
            );
            return false;
        }
        self.depth += 1;
        true
    }

    fn exit_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// 真 LL(1) 唯一前瞻方法：仅查看当前 Token（空切片时返回合成 EOF）。
    fn peek(&self) -> &'a Token {
        self.tokens
            .get(self.pos)
            .or_else(|| self.tokens.last())
            .unwrap_or(&SYNTHETIC_EOF_TOKEN)
    }

    fn peek_kind(&self) -> TokenKind {
        self.peek().kind
    }

    fn prev_line(&self) -> u32 {
        self.pos
            .checked_sub(1)
            .and_then(|idx| self.tokens.get(idx))
            .map_or(0, |t| t.span.line)
    }

    fn is_contextual(&self, kw: &str) -> bool {
        self.peek_kind() == TokenKind::Ident && self.peek().lexeme == kw
    }

    fn bump(&mut self) -> &'a Token {
        let tok = self.peek();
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

    fn expect_token(&mut self, kind: TokenKind, expected: &str) -> Option<&'a Token> {
        if self.peek_kind() == kind {
            Some(self.bump())
        } else {
            let tok = self.peek();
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
            Some((tok.lexeme.clone(), tok.span))
        } else {
            let tok = self.peek();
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
        let mut items = Vec::with_capacity(self.tokens.len() / 16 + 1);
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

    fn is_top_level_item_start(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::KwType
                | TokenKind::KwFn
                | TokenKind::KwUnit
                | TokenKind::KwPort
                | TokenKind::KwDecide
                | TokenKind::KwAlways
                | TokenKind::KwKeep
                | TokenKind::KwNever
                | TokenKind::KwBind
                | TokenKind::Eof
        )
    }

    fn parse_angle_type_params(&mut self) -> Vec<String> {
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

    fn parse_variant_payload_types(&mut self) -> (Vec<String>, Span) {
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

    fn parse_item(&mut self) -> Option<CstItem> {
        match self.peek_kind() {
            TokenKind::KwType => self.parse_p1_type_decl().map(CstItem::Type),
            TokenKind::KwFn => self.parse_p1_fn_decl().map(CstItem::Fn),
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
                        "顶层仅允许 type/fn/unit/port/decide/always/keep/never/bind，实际遇到 `{}`",
                        tok.lexeme
                    ),
                    tok.span,
                );
                None
            }
        }
    }

    /// 解析 P-1 `type` 声明：记录 `type Foo { a: Int }` / `type Foo(a: Int)`、
    /// 枚举 `type E = A | B`、别名 `type Alias = Int` 与精化 `type Pos = Int when it > 0`。
    fn parse_p1_type_decl(&mut self) -> Option<CstTypeDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("type 名称")?;
        let type_params = self.parse_angle_type_params();

        match self.peek_kind() {
            TokenKind::LBrace => {
                let mut fields = Vec::new();
                let mut variants = Vec::new();
                let close_span = self.parse_type_body_members(&mut fields, &mut variants)?;
                let mut seen_fields: BTreeSet<String> = BTreeSet::new();
                for (fname, _) in &fields {
                    if !seen_fields.insert(fname.clone()) {
                        self.error(
                            "E-SYN-DUP-FIELD",
                            format!("类型 `{name}` 中重复声明字段 `{fname}`"),
                            kw.span.merge(close_span),
                        );
                    }
                }
                Some(CstTypeDecl {
                    name,
                    type_params,
                    fields,
                    variants,
                    variant_payloads: Vec::new(),
                    alias_target: None,
                    refinement: None,
                    span: kw.span.merge(close_span),
                })
            }
            TokenKind::LParen => {
                self.bump();
                let mut fields = Vec::new();
                let mut seen_fields: BTreeSet<String> = BTreeSet::new();
                while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
                    let before = self.pos;
                    let Some((fname, fspan)) = self.expect_ident("字段") else {
                        break;
                    };
                    if !seen_fields.insert(fname.clone()) {
                        self.error(
                            "E-SYN-DUP-FIELD",
                            format!("类型 `{name}` 中重复声明字段 `{fname}`"),
                            fspan,
                        );
                    }
                    if self.expect_token(TokenKind::Colon, "`:`").is_none() {
                        break;
                    }
                    let Some(ty) = self.parse_type() else {
                        break;
                    };
                    if self.peek_kind() == TokenKind::Eq {
                        self.bump();
                        if self.parse_expr().is_none() {
                            break;
                        }
                    }
                    fields.push((fname, format_cst_type(&ty)));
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
                    end_span = self.parse_type_body_members(&mut fields, &mut ignored_variants)?;
                }
                Some(CstTypeDecl {
                    name,
                    type_params,
                    fields,
                    variants: Vec::new(),
                    variant_payloads: Vec::new(),
                    alias_target: None,
                    refinement: None,
                    span: kw.span.merge(end_span),
                })
            }
            TokenKind::Eq => {
                self.bump();
                // 前导 `|` 的和类型枚举：`type E = | A | B`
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
                        variants,
                        variant_payloads,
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
                        variants: Vec::new(),
                        variant_payloads: Vec::new(),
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
                        variants,
                        variant_payloads,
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
                        variants: Vec::new(),
                        variant_payloads: Vec::new(),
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
                    "E-SYN-TYPE-BODY",
                    "type 声明需使用 `{ ... }`、`(...)` 或 `= ...` 定义体",
                    tok.span,
                );
                None
            }
        }
    }

    /// 解析 `type Name { ... }` 或 `type Name(...) { ... }` 中的字段（含可选 `= 默认值`）、
    /// 实体级不变式（`always`/`keep`/`never`）与方法（`fn`）。
    fn parse_type_body_members(
        &mut self,
        fields: &mut Vec<(String, String)>,
        variants: &mut Vec<String>,
    ) -> Option<Span> {
        self.bump(); // `{`
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            match self.peek_kind() {
                TokenKind::KwAlways | TokenKind::KwKeep | TokenKind::KwNever => {
                    self.parse_inline_invariant_clause();
                }
                TokenKind::KwFn => {
                    let _ = self.parse_p1_fn_decl();
                }
                TokenKind::Comma | TokenKind::Semicolon => {
                    self.bump();
                }
                _ => {
                    let Some((fname, _)) = self.expect_ident("字段") else {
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
                    if self.expect_token(TokenKind::Colon, "`:`").is_none() {
                        break;
                    }
                    let Some(ty) = self.parse_type() else {
                        break;
                    };
                    if self.peek_kind() == TokenKind::Eq {
                        self.bump();
                        if self.parse_expr().is_none() {
                            break;
                        }
                    }
                    fields.push((fname, format_cst_type(&ty)));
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

    /// 解析 `unit { ... }` / `type { ... }` / `port { ... }` 块内联不变式子句（`always`/`keep`/`never`）。
    fn parse_inline_invariant_clause(&mut self) {
        self.bump();
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let _ = self.parse_expr();
        self.in_header_expr = prev;
        if self.is_contextual("by") {
            self.bump();
            let _ = self.parse_dotted_path("证据路径");
        }
        if self.peek_kind() == TokenKind::LBrace {
            let _ = self.parse_block();
        }
        if self.is_contextual("by") {
            self.bump();
            let _ = self.parse_dotted_path("证据路径");
        }
        if self.peek_kind() == TokenKind::Semicolon {
            self.bump();
        }
    }

    /// 解析 P-1 `fn` 声明：`fn f(x: Int) -> Int ! Db { ... }`。
    fn parse_p1_fn_decl(&mut self) -> Option<CstFnDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("fn 函数名")?;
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
            while let Some((mut eff, _)) = self.expect_ident("效应名称") {
                while self.peek_kind() == TokenKind::Dot {
                    self.bump();
                    if let Some((seg, _)) = self.expect_ident("效应路径段") {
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
            let _ = self.expect_ident("round 舍入模式")?;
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

    fn parse_unit_decl(&mut self) -> Option<UnitDecl> {
        let kw = self.bump();
        let (name, name_span) = self.expect_ident("unit 名称")?;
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
                    "E-SYN-UNIT-BODY",
                    "unit 声明需使用 `(...)`、`{ ... }`、`= <量纲>` 或独立量纲名",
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
            let Some((name, start)) = self.expect_ident("字段") else {
                break;
            };
            if !seen_fields.insert(name.clone()) {
                self.error(
                    "E-SYN-DUP-FIELD",
                    format!("重复声明字段 `{name}`"),
                    start,
                );
            }
            if self.expect_token(TokenKind::Colon, "`:`").is_none() {
                break;
            }
            let Some(ty) = self.parse_type() else {
                break;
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

    fn parse_port_body_members(&mut self) -> Option<Span> {
        self.bump(); // `{`
        while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            match self.peek_kind() {
                TokenKind::KwFn => {
                    self.bump();
                    if self.expect_ident("port 方法名").is_none() {
                        break;
                    }
                    let _ = self.parse_angle_type_params();
                    if self.expect_token(TokenKind::LParen, "`(`").is_none() {
                        break;
                    }
                    let _ = self.parse_param_list();
                    if self.expect_token(TokenKind::RParen, "`)`").is_none() {
                        break;
                    }
                    if self.peek_kind() == TokenKind::Arrow {
                        self.bump();
                        if self.parse_type().is_none() {
                            break;
                        }
                    }
                    if self.peek_kind() == TokenKind::Bang {
                        self.bump();
                        loop {
                            if self.expect_ident("效应名称").is_none() {
                                break;
                            }
                            while self.peek_kind() == TokenKind::Dot {
                                self.bump();
                                if self.expect_ident("效应路径段").is_none() {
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
                    if self.is_contextual("within") && self.parse_within_clause().is_none() {
                        break;
                    }
                    if self.is_contextual("round") {
                        self.bump();
                        if self.expect_ident("round 舍入模式").is_none() {
                            break;
                        }
                    }
                    if self.peek_kind() == TokenKind::LBrace {
                        let _ = self.parse_block();
                    }
                    if self.peek_kind() == TokenKind::Semicolon {
                        self.bump();
                    }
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
                        "E-SYN-UNEXPECTED-TOKEN",
                        format!("port 块内期望 `fn` 成员声明，实际遇到 `{}`", tok.lexeme),
                        tok.span,
                    );
                }
            }
            if self.pos == before {
                self.bump();
            }
        }
        let close = self.expect_token(TokenKind::RBrace, "`}`")?;
        Some(close.span)
    }

    fn parse_port_decl(&mut self) -> Option<PortDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("port 名称")?;
        let visibility = visibility_of(&name);
        if self.peek_kind() == TokenKind::LBrace {
            let close_span = self.parse_port_body_members()?;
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
            span: kw.span.merge(end_span),
        })
    }

    fn parse_decide_decl(&mut self) -> Option<DecideDecl> {
        let kw = self.bump();
        let (name, _) = self.expect_ident("decide 函数名")?;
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

    fn parse_dotted_path(&mut self, label: &str) -> Option<(String, Span)> {
        let (mut path, start_span) = self.expect_ident(label)?;
        let mut end_span = start_span;
        while self.peek_kind() == TokenKind::Dot {
            self.bump();
            let (seg, seg_span) = self.expect_ident("路径段")?;
            path.push('.');
            path.push_str(&seg);
            end_span = seg_span;
        }
        Some((path, start_span.merge(end_span)))
    }

    fn parse_invariant_decl(&mut self) -> Option<InvariantDecl> {
        let kw = self.bump();
        let kind = match kw.kind {
            TokenKind::KwAlways => InvariantKind::Always,
            TokenKind::KwKeep => InvariantKind::Keep,
            TokenKind::KwNever => InvariantKind::Never,
            _ => {
                self.error(
                    "E-SYN-UNEXPECTED-TOKEN",
                    format!(
                        "期望不变式关键字 `always`/`keep`/`never`，实际遇到 `{}`",
                        kw.lexeme
                    ),
                    kw.span,
                );
                return None;
            }
        };
        let (name, _) = self.expect_ident("不变式名称")?;
        let mut proof_by = if self.is_contextual("by") {
            self.bump();
            let (path, _) = self.parse_dotted_path("证据路径")?;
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
            let (path, path_span) = self.parse_dotted_path("证据路径")?;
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

    fn parse_param_list(&mut self) -> Vec<ParamDecl> {
        let mut params = Vec::with_capacity(if self.peek_kind() == TokenKind::RParen {
            0
        } else {
            4
        });
        while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
            let Some((name, start)) = self.expect_ident("参数") else {
                break;
            };
            if self.expect_token(TokenKind::Colon, "`:`").is_none() {
                break;
            }
            let Some(ty) = self.parse_type() else {
                break;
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

    fn parse_within_clause(&mut self) -> Option<Expr> {
        self.bump(); // consume contextual `within`
        let prev = self.in_header_expr;
        self.in_header_expr = true;
        let expr = self.parse_expr();
        self.in_header_expr = prev;
        expr
    }

    fn parse_type(&mut self) -> Option<CstType> {
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_type_inner();
        self.exit_depth();
        res
    }

    fn parse_type_inner(&mut self) -> Option<CstType> {
        let mut ty = match self.peek_kind() {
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
                    end_span = self.expect_token(TokenKind::Gt, "`>`")?.span;
                }
                CstType::Named {
                    name: tok.lexeme.clone(),
                    args,
                    span: tok.span.merge(end_span),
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
                    "E-SYN-EXPECTED-TYPE",
                    format!("期望类型表达式，实际遇到 `{}`", tok.lexeme),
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

    fn parse_block(&mut self) -> Option<Block> {
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_block_inner();
        self.exit_depth();
        res
    }

    fn parse_block_inner(&mut self) -> Option<Block> {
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

    fn parse_loop_ctrl_expr(&mut self) -> Option<Expr> {
        let tok = self.bump();
        if self.loop_depth == 0 {
            self.error(
                "E-SYN-LOOP-CTRL-OUTSIDE-LOOP",
                format!("`{}` 仅允许在 `for` 循环体内使用", tok.lexeme),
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

    fn parse_stmt(&mut self) -> Option<Stmt> {
        match self.peek_kind() {
            TokenKind::KwBind => self.parse_bind_stmt().map(Stmt::Bind),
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

    fn parse_bind_stmt(&mut self) -> Option<BindStmt> {
        let kw = self.bump();
        let pattern = self.parse_pattern()?;
        // 局部类型标注已被删除：`bind` 的类型 100% 由右侧表达式决定。
        // 若此处见到 `:`，交给 `expect_token('=')` 产生明确的语法诊断，而不是静默忽略。
        // 支持模块导入形式 `bind std.core` / `bind std.core.math`（`parse_pattern` 已将前两段解析为 `Pattern::Construct`）
        if self.peek_kind() != TokenKind::Eq
            && let Pattern::Construct {
                ref name,
                ref fields,
                has_rest: false,
                span: pat_span,
            } = pattern
            && fields.is_empty()
            && name.contains('.')
        {
            let mut full = name.clone();
            let mut end_span = pat_span;
            while self.peek_kind() == TokenKind::Dot {
                self.bump();
                let (seg, seg_span) = self.expect_ident("模块路径段")?;
                full.push('.');
                full.push_str(&seg);
                end_span = seg_span;
            }
            let span = kw.span.merge(end_span);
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
        let else_block = if self.peek_kind() == TokenKind::KwElse {
            self.bump();
            if self.reject_colon_block_if_present() {
                return None;
            }
            // ADR-074: `check cond else .Variant(...)` 单变体早退语法（含 LSP `else .` 残缺输入恢复）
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

    fn parse_for_stmt(&mut self) -> Option<Stmt> {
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
                        let (name, _) = self.expect_ident("循环模式变量")?;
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
                let (v, _) = self.expect_ident("循环变量")?;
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
                self.error("E-SYN-FOR-IN", "for 循环头缺少 `in`", tok.span);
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

    fn parse_pattern(&mut self) -> Option<Pattern> {
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_pattern_inner();
        self.exit_depth();
        res
    }

    fn parse_pattern_inner(&mut self) -> Option<Pattern> {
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
                let (vname, vspan) = self.expect_ident("前导点变体模式")?;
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
                    let (vname, vspan) = self.expect_ident("变体模式")?;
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
                    "E-SYN-EXPECTED-PATTERN",
                    format!("期望模式，实际遇到 `{}`", tok.lexeme),
                    tok.span,
                );
                None
            }
        }
    }

    /// 解析构造模式字段列表，支持 ADR-074 尾部 `..` 字段省略语法（如 `Order(id, ..)`）。
    fn parse_pattern_construct_fields(&mut self, name: String, name_span: Span) -> Option<Pattern> {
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
                        "E-SYN-PATTERN-REST-NOT-TRAILING",
                        "模式省略符 `..` 必须位于字段列表尾部",
                        rest_tok.span,
                    );
                }
                break;
            }
            let (fname, fstart) = if self.peek_kind() == TokenKind::Underscore {
                let tok = self.bump();
                ("_".to_string(), tok.span)
            } else {
                self.expect_ident("模式字段")?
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

    fn parse_expr(&mut self) -> Option<Expr> {
        if !self.enter_depth() {
            return None;
        }
        let mut lhs = self.parse_logic_or();
        while let Some(cur) = lhs {
            if self.peek_kind() == TokenKind::Pipe
                && self.tokens.get(self.pos + 1).map(|t| t.kind) == Some(TokenKind::Gt)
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
                "E-SYN-CHAINED-COMPARISON",
                format!(
                    "不允许链式比较运算符 `{}`，请使用 `&&` 显式连接（ADR-074 G-FIX-2）",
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
        if !self.enter_depth() {
            return None;
        }
        let res = self.parse_unary_inner();
        self.exit_depth();
        res
    }

    fn parse_unary_inner(&mut self) -> Option<Expr> {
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

    /// 判断 `.` 后是否已遇到换行或块/分隔边界，触发 LSP 实时联想残缺输入恢复。
    fn is_incomplete_dot_boundary(&self, dot_span: Span) -> bool {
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

    /// 解析 ADR-074 前导点变体表达式 `.Variant` / `.Variant(...)`，
    /// 并在 `== .` / `else .` 后遇换行或 `}` 时恢复为 `IncompleteLeadingDotVariant`。
    fn parse_leading_dot_variant(&mut self) -> Option<Expr> {
        let dot_tok = self.bump();
        if self.is_incomplete_dot_boundary(dot_tok.span) {
            self.error(
                "E-SYN-INCOMPLETE-LEADING-DOT-VARIANT",
                "前导点变体 `.` 后缺少变体标识符（已触发 LSP 残缺输入恢复）",
                dot_tok.span,
            );
            return Some(Expr::IncompleteLeadingDotVariant { span: dot_tok.span });
        }
        let (variant, vspan) = self.expect_ident("前导点变体")?;
        let mut type_name = String::with_capacity(1 + variant.len());
        type_name.push('.');
        type_name.push_str(&variant);
        if self.peek_kind() == TokenKind::LParen {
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

    fn parse_postfix(&mut self) -> Option<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::Dot => {
                    if self.peek().span.line > self.prev_line() {
                        break;
                    }
                    let dot_tok = self.bump();
                    if self.is_incomplete_dot_boundary(dot_tok.span) {
                        let span = expr.span().merge(dot_tok.span);
                        self.error(
                            "E-SYN-INCOMPLETE-MEMBER-ACCESS",
                            "成员访问 `.` 后缺少成员标识符（已触发 LSP 残缺输入恢复）",
                            dot_tok.span,
                        );
                        expr = Expr::IncompleteMemberAccess {
                            base: Box::new(expr),
                            span,
                        };
                        break;
                    }
                    let (member, mspan) = self.expect_ident("成员")?;
                    if self.peek_kind() == TokenKind::LParen {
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
                    self.bump();
                }
                _ => break,
            }
        }
        Some(expr)
    }

    fn reject_trailing_closure_if_present(&mut self) {
        if !self.in_header_expr && self.peek_kind() == TokenKind::LBrace {
            let tok = self.peek();
            self.error(
                "E-SYN-TRAILING-CLOSURE-FORBIDDEN",
                "Gift P-1 禁止尾随闭包 `{ ... }` 语法",
                tok.span,
            );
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
                Some(Expr::Literal(
                    parse_cst_unit_literal(&tok.lexeme),
                    tok.span,
                ))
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
            TokenKind::KwDecide => {
                let tok = self.bump();
                if self.peek_kind() == TokenKind::LParen {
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
                // 上下文关键字 `within <budget> { ... }` 预算块表达式（支持后缀 `?` 等操作）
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
                    let mut args = self.parse_arg_list();
                    let close = self.expect_token(TokenKind::RParen, "`)`")?;
                    self.reject_trailing_closure_if_present();
                    let span = tok.span.merge(close.span);

                    // `Set([...])` 集合字面量
                    if tok.lexeme == "Set"
                        && args.len() == 1
                        && matches!(&args[0], CallArg::Positional(Expr::ListLit { .. }))
                        && let Some(CallArg::Positional(Expr::ListLit { elements, .. })) =
                            args.pop()
                    {
                        return Some(Expr::SetLit { elements, span });
                    }

                    // FE-01 括号构造语法：大写首字母类型名 `Vault(k: v)`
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

    /// 真 LL(1) 左因子分解参数列表：支持位置参数、命名参数 `k: v` 与记录展开更新 `..base`。
    fn parse_arg_list(&mut self) -> Vec<CallArg> {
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
                                "E-SYN-DUP-FIELD",
                                format!("重复的具名字段实参 `{name}`"),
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

/// P-1 CST 静态检查上下文：校验和类型 `match` 穷尽性与纯函数效应边界。
struct P1CstStaticContext<'a> {
    enum_variants: BTreeMap<&'a str, BTreeSet<&'a str>>,
    record_fields: BTreeMap<(&'a str, &'a str), &'a str>,
    declared_ports: BTreeSet<&'a str>,
    fn_effects: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

fn check_p1_cst_exhaustiveness_and_effects(
    items: &[CstItem],
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    let mut ctx = P1CstStaticContext {
        enum_variants: BTreeMap::new(),
        record_fields: BTreeMap::new(),
        declared_ports: BTreeSet::new(),
        fn_effects: BTreeMap::new(),
    };

    for item in items {
        match item {
            CstItem::Type(t) => {
                if !t.variants.is_empty() {
                    let set: BTreeSet<&str> = t.variants.iter().map(String::as_str).collect();
                    ctx.enum_variants.insert(t.name.as_str(), set);
                }
                for (fname, fty) in &t.fields {
                    ctx.record_fields
                        .insert((t.name.as_str(), fname.as_str()), fty.as_str());
                }
            }
            CstItem::Port(p) => {
                ctx.declared_ports.insert(p.name.as_str());
            }
            CstItem::Fn(f) => {
                if !f.effects.is_empty() {
                    let effs: BTreeSet<&str> = f.effects.iter().map(String::as_str).collect();
                    ctx.fn_effects.insert(f.name.as_str(), effs);
                }
            }
            CstItem::Unit(_) | CstItem::Decide(_) | CstItem::Invariant(_) | CstItem::TopBind(_) => {
            }
        }
    }

    if ctx.enum_variants.is_empty() && ctx.declared_ports.is_empty() && ctx.fn_effects.is_empty() {
        return;
    }

    for item in items {
        if let CstItem::Fn(f) = item {
            let mut var_types: BTreeMap<String, String> = BTreeMap::new();
            for (pname, pty) in &f.params {
                var_types.insert(pname.clone(), pty.clone());
            }
            let allowed_effects: BTreeSet<&str> = f.effects.iter().map(String::as_str).collect();
            check_p1_block_static(
                &f.name,
                &f.body,
                &var_types,
                &allowed_effects,
                &ctx,
                diagnostics,
            );
        }
    }
}

fn effect_is_allowed(allowed: &BTreeSet<&str>, required: &str) -> bool {
    if allowed.contains(required) {
        return true;
    }
    let req_root = required.split('.').next().unwrap_or(required);
    allowed.iter().any(|eff| {
        let eff_root = eff.split('.').next().unwrap_or(eff);
        eff_root == req_root
    })
}

fn check_p1_block_static(
    fn_name: &str,
    block: &Block,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Bind(b) => {
                check_p1_expr_static(
                    fn_name,
                    &b.value,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
            }
            Stmt::Check {
                cond,
                within,
                else_block,
                ..
            } => {
                check_p1_expr_static(fn_name, cond, var_types, allowed_effects, ctx, diagnostics);
                if let Some(w) = within {
                    check_p1_expr_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
                }
                check_p1_block_static(
                    fn_name,
                    else_block,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
            }
            Stmt::For {
                iter,
                step,
                within,
                body,
                ..
            } => {
                check_p1_expr_static(fn_name, iter, var_types, allowed_effects, ctx, diagnostics);
                if let Some(s) = step {
                    check_p1_expr_static(fn_name, s, var_types, allowed_effects, ctx, diagnostics);
                }
                if let Some(w) = within {
                    check_p1_expr_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
                }
                check_p1_block_static(fn_name, body, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::When(w) => {
                check_p1_when_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::Match(m) => {
                check_p1_match_static(fn_name, m, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::StateTransition { target, value, .. } => {
                check_p1_expr_static(
                    fn_name,
                    target,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
                check_p1_expr_static(fn_name, value, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::Expr(e) => {
                check_p1_expr_static(fn_name, e, var_types, allowed_effects, ctx, diagnostics);
            }
        }
    }
}

fn check_p1_when_static(
    fn_name: &str,
    w: &WhenExpr,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    check_p1_expr_static(
        fn_name,
        &w.cond,
        var_types,
        allowed_effects,
        ctx,
        diagnostics,
    );
    check_p1_block_static(
        fn_name,
        &w.then_block,
        var_types,
        allowed_effects,
        ctx,
        diagnostics,
    );
    if let Some(branch) = &w.else_branch {
        match branch.as_ref() {
            ElseBranch::ElseBlock(b) => {
                check_p1_block_static(fn_name, b, var_types, allowed_effects, ctx, diagnostics);
            }
            ElseBranch::ElseWhen(nested) => {
                check_p1_when_static(
                    fn_name,
                    nested,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
            }
        }
    }
}

fn resolve_scrutinee_enum<'a>(
    scrutinee: &Expr,
    var_types: &BTreeMap<String, String>,
    ctx: &P1CstStaticContext<'a>,
) -> Option<&'a str> {
    match scrutinee {
        Expr::Ident { name, .. } => {
            let ty = var_types.get(name)?;
            ctx.enum_variants
                .get_key_value(ty.as_str())
                .map(|(k, _)| *k)
        }
        Expr::FieldAccess {
            receiver, field, ..
        } => {
            if let Expr::Ident { name, .. } = receiver.as_ref() {
                let rec_ty = var_types.get(name)?;
                let field_ty = ctx.record_fields.get(&(rec_ty.as_str(), field.as_str()))?;
                ctx.enum_variants.get_key_value(*field_ty).map(|(k, _)| *k)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn check_p1_match_static(
    fn_name: &str,
    m: &MatchExpr,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    check_p1_expr_static(
        fn_name,
        &m.scrutinee,
        var_types,
        allowed_effects,
        ctx,
        diagnostics,
    );

    let has_catch_all = m.arms.iter().any(|arm| match &arm.pattern {
        Pattern::Wildcard(_) => true,
        Pattern::Ident(name, _) => {
            !name.starts_with('.') && name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        }
        Pattern::Literal(_, _) | Pattern::Construct { .. } => false,
    });

    if !has_catch_all
        && let Some(enum_name) = resolve_scrutinee_enum(&m.scrutinee, var_types, ctx)
        && let Some(expected_variants) = ctx.enum_variants.get(enum_name)
    {
        let mut covered: BTreeSet<&str> = BTreeSet::new();
        for arm in &m.arms {
            match &arm.pattern {
                Pattern::Construct { name, .. } => {
                    let v = name.rsplit('.').next().unwrap_or(name.as_str());
                    covered.insert(v);
                }
                Pattern::Ident(name, _) => {
                    let v = name.rsplit('.').next().unwrap_or(name.as_str());
                    covered.insert(v);
                }
                Pattern::Wildcard(_) | Pattern::Literal(_, _) => {}
            }
        }
        let missing: Vec<&str> = expected_variants.difference(&covered).copied().collect();
        if !missing.is_empty() {
            diagnostics.push(ParseDiagnostic {
                code: "E-TYP-NON-EXHAUSTIVE-MATCH",
                message: format!(
                    "函数 `{fn_name}` 中对 `{enum_name}` 的 `match` 非穷尽，缺少变体 {}",
                    missing.join(", ")
                ),
                span: m.span,
            });
        }
    }

    for arm in &m.arms {
        match &arm.body {
            MatchArmBody::Block(b) => {
                check_p1_block_static(fn_name, b, var_types, allowed_effects, ctx, diagnostics);
            }
            MatchArmBody::Expr(e) => {
                check_p1_expr_static(fn_name, e, var_types, allowed_effects, ctx, diagnostics);
            }
        }
    }
}

fn check_p1_call_args_static(
    fn_name: &str,
    args: &[CallArg],
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    for arg in args {
        match arg {
            CallArg::Positional(e) => {
                check_p1_expr_static(fn_name, e, var_types, allowed_effects, ctx, diagnostics);
            }
            CallArg::Named { value, .. } => {
                check_p1_expr_static(fn_name, value, var_types, allowed_effects, ctx, diagnostics);
            }
        }
    }
}

fn check_p1_expr_static(
    fn_name: &str,
    expr: &Expr,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    match expr {
        Expr::Literal(_, _)
        | Expr::Wildcard(_)
        | Expr::Ident { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::IncompleteLeadingDotVariant { .. } => {}
        Expr::Unary { expr: inner, .. }
        | Expr::FieldAccess {
            receiver: inner, ..
        }
        | Expr::IncompleteMemberAccess { base: inner, .. } => {
            check_p1_expr_static(fn_name, inner, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Binary { lhs, rhs, .. } => {
            check_p1_expr_static(fn_name, lhs, var_types, allowed_effects, ctx, diagnostics);
            check_p1_expr_static(fn_name, rhs, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Call { callee, args, span } => {
            if let Some(req_effs) = ctx.fn_effects.get(callee.as_str()) {
                let missing: Vec<&str> = req_effs
                    .iter()
                    .copied()
                    .filter(|eff| !effect_is_allowed(allowed_effects, eff))
                    .collect();
                if !missing.is_empty() {
                    diagnostics.push(ParseDiagnostic {
                        code: "E-EFF-CORE-M0-IMPURE",
                        message: format!(
                            "函数 `{fn_name}` 未声明效应 `! {}`，禁止调用效应函数 `{callee}`",
                            missing.join(", ")
                        ),
                        span: *span,
                    });
                }
            }
            check_p1_call_args_static(fn_name, args, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Construct { args, .. } => {
            check_p1_call_args_static(fn_name, args, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            span,
        } => {
            if let Expr::Ident { name, .. } = receiver.as_ref()
                && ctx.declared_ports.contains(name.as_str())
                && !effect_is_allowed(allowed_effects, name.as_str())
            {
                diagnostics.push(ParseDiagnostic {
                    code: "E-EFF-CORE-M0-IMPURE",
                    message: format!(
                        "纯函数 `{fn_name}` 未声明端口效应 `! {name}`，禁止调用 `{name}.{method}`"
                    ),
                    span: *span,
                });
            }
            check_p1_expr_static(
                fn_name,
                receiver,
                var_types,
                allowed_effects,
                ctx,
                diagnostics,
            );
            check_p1_call_args_static(fn_name, args, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            check_p1_expr_static(
                fn_name,
                target,
                var_types,
                allowed_effects,
                ctx,
                diagnostics,
            );
            check_p1_expr_static(fn_name, index, var_types, allowed_effects, ctx, diagnostics);
            for extra in extra_indices {
                check_p1_expr_static(fn_name, extra, var_types, allowed_effects, ctx, diagnostics);
            }
        }
        Expr::ListLit { elements, .. } | Expr::SetLit { elements, .. } => {
            for el in elements {
                check_p1_expr_static(fn_name, el, var_types, allowed_effects, ctx, diagnostics);
            }
        }
        Expr::MapLit { entries, .. } => {
            for (k, v) in entries {
                check_p1_expr_static(fn_name, k, var_types, allowed_effects, ctx, diagnostics);
                check_p1_expr_static(fn_name, v, var_types, allowed_effects, ctx, diagnostics);
            }
        }
        Expr::When(w) => {
            check_p1_when_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Match(m) => {
            check_p1_match_static(fn_name, m, var_types, allowed_effects, ctx, diagnostics);
        }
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

fn write_cst_type(ty: &CstType, out: &mut String) {
    match ty {
        CstType::Named { name, args, .. } => {
            out.push_str(name);
            if !args.is_empty() {
                out.push('<');
                for (idx, arg) in args.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    write_cst_type(arg, out);
                }
                out.push('>');
            }
        }
        CstType::List { elem, .. } => {
            out.push('[');
            write_cst_type(elem, out);
            out.push(']');
        }
        CstType::Map { key, val, .. } => {
            out.push('[');
            write_cst_type(key, out);
            out.push_str(": ");
            write_cst_type(val, out);
            out.push(']');
        }
        CstType::Unit(_) => out.push_str("()"),
    }
}

fn format_cst_type(ty: &CstType) -> String {
    if let CstType::Named { name, args, .. } = ty
        && args.is_empty()
    {
        return name.clone();
    }
    let mut out = String::with_capacity(24);
    write_cst_type(ty, &mut out);
    out
}

fn format_token_slice(tokens: &[Token]) -> String {
    let cap: usize = tokens
        .iter()
        .map(|t| t.lexeme.len() + if t.kind == TokenKind::StrLit { 3 } else { 1 })
        .sum();
    let mut out = String::with_capacity(cap);
    for (idx, tok) in tokens.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        if tok.kind == TokenKind::StrLit {
            out.push('"');
            out.push_str(&tok.lexeme);
            out.push('"');
        } else {
            out.push_str(&tok.lexeme);
        }
    }
    out
}

/// ADR-072 / ADR-073 P-1 零重载表层禁止的遗留膨胀顶层声明关键字。
const P1_FORBIDDEN_TOP_LEVEL_KEYWORDS: [&str; 15] = [
    "pub",
    "use",
    "entity",
    "struct",
    "enum",
    "let",
    "var",
    "mut",
    "if",
    "while",
    "async",
    "unsafe",
    "decreases",
    "with_lease",
    "return",
];

/// 静态校验源码是否满足 ADR-072 / ADR-073 锁定的 P-1 22 词零重载物理边界契约。
///
/// 校验规则（自动跳过字符串字面量与 `//` 单行注释，零 `unwrap()` 风险）：
///
///   禁止分号 `;`（`E-SYN-P1-FORBIDDEN-SEMICOLON`）；
///
///   禁止 `@` 属性前缀（`E-SYN-P1-FORBIDDEN-ATTR`）；
///
///   禁止 `/*` 块注释（`E-SYN-P1-FORBIDDEN-BLOCK-COMMENT`）；
///
///   禁止 `?.` 可选链操作符（`E-SYN-P1-FORBIDDEN-OPT-CHAIN`）；
///
///   禁止遗留膨胀关键字顶层声明（`E-SYN-P1-FORBIDDEN-LEGACY-DECL`）。
pub fn validate_p1_zero_overload_surface(source: &str) -> Result<(), Vec<String>> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;
    let mut brace_depth: usize = 0;
    let mut at_line_start = true;
    let mut in_string = false;
    let mut in_line_comment = false;
    let mut violations: Vec<String> = Vec::new();

    while i < len {
        let b = bytes[i];

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
                line += 1;
                col = 1;
                at_line_start = true;
            } else if (b & 0xC0) != 0x80 {
                col += 1;
            }
            i += 1;
            continue;
        }

        if in_string {
            if b == b'\\' {
                if bytes.get(i + 1) == Some(&b'\n') {
                    line += 1;
                    col = 1;
                    i += 2;
                } else if bytes.get(i + 1).is_some_and(u8::is_ascii) {
                    col += 2;
                    i += 2;
                } else {
                    col += 1;
                    i += 1;
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                col += 1;
                i += 1;
                continue;
            }
            if b == b'\n' {
                line += 1;
                col = 1;
            } else if (b & 0xC0) != 0x80 {
                col += 1;
            }
            i += 1;
            continue;
        }

        match b {
            b'\n' => {
                line += 1;
                col = 1;
                at_line_start = true;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => {
                col += 1;
                i += 1;
            }
            b'"' => {
                in_string = true;
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                in_line_comment = true;
                col += 2;
                i += 2;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                violations.push(format!(
                    "E-SYN-P1-FORBIDDEN-BLOCK-COMMENT:{line}:{col}: [E-SYN-FORBIDDEN-BLOCK-COMMENT] P-1 物理边界禁止 `/*` 块注释，仅允许 `//` 单行注释"
                ));
                at_line_start = false;
                col += 2;
                i += 2;
            }
            b';' => {
                violations.push(format!(
                    "E-SYN-P1-FORBIDDEN-SEMICOLON:{line}:{col}: [E-SYN-FORBIDDEN-SEMICOLON] P-1 物理边界禁止分号 `;`，请使用确定性换行分隔语句"
                ));
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'@' => {
                violations.push(format!(
                    "E-SYN-P1-FORBIDDEN-ATTR:{line}:{col}: P-1 物理边界禁止 `@` 属性前缀"
                ));
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'?' if bytes.get(i + 1) == Some(&b'.') => {
                violations.push(format!(
                    "E-SYN-P1-FORBIDDEN-OPT-CHAIN:{line}:{col}: P-1 物理边界禁止 `?.` 可选链，请使用显式模式匹配或后缀 `?`"
                ));
                at_line_start = false;
                col += 2;
                i += 2;
            }
            b'{' => {
                brace_depth = brace_depth.saturating_add(1);
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let start = i;
                let start_col = col;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                if brace_depth == 0 && at_line_start {
                    let ident = &source[start..i];
                    if P1_FORBIDDEN_TOP_LEVEL_KEYWORDS.contains(&ident) {
                        violations.push(format!(
                            "E-SYN-P1-FORBIDDEN-LEGACY-DECL:{line}:{start_col}: [E-SYN-EXPECTED-ITEM] P-1 22 词零重载表层禁止顶层遗留膨胀关键字 `{ident}`"
                        ));
                    }
                }
                at_line_start = false;
            }
            _ => {
                at_line_start = false;
                if (b & 0xC0) != 0x80 {
                    col += 1;
                }
                i += 1;
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

#[cfg(test)]
mod p1_zero_overload_surface_tests {
    use super::validate_p1_zero_overload_surface;

    #[test]
    fn accepts_clean_p1_zero_overload_program() {
        let src = r#"
// ADR-072 / ADR-073 P-1 合法源码（字符串与注释内的符号不误报）
// ; @ /* ?. pub use entity struct
bind std.decimal.HalfEven

unit USD
type Point(x: Int, y: Int)

fn move_x(p: Point, dx: Int) -> Point {
    bind next = p.x + dx
    when next >= 0 {
        Point(x: next, y: p.y)
    } else {
        decide("todo; @tag /* block */ ?.chain \"escaped\"")
    }
}
"#;
        assert_eq!(validate_p1_zero_overload_surface(src), Ok(()));
    }

    #[test]
    fn rejects_forbidden_semicolon_attr_block_comment_and_opt_chain() {
        let src =
            "@derive(Eq)\n/* legacy */\nfn f(a: Box) -> Int {\n    bind x = a?.v;\n    x\n}\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("预期检测到 P-1 物理边界违规");
        };
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-ATTR:")),
            "应报告 @ 属性违规: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-BLOCK-COMMENT:")),
            "应报告 /* 块注释违规: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-OPT-CHAIN:")),
            "应报告 ?. 可选链违规: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:")),
            "应报告分号违规: {errs:?}"
        );
    }

    #[test]
    fn rejects_legacy_bloated_top_level_declarations() {
        let src = "pub fn a() -> Int { 1 }\nuse std.io\nentity Vault { b: Int }\nstruct S { x: Int }\nlet k = 1\nvar m = 2\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("预期检测到遗留膨胀顶层声明关键字违规");
        };
        assert_eq!(errs.len(), 6, "应精确检出 6 处顶层遗留关键字: {errs:?}");
        for kw in ["`pub`", "`use`", "`entity`", "`struct`", "`let`", "`var`"] {
            assert!(
                errs.iter()
                    .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-LEGACY-DECL:") && e.contains(kw)),
                "缺少对 {kw} 的诊断: {errs:?}"
            );
        }
    }

    #[test]
    fn handles_escaped_quotes_before_forbidden_semicolon() {
        let src = "fn f() -> Str { \"a\\\";b\" };\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("预期仅检测到字符串外的尾随分号");
        };
        assert_eq!(errs.len(), 1, "字符串内分号不应误报: {errs:?}");
        assert!(errs[0].starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:1:26:"));
    }
}

#[cfg(test)]
mod p1_ll1_cst_parser_tests {
    use super::{CstFnDecl, CstItem, CstTypeDecl, parse};
    use crate::v27_unified_lexer::lex;

    #[test]
    fn parses_p1_type_record_enum_alias_and_refinement() {
        let src = r#"
type Foo { a: Int, b: Str }
type E = A | B
type Pos = Int when it > 0
type UserId = Int
"#;
        let lex_out = lex(src);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "P-1 type 声明不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 4);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl {
                name,
                fields,
                variants,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "Foo");
                assert_eq!(
                    fields,
                    &vec![
                        ("a".to_string(), "Int".to_string()),
                        ("b".to_string(), "Str".to_string()),
                    ]
                );
                assert!(variants.is_empty());
                assert_eq!(alias_target, &None);
                assert_eq!(refinement, &None);
            }
            other => panic!("期望 CstItem::Type(Foo)，实际: {other:?}"),
        }

        match &cst.items[1] {
            CstItem::Type(CstTypeDecl {
                name,
                fields,
                variants,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "E");
                assert!(fields.is_empty());
                assert_eq!(variants, &vec!["A".to_string(), "B".to_string()]);
                assert_eq!(alias_target, &None);
                assert_eq!(refinement, &None);
            }
            other => panic!("期望 CstItem::Type(E)，实际: {other:?}"),
        }

        match &cst.items[2] {
            CstItem::Type(CstTypeDecl {
                name,
                fields,
                variants,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "Pos");
                assert!(fields.is_empty());
                assert!(variants.is_empty());
                assert_eq!(alias_target.as_deref(), Some("Int"));
                assert_eq!(refinement.as_deref(), Some("it > 0"));
            }
            other => panic!("期望 CstItem::Type(Pos)，实际: {other:?}"),
        }

        match &cst.items[3] {
            CstItem::Type(CstTypeDecl {
                name,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "UserId");
                assert_eq!(alias_target.as_deref(), Some("Int"));
                assert_eq!(refinement, &None);
            }
            other => panic!("期望 CstItem::Type(UserId)，实际: {other:?}"),
        }
    }

    #[test]
    fn parses_p1_fn_with_effects_and_body() {
        let src = r#"
fn f(x: Int) -> Int ! Db {
    bind y = x + 1
    y
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 1);

        match &cst.items[0] {
            CstItem::Fn(CstFnDecl {
                name,
                params,
                ret_type,
                effects,
                body_src,
                ..
            }) => {
                assert_eq!(name, "f");
                assert_eq!(params, &vec![("x".to_string(), "Int".to_string())]);
                assert_eq!(ret_type.as_deref(), Some("Int"));
                assert_eq!(effects, &vec!["Db".to_string()]);
                assert!(body_src.contains("bind y = x + 1"), "body_src={body_src}");
            }
            other => panic!("期望 CstItem::Fn(f)，实际: {other:?}"),
        }
    }

    #[test]
    fn parses_p1_unit_port_and_for_break_continue_program() {
        let src = r#"
unit USD
port Clock(tz: Str) -> Int within 50ms
fn scan(xs: [Int]) -> Int ! Db {
    for x in xs by 1 within 10ms {
        when x < 0 {
            continue
        }
        when x == 0 {
            break
        }
    }
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "完整 P-1 unit/port/fn/for/break/continue 不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 3);
        assert!(matches!(&cst.items[0], CstItem::Unit(u) if u.name == "USD"));
        assert!(matches!(&cst.items[1], CstItem::Port(p) if p.name == "Clock"));
        assert!(matches!(
            &cst.items[2],
            CstItem::Fn(f) if f.name == "scan"
                && f.effects == vec!["Db".to_string()]
                && f.body_src.contains("continue")
                && f.body_src.contains("break")
        ));
    }

    #[test]
    fn rejects_break_and_continue_outside_loop() {
        let src = r#"
fn bad_break(x: Int) -> Int {
    break
}
fn bad_continue(x: Int) -> Int {
    continue
}
"#;
        let lex_out = lex(src);
        let cst = parse(&lex_out.tokens);
        let loop_ctrl_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == "E-SYN-LOOP-CTRL-OUTSIDE-LOOP")
            .collect();
        assert_eq!(
            loop_ctrl_errs.len(),
            2,
            "循环外 break/continue 应各报 1 条诊断: {:?}",
            cst.diagnostics
        );
    }
}
#[cfg(test)]
mod adr074_syntax_and_lsp_recovery_tests {
    use super::{BinaryOp, CallArg, CstItem, Expr, InvariantKind, Literal, Pattern, Stmt, parse};
    use crate::v27_unified_lexer::lex;

    #[test]
    fn parses_check_else_single_leading_dot_variant() {
        let src = r#"
decide withdraw(bal: Int, amt: Int) -> Result {
    check amt > 0 else .InvalidAmount(amt)
    check bal >= amt else .InsufficientFunds(have: bal, need: amt)
    check bal != 0 within 50ms else .ZeroBalance
    .Ok(bal - amt)
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "check cond else .Variant(...) 不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 1);

        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("期望 CstItem::Decide，实际: {:?}", cst.items[0]);
        };
        assert_eq!(dec.body.stmts.len(), 4);

        match &dec.body.stmts[0] {
            Stmt::Check {
                within, else_block, ..
            } => {
                assert!(within.is_none());
                assert_eq!(else_block.stmts.len(), 1);
                match &else_block.stmts[0] {
                    Stmt::Expr(Expr::Construct {
                        type_name, args, ..
                    }) => {
                        assert_eq!(type_name, ".InvalidAmount");
                        assert_eq!(args.len(), 1);
                        assert!(matches!(
                            &args[0],
                            CallArg::Positional(Expr::Ident { name, .. }) if name == "amt"
                        ));
                    }
                    other => panic!("期望 .InvalidAmount(amt)，实际: {other:?}"),
                }
            }
            other => panic!("期望 Stmt::Check，实际: {other:?}"),
        }

        match &dec.body.stmts[1] {
            Stmt::Check { else_block, .. } => match &else_block.stmts[0] {
                Stmt::Expr(Expr::Construct {
                    type_name, args, ..
                }) => {
                    assert_eq!(type_name, ".InsufficientFunds");
                    assert_eq!(args.len(), 2);
                    assert!(matches!(&args[0], CallArg::Named { name, .. } if name == "have"));
                    assert!(matches!(&args[1], CallArg::Named { name, .. } if name == "need"));
                }
                other => panic!("期望 .InsufficientFunds(have: bal, need: amt)，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Check，实际: {other:?}"),
        }

        match &dec.body.stmts[2] {
            Stmt::Check {
                within, else_block, ..
            } => {
                assert!(within.is_some());
                assert!(matches!(
                    &else_block.stmts[0],
                    Stmt::Expr(Expr::Construct { type_name, args, .. })
                        if type_name == ".ZeroBalance" && args.is_empty()
                ));
            }
            other => panic!("期望带 within 的 Stmt::Check，实际: {other:?}"),
        }
    }

    #[test]
    fn parses_pattern_trailing_dotdot_field_omission() {
        let src = r#"
decide inspect(order: Order) -> Int {
    bind Order(id, ..) = order
    match order {
        Order(id: oid, ..) => oid
        .Archived(..) => 0
        _ => 1
    }
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "模式尾部 `..` 省略字段不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("期望 CstItem::Decide");
        };
        assert_eq!(dec.body.stmts.len(), 2);

        match &dec.body.stmts[0] {
            Stmt::Bind(b) => match &b.pattern {
                Pattern::Construct {
                    name,
                    fields,
                    has_rest,
                    ..
                } => {
                    assert_eq!(name, "Order");
                    assert_eq!(fields.len(), 1);
                    assert_eq!(fields[0].name, "id");
                    assert!(*has_rest);
                }
                other => panic!("期望 Pattern::Construct(Order(id, ..))，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
        }

        match &dec.body.stmts[1] {
            Stmt::Match(m) => {
                assert_eq!(m.arms.len(), 3);
                assert!(matches!(
                    &m.arms[0].pattern,
                    Pattern::Construct { name, fields, has_rest: true, .. }
                        if name == "Order" && fields.len() == 1 && fields[0].name == "id"
                ));
                assert!(matches!(
                    &m.arms[1].pattern,
                    Pattern::Construct { name, fields, has_rest: true, .. }
                        if name == ".Archived" && fields.is_empty()
                ));
            }
            other => panic!("期望 Stmt::Match，实际: {other:?}"),
        }

        // 非尾部的 `..` 应报告明确诊断
        let bad_src = "decide bad(o: Order) -> Int {\n    bind Order(.., id) = o\n    id\n}\n";
        let bad_cst = parse(&lex(bad_src).tokens);
        assert!(
            bad_cst
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-PATTERN-REST-NOT-TRAILING"),
            "非尾部 `..` 应报告 E-SYN-PATTERN-REST-NOT-TRAILING: {:?}",
            bad_cst.diagnostics
        );
    }

    #[test]
    fn parses_multidimensional_array_index() {
        let src = r#"
decide lookup(m: Grid, cube: Cube, arr: [Int], i: Int, j: Int, k: Int) -> Int {
    bind a = m[i, j]
    bind b = cube[i, j, k]
    bind c = arr[0]
    a + b + c
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "多维数组索引 `m[i, j]` 不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("期望 CstItem::Decide");
        };
        assert_eq!(dec.body.stmts.len(), 4);

        match &dec.body.stmts[0] {
            Stmt::Bind(b) => match &b.value {
                Expr::Index {
                    target,
                    index,
                    extra_indices,
                    ..
                } => {
                    assert!(matches!(target.as_ref(), Expr::Ident { name, .. } if name == "m"));
                    assert!(matches!(index.as_ref(), Expr::Ident { name, .. } if name == "i"));
                    assert_eq!(extra_indices.len(), 1);
                    assert!(matches!(&extra_indices[0], Expr::Ident { name, .. } if name == "j"));
                }
                other => panic!("期望二维 Expr::Index，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
        }

        match &dec.body.stmts[1] {
            Stmt::Bind(b) => match &b.value {
                Expr::Index { extra_indices, .. } => {
                    assert_eq!(extra_indices.len(), 2);
                }
                other => panic!("期望三维 Expr::Index，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
        }

        match &dec.body.stmts[2] {
            Stmt::Bind(b) => match &b.value {
                Expr::Index {
                    index,
                    extra_indices,
                    ..
                } => {
                    assert!(
                        matches!(index.as_ref(), Expr::Literal(Literal::Int(v), _) if v == "0")
                    );
                    assert!(extra_indices.is_empty());
                }
                other => panic!("期望一维 Expr::Index，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
        }
    }

    #[test]
    fn parses_invariant_optional_by_path_evidence_slot() {
        let src = r#"
always non_negative by std.proof.Linear {
    balance >= 0
}
keep conservation {
    total == sum
} by proofs.ledger.Conservation
never overflow by BoundCheck {
    count > 1000
}
always plain_rule {
    true
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "always/keep/never ... by Path 不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 4);

        match &cst.items[0] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Always);
                assert_eq!(inv.name, "non_negative");
                assert_eq!(inv.proof_by.as_deref(), Some("std.proof.Linear"));
            }
            other => panic!("期望 Invariant(Always)，实际: {other:?}"),
        }
        match &cst.items[1] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Keep);
                assert_eq!(inv.name, "conservation");
                assert_eq!(inv.proof_by.as_deref(), Some("proofs.ledger.Conservation"));
            }
            other => panic!("期望 Invariant(Keep)，实际: {other:?}"),
        }
        match &cst.items[2] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Never);
                assert_eq!(inv.name, "overflow");
                assert_eq!(inv.proof_by.as_deref(), Some("BoundCheck"));
            }
            other => panic!("期望 Invariant(Never)，实际: {other:?}"),
        }
        match &cst.items[3] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Always);
                assert_eq!(inv.name, "plain_rule");
                assert_eq!(inv.proof_by, None);
            }
            other => panic!("期望无 by 的 Invariant(Always)，实际: {other:?}"),
        }
    }

    #[test]
    fn recovers_lsp_incomplete_member_access_without_dropping_fn_body() {
        let src = r#"
fn complete_member_newline(user: User) -> Int {
    bind a = user.
    bind b = 42
    b
}
decide complete_member_rbrace(user: User) -> Int {
    user.profile.
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert_eq!(
            cst.items.len(),
            2,
            "LSP 残缺成员访问不应丢弃函数体或后续顶层项: {:?}",
            cst.items
        );
        let incomplete_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == "E-SYN-INCOMPLETE-MEMBER-ACCESS")
            .collect();
        assert_eq!(
            incomplete_errs.len(),
            2,
            "两处残缺 `expr.` 均应记录恢复诊断: {:?}",
            cst.diagnostics
        );

        let CstItem::Fn(f) = &cst.items[0] else {
            panic!("期望 CstItem::Fn");
        };
        assert_eq!(
            f.body.stmts.len(),
            3,
            "后续语句不应被丢弃: {:?}",
            f.body.stmts
        );
        assert!(matches!(
            &f.body.stmts[0],
            Stmt::Bind(b) if matches!(
                &b.value,
                Expr::IncompleteMemberAccess { base, .. }
                    if matches!(base.as_ref(), Expr::Ident { name, .. } if name == "user")
            )
        ));
        assert!(matches!(&f.body.stmts[1], Stmt::Bind(_)));
        assert!(matches!(&f.body.stmts[2], Stmt::Expr(Expr::Ident { name, .. }) if name == "b"));

        let CstItem::Decide(d) = &cst.items[1] else {
            panic!("期望 CstItem::Decide");
        };
        assert_eq!(d.body.stmts.len(), 1);
        assert!(matches!(
            &d.body.stmts[0],
            Stmt::Expr(Expr::IncompleteMemberAccess { base, .. })
                if matches!(
                    base.as_ref(),
                    Expr::FieldAccess { field, .. } if field == "profile"
                )
        ));
    }

    #[test]
    fn recovers_lsp_incomplete_leading_dot_variant_without_dropping_fn_body() {
        let src = r#"
fn complete_eq_dot_newline(status: Status) -> Bool {
    bind matched = status == .
    matched
}
decide complete_else_dot_newline(x: Int) -> Result {
    check x > 0 else .
    .Ok(x)
}
decide complete_else_dot_rbrace(x: Int) -> Result {
    check x > 0 else .}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert_eq!(
            cst.items.len(),
            3,
            "LSP 残缺前导点变体不应丢弃任何函数体: {:?}",
            cst.items
        );
        let incomplete_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == "E-SYN-INCOMPLETE-LEADING-DOT-VARIANT")
            .collect();
        assert_eq!(
            incomplete_errs.len(),
            3,
            "三处残缺 `== .` / `else .` 均应记录恢复诊断: {:?}",
            cst.diagnostics
        );

        let CstItem::Fn(f) = &cst.items[0] else {
            panic!("期望 CstItem::Fn");
        };
        assert_eq!(
            f.body.stmts.len(),
            2,
            "后续语句不应被丢弃: {:?}",
            f.body.stmts
        );
        assert!(matches!(
            &f.body.stmts[0],
            Stmt::Bind(b) if matches!(
                &b.value,
                Expr::Binary {
                    op: BinaryOp::Eq,
                    rhs,
                    ..
                } if matches!(rhs.as_ref(), Expr::IncompleteLeadingDotVariant { .. })
            )
        ));

        let CstItem::Decide(d1) = &cst.items[1] else {
            panic!("期望 CstItem::Decide(1)");
        };
        assert_eq!(d1.body.stmts.len(), 2, "else . 后面的 .Ok(x) 不应被丢弃");
        assert!(matches!(
            &d1.body.stmts[0],
            Stmt::Check { else_block, .. }
                if matches!(
                    else_block.stmts.first(),
                    Some(Stmt::Expr(Expr::IncompleteLeadingDotVariant { .. }))
                )
        ));
        assert!(matches!(
            &d1.body.stmts[1],
            Stmt::Expr(Expr::Construct { type_name, .. }) if type_name == ".Ok"
        ));

        let CstItem::Decide(d2) = &cst.items[2] else {
            panic!("期望 CstItem::Decide(2)");
        };
        assert_eq!(d2.body.stmts.len(), 1);
        assert!(matches!(
            &d2.body.stmts[0],
            Stmt::Check { else_block, .. }
                if matches!(
                    else_block.stmts.first(),
                    Some(Stmt::Expr(Expr::IncompleteLeadingDotVariant { .. }))
                )
        ));
    }

    #[test]
    fn rejects_excessive_nesting_depth_without_stack_overflow() {
        let open = "(".repeat(200);
        let close = ")".repeat(200);
        let src = format!("fn deep() -> Int {{ {open}1{close} }}");
        let lex_out = lex(&src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.iter().any(|d| d.code == "E-SYN-MAX-DEPTH"),
            "200 层嵌套应触发 E-SYN-MAX-DEPTH，实际诊断: {:?}",
            cst.diagnostics
        );
    }

    #[test]
    fn handles_empty_token_slice_without_panicking() {
        let cst = parse(&[]);
        assert!(cst.items.is_empty());
        assert!(cst.diagnostics.is_empty());
    }

    #[test]
    fn rejects_chained_comparison_operators_per_adr074() {
        let src = "fn bad_cmp(a: Int, b: Int, c: Int) -> Bool { a < b < c }";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-CHAINED-COMPARISON"),
            "链式比较 `a < b < c` 应触发 E-SYN-CHAINED-COMPARISON，实际诊断: {:?}",
            cst.diagnostics
        );

        let ok_src = "fn good_cmp(a: Int, b: Int, c: Int) -> Bool { a < b && b < c }";
        let ok_lex = lex(ok_src);
        assert!(ok_lex.diagnostics.is_empty(), "{:?}", ok_lex.diagnostics);
        let ok_cst = parse(&ok_lex.tokens);
        assert!(
            ok_cst.diagnostics.is_empty(),
            "显式 `&&` 连接的比较不应报错: {:?}",
            ok_cst.diagnostics
        );
    }
}

#[cfg(test)]
mod p1_generics_and_variant_payload_tests {
    use super::{CstFnDecl, CstItem, CstTypeDecl, parse};
    use crate::v27_unified_lexer::lex;

    #[test]
    fn preserves_generic_type_params_on_type_and_fn_decls() {
        let src = r#"
type Boxed<T>(val: T)
fn id<T>(x: T) -> T { x }
fn pair<T, U>(a: T, b: U) -> Pair<T, U> { Pair(a, b) }
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 3);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl {
                name,
                type_params,
                fields,
                variant_payloads,
                ..
            }) => {
                assert_eq!(name, "Boxed");
                assert_eq!(type_params, &vec!["T".to_string()]);
                assert_eq!(fields, &vec![("val".to_string(), "T".to_string())]);
                assert!(variant_payloads.is_empty());
            }
            other => panic!("expected CstItem::Type(Boxed), got {other:?}"),
        }

        match &cst.items[1] {
            CstItem::Fn(CstFnDecl {
                name,
                type_params,
                params,
                ret_type,
                ..
            }) => {
                assert_eq!(name, "id");
                assert_eq!(type_params, &vec!["T".to_string()]);
                assert_eq!(params, &vec![("x".to_string(), "T".to_string())]);
                assert_eq!(ret_type.as_deref(), Some("T"));
            }
            other => panic!("expected CstItem::Fn(id), got {other:?}"),
        }

        match &cst.items[2] {
            CstItem::Fn(CstFnDecl {
                name,
                type_params,
                params,
                ret_type,
                ..
            }) => {
                assert_eq!(name, "pair");
                assert_eq!(type_params, &vec!["T".to_string(), "U".to_string()]);
                assert_eq!(
                    params,
                    &vec![
                        ("a".to_string(), "T".to_string()),
                        ("b".to_string(), "U".to_string()),
                    ]
                );
                assert_eq!(ret_type.as_deref(), Some("Pair<T, U>"));
            }
            other => panic!("expected CstItem::Fn(pair), got {other:?}"),
        }
    }

    #[test]
    fn preserves_adt_variant_payloads_on_cst_type_decl() {
        let src = "type Result = Ok(Int) | Err(Text)";
        let lex_out = lex(src);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 1);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl {
                name,
                type_params,
                variants,
                variant_payloads,
                ..
            }) => {
                assert_eq!(name, "Result");
                assert!(type_params.is_empty());
                assert_eq!(variants, &vec!["Ok".to_string(), "Err".to_string()]);
                assert_eq!(
                    variant_payloads,
                    &vec![
                        ("Ok".to_string(), vec!["Int".to_string()]),
                        ("Err".to_string(), vec!["Text".to_string()]),
                    ]
                );
            }
            other => panic!("expected CstItem::Type(Result), got {other:?}"),
        }
    }

    #[test]
    fn parses_within_block_expr_with_try_and_record_spread_update() {
        let src = r#"
type Vault(owner: Text, balance: Int, nonce: Int)
port AuditLog {
    fn write(x: Int) -> Outcome<Int, Text> within 100ms
}
fn step(v: Vault, x: Int) -> Outcome<Vault, Text> ! AuditLog {
    bind written = within 100ms {
        AuditLog.write(x)
    }?
    for _ in 0..2 {
        bind _ = written
    }
    Ok(Vault(..v, balance: v.balance + written, nonce: v.nonce + 1))
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 3);
    }

    #[test]
    fn detects_non_exhaustive_match_and_impure_port_leak_in_cst() {
        let src = r#"
type OrderPhase =
  | Created
  | Authorized
  | Settled

port Audit {
  fn log(code: Int) -> Int
}

fn missing_settled_arm(phase: OrderPhase) -> Int {
  match phase {
    .Created => 1
    .Authorized => 2
  }
}

fn pure_audit_leak(code: Int) -> Int {
  Audit.log(code)
}

fn effectful_sink(code: Int) -> Int ! Audit {
  Audit.log(code)
}

fn main() -> Int {
  bind a = missing_settled_arm(.Settled)
  bind b = pure_audit_leak(401)
  bind c = effectful_sink(403)
  a + b + c
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics
                .iter()
                .any(|d| d.code == "E-TYP-NON-EXHAUSTIVE-MATCH"),
            "expected E-TYP-NON-EXHAUSTIVE-MATCH, got {:?}",
            cst.diagnostics
        );
        let impure_count = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == "E-EFF-CORE-M0-IMPURE")
            .count();
        assert_eq!(
            impure_count, 2,
            "expected 2 E-EFF-CORE-M0-IMPURE diagnostics, got {:?}",
            cst.diagnostics
        );
    }
}

#[cfg(test)]
mod gap01_cst_unit_and_diag_tests {
    use super::{CstItem, Expr, Literal, Stmt, parse};
    use crate::v27_unified_lexer::lex;

    #[test]
    fn parses_unit_suffixed_literals_into_cst() {
        let src = "decide main() -> Decimal<USD, 2> {\n  bind a = 100USD\n  bind b = 10.50USD\n  bind c = 10.50d\n  bind d = 2000bps\n  a + b\n}";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("expected Decide item");
        };
        let Stmt::Bind(b1) = &dec.body.stmts[0] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b1.value,
            Expr::Literal(Literal::Unit { unit, scale: 0, .. }, _) if unit == "USD"
        ));
        let Stmt::Bind(b2) = &dec.body.stmts[1] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b2.value,
            Expr::Literal(Literal::Unit { unit, scale: 2, .. }, _) if unit == "USD"
        ));
        let Stmt::Bind(b3) = &dec.body.stmts[2] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b3.value,
            Expr::Literal(Literal::Unit { unit, scale: 2, .. }, _) if unit == "d"
        ));
        let Stmt::Bind(b4) = &dec.body.stmts[3] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b4.value,
            Expr::Literal(Literal::Unit { unit, scale: 0, .. }, _) if unit == "bps"
        ));
    }

    #[test]
    fn rejects_duplicate_fields_and_trailing_closures_with_canonical_codes() {
        let dup_unit = lex("unit Vault(balance: Int, balance: Int)");
        let cst_dup_unit = parse(&dup_unit.tokens);
        assert!(
            cst_dup_unit
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-DUP-FIELD"),
            "expected E-SYN-DUP-FIELD on duplicate unit field, got {:?}",
            cst_dup_unit.diagnostics
        );

        let dup_type = lex("type Account { id: Int, id: Int }");
        let cst_dup_type = parse(&dup_type.tokens);
        assert!(
            cst_dup_type
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-DUP-FIELD"),
            "expected E-SYN-DUP-FIELD on duplicate type field, got {:?}",
            cst_dup_type.diagnostics
        );

        let dup_ctor = lex("decide f() -> Int { Vault(a: 1, a: 2) }");
        let cst_dup_ctor = parse(&dup_ctor.tokens);
        assert!(
            cst_dup_ctor
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-DUP-FIELD"),
            "expected E-SYN-DUP-FIELD on duplicate named arg, got {:?}",
            cst_dup_ctor.diagnostics
        );

        let trailing = lex("decide f() -> () { run(1) { 2 } }");
        let cst_trailing = parse(&trailing.tokens);
        assert!(
            cst_trailing
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-TRAILING-CLOSURE-FORBIDDEN"),
            "expected E-SYN-TRAILING-CLOSURE-FORBIDDEN, got {:?}",
            cst_trailing.diagnostics
        );
    }
}
