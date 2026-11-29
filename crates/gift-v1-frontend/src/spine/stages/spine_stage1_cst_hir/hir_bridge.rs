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

/// Converts a P-1 lexer [`crate::unified_lexer::Span`] into a canonical [`crate::Span`].
fn span_from_lex(span: crate::unified_lexer::Span) -> crate::Span {
    crate::Span::new(
        span.start as usize,
        span.end as usize,
        span.line.max(1) as usize,
        span.col.max(1) as usize,
    )
}

/// Resolves 1-based `(line, col)` coordinates into a canonical [`crate::Span`] with exact byte offsets.
fn span_from_line_col(source: &str, line: usize, col: usize) -> crate::Span {
    let target_line = line.max(1);
    let target_col = col.max(1);
    let mut line_start_byte: usize = 0;
    for (idx, raw_line) in source.split_inclusive('\n').enumerate() {
        if idx + 1 == target_line {
            let trimmed = raw_line.trim_end_matches(['\r', '\n']);
            let mut rel_start = trimmed.len();
            let mut seen_chars: usize = 0;
            for (byte_pos, _) in trimmed.char_indices() {
                seen_chars += 1;
                if seen_chars == target_col {
                    rel_start = byte_pos;
                    break;
                }
            }
            let rel_end = trimmed.trim_end().len().max(rel_start);
            return crate::Span::new(
                line_start_byte + rel_start,
                line_start_byte + rel_end,
                target_line,
                target_col,
            );
        }
        line_start_byte += raw_line.len();
    }
    crate::Span::new(0, 0, target_line, target_col)
}

