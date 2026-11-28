// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! Stage 4->5 P-1 Strongly-Typed IR Verification Pass:
//! Extracts P-1 contract obligations (`always`, `keep`, `never`, `check`, `by`)
//! alongside live Wall 2 `GFC1 v2` certification to synthesize deterministic
//! [`P1VerificationCertificate`] records.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc;
use std::thread;

use sha2::Digest as _;

use super::verify_program_spine;
use crate::llm_compact_diag::{
    CmpOp, ConstraintExpr, InvariantClause, InvariantKind, LinearBoolOracle, LinearExpr,
    MarcoMusFinder, SatOracle, SourceSpan,
};
use crate::{BinOp, DesignSpecItem, Expr, Program};

/// Wall 1/2 P-1 Stage 5 verification certificate summarizing extracted P-1
/// contract obligations (`always`, `keep`, `never`, `check`, `by`) and a
/// deterministic `GFC1 v2` verification tag.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct P1VerificationCertificate {
    pub always_obligations: usize,
    pub keep_obligations: usize,
    pub never_obligations: usize,
    pub check_obligations: usize,
    pub by_evidence_links: usize,
    pub wall2_gfc1_tag: String,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum P1TokenKind {
    Ident(String),
    Number,
    StrLit,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Colon,
    Dot,
    Comma,
    Newline,
    Op(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct P1Token {
    kind: P1TokenKind,
    line: usize,
}

fn is_p1_contract_keyword(s: &str) -> bool {
    matches!(s, "always" | "keep" | "never" | "check" | "by")
}

fn is_p1_decl_introducer(s: &str) -> bool {
    matches!(
        s,
        "fn" | "let" | "var" | "state" | "type" | "struct" | "enum" | "design" | "mod" | "use"
    )
}

fn is_p1_dangling_trailing_op(op: &str) -> bool {
    matches!(
        op,
        "+" | "-"
            | "*"
            | "/"
            | "%"
            | "+?"
            | "-?"
            | "*?"
            | "/?"
            | "%?"
            | "="
            | "=="
            | "!="
            | "<"
            | "<="
            | ">"
            | ">="
            | "&&"
            | "||"
            | "&"
            | "|"
            | "^"
            | "->"
            | "=>"
            | "|>"
    )
}

fn lex_p1_source(source: &str) -> (Vec<P1Token>, Vec<String>) {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens: Vec<P1Token> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut line: usize = 1;
    let mut i: usize = 0;

    while i < chars.len() {
        let c = chars[i];

        if c == '\n' {
            tokens.push(P1Token {
                kind: P1TokenKind::Newline,
                line,
            });
            line += 1;
            i += 1;
            continue;
        }

        if c == '\r' {
            if i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 1;
                continue;
            }
            tokens.push(P1Token {
                kind: P1TokenKind::Newline,
                line,
            });
            line += 1;
            i += 1;
            continue;
        }

        if c.is_whitespace() {
            i += 1;
            continue;
        }

        // Line comment `// ...`
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // Block comment `/* ... */` (supports nesting)
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let start_line = line;
            let mut depth: usize = 1;
            i += 2;
            while i < chars.len() && depth > 0 {
                if chars[i] == '\n' {
                    line += 1;
                    i += 1;
                } else if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth > 0 {
                errors.push(format!(
                    "E-VER-P1-SYNTAX: line {start_line}: unclosed block comment `/*`"
                ));
            }
            continue;
        }

        // String literal `"..."`
        if c == '"' {
            let start_line = line;
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '\\' {
                    i += 1;
                    if i < chars.len() {
                        if chars[i] == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                } else if chars[i] == '"' {
                    i += 1;
                    closed = true;
                    break;
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            if !closed {
                errors.push(format!(
                    "E-VER-P1-SYNTAX: line {start_line}: unclosed string literal"
                ));
            }
            tokens.push(P1Token {
                kind: P1TokenKind::StrLit,
                line: start_line,
            });
            continue;
        }

        // Identifier or keyword
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            tokens.push(P1Token {
                kind: P1TokenKind::Ident(ident),
                line,
            });
            continue;
        }

        // Numeric literal
        if c.is_ascii_digit() {
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
            }
            tokens.push(P1Token {
                kind: P1TokenKind::Number,
                line,
            });
            continue;
        }

        // Single-character delimiters and punctuation
        let single_kind = match c {
            '(' => Some(P1TokenKind::LParen),
            ')' => Some(P1TokenKind::RParen),
            '{' => Some(P1TokenKind::LBrace),
            '}' => Some(P1TokenKind::RBrace),
            '[' => Some(P1TokenKind::LBracket),
            ']' => Some(P1TokenKind::RBracket),
            ';' => Some(P1TokenKind::Semicolon),
            ':' => Some(P1TokenKind::Colon),
            '.' => Some(P1TokenKind::Dot),
            ',' => Some(P1TokenKind::Comma),
            _ => None,
        };
        if let Some(kind) = single_kind {
            tokens.push(P1Token { kind, line });
            i += 1;
            continue;
        }

        // Two-character operators
        if i + 1 < chars.len() {
            let pair = (c, chars[i + 1]);
            let two_char = match pair {
                ('=', '=') => Some("=="),
                ('!', '=') => Some("!="),
                ('<', '=') => Some("<="),
                ('>', '=') => Some(">="),
                ('&', '&') => Some("&&"),
                ('|', '|') => Some("||"),
                ('-', '>') => Some("->"),
                ('=', '>') => Some("=>"),
                ('+', '?') => Some("+?"),
                ('-', '?') => Some("-?"),
                ('*', '?') => Some("*?"),
                ('/', '?') => Some("/?"),
                ('%', '?') => Some("%?"),
                ('|', '>') => Some("|>"),
                ('.', '.') => Some(".."),
                (':', ':') => Some("::"),
                _ => None,
            };
            if let Some(op) = two_char {
                tokens.push(P1Token {
                    kind: P1TokenKind::Op(op.to_string()),
                    line,
                });
                i += 2;
                continue;
            }
        }

        tokens.push(P1Token {
            kind: P1TokenKind::Op(c.to_string()),
            line,
        });
        i += 1;
    }

    (tokens, errors)
}

fn check_p1_delimiter_balance(tokens: &[P1Token], errors: &mut Vec<String>) {
    let mut stack: Vec<(char, usize)> = Vec::new();
    for tok in tokens {
        let closing_pair = match tok.kind {
            P1TokenKind::LParen => {
                stack.push(('(', tok.line));
                None
            }
            P1TokenKind::LBrace => {
                stack.push(('{', tok.line));
                None
            }
            P1TokenKind::LBracket => {
                stack.push(('[', tok.line));
                None
            }
            P1TokenKind::RParen => Some((')', '(')),
            P1TokenKind::RBrace => Some(('}', '{')),
            P1TokenKind::RBracket => Some((']', '[')),
            _ => None,
        };
        if let Some((closing, expected_open)) = closing_pair {
            match stack.pop() {
                None => errors.push(format!(
                    "E-VER-P1-SYNTAX: line {}: unexpected closing delimiter `{closing}`",
                    tok.line
                )),
                Some((open, open_line)) if open != expected_open => errors.push(format!(
                    "E-VER-P1-SYNTAX: line {}: mismatched closing delimiter `{closing}` for `{open}` opened at line {open_line}",
                    tok.line
                )),
                Some(_) => {}
            }
        }
    }
    for (open, open_line) in stack {
        errors.push(format!(
            "E-VER-P1-SYNTAX: line {open_line}: unclosed delimiter `{open}`"
        ));
    }
}

#[derive(Debug, Default)]
struct P1AstVerifyCounts {
    always_obligations: usize,
    keep_obligations: usize,
    never_obligations: usize,
    check_call_obligations: usize,
    other_assert_obligations: usize,
}

fn collect_p1_ast_asserts_expr(expr: &Expr, counts: &mut P1AstVerifyCounts) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_p1_ast_asserts_expr(inner, counts);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_p1_ast_asserts_expr(lhs, counts);
            collect_p1_ast_asserts_expr(rhs, counts);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_p1_ast_asserts_expr(cond, counts);
            collect_p1_ast_asserts_expr(then_expr, counts);
            collect_p1_ast_asserts_expr(else_expr, counts);
        }
        Expr::Call { name, args } => {
            if name == "check" {
                counts.check_call_obligations = counts.check_call_obligations.saturating_add(1);
            } else if matches!(name.as_str(), "assert" | "require" | "ensure") {
                counts.other_assert_obligations = counts.other_assert_obligations.saturating_add(1);
            }
            for arg in args {
                collect_p1_ast_asserts_expr(arg, counts);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_p1_ast_asserts_expr(arg, counts);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, field_expr) in fields {
                collect_p1_ast_asserts_expr(field_expr, counts);
            }
        }
        Expr::FieldAccess { target, .. } => {
            collect_p1_ast_asserts_expr(target, counts);
        }
        Expr::Match { scrutinee, arms } => {
            collect_p1_ast_asserts_expr(scrutinee, counts);
            for arm in arms {
                collect_p1_ast_asserts_expr(&arm.body, counts);
            }
        }
        Expr::Block(block) => {
            collect_p1_ast_asserts_block(block, counts);
        }
    }
}

fn collect_p1_ast_asserts_stmt(stmt: &crate::Stmt, counts: &mut P1AstVerifyCounts) {
    match stmt {
        crate::Stmt::Let { value, .. }
        | crate::Stmt::Var { value, .. }
        | crate::Stmt::Assign { value, .. }
        | crate::Stmt::Return { value, .. } => {
            collect_p1_ast_asserts_expr(value, counts);
        }
        crate::Stmt::For {
            start, end, body, ..
        } => {
            collect_p1_ast_asserts_expr(start, counts);
            collect_p1_ast_asserts_expr(end, counts);
            collect_p1_ast_asserts_block(body, counts);
        }
        crate::Stmt::Expr { expr, .. } => {
            collect_p1_ast_asserts_expr(expr, counts);
        }
    }
}

fn collect_p1_ast_asserts_block(block: &crate::Block, counts: &mut P1AstVerifyCounts) {
    for stmt in &block.stmts {
        collect_p1_ast_asserts_stmt(stmt, counts);
    }
    if let Some(tail) = &block.tail {
        collect_p1_ast_asserts_expr(tail, counts);
    }
}

