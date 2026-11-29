//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Gift P-1 zero-overload strict LL(1) CST parser (aligned with ADR-072 / ADR-073, extending ADR-063 / ADR-064).
//!
//! Specification alignment and architectural boundaries:
//!
//!   **P-1 22-Keyword Zero-Overload Surface (ADR-072)**: Locks the `16` global + `4` contextual (`in`/`by`/`within`/`round`) + `2` loop-scoped (`break`/`continue`)
//!   orthogonal surface (`docs/spec/ref/grammar.ebnf`), physically forbidding `;`, `@`, `/*`, `?.`, and legacy top-level declaration keywords
//!   (statically enforced by `validate_p1_zero_overload_surface`).
//!
//!   **EB-2 Hybrid Bootstrap Three-Zone Boundary (ADR-073)**: Spans the boundary between Zone A (`core_m0`, ~60% pure LL(1) parsing and syntax-contract checks) and
//!   Zone B (`dist_m2`, ~30% managed CST construction), with zero `unsafe`, zero OS/FFI dependencies, and zero reverse coupling to Zone C (`app_host`, ~10%).
//!
//!   **Contextual Prefix-Infix `||` Disambiguation (`LL1_PIPE_DISAMBIGUATION_TABLE`)**:
//!   - Prefix expression start (`Primary`): `||` starts a zero-argument non-capturing lambda (`|| expr`), and `|` starts a parameterized non-capturing lambda (`|params| expr`).
//!   - Infix operator slot: `||` is logical OR (`LogicOr`), strictly orthogonal to infix pipeline `|>` (`TokenKind::Pipe` + adjacent `TokenKind::Gt`).
//!   - Statically verified conflict-free by `verify_ll1_pipe_disambiguation_table`.
//!
//!   **Downstream Compatibility Freeze**: Preserves all 42 runtime productions (<= 44) and all public CST types and `parse` signatures for zero-breakage evolution.
//!
//! Strict single-token lookahead (`peek()` only, zero backtracking, zero `peek2()`), 42 productions total (<= 44):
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
//!   BindStmt            -> 'bind' Pattern '=' Expr ';'?   (local type annotations omitted: inferred)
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
//!   Expr                -> LogicOr ('|>' LogicOr)*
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
//!   Primary             -> Literal | '_' | '.' Ident? ('(' ArgList ')')? | Ident ('(' ArgList ')')? | '(' Expr ')' | BracketLit | WhenStmt | MatchStmt | LambdaExpr
//!
//!   LambdaExpr          -> ('||' | '|' LambdaParamList? '|') Expr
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

use crate::unified_lexer::Token;

pub use ast::*;
pub use static_checks::{
    GrammarPosition, LL1_PIPE_DISAMBIGUATION_TABLE, Ll1PipeDisambiguationRule, PipeTokenRole,
    resolve_ll1_pipe_role, validate_p1_zero_overload_surface,
    verify_ll1_pipe_disambiguation_table,
};

/// Total strict LL(1) production count (capped at <= 44 by ADR-063 / ADR-064).
pub const GRAMMAR_PRODUCTION_COUNT: usize = 42;

/// Maximum recursive parse depth to prevent stack-overflow DoS on maliciously nested inputs.
pub const MAX_PARSE_DEPTH: usize = 128;

/// Parses a token stream into a Gift v2.4+ CST.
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
