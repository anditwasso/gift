//! @spec(SPEC-M2)
//! P-1 Zero-Overload Stage 1 CST -> HIR Bridge (ADR-072 / ADR-073).
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::pipeline::pre_normalize_source;

// ============================================================================
// P-1 Zero-Overload Stage 1 CST -> HIR Bridge (ADR-072 / ADR-073)
// ============================================================================

/// Stage 1 P-1 zero-overload surface-to-HIR lowering summary output (ADR-072 / ADR-073).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1Stage1HirOutput {
    pub module_name: String,
    pub type_count: usize,
    pub fn_count: usize,
    pub unit_count: usize,
    pub port_count: usize,
    pub decide_count: usize,
    pub keyword_audit_ok: bool,
    pub diagnostics: Vec<String>,
    pub lowered_program: Option<crate::Program>,
}

/// Lowers P-1 zero-overload source directly into strongly typed `crate::Program` IR via
/// surface validation, `v27_unified_lexer`, `v27_unified_cst`, and
/// `v27_unified_direct_lower::lower_p1_source_direct` for consumption by Stage 3 THIR and downstream spine stages.
pub fn lower_p1_source_to_program(source: &str) -> Result<crate::Program, Vec<String>> {
    let normalized = pre_normalize_source(source);
    let mut diagnostics: Vec<String> = Vec::new();

    if let Err(surface_errs) =
        crate::v27_unified_cst::validate_p1_zero_overload_surface(&normalized)
    {
        diagnostics.extend(surface_errs);
    }

    match crate::v27_unified_direct_lower::lower_p1_source_direct(&normalized) {
        Ok(program) => {
            if diagnostics.is_empty() {
                Ok(program)
            } else {
                Err(diagnostics)
            }
        }
        Err(lower_errs) => {
            diagnostics.extend(lower_errs);
            Err(diagnostics)
        }
    }
}

/// Verifies that the P-1 22-keyword zero-overload tables (16 global + 4 contextual + 2 loop-domain) strictly match the classifier.
fn verify_p1_keyword_table_audit() -> bool {
    use crate::v27_unified_lexer::{
        P1_CONTEXTUAL_KEYWORDS, P1_GLOBAL_KEYWORDS, P1_LOOP_DOMAIN_KEYWORDS, P1KeywordClass,
        classify_p1_keyword,
    };

    P1_GLOBAL_KEYWORDS.len() == 16
        && P1_CONTEXTUAL_KEYWORDS.len() == 4
        && P1_LOOP_DOMAIN_KEYWORDS.len() == 2
        && P1_GLOBAL_KEYWORDS
            .iter()
            .all(|kw| classify_p1_keyword(kw) == P1KeywordClass::Global)
        && P1_CONTEXTUAL_KEYWORDS
            .iter()
            .all(|kw| classify_p1_keyword(kw) == P1KeywordClass::Contextual)
        && P1_LOOP_DOMAIN_KEYWORDS
            .iter()
            .all(|kw| classify_p1_keyword(kw) == P1KeywordClass::LoopDomain)
}