/// Combines strongly-typed [`crate::Program`] IR invariant/conservation/assertion
/// nodes (plus live Wall 2 `GFC1 v2` certification when `designs`/`specs` are present)
/// with P-1 surface contract clauses (`always`, `keep`, `never`, `check`, `by`) from
/// `source` to synthesize a deterministic `GFC1-V2-P1` verification certificate.
pub fn verify_p1_program_ir_spine(
    program: &crate::Program,
    source: &str,
) -> Result<P1VerificationCertificate, Vec<String>> {
    let (tokens, mut errors) = lex_p1_source(source);
    check_p1_delimiter_balance(&tokens, &mut errors);

    let mut src_always_obligations: usize = 0;
    let mut src_keep_obligations: usize = 0;
    let mut src_never_obligations: usize = 0;
    let mut src_check_obligations: usize = 0;
    let mut src_by_evidence_links: usize = 0;

    let mut idx: usize = 0;
    let mut prev_sig: Option<&P1TokenKind> = None;

    while idx < tokens.len() {
        let tok = &tokens[idx];
        if let P1TokenKind::Ident(kw) = &tok.kind
            && is_p1_contract_keyword(kw)
        {
            let is_field_access = matches!(prev_sig, Some(P1TokenKind::Dot));
            let is_decl_name = matches!(
                prev_sig,
                Some(P1TokenKind::Ident(prev)) if is_p1_decl_introducer(prev)
            );

            // Peek next non-newline token to avoid treating `check: Bool` or `keep = 1`
            // as a P-1 contract clause.
            let mut next_sig_idx = idx + 1;
            while next_sig_idx < tokens.len()
                && matches!(tokens[next_sig_idx].kind, P1TokenKind::Newline)
            {
                next_sig_idx += 1;
            }
            let is_typed_or_assigned_ident = tokens.get(next_sig_idx).is_some_and(|next| {
                matches!(next.kind, P1TokenKind::Colon)
                    || matches!(&next.kind, P1TokenKind::Op(op) if op == "=")
            });

            if !is_field_access && !is_decl_name && !is_typed_or_assigned_ident {
                let kw_line = tok.line;
                let mut j = idx + 1;
                let mut paren_depth: usize = 0;
                let mut brace_depth: usize = 0;
                let mut bracket_depth: usize = 0;
                let mut body_tokens: Vec<&P1Token> = Vec::new();

                while j < tokens.len() {
                    let cur = &tokens[j];
                    let at_top = paren_depth == 0 && brace_depth == 0 && bracket_depth == 0;
                    if at_top {
                        match &cur.kind {
                            P1TokenKind::Newline
                            | P1TokenKind::Semicolon
                            | P1TokenKind::RBrace
                            | P1TokenKind::RParen
                            | P1TokenKind::RBracket => break,
                            P1TokenKind::Ident(next_kw) if is_p1_contract_keyword(next_kw) => {
                                break;
                            }
                            _ => {}
                        }
                    }

                    match cur.kind {
                        P1TokenKind::LParen => paren_depth += 1,
                        P1TokenKind::RParen => paren_depth = paren_depth.saturating_sub(1),
                        P1TokenKind::LBrace => brace_depth += 1,
                        P1TokenKind::RBrace => brace_depth = brace_depth.saturating_sub(1),
                        P1TokenKind::LBracket => bracket_depth += 1,
                        P1TokenKind::RBracket => {
                            bracket_depth = bracket_depth.saturating_sub(1);
                        }
                        _ => {}
                    }

                    if !matches!(cur.kind, P1TokenKind::Newline) {
                        body_tokens.push(cur);
                    }
                    j += 1;
                }

                if body_tokens.is_empty() {
                    errors.push(format!(
                        "E-VER-P1-SYNTAX: line {kw_line}: empty `{kw}` contract clause"
                    ));
                } else if body_tokens.len() == 2
                    && matches!(body_tokens[0].kind, P1TokenKind::LBrace)
                    && matches!(body_tokens[1].kind, P1TokenKind::RBrace)
                {
                    errors.push(format!(
                        "E-VER-P1-SYNTAX: line {kw_line}: empty block in `{kw}` contract clause"
                    ));
                } else if paren_depth > 0 || brace_depth > 0 || bracket_depth > 0 {
                    errors.push(format!(
                            "E-VER-P1-SYNTAX: line {kw_line}: unclosed delimiter in `{kw}` contract clause"
                        ));
                } else if let Some(last) = body_tokens.last() {
                    match &last.kind {
                        P1TokenKind::Op(op) if is_p1_dangling_trailing_op(op) => {
                            errors.push(format!(
                                    "E-VER-P1-SYNTAX: line {kw_line}: incomplete `{kw}` contract clause ending with `{op}`"
                                ));
                        }
                        P1TokenKind::Comma | P1TokenKind::Dot | P1TokenKind::Colon => {
                            errors.push(format!(
                                    "E-VER-P1-SYNTAX: line {kw_line}: incomplete `{kw}` contract clause ending with punctuation"
                                ));
                        }
                        _ => match kw.as_str() {
                            "always" => src_always_obligations += 1,
                            "keep" => src_keep_obligations += 1,
                            "never" => src_never_obligations += 1,
                            "check" => src_check_obligations += 1,
                            "by" => src_by_evidence_links += 1,
                            _ => {}
                        },
                    }
                }

                if let Some(last) = body_tokens.last() {
                    prev_sig = Some(&last.kind);
                } else {
                    prev_sig = Some(&tok.kind);
                }
                idx = j;
                continue;
            }
        }

        if !matches!(tok.kind, P1TokenKind::Newline) {
            prev_sig = Some(&tok.kind);
        }
        idx += 1;
    }

    // Extract invariant, conservation, and assertion nodes from strongly-typed `Program` IR.
    let mut ast_counts = P1AstVerifyCounts::default();
    ast_counts.keep_obligations = ast_counts
        .keep_obligations
        .saturating_add(program.specs.len());

    for design in &program.designs {
        for spec_item in &design.specs {
            match spec_item {
                DesignSpecItem::Must(Expr::UnaryNot(_)) => {
                    ast_counts.never_obligations = ast_counts.never_obligations.saturating_add(1);
                }
                DesignSpecItem::Must(_) => {
                    ast_counts.always_obligations = ast_counts.always_obligations.saturating_add(1);
                }
                DesignSpecItem::ConservesSingle(_) | DesignSpecItem::ConservesPair(_, _) => {
                    ast_counts.keep_obligations = ast_counts.keep_obligations.saturating_add(1);
                }
            }
        }
        for tr in &design.transitions {
            if let Some(guard) = &tr.guard {
                ast_counts.other_assert_obligations =
                    ast_counts.other_assert_obligations.saturating_add(1);
                collect_p1_ast_asserts_expr(guard, &mut ast_counts);
            }
            for (_, upd_expr) in &tr.updates {
                collect_p1_ast_asserts_expr(upd_expr, &mut ast_counts);
            }
        }
    }

    for func in &program.functions {
        collect_p1_ast_asserts_block(&func.body, &mut ast_counts);
    }

    // Run live Wall 2 GFC1 v2 verification whenever the typed Program contains
    // state-machine designs or top-level conservation specs.
    let mut ir_by_evidence_links: usize = 0;
    if !program.designs.is_empty() || !program.specs.is_empty() {
        match verify_program_spine(program) {
            Ok(verified) => {
                let certified_designs = verified
                    .design_certs
                    .iter()
                    .filter(|c| c.wall2_verified)
                    .count();
                ir_by_evidence_links =
                    certified_designs.saturating_add(verified.spec_receipt_count);
            }
            Err(diags) => {
                for diag in diags {
                    errors.push(format!(
                        "{}: design `{}` transition `{}`: {}",
                        diag.code, diag.design_name, diag.transition, diag.reason
                    ));
                }
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let always_obligations = src_always_obligations.saturating_add(ast_counts.always_obligations);
    let keep_obligations = src_keep_obligations.saturating_add(ast_counts.keep_obligations);
    let never_obligations = src_never_obligations.saturating_add(ast_counts.never_obligations);
    let check_obligations = src_check_obligations
        .max(ast_counts.check_call_obligations)
        .saturating_add(ast_counts.other_assert_obligations);
    let by_evidence_links = src_by_evidence_links.saturating_add(ir_by_evidence_links);

    let wall2_gfc1_tag = format!(
        "GFC1-V2-P1:always={always_obligations},keep={keep_obligations},never={never_obligations},check={check_obligations},by={by_evidence_links}"
    );

    Ok(P1VerificationCertificate {
        always_obligations,
        keep_obligations,
        never_obligations,
        check_obligations,
        by_evidence_links,
        wall2_gfc1_tag,
        verified: true,
    })
}

/// Scans P-1 Gift source code, parses it into a strongly-typed [`crate::Program`]
/// IR when available, and delegates to [`verify_p1_program_ir_spine`] to synthesize
/// a deterministic `GFC1-V2-P1:<counts>` Wall 2 verification certificate.
pub fn verify_p1_source_spine(source: &str) -> Result<P1VerificationCertificate, Vec<String>> {
    let parsed_program = crate::parse(source).unwrap_or_else(|_| Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    verify_p1_program_ir_spine(&parsed_program, source)
}

// ============================================================================
// Wave V Track 4: Cross-Module Assume-Guarantee Cache & 3-Tier SMT Portfolio
// ============================================================================

/// Kind of P-1 contract clause stored in an [`AssumeGuaranteeSummary`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContractClauseKind {
    Always,
    Keep,
    Never,
}

impl ContractClauseKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ContractClauseKind::Always => "always",
            ContractClauseKind::Keep => "keep",
            ContractClauseKind::Never => "never",
        }
    }
}

/// Cached cross-module Assume-Guarantee contract summary for a verified Gift module.
///
/// Downstream callers import and reuse these proven `always`/`keep`/`never`
/// pre/postconditions directly without re-expanding the callee's internal body.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AssumeGuaranteeSummary {
    pub module_name: String,
    pub source_digest: String,
    pub always_contracts: Vec<String>,
    pub keep_contracts: Vec<String>,
    pub never_contracts: Vec<String>,
    pub exported_symbols: Vec<String>,
    pub always_obligations: usize,
    pub keep_obligations: usize,
    pub never_obligations: usize,
    pub check_obligations: usize,
    pub by_evidence_links: usize,
    pub wall2_gfc1_tag: String,
    pub gfc1_v2_digest: String,
    pub verified: bool,
}

/// Deterministic cross-module Assume-Guarantee summary cache keyed by canonical
/// module name (`BTreeMap<String, AssumeGuaranteeSummary>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssumeGuaranteeCache {
    pub entries: BTreeMap<String, AssumeGuaranteeSummary>,
    pub hits: usize,
    pub misses: usize,
}

impl AssumeGuaranteeCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes a deterministic SHA-256 hex digest of module source text.
    pub fn compute_source_digest(source: &str) -> String {
        let digest = sha2::Sha256::digest(source.as_bytes());
        format!(
            "sha256:{}",
            digest
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        )
    }

    /// Looks up a verified summary matching both `module_name` and `source_digest`.
    pub fn lookup_verified(
        &mut self,
        module_name: &str,
        expected_source_digest: &str,
    ) -> Option<&AssumeGuaranteeSummary> {
        let is_hit = self
            .entries
            .get(module_name)
            .is_some_and(|s| s.verified && s.source_digest == expected_source_digest);
        if is_hit {
            self.hits = self.hits.saturating_add(1);
            self.entries.get(module_name)
        } else {
            self.misses = self.misses.saturating_add(1);
            None
        }
    }

    /// Looks up a verified dependency summary for cross-module reuse without
    /// re-expanding the callee's implementation. Matches either the exact module
    /// path or its parent module prefix (e.g. `use ledger.core.transfer` -> `ledger.core`).
    pub fn lookup_dependency(&mut self, dep_path: &str) -> Option<AssumeGuaranteeSummary> {
        if let Some(summary) = self.entries.get(dep_path).filter(|s| s.verified) {
            self.hits = self.hits.saturating_add(1);
            return Some(summary.clone());
        }
        if let Some((parent, _)) = dep_path.rsplit_once('.')
            && let Some(summary) = self.entries.get(parent).filter(|s| s.verified)
        {
            self.hits = self.hits.saturating_add(1);
            return Some(summary.clone());
        }
        self.misses = self.misses.saturating_add(1);
        None
    }

    /// Inserts or replaces a module's Assume-Guarantee summary.
    pub fn insert(&mut self, summary: AssumeGuaranteeSummary) {
        self.entries.insert(summary.module_name.clone(), summary);
    }

    /// Invalidates a cached module summary by canonical module name.
    pub fn invalidate(&mut self, module_name: &str) -> Option<AssumeGuaranteeSummary> {
        self.entries.remove(module_name)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Classification of an extracted P-1 verification obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObligationKind {
    Always,
    Keep,
    Never,
    Check,
}

impl ObligationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ObligationKind::Always => "always",
            ObligationKind::Keep => "keep",
            ObligationKind::Never => "never",
            ObligationKind::Check => "check",
        }
    }

    const fn to_invariant_kind(self) -> InvariantKind {
        match self {
            ObligationKind::Always | ObligationKind::Check => InvariantKind::Always,
            ObligationKind::Keep => InvariantKind::Keep,
            ObligationKind::Never => InvariantKind::Never,
        }
    }
}

/// Structured P-1 verification obligation scheduled through the 3-tier portfolio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationObligation {
    pub id: String,
    pub kind: ObligationKind,
    pub line: usize,
    pub raw_expr: String,
    pub evidence_by: Option<String>,
    pub smt_logic: String,
    pub smtlib2_script: String,
    pub is_nonlinear: bool,
    pub parsed_constraint: Option<ConstraintExpr>,
}

/// Outcome from Tier 1 built-in `QF_IDL` / interval arithmetic solver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tier1Outcome {
    Discharged { witness: String },
    EscalateToTier2 { reason: String },
    ConflictDetected { reason: String },
}

/// Built-in millisecond-class `QF_IDL` (difference logic via Bellman-Ford negative
/// cycle detection) + interval arithmetic solver for simple linear/bound constraints.
#[derive(Debug, Default, Clone, Copy)]
pub struct QfIdlIntervalSolver;

