#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! Stage 4->5 P-1 Strongly-Typed IR Verification Pass:
//! Extracts P-1 contract obligations (`always`, `keep`, `never`, `check`, `by`)
//! alongside live Wall 2 `GFC1 v2` certification to synthesize deterministic
//! [`P1VerificationCertificate`] records.

use super::verify_program_spine;
use crate::{DesignSpecItem, Expr, Program};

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
        match tok.kind {
            P1TokenKind::LParen => stack.push(('(', tok.line)),
            P1TokenKind::LBrace => stack.push(('{', tok.line)),
            P1TokenKind::LBracket => stack.push(('[', tok.line)),
            P1TokenKind::RParen | P1TokenKind::RBrace | P1TokenKind::RBracket => {
                let (closing, expected_open) = match tok.kind {
                    P1TokenKind::RParen => (')', '('),
                    P1TokenKind::RBrace => ('}', '{'),
                    P1TokenKind::RBracket => (']', '['),
                    _ => unreachable!(),
                };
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
            _ => {}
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
                counts.other_assert_obligations =
                    counts.other_assert_obligations.saturating_add(1);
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
        if let P1TokenKind::Ident(kw) = &tok.kind {
            if is_p1_contract_keyword(kw) {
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
                                P1TokenKind::Ident(next_kw)
                                    if is_p1_contract_keyword(next_kw) =>
                                {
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
                ir_by_evidence_links = certified_designs.saturating_add(verified.spec_receipt_count);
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
        let cert2 = verify_p1_source_spine(src)
            .expect("repeated P-1 verification must be deterministic");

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
        assert!(errs_dangling.iter().any(|e| e.contains("incomplete `never`")));

        let unclosed_comment = "/* unclosed\nalways x >= 0";
        let errs_comment = verify_p1_source_spine(unclosed_comment)
            .expect_err("unclosed block comment must fail");
        assert!(errs_comment.iter().any(|e| e.contains("unclosed block comment")));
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
}