/// Converts a legacy formatted diagnostic string into a structured [`crate::FrontendDiag`]
/// preserving code, message, and resolved source byte offsets.
fn diag_from_legacy_str(raw: &str, source: &str) -> crate::FrontendDiag {
    if let Some(after_open) = raw.strip_prefix('[')
        && let Some((code, rest)) = after_open.split_once("] ")
    {
        if let Some((msg_part, loc_suffix)) = rest.rsplit_once(" (")
            && let Some(inner) = loc_suffix.strip_suffix(')')
            && let Some((l_str, c_str)) = inner.split_once(':')
            && let (Ok(line), Ok(col)) = (l_str.parse::<usize>(), c_str.parse::<usize>())
        {
            return crate::FrontendDiag::new(
                code.trim(),
                msg_part.trim(),
                span_from_line_col(source, line, col),
            );
        }
        return crate::FrontendDiag::new(code.trim(), rest.trim(), crate::Span::zero());
    }

    let mut parts = raw.splitn(4, ':');
    if let (Some(code), Some(l_str), Some(c_str), Some(msg)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
        && let (Ok(line), Ok(col)) = (l_str.trim().parse::<usize>(), c_str.trim().parse::<usize>())
    {
        return crate::FrontendDiag::new(
            code.trim(),
            msg.trim(),
            span_from_line_col(source, line, col),
        );
    }

    if let Some((code, msg)) = raw.split_once(':') {
        let code_trimmed = code.trim();
        if code_trimmed.starts_with("E-") || code_trimmed.starts_with("W-") {
            return crate::FrontendDiag::new(code_trimmed, msg.trim(), crate::Span::zero());
        }
    }

    crate::FrontendDiag::new("E-P1-STAGE1-HIR", raw.trim(), crate::Span::zero())
}

/// Lowers P-1 zero-overload source directly into strongly typed `crate::Program` IR via
/// surface validation, `v27_unified_lexer`, `v27_unified_cst`, and
/// `unified_direct_lower::lower_p1_source_direct` for consumption by Stage 3 THIR and downstream spine stages.
pub fn lower_p1_source_to_program(source: &str) -> Result<crate::Program, Vec<String>> {
    let normalized = pre_normalize_source(source);
    let mut diagnostics: Vec<String> = Vec::new();

    if let Err(surface_errs) = crate::unified_cst::validate_p1_zero_overload_surface(&normalized) {
        diagnostics.extend(surface_errs);
    }

    match crate::unified_direct_lower::lower_p1_source_direct(&normalized) {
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
    use crate::unified_lexer::{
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

impl P1Stage1HirOutput {
    /// Structured Stage 1 CST -> HIR lowering bridge that preserves exact diagnostic codes
    /// and byte/line/col [`crate::Span`]s without flattening them into strings.
    pub fn lower_p1_source_to_stage1_hir_structured(
        module_name: &str,
        source: &str,
    ) -> Result<P1Stage1HirOutput, Vec<crate::FrontendDiag>> {
        use crate::unified_lexer::TokenKind as P1TokenKind;

        let normalized = pre_normalize_source(source);
        let mut diagnostics: Vec<crate::FrontendDiag> = Vec::new();

        if let Err(surface_errs) = crate::unified_cst::validate_p1_zero_overload_surface(&normalized)
        {
            diagnostics.extend(
                surface_errs
                    .iter()
                    .map(|err| diag_from_legacy_str(err, &normalized)),
            );
        }

        let lex_output = crate::unified_lexer::lex(&normalized);
        for diag in &lex_output.diagnostics {
            diagnostics.push(crate::FrontendDiag::new(
                diag.code,
                diag.message.clone(),
                span_from_lex(diag.span),
            ));
        }

        let mut brace_stack: Vec<crate::Span> = Vec::new();
        let mut paren_stack: Vec<crate::Span> = Vec::new();
        let mut bracket_stack: Vec<crate::Span> = Vec::new();

        let has_surface_semicolon = diagnostics
            .iter()
            .any(|d| d.code == "E-SYN-P1-FORBIDDEN-SEMICOLON");

        for tok in &lex_output.tokens {
            match tok.kind {
                P1TokenKind::LBrace => {
                    brace_stack.push(span_from_lex(tok.span));
                }
                P1TokenKind::RBrace => {
                    let _ = brace_stack.pop();
                }
                P1TokenKind::LParen => {
                    paren_stack.push(span_from_lex(tok.span));
                }
                P1TokenKind::RParen => {
                    let _ = paren_stack.pop();
                }
                P1TokenKind::LBracket => {
                    bracket_stack.push(span_from_lex(tok.span));
                }
                P1TokenKind::RBracket => {
                    let _ = bracket_stack.pop();
                }
                P1TokenKind::Semicolon if !has_surface_semicolon => {
                    diagnostics.push(crate::FrontendDiag::new(
                        "E-SYN-P1-FORBIDDEN-SEMICOLON",
                        "semicolons `;` are forbidden in P-1 token stream",
                        span_from_lex(tok.span),
                    ));
                }
                _ => {}
            }
        }

        let brace_depth = brace_stack.len();
        let paren_depth = paren_stack.len();
        let bracket_depth = bracket_stack.len();
        if brace_depth != 0 || paren_depth != 0 || bracket_depth != 0 {
            let delim_span = brace_stack
                .last()
                .or_else(|| paren_stack.last())
                .or_else(|| bracket_stack.last())
                .copied()
                .or_else(|| lex_output.tokens.last().map(|t| span_from_lex(t.span)))
                .unwrap_or_else(crate::Span::zero);
            diagnostics.push(crate::FrontendDiag::new(
                "E-SYN-P1-UNBALANCED-DELIMITER",
                format!(
                    "unbalanced delimiters in P-1 token stream (brace={brace_depth}, paren={paren_depth}, bracket={bracket_depth})"
                ),
                delim_span,
            ));
        }

        let keyword_audit_ok = verify_p1_keyword_table_audit() && diagnostics.is_empty();

        if !diagnostics.is_empty() || !keyword_audit_ok {
            return Err(diagnostics);
        }

        // Count and lower the same CST so validation and the returned program refer to one parse.
        let cst = crate::unified_cst::parse(&lex_output.tokens);
        if !cst.diagnostics.is_empty() {
            for diag in &cst.diagnostics {
                diagnostics.push(crate::FrontendDiag::new(
                    diag.code,
                    diag.message.clone(),
                    span_from_lex(diag.span),
                ));
            }
            return Err(diagnostics);
        }

        let mut type_count: usize = 0;
        let mut fn_count: usize = 0;
        let mut unit_count: usize = 0;
        let mut port_count: usize = 0;
        let mut decide_count: usize = 0;
        let lowered_program = match crate::unified_direct_lower::lower_cst_to_program(&cst) {
            Ok(program) => {
                for item in &cst.items {
                    match item {
                        crate::unified_cst::CstItem::Type(_) => type_count += 1,
                        crate::unified_cst::CstItem::Fn(_) => fn_count += 1,
                        crate::unified_cst::CstItem::Unit(_) => unit_count += 1,
                        crate::unified_cst::CstItem::Port(_) => port_count += 1,
                        crate::unified_cst::CstItem::Decide(_) => decide_count += 1,
                        crate::unified_cst::CstItem::Invariant(_)
                        | crate::unified_cst::CstItem::TopBind(_) => {}
                    }
                }
                Some(program)
            }
            Err(lower_errs) => {
                diagnostics.extend(
                    lower_errs
                        .iter()
                        .map(|err| diag_from_legacy_str(err, &normalized)),
                );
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
            diagnostics: Vec::new(),
            lowered_program,
        })
    }
}

/// Bridges and lowers P-1 zero-overload source into a Single-Spine Stage 1 HIR summary:
///
///   Pre-normalizes source text (strips UTF-8 BOM and normalizes line endings to LF);
///
///   Calls `crate::unified_cst::validate_p1_zero_overload_surface` to verify no semicolons,
///    no `@` attributes, no `/*` block comments, no `?.` optional chaining, and no legacy bloated top-level keywords;
///
///   Calls `crate::unified_lexer::lex` to scan the full token stream, collect lexical diagnostics,
///    and count top-level `type` / `fn` / `unit` / `port` / `decide` declarations.
pub fn lower_p1_source_to_stage1_hir(
    module_name: &str,
    source: &str,
) -> Result<P1Stage1HirOutput, Vec<String>> {
    P1Stage1HirOutput::lower_p1_source_to_stage1_hir_structured(module_name, source).map_err(
        |diags| {
            diags
                .into_iter()
                .map(|d| format!("{}:{}:{}: {}", d.code, d.span.line, d.span.col, d.message))
                .collect()
        },
    )
}