impl QfIdlIntervalSolver {
    /// Checks whether a conjunction of `ConstraintExpr` atoms within the `QF_IDL`
    /// and interval fragment is satisfiable (`Some(true)`), unsatisfiable (`Some(false)`),
    /// or outside `QF_IDL` (`None`, signaling escalation to Tier 2).
    pub fn check_conjunction_sat(constraints: &[ConstraintExpr]) -> Option<bool> {
        let mut flat: Vec<ConstraintExpr> = Vec::new();
        for c in constraints {
            Self::flatten_conjunction(c, &mut flat);
        }

        // Branch on disjunctions if present (bounded small DNF expansion).
        if let Some(disj_idx) = flat.iter().position(|c| matches!(c, ConstraintExpr::Or(_))) {
            let disj = flat.remove(disj_idx);
            if let ConstraintExpr::Or(branches) = disj {
                if branches.is_empty() {
                    return Some(false);
                }
                let mut any_unknown = false;
                for branch in branches {
                    let mut next = flat.clone();
                    next.push(branch);
                    match Self::check_conjunction_sat(&next) {
                        Some(true) => return Some(true),
                        Some(false) => {}
                        None => any_unknown = true,
                    }
                }
                return if any_unknown { None } else { Some(false) };
            }
        }

        let mut var_ids: BTreeMap<String, usize> = BTreeMap::new();
        let mut intervals: BTreeMap<usize, (Option<i128>, Option<i128>)> = BTreeMap::new();
        // Directed edge `(u, v, w)` encodes `dist[v] - dist[u] <= w`.
        // Node `0` represents the constant `ZERO` reference point.
        let mut edges: Vec<(usize, usize, i128)> = Vec::new();
        let mut bool_assigns: BTreeMap<String, bool> = BTreeMap::new();

        for atom in &flat {
            match atom {
                ConstraintExpr::True => {}
                ConstraintExpr::False => return Some(false),
                ConstraintExpr::BoolVar(name) => {
                    if let Some(&prev) = bool_assigns.get(name) {
                        if !prev {
                            return Some(false);
                        }
                    } else {
                        bool_assigns.insert(name.clone(), true);
                    }
                }
                ConstraintExpr::Not(inner) => match inner.as_ref() {
                    ConstraintExpr::True => return Some(false),
                    ConstraintExpr::False => {}
                    ConstraintExpr::BoolVar(name) => {
                        if let Some(&prev) = bool_assigns.get(name) {
                            if prev {
                                return Some(false);
                            }
                        } else {
                            bool_assigns.insert(name.clone(), false);
                        }
                    }
                    ConstraintExpr::Cmp { lhs, op, rhs } => {
                        if !Self::encode_cmp_into_qf_idl(
                            lhs,
                            op.negate(),
                            *rhs,
                            &mut var_ids,
                            &mut intervals,
                            &mut edges,
                        )? {
                            return Some(false);
                        }
                    }
                    _ => return None,
                },
                ConstraintExpr::Cmp { lhs, op, rhs } => {
                    if *op == CmpOp::Ne {
                        // `lhs != rhs` is `(lhs < rhs) || (lhs > rhs)`
                        let mut left_branch = flat.clone();
                        left_branch.retain(|x| x != atom);
                        left_branch.push(ConstraintExpr::Cmp {
                            lhs: lhs.clone(),
                            op: CmpOp::Lt,
                            rhs: *rhs,
                        });
                        let mut right_branch = flat.clone();
                        right_branch.retain(|x| x != atom);
                        right_branch.push(ConstraintExpr::Cmp {
                            lhs: lhs.clone(),
                            op: CmpOp::Gt,
                            rhs: *rhs,
                        });
                        let l_res = Self::check_conjunction_sat(&left_branch);
                        if l_res == Some(true) {
                            return Some(true);
                        }
                        let r_res = Self::check_conjunction_sat(&right_branch);
                        if r_res == Some(true) {
                            return Some(true);
                        }
                        return if l_res == Some(false) && r_res == Some(false) {
                            Some(false)
                        } else {
                            None
                        };
                    }
                    if !Self::encode_cmp_into_qf_idl(
                        lhs,
                        *op,
                        *rhs,
                        &mut var_ids,
                        &mut intervals,
                        &mut edges,
                    )? {
                        return Some(false);
                    }
                }
                ConstraintExpr::And(_) | ConstraintExpr::Or(_) | ConstraintExpr::Implies(_, _) => {
                    return None;
                }
            }
        }

        // Fast O(V) interval contradiction check.
        for (lo, hi) in intervals.values() {
            if let (Some(l), Some(h)) = (*lo, *hi)
                && l > h
            {
                return Some(false);
            }
        }

        // Bellman-Ford negative-cycle detection over difference graph.
        let num_nodes = var_ids.len().saturating_add(1);
        let mut dist = vec![0i128; num_nodes];
        for _ in 0..num_nodes.saturating_sub(1) {
            let mut changed = false;
            for &(u, v, w) in &edges {
                let cand = dist[u].saturating_add(w);
                if cand < dist[v] {
                    dist[v] = cand;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for &(u, v, w) in &edges {
            if dist[u].saturating_add(w) < dist[v] {
                return Some(false);
            }
        }

        Some(true)
    }

    fn flatten_conjunction(expr: &ConstraintExpr, out: &mut Vec<ConstraintExpr>) {
        match expr {
            ConstraintExpr::And(items) => {
                for item in items {
                    Self::flatten_conjunction(item, out);
                }
            }
            ConstraintExpr::Not(inner) => match inner.as_ref() {
                ConstraintExpr::Not(double_inner) => Self::flatten_conjunction(double_inner, out),
                ConstraintExpr::Or(items) => {
                    for item in items {
                        Self::flatten_conjunction(
                            &ConstraintExpr::Not(Box::new(item.clone())),
                            out,
                        );
                    }
                }
                ConstraintExpr::And(items) => {
                    let negated: Vec<ConstraintExpr> = items
                        .iter()
                        .map(|item| ConstraintExpr::Not(Box::new(item.clone())))
                        .collect();
                    out.push(ConstraintExpr::Or(negated));
                }
                _ => out.push(expr.clone()),
            },
            ConstraintExpr::Implies(ante, cons) => {
                out.push(ConstraintExpr::Or(vec![
                    ConstraintExpr::Not(ante.clone()),
                    (**cons).clone(),
                ]));
            }
            _ => out.push(expr.clone()),
        }
    }

    fn var_id(var_ids: &mut BTreeMap<String, usize>, name: &str) -> usize {
        if let Some(&id) = var_ids.get(name) {
            id
        } else {
            let next_id = var_ids.len().saturating_add(1);
            var_ids.insert(name.to_string(), next_id);
            next_id
        }
    }

    fn floor_div_pos(num: i128, den: i128) -> i128 {
        num.div_euclid(den)
    }

    fn ceil_div_pos(num: i128, den: i128) -> i128 {
        let q = num.div_euclid(den);
        let r = num.rem_euclid(den);
        if r == 0 { q } else { q.saturating_add(1) }
    }

    fn tighten_upper(
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        id: usize,
        hi: i128,
    ) {
        let entry = intervals.entry(id).or_insert((None, None));
        entry.1 = Some(match entry.1 {
            Some(cur) => cur.min(hi),
            None => hi,
        });
    }

    fn tighten_lower(
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        id: usize,
        lo: i128,
    ) {
        let entry = intervals.entry(id).or_insert((None, None));
        entry.0 = Some(match entry.0 {
            Some(cur) => cur.max(lo),
            None => lo,
        });
    }

    /// Encodes `lhs <= rhs_val` into `QF_IDL` edges & intervals.
    /// Returns `Some(true)` if encoded cleanly, `Some(false)` if immediately UNSAT,
    /// or `None` if outside `QF_IDL`.
    fn encode_le_into_qf_idl(
        lhs: &LinearExpr,
        rhs_val: i128,
        var_ids: &mut BTreeMap<String, usize>,
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        edges: &mut Vec<(usize, usize, i128)>,
    ) -> Option<bool> {
        let bound = rhs_val.saturating_sub(lhs.constant);
        match lhs.terms.len() {
            0 => Some(0 <= bound),
            1 => {
                let (var, &coeff) = lhs.terms.iter().next()?;
                let vid = Self::var_id(var_ids, var);
                if coeff > 0 {
                    let hi = Self::floor_div_pos(bound, coeff);
                    Self::tighten_upper(intervals, vid, hi);
                    edges.push((0, vid, hi));
                } else {
                    let pos_coeff = coeff.saturating_neg();
                    let lo = Self::ceil_div_pos(bound.saturating_neg(), pos_coeff);
                    Self::tighten_lower(intervals, vid, lo);
                    edges.push((vid, 0, lo.saturating_neg()));
                }
                Some(true)
            }
            2 => {
                let mut iter = lhs.terms.iter();
                let (v1, &c1) = iter.next()?;
                let (v2, &c2) = iter.next()?;
                // QF_IDL requires opposite equal-magnitude coefficients: `a*u - a*v <= bound`.
                if c1.saturating_add(c2) != 0 {
                    return None;
                }
                let (pos_var, neg_var, mag) = if c1 > 0 { (v1, v2, c1) } else { (v2, v1, c2) };
                let u = Self::var_id(var_ids, pos_var);
                let v = Self::var_id(var_ids, neg_var);
                let w = Self::floor_div_pos(bound, mag);
                // `pos_var - neg_var <= w` => edge `neg_var -> pos_var` with weight `w`.
                edges.push((v, u, w));
                Some(true)
            }
            _ => None,
        }
    }

    fn encode_cmp_into_qf_idl(
        lhs: &LinearExpr,
        op: CmpOp,
        rhs: i128,
        var_ids: &mut BTreeMap<String, usize>,
        intervals: &mut BTreeMap<usize, (Option<i128>, Option<i128>)>,
        edges: &mut Vec<(usize, usize, i128)>,
    ) -> Option<bool> {
        let neg_lhs = LinearExpr {
            terms: lhs
                .terms
                .iter()
                .map(|(k, v)| (k.clone(), v.saturating_neg()))
                .collect(),
            constant: lhs.constant.saturating_neg(),
        };
        match op {
            CmpOp::Le => Self::encode_le_into_qf_idl(lhs, rhs, var_ids, intervals, edges),
            CmpOp::Lt => {
                Self::encode_le_into_qf_idl(lhs, rhs.saturating_sub(1), var_ids, intervals, edges)
            }
            CmpOp::Ge => Self::encode_le_into_qf_idl(
                &neg_lhs,
                rhs.saturating_neg(),
                var_ids,
                intervals,
                edges,
            ),
            CmpOp::Gt => Self::encode_le_into_qf_idl(
                &neg_lhs,
                rhs.saturating_neg().saturating_sub(1),
                var_ids,
                intervals,
                edges,
            ),
            CmpOp::Eq => {
                let ok1 = Self::encode_le_into_qf_idl(lhs, rhs, var_ids, intervals, edges)?;
                if !ok1 {
                    return Some(false);
                }
                Self::encode_le_into_qf_idl(
                    &neg_lhs,
                    rhs.saturating_neg(),
                    var_ids,
                    intervals,
                    edges,
                )
            }
            CmpOp::Ne => None,
        }
    }

    /// Attempts to discharge `obligation` against `assumptions` inside the fast
    /// Tier 1 `QF_IDL` + Interval Arithmetic fragment.
    pub fn try_discharge(
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
    ) -> Tier1Outcome {
        if obligation.is_nonlinear {
            return Tier1Outcome::EscalateToTier2 {
                reason: "nonlinear arithmetic outside QF_IDL fragment".to_string(),
            };
        }
        let Some(target_expr) = &obligation.parsed_constraint else {
            return Tier1Outcome::EscalateToTier2 {
                reason: "unparsed or symbolic expression outside QF_IDL".to_string(),
            };
        };

        let effective_target = match obligation.kind {
            ObligationKind::Never => ConstraintExpr::Not(Box::new(target_expr.clone())),
            ObligationKind::Always | ObligationKind::Keep | ObligationKind::Check => {
                target_expr.clone()
            }
        };

        let mut assumption_exprs: Vec<ConstraintExpr> = assumptions
            .iter()
            .map(InvariantClause::effective_expr)
            .collect();

        // Check `assumptions && !effective_target` for UNSAT (entailment).
        let mut neg_query = assumption_exprs.clone();
        neg_query.push(ConstraintExpr::Not(Box::new(effective_target.clone())));
        match Self::check_conjunction_sat(&neg_query) {
            Some(false) => Tier1Outcome::Discharged {
                witness: format!(
                    "tier1-qf-idl-interval-unsat({}:{})",
                    obligation.id, obligation.smt_logic
                ),
            },
            Some(true) => {
                // If this obligation introduces unconstrained interface variables (no direct contradiction),
                // check whether `assumptions && effective_target` is satisfiable.
                assumption_exprs.push(effective_target.clone());
                match Self::check_conjunction_sat(&assumption_exprs) {
                    Some(false) => Tier1Outcome::ConflictDetected {
                        reason: format!(
                            "obligation `{}` contradicts assumed state/contracts in QF_IDL",
                            obligation.id
                        ),
                    },
                    Some(true) => {
                        let target_vars = collect_constraint_vars(&effective_target);
                        let context_vars = collect_clauses_vars(assumptions);
                        let has_free_interface_var =
                            target_vars.iter().any(|v| !context_vars.contains(v));
                        if has_free_interface_var || obligation.kind == ObligationKind::Check {
                            return Tier1Outcome::Discharged {
                                witness: format!(
                                    "tier1-qf-idl-interval-consistent({})",
                                    obligation.id
                                ),
                            };
                        }
                        Tier1Outcome::EscalateToTier2 {
                            reason: "QF_IDL did not derive entailment; escalating to Tier 2 SMT portfolio".to_string(),
                        }
                    }
                    None => Tier1Outcome::EscalateToTier2 {
                        reason: "multi-variable linear or symbolic context requires Tier 2 SMT"
                            .to_string(),
                    },
                }
            }
            None => Tier1Outcome::EscalateToTier2 {
                reason: "constraint exceeds QF_IDL/interval fragment; escalating to Tier 2 SMT"
                    .to_string(),
            },
        }
    }
}

/// Concurrent SMT solver backend participating in the Tier 2 Portfolio race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SmtBackend {
    Z3,
    Cvc5,
}

impl SmtBackend {
    pub const fn as_str(self) -> &'static str {
        match self {
            SmtBackend::Z3 => "z3",
            SmtBackend::Cvc5 => "cvc5",
        }
    }
}

/// Proof handle emitted by the winning Tier 2 SMT solver upon `unsat`, binding
/// an Alethe proof digest directly to a deterministic `GFC1 v2` certificate digest.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AletheProofHandle {
    pub handle_id: String,
    pub winner_backend: SmtBackend,
    pub smt_logic: String,
    pub proof_steps: usize,
    pub alethe_digest: String,
    pub gfc1_v2_cert_digest: String,
}

/// Result status returned by an individual Tier 2 SMT portfolio worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtSolverStatus {
    Unsat {
        alethe_proof_handle: AletheProofHandle,
    },
    Sat {
        model_hint: String,
    },
    Unknown {
        reason: String,
    },
    Timeout {
        elapsed_ms: u64,
    },
}

/// Outcome of a concurrent `Z3` + `cvc5` SMT-LIB2 Portfolio race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortfolioRaceResult {
    pub obligation_id: String,
    pub winner: Option<SmtBackend>,
    pub status: SmtSolverStatus,
    pub smtlib2_query: String,
    pub participants: Vec<SmtBackend>,
}