/// Bridges and lowers P-1 zero-overload source into a Single-Spine Stage 1 HIR summary:
///
///   Pre-normalizes source text (strips UTF-8 BOM and normalizes line endings to LF);
///
///   Calls `crate::v27_unified_cst::validate_p1_zero_overload_surface` to verify no semicolons,
///    no `@` attributes, no `/*` block comments, no `?.` optional chaining, and no legacy bloated top-level keywords;
///
///   Calls `crate::v27_unified_lexer::lex` to scan the full token stream, collect lexical diagnostics,
///    and count top-level `type` / `fn` / `unit` / `port` / `decide` declarations.
pub fn lower_p1_source_to_stage1_hir(
    module_name: &str,
    source: &str,
) -> Result<P1Stage1HirOutput, Vec<String>> {
    use crate::v27_unified_lexer::TokenKind as P1TokenKind;

    let normalized = pre_normalize_source(source);
    let mut diagnostics: Vec<String> = Vec::new();

    if let Err(surface_errs) =
        crate::v27_unified_cst::validate_p1_zero_overload_surface(&normalized)
    {
        diagnostics.extend(surface_errs);
    }

    let lex_output = crate::v27_unified_lexer::lex(&normalized);
    for diag in &lex_output.diagnostics {
        diagnostics.push(format!(
            "{}:{}:{}: {}",
            diag.code, diag.span.line, diag.span.col, diag.message
        ));
    }

    let mut brace_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    let has_surface_semicolon = diagnostics
        .iter()
        .any(|d| d.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:"));

    for tok in &lex_output.tokens {
        match tok.kind {
            P1TokenKind::LBrace => {
                brace_depth = brace_depth.saturating_add(1);
            }
            P1TokenKind::RBrace => {
                brace_depth = brace_depth.saturating_sub(1);
            }
            P1TokenKind::LParen => {
                paren_depth = paren_depth.saturating_add(1);
            }
            P1TokenKind::RParen => {
                paren_depth = paren_depth.saturating_sub(1);
            }
            P1TokenKind::LBracket => {
                bracket_depth = bracket_depth.saturating_add(1);
            }
            P1TokenKind::RBracket => {
                bracket_depth = bracket_depth.saturating_sub(1);
            }
            P1TokenKind::Semicolon if !has_surface_semicolon => {
                diagnostics.push(format!(
                    "E-SYN-P1-FORBIDDEN-SEMICOLON:{}:{}: P-1 词法流禁止分号 `;`",
                    tok.span.line, tok.span.col
                ));
            }
            _ => {}
        }
    }

    if brace_depth != 0 || paren_depth != 0 || bracket_depth != 0 {
        diagnostics.push(format!(
            "E-SYN-P1-UNBALANCED-DELIMITER:0:0: P-1 词法流存在未闭合分隔符 (brace={brace_depth}, paren={paren_depth}, bracket={bracket_depth})"
        ));
    }

    let keyword_audit_ok = verify_p1_keyword_table_audit() && diagnostics.is_empty();

    if !diagnostics.is_empty() || !keyword_audit_ok {
        return Err(diagnostics);
    }

    // Invoke v27_unified_cst + v27_unified_direct_lower::lower_p1_source_direct to produce strongly typed Program IR.
    // Never swallow lowering errors with `.ok()`; preserve all diagnostics and propagate them upstream.
    let cst = crate::v27_unified_cst::parse(&lex_output.tokens);
    let mut type_count: usize = 0;
    let mut fn_count: usize = 0;
    let mut unit_count: usize = 0;
    let mut port_count: usize = 0;
    let mut decide_count: usize = 0;
    let lowered_program = match crate::v27_unified_direct_lower::lower_p1_source_direct(&normalized)
    {
        Ok(program) => {
            for item in &cst.items {
                match item {
                    crate::v27_unified_cst::CstItem::Type(_) => type_count += 1,
                    crate::v27_unified_cst::CstItem::Fn(_) => fn_count += 1,
                    crate::v27_unified_cst::CstItem::Unit(_) => unit_count += 1,
                    crate::v27_unified_cst::CstItem::Port(_) => port_count += 1,
                    crate::v27_unified_cst::CstItem::Decide(_) => decide_count += 1,
                    crate::v27_unified_cst::CstItem::Invariant(_)
                    | crate::v27_unified_cst::CstItem::TopBind(_) => {}
                }
            }
            Some(program)
        }
        Err(lower_errs) => {
            diagnostics.extend(lower_errs);
            return Err(diagnostics);
        }
    };

    Ok(P1Stage1HirOutput {
        module_name: module_name.to_string(),
        type_count,
        fn_count,
        unit_count,
        port_count,
        decide_count,
        keyword_audit_ok,
        diagnostics,
        lowered_program,
    })
}

