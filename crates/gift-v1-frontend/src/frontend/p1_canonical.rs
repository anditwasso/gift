// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
// @adr(ADR-072, ADR-073)
#![forbid(unsafe_code)]

//! Canonical Gift P-1 Frontend Facade (22-keyword zero-overload, ADR-072 / ADR-073).
//!
//! This module is the single authoritative frontend entry point for the Gift repository,
//! consolidating the P-1 lexer (`v27_unified_lexer`), true LL(1) CST parser
//! (`v27_unified_cst`), direct CST-to-HIR/`Program` lowerer (`v27_unified_direct_lower`),
//! and Single-Spine Stages 1–5 verification bridge (`spine_driver::spine_p1_check_source`).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strict 22-keyword P-1 zero-overload budget (16 global + 4 contextual + 2 loop-domain)
//!
//!   Zero `HashMap`/`HashSet` nondeterminism
//!
//!   Direct end-to-end bridging into the unified P-1 Single-Spine driver

// ============================================================================
// Canonical Re-Exports: P-1 Lexer, CST Parser, Direct Lowerer & Spine Driver
// ============================================================================

pub use crate::v27_unified_lexer::{
    LexDiagnostic, LexOutput, P1_CONTEXTUAL_KEYWORDS, P1_GLOBAL_KEYWORDS, P1_LOOP_DOMAIN_KEYWORDS,
    P1KeywordClass, Span, Token, TokenKind, Visibility, classify_p1_keyword, lex, visibility_of,
};

pub use crate::v27_unified_cst::{
    BindStmt, Block, CstFnDecl, CstItem, CstProgram, CstType, CstTypeDecl, DecideDecl, FieldDecl,
    GRAMMAR_PRODUCTION_COUNT, InvariantDecl, InvariantKind, ParamDecl, ParseDiagnostic, PortDecl,
    Stmt, TransitionOp, UnitDecl, parse, validate_p1_zero_overload_surface,
};

pub use crate::v27_unified_direct_lower::{
    BUILTIN_DIVERGING, Eb2ExecutionZone, HirBlock, HirDecide, HirExpr, HirExprKind, HirFnDecl,
    HirInvariant, HirItem, HirMatchArm, HirModule, HirPattern, HirPort, HirStmt, HirType,
    HirTypeDecl, HirUnit, LowerDiagnostic, classify_eb2_zone, emit_rust0, lower_cst_to_program,
    lower_p1_source_direct, lower_program,
};

pub use crate::spine_driver::{
    SpineP1FullReport, spine_p1_build_source, spine_p1_check_source, spine_p1_run_source,
};

/// Frozen P-1 zero-overload keyword budget (16 global + 4 contextual + 2 loop-domain).
pub const P1_KEYWORD_BUDGET: usize =
    P1_GLOBAL_KEYWORDS.len() + P1_CONTEXTUAL_KEYWORDS.len() + P1_LOOP_DOMAIN_KEYWORDS.len();

// ============================================================================
// Unified P-1 Canonical Frontend Entry Point
// ============================================================================

/// Authoritative stateless facade over the canonical Gift P-1 frontend pipeline
/// (ADR-072 / ADR-073).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct P1CanonicalFrontend;

impl P1CanonicalFrontend {
    /// Construct a new canonical P-1 frontend facade instance.
    pub const fn new() -> Self {
        Self
    }

    /// Validate P-1 zero-overload surface rules (forbids `;`, `@`, `/*`, `?.`,
    /// and retired legacy top-level declaration keywords).
    pub fn validate_surface(&self, source: &str) -> Result<(), Vec<String>> {
        validate_p1_zero_overload_surface(source)
    }

    /// Run the canonical P-1 lexer over `source`.
    pub fn lex_p1(&self, source: &str) -> LexOutput {
        lex(source)
    }

    /// Lex and parse `source` into a canonical P-1 [`CstProgram`], returning
    /// formatted diagnostics if lexing or parsing emits any errors.
    pub fn parse_p1_cst(&self, source: &str) -> Result<CstProgram, Vec<String>> {
        let lex_out = self.lex_p1(source);
        if !lex_out.diagnostics.is_empty() {
            let errs = lex_out
                .diagnostics
                .iter()
                .map(|d| {
                    format!(
                        "[{}] {} ({}:{})",
                        d.code, d.message, d.span.line, d.span.col
                    )
                })
                .collect();
            return Err(errs);
        }

        let cst = parse(&lex_out.tokens);
        if !cst.diagnostics.is_empty() {
            let errs = cst
                .diagnostics
                .iter()
                .map(|d| {
                    format!(
                        "[{}] {} ({}:{})",
                        d.code, d.message, d.span.line, d.span.col
                    )
                })
                .collect();
            return Err(errs);
        }

        Ok(cst)
    }