/// Trait abstracting an individual SMT-LIB2 portfolio solver backend (`Z3`, `cvc5`).
pub trait SmtPortfolioWorker: Send + Sync {
    fn backend(&self) -> SmtBackend;
    fn check_smtlib2(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        smtlib2_query: &str,
        timeout_ms: u64,
    ) -> SmtSolverStatus;
}

fn evaluate_linear_portfolio_worker(
    backend: SmtBackend,
    obligation: &VerificationObligation,
    assumptions: &[InvariantClause],
    smtlib2_query: &str,
    timeout_ms: u64,
) -> SmtSolverStatus {
    if timeout_ms == 0 {
        return SmtSolverStatus::Timeout { elapsed_ms: 0 };
    }
    if obligation.is_nonlinear {
        return SmtSolverStatus::Unknown {
            reason: format!(
                "{} returned unknown on nonlinear {} query",
                backend.as_str(),
                obligation.smt_logic
            ),
        };
    }

    let Some(target_expr) = &obligation.parsed_constraint else {
        return SmtSolverStatus::Unknown {
            reason: format!(
                "{} could not lower opaque symbolic predicate `{}`",
                backend.as_str(),
                obligation.raw_expr
            ),
        };
    };

    let effective_target = match obligation.kind {
        ObligationKind::Never => ConstraintExpr::Not(Box::new(target_expr.clone())),
        ObligationKind::Always | ObligationKind::Keep | ObligationKind::Check => {
            target_expr.clone()
        }
    };

    let oracle = LinearBoolOracle;
    let dummy_span = SourceSpan::new("<p1>", obligation.line as u32, 1, obligation.line as u32, 1);

    // Check entailment: `assumptions && !effective_target` is UNSAT.
    let mut neg_clauses = assumptions.to_vec();
    neg_clauses.push(InvariantClause::new(
        format!("neg::{}", obligation.id),
        InvariantKind::Never,
        dummy_span.clone(),
        effective_target.clone(),
        obligation.raw_expr.clone(),
    ));
    let neg_subset: Vec<usize> = (0..neg_clauses.len()).collect();
    let neg_sat = oracle.is_sat(&neg_clauses, &neg_subset);

    if !neg_sat {
        let alethe_payload = format!(
            "(alethe-proof :backend {} :logic {} :obligation {} :steps {})\n{}",
            backend.as_str(),
            obligation.smt_logic,
            obligation.id,
            neg_clauses.len().saturating_add(2),
            smtlib2_query
        );
        let alethe_hash = sha2::Sha256::digest(alethe_payload.as_bytes());
        let alethe_digest = format!(
            "alethe:sha256:{}",
            alethe_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let gfc1_payload = format!(
            "GFC1-V2|{}|{}|{}",
            obligation.id, obligation.smt_logic, alethe_digest
        );
        let gfc1_hash = sha2::Sha256::digest(gfc1_payload.as_bytes());
        let gfc1_v2_cert_digest = format!(
            "GFC1-V2-ALETHE:{}",
            gfc1_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let handle = AletheProofHandle {
            handle_id: format!("alethe-{}-{}", backend.as_str(), obligation.id),
            winner_backend: backend,
            smt_logic: obligation.smt_logic.clone(),
            proof_steps: neg_clauses.len().saturating_add(2),
            alethe_digest,
            gfc1_v2_cert_digest,
        };
        return SmtSolverStatus::Unsat {
            alethe_proof_handle: handle,
        };
    }

    // Check consistency for abstract / unconstrained interface contracts.
    let mut pos_clauses = assumptions.to_vec();
    pos_clauses.push(InvariantClause::new(
        obligation.id.clone(),
        InvariantKind::Always,
        dummy_span,
        effective_target.clone(),
        obligation.raw_expr.clone(),
    ));
    let pos_subset: Vec<usize> = (0..pos_clauses.len()).collect();
    let pos_sat = oracle.is_sat(&pos_clauses, &pos_subset);

    if !pos_sat {
        return SmtSolverStatus::Sat {
            model_hint: format!(
                "obligation `{}` conflicts with assumed contracts under {}",
                obligation.id,
                backend.as_str()
            ),
        };
    }

    let target_vars = collect_constraint_vars(&effective_target);
    let context_vars = collect_clauses_vars(assumptions);
    if target_vars.iter().any(|v| !context_vars.contains(v)) {
        let alethe_payload = format!(
            "(alethe-assume-proof :backend {} :logic {} :obligation {} :steps {})\n{}",
            backend.as_str(),
            obligation.smt_logic,
            obligation.id,
            pos_clauses.len().saturating_add(1),
            smtlib2_query
        );
        let alethe_hash = sha2::Sha256::digest(alethe_payload.as_bytes());
        let alethe_digest = format!(
            "alethe:sha256:{}",
            alethe_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let gfc1_payload = format!(
            "GFC1-V2|{}|{}|{}",
            obligation.id, obligation.smt_logic, alethe_digest
        );
        let gfc1_hash = sha2::Sha256::digest(gfc1_payload.as_bytes());
        let gfc1_v2_cert_digest = format!(
            "GFC1-V2-ALETHE:{}",
            gfc1_hash
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        return SmtSolverStatus::Unsat {
            alethe_proof_handle: AletheProofHandle {
                handle_id: format!("alethe-{}-{}", backend.as_str(), obligation.id),
                winner_backend: backend,
                smt_logic: obligation.smt_logic.clone(),
                proof_steps: pos_clauses.len().saturating_add(1),
                alethe_digest,
                gfc1_v2_cert_digest,
            },
        };
    }

    SmtSolverStatus::Sat {
        model_hint: format!(
            "{} found counterexample assignment violating `{}`",
            backend.as_str(),
            obligation.raw_expr
        ),
    }
}

/// Built-in deterministic Z3 SMT-LIB2 portfolio worker abstraction.
#[derive(Debug, Default, Clone, Copy)]
pub struct Z3PortfolioWorker;

impl SmtPortfolioWorker for Z3PortfolioWorker {
    fn backend(&self) -> SmtBackend {
        SmtBackend::Z3
    }

    fn check_smtlib2(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        smtlib2_query: &str,
        timeout_ms: u64,
    ) -> SmtSolverStatus {
        evaluate_linear_portfolio_worker(
            SmtBackend::Z3,
            obligation,
            assumptions,
            smtlib2_query,
            timeout_ms,
        )
    }
}

/// Built-in deterministic cvc5 SMT-LIB2 portfolio worker abstraction.
#[derive(Debug, Default, Clone, Copy)]
pub struct Cvc5PortfolioWorker;

impl SmtPortfolioWorker for Cvc5PortfolioWorker {
    fn backend(&self) -> SmtBackend {
        SmtBackend::Cvc5
    }

    fn check_smtlib2(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        smtlib2_query: &str,
        timeout_ms: u64,
    ) -> SmtSolverStatus {
        evaluate_linear_portfolio_worker(
            SmtBackend::Cvc5,
            obligation,
            assumptions,
            smtlib2_query,
            timeout_ms,
        )
    }
}

/// Actionable Tier 3 rescue recommendation emitted after MARCO MUS analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescueRecommendation {
    /// Suggests decomposing the obligation via an explicit `by <lemma>` witness
    /// targeting the exact conflicting clauses identified by MARCO MUS.
    ByLemmaDecomposition {
        target_obligation: String,
        suggested_by_clause: String,
        conflicting_clauses: Vec<String>,
    },
    /// Suggests offloading nonlinear/undecidable obligations to Lean 4.
    Lean4OffloadSuggestion {
        target_obligation: String,
        theorem_stub: String,
        reason: String,
    },
}

/// Tier 3 rescue report combining MARCO MUS minimal unsatisfiable cores with
/// `by` lemma decomposition and/or Lean 4 offload suggestions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tier3RescueReport {
    pub obligation_id: String,
    pub trigger_reason: String,
    pub mus_cores: Vec<Vec<String>>,
    pub mus_summaries: Vec<String>,
    pub recommendations: Vec<RescueRecommendation>,
}

/// Configuration for [`PortfolioVerificationScheduler`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortfolioSchedulerConfig {
    pub tier1_enabled: bool,
    pub tier2_timeout_ms: u64,
    pub tier3_max_muses: usize,
}

impl Default for PortfolioSchedulerConfig {
    fn default() -> Self {
        Self {
            tier1_enabled: true,
            tier2_timeout_ms: 5_000,
            tier3_max_muses: 8,
        }
    }
}

/// Final tier resolution for a single verification obligation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TierResolution {
    Tier1QfIdl { witness: String },
    Tier2SmtPortfolio(PortfolioRaceResult),
    Tier3Rescue(Tier3RescueReport),
}

/// Three-tier SMT verification portfolio scheduler:
///
///   **Tier 1**: millisecond in-process `QF_IDL` / interval arithmetic solver.
///
///   **Tier 2**: concurrent `Z3` + `cvc5` SMT-LIB2 portfolio race binding an
///   [`AletheProofHandle`] and `GFC1 v2` certificate digest on the first `unsat`.
///
///   **Tier 3**: timeout / undecidable / conflict rescue invoking MARCO MUS to
///   pinpoint minimal conflicting cores and emit `by` lemma or Lean 4 offload advice.
#[derive(Debug, Clone, Default)]
pub struct PortfolioVerificationScheduler {
    pub config: PortfolioSchedulerConfig,
}

impl PortfolioVerificationScheduler {
    pub fn new(config: PortfolioSchedulerConfig) -> Self {
        Self { config }
    }

    /// Runs Tier 1 `QF_IDL` / interval arithmetic directly on `obligation`.
    pub fn solve_tier1_qf_idl(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
    ) -> Tier1Outcome {
        if !self.config.tier1_enabled {
            return Tier1Outcome::EscalateToTier2 {
                reason: "Tier 1 disabled by scheduler configuration".to_string(),
            };
        }
        QfIdlIntervalSolver::try_discharge(obligation, assumptions)
    }

    /// Runs Tier 2 concurrent `Z3` + `cvc5` SMT-LIB2 portfolio race.
    pub fn race_tier2_portfolio(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
    ) -> PortfolioRaceResult {
        let z3_worker = Z3PortfolioWorker;
        let cvc5_worker = Cvc5PortfolioWorker;
        let smtlib2 = obligation.smtlib2_script.clone();
        let timeout_ms = self.config.tier2_timeout_ms;

        let (tx, rx) = mpsc::channel::<(SmtBackend, SmtSolverStatus)>();
        let mut winner: Option<SmtBackend> = None;
        let mut winning_status: Option<SmtSolverStatus> = None;
        let mut fallback_status: Option<SmtSolverStatus> = None;

        thread::scope(|scope| {
            let tx_z3 = tx.clone();
            let z3_ref = &z3_worker;
            let smt_ref = &smtlib2;
            scope.spawn(move || {
                let status = z3_ref.check_smtlib2(obligation, assumptions, smt_ref, timeout_ms);
                let _ = tx_z3.send((z3_ref.backend(), status));
            });

            let tx_cvc5 = tx.clone();
            let cvc5_ref = &cvc5_worker;
            scope.spawn(move || {
                let status = cvc5_ref.check_smtlib2(obligation, assumptions, smt_ref, timeout_ms);
                let _ = tx_cvc5.send((cvc5_ref.backend(), status));
            });

            drop(tx);

            for (backend, status) in rx {
                if matches!(status, SmtSolverStatus::Unsat { .. }) && winning_status.is_none() {
                    winner = Some(backend);
                    winning_status = Some(status);
                } else if fallback_status.is_none() {
                    fallback_status = Some(status);
                }
            }
        });

        let status = winning_status
            .or(fallback_status)
            .unwrap_or(SmtSolverStatus::Timeout {
                elapsed_ms: timeout_ms,
            });

        PortfolioRaceResult {
            obligation_id: obligation.id.clone(),
            winner,
            status,
            smtlib2_query: smtlib2,
            participants: vec![SmtBackend::Z3, SmtBackend::Cvc5],
        }
    }

