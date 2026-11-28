//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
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

mod ast;
mod decl_parser;
mod expr_parser;
mod parser;
mod static_checks;
mod stmt_parser;
#[cfg(test)]
mod tests;

use crate::v27_unified_lexer::Token;

pub use ast::*;
pub use static_checks::validate_p1_zero_overload_surface;

/// 严格 LL(1) 产生式总数（受 ADR-063 / ADR-064 上限 <= 44 硬门禁约束）。
pub const GRAMMAR_PRODUCTION_COUNT: usize = 42;

/// 最大递归解析深度上限，防止恶意深层嵌套触发栈溢出 DoS。
pub const MAX_PARSE_DEPTH: usize = 128;

/// 解析 Token 流为 Gift v2.4+ CST。
pub fn parse(tokens: &[Token]) -> CstProgram {
    let mut parser = parser::Parser::new(tokens);
    let items = parser.parse_program();
    if parser.diagnostics.is_empty() {
        static_checks::check_p1_cst_exhaustiveness_and_effects(&items, &mut parser.diagnostics);
    }
    CstProgram {
        items,
        diagnostics: parser.diagnostics,
    }
}