    /// Lower P-1 `source` into a typed [`HirModule`] via the canonical CST and
    /// direct lowerer.
    pub fn lower_p1_hir(&self, source: &str) -> Result<HirModule, Vec<String>> {
        let cst = self.parse_p1_cst(source)?;
        let hir = lower_program(&cst);
        if !hir.diagnostics.is_empty() {
            let errs = hir
                .diagnostics
                .iter()
                .map(|d| {
                    format!(
                        "[{}] {} ({}:{})",
                        d.code, d.message, d.span.line, d.span.col
                    )
                })
                .collect();
            return Err(errs);
        }
        Ok(hir)
    }

    /// Directly lower P-1 `source` into the strongly-typed core [`crate::Program`] IR.
    pub fn lower_p1_program(&self, source: &str) -> Result<crate::Program, Vec<String>> {
        lower_p1_source_direct(source)
    }

    /// Execute end-to-end Stages 1–5 P-1 Single-Spine verification by directly
    /// bridging to [`crate::spine_driver::spine_p1_check_source`].
    pub fn check_p1_end_to_end(
        &self,
        module_name: &str,
        source: &str,
    ) -> Result<SpineP1FullReport, Vec<String>> {
        spine_p1_check_source(module_name, source)
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    const CANONICAL_P1_SAMPLE: &str = "\
type Account { balance: Int, active: Bool }
type Status = Pending | Settled | Failed
unit Ledger { total: Int }
fn credit(a: Int, amt: Int) -> Int {
    bind next = a + amt
    next
}
";

    #[test]
    fn p1_keyword_budget_is_exactly_22_and_zero_overload() {
        assert_eq!(P1_GLOBAL_KEYWORDS.len(), 16);
        assert_eq!(P1_CONTEXTUAL_KEYWORDS.len(), 4);
        assert_eq!(P1_LOOP_DOMAIN_KEYWORDS.len(), 2);
        assert_eq!(P1_KEYWORD_BUDGET, 22);

        for kw in P1_GLOBAL_KEYWORDS {
            assert_eq!(classify_p1_keyword(kw), P1KeywordClass::Global);
        }
        for kw in P1_CONTEXTUAL_KEYWORDS {
            assert_eq!(classify_p1_keyword(kw), P1KeywordClass::Contextual);
        }
        for kw in P1_LOOP_DOMAIN_KEYWORDS {
            assert_eq!(classify_p1_keyword(kw), P1KeywordClass::LoopDomain);
        }
        for retired in ["pub", "let", "var", "if", "while", "return", "as"] {
            assert_eq!(classify_p1_keyword(retired), P1KeywordClass::NotAKeyword);
        }
    }

    #[test]
    fn lex_p1_and_parse_p1_cst_accept_canonical_source() {
        let frontend = P1CanonicalFrontend::new();
        assert!(frontend.validate_surface(CANONICAL_P1_SAMPLE).is_ok());

        let lex_out = frontend.lex_p1(CANONICAL_P1_SAMPLE);
        assert!(
            lex_out.diagnostics.is_empty(),
            "unexpected lex diagnostics: {:?}",
            lex_out.diagnostics
        );
        assert!(!lex_out.tokens.is_empty());

        let cst = frontend
            .parse_p1_cst(CANONICAL_P1_SAMPLE)
            .expect("canonical P-1 source must parse cleanly");
        assert!(cst.diagnostics.is_empty());
        assert_eq!(cst.items.len(), 4);
    }

    #[test]
    fn lower_p1_program_produces_typed_core_ir() {
        let frontend = P1CanonicalFrontend::new();
        let program = frontend
            .lower_p1_program(CANONICAL_P1_SAMPLE)
            .expect("canonical P-1 source must lower cleanly");

        assert_eq!(program.records.len(), 2);
        assert_eq!(program.records[0].name, "Account");
        assert_eq!(program.records[1].name, "Ledger");
        assert_eq!(program.enums.len(), 1);
        assert_eq!(program.enums[0].name, "Status");
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].name, "credit");
    }

    #[test]
    fn check_p1_end_to_end_bridges_spine_driver() {
        let frontend = P1CanonicalFrontend::new();
        let report = frontend
            .check_p1_end_to_end("p1_canonical_demo", CANONICAL_P1_SAMPLE)
            .expect("canonical P-1 source must pass end-to-end Spine Stages 1–5");

        assert_eq!(report.hir_types, 2);
        assert_eq!(report.hir_units, 1);
        assert_eq!(report.hir_fns, 1);
        assert!(report.mir_stack_bytes > 0 && report.mir_stack_bytes <= 16_384);
        assert!(report.wall2_tag.starts_with("GFC1-V2-P1:"));
    }

    #[test]
    fn rejects_forbidden_at_attribute_and_semicolon() {
        let frontend = P1CanonicalFrontend::new();
        let bad = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        assert!(frontend.validate_surface(bad).is_err());
        assert!(frontend.check_p1_end_to_end("p1_bad", bad).is_err());
    }
}