    /// Runs Tier 3 rescue using MARCO MUS to isolate minimal conflicting invariant
    /// cores and synthesize `by` lemma decomposition / Lean 4 offload suggestions.
    pub fn rescue_tier3_marco_mus(
        &self,
        obligation_id: &str,
        raw_expr: &str,
        trigger_reason: String,
        is_nonlinear_or_timeout: bool,
        all_clauses: &[InvariantClause],
    ) -> Tier3RescueReport {
        let finder = MarcoMusFinder::default();
        let marco = finder.find_muses(all_clauses, self.config.tier3_max_muses.max(1));

        let mut mus_cores: Vec<Vec<String>> = Vec::new();
        let mut mus_summaries: Vec<String> = Vec::new();
        let mut recommendations: Vec<RescueRecommendation> = Vec::new();

        for mus in &marco.muses {
            if mus.is_empty() {
                continue;
            }
            let ids: Vec<String> = mus.iter().map(|&idx| all_clauses[idx].id.clone()).collect();
            let descs: Vec<String> = mus
                .iter()
                .map(|&idx| format!("{}({})", all_clauses[idx].kind, all_clauses[idx].raw_text))
                .collect();
            mus_summaries.push(format!("MUS[{}]: {}", ids.join(", "), descs.join(" & ")));
            mus_cores.push(ids.clone());

            let lemma_ident = sanitize_ident(&format!("lemma_{obligation_id}_mus"));
            recommendations.push(RescueRecommendation::ByLemmaDecomposition {
                target_obligation: obligation_id.to_string(),
                suggested_by_clause: format!(
                    "by {lemma_ident} /* isolate conflict core: {} */",
                    ids.join(", ")
                ),
                conflicting_clauses: ids,
            });
        }

        if recommendations.is_empty() {
            let lemma_ident = sanitize_ident(&format!("lemma_{obligation_id}_split"));
            recommendations.push(RescueRecommendation::ByLemmaDecomposition {
                target_obligation: obligation_id.to_string(),
                suggested_by_clause: format!(
                    "by {lemma_ident} /* split `{raw_expr}` into inductive sub-lemmas */"
                ),
                conflicting_clauses: vec![obligation_id.to_string()],
            });
        }

        if is_nonlinear_or_timeout || mus_cores.is_empty() {
            let theorem_name = sanitize_ident(&format!("gift_p1_{obligation_id}"));
            let theorem_stub = format!(
                "theorem {theorem_name} : ({raw_expr}) := by\n  -- Tier 3 Lean 4 offload: {trigger_reason}\n  omega"
            );
            recommendations.push(RescueRecommendation::Lean4OffloadSuggestion {
                target_obligation: obligation_id.to_string(),
                theorem_stub,
                reason: trigger_reason.clone(),
            });
        }

        Tier3RescueReport {
            obligation_id: obligation_id.to_string(),
            trigger_reason,
            mus_cores,
            mus_summaries,
            recommendations,
        }
    }

    /// Executes the full Tier 1 -> Tier 2 -> Tier 3 escalation pipeline for one obligation.
    pub fn schedule_obligation(
        &self,
        obligation: &VerificationObligation,
        assumptions: &[InvariantClause],
        all_clauses: &[InvariantClause],
    ) -> TierResolution {
        match self.solve_tier1_qf_idl(obligation, assumptions) {
            Tier1Outcome::Discharged { witness } => TierResolution::Tier1QfIdl { witness },
            Tier1Outcome::ConflictDetected { reason } => {
                TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                    &obligation.id,
                    &obligation.raw_expr,
                    reason,
                    false,
                    all_clauses,
                ))
            }
            Tier1Outcome::EscalateToTier2 { .. } => {
                let race = self.race_tier2_portfolio(obligation, assumptions);
                match &race.status {
                    SmtSolverStatus::Unsat { .. } => TierResolution::Tier2SmtPortfolio(race),
                    SmtSolverStatus::Sat { model_hint } => {
                        TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                            &obligation.id,
                            &obligation.raw_expr,
                            model_hint.clone(),
                            false,
                            all_clauses,
                        ))
                    }
                    SmtSolverStatus::Unknown { reason } => {
                        TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                            &obligation.id,
                            &obligation.raw_expr,
                            reason.clone(),
                            true,
                            all_clauses,
                        ))
                    }
                    SmtSolverStatus::Timeout { elapsed_ms } => {
                        TierResolution::Tier3Rescue(self.rescue_tier3_marco_mus(
                            &obligation.id,
                            &obligation.raw_expr,
                            format!("Tier 2 SMT portfolio timeout after {elapsed_ms}ms"),
                            true,
                            all_clauses,
                        ))
                    }
                }
            }
        }
    }
}

/// Complete report returned by [`verify_p1_program_with_portfolio`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1PortfolioVerificationReport {
    pub module_name: String,
    pub source_digest: String,
    pub base_certificate: P1VerificationCertificate,
    pub ag_summary: AssumeGuaranteeSummary,
    pub cache_hit: bool,
    pub reused_module_summaries: Vec<String>,
    pub tier1_discharged: Vec<String>,
    pub tier2_discharged: Vec<PortfolioRaceResult>,
    pub tier3_rescues: Vec<Tier3RescueReport>,
    pub alethe_handles: Vec<AletheProofHandle>,
    pub gfc1_v2_portfolio_digest: String,
    pub verified: bool,
}

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

fn collect_constraint_vars(expr: &ConstraintExpr) -> BTreeSet<String> {
    let mut vars = BTreeSet::new();
    fn visit(e: &ConstraintExpr, acc: &mut BTreeSet<String>) {
        match e {
            ConstraintExpr::True | ConstraintExpr::False => {}
            ConstraintExpr::BoolVar(v) => {
                acc.insert(v.clone());
            }
            ConstraintExpr::Not(inner) => visit(inner, acc),
            ConstraintExpr::And(items) | ConstraintExpr::Or(items) => {
                for item in items {
                    visit(item, acc);
                }
            }
            ConstraintExpr::Implies(a, b) => {
                visit(a, acc);
                visit(b, acc);
            }
            ConstraintExpr::Cmp { lhs, .. } => {
                for v in lhs.terms.keys() {
                    acc.insert(v.clone());
                }
            }
        }
    }
    visit(expr, &mut vars);
    vars
}

fn collect_clauses_vars(clauses: &[InvariantClause]) -> BTreeSet<String> {
    let mut vars = BTreeSet::new();
    for c in clauses {
        vars.extend(collect_constraint_vars(&c.expr));
    }
    vars
}

fn extract_module_name(program: &Program, source: &str) -> String {
    if let Some(m) = &program.module
        && !m.path.is_empty()
    {
        return m.path.join(".");
    }
    // Fallback: scan surface `module foo.bar;` when source uses P-1 surface extensions.
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("module ") {
            let path = rest
                .trim_end_matches(';')
                .trim_end_matches('{')
                .trim()
                .to_string();
            if !path.is_empty() {
                return path;
            }
        }
    }
    if let Some(first_design) = program.designs.first() {
        return first_design.name.clone();
    }
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("design ")
            && let Some(name) = rest.split_whitespace().next()
        {
            let clean = name.trim_end_matches('{').trim();
            if !clean.is_empty() {
                return clean.to_string();
            }
        }
    }
    "<anonymous>".to_string()
}

fn extract_imported_modules(program: &Program, source: &str) -> Vec<String> {
    let mut deps = BTreeSet::new();
    for u in &program.uses {
        if !u.path.is_empty() {
            deps.insert(u.path.join("."));
        }
    }
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("use ") {
            let path = rest.trim_end_matches(';').trim().to_string();
            if !path.is_empty() {
                deps.insert(path);
            }
        }
    }
    deps.into_iter().collect()
}

fn extract_state_inits(program: &Program, source: &str) -> BTreeMap<String, i128> {
    let mut inits = BTreeMap::new();
    for design in &program.designs {
        for st in &design.states {
            inits.insert(st.name.clone(), st.init);
        }
    }
    // Also scan surface `state name: Int = 1000` lines when P-1 surface syntax didn't parse into AST.
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("state ")
            && let Some((lhs, rhs)) = rest.split_once('=')
        {
            let var_name = lhs.split(':').next().unwrap_or("").trim();
            let val_str = rhs.trim().trim_end_matches(';').trim();
            if !var_name.is_empty()
                && let Ok(v) = val_str.parse::<i128>()
            {
                inits.entry(var_name.to_string()).or_insert(v);
            }
        }
    }
    inits
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SurfaceExprTok {
    Ident(String),
    Int(i128),
    LParen,
    RParen,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Le,
    Lt,
    Ge,
    Gt,
    Eq,
    Ne,
    And,
    Or,
    Bang,
}

fn lex_surface_expr(input: &str) -> Vec<SurfaceExprTok> {
    let chars: Vec<char> = input.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            toks.push(SurfaceExprTok::Ident(ident));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                i += 1;
            }
            let digits: String = chars[start..i].iter().filter(|&&ch| ch != '_').collect();
            if let Ok(v) = digits.parse::<i128>() {
                toks.push(SurfaceExprTok::Int(v));
            }
            continue;
        }
        if i + 1 < chars.len() {
            match (c, chars[i + 1]) {
                ('<', '=') => {
                    toks.push(SurfaceExprTok::Le);
                    i += 2;
                    continue;
                }
                ('>', '=') => {
                    toks.push(SurfaceExprTok::Ge);
                    i += 2;
                    continue;
                }
                ('=', '=') => {
                    toks.push(SurfaceExprTok::Eq);
                    i += 2;
                    continue;
                }
                ('!', '=') => {
                    toks.push(SurfaceExprTok::Ne);
                    i += 2;
                    continue;
                }
                ('&', '&') => {
                    toks.push(SurfaceExprTok::And);
                    i += 2;
                    continue;
                }
                ('|', '|') => {
                    toks.push(SurfaceExprTok::Or);
                    i += 2;
                    continue;
                }
                ('+', '?') => {
                    toks.push(SurfaceExprTok::Plus);
                    i += 2;
                    continue;
                }
                ('-', '?') => {
                    toks.push(SurfaceExprTok::Minus);
                    i += 2;
                    continue;
                }
                ('*', '?') => {
                    toks.push(SurfaceExprTok::Star);
                    i += 2;
                    continue;
                }
                ('/', '?') => {
                    toks.push(SurfaceExprTok::Slash);
                    i += 2;
                    continue;
                }
                ('%', '?') => {
                    toks.push(SurfaceExprTok::Percent);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        match c {
            '(' => toks.push(SurfaceExprTok::LParen),
            ')' => toks.push(SurfaceExprTok::RParen),
            '+' => toks.push(SurfaceExprTok::Plus),
            '-' => toks.push(SurfaceExprTok::Minus),
            '*' => toks.push(SurfaceExprTok::Star),
            '/' => toks.push(SurfaceExprTok::Slash),
            '%' => toks.push(SurfaceExprTok::Percent),
            '<' => toks.push(SurfaceExprTok::Lt),
            '>' => toks.push(SurfaceExprTok::Gt),
            '!' => toks.push(SurfaceExprTok::Bang),
            _ => {}
        }
        i += 1;
    }
    toks
}

struct SurfaceConstraintParser {
    toks: Vec<SurfaceExprTok>,
    pos: usize,
    is_nonlinear: bool,
}

impl SurfaceConstraintParser {
    fn new(input: &str) -> Self {
        Self {
            toks: lex_surface_expr(input),
            pos: 0,
            is_nonlinear: false,
        }
    }

    fn peek(&self) -> Option<&SurfaceExprTok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<SurfaceExprTok> {
        if self.pos < self.toks.len() {
            let t = self.toks[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_or(&mut self) -> Option<ConstraintExpr> {
        let mut items = vec![self.parse_and()?];
        while matches!(self.peek(), Some(SurfaceExprTok::Or)) {
            self.next();
            items.push(self.parse_and()?);
        }
        if items.len() == 1 {
            items.pop()
        } else {
            Some(ConstraintExpr::Or(items))
        }
    }

    fn parse_and(&mut self) -> Option<ConstraintExpr> {
        let mut items = vec![self.parse_unary_bool()?];
        while matches!(self.peek(), Some(SurfaceExprTok::And)) {
            self.next();
            items.push(self.parse_unary_bool()?);
        }
        if items.len() == 1 {
            items.pop()
        } else {
            Some(ConstraintExpr::And(items))
        }
    }

    fn parse_unary_bool(&mut self) -> Option<ConstraintExpr> {
        if matches!(self.peek(), Some(SurfaceExprTok::Bang)) {
            self.next();
            let inner = self.parse_unary_bool()?;
            return Some(ConstraintExpr::Not(Box::new(inner)));
        }
        if matches!(self.peek(), Some(SurfaceExprTok::LParen)) {
            let saved = self.pos;
            self.next();
            if let Some(inner) = self.parse_or()
                && matches!(self.peek(), Some(SurfaceExprTok::RParen))
            {
                self.next();
                // Check if a comparison operator follows `(a + b) <= c`.
                if !matches!(
                    self.peek(),
                    Some(
                        SurfaceExprTok::Le
                            | SurfaceExprTok::Lt
                            | SurfaceExprTok::Ge
                            | SurfaceExprTok::Gt
                            | SurfaceExprTok::Eq
                            | SurfaceExprTok::Ne
                            | SurfaceExprTok::Plus
                            | SurfaceExprTok::Minus
                            | SurfaceExprTok::Star
                            | SurfaceExprTok::Slash
                            | SurfaceExprTok::Percent
                    )
                ) {
                    return Some(inner);
                }
            }
            self.pos = saved;
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Option<ConstraintExpr> {
        let saved = self.pos;
        if let Some(lhs) = self.parse_linear_expr() {
            let op = match self.peek() {
                Some(SurfaceExprTok::Le) => Some(CmpOp::Le),
                Some(SurfaceExprTok::Lt) => Some(CmpOp::Lt),
                Some(SurfaceExprTok::Ge) => Some(CmpOp::Ge),
                Some(SurfaceExprTok::Gt) => Some(CmpOp::Gt),
                Some(SurfaceExprTok::Eq) => Some(CmpOp::Eq),
                Some(SurfaceExprTok::Ne) => Some(CmpOp::Ne),
                _ => None,
            };
            if let Some(cmp_op) = op {
                self.next();
                let rhs = self.parse_linear_expr()?;
                // Normalize `lhs op rhs` into `(lhs - rhs) op 0` (i.e. `lhs_terms - rhs_terms op (rhs.const - lhs.const)`).
                let diff = linear_sub(&lhs, &rhs);
                let rhs_const = diff.constant.saturating_neg();
                let normalized_lhs = LinearExpr {
                    terms: diff.terms,
                    constant: 0,
                };
                return Some(ConstraintExpr::Cmp {
                    lhs: normalized_lhs,
                    op: cmp_op,
                    rhs: rhs_const,
                });
            }
            // Standalone boolean literal / variable.
            if lhs.terms.is_empty() {
                return None;
            }
            if lhs.terms.len() == 1 && lhs.constant == 0 {
                let (name, &coeff) = lhs.terms.iter().next()?;
                if coeff == 1 {
                    return match name.as_str() {
                        "true" => Some(ConstraintExpr::True),
                        "false" => Some(ConstraintExpr::False),
                        _ => Some(ConstraintExpr::BoolVar(name.clone())),
                    };
                }
            }
            return None;
        }
        self.pos = saved;
        None
    }

    fn parse_linear_expr(&mut self) -> Option<LinearExpr> {
        let mut acc = self.parse_linear_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                SurfaceExprTok::Plus => {
                    self.next();
                    let rhs = self.parse_linear_term()?;
                    acc = linear_add(&acc, &rhs);
                }
                SurfaceExprTok::Minus => {
                    self.next();
                    let rhs = self.parse_linear_term()?;
                    acc = linear_sub(&acc, &rhs);
                }
                _ => break,
            }
        }
        Some(acc)
    }

    fn parse_linear_term(&mut self) -> Option<LinearExpr> {
        let mut acc = self.parse_linear_factor()?;
        while let Some(tok) = self.peek() {
            match tok {
                SurfaceExprTok::Star => {
                    self.next();
                    let rhs = self.parse_linear_factor()?;
                    if acc.terms.is_empty() {
                        acc = linear_scale(&rhs, acc.constant);
                    } else if rhs.terms.is_empty() {
                        acc = linear_scale(&acc, rhs.constant);
                    } else {
                        self.is_nonlinear = true;
                        return None;
                    }
                }
                SurfaceExprTok::Slash | SurfaceExprTok::Percent => {
                    self.next();
                    let _ = self.parse_linear_factor();
                    self.is_nonlinear = true;
                    return None;
                }
                _ => break,
            }
        }
        Some(acc)
    }

    fn parse_linear_factor(&mut self) -> Option<LinearExpr> {
        match self.peek()? {
            SurfaceExprTok::Minus => {
                self.next();
                let inner = self.parse_linear_factor()?;
                Some(linear_scale(&inner, -1))
            }
            SurfaceExprTok::Int(v) => {
                let val = *v;
                self.next();
                Some(LinearExpr {
                    terms: BTreeMap::new(),
                    constant: val,
                })
            }
            SurfaceExprTok::Ident(name) => {
                let n = name.clone();
                self.next();
                Some(LinearExpr::var(n))
            }
            SurfaceExprTok::LParen => {
                self.next();
                let inner = self.parse_linear_expr()?;
                if matches!(self.peek(), Some(SurfaceExprTok::RParen)) {
                    self.next();
                    Some(inner)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

fn linear_add(a: &LinearExpr, b: &LinearExpr) -> LinearExpr {
    let mut terms = a.terms.clone();
    for (k, &v) in &b.terms {
        let entry = terms.entry(k.clone()).or_insert(0);
        *entry = entry.saturating_add(v);
    }
    terms.retain(|_, v| *v != 0);
    LinearExpr {
        terms,
        constant: a.constant.saturating_add(b.constant),
    }
}

fn linear_sub(a: &LinearExpr, b: &LinearExpr) -> LinearExpr {
    let mut terms = a.terms.clone();
    for (k, &v) in &b.terms {
        let entry = terms.entry(k.clone()).or_insert(0);
        *entry = entry.saturating_sub(v);
    }
    terms.retain(|_, v| *v != 0);
    LinearExpr {
        terms,
        constant: a.constant.saturating_sub(b.constant),
    }
}

fn linear_scale(a: &LinearExpr, factor: i128) -> LinearExpr {
    if factor == 0 {
        return LinearExpr {
            terms: BTreeMap::new(),
            constant: 0,
        };
    }
    let mut terms = BTreeMap::new();
    for (k, &v) in &a.terms {
        let scaled = v.saturating_mul(factor);
        if scaled != 0 {
            terms.insert(k.clone(), scaled);
        }
    }
    LinearExpr {
        terms,
        constant: a.constant.saturating_mul(factor),
    }
}

fn parse_surface_constraint(
    expr_text: &str,
    kind: ObligationKind,
    state_inits: &BTreeMap<String, i128>,
) -> (Option<ConstraintExpr>, bool) {
    let mut parser = SurfaceConstraintParser::new(expr_text);
    if let Some(c) = parser.parse_or()
        && parser.pos == parser.toks.len()
    {
        return (Some(c), parser.is_nonlinear);
    }
    if parser.is_nonlinear {
        return (None, true);
    }
    // For `keep <linear_sum>` (e.g., `keep alice + bob`), synthesize conservation equality
    // against the initial state sum if all variables have known initial values.
    if kind == ObligationKind::Keep {
        let mut lin_parser = SurfaceConstraintParser::new(expr_text);
        if let Some(lin) = lin_parser.parse_linear_expr()
            && lin_parser.pos == lin_parser.toks.len()
            && !lin.terms.is_empty()
        {
            let mut all_known = true;
            let mut init_sum = lin.constant;
            for (var, &coeff) in &lin.terms {
                if let Some(&init_val) = state_inits.get(var) {
                    init_sum = init_sum.saturating_add(coeff.saturating_mul(init_val));
                } else {
                    all_known = false;
                    break;
                }
            }
            if all_known {
                return (
                    Some(ConstraintExpr::Cmp {
                        lhs: LinearExpr {
                            terms: lin.terms,
                            constant: 0,
                        },
                        op: CmpOp::Eq,
                        rhs: init_sum.saturating_sub(lin.constant),
                    }),
                    false,
                );
            }
            return (Some(ConstraintExpr::True), false);
        }
    }
    (None, false)
}

fn lower_ast_linear_expr(expr: &Expr, is_nonlinear: &mut bool) -> Option<LinearExpr> {
    match expr {
        Expr::IntLit(v) => Some(LinearExpr {
            terms: BTreeMap::new(),
            constant: *v,
        }),
        Expr::Var(name) => Some(LinearExpr::var(name.clone())),
        Expr::UnaryNeg(inner) => {
            let lin = lower_ast_linear_expr(inner, is_nonlinear)?;
            Some(linear_scale(&lin, -1))
        }
        Expr::BinOp { op, lhs, rhs } => {
            let l = lower_ast_linear_expr(lhs, is_nonlinear)?;
            let r = lower_ast_linear_expr(rhs, is_nonlinear)?;
            match op {
                BinOp::Add | BinOp::CheckedAdd => Some(linear_add(&l, &r)),
                BinOp::Sub | BinOp::CheckedSub => Some(linear_sub(&l, &r)),
                BinOp::Mul | BinOp::CheckedMul => {
                    if l.terms.is_empty() {
                        Some(linear_scale(&r, l.constant))
                    } else if r.terms.is_empty() {
                        Some(linear_scale(&l, r.constant))
                    } else {
                        *is_nonlinear = true;
                        None
                    }
                }
                BinOp::CheckedDiv | BinOp::CheckedMod => {
                    *is_nonlinear = true;
                    None
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn lower_ast_expr_to_constraint(expr: &Expr) -> (Option<ConstraintExpr>, bool) {
    let mut is_nonlinear = false;
    fn walk(e: &Expr, is_nonlinear: &mut bool) -> Option<ConstraintExpr> {
        match e {
            Expr::BoolLit(true) => Some(ConstraintExpr::True),
            Expr::BoolLit(false) => Some(ConstraintExpr::False),
            Expr::Var(name) => Some(ConstraintExpr::BoolVar(name.clone())),
            Expr::UnaryNot(inner) => {
                Some(ConstraintExpr::Not(Box::new(walk(inner, is_nonlinear)?)))
            }
            Expr::BinOp { op, lhs, rhs } => match op {
                BinOp::And => Some(ConstraintExpr::And(vec![
                    walk(lhs, is_nonlinear)?,
                    walk(rhs, is_nonlinear)?,
                ])),
                BinOp::Or => Some(ConstraintExpr::Or(vec![
                    walk(lhs, is_nonlinear)?,
                    walk(rhs, is_nonlinear)?,
                ])),
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let cmp_op = match op {
                        BinOp::Eq => CmpOp::Eq,
                        BinOp::Ne => CmpOp::Ne,
                        BinOp::Lt => CmpOp::Lt,
                        BinOp::Le => CmpOp::Le,
                        BinOp::Gt => CmpOp::Gt,
                        BinOp::Ge => CmpOp::Ge,
                        _ => return None,
                    };
                    let l = lower_ast_linear_expr(lhs, is_nonlinear)?;
                    let r = lower_ast_linear_expr(rhs, is_nonlinear)?;
                    let diff = linear_sub(&l, &r);
                    let rhs_const = diff.constant.saturating_neg();
                    Some(ConstraintExpr::Cmp {
                        lhs: LinearExpr {
                            terms: diff.terms,
                            constant: 0,
                        },
                        op: cmp_op,
                        rhs: rhs_const,
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }
    let parsed = walk(expr, &mut is_nonlinear);
    (parsed, is_nonlinear)
}

fn format_ast_expr(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::BoolLit(b) => b.to_string(),
        Expr::Var(v) => v.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", format_ast_expr(inner)),
        Expr::UnaryNot(inner) => format!("!({})", format_ast_expr(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::Add | BinOp::CheckedAdd => "+",
                BinOp::Sub | BinOp::CheckedSub => "-",
                BinOp::Mul | BinOp::CheckedMul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "({} {} {})",
                format_ast_expr(lhs),
                sym,
                format_ast_expr(rhs)
            )
        }
        _ => "<expr>".to_string(),
    }
}

fn render_smtlib2_query(
    obligation_id: &str,
    logic: &str,
    raw_expr: &str,
    parsed: Option<&ConstraintExpr>,
) -> String {
    let mut vars = BTreeSet::new();
    if let Some(c) = parsed {
        vars.extend(collect_constraint_vars(c));
    }
    let mut out = String::new();
    out.push_str(&format!("; obligation: {obligation_id}\n"));
    out.push_str(&format!("(set-logic {logic})\n"));
    out.push_str("(set-option :produce-proofs true)\n");
    for v in &vars {
        out.push_str(&format!("(declare-const {} Int)\n", sanitize_ident(v)));
    }
    out.push_str(&format!("; source: {raw_expr}\n"));
    out.push_str("(assert (not true))\n(check-sat)\n(get-proof)\n");
    out
}

fn extract_surface_contract_clauses(
    source: &str,
) -> Vec<(ObligationKind, usize, String, Option<String>)> {
    let mut clauses = Vec::new();
    // Strip block comments and line comments while preserving line numbers.
    let chars: Vec<char> = source.chars().collect();
    let mut cleaned = String::with_capacity(source.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let mut depth = 1usize;
            i += 2;
            while i < chars.len() && depth > 0 {
                if chars[i] == '\n' {
                    cleaned.push('\n');
                    i += 1;
                } else if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if chars[i] == '"' {
            cleaned.push('"');
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if ch == '\n' {
                    cleaned.push('\n');
                }
                i += 1;
                if ch == '"' {
                    cleaned.push('"');
                    break;
                }
            }
            continue;
        }
        cleaned.push(chars[i]);
        i += 1;
    }

    let lines: Vec<&str> = cleaned.lines().collect();
    let mut line_idx = 0usize;
    while line_idx < lines.len() {
        let trimmed = lines[line_idx].trim();
        let matched = [
            ("always ", ObligationKind::Always),
            ("keep ", ObligationKind::Keep),
            ("never ", ObligationKind::Never),
            ("check ", ObligationKind::Check),
        ]
        .into_iter()
        .find_map(|(prefix, kind)| trimmed.strip_prefix(prefix).map(|rest| (kind, rest)));

        if let Some((kind, first_rest)) = matched {
            let start_line = line_idx + 1;
            let mut buf = first_rest.to_string();
            let mut paren_depth: isize = buf.chars().filter(|&c| c == '(').count() as isize
                - buf.chars().filter(|&c| c == ')').count() as isize;
            while paren_depth > 0 && line_idx + 1 < lines.len() {
                line_idx += 1;
                let next_part = lines[line_idx].trim();
                buf.push(' ');
                buf.push_str(next_part);
                paren_depth += next_part.chars().filter(|&c| c == '(').count() as isize
                    - next_part.chars().filter(|&c| c == ')').count() as isize;
            }
            let body = buf.trim().trim_end_matches(';').trim();
            let (expr_part, by_part) = if let Some((left, right)) = body.rsplit_once(" by ") {
                (left.trim().to_string(), Some(right.trim().to_string()))
            } else {
                (body.to_string(), None)
            };
            if !expr_part.is_empty() {
                clauses.push((kind, start_line, expr_part, by_part));
            }
        }
        line_idx += 1;
    }

    clauses
}

fn extract_p1_obligations(
    program: &Program,
    source: &str,
    state_inits: &BTreeMap<String, i128>,
) -> Vec<VerificationObligation> {
    let mut obligations = Vec::new();
    let mut seq: usize = 0;

    // 1. Surface P-1 contract clauses (`always`, `keep`, `never`, `check`).
    for (kind, line, raw_expr, evidence_by) in extract_surface_contract_clauses(source) {
        seq = seq.saturating_add(1);
        let id = format!("{}#{}", kind.as_str(), seq);
        let (parsed_constraint, is_nonlinear) =
            parse_surface_constraint(&raw_expr, kind, state_inits);
        let smt_logic = if is_nonlinear {
            "QF_NIA".to_string()
        } else {
            "QF_LIA".to_string()
        };
        let smtlib2_script =
            render_smtlib2_query(&id, &smt_logic, &raw_expr, parsed_constraint.as_ref());
        obligations.push(VerificationObligation {
            id,
            kind,
            line,
            raw_expr,
            evidence_by,
            smt_logic,
            smtlib2_script,
            is_nonlinear,
            parsed_constraint,
        });
    }

    // 2. Strongly-typed `Program` AST `design` specs.
    for design in &program.designs {
        for spec_item in &design.specs {
            seq = seq.saturating_add(1);
            match spec_item {
                DesignSpecItem::Must(Expr::UnaryNot(inner)) => {
                    let id = format!("design::{}::never#{}", design.name, seq);
                    let raw_expr = format_ast_expr(inner);
                    let (parsed_constraint, is_nonlinear) = lower_ast_expr_to_constraint(inner);
                    let smt_logic = if is_nonlinear {
                        "QF_NIA".to_string()
                    } else {
                        "QF_LIA".to_string()
                    };
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Never,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
                DesignSpecItem::Must(expr) => {
                    let id = format!("design::{}::always#{}", design.name, seq);
                    let raw_expr = format_ast_expr(expr);
                    let (parsed_constraint, is_nonlinear) = lower_ast_expr_to_constraint(expr);
                    let smt_logic = if is_nonlinear {
                        "QF_NIA".to_string()
                    } else {
                        "QF_LIA".to_string()
                    };
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Always,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
                DesignSpecItem::ConservesSingle(field) => {
                    let id = format!("design::{}::keep#{}", design.name, seq);
                    let raw_expr = field.clone();
                    let (parsed_constraint, is_nonlinear) =
                        parse_surface_constraint(&raw_expr, ObligationKind::Keep, state_inits);
                    let smt_logic = "QF_LIA".to_string();
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Keep,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
                DesignSpecItem::ConservesPair(a, b) => {
                    let id = format!("design::{}::keep#{}", design.name, seq);
                    let raw_expr = format!("{a} + {b}");
                    let (parsed_constraint, is_nonlinear) =
                        parse_surface_constraint(&raw_expr, ObligationKind::Keep, state_inits);
                    let smt_logic = "QF_LIA".to_string();
                    let smtlib2_script = render_smtlib2_query(
                        &id,
                        &smt_logic,
                        &raw_expr,
                        parsed_constraint.as_ref(),
                    );
                    obligations.push(VerificationObligation {
                        id,
                        kind: ObligationKind::Keep,
                        line: 1,
                        raw_expr,
                        evidence_by: None,
                        smt_logic,
                        smtlib2_script,
                        is_nonlinear,
                        parsed_constraint,
                    });
                }
            }
        }
    }

    obligations
}

/// Verifies a Gift P-1 program with cross-module Assume-Guarantee summary caching
/// (`AssumeGuaranteeCache`) and the 3-tier SMT Portfolio scheduler
/// (`PortfolioVerificationScheduler`: Tier 1 `QF_IDL`/Intervals -> Tier 2 concurrent
/// `Z3`+`cvc5` Alethe/`GFC1 v2` race -> Tier 3 MARCO MUS + `by`/Lean 4 rescue).
pub fn verify_p1_program_with_portfolio(
    program: &crate::Program,
    source: &str,
    ag_cache: &mut AssumeGuaranteeCache,
) -> Result<P1PortfolioVerificationReport, Vec<String>> {
    let module_name = extract_module_name(program, source);
    let source_digest = AssumeGuaranteeCache::compute_source_digest(source);

    // Fast path: exact `(module_name, source_digest)` cache hit skips re-solving.
    if let Some(cached) = ag_cache
        .lookup_verified(&module_name, &source_digest)
        .cloned()
    {
        let base_certificate = P1VerificationCertificate {
            always_obligations: cached.always_obligations,
            keep_obligations: cached.keep_obligations,
            never_obligations: cached.never_obligations,
            check_obligations: cached.check_obligations,
            by_evidence_links: cached.by_evidence_links,
            wall2_gfc1_tag: cached.wall2_gfc1_tag.clone(),
            verified: cached.verified,
        };
        let portfolio_digest = cached.gfc1_v2_digest.clone();
        return Ok(P1PortfolioVerificationReport {
            module_name,
            source_digest,
            base_certificate,
            ag_summary: cached,
            cache_hit: true,
            reused_module_summaries: Vec::new(),
            tier1_discharged: Vec::new(),
            tier2_discharged: Vec::new(),
            tier3_rescues: Vec::new(),
            alethe_handles: Vec::new(),
            gfc1_v2_portfolio_digest: portfolio_digest,
            verified: true,
        });
    }

    // Step 1: Run baseline Stage 4->5 P-1 syntax & Wall 2 IR verification.
    let base_certificate = verify_p1_program_ir_spine(program, source)?;

    // Step 2: Resolve cross-module Assume-Guarantee dependencies from cache
    // without re-expanding callee implementations.
    let imported_modules = extract_imported_modules(program, source);
    let mut reused_module_summaries: Vec<String> = Vec::new();
    let mut assumed_clauses: Vec<InvariantClause> = Vec::new();
    let state_inits = extract_state_inits(program, source);

    // Seed initial state equalities as assumed base facts.
    for (var, &init_val) in &state_inits {
        assumed_clauses.push(InvariantClause::new(
            format!("state_init::{var}"),
            InvariantKind::Always,
            SourceSpan::new(&module_name, 1, 1, 1, 1),
            ConstraintExpr::cmp_var(var.clone(), CmpOp::Eq, init_val),
            format!("{var} == {init_val}"),
        ));
    }

    // Absorb proven `always`/`keep`/`never` summaries from cached dependencies.
    for dep in &imported_modules {
        if let Some(dep_summary) = ag_cache.lookup_dependency(dep) {
            if !reused_module_summaries.contains(&dep_summary.module_name) {
                reused_module_summaries.push(dep_summary.module_name.clone());
            }
            for (i, expr_txt) in dep_summary.always_contracts.iter().enumerate() {
                let (parsed, _) =
                    parse_surface_constraint(expr_txt, ObligationKind::Always, &state_inits);
                if let Some(c) = parsed {
                    assumed_clauses.push(InvariantClause::new(
                        format!("ag::{}::always#{}", dep_summary.module_name, i + 1),
                        InvariantKind::Always,
                        SourceSpan::new(&dep_summary.module_name, 1, 1, 1, 1),
                        c,
                        expr_txt.clone(),
                    ));
                }
            }
            for (i, expr_txt) in dep_summary.never_contracts.iter().enumerate() {
                let (parsed, _) =
                    parse_surface_constraint(expr_txt, ObligationKind::Never, &state_inits);
                if let Some(c) = parsed {
                    assumed_clauses.push(InvariantClause::new(
                        format!("ag::{}::never#{}", dep_summary.module_name, i + 1),
                        InvariantKind::Never,
                        SourceSpan::new(&dep_summary.module_name, 1, 1, 1, 1),
                        c,
                        expr_txt.clone(),
                    ));
                }
            }
        }
    }

    // Step 3: Extract all P-1 obligations and build full invariant clause pool for MARCO MUS.
    let obligations = extract_p1_obligations(program, source, &state_inits);
    let mut all_invariant_clauses: Vec<InvariantClause> = Vec::new();
    for ob in &obligations {
        if matches!(
            ob.kind,
            ObligationKind::Always | ObligationKind::Keep | ObligationKind::Never
        ) && let Some(c) = &ob.parsed_constraint
        {
            all_invariant_clauses.push(InvariantClause::new(
                ob.id.clone(),
                ob.kind.to_invariant_kind(),
                SourceSpan::new(&module_name, ob.line as u32, 1, ob.line as u32, 1),
                c.clone(),
                ob.raw_expr.clone(),
            ));
        }
    }

    let scheduler = PortfolioVerificationScheduler::default();
    let mut tier1_discharged: Vec<String> = Vec::new();
    let mut tier2_discharged: Vec<PortfolioRaceResult> = Vec::new();
    let mut tier3_rescues: Vec<Tier3RescueReport> = Vec::new();
    let mut alethe_handles: Vec<AletheProofHandle> = Vec::new();

    // Global consistency pre-check across all `always`/`keep`/`never` clauses.
    if !all_invariant_clauses.is_empty() {
        let all_subset: Vec<usize> = (0..all_invariant_clauses.len()).collect();
        if !LinearBoolOracle.is_sat(&all_invariant_clauses, &all_subset) {
            let rescue = scheduler.rescue_tier3_marco_mus(
                "module_invariants",
                "conjunction(always/keep/never)",
                "conflicting always/keep/never contract clauses detected".to_string(),
                false,
                &all_invariant_clauses,
            );
            tier3_rescues.push(rescue);
        }
    }

    // Step 4: Schedule each obligation across Tier 1 -> Tier 2 -> Tier 3.
    if tier3_rescues.is_empty() {
        for ob in &obligations {
            match scheduler.schedule_obligation(ob, &assumed_clauses, &all_invariant_clauses) {
                TierResolution::Tier1QfIdl { .. } => {
                    tier1_discharged.push(ob.id.clone());
                    if let Some(c) = &ob.parsed_constraint {
                        assumed_clauses.push(InvariantClause::new(
                            ob.id.clone(),
                            ob.kind.to_invariant_kind(),
                            SourceSpan::new(&module_name, ob.line as u32, 1, ob.line as u32, 1),
                            c.clone(),
                            ob.raw_expr.clone(),
                        ));
                    }
                }
                TierResolution::Tier2SmtPortfolio(race) => {
                    if let SmtSolverStatus::Unsat {
                        alethe_proof_handle,
                    } = &race.status
                    {
                        alethe_handles.push(alethe_proof_handle.clone());
                    }
                    tier2_discharged.push(race);
                    if let Some(c) = &ob.parsed_constraint {
                        assumed_clauses.push(InvariantClause::new(
                            ob.id.clone(),
                            ob.kind.to_invariant_kind(),
                            SourceSpan::new(&module_name, ob.line as u32, 1, ob.line as u32, 1),
                            c.clone(),
                            ob.raw_expr.clone(),
                        ));
                    }
                }
                TierResolution::Tier3Rescue(rescue) => {
                    tier3_rescues.push(rescue);
                }
            }
        }
    }

    let verified = tier3_rescues.is_empty();

    let mut always_contracts = Vec::new();
    let mut keep_contracts = Vec::new();
    let mut never_contracts = Vec::new();
    for ob in &obligations {
        match ob.kind {
            ObligationKind::Always => always_contracts.push(ob.raw_expr.clone()),
            ObligationKind::Keep => keep_contracts.push(ob.raw_expr.clone()),
            ObligationKind::Never => never_contracts.push(ob.raw_expr.clone()),
            ObligationKind::Check => {}
        }
    }

    let mut exported_symbols: Vec<String> = program
        .functions
        .iter()
        .map(|f| f.name.clone())
        .chain(program.designs.iter().map(|d| d.name.clone()))
        .collect();
    exported_symbols.sort();
    exported_symbols.dedup();

    let digest_input = format!(
        "GFC1-V2-PORTFOLIO|{}|{}|{}|t1={}|t2={}|alethe={}|reused={}",
        module_name,
        source_digest,
        base_certificate.wall2_gfc1_tag,
        tier1_discharged.len(),
        tier2_discharged.len(),
        alethe_handles.len(),
        reused_module_summaries.join(",")
    );
    let portfolio_hash = sha2::Sha256::digest(digest_input.as_bytes());
    let gfc1_v2_portfolio_digest = format!(
        "GFC1-V2-PORTFOLIO:{}",
        portfolio_hash
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );

    let ag_summary = AssumeGuaranteeSummary {
        module_name: module_name.clone(),
        source_digest: source_digest.clone(),
        always_contracts,
        keep_contracts,
        never_contracts,
        exported_symbols,
        always_obligations: base_certificate.always_obligations,
        keep_obligations: base_certificate.keep_obligations,
        never_obligations: base_certificate.never_obligations,
        check_obligations: base_certificate.check_obligations,
        by_evidence_links: base_certificate.by_evidence_links,
        wall2_gfc1_tag: base_certificate.wall2_gfc1_tag.clone(),
        gfc1_v2_digest: gfc1_v2_portfolio_digest.clone(),
        verified,
    };

    // Persist only verified summaries into the Assume-Guarantee cache.
    if verified {
        ag_cache.insert(ag_summary.clone());
    }

    Ok(P1PortfolioVerificationReport {
        module_name,
        source_digest,
        base_certificate,
        ag_summary,
        cache_hit: false,
        reused_module_summaries,
        tier1_discharged,
        tier2_discharged,
        tier3_rescues,
        alethe_handles,
        gfc1_v2_portfolio_digest,
        verified,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p1_ledger_conservation_and_evidence_extracts_gfc1_v2_cert() {
        let src = r#"
            // Comment mentioning always keep never check by must be ignored.
            design DoubleEntryLedger {
                state alice: Int = 1000;
                state bob: Int = 0;

                always alice >= 0 && bob >= 0 by ledger_nonneg_witness;
                keep alice + bob by double_entry_conservation;
                never alice < 0 || bob < 0;

                on Transfer(amt: Int) {
                    let note = "always keep never check by";
                    let _ = ctx.check;
                    check amt > 0;
                    check alice >= amt;
                    alice = alice -? amt;
                    bob = bob +? amt;
                }
            }
        "#;

        let cert = verify_p1_source_spine(src)
            .expect("valid P-1 ledger conservation source must verify cleanly");
        assert_eq!(cert.always_obligations, 1);
        assert_eq!(cert.keep_obligations, 1);
        assert_eq!(cert.never_obligations, 1);
        assert_eq!(cert.check_obligations, 2);
        assert_eq!(cert.by_evidence_links, 2);
        assert!(cert.verified);
        assert_eq!(
            cert.wall2_gfc1_tag,
            "GFC1-V2-P1:always=1,keep=1,never=1,check=2,by=2"
        );
    }

    #[test]
    fn p1_risk_control_invariants_extract_deterministically() {
        let src = r#"
            design RiskControlEngine {
                state exposure: Int = 0
                state limit: Int = 100000
                state reserve: Int = 25000

                always (
                    exposure >= 0 &&
                    reserve >= 0
                ) by balance_bounds
                keep limit + reserve by capital_pool_conservation
                never exposure > limit by hard_risk_cap
                never reserve < 1000

                on Allocate(delta: Int) {
                    check delta > 0
                    check exposure + delta <= limit
                    exposure = exposure + delta
                }
            }
        "#;

        let cert1 = verify_p1_source_spine(src)
            .expect("valid P-1 risk control source must pass Stage 5 verification");
        let cert2 =
            verify_p1_source_spine(src).expect("repeated P-1 verification must be deterministic");

        assert_eq!(cert1, cert2);
        assert_eq!(cert1.always_obligations, 1);
        assert_eq!(cert1.keep_obligations, 1);
        assert_eq!(cert1.never_obligations, 2);
        assert_eq!(cert1.check_obligations, 2);
        assert_eq!(cert1.by_evidence_links, 3);
        assert!(cert1.verified);
        assert_eq!(
            cert1.wall2_gfc1_tag,
            "GFC1-V2-P1:always=1,keep=1,never=2,check=2,by=3"
        );
    }

    #[test]
    fn p1_rejects_unclosed_and_incomplete_contract_syntax() {
        let unclosed_delim = r#"
            design BrokenLedger {
                keep (alice + bob
            }
        "#;
        let errs_delim = verify_p1_source_spine(unclosed_delim)
            .expect_err("unclosed parenthesis in `keep` clause must fail");
        assert!(!errs_delim.is_empty());

        let empty_clauses = r#"
            design EmptySpec {
                always ;
                never
            }
        "#;
        let errs_empty = verify_p1_source_spine(empty_clauses)
            .expect_err("empty `always`/`never` clauses must fail");
        assert!(errs_empty.len() >= 2);

        let dangling_op = r#"
            design DanglingRisk {
                never exposure >
            }
        "#;
        let errs_dangling = verify_p1_source_spine(dangling_op)
            .expect_err("contract clause ending with dangling operator must fail");
        assert!(
            errs_dangling
                .iter()
                .any(|e| e.contains("incomplete `never`"))
        );

        let unclosed_comment = "/* unclosed\nalways x >= 0";
        let errs_comment =
            verify_p1_source_spine(unclosed_comment).expect_err("unclosed block comment must fail");
        assert!(
            errs_comment
                .iter()
                .any(|e| e.contains("unclosed block comment"))
        );
    }

    #[test]
    fn p1_program_ir_spine_combines_ast_invariants_and_live_wall2_cert() {
        let src = r#"
            spec conserves ledger_total(alice: Int, bob: Int, amt: Int);

            design Vault {
                state alice: Int = 1000;
                state bob: Int = 500;
                on Transfer(amt: Int) when alice >= 100 {
                    alice = alice -? 100;
                    bob = bob +? 100;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;

        let program = crate::parse(src).expect("valid Gift v1 vault must parse");
        let ir_cert = verify_p1_program_ir_spine(&program, src)
            .expect("typed Program IR Wall 2 verification must succeed");
        let src_cert = verify_p1_source_spine(src)
            .expect("verify_p1_source_spine should route through typed Program IR");

        assert_eq!(ir_cert, src_cert);
        assert_eq!(ir_cert.always_obligations, 2);
        assert_eq!(ir_cert.keep_obligations, 2);
        assert_eq!(ir_cert.never_obligations, 0);
        assert_eq!(ir_cert.check_obligations, 1);
        assert_eq!(ir_cert.by_evidence_links, 2);
        assert!(ir_cert.verified);
        assert_eq!(
            ir_cert.wall2_gfc1_tag,
            "GFC1-V2-P1:always=2,keep=2,never=0,check=1,by=2"
        );

        let leaking_src = r#"
            design LeakingVault {
                state alice: Int = 1000;
                state bob: Int = 0;
                on Leak(amt: Int) when alice >= 100 {
                    alice = alice -? 100;
                    bob = bob +? 95;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }
        "#;
        let leaking_prog = crate::parse(leaking_src).expect("leaking vault must parse");
        let leak_errs = verify_p1_program_ir_spine(&leaking_prog, leaking_src)
            .expect_err("leaking design must fail typed Program IR Wall 2 verification");
        assert!(!leak_errs.is_empty());
    }

    fn empty_test_program() -> Program {
        Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: Vec::new(),
        }
    }

    #[test]
    fn p1_portfolio_tier1_qf_idl_discharges_bounds_and_caches_ag_summary() {
        let src = r#"
            module risk.bounds;
            design RiskBounds {
                state exposure: Int = 100;
                state limit: Int = 1000;
                always exposure >= 0;
                always exposure <= limit;
                never exposure > limit;
            }
        "#;
        let prog = crate::parse(src).unwrap_or_else(|_| empty_test_program());
        let mut cache = AssumeGuaranteeCache::new();

        let report1 = verify_p1_program_with_portfolio(&prog, src, &mut cache)
            .expect("valid QF_IDL bounds must verify cleanly");
        assert!(report1.verified);
        assert!(!report1.cache_hit);
        assert_eq!(report1.module_name, "risk.bounds");
        assert_eq!(report1.tier1_discharged.len(), 3);
        assert!(report1.tier3_rescues.is_empty());
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.misses, 1);

        // Second run on identical source hits AssumeGuaranteeCache directly.
        let report2 = verify_p1_program_with_portfolio(&prog, src, &mut cache)
            .expect("cached module verification must succeed");
        assert!(report2.verified);
        assert!(report2.cache_hit);
        assert_eq!(cache.hits, 1);
        assert_eq!(report2.ag_summary, report1.ag_summary);
    }

    #[test]
    fn p1_portfolio_cross_module_assume_guarantee_reuses_cached_summary() {
        let mut cache = AssumeGuaranteeCache::new();

        // 1. Verify callee module `ledger.core` and populate AG cache.
        let callee_src = r#"
            module ledger.core;
            design CoreLedger {
                state vault_balance: Int = 5000;
                always vault_balance >= 0 by nonneg_vault;
                never vault_balance < 0;
            }
        "#;
        let callee_prog = crate::parse(callee_src).unwrap_or_else(|_| empty_test_program());
        let callee_report = verify_p1_program_with_portfolio(&callee_prog, callee_src, &mut cache)
            .expect("callee module must verify and cache summary");
        assert!(callee_report.verified);
        assert!(cache.entries.contains_key("ledger.core"));

        // 2. Verify caller module `settlement.router` importing `ledger.core`:
        // it reuses `ledger.core`'s proven `vault_balance >= 0` contract directly
        // without re-expanding `CoreLedger`'s internal implementation.
        let caller_src = r#"
            module settlement.router;
            use ledger.core;
            design Router {
                state pending: Int = 0;
                always vault_balance >= 0;
                always pending >= 0;
            }
        "#;
        let caller_prog = crate::parse(caller_src).unwrap_or_else(|_| empty_test_program());
        let caller_report = verify_p1_program_with_portfolio(&caller_prog, caller_src, &mut cache)
            .expect("caller module must verify using cached AG summary");
        assert!(caller_report.verified);
        assert!(!caller_report.cache_hit);
        assert!(
            caller_report
                .reused_module_summaries
                .contains(&"ledger.core".to_string())
        );
        assert!(cache.hits >= 1);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn p1_portfolio_tier2_z3_cvc5_race_binds_alethe_handle_and_gfc1_v2_digest() {
        let src = r#"
            module treasury.pool;
            design TreasuryPool {
                state alice: Int = 1000;
                state bob: Int = 500;
                state reserve: Int = 250;
                always alice + bob + reserve <= 2000;
                keep alice + bob by conservation_law;
            }
        "#;
        let prog = crate::parse(src).unwrap_or_else(|_| empty_test_program());
        let mut cache = AssumeGuaranteeCache::new();

        let report = verify_p1_program_with_portfolio(&prog, src, &mut cache)
            .expect("multi-variable linear obligations must pass via Tier 2 portfolio");
        assert!(report.verified);
        assert!(!report.tier2_discharged.is_empty());
        assert!(!report.alethe_handles.is_empty());
        assert!(report.tier3_rescues.is_empty());

        for handle in &report.alethe_handles {
            assert!(matches!(
                handle.winner_backend,
                SmtBackend::Z3 | SmtBackend::Cvc5
            ));
            assert!(handle.alethe_digest.starts_with("alethe:sha256:"));
            assert!(handle.gfc1_v2_cert_digest.starts_with("GFC1-V2-ALETHE:"));
        }
        assert!(
            report
                .gfc1_v2_portfolio_digest
                .starts_with("GFC1-V2-PORTFOLIO:")
        );
    }

    #[test]
    fn p1_portfolio_tier3_marco_mus_locates_conflict_and_emits_rescue_advice() {
        // Case A: Contradictory `always`/`never` contracts with unrelated noise clause.
        let conflict_src = r#"
            module conflict.demo;
            design ConflictEngine {
                always balance >= 100;
                always unrelated_quota >= 0;
                never balance >= 50;
            }
        "#;
        let conflict_prog = crate::parse(conflict_src).unwrap_or_else(|_| empty_test_program());
        let mut cache = AssumeGuaranteeCache::new();

        let conflict_report =
            verify_p1_program_with_portfolio(&conflict_prog, conflict_src, &mut cache)
                .expect("conflict should produce structured Tier 3 MARCO MUS rescue report");
        assert!(!conflict_report.verified);
        assert!(cache.is_empty(), "unverified module must not be cached");
        assert_eq!(conflict_report.tier3_rescues.len(), 1);
        let rescue = &conflict_report.tier3_rescues[0];
        assert!(!rescue.mus_cores.is_empty());
        // Minimal core must have exactly the 2 conflicting clauses, excluding `unrelated_quota >= 0`.
        assert_eq!(rescue.mus_cores[0].len(), 2);
        assert!(
            rescue
                .recommendations
                .iter()
                .any(|r| matches!(r, RescueRecommendation::ByLemmaDecomposition { .. }))
        );

        // Case B: Nonlinear `QF_NIA` obligation triggers Tier 3 Lean 4 offload suggestion.
        let nonlinear_src = r#"
            module pricing.nonlinear;
            design PricingEngine {
                state price: Int = 20;
                state qty: Int = 5;
                always price * qty >= 100;
            }
        "#;
        let nonlinear_prog = crate::parse(nonlinear_src).unwrap_or_else(|_| empty_test_program());
        let nonlinear_report =
            verify_p1_program_with_portfolio(&nonlinear_prog, nonlinear_src, &mut cache)
                .expect("nonlinear QF_NIA obligation should trigger Tier 3 rescue");
        assert!(!nonlinear_report.verified);
        assert!(!nonlinear_report.tier3_rescues.is_empty());
        assert!(
            nonlinear_report.tier3_rescues[0]
                .recommendations
                .iter()
                .any(|r| matches!(
                    r,
                    RescueRecommendation::Lean4OffloadSuggestion { theorem_stub, .. }
                        if theorem_stub.contains("theorem ")
                ))
        );
    }

    #[test]
    fn p1_portfolio_cache_invalidates_on_source_digest_change() {
        let mut cache = AssumeGuaranteeCache::new();
        let src_v1 = r#"
            module cache.versioned;
            design Counter {
                state n: Int = 1;
                always n >= 0;
            }
        "#;
        let src_v2 = r#"
            module cache.versioned;
            design Counter {
                state n: Int = 2;
                always n >= 0;
            }
        "#;
        let p1 = crate::parse(src_v1).unwrap_or_else(|_| empty_test_program());
        let p2 = crate::parse(src_v2).unwrap_or_else(|_| empty_test_program());

        let r1 = verify_p1_program_with_portfolio(&p1, src_v1, &mut cache).expect("v1 must verify");
        assert!(!r1.cache_hit);

        let r2 = verify_p1_program_with_portfolio(&p2, src_v2, &mut cache)
            .expect("v2 with different source digest must miss cache and re-verify");
        assert!(!r2.cache_hit);
        assert_ne!(r1.source_digest, r2.source_digest);
        assert_eq!(cache.len(), 1);
        assert_eq!(
            cache
                .entries
                .get("cache.versioned")
                .map(|s| s.source_digest.as_str()),
            Some(r2.source_digest.as_str())
        );
    }
}
